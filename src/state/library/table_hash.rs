use crate::state::exec_limit::check_native_limit;
use mlua::{
    prelude::{LuaError, LuaResult, LuaValue},
    Lua, Table,
};
use xxhash_rust::xxh3::{xxh3_64_with_seed, Xxh3};

const MAX_DEPTH: usize = 6;
const MAX_ENTRIES: usize = 4096;
const CHUNK: usize = 65536;

// Seeds keep each kind of input from colliding with the others.
const STRING: u64 = 0;
const NUMBER: u64 = 1;
const BOOLEAN: u64 = 2;
const PAIR: u64 = 3;
const TABLE: u64 = 4;

pub(super) fn table_hash(lua: &Lua, table: Table) -> LuaResult<String> {
    let mut walk = Walk {
        lua,
        path: [0; MAX_DEPTH + 1],
        entries: 0,
    };
    let hash = walk.table(&table, 0)?;
    check_native_limit(lua)?;
    Ok(format!("{hash:016x}"))
}

struct Walk<'a> {
    lua: &'a Lua,
    path: [usize; MAX_DEPTH + 1],
    entries: usize,
}

impl Walk<'_> {
    fn table(&mut self, table: &Table, depth: usize) -> LuaResult<u64> {
        // Even an empty child can scan a large allocation before yielding any entries.
        check_native_limit(self.lua)?;
        self.path[depth] = table.to_pointer() as usize;
        let mut sum = 0u64;
        let mut count = 0u32;
        table.for_each::<LuaValue, LuaValue>(|key, value| {
            self.entries += 1;
            if self.entries > MAX_ENTRIES {
                return Err(LuaError::external("table_hash exceeds entry limit"));
            }
            if self.entries.is_multiple_of(64) {
                check_native_limit(self.lua)?;
            }

            let Some(key) = self.scalar(key)? else {
                return Ok(());
            };
            let value = match value {
                LuaValue::Boolean(b) => xxh3_64_with_seed(&[b.into()], BOOLEAN),
                LuaValue::Table(child) => {
                    // A shared child counts again once we leave its branch.
                    if depth == MAX_DEPTH
                        || self.path[..=depth].contains(&(child.to_pointer() as usize))
                    {
                        return Ok(());
                    }
                    self.table(&child, depth + 1)?
                }
                other => match self.scalar(other)? {
                    Some(hash) => hash,
                    None => return Ok(()),
                },
            };

            // Mix each key with its own value before discarding iteration order.
            let mut pair = [0u8; 16];
            pair[..8].copy_from_slice(&key.to_le_bytes());
            pair[8..].copy_from_slice(&value.to_le_bytes());
            sum = sum.wrapping_add(xxh3_64_with_seed(&pair, PAIR));
            count += 1;
            Ok(())
        })?;
        let mut summary = [0u8; 12];
        summary[..4].copy_from_slice(&count.to_le_bytes());
        summary[4..].copy_from_slice(&sum.to_le_bytes());
        Ok(xxh3_64_with_seed(&summary, TABLE))
    }

    fn scalar(&self, value: LuaValue) -> LuaResult<Option<u64>> {
        let number = match value {
            LuaValue::Integer(i) => i as f64,
            LuaValue::Number(n) => n,
            LuaValue::String(s) => return self.string(&s.as_bytes()).map(Some),
            _ => return Ok(None),
        };
        let bits = if number == 0.0 { 0 } else { number.to_bits() };
        Ok(Some(xxh3_64_with_seed(&bits.to_le_bytes(), NUMBER)))
    }

    fn string(&self, bytes: &[u8]) -> LuaResult<u64> {
        if bytes.len() <= CHUNK {
            return Ok(xxh3_64_with_seed(bytes, STRING));
        }
        // Many entries can share one large string inside the memory cap.
        let mut hash = Xxh3::with_seed(STRING);
        for chunk in bytes.chunks(CHUNK) {
            hash.update(chunk);
            check_native_limit(self.lua)?;
        }
        Ok(hash.digest())
    }
}
