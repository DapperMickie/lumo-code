//! Tool lists as last seen, in `$LUMO_HOME/mcp/cache/<name>-<fingerprint>.json`, so sessions
//! don't wait for servers to start. Changing a server's settings changes the fingerprint.

use std::path::{Path, PathBuf};

use lumo_core::mcp::{Server, fingerprint};

use crate::Listing;

fn path(home: &Path, server: &Server) -> PathBuf {
    home.join("mcp/cache")
        .join(format!("{}-{}.json", server.name, fingerprint(server)))
}

pub fn load(home: &Path, server: &Server) -> Option<Listing> {
    let bytes = std::fs::read(path(home, server)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save(home: &Path, server: &Server, listing: &Listing) {
    let p = path(home, server);
    if load(home, server).as_ref() == Some(listing) {
        return;
    }
    let Some(dir) = p.parent() else { return };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        let prefix = format!("{}-", server.name);
        for e in entries.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            let stale = n
                .strip_prefix(&prefix)
                .and_then(|r| r.strip_suffix(".json"))
                .is_some_and(|fp| fp.len() == 16 && fp.bytes().all(|b| b.is_ascii_hexdigit()));
            if stale && e.path() != p {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    if let Ok(json) = serde_json::to_vec_pretty(listing) {
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}
