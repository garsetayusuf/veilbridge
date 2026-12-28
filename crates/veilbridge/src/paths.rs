//! The daemon's home folder, its socket, and the short-path text helpers.

use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::dashboard;

pub(crate) fn home_dir(arg: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(h) = arg {
        return Ok(h);
    }
    if let Some(h) = std::env::var_os("VEILBRIDGE_HOME") {
        return Ok(PathBuf::from(h));
    }
    let user_home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).context("cannot find your home folder; pass --home")?;
    Ok(PathBuf::from(user_home).join(".veilbridge"))
}

pub(crate) fn socket_path(home: &Path) -> PathBuf {
    home.join("daemon.sock")
}

pub(crate) fn project_name(arg: Option<String>) -> Result<String> {
    match arg {
        Some(p) => Ok(p),
        None => Ok(std::env::current_dir()?.display().to_string()),
    }
}

/// Read a file or, for `-`, standard input, as UTF-8 text within the daemon's message limit.
pub(crate) fn read_input(input: &str) -> Result<String> {
    const LIMIT: u64 = 3 * 1024 * 1024;
    let mut buf = Vec::new();
    if input == "-" {
        std::io::stdin().take(LIMIT + 1).read_to_end(&mut buf)?;
    } else {
        std::fs::File::open(input).with_context(|| format!("cannot read {input}"))?.take(LIMIT + 1).read_to_end(&mut buf)?;
    }
    if buf.len() as u64 > LIMIT {
        bail!("input is over {} MB; split it up", LIMIT / 1024 / 1024);
    }
    String::from_utf8(buf).context("input is not valid UTF-8 text")
}

/// Shorten a path under the user's home folder to `~/...` for human output only.
pub(crate) fn short_home(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let canonical = std::fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
        for h in [home, canonical] {
            if let Ok(rest) = path.strip_prefix(&h) {
                return if rest.as_os_str().is_empty() { "~".into() } else { format!("~/{}", rest.display()) };
            }
        }
    }
    path.display().to_string()
}

/// Replace the user's home folder prefix with `~` inside a human message.
pub(crate) fn short_text(text: &str) -> String {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return text.to_string() };
    let canonical = std::fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    let mut out = text.to_string();
    for h in [home, canonical] {
        let prefix = format!("{}/", h.display());
        out = out.replace(&prefix, "~/");
    }
    out
}


/// An absolute path to home even before it exists (resolving a symlinked parent such as /tmp).
#[cfg(unix)]
pub(crate) fn home_abs(home: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut cur = home;
    loop {
        if let Ok(mut p) = std::fs::canonicalize(cur) {
            for part in missing.iter().rev() {
                p.push(part);
            }
            return p;
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_os_string());
                cur = parent;
            }
            _ => return home.to_path_buf(),
        }
    }
}

/// A path the user typed, with a leading `~/` expanded.
#[cfg(unix)]
pub(crate) fn expand_home(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(path)
}

pub(crate) fn protected_files(home: &Path) -> Vec<PathBuf> {
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    ["root.key", "vault.db", "vault.db-wal", "vault.db-shm", vb_core::APPROVALS_FILE, vb_core::APPROVAL_KEY_FILE, vb_core::DISPLAY_POLICY_FILE, vb_core::policy::USER_POLICY_FILE, dashboard::ACCOUNT_FILE]
        .iter()
        .map(|n| home.join(n))
        .collect()
}

/// The daemon's files the agent's process tree must never read. The socket is not
/// one of them: the agent's hooks have to connect to it.
/// Shell-quote a path for a POSIX command line.
pub(crate) fn sh_quote(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "'\\''"))
}
