use std::path::PathBuf;

fn main() {
    let target = std::env::var("TARGET").expect("cargo sets TARGET");
    // `lumo update` fetches the release built for the same target as this binary.
    println!("cargo:rustc-env=LUMO_TARGET={target}");
    // The commit this was built from, when it's a checkout (`install.sh` with LUMO_CODE_SSH, or
    // any source build). Empty in a CI build, where the tree isn't a git checkout.
    println!("cargo:rustc-env=LUMO_SOURCE_REV={}", source_rev());
    notifier(&target);
}

/// The short HEAD SHA of the checkout being compiled, or "" when git can't answer.
fn source_rev() -> String {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(manifest)
        .stderr(std::process::Stdio::null())
        .output();
    match out {
        Ok(o) if o.status.success() => String::from_utf8(o.stdout)
            .unwrap_or_default()
            .trim()
            .into(),
        _ => String::new(),
    }
}

/// Compile the macOS notifier into `$OUT_DIR/lumo-notifier`, or leave it empty, in which case
/// desktop notifications fall back to `osascript`.
fn notifier(target: &str) {
    println!("cargo:rerun-if-changed=notifier/main.swift");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let bin = out.join("lumo-notifier");
    let arch = match target {
        "aarch64-apple-darwin" => Some("arm64"),
        "x86_64-apple-darwin" => Some("x86_64"),
        _ => None,
    };
    let built = arch.is_some_and(|arch| {
        let status = std::process::Command::new("swiftc")
            .args(["-O", "-target", &format!("{arch}-apple-macos11.0")])
            .arg("-module-cache-path")
            .arg(out.join("swift-cache"))
            .arg("notifier/main.swift")
            .arg("-o")
            .arg(&bin)
            .status();
        match status {
            Ok(s) if s.success() => true,
            Ok(s) => {
                println!("cargo:warning=swiftc exited with {s}; desktop notifications will use osascript");
                false
            }
            Err(e) => {
                println!("cargo:warning=couldn't run swiftc ({e}); desktop notifications will use osascript");
                false
            }
        }
    });
    if !built {
        std::fs::write(&bin, b"").expect("OUT_DIR is writable");
    }
}
