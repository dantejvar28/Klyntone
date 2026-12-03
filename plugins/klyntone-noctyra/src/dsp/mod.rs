//! NOCTYRA DSP core. Pure Rust, no audio dependencies and no allocations on the
//! audio thread.

#![allow(dead_code)]

pub mod engine;
pub mod envelope;
pub mod filter;
pub mod modfx;
pub mod oscillator;
pub mod oversample;
pub mod voice;

pub use engine::{Engine, SharedState, UiCommand};
pub use oscillator::{Waveform, midi_to_hz};
pub use oversample::Decimator;
pub use voice::{LayerParams, MAX_VOICES, SynthParams};
