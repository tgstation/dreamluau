use crate::{
    state::api::ObjectApi,
    value::{convert_lua_args_with_budget, LimitedObject, Value},
    wrappers::{wrapped_global_call, wrapped_object_call},
};
use meowtonin::{call_global, ToByond};
use mlua::{
    prelude::{LuaError, LuaResult, LuaValue},
    AnyUserData, ExternalResult, Function, Lua, Variadic,
};
use rustc_hash::FxHashMap;
use std::rc::Rc;

#[derive(Default)]
pub struct ProcCache {
    global: FxHashMap<String, Function>,
    object: FxHashMap<String, Function>,
    limited_methods: FxHashMap<(usize, String), Function>,
}

/// Gets or creates a lua function that calls the specified global proc.
pub fn global_proccall_function(lua: &Lua, proc: String) -> LuaResult<Function> {
    let mut cache = lua.app_data_mut::<ProcCache>().unwrap();
    if let Some(func) = cache.global.get(&proc) {
        return Ok(func.clone());
    }
    let proc_name = proc.clone();
    let func = lua.create_function(move |_, args: Variadic<Value>| {
        wrapped_global_call(&proc_name, args.into_iter().collect()).into_lua_err()
    })?;
    cache.global.insert(proc, func.clone());
    Ok(func)
}

/// Gets or creates a lua function that calls the specified proc on the object passed as its first argument.
///
/// Used in object indexing for object function calls of the form `object:proc()`.
pub fn object_proccall_function(lua: &Lua, proc: String) -> LuaResult<Function> {
    let mut cache = lua.app_data_mut::<ProcCache>().unwrap();
    if let Some(func) = cache.object.get(&proc) {
        return Ok(func.clone());
    }
    let proc_name = proc.clone();
    let func = lua.create_function(move |_, (Value(this), args): (_, Variadic<Value>)| {
        wrapped_object_call(&this, &proc_name, args.into_iter().collect()).into_lua_err()
    })?;
    cache.object.insert(proc, func.clone());
    Ok(func)
}

/// Gets or creates a lua method function bound to a specific `ObjectApi` schema.
///
/// Validates that `self` is a `LimitedObject` with the matching schema before calling DM,
/// preventing cross-type method confusion (`door.open(other_obj)`).
pub fn limited_method_function(
    lua: &Lua,
    api: Rc<ObjectApi>,
    method_name: String,
    proc_name: String,
) -> LuaResult<Function> {
    let cache_key = (Rc::as_ptr(&api) as usize, method_name);
    let mut cache = lua.app_data_mut::<ProcCache>().unwrap();
    if let Some(func) = cache.limited_methods.get(&cache_key) {
        return Ok(func.clone());
    }
    let expected_api = api.clone();
    let func = lua.create_function(
        move |lua, (this_ud, args): (AnyUserData, Variadic<LuaValue>)| {
            let obj = this_ud.borrow::<LimitedObject>()?;
            if !Rc::ptr_eq(&obj.api, &expected_api) {
                return Err(LuaError::external(format!(
                    "expected limited object \"{}\", got \"{}\"",
                    expected_api.name, obj.api.name
                )));
            }
            let target = obj.value.clone();
            let state_id = obj.state_id;
            drop(obj);

            let state_val = state_id.to_byond().into_lua_err()?;
            let args_list = convert_lua_args_with_budget(lua, args)?;
            call_global::<Value>(&proc_name, [&state_val, &target, &args_list]).into_lua_err()
        },
    )?;
    cache.limited_methods.insert(cache_key, func.clone());
    Ok(func)
}
