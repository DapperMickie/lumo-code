//! Shortening command output before the model reads it: colour codes, progress bars redrawn
//! with `\r`, and runs of near-identical lines (repeated log lines, `Compiling …`, passing tests)
//! are collapsed, while anything that looks like an error or warning is kept. The full output
//! stays in an [`OutputStore`] the model can read back with `bash__output`.

use std::collections::VecDeque;
use std::sync::Mutex;

/// Output shorter than this many lines is left alone.
const MIN_LINES: usize = 30;
/// Runs shorter than this aren't worth collapsing.
const MIN_RUN: usize = 4;
/// How many recent outputs are kept, and how much of each.
const KEEP_OUTPUTS: usize = 20;
const KEEP_BYTES: usize = 1024 * 1024;

/// Words that start a line of progress rather than a result.
const PROGRESS: [&str; 20] = [
    "Adding",
    "Building",
    "Checking",
    "Collecting",
    "Compiling",
    "Documenting",
    "Downloaded",
    "Downloading",
    "Fetching",
    "Fresh",
    "Installing",
    "Locking",
    "Preparing",
    "Removing",
    "Requirement",
    "Resolved",
    "Resolving",
    "Unpacking",
    "Updating",
    "Using",
];

/// Lines that are never collapsed.
fn important(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    [
        "error",
        "fail",
        "panic",
        "warn",
        "exception",
        "traceback",
        "fatal",
        "denied",
        "abort",
        "assert",
        "expected",
        "cannot",
        "can't",
        "unable",
        "not found",
        "✗",
        "×",
    ]
    .iter()
    .any(|w| l.contains(w))
}

/// What makes lines "the same" for collapsing, or `None` for a line that stands alone.
fn key(line: &str) -> Option<String> {
    let t = line.trim_start();
    if t.is_empty() || important(t) {
        return None;
    }
    let indent = line.len() - t.len();
    let first = t.split_whitespace().next().unwrap_or("");
    if PROGRESS.contains(&first) {
        return Some(format!("{indent}:{first}"));
    }
    // Passing tests: cargo (`test a::b ... ok`), go (`ok  pkg 0.1s`, `--- PASS`), jest/vitest (`✓`).
    if (first == "test" && t.ends_with(" ok"))
        || first == "ok"
        || first == "PASS"
        || t.starts_with("--- PASS")
        || first == "✓"
        || first == "√"
    {
        return Some(format!("{indent}:pass"));
    }
    // Otherwise lines with words in them (log lines) that differ only in their numbers
    // (timestamps, counters, ids). Rows of numbers are data, and left alone.
    if t.chars().filter(|c| c.is_alphabetic()).count() < 4 {
        return None;
    }
    let mut shape = String::with_capacity(t.len());
    let mut in_digits = false;
    for c in t.chars() {
        if c.is_ascii_digit() {
            if !in_digits {
                shape.push('#');
            }
            in_digits = true;
        } else {
            shape.push(c);
            in_digits = false;
        }
    }
    Some(format!("{indent}={shape}"))
}

/// Strip colour and other escape sequences, and keep only what's left on each line after the
/// last carriage return (progress bars redraw themselves that way).
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('[') => {
                chars.next();
                for n in chars.by_ref() {
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            }
            Some(']') => {
                chars.next();
                while let Some(n) = chars.next() {
                    if n == '\x07' || (n == '\x1b' && chars.next_if_eq(&'\\').is_some()) {
                        break;
                    }
                }
            }
            _ => {
                chars.next();
            }
        }
    }
    out.split('\n')
        .map(|l| {
            let l = l.strip_suffix('\r').unwrap_or(l);
            l.rsplit('\r').next().unwrap_or(l)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The output shortened, and how many lines were left out.
pub fn compress(text: &str) -> (String, usize) {
    if text.lines().count() < MIN_LINES {
        return (text.to_string(), 0);
    }
    let cleaned = clean(text);
    let lines: Vec<&str> = cleaned.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut dropped = 0;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            // Runs of blank lines become one.
            let start = i;
            while i < lines.len() && lines[i].trim().is_empty() {
                i += 1;
            }
            out.push(String::new());
            if i < lines.len() {
                dropped += i - start - 1;
            } else {
                out.pop();
            }
            continue;
        }
        let Some(k) = key(line) else {
            out.push(line.to_string());
            i += 1;
            continue;
        };
        let start = i;
        while i < lines.len() && key(lines[i]).as_ref() == Some(&k) {
            i += 1;
        }
        let run = i - start;
        if run < MIN_RUN {
            out.extend(lines[start..i].iter().map(|l| l.to_string()));
            continue;
        }
        let indent = &line[..line.len() - line.trim_start().len()];
        out.push(lines[start].to_string());
        out.push(format!("{indent}[… {} more lines like this]", run - 2));
        out.push(lines[i - 1].to_string());
        dropped += run - 2;
    }
    let mut text = out.join("\n");
    if cleaned.ends_with('\n') && !text.ends_with('\n') {
        text.push('\n');
    }
    (text, dropped)
}

/// Recent full outputs, by number, for `bash__output` and `mcp__output`.
#[derive(Default)]
pub struct OutputStore {
    inner: Mutex<(u64, VecDeque<(u64, String)>)>,
}

impl OutputStore {
    /// Keep `text`, or its last 1 MiB.
    pub fn keep(&self, text: &str) -> u64 {
        self.push(crate::tail(text, KEEP_BYTES).0)
    }

    /// Keep `text`, or its first 1 MiB.
    pub fn keep_start(&self, text: &str) -> u64 {
        let mut end = text.len().min(KEEP_BYTES);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.push(text[..end].to_string())
    }

    fn push(&self, kept: String) -> u64 {
        let mut g = self.inner.lock().unwrap();
        g.0 += 1;
        let id = g.0;
        g.1.push_back((id, kept));
        while g.1.len() > KEEP_OUTPUTS {
            g.1.pop_front();
        }
        id
    }

    pub fn get(&self, id: u64) -> Option<String> {
        let g = self.inner.lock().unwrap();
        g.1.iter().find(|(i, _)| *i == id).map(|(_, t)| t.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_output_is_left_alone() {
        let text = "a\n\n\n\nb\n";
        assert_eq!(compress(text), (text.to_string(), 0));
    }

    #[test]
    fn collapses_build_noise_and_passing_tests_but_keeps_failures() {
        let mut text = String::new();
        for i in 0..40 {
            text.push_str(&format!("   Compiling crate{i} v0.1.{i}\n"));
        }
        text.push_str("    Finished `test` profile\n");
        for i in 0..30 {
            text.push_str(&format!("test tests::case_{i} ... ok\n"));
        }
        text.push_str("test tests::broken ... FAILED\n");
        for i in 30..40 {
            text.push_str(&format!("test tests::case_{i} ... ok\n"));
        }
        let (out, dropped) = compress(&text);
        assert_eq!(dropped, 38 + 28 + 8);
        assert_eq!(
            out,
            "   Compiling crate0 v0.1.0\n   [… 38 more lines like this]\n   Compiling crate39 v0.1.39\n\
             \x20   Finished `test` profile\n\
             test tests::case_0 ... ok\n[… 28 more lines like this]\ntest tests::case_29 ... ok\n\
             test tests::broken ... FAILED\n\
             test tests::case_30 ... ok\n[… 8 more lines like this]\ntest tests::case_39 ... ok\n"
        );
    }

    #[test]
    fn collapses_repeated_log_lines_around_an_error() {
        let mut text = String::new();
        for s in 0..30 {
            text.push_str(&format!("09:41:{s:02} INFO  health check passed\n"));
        }
        text.push_str("09:41:30 ERROR database timeout\n09:41:31 INFO  connection restored\n");
        let (out, dropped) = compress(&text);
        assert_eq!(dropped, 28);
        assert!(out.contains("09:41:30 ERROR database timeout"), "{out}");
        assert!(out.contains("connection restored"), "{out}");
        assert_eq!(out.lines().count(), 5, "{out}");
    }

    #[test]
    fn leaves_rows_of_numbers_alone() {
        let text: String = (0..50)
            .map(|i| format!("{i},{},{}\n", i * 2, i * 3))
            .collect();
        assert_eq!(compress(&text), (text.clone(), 0));
    }

    #[test]
    fn strips_colour_and_progress_redraws() {
        let mut text = String::from("\x1b[32mgreen\x1b[0m\n");
        text.push_str("progress 10%\rprogress 50%\rprogress 100%\n");
        for i in 0..30 {
            text.push_str(&format!("line {i} is different: {}\n", "x".repeat(i)));
        }
        let (out, dropped) = compress(&text);
        assert_eq!(dropped, 0);
        assert!(out.starts_with("green\nprogress 100%\n"), "{out:?}");
    }

    #[test]
    fn store_keeps_recent_outputs() {
        let s = OutputStore::default();
        let first = s.keep("one");
        for _ in 0..KEEP_OUTPUTS {
            s.keep("more");
        }
        assert_eq!(s.get(first), None);
        assert_eq!(s.get(first + 1).as_deref(), Some("more"));
    }
}
