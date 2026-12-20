use std::fmt;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use hmac::{Hmac, KeyInit, Mac};
use rusqlite::{Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior, params};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::envelope;
use crate::error::Error;
use crate::keys::Keys;
use crate::types::{TokenId, ValueClass};

type HmacSha256 = Hmac<Sha256>;

const SCHEMA_VERSION: i32 = 1;

/// A random token-ID collision is astronomically unlikely, but the unique constraint
/// rejects it and a new ID is drawn; this bounds the retries.
const ID_ATTEMPTS: usize = 8;

/// One vault, on one connection. A `Vault` is not shared between threads: open one per
/// thread or process, and SQLite's write lock serializes them.
pub struct Vault {
    conn: Connection,
    keys: Keys,
    /// The database file, for the disk-size metric. None for an in-memory vault.
    path: Option<std::path::PathBuf>,
}

/// How many values [`Vault::for_each_live_value`] handed over and how many it could not open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LoadReport {
    pub loaded: usize,
    pub failed: usize,
}

/// How many token metadata rows [`Vault::list_tokens`] returns at most.
pub const TOKEN_LIST_CAP: usize = 10_000;

/// One token's metadata, as a dashboard lists it: never its value, envelope,
/// fingerprint or token ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenMeta {
    pub project: String,
    pub entity_type: String,
    pub class: String,
    pub created_at: u64,
    pub revoked: bool,
}

/// One value to replace in a batch ([`Vault::placeholders`]).
pub struct PlaceholderRequest<'a> {
    pub entity_type: &'a str,
    pub value: &'a str,
    pub class: ValueClass,
}

/// A value restored from an alias, after the ownership checks (the alias belongs to
/// the session, resolves to a live token, and the token's project is the caller's).
/// The value is wiped when this is dropped, and `Debug` never prints it.
pub struct Resolved {
    pub token: TokenId,
    pub class: ValueClass,
    pub entity_type: String,
    value: Zeroizing<String>,
}

impl Resolved {
    pub fn value(&self) -> &str {
        &self.value
    }
}

impl fmt::Debug for Resolved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Resolved {{ token: {}, class: {}, entity_type: {:?}, value: [hidden] }}", self.token, self.class.as_str(), self.entity_type)
    }
}

impl fmt::Debug for Vault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Vault {{ keys: {:?} }}", self.keys)
    }
}

impl Vault {
    /// Open or create the vault file at `path`. On Unix a new file is created readable
    /// and writable by its owner only; SQLite gives its `-wal` and `-shm` files the same
    /// mode.
    pub fn open(path: &Path, keys: Keys) -> Result<Vault, Error> {
        create_private_file(path)?;
        let mut vault = Vault::init(Connection::open(path)?, keys)?;
        vault.path = Some(path.to_path_buf());
        Ok(vault)
    }

    /// A vault that lives only in memory. For tests.
    pub fn open_in_memory(keys: Keys) -> Result<Vault, Error> {
        Vault::init(Connection::open_in_memory()?, keys)
    }

    fn init(conn: Connection, keys: Keys) -> Result<Vault, Error> {
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        // WAL for concurrent readers beside one writer; a no-op for an in-memory database.
        conn.query_row("PRAGMA journal_mode=WAL", [], |r| r.get::<_, String>(0))?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let vault = Vault { conn, keys, path: None };
        vault.migrate()?;
        Ok(vault)
    }

    /// Transactional migration, keyed on `PRAGMA user_version`.
    fn migrate(&self) -> Result<(), Error> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let version: i32 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(Error::Corrupt(format!("vault schema {version} is newer than this build ({SCHEMA_VERSION})")));
        }
        if version < 1 {
            tx.execute_batch(
                "CREATE TABLE projects (
                     project_id TEXT PRIMARY KEY,
                     created_at INTEGER NOT NULL
                 );
                 CREATE TABLE token_mappings (
                     token_id        BLOB PRIMARY KEY CHECK (length(token_id) = 16),
                     project_id      TEXT NOT NULL REFERENCES projects(project_id),
                     scope           TEXT NOT NULL,
                     entity_type     TEXT NOT NULL,
                     fingerprint     BLOB NOT NULL,
                     fp_key_version  INTEGER NOT NULL,
                     value_class     TEXT NOT NULL,
                     envelope        TEXT NOT NULL,
                     created_at      INTEGER NOT NULL,
                     revoked_at      INTEGER,
                     UNIQUE (project_id, scope, entity_type, fp_key_version, fingerprint)
                 );
                 CREATE TABLE aliases (
                     session_id  TEXT NOT NULL,
                     alias       TEXT NOT NULL,
                     token_id    BLOB NOT NULL REFERENCES token_mappings(token_id),
                     created_at  INTEGER NOT NULL,
                     PRIMARY KEY (session_id, alias),
                     UNIQUE (session_id, token_id)
                 );
                 -- The last number handed out per session and alias letter, so a new alias
                 -- is O(1) however long the session has run.
                 CREATE TABLE alias_counters (
                     session_id  TEXT NOT NULL,
                     letter      TEXT NOT NULL,
                     last        INTEGER NOT NULL,
                     PRIMARY KEY (session_id, letter)
                 );
                 CREATE TABLE revocations (
                     token_id    BLOB NOT NULL REFERENCES token_mappings(token_id),
                     revoked_at  INTEGER NOT NULL,
                     reason      TEXT
                 );",
            )?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// A format-valid stand-in for a reversible value, or None when its shape is unknown
/// (then the caller uses a numbered marker). Derived from the token and session, so it
/// is stable, unique, and needs no stored randomness beyond the alias row itself.
fn stand_in(original: &str, token: &TokenId, session: &str) -> Option<String> {
    // A small keyed-by-nothing mix: the token bytes shifted by a hash of the session.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in session.bytes().chain(token.0.iter().copied()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    let bytes: Vec<u8> = (0..24).map(|i| (h.rotate_left((i * 7) as u32) >> ((i % 8) * 8)) as u8).collect();
    let digits: String = bytes.iter().map(|b| char::from(b'0' + b % 10)).collect();
    let t = original.trim();
    let is_uuid = t.len() == 36 && t.as_bytes().iter().enumerate().all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { *b == b'-' } else { b.is_ascii_hexdigit() });
    if t.len() >= 5 && t.matches('@').count() == 1 && t.rsplit('@').next().is_some_and(|d| d.contains('.')) {
        return Some(format!("user-{}@vb.invalid", &digits[..6]));
    }
    if is_uuid {
        let mut b = [0u8; 16];
        b.copy_from_slice(&bytes[..16]);
        b[6] = (b[6] & 0x0f) | 0x40;
        b[8] = (b[8] & 0x3f) | 0x80;
        let hx: Vec<String> = b.iter().map(|x| format!("{x:02x}")).collect();
        let j = hx.join("");
        return Some(format!("{}-{}-{}-{}-{}", &j[0..8], &j[8..12], &j[12..16], &j[16..20], &j[20..]));
    }
    let numeric = t.chars().all(|c| c.is_ascii_digit() || matches!(c, ' ' | '-' | '+' | '(' | ')'));
    let separated = t.starts_with('+') || t.contains(' ') || t.contains('-') || t.contains('(');
    if numeric && separated && t.chars().filter(|c| c.is_ascii_digit()).count() >= 7 {
        let cc: String = t.trim_start_matches('+').chars().take_while(char::is_ascii_digit).take(3).collect();
        let cc = if cc.is_empty() { "1".to_string() } else { cc };
        return Some(format!("+{cc} 555 {}-{}", &digits[..3], &digits[3..7]));
    }
    if t.chars().all(|c| c.is_ascii_digit()) && t.len() >= 3 {
        // A numeric ID keeps the original digit count, from a reserved-looking range.
        let body: String = std::iter::once('9').chain(digits.chars().take(t.len() - 1)).collect();
        return Some(body);
    }
    None
}

/// HMAC-SHA-256 of the value under the current fingerprint key.
    fn fingerprint(&self, value: &str) -> [u8; 32] {
        let key = self.keys.fingerprint_key();
        let mut mac = HmacSha256::new_from_slice(&key[..]).expect("HMAC takes any key length");
        mac.update(value.as_bytes());
        mac.finalize().into_bytes().into()
    }

    fn immediate(&self) -> Result<Transaction<'_>, Error> {
        Ok(Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?)
    }

    /// Give `value` a token, or return the one it already has. The identity is
    /// (project, scope, entity type, keyed fingerprint); the write lock serializes
    /// racers, and the loser reads the winner's row. Another class returns
    /// [`Error::ClassConflict`]; a revoked token returns [`Error::Revoked`].
    pub fn tokenize(
        &self,
        project: &str,
        scope: &str,
        entity_type: &str,
        value: &str,
        class: ValueClass,
    ) -> Result<TokenId, Error> {
        let tx = self.immediate()?;
        tx.execute("INSERT OR IGNORE INTO projects (project_id, created_at) VALUES (?1, ?2)", params![project, now()])?;
        let token = self.tokenize_in(&tx, project, scope, entity_type, value, class)?;
        tx.commit()?;
        Ok(token)
    }

    fn tokenize_in(&self, tx: &Transaction<'_>, project: &str, scope: &str, entity_type: &str, value: &str, class: ValueClass) -> Result<TokenId, Error> {
        let fp = self.fingerprint(value);
        let fp_version = self.keys.fingerprint_version();
        let existing: Option<(Vec<u8>, String, Option<i64>)> = tx
            .prepare_cached(
                "SELECT token_id, value_class, revoked_at FROM token_mappings
                 WHERE project_id = ?1 AND scope = ?2 AND entity_type = ?3 AND fp_key_version = ?4 AND fingerprint = ?5",
            )?
            .query_row(params![project, scope, entity_type, fp_version, &fp[..]], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        if let Some((id, existing_class, revoked_at)) = existing {
            let existing_class: ValueClass = existing_class.parse()?;
            if existing_class != class {
                return Err(Error::ClassConflict { existing: existing_class.as_str() });
            }
            if revoked_at.is_some() {
                return Err(Error::Revoked);
            }
            return token_from(&id);
        }

        for _ in 0..ID_ATTEMPTS {
            let id = TokenId::random();
            let aad = aad(&id, project, class);
            let sealed = envelope::seal(&self.keys, &aad, value.as_bytes())?;
            let inserted = tx
                .prepare_cached(
                    "INSERT INTO token_mappings
                        (token_id, project_id, scope, entity_type, fingerprint, fp_key_version, value_class, envelope, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                )?
                .execute(params![&id.0[..], project, scope, entity_type, &fp[..], fp_version, class.as_str(), sealed, now()]);
            match inserted {
                Ok(_) => return Ok(id),
                // A random collision on the token ID: draw another.
                Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == ErrorCode::ConstraintViolation => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(Error::Corrupt("could not draw an unused token ID".into()))
    }

    /// Reclassify an existing token to a new value class (a user policy override):
    /// decrypt its value under the old class, re-seal it under the new class's AAD,
    /// update the row and clear its session aliases so new placeholders use the new
    /// class. A revoked token stays revoked.
    pub fn reclassify(&self, project: &str, scope: &str, entity_type: &str, value: &str, new_class: ValueClass) -> Result<TokenId, Error> {
        let tx = self.immediate()?;
        let token = self.reclassify_in(&tx, project, scope, entity_type, value, new_class)?;
        tx.commit()?;
        Ok(token)
    }

    fn reclassify_in(&self, tx: &Transaction<'_>, project: &str, scope: &str, entity_type: &str, value: &str, new_class: ValueClass) -> Result<TokenId, Error> {
        let fp = self.fingerprint(value);
        let fp_version = self.keys.fingerprint_version();
        let existing: Option<(Vec<u8>, String, Option<i64>, String)> = tx
            .prepare_cached(
                "SELECT token_id, value_class, revoked_at, envelope FROM token_mappings
                 WHERE project_id = ?1 AND scope = ?2 AND entity_type = ?3 AND fp_key_version = ?4 AND fingerprint = ?5",
            )?
            .query_row(params![project, scope, entity_type, fp_version, &fp[..]], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?;
        let Some((id, old_class, revoked_at, sealed)) = existing else { return Err(Error::NotFound) };
        if revoked_at.is_some() {
            return Err(Error::Revoked);
        }
        let old_class: ValueClass = old_class.parse()?;
        let token = token_from(&id)?;
        if old_class == new_class {
            return Ok(token);
        }
        let plain = envelope::open(&self.keys, &aad(&token, project, old_class), &sealed)?;
        let sealed = envelope::seal(&self.keys, &aad(&token, project, new_class), &plain)?;
        tx.prepare_cached("UPDATE token_mappings SET value_class = ?1, envelope = ?2 WHERE token_id = ?3")?
            .execute(params![new_class.as_str(), sealed, &token.0[..]])?;
        // Aliases carry the class letter the value had; drop them so the next
        // placeholder is issued under the new class.
        tx.prepare_cached("DELETE FROM aliases WHERE token_id = ?1")?.execute(params![&token.0[..]])?;
        Ok(token)
    }

    /// The session alias for a token (`<S1>`, `<E2>`), stable for the whole session and
    /// different in every other session. Redact tokens have no alias.
    pub fn alias(&self, session: &str, token: &TokenId) -> Result<String, Error> {
        let tx = self.immediate()?;
        let alias = self.alias_in(&tx, session, token)?;
        tx.commit()?;
        Ok(alias)
    }

    /// The placeholder for every request in `session`, all in one transaction: tokenize
    /// each value (an existing token of another class is reclassified in place, unless
    /// the request is redact, which only gets its marker), then resolve every alias.
    /// Per-request errors are returned in place; the outer error is the transaction's.
    pub fn placeholders(&self, project: &str, scope: &str, session: &str, requests: &[PlaceholderRequest<'_>]) -> Result<Vec<Result<String, Error>>, Error> {
        if requests.is_empty() {
            return Ok(Vec::new());
        }
        let tx = self.immediate()?;
        tx.execute("INSERT OR IGNORE INTO projects (project_id, created_at) VALUES (?1, ?2)", params![project, now()])?;
        let mut tokens: Vec<Option<TokenId>> = Vec::with_capacity(requests.len());
        for req in requests {
            let token = match self.tokenize_in(&tx, project, scope, req.entity_type, req.value, req.class) {
                Ok(t) => Some(t),
                Err(Error::Revoked) => None,
                Err(Error::ClassConflict { .. }) if req.class == ValueClass::Redact => None,
                Err(Error::ClassConflict { .. }) => match self.reclassify_in(&tx, project, scope, req.entity_type, req.value, req.class) {
                    Ok(t) => Some(t),
                    Err(Error::Revoked) => None,
                    Err(e) => return Err(e),
                },
                Err(e) => return Err(e),
            };
            tokens.push(token);
        }
        let mut out = Vec::with_capacity(requests.len());
        for (req, token) in requests.iter().zip(tokens) {
            out.push(match token {
                Some(t) => self.placeholder_in(&tx, session, &t),
                None => Ok(format!("<VB:REDACTED:{}>", req.entity_type.to_ascii_uppercase())),
            });
        }
        tx.commit()?;
        Ok(out)
    }

    fn placeholder_in(&self, tx: &Transaction<'_>, session: &str, token: &TokenId) -> Result<String, Error> {
        let (class, entity): (String, String) = tx
            .prepare_cached("SELECT value_class, entity_type FROM token_mappings WHERE token_id = ?1")?
            .query_row(params![&token.0[..]], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or(Error::NotFound)?;
        match class.parse::<ValueClass>()? {
            ValueClass::Redact => Ok(format!("<VB:REDACTED:{}>", entity.to_ascii_uppercase())),
            _ => self.alias_in(tx, session, token),
        }
    }

    fn alias_in(&self, tx: &Transaction<'_>, session: &str, token: &TokenId) -> Result<String, Error> {
        let row: Option<(String, Option<i64>, String, String)> = tx
            .prepare_cached("SELECT value_class, revoked_at, project_id, envelope FROM token_mappings WHERE token_id = ?1")?
            .query_row(params![&token.0[..]], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?;
        let (class, revoked_at, project, sealed) = row.ok_or(Error::NotFound)?;
        if revoked_at.is_some() {
            return Err(Error::Revoked);
        }
        let class = class.parse::<ValueClass>()?;
        let letter = class.alias_letter().ok_or(Error::NoAlias)?;

        let existing: Option<String> = tx
            .prepare_cached("SELECT alias FROM aliases WHERE session_id = ?1 AND token_id = ?2")?
            .query_row(params![session, &token.0[..]], |r| r.get(0))
            .optional()?;
        if let Some(alias) = existing {
            return Ok(alias);
        }
        // A reversible value keeps its format (an email stays an email) so validators
        // and fixtures still work; secrets always use markers, never stand-ins.
        let stand_in = if class == ValueClass::Reversible {
            let plain = envelope::open(&self.keys, &aad(token, &project, class), &sealed)?;
            Self::stand_in(&String::from_utf8_lossy(&plain), token, session)
        } else {
            None
        };
        let alias = match stand_in {
            Some(s) => s,
            None => {
                let number: i64 = tx
                    .prepare_cached(
                        "INSERT INTO alias_counters (session_id, letter, last) VALUES (?1, ?2, 1)
                         ON CONFLICT (session_id, letter) DO UPDATE SET last = last + 1
                         RETURNING last",
                    )?
                    .query_row(params![session, letter.to_string()], |r| r.get(0))?;
                format!("<{letter}{number}>")
            }
        };
        tx.prepare_cached("INSERT INTO aliases (session_id, alias, token_id, created_at) VALUES (?1, ?2, ?3, ?4)")?
            .execute(params![session, alias, &token.0[..], now()])?;
        Ok(alias)
    }

    /// What the model sees for a token in this session: its alias, or for a redact token
    /// the marker `<VB:REDACTED:ENTITY_TYPE>`.
    pub fn placeholder(&self, session: &str, token: &TokenId) -> Result<String, Error> {
        let (class, entity): (String, String) = self
            .conn
            .query_row("SELECT value_class, entity_type FROM token_mappings WHERE token_id = ?1", params![&token.0[..]], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or(Error::NotFound)?;
        match class.parse::<ValueClass>()? {
            ValueClass::Redact => Ok(format!("<VB:REDACTED:{}>", entity.to_ascii_uppercase())),
            _ => self.alias(session, token),
        }
    }

    /// Restore the original behind an alias, for the session that was given it: the
    /// alias must belong to this session, its token must be live and its project must
    /// match. Invented, mangled and foreign aliases all return [`Error::NotFound`];
    /// checking the class against the sink is the broker's job ([`Resolved::class`]).
    pub fn resolve_alias(&self, session: &str, project: &str, alias: &str) -> Result<Resolved, Error> {
        let row = self
            .conn
            .query_row(
                "SELECT t.token_id, t.project_id, t.entity_type, t.value_class, t.envelope, t.revoked_at
                 FROM aliases a JOIN token_mappings t ON t.token_id = a.token_id
                 WHERE a.session_id = ?1 AND a.alias = ?2",
                params![session, alias],
                |r| {
                    Ok(AliasRow {
                        id: r.get(0)?,
                        project: r.get(1)?,
                        entity_type: r.get(2)?,
                        class: r.get(3)?,
                        sealed: r.get(4)?,
                        revoked_at: r.get(5)?,
                    })
                },
            )
            .optional()?;
        let AliasRow { id, project: token_project, entity_type, class, sealed, revoked_at } = row.ok_or(Error::NotFound)?;
        if token_project != project {
            return Err(Error::CrossProject);
        }
        if revoked_at.is_some() {
            return Err(Error::Revoked);
        }
        let token = token_from(&id)?;
        let class: ValueClass = class.parse()?;
        let plain = envelope::open(&self.keys, &aad(&token, &token_project, class), &sealed)?;
        let value = String::from_utf8(plain.to_vec()).map_err(|_| Error::Corrupt("value is not UTF-8".into()))?;
        Ok(Resolved { token, class, entity_type, value: Zeroizing::new(value) })
    }

    /// Every reversible alias of one session (a `<E1>` marker or a look-alike stand-in)
    /// with its entity type and original, for display-only restore. Only live tokens of
    /// `project` are returned, so callers never see another project's value.
    pub fn reversible_aliases(&self, session: &str, project: &str) -> Result<Vec<(String, String, Zeroizing<String>)>, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT a.alias, t.token_id, t.project_id, t.value_class, t.envelope, t.revoked_at, t.entity_type
             FROM aliases a JOIN token_mappings t ON t.token_id = a.token_id
             WHERE a.session_id = ?1",
        )?;
        let rows = stmt.query_map(params![session], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Vec<u8>>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<i64>>(5)?,
                r.get::<_, String>(6)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (alias, id, token_project, class, sealed, revoked_at, entity) = row?;
            if token_project != project || revoked_at.is_some() {
                continue;
            }
            if class.parse::<ValueClass>()? != ValueClass::Reversible {
                continue;
            }
            let token = token_from(&id)?;
            let plain = envelope::open(&self.keys, &aad(&token, &token_project, ValueClass::Reversible), &sealed)?;
            let value = String::from_utf8(plain.to_vec()).map_err(|_| Error::Corrupt("value is not UTF-8".into()))?;
            out.push((alias, entity, Zeroizing::new(value)));
        }
        Ok(out)
    }

    /// Revoke a token: its aliases stop resolving and it can no longer be re-tokenized or
    /// given new aliases. Revoking twice is harmless.
    pub fn revoke(&self, token: &TokenId, reason: &str) -> Result<(), Error> {
        let tx = self.immediate()?;
        let changed = tx.execute("UPDATE token_mappings SET revoked_at = ?2 WHERE token_id = ?1 AND revoked_at IS NULL", params![&token.0[..], now()])?;
        if changed == 0 {
            let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM token_mappings WHERE token_id = ?1)", params![&token.0[..]], |r| r.get(0))?;
            return if exists { Ok(()) } else { Err(Error::NotFound) };
        }
        tx.execute("INSERT INTO revocations (token_id, revoked_at, reason) VALUES (?1, ?2, ?3)", params![&token.0[..], now(), reason])?;
        tx.commit()?;
        Ok(())
    }

    /// Delete every token of one entity in one project and scope, with the aliases and
    /// revocation rows that point at them, so the value is gone from the vault. Returns
    /// how many tokens were deleted. Used when the user removes a stored secret.
    pub fn remove_entity(&self, project: &str, scope: &str, entity_type: &str) -> Result<usize, Error> {
        let tx = self.immediate()?;
        let matching = "SELECT token_id FROM token_mappings WHERE project_id = ?1 AND scope = ?2 AND entity_type = ?3";
        tx.execute(&format!("DELETE FROM aliases WHERE token_id IN ({matching})"), params![project, scope, entity_type])?;
        tx.execute(&format!("DELETE FROM revocations WHERE token_id IN ({matching})"), params![project, scope, entity_type])?;
        let removed = tx.execute("DELETE FROM token_mappings WHERE project_id = ?1 AND scope = ?2 AND entity_type = ?3", params![project, scope, entity_type])?;
        tx.commit()?;
        Ok(removed)
    }

    /// Hand every live token in `project` to `f` as `(entity type, class, original)` so
    /// the daemon can rebuild its index after a restart. Revoked tokens are skipped;
    /// unopenable ones are counted, not fatal. The one bulk exit of originals, for the
    /// daemon process only.
    pub fn for_each_live_value(&self, project: &str, mut f: impl FnMut(&str, ValueClass, &str)) -> Result<LoadReport, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT token_id, entity_type, value_class, envelope FROM token_mappings
             WHERE project_id = ?1 AND revoked_at IS NULL ORDER BY created_at, rowid",
        )?;
        let rows = stmt.query_map(params![project], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
        let mut report = LoadReport::default();
        for row in rows {
            let (id, entity, class, sealed) = row?;
            let opened = token_from(&id).and_then(|token| {
                let class: ValueClass = class.parse()?;
                let plain = envelope::open(&self.keys, &aad(&token, project, class), &sealed)?;
                Ok((class, plain))
            });
            match opened {
                Ok((class, plain)) => match std::str::from_utf8(&plain) {
                    Ok(value) => {
                        f(&entity, class, value);
                        report.loaded += 1;
                    }
                    Err(_) => report.failed += 1,
                },
                Err(_) => report.failed += 1,
            }
        }
        Ok(report)
    }

    /// Number of tokens in the vault, revoked ones included.
    pub fn token_count(&self) -> Result<u64, Error> {
        Ok(self.conn.query_row("SELECT COUNT(*) FROM token_mappings", [], |r| r.get::<_, i64>(0))? as u64)
    }

    /// Distinct projects that have at least one token.
    pub fn project_count(&self) -> Result<u64, Error> {
        Ok(self.conn.query_row("SELECT COUNT(DISTINCT project_id) FROM token_mappings", [], |r| r.get::<_, i64>(0))? as u64)
    }

    /// Bytes on disk of the database file and its `-wal` file (0 for an in-memory
    /// vault). The WAL holds writes not checkpointed into the database yet.
    pub fn disk_bytes(&self) -> u64 {
        let Some(path) = &self.path else { return 0 };
        let mut wal = path.as_os_str().to_os_string();
        wal.push("-wal");
        let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        size(path) + size(Path::new(&wal))
    }

    /// Metadata of stored tokens, newest first, at most [`TOKEN_LIST_CAP`]: every
    /// project, or just `project`. Nothing is decrypted.
    pub fn list_tokens(&self, project: Option<&str>) -> Result<Vec<TokenMeta>, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT project_id, entity_type, value_class, created_at, revoked_at IS NOT NULL
             FROM token_mappings
             WHERE ?1 IS NULL OR project_id = ?1
             ORDER BY created_at DESC, rowid DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![project, TOKEN_LIST_CAP as i64], |r| {
            Ok(TokenMeta {
                project: r.get(0)?,
                entity_type: r.get(1)?,
                class: r.get(2)?,
                created_at: r.get::<_, i64>(3)?.max(0) as u64,
                revoked: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// The connection, for tests that inspect or tamper with raw rows.
    #[doc(hidden)]
    pub fn raw_connection(&self) -> &Connection {
        &self.conn
    }
}

/// The columns `resolve_alias` reads for one alias.
struct AliasRow {
    id: Vec<u8>,
    project: String,
    entity_type: String,
    class: String,
    sealed: String,
    revoked_at: Option<i64>,
}

fn aad(token: &TokenId, project: &str, class: ValueClass) -> String {
    format!("{token}|{project}|{}", class.as_str())
}

fn token_from(bytes: &[u8]) -> Result<TokenId, Error> {
    Ok(TokenId(bytes.try_into().map_err(|_| Error::Corrupt("token ID is not 16 bytes".into()))?))
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Create the database file, if it is new, readable and writable by its owner only.
fn create_private_file(path: &Path) -> Result<(), Error> {
    if path.exists() {
        return Ok(());
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)?;
    Ok(())
}
