//! NOCTYRA DSP core. Pure Rust, no audio dependencies and no allocations on the
//! audio thread.

#![allow(dead_code)]

pub mod arp;
pub mod chain;
pub mod engine;
pub mod envelope;
pub mod filter;
pub mod lfo;
pub mod modfx;
pub mod oscillator;
pub mod oversample;
pub mod reverb;
pub mod voice;

pub use arp::{ArpMode, ArpParams, ArpRate, ArpStep, Arpeggiator};
pub use chain::StereoChain;
pub use engine::{Engine, SharedState, UiCommand};
pub use filter::{FilterSlope, LowPassBank};
pub use lfo::{Lfo, LfoShape};
pub use oscillator::{Waveform, midi_to_hz};
pub use oversample::Decimator;
pub use reverb::{Reverb, ReverbMode, ReverbParams};
pub use voice::{LayerParams, MAX_VOICES, SynthParams};
