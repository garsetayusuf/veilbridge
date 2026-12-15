//! False positives and speed of the personal-data detectors on a directory of source code.
//!
//! Usage: cargo run --release -p vb-detect --example pii_bench -- <dir> [--show N]
//!
//! Source code is full of digits, dotted numbers and example addresses, so this is the hard
//! case for precision. Anything printed here is a hit on a file that holds no real personal
//! data (or a documented example), and each one counts against the detector.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use vb_detect::PiiSet;

const EXTENSIONS: [&str; 10] = ["rs", "ts", "js", "py", "go", "java", "c", "h", "json", "toml"];

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("usage: pii_bench <dir> [--show N]"));
    let show = match (args.next().as_deref(), args.next()) {
        (Some("--show"), Some(n)) => n.parse().unwrap_or(5),
        _ => 5,
    };
    let mut files = Vec::new();
    walk(&dir, &mut files);
    files.sort();
    let set = PiiSet::new();
    let (mut lines, mut bytes) = (0usize, 0usize);
    let mut by_kind: BTreeMap<&str, usize> = BTreeMap::new();
    let mut shown: BTreeMap<&str, usize> = BTreeMap::new();
    let started = Instant::now();
    for f in &files {
        let Ok(data) = std::fs::read(f) else { continue };
        lines += data.iter().filter(|&&b| b == b'\n').count();
        bytes += data.len();
        for h in set.scan(&data) {
            *by_kind.entry(h.kind).or_default() += 1;
            let n = shown.entry(h.kind).or_default();
            if *n < show {
                *n += 1;
                eprintln!("{:<14} {}: {:?}", h.kind, f.display(), String::from_utf8_lossy(&data[h.start..h.end]));
            }
        }
    }
    let elapsed = started.elapsed();
    let total: usize = by_kind.values().sum();
    println!("corpus: {} files, {lines} lines, {:.1} MB", files.len(), bytes as f64 / 1e6);
    println!("hits: {total} ({:.2} per 10,000 lines)", total as f64 * 10_000.0 / lines.max(1) as f64);
    for (k, n) in &by_kind {
        println!("  {k:<16} {n}");
    }
    println!("speed: {:.2} ms per 100 KB", elapsed.as_secs_f64() * 1000.0 / (bytes as f64 / 102_400.0));
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == ".git" || n == "target" || n == "node_modules") {
                continue;
            }
            walk(&p, out);
        } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| EXTENSIONS.contains(&x)) {
            out.push(p);
        }
    }
}
