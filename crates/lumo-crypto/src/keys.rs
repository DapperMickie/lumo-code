//! Lumo's zero-access key hierarchy (`crypto/index.ts`, `util/lumoBootstrap.ts`):
//!
//! ```text
//! Proton user key ──OpenPGP (context "lumo.aes.key")──▶ master key (AES-KW)
//! master key ──AES-KW──▶ space key ──HKDF-SHA256 ("dek.space.lumo")──▶ space DEK (AES-GCM)
//! ```

use aes_kw::KekAes256;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use proton_crypto_subtle::aead::AesGcmKey;
use proton_crypto_subtle::hkdf;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::aead::{self, EncryptedData, KEY_LEN};
use crate::error::{Error, Result};
use crate::pgp;
use proton_crypto_account::keys::{UnlockedUserKeys, UserKeySelector};
use proton_crypto_account::proton_crypto::crypto::{AsPublicKeyRef, PGPProviderSync};
use proton_crypto_account::proton_crypto::generate_secure_random_bytes;

const SPACE_KEY_DERIVATION_SALT: &str = "Xd6V94/+5BmLAfc67xIBZcjsBPimm9/j02kHPI7Vsuc=";
const SPACE_DEK_CONTEXT: &str = "dek.space.lumo";
const SEARCH_INDEX_KEY_DERIVATION_SALT: &str = "pct0RupKjBBJ/mTxU0XxJQnA+jfcvkn9IFcnB/FNdLA=";
const SEARCH_INDEX_DEK_CONTEXT: &str = "dek.search_index.lumo";

pub const MASTER_KEY_SIGNATURE_CONTEXT: &str = "lumo.aes.key";

/// Raw key material wrapped by a master key and used only for derivation.
///
/// A space key cannot be used directly for AES-GCM encryption:
/// ```compile_fail
/// use lumo_crypto::{aead, SpaceKey};
/// let key = SpaceKey::generate();
/// aead::encrypt(&key, b"message", "context");
/// ```
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct SpaceKey([u8; KEY_LEN]);

impl SpaceKey {
    pub fn generate() -> Self {
        Self(generate_secure_random_bytes())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Ok(Self(
            bytes
                .try_into()
                .map_err(|_| Error::KeyLength(bytes.len()))?,
        ))
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// Data encryption key for everything stored in a space (`deriveDataEncryptionKey`).
    pub fn space_dek(&self) -> SpaceDek {
        SpaceDek(hkdf_aes_key(
            self,
            SPACE_KEY_DERIVATION_SALT,
            SPACE_DEK_CONTEXT,
        ))
    }

    /// Data encryption key for the local search index (`deriveSearchIndexDek`).
    pub fn search_index_dek(&self) -> SearchIndexDek {
        SearchIndexDek(hkdf_aes_key(
            self,
            SEARCH_INDEX_KEY_DERIVATION_SALT,
            SEARCH_INDEX_DEK_CONTEXT,
        ))
    }
}

impl std::fmt::Debug for SpaceKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SpaceKey(<redacted>)")
    }
}

/// Derived key for encrypted space content.
///
/// Search-index keys cannot be passed to space storage:
/// ```compile_fail
/// use lumo_crypto::{storage, SpaceKey};
/// fn wrong_key(serialized: &storage::SerializedConversation) {
///     let key = SpaceKey::generate().search_index_dek();
///     storage::deserialize_conversation(serialized, &key);
/// }
/// ```
pub struct SpaceDek(AesGcmKey);

impl SpaceDek {
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// Encrypts with associated data, returning `iv || ciphertext || tag`.
    pub fn encrypt(&self, plaintext: &[u8], ad: &str) -> Result<Vec<u8>> {
        aead::encrypt(&self.0, plaintext, ad)
    }

    /// Decrypts an encoded payload, requiring matching associated data.
    pub fn decrypt(&self, ciphertext: &[u8], ad: &str) -> Result<Vec<u8>> {
        aead::decrypt(&self.0, ciphertext, ad)
    }

    /// Encrypts and base64-encodes a payload for web storage.
    pub fn encrypt_to_base64(&self, plaintext: &[u8], ad: &str) -> Result<String> {
        aead::encrypt_to_base64(&self.0, plaintext, ad)
    }

    /// Encrypts text into the current web storage format.
    pub fn encrypt_string(&self, plaintext: &str, ad: &str) -> Result<EncryptedData> {
        aead::encrypt_string(&self.0, plaintext, ad)
    }

    /// Decrypts a current or legacy web payload.
    pub fn decrypt_data(&self, data: &EncryptedData, ad: &str) -> Result<Vec<u8>> {
        aead::decrypt_data(&self.0, data, ad)
    }

    /// Decrypts a web payload and validates its UTF-8 encoding.
    pub fn decrypt_string(&self, data: &EncryptedData, ad: &str) -> Result<String> {
        aead::decrypt_string(&self.0, data, ad)
    }
}

/// Derived key for the local search index, separate from space content.
pub struct SearchIndexDek(AesGcmKey);

impl SearchIndexDek {
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// Encrypts with associated data, returning `iv || ciphertext || tag`.
    pub fn encrypt(&self, plaintext: &[u8], ad: &str) -> Result<Vec<u8>> {
        aead::encrypt(&self.0, plaintext, ad)
    }

    /// Decrypts an encoded payload, requiring matching associated data.
    pub fn decrypt(&self, ciphertext: &[u8], ad: &str) -> Result<Vec<u8>> {
        aead::decrypt(&self.0, ciphertext, ad)
    }
}

/// Account-wide AES-KW key that wraps space keys. Stored on the server inside an OpenPGP envelope.
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct MasterKey([u8; KEY_LEN]);

impl MasterKey {
    pub fn generate() -> Self {
        Self(generate_secure_random_bytes())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let bytes: [u8; KEY_LEN] = bytes
            .try_into()
            .map_err(|_| Error::KeyLength(bytes.len()))?;
        Ok(Self(bytes))
    }

    pub fn from_base64(encoded: &str) -> Result<Self> {
        Self::from_bytes(&BASE64.decode(encoded)?)
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    pub fn wrap(&self, key: &SpaceKey) -> Vec<u8> {
        self.wrap_bytes(key.as_bytes())
    }

    pub fn unwrap(&self, wrapped: &[u8]) -> Result<SpaceKey> {
        SpaceKey::from_bytes(self.unwrap_bytes(wrapped)?.as_ref())
    }

    // Settings keys are used directly for AES-GCM, without space-key derivation.
    pub(crate) fn wrap_settings_key(&self, key: &AesGcmKey) -> Vec<u8> {
        self.wrap_bytes(key.as_bytes())
    }

    fn wrap_bytes(&self, bytes: &[u8]) -> Vec<u8> {
        let mut out = [0u8; KEY_LEN + 8];
        KekAes256::from(self.0)
            .wrap(bytes, &mut out)
            .expect("output buffer is sized for a 256-bit key");
        out.to_vec()
    }

    fn unwrap_bytes(&self, wrapped: &[u8]) -> Result<Zeroizing<[u8; KEY_LEN]>> {
        if wrapped.len() != KEY_LEN + 8 {
            return Err(Error::Unwrap);
        }
        let mut out = Zeroizing::new([0u8; KEY_LEN]);
        KekAes256::from(self.0)
            .unwrap(wrapped, out.as_mut())
            .map_err(|_| Error::Unwrap)?;
        Ok(out)
    }

    /// Decrypts a server-side master key envelope with the user's keys, requiring a valid signature
    /// from one of them in the `lumo.aes.key` context (`decryptMasterKeyEnvelope`).
    pub fn open_envelope<P: PGPProviderSync>(
        provider: &P,
        envelope_b64: &str,
        user_keys: &UnlockedUserKeys<P>,
    ) -> Result<Self> {
        let selector = user_keys.selector();
        Self::open_envelope_with(
            provider,
            envelope_b64,
            selector.for_decryption(),
            selector.for_signature_verification(),
        )
    }

    /// Opens an envelope with separate decryption and verification keys.
    /// Envelopes made before June 2025 can use address keys for either operation.
    pub fn open_envelope_with<P: PGPProviderSync>(
        provider: &P,
        envelope_b64: &str,
        decryption_keys: &[impl AsRef<P::PrivateKey>],
        verification_keys: &[impl AsPublicKeyRef<P::PublicKey>],
    ) -> Result<Self> {
        let envelope = BASE64.decode(envelope_b64)?;
        let bytes = zeroize::Zeroizing::new(pgp::decrypt_and_verify(
            provider,
            &envelope,
            decryption_keys,
            verification_keys,
            MASTER_KEY_SIGNATURE_CONTEXT,
        )?);
        Self::from_bytes(&bytes)
    }

    /// Produces an envelope using Account's primary encryption and signing keys.
    pub fn seal_envelope<P: PGPProviderSync>(
        &self,
        provider: &P,
        user_keys: &UserKeySelector<'_, P>,
    ) -> Result<String> {
        let envelope = pgp::encrypt_and_sign(
            provider,
            user_keys.for_encryption()?,
            user_keys.for_signing()?,
            &self.0,
            MASTER_KEY_SIGNATURE_CONTEXT,
        )?;
        Ok(BASE64.encode(envelope))
    }
}

impl std::fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MasterKey(<redacted>)")
    }
}

/// The primary master key plus legacy keys that may still wrap older spaces.
#[derive(Clone, Debug)]
pub struct MasterKeys {
    pub primary: MasterKey,
    pub legacy: Vec<MasterKey>,
}

impl MasterKeys {
    pub fn new(primary: MasterKey) -> Self {
        Self {
            primary,
            legacy: Vec::new(),
        }
    }

    /// Returns the unwrapped key and whether the primary master key was used
    /// (`unwrapAesKeyWithMasterKeys`); `false` means the space needs re-wrapping.
    pub fn unwrap(&self, wrapped: &[u8]) -> Result<(SpaceKey, bool)> {
        let (bytes, used_primary) = self.unwrap_bytes(wrapped)?;
        Ok((SpaceKey::from_bytes(bytes.as_ref())?, used_primary))
    }

    pub(crate) fn unwrap_settings_key(&self, wrapped: &[u8]) -> Result<(AesGcmKey, bool)> {
        let (bytes, used_primary) = self.unwrap_bytes(wrapped)?;
        Ok((aead::key_from_bytes(bytes.as_ref())?, used_primary))
    }

    fn unwrap_bytes(&self, wrapped: &[u8]) -> Result<(Zeroizing<[u8; KEY_LEN]>, bool)> {
        if let Ok(key) = self.primary.unwrap_bytes(wrapped) {
            return Ok((key, true));
        }
        self.legacy
            .iter()
            .find_map(|legacy| legacy.unwrap_bytes(wrapped).ok())
            .map(|key| (key, false))
            .ok_or(Error::NoMasterKey)
    }
}

fn hkdf_aes_key(secret: &SpaceKey, salt_b64: &str, info: &str) -> AesGcmKey {
    let salt = BASE64
        .decode(salt_b64)
        .expect("salt constant is valid base64");
    hkdf::derive_aes_gcm_key(secret.as_bytes(), &salt, info.as_bytes())
        .expect("the secret is 32 bytes and HKDF derives a fixed 32-byte key")
}
