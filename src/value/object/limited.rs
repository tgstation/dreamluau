use crate::{cache::procs::limited_method_function, state::api::ObjectApi, value::Value};
use meowtonin::ByondValue;
use mlua::{
    prelude::{LuaError, LuaValue},
    AnyUserData, ExternalResult, IntoLua, MetaMethod, UserData, UserDataMethods,
};
use std::rc::Rc;

pub struct LimitedObject {
    pub(crate) value: ByondValue,
    pub(crate) api: Rc<ObjectApi>,
    pub(crate) state_id: i32,
}

impl LimitedObject {
    pub fn new(value: ByondValue, api: Rc<ObjectApi>, state_id: i32) -> Self {
        Self {
            value,
            api,
            state_id,
        }
    }
}

impl UserData for LimitedObject {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: LuaValue| {
            let LuaValue::UserData(ud) = other else {
                return Ok(false);
            };
            Ok(ud
                .borrow::<LimitedObject>()
                .is_ok_and(|other| this.value == other.value))
        });
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| {
            Ok(format!("{} ({})", this.api.name, this.api.typepath))
        });
        methods.add_meta_function(
            MetaMethod::Index,
            |lua, (ud, key): (AnyUserData, LuaValue)| {
                let LuaValue::String(ref key_str) = key else {
                    return Err(LuaError::external(
                        "limited object can only be indexed by string",
                    ));
                };
                let key_str = key_str
                    .to_str()
                    .map_err(|_| LuaError::external("limited object index must be valid UTF-8"))?;
                let obj = ud.borrow::<LimitedObject>()?;
                if let Some(proc_name) = obj.api.methods.get(&*key_str) {
                    let api = obj.api.clone();
                    let proc_name = proc_name.clone();
                    let method_name = key_str.to_owned();
                    drop(obj);
                    return limited_method_function(lua, api, method_name, proc_name)?
                        .into_lua(lua);
                }
                if obj.api.read_vars.contains(&*key_str) {
                    let value = obj.value.read_var::<Value>(&*key_str).into_lua_err()?;
                    drop(obj);
                    return value.into_lua(lua);
                }
                Err(LuaError::external(format!(
                    "\"{}\" is not accessible on limited object \"{}\"",
                    key_str, obj.api.name
                )))
            },
        );
        methods.add_meta_method(
            MetaMethod::NewIndex,
            |_, this, (_key, _value): (LuaValue, LuaValue)| -> mlua::Result<()> {
                Err(LuaError::external(format!(
                    "cannot modify fields on limited object \"{}\"",
                    this.api.name
                )))
            },
        );
    }
}
