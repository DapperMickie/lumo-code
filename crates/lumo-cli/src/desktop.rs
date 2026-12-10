//! Desktop notifications. On macOS they come from a small "Lumo Code.app" kept under
//! `~/.lumo/notifier`, so they carry Lumo Code's icon and clicking one opens the hunt's page; elsewhere,
//! or when the app couldn't be built, from `osascript` or `notify-send`. The same app opens
//! `proton-lumo://` links for sign-ins (see `app_links`).

use anyhow::{Context, Result, bail};
use std::path::Path;
#[cfg(target_os = "macos")]
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

/// The link schemes Lumo Code.app opens.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) const SCHEMES: &[&str] = &["proton-lumo"];
/// Empty when the build had no `swiftc`.
#[cfg(target_os = "macos")]
const NOTIFIER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lumo-notifier"));
#[cfg(target_os = "macos")]
const ICON: &[u8] = include_bytes!("../notifier/AppIcon.icns");
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) const BUNDLE_ID: &str = "me.proton.lumo-code.notifier";
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) const EXECUTABLE: &str = "lumo-notifier";
#[cfg(target_os = "macos")]
const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/\
                          LaunchServices.framework/Support/lsregister";
/// How long to wait for the notifier before leaving it to finish on its own: the first time,
/// macOS asks whether to allow notifications, and the notifier waits for the answer.
#[cfg(target_os = "macos")]
const WAIT: Duration = Duration::from_secs(5);

/// Show a notification. Where the platform allows, clicking it opens the URL in `url_file`, read
/// then since the page's port changes when the hunt restarts, with `fragment` added.
pub fn notify(subtitle: &str, body: &str, url_file: &Path, fragment: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    if !NOTIFIER.is_empty() {
        let app = app().context("couldn't set up Lumo Code.app for notifications")?;
        // The app starts in `/` when a click launches it.
        let url_file = std::path::absolute(url_file)?;
        return post(&app, subtitle, body, &url_file, fragment);
    }
    let _ = (url_file, fragment);
    fallback(subtitle, body)
}

#[cfg(target_os = "macos")]
fn post(app: &Path, subtitle: &str, body: &str, url_file: &Path, fragment: &str) -> Result<()> {
    // Launched through LaunchServices: run directly, the app can't ask to post the first time.
    let err = tempfile::NamedTempFile::new()?;
    let mut child = std::process::Command::new("open")
        .args(["-W", "-n", "-g", "--stderr"])
        .arg(err.path())
        .arg(app)
        .args(["--args", "post", "Lumo Code", subtitle, body])
        .arg(url_file)
        .arg(fragment)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .context("couldn't run Lumo Code.app")?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            let why = std::fs::read_to_string(err.path()).unwrap_or_default();
            match why.trim() {
                "" if status.success() => return Ok(()),
                "" => bail!("couldn't open Lumo Code.app ({status})"),
                why => bail!("{why}"),
            }
        }
        if start.elapsed() > WAIT {
            // Most likely macOS is asking whether to allow notifications.
            std::thread::spawn(move || child.wait());
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Lumo Code.app, set up if it isn't yet. This build may have none (no `swiftc`).
#[cfg(target_os = "macos")]
pub(crate) fn app() -> Result<PathBuf> {
    if NOTIFIER.is_empty() {
        bail!("this build of Lumo Code has no Lumo Code.app (it was built without swiftc)");
    }
    install(&lumo_core::lumo_home().join("notifier"))
}

/// Write the app bundle unless this build's is already there, and sign it, since macOS only
/// lets signed apps post notifications.
#[cfg(target_os = "macos")]
fn install(dir: &Path) -> Result<PathBuf> {
    use sha2::{Digest, Sha256};
    let app = dir.join("Lumo Code.app");
    let contents = app.join("Contents");
    let plist = info_plist();
    let mut hash = Sha256::new();
    for part in [NOTIFIER, ICON, plist.as_bytes()] {
        hash.update(part);
    }
    let stamp = hex::encode(hash.finalize());
    let stamp_path = contents.join("lumo-stamp");
    if std::fs::read_to_string(&stamp_path).is_ok_and(|s| s == stamp) {
        return Ok(app);
    }
    if app.exists() {
        std::fs::remove_dir_all(&app)?;
    }
    std::fs::create_dir_all(contents.join("MacOS"))?;
    std::fs::create_dir_all(contents.join("Resources"))?;
    std::fs::write(contents.join("Info.plist"), plist)?;
    std::fs::write(contents.join("Resources/AppIcon.icns"), ICON)?;
    let exe = contents.join("MacOS").join(EXECUTABLE);
    std::fs::write(&exe, NOTIFIER)?;
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755))?;
    }
    let out = std::process::Command::new("codesign")
        .args(["--force", "--sign", "-"])
        .arg(&app)
        .output()
        .context("couldn't run codesign")?;
    if !out.status.success() {
        bail!(
            "codesign failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    // Notification Center refuses apps LaunchServices doesn't know, and clicks relaunch the app
    // through it.
    let _ = std::process::Command::new(LSREGISTER)
        .arg("-f")
        .arg(&app)
        .output();
    // Written last, so a half-written bundle is rewritten next time.
    std::fs::write(stamp_path, stamp)?;
    Ok(app)
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn info_plist() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>{BUNDLE_ID}</string>
  <key>CFBundleName</key><string>Lumo Code</string>
  <key>CFBundleDisplayName</key><string>Lumo Code</string>
  <key>CFBundleExecutable</key><string>{EXECUTABLE}</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>{version}</string>
  <key>CFBundleVersion</key><string>{version}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSUIElement</key><true/>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>Lumo Code sign-in</string>
      <key>CFBundleURLSchemes</key>
      <array>{schemes}</array>
    </dict>
  </array>
</dict>
</plist>
"#,
        version = env!("CARGO_PKG_VERSION"),
        schemes = SCHEMES
            .iter()
            .map(|s| format!("<string>{s}</string>"))
            .collect::<String>()
    )
}

fn fallback(subtitle: &str, body: &str) -> Result<()> {
    let status = if cfg!(target_os = "macos") {
        let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        std::process::Command::new("osascript")
            .arg("-e")
            .arg(format!(
                "display notification {} with title \"Lumo Code\" subtitle {}",
                quote(body),
                quote(subtitle)
            ))
            .status()
    } else if cfg!(target_os = "linux") {
        std::process::Command::new("notify-send")
            .args(["--app-name=Lumo Code", subtitle, body])
            .status()
    } else {
        bail!("desktop notifications only work on macOS and Linux");
    };
    let status = status.context("couldn't run the notifier")?;
    if !status.success() {
        bail!("the notifier exited with {status}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plist_names_the_executable_and_icon() {
        let p = info_plist();
        assert!(p.contains(&format!("<string>{EXECUTABLE}</string>")));
        assert!(p.contains("<string>AppIcon</string>"));
        assert!(p.contains("<key>LSUIElement</key><true/>"));
        assert!(p.contains("<array><string>proton-lumo</string></array>"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn installs_the_app_once() {
        if NOTIFIER.is_empty() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let app = install(dir.path()).unwrap();
        let exe = app.join("Contents/MacOS").join(EXECUTABLE);
        let modified = std::fs::metadata(&exe).unwrap().modified().unwrap();
        assert_eq!(install(dir.path()).unwrap(), app);
        assert_eq!(
            std::fs::metadata(&exe).unwrap().modified().unwrap(),
            modified
        );
    }
}
