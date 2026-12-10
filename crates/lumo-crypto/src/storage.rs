//! Zero-access persistence of Lumo entities, compatible with the web app's `serialization.ts`.
//!
//! Each entity is split into cleartext metadata ("pub") and a private payload ("priv") that is
//! encrypted with the space DEK under an entity-specific AD (see [`crate::ad`]). Field names follow
//! the web app's local serialized form (camelCase); mapping to the `/api/lumo/v1` wire shape is the
//! sync layer's job.
//!
//! Private payloads keep fields this crate does not know about, so data written by newer clients
//! survives a round-trip.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use proton_crypto_subtle::aead::AesGcmKey;
use rmpv::Value as MsgPack;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::ad;
use crate::aead::{self, EncryptedData};
use crate::error::{Error, Result};
use crate::keys::{MasterKey, MasterKeys, SpaceDek, SpaceKey};

type Extra = Map<String, Value>;

// *** Space ***

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedDriveFolder {
    pub folder_id: String,
    pub folder_name: String,
    pub folder_path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpacePriv {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_project: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_instructions: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_drive_folder: Option<LinkedDriveFolder>,
    #[serde(flatten)]
    pub extra: Extra,
}

pub struct Space {
    pub id: String,
    pub created_at: String,
    pub updated_at: Option<String>,
    pub space_key: SpaceKey,
    pub private: SpacePriv,
}

impl Space {
    pub fn dek(&self) -> SpaceDek {
        self.space_key.space_dek()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SerializedSpace {
    pub id: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapped_space_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encrypted: Option<EncryptedData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted: Option<bool>,
}

pub struct DeserializedSpace {
    pub space: Space,
    /// The space key was wrapped with a legacy master key and should be re-wrapped.
    pub needs_master_key_migration: bool,
}

pub fn serialize_space(space: &Space, master_key: &MasterKey) -> Result<SerializedSpace> {
    let json = serde_json::to_string(&space.private)?;
    Ok(SerializedSpace {
        id: space.id.clone(),
        created_at: space.created_at.clone(),
        updated_at: space.updated_at.clone(),
        wrapped_space_key: Some(BASE64.encode(master_key.wrap(&space.space_key))),
        encrypted: Some(space.dek().encrypt_string(&json, &ad::space(&space.id))?),
        deleted: None,
    })
}

/// Returns `None` for deleted spaces.
pub fn deserialize_space(
    serialized: &SerializedSpace,
    master_keys: &MasterKeys,
) -> Result<Option<DeserializedSpace>> {
    if serialized.deleted == Some(true) {
        return Ok(None);
    }
    let wrapped = serialized.wrapped_space_key.as_deref().ok_or_else(|| {
        Error::Invalid(format!(
            "space {} has no wrappedSpaceKey but is not deleted",
            serialized.id
        ))
    })?;
    let (space_key, used_primary) = master_keys.unwrap(&BASE64.decode(wrapped)?)?;
    let private = match &serialized.encrypted {
        Some(encrypted) => serde_json::from_str(
            &space_key
                .space_dek()
                .decrypt_string(encrypted, &ad::space(&serialized.id))?,
        )?,
        None => SpacePriv::default(),
    };
    Ok(Some(DeserializedSpace {
        space: Space {
            id: serialized.id.clone(),
            created_at: serialized.created_at.clone(),
            updated_at: serialized.updated_at.clone(),
            space_key,
            private,
        },
        needs_master_key_migration: !used_primary,
    }))
}

// *** Conversation ***

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationPriv {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Conversation {
    pub id: String,
    pub space_id: String,
    pub created_at: String,
    pub updated_at: Option<String>,
    pub starred: Option<bool>,
    pub private: ConversationPriv,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SerializedConversation {
    pub id: String,
    pub space_id: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starred: Option<bool>,
    pub encrypted: EncryptedData,
}

pub fn serialize_conversation(
    conversation: &Conversation,
    space_dek: &SpaceDek,
) -> Result<SerializedConversation> {
    let json = serde_json::to_string(&conversation.private)?;
    Ok(SerializedConversation {
        id: conversation.id.clone(),
        space_id: conversation.space_id.clone(),
        created_at: conversation.created_at.clone(),
        updated_at: conversation.updated_at.clone(),
        starred: conversation.starred,
        encrypted: space_dek.encrypt_string(
            &json,
            &ad::conversation(&conversation.id, &conversation.space_id),
        )?,
    })
}

pub fn deserialize_conversation(
    serialized: &SerializedConversation,
    space_dek: &SpaceDek,
) -> Result<Conversation> {
    let json = space_dek.decrypt_string(
        &serialized.encrypted,
        &ad::conversation(&serialized.id, &serialized.space_id),
    )?;
    Ok(Conversation {
        id: serialized.id.clone(),
        space_id: serialized.space_id.clone(),
        created_at: serialized.created_at.clone(),
        updated_at: serialized.updated_at.clone(),
        starred: serialized.starred,
        private: serde_json::from_str(&json)?,
    })
}

// *** Message ***

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Assistant,
    User,
    System,
    ToolCall,
    ToolResult,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Assistant => "assistant",
            Self::User => "user",
            Self::System => "system",
            Self::ToolCall => "tool_call",
            Self::ToolResult => "tool_result",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Succeeded,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Text,
    ToolCall,
    ToolResult,
}

/// A v2 message block (`TextBlock` / `ToolCallBlock` / `ToolResultBlock`). `content` is Markdown for
/// text blocks and a JSON string for tool blocks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContentBlock {
    #[serde(rename = "type")]
    pub kind: BlockKind,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagePriv {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// Local-only: [`serialize_message`] never persists it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_result: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_files: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Vec<ContentBlock>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_chunks: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_timeline: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_questions: Option<Vec<Value>>,
    #[serde(rename = "modelID", default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compaction: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_action: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_create_mode_active: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_revision_target_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_manual_edit: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Value>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl MessagePriv {
    /// Mirrors `isEmptyMessagePriv`, ignoring the never-persisted `context`.
    fn is_empty(&self) -> bool {
        let Self {
            context: _,
            blocks,
            extra,
            ..
        } = self;
        let without_blocks = Self {
            context: None,
            blocks: None,
            extra: Extra::new(),
            ..self.clone()
        };
        without_blocks == Self::default()
            && blocks.as_ref().is_none_or(Vec::is_empty)
            && extra.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub id: String,
    pub created_at: String,
    pub role: Role,
    pub parent_id: Option<String>,
    pub conversation_id: String,
    pub placeholder: Option<bool>,
    pub status: Option<Status>,
    pub private: MessagePriv,
}

impl Message {
    fn ad(&self) -> String {
        ad::message(
            &self.id,
            self.role.as_str(),
            self.parent_id.as_deref(),
            &self.conversation_id,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SerializedMessage {
    pub id: String,
    pub created_at: String,
    pub role: Role,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub conversation_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encrypted: Option<EncryptedData>,
}

pub fn serialize_message(message: &Message, space_dek: &SpaceDek) -> Result<SerializedMessage> {
    let private = MessagePriv {
        context: None,
        ..message.private.clone()
    };
    let encrypted = if private.is_empty() {
        None
    } else {
        Some(space_dek.encrypt_string(&serde_json::to_string(&private)?, &message.ad())?)
    };
    Ok(SerializedMessage {
        id: message.id.clone(),
        created_at: message.created_at.clone(),
        role: message.role,
        parent_id: message.parent_id.clone(),
        conversation_id: message.conversation_id.clone(),
        placeholder: message.placeholder,
        status: message.status,
        encrypted,
    })
}

pub fn deserialize_message(
    serialized: &SerializedMessage,
    space_dek: &SpaceDek,
) -> Result<Message> {
    let mut message = Message {
        id: serialized.id.clone(),
        created_at: serialized.created_at.clone(),
        role: serialized.role,
        parent_id: serialized.parent_id.clone(),
        conversation_id: serialized.conversation_id.clone(),
        placeholder: serialized.placeholder,
        status: serialized.status,
        private: MessagePriv::default(),
    };
    if let Some(encrypted) = &serialized.encrypted {
        message.private =
            serde_json::from_str(&space_dek.decrypt_string(encrypted, &message.ad())?)?;
    }
    Ok(message)
}

// *** Attachment ***

/// An attachment with its decrypted payload. Metadata the server has no columns for (`isChunk`,
/// `chunkTitle`, …) travels inside the encrypted payload, as in `serializeAttachment`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attachment {
    pub id: String,
    pub space_id: Option<String>,
    pub uploaded_at: String,
    pub mime_type: Option<String>,
    pub raw_bytes: Option<u64>,
    pub error: Option<bool>,
    pub auto_retrieved: Option<bool>,
    pub drive_node_id: Option<String>,
    pub relevance_score: Option<f64>,
    pub is_chunk: Option<bool>,
    pub chunk_title: Option<String>,
    pub filename: Option<String>,
    pub data: Option<Vec<u8>>,
    pub markdown: Option<String>,
    pub error_message: Option<String>,
    pub truncated: Option<bool>,
    pub original_row_count: Option<u64>,
    pub processed_row_count: Option<u64>,
    pub token_count: Option<u64>,
    pub image_preview: Option<Vec<u8>>,
    pub role: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SerializedAttachment {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    pub uploaded_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_retrieved: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive_node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relevance_score: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encrypted: Option<EncryptedData>,
}

fn push_entry(map: &mut Vec<(MsgPack, MsgPack)>, key: &str, value: Option<MsgPack>) {
    if let Some(value) = value {
        map.push((MsgPack::from(key), value));
    }
}

fn attachment_payload(attachment: &Attachment) -> MsgPack {
    let a = attachment;
    let mut map = Vec::new();
    push_entry(
        &mut map,
        "filename",
        a.filename.as_deref().map(MsgPack::from),
    );
    push_entry(&mut map, "data", a.data.clone().map(MsgPack::Binary));
    push_entry(
        &mut map,
        "markdown",
        a.markdown.as_deref().map(MsgPack::from),
    );
    push_entry(
        &mut map,
        "errorMessage",
        a.error_message.as_deref().map(MsgPack::from),
    );
    push_entry(&mut map, "truncated", a.truncated.map(MsgPack::from));
    push_entry(
        &mut map,
        "originalRowCount",
        a.original_row_count.map(MsgPack::from),
    );
    push_entry(
        &mut map,
        "processedRowCount",
        a.processed_row_count.map(MsgPack::from),
    );
    push_entry(&mut map, "tokenCount", a.token_count.map(MsgPack::from));
    push_entry(
        &mut map,
        "imagePreview",
        a.image_preview.clone().map(MsgPack::Binary),
    );
    push_entry(&mut map, "role", a.role.as_deref().map(MsgPack::from));
    push_entry(
        &mut map,
        "mimeType",
        a.mime_type.as_deref().map(MsgPack::from),
    );
    push_entry(&mut map, "rawBytes", a.raw_bytes.map(MsgPack::from));
    push_entry(
        &mut map,
        "autoRetrieved",
        a.auto_retrieved.map(MsgPack::from),
    );
    push_entry(
        &mut map,
        "driveNodeId",
        a.drive_node_id.as_deref().map(MsgPack::from),
    );
    push_entry(
        &mut map,
        "relevanceScore",
        a.relevance_score.map(MsgPack::F64),
    );
    push_entry(&mut map, "isChunk", a.is_chunk.map(MsgPack::from));
    push_entry(
        &mut map,
        "chunkTitle",
        a.chunk_title.as_deref().map(MsgPack::from),
    );
    MsgPack::Map(map)
}

struct Payload(Vec<(MsgPack, MsgPack)>);

impl Payload {
    /// msgpack `nil` stands for JavaScript `undefined`.
    fn get(&self, key: &str) -> Option<&MsgPack> {
        self.0
            .iter()
            .find(|(k, _)| k.as_str() == Some(key))
            .map(|(_, v)| v)
            .filter(|v| !v.is_nil())
    }

    fn string(&self, key: &str) -> Option<String> {
        self.get(key).and_then(MsgPack::as_str).map(str::to_owned)
    }

    fn bool(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(MsgPack::as_bool)
    }

    fn u64(&self, key: &str) -> Option<u64> {
        self.get(key).and_then(|v| {
            v.as_u64().or_else(|| {
                v.as_f64()
                    .filter(|f| f.fract() == 0.0 && *f >= 0.0)
                    .map(|f| f as u64)
            })
        })
    }

    fn f64(&self, key: &str) -> Option<f64> {
        self.get(key)
            .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)))
    }

    fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        self.get(key)
            .and_then(MsgPack::as_slice)
            .map(<[u8]>::to_vec)
    }
}

pub fn serialize_attachment(
    attachment: &Attachment,
    space_dek: &SpaceDek,
) -> Result<SerializedAttachment> {
    let mut packed = Vec::new();
    rmpv::encode::write_value(&mut packed, &attachment_payload(attachment))
        .map_err(|e| Error::MsgPack(e.to_string()))?;
    Ok(SerializedAttachment {
        id: attachment.id.clone(),
        space_id: attachment.space_id.clone(),
        mime_type: attachment.mime_type.clone(),
        uploaded_at: attachment.uploaded_at.clone(),
        raw_bytes: attachment.raw_bytes,
        error: attachment.error,
        auto_retrieved: attachment.auto_retrieved,
        drive_node_id: attachment.drive_node_id.clone(),
        relevance_score: attachment.relevance_score,
        encrypted: Some(EncryptedData::Base64(
            space_dek.encrypt_to_base64(&packed, &ad::attachment(&attachment.id))?,
        )),
    })
}

/// Returns `None` for shallow attachments, which have no encrypted payload.
pub fn deserialize_attachment(
    serialized: &SerializedAttachment,
    space_dek: &SpaceDek,
) -> Result<Option<Attachment>> {
    let Some(encrypted) = &serialized.encrypted else {
        return Ok(None);
    };
    let packed = space_dek.decrypt_data(encrypted, &ad::attachment(&serialized.id))?;
    let MsgPack::Map(entries) = rmpv::decode::read_value(&mut packed.as_slice())
        .map_err(|e| Error::MsgPack(e.to_string()))?
    else {
        return Err(Error::Invalid("attachment payload is not a map".into()));
    };
    let p = Payload(entries);
    Ok(Some(Attachment {
        id: serialized.id.clone(),
        space_id: serialized.space_id.clone(),
        uploaded_at: serialized.uploaded_at.clone(),
        mime_type: p
            .string("mimeType")
            .or_else(|| serialized.mime_type.clone()),
        raw_bytes: p.u64("rawBytes").or(serialized.raw_bytes),
        error: serialized.error,
        auto_retrieved: p.bool("autoRetrieved").or(serialized.auto_retrieved),
        drive_node_id: p
            .string("driveNodeId")
            .or_else(|| serialized.drive_node_id.clone()),
        relevance_score: p.f64("relevanceScore").or(serialized.relevance_score),
        is_chunk: p.bool("isChunk"),
        chunk_title: p.string("chunkTitle"),
        filename: p.string("filename"),
        data: p.bytes("data"),
        markdown: p.string("markdown"),
        error_message: p.string("errorMessage"),
        truncated: p.bool("truncated"),
        original_row_count: p.u64("originalRowCount"),
        processed_row_count: p.u64("processedRowCount"),
        token_count: p.u64("tokenCount"),
        image_preview: p.bytes("imagePreview"),
        role: p.string("role"),
    }))
}

// *** User settings ***

/// Serializes user settings (custom agents, preferences, …) the way `serializeUserSettings` does:
/// a fresh DEK wrapped with the master key, packed with the ciphertext into base64 msgpack.
pub fn serialize_user_settings(settings: &Value, master_key: &MasterKey) -> Result<String> {
    let dek = AesGcmKey::generate();
    let encrypted = aead::encrypt_to_base64(
        &dek,
        serde_json::to_string(settings)?.as_bytes(),
        &ad::user_settings(),
    )?;
    let combined = MsgPack::Map(vec![
        (
            MsgPack::from("wrappedKey"),
            MsgPack::from(BASE64.encode(master_key.wrap_settings_key(&dek))),
        ),
        (MsgPack::from("encrypted"), MsgPack::from(encrypted)),
    ]);
    let mut packed = Vec::new();
    rmpv::encode::write_value(&mut packed, &combined).map_err(|e| Error::MsgPack(e.to_string()))?;
    Ok(BASE64.encode(packed))
}

/// Returns the settings and whether they need re-wrapping with the primary master key.
pub fn deserialize_user_settings(
    encrypted_b64: &str,
    master_keys: &MasterKeys,
) -> Result<(Value, bool)> {
    let packed = BASE64.decode(encrypted_b64)?;
    let MsgPack::Map(entries) = rmpv::decode::read_value(&mut packed.as_slice())
        .map_err(|e| Error::MsgPack(e.to_string()))?
    else {
        return Err(Error::Invalid("user settings payload is not a map".into()));
    };
    let p = Payload(entries);
    let wrapped = p
        .string("wrappedKey")
        .ok_or_else(|| Error::Invalid("user settings missing wrappedKey".into()))?;
    let encrypted = p
        .string("encrypted")
        .ok_or_else(|| Error::Invalid("user settings missing encrypted".into()))?;
    let (dek, used_primary) = master_keys.unwrap_settings_key(&BASE64.decode(wrapped)?)?;
    let json = aead::decrypt_string(
        &dek,
        &EncryptedData::Base64(encrypted),
        &ad::user_settings(),
    )?;
    Ok((serde_json::from_str(&json)?, !used_primary))
}
