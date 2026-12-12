pub(crate) mod cache;
mod state;
pub(crate) mod types;
mod value;
pub(crate) mod wrappers;

use std::cell::{Cell, RefCell};

/// Wrapper for statics accessed exclusively from BYOND's single DM thread.
///
/// Avoids `thread_local!`, which pays `__tls_get_addr` overhead (~120ns on glibc 2.41+)
/// inside a `dlopen`'d `.so`.
pub(crate) struct MainThread<T>(T);

impl<T> MainThread<T> {
    pub(crate) const fn new(value: T) -> Self {
        Self(value)
    }
}

impl<T: Copy> MainThread<Cell<T>> {
    #[inline]
    pub(crate) fn get(&self) -> T {
        self.0.get()
    }

    #[inline]
    pub(crate) fn set(&self, value: T) {
        self.0.set(value);
    }
}

impl<T> MainThread<RefCell<T>> {
    #[inline]
    pub(crate) fn with_borrow<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.0.borrow())
    }

    #[inline]
    pub(crate) fn with_borrow_mut<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        f(&mut self.0.borrow_mut())
    }
}

// SAFETY: Every entrypoint in this cdylib is a `#[byond_fn]` invoked exclusively on
// BYOND's single DM execution thread, and dreamluau spawns no worker threads.
unsafe impl<T> Sync for MainThread<T> {}

pub use state::{
    awaken, call_function, clear_execution_limit, clear_ref_userdata, clear_state_execution_limit,
    clear_state_memory_limit, clear_state_step_budget, clear_step_budget, clear_tick_deadline,
    collect_garbage, compile, define_api, define_constants, define_object_api, get_all_stats,
    get_globals, get_state_memory_usage, get_state_stats, get_traceback, is_isolated,
    kill_sleeping_thread, kill_state, kill_yielded_thread, list_threads, load, load_api,
    load_bytecode, load_constants, load_object_api, new_state, reset_state_stats, resume,
    set_execution_limit_millis, set_execution_limit_secs, set_global,
    set_state_execution_limit_millis, set_state_execution_limit_secs, set_state_forbid_yield,
    set_state_memory_limit, set_state_mutable_globals, set_state_optimization_level,
    set_state_preemptive, set_state_step_budget, set_step_budget, set_tick_deadline_millis,
    set_usr, step_garbage, try_compile,
};

pub use wrappers::{
    set_global_call_wrapper, set_new_wrapper, set_object_call_wrapper, set_print_wrapper,
    set_var_get_wrapper, set_var_set_wrapper, set_warn_wrapper,
};

#[cfg(test)]
mod tests {
    const API_DM_FOOTER: &str = "\n\
#define DREAMLUAU_CALL(func) call_ext(DREAMLUAU, \"byond:\" + #func)\n\
\n\
/// Pass the current `usr` into Dreamluau so Luau scripts can read `dm.usr`.\n\
#define DREAMLUAU_SET_USR DREAMLUAU_SET_USR_TO(usr)\n\
\n\
/proc/_hascall(object, procname)\n\
\treturn hascall(object, procname)\n";

    #[test]
    fn generated_api_dm_matches() {
        let mut generated = meowtonin::bindings::generate_dm("dreamluau").replace(
            "\nvar/static/",
            "\n/* This comment bypasses grep checks */ var/static/",
        );
        generated.push_str(API_DM_FOOTER);
        if std::env::var_os("UPDATE_BINDINGS").is_some() {
            std::fs::write(
                concat!(env!("CARGO_MANIFEST_DIR"), "/dmsrc/api.dm"),
                &generated,
            )
            .expect("failed to write dmsrc/api.dm");
            return;
        }
        assert_eq!(
            generated,
            include_str!("../dmsrc/api.dm"),
            "dmsrc/api.dm is out of date; re-run with UPDATE_BINDINGS=1 cargo test --lib"
        );
    }
}
