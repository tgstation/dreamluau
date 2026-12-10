use std::collections::HashMap;

use crate::{
    traits::AsPrintedExternalResult,
    value::{convert_from_table, convert_to_table, with_value, Value},
};

use super::LuaModule;
use meowtonin::{ByondError, ByondValue, ByondValueType, ToByond};
use mlua::{
    prelude::{LuaResult, LuaValue},
    IntoLua, Lua, Variadic,
};

/// Unit struct for DM list procs and conversion to/from lua tables
pub struct ListModule;

impl ListModule {
    fn add(_: &Lua, (Value(this), items): (Value, Variadic<Value>)) -> LuaResult<Value> {
        if this.is_list() {
            this.call::<Value>("Add", items)
        } else {
            Err(ByondError::NotAList)
        }
        .into_printed_external()
    }

    fn copy(
        _: &Lua,
        (Value(this), start, end): (Value, Option<isize>, Option<isize>),
    ) -> LuaResult<Value> {
        if this.is_list() {
            this.call::<Value>("Copy", [start, end])
        } else {
            Err(ByondError::NotAList)
        }
        .into_printed_external()
    }

    fn cut(
        _: &Lua,
        (Value(this), start, end): (Value, Option<isize>, Option<isize>),
    ) -> LuaResult<Value> {
        if this.is_list() {
            this.call::<Value>("Cut", [start, end])
        } else {
            Err(ByondError::NotAList)
        }
        .into_printed_external()
    }

    fn find(
        _: &Lua,
        (Value(this), Value(elem), start, end): (Value, Value, Option<isize>, Option<isize>),
    ) -> LuaResult<Value> {
        if this.is_list() {
            start.to_byond().and_then(|start| {
                end.to_byond()
                    .and_then(|end| this.call::<Value>("Find", [elem, start, end]))
            })
        } else {
            Err(ByondError::NotAList)
        }
        .into_printed_external()
    }

    fn insert(
        _: &Lua,
        (Value(this), index, items): (Value, isize, Variadic<Value>),
    ) -> LuaResult<Value> {
        if this.is_list() {
            index.to_byond().and_then(|index| {
                let mut args = Vec::with_capacity(1 + items.len());
                args.push(Value(index));
                args.extend(items);
                this.call::<Value>("Insert", args)
            })
        } else {
            Err(ByondError::NotAList)
        }
        .into_printed_external()
    }

    fn join(
        _: &Lua,
        (Value(this), glue, start, end): (Value, String, Option<isize>, Option<isize>),
    ) -> LuaResult<Value> {
        if this.is_list() {
            start.to_byond().and_then(|start| {
                end.to_byond().and_then(|end| {
                    this.call::<Value>("Join", [ByondValue::new_string_owned(glue), start, end])
                })
            })
        } else {
            Err(ByondError::NotAList)
        }
        .into_printed_external()
    }

    fn remove(_: &Lua, (Value(this), items): (Value, Variadic<Value>)) -> LuaResult<Value> {
        if this.is_list() {
            this.call::<Value>("Remove", items)
        } else {
            Err(ByondError::NotAList)
        }
        .into_printed_external()
    }

    fn remove_all(_: &Lua, (Value(this), items): (Value, Variadic<Value>)) -> LuaResult<Value> {
        if this.is_list() {
            this.call::<Value>("RemoveAll", items)
        } else {
            Err(ByondError::NotAList)
        }
        .into_printed_external()
    }

    fn splice(
        _: &Lua,
        (Value(this), start, end, items): (Value, Option<isize>, Option<isize>, Variadic<Value>),
    ) -> LuaResult<Value> {
        if this.is_list() {
            start.to_byond().and_then(|start| {
                end.to_byond().and_then(|end| {
                    let mut args = Vec::with_capacity(2 + items.len());
                    args.push(Value(start));
                    args.push(Value(end));
                    args.extend(items);
                    this.call::<Value>("Splice", args)
                })
            })
        } else {
            Err(ByondError::NotAList)
        }
        .into_printed_external()
    }

    fn swap(_: &Lua, (Value(this), index1, index2): (Value, isize, isize)) -> LuaResult<Value> {
        if this.is_list() {
            this.call::<Value>("Swap", [index1, index2])
        } else {
            Err(ByondError::NotAList)
        }
        .into_printed_external()
    }

    fn filter(lua: &Lua, (this, type_): (LuaValue, String)) -> LuaResult<Value> {
        with_value(lua, this, |this| {
            let result = if matches!(
                this.get_type(),
                ByondValueType::List | ByondValueType::Alist
            ) {
                this.iter()
                    .map(|iter| {
                        iter.filter(|(key, _)| key.is_type(&type_))
                            .collect::<Vec<(ByondValue, ByondValue)>>()
                    })
                    .and_then(|vec| vec.to_byond())
            } else {
                this.values()
                    .map(|iter| {
                        iter.filter(|item| item.is_type(&type_))
                            .collect::<Vec<ByondValue>>()
                    })
                    .and_then(|vec| vec.to_byond())
            };
            result.map(Value).into_printed_external()
        })
    }
}

impl LuaModule for ListModule {
    fn create_items(&self, lua: &Lua) -> LuaResult<Vec<(&str, LuaValue)>> {
        Ok(vec![
            ("add", lua.create_function(Self::add)?.into_lua(lua)?),
            ("copy", lua.create_function(Self::copy)?.into_lua(lua)?),
            ("cut", lua.create_function(Self::cut)?.into_lua(lua)?),
            ("find", lua.create_function(Self::find)?.into_lua(lua)?),
            ("insert", lua.create_function(Self::insert)?.into_lua(lua)?),
            ("join", lua.create_function(Self::join)?.into_lua(lua)?),
            ("remove", lua.create_function(Self::remove)?.into_lua(lua)?),
            (
                "remove_all",
                lua.create_function(Self::remove_all)?.into_lua(lua)?,
            ),
            ("splice", lua.create_function(Self::splice)?.into_lua(lua)?),
            ("swap", lua.create_function(Self::swap)?.into_lua(lua)?),
            (
                "from_table",
                lua.create_function(convert_from_table)?.into_lua(lua)?,
            ),
            (
                "to_table",
                lua.create_function(convert_to_table)?.into_lua(lua)?,
            ),
            ("filter", lua.create_function(Self::filter)?.into_lua(lua)?),
        ])
    }

    fn create_metamethods(&self, _: &Lua) -> LuaResult<HashMap<&'static str, LuaValue>> {
        Ok(HashMap::from([("__metatable", LuaValue::Boolean(false))]))
    }
}
