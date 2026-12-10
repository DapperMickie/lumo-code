//! Full-screen pager, for the transcript (ctrl+o). It's drawn over the conversation like the
//! review, and ctrl+o again closes it, so nothing lands in the scrollback.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::text::{Line, Span};

use crate::screen::Frame;
use crate::text::wrap_all;
use crate::theme;

pub struct Pager {
    title: String,
    lines: Vec<Line<'static>>,
    /// The first line shown, among the lines wrapped to the last width drawn.
    top: usize,
    /// Rows of text at the last draw, for paging.
    page: usize,
    /// The width the lines were last wrapped to, and the wrapped lines.
    wrapped: Option<(usize, Vec<Line<'static>>)>,
    /// Whether the last line has been on screen.
    saw_end: bool,
}

impl Pager {
    pub fn new(title: String, lines: Vec<Line<'static>>) -> Self {
        Self {
            title,
            lines,
            top: 0,
            page: 1,
            wrapped: None,
            saw_end: false,
        }
    }

    /// Opened at the last lines, as for a transcript.
    pub fn at_end(title: String, lines: Vec<Line<'static>>) -> Self {
        Self {
            top: usize::MAX,
            ..Self::new(title, lines)
        }
    }

    /// Whether the last line has been drawn: everything was on screen at some point.
    pub fn saw_the_end(&self) -> bool {
        self.saw_end
    }

    /// Scrolls, or returns true when the pager should close.
    pub fn on_key(&mut self, k: KeyEvent) -> bool {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let page = self.page.max(1) as isize;
        let by = match k.code {
            KeyCode::Char('o') if ctrl => return true,
            KeyCode::Char('c') if ctrl => return true,
            KeyCode::Esc | KeyCode::Char('q') => return true,
            KeyCode::Up | KeyCode::Char('k') => -1,
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Enter => 1,
            KeyCode::PageUp | KeyCode::Char('b') => -page,
            KeyCode::PageDown | KeyCode::Char(' ') => page,
            KeyCode::Home | KeyCode::Char('g') => isize::MIN / 2,
            KeyCode::End | KeyCode::Char('G') => isize::MAX / 2,
            _ => 0,
        };
        self.top = self.top.saturating_add_signed(by);
        false
    }

    pub fn render(&mut self, width: usize, height: usize) -> Frame {
        if self.wrapped.as_ref().is_none_or(|(w, _)| *w != width) {
            self.wrapped = Some((width, wrap_all(&self.lines, width)));
        }
        let lines = &self.wrapped.as_ref().expect("just wrapped").1;
        // A header and a footer around the text.
        self.page = height.saturating_sub(2).max(1);
        self.top = self.top.min(lines.len().saturating_sub(self.page));
        let end = (self.top + self.page).min(lines.len());
        self.saw_end |= end == lines.len();

        let mut rows = vec![Line::from(vec![
            Span::styled(format!("── {} ", self.title), theme::bold()),
            Span::styled(
                format!("· lines {}–{end} of {}", self.top + 1, lines.len()),
                theme::muted(),
            ),
        ])];
        rows.extend(lines[self.top..end].iter().cloned());
        rows.resize(self.page + 1, Line::default());
        rows.push(Line::styled(
            "↑↓ j k scroll · space b page · g G ends · ctrl+o, esc or q closes",
            theme::muted(),
        ));
        (rows, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn pages_through_and_closes_on_ctrl_o() {
        let lines = (1..=50).map(|n| Line::raw(format!("line {n}"))).collect();
        let mut p = Pager::new("Bash cargo test".into(), lines);
        let (rows, _) = p.render(40, 12);
        assert_eq!(rows.len(), 12);
        assert_eq!(rows[1], Line::raw("line 1"));
        assert!(rows[0].to_string().contains("lines 1–10 of 50"));

        assert!(!p.on_key(key(KeyCode::PageDown)));
        assert_eq!(p.render(40, 12).0[1], Line::raw("line 11"));
        assert!(!p.on_key(key(KeyCode::End)));
        let (rows, _) = p.render(40, 12);
        assert_eq!(rows[10], Line::raw("line 50"), "the end, not past it");
        assert!(!p.on_key(key(KeyCode::Char('g'))));
        assert_eq!(p.render(40, 12).0[1], Line::raw("line 1"));

        let ctrl_o = KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL);
        assert!(p.on_key(ctrl_o));
        assert!(p.on_key(key(KeyCode::Esc)));
    }

    #[test]
    fn long_lines_wrap_to_the_width() {
        let mut p = Pager::new("x".into(), vec![Line::raw("a".repeat(25))]);
        let (rows, _) = p.render(10, 6);
        assert_eq!(
            rows[1..4],
            [
                Line::raw("a".repeat(10)),
                Line::raw("a".repeat(10)),
                Line::raw("a".repeat(5))
            ]
        );
    }
}
