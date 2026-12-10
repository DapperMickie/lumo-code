//! Preconfigured connector catalog (Muse / Instinct / Lumo Desktop presets).

use serde::{Deserialize, Serialize};

use crate::mcp::{self, McpSetup};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorCategory {
    Productivity,
    Communication,
    Developer,
    Storage,
    Design,
    Meetings,
    Platform,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub oauth: bool,
    #[serde(default)]
    pub beta: bool,
    /// Short UI glyph when no bundled SVG is available (web / TUI).
    pub icon: &'static str,
    /// Lumo Desktop bundled SVG id under `dist/connectors/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_icon_key: Option<&'static str>,
    pub category: ConnectorCategory,
    /// Substrings matched against API hostnames (connect prompts).
    #[serde(skip_serializing_if = "<[&str]>::is_empty")]
    pub host_patterns: &'static [&'static str],
    /// Substrings matched against user messages (connect prompts).
    #[serde(skip_serializing_if = "<[&str]>::is_empty")]
    pub keywords: &'static [&'static str],
    /// Suggested MCP server id in Desktop `mcp.json` presets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_preset: Option<&'static str>,
    /// How to connect it as an MCP server, for clients that set servers up themselves. Kept
    /// out of the JSON: it holds client ids and scopes, which web clients don't need.
    #[serde(skip)]
    pub mcp: Option<McpSetup>,
    /// What must be in place first, e.g. an app running on this machine.
    #[serde(skip)]
    pub requires: &'static str,
}

impl CatalogEntry {
    const fn with_mcp(self, mcp: McpSetup) -> Self {
        Self {
            mcp: Some(mcp),
            ..self
        }
    }

    const fn requiring(self, requires: &'static str) -> Self {
        Self { requires, ..self }
    }

    /// The name of its MCP server in `mcp.json`.
    pub fn server_name(&self) -> String {
        self.id.replace('_', "-")
    }
}

#[allow(clippy::too_many_arguments)]
const fn entry(
    id: &'static str,
    name: &'static str,
    description: &'static str,
    oauth: bool,
    beta: bool,
    icon: &'static str,
    category: ConnectorCategory,
    desktop_icon_key: Option<&'static str>,
    host_patterns: &'static [&'static str],
    keywords: &'static [&'static str],
    mcp_preset: Option<&'static str>,
) -> CatalogEntry {
    CatalogEntry {
        id,
        name,
        description,
        oauth,
        beta,
        icon,
        desktop_icon_key,
        category,
        host_patterns,
        keywords,
        mcp_preset,
        mcp: None,
        requires: "",
    }
}

pub fn catalog() -> &'static [CatalogEntry] {
    static ENTRIES: &[CatalogEntry] = &[
        entry(
            "google_workspace",
            "Google Workspace",
            "Gmail, Calendar, Tasks, Drive, Docs, Sheets, and Slides",
            true,
            false,
            "G",
            ConnectorCategory::Productivity,
            Some("mcp-google-drive"),
            &["googleapis.com", "google.com", "gmail.com"],
            &[
                "gmail",
                "google calendar",
                "google drive",
                "google docs",
                "calendar",
            ],
            Some("mcp-google-drive"),
        ),
        entry(
            "outlook",
            "Outlook",
            "Read, search, draft, send, and organize Outlook mail through Microsoft Graph",
            true,
            false,
            "O",
            ConnectorCategory::Productivity,
            None,
            &["graph.microsoft.com", "outlook.com", "office365.com"],
            &["outlook", "microsoft graph", "office 365"],
            None,
        ),
        entry(
            "linear",
            "Linear",
            "Search and update Linear issues. Create issues and add comments",
            true,
            false,
            "L",
            ConnectorCategory::Developer,
            None,
            &["linear.app", "api.linear.app"],
            &["linear"],
            None,
        )
        .with_mcp(mcp::LINEAR),
        entry(
            "notion",
            "Notion",
            "Search, read, and manage Notion pages and databases",
            true,
            false,
            "N",
            ConnectorCategory::Productivity,
            None,
            &[],
            &["notion"],
            None,
        )
        .with_mcp(mcp::NOTION),
        entry(
            "github",
            "GitHub",
            "Read repositories, files, issues, pull requests, and code search",
            true,
            false,
            "⌘",
            ConnectorCategory::Developer,
            None,
            &["github.com", "api.github.com"],
            &["github", "pull request", "repo"],
            None,
        )
        .with_mcp(mcp::GITHUB),
        entry(
            "slack",
            "Slack",
            "Read and search Slack conversations. Send messages, reactions, and reminders",
            true,
            false,
            "S",
            ConnectorCategory::Communication,
            Some("mcp-slack"),
            &["slack.com", "api.slack.com"],
            &["slack"],
            Some("mcp-slack"),
        )
        .with_mcp(mcp::SLACK),
        entry(
            "granola",
            "Granola",
            "Read meeting notes, transcripts, and AI summaries",
            true,
            false,
            "🥣",
            ConnectorCategory::Meetings,
            None,
            &[],
            &["granola", "meeting notes"],
            None,
        ),
        entry(
            "asana",
            "Asana",
            "Tasks, projects, and team work tracking",
            true,
            false,
            "A",
            ConnectorCategory::Productivity,
            None,
            &[],
            &["asana"],
            None,
        ),
        entry(
            "box",
            "Box",
            "Files, folders, and shared content in Box",
            true,
            false,
            "B",
            ConnectorCategory::Storage,
            None,
            &[],
            &["box.com", "box"],
            None,
        ),
        entry(
            "canva",
            "Canva",
            "Designs, brand kits, and creative assets",
            true,
            false,
            "C",
            ConnectorCategory::Design,
            None,
            &[],
            &["canva"],
            None,
        ),
        entry(
            "dropbox",
            "Dropbox",
            "Search and manage Dropbox files and shared links",
            true,
            false,
            "D",
            ConnectorCategory::Storage,
            Some("mcp-dropbox"),
            &[],
            &["dropbox"],
            Some("mcp-dropbox"),
        )
        .with_mcp(mcp::DROPBOX),
        entry(
            "figma",
            "Figma",
            "Files, comments, and design context from Figma",
            true,
            false,
            "F",
            ConnectorCategory::Design,
            None,
            &[],
            &["figma"],
            None,
        )
        .with_mcp(mcp::FIGMA)
        .requiring("the Figma desktop app, with its MCP server on (Dev Mode → MCP server)"),
        entry(
            "proton_mail",
            "Proton Mail",
            "List, search, read and send encrypted mail through Proton Mail Bridge",
            true,
            false,
            "P",
            ConnectorCategory::Productivity,
            Some("proton_mail"),
            &[],
            &["proton mail", "proton"],
            None,
        )
        .with_mcp(mcp::PROTON_MAIL)
        .requiring("Proton Mail Bridge running and signed in (https://proton.me/mail/bridge)"),
        entry(
            "atlassian",
            "Atlassian",
            "Search, read and update Jira issues and Confluence pages",
            true,
            false,
            "A",
            ConnectorCategory::Productivity,
            Some("mcp-atlassian"),
            &["atlassian.net", "atlassian.com"],
            &["jira", "confluence", "atlassian"],
            Some("mcp-atlassian"),
        )
        .with_mcp(mcp::ATLASSIAN),
        entry(
            "sentry",
            "Sentry",
            "Look up issues, errors and releases in Sentry",
            true,
            false,
            "S",
            ConnectorCategory::Developer,
            None,
            &["sentry.io"],
            &["sentry"],
            None,
        )
        .with_mcp(mcp::SENTRY),
        entry(
            "datadog",
            "Datadog",
            "Search logs, metrics, traces, monitors and incidents in Datadog",
            true,
            false,
            "D",
            ConnectorCategory::Developer,
            Some("mcp-datadog"),
            &["datadoghq.com", "datadoghq.eu"],
            &["datadog"],
            Some("mcp-datadog"),
        )
        .with_mcp(mcp::DATADOG),
        entry(
            "pagerduty",
            "PagerDuty",
            "Look up incidents, services, schedules and who's on call",
            false,
            false,
            "P",
            ConnectorCategory::Developer,
            Some("mcp-pagerduty"),
            &["pagerduty.com"],
            &["pagerduty", "on call", "on-call"],
            Some("mcp-pagerduty"),
        )
        .with_mcp(mcp::PAGERDUTY),
        entry(
            "grafana",
            "Grafana",
            "Query metrics, logs, dashboards and alerts in a Grafana instance",
            false,
            false,
            "G",
            ConnectorCategory::Developer,
            Some("mcp-grafana"),
            &["grafana.net", "grafana.com"],
            &["grafana", "prometheus", "loki"],
            Some("mcp-grafana"),
        )
        .with_mcp(mcp::GRAFANA)
        .requiring("Docker"),
        entry(
            "chrome_devtools",
            "Chrome DevTools",
            "Control and inspect a live Chrome browser",
            false,
            false,
            "C",
            ConnectorCategory::Developer,
            Some("mcp-chrome-devtools"),
            &[],
            &["chrome devtools", "browser"],
            Some("mcp-chrome-devtools"),
        )
        .with_mcp(mcp::CHROME_DEVTOOLS)
        .requiring("Chrome and Node.js (npx)"),
        entry(
            "zendesk",
            "Zendesk",
            "Search tickets and Help Center articles with your own Zendesk permissions",
            true,
            false,
            "Z",
            ConnectorCategory::Productivity,
            Some("mcp-zendesk"),
            &["zendesk.com"],
            &["zendesk", "ticket"],
            Some("mcp-zendesk"),
        )
        .with_mcp(mcp::ZENDESK)
        .requiring("Node.js (npx); you sign in in the browser the first time a tool is used"),
        entry(
            "greenhouse",
            "Greenhouse",
            "Search candidates, jobs and recruiting data in Greenhouse",
            true,
            false,
            "G",
            ConnectorCategory::Productivity,
            Some("mcp-greenhouse"),
            &["greenhouse.io"],
            &["greenhouse", "candidate"],
            Some("mcp-greenhouse"),
        )
        .with_mcp(mcp::GREENHOUSE),
        entry(
            "dev",
            "Built-in dev tools",
            "Ping and time tools via MCP gateway (no OAuth)",
            false,
            false,
            "⚡",
            ConnectorCategory::Platform,
            None,
            &[],
            &["dev", "mcp ping"],
            None,
        ),
    ];
    ENTRIES
}

pub fn catalog_item(id: &str) -> Option<&'static CatalogEntry> {
    catalog().iter().find(|c| c.id == id)
}
