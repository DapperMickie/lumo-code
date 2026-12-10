//! Associated data strings for persisted Lumo entities (`serialization.ts`).
//!
//! These must be byte-identical to the web app's `json-stable-stringify` output: sorted keys,
//! no whitespace, and keys with undefined values omitted. Changing them makes existing data
//! undecryptable.

use std::collections::BTreeMap;

const APP_NAME: &str = "lumo";

fn stable_stringify(fields: &[(&str, Option<&str>)]) -> String {
    let map: BTreeMap<&str, &str> = fields
        .iter()
        .filter_map(|(key, value)| value.map(|value| (*key, value)))
        .collect();
    serde_json::to_string(&map).expect("string map serialization is infallible")
}

pub fn space(id: &str) -> String {
    stable_stringify(&[
        ("app", Some(APP_NAME)),
        ("type", Some("space")),
        ("id", Some(id)),
    ])
}

pub fn conversation(id: &str, space_id: &str) -> String {
    stable_stringify(&[
        ("app", Some(APP_NAME)),
        ("type", Some("conversation")),
        ("id", Some(id)),
        ("spaceId", Some(space_id)),
    ])
}

pub fn message(id: &str, role: &str, parent_id: Option<&str>, conversation_id: &str) -> String {
    stable_stringify(&[
        ("app", Some(APP_NAME)),
        ("type", Some("message")),
        ("id", Some(id)),
        ("role", Some(role)),
        ("parentId", parent_id),
        ("conversationId", Some(conversation_id)),
    ])
}

pub fn attachment(id: &str) -> String {
    stable_stringify(&[
        ("app", Some(APP_NAME)),
        ("type", Some("attachment")),
        ("id", Some(id)),
    ])
}

pub fn user_settings() -> String {
    stable_stringify(&[("app", Some(APP_NAME)), ("type", Some("user-settings"))])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_sorted_and_undefined_values_omitted() {
        assert_eq!(space("s1"), r#"{"app":"lumo","id":"s1","type":"space"}"#);
        assert_eq!(
            message("m1", "user", None, "c1"),
            r#"{"app":"lumo","conversationId":"c1","id":"m1","role":"user","type":"message"}"#
        );
        assert_eq!(
            message("m2", "assistant", Some("m1"), "c1"),
            r#"{"app":"lumo","conversationId":"c1","id":"m2","parentId":"m1","role":"assistant","type":"message"}"#
        );
        assert_eq!(user_settings(), r#"{"app":"lumo","type":"user-settings"}"#);
    }
}
