use std::collections::HashMap;

use meowtonin::{byond, ByondValue};
use mlua::{
    prelude::{Lua, LuaResult, LuaValue},
    IntoLua, Variadic,
};

use crate::{
    state::usr::peek_usr,
    traits::AsPrintedExternalResult,
    value::{ByondObject, Value},
    wrappers::{wrapped_new, wrapped_read_var},
};

use super::{global_procs::GlobalProcsModule, LuaModule, MetafieldItems};

/// Unit struct implementing basic dm-related values and operations
pub struct DmModule;

impl DmModule {
    #[allow(clippy::new_ret_no_self)] // It's called new because it makes a new DM value.
    fn new(_: &Lua, (type_, args): (String, Variadic<Value>)) -> LuaResult<Value> {
        wrapped_new(type_, args.into_iter().collect()).into_printed_external()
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

    fn usr(lua: &Lua) -> LuaResult<LuaValue> {
        peek_usr().map(Value).into_lua(lua)
    }

    fn get_var(_: &Lua, (Value(ref src), var): (Value, String)) -> LuaResult<Value> {
        wrapped_read_var(src, var).into_printed_external()
    }
}

impl LuaModule for DmModule {
    fn create_items(&self, lua: &Lua) -> LuaResult<Vec<(&str, LuaValue)>> {
        Ok(vec![
            ("world", Value(ByondValue::world().clone()).into_lua(lua)?),
            (
                "global_vars",
                Value(ByondValue::global().clone()).into_lua(lua)?,
            ),
            (
                "global_procs",
                (&GlobalProcsModule as &dyn LuaModule).into_lua(lua)?,
            ),
            (
                "get_var",
                lua.create_function(Self::get_var)?.into_lua(lua)?,
            ),
            ("new", lua.create_function(Self::new)?.into_lua(lua)?),
            (
                "is_valid_ref",
                lua.create_function(Self::is_valid_ref)?.into_lua(lua)?,
            ),
        ])
    }

    fn create_metamethods(&self, _: &Lua) -> LuaResult<HashMap<&'static str, LuaValue>> {
        Ok(HashMap::from([("__metatable", LuaValue::Boolean(false))]))
    }

    fn create_metafield_items(&self) -> Option<MetafieldItems> {
        Some(vec![("usr".into(), Box::new(Self::usr))])
    }
}
