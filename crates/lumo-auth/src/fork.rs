//! Proton's session fork, from the child's side (ported from the desktop app's `browser_login.rs`
//! and the web clients' `fork/consume.ts`).
//!
//! 1. Reserve a fork anonymously: the API returns a selector and a user code.
//! 2. Send the user to account's `desktop/login` with the user code, a fresh 32-byte key and the
//!    child client ID. After sign-in, account pushes a session for that client, with the user's key
//!    password encrypted to the key (payload v3: AES-256-GCM, 12-byte IV, `fork` as context).
//! 3. Pull the fork by selector, and decrypt the payload.

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use lumo_crypto::aead;
use serde::Deserialize;
use serde_json::Value;

use crate::api::{Api, ApiError, Tokens};

pub const PAYLOAD_VERSION: u8 = 3;
const PAYLOAD_CONTEXT: &str = "fork";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reserved {
    pub selector: String,
    pub user_code: String,
}

pub async fn reserve(api: &Api) -> Result<Reserved> {
    let r = api
        .get("auth/v4/sessions/forks")
        .await
        .context("could not start a sign-in with Proton")?;
    let field = |k: &str| r.get(k).and_then(Value::as_str).map(String::from);
    let reserved = Reserved {
        selector: field("Selector").context("no Selector in the fork reservation")?,
        user_code: field("UserCode").context("no UserCode in the fork reservation")?,
    };
    validate(&reserved)?;
    Ok(reserved)
}

/// The reservation is the server's, and the user code goes into the payload account splits on
/// `:` to find the key that encrypts the user's key password, so both fields must match
/// account's own format.
fn validate(r: &Reserved) -> Result<()> {
    // Crockford base32, as account's `userCodeRegex`: 8 characters, uppercase, no I, L, O or U.
    let code_ok = r.user_code.len() == 8
        && r.user_code
            .bytes()
            .all(|b| b.is_ascii_digit() || (b.is_ascii_uppercase() && !b"ILOU".contains(&b)));
    if !code_ok {
        bail!("the fork reservation returned an invalid user code");
    }
    let selector_ok = !r.selector.is_empty()
        && r.selector.len() <= 256
        && r.selector
            .bytes()
            .all(|b| b.is_ascii_graphic() && !b"/?#%\\".contains(&b));
    if !selector_ok {
        bail!("the fork reservation returned an invalid selector");
    }
    Ok(())
}

/// Account's origin for an API root like `https://lumo.proton.me/api`.
pub fn account_url(api_url: &str) -> Result<String> {
    let rest = api_url.split_once("://").map_or(api_url, |(_, r)| r);
    let host = rest.split(['/', ':']).next().unwrap_or_default();
    let domain = host
        .split_once('.')
        .map(|(_, d)| d)
        .with_context(|| format!("can't tell the Proton environment from {api_url}"))?;
    match domain {
        "proton.me" | "proton.black" | "proton.dev" => Ok(format!("https://account.{domain}")),
        env if env.ends_with(".proton.black") => Ok(format!("https://account.{env}")),
        other => bail!("unknown Proton environment `{other}` (from {api_url})"),
    }
}

/// `…/desktop/login?app=<product>&pv=3#payload=0:<userCode>:<std-b64 key>:<childClientId>`.
///
/// No `redirectUrl`: account then shows a "signed in, return to the app" page, and this process
/// polls for the fork instead of waiting for a callback.
pub fn login_url(
    account: &str,
    user_code: &str,
    key: &[u8],
    child_client_id: &str,
) -> Result<String> {
    let app = child_client_id
        .split('-')
        .nth(1)
        .filter(|p| !p.is_empty())
        .with_context(|| format!("client ID `{child_client_id}` is not <platform>-<product>"))?;
    // Account splits the payload on ':' by position, so an extra ':' would move the key field.
    if user_code.contains(':') || child_client_id.contains(':') {
        bail!("the sign-in code or client ID contains ':'");
    }
    let payload = format!("0:{user_code}:{}:{child_client_id}", BASE64.encode(key));
    Ok(format!(
        "{}/desktop/login?app={app}&pv={PAYLOAD_VERSION}#payload={}",
        account.trim_end_matches('/'),
        percent_encode(&payload),
    ))
}

/// Everything outside the unreserved set, since account reads the fragment with
/// `URLSearchParams`, which turns `+` into a space.
fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Pulled {
    #[serde(rename = "UID")]
    pub uid: String,
    pub access_token: String,
    pub refresh_token: String,
    #[serde(rename = "UserID", default)]
    pub user_id: String,
    #[serde(default)]
    pub payload: Option<String>,
}

impl Pulled {
    pub fn tokens(&self) -> Tokens {
        Tokens {
            uid: self.uid.clone(),
            access_token: self.access_token.clone(),
            refresh_token: self.refresh_token.clone(),
        }
    }
}

/// The fork, or `None` while the user hasn't finished signing in (the API answers 422 until then).
pub async fn pull(api: &Api, selector: &str) -> Result<Option<Pulled>> {
    match api.get(&format!("auth/v4/sessions/forks/{selector}")).await {
        Ok(v) => Ok(Some(
            serde_json::from_value(v).context("unexpected fork response")?,
        )),
        Err(e)
            if e.downcast_ref::<ApiError>()
                .is_some_and(|a| a.status == 422) =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// The key password from a v3 fork payload (`getForkDecryptedBlob`).
pub fn key_password(key: &[u8], payload: &str) -> Result<String> {
    let key = aead::key_from_bytes(key)?;
    let bytes = BASE64
        .decode(payload.trim())
        .context("fork payload is not base64")?;
    let plain = aead::decrypt(&key, &bytes, PAYLOAD_CONTEXT)
        .context("could not decrypt the fork payload")?;
    let blob: Value = serde_json::from_slice(&plain).context("fork payload is not JSON")?;
    match blob.get("keyPassword").and_then(Value::as_str) {
        Some(p) if !p.is_empty() => Ok(p.to_string()),
        _ => bail!("the fork carried no key password, so your Lumo data can't be unlocked"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_follows_the_api_environment() {
        assert_eq!(
            account_url("https://lumo.proton.me/api").unwrap(),
            "https://account.proton.me"
        );
        assert_eq!(
            account_url("https://lumo.qa.proton.black/api").unwrap(),
            "https://account.qa.proton.black"
        );
        assert!(account_url("https://example.com/api").is_err());
    }

    #[test]
    fn login_url_matches_the_desktop_format() {
        let url = login_url(
            "https://account.proton.me",
            "ABCD1234",
            &[0xFB; 32],
            "macos-lumo-cli",
        )
        .unwrap();
        let key = BASE64
            .encode([0xFB; 32])
            .replace('+', "%2B")
            .replace('/', "%2F")
            .replace('=', "%3D");
        assert_eq!(
            url,
            format!(
                "https://account.proton.me/desktop/login?app=lumo&pv=3#payload=0%3AABCD1234%3A{key}%3Amacos-lumo-cli"
            )
        );
        let old = login_url("https://account.proton.me", "x", &[0; 32], "cli-lumo").unwrap();
        assert!(old.contains("?app=lumo&"), "{old}");
        assert!(login_url("https://account.proton.me", "x", &[0; 32], "lumo").is_err());
        assert!(
            login_url(
                "https://account.proton.me",
                "AB:CD",
                &[0; 32],
                "macos-lumo-cli"
            )
            .is_err()
        );
    }

    #[test]
    fn a_reservation_must_match_accounts_format() {
        let r = |selector: &str, user_code: &str| Reserved {
            selector: selector.into(),
            user_code: user_code.into(),
        };
        assert!(validate(&r("sel-1_A=", "ABCD1234")).is_ok());
        for code in [
            "ABCD123",
            "ABCD12345",
            "abcd1234",
            "ABCD:234",
            "ABCDI234",
            "ABCDO234",
        ] {
            assert!(validate(&r("sel", code)).is_err(), "{code}");
        }
        for selector in ["", "a/../b", "a?b", "a b", &"s".repeat(257)] {
            assert!(validate(&r(selector, "ABCD1234")).is_err(), "{selector}");
        }
    }

    #[test]
    fn decrypts_a_v3_payload() {
        let key = lumo_crypto::AesGcmKey::generate();
        let blob = br#"{"type":"default","keyPassword":"s3cret"}"#;
        let payload = aead::encrypt_to_base64(&key, blob, "fork").unwrap();
        assert_eq!(key_password(key.as_bytes(), &payload).unwrap(), "s3cret");

        let wrong_context = aead::encrypt_to_base64(&key, blob, "other").unwrap();
        assert!(key_password(key.as_bytes(), &wrong_context).is_err());
        let empty = aead::encrypt_to_base64(&key, br#"{"type":"default"}"#, "fork").unwrap();
        assert!(key_password(key.as_bytes(), &empty).is_err());
    }

    /// The reference v3 payload from Proton's fork data spec, as account's web decoder reads it.
    #[test]
    fn decrypts_the_spec_reference_payload() {
        let key = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode("BGapFvB4V7EEwIdMwMwuB9tFeX0b_xe6W10ZyB7Rq6Y")
            .unwrap();
        let payload = "TGAMd//Mwvex5gqQ/8N2PhRevScT+E9xRBLYgDz8Eq8t2w0jSzUNLaWgdK1Pb5eGTrP2J+JPXGDubXk1qH7ZuddUsuFZVLHdN7CIYnXZcG3udx8thxs/LBUowWikYw==";
        assert_eq!(
            key_password(&key, payload).unwrap(),
            "fz4rNjhRzz8uC34moBDmb9NWJOpl5.u"
        );
    }
}
