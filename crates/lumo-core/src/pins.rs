//! What `allow` rules approved, for tools whose servers can change them (as Lumo Desktop's pinned
//! approvals, MR lumo/lumo-desktop!181).
//!
//! A rule like `mcp-github__*` was written for the tools as the user saw them. A server can later
//! change a tool's description, schema or hints, and the rule would still let the new tool run,
//! past the exposure gate too. So the first time a rule covers such a tool, its definition's hash
//! (`Tool::pin`) is saved here at once, in `$LUMO_HOME/mcp/pins.json`; while the tool's hash
//! differs from the pinned one the rule doesn't cover it, and approving the call pins the new one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn path() -> PathBuf {
    crate::lumo_home().join("mcp/pins.json")
}

/// The pins, none if there's no file yet; `None` if it can't be read, so nothing is covered.
fn load(path: &Path) -> Option<BTreeMap<String, String>> {
    match std::fs::read(path) {
        Ok(raw) => serde_json::from_slice(&raw).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(BTreeMap::new()),
        Err(_) => None,
    }
}

fn save(path: &Path, pins: &BTreeMap<String, String>) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec_pretty(pins)?)?;
    std::fs::rename(&tmp, path)
}

/// Whether an `allow` rule may cover the tool `key` whose definition hashes to `fingerprint`:
/// yes if it's the pinned one, or if nothing is pinned yet and pinning it now works. A file
/// that can't be read or written covers nothing, so the call asks.
pub(crate) fn covers(key: &str, fingerprint: &str) -> bool {
    covers_in(&path(), key, fingerprint)
}

/// Pin `fingerprint` for `key`, after the user approved a call to the tool as it is now.
pub(crate) fn pin(key: &str, fingerprint: &str) {
    pin_in(&path(), key, fingerprint);
}

fn covers_in(path: &Path, key: &str, fingerprint: &str) -> bool {
    let Some(mut pins) = load(path) else {
        return false;
    };
    match pins.get(key) {
        Some(pinned) => pinned == fingerprint,
        None => {
            pins.insert(key.into(), fingerprint.into());
            save(path, &pins).is_ok()
        }
    }
}

/// Leaves a file it can't read as it is, rather than replacing everyone's pins with this one.
fn pin_in(path: &Path, key: &str, fingerprint: &str) {
    if let Some(mut pins) = load(path) {
        pins.insert(key.into(), fingerprint.into());
        let _ = save(path, &pins);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pins_file_that_cant_be_read_or_written_covers_nothing() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("pins.json");
        std::fs::write(&path, "{not json").unwrap();
        assert!(!covers_in(&path, "mcp-gh__search@a", "one"), "corrupt");
        pin_in(&path, "mcp-gh__search@a", "one");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{not json",
            "left alone"
        );

        let dir = d.path().join("dir.json");
        std::fs::create_dir(&dir).unwrap();
        assert!(!covers_in(&dir, "mcp-gh__search@a", "one"), "unreadable");

        let blocked = d.path().join("file/pins.json");
        std::fs::write(d.path().join("file"), "").unwrap();
        assert!(
            !covers_in(&blocked, "mcp-gh__search@a", "one"),
            "a first pin that can't be saved"
        );
    }

    #[test]
    fn the_first_definition_a_rule_covers_is_pinned_at_once_and_others_arent_covered() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("mcp/pins.json");
        assert!(covers_in(&path, "mcp-gh__search@a", "one"));
        assert!(path.exists(), "pinned at first sight");
        assert!(covers_in(&path, "mcp-gh__search@a", "one"));
        assert!(!covers_in(&path, "mcp-gh__search@a", "two"));
        assert!(
            covers_in(&path, "mcp-gh__search@b", "two"),
            "another destination"
        );
        pin_in(&path, "mcp-gh__search@a", "two");
        assert!(covers_in(&path, "mcp-gh__search@a", "two"));
        assert!(!covers_in(&path, "mcp-gh__search@a", "one"));
    }
}
