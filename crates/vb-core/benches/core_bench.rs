//! The daemon's hot paths, timed: sanitize over many strings (the gateway's
//! per-request batch) and broker alias substitution.
//!
//! Usage: cargo bench -p vb-core --bench core_bench

use std::time::Instant;

use vb_core::Core;
use vb_ipc::Body;

fn core_with(n: usize) -> (tempfile::TempDir, Core) {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::open(dir.path()).unwrap();
    for i in 0..n {
        let value = format!("sk-proj-{:040}", i);
        let out = core.handle(Body::SecretAdd { name: format!("KEY_{i}"), value, class: "use_only".into() });
        assert!(matches!(out, vb_ipc::Outcome::Ok { .. }));
    }
    (dir, core)
}

fn p(lines: &[f64]) -> (f64, f64) {
    let mut v = lines.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    (v[v.len() / 2], v[v.len() * 99 / 100])
}

fn main() {
    let (_dir, mut core) = core_with(200);
    let key = (0..200).map(|i| format!("sk-proj-{:040}", i)).collect::<Vec<_>>();

    // The cost per request as the number of secrets grows.
    for n in [1usize, 10, 60] {
        let mut text = String::new();
        for i in 0..n {
            text.push_str(&format!("line {i}: value = \"{}\"\n", key[i % key.len()]));
        }
        let mut times = Vec::new();
        for _ in 0..20 {
            let t = Instant::now();
            let out = core.handle(Body::Sanitize { project: "bench".into(), session: "bench".into(), text: text.clone() });
            assert!(matches!(out, vb_ipc::Outcome::Ok { .. }));
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        let (p50, p99) = p(&times);
        println!("sanitize {} bytes ({n} secrets): p50 {p50:.3} ms, p99 {p99:.3} ms", text.len());
    }

    // One long string with no secrets: the common case must stay cheap.
    let plain = "the agent asked for a file and this is ordinary content ".repeat(150);
    let mut times = Vec::new();
    for _ in 0..50 {
        let t = Instant::now();
        let out = core.handle(Body::Sanitize { project: "bench".into(), session: "bench".into(), text: plain.clone() });
        assert!(matches!(out, vb_ipc::Outcome::Ok { .. }));
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let (p50, p99) = p(&times);
    println!("sanitize {} bytes (no secrets): p50 {p50:.3} ms, p99 {p99:.3} ms", plain.len());

    // Broker: one alias inside a small command, end to end.
    core.handle(Body::Sanitize { project: "bench".into(), session: "s".into(), text: key[0].clone() });
    let mut times = Vec::new();
    for _ in 0..20 {
        let t = Instant::now();
        let out = core.handle(Body::Exec { project: "bench".into(), session: "s".into(), cwd: "/tmp".into(), argv: vec!["/bin/true".into(), "<S1>".into()], env: vec![] });
        assert!(matches!(out, vb_ipc::Outcome::Ok { .. }));
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let (p50, p99) = p(&times);
    println!("broker exec /bin/true with one alias: p50 {p50:.3} ms, p99 {p99:.3} ms");

    // Detector only (no vault writes) on one-secret text.
    let one = format!("line 0: value = \"{}\"\n", key[0]);
    let t = Instant::now();
    for _ in 0..20 {
        let out = core.handle(Body::Scan { project: "bench".into(), text: one.clone() });
        assert!(matches!(out, vb_ipc::Outcome::Ok { .. }));
    }
    let scan = t.elapsed().as_secs_f64() * 1000.0 / 20.0;
    println!("engine scan (1 known secret, {} bytes): {scan:.3} ms", one.len());

    // Where the per-secret time goes: the vault alone, in this same process.
    let vault = core.vault();
    let t = Instant::now();
    let mut tokens = Vec::new();
    for i in 0..20 {
        tokens.push(vault.tokenize("bench2", "s", &format!("ENT_{i}"), &format!("sk-proj-vault-{i:040}"), vb_vault::ValueClass::UseOnly).unwrap());
    }
    let tokenize = t.elapsed().as_secs_f64() * 1000.0 / 20.0;
    let t = Instant::now();
    for tok in &tokens {
        let _ = vault.alias("bench-session", tok).unwrap();
    }
    let alias = t.elapsed().as_secs_f64() * 1000.0 / 20.0;
    println!("vault alone: tokenize(new) {tokenize:.3} ms, alias(new) {alias:.3} ms");
}
