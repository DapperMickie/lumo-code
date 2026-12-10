//! Spec for the query language and the providers it dispatches to. Design prose:
//! `docs/design/search.md`.
//!
//! The file provider is live, so its scenarios run against `lumo_tools::find_files` over a real
//! workspace on disk. Dispatching one query to several providers is not built, and those steps say
//! so rather than passing for the wrong reason.

use spedri::{Action, Failure, Line, World};

struct Workspace {
    _dir: tempfile::TempDir,
    root: std::path::PathBuf,
}

struct QueryText(String);

struct Found(Vec<String>);

/// Why nothing was found, when the query itself was the problem.
struct Refused(Option<String>);

/// The query the last run actually used.
struct Ran(String);

trait OrFail<T> {
    fn fail(self) -> Result<T, Failure>;
}

impl<T> OrFail<T> for Result<T, std::io::Error> {
    fn fail(self) -> Result<T, Failure> {
        self.map_err(|e| Failure::new(e.to_string()))
    }
}

/// A repository, because gitignore rules only apply inside one.
fn repo() -> Result<(tempfile::TempDir, std::path::PathBuf), Failure> {
    let dir = tempfile::tempdir().fail()?;
    std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .fail()?;
    let root = dir.path().to_path_buf();
    Ok((dir, root))
}

fn write(root: &std::path::Path, path: &str, body: &str) -> Result<(), Failure> {
    let full = root.join(path);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent).fail()?;
    }
    std::fs::write(full, body).fail()
}

fn build(files: &[(&str, &str)]) -> Result<Workspace, Failure> {
    let (dir, root) = repo()?;
    write(&root, ".gitignore", "")?;
    for (path, body) in files {
        write(&root, path, body)?;
    }
    Ok(Workspace { _dir: dir, root })
}

/// The query a step names, in the shapes the spec uses: `a search for "x"` as setup, `the query
/// "x" is run …` with the query quoted, and `{query} is run …` from an outline, where a row
/// substitutes the query bare because a quoted placeholder would read as text.
fn query_of(line: &str) -> Option<String> {
    let head = match line {
        _ if line.starts_with("a search for ") => "a search for ",
        _ if line.starts_with("the query ") => "the query ",
        _ if line.ends_with(" is run against the file provider") => "",
        _ => return None,
    };
    let mut rest = line.strip_prefix(head)?;
    // What follows the query: the run it belongs to, and for the two scenarios whose value cannot
    // survive an outline column (a space, a literal backslash) the modifier that says how it was
    // written. Longest first, so a modifier is taken before the run alone.
    for tail in [
        " unquoted is run against the file provider",
        " is dispatched",
        " is run against the file provider",
    ] {
        if let Some(q) = rest.strip_suffix(tail) {
            rest = q;
            break;
        }
    }
    bare(rest)
}

/// A query as written: quoted, or bare as an outline row substitutes it. spedri's own quoting
/// arrives escaped, so `\\"` here is the query's own quote character.
fn bare(q: &str) -> Option<String> {
    const ESCAPED: &str = "\\\"";
    let unescaped = q.replace(ESCAPED, "\"");
    let quote = "\"";
    if let Some(inner) = unescaped
        .strip_prefix(quote)
        .and_then(|r| r.strip_suffix(quote))
    {
        return Some(inner.to_string());
    }
    (!unescaped.contains('"')).then_some(unescaped)
}

fn quoted(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(from) = rest.find('"') {
        rest = &rest[from + 1..];
        match rest.find('"') {
            Some(to) => {
                out.push(rest[..to].to_string());
                rest = &rest[to + 1..];
            }
            None => break,
        }
    }
    out
}

#[spedri::parser]
fn query_setup(line: &Line) -> Option<Action> {
    if line.kind() != "Given" {
        return None;
    }
    let text = line.to_string();
    if text.starts_with("a search for ") {
        let q = query_of(&text)?;
        return Some(Box::new(move |world: &mut World| {
            world.insert(QueryText(q));
            Ok(())
        }));
    }
    if text == "a workspace holding one file" {
        return Some(Box::new(|world: &mut World| {
            world.insert(build(&[("src/app.rs", "fn anchor() {}\n")])?);
            Ok(())
        }));
    }
    let trees: &[(&str, &[&str])] = &[
        ("a workspace holding \"src/app.rs\"", &["src/app.rs"]),
        (
            "a workspace holding \"src/app.rs\" and \"src/apply.rs\" and \"vendor/app.rs\"",
            &["src/app.rs", "src/apply.rs", "vendor/app.rs"],
        ),
        (
            "a workspace holding \"src/app.rs\" and \"README.md\"",
            &["src/app.rs", "README.md"],
        ),
        (
            "a workspace holding \"src/app.rs\" and \"target/app.rs\" ignored by git",
            &[".gitignore", "src/app.rs", "target/app.rs"],
        ),
        (
            "a workspace holding \"notes/meeting minutes.md\"",
            &["notes/meeting minutes.md"],
        ),
        ("a workspace holding \"a*b.rs\"", &["a*b.rs"]),
    ];
    for (head, files) in trees {
        if text != *head {
            continue;
        }
        let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        return Some(Box::new(move |world: &mut World| {
            let (dir, root) = repo()?;
            // One of the scenarios is about gitignore, so that workspace ignores `target/`; the
            // rest ignore nothing, which is what makes their listings predictable.
            let ignores = files.contains(&".gitignore".to_string());
            write(&root, ".gitignore", if ignores { "target/\n" } else { "" })?;
            for path in files.iter().filter(|p| *p != ".gitignore") {
                write(&root, path, "fn anchor() {}\nfn other() {}\n")?;
            }
            world.insert(Workspace { _dir: dir, root });
            Ok(())
        }));
    }
    if text == "a workspace of 20000 files" {
        return Some(Box::new(|world: &mut World| {
            let (dir, root) = repo()?;
            write(&root, ".gitignore", "")?;
            for i in 0..20_000 {
                write(&root, &format!("src/f{i}/mod{i}.rs"), "// nothing here\n")?;
            }
            world.insert(Workspace { _dir: dir, root });
            Ok(())
        }));
    }
    if text == "a query the file provider cannot satisfy" {
        return Some(Box::new(|world: &mut World| {
            world.insert(QueryText("one two".into()));
            Ok(())
        }));
    }
    if text == "a query the file provider can satisfy but that matches nothing" {
        return Some(Box::new(|world: &mut World| {
            world.insert(QueryText("zip".into()));
            Ok(())
        }));
    }
    if text == "\"src/app.rs\" is deleted after the index is taken" {
        return Some(Box::new(|world: &mut World| {
            let root = world.get::<Workspace>()?.root.clone();
            std::fs::remove_file(root.join("src/app.rs")).fail()?;
            Ok(())
        }));
    }
    None
}

#[spedri::parser]
fn run_query(line: &Line) -> Option<Action> {
    if line.kind() != "When" {
        return None;
    }
    let text = line.to_string();
    if text == "both are dispatched" {
        return Some(Box::new(|world: &mut World| {
            let (dir, root) = repo()?;
            write(&root, ".gitignore", "")?;
            write(&root, "src/app.rs", "fn anchor() {}\n")?;
            // Asked in turn, as a registry would ask them, so the two answers stay distinguishable.
            let unsupported = lumo_tools::find_files(&root, "one two", 200).is_err();
            let files = lumo_tools::find_files(&root, "zip", 200).unwrap_or_default();
            world.insert(Workspace { _dir: dir, root });
            world.insert(Found(files));
            world.insert(Refused(Some(unsupported.to_string())));
            Ok(())
        }));
    }
    if !text.ends_with(" is run against the file provider") && text != "the query is dispatched" {
        return None;
    }
    let q = query_of(&text)?;
    Some(Box::new(move |world: &mut World| {
        // Built only when the scenario has no workspace, and held to the end of the step so its
        // directory outlives the search.
        let built;
        let root = match world.get::<Workspace>() {
            Ok(w) => w.root.clone(),
            Err(_) => {
                built = build(&[("src/app.rs", "fn anchor() {}\n")])?;
                built.root.clone()
            }
        };
        world.insert(Ran(q.clone()));
        match lumo_tools::find_files(&root, &q, 200) {
            Ok(files) => {
                world.insert(Found(files));
                world.insert(Refused(None));
            }
            Err(e) => {
                world.insert(Found(Vec::new()));
                world.insert(Refused(Some(e.explain())));
            }
        }
        Ok(())
    }))
}

#[spedri::parser]
fn dispatch_checks(line: &Line) -> Option<Action> {
    if line.kind() != "Then" {
        return None;
    }
    let text = line.to_string();
    if text == "the file provider says it does not support this query" {
        return Some(Box::new(|world: &mut World| {
            let q = match world.get::<Ran>() {
                Ok(r) => r.0.clone(),
                Err(_) => world.get::<QueryText>()?.0.clone(),
            };

            let made;
            let root = match world.get::<Workspace>() {
                Ok(w) => w.root.clone(),
                Err(_) => {
                    let (dir, root) = repo()?;
                    write(&root, ".gitignore", "")?;
                    write(&root, "src/app.rs", "fn anchor() {}\n")?;
                    made = Some(dir);
                    root
                }
            };
            let _ = made;
            match lumo_tools::find_files(&root, &q, 200) {
                Ok(files) => Err(Failure::new(format!(
                    "`{q}` was answered with {} result(s) instead of being declined",
                    files.len()
                ))),
                Err(e) => {
                    world.insert(Refused(Some(e.explain())));
                    Ok(())
                }
            }
        }));
    }
    if text == "it returns no results rather than wrong ones" {
        return Some(Box::new(|world: &mut World| {
            let refused = world
                .get::<Refused>()?
                .0
                .clone()
                .ok_or_else(|| Failure::new("the query was answered, not declined"))?;
            spedri::expect_eq(refused.contains("single search term"), true)
        }));
    }
    if text == "the first is reported as unsupported" {
        return Some(Box::new(|world: &mut World| {
            let said = world
                .get::<Refused>()?
                .0
                .clone()
                .ok_or_else(|| Failure::new("neither query was dispatched"))?;
            spedri::expect_eq(said, "true".to_string())
        }));
    }
    if text == "the second is reported as no results" {
        return Some(Box::new(|world: &mut World| {
            spedri::expect_eq(world.get::<Found>()?.0.clone(), Vec::<String>::new())
        }));
    }
    // Asking one query of several providers is not built: there is nothing to route it to.
    let plain = [
        "the file provider is asked",
        "no provider is told the query is unsupported",
        "it searches the path field",
    ];
    if plain.contains(&&text[..]) {
        let what = text.clone();
        return Some(Box::new(move |_world: &mut World| {
            Err(Failure::new(format!(
                "there is no registry to dispatch a query to, so `{what}` cannot hold"
            )))
        }));
    }
    None
}

#[spedri::parser]
fn result_checks(line: &Line) -> Option<Action> {
    if line.kind() != "Then" {
        return None;
    }
    let text = line.to_string();
    let hits = |world: &World| world.get::<Found>().map(|f| f.0.clone());
    let named = |world: &World, what: &str| {
        let q = world
            .get::<Ran>()
            .map(|r| r.0.clone())
            .or_else(|_| world.get::<QueryText>().map(|q| q.0.clone()))
            .unwrap_or_default();
        let why = world
            .get::<Refused>()
            .ok()
            .and_then(|r| r.0.clone())
            .map(|w| format!(" ({w})"))
            .unwrap_or_default();
        Failure::new(format!("`{q}`: {what}{why}"))
    };
    if text == "no file matches" {
        return Some(Box::new(move |world: &mut World| {
            let found = hits(world)?;
            if found.is_empty() {
                return Ok(());
            }
            Err(named(
                world,
                &format!("matched {found:?}, expected nothing"),
            ))
        }));
    }
    if text == "the result carries the SHA-256 of the file's content" {
        return Some(Box::new(move |world: &mut World| {
            Err(named(
                world,
                "a result is a path today; the hash that pins what was seen comes with annotations",
            ))
        }));
    }
    if text.starts_with("the result's provider is ") {
        return Some(Box::new(move |world: &mut World| {
            Err(named(world, "a result carries no provider name yet"))
        }));
    }
    if text.starts_with("cost at most ") {
        return Some(Box::new(move |world: &mut World| {
            let found = hits(world)?;
            if found.is_empty() {
                return Err(named(
                    world,
                    "nothing was searched, so nothing was measured",
                ));
            }
            Err(named(
                world,
                "the search is not metered yet, so its cost cannot be asserted",
            ))
        }));
    }
    // A rendered annotation block is `annotations`' subject, not a search result's.
    if text.starts_with("the block ") {
        return None;
    }
    let wants = quoted(&text);
    if wants.is_empty() {
        return None;
    }
    let negated = text.ends_with("does not") || text.ends_with("does not match");
    let every = text.contains(" and ");
    Some(Box::new(move |world: &mut World| {
        let found = hits(world)?;
        for path in &wants {
            let hit = found.iter().any(|f| f == path);
            if negated && hit {
                return Err(named(world, &format!("{path} matched, expected it not to")));
            }
            if !negated && !hit {
                return Err(named(world, &format!("{path} is not among {found:?}")));
            }
            if !every && !negated {
                break;
            }
        }
        Ok(())
    }))
}

spedri::scenarios!();
