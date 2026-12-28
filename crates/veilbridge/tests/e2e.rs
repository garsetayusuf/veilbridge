#![cfg(unix)]
//! End to end: a real daemon process, driven only through the real `veilbridge` command.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_veilbridge");
const KEY: &str = "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP";
const DB: &str = "postgres://app:Zq7Lm2Xv9Rb4Nc8Wd1Ks6@db.internal:5432/prod";

struct Daemon {
    child: Child,
    home: PathBuf,
}

impl Daemon {
    fn start(home: &Path) -> Daemon {
        Daemon::start_with(home, &[])
    }

    /// Start the daemon with extra environment variables (the rule kill switch).
    fn start_with(home: &Path, env: &[(&str, &str)]) -> Daemon {
        let mut cmd = Command::new(BIN);
        cmd.arg("--home").arg(home).args(["serve", "daemon"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let child = cmd.spawn().unwrap();
        let d = Daemon { child, home: home.to_path_buf() };
        let deadline = Instant::now() + Duration::from_secs(10);
        while !home.join("daemon.sock").exists() {
            assert!(Instant::now() < deadline, "the daemon did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
        d
    }

    /// Stop it the polite way, as Ctrl-C or a service manager would.
    fn stop(mut self) {
        Command::new("kill").arg("-TERM").arg(self.child.id().to_string()).status().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < deadline, "the daemon did not stop on SIGTERM");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!self.home.join("daemon.sock").exists(), "a stopped daemon leaves no socket behind");
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn cli(home: &Path, args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(BIN)
        .arg("--home")
        .arg(home)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A command that does not read its input may close the pipe first; that is not an error here.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    child.wait_with_output().unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap()
}

fn setup() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    (dir, home)
}

/// `setup` without a terminal prints the equivalent commands and exits 2.
#[test]
fn setup_without_a_terminal_prints_the_equivalent_commands() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    let fake_bin = d.path().join("fake-bin");
    std::fs::create_dir_all(&temp_home).unwrap();
    std::fs::create_dir_all(&fake_bin).unwrap();
    let o = cli_isolated(&home, &temp_home, &["setup"], "", Some(&fake_bin));
    assert_eq!(code(&o), 2, "{}", err(&o));
    let text = out(&o);
    assert!(text.contains("veilbridge serve daemon"), "{text}");
    assert!(text.contains("veilbridge service install"), "{text}");
    assert!(err(&o).contains("fix: veilbridge setup --yes"), "{}", err(&o));
    // The plan names an import, and --no-service leaves the service out.
    let o = cli_isolated(&home, &temp_home, &["setup", "--no-service", "--import", ".env", "--agents", "claude-code"], "", Some(&fake_bin));
    assert_eq!(code(&o), 2, "{}", err(&o));
    let text = out(&o);
    assert!(text.contains("veilbridge secret import .env"), "{text}");
    assert!(text.contains("veilbridge agent install claude-code"), "{text}");
    assert!(!text.contains("veilbridge service install"), "{text}");
    // A bad agent is named, and nothing is planned.
    let o = cli_isolated(&home, &temp_home, &["setup", "--agents", "not-an-agent"], "", Some(&fake_bin));
    assert_eq!(code(&o), 2, "{}", err(&o));
    assert!(err(&o).contains("fix: veilbridge setup --yes"), "{}", err(&o));
    assert!(out(&o).is_empty(), "a bad agent must plan nothing: {}", out(&o));
    assert!(!home.exists(), "setup must not change anything without a terminal");
}

/// `setup --yes` starts the daemon, installs the boot service and detected agents,
/// never imports secrets, and is idempotent.
#[test]
fn setup_yes_detects_agents_is_idempotent_and_never_imports_secrets() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    let fake_bin = d.path().join("fake-bin");
    std::fs::create_dir_all(&temp_home).unwrap();
    std::fs::create_dir_all(&fake_bin).unwrap();
    for tool in ["launchctl", "systemctl"] {
        let f = fake_bin.join(tool);
        std::fs::write(&f, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&f, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    let claude = fake_bin.join("claude");
    std::fs::write(&claude, "#!/bin/sh\necho 'claude 1.0'\n").unwrap();
    std::fs::set_permissions(&claude, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    // A credential file in the current folder must not be imported by --yes.
    let env_file = temp_home.join(".env");
    std::fs::write(&env_file, "FAKE=sk-ant-fake-setup-0001\n").unwrap();

    let o = cli_isolated(&home, &temp_home, &["setup", "--yes"], "", Some(&fake_bin));
    assert_eq!(code(&o), 0, "{} {}", err(&o), out(&o));
    assert!(out(&o).contains("ok   daemon: started"), "{}", out(&o));
    assert!(out(&o).contains("ok   boot service: installed"), "{}", out(&o));
    assert!(out(&o).contains("ok   claude-code:"), "{}", out(&o));
    let o = cli_isolated(&home, &temp_home, &["secret", "list"], "", Some(&fake_bin));
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(out(&o).contains("no secrets") || out(&o).contains("0 secrets"), "--yes must not import secrets: {}", out(&o));

    let o = cli_isolated(&home, &temp_home, &["setup", "--yes"], "", Some(&fake_bin));
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(out(&o).contains("nothing to set up"), "second setup should be a no-op: {}", out(&o));
}

/// A bad agent id is reported as a failed step; the other agents are still set up, exit 1.
#[test]
fn setup_reports_a_bad_agent_and_continues_with_the_others() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    let fake_bin = d.path().join("fake-bin");
    std::fs::create_dir_all(&temp_home).unwrap();
    std::fs::create_dir_all(&fake_bin).unwrap();
    let claude = fake_bin.join("claude");
    std::fs::write(&claude, "#!/bin/sh\necho 'claude 1.0'\n").unwrap();
    std::fs::set_permissions(&claude, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();

    let o = cli_isolated(&home, &temp_home, &["setup", "--yes", "--no-service", "--agents", "not-an-agent,claude-code"], "", Some(&fake_bin));
    assert_eq!(code(&o), 1, "{} {}", err(&o), out(&o));
    let text = out(&o);
    assert!(text.contains("FAIL not-an-agent:"), "expected the bad agent reported: {text}");
    assert!(text.contains("ok   claude-code:"), "expected claude-code still set up: {text}");
    assert!(temp_home.join(".claude/settings.json").exists(), "claude-code settings should be written");
}

/// `uninstall --purge` refuses without a terminal and leaves the vault intact.
#[test]
fn uninstall_purge_refuses_without_a_terminal() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let _daemon = Daemon::start(&home);
    let o = cli_isolated(&home, &temp_home, &["uninstall", "--purge"], "n\n", None);
    assert_eq!(code(&o), 2, "{}", err(&o));
    assert!(err(&o).contains("purge needs a terminal"), "{}", err(&o));
    assert!(home.exists(), "vault must survive a refused purge");
}

/// Runs the CLI with an isolated HOME (agent config paths and the daemon home both temp).
fn cli_isolated(home: &Path, temp_home: &Path, args: &[&str], stdin: &str, path: Option<&Path>) -> Output {
    let mut c = Command::new(BIN);
    c.arg("--home").arg(home).args(args)
        .env("HOME", temp_home)
        // The service file lives under XDG_CONFIG_HOME when it is set (Linux), so the
        // real one must not leak into an isolated home.
        .env("XDG_CONFIG_HOME", temp_home.join(".config"))
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(p) = path { c.env("PATH", p); }
    let mut child = c.spawn().unwrap();
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    child.wait_with_output().unwrap()
}

/// The CLI with no arguments at all (the global `--home` would count as one), an
/// isolated home in the environment and piped standard input and output.
fn cli_no_args(home: &Path, temp_home: &Path) -> Output {
    Command::new(BIN)
        .env("VEILBRIDGE_HOME", home)
        .env("HOME", temp_home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

/// Run the real binary on a pseudo-terminal, so `/dev/tty` prompts work, answering
/// each prompt in order as it appears (answers are raw bytes, so Ctrl-D can be sent).
/// Returns the exit code and everything printed.
#[allow(unsafe_code)]
fn cli_pty(home: &Path, temp_home: &Path, args: &[&str], answers: &[(&str, &[u8])], timeout: Duration) -> (i32, String) {
    cli_pty_env(home, temp_home, args, answers, timeout, &[])
}

/// [`cli_pty`] with extra environment variables (an isolated PATH, XDG_CONFIG_HOME, ...).
#[allow(unsafe_code)]
fn cli_pty_env(home: &Path, temp_home: &Path, args: &[&str], answers: &[(&str, &[u8])], timeout: Duration, env: &[(&str, &str)]) -> (i32, String) {
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::process::CommandExt;
    let (mut master, mut slave): (libc::c_int, libc::c_int) = (-1, -1);
    let rc = unsafe { libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) };
    assert_eq!(rc, 0, "openpty failed");
    let slave = unsafe { std::fs::File::from_raw_fd(slave) };
    let mut cmd = Command::new(BIN);
    cmd.args(args)
        .env("VEILBRIDGE_HOME", home)
        .env("HOME", temp_home)
        .env("NO_COLOR", "1")
        // The service file and OpenCode's folder live under XDG_CONFIG_HOME when it is
        // set, so the real one must not leak into an isolated home.
        .env_remove("XDG_CONFIG_HOME")
        .stdin(Stdio::from(slave.try_clone().unwrap()))
        .stdout(Stdio::from(slave.try_clone().unwrap()))
        .stderr(Stdio::from(slave));
    for (key, value) in env {
        cmd.env(key, value);
    }
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            // The constant's type differs: macOS needs the conversion, Linux does not.
            #[allow(clippy::useless_conversion)]
            let request = libc::TIOCSCTTY.into();
            if libc::ioctl(0, request, 0) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = cmd.spawn().unwrap();
    let mut master = unsafe { std::fs::File::from_raw_fd(master) };
    let mut out = Vec::new();
    let mut next = 0;
    // Only output after the last answer counts, so a repeated prompt really appears again.
    let mut from = 0;
    let mut buf = [0u8; 4096];
    let deadline = Instant::now() + timeout;
    loop {
        let mut poll = libc::pollfd { fd: master.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        if unsafe { libc::poll(&mut poll, 1, 100) } > 0 {
            match std::io::Read::read(&mut master, &mut buf) {
                Ok(0) => {}
                Ok(n) => {
                    out.extend_from_slice(&buf[..n]);
                    if next < answers.len() && String::from_utf8_lossy(&out[from..]).contains(answers[next].0) {
                        let _ = master.write_all(answers[next].1);
                        next += 1;
                        from = out.len();
                    }
                }
                Err(e) if e.raw_os_error() == Some(libc::EIO) => {}
                Err(e) => panic!("pty read: {e}"),
            }
        }
        if let Some(status) = child.try_wait().unwrap() {
            // What the child wrote is still in the pty buffer; drain it without blocking.
            loop {
                let mut poll = libc::pollfd { fd: master.as_raw_fd(), events: libc::POLLIN, revents: 0 };
                if unsafe { libc::poll(&mut poll, 1, 0) } <= 0 {
                    break;
                }
                match std::io::Read::read(&mut master, &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => out.extend_from_slice(&buf[..n]),
                }
            }
            return (status.code().unwrap_or(-1), String::from_utf8_lossy(&out).into_owned());
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the pty command did not finish: {}", String::from_utf8_lossy(&out));
        }
    }
}

#[test]
fn no_arguments_in_a_pipe_prints_the_help_and_exits_2() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let o = cli_no_args(&home, &temp_home);
    assert_eq!(code(&o), 2);
    assert!(out(&o).contains("Quick start:") && out(&o).contains("veilbridge setup"), "{}", out(&o));
    assert!(err(&o).is_empty(), "no error prefix for the no-args help: {}", err(&o));
}

#[test]
fn a_missing_argument_names_it_and_points_at_the_command_help() {
    let (_d, home) = setup();
    for (args, missing, fix) in [
        (&["run"][..], "<TARGET>", "fix: veilbridge run --help"),
        (&["agent", "install"], "<AGENT>", "fix: veilbridge agent install --help"),
    ] {
        let o = cli(&home, args, "");
        assert_eq!(code(&o), 2, "{args:?}");
        let e = err(&o);
        assert!(e.contains(missing), "{args:?} lost the argument name: {e}");
        assert!(e.contains(fix), "{args:?}: {e}");
        assert!(!e.contains(":."), "{args:?} has the doubled colon: {e}");
    }
}

#[test]
fn hooks_check_prints_one_summary_one_detail_and_one_fix() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let (cfg, sys, managed) = (d.path().join("cfg"), d.path().join("sys"), d.path().join("m"));
    let o = cli_isolated(
        &home,
        &temp_home,
        &["agent", "check", "claude-code", "--config-dir", cfg.to_str().unwrap(), "--system-dir", sys.to_str().unwrap(), "--managed-dir", managed.to_str().unwrap()],
        "",
        None,
    );
    assert_eq!(code(&o), 1, "{}", err(&o));
    let text = out(&o);
    assert_eq!(text.matches("no Veilbridge hooks").count(), 1, "the reason is repeated:\n{text}");
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("FAIL claude-code: no Veilbridge hooks found"), "{text}");
    assert!(lines[1].starts_with("  ") && !lines[1].contains("claude-code:"), "the detail repeats the agent:\n{text}");
    assert_eq!(lines.iter().filter(|l| l.starts_with("fix: ")).count(), 1, "{text}");
    assert!(text.contains("fix: veilbridge agent install claude-code"), "{text}");
}

#[test]
fn doctor_wraps_at_80_columns_and_puts_fixes_in_the_detail_column() {
    let (d, _) = setup();
    let temp_home = d.path().join("user");
    let home = temp_home.join(".veilbridge");
    std::fs::create_dir_all(&temp_home).unwrap();
    // The home and the working folder are under HOME, so every path can be shortened.
    let o = Command::new(BIN)
        .arg("--home")
        .arg(&home)
        .arg("doctor")
        .env("HOME", &temp_home)
        .current_dir(&temp_home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    let text = out(&o);
    let mut fixes = 0;
    for line in text.lines() {
        assert!(line.chars().count() <= 80, "over 80 columns ({}): {line}", line.chars().count());
        if let Some(col) = line.find("fix:") {
            assert_eq!(col, 28, "fix is not in the detail column: {line}");
            fixes += 1;
        }
        if line.starts_with("ok  ") || line.starts_with("warn") || line.starts_with("FAIL") {
            assert!(!line.chars().nth(28).is_some_and(|c| c == ' '), "detail is not at column 28: {line}");
        }
    }
    assert!(fixes > 0, "no fix lines to check:\n{text}");
}

#[test]
fn doctor_declining_the_fix_prompt_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o755)).unwrap();
    // An empty PATH: no agent is found, so the only fixes are the folder mode, the
    // daemon and the boot service, and none of them runs when the offer is declined.
    let empty_bin = d.path().join("bin");
    std::fs::create_dir_all(&empty_bin).unwrap();
    let path = empty_bin.display().to_string();
    let (rc, text) = cli_pty_env(&home, &temp_home, &["doctor"], &[("Apply fixes?", b"n\n")], Duration::from_secs(30), &[("PATH", &path)]);
    assert_eq!(rc, 1, "{text}");
    assert!(text.contains("Apply fixes? [y/N]"), "{text}");
    let mode = std::fs::metadata(&home).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o755, "declining must change nothing:\n{text}");
}

#[test]
fn doctor_applies_the_safe_fixes_and_renders_again() {
    use std::os::unix::fs::PermissionsExt;
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Fake service tools and one agent: no real launchctl/systemctl or agent is run.
    let fake_bin = d.path().join("fake-bin");
    fake_tool(&fake_bin, "launchctl", "exit 0");
    fake_tool(&fake_bin, "systemctl", "exit 0");
    fake_tool(&fake_bin, "claude", "echo 'claude 1.0'");
    let path = fake_bin.display().to_string();
    let (rc, text) = cli_pty_env(&home, &temp_home, &["doctor"], &[("Apply fixes?", b"y\n")], Duration::from_secs(90), &[("PATH", &path)]);
    assert_eq!(rc, 0, "{text}");
    // A second run has nothing left to fix, so it does not offer.
    let (rc, text2) = cli_pty_env(&home, &temp_home, &["doctor"], &[], Duration::from_secs(30), &[("PATH", &path)]);
    assert_eq!(rc, 0, "{text2}");
    assert!(!text2.contains("Apply fixes?"), "nothing is left to fix:\n{text2}");
    // The daemon fix started one; stop it so parallel tests do not inherit it.
    stop_daemon_by_home(&home);
    let mode = std::fs::metadata(&home).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700, "the chmod fix was not applied:\n{text}");
    assert!(service_file_in(&temp_home).exists(), "the boot service fix did not write the file:\n{text}");
    assert!(temp_home.join(".claude/settings.json").exists(), "the hooks fix did not write the settings:\n{text}");
    assert!(text.contains("ok   home folder"), "the report was not rendered again:\n{text}");
    assert!(text.contains("next: veilbridge doctor"), "{text}");
}

#[test]
fn service_status_says_installed_at_without_a_double_colon() {
    let (d, home) = setup();
    let dir = d.path().join("svc");
    let o = cli(&home, &["service", "install", "--dir", dir.to_str().unwrap(), "--no-activate"], "");
    assert_eq!(code(&o), 0, "{}", err(&o));
    let o = cli(&home, &["service", "status", "--dir", dir.to_str().unwrap()], "");
    let text = out(&o);
    assert!(text.contains("service: installed at "), "{text}");
    assert!(!text.contains("installed:"), "the double colon is back: {text}");
}

#[test]
fn the_status_agent_table_has_no_trailing_spaces() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    let o = cli(&home, &["status"], "");
    for line in out(&o).lines() {
        assert_eq!(line, line.trim_end(), "trailing space: {line:?}");
    }
}

#[test]
fn the_menu_appears_on_a_terminal_and_q_quits() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let (rc, text) = cli_pty(&home, &temp_home, &[], &[("Choose [q]:", b"q\n")], Duration::from_secs(20));
    assert_eq!(rc, 0, "{text}");
    for label in ["Set up Veilbridge", "Show status", "Run doctor", "Run an agent", "Manage secrets", "Manage agents", "Uninstall Veilbridge", "q. Quit"] {
        assert!(text.contains(label), "{label} missing:\n{text}");
    }
    assert!(text.contains(&format!("veilbridge {}", env!("CARGO_PKG_VERSION"))), "the header is missing:\n{text}");
}

#[test]
fn the_menu_runs_every_action_and_returns_to_the_menu() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    let empty_bin = d.path().join("bin");
    std::fs::create_dir_all(&temp_home).unwrap();
    std::fs::create_dir_all(&empty_bin).unwrap();
    let _daemon = Daemon::start(&home);
    // A credential file for the import action.
    let creds = d.path().join("creds.env");
    std::fs::write(&creds, "OPENAI_API_KEY=sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP\n").unwrap();
    let creds_answer = format!("{}\n", creds.display()).into_bytes();
    // A folder is not a credential file: the daemon refuses it.
    let dir_answer = format!("{}\n", d.path().display()).into_bytes();
    let script: Vec<(&str, Vec<u8>)> = vec![
        // 1: the setup wizard, declined so nothing changes.
        ("Choose [q]:", b"1\n".to_vec()),
        ("Agents to set up", b"all\n".to_vec()),
        ("Install the boot service", b"n\n".to_vec()),
        ("Import secrets from a file?", b"\n".to_vec()),
        ("Set up now?", b"n\n".to_vec()),
        // 2: status.
        ("Choose [q]:", b"2\n".to_vec()),
        // 3: doctor, fixes declined.
        ("Choose [q]:", b"3\n".to_vec()),
        ("Apply fixes?", b"n\n".to_vec()),
        // 4: an empty target does nothing.
        ("Choose [q]:", b"4\n".to_vec()),
        ("Agent or program to run", b"\n".to_vec()),
        // 7: the uninstall chooser, quit.
        ("Choose [q]:", b"7\n".to_vec()),
        ("Remove [q]:", b"q\n".to_vec()),
        // 9: not a choice.
        ("Choose [q]:", b"9\n".to_vec()),
        // 5: secrets: list, an empty add, an empty value, a bad import, a good one, discover, back.
        ("Choose [q]:", b"5\n".to_vec()),
        ("Choose [b]:", b"1\n".to_vec()),
        ("Choose [b]:", b"2\n".to_vec()),
        ("Secret name:", b"\n".to_vec()),
        ("Choose [b]:", b"2\n".to_vec()),
        ("Secret name:", b"EMPTY\n".to_vec()),
        ("Value (not shown", b"\x04".to_vec()),
        ("Choose [b]:", b"9\n".to_vec()),
        ("Choose [b]:", b"3\n".to_vec()),
        ("Credential file:", b"\n".to_vec()),
        ("Choose [b]:", b"3\n".to_vec()),
        ("Credential file:", dir_answer),
        ("Choose [b]:", b"3\n".to_vec()),
        ("Credential file:", creds_answer),
        ("Choose [b]:", b"4\n".to_vec()),
        ("Choose [b]:", b"b\n".to_vec()),
        // 6: agents: set one up twice (the second is a no-op), check an empty name, a
        // bad one and a good one, back.
        ("Choose [q]:", b"6\n".to_vec()),
        ("Choose [b]:", b"1\n".to_vec()),
        ("Agents to set up", b"claude-code\n".to_vec()),
        ("Choose [b]:", b"1\n".to_vec()),
        ("Agents to set up", b"claude-code\n".to_vec()),
        ("Choose [b]:", b"9\n".to_vec()),
        ("Choose [b]:", b"2\n".to_vec()),
        ("Agent:", b"\n".to_vec()),
        ("Choose [b]:", b"2\n".to_vec()),
        ("Agent:", b"not-an-agent\n".to_vec()),
        ("Choose [b]:", b"2\n".to_vec()),
        ("Agent:", b"claude-code\n".to_vec()),
        ("Choose [b]:", b"b\n".to_vec()),
        // ?: the help line, then an empty line quits.
        ("Choose [q]:", b"?\n".to_vec()),
        ("Choose [q]:", b"\n".to_vec()),
    ];
    let answers: Vec<(&str, &[u8])> = script.iter().map(|(prompt, bytes)| (*prompt, bytes.as_slice())).collect();
    // An empty PATH: no agent is detected, so the menus list none.
    let path = empty_bin.display().to_string();
    let (rc, text) = cli_pty_env(&home, &temp_home, &[], &answers, Duration::from_secs(120), &[("PATH", &path)]);
    assert_eq!(rc, 0, "{text}");
    assert!(text.contains("Daemon      running"), "status did not run:\n{text}");
    assert!(text.contains("no secrets"), "the secret list did not run:\n{text}");
    assert!(text.contains("Nothing was added."), "the empty value was not reported:\n{text}");
    assert!(text.contains("creds.env"), "the credential file was not imported:\n{text}");
    assert!(text.contains("ok   claude-code: set up"), "the agents action did not run:\n{text}");
    assert!(text.contains("hooks installed as user-level hooks"), "the agent check did not run:\n{text}");
    assert!(text.contains("Choose 1-7, or q to quit."), "9 was not re-prompted:\n{text}");
    assert!(text.contains("Choose 1-4, or b to go back."), "9 was not re-prompted in the secrets menu:\n{text}");
    assert!(text.contains("Choose 1-2, or b to go back."), "9 was not re-prompted in the agents menu:\n{text}");
    assert!(text.contains("veilbridge --help"), "? did not print the help line:\n{text}");
    assert!(text.contains("Apply fixes? [y/N]"), "doctor was not offered:\n{text}");
    assert!(text.matches("Choose [q]: ").count() >= 10, "the menu did not come back:\n{text}");

    // With an agent on PATH, the run prompt names it.
    let fake_bin = d.path().join("fake-bin");
    fake_tool(&fake_bin, "claude", "echo 'claude 1.0'");
    let path = fake_bin.display().to_string();
    let (rc, text) = cli_pty_env(&home, &temp_home, &[], &[("Choose [q]:", b"4\n"), ("Agent or program to run", b"\n"), ("Choose [q]:", b"q\n")], Duration::from_secs(20), &[("PATH", &path)]);
    assert_eq!(rc, 0, "{text}");
    assert!(text.contains("Agent or program to run (claude-code)"), "{text}");
}

#[test]
fn the_menu_reports_a_missing_daemon_for_each_secrets_action() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let script: Vec<(&str, &[u8])> = vec![
        ("Choose [q]:", b"5\n"),
        ("Choose [b]:", b"1\n"), // list
        ("Choose [b]:", b"2\n"), // add
        ("Secret name:", b"KEY\n"),
        ("Value (not shown", b"value\n\x04"),
        ("Choose [b]:", b"4\n"), // discover
        ("Choose [b]:", b"b\n"),
        ("Choose [q]:", b"q\n"),
    ];
    let (rc, text) = cli_pty(&home, &temp_home, &[], &script, Duration::from_secs(30));
    assert_eq!(rc, 0, "{text}");
    assert!(text.matches("daemon is not running").count() >= 3, "every action should report the missing daemon:\n{text}");
}

#[test]
fn setup_on_a_terminal_shows_the_plan_and_changes_nothing_when_declined() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let (rc, text) = cli_pty(
        &home,
        &temp_home,
        &["setup"],
        &[
            // Not a choice: the list is explained and asked again; a number and a name both work.
            ("Agents to set up", b"bogus\n"),
            ("Choose 1-", b"1,claude\n"),
            ("Install the boot service", b"n\n"),
            ("Import secrets from a file?", b"\n"),
            ("Set up now?", b"n\n"),
        ],
        Duration::from_secs(30),
    );
    assert_eq!(rc, 0, "{text}");
    assert!(text.contains("Choose 1-7, agent names, `all` or `none`."), "{text}");
    assert!(text.contains("Plan:"), "{text}");
    assert!(text.contains("set up claude-code"), "{text}");
    assert!(text.contains("Set up now? [Y/n]"), "{text}");
    assert!(text.contains("Nothing was changed."), "{text}");
    assert!(!home.exists(), "a declined setup must not create anything");
}

#[test]
fn setup_ends_cleanly_on_eof_at_the_agent_prompt() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let (rc, text) = cli_pty(&home, &temp_home, &["setup"], &[("Agents to set up", b"\x04")], Duration::from_secs(20));
    assert_eq!(rc, 0, "{text}");
    assert!(text.contains("Nothing was changed."), "{text}");
    assert!(!home.exists(), "EOF must not start setting up");
}

/// Stop a daemon this test did not spawn (setup starts it detached) by its command line,
/// and wait for its socket to go: parallel tests must not inherit a leaked process.
fn stop_daemon_by_home(home: &Path) {
    let pattern = format!("{} serve daemon", home.display());
    if let Ok(out) = Command::new("pgrep").args(["-f", &pattern]).output() {
        for pid in String::from_utf8_lossy(&out.stdout).split_whitespace() {
            let _ = Command::new("kill").arg("-TERM").arg(pid).status();
        }
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while home.join("daemon.sock").exists() {
        assert!(Instant::now() < deadline, "the daemon did not stop");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn setup_on_a_terminal_accepts_the_defaults_and_sets_everything_up() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    let fake_bin = d.path().join("fake-bin");
    std::fs::create_dir_all(&temp_home).unwrap();
    // Fake service tools and one agent, so the defaults are: claude-code, service, yes.
    fake_tool(&fake_bin, "launchctl", "exit 0");
    fake_tool(&fake_bin, "systemctl", "exit 0");
    fake_tool(&fake_bin, "claude", "echo 'claude 1.0'");
    // A credential file to import through the wizard (the daemon knows .env files).
    let creds_dir = d.path().join("project");
    std::fs::create_dir_all(&creds_dir).unwrap();
    let creds = creds_dir.join(".env");
    std::fs::write(&creds, "OPENAI_API_KEY=sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP\n").unwrap();
    let creds_answer = format!("{}\n", creds.display()).into_bytes();
    let path = fake_bin.display().to_string();
    let env = [("PATH", path.as_str())];
    let (rc, text) = cli_pty_env(
        &home,
        &temp_home,
        &["setup"],
        &[
            ("Agents to set up", b"\n"),
            ("Install the boot service", b"\n"),
            // A file that does not exist (with a home-relative path) is reported, then the
            // real one is taken.
            ("Import secrets from a file?", b"~/missing.env\n"),
            ("Import secrets from a file?", &creds_answer),
            // A non-answer asks again.
            ("Set up now?", b"maybe\n"),
            ("Set up now?", b"\n"),
        ],
        Duration::from_secs(60),
        &env,
    );
    assert_eq!(rc, 0, "{text}");
    for line in ["ok   daemon: started", "ok   boot service: installed", "ok   claude-code: set up", "ok   secrets: 1 imported"] {
        assert!(text.contains(line), "{line} missing:\n{text}");
    }
    assert!(text.contains("No file at ~/missing.env"), "{text}");
    assert!(temp_home.join(".claude/settings.json").exists(), "the agent was not set up");
    assert!(service_file_in(&temp_home).exists(), "the boot service file was not written");
    let o = cli_isolated(&home, &temp_home, &["secret", "list"], "", None);
    assert!(out(&o).contains("OPENAI_API_KEY"), "the imported secret is not in the vault: {}", out(&o));

    // Nothing left to do: the daemon answers and the boot service is current.
    let (rc, text) = cli_pty_env(&home, &temp_home, &["setup"], &[("Agents to set up", b"none\n"), ("Import secrets from a file?", b"\n")], Duration::from_secs(30), &env);
    assert_eq!(rc, 0, "{text}");
    assert!(text.contains("Nothing to set up."), "{text}");

    // An explicit agent list skips the agents prompt; an agent already done is a no-op.
    let (rc, text) = cli_pty_env(
        &home,
        &temp_home,
        &["setup", "--agents", "claude-code"],
        &[("Import secrets from a file?", b"\n"), ("Set up now?", b"\n")],
        Duration::from_secs(30),
        &env,
    );
    assert_eq!(rc, 0, "{text}");
    assert!(text.contains("nothing to set up"), "{text}");

    // An explicit bad agent is refused before any prompt.
    let (rc, text) = cli_pty_env(&home, &temp_home, &["setup", "--agents", "not-an-agent"], &[], Duration::from_secs(20), &env);
    assert_eq!(rc, 2, "{text}");
    assert!(text.contains("fix: veilbridge setup --yes"), "{text}");

    // An import that the daemon refuses is reported as a failed step, and the run exits 1.
    let (rc, text) = cli_pty_env(
        &home,
        &temp_home,
        &["setup", "--import", d.path().to_str().unwrap()],
        &[("Agents to set up", b"none\n"), ("Set up now?", b"\n")],
        Duration::from_secs(30),
        &env,
    );
    assert_eq!(rc, 1, "{text}");
    assert!(text.contains("FAIL secrets:"), "{text}");
    assert!(text.contains("next: veilbridge doctor"), "{text}");
    stop_daemon_by_home(&home);

    // Every step that can fail, failing: a home that cannot be created, an agent folder
    // that is a file, a service folder that is a file and an import that does not exist.
    // Each is reported, and the run exits 1.
    let blocked_home = d.path().join("blocked-home");
    let blocked_user = d.path().join("blocked-user");
    std::fs::create_dir_all(&blocked_user).unwrap();
    std::fs::write(&blocked_home, "not a folder").unwrap();
    std::fs::write(blocked_user.join(".claude"), "not a folder").unwrap();
    if cfg!(target_os = "macos") {
        std::fs::create_dir_all(blocked_user.join("Library")).unwrap();
        std::fs::write(blocked_user.join("Library/LaunchAgents"), "not a folder").unwrap();
    } else {
        std::fs::write(blocked_user.join(".config"), "not a folder").unwrap();
    }
    let missing = d.path().join("nope.env");
    let o = cli_isolated(&blocked_home, &blocked_user, &["setup", "--yes", "--agents", "claude-code", "--import", missing.to_str().unwrap()], "", Some(&fake_bin));
    assert_eq!(code(&o), 1, "{} {}", err(&o), out(&o));
    let text = out(&o);
    for line in ["FAIL daemon:", "FAIL boot service:", "FAIL claude-code:", "FAIL secrets:", "next: veilbridge doctor"] {
        assert!(text.contains(line), "{line} missing:\n{text}");
    }
}

#[test]
fn setup_reports_an_interrupt_and_exits_130() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let (rc, text) = cli_pty(
        &home,
        &temp_home,
        &["setup"],
        &[("Agents to set up", b"none\n"), ("Install the boot service", b"n\n"), ("Import secrets from a file?", b"\n"), ("Set up now?", b"\x03")],
        Duration::from_secs(20),
    );
    assert_eq!(rc, 130, "{text}");
    assert!(text.contains("interrupted"), "{text}");
    assert!(!home.exists(), "an interrupted setup must not set up");
}

#[test]
fn the_menu_stores_secret_values_exactly_and_never_echoes_them() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let _daemon = Daemon::start(&home);
    // Leading and trailing spaces, and an interior newline: both must survive.
    let spaced = "  leading and trailing  ";
    let multiline = "first line\nsecond line";
    let hidden_prompt = "Value (not shown";
    let script: Vec<(&str, Vec<u8>)> = vec![
        ("Choose [q]:", b"5\n".to_vec()),
        ("Choose [b]:", b"2\n".to_vec()),
        ("Secret name:", b"SPACED\n".to_vec()),
        (hidden_prompt, format!("{spaced}\n\x04").into_bytes()),
        ("Choose [b]:", b"2\n".to_vec()),
        ("Secret name:", b"MULTI\n".to_vec()),
        (hidden_prompt, format!("{multiline}\n\x04").into_bytes()),
        ("Choose [b]:", b"b\n".to_vec()),
        ("Choose [q]:", b"q\n".to_vec()),
    ];
    let answers: Vec<(&str, &[u8])> = script.iter().map(|(prompt, bytes)| (*prompt, bytes.as_slice())).collect();
    let (rc, text) = cli_pty(&home, &temp_home, &[], &answers, Duration::from_secs(30));
    assert_eq!(rc, 0, "{text}");
    // Echo was off while the values were typed, so they are not in the terminal output.
    assert!(!text.contains("leading and trailing"), "a value was echoed:\n{text}");
    assert!(!text.contains("first line") && !text.contains("second line"), "a value was echoed:\n{text}");

    // The daemon stored both values exactly: scanning the exact text finds them.
    for (input, name) in [(spaced, "SPACED"), (multiline, "MULTI")] {
        let o = cli(&home, &["scan"], input);
        assert_eq!(code(&o), 1, "{name} was not stored as typed: {}", out(&o));
        assert!(out(&o).contains(name), "{name} missing from {}", out(&o));
    }
}

#[test]
fn purge_at_eof_is_not_confirmed_and_deletes_nothing() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let (rc, text) = cli_pty(&home, &temp_home, &["uninstall", "--purge"], &[("delete my secrets", b"\x04")], Duration::from_secs(20));
    assert_eq!(rc, 2, "{text}");
    assert!(text.contains("purge was not confirmed."), "{text}");
    assert!(text.contains("fix: veilbridge uninstall --purge"), "{text}");
    assert!(home.exists(), "nothing may be deleted without the phrase");
}

#[test]
fn uninstall_in_a_fresh_home_reports_only_real_changes() {
    let (d, home) = setup();
    let temp_home = d.path().join("home");
    std::fs::create_dir_all(&temp_home).unwrap();
    let o = cli_isolated(&home, &temp_home, &["uninstall"], "n\n", None);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let text = out(&o);
    assert!(text.contains("nothing to remove"), "fresh uninstall should say nothing to remove: {text}");
    assert!(!text.contains("removed "), "fresh uninstall reported a removal that did not happen: {text}");
}

/// Write an executable stand-in for a tool, so no real service manager is run.
fn fake_tool(dir: &Path, name: &str, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir).unwrap();
    let f = dir.join(name);
    std::fs::write(&f, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Where the boot service file goes for this OS, under an isolated HOME.
fn service_file_in(temp_home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        temp_home.join("Library/LaunchAgents/dev.veilbridge.daemon.plist")
    } else {
        temp_home.join(".config/systemd/user/veilbridge.service")
    }
}

#[test]
fn the_uninstall_chooser_quits_by_default_and_removes_nothing() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let _daemon = Daemon::start(&home);
    let (rc, text) = cli_pty(&home, &temp_home, &["uninstall"], &[("Remove [q]:", b"9\n"), ("Remove [q]:", b"\n")], Duration::from_secs(20));
    assert_eq!(rc, 0, "{text}");
    assert!(text.contains("What should be removed?"), "{text}");
    assert!(text.contains("Choose 1-3, or q to quit."), "{text}");
    assert!(home.join("root.key").exists(), "an empty answer must remove nothing:\n{text}");
}

#[test]
fn the_uninstall_chooser_asks_about_keeping_the_agents_settings() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let o = cli_isolated(&home, &temp_home, &["agent", "install", "claude-code", "--no-register"], "", None);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let settings = temp_home.join(".claude/settings.json");
    assert!(settings.exists(), "the hooks install wrote no settings file");
    let (rc, text) = cli_pty(&home, &temp_home, &["uninstall"], &[("Remove [q]:", b"1\n"), ("Keep the agents' settings", b"n\n")], Duration::from_secs(20));
    assert_eq!(rc, 0, "{text}");
    assert!(text.contains("Keep the agents' settings files and backups? [Y/n]"), "{text}");
    assert!(!settings.exists(), "answering n must clean up the settings file:\n{text}");
}

#[test]
fn the_uninstall_chooser_purges_only_with_the_exact_phrase() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let _daemon = Daemon::start(&home);
    // A wrong phrase is refused with exit 2 and the vault stays.
    let (rc, text) = cli_pty(&home, &temp_home, &["uninstall"], &[("Remove [q]:", b"3\n"), ("delete my secrets", b"not it\n")], Duration::from_secs(20));
    assert_eq!(rc, 2, "{text}");
    assert!(text.contains("purge was not confirmed."), "{text}");
    assert!(home.join("root.key").exists(), "a refused purge must keep the vault");
    // The exact phrase removes the vault and root key.
    let (rc, text) = cli_pty(&home, &temp_home, &["uninstall"], &[("Remove [q]:", b"3\n"), ("delete my secrets", b"delete my secrets\n")], Duration::from_secs(20));
    assert_eq!(rc, 0, "{text}");
    assert!(!home.exists(), "the confirmed purge must remove the home:\n{text}");
    assert!(text.contains("still running"), "the running daemon is called out:\n{text}");
}

#[test]
fn the_uninstall_chooser_machine_removal_keeps_the_vault() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let _daemon = Daemon::start(&home);
    // A boot service file, the managed binary and an installer PATH line to remove.
    let service_file = service_file_in(&temp_home);
    std::fs::create_dir_all(service_file.parent().unwrap()).unwrap();
    std::fs::write(&service_file, "fake service").unwrap();
    let bin = home.join("bin/veilbridge");
    std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
    std::fs::write(&bin, "fake binary").unwrap();
    let zshrc = temp_home.join(".zshrc");
    std::fs::write(&zshrc, "export PATH=\"$HOME/.veilbridge/bin:$PATH\"\nkeep me\n").unwrap();
    // The installer's link into a folder already on PATH.
    let local_bin = temp_home.join(".local/bin");
    std::fs::create_dir_all(&local_bin).unwrap();
    std::os::unix::fs::symlink(&bin, local_bin.join("veilbridge")).unwrap();
    // Fake service tools: the real launchctl/systemctl is never run.
    let fake_bin = d.path().join("fake-bin");
    fake_tool(&fake_bin, "launchctl", "exit 0");
    fake_tool(&fake_bin, "systemctl", "exit 0");
    let path = format!("{}:{}:/usr/bin:/bin", fake_bin.display(), local_bin.display());
    let (rc, text) = cli_pty_env(&home, &temp_home, &["uninstall"], &[("Remove [q]:", b"2\n")], Duration::from_secs(20), &[("PATH", &path)]);
    assert_eq!(rc, 0, "{text}");
    assert!(!service_file.exists(), "the boot service file was not removed:\n{text}");
    assert!(!bin.exists(), "the managed binary was not removed:\n{text}");
    assert!(!local_bin.join("veilbridge").exists(), "the installer's PATH link was not removed:\n{text}");
    let shell_text = std::fs::read_to_string(&zshrc).unwrap();
    assert!(!shell_text.contains(".veilbridge/bin"), "the installer PATH line was not removed: {shell_text}");
    assert!(shell_text.contains("keep me"), "the rest of the shell file was touched: {shell_text}");
    assert!(home.join("root.key").exists(), "choice 2 must keep the vault");
    assert!(text.contains("removed the boot service") && text.contains("removed the installer PATH lines"), "{text}");
}

#[test]
fn a_missing_codex_is_reported_as_not_installed() {
    let (d, home) = setup();
    let temp_home = d.path().join("home");
    let empty_bin = d.path().join("bin");
    std::fs::create_dir_all(&temp_home).unwrap();
    std::fs::create_dir_all(&empty_bin).unwrap();
    let _daemon = Daemon::start(&home);
    let o = cli_isolated(&home, &temp_home, &["status"], "", Some(&empty_bin));
    assert_eq!(code(&o), 0, "{}", err(&o));
    let text = out(&o);
    assert!(text.contains("codex         not installed"), "expected not installed for missing codex: {text}");
    assert!(!text.contains("unknown"), "status should not say unknown for a missing agent: {text}");
}

#[test]
fn status_reports_a_running_daemon() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    let o = cli(&home, &["status"], "");
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(out(&o).contains("Daemon      running") && out(&o).contains("Vault       0 secrets"), "{}", out(&o));
}

#[test]
fn status_reports_an_agent_with_installed_hooks_as_protected() {
    let (d, home) = setup();
    let temp_home = d.path().join("user");
    std::fs::create_dir_all(&temp_home).unwrap();
    let o = cli_isolated(&home, &temp_home, &["agent", "install", "claude-code", "--no-register"], "", None);
    assert_eq!(code(&o), 0, "{}", err(&o));
    // The check agrees, on its ok path.
    let o = cli_isolated(&home, &temp_home, &["agent", "check", "claude-code"], "", None);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(out(&o).contains("hooks installed as user-level hooks"), "{}", out(&o));
    // And status shows the agent protected, with the user-level scope.
    let _daemon = Daemon::start(&home);
    let o = cli_isolated(&home, &temp_home, &["status"], "", None);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let text = out(&o);
    assert!(text.lines().any(|l| l.trim_start().starts_with("claude-code") && l.contains("protected") && l.contains("user-level")), "{text}");
}

#[test]
fn add_a_secret_then_scan_and_sanitize_text_that_contains_it() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);

    let o = cli(&home, &["secret", "add", "OPENAI_API_KEY"], &format!("{KEY}\n"));
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(out(&o).trim(), "added OPENAI_API_KEY");
    assert!(!out(&o).contains(KEY) && !err(&o).contains(KEY));

    let text = format!("export OPENAI_API_KEY={KEY}\n");
    let scan = cli(&home, &["scan"], &text);
    assert_eq!(code(&scan), 1, "scan exits 1 when it finds a secret");
    assert!(out(&scan).contains("1 secret found") && out(&scan).contains("OPENAI_API_KEY") && out(&scan).contains("known"), "{}", out(&scan));
    assert!(!out(&scan).contains(KEY), "scan never prints the secret");

    let json = cli(&home, &["scan", "--json"], &text);
    let v: serde_json::Value = serde_json::from_str(&out(&json)).unwrap();
    assert_eq!(v["detections"][0]["detail"], "OPENAI_API_KEY");
    assert_eq!((v["detections"][0]["start"].as_u64(), v["detections"][0]["end"].as_u64()), (Some(22), Some(22 + KEY.len() as u64)));

    let san = cli(&home, &["sanitize"], &text);
    assert_eq!(code(&san), 0);
    assert_eq!(out(&san), "export OPENAI_API_KEY=<S1>\n", "only the placeholder is printed");
    assert!(err(&san).contains("1 secret replaced"));
    assert!(!out(&san).contains(KEY) && !err(&san).contains(KEY));
}

#[test]
fn explain_names_the_rule_and_never_the_secret_or_its_name() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    let name = "TEAM_CANARY";
    let canary = ["Zq7Lm2Xv", "9Rb4Nc8Wd1Ks6"].concat();
    let o = cli(&home, &["secret", "add", name], &format!("{canary}\n"));
    assert_eq!(code(&o), 0, "{}", err(&o));

    let o = cli(&home, &["scan", "--explain"], &format!("x = {canary}\n"));
    let shown = format!("{}{}", out(&o), err(&o));
    assert!(shown.contains("known-value"), "{shown}");
    assert!(!shown.contains(&canary), "explain printed the value: {shown}");
    assert!(!shown.contains(name), "explain printed the secret's name: {shown}");

    // A provider format names its rule too.
    let gh = ["ghp_", "aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6"].concat();
    let o = cli(&home, &["scan", "--explain"], &format!("t={gh}\n"));
    assert!(out(&o).contains("provider-format:github-token"), "{}", out(&o));

    // Without --explain the detail column is unchanged.
    let o = cli(&home, &["scan"], &format!("x = {canary}\n"));
    assert!(out(&o).contains(name), "{}", out(&o));
    assert!(!out(&o).contains("known-value"), "{}", out(&o));
}

/// `veilbridge --home HOME ARGS` started in `dir`, with no terminal attached.
fn cli_in(dir: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .arg("--home")
        .arg(home)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

#[test]
fn agent_install_registers_credential_files_only_when_asked_and_never_prints_values() {
    let (dir, home) = setup();
    let _daemon = Daemon::start(&home);
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let secret = ["sk-proj-", "Zq7Lm2Xv9Rb4Nc8Wd1Ks6"].concat();
    std::fs::write(
        project.join(".env"),
        format!("OPENAI_API_KEY={secret}\nPORT=3000\nNODE_ENV=production\nDEBUG=true\n"),
    )
    .unwrap();
    let (cfg, sys, managed) = (dir.path().join("cfg"), dir.path().join("sys"), dir.path().join("m"));
    let args = |extra: &[&'static str]| {
        let mut a = vec![
            "agent",
            "install",
            "claude-code",
            "--config-dir",
            cfg.to_str().unwrap(),
            "--system-dir",
            sys.to_str().unwrap(),
            "--managed-dir",
            managed.to_str().unwrap(),
        ];
        a.extend_from_slice(extra);
        a
    };

    // --no-register reads and stores nothing.
    let o = cli_in(&project, &home, &args(&["--no-register"]));
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(!format!("{}{}", out(&o), err(&o)).contains("OPENAI_API_KEY"), "{}", out(&o));
    assert!(out(&cli(&home, &["secret", "list"], "")).contains("no secrets"));

    // --register previews the names and stores them, never a value.
    let o = cli_in(&project, &home, &args(&["--register"]));
    assert_eq!(code(&o), 0, "{}", err(&o));
    let shown = format!("{}{}", out(&o), err(&o));
    assert!(shown.contains("OPENAI_API_KEY") && shown.contains("registered"), "{shown}");
    assert!(!shown.contains(&secret), "a value reached the output: {shown}");
    let list = out(&cli(&home, &["secret", "list"], ""));
    assert!(list.contains("OPENAI_API_KEY"), "{list}");
    assert!(!list.contains("PORT") && !list.contains("NODE_ENV") && !list.contains("DEBUG"), "ordinary values registered: {list}");
}

#[test]
fn the_rule_kill_switch_works_from_the_environment() {
    let (_d, home) = setup();
    // One enforced rule turned off at daemon start; the others keep enforcing.
    let _daemon = Daemon::start_with(&home, &[("VEILBRIDGE_RULES_REPORT_ONLY", "header:basic-auth")]);
    use base64::Engine as _;
    let pair = base64::engine::general_purpose::STANDARD.encode(format!("deploy:{}", "Zq7Lm2Xv9Rb4"));
    let header = format!("Authorization: Basic {pair}");
    let o = cli(&home, &["scan", "--explain"], &header);
    assert!(out(&o).contains("header:basic-auth (report only)"), "{}", out(&o));
    let o = cli(&home, &["sanitize"], &header);
    assert_eq!(out(&o), header, "a killed rule replaces nothing");

    // The AWS proximity rule was not killed: still actionable.
    let aws = ["wJalrXUtnFEMI/", "K7MDENG/bPxRfiCYEXAMPLEKEY"].concat();
    let akia = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
    let o = cli(&home, &["scan", "--json"], &format!("{akia}\n{aws}"));
    let v: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    let aws_hit = v["detections"].as_array().unwrap().iter().find(|d| d["rule"] == "provider-format:aws-secret-access-key").expect("the AWS rule matched");
    assert_eq!(aws_hit["report_only"], false);
}

#[test]
fn clean_text_exits_zero_and_changes_nothing() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    cli(&home, &["secret", "add", "KEY"], KEY);
    let text = "fn main() {\n    println!(\"hello\");\n}\n";
    let scan = cli(&home, &["scan"], text);
    assert_eq!((code(&scan), out(&scan).trim()), (0, "no secrets found"));
    assert_eq!(out(&cli(&home, &["sanitize"], text)), text);
    assert_eq!(out(&cli(&home, &["sanitize"], "")), "");
}

#[test]
fn sessions_keep_aliases_stable_and_number_from_one() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    cli(&home, &["secret", "add", "KEY"], KEY);
    cli(&home, &["secret", "add", "DB"], DB);
    let text = format!("{DB} {KEY} {DB}");
    assert_eq!(out(&cli(&home, &["sanitize", "--session", "a"], &text)), "<S1> <S2> <S1>");
    assert_eq!(out(&cli(&home, &["sanitize", "--session", "a"], &text)), "<S1> <S2> <S1>");
    assert_eq!(out(&cli(&home, &["sanitize", "--session", "b"], &format!("{KEY} {DB}"))), "<S1> <S2>");
}

#[test]
fn import_a_credential_file_and_list_what_was_found_without_showing_values() {
    let (dir, home) = setup();
    let _daemon = Daemon::start(&home);
    let env = dir.path().join("project").join(".env");
    std::fs::create_dir_all(env.parent().unwrap()).unwrap();
    std::fs::write(&env, format!("APP_ENV=production\nPORT=8080\nOPENAI_API_KEY={KEY}\nDATABASE_URL={DB}\n")).unwrap();

    let disc = cli(&home, &["secret", "discover", dir.path().to_str().unwrap()], "");
    assert!(out(&disc).contains("DotEnv") && out(&disc).contains(".env"), "{}", out(&disc));
    assert!(err(&disc).contains("nothing was read"));
    assert_eq!(out(&cli(&home, &["status"], "")).matches("Vault       0 secrets").count(), 1, "discovering imported nothing");

    let imp = cli(&home, &["secret", "import", env.to_str().unwrap()], "");
    assert_eq!(code(&imp), 0, "{}", err(&imp));
    assert!(out(&imp).contains("4 entries, 2 secrets"), "{}", out(&imp));

    let list = cli(&home, &["secret", "list"], "");
    assert!(out(&list).contains("OPENAI_API_KEY") && out(&list).contains("DATABASE_URL") && out(&list).contains(".env"), "{}", out(&list));
    assert!(!out(&list).contains("APP_ENV") && !out(&list).contains("PORT"), "configuration is not a secret");
    for secret in [KEY, "Zq7Lm2Xv9Rb4Nc8Wd1Ks6"] {
        assert!(!out(&list).contains(secret) && !err(&list).contains(secret), "list must never print a value");
    }
    assert_eq!(out(&cli(&home, &["sanitize"], &format!("{KEY} {DB}"))), "<S1> <S2>");
}

#[test]
fn secrets_survive_stopping_and_restarting_the_daemon() {
    let (_d, home) = setup();
    let daemon = Daemon::start(&home);
    cli(&home, &["secret", "add", "KEY"], KEY);
    daemon.stop();

    let down = cli(&home, &["scan"], KEY);
    assert_eq!(code(&down), 2);
    assert!(err(&down).contains("daemon is not running") && err(&down).contains("veilbridge serve daemon"), "{}", err(&down));

    let _again = Daemon::start(&home);
    assert_eq!(out(&cli(&home, &["sanitize"], &format!("key {KEY}"))), "key <S1>");
    assert!(out(&cli(&home, &["status"], "")).contains("Vault       1 secrets"));
}

#[test]
fn every_command_says_plainly_when_there_is_no_daemon() {
    let (_d, home) = setup();
    // status still exits 2, but prints its offline snapshot on stdout instead of an error.
    let o = cli(&home, &["status"], "value-that-must-not-be-echoed");
    assert_eq!(code(&o), 2);
    assert!(out(&o).contains("Daemon      offline"), "{}", out(&o));
    assert!(!out(&o).contains("value-that-must-not-be-echoed") && !err(&o).contains("value-that-must-not-be-echoed"));
    for args in [&["scan"][..], &["sanitize"], &["secret", "list"], &["secret", "add", "K"]] {
        let o = cli(&home, args, "value-that-must-not-be-echoed");
        assert_eq!(code(&o), 2, "{args:?}");
        assert!(err(&o).contains("not running"), "{args:?}: {}", err(&o));
        assert!(!err(&o).contains("value-that-must-not-be-echoed") && out(&o).is_empty());
    }
}

#[test]
fn a_second_daemon_on_the_same_home_is_refused() {
    let (_d, home) = setup();
    let _first = Daemon::start(&home);
    let second = Command::new(BIN).arg("--home").arg(&home).args(["serve", "daemon"]).stdin(Stdio::null()).output().unwrap();
    assert_eq!(code(&second), 2);
    assert!(err(&second).contains("already running"), "{}", err(&second));
    assert!(cli(&home, &["status"], "").status.success(), "the first one is unaffected");
}

#[test]
fn bad_input_is_refused_with_a_clear_message() {
    let (dir, home) = setup();
    let _daemon = Daemon::start(&home);
    let o = cli(&home, &["secret", "add", "K", "--class", "public"], KEY);
    assert_eq!(code(&o), 2);
    assert!(err(&o).contains("class must be"), "{}", err(&o));
    assert!(!err(&o).contains(KEY));

    let missing = cli(&home, &["scan", dir.path().join("nope").to_str().unwrap()], "");
    assert_eq!(code(&missing), 2);
    assert!(err(&missing).contains("cannot read"));

    let notes = dir.path().join("notes.txt");
    std::fs::write(&notes, "x").unwrap();
    let imp = cli(&home, &["secret", "import", notes.to_str().unwrap()], "");
    assert_eq!(code(&imp), 2);
    assert!(err(&imp).contains("not a known credential file"), "{}", err(&imp));

    let mut child = Command::new(BIN).arg("--home").arg(&home).arg("scan").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let _ = child.stdin.take().unwrap().write_all(&[0xff, 0xfe, 0x00]);
    let bin = child.wait_with_output().unwrap();
    assert_eq!(code(&bin), 2);
    assert!(err(&bin).contains("not valid UTF-8"));
}

#[test]
fn a_short_secret_is_stored_but_the_user_is_warned_it_cannot_be_matched() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    let o = cli(&home, &["secret", "add", "PIN"], "1234567\n");
    assert_eq!(code(&o), 0);
    assert!(err(&o).contains("under 12 bytes"), "{}", err(&o));
}

#[test]
fn two_homes_do_not_share_secrets() {
    let (_d1, home1) = setup();
    let (_d2, home2) = setup();
    let _a = Daemon::start(&home1);
    let _b = Daemon::start(&home2);
    cli(&home1, &["secret", "add", "KEY"], KEY);
    assert_eq!(code(&cli(&home1, &["scan"], KEY)), 1);
    assert_eq!(code(&cli(&home2, &["scan"], KEY)), 1, "the pattern still catches an OpenAI-shaped key in the other home");
    assert_eq!(out(&cli(&home2, &["status"], "")).matches("Vault       0 secrets").count(), 1);
    assert!(out(&cli(&home1, &["status"], "")).contains("Vault       1 secrets"));
}

#[test]
fn a_large_input_round_trips_and_an_oversized_one_is_refused() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    cli(&home, &["secret", "add", "KEY"], KEY);
    let big = format!("{}{KEY}{}", "line of ordinary text\n".repeat(60_000), "\nmore\n".repeat(1000));
    let o = cli(&home, &["sanitize"], &big);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(out(&o).contains("<S1>") && !out(&o).contains(KEY));
    let huge = "x".repeat(3 * 1024 * 1024 + 10);
    let o = cli(&home, &["scan"], &huge);
    assert_eq!(code(&o), 2);
    assert!(err(&o).contains("input is over"), "{}", err(&o));
}

#[test]
fn a_request_to_the_daemon_is_fast() {
    use vb_ipc::{Body, Client};
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    cli(&home, &["secret", "add", "KEY"], KEY);
    let mut client = Client::connect(&home.join("daemon.sock")).unwrap();
    let text = format!("{}token {KEY}\n{}", "ordinary line of code here\n".repeat(200), "more code\n".repeat(200));
    // Best of three rounds: another test running in parallel can spike one round,
    // but a regression (an order of magnitude) shows in all of them.
    let mut p99 = Duration::MAX;
    for _ in 0..3 {
        let mut times: Vec<Duration> = (0..300)
            .map(|_| {
                let t = Instant::now();
                client.call(Body::Sanitize { project: "p".into(), session: "s".into(), text: text.clone() }).unwrap();
                t.elapsed()
            })
            .collect();
        times.sort();
        p99 = p99.min(times[times.len() * 99 / 100]);
        eprintln!("sanitize a {} byte text through the daemon: p50 {:?}, p99 {:?}", text.len(), times[times.len() / 2], times[times.len() * 99 / 100]);
    }
    assert!(p99 < Duration::from_millis(30), "p99 {p99:?} is over the 30 ms budget");
}

#[test]
fn display_restores_only_reversible_values_under_the_display_policy() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    let reversible = "ada.lovelace@example.com";
    let secret = "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP";
    let o = cli(&home, &["secret", "add", "EMAIL", "--class", "reversible"], reversible);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let o = cli(&home, &["secret", "add", "KEY", "--class", "use_only"], secret);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let text = format!("mail {reversible} key {secret}");
    let o = cli(&home, &["sanitize", "--project", "proj", "--session", "s1"], &text);
    let clean = out(&o);
    assert!(clean.contains("@vb.invalid") && clean.contains("<S1>"), "{clean}");

    // Without display policy nothing is restored.
    let o = cli(&home, &["display", "--project", "proj", "--session", "s1"], &clean);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(out(&o), clean, "display must not restore without policy");

    // With display policy, only the reversible value is restored; the secret never is.
    std::fs::write(home.join("display-policy.toml"), "restore_in_responses = \"display_only\"\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(home.join("display-policy.toml"), std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let o = cli(&home, &["display", "--project", "proj", "--session", "s1"], &clean);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let shown = out(&o);
    assert!(shown.contains(reversible), "{shown}");
    assert!(!shown.contains(secret) && shown.contains("<S1>"), "a secret must never be restored: {shown}");
    assert!(err(&o).contains("1 reversible value shown"), "{}", err(&o));
}

#[test]
fn scrub_replaces_registered_secrets_in_a_file_and_leaves_other_text() {
    let (d, home) = setup();
    let _daemon = Daemon::start(&home);
    let secret = "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP";
    let o = cli(&home, &["secret", "add", "KEY", "--class", "use_only"], secret);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let file = d.path().join("transcript.jsonl");
    let content = format!("{{\"text\":\"debug {secret}\",\"email\":\"user@real-oops.org\"}}\n");
    std::fs::write(&file, &content).unwrap();
    let o = cli(&home, &["scrub", "--project", "proj", file.to_str().unwrap()], "");
    assert_eq!(code(&o), 0, "{}", err(&o));
    let clean = out(&o);
    assert!(!clean.contains(secret) && clean.contains("<S1>"), "{clean}");
    assert!(clean.contains("user@real-oops.org"), "ordinary text must stay: {clean}");
    assert!(err(&o).contains("1 registered secret occurrence"), "{}", err(&o));
    // Standard input works too.
    let o = cli(&home, &["scrub", "--project", "proj"], &format!("again {secret}"));
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(!out(&o).contains(secret) && out(&o).contains("<S1>"), "{}", out(&o));
}

#[test]
fn human_only_exec_waits_for_an_approval_and_then_runs_once() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    std::fs::write(home.join("policy.toml"), "mode = \"human_only\"\n").unwrap();
    let secret = "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP";
    let o = cli(&home, &["secret", "add", "KEY", "--class", "use_only"], secret);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let o = cli(&home, &["sanitize", "--session", "s1"], &format!("k {secret}"));
    let clean = out(&o);
    assert!(clean.contains("<S1>"), "{clean}");

    // Start an alias-restoring exec: it must pause for approval instead of running or refusing outright.
    let child = std::process::Command::new(BIN)
        .arg("--home")
        .arg(&home)
        .args(["exec", "--session", "s1", "--", "/bin/sh", "-c", "echo <S1>"])
        .env("VEILBRIDGE_APPROVAL_TIMEOUT_SECS", "20")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let id: u64 = loop {
        let o = cli(&home, &["approvals", "list"], "");
        let listing = out(&o);
        if let Some(line) = listing.lines().find(|l| l.contains("pending") && l.contains("echo <S1>")) {
            break line.split_whitespace().next().unwrap().parse().unwrap();
        }
        assert!(Instant::now() < deadline, "no pending approval appeared: {listing}");
        std::thread::sleep(Duration::from_millis(100));
    };
    // Approve it from a human channel (what the dashboard or a terminal CLI does): the
    // daemon's sealed key, presented over its socket. The waiting exec then runs once.
    let capability = std::fs::read_to_string(home.join("approvals.key")).unwrap().trim().to_string();
    let mut client = vb_ipc::Client::connect(&home.join("daemon.sock")).unwrap();
    let decided = client.call(vb_ipc::Body::ApprovalDecide { approval_id: id, approve: true, capability }).unwrap();
    assert!(matches!(decided, vb_ipc::Outcome::Ok { .. }), "{decided:?}");
    // The CLI itself only approves from an interactive terminal, which an agent has not.
    let o = cli(&home, &["approvals", "approve", &id.to_string()], "");
    assert_eq!(code(&o), 2, "{}", err(&o));
    assert!(err(&o).contains("interactive terminal"), "{}", err(&o));
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("<S1>") && !stdout.contains(secret), "{stdout}");

    // A new request is not covered by the old approval: with a short timeout it expires and nothing runs.
    let o = std::process::Command::new(BIN)
        .arg("--home")
        .arg(&home)
        .args(["exec", "--session", "s1", "--", "/bin/sh", "-c", "echo <S1>"])
        .env("VEILBRIDGE_APPROVAL_TIMEOUT_SECS", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_ne!(o.status.code(), Some(0));
    let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(text.contains("timed out") && !text.contains(secret), "{text}");
}

/// The release asset target for this machine (the test runs on Linux in Docker and macOS
/// locally, and both publish binaries for x86_64 and aarch64).
fn update_target() -> String {
    if std::env::consts::OS == "macos" {
        format!("{}-apple-darwin", std::env::consts::ARCH)
    } else {
        format!("{}-unknown-linux-gnu", std::env::consts::ARCH)
    }
}

fn tar_gz(name: &str, payload: &str) -> Vec<u8> {
    use std::io::Write as _;
    let mut tar = Vec::new();
    let mut header = [0u8; 512];
    header[..name.len()].copy_from_slice(name.as_bytes());
    let size = format!("{:0>11}", format!("{:o}", payload.len()));
    header[124..135].copy_from_slice(size.as_bytes());
    header[156] = b'0';
    tar.extend_from_slice(&header);
    tar.extend_from_slice(payload.as_bytes());
    tar.resize(1024, 0);
    let mut gz = Vec::new();
    let mut enc = flate2::write::GzEncoder::new(&mut gz, flate2::Compression::fast());
    enc.write_all(&tar).unwrap();
    enc.finish().unwrap();
    gz
}

fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// A one-shot HTTP release server: SHASUMS256.txt gets `sums`, every other path `archive`.
fn serve_release(archive: Vec<u8>, sums: String) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 4096];
            let n = std::io::Read::read(&mut stream, &mut buf).unwrap_or(0);
            let request = String::from_utf8_lossy(&buf[..n]).to_string();
            let body = if request.contains("SHASUMS256.txt") { sums.clone().into_bytes() } else { archive.clone() };
            let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\ncontent-type: application/octet-stream\r\nconnection: close\r\n\r\n", body.len());
            let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
            let _ = std::io::Write::write_all(&mut stream, &body);
        }
    });
    port
}

#[test]
fn update_replaces_the_binary_only_after_the_checksum_matches() {
    let d = tempfile::tempdir().unwrap();
    let dest = d.path().join("veilbridge");
    std::fs::write(&dest, "old").unwrap();
    let asset = format!("veilbridge-{}.tar.gz", update_target());
    let archive = tar_gz("veilbridge", "#!/bin/sh\necho veilbridge 9.9.9\n");
    let sums = format!("{}  {asset}\n", sha256_hex(&archive));
    let base = |port: u16| format!("http://127.0.0.1:{port}/releases");
    let run = |args: &[&str]| std::process::Command::new(BIN).arg("update").args(args).output().unwrap();

    // --check reports the available version and changes nothing.
    let port = serve_release(archive.clone(), sums.clone());
    let o = run(&["--check", "--base-url", &base(port), "--dest", dest.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("9.9.9"), "{}", String::from_utf8_lossy(&o.stdout));
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "old");

    // A checksum that does not match refuses and leaves the old binary.
    let port = serve_release(archive.clone(), format!("{}  {asset}\n", "0".repeat(64)));
    let o = run(&["--base-url", &base(port), "--dest", dest.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2), "{}", String::from_utf8_lossy(&o.stdout));
    assert!(String::from_utf8_lossy(&o.stderr).contains("checksum mismatch"), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "old");

    // A verified archive replaces the destination.
    let port = serve_release(archive.clone(), sums.clone());
    let o = run(&["--base-url", &base(port), "--dest", dest.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("installed"), "{}", String::from_utf8_lossy(&o.stdout));
    assert!(std::fs::read_to_string(&dest).unwrap().contains("9.9.9"));

    // No backup is left behind after a successful update.
    assert!(!std::fs::read_dir(d.path()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(".veilbridge-previous-")));

    // A release whose binary does not run is rolled back: the destination keeps the old one.
    let broken = tar_gz("veilbridge", "#!/bin/sh\nexit 1\n");
    let broken_sums = format!("{}  {asset}\n", sha256_hex(&broken));
    let port = serve_release(broken, broken_sums);
    let before = std::fs::read_to_string(&dest).unwrap();
    let o = run(&["--base-url", &base(port), "--dest", dest.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2), "{}", String::from_utf8_lossy(&o.stdout));
    assert!(String::from_utf8_lossy(&o.stderr).contains("previous one was restored"), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), before);

    // The destination's own version decides what is new, not this process's: an older
    // install behind --dest is updated even though the running binary is newer.
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(&dest, "#!/bin/sh\necho veilbridge 1.0.0\n").unwrap();
        std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let port = serve_release(archive.clone(), sums.clone());
    let o = run(&["--base-url", &base(port), "--dest", dest.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(stdout.contains("updated") && stdout.contains("was 1.0.0"), "{stdout}");
    assert!(std::fs::read_to_string(&dest).unwrap().contains("9.9.9"));

    // A destination already at that version is left alone.
    let port = serve_release(archive, sums);
    let o = run(&["--base-url", &base(port), "--dest", dest.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("already up to date"), "{}", String::from_utf8_lossy(&o.stdout));

    // The same version is not downloaded again over itself.
    let same = tar_gz("veilbridge", &format!("#!/bin/sh\necho veilbridge {}\n", env!("CARGO_PKG_VERSION")));
    let sums = format!("{}  {asset}\n", sha256_hex(&same));
    let port = serve_release(same, sums);
    std::fs::write(&dest, "old").unwrap();
    let o = run(&["--base-url", &base(port), "--dest", dest.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("already up to date"), "{}", String::from_utf8_lossy(&o.stdout));
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "old");
}

/// Every screen in the committed baseline, split into (arguments, help text).
fn baseline_sections() -> Vec<(String, String)> {
    let baseline = include_str!("fixtures/help_baseline.txt");
    let mut sections: Vec<(String, String)> = Vec::new();
    for line in baseline.lines() {
        if let Some(args) = line.strip_prefix("### ") {
            sections.push((args.trim().to_string(), String::new()));
        } else if let Some((_, text)) = sections.last_mut() {
            text.push_str(line);
            text.push('\n');
        }
    }
    sections
}

/// The visible commands the baseline's top-level help lists.
fn baseline_commands(help: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut inside = false;
    for line in help.lines() {
        if line.trim() == "Commands:" {
            inside = true;
            continue;
        }
        if inside {
            if line.trim().is_empty() {
                break;
            }
            if let Some(rest) = line.strip_prefix("  ")
                && let Some(name) = rest.split_whitespace().next()
                && name != "help"
            {
                names.push(name.to_string());
            }
        }
    }
    names
}

#[test]
fn every_baseline_help_screen_keeps_its_commands_and_options() {
    let sections = baseline_sections();
    assert!(sections.len() > 30, "the baseline did not parse ({} sections)", sections.len());
    for (args, old) in sections {
        let argv: Vec<&str> = args.split_whitespace().collect();
        let output = std::process::Command::new(BIN).args(&argv).arg("--help").output().unwrap();
        assert!(output.status.success(), "`veilbridge {args} --help` failed");
        let new = String::from_utf8_lossy(&output.stdout);
        let mut options: Vec<&str> = old
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .filter(|word| word.starts_with("--") && word.len() > 2)
            .collect();
        options.sort();
        options.dedup();
        for option in options {
            assert!(new.contains(option), "`veilbridge {args} --help` no longer mentions {option}:\n{new}");
        }
        if argv.is_empty() {
            for name in baseline_commands(&old) {
                let output = std::process::Command::new(BIN).arg(&name).arg("--help").output().unwrap();
                assert!(output.status.success(), "the command {name} is gone");
            }
        }
    }
}

#[test]
fn run_uses_the_agents_own_config_variable() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("cfg");
    let bin = dir.path().join("bin");
    // The project folder is the run's writable set under file sealing, so the stand-in
    // writes its record there.
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).unwrap();
    let seen = project.join("seen.txt");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    // A stand-in opencode that records the config folder it was started with.
    let fake = bin.join("opencode");
    std::fs::write(&fake, format!("#!/bin/sh\necho \"OPENCODE_CONFIG_DIR=$OPENCODE_CONFIG_DIR\" > {}\n", seen.display())).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let home = dir.path().join("home");
    let sys = dir.path().join("sys");
    let managed = dir.path().join("managed");
    // The hooks are installed in that folder, as a real setup has them.
    let i = Command::new(BIN)
        .arg("--home")
        .arg(&home)
        .args(["agent", "install", "opencode", "--config-dir"])
        .arg(&cfg)
        .arg("--system-dir")
        .arg(&sys)
        .arg("--managed-dir")
        .arg(&managed)
        .env("VEILBRIDGE_OPENCODE_MAJOR", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(code(&i), 0, "{}", err(&i));
    // `--config-dir` is gone from run: the agent's own variable names the folder, and
    // the launcher checks the hooks there.
    let o = Command::new(BIN)
        .arg("--home")
        .arg(&home)
        .args(["run", "opencode"])
        .env("OPENCODE_CONFIG_DIR", &cfg)
        .env("VEILBRIDGE_SYSTEM_DIR", &sys)
        .env("VEILBRIDGE_MANAGED_DIR", &managed)
        .env("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default()))
        .env("VEILBRIDGE_OPENCODE_MAJOR", "1")
        .current_dir(&project)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(code(&o), 0, "{}", err(&o));
    let text = std::fs::read_to_string(&seen).unwrap();
    assert_eq!(text.trim(), format!("OPENCODE_CONFIG_DIR={}", cfg.display()), "the agent did not get the config dir");
}

#[test]
fn uninstall_cleans_every_agent_from_an_isolated_home() {
    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    found.extend(walk(&p));
                } else {
                    found.push(p);
                }
            }
        }
        found
    }
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("vb-home");
    let user = dir.path().join("user-home");
    std::fs::create_dir_all(&user).unwrap();
    let isolated = |c: &mut Command| {
        c.env("HOME", &user).env_remove("XDG_CONFIG_HOME");
        for v in ["CLAUDE_CONFIG_DIR", "CODEX_HOME", "GEMINI_CLI_HOME", "COPILOT_HOME", "OPENCODE_CONFIG_DIR", "PI_CODING_AGENT_DIR", "CURSOR_CONFIG_DIR"] {
            c.env_remove(v);
        }
    };
    for agent in ["opencode", "claude-code"] {
        let mut c = Command::new(BIN);
        c.args(["--home", home.to_str().unwrap(), "agent", "install", agent]);
        isolated(&mut c);
        let o = c.output().unwrap();
        assert_eq!(code(&o), 0, "agent install {agent}: {}", err(&o));
    }
    assert!(walk(&user).iter().any(|p| p.to_string_lossy().contains("veilbridge")), "nothing was installed to clean");
    let mut c = Command::new(BIN);
    c.args(["--home", home.to_str().unwrap(), "uninstall"]).stdin(Stdio::null());
    isolated(&mut c);
    let o = c.output().unwrap();
    assert_eq!(code(&o), 0, "{}", err(&o));
    let left: Vec<PathBuf> = walk(&user).into_iter().filter(|p| p.to_string_lossy().contains("veilbridge")).collect();
    assert!(left.is_empty(), "uninstall left {left:?}");
}

#[test]
fn agent_install_check_remove_round_trips_for_every_agent() {
    let (_d, home) = setup();
    let root = tempfile::tempdir().unwrap();
    fn files(p: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut found = Vec::new();
        if let Ok(entries) = std::fs::read_dir(p) {
            for e in entries.flatten() {
                let path = e.path();
                if path.is_dir() {
                    found.extend(files(&path));
                } else {
                    found.push((path.clone(), std::fs::read(&path).unwrap_or_default()));
                }
            }
        }
        found.sort();
        found
    }
    for agent in ["claude-code", "codex", "gemini-cli", "copilot-cli", "opencode", "omp", "cursor"] {
        let d = root.path().join(agent);
        let (cfg, sys, managed) = (d.join("cfg"), d.join("sys"), d.join("m"));
        for dir in [&cfg, &sys, &managed] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let command = |sub: &str| {
            let mut c = Command::new(BIN);
            c.arg("--home").arg(&home).args(["agent", sub, agent, "--config-dir"]).arg(&cfg).args(["--system-dir"]).arg(&sys).args(["--managed-dir"]).arg(&managed);
            if sub == "install" {
                c.arg("--no-register");
            }
            // OpenCode 1.x and 2.x keep the server in different places; 1.x is the default here.
            c.env("VEILBRIDGE_OPENCODE_MAJOR", "1");
            c.output().unwrap()
        };

        // install: hooks, MCP and instructions, each in its own file.
        let o = command("install");
        assert_eq!(code(&o), 0, "{agent}: {}{}", out(&o), err(&o));
        // The three files the old hooks/mcp/skill commands wrote, at their expected paths
        // (the MCP file's exact shape is what `agent check` below verifies).
        let spec = veilbridge::agents::spec(agent).unwrap();
        assert!(cfg.join(spec.settings_rel).exists(), "{agent}: no hooks settings at {}", spec.settings_rel);
        let mut dir = cfg.join(spec.settings_rel);
        for _ in 0..spec.dir_up {
            dir = dir.parent().unwrap().to_path_buf();
        }
        assert!(dir.join(spec.instructions.rel).exists(), "{agent}: no instructions at {}", spec.instructions.rel);
        // The second install takes the one-time backup of the settings it rewrites.
        let o = command("install");
        assert_eq!(code(&o), 0, "{agent}: {}{}", out(&o), err(&o));
        let installed = files(&d);
        // From then on install changes nothing.
        let o = command("install");
        assert_eq!(code(&o), 0, "{agent}: {}{}", out(&o), err(&o));
        assert_eq!(files(&d), installed, "{agent}: an install changed files again");

        // check: one ok line each for hooks, MCP and instructions.
        let o = command("check");
        // Codex's check asks the real codex whether it trusts the hooks, so it is only
        // conclusive where codex is installed.
        if agent == "codex" && std::process::Command::new("codex").arg("--version").output().is_err() {
            eprintln!("skip: agent check codex - codex is not installed here");
        } else {
            assert_eq!(code(&o), 0, "{agent}: {}{}", out(&o), err(&o));
            let shown = format!("{}{}", out(&o), err(&o));
            for what in ["hooks", "MCP server", "instructions"] {
                assert!(shown.contains(&format!("ok   {agent}: {what}")) || shown.contains(&format!("ok   {agent}: hooks installed")), "{agent}: no ok line for {what}: {shown}");
            }
        }

        // remove cleans up what install wrote.
        let o = command("remove");
        assert_eq!(code(&o), 0, "{agent}: {}{}", out(&o), err(&o));
        // The one-time backup of the agent's own settings is kept on purpose; nothing else stays.
        let left: Vec<_> = files(&d).into_iter().filter(|(p, c)| {
            !p.to_string_lossy().ends_with(".veilbridge-backup") && (p.to_string_lossy().contains("veilbridge") || String::from_utf8_lossy(c).contains("veilbridge"))
        }).collect();
        assert!(left.is_empty(), "{agent}: remove left {left:?}");
        let o = command("check");
        assert_eq!(code(&o), 1, "{agent}: check after remove: {}{}", out(&o), err(&o));

        // OpenCode 2.x keeps the server under `mcp.servers` and migrates the 1.x entry.
        if agent == "opencode" {
            let with_major = |sub: &str, major: &str| {
                let mut c = Command::new(BIN);
                c.arg("--home").arg(&home)
                    .args(["agent", sub, "opencode", "--config-dir"]).arg(&cfg).args(["--system-dir"]).arg(&sys).args(["--managed-dir"]).arg(&managed)
                    .env("VEILBRIDGE_OPENCODE_MAJOR", major);
                if sub == "install" {
                    c.arg("--no-register");
                }
                c.output().unwrap()
            };
            let o = with_major("install", "1");
            assert_eq!(code(&o), 0, "{}{}", out(&o), err(&o));
            let v1: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cfg.join("opencode.json")).unwrap()).unwrap();
            assert!(v1["mcp"]["veilbridge"].is_object(), "{v1}");
            let o = with_major("install", "2");
            assert_eq!(code(&o), 0, "{}{}", out(&o), err(&o));
            let v2: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cfg.join("opencode.json")).unwrap()).unwrap();
            assert!(v2["mcp"]["servers"]["veilbridge"].is_object(), "{v2}");
            assert!(v2["mcp"].get("veilbridge").is_none(), "the 1.x entry was not migrated: {v2}");
            let o = with_major("remove", "2");
            assert_eq!(code(&o), 0, "{}{}", out(&o), err(&o));
        }
    }
}

#[test]
fn removed_commands_name_their_replacement() {
    let (_d, home) = setup();
    let cases: &[(&[&str], &str)] = &[
        (&["hooks"], "veilbridge agent install|remove|check <agent>"),
        (&["hooks", "install", "claude"], "veilbridge agent install <agent>"),
        (&["hooks", "uninstall", "claude"], "veilbridge agent remove <agent>"),
        (&["hooks", "check", "claude"], "veilbridge agent check <agent>"),
        (&["mcp"], "veilbridge agent install|remove|check <agent>"),
        (&["mcp", "install", "claude"], "veilbridge agent install <agent>"),
        (&["mcp", "remove", "claude"], "veilbridge agent remove <agent>"),
        (&["skill"], "veilbridge agent install|remove|check <agent>"),
        (&["skill", "install", "claude"], "veilbridge agent install <agent>"),
        (&["skill", "remove", "claude"], "veilbridge agent remove <agent>"),
    ];
    for (args, fix) in cases {
        let o = cli(&home, args, "");
        assert_eq!(code(&o), 2, "{args:?}: {}{}", out(&o), err(&o));
        let e = err(&o);
        assert!(e.contains(&format!("veilbridge: {} was removed.", args[0])), "{args:?}: {e}");
        assert!(e.contains(&format!("fix: {fix}")), "{args:?}: {e}");
    }
}

#[test]
fn every_agent_alias_resolves_the_same_for_hooks_mcp_skill_and_run() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    let pairs = [
        ("claude-code", "claude"),
        ("codex", "codex"),
        ("gemini-cli", "gemini"),
        ("copilot-cli", "copilot"),
        ("opencode", "opencode"),
        ("omp", "omp"),
        ("cursor", "cursor-agent"),
    ];
    for (id, alias) in pairs {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        // Gemini CLI's variable names the folder that holds `.gemini`, not `.gemini` itself.
        let (cfg_path, sys_path, managed_path) = (if id == "gemini-cli" { d.join(".gemini") } else { d.join("cfg") }, d.join("sys"), d.join("m"));
        let (cfg, sys, managed) = (cfg_path.to_str().unwrap(), sys_path.to_str().unwrap(), managed_path.to_str().unwrap());
        // hooks: installing by the alias lands where the canonical id checks.
        let o = cli(&home, &["agent", "install", alias, "--config-dir", cfg, "--system-dir", sys, "--managed-dir", managed], "");
        assert_eq!(code(&o), 0, "{alias}: {}", err(&o));
        if id != alias {
            assert!(err(&o).contains(&format!("{alias} -> {id}")), "{alias}: {}", err(&o));
        } else {
            assert!(!err(&o).contains(&format!("{alias} -> ")), "{alias}: {}", err(&o));
        }
        // Codex's check asks the real codex whether it trusts the hooks, so it is only
        // conclusive where codex is installed.
        let codex_available = std::process::Command::new("codex").arg("--version").output().is_ok();
        for name in [id, alias] {
            let o = cli(&home, &["agent", "check", name, "--config-dir", cfg, "--system-dir", sys, "--managed-dir", managed], "");
            if id == "codex" && !codex_available {
                eprintln!("skip: hooks check codex - codex is not installed here");
                continue;
            }
            assert_eq!(code(&o), 0, "hooks check {name}: {}", err(&o));
        }
        // install accepts the alias too (idempotent), and resolves it the same way.
        let o = cli(&home, &["agent", "install", alias, "--config-dir", cfg], "");
        assert_eq!(code(&o), 0, "agent install {alias}: {}", err(&o));
        if id != alias {
            assert!(err(&o).contains(&format!("{alias} -> {id}")), "{alias}: {}", err(&o));
        }

        // run resolves the same alias; nothing is started in a dry run. Its hooks are
        // found through the agent's own config variable, as documented.
        let (var, val): (&str, std::path::PathBuf) = match id {
            "claude-code" => ("CLAUDE_CONFIG_DIR", cfg_path.clone()),
            "codex" => ("CODEX_HOME", cfg_path.clone()),
            "gemini-cli" => ("GEMINI_CLI_HOME", cfg_path.parent().unwrap().to_path_buf()),
            "copilot-cli" => ("COPILOT_HOME", cfg_path.clone()),
            "opencode" => ("OPENCODE_CONFIG_DIR", cfg_path.clone()),
            "omp" => ("PI_CODING_AGENT_DIR", cfg_path.clone()),
            "cursor" => ("CURSOR_CONFIG_DIR", cfg_path.clone()),
            _ => unreachable!(),
        };
        if id == "codex" && !codex_available {
            eprintln!("skip: run codex - codex is not installed here");
        } else {
            let o = Command::new(BIN)
                .arg("--home")
                .arg(&home)
                .args(["run", "--dry-run", alias])
                .env(var, val)
                .env("VEILBRIDGE_SYSTEM_DIR", sys)
                .env("VEILBRIDGE_MANAGED_DIR", managed)
                .stdin(Stdio::null())
                .output()
                .unwrap();
            assert_eq!(code(&o), 0, "run {alias}: {}", err(&o));
            if id != alias {
                assert!(err(&o).contains(&format!("{alias} -> {id}")), "run {alias}: {}", err(&o));
            }
        }
        // remove takes the canonical id and takes the hooks out with the rest.
        let o = cli(&home, &["agent", "remove", id, "--config-dir", cfg], "");
        assert_eq!(code(&o), 0, "agent remove {id}: {}", err(&o));
    }
    // The extra ids still work where they did.
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().to_str().unwrap();
    for extra in ["vscode", "claude-desktop", "agents", "all"] {
        let o = cli(&home, &["agent", "install", extra, "--config-dir", d], "");
        assert_eq!(code(&o), 0, "agent install {extra}: {}", err(&o));
    }
}

#[test]
fn a_second_mcp_and_skill_install_changes_nothing() {
    let (_d, home) = setup();
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().to_str().unwrap();
    // MCP: the second install finds its entry already there.
    let o = cli(&home, &["agent", "install", "opencode", "--config-dir", cfg], "");
    assert_eq!(code(&o), 0, "{}", err(&o));
    let file = dir.path().join("opencode.json");
    let first = std::fs::read_to_string(&file).unwrap();
    let o = cli(&home, &["agent", "install", "opencode", "--config-dir", cfg], "");
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), first, "a second MCP install changed the file");
    // Instructions: the whole-file skill and the marked-block skill are both idempotent.
    for agent in ["claude-code", "opencode"] {
        let o = cli(&home, &["agent", "install", agent, "--config-dir", cfg], "");
        assert_eq!(code(&o), 0, "{agent}: {}", err(&o));
        let o = cli(&home, &["agent", "install", agent, "--config-dir", cfg], "");
        assert_eq!(code(&o), 0, "{agent}: {}", err(&o));
        assert!(out(&o).contains("instructions are already up to date"), "{agent}: {}", out(&o));
    }
}

#[test]
fn discover_is_gone_and_secret_discover_is_unchanged() {
    let (d, home) = setup();
    let _daemon = Daemon::start(&home);
    let project = d.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join(".env"), "KEY=sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP\n").unwrap();
    let root = project.to_str().unwrap();
    // The removed alias fails like any unknown command: no hint, no shim.
    let old = cli(&home, &["discover", root], "");
    assert_eq!(code(&old), 2);
    assert!(err(&old).contains("unrecognized subcommand"), "{}", err(&old));
    // The real command is unchanged.
    let new = cli(&home, &["secret", "discover", root], "");
    assert_eq!(code(&new), 0);
    assert!(out(&new).contains(".env"), "{}", out(&new));
    let again = cli(&home, &["secret", "discover", root], "");
    assert_eq!(out(&again), out(&new));
    // Listed under secret, not at the top level.
    let help = cli(&home, &["--help"], "");
    assert!(!out(&help).contains("discover"), "{}", out(&help));
    let help = cli(&home, &["secret", "--help"], "");
    assert!(out(&help).contains("discover"), "{}", out(&help));
}

#[test]
fn run_and_shell_help_list_only_keep_and_dry_run() {
    let (_d, home) = setup();
    let long = out(&cli(&home, &["run", "--help"], ""));
    for flag in ["--keep", "--dry-run", "--home"] {
        assert!(long.contains(flag), "{flag} missing from run --help:\n{long}");
    }
    for flag in [
        "--remove", "--strict", "--allow-unprotected", "--require-managed", "--require-seal", "--no-landlock", "--no-gateway", "--no-dashboard",
        "--egress-allow", "--keep-daemon", "--config-dir", "--system-dir", "--managed-dir", "--check-secs", "--register", "--include-home",
    ] {
        assert!(!long.contains(flag), "{flag} is still in run --help:\n{long}");
    }

    // shell and run share one option set, so they cannot drift.
    let shell = out(&cli(&home, &["shell", "--help"], ""));
    let options = |text: &str| -> Vec<String> {
        let mut found: Vec<String> = text
            .lines()
            .filter_map(|line| {
                let line = line.trim_start();
                line.starts_with("--").then(|| line.split_whitespace().next().unwrap().trim_end_matches(',').to_string())
            })
            .collect();
        found.sort();
        found.dedup();
        found
    };
    assert_eq!(options(&long), options(&shell));
}

#[test]
fn strict_policy_required_refuses_a_run_without_managed_hooks() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    let cfg = tempfile::tempdir().unwrap();
    std::fs::write(home.join("policy.toml"), "strict = \"required\"\n").unwrap();
    let mut c = Command::new(BIN);
    c.arg("--home").arg(&home).args(["run", "--dry-run", "claude-code"]).env("CLAUDE_CONFIG_DIR", cfg.path()).stdin(Stdio::null());
    let o = c.output().unwrap();
    assert_eq!(code(&o), 2, "{}", err(&o));
    assert!(err(&o).contains("managed hooks"), "{}", err(&o));
    std::fs::remove_file(home.join("policy.toml")).unwrap();
    let mut c = Command::new(BIN);
    c.arg("--home").arg(&home).args(["run", "--dry-run", "claude-code"]).env("CLAUDE_CONFIG_DIR", cfg.path()).stdin(Stdio::null());
    let o = c.output().unwrap();
    // Without the policy the run only misses the hooks themselves, not the managed requirement.
    assert!(!err(&o).contains("managed hooks"), "{}", err(&o));
}

/// Container and scalar paths of a JSON value; arrays are `path[]` with one element shape.
fn key_paths(value: &serde_json::Value, prefix: &str, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
                out.push(path.clone());
                key_paths(child, &path, out);
            }
        }
        serde_json::Value::Array(items) => {
            let path = format!("{prefix}[]");
            out.push(path.clone());
            if let Some(first) = items.first() {
                key_paths(first, &path, out);
            }
        }
        _ => {}
    }
}

#[test]
fn status_reports_a_snapshot_without_leaking_names_or_values() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    let name = "CANARY_STATUS_NAME";
    let o = cli(&home, &["secret", "add", name], KEY);
    assert_eq!(code(&o), 0, "{}", err(&o));
    // An empty log keeps the refusals object in the snapshot, so its keys are stable.
    std::fs::write(home.join("denials.log"), "").unwrap();

    let human = cli(&home, &["status"], "");
    assert_eq!(code(&human), 0);
    let text = format!("{}{}", out(&human), err(&human));
    assert!(!text.contains(name) && !text.contains(KEY), "a secret name or value reached status:\n{text}");
    for row in [
        "Daemon      running",
        "Service     ",
        "Dashboard   ",
        "Vault       1 secrets",
        "Sessions    ",
        "Policy      mode ",
        "Approvals   ",
        "Refusals    ",
        "Agents        hooks          scope",
    ] {
        assert!(text.contains(row), "{row:?} missing from status:\n{text}");
    }

    let json = cli(&home, &["status", "--json"], "");
    assert_eq!(code(&json), 0);
    assert!(!out(&json).contains(name) && !out(&json).contains(KEY), "a secret name or value reached status --json");
    let v: serde_json::Value = serde_json::from_str(&out(&json)).unwrap();
    assert_eq!(v["schema"], 1);
    assert_eq!(v["daemon"]["state"], "running");
    let mut keys = Vec::new();
    key_paths(&v, "", &mut keys);
    keys.sort();
    keys.dedup();
    let fixture: Vec<String> = serde_json::from_str(include_str!("fixtures/status_json_keys.json")).unwrap();
    assert_eq!(keys, fixture, "the status --json key set changed");

    // NO_COLOR output carries no escape sequences.
    let plain = std::process::Command::new(BIN).arg("--home").arg(&home).arg("status").env("NO_COLOR", "1").output().unwrap();
    assert!(!out(&plain).contains('\u{1b}'), "NO_COLOR output has escapes");
}

#[test]
fn status_without_a_daemon_still_prints_a_snapshot_and_exits_2() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let user_home = dir.path().join("user");
    std::fs::create_dir_all(&user_home).unwrap();
    // The exit code is the one status had before the snapshot: 2 when the daemon is down.
    // HOME is isolated: a service file in the real one would make the service row differ.
    let o = cli_isolated(&home, &user_home, &["status"], "", None);
    assert_eq!(code(&o), 2);
    let text = out(&o);
    for row in ["Daemon      offline", "Vault       -", "Sessions    -", "Approvals   -", "Policy      unknown", "Refusals    -"] {
        assert!(text.contains(row), "{row:?} missing:\n{text}");
    }
    let o = cli_isolated(&home, &user_home, &["status", "--json"], "", None);
    assert_eq!(code(&o), 2);
    let v: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(v["daemon"]["state"], "offline");
    assert!(v["daemon"]["version"].is_null());
    assert!(v["service"]["active"].is_null());
}

/// The human-facing output contract: status header, one-line errors with a fix,
/// doctor's marks and 80-column width, and no full home paths.
#[test]
fn human_output_follows_the_quiet_console_style() {
    let (d, _) = setup();
    let temp_home = d.path().join("home");
    let home = temp_home.join(".veilbridge");
    std::fs::create_dir_all(&home).unwrap();
    let _daemon = Daemon::start(&home);

    let o = cli_isolated(&home, &temp_home, &["status"], "", None);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let text = out(&o);
    assert!(text.starts_with(&format!("veilbridge {} · ~/.veilbridge\n", env!("CARGO_PKG_VERSION"))), "unexpected status header: {text}");
    assert!(!text.contains(&temp_home.display().to_string()), "status should shorten home: {text}");

    let o = cli_isolated(&home, &temp_home, &["definitely-not-a-command"], "", None);
    assert_eq!(code(&o), 2);
    assert!(err(&o).starts_with("veilbridge: unrecognized subcommand 'definitely-not-a-command'.\n"), "{}", err(&o));
    assert!(err(&o).contains("fix: veilbridge --help"), "{}", err(&o));

    let o = cli_isolated(&home, &temp_home, &["setu"], "", None);
    assert_eq!(code(&o), 2);
    assert!(err(&o).contains("fix: veilbridge setup"), "unexpected suggestion: {}", err(&o));

    let o = cli_isolated(&home, &temp_home, &["doctor"], "", None);
    let text = out(&o);
    for line in text.lines() {
        assert!(line.len() <= 80, "over 80 columns: {line}");
        if !line.starts_with("     ") {
            assert!(line.starts_with("ok  ") || line.starts_with("warn") || line.starts_with("FAIL"), "missing status mark: {line}");
        }
    }
}

#[test]
fn status_does_not_hang_on_an_agent_check() {
    let (_d, home) = setup();
    let _daemon = Daemon::start(&home);
    let has_codex = std::process::Command::new("codex").arg("--version").output().is_ok();
    let started = std::time::Instant::now();
    let o = cli(&home, &["status"], "");
    assert!(started.elapsed() < std::time::Duration::from_secs(6), "status took {:?}", started.elapsed());
    if !has_codex {
        // No codex binary means no hooks can be installed, not an unknown state.
        assert!(out(&o).contains("codex         not installed"), "{}", out(&o));
    }
}
