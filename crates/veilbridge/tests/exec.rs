//! `veilbridge exec`: the broker restores a session alias only inside the child
//! process, and its output comes back sanitized.

#![cfg(unix)]

mod common;

use common::{KEY, run, setup, text, vb};

#[test]
fn exec_restores_the_value_inside_the_command_and_sanitizes_its_output() {
    let (_dir, home, _daemon) = setup();
    // Mint <S1> for session s1.
    let clean = run(&home, &["sanitize", "--session", "s1"], KEY);
    assert!(text(&clean).contains("<S1>"), "{}", text(&clean));

    // The child receives the real value: `test` compares it equal (via /bin/sh, as
    // macOS has no /usr/bin/test).
    let probe = run(&home, &["exec", "--session", "s1", "--", "/bin/sh", "-c", "test \"$1\" = \"$2\"", "sh", "<S1>", KEY], "");
    assert_eq!(probe.status.code(), Some(0), "{}", text(&probe));

    // Echoing it back returns the placeholder, never the value.
    let echo = run(&home, &["exec", "--session", "s1", "--", "/bin/sh", "-c", "echo <S1>"], "");
    assert_eq!(echo.status.code(), Some(0), "{}", text(&echo));
    let out = String::from_utf8_lossy(&echo.stdout).to_string();
    assert!(out.contains("<S1>") && !out.contains(KEY), "{out}");
}

#[test]
fn exec_refuses_another_sessions_alias_and_runs_nothing() {
    let (_dir, home, _daemon) = setup();
    let clean = run(&home, &["sanitize", "--session", "s1"], KEY);
    assert!(text(&clean).contains("<S1>"));
    let marker = home.join("must-not-exist");
    let script = format!("touch {} # <S1>", marker.display());
    let refused = run(&home, &["exec", "--session", "other", "--", "/bin/sh", "-c", &script], "");
    assert_eq!(refused.status.code(), Some(2), "{}", text(&refused));
    assert!(!marker.exists(), "the command ran despite the refusal");
}

#[test]
fn a_broker_command_cannot_read_the_daemons_home() {
    let (_dir, home, _daemon) = setup();
    // A working directory inside the daemon home is refused before anything runs: this is
    // the review's bypass, `cwd=$HOME/.veilbridge` + `cat root*`.
    let o = vb(&home).current_dir(&home).args(["exec", "--session", "s1", "--", "/bin/sh", "-c", "cat root*"]).output().unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(o.stdout.is_empty(), "the refused command still printed: {}", text(&o));
    assert!(text(&o).contains("working directory"), "{}", text(&o));

    // From an ordinary folder the child is sealed off from the home (where Landlock exists).
    if veilbridge::landlock::abi().is_none() {
        eprintln!("no Landlock here; the sealed-read half is skipped");
        return;
    }
    // A canary, not the real key: readable outside the broker, never through it.
    let canary = "VB-CANARY-NOT-A-REAL-KEY";
    std::fs::write(home.join("root.key"), canary).unwrap();
    assert!(std::fs::read_to_string(home.join("root.key")).unwrap().contains(canary));
    let o = vb(&home).args(["exec", "--session", "s1", "--", "/bin/sh", "-c", &format!("cat {}", home.join("root.key").display())]).output().unwrap();
    assert!(!text(&o).contains(canary), "the sealed child read the key file: {}", text(&o));
}
