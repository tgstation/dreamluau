use super::finalize_readonly;
use crate::cache::procs::global_proccall_function;
use mlua::{prelude::LuaResult, Lua, Table};

pub fn register(lua: &Lua) -> LuaResult<Table> {
    let table = lua.create_table()?;
    let index =
        lua.create_function(|lua, (_, proc): (Table, String)| global_proccall_function(lua, proc))?;
    finalize_readonly(lua, &table, Some(index))?;
    Ok(table)
}
