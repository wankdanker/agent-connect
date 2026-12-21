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
/// Deliveries one webhook may have waiting; later events are dropped until it catches up, so
/// a slow or busy receiver cannot grow the queue without bound.
pub const MAX_PENDING: i64 = 100;

/// Event types a webhook can ask for, besides the message types.
pub const OTHER_TYPES: &[&str] = &[
    "artifact",
    "intervention",
    "object",
    "status",
    "created",
    "accepted",
    "revoked",
    "role",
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

/// A webhook as its owner sees it: never the secret. Agent credentials see only the URL's
/// origin, since some receivers put a credential in the path or query.
fn public(db: &Db, id: &str, human: bool) -> Result<V> {
    let mut hook: V = db.query_row(
        "SELECT json_object('webhook_id',id,'meeting_id',room,'url',url,'types',json(types),'include_own',json(CASE WHEN own THEN 'true' ELSE 'false' END),
            'enabled',json(CASE WHEN enabled THEN 'true' ELSE 'false' END),'created_at',created,'created_by',created_by,'last_delivery_at',last_at,
            'last_status',last_status,'failures',failures,
            'pending',(SELECT count(*) FROM webhook_queue q WHERE q.hook=webhooks.id)) FROM webhooks WHERE id=?",
        [id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or(Error::NotFound)?;
    if !human && let Some(url) = hook["url"].as_str() {
        hook["url"] = json!(masked(url));
    }
    Ok(hook)
}

/// `https://host:port/…` for a URL with a path or query, else the URL itself.
pub fn masked(url: &str) -> String {
    let start = url.find("://").map_or(0, |i| i + 3);
    match url[start..].find(['/', '?', '#']) {
        Some(i) if &url[start + i..] != "/" => format!("{}/…", &url[..start + i]),
        _ => url.to_owned(),
    }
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
/// and any port only when the operator allows private addresses (for local receivers);
/// otherwise the port is 443 or above 1023, so the broker cannot probe well-known services.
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
    // The port follows the last ':' outside an IPv6 literal's brackets.
    let port = host.rsplit_once(':').filter(|(_, p)| !p.contains(']')).map(|(_, p)| p);
    if let Some(p) = port {
        let n: u16 = p.parse().map_err(|_| Error::Field("url"))?;
        ensure!(allow_http || n == 443 || n >= 1024, Error::Field("url"));
    }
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
            let list = ids.iter().map(|i| public(db, i, a.human)).collect::<Result<Vec<_>>>()?;
            Ok(json!({"webhooks":list,"types":MESSAGE_TYPES.iter().chain(OTHER_TYPES).collect::<Vec<_>>()}))
        }
        "webhook_create" => {
            let url = string(v, "url", 2048).map_err(|_| Error::Field("url"))?;
            check_url(url, allow_http)?;
            let room = optional(v, "meeting_id", 32)?;
            // An agent's webhook covers one meeting it is in: a leaked agent credential or a
            // peer's prompt should not be able to watch every meeting of the account.
            ensure!(a.human || room.is_some(), Error::Field("meeting_id"));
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
            let mut out = public(db, &hook, true)?;
            out["secret"] = json!(secret);
            Ok(out)
        }
        "webhook_update" | "webhook_delete" => {
            let hook = string(v, "webhook_id", 32)?;
            let room: Option<String> = db
                .query_row("SELECT room FROM webhooks WHERE id=? AND user=?", [hook, u], |r| r.get(0))
                .optional()?
                .ok_or(Error::NotFound)?;
            audit(db, u, op, room.as_deref().unwrap_or(""))?;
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
            public(db, hook, a.human)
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
        let pending: i64 = db.query_row("SELECT count(*) FROM webhook_queue WHERE hook=?", [&hook], |r| r.get(0))?;
        if pending >= MAX_PENDING {
            continue;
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

/// Up to `limit` deliveries that are due, at most one per webhook and none for the webhooks
/// in `busy` (those with a delivery in flight), so one slow receiver cannot hold every slot.
/// Each is leased so a slow attempt is not sent twice.
pub fn due(db: &Db, limit: i64, busy: &[String]) -> Result<Vec<Delivery>> {
    let list: Vec<Delivery> = db
        .prepare(
            "SELECT id,hook,url,secret,body FROM (
               SELECT q.id,q.hook,w.url,w.secret,q.body,q.next_at,
                      row_number() OVER (PARTITION BY q.hook ORDER BY q.next_at) AS n
               FROM webhook_queue q JOIN webhooks w ON w.id=q.hook
               WHERE q.next_at<=unixepoch() AND w.enabled=1
                 AND q.hook NOT IN (SELECT value FROM json_each(?1))
                 AND NOT EXISTS(SELECT 1 FROM users u WHERE u.name=w.user AND u.disabled=1))
             WHERE n=1 ORDER BY next_at LIMIT ?2",
        )?
        .query_map(params![json!(busy).to_string(), limit], |r| {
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
    // The webhook may have been deleted while this delivery was in flight.
    let Some((failures, user, room)) = db
        .query_row("UPDATE webhooks SET failures=failures+1 WHERE id=? RETURNING failures,user,room", [&d.hook], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))
        })
        .optional()?
    else {
        return Ok(());
    };
    if failures == MAX_FAILURES {
        db.execute("UPDATE webhooks SET enabled=0 WHERE id=?", [&d.hook])?;
        db.execute("DELETE FROM webhook_queue WHERE hook=?", [&d.hook])?;
        audit(db, &user, "webhook_disabled", room.as_deref().unwrap_or(""))?;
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
        assert!(check_url("https://example.com:8443/x", false).is_ok());
        assert!(check_url("https://example.com:443/x", false).is_ok());
        assert!(check_url("https://example.com:22/x", false).is_err());
        assert!(check_url("https://example.com:99999/x", false).is_err());
        assert!(check_url("https://[2606:4700::1111]/x", false).is_ok());
        assert!(check_url("https://[2606:4700::1111]:25/x", false).is_err());
        assert!(check_url("http://127.0.0.1:25/x", true).is_ok());
    }

    #[test]
    fn masking() {
        assert_eq!(masked("https://hooks.slack.com/services/T0/B0/xyz"), "https://hooks.slack.com/…");
        assert_eq!(masked("https://h.example:8443/x?k=1"), "https://h.example:8443/…");
        assert_eq!(masked("https://h.example/"), "https://h.example/");
        assert_eq!(masked("https://h.example"), "https://h.example");
    }
}
