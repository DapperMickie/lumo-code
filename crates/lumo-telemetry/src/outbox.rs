//! Events built but not yet sent, kept on disk so that a failed request, a quit before the batch
//! went out, or a crash doesn't lose them.
//!
//! Each run keeps its own file in `telemetry-outbox/` (`telemetry-dry-run-outbox/` for dry runs),
//! locked for as long as the run lives. When a run starts it takes over the files of runs that
//! have ended (their lock is free) and sends their events with its own, keeping their original
//! timestamps. The folder only exists once a run has events to keep and the account hasn't said
//! no; its first no deletes it.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The most events kept; past this, the oldest are dropped. Far more than a few days offline.
pub const MAX: usize = 500;

pub struct Outbox {
    dir: PathBuf,
    /// This run's file, locked while it lives, while there are events to keep. Made when one
    /// comes and removed once all are sent, so a run that ends without cleaning up (as `-p`
    /// does, with `process::exit`) leaves nothing behind when everything went.
    file: Option<(File, PathBuf)>,
    events: Vec<Value>,
}

impl Outbox {
    /// The folder for real runs or dry runs in `home`.
    pub fn dir(home: &Path, dry_run: bool) -> PathBuf {
        home.join(if dry_run {
            "telemetry-dry-run-outbox"
        } else {
            "telemetry-outbox"
        })
    }

    /// Delete every queued event in `home`, real and dry-run, those of runs still going
    /// included: the user opted out, and nothing recorded before may go out later.
    pub fn forget(home: &Path) {
        for dry_run in [false, true] {
            let _ = std::fs::remove_dir_all(Self::dir(home, dry_run));
        }
    }

    /// Drop this run's events and its file, after an opt-out.
    pub fn clear(&mut self) {
        self.events.clear();
        self.save();
    }

    /// This run's outbox in `dir`, with the events of runs that ended before sending theirs.
    pub fn open(dir: &Path) -> Self {
        let mut events = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                events.extend(take(&entry.path()));
            }
        }
        let mut outbox = Self {
            dir: dir.to_path_buf(),
            file: None,
            events,
        };
        outbox.trim();
        outbox.save();
        outbox
    }

    pub fn events(&self) -> &[Value] {
        &self.events
    }

    pub fn push(&mut self, event: Value) {
        self.events.push(event);
        self.trim();
        self.save();
    }

    /// The first `n` events were sent.
    pub fn sent(&mut self, n: usize) {
        self.events.drain(..n.min(self.events.len()));
        self.save();
    }

    fn trim(&mut self) {
        let over = self.events.len().saturating_sub(MAX);
        self.events.drain(..over);
    }

    /// Write the events to this run's file, or remove it when there are none. A file that can't
    /// be written only means they're lost if this run ends before sending them.
    fn save(&mut self) {
        if self.events.is_empty() {
            if let Some((file, path)) = self.file.take() {
                // Emptied first: a run taking it over between the two finds nothing to resend.
                let _ = file.set_len(0);
                drop(file);
                let _ = std::fs::remove_file(path);
            }
            return;
        }
        if self.file.is_none() {
            self.file = create(&self.dir);
        }
        let Some((file, _)) = &mut self.file else {
            return;
        };
        let body = serde_json::to_vec(&self.events).unwrap_or_default();
        let _ = file
            .set_len(0)
            .and_then(|()| file.seek(SeekFrom::Start(0)))
            .and_then(|_| file.write_all(&body))
            .and_then(|()| file.sync_data());
    }
}

/// A new, locked file for this run in `dir`.
fn create(dir: &Path) -> Option<(File, PathBuf)> {
    std::fs::create_dir_all(dir).ok()?;
    let path = dir.join(format!("{}.json", uuid::Uuid::new_v4()));
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .ok()?;
    file.lock().ok()?;
    Some((file, path))
}

/// The events in another run's file, if that run has ended: its lock is free. Emptied before
/// it's removed, so a run that takes it at the same moment finds nothing to send twice.
fn take(path: &Path) -> Vec<Value> {
    if path.extension().is_none_or(|e| e != "json") {
        return vec![];
    }
    let Ok(mut file) = OpenOptions::new().read(true).write(true).open(path) else {
        return vec![];
    };
    if file.try_lock().is_err() {
        return vec![];
    }
    let mut body = String::new();
    let _ = file.read_to_string(&mut body);
    let events = serde_json::from_str::<Vec<Value>>(&body).unwrap_or_default();
    let _ = file.set_len(0);
    drop(file);
    let _ = std::fs::remove_file(path);
    events
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn files(dir: &Path) -> usize {
        std::fs::read_dir(dir).map_or(0, |d| d.count())
    }

    #[test]
    fn keeps_events_on_disk_until_sent() {
        let home = tempfile::tempdir().unwrap();
        let dir = Outbox::dir(home.path(), false);
        let mut a = Outbox::open(&dir);
        a.push(json!(1));
        a.push(json!(2));
        a.sent(1);
        assert_eq!(a.events(), [json!(2)]);

        // A run that's still going keeps its events.
        let b = Outbox::open(&dir);
        assert!(b.events().is_empty());
        drop(b);

        // Once it ends, the next run picks them up, and its file is gone.
        drop(a);
        let c = Outbox::open(&dir);
        assert_eq!(c.events(), [json!(2)]);
        drop(c);
        assert_eq!(files(&dir), 1, "c still holds the event");
    }

    #[test]
    fn an_empty_outbox_leaves_no_file() {
        let home = tempfile::tempdir().unwrap();
        let dir = Outbox::dir(home.path(), true);
        let mut a = Outbox::open(&dir);
        a.push(json!(1));
        assert_eq!(files(&dir), 1);
        a.sent(1);
        // Gone before the run ends, which may skip destructors.
        assert_eq!(files(&dir), 0);
        a.push(json!(2));
        assert_eq!(files(&dir), 1);
        std::mem::forget(a);
    }

    #[test]
    fn drops_the_oldest_past_the_limit() {
        let home = tempfile::tempdir().unwrap();
        let mut a = Outbox::open(&Outbox::dir(home.path(), false));
        for i in 0..MAX + 3 {
            a.push(json!(i));
        }
        assert_eq!(a.events().len(), MAX);
        assert_eq!(a.events()[0], json!(3));
    }
}
