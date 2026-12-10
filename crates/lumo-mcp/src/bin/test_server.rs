//! A tiny MCP server over stdio for lumo-mcp's tests: `echo`, `fail`, `env` and `crash`.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

fn main() {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    eprintln!("test server started");
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = msg.get("id").cloned() else {
            continue;
        };
        let result = match msg["method"].as_str().unwrap_or("") {
            "initialize" => json!({
                "protocolVersion": msg["params"]["protocolVersion"],
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "test", "version": "1"},
                "instructions": "Use echo to repeat things."
            }),
            "tools/list" => json!({"tools": [
                {"name": "echo", "description": "Repeat the text.",
                 "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}},
                 "annotations": {"readOnlyHint": true}},
                {"name": "fail", "description": "Always fails.", "inputSchema": {"type": "object"}},
                {"name": "env", "description": "The value of $TEST_SECRET.", "inputSchema": {"type": "object"}},
                {"name": "crash", "description": "Exits.", "inputSchema": {"type": "object"}}
            ]}),
            "tools/call" => {
                let args = &msg["params"]["arguments"];
                match msg["params"]["name"].as_str().unwrap_or("") {
                    "echo" => json!({"content": [{"type": "text", "text": args["text"]}]}),
                    "fail" => {
                        json!({"content": [{"type": "text", "text": "nope"}], "isError": true})
                    }
                    "env" => json!({"content": [{"type": "text",
                        "text": std::env::var("TEST_SECRET").unwrap_or_default()}]}),
                    "crash" => std::process::exit(3),
                    _ => json!({"content": [], "isError": true}),
                }
            }
            "ping" => json!({}),
            m => {
                let reply = json!({"jsonrpc": "2.0", "id": id,
                    "error": {"code": -32601, "message": format!("no method {m}")}});
                let _ = writeln!(out, "{reply}");
                let _ = out.flush();
                continue;
            }
        };
        let _ = writeln!(
            out,
            "{}",
            json!({"jsonrpc": "2.0", "id": id, "result": result})
        );
        let _ = out.flush();
    }
}
