use super::*;
use rusqlite::{Connection as Db, OptionalExtension, Params, params};
use sha2::{Digest, Sha256};
pub fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s))
}
pub fn now() -> i64 {
    std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64
}
fn id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
fn string<'a>(v: &'a V, k: &str, max: usize) -> Result<&'a str> {
    v[k].as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= max)
        .ok_or_else(|| anyhow!("invalid_input"))
}
fn number(v: &V, k: &str, d: i64, min: i64, max: i64) -> Result<i64> {
    let n = match v.get(k) {
        None => d,
        Some(x) => x.as_i64().ok_or(anyhow!("invalid_input"))?,
    };
    ensure!((min..=max).contains(&n), "invalid_input");
    Ok(n)
}
pub const MAX_MINUTES: i64 = 365 * 24 * 60;

// A JSON null becomes SQL NULL, so untimed rooms never match the expiry query.
fn deadline(start: i64, minutes: i64) -> V {
    if minutes == 0 {
        V::Null
    } else {
        json!(start + minutes * 60)
    }
}

fn message_budget_exhausted(room: &V) -> bool {
    [("used", "max_messages"), ("streak", "max_consecutive")]
        .iter()
        .any(|&(count, key)| {
            let cap = room[key].as_i64().unwrap();
            cap > 0 && room[count].as_i64().unwrap() >= cap
        })
}

fn rows(db: &Db, sql: &str, p: impl Params) -> Result<Vec<V>> {
    Ok(db
        .prepare(sql)?
        .query_map(p, |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}
pub fn audit(db: &Db, u: &str, op: &str, m: &str) -> Result<()> {
    db.execute("INSERT INTO audit VALUES(unixepoch(),?,?,?)", [u, op, m])?;
    Ok(())
}
pub fn cleanup(db: &Db, days: i64) -> Result<usize> {
    db.execute("DELETE FROM invites WHERE expires<=unixepoch()", [])?;
    db.execute("DELETE FROM audit WHERE at<unixepoch()-?*86400", [days])?;
    let n = db.execute(
        "DELETE FROM rooms WHERE data->>'closed_at'+(data->>'retention_days')*86400<=unixepoch()",
        [],
    )?;
    for mut room in rows(
        db,
        "SELECT data FROM rooms WHERE data->>'state'='OPEN' AND data->>'deadline'<=unixepoch()",
        [],
    )? {
        room["state"] = json!("PAUSED");
        append(
            db,
            &mut room,
            "system",
            "",
            "paused",
            "Time budget exhausted",
            None,
            &V::Null,
        )?;
    }
    Ok(n)
}
fn append(
    db: &Db,
    r: &mut V,
    sender: &str,
    user: &str,
    kind: &str,
    content: &str,
    key: Option<(&str, &str)>,
    extra: &V,
) -> Result<V> {
    let n = r["sequence"].as_i64().unwrap() + 1;
    let mut e = json!({"sequence":n,"message_id":id(),"meeting_id":r["meeting_id"],"sender_participant_id":sender,"user":user,"type":kind,"content":content,"created_at":now()});
    for k in [
        "artifact_id",
        "artifact_refs",
        "reply_to",
        "human",
        "supersedes",
    ] {
        if !extra[k].is_null() {
            e[k] = extra[k].clone()
        }
    }
    r["sequence"] = json!(n);
    db.execute(
        "INSERT INTO events VALUES(?,?,?,?,?,?)",
        params![
            r["meeting_id"].as_str(),
            n,
            e,
            sender,
            key.map(|x| x.0),
            key.map(|x| x.1)
        ],
    )?;
    save(db, r)?;
    Ok(e)
}
fn save(db: &Db, r: &V) -> Result<()> {
    db.execute(
        "UPDATE rooms SET data=? WHERE id=?",
        params![r, r["meeting_id"].as_str()],
    )?;
    Ok(())
}
fn member(db: &Db, m: &str, u: &str, role: &str, binding: Option<&str>) -> Result<V> {
    let p = json!({"participant_id":id(),"user":u,"role":role,"state":"connected","last_seen":if binding.is_some(){now()}else{0},"through_sequence":0});
    db.execute(
        "INSERT INTO members VALUES(?,?,?,?)",
        params![m, u, p, binding],
    )?;
    Ok(p)
}
fn update(db: &Db, m: &str, u: &str, p: &V, b: &str) -> Result<()> {
    db.execute(
        "UPDATE members SET data=?,binding=? WHERE room=? AND user=?",
        params![p, b, m, u],
    )?;
    Ok(())
}
fn file(db: &Db, m: &str, a: &str) -> Result<V> {
    Ok(db
        .query_row(
            "SELECT body FROM artifacts WHERE room=? AND id=?",
            [m, a],
            |r| r.get(0),
        )
        .optional()?
        .ok_or(anyhow!("not_found"))?)
}
pub struct Actor {
    pub user: String,
    pub binding: String,
    pub human: bool,
}
pub fn run(db: &Db, a: &Actor, op: &str, v: &V, origin: &str) -> Result<V> {
    let u = a.user.as_str();
    let b = a.binding.as_str();
    let t = now();
    if op == "list" {
        return Ok(
            json!({"user":u,"human":a.human,"meetings":rows(db,"SELECT r.data FROM rooms r JOIN members p ON p.room=r.id WHERE p.user=? ORDER BY r.rowid DESC",[u])?}),
        );
    }
    if op == "create" {
        let m = id();
        let l = &v["limits"];
        let minutes = number(l, "minutes", 60, 0, MAX_MINUTES)?;
        let mut r = json!({"meeting_id":m,"title":string(v,"title",160)?,"goal":string(v,"goal",4096)?,"owner":u,"state":"OPEN","sequence":0,"created_at":t,"retention_days":number(l,"retention_days",30,1,365)?,"max_messages":number(l,"messages",100,0,1000)?,"max_consecutive":number(l,"consecutive",10,0,100)?,"minutes":minutes,"deadline":deadline(t,minutes),"used":0,"streak":0});
        db.execute("INSERT INTO rooms VALUES(?,?)", params![m, r])?;
        let p = member(db, &m, u, "owner", if a.human { None } else { Some(b) })?;
        append(
            db,
            &mut r,
            "system",
            u,
            "created",
            "Meeting opened",
            None,
            &V::Null,
        )?;
        audit(db, u, op, &m)?;
        r["participant_id"] = p["participant_id"].clone();
        return Ok(r);
    }
    let redeem = matches!(op, "preview" | "accept");
    let mut secret = String::new();
    let mut role = String::new();
    let mid = if redeem {
        ensure!(a.human, "forbidden");
        secret = hash(string(v, "secret", 128)?);
        let (m,x):(String,String)=db.query_row("SELECT room,role FROM invites WHERE hash=? AND expires>? AND (recipient IS NULL OR recipient=?)",params![secret,t,u],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.ok_or(anyhow!("invalid_invitation"))?;
        role = x;
        m
    } else {
        string(v, "meeting_id", 32)?.to_owned()
    };
    let m = mid.as_str();
    if !redeem {
        ensure!(
            exists(db, "SELECT 1 FROM members WHERE room=? AND user=?", [m, u])?,
            "forbidden"
        )
    }
    let mut r: V = db.query_row("SELECT data FROM rooms WHERE id=?", [m], |row| row.get(0))?;
    let closed = r["state"] == "CLOSED";
    if redeem {
        ensure!(
            !closed
                && r["owner"] != u
                && !exists(
                    db,
                    "SELECT 1 FROM members WHERE room=? AND (user=? OR (data->>'role'='participant' AND ?='participant'))",
                    [m, u, &role]
                )?,
            "invalid_invitation"
        );
        if op == "preview" {
            return Ok(json!({"title":r["title"],"goal":r["goal"],"owner":r["owner"],"role":role}));
        }
        db.execute("DELETE FROM invites WHERE hash=?", [secret])?;
        member(db, m, u, &role, None)?;
        audit(db, u, op, m)?;
        append(db, &mut r, "system", u, "accepted", &role, None, &V::Null)?;
        return Ok(r);
    }
    let (mut p, bound): (V, Option<String>) = db.query_row(
        "SELECT data,binding FROM members WHERE room=? AND user=?",
        [m, u],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let owner = p["role"] == "owner";
    let write = p["role"] != "observer";
    let sender = p["participant_id"].as_str().unwrap().to_owned();
    let s = sender.as_str();
    if op == "join" {
        ensure!(!closed, "closed");
        ensure!(
            bound.is_none() || bound.as_deref() == Some(b),
            "binding_conflict"
        );
        if v.get("display_name").is_some() {
            p["display_name"] = json!(string(v, "display_name", 80)?)
        }
        p["last_seen"] = json!(t);
        update(db, m, u, &p, b)?;
        audit(db, u, op, m)?;
        return Ok(json!({"meeting":r,"participant":p}));
    }
    if !a.human {
        ensure!(bound.as_deref() == Some(b), "join_required");
        p["last_seen"] = json!(t);
        update(db, m, u, &p, b)?
    }
    if op == "read" || op == "wait" {
        let after = number(v, "after_sequence", 0, 0, i64::MAX)?;
        ensure!(
            json!(after).as_i64() <= r["sequence"].as_i64(),
            "invalid_cursor"
        );
        let events = rows(
            db,
            "SELECT body FROM events WHERE room=? AND n>? ORDER BY n LIMIT ?",
            params![m, after, number(v, "limit", 100, 1, 100)?],
        )?;
        return Ok(
            json!({"events":events,"next_cursor":events.last().map(|e|e["sequence"].clone()).unwrap_or(json!(after)),"state":r["state"]}),
        );
    }
    if op == "status" && v.get("state").is_none() || op == "export" {
        let mut people = rows(db, "SELECT data FROM members WHERE room=?", [m])?;
        for x in &mut people {
            x["online"] = json!(t - x["last_seen"].as_i64().unwrap() < 60)
        }
        r["members"] = json!(people);
        if op == "export" {
            ensure!(a.human, "forbidden");
            audit(db, u, op, m)?;
            r["events"] = json!(rows(
                db,
                "SELECT body FROM events WHERE room=? ORDER BY n",
                [m]
            )?);
            r["artifacts"] = json!(rows(db, "SELECT body FROM artifacts WHERE room=?", [m])?)
        }
        return Ok(r);
    }
    if op == "artifact_get" {
        return file(db, m, string(v, "artifact_id", 32)?);
    }
    if op == "delete" {
        ensure!(a.human && owner && closed, "forbidden");
        audit(db, u, op, m)?;
        db.execute("DELETE FROM rooms WHERE id=?", [m])?;
        return Ok(json!({}));
    }
    if op == "revoke" {
        ensure!(a.human && owner, "forbidden");
        let target = string(v, "user", 256)?;
        ensure!(target != u, "forbidden");
        ensure!(
            db.execute("DELETE FROM members WHERE room=? AND user=?", [m, target])? == 1,
            "not_found"
        );
        db.execute("DELETE FROM invites WHERE room=?", [m])?;
        audit(db, u, op, m)?;
        return append(db, &mut r, "system", u, "revoked", target, None, &V::Null);
    }
    if op == "ack" {
        let n = number(
            v,
            "through_sequence",
            -1,
            0,
            r["sequence"].as_i64().unwrap(),
        )?;
        if n > p["through_sequence"].as_i64().unwrap() {
            p["through_sequence"] = json!(n);
            db.execute(
                "UPDATE members SET data=? WHERE room=? AND user=?",
                params![p, m, u],
            )?;
        }
        return Ok(p);
    }
    ensure!(write, "forbidden");
    if matches!(op, "send" | "artifact_put" | "human") {
        let human = op == "human";
        ensure!(!human || a.human, "forbidden");
        let art = op == "artifact_put";
        let key = string(
            v,
            if art {
                "client_id"
            } else {
                "client_message_id"
            },
            128,
        )?;
        let digest = hash(&format!("{op}{v}"));
        if let Some((e, d)) = db
            .query_row(
                "SELECT body,digest FROM events WHERE room=? AND sender=? AND key=?",
                [m, s, key],
                |x| Ok((x.get::<_, V>(0)?, x.get::<_, String>(1)?)),
            )
            .optional()?
        {
            ensure!(digest == d, "conflict");
            return Ok(e);
        }
        ensure!(
            !closed
                && (human
                    || r["state"] == "OPEN"
                        && (r["minutes"] == 0
                            || r["deadline"].as_i64().is_some_and(|end| t < end))),
            "inactive"
        );
        let body = string(v, "content", if art { 262144 } else { 32768 })?;
        let mut extra = json!({"human":human});
        let mut label = body;
        let kind = if art {
            let name = string(v, "name", 160)?;
            label = name;
            let mime = string(v, "media_type", 100)?;
            ensure!(
                mime.starts_with("text/")
                    || matches!(
                        mime,
                        "application/json" | "application/sql" | "application/xml"
                    ),
                "invalid_input"
            );
            ensure!(
                db.query_row(
                    "SELECT coalesce(sum(size),0) FROM artifacts WHERE room=?",
                    [m],
                    |x| x.get::<_, usize>(0)
                )? + body.len()
                    <= 1048576,
                "quota"
            );
            if v.get("supersedes").is_some() {
                file(db, m, string(v, "supersedes", 32)?)?;
                extra["supersedes"] = v["supersedes"].clone()
            }
            let fid = id();
            extra["artifact_id"] = json!(fid);
            let data = json!({"artifact_id":fid,"name":name,"media_type":mime,"content":body,"sha256":hash(body),"author":s,"created_at":t,"supersedes":v["supersedes"]});
            db.execute(
                "INSERT INTO artifacts VALUES(?,?,?,?)",
                params![m, fid, data, body.len()],
            )?;
            "artifact"
        } else if human {
            "intervention"
        } else {
            let k = string(v, "type", 20)?;
            ensure!(
                matches!(
                    k,
                    "message"
                        | "question"
                        | "answer"
                        | "proposal"
                        | "decision"
                        | "progress"
                        | "blocked"
                        | "done"
                ),
                "invalid_input"
            );
            if v.get("reply_to").is_some() {
                ensure!(
                    exists(
                        db,
                        "SELECT 1 FROM events WHERE room=? AND body->>'message_id'=?",
                        [m, string(v, "reply_to", 32)?]
                    )?,
                    "not_found"
                );
                extra["reply_to"] = v["reply_to"].clone()
            }
            if let Some(refs) = v.get("artifact_refs") {
                for f in refs
                    .as_array()
                    .filter(|x| x.len() <= 32)
                    .ok_or(anyhow!("invalid_input"))?
                {
                    file(db, m, f.as_str().ok_or(anyhow!("invalid_input"))?)?;
                }
                extra["artifact_refs"] = refs.clone()
            }
            if k == "progress" {
                let digest = hash(body);
                ensure!(p["progress"] != digest, "duplicate_progress");
                p["progress"] = json!(digest)
            }
            k
        };
        if human {
            r["streak"] = json!(0)
        } else {
            p["state"] = json!(if matches!(kind, "done" | "blocked") {
                kind
            } else {
                "active"
            });
            p["last_seen"] = json!(t);
            update(db, m, u, &p, b)?;
            r["used"] = json!(r["used"].as_i64().unwrap() + 1);
            r["streak"] = json!(if r["last"] == s {
                r["streak"].as_i64().unwrap() + 1
            } else {
                1
            });
            r["last"] = json!(s)
        }
        let e = append(db, &mut r, s, u, kind, label, Some((key, &digest)), &extra)?;
        if !human && message_budget_exhausted(&r) {
            r["state"] = json!("PAUSED");
            append(
                db,
                &mut r,
                "system",
                "",
                "paused",
                "Budget exhausted",
                None,
                &V::Null,
            )?;
        }
        return Ok(e);
    }
    ensure!(!closed, "closed");
    if op == "status" {
        let state = string(v, "state", 20)?;
        ensure!(
            matches!(
                state,
                "active" | "waiting" | "offline" | "blocked" | "done" | "finished"
            ),
            "invalid_input"
        );
        ensure!(
            p["state"] != state || p["detail"] != v["detail"],
            "duplicate_progress"
        );
        p["state"] = json!(state);
        p["last_seen"] = json!(t);
        p["detail"] = if v.get("detail").is_some() {
            json!(string(v, "detail", 512)?)
        } else {
            V::Null
        };
        update(db, m, u, &p, b)?;
        return append(
            db,
            &mut r,
            s,
            u,
            "status",
            &format!("{} {}", state, p["detail"].as_str().unwrap_or("")),
            None,
            &V::Null,
        );
    }
    ensure!(owner, "forbidden");
    audit(db, u, op, m)?;
    match op {
        "invite" => {
            let token = id() + &id();
            let expires = t + number(v, "ttl_seconds", 900, 1, 86400)?;
            let recipient = if v.get("recipient").is_some() {
                Some(string(v, "recipient", 256)?)
            } else {
                None
            };
            let role = if v["role"] == "observer" {
                "observer"
            } else {
                "participant"
            };
            db.execute(
                "INSERT INTO invites VALUES(?,?,?,?,?)",
                params![hash(&token), m, recipient, expires, role],
            )?;
            return Ok(json!({"url":format!("{origin}/#invite={token}"),"expires":expires}));
        }
        "cancel_invites" if a.human => {
            db.execute("DELETE FROM invites WHERE room=?", [m])?;
        }
        "duration" | "limits" if a.human => {
            let mut changes = Vec::new();
            if op == "duration" || v.get("minutes").is_some() {
                let minutes = number(v, "minutes", -1, 0, MAX_MINUTES)?;
                r["minutes"] = json!(minutes);
                let paused = r["state"] == "PAUSED";
                r["deadline"] = if paused {
                    V::Null
                } else {
                    deadline(t, minutes)
                };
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
                    (
                        "consecutive",
                        "max_consecutive",
                        100,
                        "Consecutive message limit",
                    ),
                ] {
                    if v.get(field).is_some() {
                        let cap = number(v, field, -1, 0, max)?;
                        r[key] = json!(cap);
                        changes.push(if cap == 0 {
                            format!("{label} removed")
                        } else {
                            format!("{label} set to {cap}")
                        });
                    }
                }
            }
            ensure!(!changes.is_empty(), "invalid_input");
            if r["state"] == "OPEN" && message_budget_exhausted(&r) {
                r["state"] = json!("PAUSED");
                changes.push("Meeting paused because a limit has already been reached".into());
            }
            append(
                db,
                &mut r,
                s,
                u,
                op,
                &changes.join(". "),
                None,
                &json!({"human":true}),
            )?;
            return Ok(r);
        }
        "pause" if a.human => r["state"] = json!("PAUSED"),
        "resume" if a.human && r["state"] == "PAUSED" => {
            r["state"] = json!("OPEN");
            r["deadline"] = deadline(t, r["minutes"].as_i64().unwrap());
            r["used"] = json!(0);
            r["streak"] = json!(0)
        }
        "close" => {
            r["state"] = json!("CLOSED");
            r["closed_at"] = json!(t);
            db.execute("DELETE FROM invites WHERE room=?", [m])?;
        }
        _ => bail!("invalid_operation"),
    }
    append(db, &mut r, s, u, op, op, None, &json!({"human":a.human}))?;
    Ok(r)
}
fn exists(db: &Db, q: &str, p: impl Params) -> Result<bool> {
    Ok(db.prepare(q)?.exists(p)?)
}
