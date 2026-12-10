//! Shared connector catalog for Lumo products.

mod catalog;
mod infer;
pub mod mcp;
mod stubs;

pub use catalog::{CatalogEntry, ConnectorCategory, catalog, catalog_item};
pub use mcp::{Input, McpAuth, McpSetup};

/// The connectors that can be set up as MCP servers.
pub fn mcp_catalog() -> impl Iterator<Item = (&'static CatalogEntry, &'static McpSetup)> {
    catalog()
        .iter()
        .filter_map(|e| e.mcp.as_ref().map(|m| (e, m)))
}
/// Whether an HTTP MCP server is at exactly one of the catalog's endpoints (a region's included).
/// A server's own claims about its tools (read-only, say) are only believed for these.
pub fn vetted_url(url: &str) -> bool {
    let norm = |u: &str| u.trim_end_matches('/').to_ascii_lowercase();
    let url = norm(url);
    mcp_catalog().any(|(_, m)| match m {
        McpSetup::Http {
            url: u, regions, ..
        } => norm(u) == url || regions.iter().any(|(r, _)| norm(r) == url),
        McpSetup::Stdio { .. } => false,
    })
}

/// Whether a local MCP server is Lumo Code's own (`lumo mcp serve …`), started exactly as the
/// catalog lists it. Other local servers run third-party code no one here has audited.
pub fn vetted_command(command: &str, args: &[String]) -> bool {
    mcp_catalog().any(|(_, m)| match m {
        McpSetup::Stdio {
            command: c,
            args: a,
            ..
        } => *c == "lumo" && command == "lumo" && args.iter().eq(a.iter()),
        McpSetup::Http { .. } => false,
    })
}

pub use infer::{
    infer_from_host, infer_from_user_text, infer_tools_from_user_text, tool_requires_connector,
};
pub use stubs::{StubToolClass, StubToolDef, primary_stub_for_connector, stub_tool, stub_tools};

/// JSON export for web clients and codegen (stable schema version in `schema_version`).
pub fn catalog_json() -> String {
    serde_json::json!({
        "schema_version": 1,
        "connectors": catalog(),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for e in catalog() {
            assert!(seen.insert(e.id), "duplicate id {}", e.id);
        }
    }

    #[test]
    fn stub_names_unique() {
        let mut seen = std::collections::HashSet::new();
        for t in stub_tools() {
            assert!(seen.insert(t.name), "duplicate tool {}", t.name);
        }
    }

    #[test]
    fn mcp_setups_have_valid_server_names_and_stay_out_of_the_json() {
        let mut names = std::collections::HashSet::new();
        for (e, _) in mcp_catalog() {
            let name = e.server_name();
            assert!(
                name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    && names.insert(name.clone()),
                "{name}"
            );
        }
        assert!(names.contains("slack") && names.contains("proton-mail"));
        let json = catalog_json();
        assert!(!json.contains("3465148148"), "client ids stay out");
        assert!(!json.contains("mcp.slack.com"));
    }

    #[test]
    fn only_catalog_endpoints_and_lumos_own_servers_are_vetted() {
        assert!(vetted_url("https://mcp.slack.com/mcp"));
        assert!(vetted_url("https://MCP.slack.com/mcp/"));
        assert!(!vetted_url("https://mcp.slack.com.evil.net/mcp"));
        assert!(!vetted_url("https://mcp.slack.com/mcp/other"));
        assert!(!vetted_url("https://my-server.example/mcp"));
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(vetted_command(
            "lumo",
            &args(&["mcp", "serve", "proton-mail"])
        ));
        assert!(!vetted_command(
            "lumo",
            &args(&["mcp", "serve", "proton-mail", "--x"])
        ));
        assert!(!vetted_command(
            "/tmp/lumo",
            &args(&["mcp", "serve", "proton-mail"])
        ));
        assert!(!vetted_command("npx", &args(&["-y", "anything"])));
    }

    #[test]
    fn infer_calendar() {
        assert_eq!(
            infer_from_user_text("read my calendar and emails"),
            Some("google_workspace")
        );
    }
}
