//! The code sample in the root README, run as a test so it cannot rot.

use vb_vault::{Keys, ValueClass, Vault};

#[test]
fn readme_example() -> Result<(), Box<dyn std::error::Error>> {
    // A real caller keeps the root key somewhere safe and passes the same one every run.
    let vault = Vault::open_in_memory(Keys::generate())?;

    let token = vault.tokenize("my-project", "repo", "database_url", "postgres://app:s3cret@db.internal/prod", ValueClass::UseOnly)?;
    let alias = vault.alias("session-1", &token)?; // "<S1>": what the model sees
    assert_eq!(alias, "<S1>");
    let original = vault.resolve_alias("session-1", "my-project", &alias)?;
    assert_eq!(original.value(), "postgres://app:s3cret@db.internal/prod");

    // Another session, another project, or a revoked token: the same call fails.
    assert!(vault.resolve_alias("session-2", "my-project", &alias).is_err());
    assert!(vault.resolve_alias("session-1", "other-project", &alias).is_err());
    vault.revoke(&token, "done")?;
    assert!(vault.resolve_alias("session-1", "my-project", &alias).is_err());
    Ok(())
}
