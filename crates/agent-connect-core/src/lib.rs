//! Meetings, accounts and SQLite storage for the Agent Connect broker.
//!
//! Every operation runs inside a caller-supplied SQLite transaction and returns JSON, so the
//! REST API, remote MCP and the CLI all share one implementation.

pub mod accounts;
pub mod error;
pub mod meeting;
pub mod objects;
pub mod store;
pub mod webhooks;

pub use error::{Error, Result};
pub use serde_json::{Value, json};

use sha2::{Digest, Sha256};

/// Who is calling, as established by the server's authentication.
#[derive(Debug, Clone)]
pub struct Actor {
    /// Account name. Stable across credentials, and the key for meeting membership.
    pub user: String,
    /// What a meeting membership is bound to: the agent token digest, OAuth grant id or JWT session.
    pub binding: String,
    /// What a console session or OAuth grant stays valid for: a human token digest or the
    /// account's password stamp. Replacing it signs those out.
    pub identity: String,
    /// Human credentials manage meetings; agent credentials take part in them.
    pub human: bool,
}

/// Lowercase hex SHA-256, the form every stored credential takes.
pub fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s))
}

/// Unix seconds.
pub fn now() -> i64 {
    std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs() as i64)
}

/// A random 32 character identifier.
pub fn id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// A random secret with a recognizable prefix (244 bits of randomness).
pub fn nonce(prefix: &str) -> String {
    format!("{prefix}{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}
