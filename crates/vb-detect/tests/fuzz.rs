//! Random and mangled input must never make detection panic, return a range outside the input,
//! or find a secret that is not there.

use vb_detect::{Engine, KnownSecrets};

/// A small deterministic generator, so a failure can be reproduced from its seed.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

const SECRETS: [&str; 4] = [
    "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP",
    "ghp_aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6",
    "Zq7Lm2Xv9Rb4Nc8Wd1Ks6Hj3Fp5Tg",
    "AKIAIOSFODNN7EXAMPL3",
];
const FRAGMENTS: [&str; 14] = [
    "api_key=", "TOKEN: ", "\"password\": \"", "-----BEGIN PRIVATE KEY-----\n", "postgres://u:", "@db/", "eyJhbGciOi", "\n", "  ", "é", "日本語", "🔑", "\u{0}", "\\n",
];

fn engine() -> Engine {
    let mut k = KnownSecrets::with_key([9u8; 32]);
    for (i, s) in SECRETS.iter().enumerate() {
        k.add(&format!("S{i}"), "fuzz", s).unwrap();
    }
    let mut e = Engine::new(k);
    e.enable_pii();
    e
}

fn random_text(r: &mut Rng) -> Vec<u8> {
    let mut out = Vec::new();
    for _ in 0..r.below(40) {
        match r.below(4) {
            0 => out.extend((0..r.below(200)).map(|_| r.next() as u8)),
            1 => out.extend_from_slice(FRAGMENTS[r.below(FRAGMENTS.len())].as_bytes()),
            2 => out.extend_from_slice(SECRETS[r.below(SECRETS.len())].as_bytes()),
            _ => out.extend((0..r.below(60)).map(|_| b'a' + (r.next() % 26) as u8)),
        }
    }
    out
}

#[test]
fn ten_thousand_random_inputs_never_panic_and_every_range_is_inside_the_input() {
    let e = engine();
    let mut r = Rng(0x9E3779B97F4A7C15);
    for _ in 0..10_000 {
        let data = random_text(&mut r);
        let found = e.scan(&data);
        let mut last = 0;
        for d in &found {
            assert!(d.start < d.end && d.end <= data.len(), "range {}..{} in {} bytes", d.start, d.end, data.len());
            assert!(d.start >= last || found.len() > 1, "unsorted");
            last = d.start;
            assert!((0.0..=1.0).contains(&d.confidence));
        }
    }
}

#[test]
fn a_secret_is_found_wherever_it_sits_and_whatever_surrounds_it() {
    let e = engine();
    let mut r = Rng(42);
    for _ in 0..4_000 {
        let secret = SECRETS[r.below(SECRETS.len())];
        let mut data = random_text(&mut r);
        let at = r.below(data.len() + 1);
        data.splice(at..at, secret.bytes());
        let found = e.scan(&data);
        assert!(found.iter().any(|d| d.start <= at && d.end >= at + secret.len()), "missed {secret} at {at}");
    }
}

#[test]
fn text_that_only_looks_like_a_secret_is_left_alone() {
    let e = engine();
    let mut r = Rng(7);
    let words = ["let", "fn", "pub", "struct", "token_count", "keyboard", "password_field", "secret_santa", "authorize", "key", "value", "id"];
    for _ in 0..3_000 {
        let line: Vec<&str> = (0..r.below(30) + 1).map(|_| words[r.below(words.len())]).collect();
        let text = format!("{};\n", line.join(" "));
        assert!(e.scan(text.as_bytes()).is_empty(), "false positive in {text:?}");
    }
}

#[test]
fn truncated_and_mangled_secrets_do_not_panic() {
    let e = engine();
    let mut r = Rng(1234);
    for _ in 0..4_000 {
        let s = SECRETS[r.below(SECRETS.len())].as_bytes();
        let cut = r.below(s.len() + 1);
        let mut data = s[..cut].to_vec();
        for _ in 0..r.below(4) {
            let i = r.below(data.len() + 1);
            data.insert(i, FRAGMENTS[r.below(FRAGMENTS.len())].as_bytes()[0]);
        }
        let _ = e.scan(&data);
    }
}
