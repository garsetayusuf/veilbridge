//! Execution broker: restore session aliases into a child process, sanitize its output.

use std::collections::HashMap;
use std::io::Read;
use std::process::{Command, Stdio};

use vb_ipc::{ExecData, Outcome, code};
use vb_vault::ValueClass;

use crate::core::Core;
use crate::policy::{Mode, Policy};

const OUTPUT_CAP: usize = 4 * 1024 * 1024;
const RETURN_CAP: usize = 1024 * 1024;

/// Alias references in `text`: `$VB{<S1>}` forms and bare `<S1>`/`<E1>` aliases,
/// as (start, end, alias) with byte ranges into `text`.
pub fn alias_spans(text: &str) -> Vec<(usize, usize, String)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if text[i..].starts_with("$VB{<") && let Some(close) = text[i..].find('}') {
            let alias = &text[i + 4..i + close];
            if is_alias(alias) {
                out.push((i, i + close + 1, alias.to_string()));
            }
            i += close + 1;
            continue;
        }
        if bytes[i] == b'<' && let Some(close) = text[i..].find('>') {
            let alias = &text[i..=i + close];
            if is_alias(alias) {
                out.push((i, i + close + 1, alias.to_string()));
            }
            i += close + 1;
            continue;
        }
        i += 1;
    }
    out
}

fn is_alias(s: &str) -> bool {
    let inner = s.strip_prefix('<').and_then(|t| t.strip_suffix('>')).unwrap_or(s);
    let mut chars = inner.chars();
    matches!(chars.next(), Some('S' | 'E')) && {
        let rest: String = chars.collect();
        !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
    }
}

/// Does this text reference a session alias (the hook rewrite trigger)?
pub fn contains_alias_ref(text: &str) -> bool {
    !alias_spans(text).is_empty()
}

impl Core {
    pub(crate) fn exec(&self, project: &str, session: &str, cwd: &str, argv: &[String], env: &[(String, String)]) -> Result<ExecData, Outcome> {
        self.exec_inner(project, session, cwd, argv, env, false)
    }

    /// Run a command that the user approved under `mode = "human_only"`.
    pub(crate) fn exec_approved(&self, project: &str, session: &str, cwd: &str, argv: &[String], env: &[(String, String)]) -> Result<ExecData, Outcome> {
        self.exec_inner(project, session, cwd, argv, env, true)
    }

    fn exec_inner(&self, project: &str, session: &str, cwd: &str, argv: &[String], env: &[(String, String)], approved: bool) -> Result<ExecData, Outcome> {
        if project.is_empty() || session.is_empty() || session.len() > 128 {
            return Err(Outcome::err(code::BAD_REQUEST, "project and session must be set (session at most 128 bytes)"));
        }
        let Some((program, rest)) = argv.split_first() else {
            return Err(Outcome::err(code::BAD_REQUEST, "exec needs a command"));
        };
        if !cwd.is_empty() && !std::path::Path::new(cwd).is_dir() {
            return Err(Outcome::err(code::BAD_REQUEST, "the working directory does not exist"));
        }
        // A redaction marker is not an alias: refuse it rather than echo it back as if it worked.
        // The daemon's own files are off limits to broker commands too, whatever the alias checks say.
        for text in argv.iter().chain(env.iter().map(|(_, v)| v)) {
            if text.contains("<VB:REDACTED:") {
                return Err(Outcome::err(code::BAD_REQUEST, "a redacted marker cannot be restored"));
            }
            if ["root.key", "vault.db", "daemon.sock"].iter().any(|s| text.contains(s)) {
                return Err(Outcome::err(code::BAD_REQUEST, "the command touches Veilbridge's own files"));
            }
        }
        // A working directory inside the daemon home would let a command name its files
        // relatively (`cat root*`), so it is refused; from anywhere else the child is
        // sealed off from them (see `child_sealer`).
        let home = std::fs::canonicalize(&self.home).unwrap_or_else(|_| self.home.clone());
        let dir = if cwd.is_empty() { std::env::current_dir().ok() } else { Some(std::path::PathBuf::from(cwd)) };
        if let Some(dir) = dir {
            let dir = if dir.is_absolute() { dir } else { std::env::current_dir().map(|d| d.join(&dir)).unwrap_or(dir) };
            if std::fs::canonicalize(&dir).unwrap_or(dir).starts_with(&home) {
                return Err(Outcome::err(code::BAD_REQUEST, "the working directory is inside Veilbridge's own home folder"));
            }
        }
        // Restoration is automatic only in `policy` mode; `human_only` refuses to
        // restore any value (the user has to run the command), and a broken policy fails
        // closed. Commands that reference no alias restore nothing and still run.
        let has_alias = argv.iter().chain(env.iter().map(|(_, v)| v)).any(|t| contains_alias_ref(t));
        let policy = if has_alias {
            let policy = self
                .enforced_policy()
                .map_err(|e| Outcome::err(code::INTERNAL, format!("the policy has errors, so nothing was restored: {e}")))?;
            if policy.mode == Mode::HumanOnly && !approved {
                let id = self.request_approval(project, session, cwd, argv, env);
                return Err(Outcome::err(
                    code::APPROVAL_REQUIRED,
                    format!("approval_id={id} approve in the dashboard Approvals page or with `veilbridge approvals approve {id}`"),
                ));
            }
            Some(policy)
        } else {
            None
        };
        let mut resolved: HashMap<String, String> = HashMap::new();
        let mut substitute = |text: &str| -> Result<String, Outcome> {
            let spans = alias_spans(text);
            if spans.is_empty() {
                return Ok(text.to_string());
            }
            let mut out = String::with_capacity(text.len());
            let mut at = 0;
            for (start, end, alias) in &spans {
                if !resolved.contains_key(alias) {
                    let value = self.resolve_for_sink(session, project, alias, policy.as_ref())?;
                    resolved.insert(alias.clone(), value);
                }
                out.push_str(&text[at..*start]);
                out.push_str(&resolved[alias]);
                at = *end;
            }
            out.push_str(&text[at..]);
            Ok(out)
        };
        let mut args = Vec::with_capacity(rest.len());
        for a in rest {
            args.push(substitute(a)?);
        }
        let mut env_pairs = Vec::with_capacity(env.len());
        for (k, v) in env {
            env_pairs.push((k.clone(), substitute(v)?));
        }
        let mut cmd = Command::new(program);
        cmd.args(&args).env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        for k in ["PATH", "HOME", "LANG", "LC_ALL", "LC_CTYPE", "TERM", "TMPDIR"] {
            if let Ok(v) = std::env::var(k) {
                cmd.env(k, v);
            }
        }
        for (k, v) in &env_pairs {
            cmd.env(k, v);
        }
        if !cwd.is_empty() {
            cmd.current_dir(cwd);
        }
        if let Some(sealer) = &self.child_sealer {
            sealer(&mut cmd).map_err(|e| Outcome::err(code::INTERNAL, format!("could not seal the command: {e}")))?;
        }
        let mut child = cmd.spawn().map_err(|e| Outcome::err(code::BAD_REQUEST, format!("could not start the command: {e}")))?;
        let out_handle = child.stdout.take().map(read_capped);
        let err_handle = child.stderr.take().map(read_capped);
        let status = child.wait().map_err(|e| Outcome::err(code::INTERNAL, format!("could not wait for the command: {e}")))?;
        let stdout = out_handle.map(|h| h.join().unwrap_or_default()).unwrap_or_default();
        let stderr = err_handle.map(|h| h.join().unwrap_or_default()).unwrap_or_default();
        let clean = |bytes: Vec<u8>| -> Result<String, Outcome> {
            let text = String::from_utf8_lossy(&bytes).to_string();
            let sanitized = self.sanitize(project, session, &text)?.text;
            Ok(truncate(&sanitized))
        };
        Ok(ExecData { stdout: clean(stdout)?, stderr: clean(stderr)?, exit_code: status.code().unwrap_or(1) })
    }

    fn resolve_for_sink(&self, session: &str, project: &str, alias: &str, policy: Option<&Policy>) -> Result<String, Outcome> {
        let resolved = self
            .vault
            .resolve_alias(session, project, alias)
            .map_err(|_| Outcome::err(code::BAD_REQUEST, format!("alias {alias} does not belong to this session, or its value was revoked")))?;
        // A policy class override applies to existing tokens too, so `redact` can take
        // away a restoration that an earlier run would have allowed.
        let class = policy.and_then(|p| p.class_for(&resolved.entity_type)).unwrap_or(resolved.class);
        if class == ValueClass::Redact {
            return Err(Outcome::err(code::BAD_REQUEST, format!("alias {alias} stands for a value that is never restored")));
        }
        Ok(resolved.value().to_string())
    }
}

fn read_capped<R: Read + Send + 'static>(mut r: R) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match r.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if out.len() < OUTPUT_CAP {
                        let take = (OUTPUT_CAP - out.len()).min(n);
                        out.extend_from_slice(&buf[..take]);
                    }
                }
                Err(_) => break,
            }
        }
        out
    })
}

fn truncate(text: &str) -> String {
    if text.len() <= RETURN_CAP {
        return text.to_string();
    }
    let mut end = RETURN_CAP;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}[truncated]", &text[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Core;
    use vb_ipc::Body;

    fn core_with_secret() -> (tempfile::TempDir, Core) {
        let dir = tempfile::tempdir().unwrap();
        let mut core = Core::open(dir.path()).unwrap();
        let out = core.handle(Body::SecretAdd { name: "DEMO_KEY".into(), value: "sk-proj-testvalue1234567890abcd".into(), class: "use_only".into() });
        assert!(matches!(out, Outcome::Ok { .. }), "{out:?}");
        (dir, core)
    }

    #[test]
    fn alias_spans_find_both_forms() {
        let spans = alias_spans("run $VB{<S1>} and <E2> and <VB:REDACTED:X> and <S> and <X9>");
        let aliases: Vec<&str> = spans.iter().map(|(_, _, a)| a.as_str()).collect();
        assert_eq!(aliases, ["<S1>", "<E2>"]);
    }

    #[cfg(unix)]
    #[test]
    fn exec_restores_into_argv_and_sanitizes_output() {
        let (_dir, core) = core_with_secret();
        let clean = core.sanitize("p", "s1", "the key is sk-proj-testvalue1234567890abcd ok").unwrap();
        assert!(clean.text.contains("<S1>"), "{}", clean.text);
        // The command receives the real value (test compares argv), and echoing it back comes back sanitized.
        let data = core.exec("p", "s1", "", &["/bin/echo".into(), "<S1>".into()], &[]).unwrap();
        assert!(data.stdout.contains("<S1>"), "{}", data.stdout);
        assert!(!data.stdout.contains("sk-proj-testvalue"), "{}", data.stdout);
        // `/bin/sh` exists on both Linux and macOS (macOS has no /usr/bin/test).
        let probe = core
            .exec(
                "p",
                "s1",
                "",
                &["/bin/sh".into(), "-c".into(), "test \"$1\" = \"$2\"".into(), "sh".into(), "<S1>".into(), "sk-proj-testvalue1234567890abcd".into()],
                &[],
            )
            .unwrap();
        assert_eq!(probe.exit_code, 0);
    }

    #[test]
    fn exec_refuses_wrong_session_and_redacted_values() {
        let (_dir, core) = core_with_secret();
        core.sanitize("p", "s1", "x sk-proj-testvalue1234567890abcd y").unwrap();
        assert!(core.exec("p", "someone-else", "", &["/bin/echo".into(), "<S1>".into()], &[]).is_err());
        assert!(core.exec("p", "s1", "", &["/bin/echo".into(), "<S9>".into()], &[]).is_err());
        assert!(core.exec("p", "s1", "", &["/bin/echo".into(), "<VB:REDACTED:KEY>".into()], &[]).is_err());
        assert!(core.exec("p", "s1", "", &["/bin/cat".into(), "/home/u/.veilbridge/vault.db".into()], &[]).is_err());
    }

    #[test]
    fn exec_refuses_a_working_directory_inside_the_daemon_home() {
        let (dir, core) = core_with_secret();
        let sub = dir.path().join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        // The review's bypass: cwd = the daemon home, `cat root*` reads the key by relative name.
        for cwd in [dir.path().to_path_buf(), sub.clone()] {
            let err = core
                .exec("p", "s1", cwd.to_str().unwrap(), &["/bin/sh".into(), "-c".into(), "cat root*".into()], &[])
                .expect_err("a cwd in the daemon home must be refused");
            assert!(format!("{err:?}").contains("home folder"), "{err:?}");
        }
        // A path that only resolves into the home (a symlink) is refused too.
        #[cfg(unix)]
        {
            let link = tempfile::tempdir().unwrap();
            let link = link.path().join("elsewhere");
            std::os::unix::fs::symlink(dir.path(), &link).unwrap();
            assert!(core.exec("p", "s1", link.to_str().unwrap(), &["/bin/true".into()], &[]).is_err());
        }
        // A command in an ordinary folder still runs.
        let work = tempfile::tempdir().unwrap();
        let ok = core.exec("p", "s1", work.path().to_str().unwrap(), &["/bin/sh".into(), "-c".into(), "echo ok".into()], &[]).unwrap();
        assert_eq!(ok.exit_code, 0);
    }
}
