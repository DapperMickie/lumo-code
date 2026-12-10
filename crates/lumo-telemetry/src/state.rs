//! What telemetry remembers between runs, in `~/.lumo/telemetry.json`: this install's random id
//! (`zId`) and the last day it was counted as active. Written when a run counts the day, which
//! may be before the account has answered; any opt-out, or signing out, deletes it with the
//! queued events (see [`crate::forget`]), so the next id is a new one.
//!
//! A dry run keeps its own file, so trying it never uses up the day's real
//! `lumo-code-daily-active`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub z_id: String,
    /// Local date (`YYYY-MM-DD`) of the last `lumo-code-daily-active`.
    #[serde(default)]
    pub last_active: String,
    #[serde(skip)]
    path: PathBuf,
}

impl State {
    /// Where the state lives in `home`, for real runs or dry runs.
    pub fn path(home: &Path, dry_run: bool) -> PathBuf {
        home.join(if dry_run {
            "telemetry-dry-run.json"
        } else {
            "telemetry.json"
        })
    }

    /// The state saved at `path`, or a new install id when there is none (or it can't be read).
    pub fn load(path: PathBuf) -> Self {
        let mut state = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<State>(&s).ok())
            .filter(|s| !s.z_id.is_empty())
            .unwrap_or_else(|| State {
                z_id: uuid::Uuid::new_v4().to_string(),
                ..Default::default()
            });
        state.path = path;
        state
    }

    /// Whether `today` hasn't been counted yet; marks it counted. Marking it as soon as the
    /// event is built is safe because the event then waits in the outbox until it's sent, and
    /// it keeps two runs started the same day from both counting it. A file that can't be
    /// written only means the day may be counted again.
    pub fn first_launch_on(&mut self, today: &str) -> bool {
        if self.last_active == today {
            return false;
        }
        self.last_active = today.to_string();
        let _ = self.save();
        true
    }

    fn save(&self) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_each_day_once_and_keeps_the_install_id() {
        let home = tempfile::tempdir().unwrap();
        let mut s = State::load(State::path(home.path(), false));
        let id = s.z_id.clone();
        assert!(!home.path().join("telemetry.json").exists());

        assert!(s.first_launch_on("2026-11-27"));
        assert!(!s.first_launch_on("2026-11-27"));

        let mut again = State::load(State::path(home.path(), false));
        assert_eq!(again.z_id, id);
        assert!(!again.first_launch_on("2026-11-27"));
        assert!(again.first_launch_on("2026-11-28"));
    }

    #[test]
    fn a_dry_run_leaves_the_real_day_alone() {
        let home = tempfile::tempdir().unwrap();
        let mut dry = State::load(State::path(home.path(), true));
        assert!(dry.first_launch_on("2026-11-27"));
        assert!(!home.path().join("telemetry.json").exists());

        let mut real = State::load(State::path(home.path(), false));
        assert!(real.first_launch_on("2026-11-27"));
        assert_ne!(real.z_id, dry.z_id);
    }
}
