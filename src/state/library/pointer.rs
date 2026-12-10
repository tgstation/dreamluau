use std::collections::HashMap;

use crate::{
    traits::AsPrintedExternalResult,
    types::type_name_for_obj,
    value::{with_value, ByondObject, Value},
};

use super::LuaModule;

use meowtonin::ByondValueType;
use mlua::{
    prelude::{LuaError, LuaResult, LuaValue},
    IntoLua, Lua,
};

/// Unit struct for reading/writing DM pointers
pub struct PointerModule;

impl PointerModule {
    fn read(lua: &Lua, value: LuaValue) -> LuaResult<Value> {
        with_value(lua, value, |value| {
            if value.get_type() == ByondValueType::Pointer {
                value.read_pointer::<Value>().into_printed_external()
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
                    pointer.write_pointer(value).into_printed_external()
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
                    return obj
                        .0
                        .read_pointer::<Value>()
                        .into_printed_external()?
                        .into_lua(lua);
                }
            }
        }
        Ok(value)
    }
}

impl LuaModule for PointerModule {
    fn create_items(&self, lua: &Lua) -> LuaResult<Vec<(&str, LuaValue)>> {
        let read = lua.create_function(Self::read)?.into_lua(lua)?;
        let write = lua.create_function(Self::write)?.into_lua(lua)?;
        let unwrap = lua.create_function(Self::unwrap)?.into_lua(lua)?;
        Ok(vec![("read", read), ("write", write), ("unwrap", unwrap)])
    }

    fn create_metamethods(&self, _: &Lua) -> LuaResult<HashMap<&'static str, LuaValue>> {
        Ok(HashMap::from([("__metatable", LuaValue::Boolean(false))]))
    }
}
