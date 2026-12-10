//! Lumo's OpenPGP operations through Proton's shared crypto provider.

use proton_crypto_account::proton_crypto::crypto::{
    AsPublicKeyRef, DataEncoding, Decryptor, DecryptorSync, Encryptor, EncryptorSync,
    PGPProviderSync, UnixTimestamp, VerificationError, VerifiedData,
};

use crate::error::{Error, Result};

/// Encrypts a U2L request key without signing it.
///
/// For U2L only. This does not authenticate the sender. Use [`encrypt_and_sign`]
/// for master-key envelopes and other stored data requiring sender authentication.
pub fn encrypt<P: PGPProviderSync>(
    provider: &P,
    recipient: &P::PublicKey,
    data: &[u8],
) -> Result<Vec<u8>> {
    Ok(provider
        .new_encryptor()
        .with_encryption_key(recipient)
        .encrypt(data)?
        .as_ref()
        .to_vec())
}

/// Encrypts and signs binary data with a critical Proton signature context.
pub fn encrypt_and_sign<P: PGPProviderSync>(
    provider: &P,
    recipient: &P::PublicKey,
    signer: &P::PrivateKey,
    data: &[u8],
    context: &str,
) -> Result<Vec<u8>> {
    let context = provider.new_signing_context(context.to_owned(), true);
    Ok(provider
        .new_encryptor()
        .with_encryption_key(recipient)
        .with_signing_key(signer)
        .with_signing_context(&context)
        .encrypt(data)?
        .as_ref()
        .to_vec())
}

/// Decrypts a U2L request key without verifying a signature.
///
/// For U2L only. Successful decryption does not establish the sender's identity.
/// Use [`decrypt_and_verify`] for master-key envelopes and other stored data
/// requiring sender authentication.
pub fn decrypt<P: PGPProviderSync>(
    provider: &P,
    message: &[u8],
    decryption_keys: &[impl AsRef<P::PrivateKey>],
) -> Result<Vec<u8>> {
    Ok(provider
        .new_decryptor()
        .with_decryption_key_refs(decryption_keys)
        .decrypt(message, DataEncoding::Bytes)?
        .into_vec())
}

/// Decrypts binary data and requires a valid signature in the given context.
///
/// Account user and address keys implement the reference traits, so callers can
/// pass unlocked keys without exporting or parsing private key material again.
pub fn decrypt_and_verify<P: PGPProviderSync>(
    provider: &P,
    message: &[u8],
    decryption_keys: &[impl AsRef<P::PrivateKey>],
    verification_keys: &[impl AsPublicKeyRef<P::PublicKey>],
    context: &str,
) -> Result<Vec<u8>> {
    let verification_context =
        provider.new_verification_context(context.to_owned(), true, UnixTimestamp::default());
    let decrypted = provider
        .new_decryptor()
        .with_decryption_key_refs(decryption_keys)
        .with_verification_key_refs(verification_keys)
        .with_verification_context(&verification_context)
        .decrypt(message, DataEncoding::Bytes)?;
    match decrypted.try_into_verified_vec() {
        Ok(bytes) => Ok(bytes),
        Err(source @ VerificationError::BadContext(..)) => Err(Error::SignatureContext {
            expected: context.to_owned(),
            source,
        }),
        Err(
            error @ (VerificationError::NotSigned(_)
            | VerificationError::NoVerifier(_)
            | VerificationError::Failed(..)),
        ) => Err(Error::BadSignature(error)),
        Err(VerificationError::RuntimeError(error)) => Err(Error::Pgp(error)),
    }
}
