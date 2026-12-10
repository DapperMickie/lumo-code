use proton_crypto_account::proton_crypto::crypto::VerificationError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid base64: {0}")]
    Base64(#[from] base64::DecodeError),

    #[error("invalid key length: expected 32 bytes, got {0}")]
    KeyLength(usize),

    #[error("AES-GCM decryption failed: wrong key or associated data ({ad})")]
    Decrypt { ad: String },

    #[error("AES-GCM encryption failed")]
    Encrypt,

    #[error("ciphertext is too short to contain an IV and tag")]
    Truncated,

    #[error("AES-KW unwrap failed: key was not wrapped with this master key")]
    Unwrap,

    #[error("no master key could unwrap this key")]
    NoMasterKey,

    #[error("invalid JSON payload: {0}")]
    Json(#[from] serde_json::Error),

    #[error("invalid MessagePack payload: {0}")]
    MsgPack(String),

    #[error("payload is not valid UTF-8")]
    Utf8(#[from] std::string::FromUtf8Error),

    #[error("invalid payload: {0}")]
    Invalid(String),

    #[error("OpenPGP error: {0}")]
    Pgp(#[from] proton_crypto_account::proton_crypto::CryptoError),

    #[error("account key selection failed: {0}")]
    KeySelection(#[from] proton_crypto_account::errors::KeySelectionError),

    #[error("OpenPGP key has no usable {0} key")]
    NoUsableKey(&'static str),

    #[error("OpenPGP signature verification failed: {0}")]
    BadSignature(#[source] VerificationError),

    #[error("signature does not carry the required context {expected:?}: {source}")]
    SignatureContext {
        expected: String,
        #[source]
        source: VerificationError,
    },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
