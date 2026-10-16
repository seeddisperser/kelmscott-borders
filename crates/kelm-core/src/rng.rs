//! Deterministic, keyed random streams.
//!
//! Every decision in the border is drawn from a stream keyed by *where* it is
//! (side, wave index, purpose), not from one global sequence. That way, when a
//! window resize changes the wave count on one side, the other sides and the
//! unaffected waves keep their exact appearance.

/// SplitMix64: tiny, fast, good enough for art.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

#[inline]
fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Combine a seed with a sequence of labels into one 64-bit key.
pub fn key(seed: u64, parts: &[u64]) -> u64 {
    let mut h = mix64(seed ^ GOLDEN);
    for &p in parts {
        h = mix64(h.rotate_left(17) ^ p.wrapping_mul(GOLDEN));
    }
    h
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng { state: mix64(seed) }
    }

    /// Stream for a specific place in the design.
    pub fn keyed(seed: u64, parts: &[u64]) -> Self {
        Rng::new(key(seed, parts))
    }

    /// Derive an independent child stream.
    pub fn child(&self, label: u64) -> Self {
        Rng::new(key(self.state, &[label]))
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(GOLDEN);
        mix64(self.state)
    }

    /// Uniform in [0, 1).
    #[inline]
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Uniform in [lo, hi).
    #[inline]
    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.f64()
    }

    /// Uniform in [-1, 1) scaled by `amp`.
    #[inline]
    pub fn jitter(&mut self, amp: f64) -> f64 {
        (self.f64() * 2.0 - 1.0) * amp
    }

    #[inline]
    pub fn chance(&mut self, p: f64) -> bool {
        self.f64() < p
    }

    #[inline]
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next_u64() >> 33) as usize) % n.max(1)
    }

    /// Pick an index according to weights.
    pub fn weighted(&mut self, weights: &[f64]) -> usize {
        let total: f64 = weights.iter().sum();
        if total <= 0.0 {
            return 0;
        }
        let mut x = self.f64() * total;
        for (i, w) in weights.iter().enumerate() {
            if x < *w {
                return i;
            }
            x -= w;
        }
        weights.len() - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyed_streams_are_stable_and_distinct() {
        let a1 = Rng::keyed(7, &[1, 2, 3]).f64();
        let a2 = Rng::keyed(7, &[1, 2, 3]).f64();
        let b = Rng::keyed(7, &[1, 2, 4]).f64();
        assert_eq!(a1, a2);
        assert_ne!(a1, b);
    }

    #[test]
    fn f64_in_unit_interval() {
        let mut r = Rng::new(1);
        for _ in 0..10_000 {
            let x = r.f64();
            assert!((0.0..1.0).contains(&x));
        }
    }
}
