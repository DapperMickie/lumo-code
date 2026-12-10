//! How to connect a catalog entry as an MCP server: its endpoint or command, how it signs in, and
//! what the user has to fill in. Only coding agents and settings pages use this; it is left out of
//! [`crate::catalog_json`], which web clients get.

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(tag = "transport", rename_all = "snake_case")]
pub enum McpSetup {
    /// A remote server (streamable HTTP).
    Http {
        /// The default endpoint.
        url: &'static str,
        /// Other endpoints to choose from, such as a vendor's regions: `(url, label)`, the
        /// default first.
        regions: &'static [(&'static str, &'static str)],
        auth: McpAuth,
    },
    /// A local server: a program that speaks MCP on stdin and stdout. `lumo` as the command is
    /// the running Lumo Code itself.
    Stdio {
        command: &'static str,
        args: &'static [&'static str],
        /// What the user fills in, passed as environment variables.
        inputs: &'static [Input],
    },
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum McpAuth {
    /// Nothing to sign in to (e.g. a server on this machine).
    None,
    /// OAuth in the browser. Without a client id the server registers one (RFC 7591).
    Oauth {
        client_id: Option<&'static str>,
        scopes: &'static [&'static str],
        resource: Option<&'static str>,
        /// The port of the redirect a pre-registered client was registered with,
        /// `http://127.0.0.1:<port>/callback`.
        redirect_port: Option<u16>,
        /// An app's URL the client was registered with instead, e.g.
        /// `proton-lumo://oauth/callback`.
        redirect_uri: Option<&'static str>,
        authorize_params: &'static [(&'static str, &'static str)],
    },
    /// A token the user pastes, sent as `<header>: <prefix><token>`.
    Header {
        header: &'static str,
        prefix: &'static str,
        label: &'static str,
        /// Where to get one.
        hint: &'static str,
    },
}

/// Something the user fills in for a local server.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Input {
    /// The environment variable it's passed in.
    pub env: &'static str,
    pub label: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub hint: &'static str,
    /// Kept in the keychain rather than in `mcp.json`.
    pub secret: bool,
    pub default: Option<&'static str>,
    /// Values to pick from, the default first; empty for free text.
    pub choices: &'static [&'static str],
}

const fn input(env: &'static str, label: &'static str, hint: &'static str) -> Input {
    Input {
        env,
        label,
        hint,
        secret: false,
        default: None,
        choices: &[],
    }
}

const fn dcr(url: &'static str) -> McpSetup {
    McpSetup::Http {
        url,
        regions: &[],
        auth: McpAuth::Oauth {
            client_id: None,
            scopes: &[],
            resource: None,
            redirect_port: None,
            redirect_uri: None,
            authorize_params: &[],
        },
    }
}

/// The redirect of the Lumo AI Slack app, which Lumo Desktop signs in with too.
pub const LUMO_APP_REDIRECT: &str = "proton-lumo://oauth/callback";

pub(crate) const SLACK: McpSetup = McpSetup::Http {
    url: "https://mcp.slack.com/mcp",
    regions: &[],
    auth: McpAuth::Oauth {
        client_id: Some("3465148148.12342856719909"),
        scopes: &[
            "canvases:read",
            "canvases:write",
            "channels:history",
            "channels:read",
            "channels:write",
            "chat:write",
            "emoji:read",
            "files:read",
            "files:write",
            "groups:history",
            "groups:read",
            "groups:write",
            "im:history",
            "im:read",
            "im:write",
            "mpim:history",
            "mpim:read",
            "mpim:write",
            "reactions:read",
            "reactions:write",
            "search:read.files",
            "search:read.im",
            "search:read.mpim",
            "search:read.private",
            "search:read.public",
            "search:read.users",
            "users:read",
            "users:read.email",
        ],
        resource: Some("https://mcp.slack.com"),
        redirect_port: None,
        redirect_uri: Some(LUMO_APP_REDIRECT),
        authorize_params: &[],
    },
};

pub(crate) const ATLASSIAN: McpSetup = dcr("https://mcp.atlassian.com/v2/mcp");
pub(crate) const LINEAR: McpSetup = dcr("https://mcp.linear.app/mcp");
pub(crate) const NOTION: McpSetup = dcr("https://mcp.notion.com/mcp");
pub(crate) const GREENHOUSE: McpSetup = dcr("https://mcp.greenhouse.io/mcp");

pub(crate) const DROPBOX: McpSetup = McpSetup::Http {
    url: "https://mcp.dropbox.com/mcp",
    regions: &[],
    auth: McpAuth::Oauth {
        client_id: None,
        scopes: &[],
        resource: None,
        redirect_port: None,
        redirect_uri: None,
        authorize_params: &[("token_access_type", "offline")],
    },
};

pub(crate) const DATADOG: McpSetup = McpSetup::Http {
    url: "https://mcp.datadoghq.com/v1/mcp",
    regions: &[
        (
            "https://mcp.datadoghq.com/v1/mcp",
            "US1 (app.datadoghq.com)",
        ),
        (
            "https://mcp.us3.datadoghq.com/v1/mcp",
            "US3 (us3.datadoghq.com)",
        ),
        (
            "https://mcp.us5.datadoghq.com/v1/mcp",
            "US5 (us5.datadoghq.com)",
        ),
        ("https://mcp.datadoghq.eu/v1/mcp", "EU1 (app.datadoghq.eu)"),
        (
            "https://mcp.uk1.datadoghq.com/v1/mcp",
            "UK1 (uk1.datadoghq.com)",
        ),
        (
            "https://mcp.ap1.datadoghq.com/v1/mcp",
            "AP1 (ap1.datadoghq.com)",
        ),
        (
            "https://mcp.ap2.datadoghq.com/v1/mcp",
            "AP2 (ap2.datadoghq.com)",
        ),
    ],
    auth: McpAuth::Oauth {
        client_id: None,
        scopes: &[],
        resource: None,
        redirect_port: None,
        redirect_uri: None,
        authorize_params: &[],
    },
};

pub(crate) const GITHUB: McpSetup = McpSetup::Http {
    url: "https://api.githubcopilot.com/mcp/",
    regions: &[],
    auth: McpAuth::Header {
        header: "Authorization",
        prefix: "Bearer ",
        label: "Personal access token",
        hint: "create one at https://github.com/settings/personal-access-tokens",
    },
};

pub(crate) const PAGERDUTY: McpSetup = McpSetup::Http {
    url: "https://mcp.pagerduty.com/mcp",
    regions: &[
        ("https://mcp.pagerduty.com/mcp", "US"),
        ("https://mcp.eu.pagerduty.com/mcp", "EU"),
    ],
    auth: McpAuth::Header {
        header: "Authorization",
        prefix: "Token token=",
        label: "API token",
        hint: "a user API token, from My Profile → User Settings in PagerDuty",
    },
};

pub(crate) const FIGMA: McpSetup = McpSetup::Http {
    url: "http://127.0.0.1:3845/mcp",
    regions: &[],
    auth: McpAuth::None,
};

pub(crate) const CHROME_DEVTOOLS: McpSetup = McpSetup::Stdio {
    command: "npx",
    args: &["-y", "chrome-devtools-mcp@1.9.0", "--no-usage-statistics"],
    inputs: &[],
};

pub(crate) const ZENDESK: McpSetup = McpSetup::Stdio {
    command: "npx",
    args: &["-y", "@fruggr/zendesk-mcp-server@3.3.0"],
    inputs: &[input(
        "ZENDESK_SUBDOMAIN",
        "Zendesk subdomain",
        "the <name> in <name>.zendesk.com",
    )],
};

/// Runs Sentry's own MCP server locally so it can talk to a self-hosted install; the host
/// defaults to sentry.io.
pub(crate) const SENTRY: McpSetup = McpSetup::Stdio {
    command: "npx",
    args: &["-y", "@sentry/mcp-server@0.42.0"],
    inputs: &[
        Input {
            default: Some("sentry.io"),
            ..input(
                "SENTRY_HOST",
                "Sentry host",
                "sentry.io, or your self-hosted domain, e.g. sentry.example.com",
            )
        },
        Input {
            secret: true,
            ..input(
                "SENTRY_ACCESS_TOKEN",
                "Auth token",
                "a user or internal-integration token, from Settings → Auth Tokens in Sentry",
            )
        },
    ],
};

pub(crate) const GRAFANA: McpSetup = McpSetup::Stdio {
    command: "docker",
    args: &[
        "run",
        "--rm",
        "-i",
        "-e",
        "GRAFANA_URL",
        "-e",
        "GRAFANA_SERVICE_ACCOUNT_TOKEN",
        "grafana/mcp-grafana",
        "-t",
        "stdio",
    ],
    inputs: &[
        input(
            "GRAFANA_URL",
            "Grafana URL",
            "e.g. https://grafana.example.com",
        ),
        Input {
            secret: true,
            ..input(
                "GRAFANA_SERVICE_ACCOUNT_TOKEN",
                "Service account token",
                "Administration → Service accounts in Grafana",
            )
        },
    ],
};

pub(crate) const PROTON_MAIL: McpSetup = McpSetup::Stdio {
    command: "lumo",
    args: &["mcp", "serve", "proton-mail"],
    inputs: &[
        input(
            "BRIDGE_USERNAME",
            "Bridge username",
            "your address, as Proton Mail Bridge shows it under the account's mailbox details",
        ),
        Input {
            secret: true,
            ..input(
                "BRIDGE_PASSWORD",
                "Bridge password",
                "the password Bridge shows, not your Proton password",
            )
        },
        Input {
            default: Some("1143"),
            ..input("BRIDGE_IMAP_PORT", "IMAP port", "")
        },
        Input {
            choices: &["starttls", "ssl"],
            ..input(
                "BRIDGE_IMAP_SECURITY",
                "IMAP security",
                "as Bridge shows under IMAP (STARTTLS unless you changed it)",
            )
        },
        Input {
            default: Some("1025"),
            ..input("BRIDGE_SMTP_PORT", "SMTP port", "")
        },
        Input {
            choices: &["starttls", "ssl"],
            ..input(
                "BRIDGE_SMTP_SECURITY",
                "SMTP security",
                "as Bridge shows under SMTP; it can differ from IMAP's",
            )
        },
    ],
};
