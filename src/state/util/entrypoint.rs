use crate::MainThread;
use rustc_hash::FxHashSet;
use std::{cell::RefCell, os::raw::c_void};

static MAIN_CHUNKS: MainThread<RefCell<Option<FxHashSet<*const c_void>>>> =
    MainThread::new(RefCell::new(None));

pub fn insert_main_chunk(ptr: *const c_void) {
    MAIN_CHUNKS.with_borrow_mut(|chunks| {
        chunks.get_or_insert_with(FxHashSet::default).insert(ptr);
    });
}

pub fn is_main_chunk(ptr: *const c_void) -> bool {
    MAIN_CHUNKS.with_borrow(|chunks| chunks.as_ref().is_some_and(|set| set.contains(&ptr)))
}

pub fn remove_main_chunk(ptr: *const c_void) {
    MAIN_CHUNKS.with_borrow_mut(|chunks| {
        if let Some(set) = chunks.as_mut() {
            set.remove(&ptr);
        }
    });
}
