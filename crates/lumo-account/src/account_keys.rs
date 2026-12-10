//! Unlocks account keys through Proton's shared account crypto implementation.

use proton_crypto_account::keys;
use proton_crypto_account::proton_crypto::crypto::PGPProviderSync;
use proton_crypto_account::salts::KeySecret;

use crate::error::{Error, Result};
use crate::wire::{Address, User};

/// The user keys the key secret unlocks, primary first.
pub fn unlock_user_keys<P: PGPProviderSync>(
    provider: &P,
    user: &User,
    key_secret: &str,
) -> Result<keys::UnlockedUserKeys<P>> {
    let mut locked = user.keys.clone();
    locked.sort_by_key(|key| !key.primary);
    let secret = KeySecret::new(key_secret.as_bytes().to_vec());
    let result = keys::UserKeys::new(locked).unlock(provider, &secret);
    if result.unlocked_keys.is_empty() {
        return Err(Error::NoUserKey);
    }
    Ok(result.unlocked_keys.into())
}

/// Verifies token signatures through Account; legacy keys use the key secret.
pub fn unlock_address_keys<P: PGPProviderSync>(
    provider: &P,
    addresses: &[Address],
    user_keys: &keys::UnlockedUserKeys<P>,
    key_secret: &str,
) -> keys::UnlockedAddressKeys<P> {
    let locked = addresses
        .iter()
        .flat_map(|address| address.keys.iter().cloned());
    let secret = KeySecret::new(key_secret.as_bytes().to_vec());
    keys::AddressKeys::new(locked)
        .unlock(provider, user_keys.as_slice(), Some(&secret))
        .unlocked_keys
        .into()
}
