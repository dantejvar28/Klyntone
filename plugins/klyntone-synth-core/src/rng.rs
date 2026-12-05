//! Deterministic xorshift32 random number generator.
//!
//! The generator has a single `u32` state, no external dependency and no
//! system-time or address-derived entropy. Identical seeds always produce
//! identical sequences.

/// Xorshift32 PRNG with a non-zero state invariant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XorShift32 {
    state: u32,
}

impl XorShift32 {
    /// Default non-zero state used when a caller passes seed `0`.
    pub const DEFAULT_SEED: u32 = 0x9E37_79B9;

    /// Creates a generator. Seed `0` is remapped so the state can never be
    /// stuck at zero.
    pub const fn new(seed: u32) -> Self {
        Self {
            state: if seed == 0 { Self::DEFAULT_SEED } else { seed },
        }
    }

    /// Current internal state.
    pub const fn state(&self) -> u32 {
        self.state
    }

    /// Resets the generator with a new seed.
    pub fn reset(&mut self, seed: u32) {
        self.state = if seed == 0 { Self::DEFAULT_SEED } else { seed };
    }

    /// Returns the next raw `u32`.
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// Returns a value in `[0, 1)` with 24 bits of mantissa.
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    /// Returns a value in `[-1, 1)`.
    #[inline]
    pub fn next_bipolar(&mut self) -> f32 {
        self.next_f32() * 2.0 - 1.0
    }
}

impl Default for XorShift32 {
    fn default() -> Self {
        Self::new(0x1234_5678)
    }
}
