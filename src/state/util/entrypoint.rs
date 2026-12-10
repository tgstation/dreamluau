use std::{cell::RefCell, collections::HashSet, os::raw::c_void};

use dreamluau_proc_macro::map_statics;
use mlua::Function;

thread_local! {
    static MAIN_CHUNKS: RefCell<HashSet<*const c_void>> = RefCell::new(HashSet::default());
}

#[map_statics(mut MAIN_CHUNKS)]
pub fn insert_main_chunk(func: &Function) {
    main_chunks.insert(func.to_pointer());
}

#[map_statics(MAIN_CHUNKS)]
pub fn is_main_chunk(f: &*const c_void) -> bool {
    main_chunks.contains(f)
}

#[map_statics(mut MAIN_CHUNKS)]
pub fn remove_main_chunk(f: &*const c_void) {
    main_chunks.remove(f);
}
