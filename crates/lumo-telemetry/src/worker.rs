//! The background task: wait for the account's answer, then turn events into batches and send
//! them, never holding up the session.

use std::future::Future;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Local;
use lumo_auth::{Account, Api, ApiError, store};
use serde_json::Value;
use tokio::sync::{Mutex, mpsc, oneshot};

use crate::consent::{self, Answer};
use crate::event::{Common, Event};
use crate::outbox::Outbox;
use crate::payload::{self, Context};
use crate::state::State;

/// Send once this many events are waiting (and the most sent in one request)…
pub const BATCH: usize = 20;
/// …or this long after the last send. A failed send is tried again this often.
pub const INTERVAL: Duration = Duration::from_secs(30);
const SETTINGS_TIMEOUT: Duration = Duration::from_secs(10);
const POST_TIMEOUT: Duration = Duration::from_secs(10);

pub enum Msg {
    Event(Event),
    /// Send what's waiting, then answer.
    Flush(oneshot::Sender<()>),
}

/// Where batches go.
pub trait Sink: Send + Sync + 'static {
    /// Whether the account allows usage data.
    fn allowed(&self) -> impl Future<Output = Answer> + Send;
    /// Send one batch; `Err` with a short reason for the log.
    fn post(&self, body: &Value) -> impl Future<Output = Result<(), String>> + Send;
}

/// The real thing: `data/v1/telemetry` with the signed-in account.
pub struct ApiSink {
    home: PathBuf,
    account: Mutex<Account>,
}

impl ApiSink {
    pub fn new(home: PathBuf, account: Account) -> Self {
        Self {
            home,
            account: Mutex::new(account),
        }
    }
}

impl ApiSink {
    /// Make a request with the account's tokens. On a 401, pick up the newer tokens the session
    /// syncer saved and try once more: never refresh here, the syncer owns refreshing. Only the
    /// same user's tokens are taken, so events recorded with one account's consent never go out
    /// with another's.
    async fn call<T, F, Fut>(&self, request: F) -> anyhow::Result<T>
    where
        F: Fn(Api) -> Fut,
        Fut: Future<Output = anyhow::Result<T>>,
    {
        let mut account = self.account.lock().await;
        let first = request(account.api()).await;
        let expired = matches!(&first, Err(e) if e.downcast_ref::<ApiError>().is_some_and(|a| a.status == 401));
        if !expired {
            return first;
        }
        match newer(&account, store::load(&self.home).ok().flatten()) {
            Some(saved) => {
                *account = saved;
                request(account.api()).await
            }
            None => first,
        }
    }
}

/// `saved` if it holds other tokens for the same user than `current`.
fn newer(current: &Account, saved: Option<Account>) -> Option<Account> {
    saved.filter(|s| s.user_id == current.user_id && s.tokens != current.tokens)
}

impl Sink for ApiSink {
    async fn allowed(&self) -> Answer {
        let settings = self
            .call(async |api| within(SETTINGS_TIMEOUT, api.get_once("core/v4/settings")).await)
            .await;
        match settings {
            Ok(settings) if consent::account_allows(&settings) => Answer::Yes,
            Ok(_) => Answer::No,
            Err(_) => Answer::Unknown,
        }
    }

    async fn post(&self, body: &Value) -> Result<(), String> {
        self.call(async |api| within(POST_TIMEOUT, api.post_once("data/v1/telemetry", body)).await)
            .await
            .map(|_| ())
            .map_err(|e| format!("{e:#}"))
    }
}

/// `request`, failing if it takes longer than `limit`.
async fn within<T>(
    limit: Duration,
    request: impl Future<Output = anyhow::Result<T>>,
) -> anyhow::Result<T> {
    tokio::time::timeout(limit, request)
        .await
        .unwrap_or_else(|_| Err(anyhow::anyhow!("timed out")))
}

/// `LUMO_TELEMETRY=dry-run`: everything but the request.
pub struct DryRun;

impl Sink for DryRun {
    async fn allowed(&self) -> Answer {
        Answer::Yes
    }

    async fn post(&self, _body: &Value) -> Result<(), String> {
        Ok(())
    }
}

/// Appends each batch and how it went to a file, for checking what is sent.
pub struct Log(PathBuf);

impl Log {
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    fn write(&self, body: &Value, outcome: &Result<(), String>) {
        let line = serde_json::json!({
            "at": Local::now().to_rfc3339(),
            "outcome": match outcome { Ok(()) => "sent".to_string(), Err(e) => e.clone() },
            "body": body,
        });
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.0)
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

pub struct Worker<S> {
    pub sink: S,
    pub common: Common,
    pub context: Context,
    /// `~/.lumo`, where the local opt-outs are read and the outboxes kept.
    pub home: PathBuf,
    /// The state file; see [`State::path`].
    pub state: PathBuf,
    /// The outbox folder; see [`Outbox::dir`].
    pub outbox: PathBuf,
    pub log: Option<Log>,
}

impl<S: Sink> Worker<S> {
    pub async fn run(self, mut rx: mpsc::Receiver<Msg>) {
        // Unknown (offline, or a stale token): keep events in the outbox all the same. Each send
        // asks again first, so they go once the account says yes, here or in a later run, and
        // are deleted as soon as it says no.
        if self.sink.allowed().await == Answer::No {
            return self.opted_out(None, rx).await;
        }
        let mut state = State::load(self.state.clone());
        let mut outbox = Outbox::open(&self.outbox);
        // Set while sending fails, so new events wait for the next try instead of each trying.
        let mut failing = false;
        let mut tick = tokio::time::interval(INTERVAL);
        tick.tick().await;
        loop {
            tokio::select! {
                msg = rx.recv() => match msg {
                    Some(Msg::Event(event)) => {
                        if let Some(e) = self.build(&mut state, &event) {
                            outbox.push(e);
                        }
                        if outbox.events().len() >= BATCH && !failing {
                            match self.flush(&mut outbox).await {
                                Flushed::OptedOut => return self.opted_out(Some(outbox), rx).await,
                                f => failing = f == Flushed::Failed,
                            }
                        }
                    }
                    Some(Msg::Flush(done)) => {
                        let flushed = self.flush(&mut outbox).await;
                        let _ = done.send(());
                        match flushed {
                            Flushed::OptedOut => return self.opted_out(Some(outbox), rx).await,
                            f => failing = f == Flushed::Failed,
                        }
                    }
                    None => {
                        if self.flush(&mut outbox).await == Flushed::OptedOut {
                            self.opted_out(Some(outbox), rx).await;
                        }
                        return;
                    }
                },
                _ = tick.tick() => match self.flush(&mut outbox).await {
                    Flushed::OptedOut => return self.opted_out(Some(outbox), rx).await,
                    f => failing = f == Flushed::Failed,
                },
            }
        }
    }

    /// The user opted out: forget everything queued, this run's events and every other
    /// run's, and the install id, and send nothing more.
    async fn opted_out(&self, outbox: Option<Outbox>, rx: mpsc::Receiver<Msg>) {
        if let Some(mut outbox) = outbox {
            outbox.clear();
        }
        crate::forget(&self.home);
        drain(rx).await;
    }

    /// Whether events may go out right now. Asked before every send, so turning telemetry off
    /// (here or in the account) stops a run that's already going.
    async fn consent(&self) -> Answer {
        let env = |k: &str| std::env::var(k).ok();
        match consent::local(env, &self.home) {
            consent::Local::Off(_) => Answer::No,
            consent::Local::DryRun | consent::Local::AskAccount => self.sink.allowed().await,
        }
    }

    fn build(&self, state: &mut State, event: &Event) -> Option<Value> {
        let now = Local::now();
        if *event == Event::DailyActive
            && !state.first_launch_on(&now.format("%Y-%m-%d").to_string())
        {
            return None;
        }
        Some(payload::event(
            &state.z_id,
            &uuid::Uuid::new_v4().to_string(),
            event.name(),
            event.data(&self.common),
            &self.context,
            &now,
        ))
    }

    /// Send what's in the outbox, a batch at a time, until it's empty or a send fails; what
    /// isn't sent stays for the next try, or the next run. Consent is checked first.
    async fn flush(&self, outbox: &mut Outbox) -> Flushed {
        if outbox.events().is_empty() {
            return Flushed::Done;
        }
        match self.consent().await {
            Answer::Yes => {}
            Answer::No => return Flushed::OptedOut,
            Answer::Unknown => return Flushed::Failed,
        }
        while !outbox.events().is_empty() {
            let n = outbox.events().len().min(BATCH);
            let body = payload::batch(outbox.events()[..n].to_vec());
            let outcome = self.sink.post(&body).await;
            if let Some(log) = &self.log {
                log.write(&body, &outcome);
            }
            if outcome.is_err() {
                return Flushed::Failed;
            }
            outbox.sent(n);
        }
        Flushed::Done
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flushed {
    Done,
    /// Something is left to send: a send failed, or consent couldn't be checked.
    Failed,
    OptedOut,
}

/// Take events without sending or keeping them, answering flushes so the session never waits.
async fn drain(mut rx: mpsc::Receiver<Msg>) {
    while let Some(msg) = rx.recv().await {
        if let Msg::Flush(done) = msg {
            let _ = done.send(());
        }
    }
}

/// Where the log goes: `LUMO_TELEMETRY_LOG`, or for a dry run `~/.lumo/telemetry.log`.
pub fn log_path(
    env: impl Fn(&str) -> Option<String>,
    home: &Path,
    dry_run: bool,
) -> Option<PathBuf> {
    env("LUMO_TELEMETRY_LOG")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| dry_run.then(|| home.join("telemetry.log")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(user: &str, token: &str) -> Account {
        serde_json::from_value(serde_json::json!({
            "user_id": user, "email": "", "name": "", "api_url": "", "client_id": "",
            "tokens": {"uid": "u", "access_token": token, "refresh_token": "r"},
            "master_key": "", "signed_in_at": 0,
        }))
        .unwrap()
    }

    #[test]
    fn takes_only_the_same_users_newer_tokens() {
        let current = account("alice", "old");
        assert!(newer(&current, Some(account("alice", "new"))).is_some());
        assert!(
            newer(&current, Some(account("alice", "old"))).is_none(),
            "nothing newer"
        );
        assert!(
            newer(&current, Some(account("bob", "new"))).is_none(),
            "another account"
        );
        assert!(newer(&current, None).is_none(), "signed out");
    }
}
