//! A tiny HTTP/1.1 server for tests: every request goes to `handler(method, path, headers, body)`.

use std::sync::{Arc, Mutex};

use proton_crypto_account::keys::{KeyId, LocalUserKey, LockedKey, UnlockedUserKeys, UserKeys};
use proton_crypto_account::proton_crypto::crypto::{KeyGeneratorAlgorithm, PGPProviderSync};
use proton_crypto_account::proton_crypto::new_pgp_provider;
use proton_crypto_account::salts::KeySecret;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub const KEY_PASSWORD: &str = "test key password";

/// A fresh primary user key locked with [`KEY_PASSWORD`], as `core/v4/users` lists it.
pub fn user_key() -> LockedKey {
    let secret = KeySecret::new(KEY_PASSWORD.as_bytes().to_vec());
    let local = LocalUserKey::generate(
        &new_pgp_provider(),
        KeyGeneratorAlgorithm::default(),
        &secret,
    )
    .unwrap();
    LockedKey {
        id: KeyId::from("user-key"),
        version: 3,
        private_key: local.private_key,
        token: None,
        signature: None,
        activation: None,
        primary: true,
        active: true,
        flags: None,
        recovery_secret: None,
        recovery_secret_signature: None,
        address_forwarding_id: None,
    }
}

pub fn unlock_user_key<P: PGPProviderSync>(provider: &P, key: &LockedKey) -> UnlockedUserKeys<P> {
    let secret = KeySecret::new(KEY_PASSWORD.as_bytes().to_vec());
    UserKeys::new(vec![key.clone()])
        .unlock(provider, &secret)
        .unlocked_keys
        .into()
}

pub struct Request {
    pub method: String,
    pub path: String,
    pub head: String,
    pub body: Value,
}

pub type Log = Arc<Mutex<Vec<Request>>>;

pub async fn serve<F>(handler: F) -> (String, Log)
where
    F: Fn(&Request) -> (u16, Value) + Send + Sync + 'static,
{
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let log: Log = Arc::default();
    let seen = log.clone();
    let handler = Arc::new(handler);
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let (handler, seen) = (handler.clone(), seen.clone());
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                let split = loop {
                    let n = sock.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break i + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..split]).to_string();
                let len = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse().ok())?
                    })
                    .unwrap_or(0usize);
                while buf.len() < split + len {
                    let n = sock.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                let mut first = head.split_whitespace();
                let req = Request {
                    method: first.next().unwrap_or_default().to_string(),
                    path: first.next().unwrap_or_default().to_string(),
                    body: serde_json::from_slice(&buf[split..]).unwrap_or(Value::Null),
                    head,
                };
                let (status, body) = handler(&req);
                seen.lock().unwrap().push(req);
                let body = body.to_string();
                let reply = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(reply.as_bytes()).await;
            });
        }
    });
    (base, log)
}
