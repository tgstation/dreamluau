use super::{super::exec_limit::with_privileged_execution, entrypoint::is_main_chunk};
use crate::{
    value::{ByondObject, LimitedObject},
    MainThread,
};
use meowtonin::{byond_fn, ByondError, ByondResult, ByondValue};
use mlua::{
    ffi::{
        lua_Debug, lua_getargument, lua_getinfo, lua_pop, lua_pushlstring, lua_topointer,
        lua_tothread, lua_xmove,
    },
    lua_State,
    prelude::{LuaResult, LuaValue},
    Function, Lua, Thread,
};
use std::{cell::RefCell, ffi::CStr, io::Write, mem};

static TRACEBACK_STACK: MainThread<RefCell<Vec<Function>>> =
    MainThread::new(RefCell::new(Vec::new()));

/// Produces a traceback of the passed in thread, formatted the same way BYOND formats runtime stack traces.
///
/// Ignores C functions and lua functions defined by the `mlua` dependency, because our entrypoints and userdata hooks should be considered transparent.
pub unsafe extern "C-unwind" fn dm_traceback(lua: *mut lua_State) -> i32 {
    let lua1 = lua_tothread(lua, -1);
    let lua_struct = Lua::get_or_init_from_ptr(lua);

    let mut buf: Vec<u8> = Vec::new();
    let mut ar: lua_Debug = mem::zeroed();
    let what = c"nfsl";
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
            buf.push(b'\n');
        }
        if is_main_chunk(fptr) {
            match fsrc {
                Some(cstr) => {
                    buf.extend_from_slice(b"main chunk \"");
                    buf.extend(cstr.to_bytes().escape_ascii());
                    buf.push(b'"');
                }
                None => buf.extend_from_slice(b"anonymous chunk"),
            }
        } else if ar.name.is_null() {
            let _ = write!(buf, "anonymous function ({fptr:p})");
        } else {
            buf.extend(CStr::from_ptr(ar.name).to_bytes().iter().map(|&b| {
                if b == b'_' {
                    b' '
                } else {
                    b
                }
            }));
        }
        buf.push(b'(');
        let mut arg = 1;
        while lua_getargument(lua1, level, arg) == 1 {
            let arg_value = lua_struct.exec_raw_lua(|rawlua| {
                lua_xmove(lua1, rawlua.state(), 1);
                rawlua.pop_value()
            });
            if arg > 1 {
                buf.extend_from_slice(b", ");
            }
            match arg_value {
                LuaValue::Nil => buf.extend_from_slice(b"null"),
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
                        ostring.extend_from_slice(b"...");
                    }
                    buf.extend_from_slice(&ostring);
                    if obj.is_list() {
                        buf.extend_from_slice(b" (/list)");
                    } else if let Ok(typepath) = obj.typepath() {
                        let _ = write!(buf, " ({typepath})");
                    }
                }
                LuaValue::UserData(u) if u.is::<LimitedObject>() => {
                    let obj = u.borrow::<LimitedObject>().unwrap();
                    let _ = write!(buf, "{} ({})", obj.api.name, obj.api.typepath);
                }
                LuaValue::String(s) => {
                    let bytes = s.as_bytes();
                    buf.push(b'"');
                    if bytes.len() >= 30 {
                        buf.extend(bytes[..30].escape_ascii());
                        buf.extend_from_slice(b"...");
                    } else {
                        buf.extend(bytes.escape_ascii());
                    }
                    buf.push(b'"');
                }
                LuaValue::Number(n) => {
                    let _ = write!(buf, "{n}");
                }
                LuaValue::Integer(i) => {
                    let _ = write!(buf, "{i}");
                }
                LuaValue::Function(f) => match f.info().name {
                    Some(n) => {
                        let _ = write!(buf, "function {n} ({:p})", f.to_pointer());
                    }
                    None => {
                        let _ = write!(buf, "anonymous function ({:p})", f.to_pointer());
                    }
                },
                anything_else => {
                    let _ = write!(
                        buf,
                        "{:p} ({})",
                        anything_else.to_pointer(),
                        anything_else.type_name()
                    );
                }
            }
            arg += 1;
        }
        buf.push(b')');
        if ar.currentline > 0 {
            match fsrc {
                Some(cstr) => {
                    let src = cstr.to_string_lossy();
                    let src = src.trim_start_matches(['=', '@']);
                    let _ = write!(buf, " [{src}:{}]", ar.currentline);
                }
                None => {
                    let _ = write!(buf, " [line {}]", ar.currentline);
                }
            }
        }
        level += 1;
        add_newline = true;
    }
    lua_pushlstring(lua, buf.as_ptr().cast(), buf.len());
    1
}

pub fn push_traceback_func(lua: &Lua, thread: &Thread) -> LuaResult<()> {
    let traceback = lua.named_registry_value::<Function>("dm_traceback")?;
    // mlua runs Luau to bind arguments, which would charge the caller's budget on re-entry.
    let bound = with_privileged_execution(|| traceback.bind(thread))?;
    TRACEBACK_STACK.with_borrow_mut(|stack| stack.push(bound));
    Ok(())
}

pub fn pop_traceback_func() {
    TRACEBACK_STACK.with_borrow_mut(|stack| {
        stack.pop();
    });
}

/// Retrieve the Luau callstack for the specified re-entry level (1 = innermost Luau caller),
/// or null if `index` is out of range.
#[byond_fn(name = "DREAMLUAU_GET_TRACEBACK")]
pub fn get_traceback(
    /// 1-based re-entry depth of the Luau execution frame to inspect
    index: usize,
) -> ByondResult<ByondValue> {
    let func = TRACEBACK_STACK.with_borrow(|stack| {
        if index == 0 || index > stack.len() {
            None
        } else {
            Some(stack[stack.len() - index].clone())
        }
    });
    let Some(func) = func else {
        return Ok(ByondValue::NULL);
    };
    with_privileged_execution(|| func.call::<String>(()))
        .map(ByondValue::new_string_owned)
        .map_err(ByondError::boxed)
}
