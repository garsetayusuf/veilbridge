use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("vault error: {0}")]
    Vault(#[from] vb_vault::Error),
    /// The root key file is unusable. The message never includes key bytes.
    #[error("root key file problem: {0}")]
    KeyFile(String),
}
