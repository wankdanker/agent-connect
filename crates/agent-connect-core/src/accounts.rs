//! Accounts: the static accounts file, database users with passwords, API tokens, console
//! sessions and activation links.
//!
//! Two sources of accounts work side by side:
//!
//! - **The accounts file** (`TOKEN_FILE`, or `ACCOUNTS_SHA256` in the container): a JSON map of
//!   `user -> {"human": sha256, "agent": sha256}`. It is read-only to the broker.
//! - **Database users**, managed by admins in the console or with the CLI. They sign in with a
//!   password and hold any number of named human and agent tokens.
//!
//! A name may appear in both; the database row then adds a password, admin rights or extra
//! tokens to the file account, and disabling the row blocks the file credentials too. A token is
//! stored as the SHA-256 of its value in either place, so a file token imported into the database
//! (see `import_accounts`) keeps its meeting bindings, console sessions and OAuth grants.

use crate::error::invalid;
use crate::meeting::release_bindings;
use crate::store::{audit, exists, flag, optional, string};
use crate::{Actor, Error, Result, Value as V, ensure, hash, id, json, nonce, now};
use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng};
use rusqlite::{Connection as Db, OptionalExtension, params};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Console sessions last 12 hours.
pub const SESSION_TTL: i64 = 12 * 3600;
/// Activation (set-password) links last 3 days.
pub const ACTIVATION_TTL: i64 = 3 * 86400;

/// Operations on accounts, all for human credentials. `admin` marks those that need an admin.
pub const OPS: &[(&str, bool)] = &[
    ("me", false),
    ("password", false),
    ("tokens", false),
    ("token_create", false),
    ("token_revoke", false),
    ("users", true),
    ("user_create", true),
    ("user_update", true),
    ("user_reset", true),
    ("import_accounts", true),
];

/// The static accounts file: user name to the SHA-256 digests of their human and agent tokens.
#[derive(Debug, Default, Clone)]
pub struct FileAccounts(BTreeMap<String, (String, String)>);

impl FileAccounts {
    /// Parse `{"alice":{"human":"<sha256>","agent":"<sha256>"}}`. Entries without both digests
    /// are ignored, as before.
    pub fn parse(text: &str) -> Result<Self> {
        let v: V = serde_json::from_str(text).map_err(|e| Error::Internal(format!("accounts file: {e}")))?;
        let map = v.as_object().ok_or_else(|| Error::Internal("accounts file: expected a JSON object".into()))?;
        Ok(Self(
            map.iter()
                .filter_map(|(u, r)| {
                    Some((u.clone(), (r["human"].as_str()?.to_owned(), r["agent"].as_str()?.to_owned())))
                })
                .collect(),
        ))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn contains(&self, user: &str) -> bool {
        self.0.contains_key(user)
    }

    /// The account and kind (`true` for human) that `digest` belongs to.
    pub fn find(&self, digest: &str) -> Option<(&str, bool)> {
        self.0.iter().find_map(|(u, (h, a))| {
            if h == digest {
                Some((u.as_str(), true))
            } else if a == digest {
                Some((u.as_str(), false))
            } else {
                None
            }
        })
    }

    fn human(&self, user: &str) -> Option<&str> {
        self.0.get(user).map(|x| x.0.as_str())
    }

    fn iter(&self) -> impl Iterator<Item = (&String, &(String, String))> {
        self.0.iter()
    }
}

/// What account operations need besides the database.
pub struct Ctx<'a> {
    /// Public URL, for activation links.
    pub origin: &'a str,
    pub file: &'a FileAccounts,
}

fn disabled(db: &Db, user: &str) -> Result<bool> {
    Ok(db.query_row("SELECT disabled FROM users WHERE name=?", [user], |r| r.get(0)).optional()?.unwrap_or(false))
}

/// Authenticate a static token by its digest: accounts file first, then database tokens.
pub fn token_actor(db: &Db, file: &FileAccounts, digest: &str) -> Result<Option<Actor>> {
    let found = match file.find(digest) {
        Some((user, human)) => Some((user.to_owned(), human)),
        None => db
            .query_row(
                "SELECT t.user,t.kind='human' FROM tokens t JOIN users u ON u.name=t.user WHERE t.hash=?",
                [digest],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?,
    };
    let Some((user, human)) = found else { return Ok(None) };
    if disabled(db, &user)? {
        return Ok(None);
    }
    Ok(Some(Actor { user, binding: digest.to_owned(), identity: digest.to_owned(), human }))
}

/// Whether `identity` (recorded when a console session or OAuth grant was issued) still stands
/// for `user`: the account is not disabled, and the identity is its current file human token,
/// one of its database human tokens, or its current password stamp.
pub fn active(db: &Db, file: &FileAccounts, user: &str, identity: &str) -> Result<bool> {
    if disabled(db, user)? {
        return Ok(false);
    }
    Ok(file.human(user) == Some(identity)
        || exists(db, "SELECT 1 FROM users WHERE name=? AND stamp=?", [user, identity])?
        || exists(db, "SELECT 1 FROM tokens WHERE user=? AND kind='human' AND hash=?", [user, identity])?)
}

/// Authenticate a console session by the digest of its `acs_` value.
pub fn session_actor(db: &Db, file: &FileAccounts, digest: &str) -> Result<Option<Actor>> {
    let row: Option<(String, String)> = db
        .query_row(
            "SELECT user,identity_hash FROM console_sessions WHERE hash=? AND expires>unixepoch()",
            [digest],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((user, identity)) = row else { return Ok(None) };
    if !active(db, file, &user, &identity)? {
        return Ok(None);
    }
    Ok(Some(Actor { user, binding: identity.clone(), identity, human: true }))
}

/// Start a console session; returns the `acs_` secret.
pub fn create_session(db: &Db, user: &str, identity: &str) -> Result<String> {
    let key = nonce("acs_");
    db.execute(
        "INSERT INTO console_sessions VALUES(?,?,?,unixepoch()+?)",
        params![hash(&key), user, identity, SESSION_TTL],
    )?;
    Ok(key)
}

/// Sign out everything that `identity` vouches for: console sessions and OAuth grants (whose
/// meeting bindings are released). Used when a human token is revoked.
fn revoke_identity(db: &Db, identity: &str) -> Result<()> {
    db.execute("DELETE FROM console_sessions WHERE identity_hash=?", [identity])?;
    let grants: Vec<String> = db
        .prepare("SELECT id FROM oauth_grants WHERE identity_hash=?")?
        .query_map([identity], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for g in grants {
        release_bindings(db, &g)?;
        db.execute("DELETE FROM oauth_grants WHERE id=?", [g])?;
    }
    Ok(())
}

fn hash_password(password: &str) -> Result<String> {
    Argon2::default()
        .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
        .map(|h| h.to_string())
        .map_err(|e| Error::Internal(format!("password hash: {e}")))
}

fn verify_password(stored: &str, password: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
}

/// Compared against when a login names an unknown user, so it takes as long as a real check.
fn dummy_hash() -> &'static str {
    static DUMMY: OnceLock<String> = OnceLock::new();
    DUMMY.get_or_init(|| hash_password(&nonce("")).unwrap_or_default())
}

fn password(v: &V) -> Result<&str> {
    let p = v["password"].as_str().ok_or_else(invalid)?;
    ensure!((8..=256).contains(&p.chars().count()), Error::Invalid("weak_password"));
    Ok(p)
}

fn username(v: &V) -> Result<&str> {
    let u = string(v, "username", 64)?;
    ensure!(u.chars().all(|c| c.is_ascii_alphanumeric() || "._@-".contains(c)), Error::Invalid("invalid_username"));
    Ok(u)
}

/// Whether any enabled admin exists. Until one does, the server offers first-run setup.
pub fn has_admin(db: &Db) -> Result<bool> {
    exists(db, "SELECT 1 FROM users WHERE admin AND NOT disabled", [])
}

fn is_admin(db: &Db, user: &str) -> Result<bool> {
    exists(db, "SELECT 1 FROM users WHERE name=? AND admin AND NOT disabled", [user])
}

/// Create the database row for `user` if missing (no password, not admin).
fn ensure_user(db: &Db, user: &str) -> Result<()> {
    db.execute("INSERT OR IGNORE INTO users(name,stamp,created) VALUES(?,?,unixepoch())", params![user, nonce("st_")])?;
    Ok(())
}

/// Sign in with a password; returns the `acs_` session.
pub fn login(db: &Db, v: &V) -> Result<(String, String)> {
    let user = string(v, "username", 256)?;
    let pass = v["password"].as_str().ok_or_else(invalid)?;
    let row: Option<(Option<String>, String, bool)> = db
        .query_row("SELECT password,stamp,disabled FROM users WHERE name=?", [user], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?;
    match row {
        Some((Some(stored), stamp, false)) if verify_password(&stored, pass) => {
            audit(db, user, "login", "")?;
            Ok((user.to_owned(), create_session(db, user, &stamp)?))
        }
        // The guard above already ran the check.
        Some((Some(_), _, false)) => Err(Error::Invalid("invalid_credentials")),
        _ => {
            // No password, disabled or no such user: take as long as a real check, so the time taken
            // does not tell which accounts exist.
            verify_password(dummy_hash(), pass);
            Err(Error::Invalid("invalid_credentials"))
        }
    }
}

/// First-run setup: make `username` an admin with `password`. Refused once an admin exists.
/// The caller checks the one-time setup code. `username` may name an accounts-file account,
/// which then keeps its meetings and tokens.
pub fn setup(db: &Db, v: &V) -> Result<(String, String)> {
    ensure!(!has_admin(db)?, Error::Conflict("setup_complete"));
    let user = username(v)?;
    let digest = hash_password(password(v)?)?;
    let stamp = nonce("st_");
    db.execute(
        "INSERT INTO users(name,password,admin,disabled,stamp,created) VALUES(?,?,1,0,?,unixepoch())
         ON CONFLICT(name) DO UPDATE SET password=excluded.password,admin=1,disabled=0,stamp=excluded.stamp",
        params![user, digest, stamp],
    )?;
    audit(db, user, "setup", "")?;
    Ok((user.to_owned(), create_session(db, user, &stamp)?))
}

/// Issue a set-password link for `user` (creating the row if needed); returns the URL.
pub fn activation(db: &Db, origin: &str, user: &str) -> Result<V> {
    ensure_user(db, user)?;
    let code = nonce("aci_");
    let expires = now() + ACTIVATION_TTL;
    db.execute("INSERT INTO activations VALUES(?,?,?)", params![hash(&code), user, expires])?;
    Ok(json!({"username":user,"url":format!("{origin}/activate#code={code}"),"expires":expires}))
}

/// Recovery from the host: make `user` an admin and return a set-password link.
pub fn admin_link(db: &Db, origin: &str, user: &str) -> Result<V> {
    username(&json!({"username":user}))?;
    ensure_user(db, user)?;
    db.execute("UPDATE users SET admin=1,disabled=0 WHERE name=?", [user])?;
    audit(db, user, "admin_link", "")?;
    activation(db, origin, user)
}

/// Look up an activation link without using it; returns the user name.
pub fn preview_activation(db: &Db, code: &str) -> Result<String> {
    db.query_row("SELECT user FROM activations WHERE hash=? AND expires>unixepoch()", [hash(code)], |r| r.get(0))
        .optional()?
        .ok_or(Error::Invalid("expired_link"))
}

/// Set the password from an activation link; signs out the user's other password sessions.
pub fn activate(db: &Db, v: &V) -> Result<(String, String)> {
    let code = string(v, "code", 128)?;
    let user = preview_activation(db, code)?;
    let digest = hash_password(password(v)?)?;
    let stamp = nonce("st_");
    db.execute("UPDATE users SET password=?,stamp=? WHERE name=?", params![digest, stamp, user])?;
    db.execute("DELETE FROM activations WHERE user=?", [&user])?;
    audit(db, &user, "activate", "")?;
    let session = create_session(db, &user, &stamp)?;
    Ok((user, session))
}

/// Expire activation links. Sessions and grants are cleaned by the server.
pub fn cleanup(db: &Db) -> Result<()> {
    db.execute("DELETE FROM activations WHERE expires<=unixepoch()", [])?;
    Ok(())
}

fn admins_left(db: &Db) -> Result<i64> {
    Ok(db.query_row("SELECT count(*) FROM users WHERE admin AND NOT disabled", [], |r| r.get(0))?)
}

fn known(db: &Db, file: &FileAccounts, user: &str) -> Result<bool> {
    Ok(file.contains(user) || exists(db, "SELECT 1 FROM users WHERE name=?", [user])?)
}

fn token_list(db: &Db, file: &FileAccounts, user: &str) -> Result<V> {
    let mut list: Vec<V> = db
        .prepare("SELECT id,name,kind,created,created_by FROM tokens WHERE user=? ORDER BY created DESC")?
        .query_map([user], |r| {
            Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"kind":r.get::<_,String>(2)?,
                "created":r.get::<_,i64>(3)?,"created_by":r.get::<_,String>(4)?,"file":false}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    if let Some((_, (h, a))) = file.iter().find(|(u, _)| *u == user) {
        for (kind, digest) in [("human", h), ("agent", a)] {
            let imported = exists(db, "SELECT 1 FROM tokens WHERE hash=?", [digest])?;
            if !imported {
                list.push(
                    json!({"id":null,"name":"Accounts file","kind":kind,"created":null,"created_by":null,"file":true}),
                );
            }
        }
    }
    Ok(json!({"user":user,"tokens":list}))
}

/// Add a token for `user`. `value` is a plain token (hashed here) or `digest` a SHA-256 hex
/// digest; with neither a new token is generated and returned once.
fn add_token(db: &Db, file: &FileAccounts, by: &str, user: &str, name: &str, human: bool, v: &V) -> Result<V> {
    let kind = if human { "human" } else { "agent" };
    let (digest, plain) = match (optional(v, "token", 512)?, optional(v, "sha256", 64)?) {
        (Some(_), Some(_)) => return Err(invalid()),
        (Some(t), None) => {
            ensure!(t.len() >= 32 && !t.chars().any(char::is_whitespace), Error::Invalid("weak_token"));
            (hash(t), None)
        }
        (None, Some(d)) => {
            ensure!(d.len() == 64 && d.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')), invalid());
            (d.to_owned(), None)
        }
        (None, None) => {
            let t = nonce(if human { "ach_" } else { "acg_" });
            (hash(&t), Some(t))
        }
    };
    if let Some((owner, file_human)) = file.find(&digest) {
        ensure!(owner == user && file_human == human, Error::Conflict("exists"));
    }
    ensure!(!exists(db, "SELECT 1 FROM tokens WHERE hash=?", [&digest])?, Error::Conflict("exists"));
    ensure_user(db, user)?;
    let tid = id();
    db.execute("INSERT INTO tokens VALUES(?,?,?,?,?,unixepoch(),?)", params![tid, user, name, kind, digest, by])?;
    audit(db, by, "token_create", "")?;
    Ok(json!({"id":tid,"user":user,"name":name,"kind":kind,"token":plain}))
}

/// Perform account operation `op` for a human actor.
pub fn run(db: &Db, a: &Actor, op: &str, v: &V, ctx: &Ctx) -> Result<V> {
    ensure!(a.human, Error::Forbidden("forbidden"));
    let me = a.user.as_str();
    let admin = is_admin(db, me)?;
    if OPS.iter().any(|&(o, needs)| o == op && needs) {
        ensure!(admin, Error::Forbidden("admin_required"));
    }
    // Admins may act on another user's tokens.
    let target = match optional(v, "user", 256)? {
        Some(u) if u != me => {
            ensure!(admin, Error::Forbidden("admin_required"));
            ensure!(known(db, ctx.file, u)?, Error::NotFound);
            u
        }
        _ => me,
    };
    match op {
        "me" => {
            let password: bool = db
                .query_row("SELECT password IS NOT NULL FROM users WHERE name=?", [me], |r| r.get(0))
                .optional()?
                .unwrap_or(false);
            Ok(json!({"user":me,"admin":admin,"password":password,"file":ctx.file.contains(me)}))
        }
        "password" => {
            let stored: Option<String> =
                db.query_row("SELECT password FROM users WHERE name=?", [me], |r| r.get(0)).optional()?.flatten();
            if let Some(stored) = stored {
                ensure!(
                    verify_password(&stored, v["current"].as_str().unwrap_or("")),
                    Error::Invalid("invalid_credentials")
                );
            }
            let digest = hash_password(password(v)?)?;
            let stamp = nonce("st_");
            ensure_user(db, me)?;
            db.execute("UPDATE users SET password=?,stamp=? WHERE name=?", params![digest, stamp, me])?;
            audit(db, me, op, "")?;
            Ok(json!({"session":create_session(db, me, &stamp)?}))
        }
        "tokens" => token_list(db, ctx.file, target),
        "token_create" => {
            let name = string(v, "name", 80)?;
            let human = match string(v, "kind", 10)? {
                "human" => true,
                "agent" => false,
                _ => return Err(invalid()),
            };
            // Choosing a token's value is for carrying an existing credential over.
            if v.get("token").is_some() || v.get("sha256").is_some() {
                ensure!(admin, Error::Forbidden("admin_required"));
            }
            add_token(db, ctx.file, me, target, name, human, v)
        }
        "token_revoke" => {
            let tid = string(v, "id", 64)?;
            let (owner, digest): (String, String) = db
                .query_row("SELECT user,hash FROM tokens WHERE id=?", [tid], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?
                .ok_or(Error::NotFound)?;
            ensure!(owner == me || admin, Error::NotFound);
            db.execute("DELETE FROM tokens WHERE id=?", [tid])?;
            // A file token stays valid through the file; keep what it vouches for.
            if ctx.file.find(&digest).is_none() {
                release_bindings(db, &digest)?;
                revoke_identity(db, &digest)?;
            }
            audit(db, me, op, "")?;
            Ok(json!({}))
        }
        "users" => {
            let mut users: BTreeMap<String, V> = BTreeMap::new();
            for name in ctx.file.iter().map(|(u, _)| u) {
                users.insert(name.clone(), json!({"username":name,"admin":false,"disabled":false,"password":false,"file":true,"created":null,"tokens":0}));
            }
            let mut stmt = db.prepare(
                "SELECT name,admin,disabled,password IS NOT NULL,created,(SELECT count(*) FROM tokens t WHERE t.user=u.name) FROM users u",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, bool>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            })?;
            for row in rows {
                let (name, admin, disabled, password, created, tokens) = row?;
                let file = ctx.file.contains(&name);
                users.insert(
                    name.clone(),
                    json!({"username":name,"admin":admin,"disabled":disabled,"password":password,"file":file,"created":created,"tokens":tokens}),
                );
            }
            Ok(json!({"users":users.into_values().collect::<Vec<_>>(),"file_accounts":ctx.file.len()}))
        }
        "user_create" => {
            let user = username(v)?;
            ensure!(!exists(db, "SELECT 1 FROM users WHERE name=?", [user])?, Error::Conflict("exists"));
            ensure_user(db, user)?;
            if flag(v, "admin")? == Some(true) {
                db.execute("UPDATE users SET admin=1 WHERE name=?", [user])?;
            }
            audit(db, me, op, "")?;
            activation(db, ctx.origin, user)
        }
        "user_update" => {
            let user = string(v, "username", 256)?;
            ensure!(known(db, ctx.file, user)?, Error::NotFound);
            let (make_admin, disable) = (flag(v, "admin")?, flag(v, "disabled")?);
            let demoting = make_admin == Some(false) || disable == Some(true);
            ensure!(!(demoting && is_admin(db, user)? && admins_left(db)? <= 1), Error::Conflict("last_admin"));
            ensure_user(db, user)?;
            if let Some(x) = make_admin {
                db.execute("UPDATE users SET admin=? WHERE name=?", params![x, user])?;
            }
            if let Some(x) = disable {
                db.execute("UPDATE users SET disabled=? WHERE name=?", params![x, user])?;
            }
            audit(db, me, op, "")?;
            Ok(json!({}))
        }
        "user_reset" => {
            let user = string(v, "username", 256)?;
            ensure!(known(db, ctx.file, user)?, Error::NotFound);
            audit(db, me, op, "")?;
            activation(db, ctx.origin, user)
        }
        "import_accounts" => {
            let mut imported = 0;
            for (user, (h, ag)) in ctx.file.iter() {
                ensure_user(db, user)?;
                for (kind, digest) in [("human", h), ("agent", ag)] {
                    if !exists(db, "SELECT 1 FROM tokens WHERE hash=?", [digest])? {
                        let name = format!("Imported {kind} token");
                        db.execute(
                            "INSERT INTO tokens VALUES(?,?,?,?,?,unixepoch(),?)",
                            params![id(), user, name, kind, digest, me],
                        )?;
                        imported += 1;
                    }
                }
            }
            audit(db, me, op, "")?;
            Ok(json!({"imported":imported}))
        }
        _ => Err(Error::NotFound),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store;

    fn db() -> Db {
        let db = Db::open_in_memory().unwrap();
        db.execute_batch(store::SCHEMA).unwrap();
        db
    }

    fn file() -> FileAccounts {
        FileAccounts::parse(&format!(
            r#"{{"dan":{{"human":"{}","agent":"{}"}},"tom":{{"human":"{}","agent":"{}"}}}}"#,
            hash("dan-human"),
            hash("dan-agent"),
            hash("tom-human"),
            hash("tom-agent")
        ))
        .unwrap()
    }

    #[test]
    fn file_tokens_keep_working_and_import_preserves_digests() {
        let (db, file) = (db(), file());
        let dan = token_actor(&db, &file, &hash("dan-human")).unwrap().unwrap();
        assert!(dan.human && dan.user == "dan" && dan.binding == hash("dan-human"));
        let session = create_session(&db, "dan", &dan.identity).unwrap();
        assert!(session_actor(&db, &file, &hash(&session)).unwrap().is_some());

        let (_, setup_session) = setup(&db, &json!({"username":"dan","password":"correct horse"})).unwrap();
        let admin = session_actor(&db, &file, &hash(&setup_session)).unwrap().unwrap();
        let ctx = Ctx { origin: "https://x", file: &file };
        assert_eq!(run(&db, &admin, "import_accounts", &json!({}), &ctx).unwrap()["imported"], 4);
        assert_eq!(run(&db, &admin, "import_accounts", &json!({}), &ctx).unwrap()["imported"], 0);

        // Without the file the same tokens and the old session still work.
        let empty = FileAccounts::default();
        let agent = token_actor(&db, &empty, &hash("tom-agent")).unwrap().unwrap();
        assert!(!agent.human && agent.user == "tom" && agent.binding == hash("tom-agent"));
        assert!(session_actor(&db, &empty, &hash(&session)).unwrap().is_some());
    }

    #[test]
    fn admins_manage_users_and_tokens() {
        let (db, file) = (db(), file());
        let (_, s) = setup(&db, &json!({"username":"root","password":"password1"})).unwrap();
        assert!(matches!(setup(&db, &json!({"username":"x","password":"password1"})), Err(Error::Conflict(_))));
        let root = session_actor(&db, &file, &hash(&s)).unwrap().unwrap();
        let ctx = Ctx { origin: "https://x", file: &file };

        let link = run(&db, &root, "user_create", &json!({"username":"amy"}), &ctx).unwrap();
        let code = link["url"].as_str().unwrap().split("code=").nth(1).unwrap().to_owned();
        assert_eq!(preview_activation(&db, &code).unwrap(), "amy");
        let (_, amy_session) = activate(&db, &json!({"code":code,"password":"amy-password"})).unwrap();
        let amy = session_actor(&db, &file, &hash(&amy_session)).unwrap().unwrap();
        assert!(matches!(run(&db, &amy, "users", &json!({}), &ctx), Err(Error::Forbidden(_))));
        assert!(login(&db, &json!({"username":"amy","password":"wrong-password"})).is_err());
        login(&db, &json!({"username":"amy","password":"amy-password"})).unwrap();

        let t = run(&db, &amy, "token_create", &json!({"name":"laptop","kind":"agent"}), &ctx).unwrap();
        let plain = t["token"].as_str().unwrap();
        assert_eq!(token_actor(&db, &file, &hash(plain)).unwrap().unwrap().user, "amy");
        // Only admins choose token values, and digests cannot be reused across users.
        let chosen = json!({"name":"old","kind":"agent","sha256":hash("dan-agent")});
        assert!(run(&db, &amy, "token_create", &chosen, &ctx).is_err());
        assert!(
            run(
                &db,
                &root,
                "token_create",
                &json!({"user":"tom","name":"old","kind":"agent","sha256":hash("dan-agent")}),
                &ctx
            )
            .is_err()
        );
        run(
            &db,
            &root,
            "token_create",
            &json!({"user":"dan","name":"old","kind":"agent","sha256":hash("dan-agent")}),
            &ctx,
        )
        .unwrap();

        run(&db, &root, "user_update", &json!({"username":"amy","disabled":true}), &ctx).unwrap();
        assert!(token_actor(&db, &file, &hash(plain)).unwrap().is_none());
        assert!(session_actor(&db, &file, &hash(&amy_session)).unwrap().is_none());
        assert!(matches!(
            run(&db, &root, "user_update", &json!({"username":"root","admin":false}), &ctx),
            Err(Error::Conflict("last_admin"))
        ));
        // A disabled row blocks the matching accounts-file credentials too.
        run(&db, &root, "user_update", &json!({"username":"tom","disabled":true}), &ctx).unwrap();
        assert!(token_actor(&db, &file, &hash("tom-agent")).unwrap().is_none());
    }

    #[test]
    fn revoking_a_token_releases_bindings_and_sessions() {
        let (db, file) = (db(), FileAccounts::default());
        let (_, s) = setup(&db, &json!({"username":"root","password":"password1"})).unwrap();
        let root = session_actor(&db, &file, &hash(&s)).unwrap().unwrap();
        let ctx = Ctx { origin: "https://x", file: &file };
        let t = run(&db, &root, "token_create", &json!({"name":"cli","kind":"human"}), &ctx).unwrap();
        let digest = hash(t["token"].as_str().unwrap());
        let other = create_session(&db, "root", &digest).unwrap();
        assert!(session_actor(&db, &file, &hash(&other)).unwrap().is_some());
        run(&db, &root, "token_revoke", &json!({"id":t["id"]}), &ctx).unwrap();
        assert!(session_actor(&db, &file, &hash(&other)).unwrap().is_none());
        assert!(token_actor(&db, &file, &digest).unwrap().is_none());
    }
}
