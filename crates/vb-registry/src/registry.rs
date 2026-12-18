use std::collections::HashMap;
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};
use vb_detect::KnownSecrets;
use vb_vault::{TokenId, ValueClass, Vault};
use zeroize::{Zeroize, Zeroizing};

use crate::classify::{Classifier, Reason, Verdict};
use crate::discover::{Source, SourceKind};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read the source: {0}")]
    Io(#[from] std::io::Error),
    /// A symlink, a directory, or a device. Only regular files are read, so a link cannot
    /// point the registry at a file the user never agreed to.
    #[error("not a regular file")]
    NotAFile,
    #[error("file is {bytes} bytes, over the {max} byte limit for this kind of source")]
    TooLarge { bytes: u64, max: u64 },
    #[error("file is not valid UTF-8")]
    NotUtf8,
}

/// Where a value was seen. A value found in several places keeps all of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    /// The file path, or `manual` for a value the user added by hand.
    pub source: String,
    pub kind: Option<SourceKind>,
    pub key: String,
    /// 1-based line, or 0 where the format has none.
    pub line: usize,
    /// Unix seconds.
    pub last_seen: u64,
}

/// One secret the machine holds. The value is wiped when the item is dropped, and
/// `Debug` never prints it.
pub struct Item {
    pub class: ValueClass,
    pub verdict: Verdict,
    pub reason: Reason,
    pub provenance: Vec<Provenance>,
    value: Zeroizing<String>,
}

impl Item {
    pub fn value(&self) -> &str {
        &self.value
    }

    /// The first key this value was seen under.
    pub fn name(&self) -> &str {
        &self.provenance[0].key
    }

    /// A name for the vault's entity type: lowercase letters, digits and underscores.
    fn entity_type(&self) -> String {
        let mut s: String = self.name().chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
        s.truncate(64);
        s
    }
}

impl fmt::Debug for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Item {{ name: {:?}, class: {}, verdict: {:?}, reason: {:?}, sources: {}, value: [hidden] }}",
            self.name(),
            self.class.as_str(),
            self.verdict,
            self.reason,
            self.provenance.len()
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    /// Key/value entries the file contained.
    pub entries: usize,
    pub secrets: usize,
    pub uncertain: usize,
    /// Entries judged not to be secrets.
    pub ignored: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unindexable {
    pub name: String,
    pub source: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexReport {
    pub indexed: usize,
    /// For each secret the detection engine was given, in the order it numbers them, the
    /// index of that item in [`Registry::items`]. This is how a detection maps back to its item.
    pub indexed_items: Vec<usize>,
    /// Secrets too short (under 12 bytes) to find by value. They are reported so the user
    /// knows detection will not catch them, instead of being silently dropped.
    pub unindexable: Vec<Unindexable>,
}

pub struct Registry {
    classifier: Classifier,
    items: Vec<Item>,
    by_hash: HashMap<[u8; 32], usize>,
    include_uncertain: bool,
}

impl Default for Registry {
    fn default() -> Self {
        Registry::new(Classifier::default())
    }
}

impl Registry {
    pub fn new(classifier: Classifier) -> Registry {
        Registry { classifier, items: Vec::new(), by_hash: HashMap::new(), include_uncertain: true }
    }

    /// Whether uncertain values are indexed and tokenized. The default is yes: the
    /// conservative policy for a value that might be a secret is to treat it as one.
    pub fn include_uncertain(&mut self, yes: bool) -> &mut Registry {
        self.include_uncertain = yes;
        self
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Read one source the caller has been permitted to read, and record its secrets.
    pub fn scan_source(&mut self, source: &Source) -> Result<ScanReport, Error> {
        let meta = std::fs::symlink_metadata(&source.path)?;
        if !meta.is_file() {
            return Err(Error::NotAFile);
        }
        let max = source.kind.max_bytes();
        if meta.len() > max {
            return Err(Error::TooLarge { bytes: meta.len(), max });
        }
        let text = Zeroizing::new(String::from_utf8(std::fs::read(&source.path)?).map_err(|_| Error::NotUtf8)?);
        let path = source.path.display().to_string();
        let now = now();

        let mut report = ScanReport::default();
        for mut entry in source.kind.parse(&text) {
            report.entries += 1;
            let c = self.classifier.classify(&entry.key, &entry.value);
            match c.verdict {
                Verdict::NotSecret => {
                    report.ignored += 1;
                    entry.value.zeroize();
                    continue;
                }
                Verdict::Secret => report.secrets += 1,
                Verdict::Uncertain => report.uncertain += 1,
            }
            let prov = Provenance { source: path.clone(), kind: Some(source.kind), key: entry.key.clone(), line: entry.line, last_seen: now };
            // A database URL is one secret, but its password also turns up on its own in
            // logs and shell history, so the password is recorded separately too.
            if c.reason == Reason::ConnectionString
                && let Some(password) = url_password(&entry.value)
            {
                let mut p = prov.clone();
                p.key = format!("{}#password", entry.key);
                self.insert(password, c.class, c.verdict, c.reason.clone(), p);
            }
            self.insert(std::mem::take(&mut entry.value), c.class, c.verdict, c.reason, prov);
        }
        Ok(report)
    }

    /// Add a secret by hand (`veilbridge secret add`). It is always a secret.
    pub fn add_manual(&mut self, name: &str, value: &str, class: ValueClass) {
        self.add_with_source(name, value, class, "manual");
    }

    /// Add a secret that is always a secret, recording `source` as where it came from, for
    /// example `vault` for a value restored after a restart.
    pub fn add_with_source(&mut self, name: &str, value: &str, class: ValueClass, source: &str) {
        let prov = Provenance { source: source.into(), kind: None, key: name.to_string(), line: 0, last_seen: now() };
        self.insert(value.to_string(), class, Verdict::Secret, Reason::Manual, prov);
    }

    /// Remove every item stored under `name`. Returns how many were removed.
    pub fn remove(&mut self, name: &str) -> usize {
        let before = self.items.len();
        self.items.retain(|i| i.name() != name);
        let removed = before - self.items.len();
        if removed > 0 {
            // Indices shifted: rebuild the de-duplication map.
            self.by_hash = self.items.iter().enumerate().map(|(i, item)| (Sha256::digest(item.value().as_bytes()).into(), i)).collect();
        }
        removed
    }

    fn insert(&mut self, mut value: String, class: ValueClass, verdict: Verdict, reason: Reason, prov: Provenance) {
        // The hash only de-duplicates in memory and is never stored or sent anywhere.
        let digest: [u8; 32] = Sha256::digest(value.as_bytes()).into();
        match self.by_hash.get(&digest) {
            Some(&i) => {
                let item = &mut self.items[i];
                if verdict == Verdict::Secret {
                    item.verdict = Verdict::Secret;
                }
                if class == ValueClass::Redact {
                    item.class = ValueClass::Redact; // the stricter class wins
                }
                let same = |p: &Provenance| p.source == prov.source && p.key == prov.key;
                match item.provenance.iter_mut().find(|p| same(p)) {
                    Some(existing) => existing.last_seen = prov.last_seen,
                    None => item.provenance.push(prov),
                }
                value.zeroize();
            }
            None => {
                self.by_hash.insert(digest, self.items.len());
                self.items.push(Item { class, verdict, reason, provenance: vec![prov], value: Zeroizing::new(value) });
            }
        }
    }

    /// Teach the detection engine every value held here, in all its encodings.
    pub fn index_into(&self, known: &mut KnownSecrets) -> IndexReport {
        let mut report = IndexReport::default();
        for (i, item) in self.items.iter().enumerate().filter(|(_, it)| self.include_uncertain || it.verdict == Verdict::Secret) {
            let source = item.provenance[0].source.clone();
            match known.add(item.name(), &source, item.value()) {
                Ok(_) => {
                    report.indexed += 1;
                    report.indexed_items.push(i);
                }
                Err(_) => report.unindexable.push(Unindexable { name: item.name().to_string(), source }),
            }
        }
        report
    }

    /// Give every value held here a token in the vault, under the project and scope.
    /// Returns each item's index with its token.
    pub fn tokenize_into(&self, vault: &Vault, project: &str, scope: &str) -> Result<Vec<(usize, TokenId)>, vb_vault::Error> {
        let mut out = Vec::new();
        for (i, item) in self.items.iter().enumerate() {
            if !self.include_uncertain && item.verdict != Verdict::Secret {
                continue;
            }
            out.push((i, vault.tokenize(project, scope, &item.entity_type(), item.value(), item.class)?));
        }
        Ok(out)
    }
}

/// The password in `scheme://user:password@host/...`.
fn url_password(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = &rest[..rest.find('/').unwrap_or(rest.len())];
    let userinfo = &authority[..authority.rfind('@')?];
    let password = userinfo.split_once(':')?.1;
    (!password.is_empty()).then(|| password.to_string())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_passwords() {
        assert_eq!(url_password("postgres://app:s3cr3t@db:5432/prod").as_deref(), Some("s3cr3t"));
        assert_eq!(url_password("postgres://app:p@ss@db/x").as_deref(), Some("p@ss"), "the last @ ends the userinfo");
        assert_eq!(url_password("https://example.com/a@b"), None);
        assert_eq!(url_password("redis://:onlypass@h"), Some("onlypass".into()));
        assert_eq!(url_password("postgres://user@db/x"), None);
    }
}
