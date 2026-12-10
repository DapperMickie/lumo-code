//! User-to-Lumo (U2L) encryption of chat completion requests and responses
//! (`lumo-api-client/core/encryptionParams.ts`, `lumo-infra/crates/lumo-types/src/crypto.rs`).
//!
//! Each request gets a fresh AES-GCM key, sent to the backend OpenPGP-encrypted to Lumo's key in
//! `lumo.request_key`. Turn contents are encrypted under the request AD; streamed chunks come back
//! under the response AD. The request id exists only to build these AD strings.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use proton_crypto_subtle::aead::AesGcmKey;
use uuid::Uuid;

use crate::aead::{self, EncryptedData};
use crate::error::Result;
use crate::pgp;
use proton_crypto_account::proton_crypto::crypto::{DataEncoding, PGPProviderSync};

/// `lumo-prod-2` (F032A1169DDFF8EDA728E59A9A74C3EF61514A2A), as shipped in `lumo-api-client/keys.ts`.
pub const LUMO_PRODUCTION_PUBLIC_KEY: &str = include_str!("lumo-prod-2.pub.asc");

/// Imports the embedded production key through the caller's crypto provider.
pub fn lumo_production_key<P: PGPProviderSync>(provider: &P) -> Result<P::PublicKey> {
    Ok(provider.public_key_import(LUMO_PRODUCTION_PUBLIC_KEY, DataEncoding::Armor)?)
}

pub fn request_ad(request_id: &Uuid) -> String {
    format!("lumo.request.{request_id}.turn")
}

pub fn response_ad(request_id: &Uuid) -> String {
    format!("lumo.response.{request_id}.chunk")
}

pub struct RequestEncryption {
    key: AesGcmKey,
    request_id: Uuid,
    request_ad: String,
    response_ad: String,
}

impl RequestEncryption {
    pub fn generate() -> Self {
        Self::new(AesGcmKey::generate(), Uuid::new_v4())
    }

    pub fn new(key: AesGcmKey, request_id: Uuid) -> Self {
        Self {
            request_ad: request_ad(&request_id),
            response_ad: response_ad(&request_id),
            key,
            request_id,
        }
    }

    pub fn request_id(&self) -> Uuid {
        self.request_id
    }

    /// The `lumo.request_key` field: the request key, OpenPGP-encrypted to Lumo and base64-encoded.
    pub fn encrypted_request_key<P: PGPProviderSync>(
        &self,
        provider: &P,
        lumo_key: &P::PublicKey,
    ) -> Result<String> {
        Ok(BASE64.encode(pgp::encrypt(provider, lumo_key, self.key.as_bytes())?))
    }

    pub fn encrypt_turn(&self, content: &str) -> Result<String> {
        self.encrypt_bytes(content.as_bytes())
    }

    pub fn encrypt_bytes(&self, bytes: &[u8]) -> Result<String> {
        aead::encrypt_to_base64(&self.key, bytes, &self.request_ad)
    }

    pub fn decrypt_chunk(&self, encrypted_b64: &str) -> Result<String> {
        Ok(String::from_utf8(self.decrypt_chunk_bytes(encrypted_b64)?)?)
    }

    pub fn decrypt_chunk_bytes(&self, encrypted_b64: &str) -> Result<Vec<u8>> {
        aead::decrypt_data(
            &self.key,
            &EncryptedData::Base64(encrypted_b64.to_owned()),
            &self.response_ad,
        )
    }
}
