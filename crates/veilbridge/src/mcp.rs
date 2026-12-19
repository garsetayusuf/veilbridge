//! `veilbridge serve mcp`: a small MCP server (JSON-RPC over standard input and output) whose tools
//! hand an agent sanitized copies of what it asks for.
//!
//! Where an agent's hooks can only block a read, the agent still needs the file's content to do
//! its work. `read_file` returns it with every secret replaced by a placeholder, so the agent
//! can carry on with the variable names, the structure and the placeholders, and never the
//! values. Every tool fails closed: if the daemon cannot check the text, the agent gets an
//! error and no text.

use std::io::{BufRead, Write};
use std::path::Path;

use serde_json::{Value, json};
use vb_ipc::{Body, ExecData, Outcome, SanitizeData, SecretListData};

use crate::hook::Daemon;

const PROTOCOL: &str = "2024-11-05";
/// The largest file `read_file` returns: what one daemon message holds.
const MAX_FILE: u64 = 3 * 1024 * 1024;

pub struct Server<'a> {
    pub daemon: &'a mut dyn Daemon,
    /// The folder paths are resolved against, and the project the daemon knows secrets under.
    pub project: std::path::PathBuf,
    pub session: String,
}

/// Serve until the client closes standard input.
pub fn serve(input: impl BufRead, mut output: impl Write, server: &mut Server) -> std::io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = server.handle(&line) {
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
    Ok(())
}

impl Server<'_> {
    /// One JSON-RPC message in, the reply (if it needs one) out.
    pub fn handle(&mut self, line: &str) -> Option<Value> {
        let Ok(msg) = serde_json::from_str::<Value>(line) else {
            return Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}}));
        };
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        // A notification has no id and gets no reply.
        let id = match (id, method) {
            (Some(id), _) => id,
            (None, _) => return None,
        };
        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or(PROTOCOL),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "veilbridge", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Use read_file instead of reading files that may hold credentials: it returns the file with secrets replaced by placeholders such as <S1>. To run a command that needs a real secret, use the exec tool with the placeholder in its arguments; the value is restored only inside that command and its output comes back sanitized."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tool_list() })),
            "tools/call" => Ok(self.call(&msg["params"])),
            _ => Err((-32601, format!("method not found: {method}"))),
        };
        Some(match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err((code, message)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
        })
    }

    fn call(&mut self, params: &Value) -> Value {
        let args = &params["arguments"];
        let outcome = match params["name"].as_str() {
            Some("read_file") => self.read_file(args),
            Some("list_secrets") => self.list_secrets(),
            Some("exec") => self.exec(args),
            Some(other) => Err(format!("no tool called {other}")),
            None => Err("a tool call needs a name".into()),
        };
        match outcome {
            Ok(text) => json!({ "content": [{ "type": "text", "text": text }], "isError": false }),
            Err(why) => json!({ "content": [{ "type": "text", "text": why }], "isError": true }),
        }
    }

    fn read_file(&mut self, args: &Value) -> Result<String, String> {
        let path = args["path"].as_str().ok_or("read_file needs a path")?;
        let full = if Path::new(path).is_absolute() { Path::new(path).to_path_buf() } else { self.project.join(path) };
        if matches!(crate::tamper::classify(&full.display().to_string()), Some(crate::tamper::Class::Secret)) {
            return Err("Veilbridge will not read its own key, vault or socket.".into());
        }
        let meta = std::fs::symlink_metadata(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
        if meta.file_type().is_symlink() {
            // A link can point anywhere; resolve it, and check the real path against the same rule.
            let real = std::fs::canonicalize(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
            if matches!(crate::tamper::classify(&real.display().to_string()), Some(crate::tamper::Class::Secret)) {
                return Err("Veilbridge will not read its own key, vault or socket.".into());
            }
        }
        let meta = std::fs::metadata(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
        if !meta.is_file() {
            return Err(format!("{path} is not a file"));
        }
        if meta.len() > MAX_FILE {
            return Err(format!("{path} is over {} MB; read a part of it with a narrower command", MAX_FILE / 1024 / 1024));
        }
        let bytes = std::fs::read(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
        let text = String::from_utf8(bytes).map_err(|_| format!("{path} is not text"))?;
        let (offset, limit) = (args["offset"].as_u64().unwrap_or(0) as usize, args["limit"].as_u64().map(|l| l as usize));
        let text: String = match limit {
            Some(l) => text.lines().skip(offset).take(l).collect::<Vec<_>>().join("\n"),
            None if offset > 0 => text.lines().skip(offset).collect::<Vec<_>>().join("\n"),
            None => text,
        };
        self.sanitize(&text)
    }

    fn sanitize(&mut self, text: &str) -> Result<String, String> {
        let outcome = self
            .daemon
            .call(Body::Sanitize { project: self.project.display().to_string(), session: self.session.clone(), text: text.into() })
            .map_err(|e| format!("Veilbridge could not check the text for secrets ({e}), so nothing was returned."))?;
        outcome.into_data::<SanitizeData>().map(|d| d.text).map_err(|(code, _)| format!("Veilbridge could not check the text for secrets ({code}), so nothing was returned."))
    }

    fn exec(&mut self, args: &Value) -> Result<String, String> {
        let argv: Vec<String> = args["argv"]
            .as_array()
            .ok_or("exec needs an argv array")?
            .iter()
            .map(|a| a.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>()
            .ok_or("exec arguments must be strings")?;
        if argv.is_empty() {
            return Err("exec needs a command".into());
        }
        let env: Vec<(String, String)> = args
            .get("env")
            .and_then(Value::as_object)
            .map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect())
            .unwrap_or_default();
        let cwd = match args.get("cwd").and_then(Value::as_str) {
            Some(c) if Path::new(c).is_absolute() => c.to_string(),
            Some(c) => self.project.join(c).display().to_string(),
            None => self.project.display().to_string(),
        };
        let project = self.project.display().to_string();
        let outcome = self
            .daemon
            .call(Body::Exec { project: project.clone(), session: self.session.clone(), cwd: cwd.clone(), argv: argv.clone(), env: env.clone() })
            .map_err(|e| format!("Veilbridge could not run the command ({e}), so nothing was executed."))?;
        let outcome = match outcome {
            Outcome::Err { code, message } if code == vb_ipc::code::APPROVAL_REQUIRED => {
                let id = crate::approval_request_id(&message).ok_or("Veilbridge asked for approval without a request id.")?;
                let timeout: u64 = std::env::var("VEILBRIDGE_APPROVAL_TIMEOUT_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(120);
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout);
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    let status = self
                        .daemon
                        .call(Body::ApprovalStatus { approval_id: id })
                        .map_err(|e| format!("Veilbridge could not check approval request {id} ({e})."))?;
                    let status = status.into_data::<vb_ipc::ApprovalData>().map_err(|(code, _)| format!("Veilbridge could not check approval request {id} ({code})."))?;
                    match status.status.as_str() {
                        "approved" => break,
                        "denied" | "expired" => return Err(format!("The user {} the request to restore values (approval {id}); nothing was executed.", status.status)),
                        _ if std::time::Instant::now() >= deadline => {
                            return Err(format!("Approval request {id} timed out after {timeout}s; nothing was executed. The user can approve it in the dashboard Approvals page, then retry."));
                        }
                        _ => {}
                    }
                }
                self.daemon
                    .call(Body::ExecApproved { approval_id: id, project, session: self.session.clone(), cwd, argv, env })
                    .map_err(|e| format!("Veilbridge could not run the command ({e}), so nothing was executed."))?
            }
            other => other,
        };
        let data = outcome.into_data::<ExecData>().map_err(|(code, message)| format!("Veilbridge refused the command ({code} {message}), so nothing was executed."))?;
        let mut text = data.stdout;
        if !data.stderr.is_empty() {
            text.push_str(&data.stderr);
        }
        if data.exit_code != 0 {
            return Err(format!("exit code {}\n{text}", data.exit_code));
        }
        Ok(text)
    }

    fn list_secrets(&mut self) -> Result<String, String> {
        let outcome = self.daemon.call(Body::SecretList).map_err(|e| format!("the daemon is not reachable ({e})"))?;
        let list = outcome.into_data::<SecretListData>().map_err(|(code, _)| format!("the daemon refused ({code})"))?;
        if list.secrets.is_empty() {
            return Ok("No secrets are registered.".into());
        }
        Ok(list.secrets.iter().map(|s| format!("{} (from {})", s.name, s.sources.join(", "))).collect::<Vec<_>>().join("\n"))
    }
}

fn tool_list() -> Value {
    json!([
        {
            "name": "read_file",
            "description": "Read a text file with every secret (API keys, passwords, tokens, private keys) replaced by a placeholder such as <S1>. Use this for .env files, config and anything that may hold credentials.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "File path, relative to the project or absolute." },
                    "offset": { "type": "integer", "description": "Lines to skip from the start." },
                    "limit": { "type": "integer", "description": "Most lines to return." }
                },
                "required": ["path"]
            }
        },
        {
            "name": "list_secrets",
            "description": "List the names and sources of the secrets Veilbridge protects. Never returns values.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "exec",
            "description": "Run a command with placeholder arguments or environment values (such as <S1> or $VB{<S1>}) resolved to the real secret inside the command only. Its output comes back with secrets replaced by placeholders again.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "argv": { "type": "array", "items": { "type": "string" }, "description": "Command and arguments, e.g. [\"psql\", \"<S1>\", \"-c\", \"select 1\"]." },
                    "env": { "type": "object", "description": "Extra environment for the command, NAME to value (values may reference placeholders)." },
                    "cwd": { "type": "string", "description": "Working directory (default: the project)." }
                },
                "required": ["argv"]
            }
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use vb_ipc::Outcome;

    struct Fake(Result<Outcome, String>);
    impl Daemon for Fake {
        fn call(&mut self, _b: Body) -> Result<Outcome, String> {
            self.0.clone()
        }
    }

    fn ask(server: &mut Server, v: Value) -> Value {
        server.handle(&v.to_string()).expect("a reply")
    }

    #[test]
    fn the_handshake_lists_the_tools_and_notifications_get_no_reply() {
        let mut d = Fake(Err("unused".into()));
        let mut s = Server { daemon: &mut d, project: ".".into(), session: "s".into() };
        let init = ask(&mut s, json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}));
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert!(init["result"]["capabilities"]["tools"].is_object());
        assert!(s.handle(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        let tools = ask(&mut s, json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
        let names: Vec<_> = tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["read_file", "list_secrets", "exec"]);
        assert_eq!(ask(&mut s, json!({"jsonrpc":"2.0","id":3,"method":"nope"}))["error"]["code"], -32601);
        assert_eq!(s.handle("not json").unwrap()["error"]["code"], -32700);
    }

    #[test]
    fn a_daemon_that_cannot_answer_means_no_text() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.txt"), "KEY=super-secret-value-123456\n").unwrap();
        let mut dm = Fake(Err("the daemon is not running".into()));
        let mut s = Server { daemon: &mut dm, project: d.path().into(), session: "s".into() };
        let r = ask(&mut s, json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"read_file","arguments":{"path":"a.txt"}}}));
        assert_eq!(r["result"]["isError"], true);
        assert!(!r.to_string().contains("super-secret"), "{r}");
    }

    #[test]
    fn files_that_are_not_readable_text_are_refused() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("bin"), [0xff, 0xfe, 0x00]).unwrap();
        std::fs::write(d.path().join("root.key"), "k").unwrap();
        let mut dm = Fake(Err("x".into()));
        let mut s = Server { daemon: &mut dm, project: d.path().into(), session: "s".into() };
        for (path, want) in [("bin", "not text"), (".", "not a file"), ("missing", "cannot read"), ("root.key", "own key")] {
            let r = ask(&mut s, json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"read_file","arguments":{"path":path}}}));
            assert_eq!(r["result"]["isError"], true, "{path}");
            assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains(want), "{path}: {r}");
        }
    }
}
