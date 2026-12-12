use super::{
    exec_limit::{decrement_call_depth, increment_call_depth},
    record_run_stats,
    sleep::take_sleep_flag,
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
    chunk::ChunkMode, prelude::LuaValue, thread::ThreadStatus, Function, IntoLuaMulti, Lua,
    Variadic,
};
use std::time::Instant;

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

pub fn run_thread<A: IntoLuaMulti>(
    lua: &Lua,
    thread: NamedThread,
    args: A,
) -> ByondResult<ByondValue> {
    let name = thread.name.clone();
    push_traceback_func(lua, &thread.thread).map_err(ByondError::boxed)?;
    push_usr();
    take_sleep_flag();
    increment_call_depth();
    let call_start = Instant::now();
    let result = thread.thread.resume::<Variadic<LuaValue>>(args);
    let elapsed_ms_f64 = call_start.elapsed().as_secs_f64() * 1000.0;
    let elapsed_ms = elapsed_ms_f64 as f32;
    decrement_call_depth();
    pop_usr();
    pop_traceback_func();
    let (outcome, mut output) = match result {
        Ok(return_values) => {
            let (outcome, header) = match thread.thread.status() {
                ThreadStatus::Finished => {
                    take_sleep_flag();
                    (
                        RunOutcome::Finished,
                        vec![("status", ByondValue::new_string("finished"))],
                    )
                }
                ThreadStatus::Resumable => {
                    match push_yielded_thread(lua, thread).map_err(ByondError::boxed)? {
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
        Err(e) => {
            take_sleep_flag();
            (
                RunOutcome::Error,
                vec![
                    ("status", ByondValue::new_string("error")),
                    ("message", ByondValue::new_string_owned(e.to_string())),
                ],
            )
        }
    };
    record_run_stats(lua, elapsed_ms_f64, outcome);
    output.push(("name", ByondValue::new_string_owned(name)));
    output.push(("elapsed_ms", elapsed_ms.to_byond()?));
    output.to_byond()
}

pub fn load(lua: &Lua, code: String, name: Option<String>) -> ByondResult<ByondValue> {
    let name = name.unwrap_or_else(|| "input".into());
    let func = lua
        .load(code)
        .set_name(&name)
        .set_mode(ChunkMode::Text)
        .into_function()
        .map_err(ByondError::boxed)?;
    run_main_chunk(lua, func, name)
}

pub fn load_bytecode(lua: &Lua, bytecode: &[u8], name: Option<String>) -> ByondResult<ByondValue> {
    let name = name.unwrap_or_else(|| "input".into());
    let func = lua
        .load(bytecode)
        .set_name(&name)
        .set_mode(ChunkMode::Binary)
        .into_function()
        .map_err(ByondError::boxed)?;
    run_main_chunk(lua, func, name)
}

fn run_main_chunk(lua: &Lua, func: Function, name: String) -> ByondResult<ByondValue> {
    let main_chunk = func.to_pointer();
    let thread = lua.create_thread(func).map_err(ByondError::boxed)?;
    insert_main_chunk(main_chunk);
    run_thread(
        lua,
        NamedThread {
            name,
            thread,
            main_chunk: Some(main_chunk),
        },
        (),
    )
}

pub fn awaken(lua: &Lua) -> ByondResult<ByondValue> {
    let thread = pop_front_sleeping_thread(lua).map_err(ByondError::boxed)?;
    run_thread(lua, thread, ())
}

pub fn resume(lua: &Lua, index: usize, args: Vec<Value>) -> ByondResult<ByondValue> {
    let thread = get_yielded_thread(lua, index).map_err(ByondError::boxed)?;
    run_thread(lua, thread, Variadic::from_iter(args))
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
    run_thread(
        lua,
        NamedThread {
            name,
            thread,
            main_chunk: None,
        },
        Variadic::from_iter(args),
    )
}
