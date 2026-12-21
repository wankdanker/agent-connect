//! Local authorization server for public MCP clients (OAuth 2.1, PKCE, dynamic registration).
//! With `ISSUER` set, discovery points at the external provider and only the console routes
//! (`/oauth/session`, `/oauth/logout`, `/oauth/disconnect`) remain.

use super::{App, Shared, err};
use agent_connect_core::store::audit;
use agent_connect_core::{Actor, accounts, hash, now};
use axum::extract::{ConnectInfo, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value as V, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::SocketAddr;

const SCOPE: &str = "connect:agent";
const ACCESS_TTL: i64 = 3600;
const GRANT_TTL: i64 = 30 * 86400;
type Fields = HashMap<String, String>;

use agent_connect_core::nonce;
fn bad(code: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({"error":code}))).into_response()
}
fn invalid() -> Response {
    bad("invalid_request")
}
fn internal(_: rusqlite::Error) -> Response {
    err(500, "internal")
}
fn field<'a>(p: &'a Fields, k: &str) -> &'a str {
    p.get(k).map_or("", String::as_str)
}
fn resource(app: &App) -> String {
    format!("{}/mcp", app.origin)
}
/// Whether the human who approved a grant or opened a session still vouches for it.
fn active(app: &App, db: &Connection, user: &str, identity: &str) -> bool {
    app.local() && accounts::active(db, &app.file, user, identity).unwrap_or(false)
}

/// Authenticate an `aca_` access token issued by this server.
pub fn local_actor(app: &App, db: &Connection, digest: &str) -> Option<Actor> {
    let (user, identity, binding): (String, String, String) = db
        .query_row(
            "SELECT user,identity_hash,id FROM oauth_grants WHERE access_hash=? AND access_exp>unixepoch() AND expires>unixepoch() AND resource=?",
            params![digest, resource(app)],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok()?;
    active(app, db, &user, &identity).then_some(Actor { user, identity, binding, human: false })
}

fn release(db: &Connection, id: &str) -> rusqlite::Result<()> {
    db.execute("UPDATE members SET binding=NULL,data=json_set(data,'$.last_seen',0) WHERE binding=?", [id])?;
    db.execute("DELETE FROM oauth_grants WHERE id=?", [id])?;
    Ok(())
}
pub fn clean(db: &Connection) -> agent_connect_core::Result<()> {
    db.execute_batch(
        "DELETE FROM oauth_requests WHERE expires<=unixepoch();
        DELETE FROM oauth_codes WHERE expires<=unixepoch();
        DELETE FROM console_sessions WHERE expires<=unixepoch();
        UPDATE members SET binding=NULL,data=json_set(data,'$.last_seen',0)
            WHERE binding IN (SELECT id FROM oauth_grants WHERE expires<=unixepoch());
        DELETE FROM oauth_grants WHERE expires<=unixepoch();",
    )?;
    Ok(())
}
pub fn routes(local: bool) -> Router<Shared> {
    let common = Router::new()
        .route("/.well-known/oauth-protected-resource/mcp", get(protected))
        .route("/.well-known/oauth-protected-resource", get(protected))
        .route("/oauth/session", post(session))
        .route("/oauth/logout", post(logout))
        .route("/oauth/disconnect", post(disconnect));
    if !local {
        return common;
    }
    common
        .route("/.well-known/oauth-authorization-server", get(metadata))
        .route("/oauth/register", post(register))
        .route("/oauth/authorize", get(authorize))
        .route("/oauth/consent", post(consent))
        .route("/oauth/token", post(exchange))
        .route("/oauth/revoke", post(revoke))
        .route("/oauth/grants", post(grants))
}
async fn protected(State(app): State<Shared>) -> Json<V> {
    let issuer = if app.local() { &app.origin } else { &app.issuer };
    Json(
        json!({"resource":resource(&app),"authorization_servers":[issuer],"scopes_supported":[SCOPE],"bearer_methods_supported":["header"]}),
    )
}
async fn metadata(State(app): State<Shared>) -> Json<V> {
    let base = &app.origin;
    Json(json!({"issuer":base,"authorization_endpoint":format!("{base}/oauth/authorize"),
        "registration_endpoint":format!("{base}/oauth/register"),"token_endpoint":format!("{base}/oauth/token"),
        "revocation_endpoint":format!("{base}/oauth/revoke"),"revocation_endpoint_auth_methods_supported":["none"],
        "response_types_supported":["code"],"grant_types_supported":["authorization_code","refresh_token"],
        "token_endpoint_auth_methods_supported":["none"],"code_challenge_methods_supported":["S256"],"scopes_supported":[SCOPE]}))
}
fn human(app: &App, h: &HeaderMap) -> std::result::Result<Actor, Response> {
    super::same_origin(app, h)?;
    let a = app.auth(h).ok_or_else(|| err(401, "unauthorized"))?;
    if !a.human {
        return Err(err(403, "human_token_required"));
    }
    Ok(a)
}
type Reply = std::result::Result<Response, Response>;
async fn session(State(app): State<Shared>, h: HeaderMap) -> Reply {
    let a = human(&app, &h)?;
    if !app.local() {
        return Ok(Json(json!({"local":false})).into_response());
    }
    if h["authorization"].as_bytes().starts_with(b"Bearer acs_") {
        return Err(invalid());
    }
    let key =
        accounts::create_session(&app.db.lock().unwrap(), &a.user, &a.identity).map_err(|_| err(500, "internal"))?;
    Ok(Json(json!({"local":true,"session":key})).into_response())
}
async fn logout(State(app): State<Shared>, h: HeaderMap) -> Reply {
    human(&app, &h)?;
    let token = h["authorization"].to_str().unwrap().trim_start_matches("Bearer ");
    app.db.lock().unwrap().execute("DELETE FROM console_sessions WHERE hash=?", [hash(token)]).map_err(internal)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
async fn disconnect(State(app): State<Shared>, h: HeaderMap, Json(v): Json<V>) -> Reply {
    let a = human(&app, &h)?;
    let room = v["meeting_id"].as_str().ok_or_else(invalid)?;
    let mut db = app.db.lock().unwrap();
    let tx = db.transaction().map_err(internal)?;
    if tx.execute("UPDATE members SET binding=NULL,data=json_set(data,'$.last_seen',0) WHERE room=? AND user=? AND binding IS NOT NULL",[room,&a.user]).map_err(internal)?==0{return Err(err(404,"no_bound_agent"))}
    audit(&tx, &a.user, "release_binding", room).map_err(|_| err(500, "internal"))?;
    tx.commit().map_err(internal)?;
    app.notify(room);
    Ok(Json(json!({})).into_response())
}
fn allowed_redirect(raw: &str) -> bool {
    if raw.len() > 2048 || raw.contains(['#', '?', '\\']) || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let Ok(url) = reqwest::Url::parse(raw) else {
        return false;
    };
    if !url.username().is_empty() || url.password().is_some() || url.as_str() != raw {
        return false;
    }
    if matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")) {
        return matches!(url.scheme(), "http" | "https");
    }
    url.scheme() == "https"
        && (matches!(
            raw,
            "https://claude.ai/api/mcp/auth_callback"
                | "https://claude.com/api/mcp/auth_callback"
                | "https://chatgpt.com/connector_platform_oauth_redirect"
        ) || redirect_uris().iter().any(|s| s == raw))
}
// Native clients may pick a fresh loopback listener port on every login.
// The token exchange still requires the exact URI used for this authorization.
fn matches_redirect(registered: &str, requested: &str) -> bool {
    if registered == requested {
        return true;
    }
    let (Ok(mut a), Ok(mut b)) = (reqwest::Url::parse(registered), reqwest::Url::parse(requested)) else {
        return false;
    };
    if a.scheme() != "http" || !matches!(a.host_str(), Some("127.0.0.1" | "[::1]" | "localhost")) {
        return false;
    }
    a.set_port(None).is_ok() && b.set_port(None).is_ok() && a == b
}

fn throttle(app: &App, bucket: &str, max: u64) -> bool {
    app.throttle(format!("oauth/{bucket}"), max)
}

/// Extra exact callback URLs allowed for registration (`OAUTH_REDIRECT_URIS`), set at startup.
static REDIRECT_URIS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

pub fn set_redirect_uris(list: Vec<String>) {
    let _ = REDIRECT_URIS.set(list);
}

fn redirect_uris() -> &'static [String] {
    REDIRECT_URIS.get().map_or(&[], Vec::as_slice)
}
async fn register(
    State(app): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(v): Json<V>,
) -> Reply {
    if throttle(&app, &format!("register@{}", super::client(&h, peer)), 20) || throttle(&app, "register", 60) {
        return Err(err(429, "rate_limit"));
    }
    let uris = v["redirect_uris"].as_array().filter(|x| !x.is_empty() && x.len() <= 8).ok_or_else(invalid)?;
    if !uris.iter().all(|x| x.as_str().is_some_and(allowed_redirect)) {
        return Err(bad("invalid_redirect_uri"));
    }
    if v.get("token_endpoint_auth_method").is_some_and(|x| x != "none") {
        return Err(bad("invalid_client_metadata"));
    }
    let name = v["client_name"].as_str().unwrap_or("MCP client");
    if name.trim().is_empty() || name.len() > 100 || name.chars().any(char::is_control) {
        return Err(bad("invalid_client_metadata"));
    }
    let id = nonce("client_");
    let db = app.db.lock().unwrap();
    // Reclaim abandoned registrations before enforcing the global cap. At the cap, also
    // reclaim those over an hour old with no sign-in under way or granted, so a flood of
    // registrations cannot shut out new clients for months.
    let unused = "id NOT IN (SELECT client FROM oauth_grants UNION SELECT client FROM oauth_codes UNION SELECT client FROM oauth_requests)";
    db.execute(&format!("DELETE FROM oauth_clients WHERE created < unixepoch()-7776000 AND {unused}"), [])
        .map_err(internal)?;
    let count = |db: &Connection| db.query_row("SELECT count(*) FROM oauth_clients", [], |r| r.get::<_, i64>(0));
    if count(&db).map_err(internal)? >= 10000 {
        db.execute(&format!("DELETE FROM oauth_clients WHERE created < unixepoch()-3600 AND {unused}"), [])
            .map_err(internal)?;
    }
    if count(&db).map_err(internal)? >= 10000 {
        return Err(err(429, "registration_limit"));
    }
    db.execute("INSERT INTO oauth_clients VALUES(?,?,?,unixepoch())", params![id, name, v["redirect_uris"]])
        .map_err(internal)?;
    Ok((StatusCode::CREATED,Json(json!({"client_id":id,"client_name":name,"redirect_uris":uris,"token_endpoint_auth_method":"none","grant_types":["authorization_code","refresh_token"],"response_types":["code"],"scope":SCOPE}))).into_response())
}
fn validate_target(app: &App, p: &Fields) -> std::result::Result<(), Response> {
    if p.get("resource").is_some_and(|s| s != &resource(app)) {
        return Err(bad("invalid_target"));
    }
    if field(p, "scope").split_whitespace().any(|s| s != SCOPE) {
        return Err(bad("invalid_scope"));
    }
    Ok(())
}
async fn authorize(
    State(app): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Query(p): Query<Fields>,
) -> Reply {
    if throttle(&app, &format!("authorize@{}", super::client(&h, peer)), 60) || throttle(&app, "authorize", 1800) {
        return Err(err(429, "rate_limit"));
    }
    validate_target(&app, &p)?;
    let redirect = field(&p, "redirect_uri");
    let client = field(&p, "client_id");
    let challenge = field(&p, "code_challenge");
    if field(&p, "response_type") != "code"
        || field(&p, "code_challenge_method") != "S256"
        || challenge.len() != 43
        || URL_SAFE_NO_PAD.decode(challenge).is_err()
        || field(&p, "state").len() > 2048
        || !allowed_redirect(redirect)
    {
        return Err(invalid());
    }
    let db = app.db.lock().unwrap();
    let registered: Option<V> = db
        .query_row("SELECT redirects FROM oauth_clients WHERE id=?", [client], |r| r.get(0))
        .optional()
        .map_err(internal)?;
    if !registered
        .as_ref()
        .and_then(V::as_array)
        .is_some_and(|list| list.iter().filter_map(V::as_str).any(|u| matches_redirect(u, redirect)))
    {
        return Err(bad("invalid_redirect_uri"));
    }
    let request = nonce("req_");
    db.execute(
        "INSERT INTO oauth_requests VALUES(?,?,?,?,?,?,unixepoch()+600)",
        params![hash(&request), client, redirect, challenge, p.get("state"), resource(&app)],
    )
    .map_err(internal)?;
    Ok(Redirect::to(&format!("{}/?authorize={request}", app.origin)).into_response())
}
async fn consent(State(app): State<Shared>, h: HeaderMap, Json(v): Json<V>) -> Reply {
    let a = human(&app, &h)?;
    let key = hash(v["request"].as_str().ok_or_else(invalid)?);
    let mut db = app.db.lock().unwrap();
    let tx = db.transaction().map_err(internal)?;
    let (client,name,redirect,challenge,state):(String,String,String,String,Option<String>)=tx.query_row(
        "SELECT c.id,c.name,r.redirect,r.challenge,r.state FROM oauth_requests r JOIN oauth_clients c ON r.client=c.id WHERE r.id=? AND r.resource=? AND r.expires>unixepoch()",
        params![key,resource(&app)],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional().map_err(internal)?.ok_or_else(||err(400,"expired_request"))?;
    if !allowed_redirect(&redirect) {
        return Err(invalid());
    }
    if v.get("approve").is_none() {
        return Ok(Json(json!({"client":name,"redirect":redirect,"user":a.user})).into_response());
    }
    let approve = v["approve"].as_bool().ok_or_else(invalid)?;
    tx.execute("DELETE FROM oauth_requests WHERE id=?", [key]).map_err(internal)?;
    let mut url = reqwest::Url::parse(&redirect).map_err(|_| invalid())?;
    if approve {
        let code = nonce("code_");
        tx.execute(
            "INSERT INTO oauth_codes VALUES(?,?,?,?,?,?,?,unixepoch()+90)",
            params![hash(&code), client, redirect, challenge, resource(&app), a.user, a.identity],
        )
        .map_err(internal)?;
        url.query_pairs_mut().append_pair("code", &code);
    } else {
        url.query_pairs_mut().append_pair("error", "access_denied");
    }
    if let Some(state) = state {
        url.query_pairs_mut().append_pair("state", &state);
    }
    audit(&tx, &a.user, if approve { "oauth_approved" } else { "oauth_denied" }, "")
        .map_err(|_| err(500, "internal"))?;
    tx.commit().map_err(internal)?;
    Ok(Json(json!({"location":url.as_str()})).into_response())
}
fn invalid_grant() -> Response {
    bad("invalid_grant")
}
/// The token endpoint. Only failed requests count towards its limit, per caller: codes and
/// refresh tokens cannot be guessed, and someone sending junk must not stop every agent from
/// renewing its access.
async fn exchange(
    State(app): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Form(p): Form<Fields>,
) -> Reply {
    let failed = format!("oauth/token-failed@{}", super::client(&h, peer));
    if app.over(&failed, 60) {
        return Err(err(429, "rate_limit"));
    }
    let r = issue(&app, &p);
    if r.is_err() {
        let _ = app.throttle(failed, 0);
    }
    r
}

fn issue(app: &App, p: &Fields) -> Reply {
    validate_target(app, p)?;
    let client = field(p, "client_id");
    if client.is_empty() {
        return Err(bad("invalid_client"));
    }
    let mut db = app.db.lock().unwrap();
    let tx = db.transaction().map_err(internal)?;
    let access = nonce("aca_");
    let refresh = nonce("acr_");
    let aud = resource(app);
    match field(p, "grant_type") {
        "authorization_code" => {
            let key = hash(field(p, "code"));
            let verifier = field(p, "code_verifier");
            if !(43..=128).contains(&verifier.len())
                || !verifier.bytes().all(|c| c.is_ascii_alphanumeric() || b"-._~".contains(&c))
            {
                return Err(invalid_grant());
            }
            let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
            let redirect = field(p, "redirect_uri");
            let (user,identity):(String,String)=tx.query_row(
                "SELECT user,identity_hash FROM oauth_codes WHERE hash=? AND client=? AND redirect=? AND challenge=? AND resource=? AND expires>unixepoch()",
                params![key,client,redirect,challenge,aud],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(internal)?.ok_or_else(invalid_grant)?;
            if !active(app, &tx, &user, &identity) || !allowed_redirect(redirect) {
                return Err(invalid_grant());
            }
            tx.execute("DELETE FROM oauth_codes WHERE hash=?", [key]).map_err(internal)?;
            tx.execute(
                "INSERT INTO oauth_grants VALUES(?,?,?,?,?,?,?,?,?,?,unixepoch())",
                params![
                    nonce("grant_"),
                    client,
                    user,
                    identity,
                    aud,
                    redirect,
                    hash(&access),
                    now() + ACCESS_TTL,
                    hash(&refresh),
                    now() + GRANT_TTL
                ],
            )
            .map_err(internal)?;
        }
        "refresh_token" => {
            let key = hash(field(p, "refresh_token"));
            let spent:Option<String>=tx.query_row("SELECT g.id FROM oauth_spent s JOIN oauth_grants g ON g.id=s.grant_id WHERE s.hash=? AND g.client=?",[&key,client],|r|r.get(0)).optional().map_err(internal)?;
            if let Some(id) = spent {
                release(&tx, &id).map_err(internal)?;
                tx.commit().map_err(internal)?;
                app.notify("");
                return Err(invalid_grant());
            }
            let (id,user,identity,redirect):(String,String,String,String)=tx.query_row(
                "SELECT id,user,identity_hash,redirect FROM oauth_grants WHERE refresh_hash=? AND client=? AND resource=? AND expires>unixepoch()",
                params![key,client,aud],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional().map_err(internal)?.ok_or_else(invalid_grant)?;
            if !active(app, &tx, &user, &identity) || !allowed_redirect(&redirect) {
                return Err(invalid_grant());
            }
            tx.execute("INSERT INTO oauth_spent VALUES(?,?)", params![key, id]).map_err(internal)?;
            tx.execute(
                "UPDATE oauth_grants SET access_hash=?,access_exp=?,refresh_hash=?,expires=? WHERE id=?",
                params![hash(&access), now() + ACCESS_TTL, hash(&refresh), now() + GRANT_TTL, id],
            )
            .map_err(internal)?;
        }
        _ => return Err(bad("unsupported_grant_type")),
    }
    tx.commit().map_err(internal)?;
    Ok(Json(json!({"access_token":access,"refresh_token":refresh,"expires_in":ACCESS_TTL,"scope":SCOPE,"token_type":"Bearer"})).into_response())
}
async fn revoke(State(app): State<Shared>, Form(p): Form<Fields>) -> Reply {
    let key = hash(field(&p, "token"));
    let mut db = app.db.lock().unwrap();
    let tx = db.transaction().map_err(internal)?;
    let id: Option<String> = tx
        .query_row(
            "SELECT id FROM oauth_grants WHERE (access_hash=? OR refresh_hash=?) AND client=?",
            params![key, key, field(&p, "client_id")],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?;
    if let Some(id) = id {
        release(&tx, &id).map_err(internal)?;
        tx.commit().map_err(internal)?;
        app.notify("");
    }
    Ok(StatusCode::OK.into_response())
}
async fn grants(State(app): State<Shared>, h: HeaderMap, Json(v): Json<V>) -> Reply {
    let a = human(&app, &h)?;
    let mut db = app.db.lock().unwrap();
    let tx = db.transaction().map_err(internal)?;
    if let Some(id) = v.get("revoke").and_then(V::as_str) {
        if !tx
            .query_row("SELECT EXISTS(SELECT 1 FROM oauth_grants WHERE id=? AND user=?)", [id, &a.user], |r| {
                r.get::<_, bool>(0)
            })
            .map_err(internal)?
        {
            return Err(err(404, "not_found"));
        }
        release(&tx, id).map_err(internal)?;
        audit(&tx, &a.user, "oauth_revoked", "").map_err(|_| err(500, "internal"))?;
    }
    let list:Vec<V>=tx.prepare("SELECT g.id,c.name,g.redirect,g.created,g.expires FROM oauth_grants g JOIN oauth_clients c ON g.client=c.id WHERE g.user=? ORDER BY g.created DESC").map_err(internal)?
        .query_map([&a.user],|r|Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"redirect":r.get::<_,String>(2)?,"created":r.get::<_,i64>(3)?,"expires":r.get::<_,i64>(4)?}))).map_err(internal)?.collect::<rusqlite::Result<_>>().map_err(internal)?;
    tx.commit().map_err(internal)?;
    if v.get("revoke").is_some() {
        app.notify("");
    }
    Ok(Json(json!({"grants":list})).into_response())
}
