//! Throughput of the vault's hot paths, on a file-backed vault in the temp directory.
//!
//! Usage: cargo run --release -p vb-vault --example vault_bench

use std::time::Instant;

use vb_vault::{Keys, TokenId, ValueClass, Vault};

const N: usize = 5_000;

fn main() {
    let dir = std::env::temp_dir().join(format!("vb-vault-bench-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let vault = Vault::open(&dir.join("vault.db"), Keys::new(1, [3u8; 32])).unwrap();
    let values: Vec<String> = (0..N).map(|i| format!("postgres://app:Zq7Lm2Xv9Rb4Nc8W{i:06}@db.internal:5432/prod")).collect();

    let t = Instant::now();
    let tokens: Vec<TokenId> =
        values.iter().map(|v| vault.tokenize("proj", "repo", "database_url", v, ValueClass::UseOnly).unwrap()).collect();
    report("tokenize, new value", N, t.elapsed());

    let t = Instant::now();
    for v in &values {
        vault.tokenize("proj", "repo", "database_url", v, ValueClass::UseOnly).unwrap();
    }
    report("tokenize, existing value", N, t.elapsed());

    let t = Instant::now();
    for tok in &tokens {
        vault.alias("session-1", tok).unwrap();
    }
    report("alias, new in session", N, t.elapsed());

    let t = Instant::now();
    for tok in &tokens {
        vault.alias("session-1", tok).unwrap();
    }
    report("alias, existing in session", N, t.elapsed());

    let t = Instant::now();
    let mut bytes = 0;
    for i in 1..=N {
        bytes += vault.resolve_alias("session-1", "proj", &format!("<S{i}>")).unwrap().value().len();
    }
    std::hint::black_box(bytes);
    report("resolve alias", N, t.elapsed());

    let _ = std::fs::remove_dir_all(&dir);
}

fn report(name: &str, n: usize, elapsed: std::time::Duration) {
    let per = elapsed.as_secs_f64() * 1e6 / n as f64;
    println!("{name:<28} {per:>8.1} us each  {:>9.0} per second", 1e6 / per);
}
