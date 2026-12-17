use super::util::entrypoint::remove_main_chunk;
use meowtonin::{ByondResult, ByondValue, ToByond};
use mlua::{
    prelude::{LuaError, LuaResult, LuaValue},
    Lua, MultiValue, Thread,
};
use std::{collections::VecDeque, os::raw::c_void};

pub struct NamedThread {
    pub(crate) name: String,
    pub(crate) thread: Thread,
    pub(crate) main_chunk: Option<*const c_void>,
    pub(crate) pending_args: MultiValue,
}

impl Drop for NamedThread {
    fn drop(&mut self) {
        if let Some(ptr) = self.main_chunk {
            remove_main_chunk(ptr);
        }
    }
}

#[derive(Default)]
pub struct Threads {
    pub yields: Vec<Option<NamedThread>>,
    pub sleeps: VecDeque<NamedThread>,
}

pub fn push_yielded_thread(
    lua: &Lua,
    thread: NamedThread,
    sleeping: bool,
) -> LuaResult<Option<usize>> {
    let mut storage = lua.app_data_mut::<Threads>().unwrap();
    if sleeping {
        storage.sleeps.push_back(thread);
        Ok(None)
    } else if let Some(index) = storage.yields.iter().position(Option::is_none) {
        storage.yields[index].replace(thread);
        Ok(Some(index))
    } else {
        storage.yields.push(Some(thread));
        Ok(Some(storage.yields.len() - 1))
    }
}

pub fn next_yield_index(lua: &Lua) -> LuaResult<LuaValue> {
    let storage = lua.app_data_ref::<Threads>().unwrap();
    let yields = &storage.yields;
    yields
        .iter()
        .position(Option::is_none)
        .unwrap_or(yields.len())
        .try_into()
        .map(LuaValue::Integer)
        .map_err(LuaError::external)
}

pub fn get_yielded_thread(lua: &Lua, index: usize) -> LuaResult<NamedThread> {
    let mut storage = lua.app_data_mut::<Threads>().unwrap();
    let Some(slot) = storage.yields.get_mut(index) else {
        return Err(LuaError::external("Index out of bounds"));
    };
    slot.take()
        .ok_or_else(|| LuaError::external(format!("No yielded thread at index {index}")))
}

pub fn pop_front_sleeping_thread(lua: &Lua) -> LuaResult<NamedThread> {
    let mut storage = lua.app_data_mut::<Threads>().unwrap();
    storage
        .sleeps
        .pop_front()
        .ok_or_else(|| LuaError::external("Sleep queue is empty"))
}

pub fn remove_sleeping_thread(lua: &Lua, index: usize) -> LuaResult<NamedThread> {
    let mut storage = lua.app_data_mut::<Threads>().unwrap();
    storage
        .sleeps
        .remove(index)
        .ok_or_else(|| LuaError::external("Index out of bounds"))
}

pub type ThreadList = Vec<(&'static str, Vec<Vec<(&'static str, ByondValue)>>)>;

pub fn list_threads(lua: &Lua) -> ByondResult<ThreadList> {
    let storage = lua.app_data_ref::<Threads>().unwrap();
    Ok(vec![
        (
            "yields",
            storage
                .yields
                .iter()
                .map(|opt| opt.as_ref().map(|t| &t.name))
                .enumerate()
                .filter_map(|(i, opt)| {
                    opt.map(|name| {
                        Ok(vec![
                            ("index", i.to_byond()?),
                            ("name", name.to_byond().unwrap()),
                        ])
                    })
                })
                .collect::<ByondResult<_>>()?,
        ),
        (
            "sleeps",
            storage
                .sleeps
                .iter()
                .map(|t| &t.name)
                .enumerate()
                .map(|(i, name)| {
                    Ok(vec![
                        ("index", i.to_byond()?),
                        ("name", name.to_byond().unwrap()),
                    ])
                })
                .collect::<ByondResult<_>>()?,
        ),
    ])
}
