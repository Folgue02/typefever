//! The real network, over ureq (blocking: only the upload thread uses it).

use std::sync::Arc;
use std::time::Duration;

use ureq::tls::{Certificate, RootCerts, TlsConfig};

use super::client::{Call, Method, Reply, Transport};

/// Answers are small; anything bigger isn't ours.
const MAX_REPLY: u64 = 1024 * 1024;
const TIME: Duration = Duration::from_secs(20);
/// To be connected at all: the player may be waiting for it.
const CONNECT_TIME: Duration = Duration::from_secs(10);
/// An export has every race with its keystrokes, and the list of races grows.
const MAX_LARGE_REPLY: u64 = 512 * 1024 * 1024;
const LARGE_TIME: Duration = Duration::from_secs(300);

pub struct Http {
    agent: ureq::Agent,
    base: String,
}

impl Http {
    pub fn new(base: &str) -> Self {
        // rustls deprecates ring for lacking post-quantum algorithms, not for being
        // unsafe today. Its replacement, aws-lc-rs, needs its licenses checked first.
        #[allow(deprecated)]
        let tls = TlsConfig::builder()
            // The system's certificates, and ring for the cryptography: both
            // keep us within the licenses in deny.toml.
            .root_certs(system_certs())
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            // Tokens and tickets never go over plain http, except to this computer.
            .https_only(!is_local(base))
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_connect(Some(CONNECT_TIME))
            .user_agent(format!("typefever/{}", super::types::GAME_VERSION))
            .build()
            .new_agent();
        Self { agent, base: base.trim_end_matches('/').to_string() }
    }
}

/// The certificates this computer trusts.
fn system_certs() -> RootCerts {
    let found = rustls_native_certs::load_native_certs();
    if found.certs.is_empty() {
        eprintln!("typefever: found no system certificates, so the server can't be reached: {:?}", found.errors);
    }
    let certs: Vec<_> = found.certs.iter().map(|c| Certificate::from_der(c).to_owned()).collect();
    RootCerts::new_with_certs(&certs)
}

/// An http address on this computer (a server being developed).
pub fn is_local(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit_once(':').map_or(host, |(h, _)| h);
    // "http://localhost:1@evil.com" goes to evil.com.
    !rest.contains('@') && matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

impl Transport for Http {
    fn send(&self, call: &Call, token: Option<&str>) -> Result<Reply, String> {
        let url = format!("{}{}", self.base, call.path);
        let auth = token.map(|t| format!("Bearer {t}"));
        let (limit, time) = if call.large { (MAX_LARGE_REPLY, LARGE_TIME) } else { (MAX_REPLY, TIME) };
        let sent = match call.method {
            Method::Get | Method::Delete => {
                let r = if call.method == Method::Get { self.agent.get(url) } else { self.agent.delete(url) };
                let mut r = r.config().timeout_global(Some(time)).build();
                if let Some(a) = &auth {
                    r = r.header("Authorization", a);
                }
                r.call()
            }
            Method::Post | Method::Put | Method::Patch => {
                let r = match call.method {
                    Method::Post => self.agent.post(url),
                    Method::Put => self.agent.put(url),
                    _ => self.agent.patch(url),
                };
                let mut r = r.config().timeout_global(Some(time)).build().header("Content-Type", "application/json");
                if let Some(a) = &auth {
                    r = r.header("Authorization", a);
                }
                r.send(call.body.unwrap_or_default())
            }
        };
        let mut response = sent.map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let body = response.body_mut().with_config().limit(limit).read_to_string().map_err(|e| e.to_string())?;
        Ok(Reply { status, body })
    }
}
