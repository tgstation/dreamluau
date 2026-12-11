use crate::types::{
    is_valid_proc_index_for_value, is_valid_var_index_for_value, type_name_for_obj,
};
use meowtonin::{ByondValue, FromByond};
use mlua::{
    prelude::{LuaError, LuaResult},
    ExternalResult,
};
use std::ffi::CString;

pub enum ValidatedIndex {
    List,
    Member(String),
}

/// Checks if `object` can be indexed into with the given `index`.
///
/// Returns `ValidatedIndex::Member(key)` with the decoded UTF-8 string for
/// non-list objects so callers do not need a second `Byond_ToString` round trip.
pub fn validate_index(object: &ByondValue, index: &ByondValue) -> LuaResult<ValidatedIndex> {
    let object_type = object.get_type();
    if !object_type.can_index_at_all() {
        return Err(LuaError::external(format!(
            "Cannot index objects of type \"{}\"",
            type_name_for_obj(object)
        )));
    }
    if object_type.can_index_by_anything() {
        return Ok(ValidatedIndex::List);
    }
    if object_type.can_index_by_string() {
        if index.is_string() {
            let Ok(key) = CString::from_byond_ref(index).into_lua_err()?.into_string() else {
                return Err(LuaError::external(format!(
                    "Invalid UTF-8 strings cannot be indices for objects of type \"{}\"",
                    type_name_for_obj(object)
                )));
            };
            if is_valid_var_index_for_value(&key, object) || is_valid_proc_index_for_value(object) {
                return Ok(if object.is_list() {
                    ValidatedIndex::List
                } else {
                    ValidatedIndex::Member(key)
                });
            }
            return Err(LuaError::external(format!(
                "\"{key}\" is not a valid index for objects of type \"{}\"",
                type_name_for_obj(object)
            )));
        }
        if index.is_number() && object_type.can_index_by_number() {
            return Ok(ValidatedIndex::List);
        }
        let expected = if object_type.can_index_by_number() {
            "string or number"
        } else {
            "string"
        };
        return Err(LuaError::external(format!(
            "Objects of type \"{}\" can only be indexed by {expected}, got \"{}\"",
            type_name_for_obj(object),
            type_name_for_obj(index)
        )));
    }
    if object_type.can_index_by_number() {
        if index.is_number() {
            return Ok(ValidatedIndex::List);
        }
        return Err(LuaError::external(format!(
            "Objects of type \"{}\" can only be indexed by number, got \"{}\"",
            type_name_for_obj(object),
            type_name_for_obj(index)
        )));
    }
    Err(LuaError::external(format!(
        "Attempted indexing {} with {} (all possible cases should have been accounted for)",
        type_name_for_obj(object),
        type_name_for_obj(index)
    )))
}
