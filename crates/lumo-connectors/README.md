# lumo-connectors

Single source of truth for **preconfigured connector metadata** used across:

- [lumo-code](https://github.com/ProtonLumo/lumo-code) — CLI/TUI connect flows, MCP OAuth presets
- [lumo-desktop](https://github.com/ProtonLumo/lumo-desktop) — Settings connector grid (`icon_key` maps to bundled SVGs)
- [superapp](https://github.com/ProtonLumo/superapp) — Muse/Instinct-style catalog API + MCP gateway stubs

## Consumption

```toml
lumo-connectors = { path = "../lumo-connectors" } # from lumo-code workspace
# or
lumo-connectors = { path = "../../lumo-code/crates/lumo-connectors" } # from superapp / desktop
```

```rust
let items = lumo_connectors::catalog();
let id = lumo_connectors::infer_from_user_text("read my google calendar");
let tools = lumo_connectors::stub_tools(); // MCP stub registry
```

## Schema

Each catalog entry includes OAuth flag, marketing copy, **category** (productivity, developer, storage, …),
**host_patterns** / **keywords** for in-chat connect prompts, optional **desktop_icon_key** for Lumo Desktop assets,
and optional **mcp_preset** (e.g. `mcp-slack`) when a bundled MCP server exists.

Stub tools are read-only placeholders until real MCP backends land; names are `{connector_id}.{resource}.{action}`.
