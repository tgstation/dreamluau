use super::finalize_readonly;
use crate::value::{convert_from_table, convert_to_table, with_value, Value};
use meowtonin::{ByondError, ByondValue, ByondValueType, ToByond};
use mlua::{
    prelude::{LuaResult, LuaValue},
    ExternalError, ExternalResult, Lua, Table, Variadic,
};

fn ensure_list(this: &ByondValue) -> LuaResult<()> {
    if this.is_list() {
        Ok(())
    } else {
        Err(ByondError::NotAList.into_lua_err())
    }
}

fn add(_: &Lua, (Value(this), items): (Value, Variadic<Value>)) -> LuaResult<Value> {
    ensure_list(&this)?;
    this.call::<Value>("Add", items).into_lua_err()
}

fn copy(
    _: &Lua,
    (Value(this), start, end): (Value, Option<isize>, Option<isize>),
) -> LuaResult<Value> {
    ensure_list(&this)?;
    this.call::<Value>("Copy", [start, end]).into_lua_err()
}

fn cut(
    _: &Lua,
    (Value(this), start, end): (Value, Option<isize>, Option<isize>),
) -> LuaResult<Value> {
    ensure_list(&this)?;
    this.call::<Value>("Cut", [start, end]).into_lua_err()
}

fn find(
    _: &Lua,
    (Value(this), Value(elem), start, end): (Value, Value, Option<isize>, Option<isize>),
) -> LuaResult<Value> {
    ensure_list(&this)?;
    let start = start.to_byond().into_lua_err()?;
    let end = end.to_byond().into_lua_err()?;
    this.call::<Value>("Find", [elem, start, end])
        .into_lua_err()
}

fn insert(
    _: &Lua,
    (Value(this), index, items): (Value, isize, Variadic<Value>),
) -> LuaResult<Value> {
    ensure_list(&this)?;
    let index = index.to_byond().into_lua_err()?;
    let mut args = Vec::with_capacity(1 + items.len());
    args.push(Value(index));
    args.extend(items);
    this.call::<Value>("Insert", args).into_lua_err()
}

fn join(
    _: &Lua,
    (Value(this), glue, start, end): (Value, String, Option<isize>, Option<isize>),
) -> LuaResult<Value> {
    ensure_list(&this)?;
    let start = start.to_byond().into_lua_err()?;
    let end = end.to_byond().into_lua_err()?;
    this.call::<Value>("Join", [ByondValue::new_string_owned(glue), start, end])
        .into_lua_err()
}

fn remove(_: &Lua, (Value(this), items): (Value, Variadic<Value>)) -> LuaResult<Value> {
    ensure_list(&this)?;
    this.call::<Value>("Remove", items).into_lua_err()
}

fn remove_all(_: &Lua, (Value(this), items): (Value, Variadic<Value>)) -> LuaResult<Value> {
    ensure_list(&this)?;
    this.call::<Value>("RemoveAll", items).into_lua_err()
}

fn splice(
    _: &Lua,
    (Value(this), start, end, items): (Value, Option<isize>, Option<isize>, Variadic<Value>),
) -> LuaResult<Value> {
    ensure_list(&this)?;
    let start = start.to_byond().into_lua_err()?;
    let end = end.to_byond().into_lua_err()?;
    let mut args = Vec::with_capacity(2 + items.len());
    args.push(Value(start));
    args.push(Value(end));
    args.extend(items);
    this.call::<Value>("Splice", args).into_lua_err()
}

fn swap(_: &Lua, (Value(this), index1, index2): (Value, isize, isize)) -> LuaResult<Value> {
    ensure_list(&this)?;
    this.call::<Value>("Swap", [index1, index2]).into_lua_err()
}

fn filter(lua: &Lua, (this, type_): (LuaValue, String)) -> LuaResult<Value> {
    with_value(lua, this, |this| {
        let filtered = if matches!(
            this.get_type(),
            ByondValueType::List | ByondValueType::Alist
        ) {
            let pairs: Vec<(ByondValue, ByondValue)> = this
                .iter()
                .into_lua_err()?
                .filter(|(key, _)| key.is_type(&type_))
                .collect();
            pairs.to_byond().into_lua_err()?
        } else {
            let items: Vec<ByondValue> = this
                .values()
                .into_lua_err()?
                .filter(|item| item.is_type(&type_))
                .collect();
            items.to_byond().into_lua_err()?
        };
        Ok(Value(filtered))
    })
}

pub fn register(lua: &Lua) -> LuaResult<Table> {
    let table = lua.create_table_with_capacity(0, 13)?;
    table.raw_set("add", lua.create_function(add)?)?;
    table.raw_set("copy", lua.create_function(copy)?)?;
    table.raw_set("cut", lua.create_function(cut)?)?;
    table.raw_set("find", lua.create_function(find)?)?;
    table.raw_set("insert", lua.create_function(insert)?)?;
    table.raw_set("join", lua.create_function(join)?)?;
    table.raw_set("remove", lua.create_function(remove)?)?;
    table.raw_set("remove_all", lua.create_function(remove_all)?)?;
    table.raw_set("splice", lua.create_function(splice)?)?;
    table.raw_set("swap", lua.create_function(swap)?)?;
    table.raw_set("from_table", lua.create_function(convert_from_table)?)?;
    table.raw_set("to_table", lua.create_function(convert_to_table)?)?;
    table.raw_set("filter", lua.create_function(filter)?)?;
    finalize_readonly(lua, &table, None)?;
    Ok(table)
}
