//! Opening the database and small query helpers.

use crate::{Result, Value, error::invalid};
use rusqlite::{Connection, Params};
use std::path::Path;

/// The schema. Every statement is idempotent, so it runs on every start; changes are additive
/// so an older binary can still open a newer database.
pub const SCHEMA: &str = include_str!("schema.sql");

/// Open (creating if needed) the database at `path` and apply the schema.
pub fn open(path: impl AsRef<Path>) -> Result<Connection> {
    let db = Connection::open(path)?;
    db.execute_batch(SCHEMA)?;
    Ok(db)
}

/// Rows whose single column is JSON.
pub fn rows(db: &Connection, sql: &str, p: impl Params) -> Result<Vec<Value>> {
    Ok(db.prepare(sql)?.query_map(p, |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}

pub fn exists(db: &Connection, sql: &str, p: impl Params) -> Result<bool> {
    Ok(db.prepare(sql)?.exists(p)?)
}

/// Append to the audit log, which [`crate::meeting::cleanup`] trims.
pub fn audit(db: &Connection, user: &str, action: &str, room: &str) -> Result<()> {
    db.execute("INSERT INTO audit VALUES(unixepoch(),?,?,?)", [user, action, room])?;
    Ok(())
}

/// A required, non-blank string of at most `max` bytes.
pub fn string<'a>(v: &'a Value, k: &str, max: usize) -> Result<&'a str> {
    v[k].as_str().filter(|s| !s.trim().is_empty() && s.len() <= max).ok_or_else(invalid)
}

/// An optional string: absent is `None`, present must satisfy [`string`].
pub fn optional<'a>(v: &'a Value, k: &str, max: usize) -> Result<Option<&'a str>> {
    if v.get(k).is_none() { Ok(None) } else { string(v, k, max).map(Some) }
}

/// An integer in `min..=max`, `default` when absent.
pub fn number(v: &Value, k: &str, default: i64, min: i64, max: i64) -> Result<i64> {
    let n = match v.get(k) {
        None => default,
        Some(x) => x.as_i64().ok_or_else(invalid)?,
    };
    crate::ensure!((min..=max).contains(&n), invalid());
    Ok(n)
}

/// An optional boolean.
pub fn flag(v: &Value, k: &str) -> Result<Option<bool>> {
    match v.get(k) {
        None => Ok(None),
        Some(x) => x.as_bool().map(Some).ok_or_else(invalid),
    }
}
