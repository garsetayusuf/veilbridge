//! `veilbridge doctor`: a check of the whole setup, with the command that fixes each problem.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use crate::integrity::{self, Layer, Where};

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Level {
    Ok,
    Warn,
    Problem,
    Info,
}

pub struct Line {
    pub level: Level,
    pub what: String,
    pub detail: String,
    /// The command that fixes it, when there is one.
    pub fix: Option<String>,
}

fn line(level: Level, what: impl Into<String>, detail: impl Into<String>, fix: Option<&str>) -> Line {
    Line { level, what: what.into(), detail: detail.into(), fix: fix.map(String::from) }
}

/// A program on `PATH`.
pub fn which(program: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(program)).find(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}

/// The first line of `program --version`, or nothing if it takes more than a few seconds.
fn version(program: &Path) -> Option<String> {
    let (tx, rx) = mpsc::channel();
    let program = program.to_path_buf();
    std::thread::spawn(move || {
        let out = Command::new(&program).arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output().ok();
        let _ = tx.send(out.and_then(|o| String::from_utf8(o.stdout).ok()).and_then(|s| s.lines().next().map(str::to_string)));
    });
    rx.recv_timeout(Duration::from_secs(5)).ok().flatten()
}

fn mode(p: &Path) -> Option<u32> {
    std::fs::metadata(p).ok().map(|m| m.permissions().mode() & 0o777)
}

/// Check the home folder, the daemon, the boot service and every agent. `daemon_up` says whether
/// the daemon answered; `secrets` is how many it holds, when it did.
pub fn run(home: &Path, daemon_up: Option<usize>, where_for: &dyn Fn(&str) -> Where, service: Option<Option<bool>>) -> Vec<Line> {
    let mut out = Vec::new();
    // The home folder and the key.
    match mode(home) {
        None => out.push(line(Level::Warn, "home folder", format!("{} does not exist yet; the daemon creates it", crate::short_home(home)), Some("veilbridge serve daemon"))),
        Some(m) if m & 0o077 != 0 => out.push(line(Level::Problem, "home folder", format!("{} is {m:o}; other users can read it", crate::short_home(home)), Some(&format!("chmod 700 {}", crate::short_home(home))))),
        Some(_) => out.push(line(Level::Ok, "home folder", format!("{} (owner only)", crate::short_home(home)), None)),
    }
    let key = home.join("root.key");
    match mode(&key) {
        None => {}
        Some(m) if m & 0o077 != 0 => out.push(line(Level::Problem, "root key", format!("{} is {m:o}", crate::short_home(&key)), Some(&format!("chmod 600 {}", crate::short_home(&key))))),
        Some(_) => out.push(line(Level::Ok, "root key", "owner only", None)),
    }
    // The daemon and its secrets.
    match daemon_up {
        Some(n) => {
            out.push(line(Level::Ok, "daemon", "running", None));
            if n == 0 {
                out.push(line(Level::Warn, "secrets", "the daemon holds none, so only recognizable key formats are caught", Some("veilbridge secret import .env")));
            } else {
                out.push(line(Level::Ok, "secrets", format!("{n} registered"), None));
            }
        }
        None => out.push(line(Level::Problem, "daemon", "not running; every hook blocks until it is", Some("veilbridge serve daemon"))),
    }
    match service {
        None => {}
        Some(None) => out.push(line(Level::Warn, "boot service", "not installed; the daemon will not start by itself", Some("veilbridge service install"))),
        Some(Some(true)) => out.push(line(Level::Ok, "boot service", "installed", None)),
        Some(Some(false)) => out.push(line(Level::Warn, "boot service", "installed for a different program or home", Some("veilbridge service install"))),
    }
    // Each agent. The program it is started as comes from the launcher's target table,
    // so the two cannot drift. Absent agents collapse to one line at the end.
    let mut absent = Vec::new();
    for agent in crate::agents::AGENTS {
        let program = crate::launch::target(agent).program;
        let found = which(&program);
        let w = where_for(agent);
        let v = integrity::check(agent, &w);
        let installed = found.as_ref().map(|p| version(p).unwrap_or_else(|| p.display().to_string()));
        match (&installed, v.layer, v.ok()) {
            (None, None, _) => absent.push(agent),
            (Some(ver), None, _) => out.push(line(Level::Warn, agent, format!("{ver}: no Veilbridge hooks"), Some(&format!("veilbridge hooks install {agent}")))),
            (found, Some(layer), true) => {
                let kind = if layer == Layer::Managed { "system-wide hooks" } else { "user-level hooks (the agent can edit these)" };
                out.push(line(Level::Ok, agent, format!("{}: {kind}, intact", found.clone().unwrap_or_else(|| "program not on PATH".into())), None));
                if layer == Layer::User && matches!(agent, "claude-code" | "codex" | "gemini-cli" | "copilot-cli" | "cursor" | "opencode" | "omp") {
                    out.push(line(Level::Info, format!("{agent} (hardening)"), "an agent running as you can switch user-level hooks off", Some(&format!("sudo veilbridge hooks install {agent} --managed"))));
                }
            }
            (_, Some(_), false) => out.push(line(Level::Problem, agent, v.problems.join("; "), Some(&format!("veilbridge hooks install {agent}")))),
        }
    }
    if !absent.is_empty() {
        out.push(line(Level::Info, "agents", format!("{} not installed here: {}", absent.len(), absent.join(", ")), None));
    }
    out
}

pub fn render(lines: &[Line]) -> (String, bool) {
    use crate::ui;
    let mut s = String::new();
    let mut bad = false;
    let style = ui::Style::stdout();
    for l in lines {
        let mark = match l.level {
            Level::Ok => style.ok(ui::OK),
            Level::Warn => style.warn(ui::WARN),
            // Info is still a mark, but it is not a warning about anything.
            Level::Info => ui::WARN.to_string(),
            Level::Problem => {
                bad = true;
                style.fail(ui::FAIL)
            }
        };
        // The detail column follows a long name too, so nothing shifts there.
        let what_width = l.what.chars().count().max(22);
        let head_width = 4 + 1 + what_width + 1;
        let head = format!("{mark} {:<what_width$} ", l.what);
        s.push_str(&head);
        let detail = crate::short_text(&l.detail);
        s.push_str(&ui::wrap(&detail, head_width, &" ".repeat(head_width)));
        s.push('\n');
        if let Some(fix) = &l.fix
            && l.level != Level::Ok
        {
            // `fix:` starts in the detail column and its text hangs under it.
            let indent = " ".repeat(head_width);
            let head = format!("{indent}fix: ");
            s.push_str(&head);
            let fix = crate::short_text(fix);
            s.push_str(&ui::wrap(&fix, head_width + 5, &" ".repeat(head_width + 5)));
            s.push('\n');
        }
    }
    (s, bad)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drop ANSI SGR sequences so columns can be counted as the eye sees them.
    fn plain(text: &str) -> String {
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                for c in chars.by_ref() {
                    if c == 'm' {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    #[test]
    fn a_long_name_moves_the_detail_and_fix_columns_together() {
        let lines = vec![Line {
            level: Level::Warn,
            what: "claude-code (hardening)".into(),
            detail: "an agent running as you can switch user-level hooks off".into(),
            fix: Some("sudo veilbridge hooks install claude-code --managed".into()),
        }];
        let (text, bad) = render(&lines);
        assert!(!bad);
        let text = plain(&text);
        let detail = text.lines().next().unwrap();
        let fix = text.lines().find(|l| l.trim_start().starts_with("fix:")).unwrap();
        // 4 mark + 1 space + the 23-char name + 1 space.
        assert_eq!(detail.find("an agent"), Some(29), "{detail}");
        assert!(fix.starts_with(&format!("{}fix: ", " ".repeat(29))), "{fix:?}");
        assert!(text.lines().all(|l| l.chars().count() <= 80), "{text}");
    }
}
