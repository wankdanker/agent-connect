//! `agent-connect serve`: the HTTP server for REST, remote MCP, OAuth and the console.

mod accounts;
mod api;
mod auth;
mod metrics;
mod oauth;
mod ui;
mod webhooks;

use agent_connect_core::accounts::FileAccounts;
use agent_connect_core::{accounts as acct, meeting, store};
use anyhow::{Context, Result, ensure};
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use jsonwebtoken::jwk::JwkSet;
use rusqlite::Connection;
use serde_json::json;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::sync::broadcast;
use tracing::{error, info, warn};

/// Settings for `serve`, read from options or their environment variables.
pub struct Config {
    pub database: String,
    pub listen: String,
    pub public_url: String,
    /// The static accounts file, and whether it must exist.
    pub token_file: String,
    pub token_file_required: bool,
    pub issuer: String,
    pub jwks_url: String,
    pub audit_days: i64,
    pub redirect_uris: Vec<String>,
    /// Let webhooks reach private, loopback and link-local addresses (and plain http).
    pub webhook_allow_private: bool,
    /// Optional bearer token for `/metrics` from anywhere but this machine.
    pub metrics_token: String,
}

/// Shared server state.
pub struct App {
    pub db: Mutex<Connection>,
    /// Meeting ids that changed ("" for any), to wake `wait` calls.
    pub change: broadcast::Sender<String>,
    pub origin: String,
    pub file: FileAccounts,
    pub issuer: String,
    pub keys: RwLock<Option<JwkSet>>,
    pub audit_days: i64,
    pub webhook_allow_private: bool,
    /// SHA-256 of METRICS_TOKEN, if set.
    pub metrics_token: Option<String>,
    /// Per-minute request counters for rate limits.
    pub counts: Mutex<HashMap<String, (i64, u64)>>,
    pub metrics: Mutex<HashMap<&'static str, u64>>,
    /// SHA-256 of the one-time first-run setup code, while no admin exists.
    pub setup: Mutex<Option<String>>,
}

pub type Shared = Arc<App>;

impl App {
    pub fn count(&self, k: &'static str, n: u64) {
        *self.metrics.lock().unwrap().entry(k).or_default() += n
    }

    /// Local accounts (static, database and the local OAuth server), as opposed to an external issuer.
    pub fn local(&self) -> bool {
        self.issuer.is_empty()
    }

    /// Count a request in `bucket` this minute; true when it exceeds `max`.
    pub fn throttle(&self, bucket: String, max: u64) -> bool {
        let minute = agent_connect_core::now() / 60;
        let mut map = self.counts.lock().unwrap();
        map.retain(|_, x| x.0 == minute);
        let slot = map.entry(bucket).or_insert((minute, 0));
        slot.1 += 1;
        slot.1 > max
    }

    /// Whether `bucket` already holds `max` or more this minute, without counting. With
    /// `throttle` on failures only, this limits guessing without blocking a correct request
    /// because someone else is failing.
    pub fn over(&self, bucket: &str, max: u64) -> bool {
        let minute = agent_connect_core::now() / 60;
        self.counts.lock().unwrap().get(bucket).is_some_and(|x| x.0 == minute && x.1 >= max)
    }

    pub fn notify(&self, meeting: &str) {
        let _ = self.change.send(meeting.to_owned());
    }
}

/// A JSON error with `error.code`.
pub fn err(status: u16, code: &str) -> Response {
    (StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), Json(json!({"error":{"code":code}})))
        .into_response()
}

/// Reject cross-origin browser requests to credentialed endpoints.
pub fn same_origin(app: &App, h: &HeaderMap) -> Result<(), Response> {
    if h.get("origin").is_some_and(|o| o != app.origin.as_str()) {
        return Err(err(403, "origin"));
    }
    Ok(())
}

fn check_origin(origin: &str) -> Result<()> {
    let url = reqwest::Url::parse(origin).context("PUBLIC_URL is not a URL")?;
    ensure!(
        url.origin().ascii_serialization() == origin
            && (url.scheme() == "https" || matches!(url.host_str(), Some("localhost" | "127.0.0.1"))),
        "PUBLIC_URL must be an origin without a trailing slash, and https unless it is localhost"
    );
    Ok(())
}

fn load_accounts(cfg: &Config) -> Result<FileAccounts> {
    if !cfg.issuer.is_empty() {
        return Ok(FileAccounts::default());
    }
    match std::fs::read_to_string(&cfg.token_file) {
        Ok(text) => Ok(FileAccounts::parse(&text)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !cfg.token_file_required => Ok(FileAccounts::default()),
        Err(e) => Err(e).with_context(|| format!("cannot read TOKEN_FILE {}", cfg.token_file)),
    }
}

async fn fetch_keys(url: &str) -> Result<JwkSet> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .json::<JwkSet>()
        .await?)
}

/// Offer first-run setup while there is no enabled admin: log a one-time link.
fn offer_setup(app: &App) -> Result<()> {
    if !app.local() || acct::has_admin(&app.db.lock().unwrap())? {
        return Ok(());
    }
    let code = agent_connect_core::nonce("setup_");
    *app.setup.lock().unwrap() = Some(agent_connect_core::hash(&code));
    warn!(
        "No administrator account yet. Open {}/setup#code={code} to create one, or claim an existing account name \
         to keep its meetings. The link works until an admin exists and changes on every restart.",
        app.origin
    );
    Ok(())
}

/// Every second: expire invitations, sessions and grants, apply retention and time limits.
fn cleanup(app: &App, tick: u64) -> agent_connect_core::Result<usize> {
    let mut db = app.db.lock().unwrap();
    let tx = db.transaction()?;
    let before = tx.total_changes();
    let n = meeting::cleanup(&tx, app.audit_days)?;
    oauth::clean(&tx)?;
    acct::cleanup(&tx)?;
    // Scans the webhook queue, so once a minute is enough.
    if tick.is_multiple_of(60) {
        agent_connect_core::webhooks::cleanup(&tx)?;
    }
    let changed = tx.total_changes() != before;
    tx.commit()?;
    if changed {
        app.notify("");
    }
    Ok(n)
}

fn security_headers(https: bool, mut response: Response) -> Response {
    let h = response.headers_mut();
    if https {
        h.insert(header::STRICT_TRANSPORT_SECURITY, HeaderValue::from_static("max-age=31536000"));
    }
    h.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-store"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("frame-ancestors 'none'; base-uri 'none'; object-src 'none'; form-action 'self'"),
    );
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

async fn ready(State(a): State<Shared>) -> StatusCode {
    let db_ok = a.db.lock().unwrap().execute_batch("SELECT 1 FROM rooms LIMIT 1").is_ok();
    if db_ok && (a.local() || a.keys.read().unwrap().is_some()) {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

/// The caller's address for rate limits: the last X-Forwarded-For entry, which the nearest
/// proxy (Caddy, Traefik) appends, else the connecting address. Without a proxy a client can
/// choose the header, so per-client limits are paired with global ceilings.
pub fn client(h: &HeaderMap, peer: SocketAddr) -> String {
    h.get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .rfind(|v| !v.is_empty())
        .map_or_else(|| peer.ip().to_string(), |v| v.chars().take(64).collect())
}

pub fn router(app: Shared) -> Router {
    let https = app.origin.starts_with("https://");
    let routes = Router::new()
        .route("/v1/{op}", post(api::api))
        .route("/mcp", post(api::api))
        .route("/openapi.json", get(async || Json(crate::ops::openapi())))
        .route("/metrics", get(metrics::metrics))
        .route("/health", get(async || "ok"))
        .route("/ready", get(ready))
        .merge(oauth::routes(app.local()).merge(accounts::routes()).layer(DefaultBodyLimit::max(16384)))
        .layer(DefaultBodyLimit::max(1600000))
        .fallback(ui::serve)
        .with_state(app);
    routes.layer(axum::middleware::map_response(move |r: Response| async move { security_headers(https, r) }))
}

pub async fn serve(cfg: Config) -> Result<()> {
    check_origin(&cfg.public_url)?;
    if !cfg.issuer.is_empty() {
        ensure!(
            cfg.issuer.starts_with("https://") && cfg.jwks_url.starts_with("https://"),
            "ISSUER and JWKS_URL must both be https URLs"
        );
    }
    let file = load_accounts(&cfg)?;
    oauth::set_redirect_uris(cfg.redirect_uris.clone());
    let db = store::open(&cfg.database).with_context(|| format!("cannot open DATABASE {}", cfg.database))?;
    let app = Arc::new(App {
        db: Mutex::new(db),
        change: broadcast::channel(512).0,
        origin: cfg.public_url.clone(),
        file,
        issuer: cfg.issuer.clone(),
        keys: Default::default(),
        audit_days: cfg.audit_days,
        webhook_allow_private: cfg.webhook_allow_private,
        metrics_token: (!cfg.metrics_token.is_empty()).then(|| agent_connect_core::hash(&cfg.metrics_token)),
        counts: Default::default(),
        metrics: Default::default(),
        setup: Default::default(),
    });
    if app.local() {
        info!(file_accounts = app.file.len(), "local accounts");
    } else {
        *app.keys.write().unwrap() = Some(fetch_keys(&cfg.jwks_url).await?);
        let (a, url) = (app.clone(), cfg.jwks_url.clone());
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(300)).await;
                let keys = fetch_keys(&url).await;
                if let Err(e) = &keys {
                    warn!("JWKS refresh failed: {e:#}");
                }
                *a.keys.write().unwrap() = keys.ok();
            }
        });
    }
    offer_setup(&app)?;
    let a = app.clone();
    tokio::spawn(async move {
        let mut tick = 0u64;
        loop {
            tick = tick.wrapping_add(1);
            match cleanup(&a, tick) {
                Ok(n) => a.count("cleaned_total", n as u64),
                Err(e) => {
                    error!("cleanup failed: {e}");
                    a.count("db_errors_total", 1)
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
    webhooks::spawn(app.clone());
    let listener =
        tokio::net::TcpListener::bind(&cfg.listen).await.with_context(|| format!("cannot listen on {}", cfg.listen))?;
    info!(address = %listener.local_addr()?, origin = %app.origin, "listening");
    axum::serve(listener, router(app).into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async {
            shutdown_signal().await;
            info!("shutting down");
        })
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut term =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signal handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
