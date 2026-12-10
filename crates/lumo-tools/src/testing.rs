//! For tests only (the `test-support` feature, which crates turn on in their dev-dependencies):
//! a Lumo home of the test's own.
//!
//! `LUMO_HOME` is one variable for the whole test process, and tests run in parallel. A test that
//! sets it without the lock can point another test's sessions at a folder that's about to be
//! deleted; one that forgets it writes into the real `~/.lumo`. [`test_home`] takes the lock,
//! points `LUMO_HOME` at a fresh folder and puts the old value back when it's dropped. With
//! this feature on, [`crate::lumo_home`] never answers the real `~/.lumo`: without `LUMO_HOME`
//! it's an empty folder of the test process's own.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Held while a test changes the process's environment. Crates' own `TEST_ENV` is this lock, so
/// a test that sets some other variable is serialised with the ones that set `LUMO_HOME`.
pub static ENV_LOCK: Mutex<()> = Mutex::new(());

/// Take [`ENV_LOCK`], whatever an earlier test that panicked while holding it left.
pub fn env_lock() -> MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// A test's own Lumo home: `LUMO_HOME` points at a new empty folder until this is dropped, and
/// no other test can change the environment meanwhile.
pub struct TestHome {
    path: PathBuf,
    // The folder test_home made, removed with this; None for test_home_at's.
    _dir: Option<tempfile::TempDir>,
    previous: Option<OsString>,
    // Last, so the lock is released after Drop has put LUMO_HOME back.
    _lock: MutexGuard<'static, ()>,
}

/// Point `LUMO_HOME` at a fresh folder for the rest of the test. Keep the value alive (`let home
/// = test_home();`) for as long as the test uses the home.
pub fn test_home() -> TestHome {
    let dir = tempfile::tempdir().expect("a temporary folder for LUMO_HOME");
    let mut home = test_home_at(dir.path());
    home._dir = Some(dir);
    home
}

/// Point `LUMO_HOME` at `path`, a folder the test arranged itself, until this is dropped.
pub fn test_home_at(path: &Path) -> TestHome {
    let lock = env_lock();
    let previous = std::env::var_os("LUMO_HOME");
    // SAFETY: every change to the environment in tests holds ENV_LOCK, taken above.
    unsafe { std::env::set_var("LUMO_HOME", path) };
    TestHome {
        path: path.to_path_buf(),
        _dir: None,
        previous,
        _lock: lock,
    }
}

impl TestHome {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        // SAFETY: ENV_LOCK is still held; it's released after this, with the fields.
        unsafe {
            match &self.previous {
                Some(v) => std::env::set_var("LUMO_HOME", v),
                None => std::env::remove_var("LUMO_HOME"),
            }
        }
    }
}
