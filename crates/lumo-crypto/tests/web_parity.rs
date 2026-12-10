//! Checks lumo-crypto against vectors produced by the Lumo web app's own code
//! (`tests/vectors/web.json`).

use std::sync::LazyLock;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use lumo_crypto::pgp;
use lumo_crypto::storage::{
    self, BlockKind, Role, SerializedAttachment, SerializedConversation, SerializedMessage,
    SerializedSpace, Status,
};
use lumo_crypto::u2l::{self, RequestEncryption};
use lumo_crypto::{
    AesGcmKey, EncryptedData, Error, MasterKey, MasterKeys, SpaceDek, SpaceKey, aead, keys,
};
use proton_crypto_account::keys::{
    AddressKeys, ArmoredPrivateKey, KeyFlag, KeyId, LocalAddressKey, LockedKey,
    UnlockedAddressKeys, UnlockedUserKeys, UserKeys,
};
use proton_crypto_account::proton_crypto::{
    ProtonPGP,
    crypto::{
        AccessKeyInfo, DataEncoding, Encryptor, EncryptorSync, KeyGeneratorAlgorithm,
        PGPProviderSync, VerificationError,
    },
};
use proton_crypto_account::salts::KeySecret;
use serde::de::DeserializeOwned;
use serde_json::Value;
use uuid::Uuid;

// Disposable private keys matching the web-generated ciphertext fixtures.
// Public test material only; never use these keys for real accounts or requests.
const USER_PRIVATE_KEY: &str = r#"-----BEGIN PGP PRIVATE KEY BLOCK-----

xYYEarkE6RYJKwYBBAHaRw8BAQdAfVBtazHbmAGQ4B84NgAP4XzHXhoesnEV
tsptLzgOZh3+CQMI9HblCvZsrOxg6DIvUfuUBpBzDISPHe/KYErJYBGCsueW
tmpWNzD/WvDCE3cdw562IfvUtFJ1dFKSLJ3uLyNZ+Tnj9x6S9FPjQRs/t6No
Us0aVGVzdCBVc2VyIDx0ZXN0QHByb3Rvbi5tZT7CwBEEExYKAIMFgmq5BOkD
CwkHCRCV4xboH2XOnUUUAAAAAAAcACBzYWx0QG5vdGF0aW9ucy5vcGVucGdw
anMub3JnqL5EXMWno/aIWB4NY+mWNN/Q6xOlN/BaJhh1JDAUczEDFQoIBBYA
AgECGQECmwMCHgEWIQTj++N4y/2v4+UHvaOV4xboH2XOnQAAKZEBAKy6YmlW
tHIGbCAqB8JBdTSMo6FQBzLK/6f9Ekvwa47MAP0RS0zVygFLv4khl8XBkBm1
IwjLHM/XJ9F7B+pY3fDODceLBGq5BOkSCisGAQQBl1UBBQEBB0BvmQXRFVTz
RcA+xUfATH8mV2KRK30LNbdXcngNglzSWgMBCAf+CQMIfrVJ6HS6CiJgNg6g
bhYKX6O1HP2h8crEiI+XgoW60J0g474DPTi/FWT+QKA/sii5qXMw39ul87Om
3ehmdp6H8N339xi7znEpfjcC2s66TMK+BBgWCgBwBYJquQTpCRCV4xboH2XO
nUUUAAAAAAAcACBzYWx0QG5vdGF0aW9ucy5vcGVucGdwanMub3JnkqhhNeyl
fkycxnPcdoKMBpA7u3Jzc5zLXBH3Hh1e8KQCmwwWIQTj++N4y/2v4+UHvaOV
4xboH2XOnQAAKwgA/jJslfCa8LN9W+jkY1d+s6xv85S142ZuFg/xUyVPdDl2
AP9hnbN+mTTkUSwHgl/h/FdTN1AgcrXj3N4nej/rXSfUCQ==
=1uhq
-----END PGP PRIVATE KEY BLOCK-----
"#;

const LUMO_TEST_PRIVATE_KEY: &str = r#"-----BEGIN PGP PRIVATE KEY BLOCK-----

xVgEarkE6RYJKwYBBAHaRw8BAQdAnUog4sAnJQ9at1tflKKv6sijJdF7/smK
sKh25Ibt+ZwAAQDcoHEcWKSsuRO+s5g+c3pLND9JH6Ok2L7lpCVavaza3RDd
zR9MdW1vIHRlc3QgPGx1bW8tdGVzdEBwcm90b24ubWU+wsARBBMWCgCDBYJq
uQTpAwsJBwkQ1s6bRpi99t1FFAAAAAAAHAAgc2FsdEBub3RhdGlvbnMub3Bl
bnBncGpzLm9yZ+Mo02zGkYj0bNIaKHvTysl4JE0+qMgZc+0tuG2BeiiKAxUK
CAQWAAIBAhkBApsDAh4BFiEE9G6t0cQQHWkBW+TS1s6bRpi99t0AAI09AQDu
ThpEIGUiosR7DbUO3uO0yLiy6ruUEMANnXBKvWY7kgEAk4ogbSLIhNtyPE48
Y/KVjAJ/BU9JGuXVZP89uTuKygHHXQRquQTpEgorBgEEAZdVAQUBAQdAZdkG
7Y+3CxiBuXYwWu2CjuqgKTX0HoiSPhMbWBjSK2ADAQgHAAD/XC4fl5wbqC/8
HGbPruVRr20miyTYQozO/Pq6z9X9ASgR3cK+BBgWCgBwBYJquQTpCRDWzptG
mL323UUUAAAAAAAcACBzYWx0QG5vdGF0aW9ucy5vcGVucGdwanMub3JncGS1
2+u6sPXrKlsPdHCaGT7bJ7oMGZsC5H8vl4Ukn5cCmwwWIQT0bq3RxBAdaQFb
5NLWzptGmL323QAAe0kBALBMXxPJB3BNkqPFOvbIn2s3nw8vOkQ/rba4Y6KF
5eMBAP4qKUXSrDRPO3TKWNjlZHsMbEB/XQ1RrMlJK7Nb2Fi0Dw==
=GJV9
-----END PGP PRIVATE KEY BLOCK-----
"#;

static WEB: LazyLock<Value> = LazyLock::new(|| {
    let mut web: Value =
        serde_json::from_str(include_str!("vectors/web.json")).expect("web.json is valid JSON");
    // The JSON keeps empty placeholders; supply matching keys from the test constants.
    web["masterKeyEnvelope"]["userPrivateKey"] = USER_PRIVATE_KEY.into();
    web["u2l"]["lumoTestPrivateKey"] = LUMO_TEST_PRIVATE_KEY.into();
    web
});

fn field<T: DeserializeOwned>(path: &str) -> T {
    let value = WEB
        .pointer(path)
        .unwrap_or_else(|| panic!("missing vector {path}"));
    serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("bad vector {path}: {e}"))
}

fn hex_key(path: &str) -> Vec<u8> {
    let hex: String = field(path);
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn master_key() -> MasterKey {
    MasterKey::from_bytes(&hex_key("/keys/masterKey")).unwrap()
}

fn legacy_master_key() -> MasterKey {
    MasterKey::from_bytes(&hex_key("/keys/legacyMasterKey")).unwrap()
}

fn space_key() -> SpaceKey {
    SpaceKey::from_bytes(&hex_key("/keys/spaceKey")).unwrap()
}

// The standalone AES vectors reuse these bytes as an AES key, without HKDF.
fn aes_test_key() -> AesGcmKey {
    AesGcmKey::from_bytes(&hex_key("/keys/spaceKey")).unwrap()
}

fn space_dek() -> SpaceDek {
    space_key().space_dek()
}

fn locked_user_key() -> LockedKey {
    LockedKey {
        id: KeyId::from("alice-user-key"),
        version: 3,
        private_key: ArmoredPrivateKey::from(USER_PRIVATE_KEY),
        token: None,
        signature: None,
        activation: None,
        primary: true,
        active: true,
        flags: None,
        recovery_secret: None,
        recovery_secret_signature: None,
        address_forwarding_id: None,
    }
}

fn user_keys<P: PGPProviderSync>(provider: &P) -> UnlockedUserKeys<P> {
    let secret =
        KeySecret::new(field::<String>("/masterKeyEnvelope/userKeyPassphrase").into_bytes());
    let result = UserKeys::new(vec![locked_user_key()]).unlock(provider, &secret);
    assert!(result.failed.is_empty(), "{:?}", result.failed);
    result.unlocked_keys.into()
}

fn address_keys<P: PGPProviderSync>(
    provider: &P,
    keys: AddressKeys,
    user: &UnlockedUserKeys<P>,
    secret: Option<&KeySecret>,
) -> UnlockedAddressKeys<P> {
    let result = keys.unlock(provider, user.as_slice(), secret);
    assert!(result.failed.is_empty(), "{:?}", result.failed);
    result.unlocked_keys.into()
}

fn lumo_test_key<P: PGPProviderSync>(provider: &P) -> P::PrivateKey {
    provider
        .private_key_import_unlocked(LUMO_TEST_PRIVATE_KEY, DataEncoding::Armor)
        .unwrap()
}

#[test]
fn hkdf_derivations_match_webcrypto() {
    assert_eq!(
        space_key().space_dek().as_bytes().to_vec(),
        hex_key("/hkdf/spaceDek")
    );
    assert_eq!(
        space_key().search_index_dek().as_bytes().to_vec(),
        hex_key("/hkdf/searchIndexDek")
    );
    let ciphertext: EncryptedData = field("/hkdf/spaceDekCiphertext");
    assert_eq!(
        space_dek().decrypt_string(&ciphertext, "dek-ad").unwrap(),
        "dek check"
    );
}

#[test]
fn aes_gcm_decrypts_web_ciphertexts() {
    let vectors: Vec<Value> = field("/aesGcm");
    for vector in vectors {
        let ciphertext: EncryptedData =
            serde_json::from_value(vector["ciphertext"].clone()).unwrap();
        let ad = vector["ad"].as_str().unwrap_or("");
        assert_eq!(
            aead::decrypt_string(&aes_test_key(), &ciphertext, ad).unwrap(),
            vector["plaintext"].as_str().unwrap()
        );
        assert!(matches!(
            aead::decrypt_string(&aes_test_key(), &ciphertext, "wrong-ad"),
            Err(Error::Decrypt { .. })
        ));
    }

    let legacy: EncryptedData = field("/legacyAesGcm/ciphertext");
    assert!(matches!(legacy, EncryptedData::Legacy { .. }));
    assert_eq!(
        aead::decrypt_string(&aes_test_key(), &legacy, "legacy-ad").unwrap(),
        "legacy payload"
    );
}

#[test]
fn aes_kw_is_byte_identical() {
    let expected: String = field("/aesKw/wrappedSpaceKey");
    assert_eq!(BASE64.encode(master_key().wrap(&space_key())), expected);
    assert_eq!(
        master_key()
            .unwrap(&BASE64.decode(&expected).unwrap())
            .unwrap()
            .as_bytes(),
        space_key().as_bytes()
    );
    assert!(matches!(
        legacy_master_key().unwrap(&BASE64.decode(&expected).unwrap()),
        Err(Error::Unwrap)
    ));
}

#[test]
fn deserializes_web_spaces() {
    let spaces: Vec<SerializedSpace> = field("/spaces");
    let keys = MasterKeys::new(master_key());

    let simple = storage::deserialize_space(&spaces[0], &keys)
        .unwrap()
        .unwrap();
    assert_eq!(simple.space.space_key.as_bytes(), space_key().as_bytes());
    assert_eq!(simple.space.private.is_project, Some(false));
    assert!(!simple.needs_master_key_migration);

    let project = storage::deserialize_space(&spaces[1], &keys)
        .unwrap()
        .unwrap()
        .space
        .private;
    assert_eq!(project.is_project, Some(true));
    assert_eq!(project.project_name.as_deref(), Some("lumo-code"));
    assert_eq!(project.project_instructions.as_deref(), Some("Use Rust."));
    assert_eq!(project.linked_drive_folder.unwrap().folder_path, "/src");

    let legacy: SerializedSpace = field("/legacySpace");
    assert!(matches!(
        storage::deserialize_space(&legacy, &keys),
        Err(Error::NoMasterKey)
    ));
    let with_legacy = MasterKeys {
        primary: master_key(),
        legacy: vec![legacy_master_key()],
    };
    assert!(
        storage::deserialize_space(&legacy, &with_legacy)
            .unwrap()
            .unwrap()
            .needs_master_key_migration
    );
}

#[test]
fn deserializes_web_conversations() {
    let conversations: Vec<SerializedConversation> = field("/conversations");
    let first = storage::deserialize_conversation(&conversations[0], &space_dek()).unwrap();
    assert_eq!(first.private.title, "Fix the flaky test");
    assert_eq!(first.private.agent_id, None);

    let second = storage::deserialize_conversation(&conversations[1], &space_dek()).unwrap();
    assert_eq!(second.private.title, "Ünïcödé title 🚀");
    assert_eq!(
        second.private.agent_id.as_deref(),
        Some("proton-data-analyst")
    );
    assert_eq!(second.starred, Some(true));

    let mut moved = conversations[0].clone();
    moved.space_id = "another-space".into();
    assert!(storage::deserialize_conversation(&moved, &space_dek()).is_err());
}

#[test]
fn deserializes_web_messages() {
    let messages: Vec<SerializedMessage> = field("/messages");
    let dek = space_dek();

    let user = storage::deserialize_message(&messages[0], &dek).unwrap();
    assert_eq!(user.role, Role::User);
    assert_eq!(
        user.private.content.as_deref(),
        Some("Why does `cargo test` hang?")
    );
    assert_eq!(
        user.private.context, None,
        "context is stripped before encryption"
    );

    let assistant = storage::deserialize_message(&messages[1], &dek).unwrap();
    assert_eq!(assistant.parent_id.as_deref(), Some(user.id.as_str()));
    assert_eq!(assistant.status, Some(Status::Succeeded));
    assert_eq!(assistant.private.model_id.as_deref(), Some("lumo-max"));
    let blocks = assistant.private.blocks.unwrap();
    assert_eq!(
        blocks.iter().map(|b| b.kind).collect::<Vec<_>>(),
        [BlockKind::Text, BlockKind::ToolCall, BlockKind::ToolResult]
    );
    assert_eq!(blocks[2].tool_call_id.as_deref(), Some("call_1"));

    assert!(messages[2].encrypted.is_none());
    let placeholder = storage::deserialize_message(&messages[2], &dek).unwrap();
    assert_eq!(placeholder.placeholder, Some(true));
    assert_eq!(placeholder.private, Default::default());

    for tamper in [
        |m: &mut SerializedMessage| m.role = Role::System,
        |m: &mut SerializedMessage| m.parent_id = None,
        |m: &mut SerializedMessage| m.conversation_id = "other".into(),
    ] {
        let mut tampered = messages[1].clone();
        tamper(&mut tampered);
        assert!(storage::deserialize_message(&tampered, &dek).is_err());
    }
}

#[test]
fn deserializes_web_attachments() {
    let attachments: Vec<SerializedAttachment> = field("/attachments");
    let attachment = storage::deserialize_attachment(&attachments[0], &space_dek())
        .unwrap()
        .unwrap();
    assert_eq!(attachment.filename.as_deref(), Some("change.diff"));
    assert_eq!(
        attachment.data.as_deref(),
        Some([0u8, 1, 2, 254, 255].as_slice())
    );
    assert_eq!(attachment.markdown.as_deref(), Some("```diff\n+hello\n```"));
    assert_eq!(attachment.mime_type.as_deref(), Some("text/x-diff"));
    assert_eq!(attachment.raw_bytes, Some(5));
    assert_eq!(attachment.token_count, Some(7));
    assert_eq!(attachment.role.as_deref(), Some("assistant"));
}

#[test]
fn deserializes_web_user_settings() {
    let expected: Value = field("/userSettings/plaintext");
    let keys = MasterKeys {
        primary: master_key(),
        legacy: vec![legacy_master_key()],
    };

    let (settings, needs_migration) =
        storage::deserialize_user_settings(&field::<String>("/userSettings/encrypted"), &keys)
            .unwrap();
    assert_eq!(settings, expected);
    assert!(!needs_migration);

    let (settings, needs_migration) = storage::deserialize_user_settings(
        &field::<String>("/userSettings/legacyEncrypted"),
        &keys,
    )
    .unwrap();
    assert_eq!(settings, expected);
    assert!(needs_migration);
}

#[test]
fn u2l_matches_web_client() {
    let provider = ProtonPGP::new_sync();
    let request_id: Uuid = field("/u2l/requestId");
    assert_eq!(
        u2l::request_ad(&request_id),
        field::<String>("/u2l/requestAd")
    );
    assert_eq!(
        u2l::response_ad(&request_id),
        field::<String>("/u2l/responseAd")
    );

    let key = AesGcmKey::from_bytes(&hex_key("/u2l/requestKey")).unwrap();
    let request =
        RequestEncryption::new(AesGcmKey::from_bytes(key.as_bytes()).unwrap(), request_id);

    for turn in field::<Vec<Value>>("/u2l/requestTurns") {
        let ciphertext = EncryptedData::Base64(turn["ciphertext"].as_str().unwrap().into());
        assert_eq!(
            aead::decrypt_string(&key, &ciphertext, &u2l::request_ad(&request_id)).unwrap(),
            turn["plaintext"].as_str().unwrap()
        );
    }
    for chunk in field::<Vec<Value>>("/u2l/responseChunks") {
        assert_eq!(
            request
                .decrypt_chunk(chunk["ciphertext"].as_str().unwrap())
                .unwrap(),
            chunk["plaintext"].as_str().unwrap()
        );
    }

    let encrypted_request_key = BASE64
        .decode(field::<String>("/u2l/encryptedRequestKey"))
        .unwrap();
    assert_eq!(
        pgp::decrypt(
            &provider,
            &encrypted_request_key,
            &[lumo_test_key(&provider)]
        )
        .unwrap(),
        key.as_bytes()
    );
}

#[test]
fn embedded_lumo_key_matches_web_client() {
    let provider = ProtonPGP::new_sync();
    let web_key: String = field("/lumoProductionPublicKey");
    assert_eq!(u2l::LUMO_PRODUCTION_PUBLIC_KEY.trim(), web_key.trim());
    let key = u2l::lumo_production_key(&provider).unwrap();
    assert!(
        key.key_fingerprint()
            .to_string()
            .eq_ignore_ascii_case("F032A1169DDFF8EDA728E59A9A74C3EF61514A2A")
    );
    RequestEncryption::generate()
        .encrypted_request_key(&provider, &key)
        .unwrap();
}

#[test]
fn opens_web_master_key_envelopes() {
    let provider = ProtonPGP::new_sync();
    let user = user_keys(&provider);
    let envelope: String = field("/masterKeyEnvelope/envelope");
    assert_eq!(
        MasterKey::open_envelope(&provider, &envelope, &user).unwrap(),
        master_key()
    );

    let wrong_context: String = field("/masterKeyEnvelope/wrongContextEnvelope");
    assert!(matches!(
        MasterKey::open_envelope(&provider, &wrong_context, &user),
        Err(Error::SignatureContext {
            source: VerificationError::BadContext(..),
            ..
        })
    ));

    let unsigned: String = field("/masterKeyEnvelope/unsignedEnvelope");
    let error = MasterKey::open_envelope(&provider, &unsigned, &user).unwrap_err();
    assert!(std::error::Error::source(&error).is_some());
    assert!(matches!(
        error,
        Error::BadSignature(VerificationError::NotSigned(_))
    ));
}

#[test]
fn rust_round_trips() {
    let provider = ProtonPGP::new_sync();
    let user = user_keys(&provider);
    let sealed = master_key()
        .seal_envelope(&provider, &user.selector())
        .unwrap();
    assert_eq!(
        MasterKey::open_envelope(&provider, &sealed, &user).unwrap(),
        master_key()
    );

    let request = RequestEncryption::generate();
    let encrypted = BASE64
        .decode(
            request
                .encrypted_request_key(
                    &provider,
                    &provider
                        .private_key_to_public_key(&lumo_test_key(&provider))
                        .unwrap(),
                )
                .unwrap(),
        )
        .unwrap();
    assert_eq!(
        pgp::decrypt(&provider, &encrypted, &[lumo_test_key(&provider)])
            .unwrap()
            .len(),
        32
    );

    let messages: Vec<SerializedMessage> = field("/messages");
    let dek = space_dek();
    let mut message = storage::deserialize_message(&messages[1], &dek).unwrap();
    message
        .private
        .extra
        .insert("trace".into(), serde_json::json!({ "seq": 1 }));
    let reread =
        storage::deserialize_message(&storage::serialize_message(&message, &dek).unwrap(), &dek)
            .unwrap();
    assert_eq!(
        reread, message,
        "unknown private fields survive a round-trip"
    );
}

#[test]
fn master_envelopes_reject_a_signature_from_another_key() {
    let provider = ProtonPGP::new_sync();
    let user = user_keys(&provider);
    let stranger = provider
        .private_key_to_public_key(&lumo_test_key(&provider))
        .unwrap();
    let envelope: String = field("/masterKeyEnvelope/envelope");
    assert!(matches!(
        MasterKey::open_envelope_with(&provider, &envelope, user.as_slice(), &[stranger]),
        Err(Error::BadSignature(VerificationError::NoVerifier(_)))
    ));
}

#[test]
fn master_envelopes_use_remaining_keys_after_a_partial_unlock_failure() {
    let provider = ProtonPGP::new_sync();
    let mut broken = locked_user_key();
    broken.id = KeyId::from("broken-key");
    broken.private_key = ArmoredPrivateKey::from("invalid key");
    let secret =
        KeySecret::new(field::<String>("/masterKeyEnvelope/userKeyPassphrase").into_bytes());
    let result = UserKeys::new(vec![broken, locked_user_key()]).unlock(&provider, &secret);
    assert_eq!(result.failed.len(), 1);
    let user = result.unlocked_keys.into();
    assert_eq!(
        MasterKey::open_envelope(
            &provider,
            &field::<String>("/masterKeyEnvelope/envelope"),
            &user
        )
        .unwrap(),
        master_key()
    );
}

#[test]
fn master_envelopes_reject_signed_data_without_a_context() {
    let provider = ProtonPGP::new_sync();
    let user = user_keys(&provider);
    let selector = user.selector();
    let encrypted = provider
        .new_encryptor()
        .with_encryption_key(selector.for_encryption().unwrap())
        .with_signing_key(selector.for_signing().unwrap())
        .encrypt(master_key().as_bytes())
        .unwrap();
    assert!(matches!(
        MasterKey::open_envelope(&provider, &BASE64.encode(encrypted.as_ref()), &user),
        Err(Error::SignatureContext {
            source: VerificationError::BadContext(..),
            ..
        })
    ));
}

#[test]
fn master_envelopes_support_address_decryption_and_user_or_address_signatures() {
    let provider = ProtonPGP::new_sync();
    let user = user_keys(&provider);
    let user_selector = user.selector();
    let local = LocalAddressKey::generate(
        &provider,
        "alice@proton.me",
        KeyGeneratorAlgorithm::default(),
        KeyFlag::default(),
        true,
        user_selector.primary().unwrap(),
    )
    .unwrap();
    let mut locked = locked_user_key();
    locked.id = KeyId::from("alice-address-key");
    locked.private_key = local.private_key;
    locked.token = local.token;
    locked.signature = local.signature;
    locked.flags = Some(local.flags);
    let addresses = address_keys(&provider, AddressKeys::new(vec![locked]), &user, None);
    let address_selector = addresses.into_selector();
    for signer in [
        user_selector.for_signing().unwrap(),
        address_selector.for_signing().unwrap(),
    ] {
        let envelope = BASE64.encode(
            pgp::encrypt_and_sign(
                &provider,
                address_selector.for_encryption().unwrap(),
                signer,
                master_key().as_bytes(),
                keys::MASTER_KEY_SIGNATURE_CONTEXT,
            )
            .unwrap(),
        );
        let verifiers = [
            user_selector.for_encryption().unwrap().clone(),
            address_selector.for_encryption().unwrap().clone(),
        ];
        assert_eq!(
            MasterKey::open_envelope_with(
                &provider,
                &envelope,
                address_selector.for_decryption(),
                &verifiers
            )
            .unwrap(),
            master_key()
        );
        assert!(MasterKey::open_envelope(&provider, &envelope, &user).is_err());
    }
}

#[test]
fn legacy_password_address_key_decrypts_user_signed_master_envelope() {
    let provider = ProtonPGP::new_sync();
    let user = user_keys(&provider);
    let secret =
        KeySecret::new(field::<String>("/masterKeyEnvelope/userKeyPassphrase").into_bytes());
    // Reuse a distinct test key as the address key, so the user's key cannot decrypt.
    let private_key = lumo_test_key(&provider);
    let armored = provider
        .private_key_export(&private_key, &secret, DataEncoding::Armor)
        .unwrap();
    // Legacy address keys are password-protected, without a user-key-encrypted token.
    let locked = LockedKey {
        id: KeyId::from("alice-legacy-address-key"),
        version: 3,
        private_key: ArmoredPrivateKey::from(String::from_utf8(armored.as_ref().to_vec()).unwrap()),
        token: None,
        signature: None,
        activation: None,
        primary: true,
        active: true,
        flags: Some(KeyFlag::default()),
        recovery_secret: None,
        recovery_secret_signature: None,
        address_forwarding_id: None,
    };
    let addresses = address_keys(
        &provider,
        AddressKeys::new(vec![locked]),
        &user,
        Some(&secret),
    );
    let selector = addresses.into_selector();
    let envelope = BASE64.encode(
        pgp::encrypt_and_sign(
            &provider,
            selector.for_encryption().unwrap(),
            user.selector().for_signing().unwrap(),
            master_key().as_bytes(),
            keys::MASTER_KEY_SIGNATURE_CONTEXT,
        )
        .unwrap(),
    );
    assert_eq!(
        MasterKey::open_envelope_with(
            &provider,
            &envelope,
            selector.for_decryption(),
            user.as_slice()
        )
        .unwrap(),
        master_key()
    );
    // Keep verification unchanged: only replacing the decryption keys must fail.
    assert!(
        MasterKey::open_envelope_with(
            &provider,
            &envelope,
            user.selector().for_decryption(),
            user.as_slice(),
        )
        .is_err()
    );
}

#[test]
fn sealing_requires_a_primary_user_key() {
    let provider = ProtonPGP::new_sync();
    let user = UnlockedUserKeys::from(Vec::new());
    assert!(matches!(
        master_key().seal_envelope(&provider, &user.selector()),
        Err(Error::KeySelection(_))
    ));
}

#[test]
fn aes_gcm_preserves_binary_content_and_text_contexts() {
    let key = aes_test_key();
    let plaintext = [0, 128, 255, 10];
    for context in ["", "lumo.space.alice", "space.Ünïcödé"] {
        let encrypted = aead::encrypt(&key, &plaintext, context).unwrap();
        assert_eq!(encrypted.len(), 12 + plaintext.len() + 16);
        assert_eq!(aead::decrypt(&key, &encrypted, context).unwrap(), plaintext);
        assert!(matches!(
            aead::decrypt(
                &AesGcmKey::from_bytes(&[1; 32]).unwrap(),
                &encrypted,
                context
            ),
            Err(Error::Decrypt { .. })
        ));
    }
}

#[test]
fn aes_gcm_accepts_empty_plaintext_and_rejects_truncated_ciphertext() {
    let key = aes_test_key();
    let encrypted = aead::encrypt(&key, b"", "empty-content").unwrap();
    assert_eq!(encrypted.len(), 28);
    assert_eq!(
        aead::decrypt(&key, &encrypted, "empty-content").unwrap(),
        b""
    );
    for length in 0..28 {
        assert!(matches!(
            aead::decrypt(&key, &encrypted[..length], "empty-content"),
            Err(Error::Truncated)
        ));
    }
}

#[test]
fn derived_keys_authenticate_data_and_keep_domains_separate() {
    let key = space_key();
    let space = key.space_dek();
    let index = key.search_index_dek();
    let plaintext = b"encrypted content";
    let space_ciphertext = space.encrypt(plaintext, "context").unwrap();
    let index_ciphertext = index.encrypt(plaintext, "context").unwrap();
    assert_eq!(
        space.decrypt(&space_ciphertext, "context").unwrap(),
        plaintext
    );
    assert_eq!(
        index.decrypt(&index_ciphertext, "context").unwrap(),
        plaintext
    );
    assert!(matches!(
        space.decrypt(&index_ciphertext, "context"),
        Err(Error::Decrypt { .. })
    ));
    assert!(matches!(
        index.decrypt(&space_ciphertext, "context"),
        Err(Error::Decrypt { .. })
    ));
    assert!(matches!(
        space.decrypt(&space_ciphertext, "wrong-context"),
        Err(Error::Decrypt { .. })
    ));
    assert!(matches!(
        index.decrypt(&index_ciphertext, "wrong-context"),
        Err(Error::Decrypt { .. })
    ));
}
