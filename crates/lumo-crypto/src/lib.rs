//! Lumo client cryptography, byte-compatible with the Lumo web app and backend.
//!
//! - [`u2l`]: per-request encryption of chat completions to Lumo.
//! - [`keys`] and [`storage`]: the zero-access key hierarchy and encrypted persistence of spaces,
//!   conversations, messages and attachments.
//! - [`pgp`]: the OpenPGP operations behind both, including Proton signature contexts.
//!
//! Compatibility is checked against vectors produced by the web app's own code; see
//! `tests/web_parity.rs`.

pub mod ad;
pub mod aead;
pub mod error;
pub mod keys;
pub mod pgp;
pub mod storage;
pub mod u2l;

pub use aead::EncryptedData;
pub use error::{Error, Result};
pub use keys::{MasterKey, MasterKeys, SearchIndexDek, SpaceDek, SpaceKey};
pub use proton_crypto_subtle::aead::AesGcmKey;
