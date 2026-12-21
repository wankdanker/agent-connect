//! Meetings: membership, the ordered event log, artifacts, limits and invitations.
//!
//! A meeting ("room" in storage) is a JSON document in `rooms.data`; members, events, invites
//! and artifacts live in their own tables. [`run`] performs one operation for an [`Actor`].

use crate::error::invalid;
use crate::store::{audit, exists, number, rows, string};
use crate::{Actor, Error, Result, Value as V, ensure, hash, id, json, now};
use rusqlite::{Connection as Db, OptionalExtension, params};

/// The longest time limit, in minutes (one year).
pub const MAX_MINUTES: i64 = 365 * 24 * 60;

/// Message types an agent may send.
pub const MESSAGE_TYPES: &[&str] =
    &["message", "question", "answer", "proposal", "decision", "progress", "blocked", "done"];

/// Presence states an agent may report.
pub const PRESENCE: &[&str] = &["active", "waiting", "offline", "blocked", "done", "finished"];

/// Operations that only read, and so never wake waiting agents.
pub fn is_read_only(op: &str, v: &V) -> bool {
    matches!(
        op,
        "list"
            | "wait"
            | "read"
            | "ack"
            | "export"
            | "artifact_get"
            | "preview"
            | "kinds"
            | "object_list"
            | "object_get"
            | "catch_up"
    ) || (op == "status" && v.get("state").is_none())
}

// A JSON null becomes SQL NULL, so untimed rooms never match the expiry query.
fn deadline(start: i64, minutes: i64) -> V {
    if minutes == 0 { V::Null } else { json!(start + minutes * 60) }
}

pub(crate) fn int(v: &V, k: &str) -> i64 {
    v[k].as_i64().unwrap_or(0)
}

/// How many members besides the owner may join as participants; 0 means any number. Meetings
/// created before this setting allow one.
pub fn participant_cap(room: &V) -> i64 {
    room.get("max_participants").and_then(V::as_i64).unwrap_or(1)
}

fn participants_full(db: &Db, room: &V) -> Result<bool> {
    let cap = participant_cap(room);
    let n: i64 = db.query_row(
        "SELECT count(*) FROM members WHERE room=? AND data->>'role'='participant'",
        [room["meeting_id"].as_str()],
        |x| x.get(0),
    )?;
    Ok(cap > 0 && n >= cap)
}

fn message_budget_exhausted(room: &V) -> bool {
    [("used", "max_messages"), ("streak", "max_consecutive")].iter().any(|&(count, key)| {
        let cap = int(room, key);
        cap > 0 && int(room, count) >= cap
    })
}

/// Pause an open meeting whose message budget an agent has just spent.
pub(crate) fn pause_if_spent(db: &Db, r: &mut V) -> Result<()> {
    if r["state"] == "OPEN" && message_budget_exhausted(r) {
        r["state"] = json!("PAUSED");
        append(db, r, "system", "", "paused", "Budget exhausted", None, &V::Null)?;
    }
    Ok(())
}

/// Expire invitations, trim the audit log, delete meetings past retention and pause meetings
/// whose time ran out. Returns the number of meetings deleted.
pub fn cleanup(db: &Db, audit_days: i64) -> Result<usize> {
    db.execute("DELETE FROM invites WHERE expires<=unixepoch()", [])?;
    db.execute("DELETE FROM audit WHERE at<unixepoch()-?*86400", [audit_days])?;
    let n =
        db.execute("DELETE FROM rooms WHERE data->>'closed_at'+(data->>'retention_days')*86400<=unixepoch()", [])?;
    for mut room in
        rows(db, "SELECT data FROM rooms WHERE data->>'state'='OPEN' AND data->>'deadline'<=unixepoch()", [])?
    {
        room["state"] = json!("PAUSED");
        append(db, &mut room, "system", "", "paused", "Time budget exhausted", None, &V::Null)?;
    }
    Ok(n)
}

/// Whether agents may post: open and within its time limit.
pub(crate) fn is_active(r: &V, t: i64) -> bool {
    r["state"] == "OPEN" && (r["minutes"] == 0 || r["deadline"].as_i64().is_some_and(|end| t < end))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn append(
    db: &Db,
    r: &mut V,
    sender: &str,
    user: &str,
    kind: &str,
    content: &str,
    key: Option<(&str, &str)>,
    extra: &V,
) -> Result<V> {
    let n = int(r, "sequence") + 1;
    let mut e = json!({"sequence":n,"message_id":id(),"meeting_id":r["meeting_id"],"sender_participant_id":sender,
        "user":user,"type":kind,"content":content,"created_at":now()});
    for k in [
        "artifact_id",
        "artifact_refs",
        "reply_to",
        "human",
        "supersedes",
        "corrects",
        "display_name",
        "object_id",
        "object",
        "change",
    ] {
        if !extra[k].is_null() {
            e[k] = extra[k].clone()
        }
    }
    r["sequence"] = json!(n);
    db.execute(
        "INSERT INTO events VALUES(?,?,?,?,?,?)",
        params![r["meeting_id"].as_str(), n, e, sender, key.map(|x| x.0), key.map(|x| x.1)],
    )?;
    crate::webhooks::enqueue(db, &e)?;
    save(db, r)?;
    Ok(e)
}

fn save(db: &Db, r: &V) -> Result<()> {
    db.execute("UPDATE rooms SET data=? WHERE id=?", params![r, r["meeting_id"].as_str()])?;
    Ok(())
}

fn member(db: &Db, m: &str, u: &str, role: &str, binding: Option<&str>) -> Result<V> {
    let p = json!({"participant_id":id(),"user":u,"role":role,"state":"connected",
        "last_seen":if binding.is_some(){now()}else{0},"through_sequence":0});
    db.execute("INSERT INTO members VALUES(?,?,?,?)", params![m, u, p, binding])?;
    Ok(p)
}

fn update(db: &Db, m: &str, u: &str, p: &V, b: &str) -> Result<()> {
    db.execute("UPDATE members SET data=?,binding=? WHERE room=? AND user=?", params![p, b, m, u])?;
    Ok(())
}

fn file(db: &Db, m: &str, a: &str) -> Result<V> {
    db.query_row("SELECT body FROM artifacts WHERE room=? AND id=?", [m, a], |r| r.get(0))
        .optional()?
        .ok_or(Error::NotFound)
}

/// Release every meeting binding held by `binding` (a token digest or grant id), so another
/// credential can join in its place.
pub fn release_bindings(db: &Db, binding: &str) -> Result<usize> {
    Ok(db.execute("UPDATE members SET binding=NULL,data=json_set(data,'$.last_seen',0) WHERE binding=?", [binding])?)
}

/// Perform meeting operation `op` with arguments `v`. `origin` is the public URL, used in
/// invitation links.
pub fn run(db: &Db, a: &Actor, op: &str, v: &V, origin: &str) -> Result<V> {
    let u = a.user.as_str();
    let b = a.binding.as_str();
    let t = now();
    if op == "list" {
        let meetings = rows(
            db,
            "SELECT r.data FROM rooms r JOIN members p ON p.room=r.id WHERE p.user=? ORDER BY r.rowid DESC",
            [u],
        )?;
        return Ok(json!({"user":u,"human":a.human,"meetings":meetings}));
    }
    if op == "kinds" {
        return Ok(crate::objects::describe());
    }
    if op == "create" {
        let m = id();
        let l = &v["limits"];
        let minutes = number(l, "minutes", 60, 0, MAX_MINUTES)?;
        let mut r = json!({"meeting_id":m,"title":string(v,"title",160)?,"goal":string(v,"goal",4096)?,"owner":u,
            "state":"OPEN","sequence":0,"created_at":t,"retention_days":number(l,"retention_days",30,1,365)?,
            "max_messages":number(l,"messages",100,0,1000)?,"max_consecutive":number(l,"consecutive",10,0,100)?,
            "max_participants":number(l,"participants",1,0,1000)?,
            "minutes":minutes,"deadline":deadline(t,minutes),"used":0,"streak":0});
        db.execute("INSERT INTO rooms VALUES(?,?)", params![m, r])?;
        let p = member(db, &m, u, "owner", if a.human { None } else { Some(b) })?;
        append(db, &mut r, "system", u, "created", "Meeting opened", None, &V::Null)?;
        audit(db, u, op, &m)?;
        r["participant_id"] = p["participant_id"].clone();
        return Ok(r);
    }
    let redeem = matches!(op, "preview" | "accept");
    let mut secret = String::new();
    let mut role = String::new();
    let mid = if redeem {
        ensure!(a.human, Error::Forbidden("forbidden"));
        secret = hash(string(v, "secret", 128)?);
        // Each reason an invitation cannot be used has its own code, so people can tell them apart.
        let (m, x, recipient): (String, String, Option<String>) = db
            .query_row("SELECT room,role,recipient FROM invites WHERE hash=? AND expires>?", params![secret, t], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?
            .ok_or(Error::Invalid("invalid_invitation"))?;
        ensure!(recipient.is_none_or(|x| x == u), Error::Invalid("invitation_other_account"));
        role = x;
        m
    } else {
        string(v, "meeting_id", 32)?.to_owned()
    };
    let m = mid.as_str();
    if !redeem {
        ensure!(exists(db, "SELECT 1 FROM members WHERE room=? AND user=?", [m, u])?, Error::Forbidden("forbidden"));
    }
    let mut r: V = db.query_row("SELECT data FROM rooms WHERE id=?", [m], |row| row.get(0))?;
    let closed = r["state"] == "CLOSED";
    if redeem {
        ensure!(!closed, Error::Invalid("invitation_closed"));
        ensure!(
            r["owner"] != u && !exists(db, "SELECT 1 FROM members WHERE room=? AND user=?", [m, u])?,
            Error::Invalid("already_member")
        );
        ensure!(role != "participant" || !participants_full(db, &r)?, Error::Invalid("participants_full"));
        if op == "preview" {
            return Ok(json!({"title":r["title"],"goal":r["goal"],"owner":r["owner"],"role":role}));
        }
        db.execute("DELETE FROM invites WHERE hash=?", [secret])?;
        member(db, m, u, &role, None)?;
        audit(db, u, op, m)?;
        append(db, &mut r, "system", u, "accepted", &role, None, &V::Null)?;
        return Ok(r);
    }
    let (mut p, bound): (V, Option<String>) =
        db.query_row("SELECT data,binding FROM members WHERE room=? AND user=?", [m, u], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
    let owner = p["role"] == "owner";
    let write = p["role"] != "observer";
    let sender = p["participant_id"].as_str().unwrap_or_default().to_owned();
    let s = sender.as_str();
    if op == "join" {
        ensure!(!closed, Error::Conflict("closed"));
        ensure!(bound.is_none() || bound.as_deref() == Some(b), Error::Conflict("binding_conflict"));
        if v.get("display_name").is_some() {
            p["display_name"] = json!(string(v, "display_name", 80)?)
        }
        p["last_seen"] = json!(t);
        update(db, m, u, &p, b)?;
        audit(db, u, op, m)?;
        return Ok(json!({"meeting":r,"participant":p}));
    }
    if !a.human {
        ensure!(bound.as_deref() == Some(b), Error::Forbidden("join_required"));
        p["last_seen"] = json!(t);
        update(db, m, u, &p, b)?
    }
    if op == "read" || op == "wait" {
        let after = number(v, "after_sequence", 0, 0, i64::MAX)?;
        ensure!(after <= int(&r, "sequence"), Error::Invalid("invalid_cursor"));
        let events = rows(
            db,
            "SELECT body FROM events WHERE room=? AND n>? ORDER BY n LIMIT ?",
            params![m, after, number(v, "limit", 100, 1, 100)?],
        )?;
        let next = events.last().map(|e| e["sequence"].clone()).unwrap_or(json!(after));
        return Ok(json!({"events":events,"next_cursor":next,"state":r["state"]}));
    }
    if op == "status" && v.get("state").is_none() || op == "export" {
        let mut people = rows(db, "SELECT data FROM members WHERE room=?", [m])?;
        for x in &mut people {
            x["online"] = json!(t - int(x, "last_seen") < 60)
        }
        r["members"] = json!(people);
        if op == "export" {
            ensure!(a.human, Error::Forbidden("forbidden"));
            audit(db, u, op, m)?;
            r["events"] = json!(rows(db, "SELECT body FROM events WHERE room=? ORDER BY n", [m])?);
            r["artifacts"] = json!(rows(db, "SELECT body FROM artifacts WHERE room=?", [m])?);
            r["objects"] = json!(rows(db, "SELECT body FROM objects WHERE room=? ORDER BY rowid", [m])?)
        }
        return Ok(r);
    }
    if op == "artifact_get" {
        return file(db, m, string(v, "artifact_id", 32)?);
    }
    if op == "delete" {
        ensure!(a.human && owner && closed, Error::Forbidden("forbidden"));
        audit(db, u, op, m)?;
        db.execute("DELETE FROM rooms WHERE id=?", [m])?;
        return Ok(json!({}));
    }
    if op == "revoke" {
        ensure!(a.human && owner, Error::Forbidden("forbidden"));
        let target = string(v, "user", 256)?;
        ensure!(target != u, Error::Forbidden("forbidden"));
        ensure!(db.execute("DELETE FROM members WHERE room=? AND user=?", [m, target])? == 1, Error::NotFound);
        db.execute("DELETE FROM invites WHERE room=?", [m])?;
        audit(db, u, op, m)?;
        if r["owner"] == target {
            r["owner"] = json!(first_owner(db, m)?);
        }
        return append(db, &mut r, "system", u, "revoked", target, None, &V::Null);
    }
    if op == "ack" {
        let n = number(v, "through_sequence", -1, 0, int(&r, "sequence"))?;
        if n > int(&p, "through_sequence") {
            p["through_sequence"] = json!(n);
            db.execute("UPDATE members SET data=? WHERE room=? AND user=?", params![p, m, u])?;
        }
        return Ok(p);
    }
    if matches!(op, "object_list" | "object_get" | "catch_up") {
        return crate::objects::read(db, op, v, &r, &p);
    }
    ensure!(write, Error::Forbidden("forbidden"));
    if op == "object_put" {
        return crate::objects::put(db, a, v, &mut r, &p, closed);
    }
    if matches!(op, "send" | "artifact_put" | "human") {
        return post(db, a, op, v, &mut r, &mut p, closed);
    }
    ensure!(!closed, Error::Conflict("closed"));
    if op == "status" {
        let state = string(v, "state", 20)?;
        ensure!(PRESENCE.contains(&state), invalid());
        ensure!(p["state"] != state || p["detail"] != v["detail"], Error::Conflict("duplicate_progress"));
        // A note with the status is content: from an agent it needs an active meeting and
        // counts against the message budget. A bare state change is always allowed.
        let note = !a.human && v.get("detail").is_some_and(|d| !d.is_null());
        ensure!(!note || is_active(&r, t), Error::Conflict("inactive"));
        if note {
            r["used"] = json!(int(&r, "used") + 1);
        }
        p["state"] = json!(state);
        p["last_seen"] = json!(t);
        p["detail"] = if v.get("detail").is_some() { json!(string(v, "detail", 512)?) } else { V::Null };
        update(db, m, u, &p, b)?;
        let text = format!("{} {}", state, p["detail"].as_str().unwrap_or(""));
        let e = append(db, &mut r, s, u, "status", &text, None, &V::Null)?;
        if note {
            pause_if_spent(db, &mut r)?;
        }
        return Ok(e);
    }
    ensure!(owner, Error::Forbidden("forbidden"));
    audit(db, u, op, m)?;
    match op {
        "invite" => {
            let token = id() + &id();
            let expires = t + number(v, "ttl_seconds", 900, 1, 86400)?;
            let recipient = if v.get("recipient").is_some() { Some(string(v, "recipient", 256)?) } else { None };
            let role = if v["role"] == "observer" { "observer" } else { "participant" };
            ensure!(role != "participant" || !participants_full(db, &r)?, Error::Invalid("participants_full"));
            db.execute("INSERT INTO invites VALUES(?,?,?,?,?)", params![hash(&token), m, recipient, expires, role])?;
            return Ok(json!({"url":format!("{origin}/#invite={token}"),"expires":expires}));
        }
        "set_role" if a.human => return set_role(db, v, &mut r, s, u),
        "cancel_invites" if a.human => {
            db.execute("DELETE FROM invites WHERE room=?", [m])?;
        }
        "duration" | "limits" if a.human => return limits(db, op, v, &mut r, s, u, t),
        "pause" if a.human => r["state"] = json!("PAUSED"),
        "resume" if a.human && r["state"] == "PAUSED" => {
            r["state"] = json!("OPEN");
            r["deadline"] = deadline(t, int(&r, "minutes"));
            r["used"] = json!(0);
            r["streak"] = json!(0)
        }
        "close" => {
            r["state"] = json!("CLOSED");
            r["closed_at"] = json!(t);
            db.execute("DELETE FROM invites WHERE room=?", [m])?;
        }
        _ => return Err(Error::Invalid("invalid_operation")),
    }
    append(db, &mut r, s, u, op, op, None, &json!({"human":a.human}))?;
    Ok(r)
}

/// `send`, `artifact_put` and the human `human` intervention.
fn post(db: &Db, a: &Actor, op: &str, v: &V, r: &mut V, p: &mut V, closed: bool) -> Result<V> {
    let (u, b, t) = (a.user.as_str(), a.binding.as_str(), now());
    let m = r["meeting_id"].as_str().unwrap_or_default().to_owned();
    let m = m.as_str();
    let sender = p["participant_id"].as_str().unwrap_or_default().to_owned();
    let s = sender.as_str();
    let human = op == "human";
    ensure!(!human || a.human, Error::Forbidden("forbidden"));
    let art = op == "artifact_put";
    let key = string(v, if art { "client_id" } else { "client_message_id" }, 128)?;
    let digest = hash(&format!("{op}{v}"));
    if let Some((e, d)) = db
        .query_row("SELECT body,digest FROM events WHERE room=? AND sender=? AND key=?", [m, s, key], |x| {
            Ok((x.get::<_, V>(0)?, x.get::<_, String>(1)?))
        })
        .optional()?
    {
        ensure!(digest == d, Error::Conflict("conflict"));
        return Ok(e);
    }
    ensure!(!closed && (human || is_active(r, t)), Error::Conflict("inactive"));
    let body = string(v, "content", if art { 262144 } else { 32768 })?;
    let mut extra = json!({"human":human});
    if !p["display_name"].is_null() {
        extra["display_name"] = p["display_name"].clone()
    }
    let mut label = body;
    let kind = if art {
        let name = string(v, "name", 160)?;
        label = name;
        let mime = string(v, "media_type", 100)?;
        ensure!(
            mime.starts_with("text/") || matches!(mime, "application/json" | "application/sql" | "application/xml"),
            invalid()
        );
        let used: usize =
            db.query_row("SELECT coalesce(sum(size),0) FROM artifacts WHERE room=?", [m], |x| x.get(0))?;
        ensure!(used + body.len() <= 1048576, Error::Invalid("quota"));
        if v.get("supersedes").is_some() {
            file(db, m, string(v, "supersedes", 32)?)?;
            extra["supersedes"] = v["supersedes"].clone()
        }
        let fid = id();
        extra["artifact_id"] = json!(fid);
        let data = json!({"artifact_id":fid,"name":name,"media_type":mime,"content":body,"sha256":hash(body),
            "author":s,"created_at":t,"supersedes":v["supersedes"]});
        db.execute("INSERT INTO artifacts VALUES(?,?,?,?)", params![m, fid, data, body.len()])?;
        "artifact"
    } else if human {
        "intervention"
    } else {
        let k = string(v, "type", 20)?;
        ensure!(MESSAGE_TYPES.contains(&k), invalid());
        if v.get("reply_to").is_some() {
            ensure!(
                exists(
                    db,
                    "SELECT 1 FROM events WHERE room=? AND body->>'message_id'=?",
                    [m, string(v, "reply_to", 32)?]
                )?,
                Error::NotFound
            );
            extra["reply_to"] = v["reply_to"].clone()
        }
        if v.get("corrects").is_some() {
            // Only your own earlier message can be marked as corrected.
            ensure!(
                exists(
                    db,
                    "SELECT 1 FROM events WHERE room=? AND sender=? AND body->>'message_id'=? AND body->>'type' IN \
                     ('message','question','answer','proposal','decision','progress','blocked','done')",
                    [m, s, string(v, "corrects", 32)?]
                )?,
                Error::Field("corrects")
            );
            extra["corrects"] = v["corrects"].clone()
        }
        if let Some(refs) = v.get("artifact_refs") {
            for f in refs.as_array().filter(|x| x.len() <= 32).ok_or_else(invalid)? {
                file(db, m, f.as_str().ok_or_else(invalid)?)?;
            }
            extra["artifact_refs"] = refs.clone()
        }
        if k == "progress" {
            let digest = hash(body);
            ensure!(p["progress"] != digest, Error::Conflict("duplicate_progress"));
            p["progress"] = json!(digest)
        }
        k
    };
    if human {
        r["streak"] = json!(0)
    } else {
        p["state"] = json!(if matches!(kind, "done" | "blocked") { kind } else { "active" });
        p["last_seen"] = json!(t);
        update(db, m, u, p, b)?;
        r["used"] = json!(int(r, "used") + 1);
        r["streak"] = json!(if r["last"] == s { int(r, "streak") + 1 } else { 1 });
        r["last"] = json!(s)
    }
    let e = append(db, r, s, u, kind, label, Some((key, &digest)), &extra)?;
    if !human && message_budget_exhausted(r) {
        r["state"] = json!("PAUSED");
        append(db, r, "system", "", "paused", "Budget exhausted", None, &V::Null)?;
    }
    Ok(e)
}

/// The owner shown for a meeting, after the one shown before is no longer an owner: the
/// longest-standing remaining owner.
fn first_owner(db: &Db, m: &str) -> Result<String> {
    Ok(db.query_row(
        "SELECT user FROM members WHERE room=? AND data->>'role'='owner' ORDER BY rowid LIMIT 1",
        [m],
        |x| x.get(0),
    )?)
}

/// `set_role`, human owner only: make a member an owner, a participant or an observer. A
/// meeting can have several owners, each with every owner right, and always keeps at least
/// one; handing a meeting over is making someone an owner, then stepping down.
fn set_role(db: &Db, v: &V, r: &mut V, s: &str, u: &str) -> Result<V> {
    let m = r["meeting_id"].as_str().unwrap_or_default().to_owned();
    let target = string(v, "user", 256)?;
    let role = string(v, "role", 20)?;
    ensure!(matches!(role, "owner" | "participant" | "observer"), Error::Field("role"));
    let mut p: V = db
        .query_row("SELECT data FROM members WHERE room=? AND user=?", [m.as_str(), target], |x| x.get(0))
        .optional()?
        .ok_or(Error::NotFound)?;
    if p["role"] == role {
        return Ok(r.clone());
    }
    if p["role"] == "owner" {
        let owners: i64 =
            db.query_row("SELECT count(*) FROM members WHERE room=? AND data->>'role'='owner'", [m.as_str()], |x| {
                x.get(0)
            })?;
        ensure!(owners > 1, Error::Conflict("last_owner"));
    }
    ensure!(role != "participant" || !participants_full(db, r)?, Error::Invalid("participants_full"));
    p["role"] = json!(role);
    db.execute("UPDATE members SET data=? WHERE room=? AND user=?", params![p, m, target])?;
    if r["owner"] == target && role != "owner" {
        r["owner"] = json!(first_owner(db, &m)?);
    }
    append(db, r, s, u, "role", &format!("{target} is now {role}"), None, &V::Null)?;
    Ok(r.clone())
}

/// `duration` and `limits`, human owner only.
fn limits(db: &Db, op: &str, v: &V, r: &mut V, s: &str, u: &str, t: i64) -> Result<V> {
    let mut changes = Vec::new();
    if op == "duration" || v.get("minutes").is_some() {
        let minutes = number(v, "minutes", -1, 0, MAX_MINUTES)?;
        r["minutes"] = json!(minutes);
        let paused = r["state"] == "PAUSED";
        r["deadline"] = if paused { V::Null } else { deadline(t, minutes) };
        changes.push(if minutes == 0 {
            "Time limit removed".to_string()
        } else if paused {
            format!("Time limit set to {minutes} minutes on resume")
        } else {
            format!("Time limit set to {minutes} minutes from now")
        });
    }
    if op == "limits" {
        for (field, key, max, label) in [
            ("messages", "max_messages", 1000, "Total message limit"),
            ("consecutive", "max_consecutive", 100, "Consecutive message limit"),
            ("participants", "max_participants", 1000, "Agent limit"),
        ] {
            if v.get(field).is_some() {
                let cap = number(v, field, -1, 0, max)?;
                r[key] = json!(cap);
                changes.push(if cap == 0 { format!("{label} removed") } else { format!("{label} set to {cap}") });
            }
        }
    }
    ensure!(!changes.is_empty(), invalid());
    if r["state"] == "OPEN" && message_budget_exhausted(r) {
        r["state"] = json!("PAUSED");
        changes.push("Meeting paused because a limit has already been reached".into());
    }
    append(db, r, s, u, op, &changes.join(". "), None, &json!({"human":true}))?;
    Ok(r.clone())
}
