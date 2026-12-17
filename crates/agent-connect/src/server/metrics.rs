//! `GET /metrics`, Prometheus text format. Keep it off the public internet.

use super::Shared;
use axum::extract::State;
use std::fmt::Write;

const GAUGES: &[(&str, &str)] = &[
    ("active_meetings", "SELECT count(*) FROM rooms WHERE data->>'state'='OPEN'"),
    ("active_participants", "SELECT count(*) FROM members WHERE data->>'last_seen'>unixepoch()-60"),
    ("events", "SELECT count(*) FROM events"),
    ("database_bytes", "SELECT page_count*page_size FROM pragma_page_count(),pragma_page_size()"),
    (
        "delivery_lag",
        "SELECT coalesce(sum((r.data->>'sequence')-(p.data->>'through_sequence')),0) FROM rooms r JOIN members p ON p.room=r.id",
    ),
    ("users", "SELECT count(*) FROM users"),
    ("tokens", "SELECT count(*) FROM tokens"),
];

pub async fn metrics(State(app): State<Shared>) -> String {
    let mut out = String::new();
    {
        let db = app.db.lock().unwrap();
        for (key, query) in GAUGES {
            if let Ok(n) = db.query_row(query, [], |x| x.get::<_, i64>(0)) {
                let _ = writeln!(out, "agent_connect_{key} {n}");
            }
        }
    }
    for (key, n) in app.metrics.lock().unwrap().iter() {
        let _ = writeln!(out, "agent_connect_{key} {n}");
    }
    out
}
