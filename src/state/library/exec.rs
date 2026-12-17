use super::finalize_readonly;
use crate::state::{
    exec_limit::{
        get_execution_limit, get_execution_time, get_state_execution_limit, get_step_budget,
        get_steps_used, get_tick_remaining_millis,
    },
    threads::next_yield_index,
};
use mlua::{
    prelude::{LuaError, LuaResult, LuaValue},
    IntoLua, Lua, Table,
};

fn exec_limit(lua: &Lua) -> LuaResult<LuaValue> {
    let Some(limit) = get_state_execution_limit(lua).or_else(get_execution_limit) else {
        return Ok(LuaValue::Nil);
    };
    let millis = i32::try_from(limit.as_millis()).map_err(LuaError::external)?;
    millis.into_lua(lua)
}

fn exec_time(lua: &Lua) -> LuaResult<LuaValue> {
    let Some(elapsed) = get_execution_time() else {
        return Ok(LuaValue::Nil);
    };
    let millis = i32::try_from(elapsed).map_err(LuaError::external)?;
    millis.into_lua(lua)
}

fn exec_step_budget(lua: &Lua) -> LuaResult<LuaValue> {
    get_step_budget(lua).into_lua(lua)
}

fn exec_steps_used(lua: &Lua) -> LuaResult<LuaValue> {
    get_steps_used(lua).map(|steps| steps as f64).into_lua(lua)
}

fn exec_tick_remaining(lua: &Lua) -> LuaResult<LuaValue> {
    let Some(remaining) = get_tick_remaining_millis() else {
        return Ok(LuaValue::Nil);
    };
    let millis = i32::try_from(remaining).map_err(LuaError::external)?;
    millis.into_lua(lua)
}

/// Volatile fields related to script execution.
///
/// Exposed under `_exec` because Luau's `mutableGlobals` compiler option only
/// marks subfields of a table mutable, not standalone globals.
pub fn register(lua: &Lua) -> LuaResult<Table> {
    let table = lua.create_table()?;
    let index = lua.create_function(|lua, (_, key): (Table, LuaValue)| {
        let LuaValue::String(ref s) = key else {
            return Ok(LuaValue::Nil);
        };
        match &*s.as_bytes() {
            b"next_yield_index" => next_yield_index(lua),
            b"limit" => exec_limit(lua),
            b"time" => exec_time(lua),
            b"tick_remaining" => exec_tick_remaining(lua),
            b"step_budget" => exec_step_budget(lua),
            b"steps_used" => exec_steps_used(lua),
            _ => Ok(LuaValue::Nil),
        }
    })?;
    finalize_readonly(lua, &table, Some(index))?;
    Ok(table)
}
