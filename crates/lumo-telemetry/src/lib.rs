//! Usage events from Lumo Code to Proton Analytics, in the same format and to the same endpoint
//! (`data/v1/telemetry`) as the Lumo web app's `lumo-*` events.
//!
//! Nothing is sent unless the user is signed in to a Proton account whose `Telemetry` setting is
//! on, and no local opt-out applies (see [`consent`]). Sending happens on a background task:
//! [`Telemetry::send`] never waits. Events wait on disk until they're sent (see [`outbox`]), so a
//! failed request, a quit before the batch went out or a crash doesn't lose them: they go with
//! the next try, or the next run.
//!
//! For development, `LUMO_TELEMETRY=dry-run` builds and logs events without sending anything
//! or asking the account, and `LUMO_TELEMETRY_LOG=<file>` logs every batch either way.

pub mod consent;
pub mod event;
mod outbox;
pub mod payload;
mod state;
mod worker;

use std::path::PathBuf;
use std::time::Duration;

use lumo_auth::Account;
use tokio::sync::{mpsc, oneshot};

pub use event::{
    BUILTIN_TOOLS, Common, Compacted, ConnectorAdded, ConnectorRemoved, Event, SessionEnded,
    SessionStarted, Surface, tool_label,
};

use worker::{ApiSink, DryRun, Log, Msg, Sink, Worker};

/// Events waiting for the account's answer or the next batch, beyond which new ones are dropped.
const QUEUE: usize = 64;

pub struct Options {
    /// `~/.lumo`: the config, the install id and the saved tokens.
    pub home: PathBuf,
    /// The signed-in account. Without one, nothing is sent.
    pub account: Option<Account>,
    pub common: Common,
}

/// A handle to the sender; cheap to clone, and a no-op when telemetry is off.
#[derive(Clone, Default)]
pub struct Telemetry {
    tx: Option<mpsc::Sender<Msg>>,
}

impl Telemetry {
    /// Telemetry that sends nothing.
    pub fn off() -> Self {
        Self::default()
    }

    /// Start the sender on the current tokio runtime, or return [`Telemetry::off`] when a local
    /// opt-out applies or no one is signed in.
    pub fn start(options: Options) -> Self {
        let env = |k: &str| std::env::var(k).ok();
        let local = consent::local(env, &options.home);
        let dry_run = local == consent::Local::DryRun;
        let log = worker::log_path(env, &options.home, dry_run).map(Log::new);
        match (local, options.account) {
            (consent::Local::Off(_), _) => {
                // Opted out here: nothing recorded before may go out later either.
                forget(&options.home);
                Self::off()
            }
            (consent::Local::DryRun, account) => {
                let app_version =
                    account.map_or_else(app_version, |a| a.api().app_version().into());
                let files = Files::new(&options.home, true);
                Self::spawn(DryRun, app_version, files, options.common, log)
            }
            (consent::Local::AskAccount, None) => Self::off(),
            (consent::Local::AskAccount, Some(account)) => {
                let app_version = account.api().app_version().to_string();
                let files = Files::new(&options.home, false);
                let sink = ApiSink::new(options.home, account);
                Self::spawn(sink, app_version, files, options.common, log)
            }
        }
    }

    fn spawn(
        sink: impl Sink,
        app_version: String,
        files: Files,
        common: Common,
        log: Option<Log>,
    ) -> Self {
        let (tx, rx) = mpsc::channel(QUEUE);
        let worker = Worker {
            sink,
            home: files.home,
            common,
            context: payload::Context::detect(app_version),
            state: files.state,
            outbox: files.outbox,
            log,
        };
        tokio::spawn(worker.run(rx));
        Self { tx: Some(tx) }
    }

    /// Whether events may be sent this run (the account may still say no).
    pub fn is_on(&self) -> bool {
        self.tx.is_some()
    }

    /// Queue an event. Never waits; drops it if the queue is full.
    pub fn send(&self, event: Event) {
        if let Some(tx) = &self.tx {
            let _ = tx.try_send(Msg::Event(event));
        }
    }

    /// Send what's waiting, waiting at most `limit`, for the end of a run. The limit covers
    /// handing the request over too: the queue may be full while the worker is busy sending.
    pub async fn finish(&self, limit: Duration) {
        let Some(tx) = &self.tx else { return };
        let (done, wait) = oneshot::channel();
        let _ = tokio::time::timeout(limit, async {
            if tx.send(Msg::Flush(done)).await.is_ok() {
                let _ = wait.await;
            }
        })
        .await;
    }
}

/// Where a run keeps what it remembers: real runs and dry runs apart, so trying a dry run never
/// uses up the day's real `daily-active` or sends a dry run's events.
struct Files {
    home: PathBuf,
    state: PathBuf,
    outbox: PathBuf,
}

impl Files {
    fn new(home: &std::path::Path, dry_run: bool) -> Self {
        Self {
            home: home.to_path_buf(),
            state: state::State::path(home, dry_run),
            outbox: outbox::Outbox::dir(home, dry_run),
        }
    }
}

/// Delete every event queued in `home` and not sent yet, and the install id. For opting out,
/// and for signing out: events recorded with one account's consent never go out with another's,
/// and nothing telemetry made is left behind.
pub fn forget(home: &std::path::Path) {
    outbox::Outbox::forget(home);
    for dry_run in [false, true] {
        let _ = std::fs::remove_file(state::State::path(home, dry_run));
    }
}

/// `x-pm-appversion` as the account's API client would send it, for a dry run without one.
fn app_version() -> String {
    format!("{}@{}", lumo_auth::client_id(), lumo_auth::app_version())
}

#[cfg(test)]
mod tests;
