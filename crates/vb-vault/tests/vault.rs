//! Behavior of the vault: identity, aliases, resolution and encryption at rest.

use std::collections::HashSet;
use std::sync::{Arc, Barrier};

use rusqlite::params;
use vb_vault::{Error, Keys, TokenId, ValueClass, Vault};

const DB_URL: &str = "postgres://app:Zq7Lm2Xv9Rb4Nc8Wd1Ks6@db.internal:5432/prod";

fn keys() -> Keys {
    Keys::new(1, [11u8; 32])
}

fn mem() -> Vault {
    Vault::open_in_memory(keys()).unwrap()
}

fn tokenize(v: &Vault, project: &str, value: &str) -> TokenId {
    v.tokenize(project, "repo", "database_url", value, ValueClass::UseOnly).unwrap()
}


#[test]
fn the_same_identity_reuses_its_token() {
    let v = mem();
    let a = tokenize(&v, "proj", DB_URL);
    let b = tokenize(&v, "proj", DB_URL);
    assert_eq!(a, b);
    assert_eq!(v.token_count().unwrap(), 1);
}

#[test]
fn project_count_and_disk_bytes_track_what_is_stored() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.db");
    let v = Vault::open(&path, keys()).unwrap();
    assert_eq!(v.project_count().unwrap(), 0);
    assert!(v.disk_bytes() > 0, "an open database file is on disk");
    tokenize(&v, "proj-a", DB_URL);
    tokenize(&v, "proj-a", "postgres://app:other@db/prod");
    tokenize(&v, "proj-b", DB_URL);
    assert_eq!(v.project_count().unwrap(), 2);
    assert!(v.disk_bytes() >= std::fs::metadata(&path).unwrap().len(), "the database file is counted");
    let mem = mem();
    tokenize(&mem, "proj", DB_URL);
    assert_eq!(mem.project_count().unwrap(), 1);
    assert_eq!(mem.disk_bytes(), 0, "an in-memory vault has nothing on disk");
}

#[test]
fn a_different_project_scope_type_or_value_gets_a_different_token() {
    let v = mem();
    let base = v.tokenize("proj", "repo", "database_url", DB_URL, ValueClass::UseOnly).unwrap();
    let others = [
        v.tokenize("other-proj", "repo", "database_url", DB_URL, ValueClass::UseOnly).unwrap(),
        v.tokenize("proj", "other-scope", "database_url", DB_URL, ValueClass::UseOnly).unwrap(),
        v.tokenize("proj", "repo", "api_key", DB_URL, ValueClass::UseOnly).unwrap(),
        v.tokenize("proj", "repo", "database_url", "postgres://app:another@db/prod", ValueClass::UseOnly).unwrap(),
    ];
    let all: HashSet<_> = others.iter().chain([&base]).collect();
    assert_eq!(all.len(), 5, "every identity must have its own token");
}

#[test]
fn token_ids_are_128_bit_random_and_unique() {
    let v = mem();
    let ids: HashSet<TokenId> = (0..2000).map(|i| tokenize(&v, "p", &format!("secret-value-number-{i:05}"))).collect();
    assert_eq!(ids.len(), 2000);
    let id = ids.iter().next().unwrap();
    assert_eq!(id.to_string().len(), 32);
    assert_eq!(id.to_string().parse::<TokenId>().unwrap(), *id);
}

#[test]
fn the_database_enforces_identity_uniqueness_itself() {
    let v = mem();
    tokenize(&v, "proj", DB_URL);
    let row: (Vec<u8>, Vec<u8>, String) = v
        .raw_connection()
        .query_row("SELECT fingerprint, token_id, envelope FROM token_mappings", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    let dup = v.raw_connection().execute(
        "INSERT INTO token_mappings (token_id, project_id, scope, entity_type, fingerprint, fp_key_version, value_class, envelope, created_at)
         VALUES (randomblob(16), 'proj', 'repo', 'database_url', ?1, 1, 'use_only', ?2, 0)",
        params![row.0, row.2],
    );
    assert!(dup.is_err(), "a second row for the same identity must be refused by a constraint");
}

#[test]
fn concurrent_callers_get_one_token_per_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = Arc::new(dir.path().join("vault.db"));
    Vault::open(&path, keys()).unwrap(); // create and migrate once
    let threads = 8;
    let values: Arc<Vec<String>> = Arc::new((0..40).map(|i| format!("shared-secret-value-{i:03}-abcdefgh")).collect());
    let barrier = Arc::new(Barrier::new(threads));
    let handles: Vec<_> = (0..threads)
        .map(|_| {
            let (path, values, barrier) = (path.clone(), values.clone(), barrier.clone());
            std::thread::spawn(move || {
                let v = Vault::open(&path, keys()).unwrap();
                barrier.wait();
                values.iter().map(|s| v.tokenize("proj", "repo", "api_key", s, ValueClass::UseOnly).unwrap()).collect::<Vec<_>>()
            })
        })
        .collect();
    let results: Vec<Vec<TokenId>> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    for r in &results[1..] {
        assert_eq!(r, &results[0], "every thread must see the same token for each value");
    }
    assert_eq!(Vault::open(&path, keys()).unwrap().token_count().unwrap(), 40, "the losers read the winner's row, no duplicates");
}

#[test]
fn a_value_cannot_change_class_and_a_revoked_one_cannot_come_back() {
    let v = mem();
    let t = v.tokenize("p", "s", "email", "ada@example.com", ValueClass::Reversible).unwrap();
    assert!(matches!(
        v.tokenize("p", "s", "email", "ada@example.com", ValueClass::UseOnly),
        Err(Error::ClassConflict { existing: "reversible" })
    ));
    v.revoke(&t, "user request").unwrap();
    assert!(matches!(v.tokenize("p", "s", "email", "ada@example.com", ValueClass::Reversible), Err(Error::Revoked)));
}


#[test]
fn aliases_are_short_stable_in_a_session_and_new_in_the_next() {
    let v = mem();
    let secret = tokenize(&v, "p", DB_URL);
    let second = tokenize(&v, "p", "postgres://other:Pw8Kd2Lm4Xv6Bn1Qz3Rs@h/db");
    let email = v.tokenize("p", "s", "email", "ada@example.com", ValueClass::Reversible).unwrap();

    assert_eq!(v.alias("s1", &secret).unwrap(), "<S1>");
    assert_eq!(v.alias("s1", &second).unwrap(), "<S2>");
    // A reversible value keeps its format: the alias is a stand-in, not a marker.
    let email_alias = v.alias("s1", &email).unwrap();
    assert!(email_alias.ends_with("@vb.invalid") && !email_alias.contains("ada"), "{email_alias}");
    assert_eq!(v.resolve_alias("s1", "p", &email_alias).unwrap().value(), "ada@example.com");
    // Stable across a session's compactions and resumes: asking again changes nothing.
    assert_eq!(v.alias("s1", &secret).unwrap(), "<S1>");
    assert_eq!(v.alias("s1", &second).unwrap(), "<S2>");
    // A new session numbers from the start, and may give the same token another alias.
    assert_eq!(v.alias("s2", &second).unwrap(), "<S1>");
    assert_eq!(v.alias("s2", &secret).unwrap(), "<S2>");
}

#[test]
fn a_long_session_numbers_aliases_without_gaps_or_repeats() {
    let v = mem();
    let aliases: Vec<String> =
        (0..3000).map(|i| v.alias("long", &tokenize(&v, "p", &format!("secret-value-{i:05}-abcdefghij"))).unwrap()).collect();
    assert_eq!(aliases[0], "<S1>");
    assert_eq!(aliases[2999], "<S3000>");
    let unique: HashSet<&String> = aliases.iter().collect();
    assert_eq!(unique.len(), 3000);
    // Another session still starts at 1: counters are per session.
    assert_eq!(v.alias("fresh", &tokenize(&v, "p", "secret-value-00000-abcdefghij")).unwrap(), "<S1>");
}

#[test]
fn an_alias_resolves_to_the_original_only_for_the_session_that_got_it() {
    let v = mem();
    let t = tokenize(&v, "proj", DB_URL);
    let alias = v.alias("session-a", &t).unwrap();

    let r = v.resolve_alias("session-a", "proj", &alias).unwrap();
    assert_eq!(r.value(), DB_URL);
    assert_eq!((r.token, r.class), (t, ValueClass::UseOnly));

    // Another session, an invented alias, and a mangled one are all just "not found".
    for (session, a) in [("session-b", alias.as_str()), ("session-a", "<S9>"), ("session-a", "S1"), ("session-a", "<s1>"), ("session-a", " <S1>")] {
        assert!(matches!(v.resolve_alias(session, "proj", a), Err(Error::NotFound)), "{session} {a:?}");
    }
}

#[test]
fn a_token_never_resolves_into_another_project() {
    let v = mem();
    let t = tokenize(&v, "proj-a", DB_URL);
    let alias = v.alias("s", &t).unwrap();
    assert!(matches!(v.resolve_alias("s", "proj-b", &alias), Err(Error::CrossProject)));
    assert!(v.resolve_alias("s", "proj-a", &alias).is_ok());
}

#[test]
fn revoking_stops_resolution_and_new_aliases() {
    let v = mem();
    let t = tokenize(&v, "proj", DB_URL);
    let alias = v.alias("s", &t).unwrap();
    v.revoke(&t, "leaked").unwrap();
    v.revoke(&t, "again").unwrap(); // harmless twice
    assert!(matches!(v.resolve_alias("s", "proj", &alias), Err(Error::Revoked)));
    assert!(matches!(v.alias("other-session", &t), Err(Error::Revoked)));
    let revocations: i64 = v.raw_connection().query_row("SELECT COUNT(*) FROM revocations", [], |r| r.get(0)).unwrap();
    assert_eq!(revocations, 1);
    assert!(matches!(v.revoke(&TokenId([0; 16]), "x"), Err(Error::NotFound)));
}

#[test]
fn redact_values_get_a_marker_and_never_an_alias_or_a_way_back() {
    let v = mem();
    let key = v.tokenize("p", "s", "private_key", "-----BEGIN PRIVATE KEY----- MIIEvQIBADANBg", ValueClass::Redact).unwrap();
    assert_eq!(v.placeholder("s1", &key).unwrap(), "<VB:REDACTED:PRIVATE_KEY>");
    assert!(matches!(v.alias("s1", &key), Err(Error::NoAlias)));
    // Nothing in the session can name it, so nothing resolves it.
    for a in ["<S1>", "<E1>", "<VB:REDACTED:PRIVATE_KEY>"] {
        assert!(matches!(v.resolve_alias("s1", "p", a), Err(Error::NotFound)));
    }
    let secret = tokenize(&v, "p", DB_URL);
    assert_eq!(v.placeholder("s1", &secret).unwrap(), "<S1>");
}


#[test]
fn originals_never_appear_in_the_database_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.db");
    let v = Vault::open(&path, keys()).unwrap();
    let marker = "ZqUniqueMarkerValue7Lm2Xv9Rb4Nc8Wd1Ks6";
    let t = v.tokenize("proj", "repo", "api_key", marker, ValueClass::UseOnly).unwrap();
    v.alias("s", &t).unwrap();
    // Plaintext in the main file or the write-ahead log would both be a leak.
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains(marker));
        assert!(!bytes.windows(marker.len()).any(|w| w == marker.as_bytes()));
    }
    drop(v);
    let reopened = Vault::open(&path, keys()).unwrap();
    assert_eq!(reopened.resolve_alias("s", "proj", "<S1>").unwrap().value(), marker, "and it survives a restart");
}

#[test]
fn a_ciphertext_moved_to_another_row_fails_authentication() {
    let v = mem();
    let a = tokenize(&v, "proj", "first-secret-value-0123456789");
    let b = tokenize(&v, "proj", "second-secret-value-9876543210");
    let (alias_a, alias_b) = (v.alias("s", &a).unwrap(), v.alias("s", &b).unwrap());
    let conn = v.raw_connection();
    let env_b: String = conn.query_row("SELECT envelope FROM token_mappings WHERE token_id = ?1", params![&b.0[..]], |r| r.get(0)).unwrap();
    conn.execute("UPDATE token_mappings SET envelope = ?1 WHERE token_id = ?2", params![env_b, &a.0[..]]).unwrap();
    assert!(matches!(v.resolve_alias("s", "proj", &alias_a), Err(Error::Decrypt)), "row a now holds b's ciphertext");
    assert_eq!(v.resolve_alias("s", "proj", &alias_b).unwrap().value(), "second-secret-value-9876543210");
}

#[test]
fn changing_a_rows_class_or_project_breaks_its_ciphertext() {
    let v = mem();
    let t = tokenize(&v, "proj", DB_URL);
    let alias = v.alias("s", &t).unwrap();
    let conn = v.raw_connection();
    conn.execute("UPDATE token_mappings SET value_class = 'reversible' WHERE token_id = ?1", params![&t.0[..]]).unwrap();
    assert!(matches!(v.resolve_alias("s", "proj", &alias), Err(Error::Decrypt)), "the class is bound as associated data");
    conn.execute("UPDATE token_mappings SET value_class = 'use_only' WHERE token_id = ?1", params![&t.0[..]]).unwrap();
    assert!(v.resolve_alias("s", "proj", &alias).is_ok());
    conn.execute("INSERT INTO projects VALUES ('evil', 0)", []).unwrap();
    conn.execute("UPDATE token_mappings SET project_id = 'evil' WHERE token_id = ?1", params![&t.0[..]]).unwrap();
    assert!(matches!(v.resolve_alias("s", "evil", &alias), Err(Error::Decrypt)), "the project is bound as associated data");
}

#[test]
fn the_wrong_root_key_cannot_open_the_vault() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.db");
    let v = Vault::open(&path, keys()).unwrap();
    let t = tokenize(&v, "proj", DB_URL);
    v.alias("s", &t).unwrap();
    drop(v);
    let attacker = Vault::open(&path, Keys::new(1, [99u8; 32])).unwrap();
    assert!(matches!(attacker.resolve_alias("s", "proj", "<S1>"), Err(Error::Decrypt)));
}

#[test]
fn key_rotation_keeps_old_envelopes_readable_and_seals_new_ones_with_the_new_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.db");
    let v = Vault::open(&path, Keys::new(1, [1u8; 32])).unwrap();
    let old = tokenize(&v, "proj", "old-value-sealed-under-key-one-0123");
    v.alias("s", &old).unwrap();
    drop(v);

    let rotated = Vault::open(&path, Keys::new(1, [1u8; 32]).rotated(2, [2u8; 32])).unwrap();
    assert_eq!(rotated.resolve_alias("s", "proj", "<S1>").unwrap().value(), "old-value-sealed-under-key-one-0123");
    let new = tokenize(&rotated, "proj", "new-value-sealed-under-key-two-4567");
    rotated.alias("s", &new).unwrap();
    let versions: Vec<u32> = {
        let mut stmt = rotated.raw_connection().prepare("SELECT envelope FROM token_mappings ORDER BY created_at, rowid").unwrap();
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
        rows.map(|e| serde_json::from_str::<vb_vault::Envelope>(&e.unwrap()).unwrap().key_version).collect()
    };
    assert_eq!(versions, vec![1, 2]);
    drop(rotated);

    // A key set that dropped version 1 says so, rather than failing mysteriously.
    let without_v1 = Vault::open(&path, Keys::new(2, [2u8; 32])).unwrap();
    assert!(matches!(without_v1.resolve_alias("s", "proj", "<S1>"), Err(Error::MissingKey(1))));
    assert_eq!(without_v1.resolve_alias("s", "proj", "<S2>").unwrap().value(), "new-value-sealed-under-key-two-4567");
}


#[test]
fn debug_output_never_shows_a_value_or_a_key() {
    let v = Vault::open_in_memory(Keys::new(1, [0x5A; 32])).unwrap();
    let t = tokenize(&v, "proj", DB_URL);
    let alias = v.alias("s", &t).unwrap();
    let r = v.resolve_alias("s", "proj", &alias).unwrap();
    for text in [format!("{r:?}"), format!("{v:?}"), format!("{:?}", Error::Decrypt), format!("{:?}", Error::CrossProject)] {
        assert!(!text.contains("Zq7Lm2Xv9Rb4") && !text.contains("postgres://"), "{text}");
    }
}

#[test]
fn token_metadata_lists_every_project_newest_first_and_filters_by_project() {
    let v = mem();
    tokenize(&v, "proj-a", "value-a-0123456789abcdef");
    let revoked = v.tokenize("proj-b", "s", "email", "ada@example.com", ValueClass::Reversible).unwrap();
    v.revoke(&revoked, "test").unwrap();

    let all = v.list_tokens(None).unwrap();
    assert_eq!(all.len(), 2);
    // Newest first: proj-b was tokenized after proj-a (same second, so rowid breaks the tie).
    assert_eq!((all[0].project.as_str(), all[0].entity_type.as_str(), all[0].class.as_str(), all[0].revoked), ("proj-b", "email", "reversible", true));
    assert_eq!((all[1].project.as_str(), all[1].entity_type.as_str(), all[1].class.as_str(), all[1].revoked), ("proj-a", "database_url", "use_only", false));
    assert!(all[1].created_at > 0);

    let only = v.list_tokens(Some("proj-a")).unwrap();
    assert_eq!(only.len(), 1);
    assert_eq!(only[0].project, "proj-a");
    assert!(v.list_tokens(Some("no-such-project")).unwrap().is_empty());
}

#[test]
fn token_metadata_is_capped_to_the_newest_rows() {
    let v = mem();
    {
        let conn = v.raw_connection();
        conn.execute("INSERT INTO projects (project_id, created_at) VALUES ('bulk', 0)", []).unwrap();
        let tx = conn.unchecked_transaction().unwrap();
        for i in 0..vb_vault::TOKEN_LIST_CAP + 5 {
            tx.execute(
                "INSERT INTO token_mappings (token_id, project_id, scope, entity_type, fingerprint, fp_key_version, value_class, envelope, created_at)
                 VALUES (randomblob(16), 'bulk', 's', 'api_key', randomblob(32), 1, 'use_only', 'x', ?1)",
                params![i as i64],
            )
            .unwrap();
        }
        tx.commit().unwrap();
    }
    let list = v.list_tokens(None).unwrap();
    assert_eq!(list.len(), vb_vault::TOKEN_LIST_CAP);
    assert_eq!(list[0].created_at as usize, vb_vault::TOKEN_LIST_CAP + 4, "the newest row comes first");
}

#[cfg(unix)]
#[test]
fn a_new_vault_file_is_private_to_its_owner() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.db");
    let v = Vault::open(&path, keys()).unwrap();
    tokenize(&v, "p", DB_URL);
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let e = entry.unwrap();
        let mode = e.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!(mode & 0o077, 0, "{:?} is readable by others (mode {mode:o})", e.file_name());
    }
}

#[test]
fn a_vault_from_a_newer_build_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.db");
    drop(Vault::open(&path, keys()).unwrap());
    rusqlite::Connection::open(&path).unwrap().pragma_update(None, "user_version", 99).unwrap();
    assert!(matches!(Vault::open(&path, keys()), Err(Error::Corrupt(_))));
}

#[test]
fn the_vault_uses_write_ahead_logging() {
    let dir = tempfile::tempdir().unwrap();
    let v = Vault::open(&dir.path().join("vault.db"), keys()).unwrap();
    let mode: String = v.raw_connection().query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
    assert_eq!(mode, "wal");
}

#[test]
fn reversible_values_get_format_valid_stand_ins_that_resolve_back() {
    let dir = tempfile::tempdir().unwrap();
    let v = Vault::open(&dir.path().join("vault.db"), keys()).unwrap();
    type Case = (&'static str, &'static str, fn(&str) -> bool);
    let cases: [Case; 4] = [
        ("customer_email", "jane.doe@corp.example", |s: &str| s.contains("@vb.invalid")),
        ("customer_id", "482913", |s: &str| s.len() == 6 && s.starts_with('9')),
        ("device_uuid", "123e4567-e89b-42d3-a456-426614174000", |s: &str| s.len() == 36 && s.matches('-').count() == 4),
        ("customer_phone", "+44 20 7946 0958", |s: &str| s.starts_with("+44 555 ")),
    ];
    for (i, (entity, original, shape)) in cases.iter().enumerate() {
        let token = v.tokenize("p", "t", entity, original, ValueClass::Reversible).unwrap();
        let alias = v.alias("s1", &token).unwrap();
        assert!(shape(&alias), "{entity}: {alias}");
        assert!(!alias.contains(original), "{entity}: the stand-in holds the original: {alias}");
        assert_eq!(v.resolve_alias("s1", "p", &alias).unwrap().value(), *original);
        // Stable within the session, and a second session gets its own text.
        assert_eq!(v.alias("s1", &token).unwrap(), alias);
        let other = v.alias("s2", &token).unwrap();
        assert!(shape(&other), "{entity} in s2: {other}");
        let _ = i;
    }
    // A secret (use-only) never gets a stand-in, even when it looks like an email.
    let token = v.tokenize("p", "t", "api_email", "ops@corp.example", ValueClass::UseOnly).unwrap();
    let alias = v.alias("s1", &token).unwrap();
    assert!(alias.starts_with("<S") && alias.ends_with('>'), "{alias}");
}

#[test]
fn reversible_aliases_lists_only_live_reversible_aliases_of_the_session_and_project() {
    let dir = tempfile::tempdir().unwrap();
    let v = Vault::open(&dir.path().join("vault.db"), keys()).unwrap();
    let email = v.tokenize("p", "t", "email", "jane@corp.example", ValueClass::Reversible).unwrap();
    let alias = v.alias("s1", &email).unwrap();
    let secret = v.tokenize("p", "t", "key", "sk-proj-testvalue1234567890abcd", ValueClass::UseOnly).unwrap();
    v.alias("s1", &secret).unwrap();
    let elsewhere = v.tokenize("p2", "t", "email", "bob@corp.example", ValueClass::Reversible).unwrap();
    v.alias("s1", &elsewhere).unwrap();

    let list = v.reversible_aliases("s1", "p").unwrap();
    assert_eq!(list.len(), 1, "use-only and other projects are left out");
    assert_eq!((list[0].0.as_str(), list[0].1.as_str(), list[0].2.as_str()), (alias.as_str(), "email", "jane@corp.example"));
    assert!(v.reversible_aliases("s2", "p").unwrap().is_empty());
    v.revoke(&email, "test").unwrap();
    assert!(v.reversible_aliases("s1", "p").unwrap().is_empty());
}

#[test]
fn removing_an_entity_deletes_its_tokens_aliases_and_revocations_only() {
    let v = mem();
    let gone = v.tokenize("p", "s", "key", "value-0123456789abcdef", ValueClass::UseOnly).unwrap();
    v.alias("sess", &gone).unwrap();
    v.revoke(&gone, "test").unwrap();
    let kept = v.tokenize("p", "s", "other", "value-fedcba9876543210", ValueClass::UseOnly).unwrap();
    // The same value in another project is a different identity and must survive.
    let elsewhere = v.tokenize("p2", "s", "key", "value-0123456789abcdef", ValueClass::UseOnly).unwrap();

    assert_eq!(v.remove_entity("p", "s", "key").unwrap(), 1);
    assert_eq!(v.remove_entity("p", "s", "key").unwrap(), 0, "already gone");
    assert_eq!(v.token_count().unwrap(), 2);
    let rows = |sql: &str| -> i64 { v.raw_connection().query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(rows("SELECT COUNT(*) FROM aliases"), 0);
    assert_eq!(rows("SELECT COUNT(*) FROM revocations"), 0);
    assert!(v.list_tokens(None).unwrap().iter().any(|t| t.entity_type == "other"));
    assert!(v.resolve_alias("sess", "p2", &v.alias("sess", &elsewhere).unwrap()).is_ok());
    // The surviving token still resolves in its own project.
    assert!(v.resolve_alias("sess", "p", &v.alias("sess", &kept).unwrap()).is_ok());
}
