//! Parsers for the credential files Veilbridge reads. Each turns a file's text into
//! `(key, value)` entries and nothing more: whether a value is a secret is decided
//! afterwards by [`crate::classify`]. Parsers are forgiving. A malformed line is
//! skipped, never an error, because a half-readable credential file is still worth
//! reading.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

/// Stop after this many entries from one file, so a huge state file cannot flood memory.
pub const MAX_ENTRIES: usize = 50_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub value: String,
    /// 1-based line, or 0 for formats that have no meaningful line (JSON).
    pub line: usize,
}

fn entry(key: impl Into<String>, value: impl Into<String>, line: usize) -> Entry {
    Entry { key: key.into(), value: value.into(), line }
}

/// `KEY=value` files: `.env`, `.env.local`, and similar.
///
/// Understands `export`, single and double quotes, `\n \t \" \\` escapes in double
/// quotes, double-quoted values that span lines, and ` # comment` after an unquoted value.
pub fn parse_dotenv(text: &str) -> Vec<Entry> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() && out.len() < MAX_ENTRIES {
        let raw = lines[i].trim();
        let line_no = i + 1;
        i += 1;
        if raw.is_empty() || raw.starts_with('#') {
            continue;
        }
        let raw = raw.strip_prefix("export ").map(str::trim_start).unwrap_or(raw);
        let Some((key, rest)) = raw.split_once('=') else { continue };
        let key = key.trim();
        if !is_env_key(key) {
            continue;
        }
        let rest = rest.trim_start();
        let value = if let Some(body) = rest.strip_prefix('"') {
            // Double-quoted: may continue on following lines until the closing quote.
            let mut buf = String::new();
            let mut current = body.to_string();
            loop {
                if let Some((value, _)) = take_until_unescaped_quote(&current) {
                    buf.push_str(&value);
                    break;
                }
                buf.push_str(&unescape(&current));
                buf.push('\n');
                if i >= lines.len() {
                    break;
                }
                current = lines[i].to_string();
                i += 1;
            }
            buf
        } else if let Some(body) = rest.strip_prefix('\'') {
            body.split_once('\'').map_or(body, |(v, _)| v).to_string()
        } else {
            // Unquoted: the value ends at ` #`.
            let end = rest.find(" #").unwrap_or(rest.len());
            rest[..end].trim_end().to_string()
        };
        out.push(entry(key, value, line_no));
    }
    out
}

fn is_env_key(k: &str) -> bool {
    let mut chars = k.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// The text up to the first unescaped `"`, unescaped, and what follows it.
fn take_until_unescaped_quote(s: &str) -> Option<(String, &str)> {
    let mut escaped = false;
    for (idx, c) in s.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return Some((unescape(&s[..idx]), &s[idx + 1..])),
            _ => escaped = false,
        }
    }
    None
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// INI files: `.pypirc`, `~/.aws/credentials`. Keys are reported as `section.key`.
/// Accepts `key = value` and `key: value`, and `#` or `;` comment lines.
pub fn parse_ini(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut section = String::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_string();
            continue;
        }
        let split = line.find('=').or_else(|| line.find(':'));
        let Some(at) = split else { continue };
        let key = line[..at].trim();
        let value = strip_quotes(line[at + 1..].trim());
        if key.is_empty() {
            continue;
        }
        let key = if section.is_empty() { key.to_string() } else { format!("{section}.{key}") };
        out.push(entry(key, value, idx + 1));
        if out.len() >= MAX_ENTRIES {
            break;
        }
    }
    out
}

/// `.npmrc`: `key=value` lines whose keys may contain colons and slashes, such as
/// `//registry.npmjs.org/:_authToken=...`.
pub fn parse_npmrc(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        out.push(entry(key.trim(), strip_quotes(value.trim()), idx + 1));
        if out.len() >= MAX_ENTRIES {
            break;
        }
    }
    out
}

/// `~/.git-credentials`: one URL per line, `https://user:password@host`. Each is
/// reported as `user@host` with the password as the value.
pub fn parse_git_credentials(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        let Some((_, rest)) = line.split_once("://") else { continue };
        let Some((userinfo, host)) = rest.split_once('@') else { continue };
        let Some((user, password)) = userinfo.split_once(':') else { continue };
        let host = host.split('/').next().unwrap_or(host);
        out.push(entry(format!("{user}@{host}"), percent_decode(password), idx + 1));
    }
    out
}

/// `~/.docker/config.json`: the `auth` blob (base64 of `user:password`), the password
/// inside it, and any identity or registry token.
pub fn parse_docker_config(text: &str) -> Vec<Entry> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else { return Vec::new() };
    let mut out = Vec::new();
    let Some(auths) = json.get("auths").and_then(|a| a.as_object()) else { return out };
    for (host, cfg) in auths {
        if let Some(auth) = cfg.get("auth").and_then(|v| v.as_str()) {
            out.push(entry(format!("auths.{host}.auth"), auth, 0));
            if let Some(decoded) = STANDARD.decode(auth).ok().and_then(|b| String::from_utf8(b).ok())
                && let Some((_, password)) = decoded.split_once(':')
            {
                out.push(entry(format!("auths.{host}.password"), password, 0));
            }
        }
        for field in ["identitytoken", "registrytoken"] {
            if let Some(v) = cfg.get(field).and_then(|v| v.as_str()) {
                out.push(entry(format!("auths.{host}.{field}"), v, 0));
            }
        }
    }
    out
}

/// `~/.kube/config`: every `key: value` scalar line. The YAML is not parsed in full;
/// that is enough for the keys that matter (`token`, `password`, `client-key-data`).
pub fn parse_kubeconfig(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim().trim_start_matches("- ");
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else { continue };
        let value = strip_quotes(value.trim());
        if value.is_empty() || key.contains(' ') {
            continue;
        }
        out.push(entry(key.trim(), value, idx + 1));
        if out.len() >= MAX_ENTRIES {
            break;
        }
    }
    out
}

/// Terraform variable files: `name = "value"` lines.
pub fn parse_tfvars(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) {
            continue;
        }
        let value = value.trim();
        // A block or list opening (`tags = {`, `zones = [`) or a heredoc is not a scalar.
        if value.starts_with('{') || value.starts_with('[') || value.starts_with("<<") {
            continue;
        }
        out.push(entry(key, strip_quotes(value.trim_end_matches(',')), idx + 1));
        if out.len() >= MAX_ENTRIES {
            break;
        }
    }
    out
}

/// Terraform state: every string in the JSON, keyed by its path (`resources.0.instances.0.attributes.password`).
pub fn parse_tfstate(text: &str) -> Vec<Entry> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else { return Vec::new() };
    let mut out = Vec::new();
    walk_json(&json, String::new(), &mut out);
    out
}

fn walk_json(v: &serde_json::Value, path: String, out: &mut Vec<Entry>) {
    if out.len() >= MAX_ENTRIES {
        return;
    }
    match v {
        serde_json::Value::String(s) => out.push(entry(path, s.clone(), 0)),
        serde_json::Value::Object(map) => {
            for (k, child) in map {
                let next = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
                walk_json(child, next, out);
            }
        }
        serde_json::Value::Array(items) => {
            for (i, child) in items.iter().enumerate() {
                walk_json(child, format!("{path}.{i}"), out);
            }
        }
        _ => {}
    }
}

fn strip_quotes(s: &str) -> String {
    let s = s.trim();
    for q in ['"', '\''] {
        if let Some(inner) = s.strip_prefix(q).and_then(|r| r.strip_suffix(q)) {
            return inner.to_string();
        }
    }
    s.to_string()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        // `get` returns None instead of panicking when the slice would split a multi-byte character.
        if bytes[i] == b'%'
            && let Some(hex) = s.get(i + 1..i + 3)
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(e: &[Entry]) -> Vec<(&str, &str)> {
        e.iter().map(|e| (e.key.as_str(), e.value.as_str())).collect()
    }

    #[test]
    fn dotenv_basics_quotes_comments_and_export() {
        let text = "# comment\nAPP_ENV=production\nexport API_KEY=abc123  # trailing\nQUOTED=\"a b\\nc\"\nSINGLE='raw $value'\nEMPTY=\n\nbad line\n1BAD=x\n";
        assert_eq!(
            pairs(&parse_dotenv(text)),
            vec![("APP_ENV", "production"), ("API_KEY", "abc123"), ("QUOTED", "a b\nc"), ("SINGLE", "raw $value"), ("EMPTY", "")]
        );
        assert_eq!(parse_dotenv(text)[1].line, 3);
    }

    #[test]
    fn dotenv_multiline_values_and_escaped_quotes() {
        let text = "PRIVATE_KEY=\"-----BEGIN KEY-----\nMIIEvQ\n-----END KEY-----\"\nAFTER=1\nSAYS=\"he said \\\"hi\\\"\"\n";
        let e = parse_dotenv(text);
        assert_eq!(e[0].value, "-----BEGIN KEY-----\nMIIEvQ\n-----END KEY-----");
        assert_eq!((e[1].key.as_str(), e[1].value.as_str()), ("AFTER", "1"));
        assert_eq!(e[2].value, "he said \"hi\"");
    }

    #[test]
    fn dotenv_keeps_a_hash_inside_a_value() {
        assert_eq!(pairs(&parse_dotenv("PASS=abc#def\nURL=http://x/#frag y")), vec![("PASS", "abc#def"), ("URL", "http://x/#frag y")]);
    }

    #[test]
    fn ini_sections_and_both_separators() {
        let text = "[default]\naws_access_key_id = AKIAEXAMPLE\naws_secret_access_key=wJalr/K7MDENG\n; note\n[pypi]\nusername: __token__\npassword: pypi-AgEI\n";
        assert_eq!(
            pairs(&parse_ini(text)),
            vec![("default.aws_access_key_id", "AKIAEXAMPLE"), ("default.aws_secret_access_key", "wJalr/K7MDENG"), ("pypi.username", "__token__"), ("pypi.password", "pypi-AgEI")]
        );
    }

    #[test]
    fn npmrc_keys_keep_their_colons() {
        let text = "registry=https://registry.npmjs.org/\n//registry.npmjs.org/:_authToken=npm_abcdef\n; c\n//npm.pkg.github.com/:_authToken=\"${GH_TOKEN}\"\n";
        assert_eq!(
            pairs(&parse_npmrc(text)),
            vec![("registry", "https://registry.npmjs.org/"), ("//registry.npmjs.org/:_authToken", "npm_abcdef"), ("//npm.pkg.github.com/:_authToken", "${GH_TOKEN}")]
        );
    }

    #[test]
    fn git_credentials_report_user_at_host_with_the_password() {
        let text = "https://octocat:ghp_abc%2Fdef@github.com\nhttps://onlyuser@example.com\nnot a url\nhttps://bob:pw@gitlab.com/group/repo\n";
        assert_eq!(pairs(&parse_git_credentials(text)), vec![("octocat@github.com", "ghp_abc/def"), ("bob@gitlab.com", "pw")]);
    }

    #[test]
    fn docker_config_yields_the_blob_the_password_and_tokens() {
        let auth = STANDARD.encode("alice:s3cretPass");
        let json = format!(r#"{{"auths":{{"ghcr.io":{{"auth":"{auth}"}},"reg.example.com":{{"identitytoken":"idtok123"}}}},"credsStore":"desktop"}}"#);
        let e = parse_docker_config(&json);
        assert!(pairs(&e).contains(&("auths.ghcr.io.auth", auth.as_str())));
        assert!(pairs(&e).contains(&("auths.ghcr.io.password", "s3cretPass")));
        assert!(pairs(&e).contains(&("auths.reg.example.com.identitytoken", "idtok123")));
        assert!(parse_docker_config("not json").is_empty());
    }

    #[test]
    fn kubeconfig_scalars() {
        let text = "users:\n- name: dev\n  user:\n    token: eyJhbGciOi\n    client-key-data: LS0tLS1CRUdJTg==\n# c\nclusters:\n- cluster:\n    server: https://k8s.example.com\n";
        let e = parse_kubeconfig(text);
        assert!(pairs(&e).contains(&("token", "eyJhbGciOi")));
        assert!(pairs(&e).contains(&("client-key-data", "LS0tLS1CRUdJTg==")));
        assert!(pairs(&e).contains(&("server", "https://k8s.example.com")), "{e:?}");
    }

    #[test]
    fn terraform_vars_and_state() {
        assert_eq!(
            pairs(&parse_tfvars("# c\ndb_password = \"hunter2hunter2\"\nregion = \"eu-west-1\"\ntags = {\n")),
            vec![("db_password", "hunter2hunter2"), ("region", "eu-west-1")]
        );
        let state = r#"{"resources":[{"instances":[{"attributes":{"password":"pw-from-state","id":"i-1","port":5432}}]}]}"#;
        let e = parse_tfstate(state);
        assert!(pairs(&e).contains(&("resources.0.instances.0.attributes.password", "pw-from-state")));
        assert!(!pairs(&e).iter().any(|(_, v)| *v == "5432"), "numbers are not strings");
    }

    #[test]
    fn percent_decoding_does_not_split_multibyte_characters() {
        let e = parse_git_credentials("https://u:%aé@h\nhttps://u2:50%@h\nhttps://u3:%\u{1F600}x@h\n");
        assert_eq!(e.len(), 3, "{e:?}");
        assert_eq!(e[0].value, "%aé");
        assert_eq!(e[1].value, "50%");
    }

    #[test]
    fn garbage_never_panics() {
        for junk in ["", "\0\0\0", "=====", "[[[", "\"unterminated", "k=\"never closed\nmore", "%%%%", "{{{{"] {
            let _ = (parse_dotenv(junk), parse_ini(junk), parse_npmrc(junk), parse_git_credentials(junk), parse_docker_config(junk), parse_kubeconfig(junk), parse_tfvars(junk), parse_tfstate(junk));
        }
    }
}
