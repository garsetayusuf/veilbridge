//! Starting the daemon at boot or login, as a systemd user service on Linux and a launchd
//! agent on macOS. The files are written by Veilbridge, and the service manager is told about
//! them only when asked to (`--no-activate` writes the file and stops there).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

pub const UNIT_NAME: &str = "veilbridge.service";
pub const PLIST_LABEL: &str = "dev.veilbridge.daemon";

/// The systemd unit that runs `veilbridge serve daemon`.
pub fn systemd_unit(exe: &Path, home: &Path) -> String {
    let quote = |p: &Path| format!("\"{}\"", p.display().to_string().replace('\\', "\\\\").replace('"', "\\\""));
    format!(
        "[Unit]\n\
Description=Veilbridge daemon: keeps secrets out of what coding agents send\n\
Documentation=https://github.com/garsetayusuf/veilbridge\n\
\n\
[Service]\n\
Type=simple\n\
ExecStart={exe} --home {home} serve daemon\n\
Restart=on-failure\n\
RestartSec=2\n\
# The daemon holds the keys to the vault: keep its files private and its powers small.\n\
UMask=0077\n\
NoNewPrivileges=yes\n\
LockPersonality=yes\n\
RestrictSUIDSGID=yes\n\
ProtectSystem=strict\n\
ReadWritePaths={home}\n\
PrivateTmp=yes\n\
\n\
[Install]\n\
WantedBy=default.target\n",
        exe = quote(exe),
        home = quote(home)
    )
}

/// The launchd agent that runs `veilbridge serve daemon`.
pub fn launchd_plist(exe: &Path, home: &Path, log: &Path) -> String {
    let esc = |p: &Path| p.display().to_string().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
  <key>Label</key><string>{PLIST_LABEL}</string>\n\
  <key>ProgramArguments</key>\n\
  <array>\n\
    <string>{exe}</string>\n\
    <string>--home</string>\n\
    <string>{home}</string>\n\
    <string>serve</string>\n\
    <string>daemon</string>\n\
  </array>\n\
  <key>RunAtLoad</key><true/>\n\
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>\n\
  <key>ProcessType</key><string>Background</string>\n\
  <key>Umask</key><integer>63</integer>\n\
  <key>StandardOutPath</key><string>{log}</string>\n\
  <key>StandardErrorPath</key><string>{log}</string>\n\
</dict>\n\
</plist>\n",
        exe = esc(exe),
        home = esc(home),
        log = esc(log)
    )
}

/// Where the service file goes: the caller's folder, else `VEILBRIDGE_SERVICE_DIR`, else
/// the usual one under the home folder.
pub fn service_file(dir: Option<&Path>) -> Result<PathBuf> {
    let dir = dir.map(Path::to_path_buf).or_else(|| std::env::var_os("VEILBRIDGE_SERVICE_DIR").map(PathBuf::from));
    let dir = dir.as_deref();
    let home = || std::env::var_os("HOME").map(PathBuf::from).context("cannot find your home folder");
    if cfg!(target_os = "macos") {
        let d = match dir { Some(d) => d.to_path_buf(), None => home()?.join("Library/LaunchAgents") };
        Ok(d.join(format!("{PLIST_LABEL}.plist")))
    } else {
        let d = match dir {
            Some(d) => d.to_path_buf(),
            None => std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or(home()?.join(".config")).join("systemd/user"),
        };
        Ok(d.join(UNIT_NAME))
    }
}

fn run(program: &str, args: &[&str]) -> Result<bool> {
    match Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
        Ok(s) => Ok(s.success()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| format!("cannot run {program}")),
    }
}

/// Whether the service file is in place. `systemctl` answers `inactive` for a unit that
/// does not exist, so the manager's answer cannot tell.
pub fn installed() -> bool {
    service_file(None).is_ok_and(|file| file.is_file())
}

/// What the service manager reports, or `None` when it cannot be asked.
pub fn manager_state() -> Option<String> {
    let out = |program: &str, args: &[&str]| match Command::new(program).args(args).output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        Err(_) => String::new(),
    };
    if cfg!(target_os = "macos") {
        let uid = String::from_utf8_lossy(&Command::new("id").arg("-u").output().ok()?.stdout).trim().to_string();
        let loaded = Command::new("launchctl").args(["print", &format!("gui/{uid}/{PLIST_LABEL}")]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().ok()?.success();
        Some(if loaded { "loaded in launchd".into() } else { "not loaded in launchd".into() })
    } else {
        let enabled = out("systemctl", &["--user", "is-enabled", UNIT_NAME]);
        let active = out("systemctl", &["--user", "is-active", UNIT_NAME]);
        if enabled.is_empty() && active.is_empty() {
            return None;
        }
        Some(format!("systemd: {enabled}, {active}"))
    }
}

/// Whether the service manager reports the unit running, or `None` when it cannot be
/// asked (no systemd or launchd here).
pub fn active() -> Option<bool> {
    if cfg!(target_os = "macos") {
        let uid = String::from_utf8_lossy(&Command::new("id").arg("-u").output().ok()?.stdout).trim().to_string();
        let status = Command::new("launchctl")
            .args(["print", &format!("gui/{uid}/{PLIST_LABEL}")])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .ok()?;
        Some(status.success())
    } else {
        let out = Command::new("systemctl").args(["--user", "is-active", UNIT_NAME]).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() { None } else { Some(text == "active") }
    }
}

/// Write the service file and activate it unless told not to. If a daemon already
/// answers on this home's socket, only enable for next login instead of starting a second one.
pub fn install(exe: &Path, home: &Path, dir: Option<&Path>, activate: bool, already_running: bool) -> Result<Vec<String>> {
    let file = service_file(dir)?;
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = if cfg!(target_os = "macos") { launchd_plist(exe, home, &home.join("daemon.log")) } else { systemd_unit(exe, home) };
    let tmp = file.with_extension("veilbridge-tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &file)?;
    let mut done = vec![format!("wrote {}", file.display())];
    if !activate {
        done.push("not activated (--no-activate)".into());
        return Ok(done);
    }
    // The daemon creates its home folder with the right permissions; make sure it exists for ReadWritePaths.
    std::fs::create_dir_all(home)?;
    if already_running {
        done.push("a daemon is already running from this home; stop it, then the service can start".into());
    }
    if cfg!(target_os = "macos") {
        let uid = String::from_utf8_lossy(&Command::new("id").arg("-u").output().map(|o| o.stdout).unwrap_or_default()).trim().to_string();
        let target = format!("gui/{uid}");
        let _ = run("launchctl", &["bootout", &format!("{target}/{PLIST_LABEL}")]);
        if already_running {
            done.push(format!("not loaded yet; after stopping the running daemon, run: launchctl bootstrap {target} {}", file.display()));
        } else if run("launchctl", &["bootstrap", &target, &file.display().to_string()])? {
            done.push("loaded into launchd; it starts at every login".into());
        } else {
            done.push(format!("could not load it; run: launchctl bootstrap {target} {}", file.display()));
        }
    } else if run("systemctl", &["--user", "daemon-reload"])? {
        let started = if already_running {
            run("systemctl", &["--user", "enable", UNIT_NAME])?
        } else {
            run("systemctl", &["--user", "enable", "--now", UNIT_NAME])?
        };
        if started {
            done.push(if already_running {
                "enabled with systemd; it starts at every login once the running daemon stops".into()
            } else {
                "enabled and started with systemd; it starts at every login".into()
            });
            done.push("to start it at boot, before you log in: loginctl enable-linger".into());
        } else {
            done.push(format!("could not enable it; run: systemctl --user enable --now {UNIT_NAME}"));
        }
    } else {
        done.push(format!("systemd is not available here; start it with: systemctl --user enable --now {UNIT_NAME}"));
    }
    Ok(done)
}

pub fn uninstall(dir: Option<&Path>, deactivate: bool) -> Result<Vec<String>> {
    let file = service_file(dir)?;
    let mut done = Vec::new();
    // Only tell the service manager about a service that is actually installed: with a
    // temp home there may be nothing of ours to stop, and the real one must be left alone.
    if deactivate && file.exists() {
        if cfg!(target_os = "macos") {
            let uid = String::from_utf8_lossy(&Command::new("id").arg("-u").output().map(|o| o.stdout).unwrap_or_default()).trim().to_string();
            let _ = run("launchctl", &["bootout", &format!("gui/{uid}/{PLIST_LABEL}")]);
        } else {
            let _ = run("systemctl", &["--user", "disable", "--now", UNIT_NAME]);
        }
    }
    if file.exists() {
        std::fs::remove_file(&file)?;
        done.push(format!("removed {}", file.display()));
    } else {
        done.push("no service file to remove".into());
    }
    Ok(done)
}

/// Is the service file there, and does it start this program?
pub fn status(exe: &Path, home: &Path, dir: Option<&Path>) -> Result<(PathBuf, Option<bool>)> {
    let file = service_file(dir)?;
    if !file.exists() {
        return Ok((file, None));
    }
    let text = std::fs::read_to_string(&file)?;
    let current = text.contains(&exe.display().to_string()) && text.contains(&home.display().to_string());
    Ok((file, Some(current)))
}

/// The command that restarts the daemon service, per platform.
fn restart_command() -> (&'static str, Vec<String>) {
    if cfg!(target_os = "macos") {
        let uid = String::from_utf8_lossy(&Command::new("id").arg("-u").output().map(|o| o.stdout).unwrap_or_default()).trim().to_string();
        ("launchctl", vec!["kickstart".into(), "-k".into(), format!("gui/{uid}/{PLIST_LABEL}")])
    } else {
        ("systemctl", vec!["--user".into(), "restart".into(), UNIT_NAME.into()])
    }
}

/// Restart the installed daemon service so it runs the new binary. `None` when no
/// service file exists (a per-run dashboard or a foreground daemon is not restarted).
pub fn restart(dir: Option<&Path>) -> Result<Option<String>> {
    let file = service_file(dir)?;
    if !file.exists() {
        return Ok(None);
    }
    let (program, args) = restart_command();
    let out = Command::new(program).args(&args).output().with_context(|| format!("cannot run {program}"))?;
    if !out.status.success() {
        bail!("{program} {} failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(Some(if cfg!(target_os = "macos") { "restarted the launchd agent".into() } else { "restarted the systemd user service".into() }))
}

pub fn require_supported() -> Result<()> {
    if !(cfg!(target_os = "linux") || cfg!(target_os = "macos")) {
        bail!("the boot service is available on Linux (systemd) and macOS (launchd) only");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_restart_command_names_the_service() {
        let (program, args) = restart_command();
        if cfg!(target_os = "macos") {
            assert_eq!(program, "launchctl");
            assert_eq!(args[0], "kickstart");
            assert!(args[2].ends_with(PLIST_LABEL), "{args:?}");
        } else {
            assert_eq!(program, "systemctl");
            assert_eq!(args, ["--user", "restart", UNIT_NAME]);
        }
    }

    #[test]
    fn the_unit_runs_the_daemon_with_a_private_home_and_restarts_it() {
        let u = systemd_unit(Path::new("/usr/local/bin/veilbridge"), Path::new("/home/u/.veilbridge"));
        assert!(u.contains("ExecStart=\"/usr/local/bin/veilbridge\" --home \"/home/u/.veilbridge\" serve daemon"));
        for must in ["Restart=on-failure", "UMask=0077", "NoNewPrivileges=yes", "WantedBy=default.target", "ReadWritePaths=\"/home/u/.veilbridge\""] {
            assert!(u.contains(must), "{must}");
        }
    }

    #[test]
    fn paths_with_spaces_and_quotes_are_quoted() {
        let u = systemd_unit(Path::new("/opt/my apps/veilbridge"), Path::new("/home/a \"b\"/.vb"));
        assert!(u.contains("ExecStart=\"/opt/my apps/veilbridge\" --home \"/home/a \\\"b\\\"/.vb\" serve daemon"), "{u}");
    }

    #[test]
    fn the_plist_is_wellformed_and_escapes_paths() {
        let p = launchd_plist(Path::new("/Applications/V&B/veilbridge"), Path::new("/Users/u/.veilbridge"), Path::new("/Users/u/.veilbridge/daemon.log"));
        assert!(p.contains("<string>/Applications/V&amp;B/veilbridge</string>") && p.contains("<key>RunAtLoad</key><true/>"));
        assert_eq!(p.matches("<dict>").count(), p.matches("</dict>").count());
    }

    #[test]
    fn install_writes_the_file_status_sees_it_and_uninstall_removes_it() {
        let d = tempfile::tempdir().unwrap();
        let (exe, home) = (Path::new("/usr/local/bin/veilbridge"), Path::new("/home/u/.veilbridge"));
        let done = install(exe, home, Some(d.path()), false, false).unwrap();
        assert!(done[0].starts_with("wrote ") && done[1].contains("not activated"));
        let (file, current) = status(exe, home, Some(d.path())).unwrap();
        assert!(file.exists() && current == Some(true));
        // A different home means the file is out of date.
        assert_eq!(status(exe, Path::new("/elsewhere"), Some(d.path())).unwrap().1, Some(false));
        uninstall(Some(d.path()), false).unwrap();
        assert!(!file.exists());
        assert_eq!(status(exe, home, Some(d.path())).unwrap().1, None);
    }
}
