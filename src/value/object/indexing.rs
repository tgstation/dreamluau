use std::ffi::CString;

use meowtonin::{ByondValue, FromByond};
use mlua::prelude::{LuaError, LuaResult};

use crate::{
    traits::AsPrintedExternalResult,
    types::{is_valid_proc_index_for_value, is_valid_var_index_for_value, type_name_for_obj},
};

/// Checks if `object` can be indexed into with the given `index`.
///
/// Accounts for types that can only be indexed by certain kinds of values
/// (e.g. datums and datum-like types can only be indexed by string, non-standard lists can only be indexed by string or number)
pub fn validate_index(object: &ByondValue, index: &ByondValue) -> LuaResult<()> {
    let object_type = object.get_type();
    if !object_type.can_index_at_all() {
        Err(LuaError::external(format!(
            "Cannot index objects of type \"{}\"",
            type_name_for_obj(object)
        )))
    } else if object_type.can_index_by_anything() {
        Ok(())
    } else if object_type.can_index_by_string() {
        if index.is_string() {
            let index_string = CString::from_byond_ref(index).into_printed_external()?;
            let index_bytes = index_string.as_bytes();
            if is_valid_var_index_for_value(index_bytes, object)
                || std::str::from_utf8(index_bytes)
                    .is_ok_and(|index_str| is_valid_proc_index_for_value(index_str, object))
            {
                Ok(())
            } else if let Ok(index_string) = std::str::from_utf8(index_bytes) {
                Err(LuaError::external(format!(
                    "\"{index_string}\" is not a valid index for objects of type \"{}\"",
                    type_name_for_obj(object)
                )))
            } else {
                Err(LuaError::external(format!(
                    "Invalid UTF-8 strings cannot be indices for objects of type \"{}\"",
                    type_name_for_obj(object)
                )))
            }
        } else if index.is_number() {
            if object_type.can_index_by_number() {
                Ok(())
            } else {
                Err(LuaError::external(format!(
                    "Objects of type \"{}\" can only be indexed by string, got \"{}\"",
                    type_name_for_obj(object),
                    type_name_for_obj(index)
                )))
            }
        } else {
            Err(LuaError::external(format!(
                "Objects of type \"{}\" can only be indexed by string or number, got \"{}\"",
                type_name_for_obj(object),
                type_name_for_obj(index)
            )))
        }
    } else if object_type.can_index_by_number() {
        if index.is_number() {
            Ok(())
        } else {
            Err(LuaError::external(format!(
                "Objects of type \"{}\" can only be indexed by number, got \"{}\"",
                type_name_for_obj(object),
                type_name_for_obj(index)
            )))
        }
    } else {
        Err(LuaError::external(format!(
            "Attempted indexing {} with {} (all possible cases should have been accounted for)",
            type_name_for_obj(object),
            type_name_for_obj(index)
        )))
    }
}
