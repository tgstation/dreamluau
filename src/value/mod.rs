pub use conversion::{
    convert_from_table, convert_lua_args_with_budget, convert_to_table, safe_convert_from_table,
    safe_convert_lua_value_with_budget, ConversionBudget, ConversionVariant,
};
use meowtonin::{ByondResult, ByondValue, FromByond, ToByond};
use mlua::prelude::{FromLua, Lua, LuaResult, LuaValue};
pub use object::{create_list_iter_fn, ByondObject, LimitedObject};
use std::borrow::Cow;

mod conversion;
mod object;

#[repr(transparent)]
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct Value(pub ByondValue);

impl ToByond for Value {
    fn to_byond(&self) -> ByondResult<ByondValue> {
        Ok(self.0.clone())
    }

    fn to_byond_borrowed(&self) -> ByondResult<Cow<'_, ByondValue>> {
        Ok(Cow::Borrowed(&self.0))
    }

    fn into_byond_cow<'a>(self) -> ByondResult<Cow<'a, ByondValue>> {
        Ok(Cow::Owned(self.0))
    }
}

impl ToByond for &Value {
    fn to_byond(&self) -> ByondResult<ByondValue> {
        Ok(self.0.clone())
    }

    fn to_byond_borrowed(&self) -> ByondResult<Cow<'_, ByondValue>> {
        Ok(Cow::Borrowed(&self.0))
    }

    fn into_byond_cow<'a>(self) -> ByondResult<Cow<'a, ByondValue>>
    where
        Self: 'a,
    {
        Ok(Cow::Borrowed(&self.0))
    }
}

impl FromByond for Value {
    fn from_byond(value: ByondValue) -> ByondResult<Self> {
        Ok(Self(value))
    }
}

impl<S: AsRef<str>> From<S> for Value {
    fn from(value: S) -> Self {
        Self(ByondValue::new_string(value.as_ref()))
    }
}

/// Borrows the underlying `ByondValue` directly when `value` is a live `ByondObject`
/// userdata, avoiding a refcount round trip.
///
/// Only call this when `f` cannot re-enter DM code, since a re-entrant
/// `clear_ref_userdata` on the same userdata would fail to borrow it mutably.
pub fn with_value<R>(
    lua: &Lua,
    value: LuaValue,
    f: impl FnOnce(&ByondValue) -> LuaResult<R>,
) -> LuaResult<R> {
    if let LuaValue::UserData(ref ud) = value {
        if let Ok(obj) = ud.borrow::<ByondObject>() {
            return f(&obj.0);
        }
    }
    let Value(val) = Value::from_lua(value, lua)?;
    f(&val)
}
