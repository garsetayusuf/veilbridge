//! Telling Codex to trust the hooks Veilbridge installed.
//!
//! Codex does not run a hook from its `hooks.json` until the user has trusted that
//! hook's exact content: it records a hash under `[hooks.state."<key>"]` in `config.toml`
//! and skips the hook, silently, when the hash is missing or no longer matches. So an
//! install that only wrote `hooks.json` would protect nothing. Running `install-hooks`
//! is the user asking for these hooks, so it trusts exactly the entries Veilbridge
//! wrote, and no others, using the keys and hashes Codex itself reports.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

/// How long to wait for `codex app-server` to answer.
const WAIT: Duration = Duration::from_secs(20);

/// Our hooks, as Codex lists them: its key for each, and the hash it expects.
pub struct Listed {
    pub key: String,
    pub hash: String,
    /// Codex's word for it: `trusted`, `untrusted`, `modified` or `managed`.
    pub status: String,
}

/// Ask Codex which hooks it sees and trust the ones Veilbridge installed. Returns how many.
pub fn trust_our_hooks(codex_home: &Path) -> Result<usize> {
    let ours = list_our_hooks(codex_home)?;
    if ours.is_empty() {
        bail!("Codex did not list any Veilbridge hook");
    }
    write_trust(&codex_home.join("config.toml"), &ours)?;
    Ok(ours.len())
}

pub fn list_our_hooks(codex_home: &Path) -> Result<Vec<Listed>> {
    let mut child = Command::new("codex")
        .arg("app-server")
        .env("CODEX_HOME", codex_home)
        .current_dir(codex_home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot start `codex app-server` (is Codex installed and on PATH?)")?;
    let result = (|| {
        let mut stdin = child.stdin.take().context("no stdin")?;
        let stdout = child.stdout.take().context("no stdout")?;
        let (tx, rx) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(std::result::Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let cwd = codex_home.display().to_string();
        let requests = [
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"veilbridge","version":env!("CARGO_PKG_VERSION")},"capabilities":{}}}),
            json!({"jsonrpc":"2.0","method":"initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"hooks/list","params":{"cwds":[cwd]}}),
        ];
        for r in requests {
            writeln!(stdin, "{r}")?;
        }
        stdin.flush()?;
        loop {
            let line = rx.recv_timeout(WAIT).context("Codex did not answer in time")?;
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if v.get("id") == Some(&json!(2)) {
                if let Some(err) = v.get("error") {
                    bail!("Codex refused the request: {err}");
                }
                return Ok(parse_listing(&v));
            }
        }
    })();
    let _ = child.kill();
    let _ = child.wait();
    result
}

/// The Veilbridge hooks in a `hooks/list` response.
pub fn parse_listing(response: &Value) -> Vec<Listed> {
    let mut out = Vec::new();
    let entries = response.pointer("/result/data").and_then(Value::as_array).cloned().unwrap_or_default();
    for entry in entries {
        for h in entry.get("hooks").and_then(Value::as_array).into_iter().flatten() {
            let command = h.get("command").and_then(Value::as_str).unwrap_or("");
            let from_hooks_json = h.get("sourcePath").and_then(Value::as_str).is_some_and(|p| p.ends_with("hooks.json"));
            if !(from_hooks_json && command.trim_end().ends_with("hook codex")) {
                continue;
            }
            if let (Some(key), Some(hash)) = (h.get("key").and_then(Value::as_str), h.get("currentHash").and_then(Value::as_str))
                && !out.iter().any(|l: &Listed| l.key == key)
            {
                out.push(Listed { key: key.into(), hash: hash.into(), status: h.get("trustStatus").and_then(Value::as_str).unwrap_or("unknown").into() });
            }
        }
    }
    out
}

/// Record each hash under `hooks.state.<key>.trusted_hash`, keeping everything else in the file.
pub fn write_trust(config: &Path, hooks: &[Listed]) -> Result<()> {
    let text = if config.exists() { std::fs::read_to_string(config).with_context(|| format!("cannot read {}", config.display()))? } else { String::new() };
    let mut doc: toml_edit::DocumentMut = text.parse().with_context(|| format!("{} is not valid TOML, so it was left untouched", config.display()))?;
    if config.exists() {
        let backup = config.with_extension("toml.veilbridge-backup");
        if !backup.exists() {
            std::fs::copy(config, &backup).with_context(|| format!("cannot back up {}", config.display()))?;
        }
    }
    let root = doc.as_table_mut();
    let hooks_table = root.entry("hooks").or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()));
    let hooks_table = hooks_table.as_table_mut().context("`hooks` in config.toml is not a table")?;
    hooks_table.set_implicit(true);
    let state = hooks_table.entry("state").or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()));
    let state = state.as_table_mut().context("`hooks.state` in config.toml is not a table")?;
    state.set_implicit(true);
    for h in hooks {
        let entry = state.entry(&h.key).or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()));
        let entry = entry.as_table_mut().with_context(|| format!("hooks.state.{} is not a table", h.key))?;
        entry["trusted_hash"] = toml_edit::value(h.hash.as_str());
    }
    if let Some(dir) = config.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = config.with_extension("toml.veilbridge-tmp");
    std::fs::write(&tmp, doc.to_string())?;
    std::fs::rename(&tmp, config)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listing() -> Value {
        json!({"id":2,"result":{"data":[{"cwd":"/x","warnings":[],"errors":[],"hooks":[
            {"key":"/h/.codex/hooks.json:pre_tool_use:0:0","command":"'/v/veilbridge' --home '/h' hook codex","sourcePath":"/h/.codex/hooks.json","currentHash":"sha256:aa"},
            {"key":"/h/.codex/hooks.json:pre_tool_use:1:0","command":"/usr/bin/other-hook","sourcePath":"/h/.codex/hooks.json","currentHash":"sha256:bb"},
            {"key":"/p/.codex/hooks.json:pre_tool_use:0:0","command":"'/v/veilbridge' hook codex","sourcePath":"/p/.codex/hooks.json","currentHash":"sha256:cc"}
        ]}]}})
    }

    #[test]
    fn only_veilbridge_hooks_are_picked_from_the_listing() {
        let l = parse_listing(&listing());
        let keys: Vec<_> = l.iter().map(|x| x.key.as_str()).collect();
        assert_eq!(keys, vec!["/h/.codex/hooks.json:pre_tool_use:0:0", "/p/.codex/hooks.json:pre_tool_use:0:0"]);
    }

    #[test]
    fn trust_is_written_next_to_the_existing_config_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("config.toml");
        std::fs::write(&cfg, "model = \"x\"\n\n[features]\nhooks = true\n").unwrap();
        let hooks = parse_listing(&listing());
        write_trust(&cfg, &hooks).unwrap();
        write_trust(&cfg, &hooks).unwrap();
        let text = std::fs::read_to_string(&cfg).unwrap();
        assert!(text.contains("model = \"x\"") && text.contains("[features]"));
        let doc: toml_edit::DocumentMut = text.parse().unwrap();
        assert_eq!(doc["hooks"]["state"]["/h/.codex/hooks.json:pre_tool_use:0:0"]["trusted_hash"].as_str(), Some("sha256:aa"));
        assert_eq!(text.matches("trusted_hash").count(), 2);
        assert!(cfg.with_extension("toml.veilbridge-backup").exists());
    }

    #[test]
    fn a_config_that_is_not_toml_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("config.toml");
        std::fs::write(&cfg, "not = [valid").unwrap();
        assert!(write_trust(&cfg, &parse_listing(&listing())).is_err());
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), "not = [valid");
    }
}
