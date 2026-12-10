//! Spec for the review overlay. Drives a live `crate::review::Review` built from changes the scenario
//! describes, and asserts on where its cursor goes and what it draws.

use crossterm::event::{KeyCode, KeyEvent};
use lumo_core::changes::{Changed, Original};
use spedri::{Action, Line, World};

use crate::review::Review;

/// Every scenario looks through the same window. Eleven rows leave the diff pane seven, few enough
/// that two changes a screen apart are not both in view, so "the pane followed" and "the pane did
/// not move" are things a check can tell apart. At a usual height every row fits and neither could
/// fail.
const SCREEN: (usize, usize) = (120, 11);

/// Each file a scenario adds rebuilds the review, replaying the layout keys, so steps can come in
/// the order that reads best.
struct Session {
    changes: Vec<Changed>,
    full: bool,
    split: bool,
    review: Review,
    before: (usize, usize, usize),
}

impl Session {
    fn rebuild(&mut self) {
        self.review = Review::new("/nonexistent".into(), self.changes.clone());
        if self.full {
            self.review.on_key(key('f'));
        }
        if self.split {
            self.review.on_key(key('s'));
        }
    }

    fn render(&mut self) -> Vec<String> {
        let (rows, _) = self.review.render(SCREEN.0, SCREEN.1);
        rows.iter().map(crate::text::plain).collect()
    }
}

fn key(c: char) -> KeyEvent {
    KeyEvent::from(KeyCode::Char(c))
}

/// `path` as a text file whose numbered `lines` were rewritten. Every other line is unique, so the
/// diff cannot align a changed line with some other line and report the change somewhere else; the
/// file runs on past the last change so it has context below it as well.
fn text_change(path: &str, lines: &[usize]) -> Changed {
    let len = lines.iter().max().copied().unwrap_or(0) + 20;
    let body = |changed: bool| -> String {
        (1..=len)
            .map(|i| {
                if changed && lines.contains(&i) {
                    format!("changed {i}\n")
                } else {
                    format!("line {i}\n")
                }
            })
            .collect()
    };
    Changed {
        path: path.to_string(),
        original: Original::Content(body(false).into_bytes()),
        current: Some(body(true).into_bytes()),
        edits: 1,
    }
}

/// `path` with a new line inserted after each of the original's `after` lines, and nothing else
/// touched: a change with no old side at all. Each insertion pushes the lines below it down one, so
/// lines added after 10 and 80 are lines 11 and 82 of the result.
fn insertion(path: &str, after: &[usize]) -> Changed {
    let len = after.iter().max().copied().unwrap_or(0) + 20;
    let mut old = String::new();
    let mut new = String::new();
    for i in 1..=len {
        old.push_str(&format!("line {i}\n"));
        new.push_str(&format!("line {i}\n"));
        if after.contains(&i) {
            new.push_str(&format!("added after {i}\n"));
        }
    }
    Changed {
        path: path.to_string(),
        original: Original::Content(old.into_bytes()),
        current: Some(new.into_bytes()),
        edits: 1,
    }
}

/// `line 5`, `lines 10 and 80`, `lines 1, 2 and 3`. Every number has to parse: dropping the ones that
/// do not would quietly test a shorter list.
fn line_list(text: &str) -> Option<Vec<usize>> {
    let list = text
        .strip_prefix("lines ")
        .or_else(|| text.strip_prefix("line "))?;
    let lines = list
        .split(" and ")
        .flat_map(|part| part.split(", "))
        .map(|n| n.trim().parse::<usize>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    (!lines.is_empty() && !lines.contains(&0)).then_some(lines)
}

fn quoted_head(text: &str) -> Option<(bool, &str, &str)> {
    let (fresh, rest) = match text.strip_prefix("a review of ") {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (path, tail) = rest.strip_prefix('"')?.split_once("\" changed ")?;
    Some((fresh, path, tail))
}

fn add(world: &mut World, fresh: bool, change: Changed) -> Result<(), spedri::Failure> {
    if fresh {
        world.insert(Session {
            changes: Vec::new(),
            full: false,
            split: false,
            review: Review::new("/nonexistent".into(), Vec::new()),
            before: (0, 0, 0),
        });
    }
    let s = world.get_mut::<Session>()?;
    s.changes.push(change);
    s.rebuild();
    Ok(())
}

#[spedri::parser]
fn review_steps(line: &Line) -> Option<Action> {
    let text = line.to_string();
    if let Some((fresh, path, tail)) = quoted_head(&text) {
        let path = path.to_string();
        if tail == "as a binary" {
            return Some(Box::new(move |world: &mut World| {
                // A NUL in the first bytes is what marks a file binary.
                let change = Changed {
                    path: path.clone(),
                    original: Original::Content(vec![0, 1, 2]),
                    current: Some(vec![0, 1, 3]),
                    edits: 1,
                };
                add(world, fresh, change)
            }));
        }
        let lines = tail.strip_prefix("on ").and_then(line_list)?;
        return Some(Box::new(move |world: &mut World| {
            add(world, fresh, text_change(&path, &lines))
        }));
    }
    if let Some(rest) = text.strip_prefix("a review of \"")
        && let Some((path, tail)) = rest.split_once("\" with a line added after ")
        && let Some(after) = line_list(tail)
    {
        let path = path.to_string();
        return Some(Box::new(move |world: &mut World| {
            add(world, true, insertion(&path, &after))
        }));
    }
    if text == "a review with nothing in it" {
        return Some(Box::new(|world: &mut World| {
            world.insert(Session {
                changes: Vec::new(),
                full: false,
                split: false,
                review: Review::new("/nonexistent".into(), Vec::new()),
                before: (0, 0, 0),
            });
            Ok(())
        }));
    }
    for (phrase, full) in [
        ("the review shows whole files", true),
        ("the review is side by side", false),
    ] {
        if text == phrase {
            return Some(Box::new(move |world: &mut World| {
                let s = world.get_mut::<Session>()?;
                if full {
                    s.full = true;
                } else {
                    s.split = true;
                }
                s.rebuild();
                Ok(())
            }));
        }
    }
    // Must come after the files and layout: adding a file rebuilds the review, dropping comments.
    if let Some(rest) = text.strip_prefix('"')
        && let Some((path, n)) = rest.split_once("\" has a comment on the change at line ")
        && let Ok(n) = n.parse::<usize>()
    {
        let path = path.to_string();
        return Some(Box::new(move |world: &mut World| {
            let s = world.get_mut::<Session>()?;
            if !s.review.select_path(&path) || !s.review.park_on_change(n) {
                return Err(spedri::Failure::new(format!(
                    "`{path}` shows no change at line {n} to comment on"
                )));
            }
            for c in "c look here".chars() {
                s.review.on_key(key(c));
            }
            s.review.on_key(KeyEvent::from(KeyCode::Enter));
            if !s.render().iter().any(|r| r.contains("┃ look here")) {
                return Err(spedri::Failure::new(
                    "the comment was not drawn, so it cannot sit inside the change".to_string(),
                ));
            }
            Ok(())
        }));
    }
    // The check after a jump is worded without the file on purpose: sharing this Given's wording
    // would make the Then park the cursor where the scenario expects it and pass whatever happened.
    if let Some(rest) = text.strip_prefix("the cursor is on the change at line ") {
        if let Some((n, path)) = rest.split_once(" of \"")
            && let Some(path) = path.strip_suffix('"')
            && let Ok(n) = n.parse::<usize>()
        {
            let path = path.to_string();
            return Some(Box::new(move |world: &mut World| {
                let s = world.get_mut::<Session>()?;
                if !s.review.select_path(&path) {
                    return Err(spedri::Failure::new(format!(
                        "`{path}` is not under review"
                    )));
                }
                if !s.review.park_on_change(n) {
                    return Err(spedri::Failure::new(format!(
                        "`{path}` shows no change at line {n}"
                    )));
                }
                // Painted once, as the user would have seen it: the pane scrolls to the cursor when
                // drawn, and "did not scroll" has to compare against that scroll, not the fixture's.
                s.render();
                Ok(())
            }));
        }
        let Ok(want) = rest.parse::<usize>() else {
            return None;
        };
        return Some(Box::new(move |world: &mut World| {
            let s = world.get::<Session>()?;
            spedri::expect_eq(s.review.cursor_change_line(), Some(want))
        }));
    }
    if let Some(name) = text.strip_suffix(" is pressed") {
        let mut chars = name.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else {
            return None;
        };
        return Some(Box::new(move |world: &mut World| {
            let s = world.get_mut::<Session>()?;
            s.before = s.review.position();
            s.review.on_key(key(c));
            Ok(())
        }));
    }
    if let Some(path) = text
        .strip_prefix("the review is on \"")
        .and_then(|r| r.strip_suffix('"'))
    {
        let path = path.to_string();
        return Some(Box::new(move |world: &mut World| {
            let s = world.get::<Session>()?;
            spedri::expect_eq(s.review.selected_path().unwrap_or("<none>"), path.as_str())
        }));
    }
    if text == "the cursor is on the first row" {
        return Some(Box::new(|world: &mut World| {
            let s = world.get::<Session>()?;
            spedri::expect_eq(s.review.position().1, 0)
        }));
    }
    if text == "the line the cursor is on is on screen" {
        return Some(Box::new(|world: &mut World| {
            let s = world.get_mut::<Session>()?;
            let here = s.review.cursor_change_line().ok_or_else(|| {
                spedri::Failure::new("the cursor is not on a changed line".to_string())
            })?;
            let rows = s.render();
            // The pane starts after the list's `│`; its cursor row opens with `▌`, then the line
            // numbers. Reading those numbers, rather than finding the digits anywhere, keeps the text
            // `changed 1936` or the list's own `▌` from answering for the cursor.
            let painted: Vec<usize> = rows
                .iter()
                .filter_map(|r| r.split_once('│'))
                .find_map(|(_, pane)| pane.strip_prefix('▌'))
                .map(|row| {
                    row.split_whitespace()
                        .map_while(|t| t.parse::<usize>().ok())
                        .collect()
                })
                .unwrap_or_default();
            if painted.contains(&here) {
                return Ok(());
            }
            Err(spedri::Failure::new(format!(
                "the cursor is on line {here} but its row is not painted (cursor row numbers {painted:?}): {rows:?}"
            )))
        }));
    }
    // The pane only scrolls when the row it moves to is out of view; scrolling to one already on
    // screen shifts every row under the user's eye for nothing. For this to be able to fail, the
    // scenario has to start scrolled away from where opening the file would put the pane, or a jump
    // that reopened it would land on the same scroll; and the target has to sit inside the view rather
    // than on its top row, where a jump that re-centred would agree by coincidence.
    if text == "the pane did not scroll" {
        return Some(Box::new(|world: &mut World| {
            let s = world.get_mut::<Session>()?;
            s.render();
            spedri::expect_eq(s.review.position().2, s.before.2)
        }));
    }
    if text == "the review says no change to jump to" {
        return Some(Box::new(|world: &mut World| {
            let s = world.get_mut::<Session>()?;
            let footer = s.render().pop().unwrap_or_default();
            if footer.contains("no change to jump to") {
                return Ok(());
            }
            Err(spedri::Failure::new(format!("the footer says `{footer}`")))
        }));
    }
    None
}

spedri::scenarios!();
