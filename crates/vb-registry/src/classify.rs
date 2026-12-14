//! Deciding which values are secrets, from key names, value shape and entropy, with
//! overrides the user can set.
//!
//! A value is judged by three kinds of evidence, strongest first:
//!
//! 1. **Its shape.** A private-key block, a provider key format, or a connection string
//!    with a password is a secret whatever the variable is called.
//! 2. **Its name together with its shape.** `DB_PASSWORD` is a secret if the value is
//!    not a placeholder; `API_TOKEN` is one if the value looks random.
//! 3. **Entropy alone.** A long random string under a name that says nothing is only
//!    *uncertain*. The conservative default for an uncertain value is to
//!    tokenize it, so uncertain values are kept and flagged, not dropped.
//!
//! Names that say a value is public (`PUBLIC_KEY`, `*_CERTIFICATE_DATA`) and values that
//! plainly are not secrets (flags, ports, plain URLs, placeholders) are ruled out.

use std::fmt;

use vb_detect::{PatternSet, looks_like_placeholder, shannon_entropy};
use vb_vault::ValueClass;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Secret,
    /// Probably a secret, but nothing in the name or format says so.
    Uncertain,
    NotSecret,
}

/// Why a value got its verdict. Shown to the user so a decision can be questioned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// A rule the user wrote.
    Override,
    /// The user added it by hand.
    Manual,
    PrivateKey,
    /// Matches a provider's key format (the pattern's id).
    ProviderKey(&'static str),
    /// A URL with a password in it.
    ConnectionString,
    /// A secret-sounding name and a value that looks the part.
    NameAndShape,
    /// A password-sounding name and a real-looking value.
    Password,
    /// Random-looking, but the name says nothing.
    HighEntropy,
    Placeholder,
    Empty,
    /// A flag, a number, a path, or a URL without credentials.
    PlainValue,
    /// A name that says the value is public.
    PublicName,
    /// Nothing marks it as a secret.
    NoEvidence,
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::Override => write!(f, "set by a rule you wrote"),
            Reason::Manual => write!(f, "added by hand"),
            Reason::PrivateKey => write!(f, "a private key"),
            Reason::ProviderKey(id) => write!(f, "matches the {id} format"),
            Reason::ConnectionString => write!(f, "a URL with a password in it"),
            Reason::NameAndShape => write!(f, "a secret-like name and a random-looking value"),
            Reason::Password => write!(f, "a password-like name with a real-looking value"),
            Reason::HighEntropy => write!(f, "a long random-looking value"),
            Reason::Placeholder => write!(f, "a placeholder, not a real value"),
            Reason::Empty => write!(f, "empty or too short"),
            Reason::PlainValue => write!(f, "a flag, number, path or plain URL"),
            Reason::PublicName => write!(f, "a name that marks it public"),
            Reason::NoEvidence => write!(f, "nothing marks it as a secret"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classification {
    pub verdict: Verdict,
    /// The class to tokenize it under. Only meaningful when the verdict is not `NotSecret`.
    pub class: ValueClass,
    pub reason: Reason,
}

fn secret(class: ValueClass, reason: Reason) -> Classification {
    Classification { verdict: Verdict::Secret, class, reason }
}

fn not_secret(reason: Reason) -> Classification {
    Classification { verdict: Verdict::NotSecret, class: ValueClass::UseOnly, reason }
}

/// User rules: a key-name pattern and the verdict it forces. `*` matches any run of
/// characters at the start or end, so `STRIPE_*` and `*_ID` both work; matching ignores case.
#[derive(Debug, Clone, Default)]
pub struct Overrides {
    rules: Vec<(String, Verdict)>,
}

impl Overrides {
    pub fn new() -> Overrides {
        Overrides::default()
    }

    /// Force every key matching `pattern` to `verdict`. Earlier rules win.
    pub fn add(&mut self, pattern: &str, verdict: Verdict) -> &mut Overrides {
        self.rules.push((pattern.to_ascii_lowercase(), verdict));
        self
    }

    fn lookup(&self, key: &str) -> Option<Verdict> {
        let key = key.to_ascii_lowercase();
        self.rules.iter().find(|(p, _)| glob(p, &key)).map(|(_, v)| *v)
    }
}

fn glob(pattern: &str, key: &str) -> bool {
    match (pattern.strip_prefix('*'), pattern.strip_suffix('*')) {
        (Some(_), Some(_)) if pattern.len() > 1 => key.contains(&pattern[1..pattern.len() - 1]),
        (Some(suffix), _) => key.ends_with(suffix),
        (_, Some(prefix)) => key.starts_with(prefix),
        _ => key == pattern,
    }
}

pub struct Classifier {
    patterns: PatternSet,
    overrides: Overrides,
}

impl Default for Classifier {
    fn default() -> Self {
        Classifier::new(Overrides::new())
    }
}

impl Classifier {
    pub fn new(overrides: Overrides) -> Classifier {
        Classifier { patterns: PatternSet::new(), overrides }
    }

    pub fn classify(&self, key: &str, value: &str) -> Classification {
        if let Some(verdict) = self.overrides.lookup(key) {
            return Classification { verdict, class: ValueClass::UseOnly, reason: Reason::Override };
        }
        let value = value.trim();
        if value.len() < 4 {
            return not_secret(Reason::Empty);
        }
        if is_placeholder(value) {
            return not_secret(Reason::Placeholder);
        }
        if value.contains("PRIVATE KEY-----") {
            return secret(ValueClass::Redact, Reason::PrivateKey);
        }

        // Shape first: a provider key is a secret whatever it is called.
        if let Some(reason) = self.shape_reason(value) {
            return secret(ValueClass::UseOnly, reason);
        }

        let name = normalize(key);
        if is_public_name(&name) {
            return not_secret(Reason::PublicName);
        }
        if is_plain_value(value) {
            return not_secret(Reason::PlainValue);
        }

        let entropy = shannon_entropy(value.as_bytes());
        let has_digit = value.bytes().any(|b| b.is_ascii_digit());
        if has_password_hint(&name) {
            return if value.len() >= 6 {
                secret(ValueClass::UseOnly, Reason::Password)
            } else {
                not_secret(Reason::Empty)
            };
        }
        if has_secret_hint(&name) {
            return if value.len() >= 12 && entropy >= 3.0 {
                secret(ValueClass::UseOnly, Reason::NameAndShape)
            } else if value.len() >= 8 && has_digit {
                Classification { verdict: Verdict::Uncertain, class: ValueClass::UseOnly, reason: Reason::NameAndShape }
            } else {
                not_secret(Reason::NoEvidence)
            };
        }
        let no_separators = !value.contains(['/', '.', ' ', ':']);
        if value.len() >= 32 && entropy >= 4.0 && no_separators && has_digit {
            return Classification { verdict: Verdict::Uncertain, class: ValueClass::UseOnly, reason: Reason::HighEntropy };
        }
        not_secret(Reason::NoEvidence)
    }

    /// A provider key format or a URL with a password, covering most of the value.
    fn shape_reason(&self, value: &str) -> Option<Reason> {
        self.patterns
            .scan(value.as_bytes())
            .into_iter()
            .filter(|h| !matches!(h.id, "high-entropy-near-keyword" | "private-key-block" | "stripe-publishable-key"))
            .filter(|h| (h.end - h.start) * 2 >= value.len())
            .map(|h| match h.id {
                "connection-string-password" => Reason::ConnectionString,
                id => Reason::ProviderKey(id),
            })
            .next()
            .or_else(|| {
                // A password is a small part of a database URL, so the "covers most of the
                // value" test would miss it; any hit of this kind counts.
                self.patterns
                    .scan(value.as_bytes())
                    .iter()
                    .any(|h| h.id == "connection-string-password")
                    .then_some(Reason::ConnectionString)
            })
    }
}

/// Lowercase with the separators removed, so `OPENAI_API_KEY`, `openai-api-key` and
/// `openaiApiKey` all become `openaiapikey`.
fn normalize(key: &str) -> String {
    key.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

fn is_public_name(name: &str) -> bool {
    ["public", "publishable", "certificate", "authority", "fingerprint", "checksum", "signature"].iter().any(|w| name.contains(w))
}

fn has_password_hint(name: &str) -> bool {
    ["password", "passwd", "passphrase", "pwd"].iter().any(|w| name.contains(w))
}

fn has_secret_hint(name: &str) -> bool {
    const HINTS: [&str; 8] = ["secret", "token", "apikey", "accesskey", "credential", "privatekey", "signingkey", "clientkey"];
    if HINTS.iter().any(|w| name.contains(w)) || name.ends_with("key") && !name.ends_with("monkey") {
        return true;
    }
    // `auth` but not `author`: AUTHOR="Ada" is a name, AUTHORIZATION is a credential.
    name.contains("auth") && (!name.contains("author") || name.contains("authoriz"))
}

fn is_placeholder(value: &str) -> bool {
    value.starts_with("${")
        || value.starts_with("$(")
        || value.starts_with("<") && value.ends_with(">")
        || value.starts_with("{{")
        || value.eq_ignore_ascii_case("null")
        || value.eq_ignore_ascii_case("none")
        || looks_like_placeholder(value.as_bytes())
}

/// Booleans, small numbers, filesystem paths, and URLs with no credentials in them.
fn is_plain_value(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    if matches!(lower.as_str(), "true" | "false" | "yes" | "no" | "on" | "off" | "production" | "development" | "staging" | "test") {
        return true;
    }
    if value.len() <= 9 && value.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    if value.starts_with('/') || value.starts_with("./") || value.starts_with("~/") {
        return true;
    }
    (lower.starts_with("http://") || lower.starts_with("https://")) && !value.contains('@')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c() -> Classifier {
        Classifier::default()
    }

    fn verdict(key: &str, value: &str) -> Verdict {
        c().classify(key, value).verdict
    }

    #[test]
    fn real_secrets_by_name_and_shape() {
        for (k, v) in [
            ("OPENAI_API_KEY", "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP"),
            ("STRIPE_SECRET_KEY", concat!("sk_", "live_9aF3kQ7mL2xV8nR4tY6wB1cD")),
            ("DATABASE_URL", "postgres://app:Zq7Lm2Xv9Rb4Nc8Wd1Ks6@db.internal:5432/prod"),
            ("DB_PASSWORD", "hunter2hunter2"),
            ("SESSION_SECRET", "q8Zx3Lm2Vb7NcT1yRk5Wd9Pf4Hs6Jg0A"),
            ("GITHUB_TOKEN", "ghp_aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6"),
            ("//registry.npmjs.org/:_authToken", "npm_Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP"),
            ("default.aws_secret_access_key", "wJalrXUtnFEMI/K7MDENG/bPxRfiCYzQ9v3Lm2Xk"),
        ] {
            assert_eq!(verdict(k, v), Verdict::Secret, "{k}");
        }
    }

    #[test]
    fn a_provider_key_is_a_secret_whatever_it_is_called() {
        let r = c().classify("SOME_RANDOM_NAME", "ghp_aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6");
        assert_eq!((r.verdict, r.reason), (Verdict::Secret, Reason::ProviderKey("github-token")));
        assert_eq!(c().classify("PUBLIC_KEY_NAME", "ghp_aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6").verdict, Verdict::Secret);
    }

    #[test]
    fn a_database_url_is_a_secret_because_of_its_password() {
        let r = c().classify("DATABASE_URL", "postgres://app:Zq7Lm2Xv9Rb4Nc8Wd1Ks6@db.internal:5432/prod");
        assert_eq!((r.verdict, r.reason), (Verdict::Secret, Reason::ConnectionString));
        assert_eq!(verdict("API_URL", "https://api.example.com/v1"), Verdict::NotSecret);
        assert_eq!(verdict("REDIS_URL", "redis://localhost:6379/0"), Verdict::NotSecret);
    }

    #[test]
    fn private_keys_are_redacted_not_use_only() {
        let r = c().classify("SIGNING_KEY", "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0B\n-----END PRIVATE KEY-----");
        assert_eq!((r.verdict, r.class, r.reason), (Verdict::Secret, ValueClass::Redact, Reason::PrivateKey));
    }

    #[test]
    fn ordinary_configuration_is_not_a_secret() {
        for (k, v) in [
            ("NODE_ENV", "production"),
            ("PORT", "8080"),
            ("LOG_LEVEL", "info"),
            ("DEBUG", "true"),
            ("APP_NAME", "billing-service"),
            ("DATA_DIR", "/var/lib/app"),
            ("AUTHOR", "Ada Lovelace"),
            ("REGION", "eu-west-1"),
            ("TIMEOUT_SECONDS", "30"),
            ("GIT_COMMIT_SHA", "5a3dbe85ee1541d6940c339f3d48d02c72e185c4"),
        ] {
            assert_eq!(verdict(k, v), Verdict::NotSecret, "{k}={v}");
        }
    }

    #[test]
    fn placeholders_and_empty_values_are_not_secrets() {
        for (k, v) in [
            ("API_KEY", ""),
            ("API_KEY", "your_api_key_here"),
            ("API_TOKEN", "${API_TOKEN}"),
            ("DB_PASSWORD", "<password>"),
            ("SECRET_KEY", "changeme"),
            ("TOKEN", "xxxxxxxxxxxxxxxx"),
            ("PASSWORD", "{{ vault.password }}"),
        ] {
            assert_eq!(verdict(k, v), Verdict::NotSecret, "{k}={v:?}");
        }
    }

    #[test]
    fn public_names_are_ruled_out_unless_the_value_is_a_provider_key() {
        assert_eq!(verdict("STRIPE_PUBLISHABLE_KEY", "pk_live_aB3dE6gH9jK2mN5pQ8sT1vW4"), Verdict::NotSecret, "a publishable key is public by definition");
        assert_eq!(verdict("PUBLIC_KEY", "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEq7"), Verdict::NotSecret);
        assert_eq!(verdict("certificate-authority-data", "LS0tLS1CRUdJTiBDRVJUSUZJQ0FURS0tLS0tCk1JSUM"), Verdict::NotSecret);
    }

    #[test]
    fn a_random_value_under_a_meaningless_name_is_uncertain_not_ignored() {
        let r = c().classify("BLOB", "q8Zx3Lm2Vb7NcT1yRk5Wd9Pf4Hs6Jg0AaZx81KqL0aV3mN7p");
        assert_eq!((r.verdict, r.reason), (Verdict::Uncertain, Reason::HighEntropy));
    }

    #[test]
    fn user_rules_win_and_support_wildcards() {
        let mut o = Overrides::new();
        o.add("SENTRY_DSN", Verdict::Secret).add("*_ID", Verdict::NotSecret).add("INTERNAL_*", Verdict::Secret);
        let c = Classifier::new(o);
        assert_eq!(c.classify("sentry_dsn", "https://abc@o1.ingest.sentry.io/1").reason, Reason::Override);
        assert_eq!(c.classify("sentry_dsn", "https://abc@o1.ingest.sentry.io/1").verdict, Verdict::Secret);
        assert_eq!(c.classify("CLIENT_SECRET_ID", "q8Zx3Lm2Vb7NcT1yRk5Wd9Pf").verdict, Verdict::NotSecret, "*_ID beats the name hint");
        assert_eq!(c.classify("INTERNAL_FLAG", "on").verdict, Verdict::Secret, "even a short value, when the user says so");
        assert_eq!(c.classify("OTHER", "plain").verdict, Verdict::NotSecret);
    }

    #[test]
    fn name_matching_ignores_case_and_separators() {
        for k in ["openai_api_key", "OPENAI-API-KEY", "openaiApiKey", "OpenAI.Api.Key"] {
            assert_eq!(verdict(k, "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP"), Verdict::Secret, "{k}");
        }
        assert_eq!(verdict("monkey", "bananabananabananaaaa1"), Verdict::NotSecret);
    }

    #[test]
    fn every_reason_reads_as_a_sentence() {
        let r = c().classify("DB_PASSWORD", "hunter2hunter2").reason;
        assert_eq!(r.to_string(), "a password-like name with a real-looking value");
    }
}
