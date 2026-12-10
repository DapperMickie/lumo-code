//! Windows has no bracketed paste: the console replays a paste as key presses, so a pasted line
//! break would send the prompt. Keys read while more typed text waits in the console buffer are a
//! paste; with a line break they go on as one `Event::Paste`. Elsewhere events pass through.

use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use futures::{Stream, StreamExt};

/// Gives up on waiting text that never arrives (another process reading the console).
const STALL: Duration = Duration::from_millis(100);

type TextWaiting = Box<dyn FnMut() -> bool + Send>;

pub struct Input<S> {
    stream: S,
    /// `None` off Windows.
    text_waiting: Option<TextWaiting>,
    /// Events read ahead, each with whether it's a key replayed from a paste.
    queued: VecDeque<(io::Result<Event>, bool)>,
    /// Whether the last event handed over was a key replayed from a paste.
    replayed: bool,
    /// On the struct so a `select!` dropping `next` loses nothing.
    paste: Vec<KeyEvent>,
    /// Kept across dropped `next` calls so the stall wait doesn't restart.
    stall_at: Option<tokio::time::Instant>,
}

impl Input<crossterm::event::EventStream> {
    pub fn terminal() -> Self {
        #[cfg(windows)]
        let text_waiting = console::Conin::open().map(|c| Box::new(move || c.text_waiting()) as _);
        #[cfg(not(windows))]
        let text_waiting = None;
        Self::new(crossterm::event::EventStream::new(), text_waiting)
    }
}

impl<S: Stream<Item = io::Result<Event>> + Unpin> Input<S> {
    fn new(stream: S, text_waiting: Option<TextWaiting>) -> Self {
        Self {
            stream,
            text_waiting,
            queued: VecDeque::new(),
            replayed: false,
            paste: Vec::new(),
            stall_at: None,
        }
    }

    /// Asked right after crossterm hands over an event, when its reader thread is idle and the
    /// rest is still in the console buffer.
    fn text_waiting(&mut self) -> bool {
        self.text_waiting.as_mut().is_some_and(|f| f())
    }

    /// Whether the last key handed over was replayed from a paste (several keys read at once),
    /// rather than typed.
    pub fn replayed(&self) -> bool {
        self.replayed
    }

    pub async fn next(&mut self) -> Option<io::Result<Event>> {
        self.replayed = false;
        loop {
            if let Some((e, replayed)) = self.queued.pop_front() {
                self.replayed = replayed;
                return Some(e);
            }
            if self.text_waiting.is_none() {
                return self.stream.next().await;
            }
            if self.paste.is_empty() {
                let e = self.stream.next().await?;
                match &e {
                    Ok(Event::Key(k)) if is_press(k) && text_key(k).is_some() => {
                        self.paste.push(*k)
                    }
                    _ => return Some(e),
                }
            }
            while self.text_waiting() {
                let deadline = *self
                    .stall_at
                    .get_or_insert_with(|| tokio::time::Instant::now() + STALL);
                let e = tokio::time::timeout_at(deadline, self.stream.next()).await;
                if e.is_ok() {
                    self.stall_at = None;
                }
                match e {
                    Ok(Some(Ok(Event::Key(k)))) if !is_press(&k) => {}
                    Ok(Some(Ok(Event::Key(k)))) if text_key(&k).is_some() => self.paste.push(k),
                    Ok(Some(
                        e @ Ok(
                            Event::Mouse(_)
                            | Event::Resize(..)
                            | Event::FocusGained
                            | Event::FocusLost,
                        ),
                    )) => self.queued.push_back((e, false)),
                    Ok(Some(e)) => {
                        self.flush();
                        self.queued.push_back((e, false));
                        break;
                    }
                    Ok(None) | Err(_) => break,
                }
            }
            self.flush();
        }
    }

    /// A single key was typed, so it stays a key (an Enter must send). Without a line break a
    /// paste can't send the prompt, so it stays keys too: the search and review fields only take
    /// keys.
    fn flush(&mut self) {
        self.stall_at = None;
        let text: String = self.paste.iter().filter_map(text_key).collect();
        if text.chars().count() > 1 && text.contains(['\r', '\n']) {
            self.queued.push_back((Ok(Event::Paste(text)), false));
            self.paste.clear();
        } else {
            // More than one key read at once is a paste, replayed as keys.
            let replayed = self.paste.len() > 1;
            let keys = self.paste.drain(..).map(|k| (Ok(Event::Key(k)), replayed));
            self.queued.extend(keys);
        }
    }
}

fn is_press(k: &KeyEvent) -> bool {
    k.kind != KeyEventKind::Release
}

/// The console sends a pasted CR as Enter and LF as ctrl+Enter.
fn text_key(k: &KeyEvent) -> Option<char> {
    let mut k = *k;
    crate::app::altgr_as_text(&mut k);
    match k.code {
        KeyCode::Char(c) if (k.modifiers - KeyModifiers::SHIFT).is_empty() => Some(c),
        KeyCode::Enter if k.modifiers.is_empty() => Some('\r'),
        KeyCode::Enter if k.modifiers == KeyModifiers::CONTROL => Some('\n'),
        KeyCode::Tab if k.modifiers.is_empty() => Some('\t'),
        _ => None,
    }
}

#[cfg(any(windows, test))]
struct KeyRecord {
    down: bool,
    vk: u16,
    ch: u16,
}

#[cfg(any(windows, test))]
const VK_MENU: u16 = 0x12;

/// Text is a key-down with a character, or an Alt key-up with one (an Alt-code character).
#[cfg(any(windows, test))]
fn text_in(records: impl IntoIterator<Item = Option<KeyRecord>>, window_full: bool) -> bool {
    window_full
        || records
            .into_iter()
            .flatten()
            .any(|r| r.ch != 0 && (r.down || r.vk == VK_MENU))
}

#[cfg(windows)]
mod console {
    use windows_sys::Win32::Foundation::{
        CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Console::{INPUT_RECORD, KEY_EVENT, PeekConsoleInputW};

    use super::{KeyRecord, text_in};

    /// A full window counts as text waiting: an Alt-code character alone takes about 8 records.
    const PEEK_WINDOW: usize = 64;

    /// The console input buffer crossterm reads.
    pub struct Conin(HANDLE);

    // SAFETY: console handles work from any thread; the owning closure is the only user.
    unsafe impl Send for Conin {}

    impl Conin {
        pub fn open() -> Option<Self> {
            let name: Vec<u16> = "CONIN$\0".encode_utf16().collect();
            // SAFETY: NUL-terminated name, no security attributes, no template.
            let h = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };
            (h != INVALID_HANDLE_VALUE).then_some(Self(h))
        }

        /// Peeks without removing, so crossterm still reads every record.
        pub fn text_waiting(&self) -> bool {
            // SAFETY: INPUT_RECORD is plain data.
            let mut buf: [INPUT_RECORD; PEEK_WINDOW] = unsafe { std::mem::zeroed() };
            let mut n = 0u32;
            // SAFETY: the buffer holds PEEK_WINDOW records.
            let ok =
                unsafe { PeekConsoleInputW(self.0, buf.as_mut_ptr(), PEEK_WINDOW as u32, &mut n) };
            if ok == 0 {
                return false;
            }
            let records = buf[..n as usize].iter().map(|r| {
                (u32::from(r.EventType) == KEY_EVENT).then(|| {
                    // SAFETY: EventType says the union holds a key event.
                    let k = unsafe { r.Event.KeyEvent };
                    KeyRecord {
                        down: k.bKeyDown != 0,
                        vk: k.wVirtualKeyCode,
                        // SAFETY: the W form fills the UTF-16 member.
                        ch: unsafe { k.uChar.UnicodeChar },
                    }
                })
            });
            text_in(records, n as usize == PEEK_WINDOW)
        }
    }

    impl Drop for Conin {
        fn drop(&mut self) {
            // SAFETY: opened by `open`, closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll};

    use super::*;

    fn key(code: KeyCode, mods: KeyModifiers, kind: KeyEventKind) -> Event {
        Event::Key(KeyEvent::new_with_kind(code, mods, kind))
    }

    fn press(code: KeyCode) -> Event {
        key(code, KeyModifiers::NONE, KeyEventKind::Press)
    }

    fn release(code: KeyCode) -> Event {
        key(code, KeyModifiers::NONE, KeyEventKind::Release)
    }

    /// As the console replays text: press and release, capitals with Shift.
    fn keys(s: &str) -> Vec<Event> {
        s.chars()
            .flat_map(|c| {
                let code = if c == '\n' {
                    KeyCode::Enter
                } else {
                    KeyCode::Char(c)
                };
                let mods = if c.is_uppercase() {
                    KeyModifiers::SHIFT
                } else {
                    KeyModifiers::NONE
                };
                [
                    key(code, mods, KeyEventKind::Press),
                    key(code, mods, KeyEventKind::Release),
                ]
            })
            .collect()
    }

    /// Unread events, and how many it hands over before stalling.
    #[derive(Clone)]
    struct Console(Arc<Mutex<(VecDeque<Event>, usize)>>);

    impl Stream for Console {
        type Item = io::Result<Event>;

        fn poll_next(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Self::Item>> {
            let mut s = self.0.lock().unwrap();
            if s.1 == 0 {
                return Poll::Pending;
            }
            s.1 -= 1;
            Poll::Ready(s.0.pop_front().map(Ok))
        }
    }

    /// Text is waiting while an unread text key press is left, as a peek would see it.
    fn input(events: Vec<Event>, handed_over: usize) -> Input<Console> {
        let console = Console(Arc::new(Mutex::new((events.into(), handed_over))));
        let peek = console.clone();
        let waiting = move || {
            let s = peek.0.lock().unwrap();
            s.0.iter()
                .any(|e| matches!(e, Event::Key(k) if is_press(k) && text_key(k).is_some()))
        };
        Input::new(console, Some(Box::new(waiting)))
    }

    async fn read(events: Vec<Event>) -> Vec<Event> {
        let mut input = input(events, usize::MAX);
        let mut out = Vec::new();
        while let Some(e) = input.next().await {
            out.push(e.unwrap());
        }
        out
    }

    #[tokio::test]
    async fn a_multi_line_paste_is_one_paste() {
        assert_eq!(
            read(keys("One\ntwo!\n")).await,
            [Event::Paste("One\rtwo!\r".into()), release(KeyCode::Enter)]
        );
    }

    #[tokio::test]
    async fn keys_replayed_from_a_single_line_paste_are_marked() {
        let mut pasted = input(keys("yes"), usize::MAX);
        let mut marks = vec![];
        while let Some(e) = pasted.next().await {
            if matches!(e.unwrap(), Event::Key(k) if is_press(&k)) {
                marks.push(pasted.replayed());
            }
        }
        assert_eq!(marks, [true, true, true]);
        let mut typed = input(keys("y"), usize::MAX);
        typed.next().await;
        assert!(!typed.replayed(), "one key is typed");
    }

    #[tokio::test]
    async fn typed_keys_and_single_line_pastes_stay_keys() {
        assert_eq!(read(keys("\n")).await, keys("\n"));
        let (h, i) = (KeyCode::Char('h'), KeyCode::Char('i'));
        assert_eq!(read(keys("hi")).await, [press(h), press(i), release(i)]);
    }

    #[tokio::test]
    async fn lf_tab_altgr_and_mouse_dont_split_a_paste() {
        let ctrl_enter = key(KeyCode::Enter, KeyModifiers::CONTROL, KeyEventKind::Press);
        // `}` on an Italian layout: AltGr (ctrl+alt) with Shift.
        let altgr = KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT;
        let brace = key(KeyCode::Char('}'), altgr, KeyEventKind::Press);
        let moved = Event::Mouse(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Moved,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::NONE,
        });
        let mut events = keys("a");
        events.extend([
            ctrl_enter.clone(),
            moved.clone(),
            Event::FocusGained,
            press(KeyCode::Tab),
            brace,
        ]);
        events.push(ctrl_enter);
        assert_eq!(
            read(events).await,
            [moved, Event::FocusGained, Event::Paste("a\n\t}\n".into())]
        );
    }

    #[tokio::test]
    async fn other_keys_dont_start_a_paste_and_end_one() {
        let mut events = vec![press(KeyCode::Up), release(KeyCode::Char('x'))];
        let ctrl_k = key(
            KeyCode::Char('k'),
            KeyModifiers::CONTROL,
            KeyEventKind::Press,
        );
        events.extend(keys("a\nb"));
        events.push(ctrl_k.clone());
        events.extend(keys("c"));
        assert_eq!(
            read(events).await,
            [
                press(KeyCode::Up),
                release(KeyCode::Char('x')),
                Event::Paste("a\rb".into()),
                ctrl_k,
                press(KeyCode::Char('c')),
                release(KeyCode::Char('c')),
            ]
        );
    }

    #[tokio::test]
    async fn blank_lines_are_a_paste_spaces_are_keys() {
        let enter = release(KeyCode::Enter);
        assert_eq!(
            read(keys("\n\n")).await,
            [Event::Paste("\r\r".into()), enter]
        );
        let space = press(KeyCode::Char(' '));
        let expected = [space.clone(), space, release(KeyCode::Char(' '))];
        assert_eq!(read(keys("  ")).await, expected);
    }

    #[tokio::test(start_paused = true)]
    async fn text_that_never_comes_ends_the_paste() {
        // b is waiting, but only a's press and release come.
        let mut input = input(keys("ab"), 2);
        let next = tokio::time::timeout(Duration::from_secs(1), input.next()).await;
        assert_eq!(next.unwrap().unwrap().unwrap(), press(KeyCode::Char('a')));
    }

    #[tokio::test(start_paused = true)]
    async fn an_interrupted_wait_still_ends_the_paste() {
        // b is waiting but never comes; an 80 ms tick keeps dropping next(), as in lib.rs.
        let mut input = input(keys("ab"), 2);
        let next = tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                tokio::select! {
                    e = input.next() => break e,
                    _ = tokio::time::sleep(Duration::from_millis(80)) => {}
                }
            }
        })
        .await;
        assert_eq!(next.unwrap().unwrap().unwrap(), press(KeyCode::Char('a')));
    }

    /// Real console records: `down vk ch` in hex, one per line.
    fn records(dump: &str) -> Vec<Option<KeyRecord>> {
        dump.lines()
            .map(|l| {
                let f: Vec<u16> = l
                    .split_whitespace()
                    .map(|n| u16::from_str_radix(n, 16).unwrap())
                    .collect();
                Some(KeyRecord {
                    down: f[0] == 1,
                    vk: f[1],
                    ch: f[2],
                })
            })
            .collect()
    }

    #[test]
    fn what_counts_as_text_waiting() {
        // conhost pasting "OK\r", after O's press: K comes behind Shift records.
        let rest = "0 4f 4f\n0 10 0\n1 10 0\n1 4b 4b\n0 4b 4b\n0 10 0\n1 0d 0d\n0 0d 0d";
        assert!(text_in(records(rest), false));
        // ConPTY's LF: ctrl+Enter carrying '\n'.
        assert!(text_in(records("1 11 0\n1 0d 0a"), false));
        // conhost's "→": the character comes on the Alt key-up.
        assert!(text_in(records("1 12 0\n1 62 0\n0 62 0\n0 12 2192"), false));
        assert!(text_in(records("1 12 0"), true));
        // Key-ups, Shift and Ctrl alone, and non-key records type nothing.
        assert!(!text_in(records("0 0d 0d\n1 10 0\n1 11 0"), false));
        assert!(!text_in([None], false));
    }
}
