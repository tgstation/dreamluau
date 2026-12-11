use crate::{types::type_name_for_obj, value::Value, MainThread};
use meowtonin::{
    byond_fn, call_global, ByondError, ByondResult, ByondValue, ByondValueType, ToByond,
};
use mlua::{
    prelude::{LuaError, LuaResult},
    ExternalResult, Variadic,
};
use std::cell::RefCell;

#[derive(Debug, thiserror::Error)]
pub enum WrapperError {
    #[error("{} wrapper is not set", .0)]
    NoWrapper(&'static str),

    #[error("{} is forbidden when {} wrapper is set", .action, .wrapper)]
    Forbidden { action: String, wrapper: String },
}

struct Wrappers {
    var_get: Option<String>,
    var_set: Option<String>,
    global_call: Option<String>,
    object_call: Option<String>,
    new: Option<String>,
    print: Option<String>,
    warn: Option<String>,
}

impl Wrappers {
    const fn new() -> Self {
        Self {
            var_get: None,
            var_set: None,
            global_call: None,
            object_call: None,
            new: None,
            print: None,
            warn: None,
        }
    }
}

static WRAPPERS: MainThread<RefCell<Wrappers>> = MainThread::new(RefCell::new(Wrappers::new()));

fn normalize_wrapper(name: String) -> Option<String> {
    if name.is_empty() {
        None
    } else if let Some(stripped) = name.strip_prefix("/proc/") {
        Some(stripped.to_string())
    } else {
        Some(name)
    }
}

/// Set the wrapper proc for reading object vars, or clear it with null.
///
/// The wrapper must have signature `(target, var)`.
#[byond_fn(name = "DREAMLUAU_SET_VAR_GET_WRAPPER")]
pub fn set_var_get_wrapper(
    /// path or name of the wrapper proc, or null to clear
    wrapper: String,
) -> ByondResult<()> {
    WRAPPERS.with_borrow_mut(|w| w.var_get = normalize_wrapper(wrapper));
    Ok(())
}

/// Set the wrapper proc for writing object vars, or clear it with null.
///
/// The wrapper must have signature `(target, var, value)`.
#[byond_fn(name = "DREAMLUAU_SET_VAR_SET_WRAPPER")]
pub fn set_var_set_wrapper(
    /// path or name of the wrapper proc, or null to clear
    wrapper: String,
) -> ByondResult<()> {
    WRAPPERS.with_borrow_mut(|w| w.var_set = normalize_wrapper(wrapper));
    Ok(())
}

/// Set the wrapper proc for calling global procs, or clear it with null.
///
/// The wrapper must have signature `(procname as text, list/arguments)`.
#[byond_fn(name = "DREAMLUAU_SET_GLOBAL_CALL_WRAPPER")]
pub fn set_global_call_wrapper(
    /// path or name of the wrapper proc, or null to clear
    wrapper: String,
) -> ByondResult<()> {
    WRAPPERS.with_borrow_mut(|w| w.global_call = normalize_wrapper(wrapper));
    Ok(())
}

/// Set the wrapper proc for calling object procs, or clear it with null.
///
/// The wrapper must have signature `(target, procname as text, list/arguments)`.
#[byond_fn(name = "DREAMLUAU_SET_OBJECT_CALL_WRAPPER")]
pub fn set_object_call_wrapper(
    /// path or name of the wrapper proc, or null to clear
    wrapper: String,
) -> ByondResult<()> {
    WRAPPERS.with_borrow_mut(|w| w.object_call = normalize_wrapper(wrapper));
    Ok(())
}

/// Set the wrapper proc for instantiating new datums with `dm.new`, or clear it with null.
///
/// The wrapper must have signature `(type as path, list/arguments)`.
#[byond_fn(name = "DREAMLUAU_SET_NEW_WRAPPER")]
pub fn set_new_wrapper(
    /// path or name of the wrapper proc, or null to clear
    wrapper: String,
) -> ByondResult<()> {
    WRAPPERS.with_borrow_mut(|w| w.new = normalize_wrapper(wrapper));
    Ok(())
}

/// Set the wrapper proc for Luau's `print`, or clear it with null.
///
/// The wrapper must have signature `(state_id, list/arguments)`.
#[byond_fn(name = "DREAMLUAU_SET_PRINT_WRAPPER")]
pub fn set_print_wrapper(
    /// path or name of the wrapper proc, or null to clear
    wrapper: String,
) -> ByondResult<()> {
    WRAPPERS.with_borrow_mut(|w| w.print = normalize_wrapper(wrapper));
    Ok(())
}

/// Set the wrapper proc for Luau's `warn`, or clear it with null.
///
/// The wrapper must have signature `(state_id, list/arguments)`.
#[byond_fn(name = "DREAMLUAU_SET_WARN_WRAPPER")]
pub fn set_warn_wrapper(
    /// path or name of the wrapper proc, or null to clear
    wrapper: String,
) -> ByondResult<()> {
    WRAPPERS.with_borrow_mut(|w| w.warn = normalize_wrapper(wrapper));
    Ok(())
}

pub fn wrapped_read_var(target: &ByondValue, var: impl AsRef<str>) -> ByondResult<Value> {
    if let Some(wrapper) = WRAPPERS.with_borrow(|w| w.var_get.clone()) {
        let var_as_value = ByondValue::new_string(var.as_ref());
        call_global(wrapper, [target, &var_as_value])
    } else {
        target.read_var(var)
    }
}

pub fn wrapped_read_list_index(target: &ByondValue, index: &ByondValue) -> ByondResult<Value> {
    if ByondValueType::VARS_TYPES.contains(&target.get_type())
        && WRAPPERS.with_borrow(|w| w.var_get.is_some())
        && !index.is_number()
    {
        Err(ByondError::boxed(WrapperError::Forbidden {
            action: format!(
                "direct reading of {} assoc values",
                type_name_for_obj(target)
            ),
            wrapper: "var get".into(),
        }))
    } else {
        target.read_list_index(&index)
    }
}

pub fn wrapped_write_var(
    target: &ByondValue,
    var: impl AsRef<str>,
    value: &ByondValue,
) -> ByondResult<()> {
    if let Some(wrapper) = WRAPPERS.with_borrow(|w| w.var_set.clone()) {
        let var_as_value = ByondValue::new_string(var.as_ref());
        call_global(wrapper, [target, &var_as_value, value])
    } else {
        target.write_var(var, value)
    }
}

pub fn wrapped_write_list_index(
    target: &ByondValue,
    index: &ByondValue,
    value: &ByondValue,
) -> ByondResult<()> {
    if ByondValueType::VARS_TYPES.contains(&target.get_type())
        && WRAPPERS.with_borrow(|w| w.var_set.is_some())
    {
        Err(ByondError::boxed(WrapperError::Forbidden {
            action: format!("direct modification of {} lists", type_name_for_obj(target)),
            wrapper: "var set".into(),
        }))
    } else {
        target.write_list_index(index, value)
    }
}

pub fn wrapped_global_call(proc: &str, args: Vec<Value>) -> ByondResult<Value> {
    if let Some(wrapper) = WRAPPERS.with_borrow(|w| w.global_call.clone()) {
        let proc_value = ByondValue::new_string(proc);
        let args_as_value = args.to_byond()?;
        call_global(wrapper, [&proc_value, &args_as_value])
    } else {
        call_global(proc, args)
    }
}

pub fn wrapped_object_call(
    object: &ByondValue,
    proc: &str,
    args: Vec<Value>,
) -> ByondResult<Value> {
    if let Some(wrapper) = WRAPPERS.with_borrow(|w| w.object_call.clone()) {
        let proc_value = ByondValue::new_string(proc);
        let args_as_value = args.to_byond()?;
        call_global(wrapper, [object, &proc_value, &args_as_value])
    } else {
        object.call(proc, args)
    }
}

pub fn wrapped_new(typepath: String, args: Vec<Value>) -> ByondResult<Value> {
    if let Some(wrapper) = WRAPPERS.with_borrow(|w| w.new.clone()) {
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

pub fn print(state_id: i32, args: Variadic<Value>) -> LuaResult<()> {
    let wrapper = WRAPPERS
        .with_borrow(|w| w.print.clone())
        .ok_or_else(|| LuaError::external(WrapperError::NoWrapper("print")))?;
    let state_val = state_id.to_byond().into_lua_err()?;
    let args_list = args.as_slice().to_byond().into_lua_err()?;
    call_global(wrapper, [&state_val, &args_list]).into_lua_err()
}

pub fn warn(state_id: i32, args: Variadic<Value>) -> LuaResult<()> {
    let wrapper = WRAPPERS
        .with_borrow(|w| w.warn.clone())
        .ok_or_else(|| LuaError::external(WrapperError::NoWrapper("warn")))?;
    let state_val = state_id.to_byond().into_lua_err()?;
    let args_list = args.as_slice().to_byond().into_lua_err()?;
    call_global(wrapper, [&state_val, &args_list]).into_lua_err()
}
