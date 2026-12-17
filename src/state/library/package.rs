use super::finalize_readonly;
use crate::state::exec_limit::check_load_limits;
use mlua::{
    chunk::ChunkMode,
    prelude::{LuaError, LuaResult, LuaValue},
    IntoLua, Lua, MultiValue, Table,
};
use std::env;
use std::fs;
use std::path::{PathBuf, MAIN_SEPARATOR_STR};

// Lua 5.1-style `package` module and `require` implementation for Luau.
// mlua 0.12 replaced its old `package`/`require` shim with Luau's native
// `require-by-string` (`FsRequirer`). This preserves dreamluau's pre-0.12
// `package.path` (`LUAU_PATH`/`LUA_PATH`) and `require` behavior.

fn get_path_env_var(lua: &Lua) -> LuaResult<LuaValue> {
    env::var("LUAU_PATH")
        .or_else(|_| env::var("LUA_PATH"))
        .unwrap_or_else(|_| String::from("?.luau;?.lua"))
        .into_lua(lua)
}

fn search_path(name: &str, search_path: &str) -> Option<PathBuf> {
    let name = name.replace('.', MAIN_SEPARATOR_STR);
    for template in search_path.split(';').filter(|t| !t.is_empty()) {
        let file_path = PathBuf::from(template.replace('?', &name));
        if fs::metadata(&file_path).is_ok_and(|m| m.is_file()) {
            return Some(file_path);
        }
    }
    None
}

fn lua_loader(lua: &Lua, modname: String) -> LuaResult<LuaValue> {
    let package: Table = lua.named_registry_value("_PACKAGE")?;
    let path = package.get::<String>("path").unwrap_or_default();

    if let Some(file_path) = search_path(&modname, &path) {
        match fs::read(&file_path) {
            Ok(buf) => {
                let function = lua
                    .load(&buf)
                    .set_name(format!("={}", file_path.display()))
                    .set_mode(ChunkMode::Text)
                    .into_function()?;
                // Scripts can call package.loaders[1] directly, skipping require's check.
                check_load_limits(lua)?;
                return Ok(LuaValue::Function(function));
            }
            Err(err) => {
                return format!("cannot open '{}': {err}", file_path.display()).into_lua(lua);
            }
        }
    }

    Ok(LuaValue::Nil)
}

pub fn require(lua: &Lua, name: String) -> LuaResult<LuaValue> {
    let loaded: Table = lua.named_registry_value("_LOADED")?;
    let existing: LuaValue = loaded.raw_get(name.as_str())?;
    if !existing.is_nil() {
        return Ok(existing);
    }

    let loaders: Table = lua.named_registry_value("_LOADERS")?;
    let mut err_buf = String::new();
    let mut found = None;

    for i in 1.. {
        match loaders.raw_get::<LuaValue>(i)? {
            LuaValue::Nil => break,
            LuaValue::Function(loader) => {
                let results: MultiValue = loader.call(name.as_str())?;
                match results.front() {
                    Some(LuaValue::Function(func)) => {
                        let data = results.get(1).cloned().unwrap_or(LuaValue::Nil);
                        found = Some((func.clone(), data));
                        break;
                    }
                    Some(LuaValue::String(msg)) => {
                        err_buf.push_str("\n\t");
                        err_buf.push_str(&msg.to_string_lossy());
                    }
                    _ => {}
                }
            }
            other => {
                return Err(LuaError::runtime(format!(
                    "attempt to call a {} value",
                    other.type_name()
                )));
            }
        }
    }

    let Some((loader_fn, loader_data)) = found else {
        return Err(LuaError::runtime(if err_buf.is_empty() {
            format!("module '{name}' not found")
        } else {
            format!("module '{name}' not found:{err_buf}")
        }));
    };

    // This native call skips the VM's call interrupt. Propagate hard errors here.
    // A pause still has to wait for the host to reach a yieldable instruction.
    check_load_limits(lua)?;
    let result = match loader_fn.call::<LuaValue>((name.as_str(), loader_data))? {
        LuaValue::Nil => LuaValue::Boolean(true),
        val => val,
    };
    loaded.set(name, result.clone())?;
    Ok(result)
}

pub fn register(lua: &Lua) -> LuaResult<Table> {
    let loaded = lua.create_table()?;
    lua.set_named_registry_value("_LOADED", loaded.clone())?;

    let loaders = lua.create_sequence_from([lua.create_function(lua_loader)?])?;
    lua.set_named_registry_value("_LOADERS", loaders.clone())?;

    let table = lua.create_table_with_capacity(0, 2)?;
    table.raw_set("loaded", loaded)?;
    table.raw_set("loaders", loaders)?;

    let index = lua.create_function(|lua, (_, key): (Table, LuaValue)| {
        if let LuaValue::String(ref s) = key {
            if s.as_bytes() == b"path" {
                return get_path_env_var(lua);
            }
        }
        Ok(LuaValue::Nil)
    })?;
    finalize_readonly(lua, &table, Some(index))?;
    lua.set_named_registry_value("_PACKAGE", table.clone())?;
    Ok(table)
}
