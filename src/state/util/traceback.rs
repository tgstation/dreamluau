use dreamluau_proc_macro::map_statics;
use meowtonin::{byond_fn, ByondError, ByondResult, ByondValue};
use mlua::{
    ffi::{
        luaL_Strbuf, luaL_addchar, luaL_addlstring, luaL_buffinit, luaL_pushresult, lua_Debug,
        lua_getargument, lua_getinfo, lua_pop, lua_topointer, lua_tothread, lua_xmove,
    },
    lua_State,
    prelude::{LuaResult, LuaValue},
    Function, Lua, Thread,
};
use std::{
    cell::RefCell,
    ffi::{CStr, CString},
    mem,
};

use crate::value::ByondObject;

use super::{super::exec_limit::set_privileged_execution, entrypoint::is_main_chunk};

thread_local! {
    static TRACEBACK_STACK: RefCell<Vec<Function>> = const {RefCell::new(vec![])};
}

/// Produces a traceback of the passed in thread, formatted the same way BYOND formats runtime stack traces.
///
/// Ignores C functions and lua functions defined by the `mlua` dependency, because our entrypoints and userdata hooks should be considered transparent.
pub unsafe extern "C-unwind" fn dm_traceback(lua: *mut lua_State) -> i32 {
    let lua1 = lua_tothread(lua, -1);
    let lua_struct = Lua::get_or_init_from_ptr(lua);

    let mut buf: luaL_Strbuf = mem::zeroed();
    let mut ar: lua_Debug = mem::zeroed();
    let what = CString::new("nfs").unwrap();
    luaL_buffinit(lua, &mut buf);
    let mut level = 1;
    let mut add_newline = false;
    while lua_getinfo(lua1, level, what.as_ptr(), &mut ar) == 1 {
        let fptr = lua_topointer(lua1, -1);
        lua_pop(lua1, 1);
        let fsrc = (!ar.source.is_null()).then(|| CStr::from_ptr(ar.source));
        if CStr::from_ptr(ar.what).to_string_lossy() == "C"
            || fsrc.is_some_and(|src| {
                src.to_string_lossy()
                    .trim_start_matches('=')
                    .starts_with("__mlua")
            })
        {
            level += 1;
            continue;
        }
        if add_newline {
            luaL_addchar(&mut buf, b'\n' as i8);
        }
        let fname: Vec<u8> = if is_main_chunk(&fptr) {
            match fsrc {
                Some(cstr) => {
                    let bytes = cstr.to_bytes();
                    b"main chunk \""
                        .iter()
                        .copied()
                        .chain(bytes.escape_ascii())
                        .chain(b"\"".to_owned())
                        .collect()
                }
                None => b"anonymous chunk".to_vec(),
            }
        } else if ar.name.is_null() {
            Vec::from(format!("anonymous function ({fptr:p})"))
        } else {
            CStr::from_ptr(ar.name)
                .to_bytes()
                .iter()
                .copied()
                .map(|b| match b {
                    b'_' => b' ',
                    _ => b,
                })
                .collect()
        };
        luaL_addlstring(&mut buf, fname.as_ptr() as *const i8, fname.len());
        luaL_addchar(&mut buf, b'(' as i8);
        let mut arg = 1;
        while lua_getargument(lua1, level, arg) == 1 {
            // Pop the argument before touching `buf`, because `lua1` can be the
            // same state `luaL_Strbuf` uses on the stack.
            let arg_value = lua_struct.exec_raw_lua(|rawlua| {
                lua_xmove(lua1, rawlua.state(), 1);
                rawlua.pop_value()
            });
            if arg > 1 {
                luaL_addlstring(&mut buf, ", ".as_ptr() as *const i8, 2);
            }
            let arg_string = match arg_value {
                LuaValue::Nil => b"null".to_vec(),
                LuaValue::UserData(u) if u.is::<ByondObject>() => {
                    let obj = &u.borrow::<ByondObject>().unwrap().0;
                    let mut ostring = obj
                        .get_string_bytes()
                        .map(|mut bytes| {
                            if let Some(end) = bytes.iter().position(|&b| b == 0) {
                                bytes.truncate(end);
                            }
                            bytes
                        })
                        .unwrap_or_else(|_| b"???".to_vec());
                    if ostring.len() >= 30 {
                        ostring.truncate(30);
                        ostring.extend(b"...");
                    };
                    if obj.is_list() {
                        ostring.extend(b" (/list)");
                    } else if let Ok(typepath) = obj.typepath() {
                        ostring.extend(format!(" ({typepath})").as_bytes());
                    }
                    ostring
                }
                LuaValue::String(s) => {
                    let mut bytes = s.as_bytes().to_vec();
                    if bytes.len() >= 30 {
                        bytes.truncate(30);
                        bytes.extend(b"...");
                    };
                    "\"".bytes()
                        .chain(bytes.escape_ascii())
                        .chain("\"".bytes())
                        .collect()
                }
                LuaValue::Number(n) => n.to_string().as_bytes().to_vec(),
                LuaValue::Integer(i) => i.to_string().as_bytes().to_vec(),
                LuaValue::Function(f) => match f.info().name {
                    Some(n) => format!("function {} ({:p})", n, f.to_pointer()),
                    None => format!("anonymous function ({:p})", f.to_pointer()),
                }
                .as_bytes()
                .to_vec(),
                anything_else => Vec::from(format!(
                    "{:p} ({})",
                    anything_else.to_pointer(),
                    anything_else.type_name()
                )),
            };
            luaL_addlstring(&mut buf, arg_string.as_ptr() as *const i8, arg_string.len());
            arg += 1;
        }
        luaL_addchar(&mut buf, b')' as i8);
        level += 1;
        add_newline = true;
    }
    luaL_pushresult(&mut buf);
    1
}

#[map_statics(mut TRACEBACK_STACK)]
pub fn push_traceback_func(lua: &Lua, thread: &Thread) -> LuaResult<()> {
    traceback_stack.push(
        lua.named_registry_value::<Function>("dm_traceback")?
            .bind(thread)?,
    );
    Ok(())
}

#[map_statics(mut TRACEBACK_STACK)]
pub fn pop_traceback_func() {
    traceback_stack.pop();
}

#[map_statics(TRACEBACK_STACK)]
#[byond_fn]
pub fn get_traceback(index: usize) -> ByondResult<ByondValue> {
    if index == 0 || index > traceback_stack.len() {
        Ok(ByondValue::NULL)
    } else {
        set_privileged_execution(true); // We don't want the traceback function to fall afoul of the execution limit.
        let ret = traceback_stack[traceback_stack.len() - index]
            .call::<String>(())
            .map(ByondValue::new_string_owned)
            .map_err(ByondError::boxed);
        set_privileged_execution(false);
        ret
    }
}
