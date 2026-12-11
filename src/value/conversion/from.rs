use super::super::{ByondObject, LimitedObject, Value};
use crate::state::state_config;
use meowtonin::{ByondError, ByondResult, ByondValue, FromByond, ToByond};
use mlua::{
    prelude::{FromLua, Lua, LuaError, LuaResult, LuaValue},
    ExternalError, ExternalResult, Table, Variadic,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::os::raw::c_void;

pub struct ConversionBudget {
    depth: usize,
    max_depth: Option<usize>,
    remaining_entries: Option<usize>,
}

impl ConversionBudget {
    pub fn for_lua(lua: &Lua) -> Self {
        let cfg = state_config(lua);
        Self {
            depth: 0,
            max_depth: cfg.max_conversion_depth,
            remaining_entries: cfg.max_conversion_entries,
        }
    }

    pub(crate) fn enter_table(&mut self) -> LuaResult<()> {
        if let Some(max) = self.max_depth {
            if self.depth >= max {
                return Err(LuaError::external(format!(
                    "table nesting depth exceeds limit of {max}"
                )));
            }
        }
        self.depth += 1;
        Ok(())
    }

    pub(crate) fn exit_table(&mut self) {
        self.depth -= 1;
    }

    pub(crate) fn consume_entries(&mut self, count: usize) -> LuaResult<()> {
        if let Some(remaining) = self.remaining_entries.as_mut() {
            if count > *remaining {
                return Err(LuaError::external("table exceeds conversion entry limit"));
            }
            *remaining -= count;
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq)]
pub struct ConversionKVP {
    pub key: ConversionVariant,
    pub value: ConversionVariant,
}

impl ToByond for ConversionKVP {
    fn to_byond(&self) -> ByondResult<ByondValue> {
        vec![
            ("key", self.key.to_byond()?),
            ("value", self.value.to_byond()?),
        ]
        .to_byond()
    }
}

#[derive(Clone, PartialEq)]
pub enum ConversionVariant {
    None,
    ConversionError,
    Function,
    Thread,
    Userdata,
    ErrorAsValue,
    List(Vec<Option<ConversionKVP>>),
}

impl ToByond for ConversionVariant {
    fn to_byond(&self) -> ByondResult<ByondValue> {
        match self {
            Self::None => Ok(ByondValue::NULL),
            Self::ConversionError => Ok(ByondValue::new_string("error")),
            Self::Function => Ok(ByondValue::new_string("function")),
            Self::Thread => Ok(ByondValue::new_string("thread")),
            Self::Userdata => Ok(ByondValue::new_string("userdata")),
            Self::ErrorAsValue => Ok(ByondValue::new_string("error_as_value")),
            Self::List(vec) => vec.to_byond(),
        }
    }
}

fn as_positive_list_index(value: &LuaValue) -> Option<i32> {
    match value {
        LuaValue::Integer(i) if *i >= 1 => Some(*i),
        LuaValue::Number(n) if n.fract() == 0.0 && (1.0..=(i32::MAX as f64)).contains(n) => {
            Some(*n as i32)
        }
        _ => None,
    }
}

fn key_sort_rank(value: &LuaValue) -> (u8, i32, f64) {
    match value {
        LuaValue::Integer(i) => (0, *i, 0.0),
        LuaValue::Number(n)
            if n.fract() == 0.0 && (i32::MIN as f64..=i32::MAX as f64).contains(n) =>
        {
            (0, *n as i32, 0.0)
        }
        LuaValue::Number(n) => (1, 0, *n),
        _ => (2, 0, 0.0),
    }
}

fn convert_lua_value(
    lua: &Lua,
    value: LuaValue,
    safe: bool,
    visited: &mut FxHashMap<*const c_void, Value>,
    budget: &mut ConversionBudget,
    dedup_errors: Option<&mut FxHashSet<String>>,
) -> LuaResult<(Value, ConversionVariant)> {
    match value {
        LuaValue::Table(t) => convert_from_table_impl(lua, t, safe, visited, budget),
        LuaValue::Function(ref f) if safe => Ok((
            Value(ByondValue::new_string_owned(format!(
                "{}: {:p}",
                f.info()
                    .name
                    .unwrap_or_else(|| String::from("anonymous function")),
                value.to_pointer()
            ))),
            ConversionVariant::Function,
        )),
        LuaValue::Thread(_) if safe => Ok((
            Value(ByondValue::new_string_owned(format!(
                "{:p}",
                value.to_pointer()
            ))),
            ConversionVariant::Thread,
        )),
        LuaValue::UserData(ref ud)
            if !ud.is::<ByondObject>() && !ud.is::<LimitedObject>() && safe =>
        {
            Ok((
                Value(ByondValue::new_string_owned(format!(
                    "{:p}",
                    value.to_pointer()
                ))),
                ConversionVariant::Userdata,
            ))
        }
        LuaValue::Error(e) if safe => Ok((
            Value(ByondValue::new_string_owned(e.to_string())),
            ConversionVariant::ErrorAsValue,
        )),
        anything_else => match Value::from_lua(anything_else, lua) {
            Ok(v) => Ok((v, ConversionVariant::None)),
            Err(e) if safe => {
                let mut err_string = e.to_string();
                if let Some(seen) = dedup_errors {
                    while seen.contains(&err_string) {
                        err_string.push(' ');
                    }
                    seen.insert(err_string.clone());
                }
                Ok((
                    Value(ByondValue::new_string_owned(err_string)),
                    ConversionVariant::ConversionError,
                ))
            }
            Err(e) => Err(e),
        },
    }
}

pub fn safe_convert_lua_value_with_budget(
    lua: &Lua,
    value: LuaValue,
    budget: &mut ConversionBudget,
) -> (Value, ConversionVariant) {
    convert_lua_value(lua, value, true, &mut FxHashMap::default(), budget, None).unwrap()
}

pub fn convert_lua_args_with_budget(lua: &Lua, args: Variadic<LuaValue>) -> LuaResult<ByondValue> {
    let mut budget = ConversionBudget::for_lua(lua);
    budget.consume_entries(args.len())?;
    let mut converted = Vec::with_capacity(args.len());
    for arg in args {
        let (val, _) = convert_lua_value(
            lua,
            arg,
            false,
            &mut FxHashMap::default(),
            &mut budget,
            None,
        )?;
        converted.push(val);
    }
    converted.to_byond().into_lua_err()
}

pub fn convert_from_table(lua: &Lua, table: Table) -> LuaResult<Value> {
    let mut budget = ConversionBudget::for_lua(lua);
    convert_from_table_impl(lua, table, false, &mut FxHashMap::default(), &mut budget)
        .map(|(v, _)| v)
}

/// Converts a table to a list, ignoring errors, but potentially risking skipping entries.
///
/// Out-of-bounds writes will be skipped.
///
/// Assoc keys that fail to convert will be skipped, and assoc values that fail to convert
/// will be replaced with their error messages.
pub fn safe_convert_from_table(lua: &Lua, table: Table) -> LuaResult<(Value, ConversionVariant)> {
    let mut budget = ConversionBudget::for_lua(lua);
    convert_from_table_impl(lua, table, true, &mut FxHashMap::default(), &mut budget)
}

fn convert_from_table_impl(
    lua: &Lua,
    table: Table,
    safe: bool,
    visited: &mut FxHashMap<*const c_void, Value>,
    budget: &mut ConversionBudget,
) -> LuaResult<(Value, ConversionVariant)> {
    let ptr = table.to_pointer();
    if let Some(v) = visited.get(&ptr) {
        return Ok((v.clone(), ConversionVariant::None));
    }
    let result = budget.enter_table().and_then(|()| {
        let res = convert_from_table_inner(lua, table, ptr, safe, visited, budget);
        budget.exit_table();
        res
    });
    match result {
        Ok(res) => Ok(res),
        Err(e) if safe => Ok((
            Value(ByondValue::new_string_owned(e.to_string())),
            ConversionVariant::ConversionError,
        )),
        Err(e) => Err(e),
    }
}

fn convert_from_table_inner(
    lua: &Lua,
    table: Table,
    ptr: *const c_void,
    safe: bool,
    visited: &mut FxHashMap<*const c_void, Value>,
    budget: &mut ConversionBudget,
) -> LuaResult<(Value, ConversionVariant)> {
    let mut pairs = Vec::new();
    for pair in table.pairs::<LuaValue, LuaValue>() {
        if let Some(remaining) = budget.remaining_entries {
            if pairs.len() >= remaining {
                return Err(LuaError::external("table exceeds conversion entry limit"));
            }
        }
        pairs.push(pair?);
    }
    let mut max_integer_index = 0i32;
    let mut non_array_entries = 0usize;
    for (key, _) in &pairs {
        if let Some(i) = as_positive_list_index(key) {
            max_integer_index = max_integer_index.max(i);
        } else {
            non_array_entries += 1;
        }
    }
    let slots_needed = (max_integer_index as usize).saturating_add(non_array_entries);
    budget.consume_entries(slots_needed)?;

    let list = ByondValue::new_list().into_lua_err()?;
    visited.insert(ptr, Value(list.clone()));
    let mut variants: Vec<Option<ConversionKVP>> = vec![];
    let mut key_error_messages: FxHashSet<String> = FxHashSet::default();
    // Ensure integers (and floats that are exactly equal to integers) come before floats, which come before everything else.
    // BYOND does not allow floats as list indices, and writing to a list by integer index after writing to it by assoc index
    // risks clobbering an assoc entry.
    pairs.sort_by(|(key1, _), (key2, _)| {
        let (c1, i1, n1) = key_sort_rank(key1);
        let (c2, i2, n2) = key_sort_rank(key2);
        c1.cmp(&c2)
            .then_with(|| i1.cmp(&i2))
            .then_with(|| n1.total_cmp(&n2))
    });
    // Set the length of the list to the largest integer key of the table.
    // Writing to a list by integer index requires that the index be in the interval [1,len]
    if max_integer_index > 0 {
        match list.write_var("len", max_integer_index) {
            Ok(()) => {
                if safe {
                    variants.resize_with(max_integer_index as usize, || None);
                }
            }
            Err(_) if safe => (),
            Err(e) => return Err(e.into_lua_err()),
        }
    }
    for (raw_key, raw_value) in pairs {
        let (key, key_variant) = convert_lua_value(
            lua,
            raw_key,
            safe,
            visited,
            budget,
            Some(&mut key_error_messages),
        )?;
        let (value, value_variant) =
            convert_lua_value(lua, raw_value, safe, visited, budget, None)?;
        if let Err(e) = list.write_list_index(&key, value) {
            if safe {
                continue;
            }
            return Err(e.into_lua_err());
        }
        if safe {
            let kvp = if key.0.is_number() {
                ConversionKVP {
                    key: value_variant,
                    value: ConversionVariant::None,
                }
            } else {
                ConversionKVP {
                    key: key_variant,
                    value: value_variant,
                }
            };
            let is_none = kvp
                == ConversionKVP {
                    key: ConversionVariant::None,
                    value: ConversionVariant::None,
                };
            if let Ok(i) = usize::from_byond(key.0) {
                if i > 0 {
                    if let Some(slot) = variants.get_mut(i - 1) {
                        if !is_none {
                            *slot = Some(kvp);
                        }
                    }
                }
            } else {
                variants.push((!is_none).then_some(kvp));
            }
        }
    }
    Ok((Value(list), ConversionVariant::List(variants)))
}

impl FromLua for Value {
    fn from_lua(value: LuaValue, lua: &Lua) -> LuaResult<Self> {
        match value {
            LuaValue::Nil => Ok(Self(ByondValue::NULL)),
            LuaValue::Boolean(b) => Ok(Self(b.to_byond().unwrap())),
            LuaValue::Integer(n) => n.to_byond().map(Self).into_lua_err(),
            LuaValue::Number(n) => Ok(Self(ByondValue::new_num(n as f32))),
            LuaValue::String(s) => {
                let bytes = s.as_bytes();
                if bytes.contains(&0) {
                    return Err(LuaError::external(ByondError::InteriorNul));
                }
                Ok(Self(ByondValue::new_string(&*bytes)))
            }
            LuaValue::UserData(u) if u.is::<ByondObject>() => {
                u.borrow::<ByondObject>().map(|r| Value(r.0.clone()))
            }
            LuaValue::UserData(u) if u.is::<LimitedObject>() => {
                u.borrow::<LimitedObject>().map(|r| Value(r.value.clone()))
            }
            LuaValue::UserData(_) => Err(LuaError::FromLuaConversionError {
                from: "destructed userdata",
                to: String::from("BYOND value"),
                message: Some(String::from(
                    "The associated object has been cleared from lua memory",
                )),
            }),
            LuaValue::Table(t) => convert_from_table(lua, t),
            LuaValue::Vector(v) => [v.x(), v.y(), v.z()].to_byond().map(Self).into_lua_err(),
            LuaValue::Error(e) => Ok(Self(ByondValue::new_string_owned(e.to_string()))),
            anything_else => Err(LuaError::FromLuaConversionError {
                from: anything_else.type_name(),
                to: String::from("BYOND value"),
                message: Some(String::from("Unsupported value type")),
            }),
        }
    }
}
