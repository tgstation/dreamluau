use std::collections::HashMap;

use mlua::{
    chunk::ChunkMode,
    prelude::{LuaResult, LuaValue},
    IntoLua, Lua, Variadic,
};

use crate::{state::sleep::sleep, value::Value, wrappers::print};

use super::{
    dm::DmModule, exec::ExecModule, list::ListModule, package::PackageModule,
    pointer::PointerModule, LuaModule,
};

/// Struct that appends the global table with global modules and functions that wouldn't fit any better within a specific module.
///
/// Not a unit struct because the state's internal handle is needed as a parameter to allow passing into lua.
pub struct GlobalModule(pub i32);

impl LuaModule for GlobalModule {
    fn create_items(&self, lua: &Lua) -> LuaResult<Vec<(&str, LuaValue)>> {
        let id = self.0;
        let id1 = self.0;
        let isolate = lua.named_registry_value::<bool>("isolated")?;
        let mut items = vec![
            (
                "loadstring",
                lua.create_function(|lua, code: String| {
                    lua.load(if code.is_empty() { " ".into() } else { code })
                        .set_name("=(loadstring)")
                        .set_mode(ChunkMode::Text)
                        .into_function()
                })?
                .into_lua(lua)?,
            ),
            ("package", PackageModule::register(lua)?),
            (
                "require",
                lua.create_function(PackageModule::require)?.into_lua(lua)?,
            ),
            (
                "sleep",
                unsafe { lua.create_c_function(sleep) }.map(LuaValue::Function)?,
            ),
            (
                "print",
                lua.create_function(move |_, args: Variadic<Value>| print(id1, args))?
                    .into_lua(lua)?,
            ),
            ("_exec", (&ExecModule as &dyn LuaModule).into_lua(lua)?),
            ("_state_id", LuaValue::Integer(id)),
        ];
        if !isolate {
            items.push(("dm", (&DmModule as &dyn LuaModule).into_lua(lua)?));
            items.push(("list", (&ListModule as &dyn LuaModule).into_lua(lua)?));
            items.push(("pointer", (&PointerModule as &dyn LuaModule).into_lua(lua)?));
        }
        Ok(items)
    }

    fn create_metamethods(&self, _: &Lua) -> LuaResult<HashMap<&'static str, LuaValue>> {
        Ok(HashMap::from([("__metatable", LuaValue::Boolean(false))]))
    }
}
