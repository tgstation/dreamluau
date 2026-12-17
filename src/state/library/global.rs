use super::{dm, exec, finalize_readonly, list, package, pointer, table_hash::table_hash};
use crate::{
    state::{
        exec_limit::check_load_limits,
        sleep::{coroutine_isyieldable, coroutine_yield, sleep},
    },
    value::{ByondObject, LimitedObject, Value},
    wrappers::{print, warn},
};
use mlua::{
    chunk::ChunkMode,
    prelude::{LuaResult, LuaValue},
    Lua, Table, Variadic,
};

fn is_true(_: &Lua, value: LuaValue) -> LuaResult<bool> {
    Ok(match value {
        LuaValue::Nil => false,
        LuaValue::Boolean(b) => b,
        LuaValue::Integer(i) => i != 0,
        LuaValue::Number(n) => (n as f32) != 0.0,
        LuaValue::String(s) => !s.as_bytes().is_empty(),
        LuaValue::UserData(ud) => {
            if let Ok(obj) = ud.borrow::<ByondObject>() {
                obj.0.is_true()
            } else if let Ok(obj) = ud.borrow::<LimitedObject>() {
                obj.value.is_true()
            } else {
                false
            }
        }
        _ => true,
    })
}

pub fn register_globals(lua: &Lua, state_id: i32, isolated: bool) -> LuaResult<()> {
    let globals = lua.globals();
    globals.raw_set(
        "loadstring",
        lua.create_function(|lua, code: String| {
            let function = lua
                .load(if code.is_empty() { " ".into() } else { code })
                .set_name("=(loadstring)")
                .set_mode(ChunkMode::Text)
                .into_function()?;
            // Luau swallows import errors. Only a pause can wait for the next VM check.
            check_load_limits(lua)?;
            Ok(function)
        })?,
    )?;
    globals.raw_set("is_true", lua.create_function(is_true)?)?;
    globals.raw_set("sleep", unsafe { lua.create_c_function(sleep) }?)?;
    let coroutine = globals.raw_get::<Table>("coroutine")?;
    coroutine.raw_set("yield", unsafe { lua.create_c_function(coroutine_yield) }?)?;
    coroutine.raw_set("isyieldable", unsafe {
        lua.create_c_function(coroutine_isyieldable)
    }?)?;
    globals.raw_set(
        "print",
        lua.create_function(move |_, args: Variadic<Value>| print(state_id, args))?,
    )?;
    globals.raw_set(
        "warn",
        lua.create_function(move |_, args: Variadic<Value>| warn(state_id, args))?,
    )?;
    globals.raw_set("_exec", exec::register(lua)?)?;
    globals.raw_set("_state_id", state_id)?;
    globals.raw_set("table_hash", lua.create_function(table_hash)?)?;
    if isolated {
        globals.raw_remove("require")?; // get rid of Luau's filesystem FsRequirer
    } else {
        globals.raw_set("package", package::register(lua)?)?;
        globals.raw_set("require", lua.create_function(package::require)?)?;
        globals.raw_set("dm", dm::register(lua)?)?;
        globals.raw_set("list", list::register(lua)?)?;
        globals.raw_set("pointer", pointer::register(lua)?)?;
    }
    finalize_readonly(lua, &globals, None)
}
