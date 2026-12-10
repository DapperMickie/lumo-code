use crate::catalog::{CatalogEntry, catalog};
use crate::stubs::{primary_stub_for_connector, stub_tool};

pub fn infer_from_host(host: &str) -> Option<&'static str> {
    let h = host.to_lowercase();
    for entry in catalog() {
        if entry.host_patterns.iter().any(|p| h.contains(p)) {
            return Some(entry.id);
        }
    }
    None
}

pub fn infer_from_user_text(text: &str) -> Option<&'static str> {
    let t = text.to_lowercase();
    let mut best: Option<(&CatalogEntry, usize)> = None;
    for entry in catalog() {
        for kw in entry.keywords {
            if t.contains(kw) {
                let score = kw.len();
                if best.is_none_or(|(_, s)| score > s) {
                    best = Some((entry, score));
                }
            }
        }
    }
    best.map(|(e, _)| e.id)
}

/// MCP tool names to run for a natural-language message (may be multiple for Google).
pub fn infer_tools_from_user_text(text: &str) -> Vec<&'static str> {
    let Some(catalog_id) = infer_from_user_text(text) else {
        return vec![];
    };
    let t = text.to_lowercase();
    if catalog_id == "google_workspace" {
        let mut tools = Vec::new();
        if t.contains("calendar") || t.contains("meeting") || t.contains("schedule") {
            tools.push("google_workspace.calendar.list");
        }
        if t.contains("mail") || t.contains("email") || t.contains("gmail") || t.contains("inbox") {
            tools.push("google_workspace.gmail.search");
        }
        if tools.is_empty() {
            tools.push("google_workspace.calendar.list");
        }
        return tools;
    }
    primary_stub_for_connector(catalog_id).into_iter().collect()
}

pub fn tool_requires_connector(tool: &str) -> Option<&'static str> {
    stub_tool(tool).map(|t| t.connector_id)
}
