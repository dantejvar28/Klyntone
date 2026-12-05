//! Deterministic white and pink noise.

use crate::rng::XorShift32;
use crate::util::flush_denormal;

/// Cheap deterministic noise source with a one-pole pink approximation.
#[derive(Clone, Copy, Debug)]
pub struct Noise {
    rng: XorShift32,
    pink: f32,
}

impl Noise {
    /// Creates a noise source with a deterministic seed.
    pub fn new(seed: u32) -> Self {
        Self {
            rng: XorShift32::new(seed),
            pink: 0.0,
        }
    }

    /// Resets the RNG and the pink filter state.
    pub fn reset(&mut self, seed: u32) {
        self.rng.reset(seed);
        self.pink = 0.0;
    }

    /// Returns white noise in `[-1, 1)`.
    #[inline]
    pub fn next_white(&mut self) -> f32 {
        self.rng.next_bipolar()
    }

    /// Returns pink-ish noise in approximately `[-3, 3]`.
    #[inline]
    pub fn next_pink(&mut self) -> f32 {
        let white = self.rng.next_bipolar();
        self.pink = 0.985 * self.pink + 0.015 * white;
        flush_denormal((self.pink * 3.0).clamp(-4.0, 4.0))
    }

    /// Returns either white (`pink == false`) or pink noise.
    #[inline]
    pub fn next(&mut self, pink: bool) -> f32 {
        if pink {
            self.next_pink()
        } else {
            self.next_white()
        }
    }
}

impl Default for Noise {
    fn default() -> Self {
        Self::new(1)
    }
}
