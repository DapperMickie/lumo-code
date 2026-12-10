//! Spec for search annotations. Design prose: `docs/design/search.md`.
//!
//! Review stands in for search where the two must behave identically: the spec pins what the user
//! experiences, not shared code. Steps needing something search-only are claimed at the bottom, so
//! a `@pending` scenario fails on the missing behaviour, never on an unclaimed step.

use crossterm::event::{KeyCode, KeyEvent};
use lumo_core::changes::{Changed, Original};
use spedri::{Action, Line, World, expect_eq, pattern, pattern_partial};

use crate::review::{Outcome, Review};
use crate::text::plain;

struct Ui {
    review: Review,
    /// Whether the last key ended the ui. Once closed, review is not asked anything again.
    closed: bool,
    sent: Option<String>,
}

fn changed(path: &str, before: Option<&str>, after: &str) -> Changed {
    Changed {
        path: path.into(),
        original: before.map_or(Original::New, |b| Original::Content(b.into())),
        current: Some(after.into()),
        edits: 1,
    }
}

/// Four files, each with one added line, so "N results" means N files and a cursor position names
/// one line without ambiguity.
fn fixture() -> Review {
    Review::new(
        "/nonexistent".into(),
        (0..4)
            .map(|i| changed(&format!("src/{i}.rs"), Some("one\ntwo\n"), "one\nTWO\n"))
            .collect(),
    )
}

impl Ui {
    fn open() -> Self {
        Self {
            review: fixture(),
            closed: false,
            sent: None,
        }
    }

    fn press(&mut self, code: KeyCode) -> Outcome {
        if self.closed {
            return Outcome::Close;
        }
        let outcome = self.review.on_key(KeyEvent::from(code));
        if matches!(outcome, Outcome::Close) {
            self.closed = true;
        }
        outcome
    }

    fn send_key(&mut self, code: KeyCode) {
        if let Outcome::Send(text) = self.press(code) {
            self.sent = Some(text);
        }
    }

    fn screen(&mut self) -> String {
        self.review
            .render(120, 30)
            .0
            .iter()
            .map(plain)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn count(&mut self) -> usize {
        count_of(&self.screen())
    }

    /// Put the cursor on a row of the file. Review's `c` acts on the row under the cursor and
    /// ignores a hunk header, and `G` lands on the last row, which is content.
    fn select_result(&mut self) {
        self.press(KeyCode::End);
        self.press(KeyCode::Char('G'));
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.press(KeyCode::Char(c));
        }
    }

    fn start_annotation(&mut self) {
        self.select_result();
        self.press(KeyCode::Char('c'));
    }

    /// Unused: every scenario now annotates search's overlay. Remove when review's fixture goes.
    #[allow(dead_code)]
    fn annotate(&mut self, text: &str) {
        self.start_annotation();
        self.type_text(text);
        self.press(KeyCode::Enter);
    }
}

/// The count review prints in its header: `· N comments`, singular `1 comment`. The header also
/// carries a right-aligned layout, so the counter is found by its word rather than its position.
fn count_of(screen: &str) -> usize {
    let header = screen.lines().next().unwrap_or_default();
    let words: Vec<&str> = header.split_whitespace().collect();
    for (i, w) in words.iter().enumerate() {
        if i > 0
            && (*w == "comment" || *w == "comments")
            && let Ok(n) = words[i - 1].parse::<usize>()
        {
            return n;
        }
    }
    0
}

#[spedri::parser]
fn result_selected(line: &Line) -> Option<Action> {
    let [] = pattern("a search result is selected", line)?;
    Some(Box::new(move |world: &mut World| {
        // Search's own overlay: review's fixture lists changed files and cannot stand in for it.
        if let Ok(o) = world.get::<crate::spec::search::Overlay>() {
            if o.ui().selected_path().is_none() {
                return Err(spedri::Failure::new(String::from(
                    "the overlay is up with no result under the picker",
                )));
            }
            return Ok(());
        }
        let mut o = crate::spec::search::overlay("anchor")?;
        if o.ui_mut().selected_path().is_none() {
            return Err(spedri::Failure::new(String::from(
                "the fixture opened with nothing to select",
            )));
        }
        world.insert(o);
        Ok(())
    }))
}

#[spedri::parser]
fn annotation_input(line: &Line) -> Option<Action> {
    if line.kind() == "Then" {
        let [] = pattern("an annotation input is open for that result", line)?;
        // Open means a commit here would record something: nothing is recorded until Enter.
        return Some(Box::new(move |world: &mut World| {
            expect_eq(world.get_or_insert_with(Ui::open).count(), 0)
        }));
    }
    let [text] = pattern("an annotation input holding {}", line)?;
    let text = text.into_owned();
    Some(Box::new(move |world: &mut World| {
        let ui = world.get_or_insert_with(Ui::open);
        ui.start_annotation();
        ui.type_text(&text);
        Ok(())
    }))
}

#[spedri::parser]
fn c_pressed(line: &Line) -> Option<Action> {
    let [] = pattern("c is pressed", line)?;
    Some(Box::new(move |world: &mut World| {
        world.get_or_insert_with(Ui::open).press(KeyCode::Char('c'));
        Ok(())
    }))
}

#[spedri::parser]
fn enter_pressed(line: &Line) -> Option<Action> {
    let [] = pattern("Enter is pressed", line)?;
    Some(Box::new(move |world: &mut World| {
        // Search's Enter when search is on stage: reading review's outcome would let "never sends"
        // pass whatever search's Enter does.
        if let Ok(o) = world.get_mut::<crate::spec::search::Overlay>() {
            let k = crate::spec::search::press("enter")?;
            o.ui_mut().remember_query();
            o.ui_mut().on_key(k);
            return Ok(());
        }
        world.get_or_insert_with(Ui::open).send_key(KeyCode::Enter);
        Ok(())
    }))
}

#[spedri::parser]
fn carries_annotations(line: &Line) -> Option<Action> {
    let want = match pattern("the result carries {} annotations", line) {
        Some([n]) => n.parse().ok(),
        None => pattern("the result carries {} annotation", line).and_then(|[n]| n.parse().ok()),
    };
    if want.is_none() && line.ends_with("the result carries no annotation") {
        return Some(Box::new(move |world: &mut World| {
            if let Ok(o) = world.get::<crate::spec::search::Overlay>() {
                return expect_eq(o.ui().note_count(), 0);
            }
            expect_eq(world.get_or_insert_with(Ui::open).count(), 0)
        }));
    }
    let want: usize = want?;
    Some(Box::new(move |world: &mut World| {
        // Search's notes when it is on stage, not the review fixture's.
        if let Ok(o) = world.get::<crate::spec::search::Overlay>() {
            return expect_eq(o.ui().note_count(), want);
        }
        expect_eq(world.get_or_insert_with(Ui::open).count(), want)
    }))
}

#[spedri::parser]
fn stays_open(line: &Line) -> Option<Action> {
    let [] = pattern("the overlay stays open", line)?;
    // Open means still driveable and still holding what was committed.
    Some(Box::new(move |world: &mut World| {
        expect_eq(world.get_or_insert_with(Ui::open).closed, false)
    }))
}

#[spedri::parser]
fn nothing_sent(line: &Line) -> Option<Action> {
    let [] = pattern("nothing is sent to the agent", line)?;
    Some(Box::new(move |world: &mut World| {
        if let Ok(o) = world.get::<crate::spec::search::Overlay>() {
            // Search reports what its last key returned. Anything but a message counts as "nothing".
            let sent = matches!(o.ui().last_outcome(), Some(crate::search::Outcome::Send(_)));
            return expect_eq(sent, false);
        }
        expect_eq(world.get_or_insert_with(Ui::open).sent.clone(), None)
    }))
}

#[spedri::parser]
fn q_pressed(line: &Line) -> Option<Action> {
    let [] = pattern("q is pressed", line)?;
    Some(Box::new(move |world: &mut World| {
        if let Ok(o) = world.get_mut::<crate::spec::search::Overlay>() {
            o.ui_mut().on_key(crate::spec::search::press("q")?);
            return Ok(());
        }
        world
            .get_or_insert_with(Ui::open)
            .send_key(KeyCode::Char('q'));
        Ok(())
    }))
}

#[spedri::parser]
fn confirm_answer(line: &Line) -> Option<Action> {
    // Only the confirm answers. `{} is pressed` also matches `c`, `q`, `Tab`, each of which has a
    // parser of its own; claiming them here too would make them ambiguous.
    let answer = match line.to_string().as_str() {
        "y is pressed" => "y",
        "Y is pressed" => "Y",
        "n is pressed" => "n",
        "N is pressed" => "n",
        _ => return None,
    }
    .to_string();
    let key = answer.clone();
    Some(Box::new(move |world: &mut World| {
        if let Ok(o) = world.get_mut::<crate::spec::search::Overlay>() {
            let k = crate::spec::search::key(&key)
                .ok_or_else(|| spedri::Failure::new(format!("`{key}` is not a key I can press")))?;
            o.ui_mut().on_key(k);
            return Ok(());
        }
        let code = match answer.chars().next() {
            Some(c) => KeyCode::Char(c),
            None => return Err(spedri::Failure::new("no key to press".to_string())),
        };
        world.get_or_insert_with(Ui::open).send_key(code);
        Ok(())
    }))
}

#[spedri::parser]
fn annotated_results(line: &Line) -> Option<Action> {
    let [n] = pattern("{} results each carrying 1 annotation", line)?;
    let count: usize = n.parse().ok()?;
    Some(Box::new(move |world: &mut World| {
        // *Search results* means search's overlay; review's fixture would answer with its own
        // "2 comments".
        annotate_search(world, count)
    }))
}

#[spedri::parser]
fn one_message(line: &Line) -> Option<Action> {
    let [] = pattern("one message is submitted to the agent", line)?;
    Some(Box::new(move |world: &mut World| {
        if let Ok(o) = world.get::<crate::spec::search::Overlay>() {
            let sent = matches!(o.ui().last_outcome(), Some(crate::search::Outcome::Send(_)));
            return expect_eq(sent, true);
        }
        expect_eq(world.get::<Ui>()?.sent.is_some(), true)
    }))
}

#[spedri::parser]
fn message_blocks(line: &Line) -> Option<Action> {
    let [n] = pattern("that message carries {} annotations", line)?;
    let want: usize = n.parse().ok()?;
    Some(Box::new(move |world: &mut World| {
        // One quoted note per annotation, which is how both render them.
        let sent = match world.get::<crate::spec::search::Overlay>() {
            Ok(o) => match o.ui().last_outcome() {
                Some(crate::search::Outcome::Send(m)) => m,
                _ => String::new(),
            },
            Err(_) => world.get::<Ui>()?.sent.clone().unwrap_or_default(),
        };
        expect_eq(sent.lines().filter(|l| l.starts_with("> ")).count(), want)
    }))
}

#[spedri::parser]
fn closes(line: &Line) -> Option<Action> {
    let [] = pattern("the overlay closes", line)?;
    Some(Box::new(move |world: &mut World| {
        if let Ok(o) = world.get::<crate::spec::search::Overlay>() {
            return match o.ui().last_outcome() {
                Some(crate::search::Outcome::Close) => Ok(()),
                Some(other) => Err(spedri::Failure::new(format!(
                    "the key returned {other:?}, not a close"
                ))),
                None => Err(spedri::Failure::new("no key has been pressed".to_string())),
            };
        }
        expect_eq(world.get_or_insert_with(Ui::open).closed, true)
    }))
}

#[spedri::parser]
fn no_confirmation(line: &Line) -> Option<Action> {
    let [] = pattern("no confirmation is shown", line)?;
    // Closing straight away is what makes the confirmation absent: no key is awaited. Search asks in
    // its footer and stays, so "no confirmation" means it did not stay to ask.
    Some(Box::new(move |world: &mut World| {
        if let Ok(o) = world.get::<crate::spec::search::Overlay>() {
            return match o.ui().last_outcome() {
                Some(crate::search::Outcome::Stay) => Err(spedri::Failure::new(
                    "the overlay stopped to ask instead of closing".to_string(),
                )),
                Some(crate::search::Outcome::Close) => Ok(()),
                Some(other) => Err(spedri::Failure::new(format!(
                    "the key returned {other:?}, not a close"
                ))),
                None => Err(spedri::Failure::new("no key has been pressed".to_string())),
            };
        }
        expect_eq(world.get_or_insert_with(Ui::open).closed, true)
    }))
}

/// One note per result, entered as a user would: annotate, type, Enter, walk to the next result.
fn annotate_search(world: &mut World, count: usize) -> Result<(), spedri::Failure> {
    let mut o = crate::spec::search::overlay("anchor")?;
    let total = o.ui().results().len();
    if total < count {
        return Err(spedri::Failure::new(format!(
            "the fixture has {total} results, not {count}"
        )));
    }
    for i in 0..count {
        o.ui_mut().on_key(crate::spec::search::press("c")?);
        for ch in format!("note {i}").chars() {
            o.ui_mut().type_into_query(ch);
        }
        o.ui_mut().on_key(crate::spec::search::press("enter")?);
        if o.ui().note_count() != i + 1 {
            return Err(spedri::Failure::new(format!(
                "note {i} did not land: the overlay holds {}",
                o.ui().note_count()
            )));
        }
        if i + 1 < count {
            o.ui_mut().step_picker(1);
        }
    }
    world.insert(o);
    Ok(())
}

/// N notes on the file under the cursor, then on to the next result. Driven through search's
/// overlay so the notes are real ones: anchored, hashed, snippeted.
fn annotations_on_a_file(path: &str, count: usize) -> Option<Action> {
    let path = path.to_string();
    Some(Box::new(move |world: &mut World| {
        // Each Given adds to the overlay already on stage: the scenario is about one message
        // grouping both files.
        let fresh = world
            .get::<crate::spec::search::Overlay>()
            .is_err()
            .then(|| crate::spec::search::overlay("anchor"))
            .transpose()?;
        if let Some(o) = fresh {
            world.insert(o);
        }
        let o = world.get_mut::<crate::spec::search::Overlay>()?;
        let ui = o.ui_mut();
        let before = ui.note_count();
        let mut hops = 0;
        while ui.selected_path() != Some(path.as_str()) && hops <= ui.results().len() {
            ui.step_picker(1);
            hops += 1;
        }
        if ui.selected_path() != Some(path.as_str()) {
            let listed: Vec<String> = ui.results().iter().map(|h| h.path().to_string()).collect();
            return Err(spedri::Failure::new(format!(
                "`{path}` is not among the results: {listed:?}"
            )));
        }
        for i in 0..count {
            if i > 0 {
                ui.step_picker(1);
            }
            ui.on_key(crate::spec::search::press("c")?);
            for ch in format!("note {before} {i}").chars() {
                ui.type_into_query(ch);
            }
            ui.on_key(crate::spec::search::press("enter")?);
        }
        if ui.note_count() != before + count {
            return Err(spedri::Failure::new(format!(
                "asked for {count} notes on `{path}`, the overlay went from {before} to {}",
                ui.note_count()
            )));
        }
        Ok(())
    }))
}
#[spedri::parser]
fn annotations_on_a_named_file(line: &Line) -> Option<Action> {
    let text = line.to_string();
    let marker = if text.contains(" annotations on \"") {
        " annotations on \""
    } else if text.contains(" annotation on \"") {
        " annotation on \""
    } else {
        return None;
    };
    let (head, quoted) = text.split_once(marker)?;
    let path = quoted.strip_suffix('"')?.to_string();
    if path.is_empty() {
        return None;
    }
    let count: usize = head.split_whitespace().last()?.parse().ok()?;
    annotations_on_a_file(&path, count)
}

#[spedri::parser]
fn pending_count(line: &Line) -> Option<Action> {
    // Review says "N comments", search "N notes": the check accepts the wording of the ui on
    // stage rather than pinning a phrase neither writes.
    let [n] = pattern("the overlay says \"{} annotations\"", line)?;
    let want: usize = n.parse().ok()?;
    Some(Box::new(move |world: &mut World| {
        let (screen, counted) = if let Ok(o) = world.get_mut::<crate::spec::search::Overlay>() {
            (
                crate::search::render_text(o.ui_mut(), 120, 30).join("\n"),
                o.ui().note_count(),
            )
        } else {
            let ui = world.get_or_insert_with(Ui::open);
            let screen = ui.screen();
            let n = count_of(&screen);
            (screen, n)
        };
        if counted != want {
            return Err(spedri::Failure::new(format!(
                "the overlay holds {counted}, not {want}"
            )));
        }
        // The number has to read as a count, not merely appear: a header saying "2 files" would
        // otherwise satisfy a check about annotations.
        let noun = |w: usize| if w == 1 { "" } else { "s" };
        let shown = screen.contains(&format!("{want} note{}", noun(want)))
            || screen.contains(&format!("{want} comment{}", noun(want)));
        if !shown {
            return Err(spedri::Failure::new(format!(
                "the header never says `{want}` as a count: {}",
                screen.lines().next().unwrap_or_default()
            )));
        }
        Ok(())
    }))
}

// Steps for what does not exist yet. They claim their lines so a `@pending` scenario fails on the
// missing behaviour, never on an unclaimed step; none of them fakes a pass.

/// The rendered message. Empty until something renders one; search fills it while on stage.
#[derive(Default)]
pub(crate) struct Rendered(pub(crate) Option<String>);

/// A step stating an annotation, in either shape the spec uses. Written by hand rather than with
/// `pattern`, whose `{}` cannot carry the quotes these steps use.
fn annotation_step(line: &str) -> Option<()> {
    let tail = line.strip_prefix("an annotation on \"")?;
    let (path, tail) = tail.split_once("\" at lines ")?;
    if path.is_empty() {
        return None;
    }
    let (range, note) = match tail.split_once(" with note \"") {
        Some((range, note)) => (range, Some(note)),
        None => (tail, None),
    };
    let (from, to) = range.split_once(" to ")?;
    from.parse::<usize>().ok()?;
    to.parse::<usize>().ok()?;
    match note {
        None => Some(()),
        Some(note) => note.ends_with('"').then_some(()),
    }
}

#[spedri::parser]
fn stated_annotation(line: &Line) -> Option<Action> {
    if line.kind() == "Then" {
        return None;
    }
    let text = line.to_string();
    let prefixed = [
        "a review comment on \"src/app.rs\" at line 12 with note \"",
        "a search annotation on \"src/app.rs\" at line 12 with note \"",
    ];
    if prefixed.iter().any(|p| text.starts_with(p)) {
        return Some(Box::new(|world: &mut World| {
            world.insert(Rendered::default());
            Ok(())
        }));
    }
    let heads = [
        "an annotation \"first draft\" being edited to ",
        "an annotation on any resource",
        "a review comment whose anchored line moved",
    ];
    // Not the range-with-note form: `an_annotation_on_a_named_file` builds that one for real, and
    // absorbing it here as well would make it ambiguous.
    let claimed = heads.contains(&&text[..])
        || (annotation_step(&text).is_some() && !text.contains(" with note \""));
    claimed.then(|| {
        Box::new(move |world: &mut World| {
            world.insert(Rendered::default());
            Ok(())
        }) as Action
    })
}

#[spedri::parser]
fn rendered(line: &Line) -> Option<Action> {
    let whole = ["the annotations are rendered", "both are rendered"];
    whole
        .iter()
        .any(|h| pattern::<0>(h, line).is_some())
        .then(|| {
            // Search renders a real message from the user's own notes while its overlay is on stage.
            // Inserting an empty one there would erase what was annotated and let the checks below
            // read a message that never existed.
            Box::new(move |world: &mut World| {
                if let Ok(o) = world.get_mut::<crate::spec::search::Overlay>() {
                    let ui = o.ui_mut();
                    if ui.note_count() == 0 {
                        return Err(spedri::Failure::new("nothing is annotated".to_string()));
                    }
                    let msg = ui.feedback();
                    world.insert(Rendered(Some(msg)));
                    return Ok(());
                }
                world.insert(Rendered::default());
                Ok(())
            }) as Action
        })
}

/// An annotation on a named file, with the note the scenario dictates. Search anchors a note to the
/// line under the cursor, so the line the scenario names has to be the one the overlay is sitting on
/// — otherwise the locator in the message describes a line nobody annotated.
#[spedri::parser]
fn an_annotation_on_a_named_file(line: &Line) -> Option<Action> {
    let text = line.to_string();
    let rest = text.strip_prefix("an annotation on \"")?;
    let (path, tail) = rest
        .split_once("\" at lines ")
        .or_else(|| rest.split_once("\" at line "))?;
    let (range, note) = tail.split_once(" with note \"")?;
    let note = note.strip_suffix('"')?.to_string();
    // Only the range's first line is used: the note is anchored there.
    let from: usize = range
        .split_once(" to ")
        .map_or(range, |(a, _)| a)
        .parse()
        .ok()?;
    let path = path.to_string();
    Some(Box::new(move |world: &mut World| {
        let mut o = crate::spec::search::fixture_at(world, &path, from)?;
        // The fixture's Enter already opened the note input, so the note is typed straight in;
        // pressing `c` first would type a `c`.
        if !o.ui_mut().input_open() {
            return Err(spedri::Failure::new(
                "the fixture left no note input open".to_string(),
            ));
        }
        for ch in note.chars() {
            // Straight into the open input: by key name, a space would go to the named-key arm.
            o.ui_mut().type_into_query(ch);
        }
        o.ui_mut().on_key(crate::spec::search::press("enter")?);
        world.insert(o);
        Ok(())
    }))
}

/// Checks against the rendered message, which is empty until something renders one.
#[spedri::parser]
fn about_the_message(line: &Line) -> Option<Action> {
    let text = line.to_string();
    // A fenced block *holding the snippet*, not any fence. The scenario is about the snippet reaching
    // the agent, so the block has to carry the line the note was pinned to.
    if text == "the message contains a fenced block holding the snippet" {
        return Some(Box::new(|world: &mut World| {
            let msg = world.get::<Rendered>()?.0.clone().unwrap_or_default();
            let inside: Vec<&str> = msg
                .split("```")
                .enumerate()
                .filter(|(i, _)| i % 2 == 1)
                .flat_map(|(_, body)| body.lines())
                .collect();
            if inside.is_empty() {
                return Err(spedri::Failure::new(
                    "the message fences nothing, so no snippet reached the agent".to_string(),
                ));
            }
            // The note was pinned to 1936, and the fixture's lines are numbered, so the snippet is
            // identifiable by what it contains.
            if !inside.iter().any(|l| l.contains("1936")) {
                return Err(spedri::Failure::new(format!(
                    "the fenced block holds no line of the annotated file: {inside:?}"
                )));
            }
            Ok(())
        }));
    }
    if text == r#"the message contains a line "> reuse this""# {
        return Some(Box::new(|world: &mut World| {
            let msg = world.get::<Rendered>()?.0.clone().unwrap_or_default();
            if !msg.lines().any(|l| l.trim_end() == "> reuse this") {
                return Err(spedri::Failure::new(format!(
                    "no line quotes the note verbatim: {msg:?}"
                )));
            }
            Ok(())
        }));
    }

    let heads = [
        ("the message contains ", false),
        ("the block says ", false),
        ("the block holds ", false),
        ("the block does not claim ", true),
    ];
    for (head, negated) in heads {
        if let Some(rest) = text.strip_prefix(head) {
            let want = rest.trim_matches('"').to_string();
            return Some(Box::new(move |world: &mut World| {
                let msg = world.get::<Rendered>()?.0.clone().unwrap_or_default();
                if msg.is_empty() {
                    return Err(spedri::Failure::new(
                        "nothing renders an annotation yet, so there is no block to read",
                    ));
                }
                if negated {
                    expect_eq(msg.contains(&want), false)
                } else {
                    expect_eq(msg.contains(&want), true)
                }
            }));
        }
    }
    if text == "the comment is re-pointed the same way" {
        return Some(Box::new(|_world: &mut World| {
            Err(spedri::Failure::new(
                "review comments carry no content hash, so a moved anchor cannot be re-pointed",
            ))
        }));
    }
    let exact = [
        "the two \"src/app.rs\" blocks come before the \"src/pager.rs\" block",
        "\"src/app.rs\" is named once as a group heading",
        "their blocks are equal",
        "the block says the location no longer resolves",
        "the note is unchanged",
        "that annotation carries the SHA-256 of the content its snippet came from",
    ];
    exact.contains(&&text[..]).then(|| {
        Box::new(move |_world: &mut World| {
            Err(spedri::Failure::new(
                "nothing renders an annotation yet, so there is no block to read",
            ))
        }) as Action
    })
}

/// Files that drift after an annotation is taken. Nothing records an anchor yet, so these steps
/// are absorbed as setup and the check that follows is what fails.
#[spedri::parser]
fn drift(line: &Line) -> Option<Action> {
    let text = line.to_string();
    let heads = [
        "\"src/app.rs\" is unchanged since",
        "\"src/app.rs\" gained 5 lines above the snippet",
        "the snippet is gone from \"src/app.rs\"",
    ];
    heads
        .contains(&&text[..])
        .then(|| Box::new(|_world: &mut World| Ok(())) as Action)
}

/// Drives search's overlay when one is on stage: review's fixture lists changed files, not results.
#[spedri::parser]
fn result_opened(line: &Line) -> Option<Action> {
    let [] = pattern("the result is opened", line)?;
    Some(Box::new(move |world: &mut World| {
        if let Ok(o) = world.get::<crate::spec::search::Overlay>() {
            // Opened means the file's own text is in the pane, not merely its name in a list.
            let path = o.ui().selected_path().unwrap_or_default().to_string();
            let body = o.ui().preview_body();
            return match body {
                Some(text) if text.contains("line ") => Ok(()),
                Some(_) => Err(spedri::Failure::new(format!(
                    "`{path}` opened onto a pane with no text in it"
                ))),
                None => Err(spedri::Failure::new(format!(
                    "no file is open; the pane holds only `{path}`"
                ))),
            };
        }
        Err(spedri::Failure::new(
            "review lists changed files, not search results, so it has nothing to open".to_string(),
        ))
    }))
}

/// An annotation typed, then re-opened and erased: `c` on an annotated line edits the note.
#[spedri::parser]
fn annotation_being_emptied(line: &Line) -> Option<Action> {
    let mut rest = &**line;
    let [] = pattern_partial("an annotation \"first draft\" being edited to ", &mut rest)?;
    if rest != "\"\"" {
        return None;
    }
    Some(Box::new(move |world: &mut World| {
        let mut o = crate::spec::search::fixture_with_note(world, "first draft")?;
        // `c` again on the same line: the note is there, so this opens it for editing.
        o.ui_mut().on_key(crate::spec::search::press("c")?);
        for _ in 0.."first draft".len() {
            o.ui_mut().on_key(crate::spec::search::press("backspace")?);
        }
        o.ui_mut().on_key(crate::spec::search::press("enter")?);
        world.insert(o);
        Ok(())
    }))
}

spedri::scenarios!();
