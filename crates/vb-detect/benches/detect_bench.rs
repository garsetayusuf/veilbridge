//! Quality targets on a source tree: under 1 false positive per 10,000 lines, and
//! under 5 ms at p99 for a 100 KB payload. Usage:
//! `cargo bench -p vb-detect --bench detect_bench -- <dir> [--show N] [--secrets N] [--pii]`.
//! Every detection is printed (up to N) so a human can judge it: a real key in the
//! corpus is not a false positive.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use vb_detect::{DetectionKind, Engine, KnownSecrets};

const EXTENSIONS: [&str; 8] = ["rs", "ts", "js", "py", "go", "java", "c", "h"];
const PAYLOAD: usize = 100 * 1024;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("usage: bench <dir> [--show N]"));
    // Examples printed per detector kind.
    let mut show = 12usize;
    // Known secrets indexed. Each becomes about 15 encoded variants.
    let mut secrets = 50usize;
    // Personal-data detection is off by default; with it on, the latency line covers
    // what the daemon actually runs.
    let mut pii = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--show" => show = args.next().and_then(|v| v.parse().ok()).unwrap_or(show),
            "--secrets" => secrets = args.next().and_then(|v| v.parse().ok()).unwrap_or(secrets),
            "--pii" => pii = true,
            _ => {}
        }
    }

    let mut files = Vec::new();
    walk(&dir, &mut files);
    files.sort();
    eprintln!("{} source files under {}", files.len(), dir.display());

    // Fifty random known secrets, each indexed in every encoding.
    let mut known = KnownSecrets::new();
    for i in 0..secrets {
        known.add(&format!("SECRET_{i}"), "bench", &random_secret(i)).expect("long enough");
    }
    let mut engine = Engine::new(known);
    if pii {
        engine.enable_pii();
    }

    let mut lines = 0usize;
    let mut bytes = 0usize;
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    let mut shown: BTreeMap<String, usize> = BTreeMap::new();
    let mut payload_source = Vec::new();
    for f in &files {
        let Ok(data) = std::fs::read(f) else { continue };
        lines += data.iter().filter(|&&b| b == b'\n').count();
        bytes += data.len();
        for d in engine.scan(&data) {
            let label = match &d.kind {
                DetectionKind::Known { encoding, .. } => format!("known/{encoding:?}"),
                DetectionKind::Pattern { id } => format!("pattern/{id}"),
                DetectionKind::Pii { kind, .. } => format!("pii/{kind}"),
                DetectionKind::HighEntropy => "high-entropy-near-keyword".to_string(),
            };
            *by_kind.entry(label.clone()).or_default() += 1;
            let n = shown.entry(label.clone()).or_default();
            if *n < show {
                *n += 1;
                let line = data[..d.start].iter().filter(|&&b| b == b'\n').count() + 1;
                let ctx_start = data[..d.start].iter().rposition(|&b| b == b'\n').map_or(0, |p| p + 1);
                let ctx_end = d.end + data[d.end..].iter().position(|&b| b == b'\n').unwrap_or(0);
                let ctx = String::from_utf8_lossy(&data[ctx_start..ctx_end.min(ctx_start + 140)]);
                eprintln!("  {label:<34} {}:{line}  {}", f.display(), ctx.trim());
            }
        }
        if payload_source.len() < PAYLOAD * 40 {
            payload_source.extend_from_slice(&data);
        }
    }
    let total: usize = by_kind.values().sum();
    println!("corpus: {} files, {lines} lines, {:.1} MB", files.len(), bytes as f64 / 1e6);
    println!("detections: {total} ({:.2} per 10,000 lines)", total as f64 * 10_000.0 / lines.max(1) as f64);
    for (k, n) in &by_kind {
        println!("  {k:<36} {n}");
    }

    // Where the time goes: known-value matching versus patterns, on the same slices.
    let (mut known_ms, mut pattern_ms, mut slices) = (0.0, 0.0, 0usize);
    let mut off = 0;
    while off + PAYLOAD <= payload_source.len() && slices < 200 {
        let slice = &payload_source[off..off + PAYLOAD];
        let t = Instant::now();
        std::hint::black_box(engine.known.scan(slice).len());
        known_ms += t.elapsed().as_secs_f64() * 1000.0;
        let t = Instant::now();
        std::hint::black_box(engine.patterns.scan(slice).len());
        pattern_ms += t.elapsed().as_secs_f64() * 1000.0;
        slices += 1;
        off += PAYLOAD / 2;
    }
    if slices > 0 {
        println!(
            "breakdown per 100 KB: known values {:.2} ms, patterns and entropy {:.2} ms",
            known_ms / slices as f64,
            pattern_ms / slices as f64
        );
    }

    // Latency: scan many different 100 KB slices of the corpus.
    let mut times = Vec::new();
    let mut offset = 0;
    while offset + PAYLOAD <= payload_source.len() && times.len() < 400 {
        let slice = &payload_source[offset..offset + PAYLOAD];
        let t = Instant::now();
        let n = engine.scan(slice).len();
        std::hint::black_box(n);
        times.push(t.elapsed().as_secs_f64() * 1000.0);
        offset += PAYLOAD / 2;
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if times.is_empty() {
        println!("latency: corpus too small for a 100 KB payload");
        return;
    }
    let pct = |p: f64| times[((times.len() - 1) as f64 * p).round() as usize];
    println!(
        "latency, 100 KB payload, {} known secrets, {} samples: p50 {:.2} ms, p99 {:.2} ms, max {:.2} ms",
        secrets,
        times.len(),
        pct(0.5),
        pct(0.99),
        times[times.len() - 1]
    );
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

/// A 40-character base62 secret, different for every `i` and every run.
fn random_secret(i: usize) -> String {
    const B62: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let mut buf = [0u8; 64];
    getrandom::fill(&mut buf).expect("OS random source");
    let body: String = buf.iter().filter(|&&b| b < 248).take(40).map(|&b| B62[(b % 62) as usize] as char).collect();
    format!("{}{body}", ["sk-proj-", "ghp_", "xoxb-", "sk-live-"][i % 4])
}
