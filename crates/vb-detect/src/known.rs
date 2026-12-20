//! Known-value matching: every secret the machine holds, in every encoding an
//! agent might print it in (base64 at all alignments, hex, URL, JSON, truncated
//! prefix/suffix).
//!
//! Plaintext is never stored searchably: the index holds a keyed bit-table
//! prefilter, a keyed hash of the first [`WINDOW`] bytes, and an HMAC of the whole
//! variant under a memory-only key. Variants shorter than [`WINDOW`] cannot be
//! indexed, so [`KnownSecrets::add`] refuses secrets under 12 bytes.

use std::collections::HashMap;

use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use sha2::Sha256;
use zeroize::{Zeroize, Zeroizing};

type HmacSha256 = Hmac<Sha256>;

/// Bytes covered by the window hash that confirms a candidate, and the minimum partial match.
pub const WINDOW: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Encoding {
    Raw,
    Base64,
    Base64Url,
    Hex,
    HexUpper,
    UrlEncoded,
    JsonEscaped,
    /// The first [`WINDOW`] bytes of the value.
    Prefix,
    /// The last [`WINDOW`] bytes of the value.
    Suffix,
    /// The raw value found only after removing whitespace, quotes and `+`
    /// (a value split across lines or string literals).
    Normalized,
}

impl Encoding {
    pub fn is_partial(self) -> bool {
        matches!(self, Encoding::Prefix | Encoding::Suffix)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddError {
    /// Shorter than [`WINDOW`] bytes: it cannot be indexed.
    TooShort,
}

impl std::fmt::Display for AddError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AddError::TooShort => write!(f, "secret is shorter than {WINDOW} bytes and cannot be indexed"),
        }
    }
}

impl std::error::Error for AddError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownHit {
    /// Index returned by [`KnownSecrets::add`].
    pub secret: usize,
    pub encoding: Encoding,
    /// Byte range in the scanned input.
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretMeta {
    pub name: String,
    pub source: String,
}

struct Variant {
    secret: usize,
    encoding: Encoding,
    len: usize,
    /// The variant's first four bytes, kept so the filter can be rebuilt.
    first4: u32,
    mac: [u8; 32],
    /// Keyed hash of the last [`WINDOW`] bytes: a cheap pre-check that separates
    /// variants sharing a long prefix before paying for an HMAC each.
    tail: u64,
}

/// The filter starts at 2^16 bits and grows 4x whenever there are more than one
/// entry per 16 bits, which keeps the share of bytes that reach the hash map small.
const MIN_FILTER_LOG2: u32 = 16;

pub struct KnownSecrets {
    key: Zeroizing<[u8; 32]>,
    /// Odd multiplier of the window hash, derived from `key`.
    base: u64,
    /// Odd multiplier that places first-four-byte values in the filter, derived from `key`.
    spread: u64,
    metas: Vec<SecretMeta>,
    variants: Vec<Variant>,
    by_window: HashMap<u64, Vec<usize>>,
    /// One bit per bucket of first-four-byte values: a clear bit proves no variant starts
    /// with those bytes, so almost every input position is rejected with one memory read
    /// and no hashing or map lookup.
    filter: Vec<u64>,
    filter_log2: u32,
}

impl Default for KnownSecrets {
    fn default() -> Self {
        Self::new()
    }
}

impl KnownSecrets {
    /// A matcher with a fresh random key.
    pub fn new() -> Self {
        let mut key = [0u8; 32];
        getrandom::fill(&mut key).expect("OS random source unavailable");
        Self::with_key(key)
    }

    /// A matcher with a given key; the same key gives the same index.
    pub fn with_key(key: [u8; 32]) -> Self {
        let mut mac = HmacSha256::new_from_slice(&key).expect("HMAC takes any key length");
        mac.update(b"veilbridge rolling-hash base");
        let digest = mac.finalize().into_bytes();
        let base = u64::from_le_bytes(digest[..8].try_into().unwrap()) | 1;
        let spread = u64::from_le_bytes(digest[8..16].try_into().unwrap()) | 1;
        KnownSecrets {
            key: Zeroizing::new(key),
            base,
            spread,
            metas: Vec::new(),
            variants: Vec::new(),
            by_window: HashMap::new(),
            filter: vec![0; 1 << (MIN_FILTER_LOG2 - 6)],
            filter_log2: MIN_FILTER_LOG2,
        }
    }

    /// Filter bucket for a variant's first four bytes. The multiplier is keyed, so the
    /// table does not reveal those bytes to anyone without the key.
    #[inline(always)]
    fn filter_slot(&self, first4: u32) -> usize {
        (u64::from(first4).wrapping_mul(self.spread) >> (64 - self.filter_log2)) as usize
    }

    fn filter_insert(&mut self, first4: u32) {
        let i = self.filter_slot(first4);
        self.filter[i >> 6] |= 1u64 << (i & 63);
    }

    #[inline(always)]
    fn filter_may_contain(&self, first4: u32) -> bool {
        let i = self.filter_slot(first4);
        (self.filter[i >> 6] >> (i & 63)) & 1 == 1
    }

    /// Rebuild the filter 4x larger once it holds too many entries.
    fn grow_filter(&mut self) {
        while self.variants.len() * 4 > 1usize << self.filter_log2 {
            self.filter_log2 += 2;
        }
        self.filter = vec![0; 1usize << (self.filter_log2 - 6)];
        let starts: Vec<u32> = self.variants.iter().map(|v| v.first4).collect();
        for s in starts {
            self.filter_insert(s);
        }
    }

    pub fn len(&self) -> usize {
        self.metas.len()
    }

    pub fn is_empty(&self) -> bool {
        self.metas.is_empty()
    }

    pub fn meta(&self, secret: usize) -> &SecretMeta {
        &self.metas[secret]
    }

    /// Index a secret in all its encodings. Returns its index.
    pub fn add(&mut self, name: &str, source: &str, value: &str) -> Result<usize, AddError> {
        let value = Zeroizing::new(value.as_bytes().to_vec());
        if value.len() < WINDOW {
            return Err(AddError::TooShort);
        }
        let secret = self.metas.len();
        self.metas.push(SecretMeta { name: name.into(), source: source.into() });
        for (encoding, bytes) in variants(&value) {
            if bytes.len() < WINDOW {
                continue;
            }
            let mac = self.mac(&bytes);
            let window = self.window_hash(&bytes[..WINDOW]);
            let tail = self.window_hash(&bytes[bytes.len() - WINDOW..]);
            let first4 = u32::from_le_bytes(bytes[..4].try_into().expect("variants have 12 or more bytes"));
            let id = self.variants.len();
            self.variants.push(Variant { secret, encoding, len: bytes.len(), first4, mac, tail });
            // Truncated forms of different secrets are often the same bytes (a shared
            // provider prefix): index one per distinct MAC, or every match floods
            // the hit list with duplicates.
            let bucket = self.by_window.entry(window).or_default();
            if !bucket.iter().any(|&j| self.variants[j].mac == mac) {
                bucket.push(id);
            }
            self.filter_insert(first4);
        }
        if self.variants.len() * 4 > 1usize << self.filter_log2 {
            self.grow_filter();
        }
        Ok(secret)
    }

    fn mac(&self, data: &[u8]) -> [u8; 32] {
        let mut m = HmacSha256::new_from_slice(&self.key[..]).expect("HMAC takes any key length");
        m.update(data);
        m.finalize().into_bytes().into()
    }

    fn mac_matches(&self, data: &[u8], expected: &[u8; 32]) -> bool {
        let mut m = HmacSha256::new_from_slice(&self.key[..]).expect("HMAC takes any key length");
        m.update(data);
        m.verify_slice(expected).is_ok()
    }

    fn window_hash(&self, w: &[u8]) -> u64 {
        w.iter().fold(0u64, |h, &b| h.wrapping_mul(self.base).wrapping_add(u64::from(b) + 1))
    }

    /// Find every known secret in `data`, in any indexed encoding. Hits may overlap
    /// (a raw hit also contains its own prefix and suffix); [`crate::Engine`]
    /// resolves that.
    pub fn scan(&self, data: &[u8]) -> Vec<KnownHit> {
        // Nothing indexed: skip the scan and the normalization pass it would pay for.
        if self.variants.is_empty() {
            return Vec::new();
        }
        let mut hits = self.scan_once(data);

        // A value split across lines or string literals matches only once the noise
        // between its pieces is gone. The offset map costs 4 bytes per input byte, and
        // only a raw hit in the normalized pass ever reads it, so it is built on demand.
        let normalized = normalize_bytes(data);
        if normalized.len() != data.len() {
            let found = self.scan_once(&normalized);
            if found.iter().any(|h| h.encoding == Encoding::Raw) {
                let (_, map) = normalize(data);
                for h in found {
                    if h.encoding != Encoding::Raw {
                        continue;
                    }
                    let start = map[h.start] as usize;
                    let end = map[h.end - 1] as usize + 1;
                    let already = hits
                        .iter()
                        .any(|e| e.secret == h.secret && !e.encoding.is_partial() && e.start <= start && end <= e.end);
                    if !already {
                        hits.push(KnownHit { secret: h.secret, encoding: Encoding::Normalized, start, end });
                    }
                }
            }
        }
        hits
    }

    fn scan_once(&self, data: &[u8]) -> Vec<KnownHit> {
        let n = data.len();
        let mut hits = Vec::new();
        if n < WINDOW || self.variants.is_empty() {
            return hits;
        }
        // Every position is checked on its own, so there is no dependency from one byte to
        // the next and the CPU can overlap many positions. Only the rare position whose
        // first four bytes start some variant pays for the full window hash.
        for (i, w) in data.windows(WINDOW).enumerate() {
            let first4 = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
            if self.filter_may_contain(first4) {
                self.confirm(data, i, &mut hits);
            }
        }
        hits
    }

    /// The filter said a variant may start at `at`: look it up and confirm with the HMAC.
    #[cold]
    #[inline(never)]
    fn confirm(&self, data: &[u8], at: usize, hits: &mut Vec<KnownHit>) {
        let window = self.window_hash(&data[at..at + WINDOW]);
        let Some(candidates) = self.by_window.get(&window) else { return };
        for &vi in candidates {
            let v = &self.variants[vi];
            let end = at + v.len;
            if end > data.len() {
                continue;
            }
            // The tail pre-check is cheap and rejects most candidates when many
            // variants share a long prefix; only survivors pay for an HMAC.
            if self.window_hash(&data[end - WINDOW..end]) != v.tail {
                continue;
            }
            if self.mac_matches(&data[at..end], &v.mac) {
                hits.push(KnownHit { secret: v.secret, encoding: v.encoding, start: at, end });
            }
        }
    }
}

/// Bytes `normalize` drops: ASCII whitespace, quotes, backtick and `+`. A `\`
/// is dropped only as the start of an escape, which the loop checks first.
static NOISE: [bool; 256] = {
    let mut t = [false; 256];
    let mut i = 0;
    while i < 256 {
        let b = i as u8;
        t[i] = b.is_ascii_whitespace() || matches!(b, b'"' | b'\'' | b'`' | b'+');
        i += 1;
    }
    t
};

/// Remove whitespace, quotes, backticks and `+`, and the escapes `\n \r \t \" \' \\`.
/// Returns the result and, for each output byte, its index in the input.
pub fn normalize(data: &[u8]) -> (Vec<u8>, Vec<u32>) {
    let mut out = Vec::with_capacity(data.len());
    let mut map = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        if b == b'\\' && i + 1 < data.len() && matches!(data[i + 1], b'n' | b'r' | b't' | b'"' | b'\'' | b'\\') {
            i += 2;
            continue;
        }
        if !NOISE[b as usize] {
            out.push(b);
            map.push(i as u32);
        }
        i += 1;
    }
    (out, map)
}

/// The bytes `normalize` keeps, without the offset map. Every byte is written and the
/// length advances only for the kept ones: the noise branch would otherwise mispredict
/// on ordinary text, where it is taken about half the time.
fn normalize_bytes(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; data.len()];
    let mut len = 0;
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        if b == b'\\' && i + 1 < data.len() && matches!(data[i + 1], b'n' | b'r' | b't' | b'"' | b'\'' | b'\\') {
            i += 2;
            continue;
        }
        out[len] = b;
        len += usize::from(!NOISE[b as usize]);
        i += 1;
    }
    out.truncate(len);
    out
}

/// All encoded forms of a value, each in a buffer that is wiped when dropped.
fn variants(value: &[u8]) -> Vec<(Encoding, Zeroizing<Vec<u8>>)> {
    let mut out: Vec<(Encoding, Zeroizing<Vec<u8>>)> = Vec::new();
    let mut push = |encoding: Encoding, bytes: Vec<u8>| {
        if !out.iter().any(|(_, b)| b[..] == bytes[..]) {
            out.push((encoding, Zeroizing::new(bytes)));
        }
    };
    push(Encoding::Raw, value.to_vec());
    for s in embedded_base64(value, &STANDARD_NO_PAD) {
        push(Encoding::Base64, s);
    }
    for s in embedded_base64(value, &URL_SAFE_NO_PAD) {
        push(Encoding::Base64Url, s);
    }
    push(Encoding::Hex, hex::encode(value).into_bytes());
    push(Encoding::HexUpper, hex::encode_upper(value).into_bytes());
    if let Ok(text) = std::str::from_utf8(value) {
        push(Encoding::UrlEncoded, utf8_percent_encode(text, NON_ALPHANUMERIC).to_string().into_bytes());
        push(Encoding::JsonEscaped, json_escape(text).into_bytes());
    }
    // Truncated forms matter only when they differ from the whole value.
    if value.len() >= 2 * WINDOW {
        // A truncated key identifies a secret only past its shared provider tag (unless
        // the first 16 bytes have no separator, so there is no tag).
        let tag = value.iter().take(16).rposition(|b| matches!(b, b'-' | b'_')).map_or(0, |i| i + 1);
        push(Encoding::Prefix, value[..(tag + WINDOW).min(value.len())].to_vec());
        push(Encoding::Suffix, value[value.len() - WINDOW..].to_vec());
        // Agents also print a key with its tag cut off.
        if tag > 0 && value.len() >= tag + WINDOW {
            push(Encoding::Prefix, value[tag..tag + WINDOW].to_vec());
        }
    }
    out
}

/// JSON string escaping without the surrounding quotes.
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Base64 text fully determined by `value` when it sits at byte offset 0, 1 or 2
/// (mod 3) inside a larger encoded blob. Characters that depend on neighbouring
/// bytes are cut.
fn embedded_base64(value: &[u8], engine: &impl base64::Engine) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for shift in 0..3usize {
        let mut buf = vec![0u8; shift];
        buf.extend_from_slice(value);
        let encoded = engine.encode(&buf);
        buf.zeroize();
        let start = shift.div_ceil(3) * 4;
        let end = ((shift + value.len()) / 3) * 4;
        if end > start {
            out.push(encoded.as_bytes()[start..end].to_vec());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;

    const SECRET: &str = "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP";

    fn matcher() -> KnownSecrets {
        let mut k = KnownSecrets::with_key([7u8; 32]);
        k.add("OPENAI_API_KEY", ".env", SECRET).unwrap();
        k
    }

    fn encodings(k: &KnownSecrets, data: &[u8]) -> Vec<Encoding> {
        let mut e: Vec<_> = k.scan(data).into_iter().map(|h| h.encoding).collect();
        e.sort();
        e.dedup();
        e
    }

    #[test]
    fn finds_raw_value_with_exact_span() {
        let k = matcher();
        let text = format!("key = \"{SECRET}\" # prod");
        let hits = k.scan(text.as_bytes());
        let raw = hits.iter().find(|h| h.encoding == Encoding::Raw).expect("raw hit");
        assert_eq!(&text.as_bytes()[raw.start..raw.end], SECRET.as_bytes());
        assert_eq!(k.meta(raw.secret).name, "OPENAI_API_KEY");
    }

    #[test]
    fn finds_every_encoding() {
        let k = matcher();
        for (label, data, want) in [
            ("base64 of a whole file", STANDARD.encode(format!("A=1\nKEY={SECRET}\n")), Encoding::Base64),
            ("hex", hex::encode(SECRET), Encoding::Hex),
            ("HEX", hex::encode_upper(SECRET), Encoding::HexUpper),
            ("url-encoded", utf8_percent_encode(SECRET, NON_ALPHANUMERIC).to_string(), Encoding::UrlEncoded),
        ] {
            let got = encodings(&k, data.as_bytes());
            assert!(got.contains(&want), "{label}: {got:?}");
        }
    }

    #[test]
    fn base64_matches_at_all_alignments() {
        let k = matcher();
        for pad in ["", "x", "xy", "xyz", "K="] {
            let blob = STANDARD.encode(format!("{pad}{SECRET}"));
            assert!(encodings(&k, blob.as_bytes()).contains(&Encoding::Base64), "pad {pad:?}");
        }
    }

    #[test]
    fn finds_json_escaped_values() {
        let mut k = KnownSecrets::with_key([1u8; 32]);
        let tricky = "pa\"ss\\word-with-quote-and-slash-123";
        k.add("DB_PASSWORD", "env", tricky).unwrap();
        let json = serde_json::json!({ "p": tricky }).to_string();
        assert!(encodings(&k, json.as_bytes()).contains(&Encoding::JsonEscaped), "{json}");
    }

    #[test]
    fn finds_truncated_key_printed_by_an_agent() {
        let k = matcher();
        let out = format!("using key {}...", &SECRET[..20]);
        assert_eq!(encodings(&k, out.as_bytes()), vec![Encoding::Prefix]);
        let out = format!("...{}", &SECRET[SECRET.len() - 15..]);
        assert_eq!(encodings(&k, out.as_bytes()), vec![Encoding::Suffix]);
    }

    #[test]
    fn finds_value_split_across_string_literals() {
        let k = matcher();
        let (a, b) = SECRET.split_at(22);
        let src = format!("const K =\n  \"{a}\" +\n  \"{b}\";\n");
        let hits = k.scan(src.as_bytes());
        let n = hits.iter().find(|h| h.encoding == Encoding::Normalized).expect("normalized hit");
        assert!(n.start < n.end && n.end <= src.len());
        assert!(src[n.start..].starts_with(&a[..12]));
    }

    #[test]
    fn rolling_hash_agrees_with_direct_hash() {
        let k = matcher();
        let data = b"....some-prefix....sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP....";
        let at = data.windows(SECRET.len()).position(|w| w == SECRET.as_bytes()).unwrap();
        let hit = k.scan(data).into_iter().find(|h| h.encoding == Encoding::Raw).unwrap();
        assert_eq!(hit.start, at);
    }

    #[test]
    fn unrelated_text_and_other_keys_do_not_match() {
        let k = matcher();
        assert!(k.scan(b"fn main() { println!(\"hello\"); }").is_empty());
        assert!(k.scan(b"sk-proj-Aa81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP").iter().all(|h| h.encoding.is_partial()));
        assert!(k.scan(b"short").is_empty());
    }

    #[test]
    fn same_key_gives_same_index_and_different_keys_do_not_share_hashes() {
        let a = KnownSecrets::with_key([1u8; 32]);
        let b = KnownSecrets::with_key([2u8; 32]);
        assert_ne!(a.base, b.base);
        assert_eq!(a.base, KnownSecrets::with_key([1u8; 32]).base);
    }

    #[test]
    fn short_secrets_are_refused_not_silently_ignored() {
        let mut k = KnownSecrets::new();
        assert_eq!(k.add("PIN", "env", "1234567"), Err(AddError::TooShort));
        assert!(k.is_empty());
    }

    #[test]
    fn growing_the_filter_loses_no_secret() {
        let mut k = KnownSecrets::with_key([9u8; 32]);
        let mut secrets: Vec<String> = Vec::new();
        // Add secrets until the filter has grown, so the test does not depend on how many
        // variants each secret happens to produce, then add a few more after the rebuild.
        while k.filter_log2 == MIN_FILTER_LOG2 || secrets.len() < 20 {
            let s = format!("tok_{:05}_Zq7Lm2Xv9Rb4Nc8Wd1Ks6", secrets.len());
            assert_eq!(k.add("T", "bulk", &s).unwrap(), secrets.len());
            secrets.push(s);
            assert!(secrets.len() < 5000, "the filter never grew");
        }
        for _ in 0..30 {
            let s = format!("tok_{:05}_Zq7Lm2Xv9Rb4Nc8Wd1Ks6", secrets.len());
            k.add("T", "bulk", &s).unwrap();
            secrets.push(s);
        }
        assert!(k.filter_log2 > MIN_FILTER_LOG2, "the filter should have grown");
        // Every secret is found raw, and a sample also in base64 and hex.
        for (i, s) in secrets.iter().enumerate() {
            let hits = k.scan(format!("x={s};").as_bytes());
            assert!(hits.iter().any(|h| h.secret == i && h.encoding == Encoding::Raw), "secret {i} lost");
        }
        for i in (0..secrets.len()).step_by(41) {
            let b64 = STANDARD.encode(format!("k={}", secrets[i]));
            assert!(k.scan(b64.as_bytes()).iter().any(|h| h.secret == i && h.encoding == Encoding::Base64), "b64 {i}");
            let hexed = hex::encode(&secrets[i]);
            assert!(k.scan(hexed.as_bytes()).iter().any(|h| h.secret == i && h.encoding == Encoding::Hex), "hex {i}");
        }
    }

    #[test]
    fn filter_rejects_most_positions_of_ordinary_text() {
        let k = matcher();
        let text = "fn main() { let v: Vec<u32> = (0..10).collect(); println!(\"{v:?}\"); }".repeat(500);
        let passed = text.as_bytes().windows(WINDOW).filter(|w| k.filter_may_contain(u32::from_le_bytes([w[0], w[1], w[2], w[3]]))).count();
        assert!(passed * 100 < text.len(), "{passed} of {} positions passed the filter", text.len());
    }

    #[test]
    fn index_does_not_contain_the_plaintext() {
        let k = matcher();
        // Keys of the lookup table are 64-bit hashes; variants hold only a length and a MAC.
        let blob = format!("{:?}", k.by_window.keys().collect::<Vec<_>>());
        assert!(!blob.contains("sk-proj"));
        assert!(k.variants.iter().all(|v| v.len >= WINDOW));
    }
}
