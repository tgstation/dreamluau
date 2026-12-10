use meowtonin::{ByondResult, ByondValue, FromByond};
use mlua::{
    prelude::{LuaResult, LuaValue},
    AnyUserData, Lua, Table,
};

use crate::value::{ByondObject, Value};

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

/// Get the userdata cache for this state.
///
/// The cache is a weak table of userdata indexed by DM reference IDs.
pub fn get_userdata_cache(lua: &Lua) -> LuaResult<Table> {
    lua.named_registry_value("userdata_cache")
        .and_then(|value| match value {
            LuaValue::Table(table) => Ok(table),
            _ => lua.create_table().and_then(|table| {
                lua.create_table()
                    .and_then(|metatable| {
                        metatable
                            .raw_set("__mode", "v")
                            .and_then(|()| table.set_metatable(Some(metatable)))
                    })
                    .and_then(|()| {
                        lua.set_named_registry_value("userdata_cache", table.clone())
                            .map(|()| table)
                    })
            }),
        })
}

/// Get or create cached userdata for the passed in DM value.
///
/// Moving the owned `ByondValue` into the userdata keeps its BYOND reference alive until Lua
/// garbage collects the userdata (or `drop_cached_userdata` clears it).
pub fn get_or_create_cached_userdata(Value(value): Value, lua: &Lua) -> LuaResult<AnyUserData> {
    get_userdata_cache(lua).and_then(|cache| {
        let id = LuaValue::Number(UserdataCacheKey::from_value(&value).0);
        cache
            .raw_get(id.clone())
            .and_then(|cache_value| match cache_value {
                LuaValue::UserData(ud) => Ok(ud),
                _ => lua
                    .create_userdata(ByondObject::new(value))
                    .and_then(|ud| cache.raw_set(id, ud.clone()).map(|()| ud)),
            })
    })
}

pub fn drop_cached_userdata(key: UserdataCacheKey, lua: &Lua) -> LuaResult<()> {
    get_userdata_cache(lua).and_then(|cache| {
        cache.raw_get::<Option<AnyUserData>>(key.0).and_then(|opt| {
            if let Some(ud) = opt {
                cache.raw_remove(key.0)?;
                ud.take::<ByondObject>()?;
            }
            Ok(())
        })
    })
}
