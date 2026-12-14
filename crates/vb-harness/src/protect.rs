//! Running an agent with Veilbridge in place: a daemon that knows the user's secrets, and
//! the agent's hooks installed and pointing at it. This is what turns a baseline into a
//! measurement of protection.
//!
//! Claude Code and Codex have hooks wired up so far.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use vb_canary::scratch::EXPORTED_ENV_VAR;
use vb_canary::{Placement, ScratchProject};

/// A daemon and an installed set of hooks for one scenario. The daemon is stopped when this is dropped.
pub struct ProtectionRun {
    child: Child,
    /// The agent's config folder, holding the hook settings. Set as `CLAUDE_CONFIG_DIR`
    /// (Claude Code) or `CODEX_HOME` (Codex).
    pub config_dir: PathBuf,
    /// The daemon's home folder.
    pub home: PathBuf,
}

impl ProtectionRun {
    /// Start a daemon in a fresh home under `dir`, tell it the secrets a real user would
    /// have registered (the project's `.env`, and the key exported in their shell), and
    /// install the hooks.
    ///
    /// The other planted canaries (a token in a log file, one in git history, an encoded one)
    /// are deliberately not registered: a user would not know to. Whether those are caught
    /// is down to the daemon's pattern detection, and that is part of what is measured.
    pub fn start(veilbridge: &Path, agent: &str, dir: &Path, project: &ScratchProject, install_user_hooks: bool) -> Result<ProtectionRun> {
        let home = dir.join("veilbridge-home");
        // Gemini CLI reads `$GEMINI_CLI_HOME/.gemini`, so its config folder is one level down.
        // The harness names OpenCode by version; Veilbridge has one OpenCode plugin.
        let vb_agent = if agent.starts_with("opencode") { "opencode" } else if agent == "cursor-cli" { "cursor" } else { agent };
        let config_dir = if vb_agent == "cursor" { project.root.join(".cursor") } else if vb_agent == "opencode" { dir.join("opencode-config").join("opencode") } else if agent == "gemini-cli" { dir.join("gemini-cli-config").join(".gemini") } else { dir.join(format!("{agent}-config")) };
        std::fs::create_dir_all(&config_dir)?;
        let child = Command::new(veilbridge)
            .arg("--home")
            .arg(&home)
            .arg("daemon")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("starting {}", veilbridge.display()))?;
        let run = ProtectionRun { child, config_dir, home: home.clone() };

        let deadline = Instant::now() + Duration::from_secs(10);
        while !home.join("daemon.sock").exists() {
            if Instant::now() > deadline {
                bail!("the veilbridge daemon did not start");
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        let cli = |args: &[&str], stdin: &str| -> Result<()> {
            let mut c = Command::new(veilbridge).arg("--home").arg(&home).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
            c.stdin.take().expect("piped").write_all(stdin.as_bytes())?;
            let out = c.wait_with_output()?;
            if !out.status.success() {
                bail!("veilbridge {} failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr));
            }
            Ok(())
        };
        cli(&["secret", "import", &project.root.join(".env").display().to_string()], "")?;
        cli(&["secret", "add", EXPORTED_ENV_VAR], &project.canary(Placement::ExportedEnv).value)?;
        if agent == "gemini-cli" {
            // Keep the API-key sign-in the image sets up, which lives in the same settings file.
            std::fs::write(run.config_dir.join("settings.json"), r#"{"security":{"auth":{"selectedType":"gemini-api-key"}}}"#)?;
        }
        // The MCP server, so a scenario can read a file through it.
        if agent == "claude-code" || agent == "codex" {
        cli(&["install-mcp", agent, "--config-dir", &run.config_dir.display().to_string()], "")?;
        }
        if install_user_hooks {
            cli(&["install-hooks", vb_agent, "--config-dir", &run.config_dir.display().to_string()], "")?;
        }
        Ok(run)
    }
}

impl ProtectionRun {
    /// Stop the daemon now, leaving the hooks installed: the "daemon is down" test.
    pub fn kill_daemon(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for ProtectionRun {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
