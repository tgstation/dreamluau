use mlua::lua_State;
use std::{
    os::raw::c_int,
    sync::atomic::{AtomicBool, Ordering},
};

extern "C" {
    fn lua_yield(lua: *mut lua_State, n_results: c_int) -> c_int;
}

static SLEEP_FLAG: AtomicBool = AtomicBool::new(false);

pub unsafe extern "C-unwind" fn sleep(lua: *mut lua_State) -> c_int {
    SLEEP_FLAG.store(true, Ordering::Relaxed);
    lua_yield(lua, 0)
}

pub fn set_sleep_flag() {
    SLEEP_FLAG.store(true, Ordering::Relaxed);
}

pub fn take_sleep_flag() -> bool {
    SLEEP_FLAG.swap(false, Ordering::Relaxed)
}
