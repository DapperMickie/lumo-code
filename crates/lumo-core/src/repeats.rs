//! Noticing the model going round in circles: rewriting a script with a line changed again and
//! again, or rerunning a check that keeps failing the same way. Calls are compared line by line,
//! numbers aside, so `p43.mjs` and `p44.mjs` with one more test case count as the same.

use std::collections::{HashSet, VecDeque};

use serde_json::Value;

/// How many recent calls each new one is compared with.
const WINDOW: usize = 10;
/// How many of them must be like the new one for it to count as going round in circles.
const LIKE: usize = 4;
/// Calls between two notes about it.
const EVERY: usize = 6;
/// The share of their distinct lines two texts must have in common to be nearly the same.
const SIMILAR: f64 = 0.8;

struct Call {
    tool: String,
    args: HashSet<String>,
    out: HashSet<String>,
}

impl Call {
    /// The same call again (rerunning the tests, say) is only going round in circles if what
    /// it returns doesn't change; one nearly the same (a script rewritten with a line changed)
    /// is, whatever it returns.
    fn like(&self, other: &Call) -> bool {
        if self.tool != other.tool {
            return false;
        }
        if self.args == other.args {
            return similar(&self.out, &other.out);
        }
        similar(&self.args, &other.args)
    }
}

#[derive(Default)]
pub(crate) struct Repeats {
    recent: VecDeque<Call>,
    calls: usize,
    noted: Option<usize>,
}

impl Repeats {
    /// Record a call and what it returned. When it and enough recent ones are nearly the same,
    /// and it's been a while since the last note, how many of them there are.
    pub(crate) fn record(&mut self, tool: &str, args: &str, output: &str) -> Option<usize> {
        let call = Call {
            tool: tool.to_string(),
            args: arg_lines(args),
            out: lines(output),
        };
        let like = self.recent.iter().filter(|c| c.like(&call)).count();
        self.calls += 1;
        if self.recent.len() == WINDOW {
            self.recent.pop_front();
        }
        self.recent.push_back(call);
        if like < LIKE || self.noted.is_some_and(|n| self.calls - n < EVERY) {
            return None;
        }
        self.noted = Some(self.calls);
        Some(like + 1)
    }
}

/// The lines of a call's arguments: each string's lines, and `key=value` for other values.
fn arg_lines(args: &str) -> HashSet<String> {
    fn walk(v: &Value, key: &str, out: &mut HashSet<String>) {
        match v {
            Value::String(s) => out.extend(lines(s)),
            Value::Object(o) => o.iter().for_each(|(k, v)| walk(v, k, out)),
            Value::Array(a) => a.iter().for_each(|v| walk(v, key, out)),
            Value::Null => {}
            v => {
                out.insert(normalise(&format!("{key}={v}")));
            }
        }
    }
    let mut out = HashSet::new();
    match serde_json::from_str::<Value>(args) {
        Ok(v) => walk(&v, "", &mut out),
        Err(_) => out.extend(lines(args)),
    }
    out
}

fn lines(text: &str) -> HashSet<String> {
    text.lines()
        .map(normalise)
        .filter(|l| !l.is_empty())
        .collect()
}

/// `line` trimmed, with each run of digits as `#`.
fn normalise(line: &str) -> String {
    let mut out = String::new();
    for c in line.trim().chars() {
        if !c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('#') {
            out.push('#');
        }
    }
    out
}

fn similar(a: &HashSet<String>, b: &HashSet<String>) -> bool {
    let union = a.union(b).count();
    union == 0 || a.intersection(b).count() as f64 / union as f64 >= SIMILAR
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn probe(n: usize) -> String {
        let cases: Vec<String> = (0..20 + n)
            .map(|i| format!("  'case {}',", "ab".repeat(i + 1)))
            .collect();
        json!({ "command": format!(
            "cat > /tmp/p{n}.mjs <<'EOF'\nconst samples = [\n{}\n];\nrun(samples);\nEOF\nnode /tmp/p{n}.mjs | tail -8",
            cases.join("\n")
        )})
        .to_string()
    }

    #[test]
    fn notices_a_script_rewritten_with_one_more_case() {
        let mut r = Repeats::default();
        let noted: Vec<_> = (0..14)
            .map(|n| {
                r.record(
                    "bash__run",
                    &probe(n),
                    &format!("case {}\ndiffs 6", "ab".repeat(n)),
                )
            })
            .collect();
        assert_eq!(noted[..4], [None; 4]);
        assert_eq!(noted[4], Some(5));
        assert_eq!(noted[5..10], [None; 5], "not again straight away");
        assert!(noted[10].is_some());
    }

    #[test]
    fn different_calls_or_changing_results_are_not_repeats() {
        let mut r = Repeats::default();
        for n in 0..12 {
            let grep = json!({ "command": format!("grep -rn word{} src/file_{}.ts", "x".repeat(n), "y".repeat(n)) });
            assert_eq!(
                r.record("bash__run", &grep.to_string(), "src/a.ts:1: x"),
                None
            );
        }
        let mut r = Repeats::default();
        let test = json!({ "command": "cargo test" }).to_string();
        for n in 0..12 {
            let out = format!(
                "test result: FAILED\nfailures:\n    test_{}\n",
                "abc".repeat(n + 1)
            );
            let out = format!(
                "{out}{}",
                (0..5)
                    .map(|i| format!("line {i} of try {}\n", "z".repeat(n)))
                    .collect::<String>()
            );
            assert_eq!(r.record("bash__run", &test, &out), None, "try {n}");
        }
        let stuck: Vec<_> = (0..5)
            .map(|_| r.record("bash__run", &test, "test result: FAILED\n    test_abc"))
            .collect();
        assert_eq!(stuck[4], Some(5), "the same failure again and again");
    }

    #[test]
    fn compares_lines_with_numbers_aside() {
        assert_eq!(
            normalise("  node /tmp/p44.mjs 2>&1 "),
            "node /tmp/p#.mjs #>&#"
        );
        assert!(similar(&lines("a\nb 1\nc"), &lines("c\nb 22\na\n\n")));
        assert!(!similar(&lines("a\nb"), &lines("a\nc")));
        assert!(arg_lines(r#"{"path": "x", "limit": 5}"#).contains("limit=#"));
    }
}
