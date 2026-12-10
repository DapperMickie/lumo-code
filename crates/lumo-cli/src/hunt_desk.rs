//! Where the hunt's page and the running hunt meet: the page asks for a source to be polled
//! or an incident to be fixed now, and answers the fix agent's calls that need approval.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::{Notify, mpsc, oneshot};

/// How long the fix agent waits for someone to approve a call on the page.
pub(crate) const APPROVAL_WAIT: Duration = Duration::from_secs(10 * 60);

/// A call the fix agent is waiting on, or a question it's asked (`fix__ask`).
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Asked {
    pub id: u64,
    /// The incident being fixed.
    pub key: String,
    pub tool: String,
    /// The command, or the path; for a question, the question.
    pub subject: String,
    /// Why it needs approval.
    pub why: String,
    /// It wants an answer in words, not an approval.
    pub question: bool,
    pub at: u64,
    pub until: u64,
}

/// What someone on the page answered.
#[derive(Debug, Clone, Default)]
pub(crate) struct Answer {
    pub approve: bool,
    /// For a question.
    pub text: String,
}

/// How many of a fix's latest steps the page is shown.
const STEPS: usize = 40;

/// A fix that's running: where, and what it's done lately.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Progress {
    pub key: String,
    pub repo: String,
    pub started: u64,
    pub branch: String,
    /// The checkout it works in, once there is one.
    pub tree: String,
    /// Carrying on in the last attempt's checkout.
    pub resumed: bool,
    pub steps: VecDeque<Step>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Step {
    pub at: u64,
    pub text: String,
}

pub(crate) struct Desk {
    /// Whether this hunt can fix (a trusted hunt.json with a `fix` section).
    pub can_fix: bool,
    /// Told when a source is asked for, so the hunt doesn't wait for its next poll.
    pub wake: Notify,
    /// Told when a fix is asked for, or could start.
    pub fix_wake: Notify,
    polls: Mutex<Vec<String>>,
    fixes: Mutex<VecDeque<String>>,
    asked: Mutex<Vec<(Asked, Option<oneshot::Sender<Answer>>)>>,
    next: AtomicU64,
    /// Each new question, so the hunt can alert about it.
    alerts: mpsc::UnboundedSender<Asked>,
    fixing: Mutex<Vec<Progress>>,
    /// The running hunt's hunt.json, as it loaded it: only ever a trusted one.
    config: Mutex<Option<lumo_core::hunt::Config>>,
}

impl Desk {
    pub(crate) fn new(can_fix: bool) -> (Self, mpsc::UnboundedReceiver<Asked>) {
        let (alerts, rx) = mpsc::unbounded_channel();
        let desk = Self {
            can_fix,
            wake: Notify::new(),
            fix_wake: Notify::new(),
            polls: Mutex::default(),
            fixes: Mutex::default(),
            asked: Mutex::default(),
            next: AtomicU64::new(1),
            alerts,
            fixing: Mutex::default(),
            config: Mutex::default(),
        };
        (desk, rx)
    }

    /// The hunt.json the running hunt uses now. Give it only a trusted one: the page acts on it.
    pub(crate) fn set_config(&self, cfg: lumo_core::hunt::Config) {
        *self.config.lock().unwrap() = Some(cfg);
    }

    /// The running hunt's trusted hunt.json, if it has given one.
    pub(crate) fn config(&self) -> Option<lumo_core::hunt::Config> {
        self.config.lock().unwrap().clone()
    }

    pub(crate) fn started(&self, key: &str, repo: &str) {
        let mut f = self.fixing.lock().unwrap();
        f.retain(|p| p.key != key);
        f.push(Progress {
            key: key.to_string(),
            repo: repo.to_string(),
            started: lumo_core::now_ms(),
            branch: String::new(),
            tree: String::new(),
            resumed: false,
            steps: VecDeque::new(),
        });
    }

    /// Where the fix for `key` works.
    pub(crate) fn checkout(&self, key: &str, branch: &str, tree: &str, resumed: bool) {
        if let Some(p) = self
            .fixing
            .lock()
            .unwrap()
            .iter_mut()
            .find(|p| p.key == key)
        {
            p.branch = branch.to_string();
            p.tree = tree.to_string();
            p.resumed = resumed;
        }
    }

    pub(crate) fn step(&self, key: &str, text: &str) {
        if let Some(p) = self
            .fixing
            .lock()
            .unwrap()
            .iter_mut()
            .find(|p| p.key == key)
        {
            if p.steps.len() == STEPS {
                p.steps.pop_front();
            }
            p.steps.push_back(Step {
                at: lumo_core::now_ms(),
                text: text.to_string(),
            });
        }
    }

    pub(crate) fn finished(&self, key: &str) {
        self.fixing.lock().unwrap().retain(|p| p.key != key);
    }

    /// The fixes running now.
    pub(crate) fn fixing(&self) -> Vec<Progress> {
        self.fixing.lock().unwrap().clone()
    }

    pub(crate) fn poll(&self, source: &str) {
        let mut p = self.polls.lock().unwrap();
        if !p.iter().any(|s| s == source) {
            p.push(source.to_string());
        }
        drop(p);
        self.wake.notify_one();
    }

    /// The sources asked for since last time.
    pub(crate) fn take_polls(&self) -> Vec<String> {
        std::mem::take(&mut *self.polls.lock().unwrap())
    }

    pub(crate) fn fix(&self, key: &str) {
        let mut f = self.fixes.lock().unwrap();
        if !f.iter().any(|k| k == key) {
            f.push_back(key.to_string());
        }
        drop(f);
        self.fix_wake.notify_one();
    }

    pub(crate) fn next_fix(&self) -> Option<String> {
        self.fixes.lock().unwrap().pop_front()
    }

    pub(crate) fn queued_fixes(&self) -> Vec<String> {
        self.fixes.lock().unwrap().iter().cloned().collect()
    }

    /// Wait up to [`APPROVAL_WAIT`] for an answer on the page: approved or not.
    pub(crate) async fn ask(&self, key: &str, tool: &str, subject: &str, why: &str) -> bool {
        self.ask_for(key, tool, subject, why, false, APPROVAL_WAIT)
            .await
            .is_some_and(|a| a.approve)
    }

    /// Ask the fix agent's `question` on the page, and wait up to [`APPROVAL_WAIT`] for the
    /// answer. `None` if nobody answered, or they skipped it.
    pub(crate) async fn question(&self, key: &str, question: &str) -> Option<String> {
        self.ask_for(key, "fix__ask", question, "", true, APPROVAL_WAIT)
            .await
            .filter(|a| a.approve)
            .map(|a| a.text.trim().to_string())
            .filter(|t| !t.is_empty())
    }

    async fn ask_for(
        &self,
        key: &str,
        tool: &str,
        subject: &str,
        why: &str,
        question: bool,
        wait: Duration,
    ) -> Option<Answer> {
        let now = lumo_core::now_ms();
        let asked = Asked {
            id: self.next.fetch_add(1, Ordering::Relaxed),
            key: key.to_string(),
            tool: tool.to_string(),
            subject: subject.to_string(),
            why: why.to_string(),
            question,
            at: now,
            until: now + wait.as_millis() as u64,
        };
        let (tx, rx) = oneshot::channel();
        self.asked.lock().unwrap().push((asked.clone(), Some(tx)));
        let _ = self.alerts.send(asked.clone());
        let answer = tokio::time::timeout(wait, rx).await;
        self.asked.lock().unwrap().retain(|(a, _)| a.id != asked.id);
        answer.ok()?.ok()
    }

    /// Answer `id`; false if it's no longer waiting.
    pub(crate) fn answer(&self, id: u64, answer: Answer) -> bool {
        let mut asked = self.asked.lock().unwrap();
        let tx = (asked.iter_mut())
            .find(|(a, _)| a.id == id)
            .and_then(|(_, tx)| tx.take());
        match tx {
            Some(tx) => tx.send(answer).is_ok(),
            None => false,
        }
    }

    pub(crate) fn waiting(&self) -> Vec<Asked> {
        (self.asked.lock().unwrap().iter())
            .filter(|(_, tx)| tx.is_some())
            .map(|(a, _)| a.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[tokio::test]
    async fn questions_wait_for_the_page_or_time_out() {
        let (desk, mut alerts) = Desk::new(true);
        let desk = Arc::new(desk);
        let d = desk.clone();
        let asking = tokio::spawn(async move {
            d.ask_for(
                "web:E-1",
                "bash__run",
                "rm -rf dist",
                "deletes files",
                false,
                Duration::from_secs(5),
            )
            .await
        });
        let asked = alerts.recv().await.unwrap();
        assert_eq!(desk.waiting()[0].subject, "rm -rf dist");
        let yes = Answer {
            approve: true,
            text: String::new(),
        };
        assert!(desk.answer(asked.id, yes.clone()));
        assert!(!desk.answer(asked.id, yes), "answered twice");
        assert!(asking.await.unwrap().unwrap().approve);
        assert!(desk.waiting().is_empty());

        let quick = desk.ask_for(
            "web:E-1",
            "bash__run",
            "rm -rf x",
            "",
            false,
            Duration::from_millis(20),
        );
        assert!(quick.await.is_none(), "nobody answered");
        assert!(desk.waiting().is_empty());
    }

    #[tokio::test]
    async fn questions_get_answers_in_words() {
        let (desk, mut alerts) = Desk::new(true);
        let desk = Arc::new(desk);
        let d = desk.clone();
        let asking =
            tokio::spawn(async move { d.question("web:E-1", "Which URL form is right?").await });
        let asked = alerts.recv().await.unwrap();
        assert!(asked.question);
        assert_eq!(asked.tool, "fix__ask");
        let text = " The one with angle brackets. ".to_string();
        assert!(desk.answer(
            asked.id,
            Answer {
                approve: true,
                text
            }
        ));
        assert_eq!(
            asking.await.unwrap().as_deref(),
            Some("The one with angle brackets.")
        );

        let d = desk.clone();
        let skipped = tokio::spawn(async move { d.question("web:E-1", "Again?").await });
        let asked = alerts.recv().await.unwrap();
        assert!(desk.answer(asked.id, Answer::default()));
        assert_eq!(skipped.await.unwrap(), None);
    }

    #[test]
    fn requests_queue_once_each() {
        let (desk, _) = Desk::new(true);
        desk.fix("web:E-1");
        desk.fix("web:E-1");
        desk.fix("web:E-2");
        desk.poll("errors");
        desk.poll("errors");
        assert_eq!(desk.queued_fixes(), ["web:E-1", "web:E-2"]);
        assert_eq!(desk.next_fix().as_deref(), Some("web:E-1"));
        assert_eq!(desk.take_polls(), ["errors"]);
        assert!(desk.take_polls().is_empty());
    }

    #[test]
    fn keeps_the_latest_steps_of_each_fix() {
        let (desk, _) = Desk::new(true);
        desk.step("web:E-1", "before it started");
        desk.started("web:E-1", "web");
        desk.checkout("web:E-1", "lumo/fix-e-1", "/tmp/e-1", true);
        for n in 0..STEPS + 5 {
            desk.step("web:E-1", &format!("step {n}"));
        }
        let p = &desk.fixing()[0];
        assert_eq!((p.branch.as_str(), p.resumed), ("lumo/fix-e-1", true));
        assert_eq!(p.steps.len(), STEPS);
        assert_eq!(p.steps[0].text, "step 5");
        desk.finished("web:E-1");
        assert!(desk.fixing().is_empty());
    }
}
