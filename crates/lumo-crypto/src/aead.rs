//! AES-256-GCM as used throughout Lumo (`@protontech/crypto/subtle/aesGcm.ts`).
//!
//! Wire format: `iv (12 bytes) || ciphertext || tag (16 bytes)`, usually base64-encoded.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use proton_crypto_subtle::aead::{AesGcmCiphertext, AesGcmKey};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

pub const KEY_LEN: usize = 32;
const IV_LEN: usize = 12;
const TAG_LEN: usize = 16;

/// Imports a 256-bit key, preserving Lumo's key-length error.
pub fn key_from_bytes(bytes: &[u8]) -> Result<AesGcmKey> {
    AesGcmKey::from_bytes(bytes).map_err(|_| Error::KeyLength(bytes.len()))
}

/// Imports a base64-encoded 256-bit key.
pub fn key_from_base64(encoded: &str) -> Result<AesGcmKey> {
    key_from_bytes(&BASE64.decode(encoded)?)
}

/// Exports the key bytes as base64.
pub fn key_to_base64(key: &AesGcmKey) -> String {
    BASE64.encode(key.as_bytes())
}

/// Encrypts with associated data and encodes `iv || ciphertext || tag`.
pub fn encrypt(key: &AesGcmKey, plaintext: &[u8], ad: &str) -> Result<Vec<u8>> {
    Ok(key
        .encrypt(plaintext, Some(ad))
        .map_err(|_| Error::Encrypt)?
        .encode())
}

/// Decrypts an encoded payload, requiring matching associated data.
pub fn decrypt(key: &AesGcmKey, data: &[u8], ad: &str) -> Result<Vec<u8>> {
    if data.len() < IV_LEN + TAG_LEN {
        return Err(Error::Truncated);
    }
    let ciphertext =
        AesGcmCiphertext::decode(data).map_err(|_| Error::Decrypt { ad: ad.to_owned() })?;
    key.decrypt(ciphertext, Some(ad))
        .map_err(|_| Error::Decrypt { ad: ad.to_owned() })
}

/// Encrypts and base64-encodes a payload.
pub fn encrypt_to_base64(key: &AesGcmKey, plaintext: &[u8], ad: &str) -> Result<String> {
    Ok(BASE64.encode(encrypt(key, plaintext, ad)?))
}

/// Encrypts text into the current web storage format.
pub fn encrypt_string(key: &AesGcmKey, plaintext: &str, ad: &str) -> Result<EncryptedData> {
    Ok(EncryptedData::Base64(encrypt_to_base64(
        key,
        plaintext.as_bytes(),
        ad,
    )?))
}

/// Decrypts a current or legacy web payload.
pub fn decrypt_data(key: &AesGcmKey, data: &EncryptedData, ad: &str) -> Result<Vec<u8>> {
    decrypt(key, &data.to_bytes()?, ad)
}

/// Decrypts a web payload and validates its UTF-8 encoding.
pub fn decrypt_string(key: &AesGcmKey, data: &EncryptedData, ad: &str) -> Result<String> {
    Ok(String::from_utf8(decrypt_data(key, data, ad)?)?)
}

/// An encrypted payload as stored by the web app (`EncryptedData` in `crypto/encryptedData.ts`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum EncryptedData {
    /// base64(`iv || ciphertext`)
    Base64(String),
    /// Payloads stored before January 2025, with IV and ciphertext base64-encoded separately.
    Legacy { iv: String, data: String },
}

impl EncryptedData {
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        match self {
            Self::Base64(encoded) => Ok(BASE64.decode(encoded)?),
            // The web app concatenates the two base64 strings before decoding; a 12-byte IV encodes to
            // 16 characters without padding, so this is well-formed.
            Self::Legacy { iv, data } => Ok(BASE64.decode(format!("{iv}{data}"))?),
        }
    }
}
