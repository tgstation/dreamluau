use std::{
    collections::HashMap,
    ops::{Deref, DerefMut},
};

use mlua::{prelude::LuaResult, Function, Lua, Variadic};

use crate::{traits::AsPrintedExternalResult, wrappers::wrapped_global_call};

use crate::value::Value;

/// Wrapper struct to differentiate cached object functions from cached global functions, as internally, both are `HashMap<String, Function>`
#[derive(Default)]
pub struct GlobalFnMap(HashMap<String, Function>);

impl Deref for GlobalFnMap {
    type Target = HashMap<String, Function>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for GlobalFnMap {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Gets or creates a lua function that calls the specified global proc.
pub fn global_proccall_function(lua: &Lua, proc: String) -> LuaResult<Function> {
    lua.app_data_mut::<GlobalFnMap>()
        .or_else(|| {
            lua.set_app_data::<GlobalFnMap>(GlobalFnMap::default());
            lua.app_data_mut()
        })
        .map(|mut map| {
            if let Some(func) = map.get(&proc).cloned() {
                Ok(func)
            } else {
                let proc_name = proc.clone();
                lua.create_function(move |_, args: Variadic<Value>| {
                    wrapped_global_call(&proc_name, args.into_iter().collect())
                        .into_printed_external()
                })
                .inspect(|func| {
                    map.insert(proc.clone(), func.clone());
                })
            }
        })
        .unwrap()
}
