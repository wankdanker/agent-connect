//! Outgoing webhooks: tell a URL that something happened in a meeting, so an agent or an
//! automation can act at once instead of waiting.
//!
//! Each account manages its own webhooks, from the console or with its agent's credential. A
//! delivery carries only IDs and the event type, never content: the receiver reads the event
//! with its own credential, so meeting content stays behind the broker's access checks. Events
//! are queued in the same transaction that writes them, and the server delivers the queue with
//! retries; see `server/webhooks.rs`.

use crate::meeting::MESSAGE_TYPES;
use crate::store::{audit, exists, flag, optional, string};
use crate::{Actor, Error, Result, Value as V, ensure, error::invalid, id, json, nonce, now};
use rusqlite::{Connection as Db, OptionalExtension, params};

/// The most webhooks one account may have.
pub const MAX_WEBHOOKS: i64 = 20;
/// Attempts per delivery, and the wait before each retry in seconds.
pub const RETRIES: &[i64] = &[10, 60, 300, 1800, 7200];
/// Consecutive failed attempts after which a webhook is switched off.
pub const MAX_FAILURES: i64 = 50;

/// Event types a webhook can ask for, besides the message types.
pub const OTHER_TYPES: &[&str] = &[
    "artifact",
    "intervention",
    "object",
    "status",
    "created",
    "accepted",
    "revoked",
    "paused",
    "pause",
    "resume",
    "close",
    "duration",
    "limits",
];

fn known(t: &str) -> bool {
    MESSAGE_TYPES.contains(&t) || OTHER_TYPES.contains(&t)
}

/// A webhook as its owner sees it: never the secret.
fn public(db: &Db, id: &str) -> Result<V> {
    db.query_row(
        "SELECT json_object('webhook_id',id,'meeting_id',room,'url',url,'types',json(types),'include_own',json(CASE WHEN own THEN 'true' ELSE 'false' END),
            'enabled',json(CASE WHEN enabled THEN 'true' ELSE 'false' END),'created_at',created,'created_by',created_by,'last_delivery_at',last_at,
            'last_status',last_status,'failures',failures,
            'pending',(SELECT count(*) FROM webhook_queue q WHERE q.hook=webhooks.id)) FROM webhooks WHERE id=?",
        [id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or(Error::NotFound)
}

fn types(v: &V) -> Result<Option<String>> {
    match v.get("types") {
        None | Some(V::Null) => Ok(None),
        Some(x) => {
            let list = x.as_array().filter(|l| !l.is_empty() && l.len() <= 32).ok_or(Error::Field("types"))?;
            ensure!(list.iter().all(|t| t.as_str().is_some_and(known)), Error::Field("types"));
            Ok(Some(x.to_string()))
        }
    }
}

/// Check a webhook URL: http(s) with a host, no credentials, at most 2048 bytes. Plain http
/// only when the operator allows private addresses (for local receivers).
pub fn check_url(url: &str, allow_http: bool) -> Result<()> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://").filter(|_| allow_http))
        .ok_or(Error::Field("url"))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    ensure!(
        url.len() <= 2048
            && !host.is_empty()
            && !host.contains('@')
            && !url.chars().any(|c| c.is_whitespace() || c.is_control()),
        Error::Field("url")
    );
    Ok(())
}

/// `webhook_create`, `webhooks`, `webhook_update` and `webhook_delete` for the caller's account.
/// `allow_http` mirrors the server's WEBHOOK_ALLOW_PRIVATE setting.
pub fn run(db: &Db, a: &Actor, op: &str, v: &V, allow_http: bool) -> Result<V> {
    let u = a.user.as_str();
    match op {
        "webhooks" => {
            let ids: Vec<String> = db
                .prepare("SELECT id FROM webhooks WHERE user=? ORDER BY created")?
                .query_map([u], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let list = ids.iter().map(|i| public(db, i)).collect::<Result<Vec<_>>>()?;
            Ok(json!({"webhooks":list,"types":MESSAGE_TYPES.iter().chain(OTHER_TYPES).collect::<Vec<_>>()}))
        }
        "webhook_create" => {
            let url = string(v, "url", 2048).map_err(|_| Error::Field("url"))?;
            check_url(url, allow_http)?;
            let room = optional(v, "meeting_id", 32)?;
            if let Some(m) = room {
                ensure!(
                    exists(db, "SELECT 1 FROM members WHERE room=? AND user=?", [m, u])?,
                    Error::Forbidden("forbidden")
                );
            }
            let count: i64 = db.query_row("SELECT count(*) FROM webhooks WHERE user=?", [u], |r| r.get(0))?;
            ensure!(count < MAX_WEBHOOKS, Error::Invalid("webhook_limit"));
            let hook = id();
            let secret = nonce("whsec_");
            db.execute(
                "INSERT INTO webhooks(id,user,room,url,secret,types,own,enabled,created,created_by,failures)
                 VALUES(?,?,?,?,?,?,?,1,?,?,0)",
                params![
                    hook,
                    u,
                    room,
                    url,
                    secret,
                    types(v)?,
                    flag(v, "include_own")?.unwrap_or(false),
                    now(),
                    if a.human { "human" } else { "agent" }
                ],
            )?;
            audit(db, u, op, room.unwrap_or(""))?;
            let mut out = public(db, &hook)?;
            out["secret"] = json!(secret);
            Ok(out)
        }
        "webhook_update" | "webhook_delete" => {
            let hook = string(v, "webhook_id", 32)?;
            ensure!(exists(db, "SELECT 1 FROM webhooks WHERE id=? AND user=?", [hook, u])?, Error::NotFound);
            audit(db, u, op, "")?;
            if op == "webhook_delete" {
                db.execute("DELETE FROM webhooks WHERE id=?", [hook])?;
                return Ok(json!({}));
            }
            let mut changed = false;
            if let Some(on) = flag(v, "enabled")? {
                db.execute(
                    "UPDATE webhooks SET enabled=?, failures=CASE WHEN ? THEN 0 ELSE failures END WHERE id=?",
                    params![on, on, hook],
                )?;
                if !on {
                    db.execute("DELETE FROM webhook_queue WHERE hook=?", [hook])?;
                }
                changed = true;
            }
            if v.get("types").is_some() {
                db.execute("UPDATE webhooks SET types=? WHERE id=?", params![types(v)?, hook])?;
                changed = true;
            }
            if let Some(own) = flag(v, "include_own")? {
                db.execute("UPDATE webhooks SET own=? WHERE id=?", params![own, hook])?;
                changed = true;
            }
            ensure!(changed, invalid());
            public(db, hook)
        }
        _ => Err(Error::Invalid("invalid_operation")),
    }
}

/// Queue deliveries of event `e` for every matching webhook whose account is still a member.
pub(crate) fn enqueue(db: &Db, e: &V) -> Result<()> {
    let m = e["meeting_id"].as_str().unwrap_or_default();
    let kind = e["type"].as_str().unwrap_or_default();
    let actor = e["user"].as_str().unwrap_or_default();
    let hooks: Vec<(String, String, Option<String>, bool)> = db
        .prepare(
            "SELECT w.id,w.user,w.types,w.own FROM webhooks w JOIN members p ON p.room=?1 AND p.user=w.user
             WHERE w.enabled=1 AND (w.room IS NULL OR w.room=?1)
               AND NOT EXISTS(SELECT 1 FROM users u WHERE u.name=w.user AND u.disabled=1)",
        )?
        .query_map([m], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (hook, user, wanted, own) in hooks {
        if !own && !actor.is_empty() && actor == user {
            continue;
        }
        if let Some(w) = wanted {
            let list: V = serde_json::from_str(&w).unwrap_or(V::Null);
            if !list.as_array().is_some_and(|l| l.iter().any(|t| t == kind)) {
                continue;
            }
        }
        let delivery = id();
        let mut body = json!({"webhook_id":hook,"delivery_id":delivery,"meeting_id":m,"sequence":e["sequence"],
            "type":kind,"message_id":e["message_id"],"user":e["user"],"created_at":e["created_at"]});
        for k in ["object_id", "artifact_id"] {
            if e[k].is_string() {
                body[k] = e[k].clone();
            }
        }
        if let Some(k) = e["object"]["kind"].as_str() {
            body["object_kind"] = json!(k);
        }
        db.execute(
            "INSERT INTO webhook_queue(id,hook,body,attempts,next_at) VALUES(?,?,?,0,?)",
            params![delivery, hook, body.to_string(), now()],
        )?;
    }
    Ok(())
}

/// A queued delivery, leased to the caller for a minute.
#[derive(Debug)]
pub struct Delivery {
    pub id: String,
    pub hook: String,
    pub url: String,
    pub secret: String,
    pub body: String,
    pub kind: String,
}

/// Up to `limit` deliveries that are due, leased so a slow attempt is not sent twice.
pub fn due(db: &Db, limit: i64) -> Result<Vec<Delivery>> {
    let list: Vec<Delivery> = db
        .prepare(
            "SELECT q.id,q.hook,w.url,w.secret,q.body FROM webhook_queue q JOIN webhooks w ON w.id=q.hook
             WHERE q.next_at<=unixepoch() AND w.enabled=1 ORDER BY q.next_at LIMIT ?",
        )?
        .query_map([limit], |r| {
            let body: String = r.get(4)?;
            let kind = serde_json::from_str::<V>(&body).ok().and_then(|b| b["type"].as_str().map(String::from));
            Ok(Delivery {
                id: r.get(0)?,
                hook: r.get(1)?,
                url: r.get(2)?,
                secret: r.get(3)?,
                body,
                kind: kind.unwrap_or_default(),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    for d in &list {
        db.execute("UPDATE webhook_queue SET next_at=unixepoch()+60 WHERE id=?", [&d.id])?;
    }
    Ok(list)
}

/// Record an attempt: `status` is the HTTP status or a short reason. Failures retry with
/// backoff, and a webhook that keeps failing is switched off.
pub fn finish(db: &Db, d: &Delivery, ok: bool, status: &str) -> Result<()> {
    db.execute("UPDATE webhooks SET last_at=unixepoch(), last_status=? WHERE id=?", params![status, d.hook])?;
    if ok {
        db.execute("DELETE FROM webhook_queue WHERE id=?", [&d.id])?;
        db.execute("UPDATE webhooks SET failures=0 WHERE id=?", [&d.hook])?;
        return Ok(());
    }
    let attempts: i64 = db
        .query_row("UPDATE webhook_queue SET attempts=attempts+1 WHERE id=? RETURNING attempts", [&d.id], |r| r.get(0))
        .optional()?
        .unwrap_or(i64::MAX);
    match RETRIES.get(attempts as usize - 1) {
        Some(wait) if attempts >= 1 => {
            db.execute("UPDATE webhook_queue SET next_at=unixepoch()+? WHERE id=?", params![wait, d.id])?;
        }
        _ => {
            db.execute("DELETE FROM webhook_queue WHERE id=?", [&d.id])?;
        }
    }
    let failures: i64 =
        db.query_row("UPDATE webhooks SET failures=failures+1 WHERE id=? RETURNING failures", [&d.hook], |r| r.get(0))?;
    if failures >= MAX_FAILURES {
        db.execute("UPDATE webhooks SET enabled=0 WHERE id=?", [&d.hook])?;
        db.execute("DELETE FROM webhook_queue WHERE hook=?", [&d.hook])?;
    }
    Ok(())
}

/// Drop queued deliveries for webhooks whose owner has left the meeting.
pub fn cleanup(db: &Db) -> Result<()> {
    db.execute(
        "DELETE FROM webhook_queue WHERE id IN (SELECT q.id FROM webhook_queue q JOIN webhooks w ON w.id=q.hook
         WHERE NOT EXISTS(SELECT 1 FROM members p WHERE p.user=w.user AND p.room=json_extract(q.body,'$.meeting_id')))",
        [],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert!(check_url("https://hooks.example.com/x?y=1", false).is_ok());
        assert!(check_url("http://127.0.0.1:9000/hook", false).is_err());
        assert!(check_url("http://127.0.0.1:9000/hook", true).is_ok());
        assert!(check_url("https://user:pass@example.com/", false).is_err());
        assert!(check_url("ftp://example.com/", true).is_err());
        assert!(check_url("https:///nohost", false).is_err());
    }
}
