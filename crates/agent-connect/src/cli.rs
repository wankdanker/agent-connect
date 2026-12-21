//! Command-line interface (clyops). Every operation in [`crate::ops`] is also a command that
//! calls a broker over REST with `CONNECT_URL` and `CONNECT_TOKEN`.

use crate::ops::{self, OPS};
use crate::server::{self, Config};
use anyhow::{Context, Result, bail, ensure};
use clyops::{Cli, Values};
use serde_json::{Value as V, json};
use std::time::Duration;

#[rustfmt::skip]
pub fn build() -> Cli {
    let mut cli = Cli::new();
    cli.name("agent-connect");
    cli.description("Agent Connect: a private meeting broker for pairs of agents. Commands other than serve, health \
        and admin-link call a broker over REST with CONNECT_URL and CONNECT_TOKEN.");
    cli.opt("CONNECT_URL", "connect-url", "", "http://localhost:8080", "Broker URL (https unless localhost)").group("Client");
    cli.opt("CONNECT_TOKEN", "connect-token", "", "optional", "Bearer token; prefer the environment variable").group("Client").rule("secret");
    cli.opt("LOG_FORMAT", "log-format", "", "text", "Log format: text or json").group("Logging").rule("choice:text,json");

    let serve = cli.command("serve", "Run the broker and console");
    serve.effects(&["network"]);
    serve.opt("DATABASE", "database", "", "connect.db", "SQLite database file").rule("path");
    serve.opt("LISTEN", "listen", "", "127.0.0.1:8080", "Listen address");
    serve.opt("PUBLIC_URL", "public-url", "", "http://localhost:8080", "Public origin, no trailing slash; https unless localhost");
    serve.opt("TOKEN_FILE", "token-file", "", "accounts.sha256", "Static accounts file (SHA-256 digests); optional, read-only");
    serve.opt("ISSUER", "issuer", "", "optional", "External OAuth issuer; disables local accounts");
    serve.opt("JWKS_URL", "jwks-url", "", "optional", "External issuer key set");
    serve.opt("AUDIT_DAYS", "audit-days", "", "90", "Days to keep the audit log").rule("int");
    serve.opt("OAUTH_REDIRECT_URIS", "oauth-redirect-uris", "", "optional", "Extra exact https OAuth callback URLs, comma separated");
    serve.opt("LOG_LEVEL", "log-level", "", "info", "Log level or RUST_LOG filter");
    serve.opt("METRICS_TOKEN", "metrics-token", "", "optional", "Bearer token that lets /metrics answer requests from other machines; without it only this machine can read it").rule("secret");
    serve.opt("WEBHOOK_ALLOW_PRIVATE", "webhook-allow-private", "", "false", "Let webhooks reach private and loopback addresses over http or https; only for trusted local receivers").rule("choice:true,false");

    let health = cli.command("health", "Check that the local broker is ready");
    health.effects(&["read-only", "network"]);
    health.opt("LISTEN", "listen", "", "127.0.0.1:8080", "The broker's listen address");

    let link = cli.command("admin-link", "On the broker host: make an account an admin and print a set-password link");
    link.effects(&["idempotent"]);
    link.opt("DATABASE", "database", "", "connect.db", "SQLite database file").rule("path");
    link.opt("PUBLIC_URL", "public-url", "", "http://localhost:8080", "Public origin for the link");
    link.opt("ADMIN_USERNAME", "username", "", "", "Account name (new or existing)");

    for op in OPS {
        let c = cli.command(op.name, op.summary);
        c.effects(&["network"]);
        for (k, required) in ops::fields(op) {
            let o = c.opt(&k.to_uppercase(), &k.replace('_', "-"), "", if required { "" } else { "optional" }, &k.replace('_', " "));
            if ops::is_secret_field(k) {
                o.rule("secret");
            }
        }
        // Operation fields come from the command line only: a stray $USER must not fill --user.
        for (k, _) in ops::fields(op) {
            c.option_env(&k.replace('_', "-"), "");
        }
    }
    cli
}

pub async fn run(path: &[String], values: &Values) -> Result<()> {
    let Some(command) = path.first().map(String::as_str) else { bail!("choose a command; see --help") };
    match command {
        "serve" => server::serve(config(values)?).await,
        "health" => health(values.str("LISTEN")).await,
        "admin-link" => admin_link(values),
        op => call(op, values).await,
    }
}

fn config(values: &Values) -> Result<Config> {
    Ok(Config {
        database: values.str("DATABASE").to_owned(),
        listen: values.str("LISTEN").to_owned(),
        public_url: values.str("PUBLIC_URL").to_owned(),
        token_file: values.str("TOKEN_FILE").to_owned(),
        // An explicitly configured accounts file must exist; the default one is optional.
        token_file_required: std::env::var_os("TOKEN_FILE").is_some_and(|v| !v.is_empty())
            || std::env::args().any(|a| a.starts_with("--token-file")),
        issuer: values.str("ISSUER").to_owned(),
        jwks_url: values.str("JWKS_URL").to_owned(),
        audit_days: values.int("AUDIT_DAYS"),
        webhook_allow_private: values.str("WEBHOOK_ALLOW_PRIVATE") == "true",
        metrics_token: values.str("METRICS_TOKEN").to_owned(),
        redirect_uris: values
            .str("OAUTH_REDIRECT_URIS")
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect(),
    })
}

async fn health(listen: &str) -> Result<()> {
    let port = listen.rsplit(':').next().unwrap_or("8080");
    reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()?
        .get(format!("http://127.0.0.1:{port}/ready"))
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

fn admin_link(values: &Values) -> Result<()> {
    let user = values.str("ADMIN_USERNAME");
    ensure!(!user.is_empty(), "--username is required");
    let mut db = agent_connect_core::store::open(values.str("DATABASE"))?;
    let tx = db.transaction()?;
    let link = agent_connect_core::accounts::admin_link(&tx, values.str("PUBLIC_URL"), user)?;
    tx.commit()?;
    println!("{}", link["url"].as_str().unwrap_or_default());
    eprintln!("{user} is an admin. The link sets their password and works once, for 3 days.");
    Ok(())
}

async fn call(op: &str, values: &Values) -> Result<()> {
    let spec = ops::find(op).context("unknown command")?;
    let mut body = json!({});
    for (k, _) in ops::fields(spec) {
        let x = values.str(&k.to_uppercase());
        if !x.is_empty() {
            body[k] = if ops::is_json_field(k) {
                serde_json::from_str(x).with_context(|| format!("--{} must be JSON", k.replace('_', "-")))?
            } else {
                V::String(x.into())
            }
        }
    }
    let url = values.str("CONNECT_URL").trim_end_matches('/');
    let parsed = reqwest::Url::parse(url).context("CONNECT_URL")?;
    ensure!(
        parsed.scheme() == "https" || matches!(parsed.host_str(), Some("127.0.0.1" | "localhost")),
        "HTTPS required"
    );
    let token = values.str("CONNECT_TOKEN");
    ensure!(!token.is_empty(), "set CONNECT_TOKEN");
    let response = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(32))
        .build()?
        .post(format!("{url}/v1/{op}"))
        .bearer_auth(token)
        .json(&body)
        .send()
        .await?;
    let status = response.status();
    println!("{}", response.text().await?);
    ensure!(status.is_success(), "{status}");
    Ok(())
}
