//! Markdown to styled lines, plus the block splitter used to commit finished blocks of a
//! streaming reply to scrollback while the rest is still arriving.

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::highlight;
use crate::text::{deco, line_width, sanitize, wrap};
use crate::theme;

/// Byte offset up to which `text` consists of complete top-level blocks (ends at a blank line
/// outside any code fence). Returns 0 if nothing is complete yet.
pub fn complete_prefix(text: &str) -> usize {
    let mut in_fence = false;
    let mut last = 0;
    let mut offset = 0;
    let mut prev_blank = false;
    for line in text.split_inclusive('\n') {
        let complete = line.ends_with('\n');
        let t = line.trim_start();
        if complete && (t.starts_with("```") || t.starts_with("~~~")) {
            in_fence = !in_fence;
            if !in_fence {
                // A closed fence ends a block.
                last = offset + line.len();
            }
        }
        offset += line.len();
        let blank = complete && line.trim().is_empty();
        if blank && !in_fence && !prev_blank {
            last = offset;
        }
        prev_blank = blank;
    }
    last
}

struct Renderer {
    lines: Vec<Line<'static>>,
    cur: Vec<Span<'static>>,
    styles: Vec<Style>,
    lists: Vec<Option<u64>>,
    quote: usize,
    code: Option<(String, String)>,
    link: Option<String>,
    pending_item: Option<String>,
    /// The table being read, laid out once it's whole.
    table: Option<Table>,
    /// The columns there are to fit a table into, if known.
    width: Option<usize>,
}

/// A table's cells, row by row, the header first.
struct Table {
    aligns: Vec<Alignment>,
    rows: Vec<Vec<Line<'static>>>,
    /// Rows that are the header.
    head: usize,
    row: Vec<Line<'static>>,
}

/// Narrowest a column is squeezed to when a table is too wide.
const MIN_COLUMN: usize = 4;

/// Each column's width: as wide as its widest cell, or, when they don't all fit in `room`, the
/// columns that fit a fair share keep their width and the rest share what's left.
fn column_widths(natural: &[usize], room: Option<usize>) -> Vec<usize> {
    let Some(mut room) = room.filter(|r| natural.iter().sum::<usize>() > *r) else {
        return natural.to_vec();
    };
    let mut widths = natural.to_vec();
    let mut left: Vec<usize> = (0..natural.len()).collect();
    while !left.is_empty() {
        let share = room / left.len();
        let (fit, rest): (Vec<usize>, Vec<usize>) =
            left.iter().partition(|&&c| natural[c] <= share);
        if fit.is_empty() {
            for c in rest {
                widths[c] = share.max(MIN_COLUMN);
            }
            break;
        }
        room -= fit.iter().map(|&c| natural[c]).sum::<usize>();
        left = rest;
    }
    widths
}

/// `line` padded with spaces to `width`, as `align` says, but not on the right unless `trail`.
fn pad(mut line: Line<'static>, width: usize, align: Alignment, trail: bool) -> Line<'static> {
    let gap = width.saturating_sub(line_width(&line));
    let (before, after) = match align {
        Alignment::Right => (gap, 0),
        Alignment::Center => (gap / 2, gap - gap / 2),
        Alignment::Left | Alignment::None => (0, gap),
    };
    if before > 0 {
        line.spans.insert(0, Span::raw(" ".repeat(before)));
    }
    if after > 0 && trail {
        line.spans.push(Span::raw(" ".repeat(after)));
    }
    line
}

impl Table {
    /// The table's rows, its columns padded to line up, after `prefix` (a quote's bars). Too
    /// wide for `width`, the widest columns are narrowed and their cells wrapped.
    fn lines(self, prefix: &[Span<'static>], width: Option<usize>) -> Vec<Line<'static>> {
        const SEP: &str = " │ ";
        let n = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        if n == 0 {
            return vec![];
        }
        let mut natural = vec![0; n];
        for row in &self.rows {
            for (c, cell) in row.iter().enumerate() {
                natural[c] = natural[c].max(line_width(cell));
            }
        }
        // The prefix, and a separator, ` │ `, between each two columns.
        let used = line_width(&Line::from(prefix.to_vec())) + 3 * (n - 1);
        let widths = column_widths(&natural, width.map(|w| w.saturating_sub(used)));
        let align = |c: usize| self.aligns.get(c).copied().unwrap_or(Alignment::None);
        let mut out = Vec::new();
        for (r, row) in self.rows.into_iter().enumerate() {
            let header = r < self.head;
            let cells: Vec<Vec<Line<'static>>> = (0..n)
                .map(|c| {
                    let mut cell = row.get(c).cloned().unwrap_or_default();
                    if header {
                        for s in &mut cell.spans {
                            s.style = s.style.patch(theme::bold());
                        }
                    }
                    if line_width(&cell) <= widths[c] {
                        vec![cell]
                    } else {
                        wrap(&cell, widths[c])
                    }
                })
                .collect();
            let height = cells.iter().map(Vec::len).max().unwrap_or(1);
            for k in 0..height {
                let mut spans = prefix.to_vec();
                for (c, cell) in cells.iter().enumerate() {
                    if c > 0 {
                        spans.push(deco(SEP, theme::muted()));
                    }
                    let part = cell.get(k).cloned().unwrap_or_default();
                    // The last column isn't padded out on the right: no trailing spaces.
                    spans.extend(pad(part, widths[c], align(c), c + 1 < n).spans);
                }
                out.push(Line::from(spans));
            }
            if r + 1 == self.head {
                let mut rule = prefix.to_vec();
                let cols: Vec<String> = widths.iter().map(|w| "─".repeat(*w)).collect();
                rule.push(deco(cols.join("─┼─"), theme::muted()));
                out.push(Line::from(rule));
            }
        }
        out
    }
}

impl Renderer {
    fn style(&self) -> Style {
        self.styles
            .iter()
            .fold(Style::default(), |a, s| a.patch(*s))
    }

    fn prefix(&self) -> Vec<Span<'static>> {
        let mut p = Vec::new();
        if self.quote > 0 {
            p.push(deco("│ ".repeat(self.quote), theme::muted()));
        }
        p
    }

    fn push_text(&mut self, text: &str) {
        // A table's cells get their prefix when the table is laid out.
        if self.cur.is_empty() && self.table.is_none() {
            let mut pre = self.prefix();
            if let Some(item) = self.pending_item.take() {
                pre.push(Span::styled(item, theme::accent()));
            } else if !self.lists.is_empty() {
                pre.push(Span::raw("  ".repeat(self.lists.len())));
            }
            self.cur.extend(pre);
        }
        self.cur.push(Span::styled(text.to_string(), self.style()));
    }

    fn flush(&mut self) {
        if !self.cur.is_empty() {
            self.lines.push(Line::from(std::mem::take(&mut self.cur)));
        }
    }

    fn blank(&mut self) {
        self.flush();
        if self.lines.last().is_some_and(|l| !l.spans.is_empty()) {
            self.lines.push(Line::default());
        }
    }
}

/// `md` as styled lines, tables padded to line up at their natural width.
pub fn render(md: &str) -> Vec<Line<'static>> {
    render_at(md, None)
}

/// [`render`], with tables fitted into `width` columns: when one is wider, its widest columns
/// are narrowed and their cells wrapped, rather than the terminal wrapping its rows.
pub fn render_width(md: &str, width: usize) -> Vec<Line<'static>> {
    render_at(md, Some(width))
}

fn render_at(md: &str, width: Option<usize>) -> Vec<Line<'static>> {
    let md = sanitize(md);
    let mut r = Renderer {
        lines: Vec::new(),
        cur: Vec::new(),
        styles: Vec::new(),
        lists: Vec::new(),
        quote: 0,
        code: None,
        link: None,
        pending_item: None,
        table: None,
        width,
    };
    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    for ev in Parser::new_ext(&md, opts) {
        match ev {
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    r.blank();
                    let s = match level {
                        HeadingLevel::H1 => theme::bold()
                            .fg(theme::ACCENT)
                            .add_modifier(Modifier::UNDERLINED),
                        HeadingLevel::H2 => theme::bold().fg(theme::ACCENT),
                        _ => theme::bold(),
                    };
                    r.styles.push(s);
                }
                Tag::Paragraph => {}
                Tag::BlockQuote(_) => {
                    r.flush();
                    r.quote += 1;
                }
                Tag::CodeBlock(kind) => {
                    r.flush();
                    let lang = match kind {
                        CodeBlockKind::Fenced(l) => {
                            l.split(',').next().unwrap_or("").trim().to_string()
                        }
                        CodeBlockKind::Indented => String::new(),
                    };
                    let mut header = r.prefix();
                    header.push(deco(
                        format!("  ╭─ {}", if lang.is_empty() { "code" } else { &lang }),
                        theme::muted(),
                    ));
                    r.lines.push(Line::from(header));
                    r.code = Some((lang, String::new()));
                }
                Tag::List(start) => {
                    r.flush();
                    r.lists.push(start);
                }
                Tag::Item => {
                    r.flush();
                    let depth = r.lists.len().saturating_sub(1);
                    let marker = match r.lists.last_mut() {
                        Some(Some(n)) => {
                            let m = format!("{n}. ");
                            *n += 1;
                            m
                        }
                        _ => "• ".to_string(),
                    };
                    r.pending_item = Some(format!("{}{marker}", "  ".repeat(depth)));
                }
                Tag::Emphasis => r
                    .styles
                    .push(Style::default().add_modifier(Modifier::ITALIC)),
                Tag::Strong => r.styles.push(theme::bold()),
                Tag::Strikethrough => r
                    .styles
                    .push(Style::default().add_modifier(Modifier::CROSSED_OUT)),
                Tag::Link { dest_url, .. } => {
                    r.styles.push(
                        Style::default()
                            .fg(theme::accent_soft())
                            .add_modifier(Modifier::UNDERLINED),
                    );
                    r.link = Some(dest_url.to_string());
                }
                Tag::Table(aligns) => {
                    r.flush();
                    r.table = Some(Table {
                        aligns,
                        rows: vec![],
                        head: 0,
                        row: vec![],
                    });
                }
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Heading(_) => {
                    r.styles.pop();
                    r.blank();
                }
                TagEnd::Paragraph => {
                    if r.lists.is_empty() {
                        r.blank();
                    } else {
                        r.flush();
                    }
                }
                TagEnd::BlockQuote(_) => {
                    r.flush();
                    r.quote = r.quote.saturating_sub(1);
                    r.blank();
                }
                TagEnd::CodeBlock => {
                    let (lang, code) = r.code.take().unwrap_or_default();
                    let code = code.trim_end_matches('\n');
                    let rows = highlight::code(code, &lang).unwrap_or_else(|| {
                        code.split('\n')
                            .map(|l| {
                                vec![Span::styled(
                                    l.to_string(),
                                    Style::default().fg(theme::code()),
                                )]
                            })
                            .collect()
                    });
                    for spans in rows {
                        let mut row = r.prefix();
                        row.push(deco("  │ ", theme::muted()));
                        row.extend(spans);
                        r.lines.push(Line::from(row));
                    }
                    let mut footer = r.prefix();
                    footer.push(deco("  ╰─", theme::muted()));
                    r.lines.push(Line::from(footer));
                    r.blank();
                }
                TagEnd::List(_) => {
                    r.flush();
                    r.lists.pop();
                    if r.lists.is_empty() {
                        r.blank();
                    }
                }
                TagEnd::Item => r.flush(),
                TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => {
                    r.styles.pop();
                }
                TagEnd::Link => {
                    r.styles.pop();
                    if let Some(url) = r.link.take()
                        && !url.starts_with('#')
                    {
                        r.cur
                            .push(Span::styled(format!(" ({url})"), theme::muted()));
                    }
                }
                TagEnd::TableCell => {
                    let cell = Line::from(std::mem::take(&mut r.cur));
                    if let Some(t) = &mut r.table {
                        t.row.push(cell);
                    }
                }
                TagEnd::TableHead | TagEnd::TableRow => {
                    if let Some(t) = &mut r.table {
                        let row = std::mem::take(&mut t.row);
                        t.rows.push(row);
                        if tag == TagEnd::TableHead {
                            t.head = t.rows.len();
                        }
                    }
                }
                TagEnd::Table => {
                    if let Some(t) = r.table.take() {
                        let mut prefix = r.prefix();
                        if !r.lists.is_empty() {
                            prefix.push(Span::raw("  ".repeat(r.lists.len())));
                        }
                        let lines = t.lines(&prefix, r.width);
                        r.lines.extend(lines);
                    }
                    r.blank();
                }
                _ => {}
            },
            Event::Text(t) => match &mut r.code {
                Some((_, code)) => code.push_str(&t),
                None => {
                    let mut first = true;
                    for part in t.split('\n') {
                        if !first {
                            r.flush();
                        }
                        first = false;
                        if !part.is_empty() {
                            r.push_text(part);
                        }
                    }
                }
            },
            Event::Code(c) => {
                let st = r.style().fg(theme::inline_code());
                r.push_text("");
                r.cur.push(Span::styled(c.to_string(), st));
            }
            Event::SoftBreak => r.push_text(" "),
            Event::HardBreak => r.flush(),
            Event::Rule => {
                r.flush();
                r.lines.push(Line::styled("─".repeat(40), theme::muted()));
                r.blank();
            }
            Event::TaskListMarker(done) => r.push_text(if done { "☑ " } else { "☐ " }),
            Event::Html(h) | Event::InlineHtml(h) => r.push_text(&h),
            _ => {}
        }
    }
    r.flush();
    while r.lines.last().is_some_and(|l| l.spans.is_empty()) {
        r.lines.pop();
    }
    // Sanitizing the source isn't enough: the parser decodes `&#x1b;` and `&#7;` into the real
    // characters afterwards, in text, code, link targets and fence info alike.
    for span in r.lines.iter_mut().flat_map(|l| l.spans.iter_mut()) {
        if span.content.chars().any(char::is_control) {
            span.content = sanitize(&span.content).into();
        }
    }
    r.lines
}

#[cfg(test)]
mod tests {
    #[test]
    fn entities_in_markdown_never_reach_the_terminal_as_escapes() {
        for md in [
            "a &#x1b;]0;x&#x7; b",
            "[x](&#x1b;]52;c;QQ==&#x7;)",
            "`&#27;[2J`",
            "```&#x1b;]0;t&#7;\nx\n```",
            "&#155;31m red",
        ] {
            for line in super::render(md) {
                for span in &line.spans {
                    assert!(
                        !span.content.chars().any(char::is_control),
                        "{md:?} -> {:?}",
                        span.content
                    );
                }
            }
        }
    }

    use super::*;
    use crate::text::plain;

    fn text(md: &str) -> Vec<String> {
        render(md).iter().map(plain).collect()
    }

    #[test]
    fn blocks() {
        assert_eq!(
            text(
                "# Title\n\nSome *em* and `code`.\n\n- a\n- b\n\n1. x\n2. y\n\n```rs\nfn f() {}\n```\n"
            ),
            vec![
                "Title",
                "",
                "Some em and code.",
                "",
                "• a",
                "• b",
                "",
                "1. x",
                "2. y",
                "",
                "  ╭─ rs",
                "  │ fn f() {}",
                "  ╰─",
            ]
        );
    }

    #[test]
    fn complete_prefix_respects_fences() {
        assert_eq!(complete_prefix("para one\n\npara"), 10);
        assert_eq!(complete_prefix("```\na\n\nb"), 0);
        let s = "```\na\n\nb\n```\nafter";
        assert_eq!(complete_prefix(s), s.len() - "after".len());
        assert_eq!(complete_prefix("no blank yet\n"), 0);
    }

    const TABLE: &str = "| Line | Claim | Reality |\n|---:|---|:---:|\n| 48 | `base: './'` | `base: \"/\"` |\n| 140 | dist-audio is 5 GB | 5.8 GB, as line 95 says |\n";

    #[test]
    fn table_columns_line_up_as_aligned() {
        let rows = text(TABLE);
        assert_eq!(
            rows,
            [
                "Line │ Claim              │         Reality",
                "─────┼────────────────────┼────────────────────────",
                "  48 │ base: './'         │        base: \"/\"",
                " 140 │ dist-audio is 5 GB │ 5.8 GB, as line 95 says",
            ],
            "{rows:#?}"
        );
        // The header is bold.
        let header = &render(TABLE)[0];
        assert!(
            header
                .spans
                .iter()
                .any(|s| s.content.contains("Claim")
                    && s.style.add_modifier.contains(Modifier::BOLD))
        );
    }

    #[test]
    fn a_wide_table_is_fitted_by_wrapping_its_widest_column() {
        let md = "| Key | What |\n|---|---|\n| a | one two three four five six seven eight nine ten |\n| b | short |\n";
        let rows: Vec<String> = render_width(md, 24).iter().map(plain).collect();
        assert!(rows.iter().all(|r| r.chars().count() <= 24), "{rows:#?}");
        // The narrow column keeps its width; the wide one wraps under itself.
        assert!(rows[2].starts_with("a   │ one two"), "{rows:#?}");
        assert!(rows[3].starts_with("    │ "), "{rows:#?}");
        assert!(rows.last().unwrap().starts_with("b   │ short"), "{rows:#?}");
        // Without a width, it's left at its natural width.
        assert!(text(md)[2].ends_with("nine ten"));
    }

    #[test]
    fn a_table_in_a_quote_keeps_the_quote_bar() {
        let rows = text("> | a | b |\n> |---|---|\n> | 1 | 2 |\n");
        assert_eq!(rows, ["│ a │ b", "│ ──┼──", "│ 1 │ 2"], "{rows:#?}");
    }
}
