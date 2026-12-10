//! A tool result (`CallToolResult` JSON) as text for the model and for the user.

use serde_json::Value;

/// What the model sees of one result, at most.
pub const MODEL_LIMIT: usize = 30_000;
/// What the model sees of a result longer than [`MODEL_LIMIT`], whose whole is kept for
/// `mcp__output`.
pub const PREVIEW_LIMIT: usize = 8_000;
const DETAIL_LIMIT: usize = 64 * 1024;

pub struct Rendered {
    pub text: String,
    pub is_error: bool,
    /// For the model.
    pub model: String,
    /// For the detail view.
    pub detail: String,
    /// When `text` is longer than [`MODEL_LIMIT`], `text` with JSON spread over lines so it
    /// can be searched line by line; otherwise empty.
    pub searchable: String,
}

pub fn render(result: &Value) -> Rendered {
    let mut parts = vec![];
    for c in result["content"].as_array().into_iter().flatten() {
        let part = match c["type"].as_str().unwrap_or("") {
            "text" => c["text"].as_str().unwrap_or("").to_string(),
            "image" | "audio" => format!(
                "[{} {}, {} — not shown to the model]",
                c["type"].as_str().unwrap_or(""),
                c["mimeType"].as_str().unwrap_or("?"),
                size(c["data"].as_str().map_or(0, |d| d.len() * 3 / 4)),
            ),
            "resource" => {
                let r = &c["resource"];
                let uri = r["uri"].as_str().unwrap_or("?");
                match r["text"].as_str() {
                    Some(t) => format!("{uri}:\n{t}"),
                    None => format!(
                        "[{uri}: {} {}]",
                        r["mimeType"].as_str().unwrap_or("binary"),
                        size(r["blob"].as_str().map_or(0, |d| d.len() * 3 / 4)),
                    ),
                }
            }
            "resource_link" => {
                let uri = c["uri"].as_str().unwrap_or("?");
                match c["name"].as_str() {
                    Some(n) if n != uri => format!("[{n}]({uri})"),
                    _ => uri.to_string(),
                }
            }
            _ => c.to_string(),
        };
        if !part.is_empty() {
            parts.push(part);
        }
    }
    if parts.is_empty()
        && let Some(s) = result.get("structuredContent").filter(|s| !s.is_null())
    {
        parts.push(serde_json::to_string_pretty(s).unwrap_or_default());
    }
    let text = parts.join("\n\n");
    let searchable = if text.len() > MODEL_LIMIT {
        parts
            .iter()
            .map(|p| spread(p))
            .collect::<Vec<_>>()
            .join("\n\n")
    } else {
        String::new()
    };
    Rendered {
        is_error: result["isError"].as_bool().unwrap_or(false),
        model: cut(&text, MODEL_LIMIT),
        detail: cut(&text, DETAIL_LIMIT),
        searchable,
        text,
    }
}

/// `part` pretty-printed when it's a JSON object or array, otherwise as it is.
fn spread(part: &str) -> String {
    let t = part.trim_start();
    if !(t.starts_with('{') || t.starts_with('[')) {
        return part.to_string();
    }
    match serde_json::from_str::<Value>(t) {
        Ok(v) => serde_json::to_string_pretty(&v).unwrap_or_else(|_| part.to_string()),
        Err(_) => part.to_string(),
    }
}

fn size(bytes: usize) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

/// The start of `s`, at most `max` bytes, noting what was left out.
pub fn cut(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!(
        "{}\n…[{} more characters left out]",
        &s[..end],
        s[end..].chars().count()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn joins_text_and_describes_the_rest() {
        let r = render(&json!({
            "content": [
                {"type": "text", "text": "hello"},
                {"type": "image", "mimeType": "image/png", "data": "AAAA"},
                {"type": "resource", "resource": {"uri": "file:///a.txt", "text": "A"}},
                {"type": "resource_link", "uri": "https://x", "name": "X"}
            ],
            "isError": true
        }));
        assert!(r.is_error);
        assert_eq!(
            r.text,
            "hello\n\n[image image/png, 1 KB — not shown to the model]\n\nfile:///a.txt:\nA\n\n[X](https://x)"
        );
    }

    #[test]
    fn falls_back_to_structured_content_and_cuts_long_text() {
        let r = render(&json!({"content": [], "structuredContent": {"n": 1}}));
        assert_eq!(r.text, "{\n  \"n\": 1\n}");
        assert!(!r.is_error);
        let long = "é".repeat(20_000);
        let r = render(&json!({"content": [{"type": "text", "text": long}]}));
        assert!(r.model.len() < MODEL_LIMIT + 100);
        assert!(r.model.ends_with("more characters left out]"));
        assert!(r.searchable.starts_with('é'));
    }

    #[test]
    fn long_json_is_spread_over_lines() {
        let rows: Vec<_> = (0..2_000)
            .map(|i| json!({"id": i, "state": "open"}))
            .collect();
        let long = serde_json::to_string(&rows).unwrap();
        assert_eq!(long.lines().count(), 1);
        let r = render(&json!({"content": [{"type": "text", "text": long}]}));
        assert!(r.searchable.lines().any(|l| l.trim() == "\"id\": 1999,"));
        let short = render(&json!({"content": [{"type": "text", "text": "{\"a\":1}"}]}));
        assert_eq!(
            (short.model.as_str(), short.searchable.as_str()),
            ("{\"a\":1}", "")
        );
    }
}
