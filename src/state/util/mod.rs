use self::traceback::dm_traceback;
use crate::value::create_list_iter_fn;
use mlua::{prelude::LuaResult, Lua};

pub mod entrypoint;
pub mod traceback;

pub fn prepare_registry_functions(lua: &Lua) -> LuaResult<()> {
    lua.set_named_registry_value("dm_traceback", unsafe {
        lua.create_c_function(dm_traceback)
    }?)?;
    lua.set_named_registry_value("list_iter", create_list_iter_fn(lua)?)
}
