use std::cell::RefCell;

use dreamluau_proc_macro::map_statics;
use meowtonin::{byond_fn, call_global, ByondResult, ByondValue, ToByond};

use crate::value::Value;

thread_local! {
    static NEW_WRAPPER: RefCell<Option<String>> = const { RefCell::new(None) };
}

#[map_statics(mut NEW_WRAPPER)]
#[byond_fn]
pub fn set_new_wrapper(new_new_wrapper: String) -> ByondResult<()> {
    if new_new_wrapper.is_empty() {
        new_wrapper.take();
    } else {
        new_wrapper.replace(
            if let Some(stripped) = new_new_wrapper.strip_prefix("/proc/") {
                stripped.to_string()
            } else {
                new_new_wrapper
            },
        );
    }
    Ok(())
}

#[map_statics(NEW_WRAPPER)]
fn get_new_wrapper() -> Option<String> {
    new_wrapper.clone()
}

pub fn wrapped_new(typepath: String, args: Vec<Value>) -> ByondResult<Value> {
    if let Some(wrapper) = get_new_wrapper() {
        let args_as_value = args.to_byond()?;
        call_global(
            wrapper,
            [ByondValue::new_string_owned(typepath), args_as_value],
        )
    } else {
        let raw_args: Vec<ByondValue> = args.into_iter().map(|Value(v)| v).collect();
        ByondValue::new(typepath, raw_args).map(Value)
    }
}
