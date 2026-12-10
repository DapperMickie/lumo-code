//! Shell mode: a command the user runs from the prompt with `!command`. It runs at once,
//! without asking (the user typed it), through the session's `bash__run`, and is shown like a
//! tool call. Then it goes to the model as a message of its own (with
//! anything the user typed meanwhile) and the model replies. It's recorded on that message's
//! `user` entry (`shell`), so resuming rebuilds it.

use serde::{Deserialize, Serialize};

/// The name shell runs go by in events and the trace, apart from the model's `bash__run`.
pub const NAME: &str = "user__shell";

/// A command the user ran, and what the model is shown of its output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub command: String,
    pub output: String,
}

/// The message as the model sees it: the user's runs first, as they came first, then the text.
pub fn with_runs(text: String, runs: &[Run]) -> String {
    if runs.is_empty() {
        return text;
    }
    let mut out = String::new();
    for (i, r) in runs.iter().enumerate() {
        if i > 0 {
            out.push_str("\n\n");
        }
        out.push_str(&format!(
            "<shell source=\"user\">\nThe user ran this in the terminal themselves:\n$ {}\n{}\n</shell>",
            r.command,
            r.output.trim_end()
        ));
    }
    if !text.is_empty() {
        out.push_str("\n\n");
        out.push_str(&text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_come_before_the_text() {
        let runs = [Run {
            command: "git status -s".into(),
            output: "Exit code: 0\n<stdout>\n M a.rs\n</stdout>\n".into(),
        }];
        assert_eq!(
            with_runs("why is a.rs changed?".into(), &runs),
            "<shell source=\"user\">\nThe user ran this in the terminal themselves:\n$ git status -s\n\
             Exit code: 0\n<stdout>\n M a.rs\n</stdout>\n</shell>\n\nwhy is a.rs changed?"
        );
        assert_eq!(with_runs("hi".into(), &[]), "hi");
        // Sent on its own, the message is just the run.
        assert!(with_runs(String::new(), &runs).ends_with("</stdout>\n</shell>"));
    }
}
