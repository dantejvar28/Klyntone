//! Reusable DSP primitives for Klyntone synthesizers.
//!
//! `klyntone-synth-core` is deliberately tiny: it contains only the
//! deterministic building blocks that are shared by the NOCTYRA-class engines
//! and Fracture. It has no dependencies, no UI, no file or network access and
//! no `unsafe` code.
//!
//! Real-time contract:
//!
//! - allocation only in `prepare` (the FIR decimator builds its coefficients
//!   and delay line there; every other primitive is a fixed-size value);
//! - no locks or synchronization primitives, no I/O;
//! - every output is finite, clamped and denormal-free.
//!
//! The public API is intentionally small and documented in `README.md`.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod decimator;
pub mod env;
pub mod filter;
pub mod noise;
pub mod osc;
pub mod rng;
pub mod util;

pub use decimator::Decimator;
pub use env::{Adsr, EnvSettings, EnvStage};
pub use filter::{OnePole, SvfMode, TptSvf};
pub use noise::Noise;
pub use osc::{Drift, PolyBlepOsc, Waveform, sine};
pub use rng::XorShift32;
pub use util::{DENORMAL_THRESHOLD, db_to_gain, flush_denormal, gain_to_db, midi_note_to_hz};
