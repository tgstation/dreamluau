use std::cell::RefCell;

use dreamluau_proc_macro::map_statics;
use meowtonin::{byond_fn, call_global, ByondResult, ByondValue, ToByond};

use crate::value::Value;

thread_local! {
    static OBJECT_CALL_WRAPPER: RefCell<Option<String>> = const { RefCell::new(None) };
}

#[map_statics(mut OBJECT_CALL_WRAPPER)]
#[byond_fn]
pub fn set_object_call_wrapper(new_wrapper: String) -> ByondResult<()> {
    if new_wrapper.is_empty() {
        object_call_wrapper.take();
    } else {
        object_call_wrapper.replace(if let Some(stripped) = new_wrapper.strip_prefix("/proc/") {
            stripped.to_string()
        } else {
            new_wrapper
        });
    }
    Ok(())
}

#[map_statics(OBJECT_CALL_WRAPPER)]
fn get_object_call_wrapper() -> Option<String> {
    object_call_wrapper.clone()
}

pub fn wrapped_object_call(
    object: &ByondValue,
    proc: &str,
    args: Vec<Value>,
) -> ByondResult<Value> {
    if let Some(wrapper) = get_object_call_wrapper() {
        let proc_value = ByondValue::new_string(proc);
        let args_as_value = args.to_byond()?;
        call_global(wrapper, [object, &proc_value, &args_as_value])
    } else {
        object.call(proc, args)
    }
}
