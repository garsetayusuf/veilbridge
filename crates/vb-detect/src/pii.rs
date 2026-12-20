//! Personal data with a checksum or a fixed shape: cards, IBANs, phones, emails, public
//! IPs and national identity numbers. Each detector is a candidate pattern plus the
//! standard's own validation (Luhn, ISO 7064, per-country check digits), so random
//! digits are rejected without a language model. Names and addresses are caught only in
//! strong-context or fixed-shape cases (an honorific or an explicit name label; a
//! numbered street with a capitalized suffix), and open-vocabulary free-text entity
//! recognition is still not covered. A hit carries kind, ISO 3166 region and confidence.

// The checksums read as the standards write them, with `%`.
#![allow(clippy::manual_is_multiple_of)]

use regex::bytes::Regex;

/// One match.
#[derive(Debug, Clone, PartialEq)]
pub struct PiiHit {
    pub kind: &'static str,
    /// ISO 3166-1 alpha-2, or `--` for a kind that is not national (email, card, IBAN).
    pub region: &'static str,
    pub start: usize,
    pub end: usize,
    pub confidence: f32,
}

/// What each kind is checked against, for documentation and the report of a scan.
pub const KINDS: &[(&str, &str, &str)] = &[
    ("email", "--", "RFC 5322 address shape; RFC 2606 reserved domains are skipped"),
    ("card", "--", "ISO/IEC 7812 issuer ranges and the Luhn check"),
    ("iban", "--", "ISO 13616: country length table and ISO 7064 mod 97-10"),
    ("phone", "--", "ITU-T E.164: a '+', an assigned country calling code, 8 to 15 digits"),
    ("ipv4", "--", "a public IPv4 address (private, loopback and documentation ranges are skipped)"),
    ("ipv6", "--", "a global unicast IPv6 address (2000::/3)"),
    ("ssn", "US", "SSA rules: area not 000, 666 or 9xx; group not 00; serial not 0000"),
    ("nino", "GB", "HMRC prefix rules and suffix letter"),
    ("sin", "CA", "nine digits, Luhn"),
    ("aadhaar", "IN", "twelve digits, Verhoeff"),
    ("pan", "IN", "Income Tax Department shape with a valid holder-type letter"),
    ("cpf", "BR", "two mod 11 check digits"),
    ("cnpj", "BR", "two mod 11 check digits"),
    ("dni", "ES", "mod 23 check letter"),
    ("nie", "ES", "mod 23 check letter"),
    ("nir", "FR", "key = 97 - (first 13 digits mod 97)"),
    ("codice_fiscale", "IT", "odd/even table check letter"),
    ("bsn", "NL", "the 11-proof"),
    ("personnummer", "SE", "ten digits, Luhn, valid date"),
    ("resident_id", "CN", "GB 11643-1999: ISO 7064 mod 11-2 and a valid birth date"),
    ("steuer_id", "DE", "ISO 7064 mod 11,10"),
    ("pesel", "PL", "weighted mod 10"),
    ("tfn", "AU", "weighted mod 11"),
    ("my_number", "JP", "weighted mod 11"),
    ("rrn", "KR", "weighted mod 11 and a valid birth date"),
    ("nric", "SG", "check letter"),
    ("fnr", "NO", "two mod 11 check digits"),
    ("hetu", "FI", "mod 31 check character"),
    ("tc_kimlik", "TR", "two check digits"),
    ("rut", "CL", "mod 11 with K"),
    ("curp", "MX", "shape and mod 10 check digit"),
    ("sa_id", "ZA", "thirteen digits, Luhn, valid date"),
    ("nik", "ID", "sixteen digits: a real province code, a valid birth date (day + 40 for women) and a nonzero serial"),
    ("ahv", "CH", "756.XXXX.XXXX.XC, the EAN-13 check digit"),
    ("national_number", "BE", "eleven digits, check = 97 - (first nine mod 97)"),
    ("nif", "PT", "nine digits, weighted mod 11 check digit"),
    ("thai_id", "TH", "thirteen digits, weighted mod 11 check digit"),
    ("tdc", "TW", "one letter and nine digits, letter value mod 10 check"),
    ("israel_id", "IL", "nine digits, Luhn"),
    ("nhs", "GB", "ten digits, weighted mod 11 check digit"),
    ("btc_address", "--", "Bitcoin base58 address: version byte and double-SHA-256 checksum"),
    ("passport", "--", "a passport number shape only beside a passport keyword"),
    ("address", "--", "a numbered street address with a capitalized street suffix, a country format, or a mailing-context key (address, billing, shipping, Anschrift, Alamat) with an address-shaped value; never an IP or hex value"),
    ("name", "--", "a name after an honorific, an explicit name label, or a human parent key (author, customer, contact, owner, patient, Nama pelanggan, ...); a bare `name:` is not matched"),
];

/// Kinds that are detected and counted but not acted on until their measured gate
/// passes (Track B). Their entity class when enforced is `use_only`, not `redact`:
/// an agent must read and edit names and addresses, and the broker restores them
/// inside a command.
pub const SHADOW_KINDS: &[&str] = &["name", "address"];

fn digits(s: &[u8]) -> Vec<u32> {
    s.iter().filter(|b| b.is_ascii_digit()).map(|b| u32::from(b - b'0')).collect()
}

/// The ASCII word class the regex `\b` uses, as a table: the scan checks every byte.
const WORD: [bool; 256] = {
    let mut t = [false; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = (i >= b'0' as usize && i <= b'9' as usize)
            || (i >= b'A' as usize && i <= b'Z' as usize)
            || (i >= b'a' as usize && i <= b'z' as usize)
            || i == b'_' as usize;
        i += 1;
    }
    t
};

fn is_word(b: u8) -> bool {
    WORD[b as usize]
}

/// The matched bytes as text, or empty when they are not UTF-8.
fn text(m: &regex::bytes::Match<'_>) -> String {
    std::str::from_utf8(m.as_bytes()).unwrap_or("").to_string()
}

/// Bytes a separator-shape match can be made of: digits and every separator those
/// shapes allow between them.
fn chain_byte(b: u8) -> bool {
    b.is_ascii_digit() || matches!(b, b' ' | b'-' | b'+')
}

/// The chain alphabet of the national-number shapes: digits and every separator or
/// check letter they allow (a whitespace may be a tab or a line break, `cpf`/`cnpj`
/// use `.` and `/`, `rut` ends in K, `nir` can carry an A or B department).
fn id_chain_byte(b: u8) -> bool {
    b.is_ascii_digit() || matches!(b, b' ' | b'-' | b'+' | b'.' | b'/' | b'A' | b'B' | b'K' | b'k' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// Bytes an IPv6 address is written with: hex digits and colons.
fn ipv6_chain_byte(b: u8) -> bool {
    b.is_ascii_hexdigit() || b == b':'
}

/// Call `f` for every maximal chain of `in_chain` bytes, with the chain plus one
/// byte of context on each side (so `\b` sees the same neighbours as in `data`) and
/// the index of the slice's first byte in `data`. Every match made only of chain
/// bytes lies inside one chain, so matching per chain finds exactly what matching
/// `data` finds.
fn for_each_chain(data: &[u8], in_chain: impl Fn(u8) -> bool, mut f: impl FnMut(&[u8], usize)) {
    let mut c = 0;
    while c < data.len() {
        if !data[c].is_ascii_digit() {
            c += 1;
            continue;
        }
        let mut start = c;
        while start > 0 && in_chain(data[start - 1]) {
            start -= 1;
        }
        let mut end = c;
        while end < data.len() && in_chain(data[end]) {
            end += 1;
        }
        c = end;
        let from = start.saturating_sub(1);
        f(&data[from..(end + 1).min(data.len())], from);
    }
}

fn luhn(d: &[u32]) -> bool {
    if d.is_empty() {
        return false;
    }
    let mut sum = 0;
    for (i, &x) in d.iter().rev().enumerate() {
        let mut v = x;
        if i % 2 == 1 {
            v *= 2;
            if v > 9 {
                v -= 9;
            }
        }
        sum += v;
    }
    sum % 10 == 0
}

fn verhoeff(d: &[u32]) -> bool {
    const D: [[u8; 10]; 10] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9], [1, 2, 3, 4, 0, 6, 7, 8, 9, 5], [2, 3, 4, 0, 1, 7, 8, 9, 5, 6], [3, 4, 0, 1, 2, 8, 9, 5, 6, 7], [4, 0, 1, 2, 3, 9, 5, 6, 7, 8],
        [5, 9, 8, 7, 6, 0, 4, 3, 2, 1], [6, 5, 9, 8, 7, 1, 0, 4, 3, 2], [7, 6, 5, 9, 8, 2, 1, 0, 4, 3], [8, 7, 6, 5, 9, 3, 2, 1, 0, 4], [9, 8, 7, 6, 5, 4, 3, 2, 1, 0],
    ];
    const P: [[u8; 10]; 8] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9], [1, 5, 7, 6, 2, 8, 3, 0, 9, 4], [5, 8, 0, 3, 7, 9, 6, 1, 4, 2], [8, 9, 1, 6, 0, 4, 3, 5, 2, 7],
        [9, 4, 5, 3, 1, 2, 6, 8, 7, 0], [4, 2, 8, 6, 5, 7, 3, 9, 0, 1], [2, 7, 9, 3, 8, 0, 6, 4, 1, 5], [7, 0, 4, 6, 9, 1, 3, 2, 5, 8],
    ];
    let mut c = 0u8;
    for (i, &x) in d.iter().rev().enumerate() {
        c = D[c as usize][P[i % 8][x as usize] as usize];
    }
    c == 0
}

fn valid_date(y: u32, m: u32, d: u32) -> bool {
    if !(1..=12).contains(&m) || d == 0 {
        return false;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let max = match m {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    d <= max
}

fn weighted(d: &[u32], w: &[u32]) -> u32 {
    d.iter().zip(w).map(|(a, b)| a * b).sum()
}


fn card_ok(d: &[u32]) -> bool {
    if !(13..=19).contains(&d.len()) || !luhn(d) {
        return false;
    }
    let p2 = d[0] * 10 + d[1];
    let p3 = p2 * 10 + d[2];
    let p4 = p3 * 10 + d[3];
    let p6 = p4 * 100 + d[4] * 10 + d[5];
    let len = d.len();
    let visa = d[0] == 4 && matches!(len, 13 | 16 | 19);
    let mc = ((51..=55).contains(&p2) || (2221..=2720).contains(&p4)) && len == 16;
    let amex = matches!(p2, 34 | 37) && len == 15;
    let discover = (p4 == 6011 || p2 == 65 || (644..=649).contains(&p3) || (622126..=622925).contains(&p6)) && matches!(len, 16..=19);
    let jcb = (3528..=3589).contains(&p4) && matches!(len, 16..=19);
    let diners = (matches!(p2, 36 | 38 | 39) || (300..=305).contains(&p3)) && matches!(len, 14..=19);
    let unionpay = p2 == 62 && matches!(len, 16..=19);
    let maestro = matches!(p2, 50 | 56..=58 | 63 | 67) && matches!(len, 12..=19);
    visa || mc || amex || discover || jcb || diners || unionpay || maestro
}


const IBAN_LEN: &[(&str, usize)] = &[
    ("AD", 24), ("AE", 23), ("AL", 28), ("AT", 20), ("AZ", 28), ("BA", 20), ("BE", 16), ("BG", 22), ("BH", 22), ("BI", 27), ("BR", 29), ("BY", 28), ("CH", 21), ("CR", 22), ("CY", 28), ("CZ", 24),
    ("DE", 22), ("DJ", 27), ("DK", 18), ("DO", 28), ("EE", 20), ("EG", 29), ("ES", 24), ("FI", 18), ("FK", 18), ("FO", 18), ("FR", 27), ("GB", 22), ("GE", 22), ("GI", 23), ("GL", 18), ("GR", 27),
    ("GT", 28), ("HR", 21), ("HU", 28), ("IE", 22), ("IL", 23), ("IQ", 23), ("IS", 26), ("IT", 27), ("JO", 30), ("KW", 30), ("KZ", 20), ("LB", 28), ("LC", 32), ("LI", 21), ("LT", 20), ("LU", 20),
    ("LV", 21), ("LY", 25), ("MC", 27), ("MD", 24), ("ME", 22), ("MK", 19), ("MN", 20), ("MR", 27), ("MT", 31), ("MU", 30), ("NI", 28), ("NL", 18), ("NO", 15), ("OM", 23), ("PK", 24), ("PL", 28),
    ("PS", 29), ("PT", 25), ("QA", 29), ("RO", 24), ("RS", 22), ("RU", 33), ("SA", 24), ("SC", 31), ("SD", 18), ("SE", 24), ("SI", 19), ("SK", 24), ("SM", 27), ("SO", 23), ("ST", 25), ("SV", 28),
    ("TL", 23), ("TN", 24), ("TR", 26), ("UA", 29), ("VA", 22), ("VG", 24), ("XK", 20), ("YE", 30),
];

fn iban_ok(s: &[u8]) -> bool {
    let up: Vec<u8> = s.iter().map(u8::to_ascii_uppercase).collect();
    if up.len() < 15 || !up[..2].iter().all(u8::is_ascii_uppercase) || !up[2..4].iter().all(u8::is_ascii_digit) {
        return false;
    }
    let cc = std::str::from_utf8(&up[..2]).unwrap_or("");
    match IBAN_LEN.iter().find(|(c, _)| *c == cc) {
        Some((_, n)) if *n == up.len() => {}
        _ => return false,
    }
    let mut rem: u32 = 0;
    for &b in up[4..].iter().chain(&up[..4]) {
        let v = if b.is_ascii_digit() { u32::from(b - b'0') } else { u32::from(b - b'A') + 10 };
        rem = if v >= 10 { (rem * 100 + v) % 97 } else { (rem * 10 + v) % 97 };
    }
    rem == 1
}


fn calling_code_ok(d: &[u32]) -> bool {
    let n = |k: usize| d.iter().take(k).fold(0u32, |a, &x| a * 10 + x);
    let c1 = n(1);
    let c2 = n(2);
    let c3 = n(3);
    if matches!(c1, 1 | 7) {
        return true;
    }
    const TWO: &[u32] = &[20, 27, 30, 31, 32, 33, 34, 36, 39, 40, 41, 43, 44, 45, 46, 47, 48, 49, 51, 52, 53, 54, 55, 56, 57, 58, 60, 61, 62, 63, 64, 65, 66, 81, 82, 84, 86, 90, 91, 92, 93, 94, 95, 98];
    if TWO.contains(&c2) {
        return true;
    }
    matches!(c3, 211 | 212 | 213 | 216 | 218 | 220..=258 | 260..=269 | 290 | 291 | 297..=299 | 350..=359 | 370..=389 | 420 | 421 | 423 | 500..=509 | 590..=599 | 670 | 672..=683 | 685..=692 | 850 | 852 | 853 | 855 | 856 | 870 | 880 | 886 | 960..=968 | 970..=977 | 992..=996 | 998)
}


fn ipv4_public(s: &str) -> bool {
    let parts: Vec<u32> = s.split('.').filter_map(|p| if p.len() <= 3 && !(p.len() > 1 && p.starts_with('0')) { p.parse().ok() } else { None }).collect();
    if parts.len() != 4 || parts.iter().any(|&p| p > 255) {
        return false;
    }
    let (a, b, c) = (parts[0], parts[1], parts[2]);
    let private = a == 0 || a == 10 || a == 127 || a >= 224 || (a == 100 && (64..=127).contains(&b)) || (a == 169 && b == 254) || (a == 172 && (16..=31).contains(&b)) || (a == 192 && b == 168) || (a == 192 && b == 0 && c <= 2) || (a == 198 && (b == 18 || b == 19)) || (a == 198 && b == 51 && c == 100) || (a == 203 && b == 0 && c == 113);
    // A dotted quad that is really a version number: all parts small.
    // Dotted numbers that start with 0, 1 or 2 are overwhelmingly OIDs and versions, not hosts.
    let looks_like_version = a <= 2 || (a < 8 && parts.iter().all(|&p| p < 30));
    !private && !looks_like_version
}

fn ipv6_global(s: &str) -> bool {
    let Ok(ip) = s.parse::<std::net::Ipv6Addr>() else { return false };
    let first = ip.segments()[0];
    (0x2000..=0x3fff).contains(&first) && first != 0x2001 || (first == 0x2001 && ip.segments()[1] != 0x0db8)
}


fn ssn_ok(d: &[u32]) -> bool {
    let area = d[0] * 100 + d[1] * 10 + d[2];
    let group = d[3] * 10 + d[4];
    let serial = d[5] * 1000 + d[6] * 100 + d[7] * 10 + d[8];
    area != 0 && area != 666 && area < 900 && group != 0 && serial != 0 && !(area == 78 && group == 5 && serial == 1120) && !(area == 219 && group == 9 && serial == 9999)
}

/// The spans of `\b[A-Z]{2} ?\d{2} ?\d{2} ?\d{2} ?[A-D]\b`: a fixed shape, walked
/// from uppercase-led candidates instead of searched for over the whole payload.
fn find_nino(data: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        if !data[i].is_ascii_uppercase() || (i > 0 && is_word(data[i - 1])) || !data.get(i + 1).is_some_and(u8::is_ascii_uppercase) {
            i += 1;
            continue;
        }
        let mut j = i + 2;
        let mut shape = true;
        for _ in 0..3 {
            if data.get(j) == Some(&b' ') {
                j += 1;
            }
            if !(data.get(j).is_some_and(u8::is_ascii_digit) && data.get(j + 1).is_some_and(u8::is_ascii_digit)) {
                shape = false;
                break;
            }
            j += 2;
        }
        if data.get(j) == Some(&b' ') {
            j += 1;
        }
        if shape && data.get(j).is_some_and(|b| matches!(b, b'A'..=b'D')) && data.get(j + 1).is_none_or(|&b| !is_word(b)) {
            out.push((i, j + 1));
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// The spans of `\b\d{6}[+\-A-FU-Y]\d{3}[0-9A-Y]\b`, walked from digit runs.
fn find_hetu(data: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        if !data[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < data.len() && data[i].is_ascii_digit() {
            i += 1;
        }
        if (start > 0 && is_word(data[start - 1])) || i - start < 6 {
            continue;
        }
        let Some(&sep) = data.get(start + 6) else { continue };
        if !matches!(sep, b'+' | b'-' | b'A'..=b'F' | b'U'..=b'Y') {
            continue;
        }
        let tail = &data[start + 7..];
        if tail.len() < 4 || !tail[..3].iter().all(u8::is_ascii_digit) || !matches!(tail[3], b'0'..=b'9' | b'A'..=b'Y') {
            continue;
        }
        let end = start + 11;
        if data.get(end).is_some_and(|&b| is_word(b)) {
            continue;
        }
        out.push((start, end));
        i = end;
    }
    out
}

/// The spans of `(?-u:\b)[A-Za-z]{2}\d{2}[ A-Za-z0-9]{8,}`: two letters, two digits
/// and a greedy tail, walked instead of searched for over the whole payload.
fn find_iban(data: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let bounded = i == 0 || !is_word(data[i - 1]);
        if bounded
            && data[i].is_ascii_alphabetic()
            && data.get(i + 1).is_some_and(u8::is_ascii_alphabetic)
            && data.get(i + 2).is_some_and(u8::is_ascii_digit)
            && data.get(i + 3).is_some_and(u8::is_ascii_digit)
        {
            let mut end = i + 4;
            while end < data.len() && (data[end].is_ascii_alphanumeric() || data[end] == b' ') {
                end += 1;
            }
            if end - i - 4 >= 8 {
                out.push((i, end));
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn nino_ok(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 9 {
        return false;
    }
    let bad_first = |c: u8| matches!(c, b'D' | b'F' | b'I' | b'Q' | b'U' | b'V');
    if bad_first(b[0]) || bad_first(b[1]) || b[1] == b'O' || !b[2..8].iter().all(u8::is_ascii_digit) || !matches!(b[8], b'A'..=b'D') {
        return false;
    }
    !matches!(&s[..2], "BG" | "GB" | "NK" | "KN" | "TN" | "NT" | "ZZ")
}

fn cpf_ok(d: &[u32]) -> bool {
    if d.len() != 11 || d.iter().all(|&x| x == d[0]) {
        return false;
    }
    let c1 = (weighted(&d[..9], &[10, 9, 8, 7, 6, 5, 4, 3, 2]) * 10 % 11) % 10;
    let c2 = (weighted(&d[..10], &[11, 10, 9, 8, 7, 6, 5, 4, 3, 2]) * 10 % 11) % 10;
    d[9] == c1 && d[10] == c2
}

fn cnpj_ok(d: &[u32]) -> bool {
    if d.len() != 14 || d.iter().all(|&x| x == d[0]) {
        return false;
    }
    let f = |n: u32| if n % 11 < 2 { 0 } else { 11 - n % 11 };
    let c1 = f(weighted(&d[..12], &[5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2]));
    let c2 = f(weighted(&d[..13], &[6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2]));
    d[12] == c1 && d[13] == c2
}

const DNI_LETTERS: &[u8] = b"TRWAGMYFPDXBNJZSQVHLCKE";

fn dni_ok(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 9 && b[..8].iter().all(u8::is_ascii_digit) && s[..8].parse::<u32>().is_ok_and(|n| DNI_LETTERS[(n % 23) as usize] == b[8])
}

fn nie_ok(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 9 || !matches!(b[0], b'X' | b'Y' | b'Z') || !b[1..8].iter().all(u8::is_ascii_digit) {
        return false;
    }
    let lead = u32::from(b[0] - b'X');
    format!("{lead}{}", &s[1..8]).parse::<u32>().is_ok_and(|n| DNI_LETTERS[(n % 23) as usize] == b[8])
}

fn nir_ok(s: &str) -> bool {
    // Corsica writes 2A and 2B where a department number would have digits.
    let mut body = s[..13].to_string();
    let mut corsica = 0u64;
    if let Some(i) = body.find(['A', 'B']) {
        if i != 5 {
            return false;
        }
        corsica = if &body[i..=i] == "A" { 1_000_000 } else { 2_000_000 };
        body.replace_range(i..=i, "0");
    }
    let Ok(n) = body.parse::<u64>() else { return false };
    let Ok(key) = s[13..].parse::<u64>() else { return false };
    let b = s.as_bytes();
    let month = u32::from((b[3] - b'0') * 10 + (b[4] - b'0'));
    // The month is 01 to 12, or 20 and up for a person whose month is not known.
    matches!(b[0], b'1' | b'2') && ((1..=12).contains(&month) || month >= 20) && key == 97 - (n - corsica) % 97
}

fn codice_fiscale_ok(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 16 {
        return false;
    }
    const ODD_LETTER: [u32; 26] = [1, 0, 5, 7, 9, 13, 15, 17, 19, 21, 2, 4, 18, 20, 11, 3, 6, 8, 12, 14, 16, 10, 22, 25, 24, 23];
    const ODD_DIGIT: [u32; 10] = [1, 0, 5, 7, 9, 13, 15, 17, 19, 21];
    let mut sum = 0;
    for (i, &c) in b[..15].iter().enumerate() {
        let v = if i % 2 == 0 {
            if c.is_ascii_digit() { ODD_DIGIT[(c - b'0') as usize] } else if c.is_ascii_uppercase() { ODD_LETTER[(c - b'A') as usize] } else { return false }
        } else if c.is_ascii_digit() {
            u32::from(c - b'0')
        } else if c.is_ascii_uppercase() {
            u32::from(c - b'A')
        } else {
            return false;
        };
        sum += v;
    }
    b[15] == b'A' + (sum % 26) as u8
}

fn bsn_ok(d: &[u32]) -> bool {
    if d.len() != 9 || d.iter().all(|&x| x == 0) {
        return false;
    }
    let s: i64 = d.iter().enumerate().map(|(i, &x)| if i == 8 { -(x as i64) } else { (9 - i as i64) * x as i64 }).sum();
    s % 11 == 0 && s != 0
}

fn personnummer_ok(d: &[u32]) -> bool {
    // Ten digits: yymmddnnnc, with day + 60 for a coordination number.
    if d.len() != 10 || !luhn(d) {
        return false;
    }
    let (m, day) = (d[2] * 10 + d[3], d[4] * 10 + d[5]);
    let day = if day > 60 { day - 60 } else { day };
    (1..=12).contains(&m) && (1..=31).contains(&day)
}

fn resident_id_ok(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 18 || !b[..17].iter().all(u8::is_ascii_digit) || b[0] == b'0' {
        return false;
    }
    let d = digits(&b[..17]);
    let w = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
    let code = b"10X98765432"[(weighted(&d, &w) % 11) as usize];
    let y = d[6] * 1000 + d[7] * 100 + d[8] * 10 + d[9];
    code == b[17].to_ascii_uppercase() && (1900..=2100).contains(&y) && valid_date(y, d[10] * 10 + d[11], d[12] * 10 + d[13])
}

fn steuer_id_ok(d: &[u32]) -> bool {
    if d.len() != 11 || d[0] == 0 {
        return false;
    }
    let mut counts = [0u32; 10];
    for &x in &d[..10] {
        counts[x as usize] += 1;
    }
    let repeated = counts.iter().filter(|&&c| c >= 2).count();
    if repeated != 1 || counts.iter().any(|&c| c > 3) {
        return false;
    }
    let mut product = 10;
    for &x in &d[..10] {
        let mut sum = (x + product) % 10;
        if sum == 0 {
            sum = 10;
        }
        product = (2 * sum) % 11;
    }
    let check = if 11 - product == 10 { 0 } else { 11 - product };
    d[10] == check
}

fn pesel_ok(d: &[u32]) -> bool {
    d.len() == 11 && d[10] == (10 - weighted(&d[..10], &[1, 3, 7, 9, 1, 3, 7, 9, 1, 3]) % 10) % 10
}

fn tfn_ok(d: &[u32]) -> bool {
    match d.len() {
        9 => weighted(d, &[1, 4, 3, 7, 5, 8, 6, 9, 10]) % 11 == 0,
        8 => weighted(d, &[10, 7, 8, 4, 6, 3, 5, 1]) % 11 == 0,
        _ => false,
    }
}

fn my_number_ok(d: &[u32]) -> bool {
    if d.len() != 12 {
        return false;
    }
    let mut sum = 0;
    for n in 1..=11usize {
        let p = d[11 - n];
        let q = if n <= 6 { n as u32 + 1 } else { n as u32 - 5 };
        sum += p * q;
    }
    let r = sum % 11;
    d[11] == if r <= 1 { 0 } else { 11 - r }
}

fn rrn_ok(d: &[u32]) -> bool {
    if d.len() != 13 || !(1..=8).contains(&d[6]) {
        return false;
    }
    let (m, day) = (d[2] * 10 + d[3], d[4] * 10 + d[5]);
    let century = match d[6] {
        1 | 2 | 5 | 6 => 1900,
        3 | 4 | 7 | 8 => 2000,
        _ => 1800,
    };
    valid_date(century + d[0] * 10 + d[1], m, day) && d[12] == (11 - weighted(&d[..12], &[2, 3, 4, 5, 6, 7, 8, 9, 2, 3, 4, 5]) % 11) % 10
}

fn nric_ok(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 9 || !matches!(b[0], b'S' | b'T' | b'F' | b'G' | b'M') || !b[1..8].iter().all(u8::is_ascii_digit) {
        return false;
    }
    let d = digits(&b[1..8]);
    let mut sum = weighted(&d, &[2, 7, 6, 5, 4, 3, 2]);
    if matches!(b[0], b'T' | b'G') {
        sum += 4;
    } else if b[0] == b'M' {
        sum += 3;
    }
    let table: &[u8] = match b[0] {
        b'S' | b'T' => b"JZIHGFEDCBA",
        b'F' | b'G' => b"XWUTRQPNMLK",
        _ => b"KLJNPQRTUWX",
    };
    let idx = (sum % 11) as usize;
    // M numbers count from the other end of the table.
    let letter = if b[0] == b'M' { table[10 - idx] } else { table[idx] };
    letter == b[8]
}

fn fnr_ok(d: &[u32]) -> bool {
    if d.len() != 11 {
        return false;
    }
    let k = |sum: u32| match 11 - sum % 11 {
        11 => Some(0),
        10 => None,
        v => Some(v),
    };
    let k1 = k(weighted(&d[..9], &[3, 7, 6, 1, 8, 9, 4, 5, 2]));
    let mut with = d[..10].to_vec();
    if let Some(v) = k1 {
        with[9] = v;
    }
    let k2 = k(weighted(&with, &[5, 4, 3, 2, 7, 6, 5, 4, 3, 2]));
    let (day, month) = (d[0] * 10 + d[1], d[2] * 10 + d[3]);
    // A D-number adds 4 to the first digit, an H-number adds 4 to the month's.
    k1 == Some(d[9]) && k2 == Some(d[10]) && (1..=71).contains(&day) && ((1..=12).contains(&month) || (41..=52).contains(&month))
}

fn hetu_ok(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 11 || !matches!(b[6], b'+' | b'-' | b'A'..=b'F' | b'U'..=b'Y') || !b[..6].iter().all(u8::is_ascii_digit) || !b[7..10].iter().all(u8::is_ascii_digit) {
        return false;
    }
    let n: u64 = format!("{}{}", &s[..6], &s[7..10]).parse().unwrap_or(0);
    let (day, month) = (digits(&b[..2]), digits(&b[2..4]));
    let (day, month) = (day[0] * 10 + day[1], month[0] * 10 + month[1]);
    b"0123456789ABCDEFHJKLMNPRSTUVWXY"[(n % 31) as usize] == b[10].to_ascii_uppercase() && (1..=31).contains(&day) && (1..=12).contains(&month)
}

fn tc_kimlik_ok(d: &[u32]) -> bool {
    if d.len() != 11 || d[0] == 0 {
        return false;
    }
    let odd: u32 = d[0] + d[2] + d[4] + d[6] + d[8];
    let even: u32 = d[1] + d[3] + d[5] + d[7];
    let c10 = (odd * 7 + 10 * 100 - even) % 10;
    let c11 = d[..10].iter().sum::<u32>() % 10;
    d[9] == c10 && d[10] == c11
}

fn rut_ok(s: &str) -> bool {
    let clean: Vec<u8> = s.bytes().filter(|b| *b != b'.' && *b != b'-').collect();
    if clean.len() < 8 || clean.len() > 9 {
        return false;
    }
    let (body, check) = clean.split_at(clean.len() - 1);
    if !body.iter().all(u8::is_ascii_digit) {
        return false;
    }
    let mut sum = 0u32;
    for (i, &c) in body.iter().rev().enumerate() {
        sum += u32::from(c - b'0') * (2 + (i as u32 % 6));
    }
    let r = 11 - sum % 11;
    let want = match r {
        11 => b'0',
        10 => b'K',
        v => b'0' + v as u8,
    };
    check[0].to_ascii_uppercase() == want
}

fn curp_ok(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 18 {
        return false;
    }
    const DICT: &[u8] = "0123456789ABCDEFGHIJKLMN-OPQRSTUVWXYZ".as_bytes();
    let mut sum = 0u32;
    for (i, &c) in b[..17].iter().enumerate() {
        let Some(v) = DICT.iter().position(|&d| d == c) else { return false };
        sum += v as u32 * (18 - i as u32);
    }
    let d = digits(&b[4..10]);
    b[17] - b'0' == ((10 - sum % 10) % 10) as u8 && valid_date(2000, d[2] * 10 + d[3], d[4] * 10 + d[5])
}

/// Indonesian NIK (`PPKKCC DDMMYY NNNN`): an existing province code, a real birth
/// date (day + 40 marks a woman), and a nonzero serial. It has no check digit.
fn nik_ok(d: &[u32]) -> bool {
    const PROVINCES: [u32; 38] = [11, 12, 13, 14, 15, 16, 17, 18, 19, 21, 31, 32, 33, 34, 35, 36, 51, 52, 53, 61, 62, 63, 64, 65, 71, 72, 73, 74, 75, 76, 81, 82, 91, 92, 93, 94, 95, 96];
    if d.len() != 16 || !PROVINCES.contains(&(d[0] * 10 + d[1])) {
        return false;
    }
    let day = d[6] * 10 + d[7];
    let day = if day > 40 { day - 40 } else { day };
    let (month, year) = (d[8] * 10 + d[9], d[10] * 10 + d[11]);
    let max = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 => 29,
        2 => 28,
        _ => return false,
    };
    (1..=max).contains(&day) && d[12..16].iter().any(|&x| x != 0)
}

/// NHS number: weights 10 down to 2 over the first nine digits; the check is 11 - sum
/// mod 11, where 11 becomes 0 and 10 is not a valid number.
fn nhs_ok(d: &[u32]) -> bool {
    if d.len() != 10 {
        return false;
    }
    let sum: u32 = d[..9].iter().enumerate().map(|(i, &x)| x * (10 - i as u32)).sum();
    let check = 11 - sum % 11;
    let check = if check == 11 { 0 } else { check };
    check != 10 && check == d[9]
}

const B58: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

/// Bitcoin base58 address (1... or 3...): the payload's last four bytes are the first
/// four of SHA-256(SHA-256(payload)).
fn btc_ok(s: &str) -> bool {
    use sha2::{Digest, Sha256};
    let mut num: Vec<u8> = Vec::new(); // big-endian accumulator
    for c in s.bytes() {
        let Some(v) = B58.iter().position(|&b| b == c) else { return false };
        let mut carry = v as u32;
        for byte in num.iter_mut().rev() {
            let x = u32::from(*byte) * 58 + carry;
            *byte = x as u8;
            carry = x >> 8;
        }
        while carry > 0 {
            num.insert(0, carry as u8);
            carry >>= 8;
        }
    }
    let mut decoded = vec![0u8; s.bytes().take_while(|&b| b == b'1').count()];
    decoded.extend(num);
    if decoded.len() != 25 || !matches!(decoded[0], 0 | 5) {
        return false;
    }
    let (payload, check) = decoded.split_at(21);
    let hash = Sha256::digest(Sha256::digest(payload));
    hash[..4] == *check
}

/// Swiss AHV/AVS number: 756 plus 10 digits, the last an EAN-13 check digit.
fn ahv_ok(d: &[u32]) -> bool {
    d.len() == 13 && d[0] == 7 && d[1] == 5 && d[2] == 6 && {
        let sum: u32 = d[..12].iter().enumerate().map(|(i, &x)| if i % 2 == 0 { x } else { 3 * x }).sum();
        (10 - sum % 10) % 10 == d[12]
    }
}

/// Belgian national number: check = 97 - (first nine digits mod 97), 97 written as 97.
fn belgian_ok(d: &[u32]) -> bool {
    if d.len() != 11 {
        return false;
    }
    let head: u64 = d[..9].iter().fold(0, |n, &x| n * 10 + u64::from(x));
    let check = d[9] * 10 + d[10];
    let expected = 97 - (head % 97);
    check == expected as u32 || (head % 97 == 0 && check == 97)
}

/// Portuguese NIF: mod 11 with weights 9 down to 2; 0 for a remainder under 2.
fn pt_nif_ok(d: &[u32]) -> bool {
    if d.len() != 9 {
        return false;
    }
    let sum: u32 = d[..8].iter().enumerate().map(|(i, &x)| x * (9 - i as u32)).sum();
    let r = sum % 11;
    let check = if r < 2 { 0 } else { 11 - r };
    check == d[8]
}

/// Thai national ID: weighted sum with weights 13 down to 2, check = (11 - r) mod 10.
fn thai_id_ok(d: &[u32]) -> bool {
    if d.len() != 13 {
        return false;
    }
    let sum: u32 = d[..12].iter().enumerate().map(|(i, &x)| x * (13 - i as u32)).sum();
    (11 - sum % 11) % 10 == d[12]
}

/// Taiwan TDC: the letter is two digits (A=10 ... I=34, O=35, ...), weighted 1 and 9,
/// the following digits 8 down to 1, and the check digit makes the sum divisible by 10.
fn tw_letter(b: u8) -> Option<u32> {
    Some(match b {
        b'A'..=b'H' => 10 + u32::from(b - b'A'),
        b'I' => 34,
        b'J'..=b'N' => 18 + u32::from(b - b'J'),
        b'O' => 35,
        b'P'..=b'V' => 23 + u32::from(b - b'P'),
        b'W' => 32,
        b'X' => 30,
        b'Y' => 31,
        b'Z' => 33,
        _ => return None,
    })
}

fn tdc_ok(letter: u8, d: &[u32]) -> bool {
    let Some(v) = tw_letter(letter) else { return false };
    if d.len() != 9 {
        return false;
    }
    let mut sum = (v / 10) + (v % 10) * 9;
    for (i, &x) in d[..8].iter().enumerate() {
        sum += x * (8 - i as u32);
    }
    sum += d[8];
    sum % 10 == 0
}

fn sa_id_ok(d: &[u32]) -> bool {
    d.len() == 13 && luhn(d) && valid_date(2000, d[2] * 10 + d[3], d[4] * 10 + d[5])
}

/// A value that is only type words (`String`, `Option String`) is code, not a person.
fn value_is_a_type(value: &str) -> bool {
    const TYPE_WORDS: &[&str] = &[
        "String", "Vec", "Option", "Result", "HashMap", "BTreeMap", "Boolean", "Integer", "Object", "Array", "Date", "Path",
        "Text", "Error", "Type", "Value", "Number", "Record", "Uuid", "Url", "Json", "Yaml", "Toml", "Config", "Builder",
        "Factory", "Request", "Response", "Data", "Info", "Item", "Entry", "Node", "State", "Status", "Mode", "Kind", "Level",
        "Event", "Message", "Id", "Key", "List", "Map", "Set", "Tree", "Queue", "Stack", "Pool", "Handle", "Ref", "Ptr", "Cell",
    ];
    !value.is_empty() && value.split_whitespace().all(|word| TYPE_WORDS.contains(&word))
}

/// A labelled name whose value is only a type word (`first_name: String`) is code,
/// not a person.
fn name_is_a_type(hit: &str) -> bool {
    value_is_a_type(hit.rsplit([':', '=']).next().unwrap_or(hit).trim().trim_matches(['"', '\'']))
}

/// One capitalized name token: a word, an initial with its period, or a hyphenated or
/// apostrophe compound (`Jean-Luc`, `O'Brien`, `Jürgen`).
const NAME_TOKEN: &str = r"(?:[\p{Lu}]\.|[\p{Lu}][\p{L}\p{M}]*(?:['-][\p{Lu}][\p{L}\p{M}]*)*)";

/// Payloads at least this large scan the detector groups on threads; below it the
/// spawn cost is more than the scan it saves.
const PARALLEL_MIN_BYTES: usize = 8 * 1024;

/// All the detectors, compiled once.
pub struct PiiSet {
    /// Words that mark a run of digits as an identity or card number.
    context: Regex,
    /// The words that turn a passport-shaped number into a passport, in any language.
    passport_context: Regex,
    email: Regex,
    card: Regex,
    phone: Regex,
    ipv4: Regex,
    ipv6: Regex,
    ssn: Regex,
    sin_spaced: Regex,
    nhs: Regex,
    btc: Regex,
    ahv: Regex,
    belgian: Regex,
    tdc: Regex,
    aadhaar: Regex,
    pan: Regex,
    cpf: Regex,
    cnpj: Regex,
    dni: Regex,
    nie: Regex,
    nir: Regex,
    cf: Regex,
    nric: Regex,
    rut: Regex,
    curp: Regex,
    rrn: Regex,
    personnummer: Regex,
    passport: Regex,
    address: Regex,
    honorific_name: Regex,
    labelled_name: Regex,
}

impl Default for PiiSet {
    fn default() -> Self {
        Self::new()
    }
}

fn re(p: &str) -> Regex {
    Regex::new(p).unwrap_or_else(|e| panic!("bad pii pattern {p}: {e}"))
}

impl PiiSet {
    pub fn new() -> Self {
        PiiSet {
            context: re(r"(?i)(?:ssn|\bsin\b|social|insurance|national|\btax|\btin\b|citizen|identity|identification|passport|aadhaar|\bcpf|cnpj|\bbsn|\btfn|pesel|\brrn|nric|hetu|curp|\brut\b|kimlik|personnummer|steuer|fiscal|codice|resident|my.?number|\bnir\b|\bfnr\b|\bnik\b|\bnif\b|\bahv\b|\btdc\b|thai|israel|belgian|id[_ -]?(?:number|no|num)|card|credit|debit|visa|mastercard|amex|payment|\bpan\b|\bcc\b)"),
            email: re(r"(?-u:\b)[A-Za-z0-9._%+\-]{1,64}@(?:[A-Za-z0-9](?:[A-Za-z0-9\-]{0,61}[A-Za-z0-9])?\.)+[A-Za-z]{2,24}(?-u:\b)"),
            card: re(r"(?-u:\b)\d(?:[ \-]?\d){12,18}(?-u:\b)"),
            phone: re(r"\+[1-9](?:[ .\-()]{0,2}\d){7,14}"),
            ipv4: re(r"(?-u:\b)(?:\d{1,3}\.){3}\d{1,3}(?-u:\b)"),
            ipv6: re(r"(?i)(?-u:\b)(?:[0-9a-f]{1,4}:){2,7}[0-9a-f]{1,4}(?-u:\b)|(?i)(?-u:\b)(?:[0-9a-f]{1,4}:){1,7}:(?:[0-9a-f]{1,4}(?::[0-9a-f]{1,4}){0,6})?"),
            ssn: re(r"(?-u:\b)\d{3}-\d{2}-\d{4}(?-u:\b)"),
            sin_spaced: re(r"(?-u:\b)\d{3}[ \-]\d{3}[ \-]\d{3}(?-u:\b)"),
            nhs: re(r"(?-u:\b)\d{3}[ -]\d{3}[ -]\d{4}(?-u:\b)"),
            btc: re(r"(?-u:\b)[13][1-9A-HJ-NP-Za-km-z]{25,34}(?-u:\b)"),
            ahv: re(r"(?-u:\b)756[.\s]?\d{4}[.\s]?\d{4}[.\s]?\d{2}(?-u:\b)"),
            belgian: re(r"(?-u:\b)\d{2}[.\s]\d{2}[.\s]\d{2}[-.\s]\d{3}[-.\s]\d{2}(?-u:\b)"),
            tdc: re(r"(?-u:\b)[A-Z]\d{9}(?-u:\b)"),
            aadhaar: re(r"(?-u:\b)[2-9]\d{3}[ \-]?\d{4}[ \-]?\d{4}(?-u:\b)"),
            pan: re(r"(?-u:\b)[A-Z]{3}[ABCFGHLJPT][A-Z]\d{4}[A-Z](?-u:\b)"),
            cpf: re(r"(?-u:\b)\d{3}\.\d{3}\.\d{3}-\d{2}(?-u:\b)"),
            cnpj: re(r"(?-u:\b)\d{2}\.\d{3}\.\d{3}/\d{4}-\d{2}(?-u:\b)"),
            dni: re(r"(?-u:\b)\d{8}[A-Z](?-u:\b)"),
            nie: re(r"(?-u:\b)[XYZ]\d{7}[A-Z](?-u:\b)"),
            nir: re(r"(?-u:\b)[12] ?\d{2} ?\d{2} ?(?:\d{2}|2[AB]) ?\d{3} ?\d{3} ?\d{2}(?-u:\b)"),
            cf: re(r"(?-u:\b)[A-Z]{6}\d{2}[A-EHLMPR-T]\d{2}[A-Z]\d{3}[A-Z](?-u:\b)"),
            nric: re(r"(?-u:\b)[STFGM]\d{7}[A-Z](?-u:\b)"),
            rut: re(r"(?-u:\b)\d{1,2}\.?\d{3}\.?\d{3}-[\dKk](?-u:\b)"),
            curp: re(r"(?-u:\b)[A-Z]{4}\d{6}[HM][A-Z]{2}[B-DF-HJ-NP-TV-Z]{3}[A-Z0-9]\d(?-u:\b)"),
            rrn: re(r"(?-u:\b)\d{6}-?[1-8]\d{6}(?-u:\b)"),
            personnummer: re(r"(?-u:\b)\d{6}[-+]?\d{4}(?-u:\b)"),
            passport_context: re(r"(?i)(?:passport|passaporte|passeport|reisepass|paspoort|passaporto|паспорт|パスポート|护照)"),
            // Letters + digits, or digits with at most one separator; the digit count is checked in scan.
            passport: re(r"(?-u:\b)(?:[A-Z]{1,2}[ -]?\d{6,9}|\d{1,8}[ -]\d{1,8}|\d{6,9})(?-u:\b)"),
            address: re(r"(?-u:\b)\d{1,5}\s+(?:[A-Z][a-zA-Z]*\s+){1,4}(?:Street|St|Avenue|Ave|Road|Rd|Boulevard|Blvd|Lane|Ln|Drive|Dr|Court|Ct|Way|Place|Pl|Terrace|Ter|Parkway|Pkwy|Circle|Cir|Highway|Hwy|Square|Sq|Loop|Trail|Trl)(?:\s+(?:NE|NW|SE|SW|[NSEW])(?-u:\b))?(?:[, ]+(?:Apt|Suite|Ste|Unit)\.?\s?[A-Za-z0-9-]+| ?# ?[A-Za-z0-9-]+)?(?-u:\b)"),
            // The two alternatives of one name rule, apart so each keeps a literal prefix
            // the regex engine can prefilter on.
            honorific_name: re(&format!(r"(?-u:\b)(?:Mr|Mrs|Ms|Miss|Dr|Prof|Sir|Mx|Herr|Frau|Bapak|Ibu|Pak|Sdr|Sdri)\.?\s+{t}(?:\s+{t}){{0,2}}(?-u:\b)", t = NAME_TOKEN)),
            labelled_name: re(&format!(
                r#"(?-u:\b)(?i:(?:full|legal|first|last|patient|customer|client|employee|holder|emergency[ _]contact)[ _]name)\s*[:=]\s*["']?{t}(?:\s+{t}){{0,2}}["']?(?-u:\b)"#,
                t = NAME_TOKEN
            )),
        }
    }

    /// Does one of the identity words come just before `start`? A bare run of digits is a number in
    /// a table or a constant far more often than an identity, so these kinds need the label.
    fn labelled(&self, data: &[u8], start: usize) -> bool {
        let from = start.saturating_sub(48);
        self.context.is_match(&data[from..start])
    }

    /// Every hit in `data`, sorted by start, overlaps resolved in favour of the more specific kind.
    /// Zero-width characters and homoglyphs are matched through a normalized copy
    /// (hits mapped back), and base64 runs under a data key are decoded and scanned.
    pub fn scan(&self, data: &[u8]) -> Vec<PiiHit> {
        let (normalized, segs) = normalize(data);
        let hits = self.scan_decoded(&normalized);
        if segs.is_empty() {
            return hits;
        }
        let mut all: Vec<PiiHit> = hits
            .into_iter()
            .map(|h| PiiHit { start: original_at(&segs, h.start, data.len()), end: original_at(&segs, h.end, data.len()), ..h })
            .collect();
        // The original too: folding a Cyrillic keyword (`паспорт`) must not lose it.
        all.extend(self.scan_decoded(data));
        resolve(all)
    }

    /// The detectors alone, without the decoding of encoded runs.
    fn scan_plain(&self, data: &[u8]) -> Vec<PiiHit> {
        // The groups below are independent, so a large payload runs them on
        // threads. Below the threshold a thread costs more than it saves.
        let hits = if data.len() >= PARALLEL_MIN_BYTES {
            std::thread::scope(|s| {
                let jobs = [s.spawn(|| self.hits_0(data)), s.spawn(|| self.hits_1(data)), s.spawn(|| self.hits_2(data)), s.spawn(|| self.hits_3(data))];
                let mut hits = Vec::new();
                for job in jobs {
                    hits.extend(job.join().expect("pii scan does not panic"));
                }
                hits
            })
        } else {
            let mut hits = self.hits_0(data);
            hits.extend(self.hits_1(data));
            hits.extend(self.hits_2(data));
            hits.extend(self.hits_3(data));
            hits
        };
        resolve(hits)
    }

    /// The detectors plus the decoding of the base64 runs the structured pass marked:
    /// each run is decoded and scanned, and reported whole with the decoded hit's kind.
    /// The marker itself is never returned.
    fn scan_decoded(&self, data: &[u8]) -> Vec<PiiHit> {
        let mut hits = self.scan_plain(data);
        let mut decoded = Vec::new();
        let mut attempts = 0;
        hits.retain(|h| {
            if h.kind != "encoded" {
                return true;
            }
            if attempts >= 64 {
                return false;
            }
            attempts += 1;
            let run = &data[h.start..h.end];
            let body = run.strip_suffix(b"=").unwrap_or(run);
            let body = body.strip_suffix(b"=").unwrap_or(body);
            let Ok(bytes) = base64::Engine::decode(&base64::engine::general_purpose::STANDARD_NO_PAD, body) else { return false };
            let Ok(text) = std::str::from_utf8(&bytes) else { return false };
            if !text.chars().all(|c| !c.is_control() || matches!(c, '\n' | '\t' | '\r')) {
                return false;
            }
            for d in self.scan_plain(text.as_bytes()) {
                decoded.push(PiiHit { kind: d.kind, region: d.region, start: h.start, end: h.end, confidence: d.confidence });
            }
            false
        });
        hits.extend(decoded);
        hits
    }

    // Detector groups, split for parallel scanning (see `scan`). They are ranges of
    // the one original sequence, so merging them in order keeps the hit order that
    // `resolve` breaks ties by; the split balances each group's measured cost.

    fn hits_0(&self, data: &[u8]) -> Vec<PiiHit> {
        let mut hits = Vec::new();
        let mut push = |kind: &'static str, region: &'static str, start: usize, end: usize, confidence: f32| {
            hits.push(PiiHit { kind, region, start, end, confidence });
        };
        for m in self.email.find_iter(data) {
            let s = text(&m).to_ascii_lowercase();
            let domain = s.rsplit('@').next().unwrap_or("");
            let reserved = domain == "example.com" || domain == "example.org" || domain == "example.net" || domain.ends_with(".example") || domain.ends_with(".test") || domain.ends_with(".invalid") || domain.ends_with(".localhost") || domain.ends_with(".example.com") || domain.ends_with(".example.org");
            if !reserved {
                push("email", "--", m.start(), m.end(), 0.9);
            }
        }
        // Card and the separator shapes are digits joined by separators, so each
        // regex runs on chains of those bytes instead of over the whole payload.
        for_each_chain(data, chain_byte, |slice, from| {
            // A match is at most the slice, so a slice shorter than the pattern's
            // shortest shape cannot hold one; this keeps short chains from paying
            // a regex call each.
            let n = slice.len();
            if n >= 13 {
                for m in self.card.find_iter(slice) {
                    let separated = m.as_bytes().iter().any(|b| matches!(b, b' ' | b'-'));
                    if card_ok(&digits(m.as_bytes())) && (separated || self.labelled(data, from + m.start())) {
                        push("card", "--", from + m.start(), from + m.end(), 0.95);
                    }
                }
            }
            if n >= 11 {
                for m in self.ssn.find_iter(slice) {
                    if ssn_ok(&digits(m.as_bytes())) {
                        push("ssn", "US", from + m.start(), from + m.end(), 0.85);
                    }
                }
                for m in self.sin_spaced.find_iter(slice) {
                    let d = digits(m.as_bytes());
                    if self.labelled(data, from + m.start()) && d[0] != 0 && d[0] != 8 && luhn(&d) {
                        push("sin", "CA", from + m.start(), from + m.end(), 0.8);
                    }
                }
            }
            if n >= 12 {
                for m in self.nhs.find_iter(slice) {
                    if nhs_ok(&digits(m.as_bytes())) {
                        push("nhs", "GB", from + m.start(), from + m.end(), 0.85);
                    }
                }
                for m in self.aadhaar.find_iter(slice) {
                    let d = digits(m.as_bytes());
                    if d.len() == 12 && verhoeff(&d) && m.as_bytes().iter().any(|b| matches!(b, b' ' | b'-')) {
                        push("aadhaar", "IN", from + m.start(), from + m.end(), 0.85);
                    }
                }
            }
            if n >= 10 {
                for m in self.personnummer.find_iter(slice) {
                    let d = digits(m.as_bytes());
                    if d.len() == 10 && personnummer_ok(&d) && m.as_bytes().iter().any(|b| matches!(b, b'-' | b'+')) {
                        push("personnummer", "SE", from + m.start(), from + m.end(), 0.85);
                    }
                }
            }
            if n >= 13 {
                for m in self.rrn.find_iter(slice) {
                    let d = digits(m.as_bytes());
                    if d.len() == 13 && rrn_ok(&d) && m.as_bytes().contains(&b'-') {
                        push("rrn", "KR", from + m.start(), from + m.end(), 0.85);
                    }
                }
            }
        });
        // The national numbers with a check letter or dotted separators, same idea.
        for_each_chain(data, id_chain_byte, |slice, from| {
            let n = slice.len();
            if n >= 13 {
                for m in self.ahv.find_iter(slice) {
                    if ahv_ok(&digits(m.as_bytes())) {
                        push("ahv", "CH", from + m.start(), from + m.end(), 0.85);
                    }
                }
                for m in self.nir.find_iter(slice) {
                    let compact: String = text(&m).chars().filter(|c| *c != ' ').collect();
                    if compact.len() == 15 && nir_ok(&compact) && m.as_bytes().contains(&b' ') {
                        push("nir", "FR", from + m.start(), from + m.end(), 0.8);
                    }
                }
            }
            if n >= 15 {
                for m in self.belgian.find_iter(slice) {
                    if belgian_ok(&digits(m.as_bytes())) {
                        push("national_number", "BE", from + m.start(), from + m.end(), 0.85);
                    }
                }
            }
            if n >= 14 {
                for m in self.cpf.find_iter(slice) {
                    if cpf_ok(&digits(m.as_bytes())) {
                        push("cpf", "BR", from + m.start(), from + m.end(), 0.9);
                    }
                }
            }
            if n >= 18 {
                for m in self.cnpj.find_iter(slice) {
                    if cnpj_ok(&digits(m.as_bytes())) {
                        push("cnpj", "BR", from + m.start(), from + m.end(), 0.9);
                    }
                }
            }
            if n >= 9 {
                for m in self.rut.find_iter(slice) {
                    if rut_ok(&text(&m)) {
                        push("rut", "CL", from + m.start(), from + m.end(), 0.7);
                    }
                }
            }
            if n >= 7 {
                for m in self.ipv4.find_iter(slice) {
                    let abs = from + m.start();
                    // Part of a longer dotted number (an OID, a version) is not an address.
                    let glued = abs > 0 && (data[abs - 1] == b'.' || data[abs - 1].is_ascii_digit()) || data.get(from + m.end()).is_some_and(|c| *c == b'.' && data.get(from + m.end() + 1).is_some_and(u8::is_ascii_digit));
                    if !glued && ipv4_public(&text(&m)) {
                        push("ipv4", "--", abs, from + m.end(), 0.6);
                    }
                }
            }
        });
        // Every address the validator keeps starts in 2000::/3, so it holds a
        // digit and its chain is found by the digit-start scan.
        for_each_chain(data, ipv6_chain_byte, |slice, from| {
            for m in self.ipv6.find_iter(slice) {
                if ipv6_global(&text(&m)) {
                    push("ipv6", "--", from + m.start(), from + m.end(), 0.6);
                }
            }
        });
        hits
    }

    fn hits_1(&self, data: &[u8]) -> Vec<PiiHit> {
        let mut hits = Vec::new();
        let mut push = |kind: &'static str, region: &'static str, start: usize, end: usize, confidence: f32| {
            hits.push(PiiHit { kind, region, start, end, confidence });
        };
        // An IBAN is written in groups of four with single spaces, so it is read from its country
        // code for exactly the length that country uses.
        for (start, stop) in find_iban(data) {
            let b = &data[start..stop];
            let cc = std::str::from_utf8(&b[..2]).unwrap_or("").to_ascii_uppercase();
            let Some((_, want)) = IBAN_LEN.iter().find(|(c, _)| *c == cc) else { continue };
            let (mut compact, mut end) = (Vec::new(), 0);
            for (i, &c) in b.iter().enumerate() {
                if c.is_ascii_alphanumeric() {
                    compact.push(c);
                    if compact.len() == *want {
                        end = i + 1;
                        break;
                    }
                } else if c != b' ' || (i > 0 && b[i - 1] == b' ') {
                    break;
                }
            }
            let after_ok = data.get(start + end).is_none_or(|c| !c.is_ascii_alphanumeric());
            if end > 0 && after_ok && iban_ok(&compact) {
                push("iban", "--", start, start + end, 0.97);
            }
        }
        for (start, end) in find_nino(data) {
            let compact: String = data[start..end].iter().filter(|b| **b != b' ').map(|&b| b as char).collect();
            if nino_ok(&compact) {
                push("nino", "GB", start, end, 0.85);
            }
        }
        // Runs of digits of a fixed length: one pass serves every length, and each
        // length keeps its own validators.
        let mut i = 0;
        while i < data.len() {
            if !data[i].is_ascii_digit() {
                i += 1;
                continue;
            }
            let start = i;
            while i < data.len() && data[i].is_ascii_digit() {
                i += 1;
            }
            let end = i;
            let bytes = &data[start..end];
            let before_ok = start == 0 || !is_word(data[start - 1]);
            // \d{17}[\dXx] with a boundary after the X: a 17-digit run closed by X/x.
            if bytes.len() == 17 && before_ok && matches!(data.get(end), Some(b'X' | b'x')) && data.get(end + 1).is_none_or(|&b| !is_word(b)) {
                let s = std::str::from_utf8(&data[start..end + 1]).unwrap_or("");
                if resident_id_ok(&s.to_ascii_uppercase()) {
                    push("resident_id", "CN", start, end + 1, 0.9);
                }
            }
            if !before_ok || data.get(end).is_some_and(|&b| is_word(b)) {
                continue;
            }
            match bytes.len() {
                9 => {
                    if !self.labelled(data, start) {
                        continue;
                    }
                    let d = digits(bytes);
                    if d[0] != 0 && d[0] != 8 && luhn(&d) {
                        push("sin", "CA", start, end, 0.6);
                    } else if bsn_ok(&d) {
                        push("bsn", "NL", start, end, 0.55);
                    } else if tfn_ok(&d) {
                        push("tfn", "AU", start, end, 0.5);
                    } else if pt_nif_ok(&d) {
                        push("nif", "PT", start, end, 0.5);
                    } else if luhn(&d) {
                        push("israel_id", "IL", start, end, 0.5);
                    }
                }
                10 => {
                    if !self.labelled(data, start) {
                        continue;
                    }
                    let d = digits(bytes);
                    if personnummer_ok(&d) {
                        push("personnummer", "SE", start, end, 0.55);
                    } else if nhs_ok(&d) {
                        push("nhs", "GB", start, end, 0.5);
                    }
                }
                11 => {
                    if !self.labelled(data, start) {
                        continue;
                    }
                    let d = digits(bytes);
                    if pesel_ok(&d) {
                        push("pesel", "PL", start, end, 0.5);
                    } else if steuer_id_ok(&d) {
                        push("steuer_id", "DE", start, end, 0.5);
                    } else if fnr_ok(&d) {
                        push("fnr", "NO", start, end, 0.5);
                    } else if tc_kimlik_ok(&d) {
                        push("tc_kimlik", "TR", start, end, 0.5);
                    }
                }
                12 => {
                    if !self.labelled(data, start) {
                        continue;
                    }
                    let d = digits(bytes);
                    if d[0] >= 2 && verhoeff(&d) {
                        push("aadhaar", "IN", start, end, 0.6);
                    } else if my_number_ok(&d) {
                        push("my_number", "JP", start, end, 0.5);
                    }
                }
                13 => {
                    if !self.labelled(data, start) {
                        continue;
                    }
                    let d = digits(bytes);
                    if rrn_ok(&d) {
                        push("rrn", "KR", start, end, 0.6);
                    } else if sa_id_ok(&d) {
                        push("sa_id", "ZA", start, end, 0.55);
                    } else if thai_id_ok(&d) {
                        push("thai_id", "TH", start, end, 0.55);
                    }
                }
                14 => {
                    if self.labelled(data, start) && cnpj_ok(&digits(bytes)) {
                        push("cnpj", "BR", start, end, 0.6);
                    }
                }
                15 => {
                    if self.labelled(data, start) && nir_ok(std::str::from_utf8(bytes).unwrap_or("")) {
                        push("nir", "FR", start, end, 0.5);
                    }
                }
                16 => {
                    if self.labelled(data, start) && nik_ok(&digits(bytes)) {
                        push("nik", "ID", start, end, 0.6);
                    }
                }
                18 => {
                    let s = std::str::from_utf8(bytes).unwrap_or("");
                    if resident_id_ok(&s.to_ascii_uppercase()) {
                        push("resident_id", "CN", start, end, 0.9);
                    }
                }
                _ => {}
            }
        }
        hits
    }

    /// Passport-shaped spans that a passport word sits just before or just after. Only
    /// windows around those words are searched: a shape is at most 17 bytes and the
    /// window is wider than the 40/20-byte context rules, so every qualifying match is
    /// inside one.
    fn find_passports(&self, data: &[u8]) -> Vec<(usize, usize)> {
        let mut spans = Vec::new();
        for c in self.passport_context.find_iter(data) {
            let from = c.start().saturating_sub(41);
            let to = (c.end() + 61).min(data.len());
            for m in self.passport.find_iter(&data[from..to]) {
                let (start, end) = (from + m.start(), from + m.end());
                if (start == from && from > 0) || (end == to && to < data.len()) {
                    continue;
                }
                let ndigits = m.as_bytes().iter().filter(|b| b.is_ascii_digit()).count();
                let before = self.passport_context.is_match(&data[start.saturating_sub(40)..start]);
                let after = self.passport_context.is_match(&data[end..(end + 20).min(data.len())]);
                if (6..=9).contains(&ndigits) && (before || after) {
                    spans.push((start, end));
                }
            }
        }
        spans.sort_unstable();
        spans.dedup();
        spans
    }

    /// Shapes that are exactly one ASCII word run between two `\b`s: a match can only be
    /// the whole run, so one pass over runs replaces each pattern's whole-payload search.
    /// The gate in each arm is only a superset of its pattern's shape and the pattern's
    /// own regex still decides, so the match set cannot change.
    fn hits_word_shapes(&self, data: &[u8], push: &mut impl FnMut(&'static str, &'static str, usize, usize, f32)) {
        let mut i = 0;
        while i < data.len() {
            if !is_word(data[i]) {
                i += 1;
                continue;
            }
            let start = i;
            while i < data.len() && is_word(data[i]) {
                i += 1;
            }
            let b = &data[start..i];
            let s = || std::str::from_utf8(b).unwrap_or("");
            match b.len() {
                // \d{8}[A-Z], [XYZ]\d{7}[A-Z], [STFGM]\d{7}[A-Z]
                9 if b[8].is_ascii_uppercase() && b[1..8].iter().all(u8::is_ascii_digit) => {
                    if b[0].is_ascii_digit() {
                        if self.dni.is_match(b) && dni_ok(s()) {
                            push("dni", "ES", start, i, 0.6);
                        }
                    } else if matches!(b[0], b'X' | b'Y' | b'Z') {
                        if self.nie.is_match(b) && nie_ok(s()) {
                            push("nie", "ES", start, i, 0.8);
                        }
                    } else if matches!(b[0], b'S' | b'T' | b'F' | b'G' | b'M') && self.nric.is_match(b) && nric_ok(s()) {
                        push("nric", "SG", start, i, 0.7);
                    }
                }
                // [A-Z]\d{9} and [A-Z]{3}[ABCFGHLJPT][A-Z]\d{4}[A-Z]
                10 if b[0].is_ascii_uppercase() && b[1..].iter().all(u8::is_ascii_digit) => {
                    if self.tdc.is_match(b) && tdc_ok(b[0], &digits(&b[1..])) {
                        push("tdc", "TW", start, i, 0.8);
                    }
                }
                10 if b[..3].iter().all(u8::is_ascii_uppercase) && b[4].is_ascii_uppercase() && b[5..9].iter().all(u8::is_ascii_digit) && b[9].is_ascii_uppercase() => {
                    if self.pan.is_match(b) {
                        push("pan", "IN", start, i, 0.6);
                    }
                }
                // [A-Z]{6}\d{2}[A-EHLMPR-T]\d{2}[A-Z]\d{3}[A-Z]
                16 if b[0].is_ascii_uppercase()
                    && b[6].is_ascii_digit()
                    && b[7].is_ascii_digit()
                    && b[9].is_ascii_digit()
                    && b[10].is_ascii_digit()
                    && b[11].is_ascii_uppercase()
                    && b[12..15].iter().all(u8::is_ascii_digit)
                    && b[15].is_ascii_uppercase() =>
                {
                    if self.cf.is_match(b) && codice_fiscale_ok(s()) {
                        push("codice_fiscale", "IT", start, i, 0.9);
                    }
                }
                // [A-Z]{4}\d{6}[HM][A-Z]{2}[B-DF-HJ-NP-TV-Z]{3}[A-Z0-9]\d
                18 if b[0].is_ascii_uppercase() && b[17].is_ascii_digit() => {
                    if self.curp.is_match(b) && curp_ok(s()) {
                        push("curp", "MX", start, i, 0.9);
                    }
                }
                // [13][1-9A-HJ-NP-Za-km-z]{25,34}
                26..=35 if matches!(b[0], b'1' | b'3') && B58.contains(&b[b.len() - 1]) && self.btc.is_match(b) && btc_ok(s()) => {
                    push("btc_address", "--", start, i, 0.9);
                }
                _ => {}
            }
            if b[0].is_ascii_uppercase() {
                word_address(data, start, i, push);
                gazetteer_name(data, start, i, push);
            }
        }
    }

    fn hits_2(&self, data: &[u8]) -> Vec<PiiHit> {
        let mut hits = Vec::new();
        let mut push = |kind: &'static str, region: &'static str, start: usize, end: usize, confidence: f32| {
            hits.push(PiiHit { kind, region, start, end, confidence });
        };
        for m in self.phone.find_iter(data) {
            let d = digits(m.as_bytes());
            if (8..=15).contains(&d.len()) && calling_code_ok(&d) {
                // The explicit "+" and a real calling code are a stronger sign than a card-shaped run of digits.
                push("phone", "--", m.start(), m.end(), 0.97);
            }
        }
        self.hits_word_shapes(data, &mut push);
        for (start, end) in self.find_passports(data) {
            push("passport", "--", start, end, 0.8);
        }
        for m in self.labelled_name.find_iter(data) {
            // `first_name: String` is code, not a person.
            if !name_is_a_type(&text(&m)) {
                push("name", "--", m.start(), m.end(), 0.75);
            }
        }
        hits
    }

    fn hits_3(&self, data: &[u8]) -> Vec<PiiHit> {
        let mut hits = Vec::new();
        let mut push = |kind: &'static str, region: &'static str, start: usize, end: usize, confidence: f32| {
            hits.push(PiiHit { kind, region, start, end, confidence });
        };
        for (start, end) in find_hetu(data) {
            if hetu_ok(std::str::from_utf8(&data[start..end]).unwrap_or("")) {
                push("hetu", "FI", start, end, 0.9);
            }
        }
        for m in self.address.find_iter(data) {
            push("address", "--", m.start(), m.end(), 0.75);
        }
        for m in self.honorific_name.find_iter(data) {
            if !name_is_a_type(&text(&m)) {
                push("name", "--", m.start(), m.end(), 0.75);
            }
        }
        for h in find_structured(data) {
            push(h.kind, h.region, h.start, h.end, h.confidence);
        }
        hits
    }
}

// ---------------------------------------------------------------- evasion

/// Zero-width and soft-hyphen characters removed before matching.
fn zero_width(c: char) -> bool {
    matches!(c, '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{ad}')
}

/// Lookalike letters folded to ASCII (Cyrillic and Greek, the common ones).
fn homoglyph(c: char) -> Option<char> {
    Some(match c {
        'а' => 'a', 'е' => 'e', 'о' => 'o', 'р' => 'p', 'с' => 'c', 'у' => 'y', 'х' => 'x', 'і' => 'i', 'ј' => 'j',
        'ѕ' => 's', 'ԁ' => 'd', 'ӏ' => 'l', 'м' => 'm', 'н' => 'h', 'т' => 't', 'в' => 'b', 'к' => 'k', 'п' => 'n',
        'г' => 'r', 'А' => 'A', 'Е' => 'E', 'О' => 'O', 'Р' => 'P', 'С' => 'C', 'Т' => 'T', 'Н' => 'H', 'М' => 'M',
        'К' => 'K', 'Х' => 'X', 'В' => 'B', 'У' => 'Y', 'І' => 'I', 'Ј' => 'J', 'Ѕ' => 'S',
        'α' => 'a', 'ο' => 'o', 'ρ' => 'p', 'ε' => 'e', 'τ' => 't', 'ν' => 'v', 'κ' => 'k', 'ι' => 'i',
        _ => return None,
    })
}

/// Whether any byte can start a zero-width or homoglyph character: U+00AD is C2 AD,
/// U+200B-200D and U+2060 are E2, U+FEFF is EF BB BF, Cyrillic is D0/D1/D3/D4, Greek
/// is CE/CF. Four SIMD searches; ordinary text (ASCII, or Latin-1 accents at C3)
/// pays nothing more. A test checks every character of the two tables is covered.
fn may_need_normalizing(data: &[u8]) -> bool {
    use memchr::memchr3;
    memchr3(0xC2, 0xD0, 0xD1, data).is_some()
        || memchr3(0xCE, 0xCF, 0xE2, data).is_some()
        || memchr3(0xEF, 0xD3, 0xD4, data).is_some()
}

/// A copy with zero-width characters dropped and homoglyphs folded, and where the
/// copy-to-original offset changed: `(copy offset, original offset)` at each such
/// point. Borrowed when nothing needs changing. Invalid UTF-8 is left as it is (no
/// evasion has been seen in binary input).
fn normalize(data: &[u8]) -> (std::borrow::Cow<'_, [u8]>, Vec<(usize, usize)>) {
    use std::borrow::Cow;
    if !may_need_normalizing(data) {
        return (Cow::Borrowed(data), Vec::new());
    }
    let Ok(s) = std::str::from_utf8(data) else { return (Cow::Borrowed(data), Vec::new()) };
    if !s.chars().any(|c| zero_width(c) || homoglyph(c).is_some()) {
        return (Cow::Borrowed(data), Vec::new());
    }
    let mut out = Vec::with_capacity(data.len());
    let mut segs = Vec::new();
    for (i, c) in s.char_indices() {
        if zero_width(c) {
            segs.push((out.len(), i + c.len_utf8()));
        } else if let Some(r) = homoglyph(c) {
            out.push(r as u8);
            segs.push((out.len(), i + c.len_utf8()));
        } else {
            out.extend_from_slice(&data[i..i + c.len_utf8()]);
        }
    }
    (Cow::Owned(out), segs)
}

/// Map a copy offset back to the original one.
fn original_at(segs: &[(usize, usize)], i: usize, len: usize) -> usize {
    match segs.partition_point(|(n, _)| *n <= i) {
        0 => i,
        k => (segs[k - 1].1 + (i - segs[k - 1].0)).min(len),
    }
}

/// The base64 alphabet (plus padding).
fn is_b64(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')
}

// ---------------------------------------------------------------- names

/// Common given names and family names (English, Indonesian, German), sorted, exact
/// case. Two capitalized words that are both here are a person's name even without a
/// label. A rule-based gazetteer, not a model: an uncommon name needs a label or an
/// honorific.
const GIVEN_NAMES: &[&str] = &[
    "Aaron", "Adam", "Adi", "Agus", "Ahmad", "Aisyah", "Alan", "Albert",
    "Alice", "Amanda", "Amy", "Andi", "Andrea", "Andreas", "Andrew", "Angela",
    "Angelika", "Ani", "Anja", "Anke", "Anna", "Anne", "Anthony", "Arthur",
    "Ayu", "Bagus", "Bambang", "Barbara", "Bayu", "Benjamin", "Bernd", "Birgit",
    "Brian", "Brigitte", "Budi", "Carol", "Charles", "Charlotte", "Christian", "Christina",
    "Christine", "Christopher", "Citra", "Clara", "Claudia", "Cornelia", "Daniel", "Daniela",
    "David", "Deborah", "Dedi", "Dewi", "Dian", "Diana", "Dieter", "Dirk",
    "Donald", "Dorothy", "Dwi", "Edward", "Eko", "Eleanor", "Elizabeth", "Elke",
    "Emily", "Emma", "Endang", "Eric", "Ethan", "Eugene", "Eva", "Fajar",
    "Felix", "Fitri", "Frances", "Frank", "Franz", "Gabriele", "George", "Gerald",
    "Gerd", "Gisela", "Gita", "Gloria", "Günter", "Hadi", "Hannah", "Hans",
    "Harold", "Heather", "Heike", "Heinrich", "Helen", "Helga", "Helmut", "Hendra",
    "Henry", "Horst", "Indah", "Ingrid", "Intan", "Isabella", "Iwan", "Jack",
    "Jacob", "James", "Jane", "Janet", "Jason", "Jeffrey", "Jennifer", "Jens", "Jessica",
    "Joachim", "Joan", "Johannes", "John", "Joko", "Jonas", "Jonathan", "Joseph",
    "Joshua", "Joyce", "Judith", "Julia", "Julie", "Justin", "Jörg", "Jürgen",
    "Kai", "Karen", "Karin", "Karl", "Kartika", "Katharina", "Katherine", "Kathleen",
    "Kathryn", "Keith", "Kenneth", "Ketut", "Kevin", "Kimberly", "Klaus", "Komang",
    "Lars", "Laura", "Lawrence", "Lena", "Lestari", "Linda", "Lisa", "Lori",
    "Lucy", "Lukas", "Made", "Madison", "Manfred", "Margaret", "Maria", "Marie",
    "Marilyn", "Marion", "Markus", "Martha", "Martin", "Mary", "Matthew", "Matthias",
    "Maya", "Megan", "Melissa", "Michael", "Michelle", "Monika", "Nancy", "Nanda",
    "Natalie", "Nathan", "Nicholas", "Nicole", "Noah", "Norbert", "Nur", "Olaf",
    "Olivia", "Pamela", "Patricia", "Patrick", "Paul", "Peter", "Petra", "Philip",
    "Putra", "Putri", "Rachel", "Rainer", "Ralph", "Randy", "Ratna", "Raymond",
    "Rebecca", "Renate", "Richard", "Rina", "Rizky", "Robert", "Roger", "Rolf",
    "Ronald", "Roy", "Russell", "Ruth", "Ryan", "Sabine", "Samantha", "Sandra",
    "Sara", "Sarah", "Sari", "Scott", "Sean", "Sharon", "Shirley", "Silke",
    "Simon", "Siti", "Sophia", "Sophie", "Sri", "Stefan", "Steffen", "Stephanie",
    "Stephen", "Steven", "Sudirman", "Susan", "Susanne", "Susi", "Teresa", "Thomas",
    "Thorsten", "Timothy", "Tri", "Tyler", "Ulrich", "Ursula", "Uwe", "Victoria",
    "Vincent", "Virginia", "Volker", "Walter", "Wayan", "Wayne", "Werner", "William",
    "Wolfgang", "Wulan", "Yanto", "Yudi", "Yusuf", "Zachary",
];

const FAMILY_NAMES: &[&str] = &[
    "Adams", "Allen", "Anderson", "Anggraini", "Baker", "Barnes", "Bauer", "Becker",
    "Bell", "Bennett", "Bergmann", "Brandt", "Braun", "Brooks", "Brown", "Bryant",
    "Busch", "Butler", "Böhm", "Campbell", "Carter", "Clark", "Coleman", "Collins",
    "Cook", "Cooper", "Cox", "Cruz", "Davis", "Diaz", "Edwards", "Elliott",
    "Engel", "Evans", "Firmansyah", "Fischer", "Foster", "Franke", "Fuchs", "Garcia",
    "Gibson", "Gonzalez", "Gordon", "Graf", "Graham", "Grant", "Gray", "Green",
    "Groß", "Gunawan", "Günther", "Haas", "Hakim", "Halim", "Hall", "Hamilton",
    "Harris", "Harrison", "Hart", "Hartmann", "Hartono", "Hayes", "Heinrich", "Henderson",
    "Hernandez", "Herrmann", "Hidayat", "Hill", "Hofmann", "Holmes", "Horn", "Howard",
    "Huber", "Hudson", "Hughes", "Iskandar", "Jackson", "James", "Jenkins", "Johnson",
    "Jones", "Jordan", "Jung", "Kaiser", "Keller", "Kelly", "Kennedy", "King",
    "Klein", "Knight", "Koch", "Krämer", "Krüger", "Kuhn", "Kusuma", "Köhler",
    "König", "Lang", "Lange", "Lee", "Lehmann", "Lewis", "Long", "Lopez",
    "Lorenz", "Ludwig", "Maier", "Marshall", "Martin", "Martinez", "Mason", "Matthews",
    "Maulana", "Mayer", "McCarthy", "McDonald", "Meier", "Meyer", "Miller", "Mitchell",
    "Moore", "Morgan", "Morris", "Murphy", "Murray", "Möller", "Müller", "Nelson",
    "Neumann", "Nguyen", "Nugroho", "O'Brien", "O'Connor", "Okafor", "Olson", "Otto",
    "Owens", "Palmer", "Parker", "Patel", "Patterson", "Payne", "Pearson", "Perez",
    "Permata", "Perry", "Peters", "Peterson", "Pfeiffer", "Phillips", "Pierce", "Porter",
    "Powell", "Pratama", "Price", "Purnama", "Quinn", "Rahayu", "Ramirez", "Reed",
    "Reid", "Reynolds", "Rice", "Richards", "Richardson", "Richter", "Rivera", "Roberts",
    "Robertson", "Robinson", "Rodriguez", "Rogers", "Ross", "Roth", "Russell", "Sanders",
    "Santiago", "Santoso", "Saputra", "Sauer", "Saunders", "Schmid", "Schmidt", "Schmitt",
    "Schneider", "Scholz", "Schröder", "Schubert", "Schulte", "Schulz", "Schulze", "Schumacher",
    "Schwarz", "Schäfer", "Scott", "Seidel", "Setiawan", "Shaw", "Simanjuntak", "Simmons",
    "Simon", "Simpson", "Sinclair", "Singer", "Siregar", "Smith", "Snyder", "Spencer",
    "Stein", "Stevens", "Stewart", "Stone", "Sullivan", "Suryana", "Susanto", "Taylor",
    "Thomas", "Thompson", "Torres", "Turner", "Utami", "Vogel", "Vogt", "Voigt",
    "Wagner", "Walker", "Wallace", "Walsh", "Walter", "Ward", "Warren", "Washington",
    "Watson", "Weaver", "Webb", "Weber", "Wegner", "Weiss", "Wells", "Werner",
    "West", "Wheeler", "White", "Wibowo", "Wijaya", "Williams", "Willis", "Wilson",
    "Wolf", "Wolff", "Wong", "Wood", "Woods", "Wright", "Young", "Zimmermann",
];

const AMBIGUOUS_NAMES: &[&str] = &[
    "Art", "Bill", "Dawn", "Frank", "Grace", "Hope", "Joy", "Mark",
    "May", "Rose", "Sue", "Will",
];

fn is_name(list: &[&str], t: &str) -> bool {
    list.binary_search(&t).is_ok()
}

/// The end of the Unicode word starting at `from`: a capitalized first letter, then
/// letters with inner `'`, `’`, `-`, `.`. The run loop is ASCII, so this re-reads the
/// word as UTF-8 for names like `Jürgen`.
fn name_word_end(data: &[u8], from: usize) -> Option<usize> {
    let s = utf8_prefix(&data[from..(from + 64).min(data.len())]);
    let mut end = from;
    let mut first = true;
    for (o, c) in s.char_indices() {
        let ok = if first { c.is_uppercase() } else { c.is_alphabetic() || matches!(c, '\'' | '’' | '-' | '.') };
        if !ok {
            break;
        }
        first = false;
        end = from + o + c.len_utf8();
    }
    while end > from + 1 && matches!(data[end - 1], b'.' | b'-') {
        end -= 1;
    }
    (!first && end > from).then_some(end)
}

fn trim_ascii_end(mut b: &[u8]) -> &[u8] {
    while b.last().is_some_and(u8::is_ascii_whitespace) {
        b = &b[..b.len() - 1];
    }
    b
}

/// A salutation or closing just before the name: "Dear", "Thanks,", "cc:", "Hormat kami,".
fn name_context_before(data: &[u8], at: usize) -> bool {
    let from = at.saturating_sub(40);
    let mut buf = [0u8; 40];
    let n = at - from;
    buf[..n].copy_from_slice(&data[from..at]);
    buf[..n].make_ascii_lowercase();
    let b = trim_ascii_end(&buf[..n]);
    ["dear", "thanks,", "thanks", "regards,", "sincerely,", "best,", "cc:", "grüße", "grüßen", "hormat kami,", "salam,"].iter().any(|c| b.ends_with(c.as_bytes()))
}

/// A name that introduces its own clause: "Jane Doe wrote:", "Budi Santoso menulis:".
fn name_context_after(data: &[u8], at: usize) -> bool {
    let end = (at + 16).min(data.len());
    let mut buf = [0u8; 16];
    let n = end - at;
    buf[..n].copy_from_slice(&data[at..end]);
    buf[..n].make_ascii_lowercase();
    let mut b = &buf[..n];
    while b.first().is_some_and(u8::is_ascii_whitespace) {
        b = &b[1..];
    }
    b.starts_with(b"wrote:") || b.starts_with(b"schrieb:") || b.starts_with(b"menulis:")
}

/// A person's name from two capitalized words: both in the gazetteer, or one name word
/// in a salutation/closing context. Common-word names need that context, and a single
/// token needs it too. Rule-based, not a model.
fn gazetteer_name(data: &[u8], start: usize, run_end: usize, push: &mut impl FnMut(&'static str, &'static str, usize, usize, f32)) {
    // A token glued to a path or identifier is code.
    if start > 0 && matches!(data[start - 1], b'.' | b':' | b'_' | b'/' | b'-') {
        return;
    }
    // Fast reject: most runs are followed by punctuation, not by another word. A
    // non-ASCII byte continues the word (Jürgen), so that goes to the slow path.
    match data.get(run_end) {
        Some(b' ') => {
            if !data.get(run_end + 1).is_some_and(|b| b.is_ascii_uppercase() || *b >= 0x80) {
                return;
            }
        }
        Some(b'\n') => {}
        Some(&b) if b >= 0x80 => {}
        _ => return,
    }
    let Some(first_end) = name_word_end(data, start) else { return };
    let a = std::str::from_utf8(&data[start..first_end]).unwrap_or("");
    let mut i = first_end;
    let mut newline = false;
    loop {
        match data.get(i) {
            Some(b' ') => i += 1,
            Some(b'\r') => i += 1,
            Some(b'\n') if !newline => {
                newline = true;
                i += 1;
            }
            _ => break,
        }
    }
    let Some(second_end) = name_word_end(data, i) else {
        // A single token is a name only in a salutation.
        if (is_name(GIVEN_NAMES, a) || is_name(FAMILY_NAMES, a)) && !is_name(AMBIGUOUS_NAMES, a) && name_context_before(data, start) {
            push("name", "--", start, first_end, 0.55);
        }
        return;
    };
    let b = std::str::from_utf8(&data[i..second_end]).unwrap_or("");
    // Code, not prose, right after the pair.
    let code_after = match data.get(second_end) {
        Some(b'(' | b'[' | b':' | b'_' | b'=') => true,
        Some(b'.') => data.get(second_end + 1).is_some_and(u8::is_ascii_alphanumeric),
        _ => false,
    };
    if code_after {
        return;
    }
    let known = |t: &str| is_name(GIVEN_NAMES, t) || is_name(FAMILY_NAMES, t);
    let both_known = known(a) && known(b);
    // Neither token known: no context can make it a name (a salutation alone is not
    // enough: "Dear Customer Service" is not a person).
    if !both_known && !known(a) && !known(b) {
        return;
    }
    let ambiguous = is_name(AMBIGUOUS_NAMES, a) || is_name(AMBIGUOUS_NAMES, b);
    let (context_before, context_after) = if both_known && !ambiguous {
        (false, false)
    } else {
        (name_context_before(data, start), name_context_after(data, second_end))
    };
    if ambiguous && !(context_before || context_after) {
        return;
    }
    if !(both_known || context_before || context_after) {
        return;
    }
    let pair = std::str::from_utf8(&data[start..second_end]).unwrap_or("");
    if !plausible_name(pair) {
        return;
    }
    push("name", "--", start, second_end, if both_known { 0.62 } else { 0.55 });
}

// ---------------------------------------------------------------- structured keys

/// The word ending at `end`, skipping whitespace before it.
fn word_before(data: &[u8], mut end: usize) -> Option<(usize, usize)> {
    while end > 0 && data[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let stop = end;
    while end > 0 && is_word(data[end - 1]) {
        end -= 1;
    }
    (end < stop).then_some((end, stop))
}

/// The longest valid UTF-8 prefix of `b`.
fn utf8_prefix(b: &[u8]) -> &str {
    match std::str::from_utf8(b) {
        Ok(s) => s,
        Err(e) => std::str::from_utf8(&b[..e.valid_up_to()]).unwrap_or(""),
    }
}

/// What a key word introduces.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Name,
    Address,
    Both,
    /// An encoded run (`data:`, `payload=`, `content: "`).
    Data,
}

/// What the word before a separator introduces.
enum KeyContext {
    /// A name and/or an address value.
    Fields(bool, bool),
    Data,
}

/// The key class of a word (ASCII, matched case-insensitively). `name` is not a key:
/// it needs a parent (`customer_name`) and a bare `name:` is not a person.
fn key_kind(word: &[u8]) -> Option<Key> {
    if word.is_empty() || word.len() > 24 {
        return None;
    }
    let mut low = [0u8; 24];
    let low = &mut low[..word.len()];
    low.copy_from_slice(word);
    low.make_ascii_lowercase();
    let low: &[u8] = low;
    Some(match low {
        b"author" | b"ansprechpartner" | b"kunde" | b"pelanggan" | b"pemilik" | b"pasien" => Key::Name,
        b"customer" | b"contact" | b"owner" | b"patient" | b"client" | b"employee" | b"recipient" | b"guardian" | b"spouse" | b"witness" | b"tenant" | b"landlord" | b"buyer" | b"seller" | b"kontakt" => Key::Both,
        b"billing" | b"shipping" | b"delivery" | b"mailing" | b"postal" | b"address" | b"addr" | b"anschrift" | b"adresse" | b"alamat" | b"lieferadresse" | b"rechnungsadresse" | b"wohnadresse" => Key::Address,
        b"full" | b"first" | b"last" | b"legal" | b"middle" | b"surname" | b"vorname" | b"nachname" => Key::Name,
        b"data" | b"payload" | b"content" | b"body" | b"value" | b"text" | b"message" | b"blob" | b"b64" | b"base64" | b"encoded" | b"email" | b"phone" | b"name" | b"nama" => Key::Data,
        _ => return None,
    })
}

fn key_flags(word: &[u8]) -> Option<(bool, bool)> {
    match key_kind(word)? {
        Key::Name => Some((true, false)),
        Key::Address => Some((false, true)),
        Key::Both => Some((true, true)),
        Key::Data => None,
    }
}

/// The context of the word ending at `w1`: a key word, or a value word decided by
/// its parent (`customer_name`, `Ship to`).
fn key_context(data: &[u8], w1: (usize, usize)) -> Option<KeyContext> {
    let word = &data[w1.0..w1.1];
    if word.eq_ignore_ascii_case(b"name") || word.eq_ignore_ascii_case(b"nama") {
        // A bare `name:` is not a person: the parent decides.
        let parent = word_before(data, w1.0)?;
        let (n, _) = key_flags(&data[parent.0..parent.1])?;
        return Some(KeyContext::Fields(n, false));
    }
    if word.eq_ignore_ascii_case(b"to") || word.eq_ignore_ascii_case(b"ke") {
        // "Ship to:", "Kirim ke:" are mailing keys.
        let parent = word_before(data, w1.0)?;
        let p = &data[parent.0..parent.1];
        let mailing = p.eq_ignore_ascii_case(b"ship")
            || p.eq_ignore_ascii_case(b"send")
            || p.eq_ignore_ascii_case(b"deliver")
            || p.eq_ignore_ascii_case(b"kirim")
            || p.eq_ignore_ascii_case(b"mail");
        return mailing.then_some(KeyContext::Fields(false, true));
    }
    Some(match key_kind(word)? {
        Key::Name => KeyContext::Fields(true, false),
        Key::Address => KeyContext::Fields(false, true),
        Key::Both => KeyContext::Fields(true, true),
        Key::Data => KeyContext::Data,
    })
}

/// A base64 run after a data key: spaces and an opening quote, then 12+ alphabet bytes.
fn encoded_run(data: &[u8], from: usize) -> Option<(usize, usize)> {
    let mut i = from;
    while data.get(i).is_some_and(|b| matches!(b, b' ' | b'\t' | b'"' | b'\'')) {
        i += 1;
    }
    let start = i;
    while data.get(i).is_some_and(|b| is_b64(*b)) {
        i += 1;
    }
    (i - start >= 12).then_some((start, i))
}

/// The default value class of a personal-data kind when it is enforced: a name or an
/// address is `use_only` (an agent must read and edit it, and the broker restores it
/// inside a command), identity data is `redact`.
pub fn is_use_only(kind: &str) -> bool {
    matches!(kind, "name" | "address")
}

/// A person-name value at `from`: one to four capitalized tokens (letters, with
/// `'`, `’`, `-` and `.` inside), at most 64 bytes, and plausible as a name.
fn name_value(data: &[u8], from: usize) -> Option<(usize, usize)> {
    let mut i = from;
    while i < data.len() && matches!(data[i], b' ' | b'\t') {
        i += 1;
    }
    if matches!(data.get(i), Some(b'"' | b'\'')) {
        i += 1;
    }
    let start = i;
    let s = utf8_prefix(&data[start..(start + 160).min(data.len())]);
    let mut tokens: Vec<(usize, usize)> = Vec::new();
    let mut split_after: Option<usize> = None;
    let mut chars = s.char_indices().peekable();
    loop {
        let mut newline = false;
        loop {
            match chars.peek() {
                Some(&(_, ' ' | '\t' | '\r')) => {
                    chars.next();
                }
                Some(&(_, '\n')) if !newline => {
                    newline = true;
                    chars.next();
                }
                _ => break,
            }
        }
        if newline && split_after.is_none() && !tokens.is_empty() {
            split_after = Some(tokens.len());
        }
        let Some(&(off, c)) = chars.peek() else { break };
        if !c.is_uppercase() || tokens.len() == 4 {
            break;
        }
        let mut end = off + c.len_utf8();
        chars.next();
        while let Some(&(o, c)) = chars.peek() {
            if c.is_alphabetic() || matches!(c, '\'' | '’' | '-' | '.') {
                end = o + c.len_utf8();
                chars.next();
            } else {
                break;
            }
        }
        while end > off + 1 && matches!(s.as_bytes()[end - 1], b'.' | b'-') {
            end -= 1;
        }
        tokens.push((off, end));
    }
    // A line break joins only when both halves are known name tokens: a wrapped
    // name, not a sentence that happens to start with a capital.
    if let Some(k) = split_after {
        let known = |t: (usize, usize)| is_name(GIVEN_NAMES, &s[t.0..t.1]) || is_name(FAMILY_NAMES, &s[t.0..t.1]);
        if k == 0 || k >= tokens.len() || !(known(tokens[k - 1]) && known(tokens[k])) {
            tokens.truncate(k);
        }
    }
    let first = tokens.first()?.0;
    let last = tokens.last()?.1;
    let value = &s[first..last];
    // A call, path or field right after the value is code, not prose:
    // `author: Foo(`, `Owner = Jones::new`, `Shipping.new`. A word byte right after
    // means the token was cut out of a longer identifier (`client: IDebugClient4`).
    let code_after = match data.get(start + last) {
        Some(b'(' | b'[' | b':' | b'_') => true,
        Some(b'.') => data.get(start + last + 1).is_some_and(u8::is_ascii_alphanumeric),
        Some(&b) => is_word(b),
        None => false,
    };
    // A CamelCase token is a type or an identifier, not a person (`IUnknown`).
    let camel = |t: &str| t.chars().skip(1).any(|c| c.is_uppercase()) && !t.contains(['\'', '’', '-']);
    // A single token behind a label still has to be a known name (`owner: Expr` is code).
    let single_unknown = tokens.len() == 1 && !(is_name(GIVEN_NAMES, value) || is_name(FAMILY_NAMES, value));
    if !plausible_name(value) || code_after || single_unknown || value.split_whitespace().any(camel) {
        return None;
    }
    Some((start + first, start + last))
}

/// Whether a capitalized token run reads as a person's name rather than a type, a
/// log level, a placeholder or an acronym.
fn plausible_name(v: &str) -> bool {
    if v.is_empty() || v.len() > 64 || value_is_a_type(v) {
        return false;
    }
    // Words that are never part of a person's name.
    const STOP: &[&str] = &[
        "error", "warning", "warn", "info", "debug", "trace", "true", "false", "null", "none", "nil", "ok", "err", "some", "panic",
        "fatal", "note", "todo", "tbd", "fixme", "unknown", "example", "the", "this", "that", "if", "else", "for", "while", "match",
        "use", "impl", "struct", "enum", "trait", "fn", "main", "default", "new", "read", "write", "open", "close", "start", "stop",
        "enabled", "disabled", "active", "inactive", "pending", "success", "failed", "request", "response", "http", "https", "json",
        "yaml", "toml", "utf", "ascii", "url", "api", "db", "sql", "cpu", "gpu", "usb", "tcp", "udp", "ip", "uuid", "sha", "md5",
        "aes", "rsa", "jwt", "html", "css", "xml", "pdf", "csv", "log", "env", "src", "lib", "bin", "tmp", "var", "etc", "opt",
        "home", "root", "admin", "user", "foo", "bar", "baz", "test", "localhost", "server", "client", "worker", "queue", "cache",
        "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "january", "february", "march", "april",
        "may", "june", "july", "august", "september", "october", "november", "december",
    ];
    if v.split_whitespace().any(|t| STOP.contains(&t.to_ascii_lowercase().as_str())) {
        return false;
    }
    // Acronyms and shouted words ("API GATEWAY", "JOHN DOE") carry no lowercase.
    v.chars().any(|c| c.is_lowercase())
}

/// An address value at `from`: the rest of the line (at most 160 bytes), at least
/// 8 bytes, with a letter and a digit, never an IP, hex or URL, and an address
/// signal (a street suffix, a postal code or a house-number marker).
fn address_value(data: &[u8], from: usize) -> Option<(usize, usize)> {
    let mut i = from;
    while i < data.len() && matches!(data[i], b' ' | b'\t') {
        i += 1;
    }
    if matches!(data.get(i), Some(b'"' | b'\'')) {
        i += 1;
    }
    let start = i;
    let end = (start + 160).min(data.len());
    let line_end = data[start..end].iter().position(|&b| b == b'\n' || b == b'\r').map_or(end, |p| start + p);
    let mut stop = line_end;
    while stop > start && matches!(data[stop - 1], b' ' | b'\t' | b'"' | b'\'' | b',' | b';') {
        stop -= 1;
    }
    let v = &data[start..stop];
    if address_like(v) {
        return Some((start, stop));
    }
    // A wrapped address: join the next line and try again.
    let mut next = stop;
    if data.get(next) == Some(&b'\r') {
        next += 1;
    }
    if data.get(next) != Some(&b'\n') {
        return None;
    }
    next += 1;
    while data.get(next).is_some_and(|&b| matches!(b, b' ' | b'\t')) {
        next += 1;
    }
    let line_end = (next + 80).min(data.len());
    let line_end = data[next..line_end].iter().position(|&b| b == b'\n' || b == b'\r').map_or(line_end, |p| next + p);
    let mut joined = v.to_vec();
    joined.push(b' ');
    joined.extend_from_slice(&data[next..line_end]);
    address_like(&joined).then_some((start, line_end))
}

fn address_like(v: &[u8]) -> bool {
    if v.len() < 8 || !v.iter().any(u8::is_ascii_digit) || !v.iter().any(u8::is_ascii_alphabetic) {
        return false;
    }
    // Code and identifiers are not addresses.
    if v.windows(2).any(|w| matches!(w, b"::" | b"->" | b"=>"))
        || v.iter().any(|b| matches!(b, b'(' | b')' | b'[' | b']' | b'{' | b'}' | b'_' | b'<' | b'>' | b'@' | b'|'))
    {
        return false;
    }
    let lower = String::from_utf8_lossy(v).to_lowercase();
    if lower.starts_with("0x") || lower.contains("://") || lower.starts_with("http") {
        return false;
    }
    // A dotted run of digits (an IP or a version) and a colon-hex run are not addresses.
    if v.iter().all(|&b| b.is_ascii_digit() || matches!(b, b'.' | b' ' | b'-')) {
        return false;
    }
    if v.iter().all(|&b| b.is_ascii_hexdigit() || matches!(b, b':' | b'.' | b'-')) {
        return false;
    }
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    const SUFFIX: &[&str] = &[
        "street", "st", "avenue", "ave", "road", "rd", "boulevard", "blvd", "lane", "ln", "drive", "dr", "court", "ct", "way",
        "place", "pl", "terrace", "ter", "parkway", "pkwy", "circle", "cir", "highway", "hwy", "square", "sq", "loop", "trail",
        "trl", "straße", "strasse", "str", "weg", "allee", "platz", "gasse", "ring", "damm", "jl", "jalan",
    ];
    let has_suffix = words.iter().any(|w| SUFFIX.contains(w));
    // A house number: 1-5 digits before a space and a capitalized word.
    let has_house = {
        let mut i = 0;
        let mut found = false;
        while i < v.len() {
            if v[i].is_ascii_digit() {
                let start = i;
                while i < v.len() && v[i].is_ascii_digit() {
                    i += 1;
                }
                if i - start <= 5 && v.get(i) == Some(&b' ') && v.get(i + 1).is_some_and(u8::is_ascii_uppercase) {
                    found = true;
                    break;
                }
            } else {
                i += 1;
            }
        }
        found
    };
    if has_suffix && has_house {
        return true;
    }
    // A postal code (five digits alone, a US state plus ZIP, a UK postcode) or a
    // house-number marker ("No. 12", "Nr. 4").
    if words.iter().any(|w| w.len() == 5 && w.bytes().all(|b| b.is_ascii_digit())) {
        return true;
    }
    if words.windows(2).any(|p| p[0].len() == 2 && p[1].len() == 5 && p[0].bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_lowercase()) && p[1].bytes().all(|b| b.is_ascii_digit())) {
        return true;
    }
    if words.windows(2).any(|p| matches!(p[0], "no" | "nr") && p[1].bytes().all(|b| b.is_ascii_digit())) {
        return true;
    }
    // A UK postcode split at its space: SW1A 2AA.
    words.windows(2).any(|p| {
        let a = p[0].as_bytes();
        let b = p[1].as_bytes();
        a.len() >= 2 && a.len() <= 4 && a[0].is_ascii_alphabetic() && a.iter().all(u8::is_ascii_alphanumeric)
            && b.len() == 3 && b[0].is_ascii_digit() && b[1..].iter().all(u8::is_ascii_alphabetic)
    })
}

/// German compound street names and Indonesian `Jl`/`Jalan`, decided from the word
/// runs the shape scan already walks.
fn word_address(data: &[u8], start: usize, end: usize, push: &mut impl FnMut(&'static str, &'static str, usize, usize, f32)) {
    let word = &data[start..end];
    if word.eq_ignore_ascii_case(b"jl") || word.eq_ignore_ascii_case(b"jalan") {
        if let Some((a, b)) = indonesian_address(data, (start, end)) {
            push("address", "--", a, b, 0.75);
        }
        return;
    }
    // A German street suffix at the end of a mixed-case compound word: an all-caps
    // macro (PRINTABLESTRING) is not a street.
    if !word.iter().any(u8::is_ascii_lowercase) {
        return;
    }
    const SUFFIXES: &[&[u8]] = &[b"strasse", b"weg", b"allee", b"platz", b"gasse", b"ring", b"damm", b"ufer"];
    // "Hauptstraße" stops its word run at the two-byte ß.
    let (stem, suffix_end) = if word.ends_with(b"stra") && data.get(end..end + 3) == Some(&b"\xc3\x9fe"[..]) {
        (word.len() - 4, end + 3)
    } else if let Some(at) = SUFFIXES.iter().find_map(|s| if word.ends_with(s) { Some(word.len() - s.len()) } else { None }) {
        (at, end)
    } else {
        return;
    };
    if stem < 2 {
        return;
    }
    // "Spring 5" is not a street: a ring needs the postal code to count.
    let ring = data[start..suffix_end].ends_with(b"ring") || data[start..suffix_end].ends_with(b"Ring");
    if let Some((a, b)) = german_address(data, start, suffix_end, ring) {
        push("address", "--", a, b, 0.75);
    }
}

/// A German street address: a house number after the suffix and optionally a postal
/// code and city (`require_city` for the weak `ring` suffix).
fn german_address(data: &[u8], start: usize, suffix_end: usize, require_city: bool) -> Option<(usize, usize)> {
    // The suffix must end the word ("Wegweiser" is not a street).
    if data.get(suffix_end).is_some_and(|&b| b.is_ascii_alphabetic() || b >= 0x80) {
        return None;
    }
    let mut i = suffix_end;
    if data.get(i) == Some(&b'.') {
        i += 1;
    }
    // The house number may be on the next line.
    if !data.get(i).is_some_and(|b| matches!(b, b' ' | b'\t' | b'\n')) {
        return None;
    }
    i += 1;
    let digits = i;
    while i < data.len() && data[i].is_ascii_digit() && i - digits < 4 {
        i += 1;
    }
    if i == digits || data.get(i).is_some_and(u8::is_ascii_digit) {
        return None;
    }
    if data.get(i).is_some_and(u8::is_ascii_lowercase) {
        i += 1;
    }
    if data.get(i).is_some_and(|&b| is_word(b)) {
        return None;
    }
    let house_end = i;
    // Optional ", 10115 Berlin" (or " 10115 Berlin").
    let mut j = i;
    while data.get(j) == Some(&b' ') {
        j += 1;
    }
    if data.get(j) == Some(&b',') {
        j += 1;
        while data.get(j) == Some(&b' ') {
            j += 1;
        }
    }
    let zip = j;
    while j < data.len() && data[j].is_ascii_digit() && j - zip < 5 {
        j += 1;
    }
    if j - zip == 5 && data.get(j) == Some(&b' ') {
        j += 1;
        let city = j;
        while j < data.len() && (data[j].is_ascii_alphabetic() || data[j] >= 0x80) {
            j += 1;
        }
        if j > city {
            return Some((start, j));
        }
    }
    if require_city { None } else { Some((start, house_end)) }
}

/// An Indonesian street address from `Jl`/`Jalan`: a capitalized street name and the
/// rest of the line (house number, kelurahan, kecamatan, city, postal code), which
/// must hold a digit.
fn indonesian_address(data: &[u8], (at, end): (usize, usize)) -> Option<(usize, usize)> {
    let mut i = end;
    if data.get(i) == Some(&b'.') {
        i += 1;
    }
    // A wrapped address may break after "Jl.".
    if !data.get(i).is_some_and(|b| matches!(b, b' ' | b'\t' | b'\n')) {
        return None;
    }
    i += 1;
    if !data.get(i).is_some_and(u8::is_ascii_uppercase) {
        return None;
    }
    let mut stop = (i + 120).min(data.len());
    stop = data[i..stop].iter().position(|&b| b == b'\n' || b == b'\r').map_or(stop, |p| i + p);
    while stop > i && matches!(data[stop - 1], b' ' | b'.' | b',' | b';') {
        stop -= 1;
    }
    data[i..stop].iter().any(u8::is_ascii_digit).then_some((at, stop))
}

/// Whether the document is a package manifest, read from its content (a scan has no
/// file name). A structured `author`/`owner` there is project metadata, not a
/// person's private data.
fn manifest_like(data: &[u8]) -> bool {
    const MARKERS: &[&[u8]] = &[
        b"\"dependencies\"",
        b"\"devDependencies\"",
        b"\"peerDependencies\"",
        b"[package]",
        b"[dependencies]",
        b"[project]",
        b"[tool.",
        b"lockfileVersion",
        b"\"require\"",
        b"\"autoload\"",
        b"[[package]]",
        b"source \"https://rubygems.org\"",
        b"\ngo 1.",
    ];
    MARKERS.iter().any(|m| memchr::memmem::find(data, m).is_some())
}

/// Name and address values behind a human or mailing key: `author: Jane Doe`,
/// `billing_address: 123 Main St`, `Anschrift: Hauptstraße 12, 10115 Berlin`.
fn find_structured(data: &[u8]) -> Vec<PiiHit> {
    let mut hits = Vec::new();
    let mut manifest: Option<bool> = None;
    for pos in memchr::memchr2_iter(b':', b'=', data) {
        let Some((w1s, w1e)) = word_before(data, pos) else { continue };
        let (name_ok, addr_ok) = match key_context(data, (w1s, w1e)) {
            Some(KeyContext::Fields(n, a)) => (n, a),
            Some(KeyContext::Data) => {
                if let Some((a, b)) = encoded_run(data, pos + 1) {
                    hits.push(PiiHit { kind: "encoded", region: "--", start: a, end: b, confidence: 0.0 });
                }
                continue;
            }
            None => continue,
        };
        let in_manifest = match manifest {
            Some(v) => v,
            None => {
                let v = manifest_like(data);
                manifest = Some(v);
                v
            }
        };
        if in_manifest {
            continue;
        }
        let mut found = false;
        if name_ok
            && let Some((a, b)) = name_value(data, pos + 1)
        {
            hits.push(PiiHit { kind: "name", region: "--", start: a, end: b, confidence: 0.7 });
            found = true;
        }
        if !found
            && addr_ok
            && let Some((a, b)) = address_value(data, pos + 1)
        {
            hits.push(PiiHit { kind: "address", region: "--", start: a, end: b, confidence: 0.7 });
        }
    }
    hits
}

/// Where two hits overlap, keep the one with the higher confidence (then the longer).
fn resolve(mut hits: Vec<PiiHit>) -> Vec<PiiHit> {
    hits.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal).then((b.end - b.start).cmp(&(a.end - a.start))).then(a.start.cmp(&b.start)));
    // Kept hits never overlap, so they are disjoint intervals keyed by start: an
    // overlap query is one predecessor and one successor lookup.
    let mut kept: std::collections::BTreeMap<usize, PiiHit> = std::collections::BTreeMap::new();
    for h in hits {
        let overlaps = kept.range(..=h.start).next_back().is_some_and(|(_, k)| h.start < k.end)
            || kept
                .range((std::ops::Bound::Excluded(h.start), std::ops::Bound::Unbounded))
                .next()
                .is_some_and(|(_, k)| k.start < h.end);
        if !overlaps {
            kept.insert(h.start, h);
        }
    }
    kept.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<&'static str> {
        PiiSet::new().scan(text.as_bytes()).into_iter().map(|h| h.kind).collect()
    }

    // A payload over the parallel threshold is split across threads: it must find
    // exactly what the same groups find run one after another.
    #[test]
    fn the_parallel_scan_equals_the_serial_groups() {
        let set = PiiSet::new();
        let unit = "tax id number: 123-45-6789; mail bob@acme-corp.io; card 4111 1111 1111 1111; +44 20 7946 0958; 10.1.2.3; 2001:db8::8a2e:370:7334\n";
        let data = unit.repeat(PARALLEL_MIN_BYTES / unit.len() + 1);
        assert!(data.len() > PARALLEL_MIN_BYTES);
        let parallel = set.scan(data.as_bytes());
        let mut serial = set.hits_0(data.as_bytes());
        serial.extend(set.hits_1(data.as_bytes()));
        serial.extend(set.hits_2(data.as_bytes()));
        serial.extend(set.hits_3(data.as_bytes()));
        let serial = resolve(serial);
        assert!(!parallel.is_empty());
        assert_eq!(parallel.len(), serial.len());
        assert!(parallel.iter().zip(&serial).all(|(a, b)| a.kind == b.kind && a.region == b.region && a.start == b.start && a.end == b.end && a.confidence == b.confidence));
    }

    // Published example numbers: the standard's own test vectors, not generated here.
    #[test]
    fn published_test_vectors_are_recognized() {
        for (text, kind) in [
            ("card 4111 1111 1111 1111 ok", "card"),
            ("card 5555555555554444", "card"),
            ("amex 378282246310005", "card"),
            ("iban GB82 WEST 1234 5698 7654 32", "iban"),
            ("iban DE89370400440532013000", "iban"),
            ("iban FR1420041010050500013M02606", "iban"),
            ("cpf 529.982.247-25", "cpf"),
            ("cnpj 11.222.333/0001-81", "cnpj"),
            ("dni 12345678Z", "dni"),
            ("nie X1234567L", "nie"),
            ("cn 11010519491231002X", "resident_id"),
            ("ssn 536-90-4399", "ssn"),
            ("nino AB123456C", "nino"),
            ("mail jane.doe@acme-corp.io", "email"),
            ("call +44 20 7946 0958", "phone"),
            ("call +1 (415) 555-2671", "phone"),
            ("from 8.8.8.8 to", "ipv4"),
            ("pesel 44051401359", "pesel"),
            ("bsn 111222333", "bsn"),
        ] {
            assert!(kinds(text).contains(&kind), "{text} -> {:?}", kinds(text));
        }
    }

    #[test]
    fn numbers_with_a_wrong_check_digit_or_reserved_shape_are_rejected() {
        for text in ["card 4111 1111 1111 1112", "iban GB82 WEST 1234 5698 7654 33", "cpf 529.982.247-26", "ssn 666-12-3456", "ssn 000-12-3456", "ssn 123-00-4567", "nino QQ123456C", "dni 12345678A", "mail someone@example.com", "10.0.0.1 and 192.168.1.1 and 127.0.0.1", "version 1.2.3.4", "call +999 1234567"] {
            let k = kinds(text);
            assert!(k.is_empty(), "{text} -> {k:?}");
        }
    }

    #[test]
    fn passport_numbers_need_a_passport_keyword() {
        for text in [
            "Passport No: AB1234567",
            "passport: 123456789",
            "паспорт 12 3456789",
            "ПАСПОРТ 123456789",
            "パスポート: AB1234567",
            "护照 123456789",
            "123456789 passport",
        ] {
            assert!(kinds(text).contains(&"passport"), "{text} -> {:?}", kinds(text));
        }
        // The digit-run detectors also see this number; the passport hit is the one kept.
        assert_eq!(kinds("passport: 123456789"), vec!["passport"]);
        for text in ["Order 987654321", "version 2.10.3", "tracking 123456789012", "AB1234567"] {
            assert!(!kinds(text).contains(&"passport"), "{text} -> {:?}", kinds(text));
        }
    }

    #[test]
    fn street_addresses_are_found_and_prose_is_not() {
        for text in ["123 Main Street", "1600 Pennsylvania Ave NW", "500 Market St, Apt 4B", "10 Downing St #5"] {
            assert!(kinds(text).contains(&"address"), "{text} -> {:?}", kinds(text));
        }
        for text in ["the main street", "3rd Street", "5 drive tests", "version 2 lane", "123 main street"] {
            assert!(!kinds(text).contains(&"address"), "{text} -> {:?}", kinds(text));
        }
    }

    #[test]
    fn country_address_formats_are_found_and_ordinary_text_is_not() {
        for text in [
            "Hauptstraße 12, 10115 Berlin",
            "Sonnengasse 283, 37868 Köln",
            "Marktplatz 7",
            "Bachring 58a, 58741 Hamburg",
            "Jl. Sudirman No. 45, Jakarta 10310",
            "Jalan Merdeka 12, Jakarta 10310",
            "Ship to: Sonnengasse 283, 37868 Köln",
            "Kirim ke: Jl. Merdeka No. 19",
        ] {
            assert!(kinds(text).contains(&"address"), "{text} -> {:?}", kinds(text));
        }
        for text in ["Wegweiser 12", "let weg = 3;", "the ring 5 test", "Jl. without a number", "jl: value", "Ring buffer of 5", "Spring 5"] {
            assert!(!kinds(text).contains(&"address"), "{text} -> {:?}", kinds(text));
        }
    }

    #[test]
    fn names_only_after_an_honorific_or_a_label() {
        for text in ["Dr. Grace Hopper", "Patient Name: Ada Lovelace", "full_name: Grace Hopper", "Mr. O'Brien-Smith", "Ms. J. K. Rowling"] {
            assert!(kinds(text).contains(&"name"), "{text} -> {:?}", kinds(text));
        }
        for text in ["name: foo", "filename: main.rs", r#"customer_name = """#, "the quick brown fox", "Name: x", "first_name: String", "last_name: Option"] {
            assert!(!kinds(text).contains(&"name"), "{text} -> {:?}", kinds(text));
        }
    }

    #[test]
    fn gazetteer_names_are_found_and_ordinary_capitalized_pairs_are_not() {
        for text in ["Thanks,\nThomas Lee\n", "Dear Jane Smith,", "cc: Budi Santoso", "Jürgen Müller wrote:", "Hormat kami,\nSiti Rahayu"] {
            assert!(kinds(text).contains(&"name"), "{text} -> {:?}", kinds(text));
        }
        // Places, types and common-word names without a label are not names.
        for text in ["Main Street", "New York", "Vec String", "Error Handling", "Linux Kernel", "Jane", "Mark Smith", "Spring Boot"] {
            assert!(!kinds(text).contains(&"name"), "{text} -> {:?}", kinds(text));
        }
    }

    #[test]
    fn evaded_names_and_addresses_are_found_and_mapped_back() {
        use base64::Engine as _;
        // Zero-width characters, a homoglyph, a line break: the hit covers the original.
        for (text, kind, needle) in [
            ("Customer: Jane\u{200b} Smith", "name", "Smith"),
            ("Customer: J\u{430}ne Smith", "name", "Smith"),
            ("Customer: Jane\nSmith", "name", "Smith"),
            ("Anschrift: Hauptstra\u{200b}ße 12, 10115 Berlin", "address", "Berlin"),
        ] {
            let hits = PiiSet::new().scan(text.as_bytes());
            let h = hits.iter().find(|h| h.kind == kind).unwrap_or_else(|| panic!("{text:?} -> {hits:?}"));
            assert!(text.is_char_boundary(h.start) && text.is_char_boundary(h.end), "{text:?} -> {h:?}");
            assert!(text[h.start..h.end].contains(needle), "{text:?} -> {:?}", &text[h.start..h.end]);
        }
        // A zero-width character inside one word does not make it a name.
        assert!(!kinds("J\u{200b}ane").contains(&"name"));
        // Base64 under a data key: the run is reported with the decoded kind.
        let encoded = base64::engine::general_purpose::STANDARD.encode("Customer: Jane Smith");
        let text = format!("data: {encoded}");
        let hits = PiiSet::new().scan(text.as_bytes());
        assert!(hits.iter().any(|h| h.kind == "name"), "{text} -> {hits:?}");
        assert!(hits.iter().all(|h| h.end <= text.len()));
    }

    #[test]
    fn the_normalizer_prefilter_covers_every_evasive_character() {
        let mut chars = vec!['\u{200b}', '\u{200c}', '\u{200d}', '\u{2060}', '\u{feff}', '\u{ad}'];
        chars.extend(('\u{0}'..='\u{ffff}').filter(|c| homoglyph(*c).is_some()));
        for c in chars {
            let mut buf = [0u8; 4];
            assert!(may_need_normalizing(c.encode_utf8(&mut buf).as_bytes()), "{c:?} has no prefilter lead byte");
        }
    }

    #[test]
    fn the_name_gazetteers_are_sorted() {
        for list in [GIVEN_NAMES, FAMILY_NAMES, AMBIGUOUS_NAMES] {
            assert!(list.windows(2).all(|w| w[0] < w[1]), "unsorted: {:?}", list.windows(2).find(|w| w[0] >= w[1]));
        }
    }

    #[test]
    fn structured_keys_need_a_human_parent_and_skip_manifests() {
        for (text, kind) in [
            ("Customer: Jane Doe\n", "name"),
            ("author: Jane Doe\n", "name"),
            ("customer_name = \"Jane Doe\"\n", "name"),
            ("Nama pelanggan: Budi Santoso\n", "name"),
            ("Kontakt: Jürgen Müller\n", "name"),
            ("Anschrift: Hauptstraße 12, 10115 Berlin\n", "address"),
            ("billing_address: 123 Main Street, Springfield, IL 62704\n", "address"),
            ("Alamat: Jl. Sudirman No. 45, Jakarta 10310\n", "address"),
            ("contact: Grace Hopper\n", "name"),
        ] {
            assert!(kinds(text).contains(&kind), "{text:?} -> {:?}", kinds(text));
        }
        for text in [
            // A bare `name:` is not a person.
            "name: Jane Doe\n",
            "name = \"Jane Doe\"\n",
            "first_name: String\n",
            "address: 0x7ffd5e3a\n",
            "address: 127.0.0.1\n",
            "address: 2001:db8::1\n",
            "address: https://example.com/x\n",
            "author: TODO\n",
            "owner: platform-team\n",
            "contact = customer.name\n",
            "owner: None\n",
            // A package manifest's author is project metadata, not a person's data.
            "{\"name\": \"widget\", \"author\": \"Jane Doe\", \"dependencies\": {\"left-pad\": \"1\"}}\n",
            "[package]\nname = \"widget\"\nauthors = [\"Jane Doe <jane@example.com>\"]\n[dependencies]\nserde = \"1\"\n",
        ] {
            assert!(!kinds(text).contains(&"name") && !kinds(text).contains(&"address"), "{text:?} -> {:?}", kinds(text));
        }
    }

    #[test]
    fn chain_scan_finds_exactly_what_a_whole_payload_scan_finds() {
        let set = PiiSet::new();
        let shapes = [&set.card, &set.ssn, &set.sin_spaced, &set.nhs, &set.personnummer, &set.aadhaar, &set.rrn];
        let id_shapes = [&set.ahv, &set.belgian, &set.nir, &set.cpf, &set.cnpj, &set.rut];
        // Digits, every separator, word characters, and bytes outside ASCII.
        let alphabet = b"0123456789 -+aX_.\n\t/ABKk\x80";
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..300 {
            let len = (next() % 300) as usize;
            let data: Vec<u8> = (0..len).map(|_| alphabet[(next() % alphabet.len() as u64) as usize]).collect();
            for (in_chain, shapes) in [(chain_byte as fn(u8) -> bool, &shapes[..]), (id_chain_byte, &id_shapes[..])] {
                for re in shapes {
                    let whole: Vec<(usize, usize)> = re.find_iter(&data).map(|m| (m.start(), m.end())).collect();
                    let mut chained = Vec::new();
                    for_each_chain(&data, in_chain, |slice, base| chained.extend(re.find_iter(slice).map(|m| (base + m.start(), base + m.end()))));
                    assert_eq!(whole, chained, "{}", String::from_utf8_lossy(&data));
                }
            }
        }
    }

    // The word-run scan must decide exactly what the whole-payload regexes decided:
    // same hits, same spans, no extra.
    #[test]
    fn word_run_scan_finds_exactly_what_the_patterns_find() {
        let set = PiiSet::new();
        let pattern_hits = |data: &[u8]| -> Vec<(&'static str, usize, usize)> {
            let mut v = Vec::new();
            for m in set.dni.find_iter(data) {
                if dni_ok(&text(&m)) {
                    v.push(("dni", m.start(), m.end()));
                }
            }
            for m in set.nie.find_iter(data) {
                if nie_ok(&text(&m)) {
                    v.push(("nie", m.start(), m.end()));
                }
            }
            for m in set.cf.find_iter(data) {
                if codice_fiscale_ok(&text(&m)) {
                    v.push(("codice_fiscale", m.start(), m.end()));
                }
            }
            for m in set.nric.find_iter(data) {
                if nric_ok(&text(&m)) {
                    v.push(("nric", m.start(), m.end()));
                }
            }
            for m in set.tdc.find_iter(data) {
                let b = m.as_bytes();
                if tdc_ok(b[0], &digits(&b[1..])) {
                    v.push(("tdc", m.start(), m.end()));
                }
            }
            for m in set.pan.find_iter(data) {
                v.push(("pan", m.start(), m.end()));
            }
            for m in set.curp.find_iter(data) {
                if curp_ok(&text(&m)) {
                    v.push(("curp", m.start(), m.end()));
                }
            }
            for m in set.btc.find_iter(data) {
                if btc_ok(&text(&m)) {
                    v.push(("btc_address", m.start(), m.end()));
                }
            }
            v.sort();
            v
        };
        let fused_hits = |data: &[u8]| -> Vec<(&'static str, usize, usize)> {
            let mut v = Vec::new();
            set.hits_word_shapes(data, &mut |kind, _, start, end, _| v.push((kind, start, end)));
            // The pass also decides other kinds (country addresses); this test is
            // about the walked shapes and their regexes.
            v.retain(|(kind, _, _)| matches!(*kind, "dni" | "nie" | "codice_fiscale" | "nric" | "tdc" | "pan" | "curp" | "btc_address"));
            v.sort();
            v
        };
        let alphabet = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_ -./";
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut cases: Vec<Vec<u8>> = Vec::new();
        for _ in 0..400 {
            let len = (next() % 200) as usize;
            cases.push((0..len).map(|_| alphabet[(next() % alphabet.len() as u64) as usize]).collect());
        }
        // Shape-conforming strings (the validators still decide), next to word noise.
        for s in ["12345678Z", "X1234567L", "S1234567D", "A123456789", "ABCPQ1234Z", "ABCDE12A34A567B", "AAAA001234HBBBBB01", "1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2", "x 12345678Z_ X1234567L S1234567D"] {
            cases.push(s.as_bytes().to_vec());
        }
        for data in &cases {
            assert_eq!(pattern_hits(data), fused_hits(data), "{}", String::from_utf8_lossy(data));
        }
    }

    // The walked shapes must be exactly the spans their regexes matched.
    #[test]
    fn walked_letter_shapes_find_exactly_what_the_patterns_find() {
        let nino = re(r"(?-u:\b)[A-Z]{2} ?\d{2} ?\d{2} ?\d{2} ?[A-D](?-u:\b)");
        let hetu = re(r"(?-u:\b)\d{6}[+\-A-FU-Y]\d{3}[0-9A-Y](?-u:\b)");
        let iban = re(r"(?-u:\b)[A-Za-z]{2}\d{2}[ A-Za-z0-9]{8,}");
        let alphabet = b"0123456789ABCDFGUXYZ +-_.\n";
        let mut state = 0x1234_5678_9ABC_DEF1u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..600 {
            let len = (next() % 140) as usize;
            let data: Vec<u8> = (0..len).map(|_| alphabet[(next() % alphabet.len() as u64) as usize]).collect();
            let spans = |re: &Regex| -> Vec<(usize, usize)> { re.find_iter(&data).map(|m| (m.start(), m.end())).collect() };
            assert_eq!(spans(&nino), find_nino(&data), "{}", String::from_utf8_lossy(&data));
            assert_eq!(spans(&hetu), find_hetu(&data), "{}", String::from_utf8_lossy(&data));
            assert_eq!(spans(&iban), find_iban(&data), "{}", String::from_utf8_lossy(&data));
        }
    }

    // Searching windows around passport words must give the same spans as the
    // whole-payload pass with the same before/after rule.
    #[test]
    fn passport_windows_find_exactly_what_the_whole_payload_pass_finds() {
        let set = PiiSet::new();
        let alphabet = b"passport PASSPORT 123456789-AB\n";
        let mut state = 0xDEAD_BEEF_CAFE_F00Du64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut cases: Vec<Vec<u8>> = ["passport AB1234567", "123456789 passport", "Passport No: 1234567", "xpassport 123456789", "passport: 123456789 and 987654321"]
            .iter()
            .map(|s| s.as_bytes().to_vec())
            .collect();
        for _ in 0..400 {
            let len = (next() % 300) as usize;
            cases.push((0..len).map(|_| alphabet[(next() % alphabet.len() as u64) as usize]).collect());
        }
        let mut found = 0;
        for data in &cases {
            let data = data.as_slice();
            let whole: Vec<(usize, usize)> = set
                .passport
                .find_iter(data)
                .filter_map(|m| {
                    let ndigits = m.as_bytes().iter().filter(|b| b.is_ascii_digit()).count();
                    let before = set.passport_context.is_match(&data[m.start().saturating_sub(40)..m.start()]);
                    let after = set.passport_context.is_match(&data[m.end()..(m.end() + 20).min(data.len())]);
                    ((6..=9).contains(&ndigits) && (before || after)).then_some((m.start(), m.end()))
                })
                .collect();
            found += whole.len();
            assert_eq!(whole, set.find_passports(data), "{}", String::from_utf8_lossy(data));
        }
        assert!(found > 0, "the generated corpus never exercised a passport hit");
    }

    #[test]
    fn names_and_addresses_are_use_only_when_enforced() {
        assert!(is_use_only("name") && is_use_only("address"));
        assert!(!is_use_only("email") && !is_use_only("iban"));
    }

    #[test]
    fn every_kind_is_documented() {
        let mut seen: Vec<&str> = KINDS.iter().map(|k| k.0).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), KINDS.len(), "a kind is listed twice");
        assert!(KINDS.iter().all(|k| k.1.len() == 2 && !k.2.is_empty()));
    }
}
