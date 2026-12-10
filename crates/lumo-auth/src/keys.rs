//! Lumo API keys: Proton personal access tokens for the `lumo` product, made the way the web
//! app's API keys panel makes them (`features/api-keys`, `remote/personalAccessToken.ts`).

use anyhow::{Context, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use lumo_crypto::pgp;
use proton_crypto_account::proton_crypto::crypto::{DataEncoding, PGPProviderSync};
use proton_crypto_account::proton_crypto::{generate_secure_random_bytes, new_pgp_provider};
use serde_json::{Value, json};

use crate::api::Api;

const PAT: &str = "account/4/personal-access-token";
const LUMO_PAT: &str = "lumo/v1/personal-access-token";
/// The web app's longest option.
pub const MAX_DAYS: u64 = 365;

#[derive(Debug, Clone, PartialEq)]
pub struct ApiKey {
    pub id: String,
    pub name: String,
    /// Unix seconds.
    pub created: i64,
    pub expires: i64,
}

impl ApiKey {
    fn from_api(v: &Value) -> Option<Self> {
        Some(Self {
            id: v["PersonalAccessTokenID"].as_str()?.to_string(),
            name: v["Name"].as_str().unwrap_or_default().to_string(),
            created: v["CreateTime"].as_i64().unwrap_or(0),
            expires: v["ExpireTime"].as_i64().unwrap_or(0),
        })
    }
}

/// The key Lumo Code made for itself on this machine, kept with the account's other secrets.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OwnKey {
    pub id: String,
    pub secret: String,
    /// Unix seconds.
    pub expires: i64,
}

impl OwnKey {
    pub fn usable(&self, now: i64) -> bool {
        self.expires > now + 60
    }
}

/// "Lumo Code on <host>", so it's recognisable in the web app's API keys panel.
pub fn own_key_name() -> String {
    let host = std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| {
            std::process::Command::new("hostname")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        })
        .filter(|h| !h.is_empty())
        .map(|h| h.trim_end_matches(".local").to_string());
    match host {
        Some(h) => format!("Lumo Code on {h}"),
        None => "Lumo Code".into(),
    }
    .chars()
    .take(191)
    .collect()
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct KeyUsage {
    pub tokens: u64,
    pub calls: u64,
}

pub async fn list(api: &Api) -> Result<Vec<ApiKey>> {
    let v = api.get(PAT).await.context("could not list your API keys")?;
    Ok(v["PersonalAccessTokens"]["PersonalAccessTokens"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(ApiKey::from_api)
        .collect())
}

/// Create a key that expires in `days`, returning it and its secret, which the server shows only
/// this once. As in the web app, a fresh random key is encrypted to the account's primary user key
/// and sent along (`buildPersonalAccessTokenKey`); only the account can decrypt it.
pub async fn create(api: &Api, name: &str, days: u64, now: i64) -> Result<(ApiKey, String)> {
    let name = name.trim();
    anyhow::ensure!(!name.is_empty(), "the key needs a name");
    anyhow::ensure!(
        name.chars().count() <= 191,
        "the name must be 191 characters or fewer"
    );
    anyhow::ensure!(
        (1..=MAX_DAYS).contains(&days),
        "keys can last 1 to {MAX_DAYS} days"
    );

    let user = api.get("core/v4/users").await?;
    let token_key = token_key(&user["User"])?;
    let v = api
        .post(
            PAT,
            &json!({
                "Name": name,
                "Products": ["lumo"],
                "PersonalAccessTokenKey": token_key,
                "ExpireTime": now + (days * 86_400) as i64,
            }),
        )
        .await
        .context("could not create the API key")?;
    let pat = &v["PersonalAccessToken"];
    let key = ApiKey::from_api(pat).context("the server didn't return the new key")?;
    let secret = pat["Token"]
        .as_str()
        .context("the server didn't return the key's secret")?
        .to_string();
    Ok((key, secret))
}

/// 32 random bytes encrypted to the primary user key, base64 of the binary message.
fn token_key(user: &Value) -> Result<String> {
    let keys = user["Keys"].as_array().context("the account has no keys")?;
    let primary = keys
        .iter()
        .find(|k| k["Primary"].as_i64() == Some(1))
        .or_else(|| keys.first())
        .and_then(|k| k["PrivateKey"].as_str())
        .context("the account has no primary key")?;
    let provider = new_pgp_provider();
    // Only the public half is imported, so no passphrase is needed.
    let public = provider
        .public_key_import(primary, DataEncoding::Armor)
        .context("could not read the account's primary key")?;
    let secret: [u8; 32] = generate_secure_random_bytes();
    let message = pgp::encrypt(&provider, &public, &secret)?;
    Ok(BASE64.encode(message))
}

pub async fn delete(api: &Api, id: &str) -> Result<()> {
    api.delete(&format!("{PAT}/{id}"))
        .await
        .context("could not delete the API key")?;
    Ok(())
}

/// Tokens and calls from `from` to `to` (inclusive, `YYYY-MM-DD`).
pub async fn usage(api: &Api, id: &str, from: &str, to: &str) -> Result<KeyUsage> {
    let v = api
        .get(&format!("{LUMO_PAT}/{id}/usage?from={from}&to={to}"))
        .await?;
    Ok(v["Usage"]
        .as_array()
        .into_iter()
        .flatten()
        .fold(KeyUsage::default(), |acc, d| KeyUsage {
            tokens: acc.tokens + d["TokenCount"].as_u64().unwrap_or(0),
            calls: acc.calls + d["ApiCalls"].as_u64().unwrap_or(0),
        }))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::testing::{serve, unlock_user_key, user_key};

    #[tokio::test]
    async fn creates_a_lumo_key_like_the_web_app() {
        let locked = user_key();
        let user_json = serde_json::to_value(&locked).unwrap();
        let sent = Arc::new(Mutex::new(None::<Value>));
        let s = sent.clone();
        let (base, _log) = serve(move |r| match (r.method.as_str(), r.path.as_str()) {
            ("GET", "/core/v4/users") => (200, json!({"Code":1000,"User":{"Keys":[user_json]}})),
            ("POST", "/account/4/personal-access-token") => {
                *s.lock().unwrap() = Some(r.body.clone());
                (
                    200,
                    json!({"Code":1000,"PersonalAccessToken":{"PersonalAccessTokenID":"p1",
                        "Name":"laptop","CreateTime":100,"ExpireTime":200,"Token":"lumo_secret"}}),
                )
            }
            _ => (404, json!({"Code":404})),
        })
        .await;
        let api = Api::new(&base, "cli-lumo");
        let (key, secret) = create(&api, "  laptop ", 90, 1_000).await.unwrap();
        assert_eq!((key.id.as_str(), secret.as_str()), ("p1", "lumo_secret"));

        let body = sent.lock().unwrap().clone().unwrap();
        assert_eq!(body["Name"], "laptop");
        assert_eq!(body["Products"], json!(["lumo"]));
        assert_eq!(body["ExpireTime"], 1_000 + 90 * 86_400);
        let message = BASE64
            .decode(body["PersonalAccessTokenKey"].as_str().unwrap())
            .unwrap();
        let provider = new_pgp_provider();
        let unlocked = unlock_user_key(&provider, &locked);
        let opened = pgp::decrypt(&provider, &message, unlocked.as_slice()).unwrap();
        assert_eq!(
            opened.len(),
            32,
            "the token key is 32 bytes for the account"
        );
    }

    #[tokio::test]
    async fn rejects_bad_input_before_calling_the_server() {
        let (base, log) = serve(|_| (500, json!({}))).await;
        let api = Api::new(&base, "cli-lumo");
        assert!(create(&api, " ", 90, 0).await.is_err());
        assert!(create(&api, "k", 0, 0).await.is_err());
        assert!(create(&api, "k", 366, 0).await.is_err());
        assert!(log.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn lists_and_totals_usage() {
        let (base, log) = serve(|r| match r.path.as_str() {
            "/account/4/personal-access-token" => (
                200,
                json!({"Code":1000,"PersonalAccessTokens":{"PersonalAccessTokens":[
                    {"PersonalAccessTokenID":"p1","Name":"ci","CreateTime":1,"ExpireTime":2}],
                    "Total":1,"LastToken":null}}),
            ),
            p if p.starts_with("/lumo/v1/personal-access-token/p1/usage") => (
                200,
                json!({"Code":1000,"Usage":[
                    {"Date":"2026-09-01","TokenCount":1200,"ApiCalls":3},
                    {"Date":"2026-09-02","TokenCount":800,"ApiCalls":2}]}),
            ),
            _ => (404, json!({"Code":404})),
        })
        .await;
        let api = Api::new(&base, "cli-lumo");
        let keys = list(&api).await.unwrap();
        assert_eq!(keys[0].name, "ci");
        let u = usage(&api, "p1", "2026-09-01", "2026-09-30").await.unwrap();
        assert_eq!(
            u,
            KeyUsage {
                tokens: 2000,
                calls: 5
            }
        );
        assert!(
            log.lock().unwrap()[1]
                .path
                .ends_with("?from=2026-09-01&to=2026-09-30")
        );
    }
}
