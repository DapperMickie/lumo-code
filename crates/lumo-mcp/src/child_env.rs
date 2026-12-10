//! Which of Lumo Code's environment variables a local MCP server inherits (as Lumo Desktop's
//! `child_process/env.rs`, plus `PATH`, since a CLI runs in the terminal's).
//!
//! Everything else is withheld, so a token exported in the user's shell profile (`AWS_*`,
//! `GITHUB_TOKEN`) doesn't reach every local server. A server that needs one names it in its
//! config: `"env": { "GITHUB_TOKEN": "${GITHUB_TOKEN}" }`.

const INHERITED: &[&str] = &[
    // Finding programs, identity, locale and scratch space.
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "TERM",
    "LANG",
    "LANGUAGE",
    "TZ",
    "TMPDIR",
    "__CF_USER_TEXT_ENCODING",
    // Lumo Code's own servers (`lumo mcp serve`).
    "LUMO_HOME",
    "LUMO_CREDENTIALS",
    // Corporate networks.
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "ALL_PROXY",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "NODE_EXTRA_CA_CERTS",
    "REQUESTS_CA_BUNDLE",
    "CURL_CA_BUNDLE",
    // Servers that open a browser or use the keyring on Linux.
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "DBUS_SESSION_BUS_ADDRESS",
    "XDG_RUNTIME_DIR",
    "XDG_SESSION_TYPE",
    "XDG_CURRENT_DESKTOP",
    "XDG_DATA_DIRS",
    "XDG_CONFIG_DIRS",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
    // Toolchains and version managers whose shims PATH can point at.
    "NVM_DIR",
    "VOLTA_HOME",
    "PNPM_HOME",
    "BUN_INSTALL",
    "PYENV_ROOT",
    "ASDF_DIR",
    "ASDF_DATA_DIR",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "GOPATH",
    "GOROOT",
    "JAVA_HOME",
    "DOCKER_HOST",
    // Windows programs fail to start, or fail oddly, without these.
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "APPDATA",
    "LOCALAPPDATA",
    "USERPROFILE",
    "USERNAME",
    "USERDOMAIN",
    "HOMEDRIVE",
    "HOMEPATH",
    "TEMP",
    "TMP",
    "PROGRAMDATA",
    "ALLUSERSPROFILE",
    "PUBLIC",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "COMMONPROGRAMFILES",
    "COMMONPROGRAMFILES(X86)",
    "COMMONPROGRAMW6432",
    "COMPUTERNAME",
    "OS",
    "PROCESSOR_ARCHITECTURE",
    "NUMBER_OF_PROCESSORS",
];

/// Windows variable names are case-insensitive, and proxy variables are often lowercase.
fn inherited(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    INHERITED.contains(&upper.as_str()) || upper.starts_with("LC_")
}

/// The variables in `vars` a local server may inherit.
pub(crate) fn inherited_env(
    vars: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    vars.into_iter()
        .filter(|(name, _)| name.to_str().is_some_and(inherited))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_servers_inherit_only_what_programs_need_to_run() {
        let vars = [
            ("HOME", "/Users/me"),
            ("PATH", "/usr/bin"),
            ("LC_ALL", "en_GB.UTF-8"),
            ("https_proxy", "http://proxy:3128"),
            ("SystemRoot", "C:\\Windows"),
            ("AWS_SECRET_ACCESS_KEY", "secret"),
            ("GITHUB_TOKEN", "ghp_secret"),
            ("OPENAI_API_KEY", "sk-secret"),
            ("NPM_TOKEN", "npm_secret"),
            ("SSH_AUTH_SOCK", "/tmp/agent.sock"),
            ("LUMO_SOCKET", "/tmp/lumo.sock"),
        ]
        .map(|(name, value)| (name.into(), value.into()));
        let mut kept: Vec<String> = inherited_env(vars)
            .into_iter()
            .map(|(name, _)| name.into_string().unwrap())
            .collect();
        kept.sort();
        assert_eq!(
            kept,
            ["HOME", "LC_ALL", "PATH", "SystemRoot", "https_proxy"]
        );
    }
}
