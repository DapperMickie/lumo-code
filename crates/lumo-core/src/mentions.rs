//! `@path` mentions in user messages: the referenced files (or directory listings) are read
//! when the message is sent, recorded in the trace with their hash, and appended to what the
//! model sees.

use std::path::Path;

use serde::{Deserialize, Serialize};

const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_DIR_ENTRIES: usize = 200;
const MAX_ATTACHMENTS: usize = 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attachment {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub content: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

/// Candidate paths mentioned as `@path` or `@"path with spaces"` (at the start of the text or
/// after whitespace).
pub fn mentioned(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut prev_space = true;
    for (i, c) in text.char_indices() {
        if c == '@' && prev_space {
            let rest = &text[i + 1..];
            let p = match rest.strip_prefix('"') {
                Some(q) => q.split('"').next().unwrap_or(""),
                None => rest.split(char::is_whitespace).next().unwrap_or(""),
            };
            let p = p.trim_matches(|c| matches!(c, '\'' | '`'));
            if !p.is_empty() && !out.iter().any(|o| o == p) {
                out.push(p.to_string());
            }
        }
        prev_space = c.is_whitespace();
    }
    out
}

/// Read every mention that names a file or directory inside `root`. Mentions that don't
/// resolve (e.g. `@alice`) are left alone.
pub fn attach(root: &Path, text: &str) -> Vec<Attachment> {
    let mut out = Vec::new();
    for m in mentioned(text) {
        if out.len() >= MAX_ATTACHMENTS {
            break;
        }
        // Allow trailing punctuation: "look at @src/main.rs, then …"
        let candidates = [m.as_str(), m.trim_end_matches(|c| ",.;:!?)]".contains(c))];
        for c in candidates {
            if let Some(a) = read(root, c) {
                if !out.iter().any(|o: &Attachment| o.path == a.path) {
                    out.push(a);
                }
                break;
            }
        }
    }
    out
}

fn read(root: &Path, input: &str) -> Option<Attachment> {
    let path = lumo_tools::resolve(root, input).ok()?;
    let meta = std::fs::metadata(&path).ok()?;
    let rel = input.trim_end_matches('/').to_string();
    if meta.is_dir() {
        let mut names: Vec<String> = std::fs::read_dir(&path)
            .ok()?
            .filter_map(Result::ok)
            .map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    format!("{name}/")
                } else {
                    name
                }
            })
            .collect();
        names.sort();
        let truncated = names.len() > MAX_DIR_ENTRIES;
        names.truncate(MAX_DIR_ENTRIES);
        return Some(Attachment {
            path: format!("{rel}/"),
            sha256: None,
            content: names.join("\n"),
            truncated,
        });
    }
    let bytes = std::fs::read(&path).ok()?;
    if bytes[..bytes.len().min(8192)].contains(&0) {
        return Some(Attachment {
            path: rel,
            sha256: Some(lumo_tools::sha256_hex(&bytes)),
            content: format!("(binary file, {} bytes)", bytes.len()),
            truncated: false,
        });
    }
    let truncated = bytes.len() > MAX_FILE_BYTES;
    let mut end = bytes.len().min(MAX_FILE_BYTES);
    while end > 0 && end < bytes.len() && (bytes[end] & 0xC0) == 0x80 {
        end -= 1;
    }
    Some(Attachment {
        path: rel,
        sha256: Some(lumo_tools::sha256_hex(&bytes)),
        content: String::from_utf8_lossy(&bytes[..end]).into_owned(),
        truncated,
    })
}

/// What the model sees for a user message with attachments.
pub fn model_content(text: &str, attachments: &[Attachment]) -> String {
    let mut s = text.to_string();
    for a in attachments {
        s.push_str(&format!(
            "\n\n<attached path=\"{}\"{}>\n{}\n</attached>",
            a.path,
            if a.truncated {
                " truncated=\"true\""
            } else {
                ""
            },
            a.content.trim_end_matches('\n')
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attaches_files_and_dirs_inside_root_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/a.rs"), "fn a() {}\n").unwrap();
        let text = "explain @src/a.rs, and @src/ and @alice and @../../etc/passwd @src/a.rs";
        let got = attach(dir.path(), text);
        let paths: Vec<_> = got.iter().map(|a| a.path.as_str()).collect();
        assert_eq!(paths, ["src/a.rs", "src/"]);
        assert_eq!(got[0].content, "fn a() {}\n");
        assert!(got[0].sha256.is_some());
        assert_eq!(got[1].content, "a.rs");
        let content = model_content("hi", &got[..1]);
        assert!(content.ends_with("<attached path=\"src/a.rs\">\nfn a() {}\n</attached>"));
    }

    #[test]
    fn quoted_mentions() {
        assert_eq!(
            mentioned("see @\"my notes.md\" and @a.rs, not me@x.com"),
            ["my notes.md", "a.rs,"]
        );
    }
}
