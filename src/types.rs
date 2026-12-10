use std::borrow::Cow;

use meowtonin::{ByondValue, ByondValueType};

pub fn type_name_for_obj(obj: &ByondValue) -> Cow<'static, str> {
    if obj == ByondValue::global() {
        Cow::Borrowed("global vars object")
    } else {
        obj.get_type().name()
    }
}

pub fn is_valid_var_index_for_value(var: &[u8], value: &ByondValue) -> bool {
    let value_type = value.get_type();
    ByondValueType::STRING_INDEXABLE_TYPES.contains(&value_type)
        || value == ByondValue::global()
        || std::str::from_utf8(var).is_ok_and(|var_str| {
            (value_type == ByondValueType::SaveFile
                && matches!(
                    var_str,
                    "byond_build" | "byond_version" | "cd" | "dir" | "eof" | "name"
                ))
                || (value == ByondValue::world()
                    && matches!(
                        var_str,
                        "address"
                            | "area"
                            | "byond_build"
                            | "byond_version"
                            | "cache_lifespan"
                            | "contents"
                            | "cpu"
                            | "executor"
                            | "fps"
                            | "game_state"
                            | "host"
                            | "hub"
                            | "hub_password"
                            | "icon_size"
                            | "internet_address"
                            | "log"
                            | "loop_checks"
                            | "map_format"
                            | "map_cpu"
                            | "maxx"
                            | "maxy"
                            | "maxz"
                            | "mob"
                            | "movement_mode"
                            | "name"
                            | "params"
                            | "port"
                            | "process"
                            | "realtime"
                            | "reachable"
                            | "sleep_offline"
                            | "status"
                            | "system_type"
                            | "tick_lag"
                            | "tick_usage"
                            | "time"
                            | "timeofday"
                            | "timezone"
                            | "turf"
                            | "url"
                            | "vars"
                            | "version"
                            | "view"
                            | "visibility"
                    ))
        })
}

pub fn is_valid_proc_index_for_value(proc: &str, value: &ByondValue) -> bool {
    let value_type = value.get_type();
    ByondValueType::PROC_DEFINABLE_TYPES.contains(&value_type)
        || value == ByondValue::world()
        || (ByondValueType::ALL_LIST_TYPES.contains(&value_type)
            && matches!(
                proc,
                "Add"
                    | "Copy"
                    | "Cut"
                    | "Find"
                    | "Insert"
                    | "Join"
                    | "Remove"
                    | "RemoveAll"
                    | "Splice"
                    | "Swap"
            ))
}
