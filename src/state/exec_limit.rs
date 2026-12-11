use super::sleep::set_sleep_flag;
use crate::MainThread;
use meowtonin::{byond_fn, ByondError, ByondResult};
use mlua::{
    ffi,
    prelude::{LuaError, LuaResult},
    Lua, VmState,
};
use std::{
    cell::Cell,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::{Duration, Instant, TryFromFloatSecsError},
};

#[derive(Default)]
pub struct StateExecLimit {
    pub limit: Option<Duration>,
    pub preemptive: bool,
}

static EXECUTION_LIMIT: MainThread<Cell<Option<Duration>>> =
    MainThread::new(Cell::new(Some(Duration::from_millis(100))));
static EXECUTION_START: MainThread<Cell<Option<Instant>>> = MainThread::new(Cell::new(None));
static TICK_DEADLINE: MainThread<Cell<Option<Instant>>> = MainThread::new(Cell::new(None));
static CALL_DEPTH: AtomicUsize = AtomicUsize::new(0);
static PRIVILEGED_EXECUTION: AtomicBool = AtomicBool::new(false);

/// Set the global execution limit, in milliseconds.
#[byond_fn(name = "DREAMLUAU_SET_EXECUTION_LIMIT_MILLIS")]
pub fn set_execution_limit_millis(
    /// execution limit in milliseconds
    limit: u32,
) {
    EXECUTION_LIMIT.set(Some(Duration::from_millis(limit as u64)));
}

/// Set the global execution limit, in seconds.
#[byond_fn(name = "DREAMLUAU_SET_EXECUTION_LIMIT_SECS")]
pub fn set_execution_limit_secs(
    /// execution limit in seconds
    limit: f32,
) -> Result<(), TryFromFloatSecsError> {
    let duration = Duration::try_from_secs_f32(limit)?;
    EXECUTION_LIMIT.set(Some(duration));
    Ok(())
}

/// Clear the global execution limit, allowing scripts to run arbitrarily long.
///
/// WARNING: infinite loops will block Dream Daemon indefinitely when no limit is set.
#[byond_fn(name = "DREAMLUAU_CLEAR_EXECUTION_LIMIT")]
pub fn clear_execution_limit() {
    EXECUTION_LIMIT.set(None);
}

/// Set a shared wall-clock deadline for the current game tick, in milliseconds from now.
///
/// All Luau runs share this deadline alongside any per-state or global execution limit
/// (whichever expires first wins). Values `<= 0` expire immediately. On states with
/// preemptive yielding enabled, hitting the deadline pauses the thread as `"sleep"` so DM
/// can resume it on the next tick via `DREAMLUAU_AWAKEN`.
#[byond_fn(name = "DREAMLUAU_SET_TICK_DEADLINE_MILLIS")]
pub fn set_tick_deadline_millis(
    /// remaining tick budget in milliseconds
    limit: f32,
) -> ByondResult<()> {
    if !limit.is_finite() {
        return Err(ByondError::Boxed(
            "tick deadline must be a finite number".into(),
        ));
    }
    let duration = Duration::from_secs_f64((limit.max(0.0) as f64) / 1000.0);
    TICK_DEADLINE.set(Some(Instant::now() + duration));
    Ok(())
}

/// Clear the shared game-tick deadline set by `DREAMLUAU_SET_TICK_DEADLINE_MILLIS`.
#[byond_fn(name = "DREAMLUAU_CLEAR_TICK_DEADLINE")]
pub fn clear_tick_deadline() {
    TICK_DEADLINE.set(None);
}

pub fn get_tick_remaining_millis() -> Option<u128> {
    TICK_DEADLINE.get().map(|deadline| {
        deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
    })
}

pub fn get_execution_limit() -> Option<Duration> {
    EXECUTION_LIMIT.get()
}

pub fn get_state_execution_limit(lua: &Lua) -> Option<Duration> {
    lua.app_data_ref::<StateExecLimit>()
        .and_then(|state| state.limit)
}

pub fn set_state_execution_limit(lua: &Lua, limit: Option<Duration>) {
    lua.app_data_mut::<StateExecLimit>().unwrap().limit = limit;
}

pub fn set_state_preemptive_yielding(lua: &Lua, enabled: bool) {
    lua.app_data_mut::<StateExecLimit>().unwrap().preemptive = enabled;
}

pub fn increment_call_depth() {
    let depth = CALL_DEPTH.load(Ordering::Relaxed);
    if depth == 0 {
        EXECUTION_START.set(Some(Instant::now()));
    }
    CALL_DEPTH.store(depth + 1, Ordering::Relaxed);
}

pub fn decrement_call_depth() {
    let depth = CALL_DEPTH.load(Ordering::Relaxed) - 1;
    CALL_DEPTH.store(depth, Ordering::Relaxed);
    if depth == 0 {
        EXECUTION_START.set(None);
    }
}

pub fn get_execution_time() -> Option<u128> {
    EXECUTION_START
        .get()
        .map(|start| start.elapsed().as_millis())
}

pub fn replace_privileged_execution(privileged: bool) -> bool {
    PRIVILEGED_EXECUTION.swap(privileged, Ordering::Relaxed)
}

pub fn limiting_interrupt(lua: &Lua) -> LuaResult<VmState> {
    if PRIVILEGED_EXECUTION.load(Ordering::Relaxed) {
        return Ok(VmState::Continue);
    }
    let Some(start) = EXECUTION_START.get() else {
        return Ok(VmState::Continue);
    };
    let (state_limit, preemptive) = lua
        .app_data_ref::<StateExecLimit>()
        .map(|state| (state.limit, state.preemptive))
        .unwrap_or((None, false));
    let limit = state_limit.or_else(get_execution_limit);
    let effective_deadline = match (limit.map(|l| start + l), TICK_DEADLINE.get()) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    let Some(deadline) = effective_deadline else {
        return Ok(VmState::Continue);
    };
    let now = Instant::now();
    if now < deadline {
        return Ok(VmState::Continue);
    }
    if preemptive {
        if unsafe { ffi::lua_isyieldable(lua.state()) != 0 } {
            set_sleep_flag();
            return Ok(VmState::Yield);
        }
        // Give non-yieldable C/metamethod frames a brief window to return to a
        // yieldable point before aborting so infinite loops inside them cannot hang DD.
        let grace = limit
            .unwrap_or(Duration::ZERO)
            .max(Duration::from_millis(10));
        if now <= deadline + grace {
            return Ok(VmState::Continue);
        }
        return Err(LuaError::external(
            "execution limit reached - cannot yield across C-call or metamethod boundary",
        ));
    }
    Err(LuaError::external(
        "execution limit reached - call sleep or coroutine.yield before this point",
    ))
}
