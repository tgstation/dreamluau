use super::{finalize_readonly, global_procs};
use crate::{
    state::usr::peek_usr,
    value::{ByondObject, Value},
    wrappers::{wrapped_new, wrapped_read_var},
};
use meowtonin::{byond, ByondValue};
use mlua::{
    prelude::{Lua, LuaResult, LuaValue},
    ExternalResult, IntoLua, Table, Variadic,
};

fn dm_new(_: &Lua, (type_, args): (String, Variadic<Value>)) -> LuaResult<Value> {
    wrapped_new(type_, args.into_iter().collect()).into_lua_err()
}

fn is_valid_ref(_: &Lua, value: LuaValue) -> LuaResult<bool> {
    Ok(match value {
        LuaValue::UserData(ud) => ud
            .borrow::<ByondObject>()
            .ok()
            .map(|obj| {
                let mut raw = obj.0 .0;
                unsafe { byond().Byond_TestRef(&mut raw) }
            })
            .unwrap_or(false),
        _ => false,
    })
}

fn get_var(_: &Lua, (Value(ref src), var): (Value, String)) -> LuaResult<Value> {
    wrapped_read_var(src, var).into_lua_err()
}

pub fn register(lua: &Lua) -> LuaResult<Table> {
    let table = lua.create_table_with_capacity(0, 6)?;
    table.raw_set("world", Value(ByondValue::world().clone()))?;
    table.raw_set("global_vars", Value(ByondValue::global().clone()))?;
    table.raw_set("global_procs", global_procs::register(lua)?)?;
    table.raw_set("get_var", lua.create_function(get_var)?)?;
    table.raw_set("new", lua.create_function(dm_new)?)?;
    table.raw_set("is_valid_ref", lua.create_function(is_valid_ref)?)?;

    let index = lua.create_function(|lua, (_, key): (Table, LuaValue)| {
        if let LuaValue::String(ref s) = key {
            if s.as_bytes() == b"usr" {
                return peek_usr().map(Value).into_lua(lua);
            }
        }
        Ok(LuaValue::Nil)
    })?;
    finalize_readonly(lua, &table, Some(index))?;
    Ok(table)
}
