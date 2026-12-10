//! Setting MCP servers up: `lumo mcp add`, `remove`, `enable` and `disable`, and `/mcp` in the
//! UI. A server is one of the connectors in `lumo_connectors`' catalog, or one of the user's
//! own given by URL or command. Adding one writes it to `mcp.json`, keeps what's secret in the
//! keychain (as `${secret:KEY}` in the file), connects, and signs in in the browser if the
//! server asks.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lumo_connectors::{CatalogEntry, ConnectorCategory, McpAuth, McpSetup};
use lumo_core::context::Scope;
use lumo_core::mcp::{Auth, Origin, Server, Transport};
use lumo_mcp::{ConnectError, Connection, Options};
use lumo_tui::connectors::{Action, Connectors, Field, Health, Pending, Preset, Row, Say};
use serde_json::{Value, json};

/// The preset for a server of the user's own.
pub const CUSTOM: &str = "custom";

fn category(c: ConnectorCategory) -> &'static str {
    match c {
        ConnectorCategory::Communication => "Communication",
        ConnectorCategory::Productivity => "Work",
        ConnectorCategory::Developer => "Developer tools",
        ConnectorCategory::Storage => "Files",
        ConnectorCategory::Design => "Design",
        ConnectorCategory::Meetings => "Meetings",
        ConnectorCategory::Platform => "Other",
    }
}

fn field(key: &str, label: &str, hint: &str) -> Field {
    Field {
        key: key.into(),
        label: label.into(),
        hint: hint.into(),
        ..Default::default()
    }
}

fn scope_field() -> Field {
    Field {
        choices: vec![
            ("user".into(), "all your projects (~/.lumo/mcp.json)".into()),
            (
                "project".into(),
                "this project only (.lumo/mcp.json)".into(),
            ),
        ],
        ..field("scope", "Use it in", "")
    }
}

fn fields(setup: &McpSetup) -> Vec<Field> {
    let mut out = vec![];
    match setup {
        McpSetup::Http { regions, auth, .. } => {
            if !regions.is_empty() {
                out.push(Field {
                    choices: (regions.iter())
                        .map(|(u, l)| (u.to_string(), l.to_string()))
                        .collect(),
                    ..field("url", "Region", "")
                });
            }
            if let McpAuth::Header { label, hint, .. } = auth {
                out.push(Field {
                    secret: true,
                    ..field("token", label, hint)
                });
            }
        }
        McpSetup::Stdio { inputs, .. } => {
            for i in *inputs {
                out.push(Field {
                    secret: i.secret,
                    default: i.default.unwrap_or_default().into(),
                    choices: (i.choices.iter())
                        .map(|c| (c.to_string(), c.to_string()))
                        .collect(),
                    ..field(i.env, i.label, i.hint)
                });
            }
        }
    }
    out.push(scope_field());
    out
}

fn custom_fields() -> Vec<Field> {
    vec![
        field(
            "target",
            "URL or command",
            "a remote server's URL (often ending in /mcp), or the command that starts a local \
             one, e.g. npx -y @modelcontextprotocol/server-memory",
        ),
        Field {
            optional: true,
            ..field(
                "name",
                "Name",
                "letters, digits, - and _; made from the URL or command if empty",
            )
        },
        Field {
            optional: true,
            ..field(
                "env",
                "Environment",
                "for a local server: KEY=value, separated by spaces; values of keys like \
                 *_TOKEN, *_KEY or *PASSWORD* are kept in the keychain",
            )
        },
        Field {
            optional: true,
            secret: true,
            ..field(
                "token",
                "Token",
                "for a remote server that takes one, sent as `Authorization: Bearer …`; leave \
                 empty to sign in in the browser if it asks",
            )
        },
        scope_field(),
    ]
}

/// What can be added: the catalog's connectors by category, then a server of the user's own.
pub fn presets(root: &Path) -> Vec<Preset> {
    let have = configured_names(root);
    let mut out: Vec<Preset> = lumo_connectors::mcp_catalog()
        .map(|(e, setup)| Preset {
            id: e.id.into(),
            name: e.name.into(),
            description: e.description.into(),
            category: category(e.category).into(),
            requires: e.requires.into(),
            added: have.contains(&e.server_name()),
            fields: fields(setup),
        })
        .collect();
    let order = |c: &str| {
        [
            "Communication",
            "Work",
            "Developer tools",
            "Files",
            "Design",
        ]
        .iter()
        .position(|o| *o == c)
        .unwrap_or(9)
    };
    out.sort_by_key(|p| order(&p.category));
    out.push(Preset {
        id: CUSTOM.into(),
        name: "Another server".into(),
        description: "any MCP server, by its URL or the command that starts it".into(),
        category: "Your own".into(),
        fields: custom_fields(),
        ..Default::default()
    });
    out
}

fn configured_names(root: &Path) -> Vec<String> {
    let cx = lumo_core::context::discover(root);
    let (servers, _) = crate::mcp::servers(&cx, crate::mcp::user_id().as_deref());
    servers.into_iter().map(|s| s.name).collect()
}

/// A server to add.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub name: String,
    pub display_name: String,
    /// Its entry in `mcp.json`.
    pub entry: Value,
    /// `(key, value)` for the keychain, as `${secret:key}` in the entry.
    pub secrets: Vec<(String, String)>,
    pub project: bool,
    pub proton_mail: bool,
    /// From the catalog, rather than given by URL or command.
    pub catalog: bool,
}

fn value<'a>(values: &'a BTreeMap<String, String>, f: &'a Field) -> &'a str {
    let v = values.get(&f.key).map(|v| v.trim()).unwrap_or("");
    match (v, f.choices.first()) {
        ("", Some((first, _))) if f.default.is_empty() => first,
        ("", _) => &f.default,
        (v, _) => v,
    }
}

/// Check what was filled in against `fields`: every required one is there, choices are among
/// the choices.
fn filled(
    fields: &[Field],
    values: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for f in fields {
        let v = value(values, f);
        if v.is_empty() && !f.optional {
            return Err(format!("{} is needed", f.label));
        }
        if !f.choices.is_empty() && !f.choices.iter().any(|(c, _)| c == v) {
            let all: Vec<&str> = f.choices.iter().map(|(c, _)| c.as_str()).collect();
            return Err(format!("{} must be one of {}", f.label, all.join(", ")));
        }
        out.insert(f.key.clone(), v.to_string());
    }
    Ok(out)
}

/// Work out what to add for preset `id` with `values` filled in.
pub fn plan(id: &str, values: &BTreeMap<String, String>) -> Result<Plan, String> {
    if id == CUSTOM {
        return custom_plan(&filled(&custom_fields(), values)?, values);
    }
    let missing = || format!("no connector `{id}`; `lumo mcp add` lists them");
    let entry = lumo_connectors::catalog_item(id).ok_or_else(missing)?;
    let setup = entry.mcp.as_ref().ok_or_else(missing)?;
    let v = filled(&fields(setup), values)?;
    let (config, secrets) = preset_entry(setup, &v);
    Ok(Plan {
        name: entry.server_name(),
        display_name: entry.name.into(),
        entry: config,
        secrets,
        project: v["scope"] == "project",
        proton_mail: entry.id == "proton_mail",
        catalog: true,
    })
}

fn preset_entry(setup: &McpSetup, v: &BTreeMap<String, String>) -> (Value, Vec<(String, String)>) {
    match setup {
        McpSetup::Http { url, auth, .. } => {
            let url = v.get("url").map_or(*url, String::as_str);
            let mut e = json!({ "url": url });
            let mut secrets = vec![];
            match auth {
                McpAuth::None => {}
                McpAuth::Oauth {
                    client_id,
                    scopes,
                    resource,
                    redirect_port,
                    redirect_uri,
                    authorize_params,
                } => {
                    let mut o = serde_json::Map::new();
                    if let Some(c) = client_id {
                        o.insert("clientId".into(), json!(c));
                    }
                    if !scopes.is_empty() {
                        o.insert("scopes".into(), json!(scopes));
                    }
                    if let Some(r) = resource {
                        o.insert("resource".into(), json!(r));
                    }
                    if let Some(p) = redirect_port {
                        o.insert("redirectPort".into(), json!(p));
                    }
                    if let Some(u) = redirect_uri {
                        o.insert("redirectUri".into(), json!(u));
                    }
                    if !authorize_params.is_empty() {
                        let p: serde_json::Map<String, Value> = (authorize_params.iter())
                            .map(|(k, v)| (k.to_string(), json!(v)))
                            .collect();
                        o.insert("authorizeParams".into(), Value::Object(p));
                    }
                    if !o.is_empty() {
                        e["oauth"] = Value::Object(o);
                    }
                }
                McpAuth::Header { header, prefix, .. } => {
                    e["headers"] = json!({ *header: format!("{prefix}${{secret:token}}") });
                    secrets.push(("token".into(), v["token"].clone()));
                }
            }
            (e, secrets)
        }
        McpSetup::Stdio {
            command,
            args,
            inputs,
        } => {
            let mut env = serde_json::Map::new();
            let mut secrets = vec![];
            for i in *inputs {
                let value = v[i.env].clone();
                if i.secret {
                    env.insert(i.env.into(), json!(format!("${{secret:{}}}", i.env)));
                    secrets.push((i.env.to_string(), value));
                } else {
                    env.insert(i.env.into(), json!(value));
                }
            }
            let mut e = json!({ "command": command, "args": args });
            if !env.is_empty() {
                e["env"] = Value::Object(env);
            }
            (e, secrets)
        }
    }
}

/// Whether an environment variable or header holds something secret.
fn looks_secret(key: &str) -> bool {
    let k = key.to_ascii_uppercase();
    [
        "TOKEN",
        "SECRET",
        "PASSWORD",
        "PASSWD",
        "KEY",
        "AUTHORIZATION",
        "PAT",
        "CREDENTIAL",
    ]
    .iter()
    .any(|w| k.contains(w))
}

/// Split a command line into words, with `'…'` and `"…"` quoting.
pub fn words(s: &str) -> Result<Vec<String>, String> {
    let mut out = vec![];
    let mut word: Option<String> = None;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => out.extend(word.take()),
            '\'' | '"' => {
                let w = word.get_or_insert_with(String::new);
                loop {
                    match chars.next() {
                        Some(q) if q == c => break,
                        Some('\\') if c == '"' => w.extend(chars.next()),
                        Some(x) => w.push(x),
                        None => return Err("a quote isn't closed".into()),
                    }
                }
            }
            '\\' => word.get_or_insert_with(String::new).extend(chars.next()),
            c => word.get_or_insert_with(String::new).push(c),
        }
    }
    out.extend(word);
    Ok(out)
}

/// A name for a server from its URL or command: `mcp.linear.app` is `linear`,
/// `npx -y @modelcontextprotocol/server-github` is `github`.
fn name_for(target: &str, command: Option<&[String]>) -> String {
    let base = match command {
        Some(words) => words
            .iter()
            .rev()
            .find(|w| !w.starts_with('-'))
            .map(|w| {
                let w = w.rsplit('/').next().unwrap_or(w);
                let w = w.split('@').next().unwrap_or(w);
                w.trim_end_matches(".js")
                    .trim_end_matches(".py")
                    .trim_start_matches("server-")
                    .trim_start_matches("mcp-server-")
                    .trim_start_matches("mcp-")
                    .trim_end_matches("-mcp-server")
                    .trim_end_matches("-mcp")
                    .to_string()
            })
            .unwrap_or_default(),
        None => {
            let host = url::Url::parse(target)
                .ok()
                .and_then(|u| u.host_str().map(String::from))
                .unwrap_or_default();
            let parts: Vec<&str> = host.split('.').filter(|p| !p.is_empty()).collect();
            let skip = ["mcp", "api", "www", "app"];
            match parts.len() {
                0 => String::new(),
                1 => parts[0].to_string(),
                n => (parts[..n - 1].iter().rev())
                    .find(|p| !skip.contains(p))
                    .unwrap_or(&parts[n - 2])
                    .to_string(),
            }
        }
    };
    let n = lumo_core::mcp::clean_name(&base.to_ascii_lowercase());
    if n.is_empty() { "server".into() } else { n }
}

fn custom_plan(
    v: &BTreeMap<String, String>,
    raw: &BTreeMap<String, String>,
) -> Result<Plan, String> {
    let target = v["target"].as_str();
    let remote = target.starts_with("https://") || target.starts_with("http://");
    let command = if remote { None } else { Some(words(target)?) };
    let name = match v["name"].as_str() {
        "" => name_for(target, command.as_deref()),
        n if lumo_core::mcp::valid_name(n) => n.to_string(),
        n => {
            return Err(format!(
                "`{n}` can't be a name: use letters, digits, - and _"
            ));
        }
    };
    let mut secrets = vec![];
    let entry = match command {
        None => {
            url::Url::parse(target).map_err(|e| format!("`{target}` isn't a URL: {e}"))?;
            let mut headers = serde_json::Map::new();
            for (k, val) in header_pairs(raw.get("headers").map_or("", |s| s))? {
                if looks_secret(&k) && !val.contains("${") {
                    let key = lumo_core::mcp::clean_name(&k).to_ascii_lowercase();
                    headers.insert(k, json!(format!("${{secret:{key}}}")));
                    secrets.push((key, val));
                } else {
                    headers.insert(k, json!(val));
                }
            }
            if !v["token"].is_empty() {
                headers.insert("Authorization".into(), json!("Bearer ${secret:token}"));
                secrets.push(("token".into(), v["token"].clone()));
            }
            let mut e = json!({ "url": target });
            if !headers.is_empty() {
                e["headers"] = Value::Object(headers);
            }
            e
        }
        Some(words) => {
            let (command, args) = words.split_first().ok_or("the command is empty")?;
            let mut env = serde_json::Map::new();
            for pair in self::words(&v["env"].replace(',', " "))? {
                let (k, val) = pair
                    .split_once('=')
                    .ok_or_else(|| format!("`{pair}` in the environment isn't KEY=value"))?;
                if looks_secret(k) && !val.contains("${") {
                    env.insert(k.into(), json!(format!("${{secret:{k}}}")));
                    secrets.push((k.to_string(), val.to_string()));
                } else {
                    env.insert(k.into(), json!(val));
                }
            }
            let mut e = json!({ "command": command, "args": args });
            if !env.is_empty() {
                e["env"] = Value::Object(env);
            }
            e
        }
    };
    Ok(Plan {
        display_name: name.clone(),
        name,
        entry,
        secrets,
        project: v["scope"] == "project",
        proton_mail: false,
        catalog: false,
    })
}

/// `Name: value` headers, one per line.
fn header_pairs(s: &str) -> Result<Vec<(String, String)>, String> {
    s.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            l.split_once(':')
                .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                .ok_or_else(|| format!("`{l}` isn't a header (Name: value)"))
        })
        .collect()
}

fn config_path(root: &Path, project: bool) -> PathBuf {
    match project {
        true => root.join(".lumo/mcp.json"),
        false => lumo_core::lumo_home().join("mcp.json"),
    }
}

fn options(root: &Path) -> Options {
    Options::new(
        root.to_path_buf(),
        lumo_core::lumo_home(),
        crate::mcp::secrets(),
    )
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// Sign in to `server` in the browser, telling `say` where.
async fn sign_in(server: &Server, say: &Say, browser: bool) -> Result<(), String> {
    let say2 = say.clone();
    let shown = server.display_name.clone();
    lumo_mcp::oauth::login(
        server,
        crate::mcp::secrets(),
        &crate::app_links::claim,
        move |url| {
            if browser && crate::account::open_browser(url) {
                say2(format!(
                    "Signing in to {shown} in your browser… If it didn't open, go to:\n{url}"
                ));
            } else {
                say2(format!("Open this link to sign in to {shown}:\n{url}"));
            }
        },
    )
    .await
}

/// Connect to `server`, signing in first if it asks and `sign_in` allows; what to tell the
/// user.
async fn connect(root: &Path, server: Server, say: &Say, browser: bool) -> Result<String, String> {
    let shown = server.display_name.clone();
    let remote = matches!(server.transport, Transport::Http { .. });
    let c = Connection::new(server.clone(), Arc::new(options(root)));
    say(format!("Connecting to {shown}…"));
    let result = match c.connect().await {
        Err(ConnectError::NeedsLogin(_)) if remote => {
            sign_in(&server, say, browser).await?;
            say(format!("Signed in. Connecting to {shown}…"));
            c.connect().await
        }
        r => r,
    };
    let out = match result {
        Ok(()) => {
            let n = c.listing().map_or(0, |l| l.tools.len());
            Ok(format!("Connected to {shown}: {n} tool{}.", plural(n)))
        }
        Err(e) => Err(format!("{shown} doesn't work yet: {e}")),
    };
    c.disconnect().await;
    out
}

/// Add the server `plan` describes, then connect to it.
pub async fn apply(
    root: &Path,
    plan: Plan,
    say: Say,
    browser: bool,
    usage: &lumo_telemetry::Telemetry,
) -> Result<String, String> {
    if plan.proton_mail {
        let vars: BTreeMap<String, String> = plan
            .entry
            .get("env")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
            .chain(plan.secrets.iter().cloned())
            .collect();
        let config = crate::proton_mail::Config::from_vars(|k| vars.get(k).cloned())?;
        say("Checking Proton Mail Bridge…".into());
        crate::proton_mail::check(&config)
            .await
            .map_err(|e| format!("Bridge didn't take these settings: {e}"))?;
    }
    let path = config_path(root, plan.project);
    let trusted_before = !path.exists() || lumo_core::trust::is_trusted(&path);
    let scope = if plan.project {
        Scope::Project
    } else {
        Scope::User
    };
    let loaded = lumo_core::mcp::parse(
        json!({ "mcpServers": { &plan.name: plan.entry.clone() } }),
        &path,
        scope,
        &|k| std::env::var(k).ok(),
    );
    // Secrets are bound to the destination they're saved for. What the entry being replaced
    // used goes first; if it can't, the config stays as it was.
    let stale = lumo_core::mcp::entry(&path, &plan.name)
        .map(|e| entry_secret_keys(&e))
        .unwrap_or_default();
    let secrets = crate::mcp::secrets();
    match loaded.servers.first() {
        Some(server) => lumo_mcp::bound::save(&*secrets, server, &stale, &plan.secrets),
        // Settings that don't load have no destination to bind to.
        None => lumo_mcp::bound::forget(&*secrets, &plan.name, &stale),
    }
    .map_err(|e| {
        format!(
            "couldn't save {}'s secrets, so its settings weren't changed: {e}",
            plan.name
        )
    })?;
    lumo_core::mcp::add(&path, &plan.name, plan.entry.clone()).map_err(|e| e.to_string())?;
    let mut extra = String::new();
    if plan.project {
        if trusted_before {
            lumo_core::trust::trust(&path).map_err(|e| e.to_string())?;
        } else {
            extra = format!(
                " {} has other changes you haven't trusted, so it's off until you review it and \
                 run `lumo trust`.",
                path.display()
            );
        }
    }
    let saved = format!("Saved {} to {}.", plan.display_name, path.display());
    let added = |connected: bool| {
        usage.send(lumo_telemetry::Event::ConnectorAdded(
            lumo_telemetry::ConnectorAdded {
                kind: if plan.catalog { "catalog" } else { "custom" },
                transport: if plan.entry.get("url").is_some() {
                    "http"
                } else {
                    "stdio"
                },
                scope: if plan.project { "project" } else { "user" },
                connected,
            },
        ));
    };
    let Some(server) = loaded.servers.into_iter().next() else {
        added(false);
        let unsaved = if plan.secrets.is_empty() {
            ""
        } else {
            " Its secrets weren't kept, as they're tied to where it connects: add it again once \
             that's fixed."
        };
        return Ok(format!(
            "{} doesn't work yet: {}. {saved}{unsaved}{extra}",
            plan.display_name,
            loaded.warnings.join("; ")
        ));
    };
    let connected = connect(root, server, &say, browser).await;
    added(connected.is_ok());
    match connected {
        Ok(m) => Ok(format!("{m} {saved}{extra}")),
        Err(e) => Ok(format!("{e}. {saved}{extra}")),
    }
}

// ---------------------------------------------------------------- what's set up

/// A server, wherever it's set up, or turned off.
struct Found {
    server: Option<Server>,
    /// The file that has it, if it's the user's or the project's.
    file: Option<PathBuf>,
    off: bool,
}

/// The config files `/mcp` can change: the user's, and the project's if trusted.
fn files(root: &Path) -> Vec<(Scope, PathBuf)> {
    lumo_core::mcp::files(root)
        .into_iter()
        .filter(|(s, p)| {
            p.is_file() && (*s == Scope::User || lumo_core::trust::is_trusted_in(root, p))
        })
        .collect()
}

fn find(root: &Path, name: &str) -> Result<Found, String> {
    let cx = lumo_core::context::discover(root);
    let uid = crate::mcp::user_id();
    let (servers, _) = crate::mcp::servers(&cx, uid.as_deref());
    if crate::mcp::desktop_waiting(&cx, uid.as_deref())
        .iter()
        .any(|s| s.name == name)
    {
        return Ok(Found {
            server: None,
            file: None,
            off: true,
        });
    }
    if let Some(s) = servers.into_iter().find(|s| s.name == name) {
        let file = (s.origin != Origin::Desktop).then(|| s.source.clone());
        return Ok(Found {
            server: Some(s),
            file,
            off: false,
        });
    }
    for (scope, path) in files(root) {
        if lumo_core::mcp::load(&path, scope)
            .disabled
            .iter()
            .any(|d| d == name)
        {
            return Ok(Found {
                server: None,
                file: Some(path),
                off: true,
            });
        }
    }
    for (_, path) in files(root) {
        if let Some(entry) = lumo_core::mcp::entry(&path, name) {
            return Ok(Found {
                server: None,
                off: entry.get("disabled").and_then(Value::as_bool) == Some(true),
                file: Some(path),
            });
        }
    }
    Err(format!("no MCP server `{name}`; `lumo mcp` lists them"))
}

/// The names of the servers in config file `path`.
fn names_in(path: &Path) -> Vec<String> {
    let v: Value = std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    (v.get("mcpServers").or_else(|| v.get("servers")))
        .and_then(Value::as_object)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

fn target_of(entry: &Value) -> String {
    (entry.get("url").and_then(Value::as_str))
        .or_else(|| entry.get("command").and_then(Value::as_str))
        .unwrap_or("")
        .to_string()
}

fn describe(t: &Transport) -> String {
    match t {
        Transport::Stdio { command, args, .. } => std::iter::once(command.as_str())
            .chain(args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" "),
        Transport::Http { url, .. } => url.clone(),
    }
}

fn can_sign_in(s: &Server) -> bool {
    matches!(
        &s.transport,
        Transport::Http {
            auth: Auth::Default | Auth::Oauth { .. },
            ..
        }
    )
}

/// The configured servers, each connected to see whether it works, then the ones turned off.
pub async fn rows(root: &Path) -> Vec<Row> {
    let cx = lumo_core::context::discover(root);
    let (servers, warnings) = crate::mcp::servers(&cx, crate::mcp::user_id().as_deref());
    let opts = Arc::new(options(root));
    let secrets = crate::mcp::secrets();
    let checks = servers.into_iter().map(|s| {
        let c = Connection::new(s.clone(), opts.clone());
        let secrets = secrets.clone();
        async move {
            let health = match c.connect().await {
                Ok(()) => Health::Connected {
                    tools: c.listing().map_or(0, |l| l.tools.len()),
                },
                Err(ConnectError::NeedsLogin(m)) => Health::NeedsSignIn(m),
                Err(ConnectError::Failed(m)) => Health::Failed(m),
            };
            c.disconnect().await;
            Row {
                name: s.name.clone(),
                display_name: s.display_name.clone(),
                origin: s.origin.label().into(),
                target: describe(&s.transport),
                health,
                can_sign_in: can_sign_in(&s),
                signed_in: lumo_mcp::oauth::signed_in(&s, &*secrets),
                removable: s.origin != Origin::Desktop,
            }
        }
    });
    let mut rows = futures::future::join_all(checks).await;
    for s in crate::mcp::desktop_waiting(&cx, crate::mcp::user_id().as_deref()) {
        rows.push(Row {
            name: s.name.clone(),
            display_name: s.display_name.clone(),
            origin: s.origin.label().into(),
            target: describe(&s.transport),
            health: Health::Off,
            can_sign_in: false,
            signed_in: false,
            removable: false,
        });
    }
    for (scope, path) in files(root) {
        for name in lumo_core::mcp::load(&path, scope).disabled {
            if rows.iter().any(|r| r.name == name) {
                continue;
            }
            let target = target_of(&lumo_core::mcp::entry(&path, &name).unwrap_or_default());
            rows.push(Row {
                display_name: name.clone(),
                origin: if target.is_empty() {
                    Origin::Desktop.label().into()
                } else {
                    scope.label().into()
                },
                removable: !target.is_empty(),
                name,
                target,
                health: Health::Off,
                can_sign_in: false,
                signed_in: false,
            });
        }
        for name in names_in(&path) {
            if rows.iter().any(|r| r.name == name) {
                continue;
            }
            let quoted = format!("`{name}`");
            let why = (warnings.iter().chain(&cx.warnings))
                .find(|w| w.contains(&quoted))
                .map_or("its settings are wrong", |w| {
                    w.split_once(&format!("{quoted}: "))
                        .map_or(w, |(_, why)| why)
                });
            rows.push(Row {
                display_name: name.clone(),
                origin: scope.label().into(),
                target: target_of(&lumo_core::mcp::entry(&path, &name).unwrap_or_default()),
                health: Health::Failed(why.to_string()),
                can_sign_in: false,
                signed_in: false,
                removable: true,
                name,
            });
        }
    }
    rows
}

/// The `${secret:KEY}` keys an `mcp.json` entry uses.
fn entry_secret_keys(entry: &Value) -> Vec<String> {
    ["env", "headers"]
        .iter()
        .filter_map(|k| entry.get(k)?.as_object())
        .flat_map(|m| m.values())
        .filter_map(Value::as_str)
        .flat_map(lumo_core::mcp::secret_keys)
        .map(String::from)
        .collect()
}

/// Remove server `name`, with its secrets and sign-in.
pub fn remove(
    root: &Path,
    name: &str,
    usage: &lumo_telemetry::Telemetry,
) -> Result<String, String> {
    let found = find(root, name)?;
    let Some(path) = found.file else {
        return Err(format!(
            "`{name}` is set up in Lumo Desktop, so remove it there; turning it off here \
             (`lumo mcp disable {name}`) hides it from Lumo Code"
        ));
    };
    // Secrets first, and stop if one stays: removing the entry would forget which keys it used,
    // and the next server added under this name would inherit what's left.
    let secrets = crate::mcp::secrets();
    let entry = lumo_core::mcp::entry(&path, name).unwrap_or_default();
    lumo_mcp::bound::forget(&*secrets, name, &entry_secret_keys(&entry))
        .map_err(|e| format!("couldn't delete {name}'s secrets, so it's still set up: {e}"))?;
    if let Some(s) = &found.server {
        let _ = lumo_mcp::oauth::logout(s, &*secrets);
    }
    let was_trusted = lumo_core::trust::is_trusted(&path);
    lumo_core::mcp::remove(&path, name).map_err(|e| e.to_string())?;
    if was_trusted {
        let _ = lumo_core::trust::trust(&path);
    }
    usage.send(lumo_telemetry::Event::ConnectorRemoved(removed(
        name, &entry, &path,
    )));
    Ok(format!("Removed {name} from {}.", path.display()))
}

/// What `connector-removed` says about a server: the same as `connector-added` did, as far as
/// its saved entry tells. A server named like a catalog connector counts as one.
fn removed(name: &str, entry: &Value, path: &Path) -> lumo_telemetry::ConnectorRemoved {
    let catalog =
        (lumo_connectors::catalog().iter()).any(|c| c.mcp.is_some() && c.server_name() == name);
    lumo_telemetry::ConnectorRemoved {
        kind: if catalog { "catalog" } else { "custom" },
        transport: if entry.get("url").is_some() {
            "http"
        } else {
            "stdio"
        },
        scope: if path == lumo_core::lumo_home().join("mcp.json") {
            "user"
        } else {
            "project"
        },
    }
}

/// Turn server `name` on or off. Lumo Desktop's are turned off in the user's file.
pub fn set_enabled(root: &Path, name: &str, on: bool) -> Result<String, String> {
    let cx = lumo_core::context::discover(root);
    let waiting = crate::mcp::desktop_waiting(&cx, crate::mcp::user_id().as_deref());
    if let Some(s) = waiting.iter().find(|s| s.name == name) {
        if !on {
            return Ok(format!("{name} is off already."));
        }
        crate::mcp::approve_desktop(s).map_err(|e| format!("{e:#}"))?;
        return Ok(format!(
            "Turned {name} on: Lumo Code uses Lumo Desktop's server, which {}. Pointing it \
             elsewhere in Lumo Desktop asks again.",
            crate::mcp::desktop_summary(s)
        ));
    }
    let found = find(root, name)?;
    if found.off != on {
        return Ok(format!(
            "{name} is {} already.",
            if on { "on" } else { "off" }
        ));
    }
    let path = found
        .file
        .unwrap_or_else(|| lumo_core::lumo_home().join("mcp.json"));
    let was_trusted = lumo_core::trust::is_trusted(&path);
    lumo_core::mcp::set_disabled(&path, name, !on).map_err(|e| e.to_string())?;
    if was_trusted {
        let _ = lumo_core::trust::trust(&path);
    }
    Ok(format!("Turned {name} {}.", if on { "on" } else { "off" }))
}

async fn act(
    root: &Path,
    action: Action,
    say: Say,
    browser: bool,
    usage: &lumo_telemetry::Telemetry,
) -> Result<String, String> {
    match action {
        Action::Add { preset, values } => {
            apply(root, plan(&preset, &values)?, say, browser, usage).await
        }
        Action::SignIn(name) => {
            let server = find(root, &name)?.server.ok_or(format!("{name} is off"))?;
            sign_in(&server, &say, browser).await?;
            connect(root, server, &say, browser).await
        }
        Action::SignOut(name) => {
            let server = find(root, &name)?.server.ok_or(format!("{name} is off"))?;
            match lumo_mcp::oauth::logout(&server, &*crate::mcp::secrets())? {
                true => Ok(format!("Signed out of {}.", server.display_name)),
                false => Ok(format!("Wasn't signed in to {}.", server.display_name)),
            }
        }
        Action::SetEnabled(name, on) => set_enabled(root, &name, on),
        Action::Remove(name) => remove(root, &name, usage),
    }
}

/// `/mcp` in the UI.
pub struct UiConnectors {
    pub root: PathBuf,
    pub usage: lumo_telemetry::Telemetry,
}

impl Connectors for UiConnectors {
    fn presets(&self) -> Vec<Preset> {
        presets(&self.root)
    }

    fn rows(&self) -> Pending<Vec<Row>> {
        let root = self.root.clone();
        Box::pin(async move { rows(&root).await })
    }

    fn act(&self, action: Action, say: Say) -> Pending<Result<String, String>> {
        let (root, usage) = (self.root.clone(), self.usage.clone());
        Box::pin(async move { act(&root, action, say, true, &usage).await })
    }
}

/// The catalog entry for `id` or its server name (`proton-mail` as well as `proton_mail`).
pub fn catalog_entry(id: &str) -> Option<&'static CatalogEntry> {
    lumo_connectors::mcp_catalog()
        .map(|(e, _)| e)
        .find(|e| e.id == id || e.server_name() == id)
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_entrys_secret_keys_are_what_removing_or_replacing_it_deletes() {
        let entry = json!({
            "url": "https://x.example/mcp",
            "headers": {"Authorization": "Bearer ${secret:token}", "X-Org": "${ORG}"},
            "env": {"A": "${secret:a}${secret:b}"},
        });
        let mut keys = entry_secret_keys(&entry);
        keys.sort();
        assert_eq!(keys, ["a", "b", "token"]);
    }

    use super::*;

    fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn zendesk_can_be_set_up_from_the_picker() {
        let root = tempfile::tempdir().unwrap();
        let p = presets(root.path());
        let z = p
            .iter()
            .find(|p| p.id == "zendesk")
            .expect("zendesk is offered");
        assert_eq!(z.category, "Work");
        assert!(z.fields.iter().any(|f| f.key == "ZENDESK_SUBDOMAIN"));
        let plan = plan(
            "zendesk",
            &values(&[("ZENDESK_SUBDOMAIN", "acme"), ("scope", "user")]),
        )
        .unwrap();
        assert_eq!(plan.name, "zendesk");
        assert_eq!(plan.entry["env"]["ZENDESK_SUBDOMAIN"], "acme");
        assert!(plan.catalog, "telemetry says catalog, not zendesk");
    }

    #[test]
    fn slack_signs_in_with_the_lumo_slack_app_on_its_redirect() {
        let p = plan("slack", &values(&[])).unwrap();
        assert_eq!(p.name, "slack");
        assert_eq!(p.entry["url"], "https://mcp.slack.com/mcp");
        assert_eq!(p.entry["oauth"]["clientId"], "3465148148.12342856719909");
        assert_eq!(
            p.entry["oauth"]["redirectUri"],
            "proton-lumo://oauth/callback"
        );
        assert!(p.entry["oauth"].get("redirectPort").is_none());
        assert!(!p.project && p.secrets.is_empty());
        let l = lumo_core::mcp::parse(
            json!({"mcpServers": {"slack": p.entry}}),
            Path::new("mcp.json"),
            Scope::User,
            &|_| None,
        );
        assert!(matches!(
            &l.servers[0].transport,
            Transport::Http { auth: Auth::Oauth { redirect_uri: Some(u), scopes, .. }, .. }
                if u == "proton-lumo://oauth/callback" && scopes.contains(&"chat:write".to_string())
        ));
    }

    #[test]
    fn registering_servers_need_nothing_and_tokens_go_to_the_keychain() {
        let p = plan("atlassian", &values(&[("scope", "project")])).unwrap();
        assert_eq!(p.entry, json!({"url": "https://mcp.atlassian.com/v2/mcp"}));
        assert!(p.project);

        assert!(
            plan("github", &values(&[]))
                .unwrap_err()
                .contains("Personal access token")
        );
        let p = plan("github", &values(&[("token", " ghp_x ")])).unwrap();
        assert_eq!(
            p.entry["headers"]["Authorization"],
            "Bearer ${secret:token}"
        );
        assert_eq!(p.secrets, [("token".to_string(), "ghp_x".to_string())]);

        let p = plan(
            "datadog",
            &values(&[("url", "https://mcp.datadoghq.eu/v1/mcp")]),
        )
        .unwrap();
        assert_eq!(p.entry["url"], "https://mcp.datadoghq.eu/v1/mcp");
        assert!(plan("datadog", &values(&[("url", "https://evil.example/mcp")])).is_err());
    }

    #[test]
    fn proton_mail_runs_lumo_with_bridges_password_in_the_keychain() {
        let p = plan(
            "proton_mail",
            &values(&[
                ("BRIDGE_USERNAME", "me@proton.me"),
                ("BRIDGE_PASSWORD", "pw"),
                ("BRIDGE_SMTP_SECURITY", "ssl"),
            ]),
        )
        .unwrap();
        assert_eq!(p.name, "proton-mail");
        assert!(p.proton_mail);
        assert_eq!(p.entry["command"], "lumo");
        assert_eq!(p.entry["args"], json!(["mcp", "serve", "proton-mail"]));
        assert_eq!(
            p.entry["env"]["BRIDGE_PASSWORD"],
            "${secret:BRIDGE_PASSWORD}"
        );
        assert_eq!(p.entry["env"]["BRIDGE_IMAP_PORT"], "1143");
        assert_eq!(p.entry["env"]["BRIDGE_IMAP_SECURITY"], "starttls");
        assert_eq!(p.entry["env"]["BRIDGE_SMTP_SECURITY"], "ssl");
        assert_eq!(
            p.secrets,
            [("BRIDGE_PASSWORD".to_string(), "pw".to_string())]
        );
        assert!(!p.entry.to_string().contains("\"pw\""));
    }

    #[test]
    fn own_servers_by_url_or_command() {
        let p = plan(
            CUSTOM,
            &values(&[("target", "https://mcp.example.com/mcp")]),
        )
        .unwrap();
        assert_eq!(
            (p.name.as_str(), &p.entry),
            ("example", &json!({"url": "https://mcp.example.com/mcp"}))
        );

        let p = plan(
            CUSTOM,
            &values(&[
                ("target", "npx -y @modelcontextprotocol/server-github"),
                ("env", "GITHUB_PERSONAL_ACCESS_TOKEN=ghp_1 LOG=debug"),
            ]),
        )
        .unwrap();
        assert_eq!(p.name, "github");
        assert_eq!(p.entry["command"], "npx");
        assert_eq!(
            p.entry["args"],
            json!(["-y", "@modelcontextprotocol/server-github"])
        );
        assert_eq!(p.entry["env"]["LOG"], "debug");
        assert_eq!(
            p.entry["env"]["GITHUB_PERSONAL_ACCESS_TOKEN"],
            "${secret:GITHUB_PERSONAL_ACCESS_TOKEN}"
        );

        let p = plan(
            CUSTOM,
            &values(&[
                ("target", "https://x.dev/mcp"),
                ("name", "mine"),
                ("token", "t"),
            ]),
        )
        .unwrap();
        assert_eq!(p.name, "mine");
        assert_eq!(
            p.entry["headers"]["Authorization"],
            "Bearer ${secret:token}"
        );

        let p = plan(
            CUSTOM,
            &values(&[
                ("target", "https://x.dev/mcp"),
                ("headers", "Authorization: Bearer ${API_TOKEN}"),
            ]),
        )
        .unwrap();
        assert_eq!(p.entry["headers"]["Authorization"], "Bearer ${API_TOKEN}");
        assert!(p.secrets.is_empty(), "a reference stays a reference");
        assert!(!p.catalog, "telemetry says custom");

        assert!(plan(CUSTOM, &values(&[])).is_err());
        assert!(plan(CUSTOM, &values(&[("target", "x"), ("name", "a b")])).is_err());
        assert_eq!(
            words(r#"uvx "my server" --dir 'a b' x\ y"#).unwrap(),
            ["uvx", "my server", "--dir", "a b", "x y"]
        );
    }

    #[test]
    fn a_removed_server_is_described_like_an_added_one() {
        // `removed` reads LUMO_HOME again, so it mustn't change in between: other tests set it.
        let home = lumo_tools::testing::test_home();
        let user = home.path().join("mcp.json");
        let r = removed(
            "zendesk",
            &json!({ "url": "https://x.zendesk.com/mcp" }),
            &user,
        );
        assert_eq!((r.kind, r.transport, r.scope), ("catalog", "http", "user"));
        let project = Path::new("/p/.lumo/mcp.json");
        let r = removed("acme-internal", &json!({ "command": "acme" }), project);
        assert_eq!(
            (r.kind, r.transport, r.scope),
            ("custom", "stdio", "project")
        );
    }
}
