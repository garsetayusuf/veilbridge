use thiserror::Error;

/// Errors never carry a secret value, a key, or a plaintext fragment.
#[derive(Debug, Error)]
pub enum Error {
    /// The alias or token does not exist for this caller. Deliberately the same answer
    /// for an invented alias, another session's alias, and a mangled one, so a caller
    /// learns nothing about which exist.
    #[error("not found")]
    NotFound,
    /// The token belongs to a different project than the caller's.
    #[error("token belongs to a different project")]
    CrossProject,
    #[error("token was revoked")]
    Revoked,
    /// The value was tokenized before with a different class. The class is fixed at
    /// detection and only the user can change it.
    #[error("value already tokenized as {existing}")]
    ClassConflict { existing: &'static str },
    /// This class has no alias (redact), or no alias is needed.
    #[error("this value class has no alias")]
    NoAlias,
    /// A ciphertext failed authentication: wrong key, tampered, or moved to another row.
    #[error("decryption failed")]
    Decrypt,
    /// The envelope names an algorithm or format this build does not accept.
    #[error("unsupported envelope: {0}")]
    UnsupportedEnvelope(String),
    /// The envelope was sealed with a key version this vault does not hold.
    #[error("no key for version {0}")]
    MissingKey(u32),
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("corrupt vault: {0}")]
    Corrupt(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
