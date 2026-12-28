//! `veilbridge secret`: adding, importing, listing and removing secrets.

use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use vb_ipc::{Body, DiscoverData, SecretAddData, SecretImportData, SecretListData, SecretRemoveData};

use crate::client::call;
use crate::paths::short_home;

/// Add one secret and say only its name.
pub(crate) fn add_value(home: &Path, name: String, value: String, class: String) -> Result<()> {
    let r: SecretAddData = call(home, Body::SecretAdd { name, value, class })?;
    println!("added {}", r.name);
    if !r.indexed {
        eprintln!("veilbridge: warning: the value is under 12 bytes, so it is stored but cannot be found in text by its value");
    }
    Ok(())
}

/// Import credential files and report what each held, never a value.
pub(crate) fn import(home: &Path, paths: &[PathBuf]) -> Result<()> {
    for path in paths {
        let abs = std::fs::canonicalize(path).with_context(|| format!("cannot find {}", path.display()))?;
        let r: SecretImportData = call(home, Body::SecretImport { path: abs.display().to_string() })?;
        println!("{}: {} entries, {} secrets ({} uncertain), {} ignored", short_home(&abs), r.entries, r.secrets, r.uncertain, r.ignored);
        for name in r.unindexable {
            eprintln!("veilbridge: warning: {name} is under 12 bytes and cannot be found in text by its value");
        }
    }
    Ok(())
}

/// List the secrets, with where each came from. Values are never shown.
pub(crate) fn list(home: &Path) -> Result<()> {
    let r: SecretListData = call(home, Body::SecretList)?;
    if r.secrets.is_empty() {
        println!("no secrets");
    }
    for s in &r.secrets {
        println!("{:<32} {:<10} {:<9} {}", s.name, s.class, s.verdict, s.sources.join(", "));
        println!("{:<32} {}", "", s.reason);
    }
    Ok(())
}

/// List credential files under `dir` (or the current folder) without reading them.
pub(crate) fn discover(home: &Path, dir: Option<PathBuf>, include_home: bool) -> Result<ExitCode> {
    let root = match dir {
        Some(d) => d,
        None => std::env::current_dir()?,
    };
    let home_folder = if include_home { std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|h| h.to_string_lossy().into_owned()) } else { None };
    let r: DiscoverData = call(home, Body::Discover { root: std::fs::canonicalize(&root)?.display().to_string(), home: home_folder })?;
    if r.candidates.is_empty() {
        println!("no credential files found");
    }
    for c in &r.candidates {
        println!("{:<16} {}", c.kind, short_home(Path::new(&c.path)));
    }
    if !r.candidates.is_empty() {
        eprintln!("veilbridge: nothing was read. Use `veilbridge secret import <file>` for the ones you want.");
    }
    Ok(ExitCode::SUCCESS)
}

/// Read one value from standard input (never from the command line) and add it.
pub(crate) fn add(home: &Path, name: String, class: String) -> Result<()> {
    if std::io::stdin().is_terminal() {
        eprintln!("Paste the value, then press Ctrl-D. (It is shown as you type; pipe it in to avoid that.)");
    }
    let mut value = String::new();
    std::io::stdin().read_to_string(&mut value)?;
    let value = value.strip_suffix('\n').map(|v| v.strip_suffix('\r').unwrap_or(v)).unwrap_or(&value).to_string();
    add_value(home, name, value, class)
}

/// Remove a stored secret by name and say whether it was there.
pub(crate) fn remove(home: &Path, name: String) -> Result<()> {
    let r: SecretRemoveData = call(home, Body::SecretRemove { name })?;
    println!("{} {}", if r.removed { "removed" } else { "not found:" }, r.name);
    Ok(())
}
