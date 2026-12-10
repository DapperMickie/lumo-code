//! Replay a raw terminal capture (e.g. from `script`) through a terminal emulator and print the
//! resulting scrollback and screen as plain text.
//!
//!     cargo run -p lumo-tui --example replay -- capture.raw [cols] [rows] [--until TEXT]
//!
//! `--until` stops at the end of the first frame that contains TEXT.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let until = args
        .iter()
        .position(|a| a == "--until")
        .and_then(|i| args.get(i + 1))
        .cloned();
    let pos: Vec<&String> = args
        .iter()
        .enumerate()
        .filter(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--until"))
        .map(|(_, a)| a)
        .collect();
    let path = pos
        .first()
        .expect("usage: replay <capture> [cols] [rows] [--until TEXT]");
    let cols: u16 = pos.get(1).and_then(|a| a.parse().ok()).unwrap_or(80);
    let rows: u16 = pos.get(2).and_then(|a| a.parse().ok()).unwrap_or(24);
    let mut bytes = std::fs::read(path).expect("read capture");

    if let Some(text) = until {
        let hay = &bytes[..];
        let needle = text.as_bytes();
        if let Some(at) = hay.windows(needle.len()).position(|w| w == needle) {
            let end_sync = b"\x1b[?2026l";
            let end = hay[at..]
                .windows(end_sync.len())
                .position(|w| w == end_sync)
                .map_or(hay.len(), |p| at + p + end_sync.len());
            bytes.truncate(end);
        }
    }

    let mut p = vt100::Parser::new(rows, cols, 10_000);
    p.process(&bytes);
    p.screen_mut().set_scrollback(usize::MAX);
    let history = p.screen().scrollback();
    let mut lines = Vec::new();
    for off in (1..=history).rev() {
        p.screen_mut().set_scrollback(off);
        lines.push(p.screen().rows(0, cols).next().unwrap_or_default());
    }
    p.screen_mut().set_scrollback(0);
    lines.extend(p.screen().rows(0, cols));
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    for l in lines {
        println!("{}", l.trim_end());
    }
    let (r, c) = p.screen().cursor_position();
    eprintln!("[cursor at row {r}, col {c}; {history} scrollback lines]");
}
