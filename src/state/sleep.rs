use crate::MainThread;
use mlua::{
    ffi::{luaL_error, lua_gettop, lua_isyieldable, lua_pushboolean, lua_yield},
    lua_State,
};
use std::{cell::Cell, os::raw::c_int, ptr};

#[derive(Clone, Copy)]
pub(super) struct HostThread {
    pub thread: *mut lua_State,
    pub forbid_yield: bool,
    pub sleeping: bool,
}

static HOST_THREAD: MainThread<Cell<HostThread>> = MainThread::new(Cell::new(HostThread {
    thread: ptr::null_mut(),
    forbid_yield: false,
    sleeping: false,
}));

pub unsafe extern "C-unwind" fn sleep(lua: *mut lua_State) -> c_int {
    // any depth, a sleep inside a script coroutine would never get awakened either
    if HOST_THREAD.get().forbid_yield {
        luaL_error(lua, c"sleep() is not allowed on this state".as_ptr());
    }
    // Luau can throw here. Only a successful yield from the host goes in DM's queue.
    let result = lua_yield(lua, 0);
    if is_host_thread(lua) {
        set_sleep_flag();
    }
    result
}

fn host_yield_forbidden(lua: *mut lua_State) -> bool {
    let host = HOST_THREAD.get();
    host.forbid_yield && lua == host.thread
}

pub unsafe extern "C-unwind" fn coroutine_isyieldable(lua: *mut lua_State) -> c_int {
    let allowed = !host_yield_forbidden(lua) && lua_isyieldable(lua) != 0;
    lua_pushboolean(lua, allowed.into());
    1
}

pub unsafe extern "C-unwind" fn coroutine_yield(lua: *mut lua_State) -> c_int {
    if host_yield_forbidden(lua) {
        luaL_error(
            lua,
            c"coroutine.yield() cannot pause the host on this state - only yield inside a coroutine the script resumes itself".as_ptr(),
        );
    }
    lua_yield(lua, lua_gettop(lua))
}

pub(super) fn replace_host_thread(host: HostThread) -> HostThread {
    let previous = HOST_THREAD.get();
    HOST_THREAD.set(host);
    previous
}

pub(super) fn is_host_thread(thread: *mut lua_State) -> bool {
    HOST_THREAD.get().thread == thread
}

pub(super) fn set_sleep_flag() {
    HOST_THREAD.set(HostThread {
        sleeping: true,
        ..HOST_THREAD.get()
    });
}

pub(super) fn host_is_sleeping() -> bool {
    HOST_THREAD.get().sleeping
}
