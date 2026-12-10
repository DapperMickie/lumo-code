//! What `lumo` subcommands print reaches the terminal without escape sequences from outside text.
//!
//! Much of it comes from elsewhere: model replies (`insights`, hunt incidents and briefs), MCP
//! servers' names and errors, plugin manifests, session files, a repo's config. An escape
//! sequence in any of them could set the clipboard (OSC 52), retitle the window or redraw the
//! screen. So `println!`, `print!`, `eprintln!` and `eprint!` in this crate are the macros below,
//! which pass the whole formatted text through [`terminal_safe`]: one choke point rather than a
//! call at each of the ~200 prints. They're defined before any other module (`main.rs`), so they
//! shadow std's everywhere in the crate.

/// `text` as it may reach the terminal: the colours and weights `paint` emits stay (and only
/// those, so outside text can't conceal itself or draw black on black), as do line feeds, tabs,
/// and a carriage return that starts the text or ends a line (a progress line, CRLF). Every
/// other escape sequence and control character goes.
pub fn terminal_safe(text: &str) -> String {
    let plain = |c: char| !c.is_control() || matches!(c, '\n' | '\t');
    if text.chars().all(plain) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.peek() {
                Some('[') => {
                    chars.next();
                    let mut seq = String::new();
                    let mut last = None;
                    for n in chars.by_ref() {
                        if ('@'..='~').contains(&n) {
                            last = Some(n);
                            break;
                        }
                        seq.push(n);
                    }
                    if last == Some('m') && painted(&seq) {
                        out.push_str("\x1b[");
                        out.push_str(&seq);
                        out.push('m');
                    }
                }
                Some(']') => {
                    // OSC: up to BEL or ESC \.
                    chars.next();
                    while let Some(n) = chars.next() {
                        if n == '\x07' || (n == '\x1b' && chars.peek() == Some(&'\\')) {
                            break;
                        }
                    }
                    chars.next_if_eq(&'\\');
                }
                _ => {
                    chars.next();
                }
            },
            '\r' if out.is_empty() || chars.peek() == Some(&'\n') => out.push(c),
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Whether `params` (of `ESC [ params m`) is one `paint` emits: reset, bold on and off, default
/// colour, a palette colour, or a palette chip.
fn painted(params: &str) -> bool {
    use crate::paint::{ACCENT, CODE, ERR, INFO, INK, MUTED, OK, SOFT, WARN};
    let palette = [ACCENT, SOFT, OK, ERR, WARN, MUTED, CODE, INFO];
    let rgb = |(r, g, b): crate::paint::Rgb| format!("{r};{g};{b}");
    matches!(params, "0" | "1" | "22" | "39")
        || palette.iter().any(|&c| {
            params == format!("38;2;{}", rgb(c))
                || params == format!("1;38;2;{};48;2;{}", rgb(INK), rgb(c))
        })
}

macro_rules! println {
    () => { ::std::println!() };
    ($($arg:tt)*) => { ::std::println!("{}", $crate::term::terminal_safe(&::std::format!($($arg)*))) };
}

macro_rules! print {
    ($($arg:tt)*) => { ::std::print!("{}", $crate::term::terminal_safe(&::std::format!($($arg)*))) };
}

macro_rules! eprintln {
    () => { ::std::eprintln!() };
    ($($arg:tt)*) => { ::std::eprintln!("{}", $crate::term::terminal_safe(&::std::format!($($arg)*))) };
}

macro_rules! eprint {
    ($($arg:tt)*) => { ::std::eprint!("{}", $crate::term::terminal_safe(&::std::format!($($arg)*))) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_output_keeps_colours_but_drops_other_escapes() {
        let coloured = format!(
            "{}{}",
            crate::paint::Painter(true).fg(crate::paint::OK, "ok"),
            crate::paint::Painter(true).bold("b")
        );
        assert_eq!(
            terminal_safe(&coloured),
            coloured,
            "lumo's own colours stay"
        );
        let hostile = "a\x1b]52;c;Y3VybA==\x07b\x1b]0;title\x1b\\c\x1b[2J\x1b[1;1Hd\u{9b}31me\x07f";
        // Without its introducer (C1 CSI, U+009B), what followed is plain text.
        assert_eq!(terminal_safe(hostile), "abcd31mef");
        assert_eq!(terminal_safe("tab\tline\n"), "tab\tline\n");
    }

    #[test]
    fn outside_text_cant_hide_or_overwrite_what_is_printed() {
        // Conceal, black on black, a colour lumo doesn't use: all dropped, the text stays.
        for sgr in ["8", "30", "38;2;0;0;0", "48;2;0;0;0", "38;5;0", "31"] {
            assert_eq!(terminal_safe(&format!("a\x1b[{sgr}mb")), "ab", "{sgr}");
        }
        let chip = crate::paint::Painter(true);
        let (ink, err) = (crate::paint::INK, crate::paint::ERR);
        let label = format!(
            "\x1b[1;38;2;{};{};{};48;2;{};{};{}m y \x1b[0m",
            ink.0, ink.1, ink.2, err.0, err.1, err.2
        );
        let shown = format!("{} {label}", chip.dim("x"));
        assert_eq!(terminal_safe(&shown), shown);
        // A carriage return redraws a progress line from its start; nowhere else.
        assert_eq!(
            terminal_safe("\rdownloading 50%   "),
            "\rdownloading 50%   "
        );
        assert_eq!(terminal_safe("rm -rf ~\rls"), "rm -rf ~ls");
        assert_eq!(terminal_safe("ok\r\n"), "ok\r\n");
    }
}
