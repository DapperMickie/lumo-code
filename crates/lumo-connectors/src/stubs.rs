use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StubToolClass {
    Read,
    Write,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StubToolDef {
    pub name: &'static str,
    pub connector_id: &'static str,
    pub description: &'static str,
    pub class: StubToolClass,
}

macro_rules! stub {
    ($connector:expr, $resource:expr, $action:expr, $desc:expr) => {
        StubToolDef {
            name: concat!($connector, ".", $resource, ".", $action),
            connector_id: $connector,
            description: $desc,
            class: StubToolClass::Read,
        }
    };
}

/// Read-only MCP placeholders — one primary tool per connector plus shared dev tools.
pub fn stub_tools() -> &'static [StubToolDef] {
    static TOOLS: &[StubToolDef] = &[
        stub!(
            "google_workspace",
            "calendar",
            "list",
            "List upcoming calendar events (stub)"
        ),
        stub!(
            "google_workspace",
            "gmail",
            "search",
            "Search Gmail threads (stub)"
        ),
        stub!("outlook", "mail", "search", "Search Outlook mail (stub)"),
        stub!("linear", "issues", "search", "Search Linear issues (stub)"),
        stub!("notion", "pages", "search", "Search Notion pages (stub)"),
        stub!(
            "github",
            "repos",
            "search",
            "Search GitHub repositories (stub)"
        ),
        stub!(
            "slack",
            "conversations",
            "search",
            "Search Slack messages (stub)"
        ),
        stub!(
            "granola",
            "meetings",
            "list",
            "List Granola meeting notes (stub)"
        ),
        stub!("asana", "tasks", "list", "List Asana tasks (stub)"),
        stub!("box", "files", "search", "Search Box files (stub)"),
        stub!("canva", "designs", "list", "List Canva designs (stub)"),
        stub!("dropbox", "files", "search", "Search Dropbox files (stub)"),
        stub!("figma", "files", "list", "List Figma files (stub)"),
        stub!("proton_mail", "mail", "search", "Search Proton Mail (stub)"),
        StubToolDef {
            name: "dev.ping",
            connector_id: "dev",
            description: "Health check for the MCP gateway path",
            class: StubToolClass::Read,
        },
        StubToolDef {
            name: "dev.time",
            connector_id: "dev",
            description: "Current UTC time",
            class: StubToolClass::Read,
        },
    ];
    TOOLS
}

pub fn stub_tool(name: &str) -> Option<&'static StubToolDef> {
    stub_tools().iter().find(|t| t.name == name)
}

/// First stub tool registered for a catalog connector (used when chat implies a service).
pub fn primary_stub_for_connector(connector_id: &str) -> Option<&'static str> {
    stub_tools()
        .iter()
        .find(|t| t.connector_id == connector_id)
        .map(|t| t.name)
}
