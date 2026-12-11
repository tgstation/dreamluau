use super::super::{with_value, Value};
use super::ConversionBudget;
use crate::cache::userdata::{get_or_create_cached_userdata, get_or_create_limited_userdata};
use crate::state::{api::find_matching_object_api, state_config};
use meowtonin::{ByondError, ByondValue, ByondValueType, FromByond};
use mlua::{
    prelude::{IntoLua, LuaResult, LuaValue},
    ExternalError, ExternalResult, Lua, Table,
};
use rustc_hash::FxHashMap;
use std::ffi::CString;

pub fn convert_to_table(lua: &Lua, (list, deep): (LuaValue, Option<bool>)) -> LuaResult<Table> {
    with_value(lua, list, |list| {
        convert_to_table_impl(lua, list, &mut FxHashMap::default(), deep.unwrap_or(false))
    })
}

fn populate_assoc_entries(
    lua: &Lua,
    table: &Table,
    entries: impl Iterator<Item = (ByondValue, ByondValue)>,
    visited: &mut FxHashMap<ByondValue, Table>,
    deep: bool,
) -> LuaResult<()> {
    for (index, (key, value)) in entries.enumerate() {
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
    Ok(())
}

fn convert_to_table_impl(
    lua: &Lua,
    list: &ByondValue,
    visited: &mut FxHashMap<ByondValue, Table>,
    deep: bool,
) -> LuaResult<Table> {
    if !list.is_list() {
        return Err(ByondError::NotAList.into_lua_err());
    }
    if let Some(table) = visited.get(list) {
        return Ok(table.clone());
    }
    let list_type = list.get_type();
    if matches!(list_type, ByondValueType::List | ByondValueType::Alist) {
        let pairs = list.read_assoc_list().into_lua_err()?;
        let nrec = pairs.iter().filter(|[_, v]| !v.is_null()).count();
        let table = lua.create_table_with_capacity(pairs.len() - nrec, nrec)?;
        visited.insert(list.clone(), table.clone());
        populate_assoc_entries(
            lua,
            &table,
            pairs.into_iter().map(|[k, v]| (k, v)),
            visited,
            deep,
        )?;
        Ok(table)
    } else if ByondValueType::VARS_TYPES.contains(&list_type) {
        let entries = list.iter().into_lua_err()?;
        let table = lua.create_table_with_capacity(0, entries.size_hint().0)?;
        visited.insert(list.clone(), table.clone());
        populate_assoc_entries(lua, &table, entries, visited, deep)?;
        Ok(table)
    } else {
        // Pseudo-lists like contents/overlays have no associated values and
        // BYOND errors if indexed by element.
        let items = list.read_list().into_lua_err()?;
        let table = lua.create_table_with_capacity(items.len(), 0)?;
        visited.insert(list.clone(), table.clone());
        for (index, item) in items.into_iter().enumerate() {
            let converted_item = if item.is_list() && deep {
                LuaValue::Table(convert_to_table_impl(lua, &item, visited, deep)?)
            } else {
                Value(item).into_lua(lua)?
            };
            table.raw_set(LuaValue::Number((index + 1) as f64), converted_item)?;
        }
        Ok(table)
    }
}

fn convert_to_table_isolated(
    lua: &Lua,
    list: &ByondValue,
    visited: &mut FxHashMap<ByondValue, Table>,
    budget: &mut ConversionBudget,
) -> LuaResult<Table> {
    if let Some(table) = visited.get(list) {
        return Ok(table.clone());
    }
    budget.enter_table()?;
    let result = (|| {
        let pairs = list.read_assoc_list().into_lua_err()?;
        budget.consume_entries(pairs.len())?;
        let nrec = pairs.iter().filter(|[_, v]| !v.is_null()).count();
        let table = lua.create_table_with_capacity(pairs.len() - nrec, nrec)?;
        visited.insert(list.clone(), table.clone());
        for (index, [key, value]) in pairs.into_iter().enumerate() {
            let value_is_null = value.is_null();
            let converted_key = into_lua_isolated(key, lua, visited, budget)?;
            if value_is_null {
                table.raw_set(LuaValue::Number((index + 1) as f64), converted_key)?;
            } else if !converted_key.is_nil() {
                let converted_value = into_lua_isolated(value, lua, visited, budget)?;
                table.raw_set(converted_key, converted_value)?;
            }
        }
        Ok(table)
    })();
    budget.exit_table();
    result
}

fn into_lua_isolated(
    value: ByondValue,
    lua: &Lua,
    visited: &mut FxHashMap<ByondValue, Table>,
    budget: &mut ConversionBudget,
) -> LuaResult<LuaValue> {
    if value.is_null() {
        return Ok(LuaValue::Nil);
    }
    if value.is_number() {
        return Ok(LuaValue::Number(value.get_number().unwrap() as f64));
    }
    if value.is_string() {
        return CString::from_byond_ref(&value)
            .into_lua_err()?
            .into_lua(lua);
    }
    if matches!(
        value.get_type(),
        ByondValueType::List | ByondValueType::Alist
    ) {
        return Ok(LuaValue::Table(convert_to_table_isolated(
            lua, &value, visited, budget,
        )?));
    }
    if let Some(api) = find_matching_object_api(lua, &value) {
        let state_id = state_config(lua).state_id;
        return get_or_create_limited_userdata(value, api, state_id, lua)?.into_lua(lua);
    }
    Ok(LuaValue::Nil)
}

impl IntoLua for Value {
    fn into_lua(self, lua: &Lua) -> LuaResult<LuaValue> {
        if self.0.is_null() {
            return Ok(LuaValue::Nil);
        }
        if self.0.is_number() {
            return Ok(LuaValue::Number(self.0.get_number().unwrap() as f64));
        }
        if self.0.is_string() {
            return CString::from_byond_ref(&self.0)
                .into_lua_err()?
                .into_lua(lua);
        }
        if state_config(lua).isolated {
            let mut visited = FxHashMap::default();
            let mut budget = ConversionBudget::for_lua(lua);
            into_lua_isolated(self.0, lua, &mut visited, &mut budget)
        } else {
            get_or_create_cached_userdata(self, lua)?.into_lua(lua)
        }
    }
}
