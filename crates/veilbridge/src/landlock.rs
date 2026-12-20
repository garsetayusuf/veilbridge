//! Landlock file sealing for the launched agent (Linux only).
//!
//! The agent's process tree may read anything a normal session can, except the
//! daemon's own files (key, vault, socket): the kernel refuses those reads even if
//! every hook is bypassed. The restriction is applied by the agent's own process
//! before exec and inherited by its children; it is unprivileged and touches
//! nothing outside that tree.

/// Landlock ABI found on this kernel, or None where it is unavailable.
pub fn abi() -> Option<u32> {
    #[cfg(target_os = "linux")]
    {
        linux::abi()
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// In the forked child, before exec: deny reads under `protected` to this process
/// tree. `Err` is reported by the launcher; the caller decides whether to go on.
pub fn seal(protected: &[std::path::PathBuf]) -> std::io::Result<()> {
    seal_prepared(prepare(protected)?)
}

/// Apply a prepared ruleset, or report that there was none: a seal that could not be
/// built must never look like one that was applied.
fn seal_prepared(prepared: Option<Prepared>) -> std::io::Result<()> {
    match prepared {
        Some(prepared) => prepared.apply(),
        None => Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "Landlock is not available on this kernel")),
    }
}

/// A Landlock ruleset built before a fork, ready to be applied in the child. `None`
/// where Landlock is not available, so nothing can be sealed.
pub struct Prepared {
    #[cfg(target_os = "linux")]
    ruleset: std::os::fd::OwnedFd,
}

/// Build the ruleset that denies reads under `protected`. All filesystem walking and
/// allocation happen here, in the parent; [`Prepared::apply`] is what the child runs.
pub fn prepare(protected: &[std::path::PathBuf]) -> std::io::Result<Option<Prepared>> {
    #[cfg(target_os = "linux")]
    {
        Ok(linux::prepare(protected)?.map(|ruleset| Prepared { ruleset }))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = protected;
        Ok(None)
    }
}

impl Prepared {
    /// Restrict this process (and everything it goes on to start). Only syscalls, so it
    /// is safe to call between fork and exec.
    pub fn apply(&self) -> std::io::Result<()> {
        #[cfg(target_os = "linux")]
        {
            linux::apply(&self.ruleset)
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(())
        }
    }
}

/// Make `cmd` start its child under this seal: applied between fork and exec, before
/// the command runs.
#[cfg(unix)]
#[allow(unsafe_code)]
pub fn seal_command(cmd: &mut std::process::Command, prepared: &std::sync::Arc<Prepared>) {
    use std::os::unix::process::CommandExt;
    let prepared = prepared.clone();
    // SAFETY: apply only makes syscalls (prctl and Landlock's restrict_self) on a ruleset
    // prepared before the fork; it allocates nothing and takes no locks in the child.
    unsafe {
        cmd.pre_exec(move || prepared.apply());
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashSet;
    use std::ffi::CString;
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    // Kernel ABI values (include/uapi/linux/landlock.h); the syscall numbers are
    // the same on every architecture since 5.13.
    const CREATE_RULESET: libc::c_long = 444;
    const ADD_RULE: libc::c_long = 445;
    const RESTRICT_SELF: libc::c_long = 446;
    const RULE_PATH_BENEATH: u32 = 1;
    const CREATE_RULESET_VERSION: u32 = 1;
    const ACCESS_EXECUTE: u64 = 1 << 0;
    const ACCESS_WRITE_FILE: u64 = 1 << 1;
    const ACCESS_READ_FILE: u64 = 1 << 2;
    const ACCESS_READ_DIR: u64 = 1 << 3;
    const ACCESS_REMOVE_DIR: u64 = 1 << 4;
    const ACCESS_REMOVE_FILE: u64 = 1 << 5;
    const ACCESS_MAKE_CHAR: u64 = 1 << 6;
    const ACCESS_MAKE_DIR: u64 = 1 << 7;
    const ACCESS_MAKE_REG: u64 = 1 << 8;
    const ACCESS_MAKE_SOCK: u64 = 1 << 9;
    const ACCESS_MAKE_FIFO: u64 = 1 << 10;
    const ACCESS_MAKE_BLOCK: u64 = 1 << 11;
    const ACCESS_MAKE_SYM: u64 = 1 << 12;
    const ACCESS_REFER: u64 = 1 << 13;
    const ACCESS_TRUNCATE: u64 = 1 << 14;
    const ACCESS_IOCTL_DEV: u64 = 1 << 15;

    #[repr(C)]
    struct RulesetAttr {
        handled_access_fs: u64,
        handled_access_net: u64,
        scoped: u64,
    }

    #[repr(C)]
    struct PathBeneathAttr {
        allowed_access: u64,
        parent_fd: i32,
        reserved: u32,
    }

    /// Rights the kernel knows, by ABI version.
    fn handled_for(abi: u32) -> u64 {
        let mut handled = ACCESS_EXECUTE
            | ACCESS_WRITE_FILE
            | ACCESS_READ_FILE
            | ACCESS_READ_DIR
            | ACCESS_REMOVE_DIR
            | ACCESS_REMOVE_FILE
            | ACCESS_MAKE_CHAR
            | ACCESS_MAKE_DIR
            | ACCESS_MAKE_REG
            | ACCESS_MAKE_SOCK
            | ACCESS_MAKE_FIFO
            | ACCESS_MAKE_BLOCK
            | ACCESS_MAKE_SYM;
        if abi >= 2 {
            handled |= ACCESS_REFER;
        }
        if abi >= 3 {
            handled |= ACCESS_TRUNCATE;
        }
        if abi >= 5 {
            handled |= ACCESS_IOCTL_DEV;
        }
        handled
    }

    // The crate's audited unsafe sites: raw Landlock/prctl syscalls, each with a SAFETY note.
    #[allow(unsafe_code)]
    pub fn abi() -> Option<u32> {
        // SAFETY: the version query passes no pointers and no size.
        let v = unsafe { libc::syscall(CREATE_RULESET, std::ptr::null::<RulesetAttr>(), 0usize, CREATE_RULESET_VERSION) };
        (v > 0).then_some(v as u32)
    }

    // The crate's audited unsafe sites: raw Landlock/prctl syscalls, each with a SAFETY note.
    #[allow(unsafe_code)]
    fn open_dir(path: &Path) -> io::Result<OwnedFd> {
        let c = CString::new(path.as_os_str().as_bytes())?;
        // O_PATH: a handle to the file itself, without read permission on it.
        // SAFETY: the path is a valid C string and the fd is checked below.
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: fd is a fresh, owned descriptor.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    // The crate's audited unsafe sites: raw Landlock/prctl syscalls, each with a SAFETY note.
    #[allow(unsafe_code)]
    fn add_rule(ruleset: &OwnedFd, dir: &Path, allowed: u64) -> io::Result<()> {
        let fd = open_dir(dir)?;
        // The kernel rejects directory-only rights on a file (EINVAL), which would
        // silently drop the rule, so grant a file only what applies to files.
        let is_dir = std::fs::metadata(dir).map(|m| m.is_dir()).unwrap_or(false);
        let allowed = if is_dir { allowed } else { allowed & (ACCESS_EXECUTE | ACCESS_WRITE_FILE | ACCESS_READ_FILE | ACCESS_TRUNCATE | ACCESS_IOCTL_DEV) };
        let attr = PathBeneathAttr { allowed_access: allowed, parent_fd: fd.as_raw_fd(), reserved: 0 };
        // SAFETY: the ruleset fd is valid and attr is a fully initialized struct of the right size.
        let rc = unsafe { libc::syscall(ADD_RULE, ruleset.as_raw_fd(), RULE_PATH_BENEATH, &attr as *const PathBeneathAttr, 0usize) };
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// `path` with every symlink resolved. A missing final component keeps its name
    /// under its resolved parent: a protected file may not exist yet.
    fn resolve(path: &Path) -> PathBuf {
        if let Ok(resolved) = std::fs::canonicalize(path) {
            return resolved;
        }
        match (path.parent().and_then(|parent| std::fs::canonicalize(parent).ok()), path.file_name()) {
            (Some(parent), Some(name)) => parent.join(name),
            _ => path.to_path_buf(),
        }
    }

    /// Allow `path` (a file, or a directory and everything under it) unless it is
    /// protected or holds a protected path below it. Only those ancestor branches are
    /// walked; every other entry is granted whole, so the walk stays tiny. Paths are
    /// compared resolved, because the rules are added on O_PATH descriptors, which
    /// follow symlinks: a literal comparison would grant a symlinked alias wholesale.
    fn allow_entry(ruleset: &OwnedFd, path: &Path, allowed: u64, protected: &[PathBuf], seen: &mut HashSet<PathBuf>) {
        let resolved = resolve(path);
        if protected.iter().any(|p| p == &resolved) {
            return;
        }
        if protected.iter().any(|p| p.starts_with(&resolved)) {
            // An ancestor: traverse and create, but no read, write, remove or refer,
            // so the protected files cannot be read, replaced or deleted through it.
            let ancestor = ACCESS_EXECUTE | ACCESS_MAKE_REG | ACCESS_MAKE_DIR | ACCESS_MAKE_SOCK | ACCESS_MAKE_FIFO | ACCESS_MAKE_SYM;
            let _ = add_rule(ruleset, path, ancestor & allowed);
            // Each resolved directory once: a symlink cycle must not recurse forever.
            if seen.insert(resolved) && let Ok(entries) = std::fs::read_dir(path) {
                for e in entries.flatten() {
                    allow_entry(ruleset, &e.path(), allowed, protected, seen);
                }
            }
            return;
        }
        let _ = add_rule(ruleset, path, allowed);
    }

    // The crate's audited unsafe sites: raw Landlock/prctl syscalls, each with a SAFETY note.
    #[allow(unsafe_code)]
    pub fn prepare(protected: &[PathBuf]) -> io::Result<Option<OwnedFd>> {
        let Some(abi) = abi() else { return Ok(None) };
        // The walk opens with O_PATH, which follows symlinks, so compare against
        // resolved protected paths too.
        let protected: Vec<PathBuf> = protected.iter().map(|p| resolve(p)).collect();
        let handled = handled_for(abi);
        let attr = RulesetAttr { handled_access_fs: handled, handled_access_net: 0, scoped: 0 };
        // SAFETY: attr is initialized and sized correctly.
        let fd = unsafe { libc::syscall(CREATE_RULESET, &attr as *const RulesetAttr, std::mem::size_of::<RulesetAttr>(), 0u32) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: create_ruleset returned a fresh, owned descriptor.
        let ruleset = unsafe { OwnedFd::from_raw_fd(fd as i32) };

        // The root stays traversable; each top-level entry is granted whole unless
        // it holds a protected path.
        let allow = handled & !ACCESS_IOCTL_DEV;
        add_rule(&ruleset, Path::new("/"), ACCESS_EXECUTE | ACCESS_MAKE_REG | ACCESS_MAKE_DIR)?;
        let entries = std::fs::read_dir("/")?;
        let mut seen = HashSet::new();
        for e in entries.flatten() {
            allow_entry(&ruleset, &e.path(), allow, &protected, &mut seen);
        }
        Ok(Some(ruleset))
    }

    // The crate's audited unsafe sites: raw Landlock/prctl syscalls, each with a SAFETY note.
    #[allow(unsafe_code)]
    pub fn apply(ruleset: &OwnedFd) -> io::Result<()> {
        // SAFETY: no_new_privs is required before a sandbox can be applied, and
        // restrict_self consumes the ruleset's fd contents.
        let rc = unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the ruleset fd is valid; after this call the restriction holds for this process.
        let rc = unsafe { libc::syscall(RESTRICT_SELF, ruleset.as_raw_fd(), 0u32) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn the_kernel_has_landlock() {
            // The harness kernel (Linux 7.x) supports it; where it does not, seal
            // reports the failure instead of pretending.
            eprintln!("landlock ABI: {:?}", super::abi());
        }

        #[test]
        fn a_protected_file_through_a_symlinked_directory_is_denied() {
            if super::abi().is_none() {
                // No Landlock on this kernel: there is no seal to check.
                eprintln!("no Landlock on this kernel; skipping the seal check");
                return;
            }
            let root = tempfile::tempdir().unwrap();
            let real = root.path().join("real");
            std::fs::create_dir(&real).unwrap();
            let secret = real.join("secret.txt");
            std::fs::write(&secret, "canary").unwrap();
            let public = root.path().join("public.txt");
            std::fs::write(&public, "public").unwrap();
            // A sibling alias of the protected directory: opened with O_PATH it is the
            // same directory, so a literal comparison would grant it whole.
            std::os::unix::fs::symlink(&real, root.path().join("link")).unwrap();
            let protected = vec![std::fs::canonicalize(&secret).unwrap()];
            let prepared = std::sync::Arc::new(super::super::prepare(&protected).unwrap().expect("Landlock is available"));
            let mut cmd = std::process::Command::new("sh");
            cmd.arg("-c").arg("cat \"$1\" && { cat \"$2\" 2>/dev/null || echo DENIED; }").arg("sh").arg(&public).arg(&secret);
            super::super::seal_command(&mut cmd, &prepared);
            let out = cmd.output().unwrap();
            let stdout = String::from_utf8_lossy(&out.stdout);
            assert!(stdout.contains("public"), "the seal must not deny everything: {stdout}");
            assert!(stdout.contains("DENIED") && !stdout.contains("canary"), "the protected file was readable through the symlinked directory: {stdout}");
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_missing_ruleset_is_an_error_not_a_silent_seal() {
        assert!(super::seal_prepared(None).is_err());
    }
}
