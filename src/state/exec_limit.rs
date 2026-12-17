use super::sleep::{is_host_thread, set_sleep_flag};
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
    pub forbid_yield: bool,
    pub step_budget: Option<u32>,
    // Cells so the interrupt can count through a shared app_data_ref borrow
    steps_used: Cell<u64>,
    active_runs: Cell<u32>,
}

static EXECUTION_LIMIT: MainThread<Cell<Option<Duration>>> =
    MainThread::new(Cell::new(Some(Duration::from_millis(100))));
static STEP_BUDGET: MainThread<Cell<Option<u32>>> = MainThread::new(Cell::new(None));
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

/// Set the global step budget per run. Per-state budgets override it.
///
/// One step is one Luau interrupt check. Optimizations can skip checks at calls and loops.
/// The first check past the budget raises an error or, with preemptive yielding enabled,
/// pauses the host thread as `"sleep"` at a yieldable point. Time limits still apply.
#[byond_fn(name = "DREAMLUAU_SET_STEP_BUDGET")]
pub fn set_step_budget(
    /// maximum steps per run (at least 1)
    steps: u32,
) -> ByondResult<()> {
    STEP_BUDGET.set(Some(validate_step_budget(steps)?));
    Ok(())
}

/// Clear the global step budget.
#[byond_fn(name = "DREAMLUAU_CLEAR_STEP_BUDGET")]
pub fn clear_step_budget() {
    STEP_BUDGET.set(None);
}

// a budget of 0 with preemption on would pause on the same instruction every awaken
pub fn validate_step_budget(steps: u32) -> ByondResult<u32> {
    if steps == 0 {
        return Err(ByondError::Boxed("step budget must be at least 1".into()));
    }
    Ok(steps)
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

pub fn set_state_preemptive_yielding(lua: &Lua, enabled: bool) -> ByondResult<()> {
    let mut state = lua.app_data_mut::<StateExecLimit>().unwrap();
    if enabled && state.forbid_yield {
        return Err(ByondError::Boxed(
            "cannot enable preemptive yielding while yields are forbidden".into(),
        ));
    }
    state.preemptive = enabled;
    Ok(())
}

pub fn store_state_forbid_yield(lua: &Lua, forbid: bool) -> ByondResult<()> {
    let mut state = lua.app_data_mut::<StateExecLimit>().unwrap();
    // The host captures this per run and preemption reads its flag live, so a mid-run
    // change could let a protected run park
    if state.active_runs.get() > 0 {
        return Err(ByondError::Boxed(
            "cannot change forbid_yield while the state is running".into(),
        ));
    }
    if forbid && state.preemptive {
        return Err(ByondError::Boxed(
            "cannot forbid yields while preemptive yielding is enabled".into(),
        ));
    }
    state.forbid_yield = forbid;
    Ok(())
}

pub fn forbids_yield(lua: &Lua) -> bool {
    lua.app_data_ref::<StateExecLimit>()
        .is_some_and(|state| state.forbid_yield)
}

pub fn store_state_step_budget(lua: &Lua, budget: Option<u32>) {
    lua.app_data_mut::<StateExecLimit>().unwrap().step_budget = budget;
}

pub fn get_step_budget(lua: &Lua) -> Option<u32> {
    lua.app_data_ref::<StateExecLimit>()
        .and_then(|state| state.step_budget)
        .or_else(|| STEP_BUDGET.get())
}

/// Steps counted so far in this state's current run, or `None` outside a run.
pub fn get_steps_used(lua: &Lua) -> Option<u64> {
    let state = lua.app_data_ref::<StateExecLimit>()?;
    (state.active_runs.get() > 0).then(|| state.steps_used.get())
}

pub fn increment_call_depth(lua: &Lua, start: Instant) {
    let state = lua.app_data_ref::<StateExecLimit>().unwrap();
    let depth = CALL_DEPTH.load(Ordering::Relaxed);
    if depth == 0 {
        EXECUTION_START.set(Some(start));
    }
    CALL_DEPTH.store(depth + 1, Ordering::Relaxed);
    let runs = state.active_runs.get();
    // a DM callback re-entering this state keeps counting into the outer run's budget
    if runs == 0 {
        state.steps_used.set(0);
    }
    state.active_runs.set(runs + 1);
}

pub fn decrement_call_depth(lua: &Lua) {
    let depth = CALL_DEPTH.load(Ordering::Relaxed) - 1;
    CALL_DEPTH.store(depth, Ordering::Relaxed);
    if depth == 0 {
        EXECUTION_START.set(None);
    }
    let state = lua.app_data_ref::<StateExecLimit>().unwrap();
    state.active_runs.set(state.active_runs.get() - 1);
}

pub fn get_execution_time() -> Option<u128> {
    EXECUTION_START
        .get()
        .map(|start| start.elapsed().as_millis())
}

pub(super) fn with_privileged_execution<T>(run: impl FnOnce() -> T) -> T {
    // A nested traceback must leave its caller privileged, even if the callback panics.
    struct RestorePrivilege(bool);

    impl Drop for RestorePrivilege {
        fn drop(&mut self) {
            PRIVILEGED_EXECUTION.store(self.0, Ordering::Relaxed);
        }
    }

    let _restore = RestorePrivilege(PRIVILEGED_EXECUTION.swap(true, Ordering::Relaxed));
    run()
}

pub fn limiting_interrupt(lua: &Lua) -> LuaResult<VmState> {
    if PRIVILEGED_EXECUTION.load(Ordering::Relaxed) {
        return Ok(VmState::Continue);
    }
    // one app data lookup per interrupt; a second one measurably slowed tight loops
    let (state_limit, preemptive, forbid_yield) = {
        let Some(state) = lua.app_data_ref::<StateExecLimit>() else {
            return check_time_limit(Checkpoint::Interrupt(lua), None, false, false);
        };
        if state.active_runs.get() > 0 {
            state.steps_used.set(state.steps_used.get() + 1);
            if let VmState::Yield = check_step_limit(Checkpoint::Interrupt(lua), &state)? {
                return Ok(VmState::Yield);
            }
        }
        (state.limit, state.preemptive, state.forbid_yield)
    };
    check_time_limit(
        Checkpoint::Interrupt(lua),
        state_limit,
        preemptive,
        forbid_yield,
    )
}

// Luau swallows failed imports. Propagate hard errors even when loading inside a callback.
pub(super) fn check_load_limits(lua: &Lua) -> LuaResult<()> {
    check_limits(lua, Checkpoint::Native).map(|_| ())
}

// Assignments and even whole native calls can run before the first interrupt.
pub(super) fn check_resume_limits(lua: &Lua) -> LuaResult<bool> {
    check_limits(lua, Checkpoint::BeforeResume)
}

fn check_limits(lua: &Lua, at: Checkpoint<'_>) -> LuaResult<bool> {
    let state = lua.app_data_ref::<StateExecLimit>().unwrap();
    let steps = check_step_limit(at, &state)?;
    let time = check_time_limit(at, state.limit, state.preemptive, state.forbid_yield)?;
    Ok(matches!(steps, VmState::Yield) || matches!(time, VmState::Yield))
}

#[derive(Clone, Copy)]
enum Checkpoint<'a> {
    Interrupt(&'a Lua),
    BeforeResume,
    Native,
}

impl Checkpoint<'_> {
    fn preempt(self, within_grace: bool, error: &'static str) -> LuaResult<VmState> {
        match self {
            Self::Interrupt(lua) if can_preempt(lua) => {
                set_sleep_flag();
                Ok(VmState::Yield)
            }
            // A thread still waiting on DM hasn't spent any time in a non-yieldable frame.
            Self::BeforeResume => Ok(VmState::Yield),
            _ if !within_grace => Err(LuaError::external(error)),
            Self::Interrupt(_) | Self::Native => Ok(VmState::Continue),
        }
    }
}

fn can_preempt(lua: &Lua) -> bool {
    // Yielding a child would hand an empty result to coroutine.resume instead of pausing DM.
    let thread = lua.state();
    is_host_thread(thread) && unsafe { ffi::lua_isyieldable(thread) != 0 }
}

fn check_step_limit(at: Checkpoint<'_>, state: &StateExecLimit) -> LuaResult<VmState> {
    let used = state.steps_used.get();
    let Some(budget) = state.step_budget.or_else(|| STEP_BUDGET.get()) else {
        return Ok(VmState::Continue);
    };
    let budget = u64::from(budget);
    if used <= budget {
        return Ok(VmState::Continue);
    }
    if !state.preemptive {
        // that advice is impossible on a state that forbids yields
        return Err(LuaError::external(if state.forbid_yield {
            "step budget reached"
        } else {
            "step budget reached - call sleep or coroutine.yield before this point"
        }));
    }
    // same grace idea as the time limit, counted in steps so it stays repeatable
    at.preempt(
        used <= budget * 2,
        "step budget reached - cannot yield across a coroutine, C-call or metamethod boundary",
    )
}

pub(super) fn check_native_limit(lua: &Lua) -> LuaResult<()> {
    if PRIVILEGED_EXECUTION.load(Ordering::Relaxed) {
        return Ok(());
    }
    let (state_limit, preemptive, forbid_yield) = lua
        .app_data_ref::<StateExecLimit>()
        .map(|state| (state.limit, state.preemptive, state.forbid_yield))
        .unwrap_or((None, false, false));
    check_time_limit(Checkpoint::Native, state_limit, preemptive, forbid_yield).map(|_| ())
}

fn check_time_limit(
    at: Checkpoint<'_>,
    state_limit: Option<Duration>,
    preemptive: bool,
    forbid_yield: bool,
) -> LuaResult<VmState> {
    let Some(start) = EXECUTION_START.get() else {
        return Ok(VmState::Continue);
    };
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
        // Give non-yieldable C/metamethod frames a brief window to return to a
        // yieldable point before aborting so infinite loops inside them cannot hang DD.
        let grace = limit
            .unwrap_or(Duration::ZERO)
            .max(Duration::from_millis(10));
        return at.preempt(
            now <= deadline + grace,
            "execution limit reached - cannot yield across a coroutine, C-call or metamethod boundary",
        );
    }
    Err(LuaError::external(if forbid_yield {
        "execution limit reached"
    } else {
        "execution limit reached - call sleep or coroutine.yield before this point"
    }))
}
