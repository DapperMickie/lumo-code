//! Inline renderer. Finished output is printed once into the terminal's own scrollback (so it
//! can be scrolled, searched and copied natively); only the live region at the bottom (streaming
//! text, running tools, approvals, editor, status) is redrawn, inside a synchronized update.

use std::io::Write;

use crossterm::cursor::{MoveToColumn, MoveUp};
use crossterm::terminal::{BeginSynchronizedUpdate, Clear, ClearType, EndSynchronizedUpdate};
use crossterm::{queue, style::Print};
use ratatui::text::Line;

use crate::text::write_line;

pub struct Screen<W: Write> {
    out: W,
    /// Rows the live region occupied at the last draw.
    live_rows: usize,
    /// Row within the live region where the terminal cursor was left.
    cursor_row: usize,
    last_live: Vec<Line<'static>>,
    last_cursor: Option<(usize, usize)>,
}

impl<W: Write> Screen<W> {
    pub fn new(out: W) -> Self {
        Self {
            out,
            live_rows: 0,
            cursor_row: 0,
            last_live: Vec::new(),
            last_cursor: None,
        }
    }

    #[cfg(test)]
    pub fn out_mut(&mut self) -> &mut W {
        &mut self.out
    }

    /// `commit` rows go to scrollback above the live region; `live` rows (already wrapped and
    /// clamped to the screen height) are redrawn; the cursor is placed at `cursor` in `live`.
    pub fn draw(
        &mut self,
        commit: &[Line<'static>],
        live: Vec<Line<'static>>,
        cursor: Option<(usize, usize)>,
    ) -> std::io::Result<()> {
        if commit.is_empty() && live == self.last_live && cursor == self.last_cursor {
            return Ok(());
        }
        let o = &mut self.out;
        queue!(o, BeginSynchronizedUpdate, MoveToColumn(0))?;
        if self.cursor_row > 0 {
            queue!(o, MoveUp(self.cursor_row as u16))?;
        }
        queue!(o, Clear(ClearType::FromCursorDown))?;
        for l in commit {
            write_line(o, l)?;
            queue!(o, Print("\r\n"))?;
        }
        for (i, l) in live.iter().enumerate() {
            write_line(o, l)?;
            if i + 1 < live.len() {
                queue!(o, Print("\r\n"))?;
            }
        }
        let last = live.len().saturating_sub(1);
        let (row, col) = cursor.unwrap_or((last, 0));
        let row = row.min(last);
        if last > row {
            queue!(o, MoveUp((last - row) as u16))?;
        }
        queue!(o, MoveToColumn(col as u16))?;
        if cursor.is_some() {
            queue!(o, crossterm::cursor::Show)?;
        } else {
            queue!(o, crossterm::cursor::Hide)?;
        }
        queue!(o, EndSynchronizedUpdate)?;
        o.flush()?;
        self.live_rows = live.len();
        self.cursor_row = row;
        self.last_live = live;
        self.last_cursor = cursor;
        Ok(())
    }

    /// Erase the live region (on exit), leaving the cursor where it started.
    pub fn clear_live(&mut self) -> std::io::Result<()> {
        let o = &mut self.out;
        queue!(o, MoveToColumn(0))?;
        if self.cursor_row > 0 {
            queue!(o, MoveUp(self.cursor_row as u16))?;
        }
        queue!(o, Clear(ClearType::FromCursorDown))?;
        o.flush()?;
        self.live_rows = 0;
        self.cursor_row = 0;
        self.last_live.clear();
        self.last_cursor = None;
        Ok(())
    }

    /// Force a full redraw of the live region on the next draw (after resize or clear).
    pub fn invalidate(&mut self) {
        self.last_live.clear();
        self.last_cursor = None;
    }

    /// Clear the visible screen and start the live region at the top.
    pub fn clear_all(&mut self) -> std::io::Result<()> {
        queue!(
            self.out,
            Clear(ClearType::All),
            crossterm::cursor::MoveTo(0, 0)
        )?;
        self.out.flush()?;
        self.live_rows = 0;
        self.cursor_row = 0;
        self.invalidate();
        Ok(())
    }

    #[cfg(test)]
    pub fn out(&self) -> &W {
        &self.out
    }
}

pub type Frame = (Vec<Line<'static>>, Option<(usize, usize)>);

/// Draw a whole screen (the alternate screen, for full-screen views) from the top-left corner.
/// Given the previous frame, only rows that changed are rewritten and the cursor is only shown
/// or hidden when that changes: toggling it restarts the blink, which flickers on terminals
/// without synchronized updates (e.g. GNOME Terminal).
pub fn draw_fullscreen(
    out: &mut impl Write,
    prev: Option<&Frame>,
    rows: &[Line<'static>],
    cursor: Option<(usize, usize)>,
) -> std::io::Result<()> {
    use crossterm::cursor::{Hide, MoveTo, Show};
    let (old_rows, old_cursor) = match prev {
        Some((r, c)) => (r.as_slice(), *c),
        None => (&[][..], None),
    };
    let was_shown = prev.is_some() && old_cursor.is_some();
    queue!(out, BeginSynchronizedUpdate)?;
    if was_shown && cursor.is_none() || prev.is_none() {
        queue!(out, Hide)?;
    }
    if prev.is_none() {
        queue!(out, Clear(ClearType::All))?;
    }
    for (i, l) in rows.iter().enumerate() {
        if prev.is_some() && old_rows.get(i) == Some(l) {
            continue;
        }
        // Clear before writing, not after: a row that fills the width leaves the cursor pending a
        // wrap on the last column, and erasing from there (xterm, Ghostty) wipes that last cell.
        queue!(out, MoveTo(0, i as u16), Clear(ClearType::UntilNewLine))?;
        write_line(out, l)?;
    }
    // The rows the last frame had and this one hasn't. Not by erasing from the row below the
    // frame down: a frame as tall as the screen has no row below it, so the terminal moves the
    // cursor up to its last row and the erase wipes it (the status line, at startup).
    for i in rows.len()..old_rows.len() {
        queue!(out, MoveTo(0, i as u16), Clear(ClearType::UntilNewLine))?;
    }
    if let Some((r, c)) = cursor {
        queue!(out, MoveTo(c as u16, r as u16))?;
        if !was_shown {
            queue!(out, Show)?;
        }
    }
    queue!(out, EndSynchronizedUpdate)?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_identical_frames() {
        let mut s = Screen::new(Vec::new());
        s.draw(&[], vec![Line::from("a")], Some((0, 1))).unwrap();
        let n = s.out().len();
        s.draw(&[], vec![Line::from("a")], Some((0, 1))).unwrap();
        assert_eq!(s.out().len(), n);
        s.draw(
            &[Line::from("committed")],
            vec![Line::from("a"), Line::from("b")],
            Some((0, 1)),
        )
        .unwrap();
        let text = String::from_utf8_lossy(s.out());
        let at = text.find("committed").unwrap();
        assert!(text[at..].contains("\r\n"));
        assert_eq!(s.cursor_row, 0);
        assert_eq!(s.live_rows, 2);
    }

    #[test]
    fn full_screen_redraws_only_changed_rows_and_keeps_the_cursor_shown() {
        let rows =
            |spin: &'static str| vec![Line::from("history"), Line::from(spin), Line::from("> ")];
        let first: Frame = (rows("⠋ working"), Some((2, 2)));
        let mut out = Vec::new();
        draw_fullscreen(&mut out, None, &first.0, first.1).unwrap();
        assert!(String::from_utf8_lossy(&out).contains("\x1b[?25h"));

        let mut out = Vec::new();
        draw_fullscreen(&mut out, Some(&first), &rows("⠙ working"), Some((2, 2))).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("⠙ working"));
        assert!(!text.contains("history"));
        assert!(!text.contains("\x1b[?25l") && !text.contains("\x1b[?25h"));
    }

    #[test]
    fn full_screen_never_erases_after_writing_a_row() {
        // Regression: rows were cleared after writing. A full-width row leaves the cursor pending
        // a wrap on its last column, so real terminals erased that cell (`/hel` for `/help`).
        // vt100 and pyte don't model this, hence a check on the bytes.
        let rows = vec![Line::from("status · /help"), Line::from("> ")];
        let mut out = Vec::new();
        draw_fullscreen(&mut out, None, &rows, None).unwrap();
        let text = String::from_utf8_lossy(&out);
        for row in ["/help", "> "] {
            // Everything after the row's text until the cursor next moves (`MoveTo` ends in `H`).
            let after = &text[text.find(row).unwrap() + row.len()..];
            let until_move = after.find('H').map_or(after, |i| &after[..i]);
            assert!(
                !until_move.contains("\x1b[K"),
                "erase after {row:?}: {text:?}"
            );
        }
    }

    #[test]
    fn a_full_screen_frame_keeps_its_last_row() {
        // Regression: after the first frame and whenever a frame shrank, the rows below it were
        // erased from `MoveTo(0, rows.len())` down. For a frame as tall as the screen that row
        // doesn't exist, so the terminal erased the last row instead: the status line was blank
        // at startup until the completion popup opened and closed.
        let rows = |n: usize| {
            (0..n)
                .map(|i| Line::from(format!("row {i}")))
                .collect::<Vec<_>>()
        };
        let mut parser = vt100::Parser::new(3, 20, 0);
        let mut out = Vec::new();
        draw_fullscreen(&mut out, None, &rows(3), None).unwrap();
        parser.process(&out);
        assert_eq!(parser.screen().contents(), "row 0\nrow 1\nrow 2");

        // A shorter frame clears only the rows it no longer has.
        let first: Frame = (rows(3), None);
        let mut out = Vec::new();
        draw_fullscreen(&mut out, Some(&first), &rows(2), None).unwrap();
        parser.process(&out);
        assert_eq!(parser.screen().contents(), "row 0\nrow 1");
    }
}
