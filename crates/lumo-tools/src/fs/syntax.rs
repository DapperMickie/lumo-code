//! What a source file defines, found by parsing it with tree-sitter: names, kinds and the lines
//! they span, for `mode=symbol`, `mode=outline` and the outline under a cut-off `fs_read`.
//!
//! Nothing is kept on disk. Parses are cached in memory by the hash of the file's contents, so a
//! checkout that swaps thousands of files leaves nothing stale behind, and a file seen twice in
//! one session is parsed once.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

use sha2::{Digest, Sha256};
use tree_sitter::{Language, Parser, Query, QueryCursor, StreamingIterator};

/// One definition: `kind` is the query's capture (`function`, `class`, `method`, …).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Def {
    pub name: String,
    pub kind: &'static str,
    /// 0-based line of the name, which is what to show: a decorator can come first.
    pub line: usize,
    pub start: usize,
    pub end: usize,
    /// How many definitions enclose this one.
    pub depth: usize,
    /// The innermost definition enclosing this one, as an index into the same list.
    pub parent: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Lang {
    TypeScript,
    Tsx,
    JavaScript,
    Rust,
    Python,
    Go,
}

const TS_QUERY: &str = r#"
(function_declaration name: (_) @name) @function
(generator_function_declaration name: (_) @name) @function
(function_signature name: (_) @name) @function
(class_declaration name: (_) @name) @class
(abstract_class_declaration name: (_) @name) @class
(interface_declaration name: (_) @name) @interface
(type_alias_declaration name: (_) @name) @type
(enum_declaration name: (_) @name) @enum
(internal_module name: (_) @name) @namespace
(method_definition name: (_) @name) @method
(method_signature name: (_) @name) @method
(abstract_method_signature name: (_) @name) @method
(public_field_definition name: (_) @name value: [(arrow_function) (function_expression)]) @method
(program (lexical_declaration (variable_declarator name: (identifier) @name) @const))
(program (variable_declaration (variable_declarator name: (identifier) @name) @const))
(program (export_statement declaration: (lexical_declaration (variable_declarator name: (identifier) @name) @const)))
(program (export_statement declaration: (variable_declaration (variable_declarator name: (identifier) @name) @const)))
"#;

const JS_QUERY: &str = r#"
(function_declaration name: (_) @name) @function
(generator_function_declaration name: (_) @name) @function
(class_declaration name: (_) @name) @class
(method_definition name: (_) @name) @method
(field_definition property: (_) @name value: [(arrow_function) (function_expression)]) @method
(program (lexical_declaration (variable_declarator name: (identifier) @name) @const))
(program (variable_declaration (variable_declarator name: (identifier) @name) @const))
(program (export_statement declaration: (lexical_declaration (variable_declarator name: (identifier) @name) @const)))
(program (export_statement declaration: (variable_declaration (variable_declarator name: (identifier) @name) @const)))
"#;

const RUST_QUERY: &str = r#"
(function_item name: (_) @name) @function
(function_signature_item name: (_) @name) @function
(struct_item name: (_) @name) @struct
(enum_item name: (_) @name) @enum
(union_item name: (_) @name) @union
(trait_item name: (_) @name) @trait
(type_item name: (_) @name) @type
(const_item name: (_) @name) @const
(static_item name: (_) @name) @static
(mod_item name: (_) @name) @module
(macro_definition name: (_) @name) @macro
(impl_item type: (_) @name) @impl
"#;

const PYTHON_QUERY: &str = r#"
(function_definition name: (_) @name) @function
(class_definition name: (_) @name) @class
(module (expression_statement (assignment left: (identifier) @name) @const))
"#;

const GO_QUERY: &str = r#"
(function_declaration name: (_) @name) @function
(method_declaration name: (_) @name) @method
(type_spec name: (_) @name) @type
(source_file (const_declaration (const_spec name: (_) @name) @const))
(source_file (var_declaration (var_spec name: (_) @name) @var))
"#;

/// Kinds that implement something defined elsewhere rather than define a name.
pub(super) const NOT_DEFINING: &[&str] = &["impl"];

impl Lang {
    fn of(path: &Path) -> Option<Lang> {
        Some(match path.extension()?.to_str()? {
            "ts" | "mts" | "cts" => Lang::TypeScript,
            "tsx" => Lang::Tsx,
            "js" | "mjs" | "cjs" | "jsx" => Lang::JavaScript,
            "rs" => Lang::Rust,
            "py" | "pyi" => Lang::Python,
            "go" => Lang::Go,
            _ => return None,
        })
    }

    fn grammar(self) -> Option<&'static (Language, Query)> {
        fn load(lang: Language, src: &str) -> Option<(Language, Query)> {
            Query::new(&lang, src).ok().map(|q| (lang, q))
        }
        static TS: LazyLock<Option<(Language, Query)>> =
            LazyLock::new(|| load(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(), TS_QUERY));
        static TSX: LazyLock<Option<(Language, Query)>> =
            LazyLock::new(|| load(tree_sitter_typescript::LANGUAGE_TSX.into(), TS_QUERY));
        static JS: LazyLock<Option<(Language, Query)>> =
            LazyLock::new(|| load(tree_sitter_javascript::LANGUAGE.into(), JS_QUERY));
        static RUST: LazyLock<Option<(Language, Query)>> =
            LazyLock::new(|| load(tree_sitter_rust::LANGUAGE.into(), RUST_QUERY));
        static PYTHON: LazyLock<Option<(Language, Query)>> =
            LazyLock::new(|| load(tree_sitter_python::LANGUAGE.into(), PYTHON_QUERY));
        static GO: LazyLock<Option<(Language, Query)>> =
            LazyLock::new(|| load(tree_sitter_go::LANGUAGE.into(), GO_QUERY));
        match self {
            Lang::TypeScript => &*TS,
            Lang::Tsx => &*TSX,
            Lang::JavaScript => &*JS,
            Lang::Rust => &*RUST,
            Lang::Python => &*PYTHON,
            Lang::Go => &*GO,
        }
        .as_ref()
    }
}

/// Whether `definitions` can read this file.
pub(super) fn supported(path: &Path) -> bool {
    Lang::of(path).and_then(Lang::grammar).is_some()
}

/// Parses kept, so the cache can't grow without bound over a long session.
const MAX_CACHED: usize = 20_000;

type Parses = HashMap<[u8; 32], Arc<Vec<Def>>>;

/// The definitions in `text`, in order, or `None` for a language this doesn't parse.
pub(super) fn definitions(path: &Path, text: &str) -> Option<Arc<Vec<Def>>> {
    static CACHE: LazyLock<Mutex<Parses>> = LazyLock::new(Default::default);
    let lang = Lang::of(path)?;
    let (grammar, query): &'static (Language, Query) = lang.grammar()?;
    let mut hash = Sha256::new();
    hash.update([lang as u8]);
    hash.update(text.as_bytes());
    let key: [u8; 32] = hash.finalize().into();
    if let Some(hit) = CACHE.lock().ok()?.get(&key) {
        return Some(hit.clone());
    }
    let defs = Arc::new(parse(grammar, query, text)?);
    let mut cache = CACHE.lock().ok()?;
    if cache.len() >= MAX_CACHED {
        cache.clear();
    }
    cache.insert(key, defs.clone());
    Some(defs)
}

fn parse(grammar: &Language, query: &'static Query, text: &str) -> Option<Vec<Def>> {
    thread_local! {
        static PARSER: RefCell<Parser> = RefCell::new(Parser::new());
    }
    let tree = PARSER.with(|p| {
        let mut p = p.borrow_mut();
        p.set_language(grammar).ok()?;
        p.parse(text, None)
    })?;
    let names = query.capture_names();
    let mut defs: Vec<(usize, usize, Def)> = vec![];
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, tree.root_node(), text.as_bytes());
    while let Some(m) = matches.next() {
        let (mut name, mut def) = (None, None);
        for c in m.captures {
            match names[c.index as usize] {
                "name" => name = Some(c.node),
                kind => def = Some((kind, c.node)),
            }
        }
        let (Some(name), Some((kind, node))) = (name, def) else {
            continue;
        };
        let Ok(id) = name.utf8_text(text.as_bytes()) else {
            continue;
        };
        defs.push((
            node.start_byte(),
            node.end_byte(),
            Def {
                name: id.to_string(),
                kind,
                line: name.start_position().row,
                start: node.start_position().row,
                end: node.end_position().row,
                depth: 0,
                parent: None,
            },
        ));
    }
    // Outermost first where two start together, so each one's enclosers come before it.
    defs.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    defs.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1 && a.2.name == b.2.name);
    let mut out: Vec<Def> = Vec::with_capacity(defs.len());
    // Byte ranges of the definitions enclosing the current one, innermost last.
    let mut open: Vec<(usize, usize)> = vec![];
    for (start, end, mut def) in defs {
        while open.last().is_some_and(|&(_, e)| out_of(start, end, e)) {
            open.pop();
        }
        def.depth = open.len();
        def.parent = open.last().map(|&(i, _)| i);
        open.push((out.len(), end));
        out.push(def);
    }
    Some(out)
}

/// Whether a definition at `start..end` lies outside one that ends at `outer_end`.
fn out_of(start: usize, end: usize, outer_end: usize) -> bool {
    start >= outer_end || end > outer_end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defs(file: &str, text: &str) -> Vec<(String, &'static str, usize, usize)> {
        definitions(Path::new(file), text)
            .unwrap()
            .iter()
            .map(|d| (d.name.clone(), d.kind, d.line + 1, d.depth))
            .collect()
    }

    #[test]
    fn every_query_compiles() {
        for lang in [
            Lang::TypeScript,
            Lang::Tsx,
            Lang::JavaScript,
            Lang::Rust,
            Lang::Python,
            Lang::Go,
        ] {
            assert!(lang.grammar().is_some());
        }
    }

    #[test]
    fn typescript_definitions_and_their_nesting() {
        let src = "\
import { x } from './x';
export const LIMIT = 10;
export function load(a: string): void {
    const inner = 1;
}
export class Repo extends Base {
    @memo()
    async fetch(id: string) {}
    handle = () => {};
    count = 0;
}
export interface Shape { area(): number }
export type Id = string;
export enum Mode { A, B }
const useThing = () => useState(0);
";
        assert_eq!(
            defs("a.ts", src),
            [
                ("LIMIT".into(), "const", 2, 0),
                ("load".into(), "function", 3, 0),
                ("Repo".into(), "class", 6, 0),
                ("fetch".into(), "method", 8, 1),
                ("handle".into(), "method", 9, 1),
                ("Shape".into(), "interface", 12, 0),
                ("area".into(), "method", 12, 1),
                ("Id".into(), "type", 13, 0),
                ("Mode".into(), "enum", 14, 0),
                ("useThing".into(), "const", 15, 0),
            ]
        );
    }

    #[test]
    fn tsx_components() {
        let src =
            "export const Banner = ({ show }: Props) => {\n    return <div>{show}</div>;\n};\n";
        assert_eq!(defs("a.tsx", src), [("Banner".into(), "const", 1, 0)]);
    }

    #[test]
    fn rust_python_and_go() {
        let rs =
            "pub struct Repo;\nimpl Repo {\n    pub fn load(&self) {}\n}\nconst MAX: u8 = 1;\n";
        assert_eq!(
            defs("a.rs", rs),
            [
                ("Repo".into(), "struct", 1, 0),
                ("Repo".into(), "impl", 2, 0),
                ("load".into(), "function", 3, 1),
                ("MAX".into(), "const", 5, 0),
            ]
        );
        let py = "LIMIT = 3\n\nclass Repo:\n    def load(self):\n        pass\n";
        assert_eq!(
            defs("a.py", py),
            [
                ("LIMIT".into(), "const", 1, 0),
                ("Repo".into(), "class", 3, 0),
                ("load".into(), "function", 4, 1),
            ]
        );
        let go = "package a\n\ntype Repo struct{}\n\nfunc (r *Repo) Load() {}\n\nfunc New() *Repo { return nil }\n";
        assert_eq!(
            defs("a.go", go),
            [
                ("Repo".into(), "type", 3, 0),
                ("Load".into(), "method", 5, 0),
                ("New".into(), "function", 7, 0),
            ]
        );
    }

    #[test]
    fn other_languages_are_not_parsed() {
        assert!(definitions(Path::new("a.rb"), "def load; end").is_none());
        assert!(!supported(Path::new("README.md")));
    }
}
