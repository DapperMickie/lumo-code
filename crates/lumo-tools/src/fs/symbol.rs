//! `fs_search` with `mode=symbol`: where a name is defined, then where it's used. One call
//! instead of the usual round of guessed `export function foo|class foo` searches.
//!
//! In the languages `syntax` parses, definitions come from the parse, so a class field holding a
//! function counts and a comment or string naming one doesn't. Elsewhere they're found by line
//! shape (a declaration keyword before the name, a method signature, a module-level assignment),
//! which works in any language that declares things on one line but can miss exotic forms.
//! Neither keeps an index to go stale in a fresh worktree.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::syntax::{self, Def};
use super::{MAX_SEARCH_FILE_BYTES, is_binary, show_hits};
use crate::path::relative;
use crate::{ToolContext, ToolOutput, str_arg};

/// A name, or a path to one (`Foo.bar`, `Foo::bar`): the last part is what's looked up.
static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z_$][\w$]*(?:(?:\.|::|#)[A-Za-z_$][\w$]*)*$").expect("valid")
});

/// Words a method-signature pattern would otherwise take for a method named like them.
const NOT_METHODS: &[&str] = &[
    "if", "for", "while", "switch", "catch", "return", "function", "else", "match", "with",
];

/// Most references listed, so a common name doesn't flood the context.
const MAX_REFERENCES: usize = 40;

/// Lines a definition is shown with after and before it by default.
const DEFAULT_CONTEXT: usize = 2;

fn definition(id: &str) -> Result<Regex, String> {
    let id = regex::escape(id);
    let mods = r"(?:(?:export|default|pub(?:\([^)]*\))?|public|private|protected|internal|static|async|abstract|final|unsafe|const|extern|declare|override|readonly|open|data|sealed|inline|suspend|virtual)\s+)*";
    let kw = r"(?:function\*?|fn|def|func|fun|class|interface|type|enum|struct|trait|object|module|mod|const|let|var|val|protocol|record|union|namespace|macro_rules!)";
    let parts = [
        // `export async function foo`, `pub(crate) fn foo<T>`, `const foo =`, `class Foo`.
        format!(r"^\s*{mods}{kw}\s+(?:<[^>]*>\s*)?{id}(?:[^\w$]|$)"),
        // Go: `func (r *Repo) Foo(`.
        format!(r"^\s*func\s*\([^)]*\)\s*{id}(?:[^\w$]|$)"),
        // A method: `  async load(x: T): Promise<U> {`, `  get name() {`, `  static foo() {`.
        format!(
            r"^\s*(?:(?:public|private|protected|static|async|override|get|set|readonly|abstract)\s+)*\*?{id}\s*(?:<[^>]*>)?\([^)]*\)\s*(?::[^={{;]+)?\{{\s*$"
        ),
        // A property holding a function: `  load: async (x) =>`, `load = function (`.
        format!(
            r"^\s*(?:(?:public|private|protected|static|readonly)\s+)*{id}\s*[:=]\s*(?:async\s+)?(?:function\b|\([^)]*\)\s*(?::[^=]+)?=>|[\w$]+\s*=>)"
        ),
        // A module-level assignment: `FOO = 1`, `FOO: int = 1`.
        format!(r"^{id}\s*(?::[^=]+)?=[^=]"),
    ];
    Regex::new(&parts.map(|p| format!("(?:{p})")).join("|")).map_err(|e| e.to_string())
}

pub(super) fn symbol(args: &Value, ctx: &ToolContext) -> Result<ToolOutput, String> {
    let query = str_arg(args, "query")?.trim();
    if !NAME.is_match(query) {
        return Err(format!(
            "mode=symbol takes a name such as `load` or `Repo.load`, not `{query}`. \
            Use mode=content for a pattern."
        ));
    }
    let id = query.rsplit(['.', ':', '#']).next().unwrap_or(query);
    let defines = definition(id)?;
    let uses = Regex::new(&format!(r"(?:^|[^\w$]){}(?:[^\w$]|$)", regex::escape(id)))
        .map_err(|e| e.to_string())?;
    let scope = super::scope::Scope::new(args, ctx)?;
    let context = args
        .get("context")
        .and_then(Value::as_u64)
        .map_or(DEFAULT_CONTEXT, |c| c.min(20) as usize);
    let max = args
        .get("max_results")
        .and_then(Value::as_u64)
        .unwrap_or(MAX_REFERENCES as u64)
        .clamp(1, 1000) as usize;
    let method_name = NOT_METHODS.contains(&id);

    let (mut defs, mut refs) = (Vec::new(), Vec::new());
    let (mut n_defs, mut n_refs, mut searched) = (0usize, 0usize, 0usize);
    for entry in ignore::WalkBuilder::new(&scope.root)
        .sort_by_file_name(|a, b| a.cmp(b))
        .build()
        .filter_map(Result::ok)
    {
        if ctx.cancel.is_cancelled() {
            return Err("cancelled".into());
        }
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let path = entry.path();
        if !scope.wants(ctx, path) {
            continue;
        }
        if entry.metadata().map(|m| m.len()).unwrap_or(0) > MAX_SEARCH_FILE_BYTES {
            continue;
        }
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        if is_binary(&bytes) {
            continue;
        }
        searched += 1;
        let text = String::from_utf8_lossy(&bytes);
        if !uses.is_match(&text) {
            continue;
        }
        let parsed = syntax::definitions(path, &text).map(|defs| defined_on(&defs, query, id));
        let lines: Vec<&str> = text.lines().collect();
        let rel = relative(&ctx.root, path);
        let (mut def_hits, mut ref_hits) = (vec![], vec![]);
        for (i, line) in lines.iter().enumerate() {
            if !uses.is_match(line) {
                continue;
            }
            let defines_it = match &parsed {
                Some(at) => at.contains(&i),
                None => {
                    !method_name && defines.is_match(line) || is_keyword_decl(&defines, line, id)
                }
            };
            if defines_it {
                def_hits.push(i);
            } else {
                ref_hits.push(i);
            }
        }
        n_defs += def_hits.len();
        n_refs += ref_hits.len();
        if !def_hits.is_empty() {
            show_hits(&rel, &lines, &def_hits, context, &mut defs);
        }
        if refs.len() < max && !ref_hits.is_empty() {
            ref_hits.truncate(max - refs.len());
            show_hits(&rel, &lines, &ref_hits, 0, &mut refs);
        }
    }

    if n_defs == 0 && n_refs == 0 {
        return Ok(ToolOutput::ok(scope.no_matches(searched), "0 matches"));
    }
    let mut out = String::new();
    if n_defs == 0 {
        out.push_str(&format!(
            "No definition of `{id}` found: it may come from a dependency, or be declared in a \
            form this doesn't recognise (try mode=content with a pattern).\n"
        ));
    } else {
        out.push_str(&format!(
            "Definition{} of `{id}` ({n_defs}):\n{}\n",
            if n_defs == 1 { "" } else { "s" },
            defs.join("\n")
        ));
    }
    if n_refs > 0 {
        let shown = refs.len();
        out.push_str(&format!(
            "\nOther uses ({}):\n{}\n",
            if shown < n_refs {
                format!("{shown} of {n_refs}; narrow with `root` or `glob`")
            } else {
                n_refs.to_string()
            },
            refs.join("\n")
        ));
    }
    Ok(ToolOutput::ok(
        out,
        format!(
            "{n_defs} definition{}, {n_refs} use{}",
            if n_defs == 1 { "" } else { "s" },
            if n_refs == 1 { "" } else { "s" }
        ),
    ))
}

/// The lines (0-based) where `defs` define `id`. For `Repo.load`, only `load`s inside a `Repo`,
/// unless there are none.
fn defined_on(defs: &[Def], query: &str, id: &str) -> Vec<usize> {
    let named: Vec<&Def> = defs
        .iter()
        .filter(|d| d.name == id && !syntax::NOT_DEFINING.contains(&d.kind))
        .collect();
    let owner = query
        .strip_suffix(id)
        .map(|q| q.trim_end_matches(['.', ':', '#']))
        .and_then(|q| q.rsplit(['.', ':', '#']).next())
        .filter(|o| !o.is_empty());
    let owned: Vec<&Def> = match owner {
        Some(o) => named
            .iter()
            .copied()
            .filter(|d| d.parent.is_some_and(|p| defs[p].name == o))
            .collect(),
        None => vec![],
    };
    let chosen = if owned.is_empty() { named } else { owned };
    chosen.iter().map(|d| d.line).collect()
}

/// For a name that is also a keyword (`match`, `with`), only a line with a declaration keyword
/// counts as defining it: the method-signature shape would take every `if (x) {` for one.
fn is_keyword_decl(defines: &Regex, line: &str, id: &str) -> bool {
    NOT_METHODS.contains(&id)
        && defines.is_match(line)
        && line.split_whitespace().any(|w| {
            matches!(
                w,
                "fn" | "def" | "func" | "fun" | "function" | "class" | "const" | "let" | "var"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(id: &str, line: &str) -> bool {
        definition(id).unwrap().is_match(line)
    }

    #[test]
    fn recognises_declarations_across_languages() {
        for (id, line) in [
            ("load", "export async function load(x) {"),
            ("load", "pub(crate) async fn load<T>(x: T) {"),
            ("load", "def load(self, x):"),
            ("load", "func (r *Repo) load(x int) error {"),
            ("load", "export const load = async () => {"),
            ("Load", "export default class Load extends Base {"),
            ("load", "  private async load(x: string): Promise<void> {"),
            ("load", "  load: async (x) => {"),
            ("LIMIT", "LIMIT = 10"),
            ("Load", "pub struct Load;"),
            ("Load", "export type Load = {"),
        ] {
            assert!(def(id, line), "{id} in {line:?}");
        }
        for (id, line) in [
            ("load", "  const x = load(1);"),
            ("load", "  await load(x);"),
            ("load", "import { load } from './a';"),
            ("load", "  reload(x) {"),
            ("load", "if (load(x)) {"),
            ("load", "  return load;"),
        ] {
            assert!(!def(id, line), "{id} in {line:?}");
        }
    }

    #[test]
    fn names_with_dollars_and_paths() {
        assert!(def("$el", "const $el = document.body;"));
        assert!(NAME.is_match("Repo.load") && NAME.is_match("a::b") && NAME.is_match("$x"));
        assert!(!NAME.is_match("foo|bar") && !NAME.is_match("foo bar") && !NAME.is_match(""));
    }
}
