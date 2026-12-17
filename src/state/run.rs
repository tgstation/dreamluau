use super::{
    exec_limit::{
        check_load_limits, check_resume_limits, decrement_call_depth, forbids_yield,
        get_steps_used, increment_call_depth,
    },
    record_run_stats,
    sleep::{host_is_sleeping, replace_host_thread, HostThread},
    threads::{get_yielded_thread, pop_front_sleeping_thread, push_yielded_thread, NamedThread},
    usr::{pop_usr, push_usr},
    util::{
        entrypoint::insert_main_chunk,
        traceback::{pop_traceback_func, push_traceback_func},
    },
    RunOutcome,
};
use crate::value::{
    safe_convert_lua_value_with_budget, ConversionBudget, ConversionVariant, Value,
};
use meowtonin::{ByondError, ByondResult, ByondValue, ToByond};
use mlua::{
    chunk::ChunkMode,
    prelude::{LuaError, LuaResult, LuaValue},
    thread::ThreadStatus,
    IntoLuaMulti, Lua, MultiValue, Variadic,
};
use std::{mem, time::Instant};

pub fn process_return_values(
    lua: &Lua,
    return_values: Variadic<LuaValue>,
) -> ByondResult<Vec<(&'static str, ByondValue)>> {
    let mut budget = ConversionBudget::for_lua(lua);
    let (values, variants): (Vec<Value>, Vec<ConversionVariant>) = return_values
        .into_iter()
        .map(|value| safe_convert_lua_value_with_budget(lua, value, &mut budget))
        .unzip();
    Ok(vec![
        ("return_values", values.to_byond()?),
        ("variants", variants.to_byond()?),
    ])
}

// mlua can resume a Rust callback panic here. DM can catch it and run another script.
struct RunGuard<'a> {
    lua: &'a Lua,
    start: Instant,
    steps_before: u64,
    previous_host: HostThread,
}

impl<'a> RunGuard<'a> {
    fn enter(lua: &'a Lua) -> Self {
        // An import callback must never park a surrounding run's host thread.
        let previous_host = replace_host_thread(HostThread {
            thread: std::ptr::null_mut(),
            forbid_yield: forbids_yield(lua),
            sleeping: false,
        });
        push_usr();
        let start = Instant::now();
        increment_call_depth(lua, start);
        Self {
            lua,
            start,
            steps_before: get_steps_used(lua).unwrap_or(0),
            previous_host,
        }
    }

    fn resume_with_args(
        self,
        mut thread: NamedThread,
        args: Vec<Value>,
    ) -> ByondResult<ByondValue> {
        // Copy isolated lists now and keep object refs in the userdata cache while asleep.
        thread.pending_args = match Variadic::from(args).into_lua_multi(self.lua) {
            Ok(args) => args,
            Err(error) => return finish_run(self, thread, Err(error), false),
        };
        self.resume(thread)
    }

    fn resume(self, mut thread: NamedThread) -> ByondResult<ByondValue> {
        match check_resume_limits(self.lua) {
            Ok(false) => {}
            // Luau can resume or close a thread while DM still has it queued.
            Ok(true) if !thread.thread.is_resumable() => {
                return finish_run(self, thread, Err(LuaError::CoroutineUnresumable), false);
            }
            Ok(true) => return finish_run(self, thread, Ok(Variadic::new()), true),
            Err(error) => return finish_run(self, thread, Err(error), false),
        }

        struct TracebackGuard;

        impl Drop for TracebackGuard {
            fn drop(&mut self) {
                pop_traceback_func();
            }
        }

        push_traceback_func(self.lua, &thread.thread).map_err(ByondError::boxed)?;
        let traceback = TracebackGuard;
        replace_host_thread(HostThread {
            thread: thread.thread.state(),
            forbid_yield: forbids_yield(self.lua),
            sleeping: false,
        });
        let args = mem::take(&mut thread.pending_args);
        let result = thread.thread.resume::<Variadic<LuaValue>>(args);
        drop(traceback);
        finish_run(self, thread, result, host_is_sleeping())
    }
}

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        replace_host_thread(self.previous_host);
        decrement_call_depth(self.lua);
        pop_usr();
    }
}

fn finish_run(
    guard: RunGuard<'_>,
    thread: NamedThread,
    result: LuaResult<Variadic<LuaValue>>,
    sleeping: bool,
) -> ByondResult<ByondValue> {
    let lua = guard.lua;
    let elapsed_ms_f64 = guard.start.elapsed().as_secs_f64() * 1000.0;
    let elapsed_ms = elapsed_ms_f64 as f32;
    let steps = get_steps_used(lua).unwrap_or(0) - guard.steps_before;
    drop(guard);
    let name = thread.name.clone();
    let (outcome, mut output) = match result {
        Ok(return_values) => {
            let (outcome, header) = match thread.thread.status() {
                ThreadStatus::Finished => (
                    RunOutcome::Finished,
                    vec![("status", ByondValue::new_string("finished"))],
                ),
                ThreadStatus::Resumable => {
                    match push_yielded_thread(lua, thread, sleeping).map_err(ByondError::boxed)? {
                        Some(index) => (
                            RunOutcome::Yield,
                            vec![
                                ("status", ByondValue::new_string("yield")),
                                ("index", index.to_byond()?),
                            ],
                        ),
                        None => (
                            RunOutcome::Sleep,
                            vec![("status", ByondValue::new_string("sleep"))],
                        ),
                    }
                }
                ThreadStatus::Running | ThreadStatus::Normal => {
                    unreachable!("Lua thread should not be running or normal after resume returns.")
                }
                ThreadStatus::Error => unreachable!(
                    "Lua threads that raise an error during execution should not return Ok from resume."
                ),
            };
            (
                outcome,
                header
                    .into_iter()
                    .chain(process_return_values(lua, return_values)?)
                    .collect(),
            )
        }
        Err(e) => (
            RunOutcome::Error,
            vec![
                ("status", ByondValue::new_string("error")),
                ("message", ByondValue::new_string_owned(e.to_string())),
            ],
        ),
    };
    record_run_stats(lua, elapsed_ms_f64, steps, outcome);
    output.push(("name", ByondValue::new_string_owned(name)));
    output.push(("elapsed_ms", elapsed_ms.to_byond()?));
    // f32 on purpose: u64::to_byond refuses anything past 2^24
    output.push(("steps", (steps as f32).to_byond()?));
    output.to_byond()
}

pub fn load(lua: &Lua, code: String, name: Option<String>) -> ByondResult<ByondValue> {
    run_main_chunk(lua, code.as_bytes(), ChunkMode::Text, name)
}

pub fn load_bytecode(lua: &Lua, bytecode: &[u8], name: Option<String>) -> ByondResult<ByondValue> {
    run_main_chunk(lua, bytecode, ChunkMode::Binary, name)
}

fn run_main_chunk(
    lua: &Lua,
    code: &[u8],
    mode: ChunkMode,
    name: Option<String>,
) -> ByondResult<ByondValue> {
    let name = name.unwrap_or_else(|| "input".into());
    let guard = RunGuard::enter(lua);
    let func = lua
        .load(code)
        .set_name(&name)
        .set_mode(mode)
        .into_function()
        .map_err(ByondError::boxed)?;
    let main_chunk = func.to_pointer();
    let thread = lua.create_thread(func).map_err(ByondError::boxed)?;
    insert_main_chunk(main_chunk);
    let thread = NamedThread {
        name,
        thread,
        main_chunk: Some(main_chunk),
        pending_args: MultiValue::new(),
    };
    if let Err(error) = check_load_limits(lua) {
        return finish_run(guard, thread, Err(error), false);
    }
    guard.resume(thread)
}

pub fn awaken(lua: &Lua) -> ByondResult<ByondValue> {
    let thread = pop_front_sleeping_thread(lua).map_err(ByondError::boxed)?;
    RunGuard::enter(lua).resume(thread)
}

pub fn resume(lua: &Lua, index: usize, args: Vec<Value>) -> ByondResult<ByondValue> {
    let thread = get_yielded_thread(lua, index).map_err(ByondError::boxed)?;
    RunGuard::enter(lua).resume_with_args(thread, args)
}

pub fn call(lua: &Lua, path: Vec<Value>, args: Vec<Value>) -> ByondResult<ByondValue> {
    let path_len = path.len();
    let mut parts = path.into_iter();
    let Some(last) = parts.next_back() else {
        return Err(ByondError::Boxed("function path cannot be empty".into()));
    };
    let mut table = lua.globals();
    for (index, part) in parts.enumerate() {
        match table.raw_get(part).map_err(ByondError::boxed)? {
            LuaValue::Table(t) => table = t,
            otherwise => {
                return Err(ByondError::Boxed(
                    format!(
                        "invalid function path element at index {}: expected table, got {}",
                        index + 1,
                        otherwise.type_name()
                    )
                    .into(),
                ));
            }
        }
    }
    let func = match table.raw_get(last).map_err(ByondError::boxed)? {
        LuaValue::Function(f) => f,
        otherwise => {
            return Err(ByondError::Boxed(
                format!(
                    "invalid function path element at index {path_len}: expected function, got {}",
                    otherwise.type_name()
                )
                .into(),
            ));
        }
    };
    let name = func
        .info()
        .name
        .unwrap_or_else(|| format!("Function: {:p}", func.to_pointer()));
    let thread = lua.create_thread(func).map_err(ByondError::boxed)?;
    RunGuard::enter(lua).resume_with_args(
        NamedThread {
            name,
            thread,
            main_chunk: None,
            pending_args: MultiValue::new(),
        },
        args,
    )
}

#[cfg(test)]
mod tests {
    use super::load;
    use crate::state::{
        exec_limit::{
            get_execution_time, get_steps_used, store_state_forbid_yield, StateExecLimit,
        },
        util::prepare_registry_functions,
    };
    use mlua::{prelude::LuaResult, Lua};
    use std::panic::{catch_unwind, AssertUnwindSafe};

    #[test]
    fn callback_panic_ends_run() {
        let lua = Lua::new();
        lua.set_app_data(StateExecLimit::default());
        prepare_registry_functions(&lua).unwrap();
        let callback = lua
            .create_function(|_, ()| -> LuaResult<()> { panic!("callback failed") })
            .unwrap();
        lua.globals().raw_set("callback", callback).unwrap();
        store_state_forbid_yield(&lua, true).unwrap();

        let panic = catch_unwind(AssertUnwindSafe(|| {
            let _ = load(&lua, "callback()".into(), None);
        }))
        .unwrap_err();
        assert_eq!(panic.downcast_ref::<&str>(), Some(&"callback failed"));
        assert_eq!(get_steps_used(&lua), None);
        store_state_forbid_yield(&lua, false).unwrap();
        assert_eq!(get_execution_time(), None);
    }
}
