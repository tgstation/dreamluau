use super::super::{with_value, Value};
use crate::cache::userdata::get_or_create_cached_userdata;

use mlua::{
    prelude::{IntoLua, LuaResult, LuaValue},
    Lua, Table,
};

use std::{collections::HashMap, ffi::CString};

use meowtonin::{ByondError, ByondValue, ByondValueType, FromByond};

use crate::traits::{AsPrintedExternal, AsPrintedExternalResult};

pub fn convert_to_table(lua: &Lua, (list, deep): (LuaValue, Option<bool>)) -> LuaResult<Table> {
    with_value(lua, list, |list| {
        convert_to_table_impl(lua, list, &mut HashMap::new(), deep.unwrap_or(false))
    })
}

fn convert_to_table_impl(
    lua: &Lua,
    list: &ByondValue,
    visited: &mut HashMap<ByondValue, Table>,
    deep: bool,
) -> LuaResult<Table> {
    if !list.is_list() {
        return Err(ByondError::NotAList.into_printed_external());
    }
    if let Some(table) = visited.get(list) {
        return Ok(table.clone());
    }
    let table = lua.create_table()?;
    visited.insert(list.clone(), table.clone());
    let list_type = list.get_type();
    let supports_assoc = matches!(list_type, ByondValueType::List | ByondValueType::Alist)
        || ByondValueType::VARS_TYPES.contains(&list_type);
    if supports_assoc {
        for (index, (key, value)) in list.iter().into_printed_external()?.enumerate() {
            let value_is_null = value.is_null();
            let converted_key = if key.is_list() && deep {
                LuaValue::Table(convert_to_table_impl(lua, &key, visited, deep)?)
            } else {
                Value(key).into_lua(lua)?
            };
            if value_is_null {
                table.raw_set(LuaValue::Number((index + 1) as f64), converted_key)?;
            } else {
                let converted_value = if value.is_list() && deep {
                    LuaValue::Table(convert_to_table_impl(lua, &value, visited, deep)?)
                } else {
                    Value(value).into_lua(lua)?
                };
                table.raw_set(converted_key, converted_value)?;
            }
        }
    } else {
        // Pseudo-lists like contents/overlays have no associated values and
        // BYOND errors if indexed by element.
        for (index, item) in list.values().into_printed_external()?.enumerate() {
            let converted_item = if item.is_list() && deep {
                LuaValue::Table(convert_to_table_impl(lua, &item, visited, deep)?)
            } else {
                Value(item).into_lua(lua)?
            };
            table.raw_set(LuaValue::Number((index + 1) as f64), converted_item)?;
        }
    }
    Ok(table)
}

impl IntoLua for Value {
    fn into_lua(self, lua: &Lua) -> LuaResult<LuaValue> {
        if self.0.is_null() {
            return Ok(LuaValue::Nil);
        };
        if self.0.is_number() {
            return Ok(LuaValue::Number(self.0.get_number().unwrap() as f64));
        };
        if self.0.is_string() {
            return CString::from_byond_ref(&self.0)
                .into_printed_external()?
                .into_lua(lua);
        };
        // If isolated, never allow any sort of userdata to be exposed.
        let isolate = lua.named_registry_value::<bool>("isolated")?;
        if isolate {
            Ok(LuaValue::Nil)
        } else {
            get_or_create_cached_userdata(self, lua)?.into_lua(lua)
        }
    }
}
