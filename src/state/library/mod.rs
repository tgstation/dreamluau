use mlua::{prelude::LuaResult, Function, Lua, MetaMethod, Table};

mod dm;
mod exec;
mod global;
mod global_procs;
mod list;
mod package;
mod pointer;
mod table_hash;

pub use global::register_globals;

pub(in crate::state) fn finalize_readonly(
    lua: &Lua,
    table: &Table,
    index: Option<Function>,
) -> LuaResult<()> {
    let metatable = lua.create_table_with_capacity(0, if index.is_some() { 2 } else { 1 })?;
    metatable.raw_set("__metatable", false)?;
    if let Some(index) = index {
        metatable.raw_set(MetaMethod::Index.name(), index)?;
    }
    table.set_metatable(Some(metatable))?;
    table.set_readonly(true);
    Ok(())
}
