use self::indexing::validate_index;

use super::{with_value, Value};

use meowtonin::{call_global, ByondError, ByondValue, ByondValueType};

use crate::{
    cache::object_proc::object_proccall_function,
    traits::{AsPrintedExternal, AsPrintedExternalResult},
    wrappers::{
        wrapped_read_list_index, wrapped_read_var, wrapped_write_list_index, wrapped_write_var,
    },
};

use mlua::{
    prelude::LuaValue, AnyUserData, IntoLua, IntoLuaMulti, MetaMethod, MultiValue, UserData,
    UserDataMethods,
};

mod indexing;

#[derive(Clone)]
pub struct ByondObject(pub(crate) ByondValue);

impl ByondObject {
    pub fn new(value: ByondValue) -> Self {
        // meowtonin 0.5's ByondValue already owns a persistent BYOND reference
        // and decrefs on drop, so no manual inc_ref/dec_ref is needed here.
        Self(value)
    }
}

impl UserData for ByondObject {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Eq, |lua, this, other: LuaValue| {
            with_value(lua, other, |right| Ok(this.0 == *right))
        });
        methods.add_meta_method(MetaMethod::Len, |_, this, ()| {
            if this.0.is_list() {
                this.0.length().into_printed_external()
            } else {
                Err(ByondError::NotAList.into_printed_external())
            }
        });
        methods.add_meta_function(MetaMethod::Iter, |lua, ud: AnyUserData| {
            if ud.borrow::<ByondObject>()?.0.is_list() {
                Ok((
                    lua.create_function(|lua, (this, last_index): (AnyUserData, usize)| {
                        let obj = this.borrow::<ByondObject>()?;
                        let index = last_index + 1;
                        if index > obj.0.length().into_printed_external()? {
                            return Ok(MultiValue::new());
                        }
                        let item = obj
                            .0
                            .read_list_index::<Value>(&index)
                            .into_printed_external()?;
                        drop(obj);
                        (index, item).into_lua_multi(lua)
                    })?,
                    ud,
                    0,
                ))
            } else {
                Err(ByondError::NotAList.into_printed_external())
            }
        });
        methods.add_meta_function(MetaMethod::ToString, |lua, Value(this)| {
            let bytes = this.get_string_bytes().into_printed_external()?;
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            lua.create_string(&bytes[..end])
        });
        methods.add_meta_function(
            MetaMethod::NewIndex,
            |_, (Value(ref this), Value(ref index), Value(ref value))| {
                validate_index(this, index).and_then(|()| {
                    if this.is_list() {
                        wrapped_write_list_index(this, index, value).into_printed_external()
                    } else {
                        wrapped_write_var(this, index.get_string().unwrap(), value)
                            .into_printed_external()
                    }
                })
            },
        );
        methods.add_meta_function(
            MetaMethod::Index,
            |lua, (Value(ref this), Value(ref index))| {
                validate_index(this, index).and_then(|()| {
                    if this.is_list() {
                        wrapped_read_list_index(this, index)
                            .into_printed_external()
                            .and_then(|v| v.into_lua(lua))
                    } else if (ByondValueType::PROC_DEFINABLE_TYPES.contains(&this.get_type())
                        || this == ByondValue::world())
                        && call_global::<bool>("_hascall", [this, index]).into_printed_external()?
                    {
                        object_proccall_function(lua, index.get_string().unwrap())
                            .and_then(|v| v.into_lua(lua))
                    } else {
                        wrapped_read_var(this, index.get_string().unwrap())
                            .into_printed_external()
                            .and_then(|v| v.into_lua(lua))
                    }
                })
            },
        );
    }
}
