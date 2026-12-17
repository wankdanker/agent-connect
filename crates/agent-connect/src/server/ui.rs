//! The console: the SvelteKit build embedded at compile time (see `build.rs`).
//!
//! Files are served from memory; any other path that is not under `_app/` and has no extension
//! is a console page and gets the SPA fallback `200.html`.

use axum::extract::OriginalUri;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

mod assets {
    include!(concat!(env!("OUT_DIR"), "/ui_assets.rs"));
}

const FALLBACK: &str = "200.html";

const MISSING: &str = "<!doctype html><title>Agent Connect</title><h1>Agent Connect</h1>\
<p>This binary was built without the console. Build it with <code>npm --prefix ui ci &amp;&amp; npm --prefix ui run build</code>, \
then rebuild the binary. The REST API and MCP endpoint work without it.</p>";

fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript",
        "css" => "text/css",
        "json" | "webmanifest" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "txt" => "text/plain; charset=utf-8",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn file(name: &str, body: &'static [u8]) -> Response {
    let cache = if name.starts_with("_app/immutable/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    let mut r = body.into_response();
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type(name)));
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    r
}

pub async fn serve(OriginalUri(uri): OriginalUri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let find = |name: &str| assets::ASSETS.iter().find(|(n, _)| *n == name).map(|(_, b)| *b);
    if !path.is_empty()
        && let Some(body) = find(path)
    {
        return file(path, body);
    }
    let last = path.rsplit('/').next().unwrap_or("");
    if path.starts_with("_app/") || last.contains('.') {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    match find(FALLBACK) {
        Some(body) => file(FALLBACK, body),
        None => file("index.html", MISSING.as_bytes()),
    }
}
