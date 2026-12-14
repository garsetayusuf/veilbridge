//! The root key file. A stand-in for the operating system keychain, which is not wired in
//! yet: the key lives in the daemon's home folder in a file only its owner can read.

use std::io::Write;
use std::path::Path;

use zeroize::Zeroizing;

use crate::error::CoreError;

/// Read the 32-byte root key at `path`, or create it with fresh random bytes. On Unix a
/// key file that other users can read or write is refused, not quietly used, and a new one
/// is created readable by its owner only.
pub fn load_or_create_root_key(path: &Path) -> Result<Zeroizing<[u8; 32]>, CoreError> {
    if path.exists() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(path)?.permissions().mode() & 0o777;
            if mode & 0o077 != 0 {
                return Err(CoreError::KeyFile(format!("{} is accessible by other users (mode {mode:o}); fix it with chmod 600", path.display())));
            }
        }
        let bytes = Zeroizing::new(std::fs::read(path)?);
        let key: [u8; 32] = bytes.as_slice().try_into().map_err(|_| CoreError::KeyFile(format!("{} is {} bytes, expected 32", path.display(), bytes.len())))?;
        return Ok(Zeroizing::new(key));
    }
    let mut key = Zeroizing::new([0u8; 32]);
    getrandom::fill(&mut key[..]).expect("OS random source unavailable");
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)?.write_all(&key[..])?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_key_is_random_private_and_stable_across_loads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("root.key");
        let a = load_or_create_root_key(&path).unwrap();
        let b = load_or_create_root_key(&path).unwrap();
        assert_eq!(&a[..], &b[..]);
        assert_ne!(&a[..], &[0u8; 32][..]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let other = tempfile::tempdir().unwrap();
        assert_ne!(&load_or_create_root_key(&other.path().join("k")).unwrap()[..], &a[..], "two homes get different keys");
    }

    #[cfg(unix)]
    #[test]
    fn a_key_other_users_can_read_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("root.key");
        std::fs::write(&path, [7u8; 32]).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let err = load_or_create_root_key(&path).unwrap_err();
        assert!(err.to_string().contains("chmod 600"), "{err}");
    }

    #[test]
    fn a_key_of_the_wrong_size_is_refused_without_printing_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("root.key");
        std::fs::write(&path, b"short").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let err = load_or_create_root_key(&path).unwrap_err().to_string();
        assert!(err.contains("5 bytes") && !err.contains("short"), "{err}");
    }
}
