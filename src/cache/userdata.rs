use crate::{
    state::api::ObjectApi,
    value::{ByondObject, LimitedObject, Value},
};
use meowtonin::{ByondResult, ByondValue, FromByond};
use mlua::{
    prelude::{LuaResult, LuaValue},
    AnyUserData, Lua, Table,
};
use std::rc::Rc;

/// Weak-table key derived from a DM value's tag and ref ID.
///
/// Safe because a DM value only has 40 non-junk bits, which fits in the
/// 52-bit mantissa of an f64 (stored as raw bits, so bit-exact).
#[derive(Copy, Clone)]
pub struct UserdataCacheKey(f64);

impl UserdataCacheKey {
    pub fn from_value(value: &ByondValue) -> Self {
        Self(f64::from_bits(
            ((value.0.type_ as u64) << 32) | unsafe { value.0.data.ref_ } as u64,
        ))
    }
}

impl FromByond for UserdataCacheKey {
    // Only reads tag + ref bits from the CByondValue, so plain /list reads can
    // skip IncRef/DecRef on every item.
    const CONVERTS_WITHOUT_DM: bool = true;

    fn from_byond(value: ByondValue) -> ByondResult<Self> {
        Ok(Self::from_value(&value))
    }

    fn from_byond_ref(value: &ByondValue) -> ByondResult<Self> {
        Ok(Self::from_value(value))
    }
}

fn get_existing_userdata_cache(lua: &Lua) -> LuaResult<Option<Table>> {
    match lua.named_registry_value("userdata_cache")? {
        LuaValue::Table(table) => Ok(Some(table)),
        _ => Ok(None),
    }
}

/// Get or create the userdata cache for this state.
///
/// The cache is a weak table of userdata indexed by DM reference IDs.
fn get_userdata_cache(lua: &Lua) -> LuaResult<Table> {
    if let Some(table) = get_existing_userdata_cache(lua)? {
        return Ok(table);
    }
    let table = lua.create_table()?;
    let metatable = lua.create_table_with_capacity(0, 1)?;
    metatable.raw_set("__mode", "v")?;
    table.set_metatable(Some(metatable))?;
    lua.set_named_registry_value("userdata_cache", table.clone())?;
    Ok(table)
}

/// Get or create cached userdata for the passed in DM value.
///
/// Moving the owned `ByondValue` into the userdata keeps its BYOND reference alive until Lua
/// garbage collects the userdata (or `drop_cached_userdata_batch` clears it).
pub fn get_or_create_cached_userdata(Value(value): Value, lua: &Lua) -> LuaResult<AnyUserData> {
    let cache = get_userdata_cache(lua)?;
    let id = LuaValue::Number(UserdataCacheKey::from_value(&value).0);
    if let LuaValue::UserData(ud) = cache.raw_get(id.clone())? {
        return Ok(ud);
    }
    let ud = lua.create_userdata(ByondObject::new(value))?;
    cache.raw_set(id, ud.clone())?;
    Ok(ud)
}

pub fn get_or_create_limited_userdata(
    value: ByondValue,
    api: Rc<ObjectApi>,
    state_id: i32,
    lua: &Lua,
) -> LuaResult<AnyUserData> {
    let cache = get_userdata_cache(lua)?;
    let id = LuaValue::Number(UserdataCacheKey::from_value(&value).0);
    if let LuaValue::UserData(ud) = cache.raw_get(id.clone())? {
        if ud
            .borrow::<LimitedObject>()
            .is_ok_and(|existing| Rc::ptr_eq(&existing.api, &api))
        {
            return Ok(ud);
        }
    }
    let ud = lua.create_userdata(LimitedObject::new(value, api, state_id))?;
    cache.raw_set(id, ud.clone())?;
    Ok(ud)
}

pub fn drop_cached_userdata_batch(keys: &[UserdataCacheKey], lua: &Lua) -> LuaResult<()> {
    let Some(cache) = get_existing_userdata_cache(lua)? else {
        return Ok(());
    };
    for &key in keys {
        if let Some(ud) = cache.raw_get::<Option<AnyUserData>>(key.0)? {
            cache.raw_remove(key.0)?;
            if ud.is::<ByondObject>() {
                ud.take::<ByondObject>()?;
            } else if ud.is::<LimitedObject>() {
                ud.take::<LimitedObject>()?;
            }
        }
    }
    Ok(())
}
