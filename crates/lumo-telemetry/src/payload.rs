//! The JSON Proton Analytics expects: the `TelemetryEvent` shape built by the web library
//! `@protontech/telemetry` (`createEventPayload` in its `telemetry.js`, version 2.4.0), so CLI
//! events land in the same tables as the Lumo web app's.
//!
//! The browser fills `context` from the page; a CLI has none, so the rest describes the terminal
//! instead. What would always be empty is left out (campaign, referrer, screen, the page's
//! address and the A/B-test `features`): it means nothing for a CLI, and the less sent the
//! better.

use chrono::{DateTime, TimeZone, Utc};
use serde_json::{Map, Value, json};

/// The parts of `context` that are the same for every event of a run.
#[derive(Debug, Clone, PartialEq)]
pub struct Context {
    /// `x-pm-appversion`, e.g. `macos-lumo@0.5.9`. The library reports it as its version too.
    pub app_version: String,
    /// BCP 47, like `navigator.language`: `en-US`, or empty when unknown.
    pub locale: String,
    /// IANA name, like `Europe/Zurich`, or empty when unknown.
    pub timezone: String,
    pub user_agent: String,
}

impl Context {
    pub fn detect(app_version: String) -> Self {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
            .map(|v| locale_tag(&v))
            .unwrap_or_default();
        Self {
            app_version,
            locale,
            timezone: iana_time_zone::get_timezone().unwrap_or_default(),
            user_agent: format!(
                "lumo-code/{} ({}; {})",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
        }
    }
}

/// `en_US.UTF-8` → `en-US`; `C` and `POSIX` mean no locale.
fn locale_tag(posix: &str) -> String {
    let base = posix.split(['.', '@']).next().unwrap_or("");
    if base.is_empty() || base == "C" || base == "POSIX" {
        return String::new();
    }
    base.replace('_', "-")
}

/// One event, as the web library would build it for `sendCustomEvent(name, data)`.
pub fn event<Tz: TimeZone>(
    z_id: &str,
    message_id: &str,
    name: &str,
    data: Map<String, Value>,
    context: &Context,
    now: &DateTime<Tz>,
) -> Value
where
    Tz::Offset: std::fmt::Display,
{
    json!({
        "zId": z_id,
        "messageId": message_id,
        "clientEventTimestampUtc": now
            .with_timezone(&Utc)
            .format("%Y-%m-%dT%H:%M:%S%.3f+00:00")
            .to_string(),
        "clientEventTimestampLocal": now.format("%Y-%m-%dT%H:%M:%S%.3f%:z").to_string(),
        "eventType": name,
        "context": {
            // The web library's own name: the pipeline may key on it, and `eventType` and
            // `data.product` already say these events are Lumo Code's.
            "library": { "name": "proton-telemetry", "version": context.app_version },
            "browserLocale": context.locale,
            "page": { "title": "Lumo Code" },
            "timezone": context.timezone,
            "userAgent": context.user_agent,
        },
        "properties": { "data": data },
    })
}

/// The request body: events are always sent in a batch.
pub fn batch(events: Vec<Value>) -> Value {
    json!({ "events": events })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn context() -> Context {
        Context {
            app_version: "macos-lumo@0.5.9".into(),
            locale: "en-US".into(),
            timezone: "Europe/Zurich".into(),
            user_agent: "lumo-code/0.5.9 (macos; aarch64)".into(),
        }
    }

    #[test]
    fn matches_the_web_library_shape() {
        let now = FixedOffset::east_opt(3600)
            .unwrap()
            .with_ymd_and_hms(2026, 11, 27, 10, 14, 3)
            .unwrap()
            + chrono::Duration::milliseconds(120);
        let mut data = Map::new();
        data.insert("surface".into(), json!("tui"));
        let e = event("z", "m", "lumo-code-daily-active", data, &context(), &now);

        assert_eq!(
            e["clientEventTimestampUtc"],
            "2026-11-27T09:14:03.120+00:00"
        );
        assert_eq!(
            e["clientEventTimestampLocal"],
            "2026-11-27T10:14:03.120+01:00"
        );
        assert_eq!(e["eventType"], "lumo-code-daily-active");
        assert_eq!(e["properties"], json!({"data": {"surface": "tui"}}));
        assert_eq!(e["context"]["library"]["version"], "macos-lumo@0.5.9");
        assert_eq!(e["context"]["page"], json!({"title": "Lumo Code"}));

        // Every key `TelemetryEvent` and `EventContext` declare, but the ones a CLI would leave
        // empty, and no others.
        let keys = |v: &Value| {
            let mut k: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
            k.sort();
            k
        };
        assert_eq!(
            keys(&e),
            [
                "clientEventTimestampLocal",
                "clientEventTimestampUtc",
                "context",
                "eventType",
                "messageId",
                "properties",
                "zId"
            ]
        );
        assert_eq!(
            keys(&e["context"]),
            ["browserLocale", "library", "page", "timezone", "userAgent"]
        );
    }

    #[test]
    fn posix_locales_become_language_tags() {
        assert_eq!(locale_tag("en_US.UTF-8"), "en-US");
        assert_eq!(locale_tag("fr_CH@euro"), "fr-CH");
        assert_eq!(locale_tag("C"), "");
        assert_eq!(locale_tag("POSIX"), "");
    }
}
