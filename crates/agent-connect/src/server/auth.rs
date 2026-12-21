//! Bearer authentication.
//!
//! In local mode a bearer is, in order: a static token from the accounts file or the database,
//! a console session (`acs_`), or an access token from the local OAuth server (`aca_`). With
//! `ISSUER` set it must instead be an RS256 JWT from that issuer.

use super::{App, oauth};
use agent_connect_core::{Actor, accounts, hash};
use axum::http::HeaderMap;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde_json::Value as V;

pub fn bearer(h: &HeaderMap) -> Option<&str> {
    h.get("authorization")?.to_str().ok()?.strip_prefix("Bearer ")
}

impl App {
    pub fn auth(&self, h: &HeaderMap) -> Option<Actor> {
        let token = bearer(h)?;
        let digest = hash(token);
        if self.local() {
            let db = self.db.lock().ok()?;
            if let Some(a) = accounts::token_actor(&db, &self.file, &digest).ok()? {
                return Some(a);
            }
            if token.starts_with("acs_") {
                return accounts::session_actor(&db, &self.file, &digest).ok()?;
            }
            if token.starts_with("aca_") {
                return oauth::local_actor(self, &db, &digest);
            }
            return None;
        }
        self.jwt_actor(token)
    }

    fn jwt_actor(&self, token: &str) -> Option<Actor> {
        let header = jsonwebtoken::decode_header(token).ok()?;
        let keys = self.keys.read().ok()?;
        let key = DecodingKey::from_jwk(keys.as_ref()?.find(header.kid.as_ref()?)?).ok()?;
        let mut validation = Validation::new(Algorithm::RS256);
        validation.leeway = 0;
        validation.validate_nbf = true;
        // Without this, a token that leaves out iss or aud would pass: one the provider issued
        // for another application must not be accepted here.
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[format!("{}/mcp", self.origin)]);
        let c = jsonwebtoken::decode::<V>(token, &key, &validation).ok()?.claims;
        let has = |s: &str| c["scope"].as_str().is_some_and(|x| x.split_whitespace().any(|k| k == s));
        let human = has("connect:human");
        if human == has("connect:agent") {
            return None;
        }
        let binding = hash(c["sid"].as_str().unwrap_or(token));
        Some(Actor { user: c["sub"].as_str()?.into(), identity: binding.clone(), binding, human })
    }
}
