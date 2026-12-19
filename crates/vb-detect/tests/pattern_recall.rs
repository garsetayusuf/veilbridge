//! Recall on unknown provider keys of at least 95%. Keys are generated in
//! each provider's documented shape, with fresh random bodies, placed in realistic
//! surroundings, and must be detected without having been registered.

use vb_detect::{DetectionKind, Engine};

const TRIALS: usize = 400;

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
const HEX_LOWER: &[u8] = b"0123456789abcdef";

/// A provider key format: its name and a generator of fresh keys in that shape.
type KeyFormat = (&'static str, Box<dyn Fn() -> String>);

fn formats() -> Vec<KeyFormat> {
    vec![
        ("aws access key id", Box::new(|| format!("AKIA{}", random_from(UPPER_DIGITS, 16)))),
        ("github token", Box::new(|| format!("ghp_{}", random_from(ALNUM, 36)))),
        ("slack token", Box::new(|| format!("xoxb-{}-{}-{}", random_from(DIGITS, 12), random_from(DIGITS, 13), random_from(ALNUM, 24)))),
        ("stripe key", Box::new(|| format!("sk_live_{}", random_from(ALNUM, 24)))),
        ("anthropic key", Box::new(|| format!("sk-ant-api03-{}AA", random_from(URLSAFE, 93)))),
        ("openai project key", Box::new(|| format!("sk-proj-{}", random_from(URLSAFE, 48)))),
        ("google api key", Box::new(|| format!("AIza{}", random_from(URLSAFE, 35)))),
        ("jwt", Box::new(|| format!("eyJ{}.eyJ{}.{}", random_from(URLSAFE, 30), random_from(URLSAFE, 40), random_from(URLSAFE, 43)))),
        ("gitlab token", Box::new(|| format!("glpat-{}", random_from(URLSAFE, 24)))),
        ("npm token", Box::new(|| format!("npm_{}", random_from(ALNUM, 36)))),
        ("pypi token", Box::new(|| format!("pypi-{}", random_from(URLSAFE, 60)))),
        ("huggingface token", Box::new(|| format!("hf_{}", random_from(ALNUM, 34)))),
        ("sendgrid key", Box::new(|| format!("SG.{}.{}", random_from(URLSAFE, 22), random_from(URLSAFE, 43)))),
        ("slack webhook url", Box::new(|| format!("https://hooks.slack.com/services/T{}/B{}/{}", random_from(UPPER_DIGITS, 10), random_from(UPPER_DIGITS, 10), random_from(ALNUM, 24)))),
        ("databricks token", Box::new(|| format!("dapi{}", random_from(HEX_LOWER, 32)))),
    ]
}

#[test]
fn unknown_provider_keys_are_detected_at_95_percent_or_more() {
    let engine = Engine::default();
    let mut failures = Vec::new();
    for (name, make) in formats() {
        let mut missed = 0;
        for _ in 0..TRIALS {
            let key = make();
            for template in ["{}", "token = {}\n", "export API_KEY=\"{}\"", "Authorization: Bearer {}\r\n", "curl -H 'x-api-key: {}' https://example.com"] {
                let text = template.replace("{}", &key);
                let found = engine.scan(text.as_bytes()).iter().any(|d| {
                    let s = &text[d.start..d.end];
                    !matches!(d.kind, DetectionKind::Known { .. }) && key.contains(s) && s.len() >= key.len() - 1 || s == key
                });
                if !found {
                    missed += 1;
                    if missed == 1 {
                        failures.push(format!("{name}: first miss: {text:?}"));
                    }
                }
            }
        }
        let total = TRIALS * 5;
        let rate = 1.0 - missed as f64 / total as f64;
        eprintln!("{name:<22} recall {:.2}% ({missed} of {total} missed)", rate * 100.0);
        assert!(rate >= 0.95, "{name}: recall {:.2}% is under 95%; {:?}", rate * 100.0, failures.last());
    }
}

#[test]
fn compiling_the_pattern_set_is_cheap() {
    let t = std::time::Instant::now();
    for _ in 0..5 {
        std::hint::black_box(vb_detect::PatternSet::new());
    }
    let each = t.elapsed() / 5;
    // Strict in a release build; generous in a debug build, which is several times slower
    // and shares the machine with other tests running in parallel.
    let limit = if cfg!(debug_assertions) { 3000 } else { 250 };
    assert!(each < std::time::Duration::from_millis(limit), "PatternSet::new takes {each:?}");
}
