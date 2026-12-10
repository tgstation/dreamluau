use super::finalize_readonly;
use crate::{
    types::type_name_for_obj,
    value::{with_value, ByondObject, Value},
};
use meowtonin::ByondValueType;
use mlua::{
    prelude::{LuaError, LuaResult, LuaValue},
    ExternalResult, IntoLua, Lua, Table,
};

fn read(lua: &Lua, value: LuaValue) -> LuaResult<Value> {
    with_value(lua, value, |value| {
        if value.get_type() == ByondValueType::Pointer {
            value.read_pointer::<Value>().into_lua_err()
        } else {
            Err(LuaError::external(format!(
                "expected pointer, got {}",
                type_name_for_obj(value)
            )))
        }
    })
}

fn write(lua: &Lua, (pointer, value): (LuaValue, LuaValue)) -> LuaResult<()> {
    with_value(lua, pointer, |pointer| {
        if pointer.get_type() == ByondValueType::Pointer {
            with_value(lua, value, |value| {
                pointer.write_pointer(value).into_lua_err()
            })
        } else {
            Err(LuaError::external(format!(
                "expected pointer, got {}",
                type_name_for_obj(pointer)
            )))
        }
    })
}

fn unwrap(lua: &Lua, value: LuaValue) -> LuaResult<LuaValue> {
    if let LuaValue::UserData(ref ud) = value {
        if let Ok(obj) = ud.borrow::<ByondObject>() {
            if obj.0.get_type() == ByondValueType::Pointer {
                return obj.0.read_pointer::<Value>().into_lua_err()?.into_lua(lua);
            }
        }
    }
    Ok(value)
}

pub fn register(lua: &Lua) -> LuaResult<Table> {
    let table = lua.create_table_with_capacity(0, 3)?;
    table.raw_set("read", lua.create_function(read)?)?;
    table.raw_set("write", lua.create_function(write)?)?;
    table.raw_set("unwrap", lua.create_function(unwrap)?)?;
    finalize_readonly(lua, &table, None)?;
    Ok(table)
}
