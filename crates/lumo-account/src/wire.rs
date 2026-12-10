//! Response shapes of the Proton core and Lumo APIs, as far as the core reads them.

use serde::Deserialize;

/// The API sends timestamps as unix seconds or as date strings, depending on the endpoint.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum WireTime {
    Seconds(i64),
    Text(String),
}

impl WireTime {
    pub fn unix_seconds(&self) -> Option<i64> {
        match self {
            Self::Seconds(seconds) => Some(*seconds),
            Self::Text(text) => text.parse::<jiff::Timestamp>().ok().map(|t| t.as_second()),
        }
    }

    pub fn to_iso(&self) -> String {
        match self {
            Self::Seconds(seconds) => jiff::Timestamp::from_second(*seconds)
                .map(|t| t.to_string())
                .unwrap_or_default(),
            Self::Text(text) => text.clone(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UserResponse {
    pub user: User,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct User {
    #[serde(default)]
    pub keys: Vec<proton_crypto_account::keys::LockedKey>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AddressesResponse {
    #[serde(default)]
    pub addresses: Vec<Address>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Address {
    #[serde(default)]
    pub keys: Vec<proton_crypto_account::keys::LockedKey>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MasterKeysResponse {
    #[serde(default)]
    pub eligibility: Option<i64>,
    #[serde(default)]
    pub master_keys: Vec<MasterKeyEnvelope>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MasterKeyEnvelope {
    #[serde(rename = "ID")]
    pub id: String,
    #[serde(default, deserialize_with = "flexible_bool")]
    pub is_latest: bool,
    #[serde(default)]
    pub version: i64,
    #[serde(default)]
    pub create_time: Option<WireTime>,
    pub master_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SpacesResponse {
    #[serde(default)]
    pub spaces: Vec<WireSpace>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct WireSpace {
    #[serde(rename = "ID")]
    pub id: String,
    pub space_tag: String,
    pub create_time: WireTime,
    #[serde(default)]
    pub update_time: Option<WireTime>,
    #[serde(default)]
    pub delete_time: Option<WireTime>,
    #[serde(default)]
    pub space_key: Option<String>,
    #[serde(default)]
    pub encrypted: Option<String>,
    #[serde(default)]
    pub conversations: Option<Vec<WireConversation>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct WireConversation {
    #[serde(rename = "ID")]
    pub id: String,
    /// Only in single-conversation responses; nested conversations sit under their space.
    #[serde(default, rename = "SpaceID")]
    pub space_id: Option<String>,
    pub conversation_tag: String,
    pub create_time: WireTime,
    #[serde(default)]
    pub update_time: Option<WireTime>,
    #[serde(default)]
    pub delete_time: Option<WireTime>,
    #[serde(default)]
    pub is_starred: Option<bool>,
    #[serde(default)]
    pub encrypted: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SpaceResponse {
    pub space: WireSpace,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ConversationResponse {
    pub conversation: WireConversation,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct LatestEventResponse {
    #[serde(rename = "EventID")]
    pub event_id: String,
}

/// `Action` is 0 for delete, 1 for create and 2 for update (`ActionEventV6`).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct EventItem {
    #[serde(rename = "ID")]
    pub id: String,
    pub action: i64,
}

impl EventItem {
    pub fn is_delete(&self) -> bool {
        self.action == 0
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct EventsResponse {
    #[serde(rename = "EventID")]
    pub event_id: String,
    #[serde(default, deserialize_with = "flexible_bool")]
    pub more: bool,
    #[serde(default, deserialize_with = "flexible_bool")]
    pub refresh: bool,
    #[serde(default)]
    pub lumo_spaces: Option<Vec<EventItem>>,
    #[serde(default)]
    pub lumo_conversations: Option<Vec<EventItem>>,
}

/// Flags that arrive as a JSON boolean or as `0`/`1`.
fn flexible_bool<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Flexible {
        Bool(bool),
        Int(i64),
    }
    Ok(match Option::<Flexible>::deserialize(deserializer)? {
        Some(Flexible::Bool(value)) => value,
        Some(Flexible::Int(value)) => value == 1,
        None => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_time_reads_seconds_and_date_strings() {
        assert_eq!(
            WireTime::Seconds(1_700_000_000).unix_seconds(),
            Some(1_700_000_000)
        );
        assert_eq!(
            WireTime::Text("2026-09-27T11:00:00.000Z".into()).unix_seconds(),
            Some(1_790_506_800)
        );
        assert_eq!(WireTime::Text("not a date".into()).unix_seconds(), None);
    }

    #[test]
    fn is_latest_accepts_booleans_and_integers() {
        let parse = |json: &str| {
            serde_json::from_str::<MasterKeyEnvelope>(json)
                .unwrap()
                .is_latest
        };
        assert!(parse(r#"{"ID":"a","IsLatest":true,"MasterKey":"x"}"#));
        assert!(parse(r#"{"ID":"a","IsLatest":1,"MasterKey":"x"}"#));
        assert!(!parse(r#"{"ID":"a","IsLatest":0,"MasterKey":"x"}"#));
        assert!(!parse(r#"{"ID":"a","MasterKey":"x"}"#));
    }
}
