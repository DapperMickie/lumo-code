use crate::transport::TransportError;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("{path} answered {status}")]
    Status { path: String, status: u16 },
    #[error("{path} returned an unexpected body: {source}")]
    Decode {
        path: String,
        source: serde_json::Error,
    },
    #[error("the key secret opened none of the user keys")]
    NoUserKey,
    #[error("Lumo is not available for this account, eligibility {0}")]
    Ineligible(i64),
    #[error("the account has no Lumo master key")]
    NoMasterKey,
    #[error("no master key envelope could be opened: {0}")]
    MasterKeyUndecryptable(String),
    #[error("could not create a master key: {0}")]
    MintFailed(String),
    #[error(transparent)]
    Crypto(#[from] lumo_crypto::Error),
}
