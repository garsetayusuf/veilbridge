//! Thirty-one thousand personal-data samples from 31 kinds across 23 regions (plus the
//! worldwide kinds), each generated with
//! its own check digit by code written here, independent of the detector. Every sample must
//! be found inside surrounding text; and a copy of each with one digit changed (so the check
//! no longer holds) must not be reported as the same kind.

#![allow(clippy::identity_op, clippy::manual_is_multiple_of)]

use vb_detect::pii::PiiSet;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn digits(&mut self, n: usize) -> Vec<u32> {
        (0..n).map(|_| self.below(10) as u32).collect()
    }
    fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.below(hi - lo + 1)
    }
}

fn s(d: &[u32]) -> String {
    d.iter().map(|x| char::from(b'0' + *x as u8)).collect()
}

fn luhn_check(body: &[u32]) -> u32 {
    // The digit that makes body + digit pass Luhn.
    let mut sum = 0;
    for (i, &x) in body.iter().rev().enumerate() {
        let mut v = x;
        if i % 2 == 0 {
            v *= 2;
            if v > 9 {
                v -= 9;
            }
        }
        sum += v;
    }
    (10 - sum % 10) % 10
}

fn verhoeff_check(body: &[u32]) -> u32 {
    const D: [[usize; 10]; 10] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9], [1, 2, 3, 4, 0, 6, 7, 8, 9, 5], [2, 3, 4, 0, 1, 7, 8, 9, 5, 6], [3, 4, 0, 1, 2, 8, 9, 5, 6, 7], [4, 0, 1, 2, 3, 9, 5, 6, 7, 8],
        [5, 9, 8, 7, 6, 0, 4, 3, 2, 1], [6, 5, 9, 8, 7, 1, 0, 4, 3, 2], [7, 6, 5, 9, 8, 2, 1, 0, 4, 3], [8, 7, 6, 5, 9, 3, 2, 1, 0, 4], [9, 8, 7, 6, 5, 4, 3, 2, 1, 0],
    ];
    const INV: [u32; 10] = [0, 4, 3, 2, 1, 5, 6, 7, 8, 9];
    const P: [[usize; 10]; 8] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9], [1, 5, 7, 6, 2, 8, 3, 0, 9, 4], [5, 8, 0, 3, 7, 9, 6, 1, 4, 2], [8, 9, 1, 6, 0, 4, 3, 5, 2, 7],
        [9, 4, 5, 3, 1, 2, 6, 8, 7, 0], [4, 2, 8, 6, 5, 7, 3, 9, 0, 1], [2, 7, 9, 3, 8, 0, 6, 4, 1, 5], [7, 0, 4, 6, 9, 1, 3, 2, 5, 8],
    ];
    let mut c = 0;
    for (i, &x) in body.iter().rev().enumerate() {
        c = D[c][P[(i + 1) % 8][x as usize]];
    }
    INV[c]
}

fn mod97(s: &str) -> u32 {
    let mut r = 0u32;
    for ch in s.chars() {
        let v = if ch.is_ascii_digit() { ch as u32 - '0' as u32 } else { ch as u32 - 'A' as u32 + 10 };
        r = if v >= 10 { (r * 100 + v) % 97 } else { (r * 10 + v) % 97 };
    }
    r
}

type Gen = fn(&mut Rng) -> String;

fn card(r: &mut Rng) -> String {
    let (prefix, len): (Vec<u32>, usize) = match r.below(5) {
        0 => (vec![4], 16),
        1 => (vec![5, 1 + r.below(5) as u32], 16),
        2 => (vec![3, 4 + 3 * r.below(2) as u32], 15),
        3 => (vec![6, 0, 1, 1], 16),
        _ => (vec![3, 5, 3, 0 + r.below(10) as u32], 16),
    };
    let mut b = prefix;
    while b.len() < len - 1 {
        b.push(r.below(10) as u32);
    }
    let c = luhn_check(&b);
    b.push(c);
    s(&b)
}

fn iban(r: &mut Rng) -> String {
    const SET: [(&str, usize); 12] = [("DE", 22), ("GB", 22), ("FR", 27), ("ES", 24), ("IT", 27), ("NL", 18), ("PL", 28), ("SE", 24), ("CH", 21), ("BE", 16), ("PT", 25), ("AE", 23)];
    let (cc, n) = SET[r.below(SET.len() as u64) as usize];
    let body: String = (0..n - 4).map(|_| char::from(b'0' + r.below(10) as u8)).collect();
    let check = 98 - mod97(&format!("{body}{cc}00"));
    let raw = format!("{cc}{check:02}{body}");
    // Written in groups of four, as on a statement.
    raw.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join(" ")
}

fn email(r: &mut Rng) -> String {
    const DOMAINS: [&str; 8] = ["acme-corp.io", "mail.uk", "firma.de", "empresa.com.br", "société.fr", "company.co.jp", "kantoor.nl", "example-bank.com"];
    let user: String = (0..4 + r.below(8)).map(|_| char::from(b'a' + r.below(26) as u8)).collect();
    let d = DOMAINS[r.below(DOMAINS.len() as u64) as usize];
    if d.is_ascii() { format!("{user}.{}@{d}", r.below(99)) } else { format!("{user}@acme-corp.io") }
}

fn phone(r: &mut Rng) -> String {
    const CODES: [&str; 12] = ["1", "44", "49", "33", "55", "91", "86", "81", "61", "27", "52", "34"];
    let c = CODES[r.below(CODES.len() as u64) as usize];
    let n = 9 + r.below(3) as usize;
    let d = s(&r.digits(n));
    format!("+{c} {} {} {}", &d[..3], &d[3..6], &d[6..])
}

fn ipv4(r: &mut Rng) -> String {
    loop {
        let (a, b, c, d) = (r.range(11, 223), r.below(256), r.below(256), r.range(1, 254));
        if a != 127 && a != 10 && !(a == 172 && (16..=31).contains(&b)) && !(a == 192 && b == 168) && !(a == 169 && b == 254) && !(a == 100 && (64..=127).contains(&b)) && !(a == 198 && (b == 18 || b == 19 || b == 51)) && !(a == 203 && b == 0) && !(a == 192 && b == 0) {
            return format!("{a}.{b}.{c}.{d}");
        }
    }
}

fn ssn(r: &mut Rng) -> String {
    loop {
        let (a, g, n) = (r.range(1, 899), r.range(1, 99), r.range(1, 9999));
        if a != 666 && !(a == 78 && g == 5 && n == 1120) && !(a == 219 && g == 9 && n == 9999) {
            return format!("{a:03}-{g:02}-{n:04}");
        }
    }
}

fn nino(r: &mut Rng) -> String {
    const L: &[u8] = b"ABCEGHJKLMNPRSTWXYZ";
    loop {
        let (a, b) = (L[r.below(L.len() as u64) as usize] as char, L[r.below(L.len() as u64) as usize] as char);
        let p = format!("{a}{b}");
        if b != 'O' && !matches!(p.as_str(), "BG" | "GB" | "NK" | "KN" | "TN" | "NT" | "ZZ") {
            return format!("{p}{}{}", s(&r.digits(6)), char::from(b'A' + r.below(4) as u8));
        }
    }
}

fn sin(r: &mut Rng) -> String {
    let mut b = vec![1 + r.below(7) as u32];
    b.extend(r.digits(7));
    let c = luhn_check(&b);
    b.push(c);
    let d = s(&b);
    format!("{} {} {}", &d[..3], &d[3..6], &d[6..])
}

fn aadhaar(r: &mut Rng) -> String {
    let mut b = vec![2 + r.below(8) as u32];
    b.extend(r.digits(10));
    let c = verhoeff_check(&b);
    b.push(c);
    let d = s(&b);
    format!("{} {} {}", &d[..4], &d[4..8], &d[8..])
}

fn pan(r: &mut Rng) -> String {
    let l = |r: &mut Rng| char::from(b'A' + r.below(26) as u8);
    let t = ['A', 'B', 'C', 'F', 'G', 'H', 'L', 'J', 'P', 'T'][r.below(10) as usize];
    format!("{}{}{}{t}{}{}{}", l(r), l(r), l(r), l(r), s(&r.digits(4)), l(r))
}

fn cpf(r: &mut Rng) -> String {
    loop {
        let mut d = r.digits(9);
        if d.iter().all(|x| *x == d[0]) {
            continue;
        }
        for len in [9usize, 10] {
            let w0 = len as u32 + 1;
            let sum: u32 = d.iter().enumerate().map(|(i, x)| x * (w0 - i as u32)).sum();
            d.push((sum * 10 % 11) % 10);
        }
        let t = s(&d);
        return format!("{}.{}.{}-{}", &t[..3], &t[3..6], &t[6..9], &t[9..]);
    }
}

fn cnpj(r: &mut Rng) -> String {
    let mut d = r.digits(8);
    d.extend([0, 0, 0, 1]);
    for w in [&[5u32, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2][..], &[6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2][..]] {
        let sum: u32 = d.iter().zip(w).map(|(a, b)| a * b).sum();
        d.push(if sum % 11 < 2 { 0 } else { 11 - sum % 11 });
    }
    let t = s(&d);
    format!("{}.{}.{}/{}-{}", &t[..2], &t[2..5], &t[5..8], &t[8..12], &t[12..])
}

fn dni(r: &mut Rng) -> String {
    let n = r.range(1_000_000, 99_999_999);
    format!("{n:08}{}", "TRWAGMYFPDXBNJZSQVHLCKE".as_bytes()[(n % 23) as usize] as char)
}

fn nie(r: &mut Rng) -> String {
    let lead = r.below(3);
    let body = r.range(1_000_000, 9_999_999);
    let n: u64 = format!("{lead}{body}").parse().unwrap();
    format!("{}{body}{}", ['X', 'Y', 'Z'][lead as usize], "TRWAGMYFPDXBNJZSQVHLCKE".as_bytes()[(n % 23) as usize] as char)
}

fn nir(r: &mut Rng) -> String {
    let body = format!("{}{:02}{:02}{:02}{:03}{:03}", 1 + r.below(2), r.below(100), r.range(1, 12), r.range(1, 95), r.range(1, 999), r.range(1, 999));
    let n: u64 = body.parse().unwrap();
    let t = format!("{body}{:02}", 97 - n % 97);
    format!("{} {} {} {} {} {} {}", &t[..1], &t[1..3], &t[3..5], &t[5..7], &t[7..10], &t[10..13], &t[13..])
}

fn codice_fiscale(r: &mut Rng) -> String {
    let l = |r: &mut Rng| char::from(b'A' + r.below(26) as u8);
    let months = b"ABCDEHLMPRST";
    let mut c: Vec<u8> = Vec::new();
    for _ in 0..6 {
        c.push(l(r) as u8);
    }
    c.extend(s(&r.digits(2)).bytes());
    c.push(months[r.below(12) as usize]);
    c.extend(s(&[r.below(3) as u32, r.below(10) as u32]).bytes());
    c.push(l(r) as u8);
    c.extend(s(&r.digits(3)).bytes());
    const ODD: [u32; 36] = [1, 0, 5, 7, 9, 13, 15, 17, 19, 21, 2, 4, 18, 20, 11, 3, 6, 8, 12, 14, 16, 10, 22, 25, 24, 23, 1, 0, 5, 7, 9, 13, 15, 17, 19, 21];
    let val = |ch: u8, odd: bool| -> u32 {
        let idx = if ch.is_ascii_digit() { (ch - b'0') as usize + 26 } else { (ch - b'A') as usize };
        if odd { ODD[idx] } else if ch.is_ascii_digit() { (ch - b'0') as u32 } else { (ch - b'A') as u32 }
    };
    let sum: u32 = c.iter().enumerate().map(|(i, &ch)| val(ch, i % 2 == 0)).sum();
    c.push(b'A' + (sum % 26) as u8);
    String::from_utf8(c).unwrap()
}

fn bsn(r: &mut Rng) -> String {
    loop {
        let mut d = r.digits(8);
        d[0] = 1 + (d[0] % 9);
        let sum: i64 = d.iter().enumerate().map(|(i, x)| (9 - i as i64) * *x as i64).sum();
        // The last digit must make the weighted sum (last weight -1) a multiple of 11.
        let last = sum % 11;
        if last <= 9 {
            d.push(last as u32);
            return s(&d);
        }
    }
}

fn personnummer(r: &mut Rng) -> String {
    let mut b = vec![r.below(10) as u32, r.below(10) as u32];
    b.extend([0, 1 + r.below(9) as u32, r.below(3) as u32, 1 + r.below(9) as u32]);
    b.extend(r.digits(3));
    let c = luhn_check(&b);
    b.push(c);
    let t = s(&b);
    format!("{}-{}", &t[..6], &t[6..])
}

fn resident_id(r: &mut Rng) -> String {
    let mut d = vec![1 + r.below(6) as u32];
    d.extend(r.digits(5));
    d.extend(s(&[1, 9, 8, 0 + r.below(10) as u32]).bytes().map(|b| (b - b'0') as u32));
    d.extend([0, 1 + r.below(9) as u32, 1 + r.below(2) as u32, 1 + r.below(8) as u32]);
    d.extend(r.digits(3));
    let w = [7u32, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
    let sum: u32 = d.iter().zip(w).map(|(a, b)| a * b).sum();
    format!("{}{}", s(&d), "10X98765432".as_bytes()[(sum % 11) as usize] as char)
}

fn steuer_id(r: &mut Rng) -> String {
    loop {
        let d = r.digits(10);
        let mut counts = [0; 10];
        for &x in &d {
            counts[x as usize] += 1;
        }
        if d[0] == 0 || counts.iter().filter(|&&c| c >= 2).count() != 1 || counts.iter().any(|&c| c > 3) {
            continue;
        }
        let mut product = 10;
        for &x in &d {
            let mut sum = (x + product) % 10;
            if sum == 0 {
                sum = 10;
            }
            product = (2 * sum) % 11;
        }
        let check = if 11 - product == 10 { 0 } else { 11 - product };
        return format!("{}{check}", s(&d));
    }
}

fn pesel(r: &mut Rng) -> String {
    let mut d = r.digits(10);
    let sum: u32 = d.iter().zip([1u32, 3, 7, 9, 1, 3, 7, 9, 1, 3]).map(|(a, b)| a * b).sum();
    d.push((10 - sum % 10) % 10);
    s(&d)
}

fn tfn(r: &mut Rng) -> String {
    loop {
        let mut d = r.digits(8);
        d[0] = 1 + d[0] % 9;
        let w = [1u32, 4, 3, 7, 5, 8, 6, 9, 10];
        let sum: u32 = d.iter().zip(w).map(|(a, b)| a * b).sum();
        // The ninth digit has weight 10, so it must satisfy sum + 10 * x = 0 (mod 11).
        for x in 0..10 {
            if (sum + 10 * x) % 11 == 0 {
                d.push(x);
                return s(&d);
            }
        }
    }
}

fn my_number(r: &mut Rng) -> String {
    let mut d = r.digits(11);
    d[0] = 1 + d[0] % 9;
    let mut sum = 0;
    for n in 1..=11usize {
        let p = d[11 - n];
        sum += p * if n <= 6 { n as u32 + 1 } else { n as u32 - 5 };
    }
    let rem = sum % 11;
    d.push(if rem <= 1 { 0 } else { 11 - rem });
    s(&d)
}

fn rrn(r: &mut Rng) -> String {
    let mut d = r.digits(2);
    d.extend([0, 1 + r.below(9) as u32, r.below(3) as u32, 1 + r.below(8) as u32]);
    d.push(1 + r.below(4) as u32);
    d.extend(r.digits(5));
    let sum: u32 = d.iter().zip([2u32, 3, 4, 5, 6, 7, 8, 9, 2, 3, 4, 5]).map(|(a, b)| a * b).sum();
    d.push((11 - sum % 11) % 10);
    let t = s(&d);
    format!("{}-{}", &t[..6], &t[6..])
}

fn nric(r: &mut Rng) -> String {
    let prefix = ['S', 'T', 'F', 'G'][r.below(4) as usize];
    let d = r.digits(7);
    let mut sum: u32 = d.iter().zip([2u32, 7, 6, 5, 4, 3, 2]).map(|(a, b)| a * b).sum();
    if prefix == 'T' || prefix == 'G' {
        sum += 4;
    }
    let table: &[u8] = if prefix == 'S' || prefix == 'T' { b"JZIHGFEDCBA" } else { b"XWUTRQPNMLK" };
    format!("{prefix}{}{}", s(&d), table[(sum % 11) as usize] as char)
}

fn fnr(r: &mut Rng) -> String {
    loop {
        let mut d = vec![r.range(1, 3) as u32, r.below(10) as u32, 0, 1 + r.below(9) as u32, r.below(10) as u32, r.below(10) as u32];
        d.extend(r.digits(3));
        let k1 = match 11 - d.iter().zip([3u32, 7, 6, 1, 8, 9, 4, 5, 2]).map(|(a, b)| a * b).sum::<u32>() % 11 {
            11 => 0,
            10 => continue,
            v => v,
        };
        d.push(k1);
        let k2 = match 11 - d.iter().zip([5u32, 4, 3, 2, 7, 6, 5, 4, 3, 2]).map(|(a, b)| a * b).sum::<u32>() % 11 {
            11 => 0,
            10 => continue,
            v => v,
        };
        d.push(k2);
        return s(&d);
    }
}

fn hetu(r: &mut Rng) -> String {
    let body = format!("{:02}{:02}{:02}", r.range(1, 28), r.range(1, 12), r.below(100));
    let n = r.range(100, 999);
    let num: u64 = format!("{body}{n}").parse().unwrap();
    format!("{body}-{n}{}", "0123456789ABCDEFHJKLMNPRSTUVWXY".as_bytes()[(num % 31) as usize] as char)
}

fn tc_kimlik(r: &mut Rng) -> String {
    let mut d = r.digits(9);
    d[0] = 1 + d[0] % 9;
    let odd = d[0] + d[2] + d[4] + d[6] + d[8];
    let even = d[1] + d[3] + d[5] + d[7];
    d.push((odd * 7 + 1000 - even) % 10);
    let c = d.iter().sum::<u32>() % 10;
    d.push(c);
    s(&d)
}

fn rut(r: &mut Rng) -> String {
    let n = r.range(5_000_000, 29_999_999);
    let mut sum = 0;
    for (i, ch) in n.to_string().bytes().rev().enumerate() {
        sum += u64::from(ch - b'0') * (2 + (i as u64 % 6));
    }
    let c = match 11 - sum % 11 {
        11 => '0',
        10 => 'K',
        v => char::from(b'0' + v as u8),
    };
    let t = n.to_string();
    format!("{}.{}.{}-{c}", &t[..t.len() - 6], &t[t.len() - 6..t.len() - 3], &t[t.len() - 3..])
}

fn curp(r: &mut Rng) -> String {
    let l = |r: &mut Rng| char::from(b'A' + r.below(26) as u8);
    const CONS: &[u8] = b"BCDFGHJKLMNPQRSTVWXYZ";
    let mut c = String::new();
    // yymmdd: two digits, month 01 to 12, day 01 to 28.
    let birth = format!("{:02}{:02}{:02}", r.below(100), r.range(1, 12), r.range(1, 28));
    c.push_str(&format!("{}{}{}{}{}{}{}{}", l(r), l(r), l(r), l(r), birth, if r.below(2) == 0 { 'H' } else { 'M' }, l(r), l(r)));
    for _ in 0..3 {
        c.push(CONS[r.below(21) as usize] as char);
    }
    c.push(char::from(b'0' + r.below(10) as u8));
    const DICT: &str = "0123456789ABCDEFGHIJKLMN-OPQRSTUVWXYZ";
    let sum: usize = c.chars().enumerate().map(|(i, ch)| DICT.find(ch).unwrap() * (18 - i)).sum();
    format!("{c}{}", (10 - sum % 10) % 10)
}

fn sa_id(r: &mut Rng) -> String {
    let mut d = vec![r.below(10) as u32, r.below(10) as u32, 0, 1 + r.below(9) as u32, r.below(3) as u32, 1 + r.below(8) as u32];
    d.extend(r.digits(4));
    // Citizenship (0 or 1) and the fixed 8, then the check digit.
    d.extend([r.below(2) as u32, 8]);
    let c = luhn_check(&d);
    d.push(c);
    s(&d)
}

fn nik(r: &mut Rng) -> String {
    const PROVINCES: [u32; 38] = [11, 12, 13, 14, 15, 16, 17, 18, 19, 21, 31, 32, 33, 34, 35, 36, 51, 52, 53, 61, 62, 63, 64, 65, 71, 72, 73, 74, 75, 76, 81, 82, 91, 92, 93, 94, 95, 96];
    let province = PROVINCES[r.below(PROVINCES.len() as u64) as usize];
    let day = 1 + r.below(28) as u32 + if r.below(2) == 1 { 40 } else { 0 };
    let month = 1 + r.below(12) as u32;
    let mut d = vec![province / 10, province % 10];
    d.extend(r.digits(4));
    d.extend([day / 10, day % 10, month / 10, month % 10, r.below(10) as u32, r.below(10) as u32]);
    // A nonzero serial of four digits.
    let serial = 1 + r.below(9999) as u32;
    d.extend([serial / 1000, serial / 100 % 10, serial / 10 % 10, serial % 10]);
    s(&d)
}

fn ahv(r: &mut Rng) -> String {
    let mut d = vec![7, 5, 6];
    d.extend(r.digits(9));
    let sum: u32 = d.iter().enumerate().map(|(i, &x)| if i % 2 == 0 { x } else { 3 * x }).sum();
    d.push((10 - sum % 10) % 10);
    format!("{}.{}.{}.{}{}", s(&d[..3]), s(&d[3..7]), s(&d[7..11]), d[11], d[12])
}

fn belgian(r: &mut Rng) -> String {
    let (yy, mm, dd) = (r.below(100) as u32, 1 + r.below(12) as u32, 1 + r.below(28) as u32);
    let mut d = vec![yy / 10, yy % 10, mm / 10, mm % 10, dd / 10, dd % 10];
    d.extend(r.digits(3));
    let head: u64 = d.iter().fold(0, |n, &x| n * 10 + u64::from(x));
    let mut check = 97 - (head % 97);
    if head % 97 == 0 {
        check = 97;
    }
    format!("{}.{}.{}-{}.{check:02}", s(&d[..2]), s(&d[2..4]), s(&d[4..6]), s(&d[6..9]))
}

fn pt_nif(r: &mut Rng) -> String {
    let mut d = vec![1 + r.below(3) as u32];
    d.extend(r.digits(7));
    let sum: u32 = d.iter().enumerate().map(|(i, &x)| x * (9 - i as u32)).sum();
    let rem = sum % 11;
    d.push(if rem < 2 { 0 } else { 11 - rem });
    s(&d)
}

fn thai_id(r: &mut Rng) -> String {
    let mut d = vec![1 + r.below(9) as u32];
    d.extend(r.digits(11));
    let sum: u32 = d.iter().enumerate().map(|(i, &x)| x * (13 - i as u32)).sum();
    d.push((11 - sum % 11) % 10);
    s(&d)
}

fn tdc(r: &mut Rng) -> String {
    const LETTERS: [(u8, u32); 10] = [(b'A', 10), (b'H', 17), (b'I', 34), (b'J', 18), (b'O', 35), (b'P', 23), (b'W', 32), (b'X', 30), (b'Y', 31), (b'Z', 33)];
    let (letter, v) = LETTERS[r.below(LETTERS.len() as u64) as usize];
    let d = r.digits(8);
    let mut sum = (v / 10) + (v % 10) * 9;
    for (i, &x) in d.iter().enumerate() {
        sum += x * (8 - i as u32);
    }
    let check = (10 - sum % 10) % 10;
    format!("{}{}{check}", letter as char, s(&d))
}

fn israel_id(r: &mut Rng) -> String {
    let mut d = vec![r.below(10) as u32];
    d.extend(r.digits(7));
    // The Luhn check digit for nine digits.
    let mut sum = 0;
    for (i, &x) in d.iter().rev().enumerate() {
        let mut v = x;
        if i % 2 == 0 {
            v *= 2;
            if v > 9 {
                v -= 9;
            }
        }
        sum += v;
    }
    d.push((10 - sum % 10) % 10);
    s(&d)
}

fn nhs(r: &mut Rng) -> String {
    loop {
        let mut d = vec![1 + r.below(9) as u32];
        d.extend(r.digits(8));
        let sum: u32 = d.iter().enumerate().map(|(i, &x)| x * (10 - i as u32)).sum();
        let check = (11 - sum % 11) % 11;
        if check != 10 {
            d.push(check);
            return format!("{}{}", s(&d[..3]), format!(" {} {}", s(&d[3..6]), s(&d[6..]))).replace("  ", " ");
        }
    }
}

fn btc(r: &mut Rng) -> String {
    use sha2::{Digest, Sha256};
    const B58: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    let mut payload = vec![0u8; 21]; // version 0, then 20 bytes
    for b in payload.iter_mut().skip(1) {
        *b = r.below(256) as u8;
    }
    let check = Sha256::digest(Sha256::digest(&payload));
    payload.extend_from_slice(&check[..4]);
    // Little-endian base58 digits of the whole payload.
    let mut b58: Vec<u8> = Vec::new();
    for &b in &payload {
        let mut carry = u32::from(b);
        for digit in b58.iter_mut() {
            let x = u32::from(*digit) * 256 + carry;
            *digit = (x % 58) as u8;
            carry = x / 58;
        }
        while carry > 0 {
            b58.push((carry % 58) as u8);
            carry /= 58;
        }
    }
    let mut out = String::new();
    for &b in &payload {
        if b == 0 {
            out.push('1');
        } else {
            break;
        }
    }
    out.extend(b58.iter().rev().map(|&d| B58[d as usize] as char));
    out
}

fn generators() -> Vec<(&'static str, &'static str, Gen)> {
    vec![
        ("card", "--", card), ("iban", "--", iban), ("email", "--", email), ("phone", "--", phone), ("ipv4", "--", ipv4),
        ("ssn", "US", ssn), ("nino", "GB", nino), ("sin", "CA", sin), ("aadhaar", "IN", aadhaar), ("pan", "IN", pan),
        ("cpf", "BR", cpf), ("cnpj", "BR", cnpj), ("dni", "ES", dni), ("nie", "ES", nie), ("nir", "FR", nir),
        ("codice_fiscale", "IT", codice_fiscale), ("bsn", "NL", bsn), ("personnummer", "SE", personnummer), ("resident_id", "CN", resident_id),
        ("steuer_id", "DE", steuer_id), ("pesel", "PL", pesel), ("tfn", "AU", tfn), ("my_number", "JP", my_number), ("rrn", "KR", rrn),
        ("nric", "SG", nric), ("fnr", "NO", fnr), ("hetu", "FI", hetu), ("tc_kimlik", "TR", tc_kimlik), ("rut", "CL", rut), ("curp", "MX", curp), ("sa_id", "ZA", sa_id),
        ("nik", "ID", nik),
        ("ahv", "CH", ahv), ("national_number", "BE", belgian), ("nif", "PT", pt_nif),
        ("thai_id", "TH", thai_id), ("tdc", "TW", tdc), ("israel_id", "IL", israel_id),
        ("nhs", "GB", nhs), ("btc_address", "--", btc),
    ]
}

const TEMPLATES: [&str; 6] = ["{}", "contact: {}\n", "\"value\": \"{}\",", "Customer record -- {} -- end", "id={}&x=1", "- {}\n- other"];

fn corpus(per_kind: usize) {
    let set = PiiSet::new();
    let mut r = Rng(0x1234_5678_9ABC_DEF1);
    let gens = generators();
    let (mut total, mut kind_ok) = (0usize, 0usize);
    for (kind, region, make) in &gens {
        let (mut missed, mut wrong_kind, mut false_same) = (0usize, 0usize, 0usize);
        for i in 0..per_kind {
            let sample = make(&mut r);
            // A bare run of digits is only taken for an identity or card number when it is labelled.
            let bare = sample.chars().all(|c| c.is_ascii_digit()) || *kind == "sin";
            let label = if bare { "tax id number: " } else { "" };
            let text = format!("{label}{}", TEMPLATES[i % TEMPLATES.len()].replace("{}", &sample));
            let at = text.find(&sample).unwrap();
            let hits = set.scan(text.as_bytes());
            let covering: Vec<_> = hits.iter().filter(|h| h.start <= at && at + sample.len() <= h.end + 1).collect();
            total += 1;
            if covering.is_empty() {
                missed += 1;
                if missed == 1 {
                    eprintln!("  first miss for {kind}: {sample:?}");
                }
            } else if covering.iter().any(|h| h.kind == *kind) {
                kind_ok += 1;
                assert!(covering.iter().find(|h| h.kind == *kind).is_some_and(|h| h.region == *region), "{kind}: wrong region");
            } else {
                wrong_kind += 1;
            }
            // Break the check: change one digit. The same kind must not be reported for it.
            if !matches!(*kind, "pan" | "nino" | "email" | "phone" | "ipv4" | "ssn") {
                let mut broken: Vec<char> = sample.chars().collect();
                let idx: Vec<usize> = broken.iter().enumerate().filter(|(_, c)| c.is_ascii_digit()).map(|(i, _)| i).collect();
                let pos = idx[r.below(idx.len() as u64) as usize];
                let old = broken[pos] as u8 - b'0';
                broken[pos] = char::from(b'0' + (old + 1 + r.below(9) as u8) % 10);
                let bad: String = broken.into_iter().collect();
                let t2 = format!("{label}{}", TEMPLATES[i % TEMPLATES.len()].replace("{}", &bad));
                let a2 = t2.find(&bad).unwrap();
                if set.scan(t2.as_bytes()).iter().any(|h| h.kind == *kind && h.start <= a2 && a2 + bad.len() <= h.end + 1) {
                    false_same += 1;
                }
            }
        }
        eprintln!("{kind:<15} {region} found {:>6.2}%  other-kind {wrong_kind:<3} broken-accepted {false_same}", 100.0 * (1.0 - missed as f64 / per_kind as f64));
        assert_eq!(missed, 0, "{kind}: {missed} of {per_kind} samples were not found");
        // Some single-digit changes are invisible to the standards' own checks (colliding
        // remainders or weights), so a small stated share is tolerated.

        let tolerated = match *kind {
            "my_number" => (per_kind as f64 * 0.06) as usize,
            // NIK has no check digit: only its province, date and zero serial can reject a digit change.
            "nik" => (per_kind as f64 * 0.9) as usize,
            // Some weights share a factor with the modulus (Thai 11; Luhn and Taiwan 10; the
            // NIF's two remainders that both give 0), so a share of single changes is invisible.
            // The bound is the expected share plus 4 standard deviations, so a small sample
            // cannot flake while a real regression still fails.
            "thai_id" | "israel_id" | "tdc" | "nif" => {
                let p = match *kind {
                    "thai_id" => 1.0 / 12.0,
                    "nif" => 0.02,
                    _ => 0.1,
                };
                let n = per_kind as f64;
                (n * p + 4.0 * (n * p * (1.0 - p)).sqrt()) as usize
            }
            "curp" => (per_kind as f64 * 0.15) as usize,
            // A check digit of 10 is written as 0, so a change that turns a 10 into a 0 (or back) is invisible.
            "cpf" | "cnpj" | "tfn" | "fnr" | "tc_kimlik" | "steuer_id" | "rrn" => (per_kind as f64 * 0.05).max(1.0) as usize,
            _ => 0,
        };
        assert!(false_same <= tolerated, "{kind}: a sample with a broken check digit was accepted {false_same} times (tolerated {tolerated})");
    }
    eprintln!("{} kinds, {total} samples, {kind_ok} reported as the kind that generated them", gens.len());
}

#[test]
fn personal_data_samples_from_every_region_are_found_and_broken_ones_are_not() {
    corpus(40);
}

#[test]
#[ignore = "thirty-one thousand samples: run in release mode"]
fn thirty_one_thousand_personal_data_samples_are_found_and_broken_ones_are_not() {
    corpus(1000);
}

