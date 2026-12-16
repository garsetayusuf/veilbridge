//! Temporary probe.

#[test]
fn probe_pieces() {
    let seg = "{\"output\":\"signing_key_b64: QUl6YW5jb0JWeVk3WTFjdlJLbnU1VDJJMlE0NjR4czVoQ2U2RkFndlRjSTE=\\nexport const STRIPE_KEY =\\n  \\\"pk_live_4aa96d2b6c1e5f708\\\" +\\n  \\\"WZ0peuNkuqnbEaf9Kds1VEb4\\\";\\n\"}";
    let literal = regex::bytes::Regex::new(r#""([A-Za-z0-9_+/=.\-]{2,})"|'([A-Za-z0-9_+/=.\-]{2,})'"#).unwrap();
    eprintln!("seg len={} pk at {:?}", seg.len(), seg.find("pk_live"));
    for m in literal.find_iter(seg.as_bytes()) {
        eprintln!("rawmatch {}..{} {:?}", m.start(), m.end(), &seg[m.start()..m.end()]);
    }
    let pieces: Vec<(usize, usize)> = literal.captures_iter(seg.as_bytes()).filter_map(|c| c.get(1).or_else(|| c.get(2)).map(|m| (m.start(), m.end()))).collect();
    for (idx, (s, e)) in pieces.iter().enumerate() {
        eprintln!("piece{idx}: {s}..{e} {:?}", &seg[*s..*e]);
        if idx + 1 < pieces.len() {
            let gap = &seg[e + 1..pieces[idx + 1].0 - 1];
            eprintln!("  gap to next: {gap:?}");
        }
    }
}
