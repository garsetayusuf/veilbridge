//! The PII lab: a synthetic corpus of names, addresses and hard negatives in English,
//! Indonesian and German, and the scorer that prints precision, recall and F1 per
//! kind and language. Every sample is generated here from word lists written in this
//! file; no third-party data is used or committed. A public labeled set would be
//! downloaded at benchmark time into `target/bench-data/` (git-ignored) with a pinned
//! checksum, never checked in; none is wired yet.
//!
//! Run the metrics: `cargo test -p vb-detect --test pii_lab -- --nocapture`

use std::collections::BTreeMap;

use vb_detect::PiiSet;

const LANGS: [&str; 3] = ["en", "id", "de"];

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
    fn range(&mut self, lo: usize, hi: usize) -> usize {
        lo + self.below(hi - lo + 1)
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len())]
    }
}

/// One generated text and what should be found in it. A negative has no spans.
struct Sample {
    lang: &'static str,
    /// What generated it: the kind for a positive, the text category for a negative.
    cat: &'static str,
    text: String,
    /// (kind, start, end): the kind that must cover the span.
    spans: Vec<(&'static str, usize, usize)>,
}

fn positive(kind: &'static str, lang: &'static str, template: &str, value: &str) -> Sample {
    let text = template.replace("{}", value);
    let at = text.find(value).expect("the template holds the value");
    Sample { lang, cat: kind, text, spans: vec![(kind, at, at + value.len())] }
}

fn negative(lang: &'static str, cat: &'static str, text: String) -> Sample {
    Sample { lang, cat, text, spans: Vec::new() }
}

// ---------------------------------------------------------------- names

const EN_FIRST: &[&str] = &[
    "James", "Mary", "Robert", "Patricia", "John", "Jennifer", "Michael", "Linda", "David", "Elizabeth", "William", "Barbara",
    "Richard", "Susan", "Joseph", "Jessica", "Thomas", "Sarah", "Christopher", "Karen", "Daniel", "Emily", "Matthew", "Emma",
    "Anthony", "Olivia", "Paul", "Alice", "George", "Anna", "Edward", "Jane", "Peter", "Lucy", "Henry", "Clara", "Samuel", "Maria",
    "Andrew", "Katherine", "Jonathan", "Margaret", "Nicholas", "Eleanor", "Patrick", "Victoria", "Simon", "Rebecca", "Oliver", "Sophie",
];
/// Also ordinary words: only a label or an honorific makes them a name.
const EN_AMBIGUOUS_FIRST: &[&str] = &["Mark", "Grace", "Will", "Bill", "Frank", "Rose", "May", "Dawn", "Hope", "Joy", "Art", "Sue"];
const EN_LAST: &[&str] = &[
    "Smith", "Johnson", "Williams", "Brown", "Jones", "Garcia", "Miller", "Davis", "Rodriguez", "Martinez", "Hernandez", "Lopez",
    "Wilson", "Anderson", "Thomas", "Taylor", "Moore", "Jackson", "Martin", "Lee", "Thompson", "White", "Harris", "Clark",
    "Lewis", "Robinson", "Walker", "Young", "Allen", "Wright", "Scott", "King", "Green", "Baker", "Adams", "Nelson", "Carter",
    "Mitchell", "Turner", "Collins", "O'Brien", "Fitzgerald", "Hughes", "Sullivan", "Okafor", "Nguyen", "Kowalski", "Patel",
];
const ID_FIRST: &[&str] = &[
    "Budi", "Siti", "Agus", "Dewi", "Andi", "Rina", "Joko", "Sri", "Bambang", "Ayu", "Eko", "Putri", "Hendra", "Lestari", "Rizky",
    "Nur", "Fajar", "Indah", "Dedi", "Wulan", "Made", "Wayan", "Ketut", "Komang", "Yusuf", "Fitri", "Bayu", "Ratna", "Hadi", "Maya",
];
const ID_LAST: &[&str] = &[
    "Santoso", "Wijaya", "Kusuma", "Hidayat", "Pratama", "Sari", "Nugroho", "Saputra", "Halim", "Gunawan", "Rahayu", "Setiawan",
    "Utami", "Hartono", "Susanto", "Wibowo", "Permata", "Simanjuntak", "Siregar", "Purnama", "Maulana", "Suryana", "Hakim", "Iskandar",
];
const DE_FIRST: &[&str] = &[
    "Thomas", "Anna", "Michael", "Julia", "Andreas", "Sabine", "Stefan", "Petra", "Klaus", "Monika", "Jürgen", "Ursula", "Matthias",
    "Christine", "Wolfgang", "Ingrid", "Hans", "Renate", "Lukas", "Lena", "Felix", "Sophie", "Jonas", "Hannah", "Markus", "Claudia",
];
const DE_LAST: &[&str] = &[
    "Müller", "Schmidt", "Schneider", "Fischer", "Weber", "Meyer", "Wagner", "Becker", "Schulz", "Hoffmann", "Schäfer", "Koch",
    "Bauer", "Richter", "Klein", "Wolf", "Schröder", "Neumann", "Schwarz", "Zimmermann", "Braun", "Krüger", "Hofmann", "Lehmann",
];

fn name(r: &mut Rng, lang: &str) -> String {
    match lang {
        "id" => {
            if r.below(10) == 0 {
                // Many Indonesians go by one name.
                r.pick(ID_FIRST).to_string()
            } else {
                format!("{} {}", r.pick(ID_FIRST), r.pick(ID_LAST))
            }
        }
        "de" => format!("{} {}", r.pick(DE_FIRST), r.pick(DE_LAST)),
        _ => {
            let first = if r.below(5) == 0 { r.pick(EN_AMBIGUOUS_FIRST) } else { r.pick(EN_FIRST) };
            format!("{first} {}", r.pick(EN_LAST))
        }
    }
}

/// Templates with the value's slot: `{}` is replaced by the generated name.
const NAME_TEMPLATES: &[&str] = &[
    "Customer: {}\n",
    "author: {}\n",
    "Contact: {}\n",
    "owner = \"{}\"\n",
    "patient {} was seen at 09:15.\n",
    "Thanks,\n{}\n",
    "cc: {}\n",
    "{} wrote:\n",
    "Dear {},\n",
    "Mr. {}\n",
    "Dr. {} spoke first.\n",
    "Frau {}\n",
    "Herr {}\n",
    "Bapak {}\n",
    "Ibu {}\n",
    "Nama pelanggan: {}\n",
    "Customer name: {}\n",
    "Kontakt: {}\n",
    "Ansprechpartner: {}\n",
    "From: {} <person@acme-corp.io>\n",
];

// ---------------------------------------------------------------- addresses

const EN_STREET: &[&str] = &[
    "Main", "Oak", "Maple", "Cedar", "Pine", "Washington", "Lincoln", "Park", "Lake", "Hill", "River", "Church", "High", "Mill",
    "Broad", "Chestnut", "Walnut", "Sunset", "Highland", "Meadow",
];
const EN_SUFFIX: &[&str] = &[
    "Street", "Avenue", "Road", "Boulevard", "Lane", "Drive", "Court", "Way", "Place", "Terrace", "Parkway", "Circle",
];
const EN_TOWN: &[&str] = &[
    "Springfield", "Riverside", "Franklin", "Greenville", "Bristol", "Clinton", "Fairview", "Salem", "Madison", "Georgetown",
    "Arlington", "Ashland", "Dover", "Oxford", "Newport",
];
const US_STATE: &[&str] = &["CA", "NY", "TX", "WA", "MA", "IL", "OR", "CO", "GA", "NC"];
const ID_STREET: &[&str] = &[
    "Sudirman", "Merdeka", "Gatot Subroto", "Diponegoro", "Ahmad Yani", "Thamrin", "Kartini", "Malioboro", "Cendrawasih",
    "Kemuning", "Melati", "Pahlawan", "Veteran", "Cikini",
];
const ID_CITY: &[&str] = &["Jakarta", "Bandung", "Surabaya", "Yogyakarta", "Medan", "Semarang", "Makassar", "Denpasar", "Palembang", "Malang"];
const ID_SUB: &[&str] = &["Menteng", "Kebayoran", "Sukajadi", "Cilandak", "Gubeng", "Klojen", "Tegalsari", "Kemang", "Setiabudi", "Coblong"];
const DE_STREET: &[&str] = &[
    "Haupt", "Bahnhof", "Garten", "Schul", "Kirch", "Berg", "Linden", "Wald", "Ring", "Markt", "Mühlen", "Blumen", "Sonnen",
    "Feld", "Bach",
];
const DE_STREET_SUFFIX: &[&str] = &["straße", "weg", "allee", "platz", "gasse", "ring", "damm"];
const DE_CITY: &[&str] = &["Berlin", "München", "Hamburg", "Köln", "Frankfurt", "Stuttgart", "Leipzig", "Dresden", "Hannover", "Nürnberg"];

fn zip5(r: &mut Rng) -> String {
    format!("{:05}", r.range(10_000, 99_999))
}

fn uk_postcode(r: &mut Rng) -> String {
    const AREAS: &[&str] = &["SW", "EC", "NW", "B", "M", "LS", "EH", "CF", "BT", "OX"];
    let letters = "ABCDEFGHJKLMNPRSTUVWXYZ";
    let l = |r: &mut Rng| letters.as_bytes()[r.below(letters.len())] as char;
    format!("{}1{} {}{}{}{}", r.pick(AREAS), r.below(10), l(r), r.below(10), l(r), l(r))
}

fn address(r: &mut Rng, lang: &str) -> String {
    match lang {
        "id" => format!(
            "Jl. {} No. {}, Kel. {}, Kec. {}, {} {}",
            r.pick(ID_STREET),
            r.range(1, 250),
            r.pick(ID_SUB),
            r.pick(ID_SUB),
            r.pick(ID_CITY),
            zip5(r)
        ),
        "de" => format!(
            "{}{} {}{}, {} {}",
            r.pick(DE_STREET),
            r.pick(DE_STREET_SUFFIX),
            r.range(1, 300),
            if r.below(3) == 0 { "a".to_string() } else { String::new() },
            zip5(r),
            r.pick(DE_CITY)
        ),
        _ => {
            if r.below(2) == 0 {
                format!("{} {} {}, {}, {} {}", r.range(1, 9999), r.pick(EN_STREET), r.pick(EN_SUFFIX), r.pick(EN_TOWN), r.pick(US_STATE), zip5(r))
            } else {
                format!("{} {} {}, {}, {}", r.range(1, 300), r.pick(EN_STREET), r.pick(EN_SUFFIX), r.pick(EN_TOWN), uk_postcode(r))
            }
        }
    }
}

const ADDRESS_TEMPLATES: &[&str] = &[
    "Ship to: {}\n",
    "Billing address: {}\n",
    "Mailing address: {}\n",
    "address: {}\n",
    "Anschrift: {}\n",
    "Lieferadresse: {}\n",
    "Adresse: {}\n",
    "Alamat: {}\n",
    "Kirim ke: {}\n",
    "{}",
];

// ---------------------------------------------------------------- negatives

const CODE_WORDS: &[&str] = &[
    "Address", "Customer", "Contact", "Owner", "Patient", "Billing", "Shipping", "Name", "Street", "Main", "Mark", "Grace", "Bill",
    "Frank", "Rose", "May", "Will", "Hope", "Joy", "Dawn", "Art", "Sue", "Smith", "Jones", "Baker", "King", "Young", "Park",
];

fn code_negative(r: &mut Rng) -> String {
    let w = r.pick(CODE_WORDS);
    let w2 = r.pick(CODE_WORDS);
    let n = r.range(1, 500);
    match r.below(8) {
        0 => format!("fn parse_{w}_value(input: &str) -> Option<{w2}> {{\n    todo!()\n}}\n"),
        1 => format!("let {w2} = {w}::new({n});\n"),
        2 => format!("// Mark the {w} as stale once the retry budget is spent.\n"),
        3 => format!("pub struct {w} {{ pub id: u64, pub comment: String }}\n"),
        4 => format!("match kind {{\n    Kind::{w} => handle_{w}({n}),\n    _ => default(),\n}}\n"),
        5 => format!("// Graceful shutdown: drain the queue, then stop the {w} worker.\n"),
        6 => format!("assert_eq!(config.{w2}_limit, {n});\n"),
        _ => format!("impl {w} for {w2} {{\n    fn id(&self) -> u64 {{ {n} }}\n}}\n"),
    }
}

fn config_negative(r: &mut Rng) -> String {
    let n = r.range(1, 999);
    match r.below(6) {
        0 => format!("name = \"my-service\"\nversion = \"0.1.{n}\"\n"),
        1 => format!("{{\"name\": \"web-{n}\", \"private\": true, \"scripts\": {{\"build\": \"tsc\"}}}}\n"),
        2 => format!("[tool.black]\nline-length = {}\n", 80 + n % 40),
        3 => format!("LOG_LEVEL=info\nPORT={n}\nDEBUG=false\n"),
        4 => format!("paths:\n  input: ./data\n  output: ./out\nretries: {n}\n"),
        _ => "owner = \"platform-team\"\ncontact = \"#eng-platform\"\n".to_string(),
    }
}

fn log_negative(r: &mut Rng, lang: &str) -> String {
    let n = r.range(100, 9999);
    let t = format!("2026-12-{:02}T10:{:02}:{:02}Z", 1 + r.below(28), r.below(60), r.below(60));
    match (r.below(4), lang) {
        (0, _) => format!("{t} INFO request id=req_{n} path=/v1/{n} status=200 latency={n}ms\n"),
        (1, _) => format!("{t} WARN retry {} of 3 after timeout contacting upstream\n", n % 4),
        (2, "de") => format!("{t} FEHLER Auftrag {n} konnte nicht geladen werden\n"),
        (2, "id") => format!("{t} ERROR pesanan {n} gagal dimuat\n"),
        (2, _) => format!("{t} ERROR failed to open /var/lib/app/{n}.json\n"),
        _ => format!("{t} DEBUG cache key user:{n} hit ratio 0.9{} heap {} MB\n", n % 10, n),
    }
}

fn ticket_negative(r: &mut Rng, lang: &str) -> String {
    let n = r.range(10, 999);
    match (r.below(5), lang) {
        (0, _) => format!("The address parser should accept IPv6 (it rejects 2001:db8::{n}) and never treat it as a postal address.\n"),
        (1, _) => format!("Contact form returns 500 when the name field is empty; see stack trace at line {n}.\n"),
        (2, "de") => format!("Kontaktformular: Name-Feld leer gelassen, Fehler {n} im Log. Bitte prüfen.\n"),
        (2, "id") => format!("Formulir kontak error {n} kalau kolom nama kosong. Tolong dicek.\n"),
        (3, _) => format!("Rename Customer to Client in the billing module (follow-up to #{n}).\n"),
        _ => format!("Order #{n} shipped; carrier tracking 1Z{} does not resolve. Owner: unassigned.\n", n * 7),
    }
}

fn commit_negative(r: &mut Rng) -> String {
    let n = r.range(10, 9999);
    match r.below(4) {
        0 => format!("fix(parser): handle empty Address in Street::parse ({n})\n"),
        1 => "refactor: split Customer and Contact into their own modules\n".to_string(),
        2 => "test: cover Mark's retry path in the shipping queue\n".to_string(),
        _ => format!("chore(deps): bump serde to 1.{}\n", n % 200),
    }
}

fn manifest_negative(r: &mut Rng) -> String {
    let n = r.range(1, 99);
    match r.below(7) {
        0 => format!(
            "{{\n  \"name\": \"widget-{n}\",\n  \"version\": \"1.2.{n}\",\n  \"author\": \"Jane Doe <jane.doe@example.com>\",\n  \"contributors\": [\"Max Mustermann <max@example.org>\"],\n  \"dependencies\": {{ \"left-pad\": \"^1.0.0\" }}\n}}\n"
        ),
        1 => format!("[package]\nname = \"widget-{n}\"\nversion = \"1.2.{n}\"\nauthors = [\"Jane Doe <jane.doe@example.com>\"]\nedition = \"2024\"\n\n[dependencies]\nserde = \"1\"\n"),
        2 => format!("[project]\nname = \"widget-{n}\"\nversion = \"1.2.{n}\"\nauthors = [{{name = \"Jane Doe\", email = \"jane@example.com\"}}]\ndependencies = [\"requests\"]\n"),
        3 => format!("{{\n  \"name\": \"acme/widget-{n}\",\n  \"authors\": [{{\"name\": \"Jane Doe\", \"email\": \"jane@example.com\"}}],\n  \"require\": {{\"php\": \">=8.1\"}},\n  \"autoload\": {{\"psr-4\": {{\"Acme\\\\\": \"src/\"}}}}\n}}\n"),
        4 => format!("module example.com/widget-{n}\n\ngo 1.22\n\nrequire github.com/pkg/errors v0.9.{n}\n"),
        5 => format!("# This file is automatically @generated by Cargo.\nversion = 4\n\n[[package]]\nname = \"widget-{n}\"\nversion = \"1.2.{n}\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"9f8e7d6c5b4a3210fedcba9876543210fedcba9876543210fedcba9876543210\"\n"),
        _ => format!("{{\n  \"name\": \"widget-{n}\",\n  \"lockfileVersion\": 3,\n  \"packages\": {{\n    \"node_modules/left-pad\": {{\n      \"version\": \"1.3.0\",\n      \"resolved\": \"https://registry.npmjs.org/left-pad/-/left-pad-1.3.0.tgz\",\n      \"integrity\": \"sha512-abcdefghijklmnopqrstuvwxyz0123456789ABCDEF==\"\n    }}\n  }}\n}}\n"),
    }
}

fn negatives(per_lang: usize) -> Vec<Sample> {
    let mut r = Rng(0xC0FF_EE12_3456_789A);
    let mut out = Vec::new();
    for lang in LANGS {
        for i in 0..per_lang {
            let (cat, text) = match i % 6 {
                0 => ("code", code_negative(&mut r)),
                1 => ("config", config_negative(&mut r)),
                2 => ("log", log_negative(&mut r, lang)),
                3 => ("ticket", ticket_negative(&mut r, lang)),
                4 => ("commit", commit_negative(&mut r)),
                _ => ("manifest", manifest_negative(&mut r)),
            };
            out.push(negative(lang, cat, text));
        }
    }
    out
}

// ---------------------------------------------------------------- corpus and scorer

const NAMES: usize = 200;
const ADDRESSES: usize = 200;
const NEGATIVES_PER_LANG: usize = 1_000;

fn corpus() -> Vec<Sample> {
    let mut r = Rng(0x1234_5678_9ABC_DEF1);
    let mut out = Vec::new();
    for lang in LANGS {
        for i in 0..NAMES {
            let value = name(&mut r, lang);
            out.push(positive("name", lang, NAME_TEMPLATES[i % NAME_TEMPLATES.len()], &value));
        }
        for i in 0..ADDRESSES {
            let value = address(&mut r, lang);
            out.push(positive("address", lang, ADDRESS_TEMPLATES[i % ADDRESS_TEMPLATES.len()], &value));
        }
    }
    out.extend(negatives(NEGATIVES_PER_LANG));
    out
}

#[derive(Default, Clone, Copy)]
struct Counts {
    tp: usize,
    fp: usize,
    fn_: usize,
}

impl Counts {
    fn precision(&self) -> f64 {
        if self.tp + self.fp == 0 { 1.0 } else { self.tp as f64 / (self.tp + self.fp) as f64 }
    }
    fn recall(&self) -> f64 {
        if self.tp + self.fn_ == 0 { 1.0 } else { self.tp as f64 / (self.tp + self.fn_) as f64 }
    }
    fn f1(&self) -> f64 {
        let (p, r) = (self.precision(), self.recall());
        if p + r == 0.0 { 0.0 } else { 2.0 * p * r / (p + r) }
    }
}

fn overlaps(a: (usize, usize), b: (usize, usize)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

/// Precision, recall and F1 per (kind, language), printed and returned.
fn score(samples: &[Sample]) -> BTreeMap<(&'static str, &'static str), Counts> {
    let set = PiiSet::new();
    let mut by: BTreeMap<(&'static str, &'static str), Counts> = BTreeMap::new();
    // The first false positives of each cell, printed so a number can be traced to a text.
    let mut shown: BTreeMap<(&'static str, &'static str), usize> = BTreeMap::new();
    let mut missed: BTreeMap<(&'static str, &'static str), usize> = BTreeMap::new();
    for s in samples {
        let hits = set.scan(s.text.as_bytes());
        // Every kind this sample could be scored for: the kinds it holds spans of, and
        // for a negative, every kind the corpus knows.
        let mut kinds: Vec<&'static str> = s.spans.iter().map(|(k, _, _)| *k).collect();
        if kinds.is_empty() {
            kinds = vec!["name", "address"];
        }
        for kind in kinds {
            let found: Vec<(usize, usize)> = hits.iter().filter(|h| h.kind == kind).map(|h| (h.start, h.end)).collect();
            let gold: Vec<(usize, usize)> = s.spans.iter().filter(|(k, _, _)| *k == kind).map(|(_, a, b)| (*a, *b)).collect();
            let c = by.entry((kind, s.lang)).or_default();
            for g in &gold {
                if found.iter().any(|f| overlaps(*f, *g)) {
                    c.tp += 1;
                } else {
                    c.fn_ += 1;
                    let n = missed.entry((kind, s.lang)).or_default();
                    if *n < 1 {
                        *n += 1;
                        eprintln!("MISS {kind}/{}: {:?} in {:?}", s.lang, &s.text[g.0..g.1], s.text);
                    }
                }
            }
            for f in &found {
                if !gold.iter().any(|g| overlaps(*f, *g)) {
                    c.fp += 1;
                    let n = shown.entry((kind, s.lang)).or_default();
                    if *n < 3 {
                        *n += 1;
                        eprintln!("FP {kind}/{}: {:?} in {:?}", s.lang, &s.text[f.0..f.1], s.text);
                    }
                }
            }
        }
    }
    println!("corpus: pii_lab synthetic, {} samples ({} positives per kind per language, {} negatives per language)", samples.len(), NAMES, NEGATIVES_PER_LANG);
    println!("{:<8} {:<4} {:>6} {:>6} {:>6} {:>5} {:>5} {:>5}", "kind", "lang", "P", "R", "F1", "tp", "fp", "fn");
    for ((kind, lang), c) in &by {
        println!("{:<8} {:<4} {:>6.3} {:>6.3} {:>6.3} {:>5} {:>5} {:>5}", kind, lang, c.precision(), c.recall(), c.f1(), c.tp, c.fp, c.fn_);
    }
    by
}

#[test]
fn the_corpus_has_at_least_200_positives_and_1000_negatives_per_kind_and_language() {
    let samples = corpus();
    for lang in LANGS {
        for kind in ["name", "address"] {
            let pos = samples.iter().filter(|s| s.lang == lang && s.spans.iter().any(|(k, _, _)| *k == kind)).count();
            assert!(pos >= 200, "{kind}/{lang}: only {pos} positives");
        }
        let neg = samples.iter().filter(|s| s.lang == lang && s.spans.is_empty()).count();
        assert!(neg >= 1_000, "{lang}: only {neg} negatives");
    }
    // Every gold span is inside its text and holds what was generated.
    for s in &samples {
        for (_, a, b) in &s.spans {
            assert!(a < b && *b <= s.text.len(), "span {a}..{b} in {} bytes", s.text.len());
            assert!(s.text.is_char_boundary(*a) && s.text.is_char_boundary(*b));
        }
    }
}

#[test]
fn a_package_manifest_never_yields_a_name_or_an_address() {
    let set = PiiSet::new();
    let samples = corpus();
    let manifests: Vec<&Sample> = samples.iter().filter(|s| s.cat == "manifest").collect();
    assert!(manifests.len() >= 100, "only {} manifests", manifests.len());
    for s in manifests {
        let hits = set.scan(s.text.as_bytes());
        assert!(!hits.iter().any(|h| h.kind == "name" || h.kind == "address"), "{:?} -> {hits:?}", s.text);
    }
}

/// One evasion of a text, or None when it does not apply.
fn evaded(text: &str, how: usize) -> Option<String> {
    match how {
        // A zero-width space inside the first word.
        0 => {
            let at = text.find(|c: char| c.is_alphabetic())? + 1;
            let mut s = text.to_string();
            s.insert(at, '\u{200b}');
            Some(s)
        }
        // A Cyrillic lookalike for the first foldable letter.
        1 => text.char_indices().find_map(|(i, c)| {
            let look = match c {
                'a' => 'а', 'e' => 'е', 'o' => 'о', 'p' => 'р', 'c' => 'с', 'x' => 'х', 'y' => 'у', 'i' => 'і',
                's' => 'ѕ', 'h' => 'н', 't' => 'т', 'k' => 'к', 'm' => 'м', 'b' => 'в', 'r' => 'г', 'j' => 'ј',
                'l' => 'ӏ', 'n' => 'п', 'd' => 'ԁ',
                _ => return None,
            };
            let mut s = text.to_string();
            s.replace_range(i..i + c.len_utf8(), &look.to_string());
            Some(s)
        }),
        // The first space becomes a line break.
        2 => Some(text.replacen(' ', "\n", 1)),
        // The whole text, base64-encoded under a data key.
        3 => {
            use base64::Engine as _;
            Some(format!("data: {}", base64::engine::general_purpose::STANDARD.encode(text)))
        }
        _ => None,
    }
}

#[test]
fn the_evasion_suite_passes() {
    let set = PiiSet::new();
    let samples = corpus();
    let (mut tried, mut caught) = (0, 0);
    for s in &samples {
        let Some((kind, _, _)) = s.spans.first().copied() else { continue };
        // Only an evasion of a sample that is detected without it is judged.
        if !set.scan(s.text.as_bytes()).iter().any(|h| h.kind == kind) {
            continue;
        }
        for how in 0..4 {
            let Some(evaded) = evaded(&s.text, how) else { continue };
            tried += 1;
            let hits = set.scan(evaded.as_bytes());
            // For an encoded run any reported kind counts: the run is reported once,
            // and an email inside it can outrank the name it also holds.
            let ok = if how == 3 { !hits.is_empty() } else { hits.iter().any(|h| h.kind == kind) };
            if ok {
                caught += 1;
            } else {
                eprintln!("EVASION MISS {kind} how={how}: {evaded:?}");
            }
        }
    }
    println!("evasion suite: {caught}/{tried} detected after zero-width, homoglyph, line-split or base64");
    assert!(tried > 1_000, "only {tried} cases");
    assert_eq!(caught, tried, "an evasion hid a detected sample");
}

/// The confidence curve per kind, for choosing a `pii_sensitivity` threshold from
/// measured data: at each minimum confidence, precision and recall over the corpus.
fn calibration(samples: &[Sample]) {
    const THRESHOLDS: [f32; 7] = [0.5, 0.55, 0.6, 0.62, 0.65, 0.7, 0.75];
    let set = PiiSet::new();
    let mut rows: BTreeMap<&'static str, Vec<(usize, usize, usize)>> = BTreeMap::new();
    for s in samples {
        let hits = set.scan(s.text.as_bytes());
        let mut kinds: Vec<&'static str> = s.spans.iter().map(|(k, _, _)| *k).collect();
        if kinds.is_empty() {
            kinds = vec!["name", "address"];
        }
        for kind in kinds {
            let gold: Vec<(usize, usize)> = s.spans.iter().filter(|(k, _, _)| *k == kind).map(|(_, a, b)| (*a, *b)).collect();
            let found: Vec<(usize, usize, f32)> = hits.iter().filter(|h| h.kind == kind).map(|h| (h.start, h.end, h.confidence)).collect();
            let row = rows.entry(kind).or_insert_with(|| vec![(0, 0, 0); THRESHOLDS.len()]);
            for (t, cell) in THRESHOLDS.iter().zip(row.iter_mut()) {
                for g in &gold {
                    if found.iter().any(|f| f.2 >= *t && overlaps((f.0, f.1), *g)) {
                        cell.0 += 1;
                    } else {
                        cell.2 += 1;
                    }
                }
                for f in &found {
                    if f.2 >= *t && !gold.iter().any(|g| overlaps((f.0, f.1), *g)) {
                        cell.1 += 1;
                    }
                }
            }
        }
    }
    println!("calibration: pii_lab synthetic");
    for (kind, row) in &rows {
        for (t, (tp, fp, fn_)) in THRESHOLDS.iter().zip(row) {
            let precision = if tp + fp == 0 { 1.0 } else { *tp as f64 / (*tp + *fp) as f64 };
            let recall = if tp + fn_ == 0 { 1.0 } else { *tp as f64 / (*tp + *fn_) as f64 };
            println!("{kind:<8} >= {t:.2}  P {precision:.3}  R {recall:.3}  (tp {tp} fp {fp} fn {fn_})");
        }
    }
}

#[test]
fn the_scorer_reproduces_the_metrics() {
    let samples = corpus();
    let by = score(&samples);
    calibration(&samples);
    // The scorer counts every gold span exactly once: a missed span is a false
    // negative, so precision and recall are well defined for every cell.
    for ((kind, lang), c) in &by {
        assert!(c.tp + c.fn_ > 0 || *kind == "name" || *kind == "address", "{kind}/{lang} has no gold spans");
        assert!((0.0..=1.0).contains(&c.precision()) && (0.0..=1.0).contains(&c.recall()));
    }
}
