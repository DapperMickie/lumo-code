//! Sound mode (`/sound`): a quiet ambient loop, a tick for each key you type, a
//! chime when a tool succeeds, and cues for the agent starting to think, finishing, failing and
//! asking for approval. Off unless asked for. It needs no audio library: it plays through
//! whatever the machine has (`afplay` on macOS; `ffplay`, `paplay` or `aplay` elsewhere) and
//! stays silent if there is nothing to play with.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MUSIC: &[u8] = include_bytes!("../assets/ambient.m4a");
const RATE: u32 = 22_050;
/// How long `ambient.m4a` is, and how much of its ends fade.
const LOOP_SECS: f32 = 45.714;
const OVERLAP_SECS: f32 = 1.0;

#[derive(Clone, Copy, PartialEq)]
enum Player {
    Afplay,
    Ffplay,
    Paplay,
    Aplay,
}

impl Player {
    fn bin(self) -> &'static str {
        match self {
            Player::Afplay => "afplay",
            Player::Ffplay => "ffplay",
            Player::Paplay => "paplay",
            Player::Aplay => "aplay",
        }
    }

    fn command(self, file: &Path, volume: f32) -> Command {
        let mut c = Command::new(self.bin());
        match self {
            Player::Afplay => c.arg("-v").arg(volume.to_string()).arg(file),
            Player::Ffplay => c
                .args(["-nodisp", "-autoexit", "-loglevel", "quiet", "-volume"])
                .arg(((volume * 100.0) as u32).to_string())
                .arg(file),
            Player::Paplay => c
                .arg(format!("--volume={}", (volume * 65536.0) as u32))
                .arg(file),
            Player::Aplay => c.arg("-q").arg(file),
        };
        c.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c
    }
}

fn on_path(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
        .unwrap_or(false)
}

fn find(candidates: &[Player]) -> Option<Player> {
    candidates.iter().copied().find(|p| on_path(p.bin()))
}

/// A square-wave note sequence as an 8-bit mono WAV: `(hertz, milliseconds)`, each note fading out.
fn blips(notes: &[(f32, u32)]) -> Vec<u8> {
    let mut pcm = Vec::new();
    for &(hz, ms) in notes {
        let n = RATE * ms / 1000;
        for i in 0..n {
            let fade = 1.0 - i as f32 / n as f32;
            let square = if (i as f32 * hz / RATE as f32).fract() < 0.5 {
                1.0
            } else {
                -1.0
            };
            pcm.push((128.0 + square * fade * 60.0) as u8);
        }
    }
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend(b"RIFF");
    wav.extend((36 + pcm.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(RATE.to_le_bytes());
    wav.extend(RATE.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(8u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend((pcm.len() as u32).to_le_bytes());
    wav.extend(pcm);
    wav
}

/// A short sound effect.
#[derive(Clone, Copy)]
pub enum Cue {
    /// A key was typed.
    Tick,
    /// A tool succeeded (a ✓).
    Chime,
    /// A turn started and the agent is thinking: a soft, low rise.
    Think,
    /// The turn finished: a little fanfare.
    Done,
    /// Something failed: a low, falling pair.
    Fail,
    /// The agent is waiting for you to approve or answer.
    Ask,
}

impl Cue {
    const ALL: [Cue; 6] = [
        Cue::Tick,
        Cue::Chime,
        Cue::Think,
        Cue::Done,
        Cue::Fail,
        Cue::Ask,
    ];

    fn file(self) -> &'static str {
        match self {
            Cue::Tick => "tick.wav",
            Cue::Chime => "chime.wav",
            Cue::Think => "think.wav",
            Cue::Done => "done.wav",
            Cue::Fail => "fail.wav",
            Cue::Ask => "ask.wav",
        }
    }

    /// `(hertz, milliseconds)` notes.
    fn notes(self) -> &'static [(f32, u32)] {
        match self {
            Cue::Tick => &[(1800.0, 14)],
            Cue::Chime => &[(660.0, 70), (990.0, 110)],
            Cue::Think => &[(330.0, 90), (440.0, 90), (554.0, 120)],
            Cue::Done => &[(523.0, 90), (659.0, 90), (784.0, 90), (1047.0, 220)],
            Cue::Fail => &[(300.0, 130), (200.0, 220)],
            Cue::Ask => &[(880.0, 80), (880.0, 80), (1175.0, 160)],
        }
    }

    /// How loud it plays, against the music's 0.12.
    fn volume(self) -> f32 {
        match self {
            Cue::Tick => 0.12,
            Cue::Chime | Cue::Think => 0.2,
            Cue::Done | Cue::Fail | Cue::Ask => 0.3,
        }
    }

    /// The least time between two plays.
    fn gap(self) -> Duration {
        Duration::from_millis(match self {
            Cue::Tick => 45,
            Cue::Chime => 250,
            _ => 400,
        })
    }
}

/// Where the sound files are written: a new directory with a random name that only this user
/// can enter, so another user on a shared `/tmp` can't plant a link where they'll be written.
/// Deleted when dropped.
fn files_dir() -> std::io::Result<tempfile::TempDir> {
    let mut b = tempfile::Builder::new();
    b.prefix("lumo-sound-");
    #[cfg(unix)]
    b.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    b.tempdir()
}

pub struct Sound {
    on: Arc<AtomicBool>,
    music: Arc<Mutex<Vec<Child>>>,
    dir: Option<tempfile::TempDir>,
    sfx: Option<Player>,
    last: [Option<Instant>; Cue::ALL.len()],
}

impl Sound {
    pub fn new() -> Self {
        let mut s = Sound {
            on: Arc::new(AtomicBool::new(false)),
            music: Arc::new(Mutex::new(Vec::new())),
            dir: None,
            sfx: None,
            last: [None; Cue::ALL.len()],
        };
        if std::env::var_os("LUMO_SOUND").is_some_and(|v| v != "0" && !v.is_empty()) {
            let _ = s.set(true);
        }
        s
    }

    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    /// Turns sound on or off. The error says why it can't be turned on.
    pub fn set(&mut self, on: bool) -> Result<(), String> {
        if !on {
            self.stop();
            return Ok(());
        }
        if self.is_on() {
            return Ok(());
        }
        let sfx = find(&[
            Player::Afplay,
            Player::Paplay,
            Player::Aplay,
            Player::Ffplay,
        ])
        .ok_or("no audio player found (needs afplay, ffplay, paplay or aplay)")?;
        let files = files_dir().map_err(|e| e.to_string())?;
        let dir = files.path().to_path_buf();
        let w = |name: &str, data: &[u8]| std::fs::write(dir.join(name), data);
        for cue in Cue::ALL {
            w(cue.file(), &blips(cue.notes())).map_err(|e| e.to_string())?;
        }
        w("music.m4a", MUSIC).map_err(|e| e.to_string())?;
        self.sfx = Some(sfx);
        self.dir = Some(files);
        self.on.store(true, Ordering::Relaxed);
        if let Some(p) = find(&[Player::Afplay, Player::Ffplay]) {
            let (on, slot) = (self.on.clone(), self.music.clone());
            std::thread::spawn(move || {
                // Start each copy `OVERLAP` before the last one ends. The track fades in and out
                // over that second, so the join is a crossfade rather than a gap.
                let file = dir.join("music.m4a");
                let every = Duration::from_secs_f32(LOOP_SECS - OVERLAP_SECS);
                while on.load(Ordering::Relaxed) {
                    match p.command(&file, 0.12).spawn() {
                        Ok(child) => {
                            let mut g = slot.lock().unwrap();
                            g.retain_mut(|c| c.try_wait().map(|s| s.is_none()).unwrap_or(false));
                            g.push(child);
                        }
                        Err(_) => return,
                    }
                    let until = Instant::now() + every;
                    while Instant::now() < until && on.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            });
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.on.store(false, Ordering::Relaxed);
        for mut c in self.music.lock().unwrap().drain(..) {
            let _ = c.kill();
            let _ = c.wait();
        }
        // Dropping it deletes it.
        self.dir = None;
    }

    fn play(&self, name: &str, volume: f32) {
        let (Some(p), Some(dir)) = (self.sfx, &self.dir) else {
            return;
        };
        if let Ok(mut child) = p.command(&dir.path().join(name), volume).spawn() {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }

    /// Plays a cue, unless the same one just played.
    pub fn cue(&mut self, cue: Cue) {
        if !self.is_on() {
            return;
        }
        let now = Instant::now();
        let slot = &mut self.last[cue as usize];
        if slot.is_some_and(|t| now.duration_since(t) < cue.gap()) {
            return;
        }
        *slot = Some(now);
        self.play(cue.file(), cue.volume());
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn sound_files_go_in_a_private_directory() {
        use std::os::unix::fs::PermissionsExt;
        // Another user planted the old predictable name as a link to a victim's folder.
        let victim = tempfile::tempdir().unwrap();
        let planted = std::env::temp_dir().join(format!("lumo-sound-{}", std::process::id()));
        let _ = std::fs::remove_file(&planted);
        std::os::unix::fs::symlink(victim.path(), &planted).unwrap();
        let dir = files_dir().unwrap();
        let path: &std::path::Path = dir.as_ref();
        let meta = std::fs::symlink_metadata(path).unwrap();
        let _ = std::fs::remove_file(&planted);
        assert!(meta.is_dir() && !meta.file_type().is_symlink(), "{path:?}");
        assert_eq!(
            meta.permissions().mode() & 0o077,
            0,
            "only the user can enter it"
        );
        assert_ne!(path, planted.as_path());
    }

    #[test]
    fn wav_has_a_valid_header() {
        let w = blips(&[(440.0, 10)]);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(&w[8..12], b"WAVE");
        let n = u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize;
        assert_eq!(w.len(), 44 + n);
        assert_eq!(n, (RATE * 10 / 1000) as usize);
    }
}
