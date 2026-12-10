//! MCP server configuration: which servers to connect to, from `$LUMO_HOME/mcp.json` (the user's)
//! and a project's `.lumo/mcp.json` or `.mcp.json`. Connecting is `lumo-mcp`'s job.
//!
//! The files use the `mcpServers` layout most MCP servers document:
//!
//! ```json
//! { "mcpServers": {
//!     "github": { "command": "npx", "args": ["-y", "@modelcontextprotocol/server-github"],
//!                 "env": { "GITHUB_TOKEN": "${GITHUB_TOKEN}" } },
//!     "linear": { "url": "https://mcp.linear.app/mcp" } } }
//! ```
//!
//! `${VAR}` (or `${VAR:-default}`) in a command, argument, environment value, URL or header is
//! replaced from the environment, so secrets needn't be written into the file. `${secret:KEY}`
//! in an environment value or header is a secret kept in Lumo Code's keychain, which
//! `lumo mcp add` puts there.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::context::Scope;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    User,
    Project,
    /// Lumo Desktop's servers for the signed-in account.
    Desktop,
}

impl Origin {
    pub fn label(&self) -> &'static str {
        match self {
            Origin::User => "user",
            Origin::Project => "project",
            Origin::Desktop => "Lumo Desktop",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Server {
    /// Letters, digits, `-` and `_`; tools are named `mcp-<name>__<tool>`.
    pub name: String,
    pub display_name: String,
    pub origin: Origin,
    /// The file it came from.
    pub source: PathBuf,
    pub transport: Transport,
    /// Set for Lumo Desktop's servers: where its secrets are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop: Option<DesktopRef>,
    #[serde(default, skip_serializing_if = "Tools::is_default")]
    pub tools: Tools,
}

/// Which of a server's tools the model gets, and when.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Tools {
    /// Patterns (`*` for any run of characters) of tool names to offer; empty offers all.
    pub only: Vec<String>,
    /// Patterns of tool names not to offer.
    pub exclude: Vec<String>,
    /// Hold the tools back until the model enables the server: always, never, or (unset) when
    /// all servers' tools together would take too much of the context.
    pub defer: Option<bool>,
}

impl Tools {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the server's tool `name` (as the server calls it) is offered.
    pub fn allows(&self, name: &str) -> bool {
        let any = |ps: &[String]| ps.iter().any(|p| crate::permissions::glob(p, name));
        (self.only.is_empty() || any(&self.only)) && !any(&self.exclude)
    }
}

/// A Lumo Desktop server's secrets are in its keychain items `connector:<user_id>:mcp-<id>…`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesktopRef {
    pub user_id: String,
    pub id: String,
    /// Desktop's fingerprint of the destination in its config (URL and auth mode, or command,
    /// arguments and environment). Its secrets are used only while Desktop's `:binding` item
    /// holds the same value.
    #[serde(default)]
    pub binding: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Transport {
    Stdio {
        command: String,
        args: Vec<String>,
        env: BTreeMap<String, String>,
        /// Defaults to the workspace root.
        cwd: Option<PathBuf>,
        /// Environment variables whose values are secrets held elsewhere (Lumo Desktop's).
        secret_env: Vec<String>,
    },
    Http {
        url: String,
        headers: BTreeMap<String, String>,
        auth: Auth,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Auth {
    /// Static headers only, or OAuth once `lumo mcp login` has been run.
    #[default]
    Default,
    /// OAuth with settings from the config.
    Oauth {
        scopes: Vec<String>,
        client_id: Option<String>,
        resource: Option<String>,
        /// Extra query parameters for the sign-in page (e.g. `token_access_type=offline`).
        #[serde(default)]
        authorize_params: BTreeMap<String, String>,
        /// The port of the redirect a pre-registered client was registered with; any free one
        /// otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        redirect_port: Option<u16>,
        /// An app's URL the client was registered with instead, such as Slack's
        /// `proton-lumo://oauth/callback`; Lumo Code opens such links while signing in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        redirect_uri: Option<String>,
    },
    /// `Authorization: <scheme> <secret>` with the secret held by Lumo Desktop.
    Token { scheme: String },
    /// Headers whose values (after `prefix`) are secrets held by Lumo Desktop.
    Headers { headers: Vec<(String, String)> },
}

impl Server {
    /// The part of tool names before `__`.
    pub fn prefix(&self) -> String {
        format!("mcp-{}", self.name)
    }
}

pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && !s.contains("__")
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A server name made valid: other characters become `-`.
pub fn clean_name(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    out.trim_matches('-').to_string()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    #[serde(default)]
    mcp_servers: BTreeMap<String, serde_json::Value>,
    /// VS Code's name for the same map.
    #[serde(default)]
    servers: BTreeMap<String, serde_json::Value>,
    /// In the user's file: whether to use Lumo Desktop's servers too (default yes).
    lumo_desktop: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    #[serde(rename = "type")]
    kind: Option<String>,
    command: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    cwd: Option<String>,
    url: Option<String>,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    #[serde(default)]
    disabled: bool,
    oauth: Option<OauthEntry>,
    #[serde(default)]
    tools: Vec<String>,
    #[serde(default)]
    exclude_tools: Vec<String>,
    defer: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OauthEntry {
    #[serde(default, deserialize_with = "scope_list")]
    scopes: Vec<String>,
    client_id: Option<String>,
    resource: Option<String>,
    #[serde(default)]
    authorize_params: BTreeMap<String, String>,
    redirect_port: Option<u16>,
    redirect_uri: Option<String>,
}

/// `["a", "b"]`, or OAuth's own form, `"a b"`.
fn scope_list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Scopes {
        List(Vec<String>),
        Spaced(String),
    }
    Ok(match Scopes::deserialize(d)? {
        Scopes::List(l) => l,
        Scopes::Spaced(s) => s.split_whitespace().map(String::from).collect(),
    })
}

/// What one file holds: its servers, whether it turns Lumo Desktop's off, and problems.
#[derive(Debug, Default)]
pub struct Loaded {
    pub servers: Vec<Server>,
    /// Servers turned off with `"disabled": true`.
    pub disabled: Vec<String>,
    pub lumo_desktop: Option<bool>,
    pub warnings: Vec<String>,
}

pub fn load(path: &Path, scope: Scope) -> Loaded {
    load_with(path, scope, &|k| std::env::var(k).ok())
}

pub fn load_with(path: &Path, scope: Scope, env: &dyn Fn(&str) -> Option<String>) -> Loaded {
    let mut out = Loaded::default();
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            out.warnings.push(format!("{}: {e}", path.display()));
            return out;
        }
    };
    match serde_json::from_str(&text) {
        Ok(v) => parse(v, path, scope, env),
        Err(e) => {
            out.warnings.push(format!("{}: {e}", path.display()));
            out
        }
    }
}

/// Servers from JSON in the `mcp.json` layout; `path` is where it came from, for messages.
pub fn parse(
    value: serde_json::Value,
    path: &Path,
    scope: Scope,
    env: &dyn Fn(&str) -> Option<String>,
) -> Loaded {
    let mut out = Loaded::default();
    let file: File = match serde_json::from_value(value) {
        Ok(f) => f,
        Err(e) => {
            out.warnings.push(format!("{}: {e}", path.display()));
            return out;
        }
    };
    out.lumo_desktop = file.lumo_desktop;
    let origin = match scope {
        Scope::User | Scope::Builtin => Origin::User,
        Scope::Project => Origin::Project,
    };
    for (name, entry) in file.mcp_servers.into_iter().chain(file.servers) {
        let problem = |e: String| format!("{}: MCP server `{name}`: {e}", path.display());
        let mut entry: Entry = match serde_json::from_value(entry) {
            Ok(e) => e,
            Err(e) => {
                out.warnings.push(problem(e.to_string()));
                continue;
            }
        };
        if entry.disabled {
            out.disabled.push(name);
            continue;
        }
        if !valid_name(&name) {
            out.warnings.push(problem(
                "names must be letters, digits, - or _ (without __)".into(),
            ));
            continue;
        }
        let tools = Tools {
            only: std::mem::take(&mut entry.tools),
            exclude: std::mem::take(&mut entry.exclude_tools),
            defer: entry.defer,
        };
        match server(entry, env) {
            Ok(transport) => out.servers.push(Server {
                display_name: name.clone(),
                name,
                origin: origin.clone(),
                source: path.to_path_buf(),
                transport,
                desktop: None,
                tools,
            }),
            Err(e) => out.warnings.push(problem(e)),
        }
    }
    out
}

fn server(e: Entry, env: &dyn Fn(&str) -> Option<String>) -> Result<Transport, String> {
    let x = |s: &str| expand(s, env);
    let map = |m: BTreeMap<String, String>| -> Result<BTreeMap<String, String>, String> {
        m.into_iter().map(|(k, v)| Ok((k, x(&v)?))).collect()
    };
    match (e.kind.as_deref(), e.command, e.url) {
        (Some("sse"), _, _) => Err(
            "the SSE transport isn't supported; use the server's streamable HTTP URL (often ending in /mcp)"
                .into(),
        ),
        (_, Some(command), None) => Ok(Transport::Stdio {
            command: x(&command)?,
            args: e.args.iter().map(|a| x(a)).collect::<Result<_, _>>()?,
            env: map(e.env)?,
            cwd: e.cwd.map(|c| x(&c).map(PathBuf::from)).transpose()?,
            secret_env: Vec::new(),
        }),
        (_, None, Some(url)) => Ok(Transport::Http {
            url: x(&url)?,
            headers: map(e.headers)?,
            auth: match e.oauth {
                Some(o) if o.redirect_port.is_some() && o.redirect_uri.is_some() => {
                    return Err("`oauth` has both `redirectPort` and `redirectUri`; give one".into());
                }
                Some(o) if o.redirect_uri.as_deref().is_some_and(|u| !app_url(u)) => {
                    return Err(
                        "`oauth.redirectUri` must be an app's URL, like proton-lumo://oauth/callback; \
                         for http://127.0.0.1 give `redirectPort`"
                            .into(),
                    );
                }
                Some(o) => Auth::Oauth {
                    scopes: o.scopes,
                    client_id: o.client_id,
                    resource: o.resource,
                    authorize_params: o.authorize_params,
                    redirect_port: o.redirect_port,
                    redirect_uri: o.redirect_uri,
                },
                None => Auth::Default,
            },
        }),
        (_, Some(_), Some(_)) => Err("has both `command` and `url`; give one".into()),
        (_, None, None) => Err("needs a `command` (a local server) or a `url` (a remote one)".into()),
    }
}

/// The scheme of an app's URL such as `proton-lumo://oauth/callback`: not one of the web's or
/// the file system's.
pub fn app_scheme(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    let valid = scheme.starts_with(|c: char| c.is_ascii_lowercase())
        && scheme
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+-.".contains(c));
    (valid && !rest.is_empty() && !matches!(scheme, "http" | "https" | "file")).then_some(scheme)
}

fn app_url(url: &str) -> bool {
    app_scheme(url).is_some()
}

/// `${secret:KEY}`: a secret in Lumo Code's keychain item [`secret_item`], filled in when the
/// server is started.
pub const SECRET: &str = "secret:";

/// The keychain item holding a server's secret `key`.
pub fn secret_item(server: &str, key: &str) -> String {
    format!("mcp-secret:{server}:{key}")
}

/// What a server's `${secret:KEY}` secrets may be released to (as Lumo Desktop's
/// `destination_fingerprint`): the URL and auth mode of a remote server, or the program,
/// arguments, environment and `cwd` of a local one, as its config writes them. A program or
/// folder that resolves against the project (`npx` finding a repo's own `node_modules`) can
/// still differ between projects. Headers aren't part of it: they say how the secret is sent,
/// not where.
pub fn destination(transport: &Transport) -> String {
    let canonical = match transport {
        Transport::Http { url, auth, .. } => {
            let mode = serde_json::to_value(auth)
                .ok()
                .and_then(|v| v.get("type")?.as_str().map(String::from))
                .unwrap_or_default();
            serde_json::json!(["http", url, mode])
        }
        Transport::Stdio {
            command,
            args,
            env,
            cwd,
            ..
        } => serde_json::json!(["stdio", command, args, env, cwd]),
    };
    lumo_tools::sha256_hex(canonical.to_string().as_bytes())
}

/// The `${secret:KEY}` placeholders in `s`.
pub fn secret_keys(s: &str) -> Vec<&str> {
    let mut keys = vec![];
    let mut rest = s;
    while let Some(i) = rest.find("${secret:") {
        let after = &rest[i + 2 + SECRET.len()..];
        let Some(end) = after.find('}') else { break };
        keys.push(&after[..end]);
        rest = &after[end + 1..];
    }
    keys
}

/// Replace `${VAR}` and `${VAR:-default}` from `env`. A variable that isn't set, with no
/// default, is an error: the server would start without what it needs. `${secret:KEY}` is left
/// for the connection to fill in.
pub fn expand(s: &str, env: &dyn Fn(&str) -> Option<String>) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("${") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[i..]);
            return Ok(out);
        };
        let inner = &after[..end];
        if inner.starts_with(SECRET) {
            out.push_str(&rest[i..i + 2 + end + 1]);
            rest = &after[end + 1..];
            continue;
        }
        let inner = inner.strip_prefix("env:").unwrap_or(inner);
        let (var, default) = match inner.split_once(":-") {
            Some((v, d)) => (v, Some(d)),
            None => (inner, None),
        };
        match env(var)
            .filter(|v| !v.is_empty())
            .or(default.map(String::from))
        {
            Some(v) => out.push_str(&v),
            None => return Err(format!("the environment variable {var} isn't set")),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// A server's settings as a stable hash, so cached tool lists are dropped when they change.
pub fn fingerprint(s: &Server) -> String {
    let v = serde_json::to_string(&(&s.name, &s.transport)).unwrap_or_default();
    lumo_tools::sha256_hex(v.as_bytes())[..16].to_string()
}

/// The config files, in the order they're read: the user's, then the project's.
pub fn files(root: &Path) -> Vec<(Scope, PathBuf)> {
    let home = crate::lumo_home();
    let mut files = vec![(Scope::User, home.join("mcp.json"))];
    if !crate::project_is_home(root, &home) {
        files.push((Scope::Project, root.join(".lumo/mcp.json")));
    }
    files.push((Scope::Project, root.join(".mcp.json")));
    files
}

type Map = serde_json::Map<String, serde_json::Value>;

/// Change a config file: `f` gets the file's object, created if the file is missing. A file
/// that isn't a JSON object is left alone, and the new one replaces the old whole.
fn edit<T>(path: &Path, f: impl FnOnce(&mut Map) -> T) -> std::io::Result<T> {
    use std::io::{Error, ErrorKind};
    let mut value: serde_json::Value = match std::fs::read(path) {
        Ok(raw) => serde_json::from_slice(&raw).map_err(|e| {
            Error::new(
                ErrorKind::InvalidData,
                format!("{} isn't valid JSON ({e}); fix it first", path.display()),
            )
        })?,
        Err(e) if e.kind() == ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(e),
    };
    let Some(object) = value.as_object_mut() else {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!("{} must be a JSON object", path.display()),
        ));
    };
    let out = f(object);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let mut text = serde_json::to_string_pretty(&value)?;
    text.push('\n');
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(out)
}

/// The map holding `name` (`mcpServers`, or VS Code's `servers`), if either does.
fn holder<'a>(object: &'a mut Map, name: &str) -> Option<&'a mut Map> {
    let key = ["mcpServers", "servers"]
        .into_iter()
        .find(|k| object.get(*k).and_then(|m| m.get(name)).is_some())?;
    object.get_mut(key)?.as_object_mut()
}

fn servers_map(object: &mut Map) -> &mut Map {
    let m = object
        .entry("mcpServers")
        .or_insert_with(|| serde_json::json!({}));
    if !m.is_object() {
        *m = serde_json::json!({});
    }
    m.as_object_mut().expect("just made an object")
}

/// Add server `name` to the config file at `path`, replacing one of the same name.
pub fn add(path: &Path, name: &str, entry: serde_json::Value) -> std::io::Result<()> {
    edit(path, |o| {
        if let Some(m) = holder(o, name) {
            m.remove(name);
        }
        servers_map(o).insert(name.to_string(), entry);
    })
}

/// Remove server `name` from the file; what it was, if it was there.
pub fn remove(path: &Path, name: &str) -> std::io::Result<Option<serde_json::Value>> {
    if entry(path, name).is_none() {
        return Ok(None);
    }
    edit(path, |o| holder(o, name).and_then(|m| m.remove(name)))
}

/// Turn server `name` off or on. Turning off a server the file doesn't have (one of Lumo
/// Desktop's) adds `{"disabled": true}` under its name; turning that on again removes it.
pub fn set_disabled(path: &Path, name: &str, disabled: bool) -> std::io::Result<()> {
    edit(path, |o| match holder(o, name) {
        Some(m) => {
            let Some(e) = m.get_mut(name) else {
                return;
            };
            let only_off = e.as_object().is_some_and(|e| e.len() == 1);
            match (disabled, only_off) {
                (false, true) if e.get("disabled").is_some() => {
                    m.remove(name);
                }
                _ => {
                    if let Some(e) = e.as_object_mut() {
                        if disabled {
                            e.insert("disabled".into(), true.into());
                        } else {
                            e.remove("disabled");
                        }
                    }
                }
            }
        }
        None if disabled => {
            servers_map(o).insert(name.to_string(), serde_json::json!({ "disabled": true }));
        }
        None => {}
    })
}

/// Server `name`'s entry in the file, as written.
pub fn entry(path: &Path, name: &str) -> Option<serde_json::Value> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    ["mcpServers", "servers"]
        .iter()
        .find_map(|k| v.get(k)?.get(name).cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_are_added_turned_off_and_on_and_removed() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("mcp.json");
        std::fs::write(
            &p,
            r#"{"lumoDesktop": true, "servers": {"docs": {"url": "https://docs/mcp"}}}"#,
        )
        .unwrap();
        add(
            &p,
            "linear",
            serde_json::json!({"url": "https://mcp.linear.app/mcp"}),
        )
        .unwrap();
        add(&p, "docs", serde_json::json!({"url": "https://docs2/mcp"})).unwrap();
        let read = |p: &Path| load_with(p, Scope::User, &env);
        let l = read(&p);
        let names: Vec<_> = l.servers.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["docs", "linear"], "docs moved, not doubled");
        assert_eq!(l.lumo_desktop, Some(true), "the rest is kept");

        set_disabled(&p, "linear", true).unwrap();
        set_disabled(&p, "slack", true).unwrap();
        let l = read(&p);
        assert_eq!(l.disabled, ["linear", "slack"]);
        set_disabled(&p, "slack", false).unwrap();
        set_disabled(&p, "linear", false).unwrap();
        assert!(entry(&p, "slack").is_none(), "a bare off switch goes");
        assert_eq!(read(&p).servers.len(), 2);

        assert!(remove(&p, "linear").unwrap().is_some());
        assert!(remove(&p, "linear").unwrap().is_none());

        std::fs::write(&p, "{oops").unwrap();
        assert!(add(&p, "x", serde_json::json!({})).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{oops", "left alone");
    }

    #[test]
    fn secrets_are_left_for_the_connection() {
        assert_eq!(
            expand("Bearer ${secret:token} ${TOKEN}", &env).unwrap(),
            "Bearer ${secret:token} t0k"
        );
        assert_eq!(secret_keys("${secret:a}-${secret:b}"), ["a", "b"]);
    }

    #[test]
    fn one_bad_server_leaves_the_others_and_scopes_can_be_spaced() {
        let v = serde_json::json!({"mcpServers": {
            "atlassian": {"url": "https://mcp.atlassian.com/v2/mcp",
                          "oauth": {"scopes": "read:jira-work  offline_access"}},
            "broken": {"url": 7},
            "docs": {"url": "http://localhost:1933/mcp"}
        }});
        let l = parse(v, Path::new("mcp.json"), Scope::User, &env);
        let names: Vec<_> = l.servers.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["atlassian", "docs"]);
        assert!(
            matches!(&l.servers[0].transport, Transport::Http { auth: Auth::Oauth { scopes, .. }, .. }
                if scopes == &["read:jira-work", "offline_access"])
        );
        assert_eq!(l.warnings.len(), 1);
        assert!(
            l.warnings[0].contains("MCP server `broken`"),
            "{:?}",
            l.warnings
        );
    }

    fn env(k: &str) -> Option<String> {
        match k {
            "TOKEN" => Some("t0k".into()),
            "HOST" => Some("mcp.example.com".into()),
            _ => None,
        }
    }

    #[test]
    fn expands_variables_and_defaults() {
        assert_eq!(expand("a ${TOKEN} b", &env).unwrap(), "a t0k b");
        assert_eq!(expand("${env:TOKEN}", &env).unwrap(), "t0k");
        assert_eq!(expand("${NOPE:-x}", &env).unwrap(), "x");
        assert!(expand("${NOPE}", &env).unwrap_err().contains("NOPE"));
        assert_eq!(expand("no vars", &env).unwrap(), "no vars");
        assert_eq!(expand("$HOME ${", &env).unwrap(), "$HOME ${");
    }

    #[test]
    fn reads_the_common_layout() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("mcp.json");
        std::fs::write(
            &p,
            r#"{ "mcpServers": {
                "github": { "command": "npx", "args": ["-y", "gh"], "env": { "GITHUB_TOKEN": "${TOKEN}" },
                            "tools": ["list_*", "get_*"], "excludeTools": ["get_secret*"], "defer": true },
                "linear": { "url": "https://${HOST}/mcp", "headers": { "X-Key": "${TOKEN}" } },
                "off": { "command": "x", "disabled": true },
                "bad name": { "command": "x" },
                "old": { "type": "sse", "url": "https://x/sse" },
                "missing": { "command": "x", "env": { "A": "${NOPE}" } }
              },
              "servers": { "docs": { "type": "http", "url": "https://docs/mcp", "oauth": { "scopes": ["read"] } } },
              "lumoDesktop": false }"#,
        )
        .unwrap();
        let l = load_with(&p, Scope::User, &env);
        let names: Vec<_> = l.servers.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["github", "linear", "docs"]);
        assert_eq!(l.lumo_desktop, Some(false));
        assert_eq!(l.warnings.len(), 3, "{:?}", l.warnings);
        assert!(l.warnings.iter().any(|w| w.contains("SSE")));
        assert!(l.warnings.iter().any(|w| w.contains("NOPE")));
        let gh = &l.servers[0].tools;
        assert_eq!(gh.defer, Some(true));
        assert!(gh.allows("list_issues") && gh.allows("get_issue"));
        assert!(!gh.allows("create_issue") && !gh.allows("get_secret_key"));
        assert_eq!(l.servers[1].tools, Tools::default());
        assert!(l.servers[1].tools.allows("anything"));
        match &l.servers[0].transport {
            Transport::Stdio { env, args, .. } => {
                assert_eq!(env["GITHUB_TOKEN"], "t0k");
                assert_eq!(args, &["-y", "gh"]);
            }
            t => panic!("{t:?}"),
        }
        match &l.servers[1].transport {
            Transport::Http { url, headers, .. } => {
                assert_eq!(url, "https://mcp.example.com/mcp");
                assert_eq!(headers["X-Key"], "t0k");
            }
            t => panic!("{t:?}"),
        }
        assert!(matches!(
            &l.servers[2].transport,
            Transport::Http { auth: Auth::Oauth { scopes, .. }, .. } if scopes == &["read"]
        ));
    }

    #[test]
    fn names_are_made_safe() {
        assert_eq!(clean_name("Google Drive"), "Google-Drive");
        assert_eq!(clean_name("a__b"), "a_b");
        assert!(valid_name("chrome-devtools") && !valid_name("a__b") && !valid_name(""));
    }
}
