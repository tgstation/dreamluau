use meowtonin::{ByondValue, ByondValueType};
use std::borrow::Cow;

pub fn type_name_for_obj(obj: &ByondValue) -> Cow<'static, str> {
    if obj == ByondValue::global() {
        Cow::Borrowed("global vars object")
    } else {
        obj.get_type().name()
    }
}

pub fn is_valid_var_index_for_value(var: &str, value: &ByondValue) -> bool {
    let value_type = value.get_type();
    ByondValueType::STRING_INDEXABLE_TYPES.contains(&value_type)
        || value == ByondValue::global()
        || (value_type == ByondValueType::SaveFile
            && matches!(
                var,
                "byond_build" | "byond_version" | "cd" | "dir" | "eof" | "name"
            ))
        || (value == ByondValue::world()
            && matches!(
                var,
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
}

pub fn is_valid_proc_index_for_value(value: &ByondValue) -> bool {
    ByondValueType::PROC_DEFINABLE_TYPES.contains(&value.get_type()) || value == ByondValue::world()
}
