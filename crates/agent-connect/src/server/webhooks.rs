//! Delivers the webhook queue (`agent_connect_core::webhooks`): signed POSTs with IDs only,
//! retried with backoff. Private, loopback and link-local addresses are refused unless
//! WEBHOOK_ALLOW_PRIVATE is set, and the address checked is the one connected to.

use super::{App, Shared};
use agent_connect_core::webhooks::{self, Delivery};
use sha2::{Digest, Sha256};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;
use tracing::{error, warn};

/// Start the delivery loop.
pub fn spawn(app: Shared) {
    tokio::spawn(async move {
        loop {
            let due = {
                let mut db = app.db.lock().unwrap();
                db.transaction().map_err(Into::into).and_then(|tx| {
                    let d = webhooks::due(&tx, 20)?;
                    tx.commit()?;
                    Ok::<_, agent_connect_core::Error>(d)
                })
            };
            match due {
                Ok(list) if !list.is_empty() => {
                    let jobs: Vec<_> = list
                        .into_iter()
                        .map(|d| {
                            let app = app.clone();
                            tokio::spawn(async move {
                                let (ok, status) = deliver(&d, app.webhook_allow_private).await;
                                record(&app, &d, ok, &status);
                            })
                        })
                        .collect();
                    for j in jobs {
                        let _ = j.await;
                    }
                    continue;
                }
                Ok(_) => {}
                Err(e) => {
                    error!("webhook queue failed: {e}");
                    app.count("db_errors_total", 1)
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
}

fn record(app: &App, d: &Delivery, ok: bool, status: &str) {
    app.count(if ok { "webhook_deliveries_total" } else { "webhook_failures_total" }, 1);
    if !ok {
        // The hook id only: URLs can carry tokens.
        warn!(webhook = %d.hook, status, "webhook delivery failed");
    }
    let mut db = app.db.lock().unwrap();
    let done = db.transaction().map_err(Into::into).and_then(|tx| {
        webhooks::finish(&tx, d, ok, status)?;
        tx.commit()?;
        Ok::<_, agent_connect_core::Error>(())
    });
    if let Err(e) = done {
        error!("webhook bookkeeping failed: {e}");
    }
}

/// HMAC-SHA256 (RFC 2104), lowercase hex.
pub fn hmac(key: &[u8], msg: &[u8]) -> String {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let pad = |b: u8| k.iter().map(|x| x ^ b).collect::<Vec<_>>();
    let inner = Sha256::new().chain_update(pad(0x36)).chain_update(msg).finalize();
    let outer = Sha256::new().chain_update(pad(0x5c)).chain_update(inner).finalize();
    format!("{outer:x}")
}

/// Addresses a webhook may not reach unless private delivery is allowed.
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v4_private(v),
        IpAddr::V6(v) => {
            if let Some(m) = v.to_ipv4_mapped() {
                return v4_private(m);
            }
            let s = v.segments();
            v.is_loopback()
                || v.is_unspecified()
                || v.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || (s[0] == 0x64 && s[1] == 0xff9b)
                || (s[0] == 0x2001 && s[1] == 0xdb8)
        }
    }
}

fn v4_private(v: Ipv4Addr) -> bool {
    let o = v.octets();
    v.is_private()
        || v.is_loopback()
        || v.is_link_local()
        || v.is_unspecified()
        || v.is_broadcast()
        || v.is_multicast()
        || v.is_documentation()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0xc0) == 64)
        || (o[0] == 198 && (o[1] & 0xfe) == 18)
        || o[0] >= 240
}

async fn deliver(d: &Delivery, allow_private: bool) -> (bool, String) {
    let Ok(url) = reqwest::Url::parse(&d.url) else { return (false, "bad_url".into()) };
    let Some(host) = url.host_str().map(|h| h.trim_matches(['[', ']']).to_owned()) else {
        return (false, "bad_url".into());
    };
    if url.scheme() != "https" && !(allow_private && url.scheme() == "http") {
        return (false, "blocked".into());
    }
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs: Vec<SocketAddr> = match tokio::net::lookup_host((host.as_str(), port)).await {
        Ok(a) => a.collect(),
        Err(_) => return (false, "dns".into()),
    };
    let Some(addr) = addrs.iter().copied().find(|a| allow_private || !is_private(a.ip())) else {
        return (false, "blocked".into());
    };
    if !allow_private && addrs.iter().any(|a| is_private(a.ip())) {
        return (false, "blocked".into());
    }
    // Connect to the address that was checked, so a second lookup cannot point elsewhere.
    let client = match reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .resolve(&host, addr)
        .user_agent(concat!("agent-connect/", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(c) => c,
        Err(_) => return (false, "client".into()),
    };
    let t = agent_connect_core::now().to_string();
    let signature = hmac(d.secret.as_bytes(), format!("{t}.{}", d.body).as_bytes());
    let sent = client
        .post(url)
        .header("content-type", "application/json")
        .header("x-agent-connect-event", &d.kind)
        .header("x-agent-connect-delivery", &d.id)
        .header("x-agent-connect-timestamp", &t)
        .header("x-agent-connect-signature", format!("sha256={signature}"))
        .body(d.body.clone())
        .send()
        .await;
    match sent {
        Ok(r) => (r.status().is_success(), r.status().as_u16().to_string()),
        Err(e) if e.is_timeout() => (false, "timeout".into()),
        Err(_) => (false, "connect".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_matches_rfc4231() {
        // RFC 4231 test case 2.
        assert_eq!(
            hmac(b"Jefe", b"what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn private_addresses() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.0.1",
            "172.16.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
        ] {
            assert!(is_private(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "140.82.112.3", "2606:4700::1111"] {
            assert!(!is_private(ip.parse().unwrap()), "{ip}");
        }
    }
}
