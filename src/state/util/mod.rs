use mlua::{prelude::LuaResult, Lua};

use self::traceback::dm_traceback;

pub mod entrypoint;
pub mod traceback;

pub fn prepare_registry_functions(lua: &Lua) -> LuaResult<()> {
    lua.set_named_registry_value("dm_traceback", unsafe {
        lua.create_c_function(dm_traceback)
    }?)
}
