use self::indexing::{validate_index, ValidatedIndex};
use super::{with_value, Value};
use crate::{
    cache::procs::object_proccall_function,
    types::is_valid_proc_index_for_value,
    wrappers::{
        wrapped_read_list_index, wrapped_read_var, wrapped_write_list_index, wrapped_write_var,
    },
};
pub use limited::LimitedObject;
use meowtonin::{call_global, ByondError, ByondValue};
use mlua::{
    prelude::{LuaResult, LuaValue},
    AnyUserData, ExternalError, ExternalResult, Function, IntoLua, IntoLuaMulti, Lua, MetaMethod,
    MultiValue, UserData, UserDataMethods,
};

mod indexing;
mod limited;

#[derive(Clone)]
pub struct ByondObject(pub(crate) ByondValue);

impl ByondObject {
    pub fn new(value: ByondValue) -> Self {
        // meowtonin 0.5's ByondValue already owns a persistent BYOND reference
        // and decrefs on drop, so no manual inc_ref/dec_ref is needed here.
        Self(value)
    }
}

pub fn create_list_iter_fn(lua: &Lua) -> LuaResult<Function> {
    lua.create_function(|lua, (this, last_index): (AnyUserData, usize)| {
        let obj = this.borrow::<ByondObject>()?;
        let index = last_index + 1;
        if index > obj.0.length().into_lua_err()? {
            return Ok(MultiValue::new());
        }
        let item = obj.0.read_list_index::<Value>(&index).into_lua_err()?;
        drop(obj);
        (index, item).into_lua_multi(lua)
    })
}

impl UserData for ByondObject {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Eq, |lua, this, other: LuaValue| {
            with_value(lua, other, |right| Ok(this.0 == *right))
        });
        methods.add_meta_method(MetaMethod::Len, |_, this, ()| {
            if this.0.is_list() {
                this.0.length().into_lua_err()
            } else {
                Err(ByondError::NotAList.into_lua_err())
            }
        });
        methods.add_meta_function(MetaMethod::Iter, |lua, ud: AnyUserData| {
            if ud.borrow::<ByondObject>()?.0.is_list() {
                let iter: Function = lua.named_registry_value("list_iter")?;
                Ok((iter, ud, 0))
            } else {
                Err(ByondError::NotAList.into_lua_err())
            }
        });
        methods.add_meta_function(MetaMethod::ToString, |lua, Value(this)| {
            let bytes = this.get_string_bytes().into_lua_err()?;
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            lua.create_string(&bytes[..end])
        });
        methods.add_meta_function(
            MetaMethod::NewIndex,
            |_, (Value(ref this), Value(ref index), Value(ref value))| match validate_index(
                this, index,
            )? {
                ValidatedIndex::List => wrapped_write_list_index(this, index, value).into_lua_err(),
                ValidatedIndex::Member(key) => wrapped_write_var(this, key, value).into_lua_err(),
            },
        );
        methods.add_meta_function(
            MetaMethod::Index,
            |lua, (Value(ref this), Value(ref index))| match validate_index(this, index)? {
                ValidatedIndex::List => wrapped_read_list_index(this, index)
                    .into_lua_err()?
                    .into_lua(lua),
                ValidatedIndex::Member(key) => {
                    if is_valid_proc_index_for_value(this)
                        && call_global::<bool>("_hascall", [this, index]).into_lua_err()?
                    {
                        object_proccall_function(lua, key)?.into_lua(lua)
                    } else {
                        wrapped_read_var(this, key).into_lua_err()?.into_lua(lua)
                    }
                }
            },
        );
    }
}
