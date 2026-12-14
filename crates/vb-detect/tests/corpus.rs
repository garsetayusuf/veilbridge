//! A large corpus, so that a recall number means something: 10,000 secrets that the engine
//! holds, each hidden in every encoding the harness knows (about 100,000 variants), and 10,000
//! provider keys in 25 documented shapes that it has never seen. Everything is generated fresh
//! on every run from the operating system's random source.

use vb_canary::encode::{Encoding as CanaryEncoding, needles};
use vb_canary::{Canary, Placement};
use vb_detect::{DetectionKind, Engine, KnownSecrets};

/// The corpus a normal `cargo test` runs. The full ten thousand takes about two minutes in a debug
/// build and about ten seconds in a release build: run it with
/// `cargo test --release -p vb-detect --test corpus -- --ignored`.
const QUICK: usize = 1_000;
const FULL: usize = 10_000;

#[test]
fn a_thousand_registered_secrets_are_found_in_every_encoding_and_nothing_else_is() {
    known_corpus(QUICK);
}

#[test]
#[ignore = "ten thousand secrets: run in release mode"]
fn ten_thousand_registered_secrets_are_found_in_every_encoding_and_nothing_else_is() {
    known_corpus(FULL);
}

fn known_corpus(n: usize) {
    let started = std::time::Instant::now();
    let canaries: Vec<Canary> = (0..n).map(|i| Canary::generate(Placement::ALL[i % Placement::ALL.len()])).collect();
    let mut known = KnownSecrets::new();
    for (i, c) in canaries.iter().enumerate() {
        known.add(&format!("S{i}"), "corpus", &c.value).expect("long enough");
    }
    let engine = Engine::new(known);
    let indexed = started.elapsed();

    let (mut checked, mut missed) = (0usize, Vec::new());
    for c in &canaries {
        for n in needles(c) {
            // The same rule as the canary cross-check: a truncated key has no tag to strip when the format has no separator.
            if n.encoding == CanaryEncoding::Prefix12 && !c.placement.prefix().ends_with(['-', '_']) {
                continue;
            }
            let lead = b"line one\nvalue: ";
            let text = [lead.as_slice(), &n.bytes, b"\nline three\n"].concat();
            let (start, end) = (lead.len(), lead.len() + n.bytes.len());
            let found = engine.scan(&text).iter().any(|d| matches!(d.kind, DetectionKind::Known { .. }) && d.start <= start && end <= d.end);
            checked += 1;
            if !found && missed.len() < 5 {
                missed.push(format!("{:?} of {}", n.encoding, c.placement.as_str()));
            }
        }
    }
    eprintln!("indexed {n} secrets in {indexed:?}; checked {checked} variants in {:?}", started.elapsed());
    assert!(checked >= n * 8, "only {checked} variants");
    assert!(missed.is_empty(), "missed variants: {missed:?}");

    // Ordinary text that is not any of them: no known-value hit.
    let mut false_hits = 0;
    for i in 0..n {
        let line = format!("let value_{i} = compute({}, \"{}\"); // build {}\n", i * 7, "x".repeat(i % 40), i);
        if engine.scan(line.as_bytes()).iter().any(|d| matches!(d.kind, DetectionKind::Known { .. })) {
            false_hits += 1;
        }
    }
    assert_eq!(false_hits, 0);
}

// ---- provider keys the engine has never been told about ----

fn random_bytes(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).expect("OS random source");
    buf
}

/// A random string of `len` characters from `alphabet`, without modulo bias.
fn random_from(alphabet: &[u8], len: usize) -> String {
    let limit = 256 - (256 % alphabet.len());
    let mut out = String::with_capacity(len);
    while out.len() < len {
        for b in random_bytes(len * 2) {
            if (b as usize) < limit {
                out.push(alphabet[b as usize % alphabet.len()] as char);
                if out.len() == len {
                    break;
                }
            }
        }
    }
    out
}

const UPPER_DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const ALNUM: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const URLSAFE: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_-";
const DIGITS: &[u8] = b"0123456789";
const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/// What a password in a connection string may be made of without being escaped.
const PASSWORD: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_.~";

/// A shape: its name and a generator of (text containing the secret, the part that must be covered).
type Shape = (&'static str, Box<dyn Fn() -> (String, String)>);

fn whole(f: impl Fn() -> String + 'static) -> Box<dyn Fn() -> (String, String)> {
    Box::new(move || {
        let k = f();
        (k.clone(), k)
    })
}

fn password_url(scheme: &'static str, user: &'static str, host: &'static str, tail: &'static str) -> Box<dyn Fn() -> (String, String)> {
    Box::new(move || {
        // A digit and a letter, so the password is a plausible one.
        let pw = format!("{}{}", random_from(PASSWORD, 18), random_from(DIGITS, 2));
        (format!("{scheme}://{user}:{pw}@{host}{tail}"), pw)
    })
}

fn private_key(label: &'static str) -> Box<dyn Fn() -> (String, String)> {
    Box::new(move || {
        let body: Vec<String> = (0..24).map(|_| random_from(B64, 64)).collect();
        let block = format!("-----BEGIN {label}-----\n{}\n-----END {label}-----", body.join("\n"));
        (block.clone(), block)
    })
}

fn shapes() -> Vec<Shape> {
    vec![
        ("aws access key id", whole(|| format!("AKIA{}", random_from(UPPER_DIGITS, 16)))),
        ("aws temporary key id", whole(|| format!("ASIA{}", random_from(UPPER_DIGITS, 16)))),
        ("github personal token", whole(|| format!("ghp_{}", random_from(ALNUM, 36)))),
        ("github oauth token", whole(|| format!("gho_{}", random_from(ALNUM, 36)))),
        ("github user token", whole(|| format!("ghu_{}", random_from(ALNUM, 36)))),
        ("github server token", whole(|| format!("ghs_{}", random_from(ALNUM, 36)))),
        ("github refresh token", whole(|| format!("ghr_{}", random_from(ALNUM, 36)))),
        ("github fine-grained token", whole(|| format!("github_pat_{}_{}", random_from(ALNUM, 22), random_from(ALNUM, 59)))),
        ("slack bot token", whole(|| format!("xoxb-{}-{}-{}", random_from(DIGITS, 12), random_from(DIGITS, 13), random_from(ALNUM, 24)))),
        ("slack user token", whole(|| format!("xoxp-{}-{}-{}-{}", random_from(DIGITS, 12), random_from(DIGITS, 12), random_from(DIGITS, 13), random_from(ALNUM, 32)))),
        ("slack app token", whole(|| format!("xoxa-2-{}-{}", random_from(DIGITS, 12), random_from(ALNUM, 32)))),
        ("stripe live secret", whole(|| format!("sk_live_{}", random_from(ALNUM, 24)))),
        ("stripe test secret", whole(|| format!("sk_test_{}", random_from(ALNUM, 24)))),
        ("stripe restricted", whole(|| format!("rk_live_{}", random_from(ALNUM, 24)))),
        ("stripe publishable", whole(|| format!("pk_live_{}", random_from(ALNUM, 24)))),
        ("anthropic key", whole(|| format!("sk-ant-api03-{}AA", random_from(URLSAFE, 93)))),
        ("anthropic admin key", whole(|| format!("sk-ant-admin01-{}", random_from(URLSAFE, 80)))),
        ("openai project key", whole(|| format!("sk-proj-{}", random_from(URLSAFE, 48)))),
        ("openai service key", whole(|| format!("sk-svcacct-{}", random_from(URLSAFE, 60)))),
        ("openai admin key", whole(|| format!("sk-admin-{}", random_from(URLSAFE, 48)))),
        ("google api key", whole(|| format!("AIza{}", random_from(URLSAFE, 35)))),
        ("jwt", whole(|| format!("eyJ{}.eyJ{}.{}", random_from(URLSAFE, 30), random_from(URLSAFE, 40), random_from(URLSAFE, 43)))),
        ("rsa private key", private_key("RSA PRIVATE KEY")),
        ("pkcs8 private key", private_key("PRIVATE KEY")),
        ("postgres password", password_url("postgres", "app", "db.internal:5432", "/prod")),
        ("mongodb password", password_url("mongodb+srv", "svc", "cluster0.example.net", "/app")),
        ("redis password", password_url("redis", "default", "cache.internal:6379", "/0")),
        ("mysql password", password_url("mysql", "root", "10.0.0.5:3306", "/shop")),
    ]
}

const TEMPLATES: [&str; 6] = ["{}", "token = {}\n", "export API_KEY=\"{}\"", "Authorization: Bearer {}\r\n", "curl -H 'x-api-key: {}' https://example.com", "{\"key\": \"{}\", \"id\": 7}"];

fn provider_corpus(per_shape: usize, floor: f64) {
    let engine = Engine::default();
    let all = shapes();
    let mut misses = Vec::new();
    let mut total = 0usize;
    for (name, make) in &all {
        let mut missed = 0usize;
        for i in 0..per_shape {
            let (text_part, secret) = make();
            // A key block spans lines and is never inside a one-line template.
            let template = if secret.contains('\n') { "{}" } else { TEMPLATES[i % TEMPLATES.len()] };
            let text = template.replace("{}", &text_part);
            let at = text.find(secret.as_str()).expect("the secret is in the text");
            let covered = engine.scan(text.as_bytes()).iter().any(|d| d.start <= at && at + secret.len() <= d.end + 1);
            total += 1;
            if !covered {
                missed += 1;
                if missed == 1 {
                    misses.push(format!("{name}: {:?}", &text[..text.len().min(80)]));
                }
            }
        }
        let rate = 1.0 - missed as f64 / per_shape as f64;
        eprintln!("{name:<26} recall {:>6.2}% ({missed} of {per_shape} missed)", rate * 100.0);
        assert!(rate >= floor, "{name}: recall {:.2}% is under {:.0}%; first miss {:?}", rate * 100.0, floor * 100.0, misses.last());
    }
    eprintln!("{} shapes, {total} keys", all.len());
}

#[test]
fn unknown_provider_keys_in_many_shapes_are_all_found() {
    provider_corpus(40, 0.99);
}

#[test]
#[ignore = "ten thousand keys: run in release mode"]
fn ten_thousand_unknown_provider_keys_are_all_found() {
    provider_corpus(360, 0.99);
}
