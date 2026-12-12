use self::api::{LoadedObjectApis, StateCompiler};
use self::library::register_globals;
use self::threads::{get_yielded_thread, remove_sleeping_thread, ThreadList, Threads};
use self::util::prepare_registry_functions;
use crate::cache::procs::ProcCache;
use crate::cache::userdata::{drop_cached_userdata_batch, UserdataCacheKey};
use crate::value::{safe_convert_from_table, Value};
use crate::MainThread;
pub use api::{
    define_api, define_constants, define_object_api, load_api, load_constants, load_object_api,
    set_global,
};
use encodify::base64::STANDARD_NO_PAD;
pub use exec_limit::{
    clear_execution_limit, clear_tick_deadline, set_execution_limit_millis,
    set_execution_limit_secs, set_tick_deadline_millis,
};
use exec_limit::{
    limiting_interrupt, set_state_execution_limit, set_state_preemptive_yielding, StateExecLimit,
};
use meowtonin::{byond_fn, ByondError, ByondResult, ByondValue, ToByond};
use mlua::{chunk::Compiler, Lua};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
pub use usr::set_usr;
pub use util::traceback::get_traceback;

pub mod api;
mod exec_limit;
mod library;
mod run;
mod sleep;
mod threads;
mod usr;
mod util;

pub const DEFAULT_ISOLATED_MEMORY_LIMIT: usize = 4 * 1024 * 1024;
pub const DEFAULT_ISOLATED_MAX_CONVERSION_DEPTH: usize = 32;
pub const DEFAULT_ISOLATED_MAX_CONVERSION_ENTRIES: usize = 4096;

#[derive(Copy, Clone)]
pub struct StateConfig {
    pub state_id: i32,
    pub isolated: bool,
    pub max_conversion_depth: Option<usize>,
    pub max_conversion_entries: Option<usize>,
}

pub struct StateStats {
    pub memory_limit: usize,
    pub peak_memory_bytes: usize,
    pub total_exec_ms: f64,
    pub max_exec_ms: f64,
    pub run_count: usize,
    pub sleep_count: usize,
    pub yield_count: usize,
    pub error_count: usize,
}

#[derive(Copy, Clone)]
pub(crate) enum RunOutcome {
    Finished,
    Sleep,
    Yield,
    Error,
}

pub(crate) fn record_run_stats(lua: &Lua, elapsed_ms: f64, outcome: RunOutcome) {
    let used = lua.used_memory();
    let mut stats = lua.app_data_mut::<StateStats>().unwrap();
    stats.peak_memory_bytes = stats.peak_memory_bytes.max(used);
    stats.total_exec_ms += elapsed_ms;
    stats.max_exec_ms = stats.max_exec_ms.max(elapsed_ms);
    stats.run_count = stats.run_count.saturating_add(1);
    match outcome {
        RunOutcome::Finished => {}
        RunOutcome::Sleep => stats.sleep_count = stats.sleep_count.saturating_add(1),
        RunOutcome::Yield => stats.yield_count = stats.yield_count.saturating_add(1),
        RunOutcome::Error => stats.error_count = stats.error_count.saturating_add(1),
    }
}

fn state_stats_to_byond(lua: &Lua) -> ByondResult<ByondValue> {
    let cfg = state_config(lua);
    let memory_bytes = lua.used_memory();
    let (
        memory_limit,
        peak_memory_bytes,
        total_exec_ms,
        max_exec_ms,
        run_count,
        sleep_count,
        yield_count,
        error_count,
    ) = {
        let mut stats = lua.app_data_mut::<StateStats>().unwrap();
        stats.peak_memory_bytes = stats.peak_memory_bytes.max(memory_bytes);
        (
            stats.memory_limit,
            stats.peak_memory_bytes,
            stats.total_exec_ms as f32,
            stats.max_exec_ms as f32,
            stats.run_count,
            stats.sleep_count,
            stats.yield_count,
            stats.error_count,
        )
    };
    let (sleeping_threads, yielded_threads) = {
        let threads = lua.app_data_ref::<Threads>().unwrap();
        (
            threads.sleeps.len(),
            threads.yields.iter().filter(|t| t.is_some()).count(),
        )
    };
    vec![
        ("state", cfg.state_id.to_byond()?),
        ("isolated", cfg.isolated.to_byond()?),
        ("memory_bytes", memory_bytes.to_byond()?),
        ("peak_memory_bytes", peak_memory_bytes.to_byond()?),
        ("memory_limit", memory_limit.to_byond()?),
        ("total_exec_ms", total_exec_ms.to_byond()?),
        ("max_exec_ms", max_exec_ms.to_byond()?),
        ("run_count", run_count.to_byond()?),
        ("sleep_count", sleep_count.to_byond()?),
        ("yield_count", yield_count.to_byond()?),
        ("error_count", error_count.to_byond()?),
        ("sleeping_threads", sleeping_threads.to_byond()?),
        ("yielded_threads", yielded_threads.to_byond()?),
    ]
    .to_byond()
}

pub fn state_config(lua: &Lua) -> StateConfig {
    *lua.app_data_ref::<StateConfig>().unwrap()
}

pub static STATES: MainThread<RefCell<Vec<Option<Rc<Lua>>>>> =
    MainThread::new(RefCell::new(Vec::new()));

pub(crate) fn state_err(msg: String) -> ByondError {
    ByondError::Boxed(msg.into())
}

/// Create a new Luau state and return its handle.
///
/// When `isolate` is truthy, the `dm`, `list`, `pointer`, `package`, and `require`
/// globals are omitted, plain DM lists passed from DM are deep-copied into Lua tables,
/// datums matching a loaded object API are wrapped as limited proxies (other refs become
/// `nil`), a default 4 MiB memory limit is set, and Lua-to-DM table conversion is capped
/// in nesting depth and entry count.
#[byond_fn(name = "DREAMLUAU_NEW_STATE")]
pub fn new_state(
    /// if truthy, create a sandboxed state without direct DM or filesystem access
    isolate: Option<bool>,
) -> ByondResult<usize> {
    let isolated = isolate.unwrap_or(false);
    let new_state_index = STATES.with_borrow(|states| {
        states
            .iter()
            .position(Option::is_none)
            .unwrap_or(states.len())
    });

    let lua = Lua::new();
    lua.set_app_data(Threads::default());
    lua.set_app_data(ProcCache::default());
    lua.set_app_data(StateExecLimit::default());
    lua.set_app_data(LoadedObjectApis::default());
    lua.set_app_data(StateConfig {
        state_id: new_state_index as i32,
        isolated,
        max_conversion_depth: isolated.then_some(DEFAULT_ISOLATED_MAX_CONVERSION_DEPTH),
        max_conversion_entries: isolated.then_some(DEFAULT_ISOLATED_MAX_CONVERSION_ENTRIES),
    });
    lua.set_interrupt(limiting_interrupt);
    register_globals(&lua, new_state_index as i32, isolated)
        .and_then(|()| prepare_registry_functions(&lua))
        .and_then(|()| lua.sandbox(true))
        .map_err(ByondError::boxed)?;
    let compiler = if isolated {
        Compiler::new().set_mutable_globals(["_exec"])
    } else {
        Compiler::new().set_mutable_globals(["dm", "_exec", "package"])
    };
    lua.set_app_data(StateCompiler(compiler.clone()));
    lua.set_compiler(compiler);
    if isolated {
        lua.set_memory_limit(DEFAULT_ISOLATED_MEMORY_LIMIT)
            .map_err(ByondError::boxed)?;
    }
    lua.set_app_data(StateStats {
        memory_limit: if isolated {
            DEFAULT_ISOLATED_MEMORY_LIMIT
        } else {
            0
        },
        peak_memory_bytes: lua.used_memory(),
        total_exec_ms: 0.0,
        max_exec_ms: 0.0,
        run_count: 0,
        sleep_count: 0,
        yield_count: 0,
        error_count: 0,
    });

    STATES.with_borrow_mut(|states| {
        if new_state_index < states.len() {
            states[new_state_index] = Some(Rc::new(lua));
        } else {
            states.push(Some(Rc::new(lua)));
        }
    });
    Ok(new_state_index)
}

pub(crate) fn get_state(index: usize) -> ByondResult<Rc<Lua>> {
    STATES.with_borrow(|states| {
        states
            .get(index)
            .and_then(Option::as_ref)
            .cloned()
            .ok_or_else(|| state_err(format!("No state at index {index}")))
    })
}

/// Returns whether the state was created in isolated mode.
#[byond_fn(name = "DREAMLUAU_IS_ISOLATED")]
pub fn is_isolated(
    /// handle to the state
    state: usize,
) -> ByondResult<bool> {
    let lua = get_state(state)?;
    Ok(state_config(&lua).isolated)
}

/// Load and execute a Luau script in the state.
///
/// Returns an associative list with `"status"` (`"finished"`, `"sleep"`, `"yield"`,
/// or `"error"`), `"name"`, `"elapsed_ms"`, and status-specific fields (`"return_values"`,
/// `"variants"`, `"index"`, or `"message"`).
#[byond_fn(name = "DREAMLUAU_LOAD")]
pub fn load(
    /// handle to the state
    state: usize,
    /// Luau source code to execute
    code: String,
    /// chunk name shown in debug info and tracebacks
    name: Option<String>,
) -> ByondResult<ByondValue> {
    let lua = get_state(state)?;
    run::load(lua.as_ref(), code, name)
}

/// Compile Luau source to bytecode, returned as a base64 string, without running it.
///
/// Uses the state's compiler settings (optimization level, loaded constants), which end up
/// baked into the bytecode, so load the result into a state set up the same way.
#[byond_fn(name = "DREAMLUAU_COMPILE")]
pub fn compile(
    /// handle to the state
    state: usize,
    /// Luau source code to compile
    code: String,
) -> ByondResult<String> {
    let lua = get_state(state)?;
    let compiler = lua.app_data_ref::<StateCompiler>().unwrap().0.clone();
    let bytecode = compiler.compile(code).map_err(ByondError::boxed)?;
    Ok(STANDARD_NO_PAD.encode(bytecode))
}

/// Load and execute bytecode produced by `DREAMLUAU_COMPILE`, skipping the parse and compile.
///
/// Only pass strings returned by `DREAMLUAU_COMPILE` from the same dreamluau build. Luau does
/// not verify bytecode, so altered or hand-made input can crash Dream Daemon.
///
/// Returns the same associative list as `DREAMLUAU_LOAD`.
#[byond_fn(name = "DREAMLUAU_LOAD_BYTECODE")]
pub fn load_bytecode(
    /// handle to the state
    state: usize,
    /// base64 string returned by `DREAMLUAU_COMPILE`
    bytecode: String,
    /// chunk name shown in debug info and tracebacks
    name: Option<String>,
) -> ByondResult<ByondValue> {
    let lua = get_state(state)?;
    let mut buffer = bytecode.into_bytes();
    let bytecode = STANDARD_NO_PAD
        .decode_in_place(&mut buffer)
        .map_err(ByondError::boxed)?;
    run::load_bytecode(lua.as_ref(), bytecode, name)
}

/// Awaken the thread at the front of the state's sleeping thread queue.
#[byond_fn(name = "DREAMLUAU_AWAKEN")]
pub fn awaken(
    /// handle to the state
    state: usize,
) -> ByondResult<ByondValue> {
    let lua = get_state(state)?;
    run::awaken(lua.as_ref())
}

/// Resume a yielded thread in the state.
#[byond_fn(name = "DREAMLUAU_RESUME")]
pub fn resume(
    /// handle to the state
    state: usize,
    /// index of the thread in the state's yielded thread table
    index: usize,
    /// list of arguments returned by `coroutine.yield`
    arguments: Option<Vec<Value>>,
) -> ByondResult<ByondValue> {
    let lua = get_state(state)?;
    run::resume(lua.as_ref(), index, arguments.unwrap_or_default())
}

/// Call a function reachable from the state's global table.
#[byond_fn(name = "DREAMLUAU_CALL_FUNCTION")]
pub fn call_function(
    /// handle to the state
    state: usize,
    /// list of nested keys from `_G` to the target function
    function: Vec<Value>,
    /// list of arguments passed to the function
    arguments: Option<Vec<Value>>,
) -> ByondResult<ByondValue> {
    let lua = get_state(state)?;
    run::call(lua.as_ref(), function, arguments.unwrap_or_default())
}

/// Copy the state's global table into DM as `list("values" = ..., "variants" = ...)`.
#[byond_fn(name = "DREAMLUAU_GET_GLOBALS")]
pub fn get_globals(
    /// handle to the state
    state: usize,
) -> ByondResult<ByondValue> {
    let lua = get_state(state)?;
    let (values, variants) =
        safe_convert_from_table(lua.as_ref(), lua.globals()).map_err(ByondError::boxed)?;
    vec![("values", values.0), ("variants", variants.to_byond()?)].to_byond()
}

/// List all sleeping and yielded threads for the state as `list("yields" = ..., "sleeps" = ...)`.
#[byond_fn(name = "DREAMLUAU_LIST_THREADS")]
pub fn list_threads(
    /// handle to the state
    state: usize,
) -> ByondResult<ThreadList> {
    let lua = get_state(state)?;
    threads::list_threads(lua.as_ref())
}

/// Run full garbage collection cycles on the state to release unreachable userdata references.
#[byond_fn(name = "DREAMLUAU_COLLECT_GARBAGE")]
pub fn collect_garbage(
    /// handle to the state
    state: usize,
) -> ByondResult<()> {
    let lua = get_state(state)?;
    lua.gc_collect().map_err(ByondError::boxed)?;
    lua.gc_collect().map_err(ByondError::boxed)
}

/// Perform one incremental garbage collection step on the state.
///
/// Returns `TRUE` if this step completed a collection cycle, or `FALSE` if work remains.
/// Useful for spreading cleanup across game ticks without taking a full collection pause.
#[byond_fn(name = "DREAMLUAU_STEP_GARBAGE")]
pub fn step_garbage(
    /// handle to the state
    state: usize,
) -> ByondResult<bool> {
    let lua = get_state(state)?;
    lua.gc_step().map_err(ByondError::boxed)
}

/// Remove a yielded thread from the yield table without resuming it.
#[byond_fn(name = "DREAMLUAU_KILL_YIELDED_THREAD")]
pub fn kill_yielded_thread(
    /// handle to the state
    state: usize,
    /// index of the thread in the yield table
    thread: usize,
) -> ByondResult<()> {
    let lua = get_state(state)?;
    get_yielded_thread(lua.as_ref(), thread)
        .map(|_thread| ())
        .map_err(ByondError::boxed)
}

/// Remove a sleeping thread from the sleep queue without awakening it.
#[byond_fn(name = "DREAMLUAU_KILL_SLEEPING_THREAD")]
pub fn kill_sleeping_thread(
    /// handle to the state
    state: usize,
    /// index of the thread in the sleep queue
    thread: usize,
) -> ByondResult<()> {
    let lua = get_state(state)?;
    remove_sleeping_thread(lua.as_ref(), thread)
        .map(|_thread| ())
        .map_err(ByondError::boxed)
}

/// Removes all app data that holds strong references back into the Lua state.
///
/// The app data container lives inside the Lua registry, so any app data holding
/// strong `mlua` handles creates a reference cycle that keeps the state alive.
fn nuke_app_data(lua: &Lua) {
    lua.remove_app_data::<Threads>();
    lua.remove_app_data::<ProcCache>();
}

/// Destroy a state and free its handle for reuse.
#[byond_fn(name = "DREAMLUAU_KILL_STATE")]
pub fn kill_state(
    /// handle to the state
    state: usize,
) -> ByondResult<()> {
    let mut rc = STATES.with_borrow_mut(|states| {
        let Some(slot) = states.get_mut(state) else {
            return Err(state_err(format!("No state at index {state}")));
        };
        let Some(rc) = slot.as_ref() else {
            return Err(state_err(format!("No state at index {state}")));
        };
        if Rc::strong_count(rc) != 1 {
            return Err(state_err(format!("State at index {state} is still in use")));
        }
        Ok(slot.take().unwrap())
    })?;
    let lua = Rc::get_mut(&mut rc).unwrap();
    nuke_app_data(lua);
    drop(rc);
    Ok(())
}

/// Disassociate ref-counted DM objects from cached userdata across all Luau states.
///
/// Call this before hard-deleting DM objects that may still be referenced from Luau.
#[byond_fn(name = "DREAMLUAU_CLEAR_REF_USERDATA")]
pub fn clear_ref_userdata(
    /// list of DM objects to clear from userdata caches
    refs: Vec<UserdataCacheKey>,
) -> ByondResult<()> {
    if refs.is_empty() {
        return Ok(());
    }
    STATES.with_borrow(|states| {
        states
            .iter()
            .filter_map(|opt| opt.as_deref())
            .try_for_each(|lua| drop_cached_userdata_batch(&refs, lua))
            .map_err(ByondError::boxed)
    })
}

/// Set a per-state execution limit override, in milliseconds.
#[byond_fn(name = "DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS")]
pub fn set_state_execution_limit_millis(
    /// handle to the state
    state: usize,
    /// execution limit in milliseconds
    limit: u32,
) -> ByondResult<()> {
    let lua = get_state(state)?;
    set_state_execution_limit(&lua, Some(Duration::from_millis(limit as u64)));
    Ok(())
}

/// Set a per-state execution limit override, in seconds.
#[byond_fn(name = "DREAMLUAU_SET_STATE_EXECUTION_LIMIT_SECS")]
pub fn set_state_execution_limit_secs(
    /// handle to the state
    state: usize,
    /// execution limit in seconds
    limit: f32,
) -> ByondResult<()> {
    let limit = Duration::try_from_secs_f32(limit).map_err(ByondError::boxed)?;
    let lua = get_state(state)?;
    set_state_execution_limit(&lua, Some(limit));
    Ok(())
}

/// Clear a state's execution limit override, falling back to the global limit.
#[byond_fn(name = "DREAMLUAU_CLEAR_STATE_EXECUTION_LIMIT")]
pub fn clear_state_execution_limit(
    /// handle to the state
    state: usize,
) -> ByondResult<()> {
    let lua = get_state(state)?;
    set_state_execution_limit(&lua, None);
    Ok(())
}

/// Enable or disable preemptive yielding when a state hits its execution limit.
///
/// When enabled, hitting the execution limit pauses the thread and queues it as a sleeping
/// thread (`"status" = "sleep"`) to be resumed with `DREAMLUAU_AWAKEN` on a later tick,
/// instead of terminating with an error. Non-yieldable C-call/metamethod frames still abort
/// with an error after a short grace window so Dream Daemon cannot hang.
#[byond_fn(name = "DREAMLUAU_SET_STATE_PREEMPTIVE")]
pub fn set_state_preemptive(
    /// handle to the state
    state: usize,
    /// if truthy, preemptively yield instead of erroring at the execution limit
    enabled: bool,
) -> ByondResult<()> {
    let lua = get_state(state)?;
    set_state_preemptive_yielding(&lua, enabled);
    Ok(())
}

/// Set a state's memory limit in bytes. Pass 0 to remove the limit.
#[byond_fn(name = "DREAMLUAU_SET_STATE_MEMORY_LIMIT")]
pub fn set_state_memory_limit(
    /// handle to the state
    state: usize,
    /// maximum memory in bytes (0 for unlimited)
    limit: usize,
) -> ByondResult<()> {
    let lua = get_state(state)?;
    lua.set_memory_limit(limit).map_err(ByondError::boxed)?;
    lua.app_data_mut::<StateStats>().unwrap().memory_limit = limit;
    Ok(())
}

/// Clear a state's memory limit, allowing unbounded allocation.
#[byond_fn(name = "DREAMLUAU_CLEAR_STATE_MEMORY_LIMIT")]
pub fn clear_state_memory_limit(
    /// handle to the state
    state: usize,
) -> ByondResult<()> {
    let lua = get_state(state)?;
    lua.set_memory_limit(0).map_err(ByondError::boxed)?;
    lua.app_data_mut::<StateStats>().unwrap().memory_limit = 0;
    Ok(())
}

/// Return the memory currently used by a state, in bytes.
#[byond_fn(name = "DREAMLUAU_GET_STATE_MEMORY_USAGE")]
pub fn get_state_memory_usage(
    /// handle to the state
    state: usize,
) -> ByondResult<usize> {
    let lua = get_state(state)?;
    Ok(lua.used_memory())
}

/// Return memory, execution time, and thread statistics for a state.
///
/// Returns an associative list with `"state"`, `"isolated"`, `"memory_bytes"`,
/// `"peak_memory_bytes"`, `"memory_limit"`, `"total_exec_ms"`, `"max_exec_ms"`,
/// `"run_count"`, `"sleep_count"`, `"yield_count"`, `"error_count"`,
/// `"sleeping_threads"`, and `"yielded_threads"`.
#[byond_fn(name = "DREAMLUAU_GET_STATE_STATS")]
pub fn get_state_stats(
    /// handle to the state
    state: usize,
) -> ByondResult<ByondValue> {
    let lua = get_state(state)?;
    state_stats_to_byond(&lua)
}

/// Return memory, execution time, and thread statistics for every live state.
#[byond_fn(name = "DREAMLUAU_GET_ALL_STATS")]
pub fn get_all_stats() -> ByondResult<Vec<ByondValue>> {
    let live: Vec<Rc<Lua>> = STATES.with_borrow(|states| {
        states
            .iter()
            .filter_map(|slot| slot.as_ref().cloned())
            .collect()
    });
    live.iter().map(|lua| state_stats_to_byond(lua)).collect()
}

/// Reset cumulative execution counters and peak memory tracking for a state.
#[byond_fn(name = "DREAMLUAU_RESET_STATE_STATS")]
pub fn reset_state_stats(
    /// handle to the state
    state: usize,
) -> ByondResult<()> {
    let lua = get_state(state)?;
    let used = lua.used_memory();
    let mut stats = lua.app_data_mut::<StateStats>().unwrap();
    stats.peak_memory_bytes = used;
    stats.total_exec_ms = 0.0;
    stats.max_exec_ms = 0.0;
    stats.run_count = 0;
    stats.sleep_count = 0;
    stats.yield_count = 0;
    stats.error_count = 0;
    Ok(())
}

/// Set a state's Luau compiler optimization level for subsequently loaded chunks (`0`, `1`, or `2`).
///
/// - `0`: no optimizations (fastest compile time, exact line/frame info)
/// - `1`: baseline optimizations without hurting debuggability (default)
/// - `2`: aggressive optimizations including function inlining and loop unrolling
#[byond_fn(name = "DREAMLUAU_SET_STATE_OPTIMIZATION_LEVEL")]
pub fn set_state_optimization_level(
    /// handle to the state
    state: usize,
    /// optimization level (0, 1, or 2)
    level: u8,
) -> ByondResult<()> {
    if level > 2 {
        return Err(state_err(format!(
            "optimization level must be 0, 1, or 2, got {level}"
        )));
    }
    let lua = get_state(state)?;
    let updated = {
        let mut compiler_state = lua.app_data_mut::<StateCompiler>().unwrap();
        let compiler = compiler_state.0.clone().set_optimization_level(level);
        compiler_state.0 = compiler.clone();
        compiler
    };
    lua.set_compiler(updated);
    Ok(())
}
