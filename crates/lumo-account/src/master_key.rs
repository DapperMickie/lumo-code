//! Fetches, opens and, for an account with no key at all, mints the Lumo master key
//! (`lumoBootstrap.ts`). A key that exists but does not open is never replaced.

use std::time::Duration;

use lumo_crypto::{MasterKey, MasterKeys};
use proton_crypto_account::keys::UnlockedUserKeys;
use proton_crypto_account::proton_crypto::crypto::{AsPublicKeyRef, PGPProviderSync};

use crate::account_keys::unlock_address_keys;
use crate::api;
use crate::error::{Error, Result};
use crate::sleep::Sleep;
use crate::transport::Transport;
use crate::wire::MasterKeyEnvelope;

/// Best first, as in the web app's `findBestKey`.
pub fn sort_envelopes(envelopes: &mut [MasterKeyEnvelope]) {
    let created = |e: &MasterKeyEnvelope| e.create_time.as_ref().and_then(|t| t.unix_seconds());
    envelopes.sort_by(|a, b| {
        b.is_latest
            .cmp(&a.is_latest)
            .then(b.version.cmp(&a.version))
            .then(created(b).cmp(&created(a)))
            .then(a.id.cmp(&b.id))
    });
}

/// The best envelope that opens becomes the primary key; the other envelopes that open become
/// legacy keys, which still unwrap older spaces.
fn open_all(
    envelopes: &[MasterKeyEnvelope],
    open: impl Fn(&str) -> lumo_crypto::Result<MasterKey>,
) -> std::result::Result<MasterKeys, String> {
    let mut opened = Vec::new();
    let mut first_error = None;
    for envelope in envelopes {
        match open(&envelope.master_key) {
            Ok(key) => opened.push(key),
            Err(e) => {
                first_error.get_or_insert_with(|| e.to_string());
            }
        }
    }
    let mut opened = opened.into_iter();
    match opened.next() {
        Some(primary) => {
            let mut keys = MasterKeys::new(primary);
            keys.legacy = opened.collect();
            Ok(keys)
        }
        None => Err(first_error.unwrap_or_default()),
    }
}

pub async fn open_master_keys<T: Transport, P: PGPProviderSync>(
    transport: &T,
    provider: &P,
    user_keys: &UnlockedUserKeys<P>,
    key_secret: &str,
) -> Result<MasterKeys> {
    let response = api::master_keys(transport).await?;
    match response.eligibility {
        Some(0) | None => {}
        Some(other) => return Err(Error::Ineligible(other)),
    }
    let mut envelopes = response.master_keys;
    if envelopes.is_empty() {
        return Err(Error::NoMasterKey);
    }
    sort_envelopes(&mut envelopes);

    let user_error = match open_all(&envelopes, |e| {
        MasterKey::open_envelope(provider, e, user_keys)
    }) {
        Ok(keys) => return Ok(keys),
        Err(why) => why,
    };

    // Envelopes made before June 2025 are encrypted to an address key.
    let addresses = api::addresses(transport).await?.addresses;
    let address_keys = unlock_address_keys(provider, &addresses, user_keys, key_secret);
    let signers: Vec<&P::PublicKey> = user_keys
        .as_slice()
        .iter()
        .map(AsPublicKeyRef::as_public_key)
        .chain(
            address_keys
                .as_slice()
                .iter()
                .map(AsPublicKeyRef::as_public_key),
        )
        .collect();
    open_all(&envelopes, |e| {
        MasterKey::open_envelope_with(provider, e, address_keys.as_slice(), &signers)
    })
    .map_err(|address_error| {
        Error::MasterKeyUndecryptable(format!(
            "user keys: {user_error}; address keys: {address_error}"
        ))
    })
}

const MINT_ATTEMPTS: u32 = 5;
const MINT_BACKOFF_MIN: Duration = Duration::from_secs(1);
const MINT_BACKOFF_MAX: Duration = Duration::from_secs(4);

/// [`open_master_keys`], minting a key only when the account has no envelope.
pub async fn resolve_master_keys<T: Transport, Z: Sleep, P: PGPProviderSync>(
    transport: &T,
    sleep: &Z,
    provider: &P,
    user_keys: &UnlockedUserKeys<P>,
    key_secret: &str,
) -> Result<MasterKeys> {
    match open_master_keys(transport, provider, user_keys, key_secret).await {
        Err(Error::NoMasterKey) => mint(transport, sleep, provider, user_keys, key_secret).await,
        other => other,
    }
}

/// `createAndPushMasterKeysBundle`: one fresh key, sealed and posted, then read back and opened
/// before it is trusted.
async fn mint<T: Transport, Z: Sleep, P: PGPProviderSync>(
    transport: &T,
    sleep: &Z,
    provider: &P,
    user_keys: &UnlockedUserKeys<P>,
    key_secret: &str,
) -> Result<MasterKeys> {
    // Sealing failures cannot be repaired by retrying network requests.
    let sealed = MasterKey::generate().seal_envelope(provider, &user_keys.selector())?;
    let mut posted = false;
    let mut backoff = MINT_BACKOFF_MIN;
    let mut attempt = 1;
    loop {
        let result = async {
            if attempt > 1 {
                // A failed POST may still have stored the key. Only a successful empty read
                // permits another POST; a confirmed write is never repeated.
                match open_master_keys(transport, provider, user_keys, key_secret).await {
                    Err(Error::NoMasterKey) if !posted => {}
                    other => return other,
                }
            }
            api::post_master_key(transport, &sealed).await?;
            posted = true;
            open_master_keys(transport, provider, user_keys, key_secret).await
        }
        .await;
        match result {
            Ok(keys) => return Ok(keys),
            Err(
                e @ (Error::Crypto(_) | Error::Ineligible(_) | Error::MasterKeyUndecryptable(_)),
            ) => {
                return Err(e);
            }
            Err(e) if attempt >= MINT_ATTEMPTS => {
                return Err(Error::MintFailed(format!(
                    "{MINT_ATTEMPTS} attempts, last: {e}"
                )));
            }
            Err(_) => {
                sleep.sleep(backoff).await;
                backoff = (backoff * 2).min(MINT_BACKOFF_MAX);
                attempt += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::WireTime;

    fn envelope(id: &str, latest: bool, version: i64, created: i64) -> MasterKeyEnvelope {
        MasterKeyEnvelope {
            id: id.into(),
            is_latest: latest,
            version,
            create_time: Some(WireTime::Seconds(created)),
            master_key: String::new(),
        }
    }

    fn sorted_ids(mut envelopes: Vec<MasterKeyEnvelope>) -> Vec<String> {
        sort_envelopes(&mut envelopes);
        envelopes.into_iter().map(|e| e.id).collect()
    }

    #[test]
    fn latest_wins_over_version_and_time() {
        assert_eq!(
            sorted_ids(vec![
                envelope("old", false, 9, 900),
                envelope("new", true, 1, 1)
            ]),
            ["new", "old"]
        );
    }

    #[test]
    fn higher_version_then_newer_time_then_lower_id() {
        assert_eq!(
            sorted_ids(vec![
                envelope("b", false, 1, 500),
                envelope("a", false, 1, 500),
                envelope("c", false, 1, 600),
                envelope("d", false, 2, 100),
            ]),
            ["d", "c", "a", "b"]
        );
    }

    #[test]
    fn create_time_compares_as_a_number() {
        assert_eq!(
            sorted_ids(vec![
                envelope("short", false, 1, 99),
                envelope("long", false, 1, 100)
            ]),
            ["long", "short"]
        );
    }
}
