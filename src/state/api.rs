use crate::{
    state::{get_state, library::finalize_readonly, state_config, state_err},
    value::{convert_lua_args_with_budget, Value},
    MainThread,
};
use meowtonin::{
    byond_fn, call_global, ByondError, ByondResult, ByondValue, ByondValueType, ToByond,
};
use mlua::{
    chunk::{CompileConstant, Compiler},
    prelude::{LuaResult, LuaValue},
    ExternalResult, Function, IntoLua, Lua, Table, Variadic,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::{cell::RefCell, cmp::Reverse, rc::Rc};

const MAX_API_SPEC_DEPTH: usize = 16;

type ApiEntries = Vec<(String, ApiEntry)>;

pub enum ApiEntry {
    Proc(String),
    Table(ApiEntries),
}

pub struct ObjectApi {
    pub name: String,
    pub typepath: String,
    pub read_vars: FxHashSet<String>,
    pub methods: FxHashMap<String, String>,
}

pub enum ConstantValue {
    Nil,
    Number(f64),
    String(String),
}

impl ConstantValue {
    fn to_compile_constant(&self) -> CompileConstant {
        match self {
            Self::Nil => CompileConstant::Nil,
            Self::Number(n) => CompileConstant::Number(*n),
            Self::String(s) => CompileConstant::String(s.clone()),
        }
    }

    fn to_lua_value(&self, lua: &Lua) -> LuaResult<LuaValue> {
        match self {
            Self::Nil => Ok(LuaValue::Nil),
            Self::Number(n) => Ok(LuaValue::Number(*n)),
            Self::String(s) => s.as_str().into_lua(lua),
        }
    }
}

pub struct StateCompiler(pub Compiler);

#[derive(Default)]
pub struct LoadedObjectApis(Vec<Rc<ObjectApi>>);

type TemplateMap<T> = Option<FxHashMap<String, Rc<T>>>;
type ConstantEntries = Vec<(String, ConstantValue)>;

static API_TEMPLATES: MainThread<RefCell<TemplateMap<ApiEntries>>> =
    MainThread::new(RefCell::new(None));
static OBJECT_API_TEMPLATES: MainThread<RefCell<TemplateMap<ObjectApi>>> =
    MainThread::new(RefCell::new(None));
static CONSTANT_TEMPLATES: MainThread<RefCell<TemplateMap<ConstantEntries>>> =
    MainThread::new(RefCell::new(None));

fn normalize_proc_name(value: &ByondValue) -> ByondResult<String> {
    if !value.is_string() && value.get_type() != ByondValueType::ProcRef {
        return Err(state_err(format!(
            "expected proc path or string, got {}",
            value.get_type().name()
        )));
    }
    let raw = value.get_string()?;
    let name = raw.strip_prefix("/proc/").unwrap_or(&raw);
    if name.is_empty() {
        return Err(state_err("proc name cannot be empty".into()));
    }
    Ok(name.to_string())
}

fn parse_typepath(value: &ByondValue) -> ByondResult<String> {
    if !value.is_string() && !ByondValueType::PATH_TYPES.contains(&value.get_type()) {
        return Err(state_err(format!(
            "expected typepath or string, got {}",
            value.get_type().name()
        )));
    }
    let path = value.get_string()?;
    if !path.starts_with('/') {
        return Err(state_err(format!("invalid typepath \"{path}\"")));
    }
    Ok(path)
}

fn parse_api_table(list: &ByondValue, depth: usize) -> ByondResult<Vec<(String, ApiEntry)>> {
    if depth >= MAX_API_SPEC_DEPTH {
        return Err(state_err("API spec nesting depth exceeded".into()));
    }
    if !matches!(
        list.get_type(),
        ByondValueType::List | ByondValueType::Alist
    ) {
        return Err(state_err(format!(
            "expected list for API spec, got {}",
            list.get_type().name()
        )));
    }
    let mut entries = Vec::new();
    for (key, value) in list.iter()? {
        if !key.is_string() {
            return Err(state_err(format!(
                "API entry key must be a string, got {}",
                key.get_type().name()
            )));
        }
        let key_str = key.get_string()?;
        if key_str.is_empty() {
            return Err(state_err("API entry key cannot be empty".into()));
        }
        let entry = if matches!(
            value.get_type(),
            ByondValueType::List | ByondValueType::Alist
        ) {
            ApiEntry::Table(parse_api_table(&value, depth + 1)?)
        } else {
            ApiEntry::Proc(normalize_proc_name(&value)?)
        };
        entries.push((key_str, entry));
    }
    Ok(entries)
}

fn make_api_function(lua: &Lua, state_id: i32, proc_name: String) -> LuaResult<Function> {
    lua.create_function(move |lua, args: Variadic<LuaValue>| {
        let state_val = state_id.to_byond().into_lua_err()?;
        let args_list = convert_lua_args_with_budget(lua, args)?;
        call_global::<Value>(&proc_name, [&state_val, &args_list]).into_lua_err()
    })
}

fn build_api_table(lua: &Lua, state_id: i32, entries: &[(String, ApiEntry)]) -> LuaResult<Table> {
    let table = lua.create_table_with_capacity(0, entries.len())?;
    for (name, entry) in entries {
        match entry {
            ApiEntry::Proc(proc_name) => {
                table.raw_set(
                    name.as_str(),
                    make_api_function(lua, state_id, proc_name.clone())?,
                )?;
            }
            ApiEntry::Table(children) => {
                table.raw_set(name.as_str(), build_api_table(lua, state_id, children)?)?;
            }
        }
    }
    finalize_readonly(lua, &table, None)?;
    Ok(table)
}

pub fn find_matching_object_api(lua: &Lua, value: &ByondValue) -> Option<Rc<ObjectApi>> {
    let apis = lua.app_data_ref::<LoadedObjectApis>()?;
    apis.0
        .iter()
        .find(|api| value.is_type(&api.typepath))
        .cloned()
}

/// Define (or replace) a named reusable API template of functions and nested read-only tables.
/// Pass null as `spec` to remove an existing template.
///
/// Each leaf proc in `spec` must be a global proc path or name with signature
/// `(state_id, list/arguments)`. Top-level keys in `spec` are mounted directly onto `_G`
/// by `DREAMLUAU_LOAD_API`.
#[byond_fn(name = "DREAMLUAU_DEFINE_API")]
pub fn define_api(
    /// template name
    name: String,
    /// associative list mapping Lua names to global proc paths or nested lists, or null to remove
    spec: ByondValue,
) -> ByondResult<()> {
    if name.is_empty() {
        return Err(state_err("API name cannot be empty".into()));
    }
    if spec.is_null() {
        API_TEMPLATES.with_borrow_mut(|templates| {
            if let Some(templates) = templates.as_mut() {
                templates.remove(&name);
            }
        });
        return Ok(());
    }
    let parsed = Rc::new(parse_api_table(&spec, 0)?);
    API_TEMPLATES.with_borrow_mut(|templates| {
        templates
            .get_or_insert_with(FxHashMap::default)
            .insert(name, parsed);
    });
    Ok(())
}

/// Mount a previously defined API template onto a state's globals.
#[byond_fn(name = "DREAMLUAU_LOAD_API")]
pub fn load_api(
    /// handle to the state
    state: usize,
    /// name of the API template defined via `DREAMLUAU_DEFINE_API`
    name: String,
) -> ByondResult<()> {
    let entries = API_TEMPLATES
        .with_borrow(|templates| templates.as_ref().and_then(|t| t.get(&name).cloned()))
        .ok_or_else(|| state_err(format!("No API template named \"{name}\"")))?;
    let lua = get_state(state)?;
    let state_id = state_config(&lua).state_id;
    let globals = lua.globals();
    for (name, entry) in entries.iter() {
        match entry {
            ApiEntry::Proc(proc_name) => {
                let func = make_api_function(&lua, state_id, proc_name.clone())
                    .map_err(ByondError::boxed)?;
                globals
                    .raw_set(name.as_str(), func)
                    .map_err(ByondError::boxed)?;
            }
            ApiEntry::Table(children) => {
                let table = build_api_table(&lua, state_id, children).map_err(ByondError::boxed)?;
                globals
                    .raw_set(name.as_str(), table)
                    .map_err(ByondError::boxed)?;
            }
        }
    }
    Ok(())
}

/// Define (or replace) a named limited object proxy template for a DM typepath.
/// Pass null as `spec` to remove an existing template.
///
/// `spec` is an associative list supporting `"read_vars"` (list of readable var names)
/// and `"methods"` (assoc list of Lua method names to global procs with signature
/// `(state_id, target, list/arguments)`).
#[byond_fn(name = "DREAMLUAU_DEFINE_OBJECT_API")]
pub fn define_object_api(
    /// object API template name
    name: String,
    /// DM typepath (or string) this proxy applies to
    typepath: ByondValue,
    /// associative list describing `read_vars` and `methods`, or null to remove
    spec: ByondValue,
) -> ByondResult<()> {
    if name.is_empty() {
        return Err(state_err("Object API name cannot be empty".into()));
    }
    if spec.is_null() {
        OBJECT_API_TEMPLATES.with_borrow_mut(|templates| {
            if let Some(templates) = templates.as_mut() {
                templates.remove(&name);
            }
        });
        return Ok(());
    }
    let typepath = parse_typepath(&typepath)?;
    if !matches!(
        spec.get_type(),
        ByondValueType::List | ByondValueType::Alist
    ) {
        return Err(state_err(format!(
            "expected list for object API spec, got {}",
            spec.get_type().name()
        )));
    }

    let mut read_vars = FxHashSet::default();
    let mut methods = FxHashMap::default();
    for (key, value) in spec.iter()? {
        if !key.is_string() {
            return Err(state_err(format!(
                "Object API spec key must be a string, got {}",
                key.get_type().name()
            )));
        }
        match key.get_string()?.as_str() {
            "read_vars" => {
                if !matches!(
                    value.get_type(),
                    ByondValueType::List | ByondValueType::Alist
                ) {
                    return Err(state_err("read_vars must be a list of var names".into()));
                }
                for var in value.values()? {
                    if !var.is_string() {
                        return Err(state_err(format!(
                            "read_vars entry must be a string, got {}",
                            var.get_type().name()
                        )));
                    }
                    let var_name = var.get_string()?;
                    if !var_name.is_empty() {
                        read_vars.insert(var_name);
                    }
                }
            }
            "methods" => {
                if !matches!(
                    value.get_type(),
                    ByondValueType::List | ByondValueType::Alist
                ) {
                    return Err(state_err(
                        "methods must be an associative list of method names to proc paths".into(),
                    ));
                }
                for (method_key, proc_val) in value.iter()? {
                    if !method_key.is_string() {
                        return Err(state_err(format!(
                            "method name must be a string, got {}",
                            method_key.get_type().name()
                        )));
                    }
                    let method_name = method_key.get_string()?;
                    if method_name.is_empty() {
                        return Err(state_err("method name cannot be empty".into()));
                    }
                    methods.insert(method_name, normalize_proc_name(&proc_val)?);
                }
            }
            other => {
                return Err(state_err(format!(
                    "unknown object API spec key \"{other}\" (expected \"read_vars\" or \"methods\")"
                )));
            }
        }
    }

    let api = Rc::new(ObjectApi {
        name: name.clone(),
        typepath,
        read_vars,
        methods,
    });
    OBJECT_API_TEMPLATES.with_borrow_mut(|templates| {
        templates
            .get_or_insert_with(FxHashMap::default)
            .insert(name, api);
    });
    Ok(())
}

/// Attach a previously defined object API template to a state.
///
/// In isolated states, matching datums are wrapped in restricted proxies instead of
/// becoming `nil`. If multiple templates match, the most specific typepath wins.
#[byond_fn(name = "DREAMLUAU_LOAD_OBJECT_API")]
pub fn load_object_api(
    /// handle to the state
    state: usize,
    /// name of the object API template defined via `DREAMLUAU_DEFINE_OBJECT_API`
    name: String,
) -> ByondResult<()> {
    let api = OBJECT_API_TEMPLATES
        .with_borrow(|templates| templates.as_ref().and_then(|t| t.get(&name).cloned()))
        .ok_or_else(|| state_err(format!("No object API template named \"{name}\"")))?;
    let lua = get_state(state)?;
    let mut loaded = lua.app_data_mut::<LoadedObjectApis>().unwrap();
    if let Some(existing) = loaded
        .0
        .iter_mut()
        .find(|existing| existing.typepath == api.typepath)
    {
        *existing = api;
    } else {
        loaded.0.push(api);
        // Most-specific typepath first so subtype wrappers win over parent wrappers.
        loaded.0.sort_by_key(|a| Reverse(a.typepath.len()));
    }
    Ok(())
}

/// Set a global value in a state.
///
/// In isolated states, plain DM lists are deep-copied into Lua tables and matching datums
/// are wrapped according to loaded object APIs.
#[byond_fn(name = "DREAMLUAU_SET_GLOBAL")]
pub fn set_global(
    /// handle to the state
    state: usize,
    /// global variable name
    name: String,
    /// value to assign
    value: Value,
) -> ByondResult<()> {
    if name.is_empty() {
        return Err(state_err("global name cannot be empty".into()));
    }
    let lua = get_state(state)?;
    let lua_val = value.into_lua(&lua).map_err(ByondError::boxed)?;
    lua.globals()
        .raw_set(name, lua_val)
        .map_err(ByondError::boxed)
}

/// Define (or replace) a named library of compile-time constants (`name.MEMBER`).
/// Pass null as `constants` to remove an existing template.
///
/// Values must be null, numbers, or strings. When attached to a state via
/// `DREAMLUAU_LOAD_CONSTANTS`, static `name.MEMBER` accesses fold directly into bytecode
/// constants and a read-only `name` table is also mounted in `_G` for dynamic lookups.
#[byond_fn(name = "DREAMLUAU_DEFINE_CONSTANTS")]
pub fn define_constants(
    /// library table name (cannot be empty or contain `.`)
    name: String,
    /// associative list mapping member names to null/number/string constants, or null to remove
    constants: ByondValue,
) -> ByondResult<()> {
    if name.is_empty() || name.contains('.') {
        return Err(state_err(
            "constant library name cannot be empty or contain '.'".into(),
        ));
    }
    if constants.is_null() {
        CONSTANT_TEMPLATES.with_borrow_mut(|templates| {
            if let Some(templates) = templates.as_mut() {
                templates.remove(&name);
            }
        });
        return Ok(());
    }
    if !matches!(
        constants.get_type(),
        ByondValueType::List | ByondValueType::Alist
    ) {
        return Err(state_err(format!(
            "expected list for constants, got {}",
            constants.get_type().name()
        )));
    }

    let mut entries = Vec::new();
    for (key, value) in constants.iter()? {
        if !key.is_string() {
            return Err(state_err(format!(
                "constant member name must be a string, got {}",
                key.get_type().name()
            )));
        }
        let member = key.get_string()?;
        if member.is_empty() || member.contains('.') {
            return Err(state_err(
                "constant member name cannot be empty or contain '.'".into(),
            ));
        }
        let constant = if value.is_null() {
            ConstantValue::Nil
        } else if value.is_number() {
            ConstantValue::Number(value.get_number()? as f64)
        } else if value.is_string() {
            ConstantValue::String(value.get_string()?)
        } else {
            return Err(state_err(format!(
                "constant \"{name}.{member}\" must be null, number, or string, got {}",
                value.get_type().name()
            )));
        };
        entries.push((member, constant));
    }

    let parsed = Rc::new(entries);
    CONSTANT_TEMPLATES.with_borrow_mut(|templates| {
        templates
            .get_or_insert_with(FxHashMap::default)
            .insert(name, parsed);
    });
    Ok(())
}

/// Attach a previously defined constant library to a state.
///
/// Mounts the read-only library table in `_G` and registers every `name.MEMBER` entry with
/// Luau's compiler so subsequently loaded chunks fold static accesses at compile time.
#[byond_fn(name = "DREAMLUAU_LOAD_CONSTANTS")]
pub fn load_constants(
    /// handle to the state
    state: usize,
    /// name of the constant library defined via `DREAMLUAU_DEFINE_CONSTANTS`
    name: String,
) -> ByondResult<()> {
    let entries = CONSTANT_TEMPLATES
        .with_borrow(|templates| templates.as_ref().and_then(|t| t.get(&name).cloned()))
        .ok_or_else(|| state_err(format!("No constant library named \"{name}\"")))?;
    let lua = get_state(state)?;

    let table = lua
        .create_table_with_capacity(0, entries.len())
        .map_err(ByondError::boxed)?;
    for (member, val) in entries.iter() {
        let lua_val = val.to_lua_value(&lua).map_err(ByondError::boxed)?;
        table
            .raw_set(member.as_str(), lua_val)
            .map_err(ByondError::boxed)?;
    }
    finalize_readonly(&lua, &table, None).map_err(ByondError::boxed)?;
    lua.globals()
        .raw_set(name.as_str(), table)
        .map_err(ByondError::boxed)?;

    let updated = {
        let mut compiler_state = lua.app_data_mut::<StateCompiler>().unwrap();
        let mut compiler = compiler_state.0.clone();
        for (member, val) in entries.iter() {
            compiler = compiler
                .add_library_constant(format!("{name}.{member}"), val.to_compile_constant());
        }
        compiler_state.0 = compiler.clone();
        compiler
    };
    lua.set_compiler(updated);
    Ok(())
}
