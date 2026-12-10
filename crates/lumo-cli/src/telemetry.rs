//! Turns what the engine does into telemetry events, by reading its event stream on the way to
//! the front end, like the session syncer does. The front end sees the same stream either way.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lumo_core::{AgentHandle, ErrorKind, Event};
use lumo_telemetry::{Common, SessionEnded, SessionStarted, Surface, Telemetry};
use tokio::sync::mpsc;

/// Start telemetry. Off unless someone is signed in, the account allows it and no local
/// opt-out applies; see `lumo_telemetry::consent`.
pub fn start(account: Option<lumo_auth::Account>, surface: Surface, provider: &str) -> Telemetry {
    let common = Common::new(surface, crate::update::install_method(), provider);
    Telemetry::start(lumo_telemetry::Options {
        home: lumo_core::lumo_home(),
        account,
        common,
    })
}

/// [`start`] for a run that opens sessions (the UI, `-p`, ACP), which counts toward daily
/// actives. Subcommands such as `lumo mcp add` or `lumo hunt run` don't.
pub fn start_sessions(
    account: Option<lumo_auth::Account>,
    surface: Surface,
    provider: &str,
) -> Telemetry {
    let telemetry = start(account, surface, provider);
    telemetry.send(lumo_telemetry::Event::DailyActive);
    telemetry
}

/// Telemetry for a subcommand that has no account at hand: the saved one, as it is on disk.
/// Nothing is refreshed; events a stale token can't send wait for the next run.
pub fn start_saved(surface: Surface) -> Telemetry {
    let account = lumo_auth::store::load(&lumo_core::lumo_home())
        .ok()
        .flatten();
    start(account, surface, "")
}

/// How long the end of a run waits for the last telemetry events to go out. What isn't sent by
/// then goes with the next run.
pub const FLUSH: Duration = Duration::from_secs(2);

/// What the engine's stream doesn't say about how the session began.
pub struct Launch {
    pub forked: bool,
    pub first_run: bool,
}

/// Watch `handle`'s events and report the ones telemetry counts. The returned [`Tally`] sends
/// `session-ended` when the front end calls [`Tally::end`].
pub fn attach(telemetry: &Telemetry, handle: &mut AgentHandle, launch: Launch) -> Tally {
    if !telemetry.is_on() {
        return Tally::default();
    }
    let counts = Arc::new(Mutex::new(Counts::new()));
    let tally = Tally(Some(counts.clone()));
    let (tx, rx) = mpsc::unbounded_channel();
    let mut events = std::mem::replace(&mut handle.events, rx);
    let telemetry = telemetry.clone();
    tokio::spawn(async move {
        let mut started = false;
        while let Some(ev) = events.recv().await {
            if let Event::Session { info } = &ev
                && !started
            {
                started = true;
                telemetry.send(session_started(info, &launch));
            }
            if let Event::Compacted { trigger, .. } = &ev {
                telemetry.send(compacted(*trigger));
            }
            // Counted before the front end sees it, so whatever it saw before ending is in.
            counts.lock().unwrap().on(&ev);
            if tx.send(ev).is_err() {
                break;
            }
        }
    });
    tally
}

/// What a session did so far, for `session-ended`. A no-op when telemetry is off.
#[derive(Clone, Default)]
pub struct Tally(Option<Arc<Mutex<Counts>>>);

impl Tally {
    /// Send `session-ended`, once: `exit` says how the session ended (see
    /// [`SessionEnded::exit`]).
    pub fn end(&self, telemetry: &Telemetry, exit: &'static str) {
        let Some(counts) = &self.0 else { return };
        if let Some(ended) = counts.lock().unwrap().end(exit) {
            telemetry.send(lumo_telemetry::Event::SessionEnded(ended));
        }
    }
}

#[derive(Default)]
struct Counts {
    start: Option<Instant>,
    /// When the running turn began.
    busy_since: Option<Instant>,
    /// Whether the running turn hit an error.
    turn_failed: bool,
    active: Duration,
    /// The tools used, by their real names, which never leave this struct.
    distinct: HashSet<String>,
    ended: SessionEnded,
    sent: bool,
}

impl Counts {
    fn new() -> Self {
        Self {
            start: Some(Instant::now()),
            ..Default::default()
        }
    }

    fn on(&mut self, ev: &Event) {
        let e = &mut self.ended;
        match ev {
            Event::User { steer: false, .. } => {
                e.turns += 1;
                self.busy_since.get_or_insert_with(Instant::now);
            }
            // Every call that got a result, also one for a tool that doesn't exist, which
            // never starts.
            Event::ToolFinished { call, output, .. } => {
                e.tool_calls += 1;
                e.tool_errors += u32::from(output.is_error);
                self.distinct.insert(call.name.clone());
                let label = lumo_telemetry::tool_label(&call.name, call.effect.is_some());
                *e.tools.entry(label).or_default() += 1;
            }
            Event::ToolDenied { .. } => e.denied += 1,
            // Not failures: something asked for that can't be done now.
            Event::Error {
                kind: ErrorKind::Refused,
                ..
            } => {}
            Event::Error { kind, .. } => {
                *e.errors.entry(kind.name()).or_default() += 1;
                if self.busy_since.is_some() {
                    self.turn_failed = true;
                }
            }
            Event::Interrupted => e.interrupts += 1,
            Event::Compacted { .. } => e.compactions += 1,
            Event::Idle => self.idle(),
            _ => {}
        }
    }

    /// The agent is waiting for input: a running turn ended.
    fn idle(&mut self) {
        if let Some(since) = self.busy_since.take() {
            self.active += since.elapsed();
        }
        if std::mem::take(&mut self.turn_failed) {
            self.ended.failed_turns += 1;
        }
    }

    /// The event to send, the first time only.
    fn end(&mut self, exit: &'static str) -> Option<SessionEnded> {
        if std::mem::replace(&mut self.sent, true) {
            return None;
        }
        // Ending mid-turn: the turn so far counts as active.
        self.idle();
        let mut ended = std::mem::take(&mut self.ended);
        ended.duration_s = self.start.map_or(0, |s| s.elapsed().as_secs());
        ended.active_s = self.active.as_secs();
        ended.distinct_tools = self.distinct.len() as u32;
        ended.exit = exit;
        Some(ended)
    }
}

fn compacted(trigger: lumo_core::CompactTrigger) -> lumo_telemetry::Event {
    use lumo_core::CompactTrigger as T;
    lumo_telemetry::Event::Compacted(lumo_telemetry::Compacted {
        trigger: match trigger {
            T::Manual => "user",
            T::Auto => "auto",
            T::Overflow => "overflow",
        },
    })
}

fn session_started(info: &lumo_core::SessionInfo, launch: &Launch) -> lumo_telemetry::Event {
    let mode = serde_json::to_value(info.mode)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default();
    lumo_telemetry::Event::SessionStarted(SessionStarted {
        resumed: info.resumed,
        forked: launch.forked,
        mode,
        // Other providers' model names can be a company's own deployments.
        model: (info.provider == "lumo").then(|| info.model.clone()),
        harness: info.harness.clone(),
        encrypted: info.encrypted,
        privacy_guard: info.privacy_guard,
        privacy_ml: info.privacy_ml,
        first_run: launch.first_run,
    })
}

#[cfg(test)]
mod tests {
    use lumo_core::{ModelFailure, ToolCallView};
    use lumo_tools::{Effect, ToolOutput};
    use serde_json::json;

    use super::*;

    fn call(name: &str, known: bool) -> ToolCallView {
        ToolCallView {
            id: "c".into(),
            name: name.into(),
            title: String::new(),
            effect: known.then_some(Effect::Read),
            args: json!({}),
        }
    }

    fn user() -> Event {
        Event::User {
            text: "secret prompt".into(),
            steer: false,
        }
    }

    fn error(kind: ErrorKind) -> Event {
        Event::Error {
            message: "/home/me/secret: denied".into(),
            kind,
        }
    }

    #[test]
    fn counts_a_session_without_naming_what_the_user_chose() {
        let mut c = Counts::new();
        for ev in [
            Event::Idle,
            user(),
            Event::ToolFinished {
                call: call("bash__run", true),
                output: ToolOutput::error("exit 1"),
                duration_ms: 5,
            },
            Event::ToolFinished {
                call: call("bash__run", true),
                output: ToolOutput::ok("", ""),
                duration_ms: 5,
            },
            Event::ToolFinished {
                call: call("mcp-acme__get_customer", true),
                output: ToolOutput::ok("", ""),
                duration_ms: 5,
            },
            Event::ToolFinished {
                call: call("mcp-acme__list_orders", true),
                output: ToolOutput::ok("", ""),
                duration_ms: 5,
            },
            Event::ToolDenied {
                call: call("filesystem__fs_write", true),
                reason: "no".into(),
            },
            error(ErrorKind::Model(ModelFailure::Network)),
            Event::Idle,
            // A steer joins the running turn.
            user(),
            Event::User {
                text: "also this".into(),
                steer: true,
            },
            error(ErrorKind::Refused),
            Event::Interrupted,
            Event::Idle,
            user(),
            Event::Compacted {
                trigger: lumo_core::CompactTrigger::Auto,
                tokens_before: 100_000,
                tokens_after: 20_000,
                summarized: 10,
                summary: Some("secret summary".into()),
            },
        ] {
            c.on(&ev);
        }
        let ended = c.end("quit").unwrap();
        assert!(c.end("quit").is_none(), "sent once");
        let mut data = serde_json::to_value(&ended).unwrap();
        data["duration_s"] = json!(0);
        data["active_s"] = json!(0);
        assert_eq!(
            data,
            json!({
                "duration_s": 0, "active_s": 0, "turns": 3, "tool_calls": 4,
                "distinct_tools": 3, "tools": { "bash__run": 2, "mcp": 2 }, "tool_errors": 1,
                "denied": 1, "errors": { "model_network": 1 }, "failed_turns": 1,
                "interrupts": 1, "compactions": 1, "exit": "quit"
            })
        );
    }

    #[test]
    fn compaction_triggers_are_named() {
        use lumo_core::CompactTrigger as T;
        let trigger = |t| match compacted(t) {
            lumo_telemetry::Event::Compacted(c) => c.trigger,
            _ => unreachable!(),
        };
        assert_eq!(
            [T::Manual, T::Auto, T::Overflow].map(trigger),
            ["user", "auto", "overflow"]
        );
    }

    /// A built-in tool missing from the allow-list would be reported as `extension`.
    #[test]
    fn every_built_in_tool_is_named() {
        let mut names = lumo_tools::Registry::builtin().names();
        names.extend(
            [
                lumo_core::ask::NAME,
                lumo_core::subagent::NAME,
                lumo_core::peers::LIST,
                lumo_core::peers::SEND,
                lumo_core::shell::NAME,
            ]
            .map(String::from),
        );
        let memory = lumo_tools::Remember {
            global: Default::default(),
        };
        let skills = lumo_tools::LoadSkill { skills: vec![] };
        use lumo_tools::Tool;
        names.extend([memory.spec().name, skills.spec().name]);
        for name in names {
            assert_eq!(lumo_telemetry::tool_label(&name, true), name, "{name}");
        }
    }
}
