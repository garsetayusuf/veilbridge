//! Speed of the registry: start-up cost, classification, and scanning a tree of files.
//!
//! Usage: cargo run --release -p vb-registry --example registry_bench

use std::time::Instant;

use vb_detect::KnownSecrets;
use vb_registry::{Registry, candidates};

fn main() {
    let t = Instant::now();
    let mut reg = Registry::default();
    println!("create a registry (compiles the patterns)   {:>8.1} ms", t.elapsed().as_secs_f64() * 1e3);

    // A project tree: 300 directories, each with a .env of 40 entries (a mix of config and secrets).
    let dir = std::env::temp_dir().join(format!("vb-registry-bench-{}", std::process::id()));
    let mut entries = 0usize;
    for d in 0..300 {
        let sub = dir.join(format!("service-{d}"));
        std::fs::create_dir_all(&sub).unwrap();
        let mut text = String::new();
        for i in 0..40 {
            match i % 4 {
                0 => text.push_str(&format!("API_TOKEN_{i}=Zx81KqL0aV3mN7pRt92BcDe{d:03}{i:03}F45gHiJkL\n")),
                1 => text.push_str(&format!("DATABASE_URL_{i}=postgres://app:Zq7Lm2Xv9Rb4Nc8{d:03}{i:03}Ks6@db.internal:5432/prod\n")),
                2 => text.push_str(&format!("APP_SETTING_{i}=value-{i}\n")),
                _ => text.push_str(&format!("PORT_{i}={}\n", 8000 + i)),
            }
            entries += 1;
        }
        std::fs::write(sub.join(".env"), text).unwrap();
    }

    let t = Instant::now();
    let found = candidates(&dir, None);
    println!("list candidates, {:>4} files                  {:>8.1} ms", found.len(), t.elapsed().as_secs_f64() * 1e3);

    let t = Instant::now();
    for s in &found {
        reg.scan_source(s).unwrap();
    }
    let scan = t.elapsed();
    println!(
        "scan and classify, {entries} entries            {:>8.1} ms  ({:.1} us per entry, {} secrets kept)",
        scan.as_secs_f64() * 1e3,
        scan.as_secs_f64() * 1e6 / entries as f64,
        reg.items().len()
    );

    let t = Instant::now();
    let mut known = KnownSecrets::new();
    let report = reg.index_into(&mut known);
    println!("index into the detection engine, {:>5} secrets {:>7.1} ms  ({} unindexable)", report.indexed, t.elapsed().as_secs_f64() * 1e3, report.unindexable.len());

    let _ = std::fs::remove_dir_all(&dir);
}
