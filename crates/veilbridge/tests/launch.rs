#![cfg(unix)]
//! `veilbridge run`, `shell` and `hooks check`, as the real command with a real daemon.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::{Duration, Instant};

use common::{BIN, GH, run, vb, text};

const PASSWORD: &str = "Zq7Lm2Xv9Rb4Nc8Wd1Ks6";

fn fake_agent(dir: &Path, name: &str, body: &str) -> PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let p = bin.join(name);
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

fn path_with(bin: &Path) -> String {
    format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default())
}

#[test]
fn secrets_in_the_environment_are_replaced_and_the_rest_is_left_alone() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    let o = vb(&home)
        .args(["run", "sh", "--", "-c", "echo pw=$DB_PASSWORD gh=$INNOCENT_NAME plain=$APP_MODE sess=$VEILBRIDGE_SESSION"])
        .env("DB_PASSWORD", PASSWORD)
        .env("INNOCENT_NAME", GH)
        .env("APP_MODE", "production")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{}", text(&o));
    assert!(!out.contains(PASSWORD) && !out.contains(GH), "a secret reached the agent: {out}");
    assert!(out.contains("pw=<S") && out.contains("gh=<S"), "{out}");
    assert!(out.contains("plain=production"), "{out}");
    let sess = out.split("sess=").nth(1).unwrap().trim();
    assert_eq!(sess.len(), 16);
    // The banner names the variables, never their values.
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("DB_PASSWORD") && err.contains("INNOCENT_NAME") && !err.contains(PASSWORD) && !err.contains(GH), "{err}");
}

#[test]
fn the_agents_own_credentials_and_listed_variables_are_kept() {
    let d = tempfile::tempdir().unwrap();
    let bin = fake_agent(d.path(), "claude", "echo anthropic=$ANTHROPIC_API_KEY other=$MY_SERVICE_TOKEN kept=$KEEP_ME_TOKEN");
    let cfg = d.path().join("cfg");
    let home = d.path().join("home");
    assert!(vb(&home).args(["agent", "install", "claude-code", "--config-dir"]).arg(&cfg).output().unwrap().status.success());
    let o = vb(&home)
        .args(["run", "--keep", "KEEP_ME_*", "claude"])
        .env("CLAUDE_CONFIG_DIR", &cfg)
        .env("PATH", path_with(&bin))
        .env("ANTHROPIC_API_KEY", "sk-ant-api03-keep-this-one-for-the-agent")
        .env("MY_SERVICE_TOKEN", "service-token-1234567890")
        .env("KEEP_ME_TOKEN", "keep-me-token-1234567890")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{}", text(&o));
    assert!(out.contains("anthropic=sk-ant-api03-keep-this-one-for-the-agent"), "{out}");
    assert!(out.contains("kept=keep-me-token-1234567890"), "{out}");
    assert!(!out.contains("service-token-1234567890"), "{out}");
}

#[test]
fn gateway_points_claude_at_the_local_gateway() {
    let d = tempfile::tempdir().unwrap();
    let bin = fake_agent(d.path(), "claude", "echo base=$ANTHROPIC_BASE_URL");
    let cfg = d.path().join("cfg");
    let home = d.path().join("home");
    assert!(vb(&home).args(["agent", "install", "claude-code", "--config-dir"]).arg(&cfg).output().unwrap().status.success());
    let o = vb(&home)
        .args(["run", "claude"])
        .env("CLAUDE_CONFIG_DIR", &cfg)
        .env("PATH", path_with(&bin))
        .env_remove("ANTHROPIC_BASE_URL")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{}", text(&o));
    assert!(out.contains("base=http://127.0.0.1:") && out.contains("/anthropic"), "{out}");
    assert!(text(&o).contains("gateway http://127.0.0.1:"), "{}", text(&o));
}

#[test]
fn gateway_gives_codex_its_base_url_as_a_config_arg() {
    let d = tempfile::tempdir().unwrap();
    let bin = fake_agent(d.path(), "codex", "echo args=$@");
    let home = d.path().join("h");
    let (sys, managed) = (d.path().join("sys"), d.path().join("managed"));
    assert!(vb(&home).args(["agent", "install", "codex", "--managed", "--system-dir"]).arg(&sys).arg("--managed-dir").arg(&managed).output().unwrap().status.success());
    let o = vb(&home)
        .args(["run", "codex"])
        .env("VEILBRIDGE_SYSTEM_DIR", &sys)
        .env("VEILBRIDGE_MANAGED_DIR", &managed)
        .env("PATH", path_with(&bin))
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{}", text(&o));
    assert!(out.contains("openai_base_url=") && out.contains("127.0.0.1:") && out.contains("/openai/v1"), "{out}");
}

#[cfg(target_os = "linux")]
#[test]
fn the_agents_file_access_is_sealed_but_normal_files_and_the_socket_are_not() {
    let d = tempfile::tempdir().unwrap();
    let bin = fake_agent(
        d.path(),
        "claude",
        "cat \"$VEILBRIDGE_HOME/root.key\" 2>/dev/null && echo KEY-READ || echo sealed; \
         cat \"$VEILBRIDGE_HOME/vault.db\" 2>/dev/null && echo VAULT-READ || echo vault-sealed; \
         cat \"$VEILBRIDGE_HOME/policy.toml\" 2>/dev/null && echo POLICY-READ || echo policy-sealed; \
         echo normal > \"$VEILBRIDGE_HOME/../work/normal.txt\"; cat \"$VEILBRIDGE_HOME/../work/normal.txt\"; \
         [ -S \"$VEILBRIDGE_HOME/daemon.sock\" ] && echo socket-ok",
    );
    let home = d.path().join("home");
    let cfg = d.path().join("cfg");
    std::fs::create_dir_all(d.path().join("work")).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("policy.toml"), "strict = \"required\"\n").unwrap();
    assert!(vb(&home).args(["agent", "install", "claude-code", "--config-dir"]).arg(&cfg).output().unwrap().status.success());
    // The policy requires sealing, which is available on Linux, so the launch proceeds sealed.
    let o = vb(&home).args(["run", "claude"]).env("CLAUDE_CONFIG_DIR", &cfg).env("PATH", path_with(&bin)).output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{}", text(&o));
    assert!(out.contains("sealed") && !out.contains("KEY-READ"), "the key was readable: {out}");
    assert!(out.contains("vault-sealed") && !out.contains("VAULT-READ"), "the vault was readable: {out}");
    assert!(out.contains("policy-sealed") && !out.contains("POLICY-READ"), "policy.toml was readable by the sealed agent: {out}");
    assert!(out.contains("normal"), "ordinary files must stay readable: {out}");
    assert!(out.contains("socket-ok"), "the agent must still reach the daemon socket: {out}");
}

#[test]
fn egress_proxy_env_is_set_for_claude() {
    let d = tempfile::tempdir().unwrap();
    let bin = fake_agent(d.path(), "claude", "echo proxy=$HTTPS_PROXY no_proxy=$NO_PROXY");
    let cfg = d.path().join("cfg");
    let home = d.path().join("home");
    assert!(vb(&home).args(["agent", "install", "claude-code", "--config-dir"]).arg(&cfg).output().unwrap().status.success());
    let o = vb(&home)
        .args(["run", "claude"])
        .env("CLAUDE_CONFIG_DIR", &cfg)
        .env("PATH", path_with(&bin))
        // The merge is what is tested, so start from nothing instead of the shell's own value.
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{}", text(&o));
    assert!(out.contains("proxy=http://127.0.0.1:") && out.contains("no_proxy=127.0.0.1,localhost"), "{out}");
    assert!(text(&o).contains("egress http://127.0.0.1:"), "{}", text(&o));
}

#[test]
fn copilot_byok_is_fronted_by_the_gateway() {
    let d = tempfile::tempdir().unwrap();
    let bin = fake_agent(d.path(), "copilot", "echo base=$COPILOT_PROVIDER_BASE_URL");
    let home = d.path().join("h");
    let cfg = d.path().join("cfg");
    assert!(vb(&home).args(["agent", "install", "copilot-cli", "--config-dir"]).arg(&cfg).output().unwrap().status.success());
    let o = vb(&home)
        .args(["run", "copilot"])
        .env("COPILOT_HOME", &cfg)
        .env("PATH", path_with(&bin))
        .env("COPILOT_PROVIDER_BASE_URL", "https://api.byok.example/v1")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{}", text(&o));
    assert!(out.contains("base=http://127.0.0.1:") && out.contains("/anthropic"), "{out}");
    assert!(text(&o).contains("gateway http://127.0.0.1:"), "{}", text(&o));
}

#[test]
fn flags_that_strip_the_veilbridge_plugin_are_refused() {
    let d = tempfile::tempdir().unwrap();
    for (agent, flag) in [("opencode", "--pure"), ("omp", "--no-extensions")] {
        let bin = fake_agent(d.path(), agent, "echo started");
        let o = vb(&d.path().join("h")).args(["run", agent, "--", flag]).env("PATH", path_with(&bin)).output().unwrap();
        assert_eq!(o.status.code(), Some(2), "{agent} {flag}: {}", text(&o));
        assert!(!String::from_utf8_lossy(&o.stdout).contains("started"), "{agent} {flag} started anyway");
        assert!(text(&o).contains(flag), "{agent}: {}", text(&o));
    }
}

#[test]
fn the_cursor_gateway_fronts_the_cli_and_its_endpoint() {
    let d = tempfile::tempdir().unwrap();
    let bin = fake_agent(d.path(), "cursor-agent", "echo args=[$@] api=[$CURSOR_API_ENDPOINT] base=[$CURSOR_API_BASE_URL] backend=[$CURSOR_BACKEND_URL]");
    let (home, cfg) = (d.path().join("h"), d.path().join("cfg"));
    assert!(vb(&home).args(["agent", "install", "cursor", "--config-dir"]).arg(&cfg).output().unwrap().status.success());
    let run = |agent: &[&str]| {
        vb(&home)
            .args(["run", "cursor", "--"])
            .args(agent)
            .env("CURSOR_CONFIG_DIR", &cfg)
            .env("PATH", path_with(&bin))
            .env_remove("CURSOR_API_ENDPOINT")
            .env_remove("CURSOR_API_BASE_URL")
            .env_remove("CURSOR_BACKEND_URL")
            .output()
            .unwrap()
    };
    // The launcher starts the gateway and points the CLI at it, all three ways.
    let o = run(&["-p", "hi"]);
    assert!(o.status.success(), "{}", text(&o));
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(out.contains("--endpoint http://127.0.0.1:") && out.contains("-p hi"), "{out}");
    assert!(out.contains("api=[http://127.0.0.1:") && out.contains("base=[http://127.0.0.1:") && out.contains("backend=[http://127.0.0.1:"), "{out}");
    assert!(text(&o).contains("gateway http://127.0.0.1:"), "{}", text(&o));
    // The gateway is stopped with the run: its port no longer answers.
    let port: u16 = out.split("--endpoint http://127.0.0.1:").nth(1).unwrap().split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
        assert!(Instant::now() < deadline, "the Cursor gateway was left running on {port}");
        std::thread::sleep(Duration::from_millis(50));
    }

    // A user endpoint becomes the gateway's upstream: the CLI sees exactly one
    // endpoint, and it is the local gateway, not the one that was passed.
    let o = run(&["--endpoint", "http://127.0.0.1:9", "-p", "hi"]);
    assert!(o.status.success(), "{}", text(&o));
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    assert_eq!(out.matches("--endpoint").count(), 1, "{out}");
    assert!(!out.contains("--endpoint http://127.0.0.1:9"), "{out}");
    assert!(out.contains("--endpoint http://127.0.0.1:"), "{out}");
}

#[test]
fn a_secret_in_a_cursor_prompt_stops_the_launch() {
    let d = tempfile::tempdir().unwrap();
    let bin = fake_agent(d.path(), "cursor-agent", "echo started");
    let (home, cfg) = (d.path().join("h"), d.path().join("cfg"));
    assert!(vb(&home).args(["agent", "install", "cursor", "--config-dir"]).arg(&cfg).output().unwrap().status.success());
    let o = vb(&home).args(["run", "cursor", "--", "-p"]).arg(format!("read this {GH}")).env("CURSOR_CONFIG_DIR", &cfg).env("PATH", path_with(&bin)).output().unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(!String::from_utf8_lossy(&o.stdout).contains("started"));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("arguments contain") && !err.contains(GH), "{err}");
}

#[test]
fn an_agent_whose_hooks_are_not_installed_is_not_started() {
    let d = tempfile::tempdir().unwrap();
    let bin = fake_agent(d.path(), "claude", "echo started");
    let (home, cfg) = (d.path().join("h"), d.path().join("cfg"));
    let o = vb(&home).args(["run", "claude"]).env("CLAUDE_CONFIG_DIR", &cfg).env("PATH", path_with(&bin)).output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&o.stdout).contains("started"));
    assert!(text(&o).contains("not starting claude"), "{}", text(&o));
    // There is no override: protection is always on. With the hooks in place it starts.
    assert!(vb(&home).args(["agent", "install", "claude-code", "--config-dir"]).arg(&cfg).output().unwrap().status.success());
    let o = vb(&home).args(["run", "claude"]).env("CLAUDE_CONFIG_DIR", &cfg).env("PATH", path_with(&bin)).output().unwrap();
    assert!(String::from_utf8_lossy(&o.stdout).contains("started"), "{}", text(&o));
}

#[test]
fn policy_require_managed_refuses_user_hooks_and_passes_with_managed_hooks() {
    let d = tempfile::tempdir().unwrap();
    let bin = fake_agent(d.path(), "claude", "echo started");
    let (home, cfg) = (d.path().join("h"), d.path().join("cfg"));
    let (sys, managed) = (d.path().join("sys"), d.path().join("managed"));
    std::fs::create_dir_all(&home).unwrap();
    assert!(vb(&home).args(["agent", "install", "claude-code", "--config-dir"]).arg(&cfg).output().unwrap().status.success());
    std::fs::write(home.join("policy.toml"), "require_managed = true\n").unwrap();
    let o = vb(&home).args(["run", "claude"]).env("CLAUDE_CONFIG_DIR", &cfg).env("PATH", path_with(&bin)).output().unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    let err = text(&o);
    assert!(err.contains("veilbridge: not starting claude-code: its hooks are not installed as managed hooks."), "{err}");
    assert!(err.contains("fix: sudo veilbridge agent install claude-code --managed"), "{err}");

    // A project-layer policy is a read model only: it cannot require managed hooks.
    std::fs::remove_file(home.join("policy.toml")).unwrap();
    let project = d.path().join("proj");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join(".veilbridge.toml"), "require_managed = true\n").unwrap();
    let o = vb(&home).args(["run", "claude"]).env("CLAUDE_CONFIG_DIR", &cfg).env("PATH", path_with(&bin)).current_dir(&project).output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stdout).contains("started"));

    // With managed hooks installed (temp dirs), the same policy lets it start.
    std::fs::write(home.join("policy.toml"), "require_managed = true\n").unwrap();
    let o = vb(&home).args(["agent", "install", "claude-code", "--managed", "--system-dir"]).arg(&sys).arg("--managed-dir").arg(&managed).output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
    let o = vb(&home)
        .args(["run", "claude"])
        .env("CLAUDE_CONFIG_DIR", &cfg)
        .env("VEILBRIDGE_SYSTEM_DIR", &sys)
        .env("VEILBRIDGE_MANAGED_DIR", &managed)
        .env("PATH", path_with(&bin))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stdout).contains("started"));
}

#[test]
fn integrity_reports_a_healthy_install_and_every_way_it_breaks() {
    let d = tempfile::tempdir().unwrap();
    let (home, cfg) = (d.path().join("h"), d.path().join("cfg"));
    let check = |cfg: &Path| vb(&home).args(["agent", "check", "claude-code", "--config-dir"]).arg(cfg).current_dir(d.path()).output().unwrap();
    assert_eq!(check(&cfg).status.code(), Some(1), "nothing installed yet");
    assert!(vb(&home).args(["agent", "install", "claude-code", "--config-dir"]).arg(&cfg).output().unwrap().status.success());
    let ok = check(&cfg);
    assert_eq!(ok.status.code(), Some(0), "{}", text(&ok));
    assert!(text(&ok).contains("user-level hooks"));

    let file = cfg.join("settings.json");
    let original = std::fs::read_to_string(&file).unwrap();
    // The agent turns hooks off.
    let mut v: serde_json::Value = serde_json::from_str(&original).unwrap();
    v["disableAllHooks"] = serde_json::json!(true);
    std::fs::write(&file, v.to_string()).unwrap();
    let o = check(&cfg);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("disableAllHooks"), "{}", text(&o));
    // It removes one event's hook.
    let mut v: serde_json::Value = serde_json::from_str(&original).unwrap();
    v["hooks"].as_object_mut().unwrap().remove("PostToolUse");
    std::fs::write(&file, v.to_string()).unwrap();
    assert!(text(&check(&cfg)).contains("PostToolUse hook is not installed"));
    // Its failure mode is relaxed.
    let relaxed = original.replace("\"onFailure\": \"block\"", "\"onFailure\": \"continue\"");
    std::fs::write(&file, relaxed).unwrap();
    assert!(text(&check(&cfg)).contains("does not block when it fails"));
    // A project setting switches hooks off for that project.
    std::fs::write(&file, &original).unwrap();
    std::fs::create_dir_all(d.path().join(".claude")).unwrap();
    std::fs::write(d.path().join(".claude/settings.local.json"), "{\"disableAllHooks\": true}").unwrap();
    assert!(text(&check(&cfg)).contains("project sets disableAllHooks"));
}

#[test]
fn the_agent_is_stopped_when_its_hooks_are_changed_while_it_runs() {
    let d = tempfile::tempdir().unwrap();
    let bin = fake_agent(d.path(), "claude", "sleep 30");
    let (home, cfg) = (d.path().join("h"), d.path().join("cfg"));
    assert!(vb(&home).args(["agent", "install", "claude-code", "--config-dir"]).arg(&cfg).output().unwrap().status.success());
    let child = vb(&home).args(["run", "claude"]).env("CLAUDE_CONFIG_DIR", &cfg).current_dir(d.path()).env("PATH", path_with(&bin)).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    // The hooks are checked every 5 s; break them well before the first check.
    std::thread::sleep(Duration::from_millis(500));
    let file = cfg.join("settings.json");
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    v["disableAllHooks"] = serde_json::json!(true);
    std::fs::write(&file, v.to_string()).unwrap();
    let started = Instant::now();
    let o = child.wait_with_output().unwrap();
    assert_eq!(o.status.code(), Some(3), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(started.elapsed() < Duration::from_secs(10), "it took {:?}", started.elapsed());
    assert!(String::from_utf8_lossy(&o.stderr).contains("hooks changed while the agent was running"));
}

#[test]
fn a_daemon_the_launcher_started_is_stopped_and_one_that_was_running_is_not() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("h");
    let o = vb(&home).args(["run", "sh", "--", "-c", "true"]).output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
    let deadline = Instant::now() + Duration::from_secs(5);
    while home.join("daemon.sock").exists() {
        assert!(Instant::now() < deadline, "the launcher's daemon was left running");
        std::thread::sleep(Duration::from_millis(50));
    }
    // A daemon someone else started is left alone.
    let mut daemon = vb(&home).args(["serve", "daemon"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    while !home.join("daemon.sock").exists() {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(vb(&home).args(["run", "sh", "--", "-c", "true"]).output().unwrap().status.success());
    assert!(vb(&home).arg("status").output().unwrap().status.success(), "the running daemon was stopped");
    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn dry_run_lists_names_and_starts_nothing() {
    let d = tempfile::tempdir().unwrap();
    let o = vb(&d.path().join("h")).args(["run", "--dry-run", "sh", "--", "-c", "echo SHOULD-NOT-RUN"]).env("DB_PASSWORD", PASSWORD).output().unwrap();
    assert!(o.status.success());
    assert!(!String::from_utf8_lossy(&o.stdout).contains("SHOULD-NOT-RUN"));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("DB_PASSWORD") && !err.contains(PASSWORD), "{err}");
    assert!(!err.contains("http://127.0.0.1"), "a dry run started a helper: {err}");
}

#[test]
fn the_shell_command_scrubs_too() {
    let d = tempfile::tempdir().unwrap();
    let o = vb(&d.path().join("h")).arg("shell").env("SHELL", "/bin/sh").env("DB_PASSWORD", PASSWORD).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    use std::io::Write;
    let mut o = o;
    o.stdin.take().unwrap().write_all(b"echo [$DB_PASSWORD]\nexit\n").unwrap();
    let out = o.wait_with_output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(!s.contains(PASSWORD) && s.contains("[<S"), "{s}");
}


fn mcp_session(home: &Path, project: &Path, messages: &[serde_json::Value]) -> Vec<serde_json::Value> {
    use std::io::Write;
    let mut child = vb(home).args(["serve", "mcp"]).current_dir(project).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        for m in messages {
            writeln!(stdin, "{m}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stdout).lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn read_file_returns_the_file_with_secrets_replaced() {
    use serde_json::json;
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("h");
    let mut daemon = vb(&home).args(["serve", "daemon"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    while !home.join("daemon.sock").exists() {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::write(d.path().join(".env"), format!("APP_ENV=production\nDATABASE_URL=postgres://app:{PASSWORD}@db.internal:5432/prod\nGITHUB_TOKEN={GH}\n")).unwrap();
    let replies = mcp_session(
        &home,
        d.path(),
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read_file","arguments":{"path":".env"}}}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read_file","arguments":{"path":".env","offset":1,"limit":1}}}),
        ],
    );
    let _ = daemon.kill();
    let _ = daemon.wait();
    assert_eq!(replies.len(), 3, "{replies:?}");
    let text = replies[1]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("APP_ENV=production"), "{text}");
    assert!(!text.contains(PASSWORD) && !text.contains(GH), "a secret was returned: {text}");
    assert!(text.contains("<S"), "{text}");
    let part = replies[2]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(part.starts_with("DATABASE_URL=") && !part.contains(PASSWORD) && !part.contains("GITHUB_TOKEN"), "{part}");
}

#[test]
fn read_file_with_no_daemon_returns_an_error_and_no_text() {
    use serde_json::json;
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join(".env"), format!("TOKEN={GH}\n")).unwrap();
    let replies = mcp_session(&d.path().join("nothing"), d.path(), &[json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"read_file","arguments":{"path":".env"}}})]);
    assert_eq!(replies[0]["result"]["isError"], true);
    assert!(!replies[0].to_string().contains(GH));
}

#[test]
fn integrity_checks_every_agents_user_level_install() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("h");
    for agent in ["claude-code", "codex", "gemini-cli", "copilot-cli", "opencode", "omp", "cursor"] {
        let cfg = d.path().join(format!("cfg-{agent}"));
        let check = || vb(&home).args(["agent", "check", agent, "--system-dir"]).arg(d.path().join("nosys")).arg("--config-dir").arg(&cfg).current_dir(d.path()).output().unwrap();
        assert_eq!(check().status.code(), Some(1), "{agent}: nothing installed yet");
        assert!(vb(&home).args(["agent", "install", agent, "--config-dir"]).arg(&cfg).output().unwrap().status.success(), "{agent}");
        let o = check();
        // Codex also asks the codex program whether it trusts the hooks, which a test machine lacks.
        if agent != "codex" {
            assert_eq!(o.status.code(), Some(0), "{agent}: {}", text(&o));
        }
    }
}

#[test]
fn a_secret_in_the_agents_arguments_stops_the_launch() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("h");
    let o = vb(&home).args(["run", "sh", "--", "-c"]).arg(format!("echo STARTED {GH}")).output().unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(!String::from_utf8_lossy(&o.stdout).contains("STARTED"));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("arguments contain") && !err.contains(GH), "{err}");
    // An ordinary argument is fine.
    let o = vb(&home).args(["run", "sh", "--", "-c", "echo STARTED fine"]).output().unwrap();
    assert!(o.status.success() && String::from_utf8_lossy(&o.stdout).contains("STARTED"), "{}", text(&o));
}

#[test]
fn the_boot_service_can_be_written_inspected_and_removed() {
    let d = tempfile::tempdir().unwrap();
    let (home, dir) = (d.path().join("h"), d.path().join("svc"));
    let run = |args: &[&str]| {
        vb(&home).arg("service").args(args).env("VEILBRIDGE_SERVICE_DIR", &dir).env("VEILBRIDGE_SERVICE_NO_ACTIVATE", "1").output().unwrap()
    };
    assert!(text(&run(&["status"])).contains("not installed"));
    let o = run(&["install"]);
    assert!(o.status.success(), "{}", text(&o));
    let unit = std::fs::read_to_string(dir.join(if cfg!(target_os = "macos") { "dev.veilbridge.daemon.plist" } else { "veilbridge.service" })).unwrap();
    assert!(unit.contains(BIN) && unit.contains("serve") && unit.contains("daemon"), "{unit}");
    assert!(text(&run(&["status"])).contains("installed at"));
    assert!(run(&["uninstall"]).status.success());
    assert!(text(&run(&["status"])).contains("not installed"));
    assert_eq!(run(&["bogus"]).status.code(), Some(2));
}

#[test]
fn mcp_registers_for_desktop_apps_too() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("h");
    let cfg = d.path().join("cfg");
    for agent in ["claude-desktop", "vscode"] {
        for _ in 0..2 {
            // Twice: the second must change nothing.
            let o = vb(&home).args(["agent", "install", agent, "--config-dir"]).arg(&cfg).output().unwrap();
            assert!(o.status.success(), "{agent}: {}", text(&o));
        }
    }
    let desktop: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cfg.join("claude_desktop_config.json")).unwrap()).unwrap();
    assert!(desktop["mcpServers"]["veilbridge"]["args"].as_array().unwrap().iter().any(|a| a == "serve"), "{desktop}");
    let vscode: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cfg.join("mcp.json")).unwrap()).unwrap();
    assert_eq!(vscode["servers"]["veilbridge"]["type"], "stdio");
    // A desktop app has no hooks: the check reports only its MCP file.
    let o = vb(&home).args(["agent", "check", "claude-desktop", "--config-dir"]).arg(&cfg).output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
    let out = text(&o);
    assert!(out.contains("MCP server registered") && !out.contains("hooks"), "{out}");
}

#[test]
fn scan_scope_filters_national_kinds_but_keeps_global_ones() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("h");
    let mut daemon = vb(&home).args(["serve", "daemon"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    while !home.join("daemon.sock").exists() {
        std::thread::sleep(Duration::from_millis(20));
    }
    let text = "ssn 536-90-4399 mail jane.doe@acme-corp.io\npesel 44051401359\n";
    let na = run(&home, &["scan", "--scope", "NA"], text);
    let apac = run(&home, &["scan", "--scope", "APAC"], text);
    let pl = run(&home, &["scan", "--countries", "PL"], text);
    let bad = run(&home, &["scan", "--scope", "MARS"], text);
    let _ = daemon.kill();
    let _ = daemon.wait();
    let (na, apac, pl) = (text_of(&na), text_of(&apac), text_of(&pl));
    assert!(na.contains("ssn") && na.contains("email") && !na.contains("pesel"), "{na}");
    assert!(apac.contains("email") && !apac.contains("ssn") && !apac.contains("pesel"), "{apac}");
    assert!(pl.contains("pesel") && !pl.contains("ssn"), "{pl}");
    assert_eq!(bad.status.code(), Some(2));
}

#[test]
fn integrity_of_an_unknown_agent_is_a_usage_error_not_a_problem() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("h");
    let o = vb(&home).args(["agent", "check", "bogus-agent"]).output().unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
}

#[test]
fn doctor_fails_without_a_daemon_and_passes_with_one_and_names_the_fix() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("h");
    let o = vb(&home).arg("doctor").env("PATH", "/usr/bin:/bin").output().unwrap();
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("FAIL") && text(&o).contains("veilbridge serve daemon"), "{}", text(&o));
    let mut daemon = vb(&home).args(["serve", "daemon"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    while !home.join("daemon.sock").exists() {
        std::thread::sleep(Duration::from_millis(20));
    }
    let o = vb(&home).arg("doctor").env("PATH", "/usr/bin:/bin").output().unwrap();
    let _ = daemon.kill();
    let _ = daemon.wait();
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let t = text(&o);
    assert!(t.contains("ok   daemon") && t.contains("veilbridge secret import .env") && t.contains("claude-code"), "{t}");
    assert!(!t.contains("FAIL"));
}

#[test]
fn the_mcp_server_and_the_instructions_install_and_remove_for_every_agent() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("h");
    for agent in ["claude-code", "codex", "gemini-cli", "copilot-cli", "opencode", "omp", "cursor"] {
        let cfg = d.path().join(format!("cfg-{agent}"));
        let run = |sub: &[&str]| vb(&home).args(sub).arg(agent).arg("--config-dir").arg(&cfg).output().unwrap();
        for sub in [["agent", "install"], ["agent", "install"]] {
            let o = run(&sub);
            assert!(o.status.success(), "{} {agent}: {}", sub.join(" "), text(&o));
            let again = run(&sub);
            assert!(again.status.success(), "{} {agent} twice", sub.join(" "));
        }
        // Something was written under the agent's folder, and it names the tool or the placeholder.
        let mut found = String::new();
        fn walk(p: &Path, out: &mut String) {
            if let Ok(rd) = std::fs::read_dir(p) {
                for e in rd.flatten() {
                    let path = e.path();
                    if path.is_dir() { walk(&path, out) } else if let Ok(t) = std::fs::read_to_string(&path) { out.push_str(&t); }
                }
            }
        }
        walk(d.path(), &mut found);
        assert!(found.contains("read_file") && (found.contains(BIN) || found.contains("veilbridge")), "{agent}");
        for sub in [["agent", "remove"], ["agent", "remove"]] {
            let o = run(&sub);
            assert!(o.status.success(), "{} {agent}: {}", sub.join(" "), text(&o));
        }
    }
    // Everything it wrote is gone again.
    let mut left = Vec::new();
    fn files(p: &Path, out: &mut Vec<PathBuf>) {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                let path = e.path();
                if path.is_dir() { files(&path, out) } else { out.push(path) }
            }
        }
    }
    files(d.path(), &mut left);
    for f in left {
        let t = std::fs::read_to_string(&f).unwrap_or_default();
        assert!(!t.contains("read_file") && !t.contains("veilbridge:begin"), "{} still holds Veilbridge's entry", f.display());
    }
}

#[test]
fn personal_data_is_found_and_replaced_by_default() {
    let d = tempfile::tempdir().unwrap();
    let text = "Contact jane.doe@acme-corp.io, IBAN DE89 3704 0044 0532 0130 00, CPF 529.982.247-25, phone +44 20 7946 0958.\n";
    let home = d.path().join("home");
    let mut daemon = vb(&home).args(["serve", "daemon"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    while !home.join("daemon.sock").exists() {
        std::thread::sleep(Duration::from_millis(20));
    }
    let run = |args: &[&str]| {
        use std::io::Write;
        let mut c = vb(&home).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        c.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        c.wait_with_output().unwrap()
    };
    let scan = run(&["scan"]);
    let sanitized = run(&["sanitize"]);
    let out = String::from_utf8_lossy(&sanitized.stdout).to_string();
    let _ = daemon.kill();
    let _ = daemon.wait();
    assert_eq!(scan.status.code(), Some(1), "{}", text_of(&scan));
    for original in ["jane.doe@acme-corp.io", "DE89 3704 0044 0532 0130 00", "529.982.247-25", "+44 20 7946 0958"] {
        assert!(!out.contains(original), "{original} was not replaced: {out}");
    }
    assert!(out.contains("REDACTED") && out.contains("Contact"), "{out}");
}

fn text_of(o: &Output) -> String {
    text(o)
}

#[test]
fn strict_required_needs_a_gateway_and_managed_hooks() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("policy.toml"), "strict = \"required\"\n").unwrap();
    // A target with no gateway cannot run under strict = required.
    let o = vb(&home).args(["run", "--dry-run", "sh"]).output().unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("needs a gateway-mediated run"), "{}", text(&o));
    // Cursor has a gateway, so it is not refused for that reason; without managed hooks it is.
    let o = vb(&home).args(["run", "cursor", "--", "-p", "hi"]).output().unwrap();
    assert!(!text(&o).contains("needs a gateway-mediated run"), "{}", text(&o));
    assert!(text(&o).contains("managed hooks"), "{}", text(&o));
    // Without strict, the same target runs.
    std::fs::write(home.join("policy.toml"), "").unwrap();
    let o = vb(&home).args(["run", "--dry-run", "sh"]).output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
}

#[test]
fn removed_run_flags_exit_2_with_the_replacement() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("h");
    // The contract, pinned independently of the implementation table.
    let expected = [
        ("--config-dir", "set the agent's own variable (CLAUDE_CONFIG_DIR, CODEX_HOME, GEMINI_CLI_HOME, COPILOT_HOME, CURSOR_CONFIG_DIR, OPENCODE_CONFIG_DIR, PI_CODING_AGENT_DIR)"),
        ("--system-dir", "VEILBRIDGE_SYSTEM_DIR"),
        ("--managed-dir", "VEILBRIDGE_MANAGED_DIR"),
        ("--strict", "policy strict = \"required\""),
        ("--require-seal", "policy strict = \"required\""),
        ("--require-managed", "policy require_managed = true"),
        ("--egress-allow", "policy egress_allow"),
        ("--register", "veilbridge secret discover, then veilbridge secret import"),
        ("--no-register", "veilbridge secret discover, then veilbridge secret import"),
        ("--include-home", "veilbridge secret discover, then veilbridge secret import"),
    ];
    for (flag, fix) in expected {
        for cmd in ["run", "shell"] {
            let o = vb(&home).args([cmd, flag]).output().unwrap();
            assert_eq!(o.status.code(), Some(2), "{cmd} {flag}: {}", text(&o));
            let err = String::from_utf8_lossy(&o.stderr);
            assert!(err.contains(&format!("veilbridge: {flag} was removed.")), "{cmd} {flag}: {err}");
            assert!(err.contains(&format!("fix: {fix}")), "{cmd} {flag}: {err}");
        }
    }
    // The protection opt-outs and the flags with no replacement still name the help.
    for flag in ["--allow-unprotected", "--no-landlock", "--no-gateway", "--no-dashboard", "--remove", "--keep-daemon", "--check-secs"] {
        let o = vb(&home).args(["run", flag]).output().unwrap();
        assert_eq!(o.status.code(), Some(2), "{flag}: {}", text(&o));
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(err.contains(&format!("veilbridge: {flag} was removed.")), "{flag}: {err}");
        assert!(err.contains("fix: "), "{flag}: {err}");
    }
    // After `--` the flag belongs to the agent, and other commands keep their own.
    let o = vb(&home).args(["run", "--dry-run", "sh", "--", "--config-dir"]).output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
    let o = vb(&home).args(["agent", "install", "claude-code", "--config-dir"]).arg(home.join("cfg")).output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
}

#[test]
fn user_level_hook_commands_explain_managed_precedence() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    let sys = d.path().join("sys");
    let managed = d.path().join("managed");
    let cfg = d.path().join("cfg");
    std::fs::create_dir_all(&sys).unwrap();
    std::fs::create_dir_all(&managed).unwrap();
    std::fs::set_permissions(&sys, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::set_permissions(&managed, std::fs::Permissions::from_mode(0o700)).unwrap();
    let o = vb(&home)
        .args(["agent", "install", "claude-code", "--managed", "--system-dir"])
        .arg(&sys)
        .arg("--managed-dir")
        .arg(&managed)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    // User-level install must not write hooks while managed hooks are installed; it explains why.
    let o = vb(&home)
        .args(["agent", "install", "claude-code", "--config-dir"])
        .arg(&cfg)
        .arg("--system-dir")
        .arg(&sys)
        .arg("--managed-dir")
        .arg(&managed)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    let out = text(&o);
    assert!(out.contains("system-wide (managed) hooks") && out.contains("cannot override") && out.contains("--managed"), "{out}");
    assert!(!cfg.join("settings.json").exists(), "user-level install wrote hooks despite managed precedence");
    // User-level uninstall leaves managed hooks and says so.
    let o = vb(&home)
        .args(["agent", "remove", "claude-code", "--config-dir"])
        .arg(&cfg)
        .arg("--system-dir")
        .arg(&sys)
        .arg("--managed-dir")
        .arg(&managed)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    let out = text(&o);
    assert!(out.contains("still has system-wide (managed) hooks") && out.contains("sudo veilbridge agent remove claude-code --managed"), "{out}");
    // Managed uninstall removes them and reports the resulting state.
    let o = vb(&home)
        .args(["agent", "remove", "claude-code", "--managed", "--config-dir"])
        .arg(&cfg)
        .arg("--system-dir")
        .arg(&sys)
        .arg("--managed-dir")
        .arg(&managed)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("No hooks are installed for claude-code now"), "{}", text(&o));
}

#[test]
fn managed_hook_commands_report_user_level_hooks() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    let sys = d.path().join("sys");
    let managed = d.path().join("managed");
    let cfg = d.path().join("cfg");
    std::fs::create_dir_all(&sys).unwrap();
    std::fs::create_dir_all(&managed).unwrap();
    std::fs::set_permissions(&sys, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::set_permissions(&managed, std::fs::Permissions::from_mode(0o700)).unwrap();
    // User-level first.
    let o = vb(&home)
        .args(["agent", "install", "claude-code", "--config-dir"])
        .arg(&cfg)
        .arg("--system-dir")
        .arg(&sys)
        .arg("--managed-dir")
        .arg(&managed)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    // Managed install notes the user-level hooks are now ignored.
    let o = vb(&home)
        .args(["agent", "install", "claude-code", "--managed", "--config-dir"])
        .arg(&cfg)
        .arg("--system-dir")
        .arg(&sys)
        .arg("--managed-dir")
        .arg(&managed)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("user-level hooks for claude-code are present but are ignored"), "{}", text(&o));
    let o = vb(&home)
        .args(["agent", "check", "claude-code", "--config-dir"])
        .arg(&cfg)
        .arg("--system-dir")
        .arg(&sys)
        .arg("--managed-dir")
        .arg(&managed)
        .output()
        .unwrap();
    assert!(text(&o).contains("hooks installed as managed hooks"), "{}", text(&o));
    // Removing managed hooks makes the user-level hooks active again and says so.
    let o = vb(&home)
        .args(["agent", "remove", "claude-code", "--managed", "--config-dir"])
        .arg(&cfg)
        .arg("--system-dir")
        .arg(&sys)
        .arg("--managed-dir")
        .arg(&managed)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("User-level hooks for claude-code remain installed and are active again"), "{}", text(&o));
}
