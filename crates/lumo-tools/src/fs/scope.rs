//! Where `fs_search` looks: its `root` and `glob`, checked so that a wrong one says so rather than
//! reading as "No matches." A model given that keeps guessing other words for something that is
//! there.
//!
//! `root` may be a pattern (`packages/lumo-*`). `glob` may list patterns separated by commas,
//! and one starting with `!` leaves files out (`*.ts, !*.test.ts`).

use std::path::{Path, PathBuf};

use globset::GlobMatcher;
use serde_json::Value;

use super::glob;
use crate::ToolContext;
use crate::path::{relative, resolve_or_scratch as resolve};

pub(super) struct Scope {
    /// Where the walk starts.
    pub root: PathBuf,
    /// For a `root` pattern, the paths (from the workspace) it takes.
    under: Option<(GlobMatcher, GlobMatcher)>,
    include: Vec<GlobMatcher>,
    exclude: Vec<GlobMatcher>,
    root_arg: Option<String>,
    glob_arg: Option<String>,
}

fn is_pattern(s: &str) -> bool {
    s.contains(['*', '?', '[', '{'])
}

/// `a, {b,c}, !d` split at the commas outside braces.
fn patterns(list: &str) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (vec![], 0i32, 0);
    for (i, c) in list.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth <= 0 => {
                out.push(list[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(list[start..].trim());
    out.retain(|p| !p.is_empty() && *p != "!");
    out
}

impl Scope {
    pub fn new(args: &Value, ctx: &ToolContext) -> Result<Self, String> {
        let root_arg = (args.get("root").and_then(Value::as_str))
            .map(|r| r.trim().trim_end_matches('/').to_string())
            .filter(|r| !r.is_empty() && r != ".");
        let (root, under) = match root_arg.as_deref() {
            None => (resolve(&ctx.root, ".")?, None),
            Some(r) if is_pattern(r) => {
                let fixed: Vec<&str> = r.split('/').take_while(|p| !is_pattern(p)).collect();
                let base = if fixed.is_empty() {
                    ".".to_string()
                } else {
                    fixed.join("/")
                };
                let root = existing(ctx, &base)?;
                (
                    root,
                    Some((glob(r, false)?, glob(&format!("{r}/**"), false)?)),
                )
            }
            Some(r) => (existing(ctx, r)?, None),
        };
        let glob_arg = (args.get("glob").and_then(Value::as_str))
            .map(str::trim)
            .filter(|g| !g.is_empty())
            .map(str::to_string);
        let (mut include, mut exclude) = (vec![], vec![]);
        for p in glob_arg.as_deref().map(patterns).unwrap_or_default() {
            match p.strip_prefix('!') {
                Some(out) => exclude.push(glob(out.trim(), false)?),
                None => include.push(glob(p, false)?),
            }
        }
        Ok(Self {
            root,
            under,
            include,
            exclude,
            root_arg,
            glob_arg,
        })
    }

    /// Whether `path` is under a `root` pattern, or anywhere for a plain `root`.
    pub fn under(&self, ctx: &ToolContext, path: &Path) -> bool {
        self.under.as_ref().is_none_or(|(at, inside)| {
            let rel = relative(&ctx.root, path);
            at.is_match(&rel) || inside.is_match(&rel)
        })
    }

    /// Whether the file at `path` is searched.
    pub fn wants(&self, ctx: &ToolContext, path: &Path) -> bool {
        if !self.under(ctx, path) {
            return false;
        }
        let name = path.file_name().unwrap_or_default();
        let rel = relative(&ctx.root, path);
        let hit = |g: &GlobMatcher| g.is_match(name) || g.is_match(&rel);
        (self.include.is_empty() || self.include.iter().any(hit)) && !self.exclude.iter().any(hit)
    }

    /// "No matches." with what was searched, or, when nothing was, why.
    pub fn no_matches(&self, files: usize) -> String {
        let mut where_ = String::new();
        if let Some(r) = &self.root_arg {
            where_.push_str(&format!(" under `{r}`"));
        }
        if let Some(g) = &self.glob_arg {
            where_.push_str(&format!(" matching `{g}`"));
        }
        match files {
            0 if self.glob_arg.is_some() => format!(
                "No matches. No file{where_} was searched: the glob leaves every file out. \
                 Patterns match a file's name or its path from the workspace root; start one \
                 with `!` to leave files out."
            ),
            0 => format!("No matches. There are no files{where_} to search."),
            1 => format!("No matches. Searched 1 file{where_}."),
            n => format!("No matches. Searched {n} files{where_}."),
        }
    }
}

/// `rel` resolved, or what's there instead when it doesn't exist.
fn existing(ctx: &ToolContext, rel: &str) -> Result<PathBuf, String> {
    let path = resolve(&ctx.root, rel)?;
    if path.exists() {
        return Ok(path);
    }
    let mut dir = path.as_path();
    let mut missing = None;
    while !dir.exists() {
        missing = dir.file_name().map(|n| n.to_string_lossy().to_lowercase());
        let Some(parent) = dir.parent() else { break };
        dir = parent;
    }
    let like = |name: &str| {
        let name = name.to_lowercase();
        missing
            .as_deref()
            .is_some_and(|m| name.contains(m) || (m.contains(&name) && name.len() >= 3))
    };
    let mut near: Vec<String> = std::fs::read_dir(dir)
        .map(|it| {
            it.filter_map(Result::ok)
                .filter(|e| like(&e.file_name().to_string_lossy()))
                .map(|e| {
                    let dir = e.file_type().is_ok_and(|t| t.is_dir());
                    let rel = relative(&ctx.root, &e.path());
                    if dir { format!("{rel}/") } else { rel }
                })
                .collect()
        })
        .unwrap_or_default();
    near.sort();
    near.truncate(12);
    Err(if near.is_empty() {
        format!(
            "`{rel}` doesn't exist. Leave `root` out to search everything, or find the \
             directory with mode=name."
        )
    } else {
        format!("`{rel}` doesn't exist. Similar: {}", near.join(", "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_split_outside_braces() {
        assert_eq!(
            patterns("*.{ts,tsx}, !*.test.ts"),
            ["*.{ts,tsx}", "!*.test.ts"]
        );
        assert_eq!(patterns("!**/locales/**"), ["!**/locales/**"]);
        assert_eq!(patterns(" , "), Vec::<&str>::new());
    }
}
