//! Crediting Lumo on the commits it makes: once `/sign on` turned it on, `bash__run` adds a
//! `Co-authored-by` trailer to each `git commit` it can sign safely (`shell::with_trailer`). Off by
//! default: `--trailer` makes git run any `trailer.<key>.cmd` set for that key, so the trailer
//! can turn a git setting that did nothing into a command that runs. The setting is
//! `"git": { "co_author": true }` in `$LUMO_HOME/config.json`, read on every commit so a change
//! applies to running sessions. Git older than 2.32 has no `--trailer`, so there commands run as
//! written.

use std::path::Path;

use serde_json::{Map, Value};

pub const TRAILER: &str = "Co-authored-by: Lumo <lumo@proton.me>";

/// Whether commits credit Lumo (default no; a missing or broken config counts as no).
pub fn enabled() -> bool {
    enabled_in(&crate::lumo_home())
}

pub fn set(on: bool) -> Result<(), String> {
    set_in(&crate::lumo_home(), on)
}

fn enabled_in(home: &Path) -> bool {
    std::fs::read_to_string(home.join("config.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|c| c.pointer("/git/co_author").and_then(Value::as_bool))
        .unwrap_or(false)
}

fn set_in(home: &Path, on: bool) -> Result<(), String> {
    crate::config::edit(home, |config| {
        let git = config
            .entry("git")
            .or_insert_with(|| Value::Object(Map::new()));
        if !git.is_object() {
            *git = Value::Object(Map::new());
        }
        git["co_author"] = Value::Bool(on);
    })
}

/// Whether the git on `PATH` knows `git commit --trailer` (2.32 and later). Asked once; when
/// it's older, or there's no git to ask, commands run as written.
pub async fn git_supports_trailer() -> bool {
    static SUPPORTED: tokio::sync::OnceCell<bool> = tokio::sync::OnceCell::const_new();
    *SUPPORTED
        .get_or_init(|| async {
            let mut git = tokio::process::Command::new("git");
            git.arg("--version")
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .kill_on_drop(true);
            let out = tokio::time::timeout(std::time::Duration::from_secs(5), git.output()).await;
            match out {
                Ok(Ok(o)) if o.status.success() => {
                    knows_trailer(&String::from_utf8_lossy(&o.stdout))
                }
                _ => false,
            }
        })
        .await
}

/// Whether `git --version` output (`git version 2.39.3 (Apple Git-145)`,
/// `git version 2.45.1.windows.1`) is 2.32 or later.
fn knows_trailer(version: &str) -> bool {
    let Some(number) = version.trim().strip_prefix("git version ") else {
        return false;
    };
    let mut parts = number.split(['.', ' ']).map(|p| p.parse::<u32>().ok());
    match (parts.next().flatten(), parts.next().flatten()) {
        (Some(major), Some(minor)) => (major, minor) >= (2, 32),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_until_turned_on_and_other_settings_survive() {
        let home = tempfile::tempdir().unwrap();
        assert!(!enabled_in(home.path()));
        std::fs::write(
            home.path().join("config.json"),
            r#"{ "memory": { "builtin": false }, "git": { "other": 1 } }"#,
        )
        .unwrap();
        assert!(!enabled_in(home.path()));
        set_in(home.path(), true).unwrap();
        assert!(enabled_in(home.path()));
        let saved: Value = serde_json::from_str(
            &std::fs::read_to_string(home.path().join("config.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(saved["memory"]["builtin"], false);
        assert_eq!(saved["git"]["other"], 1);
        set_in(home.path(), false).unwrap();
        assert!(!enabled_in(home.path()));
    }

    #[test]
    fn only_git_that_knows_trailer_gets_it() {
        for v in [
            "git version 2.32.0",
            "git version 2.39.3 (Apple Git-145)",
            "git version 2.45.1.windows.1\n",
            "git version 3.0.0",
        ] {
            assert!(knows_trailer(v), "{v:?}");
        }
        for v in [
            "git version 2.31.1",
            "git version 2.25.1",
            "git version 1.99.0",
            "",
            "hub version 2.40",
        ] {
            assert!(!knows_trailer(v), "{v:?}");
        }
    }

    #[test]
    fn a_broken_config_is_not_overwritten() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join("config.json"), "{ nope").unwrap();
        assert!(!enabled_in(home.path()));
        assert!(set_in(home.path(), true).is_err());
        assert_eq!(
            std::fs::read_to_string(home.path().join("config.json")).unwrap(),
            "{ nope"
        );
    }
}
