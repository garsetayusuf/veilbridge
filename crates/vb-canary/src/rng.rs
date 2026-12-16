//! The random source for generated canaries and corpora.
//!
//! Seeded from `VEILBRIDGE_SEED` when set, else from the OS once per process.
//! A failing corpus run can be replayed exactly by passing the seed it printed.

use std::sync::{Mutex, OnceLock};

/// splitmix64: tiny, fast, and good enough for test data (never for keys).
pub struct Stream(u64);

impl Stream {
    pub fn new(seed: u64) -> Stream {
        Stream(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn bytes(&mut self, n: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(n);
        while out.len() < n {
            out.extend_from_slice(&self.next_u64().to_le_bytes());
        }
        out.truncate(n);
        out
    }
}

fn global() -> &'static Mutex<Stream> {
    static STATE: OnceLock<Mutex<Stream>> = OnceLock::new();
    STATE.get_or_init(|| {
        let seed = std::env::var("VEILBRIDGE_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| {
            let mut b = [0u8; 8];
            getrandom::fill(&mut b).expect("OS random source unavailable");
            u64::from_le_bytes(b)
        });
        Mutex::new(Stream::new(seed))
    })
}

/// The seed this process runs with: print it on failure so the run can be replayed.
pub fn seed() -> u64 {
    global().lock().expect("rng lock").0
}

pub fn random_bytes(n: usize) -> Vec<u8> {
    global().lock().expect("rng lock").bytes(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seeded_stream_replays_exactly() {
        let (mut a, mut b) = (Stream::new(42), Stream::new(42));
        let xa: Vec<u64> = (0..8).map(|_| a.next_u64()).collect();
        let xb: Vec<u64> = (0..8).map(|_| b.next_u64()).collect();
        assert_eq!(xa, xb);
        assert_eq!(Stream::new(42).bytes(17), Stream::new(42).bytes(17));
        assert_ne!(Stream::new(42).bytes(17), Stream::new(43).bytes(17));
    }
}
