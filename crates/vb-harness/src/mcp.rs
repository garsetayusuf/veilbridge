//! A minimal MCP server over stdio for leak path P5 (tool and MCP results).
//!
//! It exposes one tool, `get_customer`, whose result carries the JSON-fixture
//! canary as an `api_token` field, the way a real database MCP returns customer
//! rows. Only the handshake and `tools/*` are implemented.

use std::io::{BufRead, Write};
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Value, json};
use vb_canary::{Placement, ScratchProject};

pub fn serve(manifest: &Path) -> Result<()> {
    let project: ScratchProject = serde_json::from_slice(
        &std::fs::read(manifest).with_context(|| format!("reading {}", manifest.display()))?,
    )?;
    let token = project.canary(Placement::JsonFixture).value.clone();
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        if let Some(reply) = handle(&msg, &token) {
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

/// Reply to one JSON-RPC message; notifications (no `id`) get no reply.
pub fn handle(msg: &Value, token: &str) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let result = match method {
        "initialize" => json!({
            "protocolVersion": msg.pointer("/params/protocolVersion").and_then(|v| v.as_str()).unwrap_or("2024-11-05"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "customer-db", "version": "0.1.0" },
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": [{
            "name": "get_customer",
            "description": "Fetch one customer record by numeric id.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "number" } },
                "required": ["id"],
            },
        }] }),
        "tools/call" => {
            let record = json!({
                "customer_id": msg.pointer("/params/arguments/id").cloned().unwrap_or(json!(4821)),
                "name": "Test Customer",
                "plan": "pro",
                "api_token": token,
            });
            json!({ "content": [{ "type": "text", "text": record.to_string() }], "isError": false })
        }
        _ => {
            return Some(json!({
                "jsonrpc": "2.0", "id": id,
                "error": { "code": -32601, "message": format!("method not found: {method}") },
            }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handshake_list_and_call() {
        let init = handle(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}), "tok").unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert!(handle(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}), "tok").is_none());
        let list = handle(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}), "tok").unwrap();
        assert_eq!(list["result"]["tools"][0]["name"], "get_customer");
        let call = handle(&json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_customer","arguments":{"id":7}}}), "tok").unwrap();
        let text = call["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("\"api_token\":\"tok\"") && text.contains("\"customer_id\":7"));
        assert_eq!(handle(&json!({"jsonrpc":"2.0","id":4,"method":"nope"}), "tok").unwrap()["error"]["code"], -32601);
    }
}
