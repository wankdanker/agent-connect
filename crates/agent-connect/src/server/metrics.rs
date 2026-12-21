//! `GET /metrics`, Prometheus text format. It answers this machine (a loopback connection
//! that no proxy forwarded) or a request with `Authorization: Bearer <METRICS_TOKEN>`;
//! anything else gets 404, so a deployment behind a proxy does not publish it by accident.

use super::Shared;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use std::fmt::Write;
use std::net::SocketAddr;

fn allowed(app: &super::App, h: &HeaderMap, peer: SocketAddr) -> bool {
    let bearer = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    if let (Some(want), Some(given)) = (&app.metrics_token, bearer) {
        return agent_connect_core::hash(given) == *want;
    }
    let forwarded = ["x-forwarded-for", "forwarded", "x-real-ip"].iter().any(|k| h.contains_key(*k));
    peer.ip().is_loopback() && !forwarded
}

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

pub async fn metrics(State(app): State<Shared>, h: HeaderMap, ConnectInfo(peer): ConnectInfo<SocketAddr>) -> Response {
    if !allowed(&app, &h, peer) {
        return StatusCode::NOT_FOUND.into_response();
    }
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
    out.into_response()
}
