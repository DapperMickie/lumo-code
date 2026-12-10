//! `fs_search` with `mode=outline`: what a file defines, with the lines each spans, or for a
//! directory, each file and the names it defines. A way to see where things are in a big file or
//! an unfamiliar package without reading it all.

use std::path::Path;

use serde_json::Value;

use super::syntax::{self, Def};
use super::{MAX_SEARCH_FILE_BYTES, is_binary};
use crate::path::relative;
use crate::{ToolContext, ToolOutput};

/// Most text an outline returns, like a read.
const MAX_OUTLINE_BYTES: usize = 16 * 1024;
/// How deep an outline goes: a class's methods, and a module's class's methods, but no further.
const MAX_DEPTH: usize = 2;
/// Names shown for each file of a directory.
const NAMES_PER_FILE: usize = 12;
/// Definitions listed under a read that stopped short.
const MAX_REST: usize = 40;

/// A definition as an outline line: the lines it spans, then its own line, indented by depth.
fn entry(lines: &[&str], d: &Def) -> String {
    let span = if d.end > d.start {
        format!("{}-{}", d.start + 1, d.end + 1)
    } else {
        (d.start + 1).to_string()
    };
    let text: String = lines
        .get(d.line)
        .map_or("", |l| l.trim())
        .chars()
        .take(160)
        .collect();
    format!("{span:>11}  {}{text}", "  ".repeat(d.depth))
}

pub(super) fn outline(args: &Value, ctx: &ToolContext) -> Result<ToolOutput, String> {
    let target = ["query", "root"]
        .iter()
        .filter_map(|k| args.get(*k).and_then(Value::as_str))
        .map(str::trim)
        .find(|s| !s.is_empty())
        .unwrap_or(".");
    let mut scoped = args.clone();
    scoped["root"] = Value::from(target);
    let scope = super::scope::Scope::new(&scoped, ctx)?;
    if scope.root.is_file() {
        return file(&scope.root, ctx);
    }

    let (mut out, mut files, mut shown, mut skipped, mut full) = (String::new(), 0, 0, 0, false);
    for entry in ignore::WalkBuilder::new(&scope.root)
        .sort_by_file_name(|a, b| a.cmp(b))
        .build()
        .filter_map(Result::ok)
    {
        if ctx.cancel.is_cancelled() {
            return Err("cancelled".into());
        }
        let path = entry.path();
        if !entry.file_type().is_some_and(|t| t.is_file()) || !scope.wants(ctx, path) {
            continue;
        }
        if !syntax::supported(path) {
            skipped += 1;
            continue;
        }
        files += 1;
        if full {
            continue;
        }
        let Some((text, defs)) = read(path) else {
            continue;
        };
        let mut names: Vec<&str> = vec![];
        for d in defs.iter().filter(|d| d.depth == 0) {
            if !syntax::NOT_DEFINING.contains(&d.kind) && !names.contains(&d.name.as_str()) {
                names.push(&d.name);
            }
        }
        let mut line = format!(
            "{} ({} lines)",
            relative(&ctx.root, path),
            text.lines().count()
        );
        if !names.is_empty() {
            let more = names.len().saturating_sub(NAMES_PER_FILE);
            names.truncate(NAMES_PER_FILE);
            line.push_str(&format!(": {}", names.join(", ")));
            if more > 0 {
                line.push_str(&format!(" (+{more})"));
            }
        }
        if out.len() + line.len() > MAX_OUTLINE_BYTES {
            full = true;
            continue;
        }
        out.push_str(&line);
        out.push('\n');
        shown += 1;
    }
    if files == 0 {
        let none = if skipped > 0 {
            format!(
                "No source files to outline: the {skipped} file{} here aren't in a language \
                 this parses (TypeScript, JavaScript, Rust, Python, Go). Use mode=name to list them.",
                if skipped == 1 { "" } else { "s" }
            )
        } else {
            scope.no_matches(0)
        };
        return Ok(ToolOutput::ok(none, "0 files"));
    }
    if shown < files {
        out.push_str(&format!(
            "[{shown} of {files} files: that's as much as one outline returns. Narrow `root` or \
             `glob`, or outline one file]\n"
        ));
    }
    if skipped > 0 {
        out.push_str(&format!("[{skipped} other files not parsed]\n"));
    }
    Ok(ToolOutput::ok(
        out,
        format!("{files} file{}", if files == 1 { "" } else { "s" }),
    ))
}

fn read(path: &Path) -> Option<(String, std::sync::Arc<Vec<Def>>)> {
    if std::fs::metadata(path).ok()?.len() > MAX_SEARCH_FILE_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if is_binary(&bytes) {
        return None;
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let defs = syntax::definitions(path, &text)?;
    Some((text, defs))
}

fn file(path: &Path, ctx: &ToolContext) -> Result<ToolOutput, String> {
    let rel = relative(&ctx.root, path);
    if !syntax::supported(path) {
        return Err(format!(
            "{rel} isn't in a language this outlines (TypeScript, JavaScript, Rust, Python, Go); \
             read it with fs_read."
        ));
    }
    let (text, defs) = read(path).ok_or_else(|| format!("{rel} couldn't be read as text"))?;
    let lines: Vec<&str> = text.lines().collect();
    let mut out = format!("{rel} ({} lines)\n", lines.len());
    let listed: Vec<&Def> = defs.iter().filter(|d| d.depth <= MAX_DEPTH).collect();
    for (shown, d) in listed.iter().enumerate() {
        let line = entry(&lines, d);
        if out.len() + line.len() > MAX_OUTLINE_BYTES {
            out.push_str(&format!(
                "[{shown} of {} definitions; read on from line {} with fs_read]\n",
                listed.len(),
                d.start + 1
            ));
            break;
        }
        out.push_str(&line);
        out.push('\n');
    }
    if listed.is_empty() {
        out.push_str("(no definitions found)\n");
    }
    Ok(ToolOutput::ok(
        out,
        format!(
            "{} definition{}",
            listed.len(),
            if listed.len() == 1 { "" } else { "s" }
        ),
    ))
}

/// The definitions from line `from` (0-based) on, for under a read that stopped there.
pub(super) fn rest(path: &Path, text: &str, from: usize) -> Option<String> {
    let defs = syntax::definitions(path, text)?;
    let lines: Vec<&str> = text.lines().collect();
    let later: Vec<&Def> = defs
        .iter()
        .filter(|d| d.start >= from && d.depth <= 1)
        .collect();
    if later.is_empty() {
        return None;
    }
    let mut out = String::from("Definitions further on:\n");
    for d in later.iter().take(MAX_REST) {
        out.push_str(&entry(&lines, d));
        out.push('\n');
    }
    if later.len() > MAX_REST {
        out.push_str(&format!("  … and {} more\n", later.len() - MAX_REST));
    }
    Some(out)
}
