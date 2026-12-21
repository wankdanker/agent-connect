//! Unauthenticated console routes: server status, password sign-in, first-run setup and
//! activation links. Account management itself is in the operation catalog (`/v1/users` etc.).

use super::{Shared, err, same_origin};
use agent_connect_core::{Error, accounts, hash};
use axum::extract::{ConnectInfo, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value as V, json};
use std::net::SocketAddr;
use tracing::{error, info};

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/auth/status", get(status))
        .route("/auth/login", post(login))
        .route("/auth/setup", post(setup))
        .route("/auth/activate", post(activate))
}

fn reply(app: &super::App, r: agent_connect_core::Result<V>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => {
            if e.is_internal() {
                error!("{e}");
                app.count("db_errors_total", 1);
            }
            err(e.status(), e.code())
        }
    }
}

/// What the sign-in screen needs: which modes are available and whether setup is pending.
async fn status(State(app): State<Shared>) -> Json<V> {
    let setup = app.setup.lock().unwrap().is_some();
    Json(json!({"mode":if app.local(){"local"}else{"external"},"setup":setup,"version":env!("CARGO_PKG_VERSION")}))
}

async fn login(
    State(app): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(v): Json<V>,
) -> Response {
    if let Err(r) = same_origin(&app, &h) {
        return r;
    }
    if !app.local() {
        return err(403, "local_accounts_disabled");
    }
    let name = v["username"].as_str().unwrap_or("").to_owned();
    // Per caller and overall (a ceiling on password-hashing work), plus failed attempts per
    // account, so guessing one account's password is slow without letting others lock it.
    let who = super::client(&h, peer);
    if app.over(&format!("login-failed:{name}"), 10)
        || app.throttle(format!("login@{who}"), 30)
        || app.throttle("login".into(), 3000)
    {
        app.count("rate_limits_total", 1);
        return err(429, "rate_limit");
    }
    let r = {
        let mut db = app.db.lock().unwrap();
        db.transaction().map_err(Error::from).and_then(|tx| {
            let (user, session) = accounts::login(&tx, &v)?;
            tx.commit()?;
            Ok(json!({"user":user,"session":session}))
        })
    };
    if r.is_err() {
        app.count("auth_failures_total", 1);
        let _ = app.throttle(format!("login-failed:{name}"), 0);
    }
    reply(&app, r)
}

async fn setup(
    State(app): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(v): Json<V>,
) -> Response {
    if let Err(r) = same_origin(&app, &h) {
        return r;
    }
    if app.throttle(format!("setup@{}", super::client(&h, peer)), 10) || app.throttle("setup".into(), 100) {
        return err(429, "rate_limit");
    }
    let mut code = app.setup.lock().unwrap();
    let given = v["code"].as_str().map(hash);
    if code.is_none() || given != *code {
        app.count("auth_failures_total", 1);
        return err(403, "invalid_setup_code");
    }
    let r = {
        let mut db = app.db.lock().unwrap();
        db.transaction().map_err(Error::from).and_then(|tx| {
            let (user, session) = accounts::setup(&tx, &v)?;
            tx.commit()?;
            Ok(json!({"user":user,"session":session}))
        })
    };
    if let Ok(x) = &r {
        info!(user = x["user"].as_str(), "first administrator created");
        *code = None;
    }
    reply(&app, r)
}

/// Without `password`, report whose link it is; with it, set the password and sign in.
async fn activate(
    State(app): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(v): Json<V>,
) -> Response {
    if let Err(r) = same_origin(&app, &h) {
        return r;
    }
    if app.throttle(format!("activate@{}", super::client(&h, peer)), 60) || app.throttle("activate".into(), 600) {
        return err(429, "rate_limit");
    }
    let r = {
        let mut db = app.db.lock().unwrap();
        db.transaction().map_err(Error::from).and_then(|tx| {
            let out = if v.get("password").is_none() {
                let code = v["code"].as_str().ok_or(Error::Invalid("invalid_input"))?;
                json!({"user":accounts::preview_activation(&tx, code)?})
            } else {
                let (user, session) = accounts::activate(&tx, &v)?;
                json!({"user":user,"session":session})
            };
            tx.commit()?;
            Ok(out)
        })
    };
    reply(&app, r)
}
