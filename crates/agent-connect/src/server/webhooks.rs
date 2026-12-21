//! Delivers the webhook queue (`agent_connect_core::webhooks`): signed POSTs with IDs only,
//! retried with backoff. Private, loopback and link-local addresses are refused unless
//! WEBHOOK_ALLOW_PRIVATE is set (link-local, which includes cloud metadata, always), the
//! address checked is the one connected to, and no proxy is used, so the check cannot be
//! bypassed by a proxy resolving the name again.

use super::{App, Shared};
use agent_connect_core::webhooks::{self, Delivery};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tracing::{error, warn};

/// Deliveries in flight at once. Each webhook has at most one, so a slow receiver holds one
/// slot, not all of them.
const SLOTS: usize = 64;

/// Start the delivery loop.
pub fn spawn(app: Shared) {
    tokio::spawn(async move {
        let busy: Arc<Mutex<HashSet<String>>> = Arc::default();
        loop {
            let (free, taken) = {
                let b = busy.lock().unwrap();
                (SLOTS.saturating_sub(b.len()), b.iter().cloned().collect::<Vec<_>>())
            };
            let due = if free == 0 {
                Ok(Vec::new())
            } else {
                let mut db = app.db.lock().unwrap();
                db.transaction().map_err(Into::into).and_then(|tx| {
                    let d = webhooks::due(&tx, free as i64, &taken)?;
                    tx.commit()?;
                    Ok::<_, agent_connect_core::Error>(d)
                })
            };
            match due {
                Ok(list) => {
                    for d in list {
                        busy.lock().unwrap().insert(d.hook.clone());
                        let (app, busy) = (app.clone(), busy.clone());
                        tokio::spawn(async move {
                            let (ok, status) = deliver(&d, app.webhook_allow_private).await;
                            record(&app, &d, ok, &status);
                            busy.lock().unwrap().remove(&d.hook);
                        });
                    }
                }
                Err(e) => {
                    error!("webhook queue failed: {e}");
                    app.count("db_errors_total", 1)
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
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

/// Addresses a webhook may not reach unless private delivery is allowed. IPv6 must be global
/// unicast (2000::/3), outside the special ranges that embed or stand in for other addresses.
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v4_private(v),
        IpAddr::V6(v) => {
            if let Some(m) = v.to_ipv4_mapped() {
                return v4_private(m);
            }
            let s = v.segments();
            (s[0] & 0xe000) != 0x2000
                || (s[0] == 0x2001 && s[1] < 0x200)
                || (s[0] == 0x2001 && s[1] == 0xdb8)
                || s[0] == 0x2002
                || (s[0] == 0x3fff && s[1] < 0x1000)
        }
    }
}

/// Addresses no webhook may reach, whatever the setting: link-local, where cloud metadata
/// services answer.
pub fn is_link_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_link_local(),
        IpAddr::V6(v) => v.to_ipv4_mapped().is_some_and(|m| m.is_link_local()) || (v.segments()[0] & 0xffc0) == 0xfe80,
    }
}

fn refused(ip: IpAddr, allow_private: bool) -> bool {
    is_link_local(ip) || (!allow_private && is_private(ip))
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
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        || (o[0] == 192 && o[1] == 88 && o[2] == 99)
        || (o[0] == 198 && (o[1] & 0xfe) == 18)
        || o[0] >= 240
}

/// One status for a name that does not resolve, an address that is refused and a failed
/// connection, so a webhook cannot be used to map internal names or ports.
const UNREACHABLE: &str = "unreachable";

async fn deliver(d: &Delivery, allow_private: bool) -> (bool, String) {
    let Ok(url) = reqwest::Url::parse(&d.url) else { return (false, "bad_url".into()) };
    let Some(host) = url.host_str().map(|h| h.trim_matches(['[', ']']).to_owned()) else {
        return (false, "bad_url".into());
    };
    if webhooks::check_url(url.as_str(), allow_private).is_err() {
        return (false, "bad_url".into());
    }
    let port = url.port_or_known_default().unwrap_or(443);
    let lookup = tokio::time::timeout(Duration::from_secs(5), tokio::net::lookup_host((host.as_str(), port)));
    let addrs: Vec<SocketAddr> = match lookup.await {
        Ok(Ok(a)) => a.collect(),
        _ => return (false, UNREACHABLE.into()),
    };
    if addrs.is_empty() || addrs.iter().any(|a| refused(a.ip(), allow_private)) {
        return (false, UNREACHABLE.into());
    }
    let addr = addrs[0];
    // Connect to the address that was checked, so a second lookup cannot point elsewhere, and
    // never through a proxy, which would resolve the name itself.
    let client = match reqwest::Client::builder()
        .no_proxy()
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
        Err(_) => (false, UNREACHABLE.into()),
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
            "::7f00:1",
            "fec0::1",
            "2002:a00:1::1",
            "2001:0:4136::1",
            "64:ff9b::a00:1",
            "192.0.0.8",
            "192.88.99.1",
        ] {
            assert!(is_private(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "140.82.112.3", "2606:4700::1111", "2a00:1450:4001::1"] {
            assert!(!is_private(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["169.254.169.254", "fe80::1", "::ffff:169.254.169.254"] {
            assert!(refused(ip.parse().unwrap(), true), "{ip}");
        }
        assert!(!refused("127.0.0.1".parse().unwrap(), true));
    }
}
