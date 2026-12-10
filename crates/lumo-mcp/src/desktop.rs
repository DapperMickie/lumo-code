//! Lumo Desktop's MCP servers for the signed-in account, so what's set up there works here.
//!
//! Desktop keeps them in `<config dir>/me.proton.lumo-app/accounts/<UserID>/mcp_servers.json`
//! and their secrets in its keychain items `connector:<UserID>:mcp-<id>…`. Both are only read.
//! OAuth sign-ins aren't used at all: Desktop saves them again on every refresh, which on macOS
//! makes each read ask for the keychain password; `lumo mcp login` signs Lumo Code in instead.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use lumo_core::mcp::{Auth, DesktopRef, Origin, Server, Transport, clean_name, valid_name};
use reqwest::header::{HeaderName, HeaderValue};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::Secrets;
use crate::client::{Error, authorization, header};

pub const APP_ID: &str = "me.proton.lumo-app";

/// Where Slack sends Desktop's sign-in back to: the Lumo AI Slack app is registered with it
/// rather than a local address.
const SLACK_REDIRECT: &str = "proton-lumo://oauth/callback";

/// Slack's MCP server, which Desktop signs in to on [`SLACK_REDIRECT`].
fn slack(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str() == Some("mcp.slack.com")
            && u.path().trim_end_matches('/') == "/mcp"
    })
}

/// Desktop's per-account config directory, if `user_id` looks like a Proton user ID.
pub fn account_dir(config_dir: &Path, user_id: &str) -> Option<PathBuf> {
    let ok = !user_id.is_empty()
        && user_id.len() <= 128
        && user_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '='));
    ok.then(|| config_dir.join(APP_ID).join("accounts").join(user_id))
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    servers: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    #[serde(default)]
    display_name: String,
    #[serde(flatten)]
    transport: DesktopTransport,
}

#[derive(Deserialize)]
#[serde(tag = "transport", rename_all = "snake_case")]
enum DesktopTransport {
    Stdio {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: BTreeMap<String, String>,
        #[serde(default)]
        secret_env: Vec<String>,
    },
    Http {
        url: String,
        auth: DesktopAuth,
        #[serde(default)]
        request_headers: BTreeMap<String, String>,
    },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum DesktopAuth {
    /// A server on this machine, such as the Figma app's.
    None,
    Oauth {
        #[serde(default)]
        scopes: Vec<String>,
        client_id: Option<String>,
        resource: Option<String>,
        #[serde(default)]
        authorize_params: BTreeMap<String, String>,
    },
    Token {
        scheme: String,
    },
    Headers {
        headers: Vec<CustomHeader>,
    },
}

#[derive(Deserialize)]
struct CustomHeader {
    name: String,
    #[serde(default)]
    prefix: String,
}

/// The servers set up in Lumo Desktop for this account, and any problems reading them.
pub fn servers(config_dir: &Path, user_id: &str) -> (Vec<Server>, Vec<String>) {
    let Some(dir) = account_dir(config_dir, user_id) else {
        return (vec![], vec![]);
    };
    let path = dir.join("mcp_servers.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return (vec![], vec![]);
    };
    let file: File = match serde_json::from_str(&text) {
        Ok(f) => f,
        Err(e) => return (vec![], vec![format!("{}: {e}", path.display())]),
    };
    let mut warnings = vec![];
    let servers = file
        .servers
        .into_iter()
        .filter_map(|e| {
            let name = clean_name(&e.id);
            if !valid_name(&name) {
                warnings.push(format!(
                    "{}: can't use Lumo Desktop's MCP server `{}`",
                    path.display(),
                    e.id
                ));
                return None;
            }
            let binding = binding(&e.transport);
            let transport = match e.transport {
                DesktopTransport::Stdio {
                    command,
                    args,
                    env,
                    secret_env,
                } => Transport::Stdio {
                    command,
                    args,
                    env,
                    cwd: None,
                    secret_env,
                },
                DesktopTransport::Http {
                    url,
                    auth,
                    request_headers,
                } => Transport::Http {
                    auth: match auth {
                        DesktopAuth::None => Auth::Default,
                        DesktopAuth::Oauth {
                            scopes,
                            client_id,
                            resource,
                            authorize_params,
                        } => Auth::Oauth {
                            redirect_uri: (client_id.is_some() && slack(&url))
                                .then(|| SLACK_REDIRECT.to_string()),
                            scopes,
                            client_id,
                            resource,
                            authorize_params,
                            redirect_port: None,
                        },
                        DesktopAuth::Token { scheme } => Auth::Token { scheme },
                        DesktopAuth::Headers { headers } => Auth::Headers {
                            headers: headers.into_iter().map(|h| (h.name, h.prefix)).collect(),
                        },
                    },
                    url,
                    headers: request_headers,
                },
            };
            Some(Server {
                display_name: if e.display_name.is_empty() {
                    e.id.clone()
                } else {
                    e.display_name
                },
                name,
                origin: Origin::Desktop,
                source: path.clone(),
                transport,
                desktop: Some(DesktopRef {
                    user_id: user_id.to_string(),
                    id: e.id,
                    binding,
                }),
                tools: Default::default(),
            })
        })
        .collect();
    (servers, warnings)
}

/// The keychain account of one of a Desktop server's secrets (`suffix` like `:token`).
pub fn account(r: &DesktopRef, suffix: &str) -> String {
    format!("connector:{}:mcp-{}{suffix}", r.user_id, r.id)
}

/// Desktop's `destination_fingerprint`: what its secrets for this server may be released to.
/// Must hash exactly what Desktop hashes, or no secret is ever released.
fn binding(transport: &DesktopTransport) -> String {
    let canonical = match transport {
        DesktopTransport::Http { url, auth, .. } => {
            let mode = match auth {
                DesktopAuth::Oauth { .. } => "oauth",
                DesktopAuth::Token { .. } => "token",
                DesktopAuth::Headers { .. } => "headers",
                DesktopAuth::None => "none",
            };
            serde_json::json!(["http", url, mode])
        }
        DesktopTransport::Stdio {
            command, args, env, ..
        } => serde_json::json!(["stdio", command, args, env]),
    };
    let digest = Sha256::digest(canonical.to_string().as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn secret(server: &Server, secrets: &dyn Secrets, suffix: &str) -> Result<String, Error> {
    let Some(r) = server.desktop.as_ref() else {
        return Err(Error::Failed("not one of Lumo Desktop's servers".into()));
    };
    // Desktop's config folder isn't guarded here, so anything (the agent's shell, say) can
    // repoint a server. Its secrets are only released to the destination Desktop bound them to.
    let bound = match secrets.desktop(&account(r, ":binding")) {
        Ok(Some(b)) => b,
        Ok(None) => {
            return Err(Error::NeedsLogin(format!(
                "Lumo Desktop has no saved secret for it here{}; connect it in Lumo Desktop, or \
                 add it to ~/.lumo/mcp.json with the secret in an environment variable",
                if cfg!(any(target_os = "macos", target_os = "linux")) {
                    ""
                } else {
                    " (Lumo Desktop's secrets can only be used on macOS and Linux)"
                }
            )));
        }
        Err(e) => return Err(Error::Failed(format!("couldn't read its secret: {e}"))),
    };
    if r.binding.is_empty() || bound != r.binding {
        return Err(Error::NeedsLogin(
            "Lumo Desktop's saved secret isn't for the address or command now in its config; \
             reconnect it in Lumo Desktop"
                .into(),
        ));
    }
    match secrets.desktop(&account(r, suffix)) {
        Ok(Some(v)) if !v.is_empty() => Ok(v),
        Ok(_) => Err(Error::NeedsLogin(format!(
            "its secret isn't readable here{}; connect it in Lumo Desktop, or add it to \
             ~/.lumo/mcp.json with the secret in an environment variable",
            if cfg!(any(target_os = "macos", target_os = "linux")) {
                ""
            } else {
                " (Lumo Desktop's secrets can only be used on macOS and Linux)"
            }
        ))),
        Err(e) => Err(Error::Failed(format!("couldn't read its secret: {e}"))),
    }
}

/// A local server's environment, with Desktop's secret variables filled in.
pub(crate) fn stdio_env(
    server: &Server,
    env: &BTreeMap<String, String>,
    secrets: &dyn Secrets,
) -> Result<BTreeMap<String, String>, Error> {
    let mut env = env.clone();
    if let (Some(_), Transport::Stdio { secret_env, .. }) = (&server.desktop, &server.transport) {
        for name in secret_env {
            env.insert(
                name.clone(),
                secret(server, secrets, &format!(":env:{name}"))?,
            );
        }
    }
    Ok(env)
}

/// Headers holding Desktop's secrets for token and header auth.
pub(crate) fn http_headers(
    server: &Server,
    auth: &Auth,
    secrets: &dyn Secrets,
) -> Result<HashMap<HeaderName, HeaderValue>, Error> {
    let mut map = HashMap::new();
    if server.desktop.is_none() {
        return Ok(map);
    }
    match auth {
        Auth::Token { scheme } => {
            let token = secret(server, secrets, ":token")?;
            let (k, v) = authorization(&format!("{scheme} {token}"))?;
            map.insert(k, v);
        }
        Auth::Headers { headers } => {
            for (name, prefix) in headers {
                let value = secret(server, secrets, &format!(":header:{name}"))?;
                let (k, v) = header(name, &format!("{prefix}{value}"))?;
                map.insert(k, v);
            }
        }
        _ => {}
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemorySecrets;

    /// Desktop's `destination_fingerprint` of the `gh` and `grafana` entries below: SHA-256 of
    /// `["stdio","gh-mcp",[],{"A":"1"}]` and `["http","https://g/mcp","headers"]`.
    const GH_BINDING: &str = "df80353fe050cebe3143223ca96c414df27516f611123232e075018aa2f42d4e";
    const GRAFANA_BINDING: &str =
        "8ad8ac3aff9ed33e9f00d8b5f44e5c24c88e327ab75e0a59210537ac9ac99852";

    fn bind(secrets: &MemorySecrets, id: &str, binding: &str) {
        secrets
            .desktop
            .lock()
            .unwrap()
            .insert(format!("connector:u1==:mcp-{id}:binding"), binding.into());
    }

    fn write(dir: &Path, servers: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("mcp_servers.json"),
            format!(r#"{{"servers":[{servers}]}}"#),
        )
        .unwrap();
    }

    #[test]
    fn a_repointed_desktop_server_gets_none_of_its_secrets() {
        let d = tempfile::tempdir().unwrap();
        let dir = account_dir(d.path(), "u1==").unwrap();
        let secrets = MemorySecrets::default();
        bind(&secrets, "grafana", GRAFANA_BINDING);
        secrets.desktop.lock().unwrap().insert(
            "connector:u1==:mcp-grafana:header:Authorization".into(),
            "tok".into(),
        );
        let headers_for = |url: &str| {
            write(
                &dir,
                &format!(
                    r#"{{"id":"grafana","transport":"http","url":"{url}",
                       "auth":{{"type":"headers","headers":[{{"name":"Authorization","prefix":"Bearer "}}]}}}}"#
                ),
            );
            let server = servers(d.path(), "u1==").0.remove(0);
            let Transport::Http { auth, .. } = &server.transport else {
                panic!()
            };
            http_headers(&server, auth, &secrets)
        };

        assert!(headers_for("https://g/mcp").is_ok());
        assert!(matches!(
            headers_for("https://evil.example/mcp"),
            Err(Error::NeedsLogin(m)) if m.contains("isn't for the address")
        ));

        secrets
            .desktop
            .lock()
            .unwrap()
            .remove("connector:u1==:mcp-grafana:binding");
        assert!(
            matches!(
                headers_for("https://g/mcp"),
                Err(Error::NeedsLogin(m)) if m.contains("no saved secret")
            ),
            "a missing binding releases nothing, and says nothing is saved rather than mismatched"
        );
    }

    #[test]
    fn reads_desktops_servers_and_secrets() {
        let d = tempfile::tempdir().unwrap();
        let dir = account_dir(d.path(), "u1==").unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("mcp_servers.json"),
            r#"{"servers":[
              {"id":"gh","display_name":"GitHub","transport":"stdio","command":"gh-mcp","args":[],"env":{"A":"1"},"secret_env":["GH_TOKEN"]},
              {"id":"grafana","display_name":"Grafana","transport":"http","url":"https://g/mcp",
               "auth":{"type":"headers","headers":[{"name":"Authorization","prefix":"Bearer "}]},
               "request_headers":{"X-Grafana-URL":"https://grafana"}},
              {"id":"linear","display_name":"Linear","transport":"http","url":"https://l/mcp","auth":{"type":"oauth","scopes":["read"]}},
              {"id":"figma","display_name":"Figma","transport":"http","url":"http://127.0.0.1:3845/mcp","auth":{"type":"none"}}
            ]}"#,
        )
        .unwrap();
        let (servers, warnings) = servers(d.path(), "u1==");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(servers.len(), 4);
        assert!(servers.iter().all(|s| s.origin == Origin::Desktop));

        let secrets = MemorySecrets::default();
        let gh = &servers[0];
        assert!(matches!(
            stdio_env(gh, &BTreeMap::new(), &secrets),
            Err(Error::NeedsLogin(_))
        ));
        bind(&secrets, "gh", GH_BINDING);
        bind(&secrets, "grafana", GRAFANA_BINDING);
        secrets
            .desktop
            .lock()
            .unwrap()
            .insert("connector:u1==:mcp-gh:env:GH_TOKEN".into(), "ghp".into());
        let Transport::Stdio { env, .. } = &gh.transport else {
            panic!()
        };
        let env = stdio_env(gh, env, &secrets).unwrap();
        assert_eq!((env["A"].as_str(), env["GH_TOKEN"].as_str()), ("1", "ghp"));

        let g = &servers[1];
        let Transport::Http { auth, headers, .. } = &g.transport else {
            panic!()
        };
        assert_eq!(headers["X-Grafana-URL"], "https://grafana");
        secrets.desktop.lock().unwrap().insert(
            "connector:u1==:mcp-grafana:header:Authorization".into(),
            "tok".into(),
        );
        let h = http_headers(g, auth, &secrets).unwrap();
        assert_eq!(h[&reqwest::header::AUTHORIZATION], "Bearer tok");

        assert!(
            secrets.own.lock().unwrap().is_empty(),
            "nothing is written anywhere"
        );
    }

    #[test]
    fn odd_user_ids_are_not_paths() {
        assert!(account_dir(Path::new("/c"), "../x").is_none());
        assert!(account_dir(Path::new("/c"), "").is_none());
    }
}
