//! Built-in DSP for Klyntone.
//!
//! The crate intentionally has no UI or audio-device dependencies.  It is used
//! both for real-time playback and for offline processing.

pub mod biquad;
pub mod builtin;
pub mod dynamics;
pub mod eq;
pub mod hum_to_midi;
pub mod noise;
pub mod process;

pub use biquad::{Biquad, BiquadCoefficients, FilterKind, combined_magnitude_db};
pub use builtin::{
    BuiltinEffect, EffectCategory, EffectDescriptor, EffectPriority, ParamDescriptor, catalog,
    create, descriptor,
};
pub use dynamics::{Compressor, Gate, Limiter};
pub use eq::{EqBand, ParametricEq};
pub use noise::NoiseReducer;
pub use process::{
    amplify, apply_fade_in, apply_fade_out, db_to_gain, declick, dehum, gain_to_db, invert,
    normalize, remove_dc_offset, reverse_frames,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_conversion() {
        assert!((db_to_gain(0.0) - 1.0).abs() < 1e-6);
        assert!((db_to_gain(-6.0206) - 0.5).abs() < 1e-3);
        assert!((gain_to_db(0.5) + 6.0206).abs() < 1e-3);
    }
}
