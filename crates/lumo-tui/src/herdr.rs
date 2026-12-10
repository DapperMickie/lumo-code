//! Telling Herdr (herdr.dev), the terminal runtime for coding agents, what the session is doing,
//! when Lumo runs in one of its panes: working, blocked on an approval or a question, or idle,
//! with the command that resumes the session. Herdr shows it on the pane and can resume the
//! session after a restart. Outside Herdr this does nothing.
//!
//! Herdr keeps the session only for agents it knows itself, so the session and the context
//! window also go on the pane as display metadata (`lumo_session`, `lumo_context_window`), where
//! usage plugins can find them. Not the session's file: Herdr cuts token values at 80
//! characters.
//!
//! Reports go through `herdr pane report-agent` and `report-metadata`, in the background with a
//! time limit; a failed one is dropped. Only the latest of each waits to be sent: a state that's
//! already out of date isn't.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::process::Command;
use tokio::sync::watch;

use crate::app::Status;

const SOURCE: &str = "lumo";
const TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq)]
enum Report {
    State {
        state: &'static str,
        session: Option<String>,
    },
    Release,
}

/// What the pane's metadata says about the session.
#[derive(Clone, Debug, PartialEq)]
pub struct Meta {
    pub session: String,
    pub window: Option<u64>,
}

pub struct Herdr {
    bin: PathBuf,
    pane: String,
    latest: watch::Sender<Option<Report>>,
    meta: watch::Sender<Option<Meta>>,
    sender: tokio::task::JoinHandle<()>,
    /// The last sequence number used.
    seq: Arc<AtomicU64>,
}

impl Herdr {
    /// Set up when Lumo runs in a Herdr pane (`HERDR_ENV=1`, with the pane and the binary).
    pub fn from_env() -> Option<Self> {
        if std::env::var("HERDR_ENV").ok()? != "1" {
            return None;
        }
        let pane = std::env::var("HERDR_PANE_ID")
            .ok()
            .filter(|p| !p.is_empty())?;
        let bin = std::env::var_os("HERDR_BIN_PATH").filter(|b| !b.is_empty())?;
        Some(Self::new(bin.into(), pane))
    }

    fn new(bin: PathBuf, pane: String) -> Self {
        let (latest, mut rx) = watch::channel(None::<Report>);
        let (meta, mut meta_rx) = watch::channel(None::<Meta>);
        let seq = Arc::new(AtomicU64::new(0));
        let (b, p, s) = (bin.clone(), pane.clone(), seq.clone());
        let sender = tokio::spawn(async move {
            loop {
                let args = tokio::select! {
                    r = rx.changed() => match (r, rx.borrow_and_update().clone()) {
                        (Err(_), _) => break,
                        (Ok(()), None) => continue,
                        (Ok(()), Some(report)) => args(&p, &report, next_seq(&s)),
                    },
                    r = meta_rx.changed() => match (r, meta_rx.borrow_and_update().clone()) {
                        (Err(_), _) => break,
                        (Ok(()), None) => continue,
                        (Ok(()), Some(m)) => meta_args(&p, &m, next_seq(&s)),
                    },
                };
                send(&b, args).await;
            }
        });
        Self {
            bin,
            pane,
            latest,
            meta,
            sender,
            seq,
        }
    }

    /// Report the session's status; nothing is sent unless it changed.
    pub fn report(&self, status: Status, session: Option<&str>) {
        let state = match status {
            Status::Working => "working",
            Status::NeedsYou => "blocked",
            Status::Idle | Status::Unread => "idle",
        };
        let report = Report::State {
            state,
            session: session.map(str::to_string),
        };
        self.latest.send_if_modified(|r| {
            let changed = r.as_ref() != Some(&report);
            *r = Some(report);
            changed
        });
    }

    /// Describe the session on the pane; nothing is sent unless it changed.
    pub fn describe(&self, meta: Meta) {
        self.meta.send_if_modified(|m| {
            let changed = m.as_ref() != Some(&meta);
            *m = Some(meta);
            changed
        });
    }

    /// The user quit: tell Herdr the pane no longer runs Lumo. Waits for it, within the limit.
    pub async fn release(self) {
        self.sender.abort();
        let seq = next_seq(&self.seq);
        send(&self.bin, args(&self.pane, &Report::Release, seq)).await;
    }
}

/// Herdr ignores a report whose sequence number isn't above the last one it got, across
/// sessions and restarts, so it's the time in milliseconds, and above the last one used when
/// the clock hasn't moved on.
fn next_seq(last: &AtomicU64) -> u64 {
    let now = lumo_core::now_ms();
    let mut prev = last.load(Ordering::SeqCst);
    loop {
        let next = now.max(prev + 1);
        match last.compare_exchange_weak(prev, next, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return next,
            Err(p) => prev = p,
        }
    }
}

fn args(pane: &str, report: &Report, seq: u64) -> Vec<String> {
    let mut a: Vec<String> = match report {
        Report::State { .. } => vec!["pane".into(), "report-agent".into()],
        Report::Release => vec!["pane".into(), "release-agent".into()],
    };
    a.extend([
        pane.into(),
        "--source".into(),
        SOURCE.into(),
        "--agent".into(),
        SOURCE.into(),
    ]);
    if let Report::State { state, .. } = report {
        a.extend(["--state".into(), state.to_string()]);
    }
    a.extend(["--seq".into(), seq.to_string()]);
    if let Report::State {
        session: Some(id), ..
    } = report
    {
        a.extend(["--agent-session-id".into(), id.clone()]);
        a.extend(["--".into(), "lumo".into(), "--resume".into(), id.clone()]);
    }
    a
}

fn meta_args(pane: &str, m: &Meta, seq: u64) -> Vec<String> {
    let mut a: Vec<String> = ["pane", "report-metadata", pane, "--source", SOURCE]
        .into_iter()
        .chain(["--agent", SOURCE])
        .map(str::to_string)
        .collect();
    a.extend(["--seq".into(), seq.to_string()]);
    a.extend(["--token".into(), format!("lumo_session={}", m.session)]);
    match m.window {
        Some(w) => a.extend(["--token".into(), format!("lumo_context_window={w}")]),
        None => a.extend(["--clear-token".into(), "lumo_context_window".into()]),
    }
    a
}

async fn send(bin: &PathBuf, args: Vec<String>) {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    lumo_tools::detach(&mut cmd);
    if let Ok(mut child) = cmd.spawn() {
        let _ = tokio::time::timeout(TIMEOUT, child.wait()).await;
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_report_carries_the_state_and_the_resume_command() {
        let state = Report::State {
            state: "idle",
            session: Some("0f1e2d".into()),
        };
        assert_eq!(
            args("w1:p2", &state, 7).join(" "),
            "pane report-agent w1:p2 --source lumo --agent lumo --state idle --seq 7 \
             --agent-session-id 0f1e2d -- lumo --resume 0f1e2d"
        );
        let early = Report::State {
            state: "working",
            session: None,
        };
        assert_eq!(
            args("w1:p2", &early, 8).join(" "),
            "pane report-agent w1:p2 --source lumo --agent lumo --state working --seq 8"
        );
        assert_eq!(
            args("w1:p2", &Report::Release, 9).join(" "),
            "pane release-agent w1:p2 --source lumo --agent lumo --seq 9"
        );
        let meta = Meta {
            session: "0f1e2d".into(),
            window: Some(131072),
        };
        assert_eq!(
            meta_args("w1:p2", &meta, 10).join(" "),
            "pane report-metadata w1:p2 --source lumo --agent lumo --seq 10 \
             --token lumo_session=0f1e2d --token lumo_context_window=131072"
        );
        let unknown = Meta {
            window: None,
            ..meta
        };
        assert!(
            meta_args("w1:p2", &unknown, 11)
                .join(" ")
                .ends_with("--clear-token lumo_context_window")
        );
    }

    #[tokio::test]
    async fn changes_are_sent_in_order_and_release_comes_last() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("log");
        let bin = dir.path().join("herdr");
        std::fs::write(
            &bin,
            format!("#!/bin/sh\necho \"$@\" >> '{}'\n", log.display()),
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let h = Herdr::new(bin, "w1:p2".into());
        let lines = || std::fs::read_to_string(&log).unwrap_or_default();
        let wait_for = |n: usize| async move {
            for _ in 0..100 {
                if lines().lines().count() >= n {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        h.report(Status::Working, None);
        wait_for(1).await;
        // Unchanged: not sent again.
        h.report(Status::Working, None);
        h.report(Status::NeedsYou, Some("abc"));
        wait_for(2).await;
        h.report(Status::Unread, Some("abc"));
        wait_for(3).await;
        let meta = Meta {
            session: "abc".into(),
            window: None,
        };
        h.describe(meta.clone());
        wait_for(4).await;
        // Unchanged: not sent again.
        h.describe(meta);
        h.release().await;

        let got: Vec<String> = lines().lines().map(str::to_string).collect();
        let field = |l: &str, name: &str| {
            let mut it = l.split(' ');
            it.find(|w| *w == name);
            it.next().unwrap_or_default().to_string()
        };
        let states: Vec<String> = got.iter().map(|l| field(l, "--state")).collect();
        assert_eq!(states, ["working", "blocked", "idle", "", ""]);
        assert!(got[3].starts_with("pane report-metadata w1:p2"));
        assert!(got[4].starts_with("pane release-agent w1:p2"));
        assert!(got[2].ends_with("-- lumo --resume abc"));
        let seqs: Vec<u64> = got
            .iter()
            .map(|l| field(l, "--seq").parse().unwrap())
            .collect();
        assert!(seqs.windows(2).all(|w| w[0] < w[1]), "{seqs:?}");
    }
}
