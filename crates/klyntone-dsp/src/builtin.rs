//! Built-in effect catalogue and real-time effect implementations.
//!
//! The types in this module are designed to be driven by the audio callback:
//! all memory needed by [`BuiltinEffect::process`] is allocated by
//! [`BuiltinEffect::prepare`] (or by [`create`], which prepares the effect).
//! Parameter changes are either smoothed per sample or applied at block
//! boundaries, so no locks or allocations are required on the audio thread.
//!
//! Effects process interleaved `f32` audio. Mono and stereo buffers are handled
//! natively; for wider layouts the spatial effects process the first two
//! channels and pass the remaining channels through unchanged.
//!
//! Parameter IDs are stable and are described by the [`ParamDescriptor`]
//! entries returned by [`catalog`]. Unknown IDs are ignored by `set_param` and
//! read back as `0.0` from `param`.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::biquad::{Biquad, BiquadCoefficients, FilterKind};
use crate::dynamics::{Compressor, Gate, Limiter};
use crate::eq::{EqBand, ParametricEq};
use crate::process::{db_to_gain, gain_to_db};

/// A built-in real-time effect.
///
/// Implementations must not allocate, lock, or panic from [`process`]. Invalid
/// arguments (buffer too short, impossible frame count) are reported as an
/// error instead.
///
/// [`process`]: BuiltinEffect::process
pub trait BuiltinEffect: Send {
    /// Prepares the effect for a given stream format.
    ///
    /// This may allocate. It is safe to call again when the sample rate or
    /// channel count changes; doing so clears the processing state.
    fn prepare(&mut self, sample_rate: f32, channels: usize, max_block: usize);

    /// Processes `frames` interleaved frames from the front of `buffer`.
    ///
    /// `buffer` must contain at least `frames * channels` samples. Extra
    /// samples are left untouched.
    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String>;

    /// Sets a parameter by its stable descriptor ID. Values are clamped to the
    /// descriptor range; non-finite values are ignored.
    fn set_param(&mut self, id: u32, value: f32);

    /// Returns the current target value for a parameter, or `0.0` for an
    /// unknown ID.
    fn param(&self, id: u32) -> f32;

    /// Clears all processing state while keeping the current parameters.
    fn reset(&mut self);

    /// Processing latency in samples, if any.
    fn latency_samples(&self) -> usize {
        0
    }

    /// Latest magnitude spectrum (`DC .. Nyquist`), for analyzers.
    ///
    /// Values are linear magnitudes normalised so that a full-scale sine is
    /// approximately `1.0`. Only the `spectrum` effect implements this.
    fn spectrum(&self) -> Option<&[f32]> {
        None
    }

    /// Latest peak level per stereo channel in dBFS, for meters.
    fn peak_db(&self) -> Option<(f32, f32)> {
        None
    }

    /// Latest RMS level per stereo channel in dBFS, for meters.
    fn rms_db(&self) -> Option<(f32, f32)> {
        None
    }

    /// Latest momentary loudness in LUFS, for meters.
    fn lufs(&self) -> Option<f32> {
        None
    }

    /// Latest detected pitch, as `(frequency in Hz, note name, cents)`.
    ///
    /// The cents value is the offset from the nearest equal-tempered note
    /// (negative values are flat, positive values are sharp). Only the `tuner`
    /// effect implements this.
    fn tuner_note(&self) -> Option<(f32, &'static str, f32)> {
        None
    }
}

/// Broad category used to group effects in a browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EffectCategory {
    Eq,
    Dynamics,
    Space,
    Distortion,
    Modulation,
    Utility,
    Analysis,
    Metering,
}

/// Implementation priority for the built-in effect catalogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EffectPriority {
    P0,
    P1,
    P2,
}

/// A single automatable parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParamDescriptor {
    pub id: u32,
    pub name: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

/// Description of an effect available through [`create`].
#[derive(Debug, Clone, Copy)]
pub struct EffectDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub category: EffectCategory,
    pub priority: EffectPriority,
    pub params: &'static [ParamDescriptor],
}

// ---------------------------------------------------------------------------
// Catalogue
// ---------------------------------------------------------------------------

static PARAMETRIC_EQ_PARAMS: [ParamDescriptor; 9] = [
    ParamDescriptor {
        id: 0,
        name: "Low Gain",
        unit: "dB",
        min: -18.0,
        max: 18.0,
        default: 0.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Low Freq",
        unit: "Hz",
        min: 20.0,
        max: 1_000.0,
        default: 80.0,
    },
    ParamDescriptor {
        id: 2,
        name: "Low Q",
        unit: "",
        min: 0.1,
        max: 5.0,
        default: 0.707,
    },
    ParamDescriptor {
        id: 3,
        name: "Mid Gain",
        unit: "dB",
        min: -18.0,
        max: 18.0,
        default: 0.0,
    },
    ParamDescriptor {
        id: 4,
        name: "Mid Freq",
        unit: "Hz",
        min: 100.0,
        max: 10_000.0,
        default: 1_000.0,
    },
    ParamDescriptor {
        id: 5,
        name: "Mid Q",
        unit: "",
        min: 0.1,
        max: 10.0,
        default: 1.0,
    },
    ParamDescriptor {
        id: 6,
        name: "High Gain",
        unit: "dB",
        min: -18.0,
        max: 18.0,
        default: 0.0,
    },
    ParamDescriptor {
        id: 7,
        name: "High Freq",
        unit: "Hz",
        min: 2_000.0,
        max: 20_000.0,
        default: 10_000.0,
    },
    ParamDescriptor {
        id: 8,
        name: "High Q",
        unit: "",
        min: 0.1,
        max: 5.0,
        default: 0.707,
    },
];

static COMPRESSOR_PARAMS: [ParamDescriptor; 6] = [
    ParamDescriptor {
        id: 0,
        name: "Threshold",
        unit: "dB",
        min: -60.0,
        max: 0.0,
        default: -18.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Ratio",
        unit: ":1",
        min: 1.0,
        max: 20.0,
        default: 4.0,
    },
    ParamDescriptor {
        id: 2,
        name: "Attack",
        unit: "ms",
        min: 0.1,
        max: 200.0,
        default: 10.0,
    },
    ParamDescriptor {
        id: 3,
        name: "Release",
        unit: "ms",
        min: 5.0,
        max: 2_000.0,
        default: 120.0,
    },
    ParamDescriptor {
        id: 4,
        name: "Makeup",
        unit: "dB",
        min: -12.0,
        max: 24.0,
        default: 0.0,
    },
    ParamDescriptor {
        id: 5,
        name: "Knee",
        unit: "dB",
        min: 0.0,
        max: 24.0,
        default: 6.0,
    },
];

static LIMITER_PARAMS: [ParamDescriptor; 2] = [
    ParamDescriptor {
        id: 0,
        name: "Ceiling",
        unit: "dB",
        min: -24.0,
        max: 0.0,
        default: -0.3,
    },
    ParamDescriptor {
        id: 1,
        name: "Release",
        unit: "ms",
        min: 1.0,
        max: 1_000.0,
        default: 80.0,
    },
];

static GATE_PARAMS: [ParamDescriptor; 3] = [
    ParamDescriptor {
        id: 0,
        name: "Threshold",
        unit: "dB",
        min: -80.0,
        max: 0.0,
        default: -50.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Attack",
        unit: "ms",
        min: 0.1,
        max: 100.0,
        default: 2.0,
    },
    ParamDescriptor {
        id: 2,
        name: "Release",
        unit: "ms",
        min: 5.0,
        max: 2_000.0,
        default: 120.0,
    },
];

static REVERB_PARAMS: [ParamDescriptor; 6] = [
    ParamDescriptor {
        id: 0,
        name: "Size",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.5,
    },
    ParamDescriptor {
        id: 1,
        name: "Decay",
        unit: "s",
        min: 0.1,
        max: 10.0,
        default: 2.5,
    },
    ParamDescriptor {
        id: 2,
        name: "Damping",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.5,
    },
    ParamDescriptor {
        id: 3,
        name: "Pre-Delay",
        unit: "ms",
        min: 0.0,
        max: 200.0,
        default: 20.0,
    },
    ParamDescriptor {
        id: 4,
        name: "Width",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
    ParamDescriptor {
        id: 5,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.3,
    },
];

static DELAY_PARAMS: [ParamDescriptor; 5] = [
    ParamDescriptor {
        id: 0,
        name: "Time",
        unit: "ms",
        min: 1.0,
        max: 2_000.0,
        default: 250.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Feedback",
        unit: "",
        min: 0.0,
        max: 0.95,
        default: 0.35,
    },
    ParamDescriptor {
        id: 2,
        name: "Ping-Pong",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
    },
    ParamDescriptor {
        id: 3,
        name: "Tone",
        unit: "Hz",
        min: 200.0,
        max: 20_000.0,
        default: 8_000.0,
    },
    ParamDescriptor {
        id: 4,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.3,
    },
];

static SATURATION_PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor {
        id: 0,
        name: "Drive",
        unit: "dB",
        min: 0.0,
        max: 36.0,
        default: 12.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Tone",
        unit: "Hz",
        min: 200.0,
        max: 20_000.0,
        default: 12_000.0,
    },
    ParamDescriptor {
        id: 2,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
    ParamDescriptor {
        id: 3,
        name: "Output",
        unit: "dB",
        min: -24.0,
        max: 12.0,
        default: 0.0,
    },
];

static DISTORTION_PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor {
        id: 0,
        name: "Drive",
        unit: "dB",
        min: 0.0,
        max: 48.0,
        default: 18.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Tone",
        unit: "Hz",
        min: 200.0,
        max: 20_000.0,
        default: 10_000.0,
    },
    ParamDescriptor {
        id: 2,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
    ParamDescriptor {
        id: 3,
        name: "Output",
        unit: "dB",
        min: -24.0,
        max: 12.0,
        default: 0.0,
    },
];

static CHORUS_PARAMS: [ParamDescriptor; 5] = [
    ParamDescriptor {
        id: 0,
        name: "Rate",
        unit: "Hz",
        min: 0.01,
        max: 10.0,
        default: 0.5,
    },
    ParamDescriptor {
        id: 1,
        name: "Depth",
        unit: "ms",
        min: 0.0,
        max: 20.0,
        default: 3.0,
    },
    ParamDescriptor {
        id: 2,
        name: "Delay",
        unit: "ms",
        min: 1.0,
        max: 50.0,
        default: 15.0,
    },
    ParamDescriptor {
        id: 3,
        name: "Feedback",
        unit: "",
        min: 0.0,
        max: 0.9,
        default: 0.0,
    },
    ParamDescriptor {
        id: 4,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.35,
    },
];

static FLANGER_PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor {
        id: 0,
        name: "Rate",
        unit: "Hz",
        min: 0.01,
        max: 5.0,
        default: 0.25,
    },
    ParamDescriptor {
        id: 1,
        name: "Depth",
        unit: "ms",
        min: 0.0,
        max: 10.0,
        default: 3.0,
    },
    ParamDescriptor {
        id: 2,
        name: "Feedback",
        unit: "",
        min: -0.95,
        max: 0.95,
        default: 0.5,
    },
    ParamDescriptor {
        id: 3,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.5,
    },
];

static PHASER_PARAMS: [ParamDescriptor; 5] = [
    ParamDescriptor {
        id: 0,
        name: "Rate",
        unit: "Hz",
        min: 0.01,
        max: 10.0,
        default: 0.4,
    },
    ParamDescriptor {
        id: 1,
        name: "Depth",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.7,
    },
    ParamDescriptor {
        id: 2,
        name: "Feedback",
        unit: "",
        min: -0.9,
        max: 0.9,
        default: 0.3,
    },
    ParamDescriptor {
        id: 3,
        name: "Stages",
        unit: "",
        min: 2.0,
        max: 12.0,
        default: 6.0,
    },
    ParamDescriptor {
        id: 4,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.5,
    },
];

static GAIN_PARAMS: [ParamDescriptor; 1] = [ParamDescriptor {
    id: 0,
    name: "Gain",
    unit: "dB",
    min: -60.0,
    max: 24.0,
    default: 0.0,
}];

static SPECTRUM_PARAMS: [ParamDescriptor; 1] = [ParamDescriptor {
    id: 0,
    name: "Smoothing",
    unit: "",
    min: 0.0,
    max: 0.99,
    default: 0.7,
}];

static METER_PARAMS: [ParamDescriptor; 2] = [
    ParamDescriptor {
        id: 0,
        name: "Peak Release",
        unit: "ms",
        min: 20.0,
        max: 5_000.0,
        default: 500.0,
    },
    ParamDescriptor {
        id: 1,
        name: "LUFS Window",
        unit: "ms",
        min: 50.0,
        max: 3_000.0,
        default: 400.0,
    },
];

static DE_ESSER_PARAMS: [ParamDescriptor; 6] = [
    ParamDescriptor {
        id: 0,
        name: "Threshold",
        unit: "dB",
        min: -60.0,
        max: 0.0,
        default: -24.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Frequency",
        unit: "Hz",
        min: 1_000.0,
        max: 16_000.0,
        default: 6_000.0,
    },
    ParamDescriptor {
        id: 2,
        name: "Ratio",
        unit: ":1",
        min: 1.0,
        max: 20.0,
        default: 4.0,
    },
    ParamDescriptor {
        id: 3,
        name: "Attack",
        unit: "ms",
        min: 0.1,
        max: 100.0,
        default: 2.0,
    },
    ParamDescriptor {
        id: 4,
        name: "Release",
        unit: "ms",
        min: 10.0,
        max: 1_000.0,
        default: 100.0,
    },
    ParamDescriptor {
        id: 5,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
];

static STEREO_IMAGER_PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor {
        id: 0,
        name: "Width",
        unit: "x",
        min: 0.0,
        max: 2.0,
        default: 1.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Mono Bass",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
    },
    ParamDescriptor {
        id: 2,
        name: "Bass Freq",
        unit: "Hz",
        min: 40.0,
        max: 400.0,
        default: 120.0,
    },
    ParamDescriptor {
        id: 3,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
];

static TREMOLO_PARAMS: [ParamDescriptor; 5] = [
    ParamDescriptor {
        id: 0,
        name: "Rate",
        unit: "Hz",
        min: 0.05,
        max: 20.0,
        default: 5.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Depth",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.5,
    },
    ParamDescriptor {
        id: 2,
        name: "Mode",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
    },
    ParamDescriptor {
        id: 3,
        name: "Shape",
        unit: "",
        min: 0.0,
        max: 2.0,
        default: 0.0,
    },
    ParamDescriptor {
        id: 4,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
];

static BITCRUSHER_PARAMS: [ParamDescriptor; 3] = [
    ParamDescriptor {
        id: 0,
        name: "Bits",
        unit: "bits",
        min: 1.0,
        max: 16.0,
        default: 8.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Downsample",
        unit: "x",
        min: 1.0,
        max: 64.0,
        default: 1.0,
    },
    ParamDescriptor {
        id: 2,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
];

static PITCH_SHIFTER_PARAMS: [ParamDescriptor; 2] = [
    ParamDescriptor {
        id: 0,
        name: "Semitones",
        unit: "st",
        min: -12.0,
        max: 12.0,
        default: 0.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
];

static TIME_STRETCH_PARAMS: [ParamDescriptor; 2] = [
    ParamDescriptor {
        id: 0,
        name: "Ratio",
        unit: "x",
        min: 0.25,
        max: 4.0,
        default: 1.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Window",
        unit: "ms",
        min: 10.0,
        max: 200.0,
        default: 50.0,
    },
];

static NOISE_REDUCTION_PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor {
        id: 0,
        name: "Strength",
        unit: "",
        min: 0.0,
        max: 2.0,
        default: 1.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Reduction",
        unit: "dB",
        min: 0.0,
        max: 60.0,
        default: 24.0,
    },
    ParamDescriptor {
        id: 2,
        name: "Learn",
        unit: "ms",
        min: 100.0,
        max: 2_000.0,
        default: 250.0,
    },
    ParamDescriptor {
        id: 3,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
];

static TUNER_PARAMS: [ParamDescriptor; 2] = [
    ParamDescriptor {
        id: 0,
        name: "Reference A4",
        unit: "Hz",
        min: 420.0,
        max: 460.0,
        default: 440.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Sensitivity",
        unit: "dB",
        min: -80.0,
        max: -20.0,
        default: -45.0,
    },
];

static SPECTRAL_REPAIR_PARAMS: [ParamDescriptor; 2] = [
    ParamDescriptor {
        id: 0,
        name: "Threshold",
        unit: "dB",
        min: 3.0,
        max: 40.0,
        default: 15.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
];

static AMP_SIM_PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor {
        id: 0,
        name: "Drive",
        unit: "dB",
        min: 0.0,
        max: 36.0,
        default: 18.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Tone",
        unit: "Hz",
        min: 500.0,
        max: 12_000.0,
        default: 5_000.0,
    },
    ParamDescriptor {
        id: 2,
        name: "Cabinet",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
    ParamDescriptor {
        id: 3,
        name: "Output",
        unit: "dB",
        min: -24.0,
        max: 12.0,
        default: -6.0,
    },
];

static FORMANT_SHIFTER_PARAMS: [ParamDescriptor; 2] = [
    ParamDescriptor {
        id: 0,
        name: "Semitones",
        unit: "st",
        min: -12.0,
        max: 12.0,
        default: 0.0,
    },
    ParamDescriptor {
        id: 1,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
];

static DE_CLICK_PARAMS: [ParamDescriptor; 3] = [
    ParamDescriptor {
        id: 0,
        name: "Threshold",
        unit: "",
        min: 0.01,
        max: 1.0,
        default: 0.25,
    },
    ParamDescriptor {
        id: 1,
        name: "Max Length",
        unit: "smp",
        min: 1.0,
        max: 32.0,
        default: 4.0,
    },
    ParamDescriptor {
        id: 2,
        name: "Mix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
];

static EFFECTS: [EffectDescriptor; 26] = [
    EffectDescriptor {
        id: "parametric_eq",
        name: "Parametric EQ",
        category: EffectCategory::Eq,
        priority: EffectPriority::P0,
        params: &PARAMETRIC_EQ_PARAMS,
    },
    EffectDescriptor {
        id: "compressor",
        name: "Compressor",
        category: EffectCategory::Dynamics,
        priority: EffectPriority::P0,
        params: &COMPRESSOR_PARAMS,
    },
    EffectDescriptor {
        id: "limiter",
        name: "Limiter",
        category: EffectCategory::Dynamics,
        priority: EffectPriority::P0,
        params: &LIMITER_PARAMS,
    },
    EffectDescriptor {
        id: "noise_gate",
        name: "Noise Gate",
        category: EffectCategory::Dynamics,
        priority: EffectPriority::P0,
        params: &GATE_PARAMS,
    },
    EffectDescriptor {
        id: "reverb",
        name: "Reverb",
        category: EffectCategory::Space,
        priority: EffectPriority::P0,
        params: &REVERB_PARAMS,
    },
    EffectDescriptor {
        id: "delay",
        name: "Stereo Delay",
        category: EffectCategory::Space,
        priority: EffectPriority::P0,
        params: &DELAY_PARAMS,
    },
    EffectDescriptor {
        id: "saturation",
        name: "Saturation",
        category: EffectCategory::Distortion,
        priority: EffectPriority::P0,
        params: &SATURATION_PARAMS,
    },
    EffectDescriptor {
        id: "distortion",
        name: "Distortion",
        category: EffectCategory::Distortion,
        priority: EffectPriority::P0,
        params: &DISTORTION_PARAMS,
    },
    EffectDescriptor {
        id: "chorus",
        name: "Chorus",
        category: EffectCategory::Modulation,
        priority: EffectPriority::P0,
        params: &CHORUS_PARAMS,
    },
    EffectDescriptor {
        id: "flanger",
        name: "Flanger",
        category: EffectCategory::Modulation,
        priority: EffectPriority::P0,
        params: &FLANGER_PARAMS,
    },
    EffectDescriptor {
        id: "phaser",
        name: "Phaser",
        category: EffectCategory::Modulation,
        priority: EffectPriority::P0,
        params: &PHASER_PARAMS,
    },
    EffectDescriptor {
        id: "gain",
        name: "Gain / Trim",
        category: EffectCategory::Utility,
        priority: EffectPriority::P0,
        params: &GAIN_PARAMS,
    },
    EffectDescriptor {
        id: "spectrum",
        name: "Spectrum Analyzer",
        category: EffectCategory::Analysis,
        priority: EffectPriority::P0,
        params: &SPECTRUM_PARAMS,
    },
    EffectDescriptor {
        id: "meter",
        name: "Peak / LUFS Meter",
        category: EffectCategory::Metering,
        priority: EffectPriority::P0,
        params: &METER_PARAMS,
    },
    EffectDescriptor {
        id: "de_esser",
        name: "De-Esser",
        category: EffectCategory::Dynamics,
        priority: EffectPriority::P1,
        params: &DE_ESSER_PARAMS,
    },
    EffectDescriptor {
        id: "stereo_imager",
        name: "Stereo Imager",
        category: EffectCategory::Utility,
        priority: EffectPriority::P1,
        params: &STEREO_IMAGER_PARAMS,
    },
    EffectDescriptor {
        id: "tremolo",
        name: "Tremolo / Auto Pan",
        category: EffectCategory::Modulation,
        priority: EffectPriority::P1,
        params: &TREMOLO_PARAMS,
    },
    EffectDescriptor {
        id: "bitcrusher",
        name: "Bitcrusher",
        category: EffectCategory::Distortion,
        priority: EffectPriority::P1,
        params: &BITCRUSHER_PARAMS,
    },
    EffectDescriptor {
        id: "pitch_shifter",
        name: "Pitch Shifter",
        category: EffectCategory::Modulation,
        priority: EffectPriority::P1,
        params: &PITCH_SHIFTER_PARAMS,
    },
    EffectDescriptor {
        id: "time_stretch",
        name: "Time Stretch",
        category: EffectCategory::Utility,
        priority: EffectPriority::P1,
        params: &TIME_STRETCH_PARAMS,
    },
    EffectDescriptor {
        id: "noise_reduction",
        name: "Noise Reduction",
        category: EffectCategory::Utility,
        priority: EffectPriority::P1,
        params: &NOISE_REDUCTION_PARAMS,
    },
    EffectDescriptor {
        id: "tuner",
        name: "Tuner",
        category: EffectCategory::Analysis,
        priority: EffectPriority::P1,
        params: &TUNER_PARAMS,
    },
    EffectDescriptor {
        id: "spectral_repair",
        name: "Spectral Repair",
        category: EffectCategory::Utility,
        priority: EffectPriority::P2,
        params: &SPECTRAL_REPAIR_PARAMS,
    },
    EffectDescriptor {
        id: "amp_sim",
        name: "Amp Simulator",
        category: EffectCategory::Distortion,
        priority: EffectPriority::P2,
        params: &AMP_SIM_PARAMS,
    },
    EffectDescriptor {
        id: "formant_shifter",
        name: "Formant Shifter",
        category: EffectCategory::Modulation,
        priority: EffectPriority::P2,
        params: &FORMANT_SHIFTER_PARAMS,
    },
    EffectDescriptor {
        id: "de_click",
        name: "De-Click / De-Crackle",
        category: EffectCategory::Utility,
        priority: EffectPriority::P2,
        params: &DE_CLICK_PARAMS,
    },
];

/// Returns all built-in effect descriptors.
pub fn catalog() -> &'static [EffectDescriptor] {
    &EFFECTS
}

/// Looks up an effect descriptor by its stable ID.
pub fn descriptor(id: &str) -> Option<&'static EffectDescriptor> {
    EFFECTS.iter().find(|effect| effect.id == id)
}

/// Creates and prepares an effect by descriptor ID.
///
/// Returns `None` for an unknown ID. `sample_rate` is clamped to a positive
/// value, `channels` to at least one, and `max_block` to at least one.
pub fn create(
    id: &str,
    sample_rate: f32,
    channels: usize,
    max_block: usize,
) -> Option<Box<dyn BuiltinEffect>> {
    let sample_rate = sanitize_sample_rate(sample_rate);
    let channels = channels.max(1);
    let max_block = max_block.max(1);

    let effect: Box<dyn BuiltinEffect> = match id {
        "parametric_eq" => Box::new(EqEffect::new(sample_rate, channels, max_block)),
        "compressor" => Box::new(CompressorEffect::new(sample_rate, channels, max_block)),
        "limiter" => Box::new(LimiterEffect::new(sample_rate, channels, max_block)),
        "noise_gate" => Box::new(GateEffect::new(sample_rate, channels, max_block)),
        "reverb" => Box::new(ReverbEffect::new(sample_rate, channels, max_block)),
        "delay" => Box::new(DelayEffect::new(sample_rate, channels, max_block)),
        "saturation" => Box::new(ShaperEffect::new(
            sample_rate,
            channels,
            max_block,
            ShaperKind::Saturation,
        )),
        "distortion" => Box::new(ShaperEffect::new(
            sample_rate,
            channels,
            max_block,
            ShaperKind::Distortion,
        )),
        "chorus" => Box::new(ChorusEffect::new(sample_rate, channels, max_block)),
        "flanger" => Box::new(FlangerEffect::new(sample_rate, channels, max_block)),
        "phaser" => Box::new(PhaserEffect::new(sample_rate, channels, max_block)),
        "gain" => Box::new(GainEffect::new(sample_rate, channels, max_block)),
        "spectrum" => Box::new(SpectrumEffect::new(sample_rate, channels, max_block)),
        "meter" => Box::new(MeterEffect::new(sample_rate, channels, max_block)),
        "de_esser" => Box::new(DeEsserEffect::new(sample_rate, channels, max_block)),
        "stereo_imager" => Box::new(StereoImagerEffect::new(sample_rate, channels, max_block)),
        "tremolo" => Box::new(TremoloEffect::new(sample_rate, channels, max_block)),
        "bitcrusher" => Box::new(BitcrusherEffect::new(sample_rate, channels, max_block)),
        "pitch_shifter" => Box::new(PitchShifterEffect::new(sample_rate, channels, max_block)),
        "time_stretch" => Box::new(TimeStretchEffect::new(sample_rate, channels, max_block)),
        "noise_reduction" => Box::new(NoiseReductionEffect::new(sample_rate, channels, max_block)),
        "tuner" => Box::new(TunerEffect::new(sample_rate, channels, max_block)),
        "spectral_repair" => Box::new(SpectralRepairEffect::new(sample_rate, channels, max_block)),
        "amp_sim" => Box::new(AmpSimEffect::new(sample_rate, channels, max_block)),
        "formant_shifter" => Box::new(FormantShifterEffect::new(sample_rate, channels, max_block)),
        "de_click" => Box::new(DeClickEffect::new(sample_rate, channels, max_block)),
        _ => return None,
    };
    Some(effect)
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn sanitize_sample_rate(sample_rate: f32) -> f32 {
    if sample_rate.is_finite() && sample_rate > 0.0 {
        sample_rate
    } else {
        48_000.0
    }
}

fn smoothing_coeff(time_ms: f32, sample_rate: f32) -> f32 {
    let time_s = (time_ms.max(0.01) / 1_000.0).max(1e-6);
    (-1.0 / (time_s * sample_rate.max(1.0))).exp()
}

fn validated_slice(
    buffer: &mut [f32],
    frames: usize,
    channels: usize,
) -> Result<&mut [f32], String> {
    let needed = frames
        .checked_mul(channels)
        .ok_or_else(|| "frame/channel size overflow".to_owned())?;
    if buffer.len() < needed {
        return Err(format!(
            "buffer too small: need {needed} samples for {frames} frames, got {}",
            buffer.len()
        ));
    }
    Ok(&mut buffer[..needed])
}

fn db_floor(linear: f32) -> f32 {
    if linear > 1e-6 {
        gain_to_db(linear)
    } else {
        -120.0
    }
}

/// Linearly interpolates a slice at a fractional index, clamping at the ends.
fn interpolate_clamped(values: &[f32], position: f32) -> f32 {
    let Some(last) = values.len().checked_sub(1) else {
        return 0.0;
    };
    let position = if position.is_finite() {
        position.clamp(0.0, last as f32)
    } else {
        0.0
    };
    let index = position as usize;
    let fraction = position - index as f32;
    let first = values[index];
    let second = values.get(index + 1).copied().unwrap_or(first);
    first + (second - first) * fraction
}

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Maps a frequency to the nearest equal-tempered note and its cent offset.
fn note_for_frequency(frequency: f32, reference: f32) -> (f32, &'static str, f32) {
    let reference = if reference.is_finite() && reference > 1.0 {
        reference
    } else {
        440.0
    };
    let midi = 69.0 + 12.0 * (frequency / reference).log2();
    let rounded = midi.round();
    let cents = (midi - rounded) * 100.0;
    let index = ((rounded as i32 % 12) + 12) % 12;
    (frequency, NOTE_NAMES[index as usize], cents)
}

/// A smooth one-pole parameter follower. `next` is allocation-free.
#[derive(Debug, Clone, Copy)]
struct Smoothed {
    current: f32,
    target: f32,
    coeff: f32,
}

impl Smoothed {
    fn new(value: f32, time_ms: f32, sample_rate: f32) -> Self {
        Self {
            current: value,
            target: value,
            coeff: smoothing_coeff(time_ms, sample_rate),
        }
    }

    fn set_time(&mut self, time_ms: f32, sample_rate: f32) {
        self.coeff = smoothing_coeff(time_ms, sample_rate);
    }

    fn set_target(&mut self, value: f32) {
        self.target = value;
    }

    fn snap(&mut self) {
        self.current = self.target;
    }

    #[inline]
    fn next(&mut self) -> f32 {
        self.current = self.target + (self.current - self.target) * self.coeff;
        self.current
    }
}

/// Parameter values indexed by stable descriptor ID.
#[derive(Debug, Clone, Copy)]
struct ParamStore<const N: usize> {
    values: [f32; N],
}

impl<const N: usize> ParamStore<N> {
    fn new(descriptors: &[ParamDescriptor]) -> Self {
        let mut values = [0.0; N];
        for (slot, descriptor) in values.iter_mut().zip(descriptors.iter()) {
            *slot = descriptor.default;
        }
        Self { values }
    }

    fn get(&self, id: u32) -> f32 {
        usize::try_from(id)
            .ok()
            .and_then(|index| self.values.get(index))
            .copied()
            .unwrap_or(0.0)
    }

    fn set(&mut self, id: u32, value: f32, descriptors: &[ParamDescriptor]) -> Option<f32> {
        if !value.is_finite() {
            return None;
        }
        let index = usize::try_from(id).ok()?;
        let descriptor = descriptors.get(index)?;
        let value = value.clamp(descriptor.min, descriptor.max);
        *self.values.get_mut(index)? = value;
        Some(value)
    }
}

/// A preallocated fractional delay line.
#[derive(Debug, Clone)]
struct DelayLine {
    buffer: Vec<f32>,
    write: usize,
}

impl DelayLine {
    fn new(length: usize) -> Self {
        Self {
            buffer: vec![0.0; length.max(4)],
            write: 0,
        }
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
    }

    /// Reads `delay` samples behind the write cursor with linear
    /// interpolation.
    #[inline]
    fn read_frac(&self, delay: f32) -> f32 {
        let length = self.buffer.len();
        let maximum = (length - 2) as f32;
        let delay = if delay.is_finite() {
            delay.clamp(0.0, maximum)
        } else {
            0.0
        };
        let position = (self.write as f32 - delay).rem_euclid(length as f32);
        let index = (position as usize).min(length - 1);
        let next = if index + 1 == length { 0 } else { index + 1 };
        let fraction = position - index as f32;
        let first = self.buffer[index];
        first + (self.buffer[next] - first) * fraction
    }

    #[inline]
    fn write(&mut self, sample: f32) {
        let length = self.buffer.len();
        if let Some(slot) = self.buffer.get_mut(self.write) {
            *slot = sample;
        }
        self.write += 1;
        if self.write >= length {
            self.write = 0;
        }
    }
}

fn stereo_frame(frame: &[f32]) -> (f32, f32) {
    match frame {
        [left, right, ..] => (*left, *right),
        [mono, ..] => (*mono, *mono),
        [] => (0.0, 0.0),
    }
}

fn store_frame(frame: &mut [f32], left: f32, right: f32) {
    if let Some(sample) = frame.get_mut(0) {
        *sample = left;
    }
    if let Some(sample) = frame.get_mut(1) {
        *sample = right;
    }
}

// ---------------------------------------------------------------------------
// Parametric EQ
// ---------------------------------------------------------------------------

struct EqEffect {
    sample_rate: f32,
    channels: usize,
    eq: ParametricEq,
    store: ParamStore<9>,
}

impl EqEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            sample_rate,
            channels,
            eq: ParametricEq::new(sample_rate, channels),
            store: ParamStore::new(&PARAMETRIC_EQ_PARAMS),
        };
        effect.rebuild();
        effect
    }

    fn rebuild(&mut self) {
        let bands = [
            EqBand::new(
                FilterKind::LowShelf,
                self.store.get(1),
                self.store.get(2),
                self.store.get(0),
            ),
            EqBand::new(
                FilterKind::Peak,
                self.store.get(4),
                self.store.get(5),
                self.store.get(3),
            ),
            EqBand::new(
                FilterKind::HighShelf,
                self.store.get(7),
                self.store.get(8),
                self.store.get(6),
            ),
        ];
        self.eq.update_bands(&bands);
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        if self.store.set(id, value, &PARAMETRIC_EQ_PARAMS).is_some() {
            self.rebuild();
        }
    }
}

impl BuiltinEffect for EqEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        self.eq = ParametricEq::new(self.sample_rate, self.channels);
        self.rebuild();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        self.eq.process_interleaved(slice);
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.eq.reset();
    }
}

// ---------------------------------------------------------------------------
// Compressor / limiter / gate
// ---------------------------------------------------------------------------

struct CompressorEffect {
    channels: usize,
    compressor: Compressor,
    store: ParamStore<6>,
}

impl CompressorEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            channels: channels.max(1),
            compressor: Compressor::new(sample_rate, channels),
            store: ParamStore::new(&COMPRESSOR_PARAMS),
        };
        effect.apply_all();
        effect
    }

    fn apply_all(&mut self) {
        self.compressor.set_params(
            self.store.get(0),
            self.store.get(1),
            self.store.get(2),
            self.store.get(3),
            self.store.get(5),
            self.store.get(4),
        );
    }
}

impl BuiltinEffect for CompressorEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.channels = channels.max(1);
        self.compressor = Compressor::new(sanitize_sample_rate(sample_rate), self.channels);
        self.apply_all();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        self.compressor.process_interleaved(slice);
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        if self.store.set(id, value, &COMPRESSOR_PARAMS).is_some() {
            self.apply_all();
        }
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.compressor.reset();
    }
}

struct LimiterEffect {
    channels: usize,
    limiter: Limiter,
    store: ParamStore<2>,
}

impl LimiterEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            channels: channels.max(1),
            limiter: Limiter::new(sample_rate, channels),
            store: ParamStore::new(&LIMITER_PARAMS),
        };
        effect.apply_all();
        effect
    }

    fn apply_all(&mut self) {
        self.limiter.set_ceiling_db(self.store.get(0));
        self.limiter.set_release_ms(self.store.get(1));
    }
}

impl BuiltinEffect for LimiterEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.channels = channels.max(1);
        self.limiter = Limiter::new(sanitize_sample_rate(sample_rate), self.channels);
        self.apply_all();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        self.limiter.process_interleaved(slice);
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        if self.store.set(id, value, &LIMITER_PARAMS).is_some() {
            self.apply_all();
        }
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.limiter.reset();
    }
}

struct GateEffect {
    channels: usize,
    gate: Gate,
    store: ParamStore<3>,
}

impl GateEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            channels: channels.max(1),
            gate: Gate::new(sample_rate, channels),
            store: ParamStore::new(&GATE_PARAMS),
        };
        effect.apply_all();
        effect
    }

    fn apply_all(&mut self) {
        self.gate.set_threshold_db(self.store.get(0));
        self.gate.set_times(self.store.get(1), self.store.get(2));
    }
}

impl BuiltinEffect for GateEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.channels = channels.max(1);
        self.gate = Gate::new(sanitize_sample_rate(sample_rate), self.channels);
        self.apply_all();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        self.gate.process_interleaved(slice);
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        if self.store.set(id, value, &GATE_PARAMS).is_some() {
            self.apply_all();
        }
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.gate.reset();
    }
}

// ---------------------------------------------------------------------------
// Reverb
// ---------------------------------------------------------------------------

const REVERB_COMBS: usize = 8;
const REVERB_ALLPASSES: usize = 4;
const COMB_BASE: [usize; REVERB_COMBS] = [1_116, 1_188, 1_277, 1_356, 1_422, 1_491, 1_557, 1_617];
const ALLPASS_BASE: [usize; REVERB_ALLPASSES] = [556, 441, 341, 225];
const REVERB_STEREO_SPREAD: usize = 23;
const REVERB_MAX_SCALE: f32 = 1.0;
const REVERB_TIME_MS: f32 = 120.0;

#[derive(Debug, Clone)]
struct Comb {
    line: DelayLine,
    delay: f32,
    target_delay: f32,
    feedback: f32,
    filter_store: f32,
}

impl Comb {
    fn new(length: usize, delay: f32) -> Self {
        Self {
            line: DelayLine::new(length),
            delay,
            target_delay: delay,
            feedback: 0.0,
            filter_store: 0.0,
        }
    }

    fn reset(&mut self) {
        self.line.reset();
        self.filter_store = 0.0;
        self.delay = self.target_delay;
    }

    #[inline]
    fn process(&mut self, input: f32, damping: f32, smooth: f32) -> f32 {
        self.delay += (self.target_delay - self.delay) * smooth;
        let output = self.line.read_frac(self.delay);
        self.filter_store = output * (1.0 - damping) + self.filter_store * damping;
        self.line.write(input + self.filter_store * self.feedback);
        output
    }
}

#[derive(Debug, Clone)]
struct Allpass {
    line: DelayLine,
    delay: f32,
    target_delay: f32,
}

impl Allpass {
    fn new(length: usize, delay: f32) -> Self {
        Self {
            line: DelayLine::new(length),
            delay,
            target_delay: delay,
        }
    }

    fn reset(&mut self) {
        self.line.reset();
        self.delay = self.target_delay;
    }

    #[inline]
    fn process(&mut self, input: f32, smooth: f32) -> f32 {
        self.delay += (self.target_delay - self.delay) * smooth;
        let delayed = self.line.read_frac(self.delay);
        self.line.write(input + delayed * 0.5);
        delayed - input
    }
}

struct ReverbEffect {
    sample_rate: f32,
    channels: usize,
    combs: [Vec<Comb>; 2],
    allpasses: [Vec<Allpass>; 2],
    pre_delay: [DelayLine; 2],
    size: f32,
    decay: f32,
    damping: f32,
    pre_delay_samples: Smoothed,
    width: Smoothed,
    mix: Smoothed,
    store: ParamStore<6>,
}

impl ReverbEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            sample_rate,
            channels: channels.max(1),
            combs: [Vec::new(), Vec::new()],
            allpasses: [Vec::new(), Vec::new()],
            pre_delay: [DelayLine::new(4), DelayLine::new(4)],
            size: 0.5,
            decay: 2.5,
            damping: 0.5,
            pre_delay_samples: Smoothed::new(0.0, 120.0, sample_rate),
            width: Smoothed::new(1.0, 20.0, sample_rate),
            mix: Smoothed::new(0.3, 20.0, sample_rate),
            store: ParamStore::new(&REVERB_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn delay_scale(&self) -> f32 {
        0.5 + 0.5 * self.size
    }

    fn target_delay(&self, base: f32, spread: usize) -> f32 {
        let sample_rate_scale = self.sample_rate / 44_100.0;
        ((base + spread as f32) * sample_rate_scale * self.delay_scale()).max(2.0)
    }

    fn update_targets(&mut self) {
        let sample_rate_scale = self.sample_rate / 44_100.0;
        let size_scale = self.delay_scale();
        let target = |base: f32, spread: usize| {
            ((base + spread as f32) * sample_rate_scale * size_scale).max(2.0)
        };
        for channel in 0..2 {
            let spread = if channel == 1 {
                REVERB_STEREO_SPREAD
            } else {
                0
            };
            for (index, comb) in self.combs[channel].iter_mut().enumerate() {
                comb.target_delay = target(COMB_BASE[index] as f32, spread);
            }
            for (index, allpass) in self.allpasses[channel].iter_mut().enumerate() {
                allpass.target_delay = target(ALLPASS_BASE[index] as f32, 0);
            }
        }
    }

    fn update_feedback(&mut self) {
        let sample_rate = self.sample_rate.max(1.0);
        let decay_seconds = self.decay.max(0.05);
        for combs in &mut self.combs {
            for comb in combs {
                let feedback = 10f32.powf(-3.0 * comb.delay / (decay_seconds * sample_rate));
                comb.feedback = feedback.clamp(0.0, 0.98);
            }
        }
    }

    fn clear_state(&mut self) {
        for channel in 0..2 {
            for comb in &mut self.combs[channel] {
                comb.reset();
            }
            for allpass in &mut self.allpasses[channel] {
                allpass.reset();
            }
            self.pre_delay[channel].reset();
        }
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &REVERB_PARAMS) else {
            return;
        };
        match id {
            0 => {
                self.size = value;
                self.update_targets();
            }
            1 => self.decay = value,
            2 => self.damping = value,
            3 => self
                .pre_delay_samples
                .set_target(value * self.sample_rate / 1_000.0),
            4 => self.width.set_target(value),
            5 => self.mix.set_target(value),
            _ => {}
        }
    }
}

impl BuiltinEffect for ReverbEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        let sample_rate_scale = self.sample_rate / 44_100.0;

        let max_comb_length = (COMB_BASE[REVERB_COMBS - 1] as f32 + REVERB_STEREO_SPREAD as f32)
            * sample_rate_scale
            * REVERB_MAX_SCALE;
        let max_allpass_length = ALLPASS_BASE[0] as f32 * sample_rate_scale * REVERB_MAX_SCALE;
        let max_comb = (max_comb_length.ceil() as usize).saturating_add(8).max(8);
        let max_allpass = (max_allpass_length.ceil() as usize)
            .saturating_add(8)
            .max(8);
        let max_pre_delay = (self.sample_rate * 0.25).ceil() as usize + 8;

        for channel in 0..2 {
            let spread = if channel == 1 {
                REVERB_STEREO_SPREAD
            } else {
                0
            };
            let mut combs = Vec::with_capacity(REVERB_COMBS);
            for base in COMB_BASE {
                let delay = self.target_delay(base as f32, spread);
                combs.push(Comb::new(max_comb, delay));
            }
            self.combs[channel] = combs;

            let mut allpasses = Vec::with_capacity(REVERB_ALLPASSES);
            for base in ALLPASS_BASE {
                let delay = self.target_delay(base as f32, 0);
                allpasses.push(Allpass::new(max_allpass, delay));
            }
            self.allpasses[channel] = allpasses;

            self.pre_delay[channel] = DelayLine::new(max_pre_delay);
        }

        self.pre_delay_samples.set_time(120.0, self.sample_rate);
        self.pre_delay_samples
            .set_target(self.store.get(3) * self.sample_rate / 1_000.0);
        self.pre_delay_samples.snap();
        self.width.set_time(20.0, self.sample_rate);
        self.width.set_target(self.store.get(4));
        self.width.snap();
        self.mix.set_time(20.0, self.sample_rate);
        self.mix.set_target(self.store.get(5));
        self.mix.snap();

        self.update_targets();
        self.clear_state();
        self.update_feedback();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        if self.combs[0].is_empty() || self.allpasses[0].is_empty() {
            return Err("reverb is not prepared".to_owned());
        }

        let smooth = smoothing_coeff(REVERB_TIME_MS, self.sample_rate);
        let damping = self.damping * 0.4;
        self.update_feedback();

        for frame in slice.chunks_exact_mut(self.channels) {
            let (input_left, input_right) = stereo_frame(frame);
            let pre_delay = self.pre_delay_samples.next();
            let pre_left = self.pre_delay[0].read_frac(pre_delay);
            let pre_right = self.pre_delay[1].read_frac(pre_delay);
            self.pre_delay[0].write(input_left);
            self.pre_delay[1].write(input_right);

            let mut wet_left = 0.0;
            let mut wet_right = 0.0;
            for comb in &mut self.combs[0] {
                wet_left += comb.process(pre_left, damping, smooth);
            }
            for comb in &mut self.combs[1] {
                wet_right += comb.process(pre_right, damping, smooth);
            }
            for allpass in &mut self.allpasses[0] {
                wet_left = allpass.process(wet_left, smooth);
            }
            for allpass in &mut self.allpasses[1] {
                wet_right = allpass.process(wet_right, smooth);
            }

            let width = self.width.next();
            let middle = (wet_left + wet_right) * 0.5;
            let side = (wet_left - wet_right) * 0.5 * width;
            let wet_left = middle + side;
            let wet_right = middle - side;

            let mix = self.mix.next();
            if self.channels == 1 {
                let wet = (wet_left + wet_right) * 0.5;
                store_frame(frame, input_left * (1.0 - mix) + wet * mix, 0.0);
            } else {
                store_frame(
                    frame,
                    input_left * (1.0 - mix) + wet_left * mix,
                    input_right * (1.0 - mix) + wet_right * mix,
                );
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.clear_state();
        self.pre_delay_samples.snap();
        self.width.snap();
        self.mix.snap();
    }
}

// ---------------------------------------------------------------------------
// Stereo delay
// ---------------------------------------------------------------------------

struct DelayEffect {
    sample_rate: f32,
    channels: usize,
    lines: [DelayLine; 2],
    tone_filters: [Biquad; 2],
    time: Smoothed,
    feedback: Smoothed,
    ping_pong: Smoothed,
    mix: Smoothed,
    store: ParamStore<5>,
}

impl DelayEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let tone = BiquadCoefficients::new(FilterKind::LowPass, sample_rate, 8_000.0, 0.707, 0.0);
        let mut effect = Self {
            sample_rate,
            channels: channels.max(1),
            lines: [DelayLine::new(4), DelayLine::new(4)],
            tone_filters: [Biquad::new(tone), Biquad::new(tone)],
            time: Smoothed::new(250.0, 80.0, sample_rate),
            feedback: Smoothed::new(0.35, 20.0, sample_rate),
            ping_pong: Smoothed::new(0.0, 20.0, sample_rate),
            mix: Smoothed::new(0.3, 20.0, sample_rate),
            store: ParamStore::new(&DELAY_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn update_tone(&mut self) {
        let coefficients = BiquadCoefficients::new(
            FilterKind::LowPass,
            self.sample_rate,
            self.store.get(3),
            0.707,
            0.0,
        );
        for filter in &mut self.tone_filters {
            filter.set_coeffs(coefficients);
        }
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &DELAY_PARAMS) else {
            return;
        };
        match id {
            0 => self.time.set_target(value * self.sample_rate / 1_000.0),
            1 => self.feedback.set_target(value),
            2 => self.ping_pong.set_target(value),
            3 => self.update_tone(),
            4 => self.mix.set_target(value),
            _ => {}
        }
    }
}

impl BuiltinEffect for DelayEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        let length = (self.sample_rate * 2.1).ceil() as usize + 8;
        for line in &mut self.lines {
            *line = DelayLine::new(length);
        }
        self.time.set_time(80.0, self.sample_rate);
        self.time
            .set_target(self.store.get(0) * self.sample_rate / 1_000.0);
        self.time.snap();
        self.feedback.set_time(20.0, self.sample_rate);
        self.feedback.set_target(self.store.get(1));
        self.feedback.snap();
        self.ping_pong.set_time(20.0, self.sample_rate);
        self.ping_pong.set_target(self.store.get(2));
        self.ping_pong.snap();
        self.mix.set_time(20.0, self.sample_rate);
        self.mix.set_target(self.store.get(4));
        self.mix.snap();
        self.update_tone();
        for filter in &mut self.tone_filters {
            filter.reset();
        }
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        for frame in slice.chunks_exact_mut(self.channels) {
            let (input_left, input_right) = stereo_frame(frame);
            let time = self.time.next();
            let feedback = self.feedback.next();
            let ping_pong = self.ping_pong.next();
            let mix = self.mix.next();

            let left = self.tone_filters[0].process(self.lines[0].read_frac(time));
            let right = self.tone_filters[1].process(self.lines[1].read_frac(time));

            if self.channels == 1 {
                self.lines[0].write(input_left + left * feedback);
                let output = input_left * (1.0 - mix) + left * mix;
                store_frame(frame, output, 0.0);
            } else {
                let cross_left = left * (1.0 - ping_pong) + right * ping_pong;
                let cross_right = right * (1.0 - ping_pong) + left * ping_pong;
                self.lines[0].write(input_left + cross_left * feedback);
                self.lines[1].write(input_right + cross_right * feedback);
                store_frame(
                    frame,
                    input_left * (1.0 - mix) + left * mix,
                    input_right * (1.0 - mix) + right * mix,
                );
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        for line in &mut self.lines {
            line.reset();
        }
        for filter in &mut self.tone_filters {
            filter.reset();
        }
        self.time.snap();
        self.feedback.snap();
        self.ping_pong.snap();
        self.mix.snap();
    }
}

// ---------------------------------------------------------------------------
// Saturation / distortion
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShaperKind {
    Saturation,
    Distortion,
}

struct ShaperEffect {
    sample_rate: f32,
    channels: usize,
    kind: ShaperKind,
    filters: Vec<Biquad>,
    drive: Smoothed,
    output: Smoothed,
    mix: Smoothed,
    store: ParamStore<4>,
}

impl ShaperEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize, kind: ShaperKind) -> Self {
        let store = match kind {
            ShaperKind::Saturation => ParamStore::new(&SATURATION_PARAMS),
            ShaperKind::Distortion => ParamStore::new(&DISTORTION_PARAMS),
        };
        let mut effect = Self {
            sample_rate,
            channels: channels.max(1),
            kind,
            filters: Vec::new(),
            drive: Smoothed::new(db_to_gain(store.get(0)), 20.0, sample_rate),
            output: Smoothed::new(db_to_gain(store.get(3)), 20.0, sample_rate),
            mix: Smoothed::new(store.get(2), 20.0, sample_rate),
            store,
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn descriptors(&self) -> &'static [ParamDescriptor] {
        match self.kind {
            ShaperKind::Saturation => &SATURATION_PARAMS,
            ShaperKind::Distortion => &DISTORTION_PARAMS,
        }
    }

    fn update_tone(&mut self) {
        let coefficients = BiquadCoefficients::new(
            FilterKind::LowPass,
            self.sample_rate,
            self.store.get(1),
            0.707,
            0.0,
        );
        for filter in &mut self.filters {
            filter.set_coeffs(coefficients);
        }
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let descriptors = self.descriptors();
        let Some(value) = self.store.set(id, value, descriptors) else {
            return;
        };
        match id {
            0 => self.drive.set_target(db_to_gain(value)),
            1 => self.update_tone(),
            2 => self.mix.set_target(value),
            3 => self.output.set_target(db_to_gain(value)),
            _ => {}
        }
    }
}

impl BuiltinEffect for ShaperEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        self.filters = (0..self.channels)
            .map(|_| {
                Biquad::with_params(FilterKind::LowPass, self.sample_rate, 8_000.0, 0.707, 0.0)
            })
            .collect();
        self.update_tone();
        self.drive.set_time(20.0, self.sample_rate);
        self.drive.set_target(db_to_gain(self.store.get(0)));
        self.drive.snap();
        self.output.set_time(20.0, self.sample_rate);
        self.output.set_target(db_to_gain(self.store.get(3)));
        self.output.snap();
        self.mix.set_time(20.0, self.sample_rate);
        self.mix.set_target(self.store.get(2));
        self.mix.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        if self.filters.len() != self.channels {
            return Err("shaper is not prepared".to_owned());
        }
        for frame in slice.chunks_exact_mut(self.channels) {
            let drive = self.drive.next();
            let output = self.output.next();
            let mix = self.mix.next();
            for (channel, sample) in frame.iter_mut().enumerate() {
                let dry = *sample;
                let driven = dry * drive;
                let shaped = match self.kind {
                    ShaperKind::Saturation => driven.tanh(),
                    ShaperKind::Distortion => driven.clamp(-1.0, 1.0),
                };
                let filtered = if let Some(filter) = self.filters.get_mut(channel) {
                    filter.process(shaped)
                } else {
                    shaped
                };
                *sample = (dry * (1.0 - mix) + filtered * output * mix).clamp(-4.0, 4.0);
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        for filter in &mut self.filters {
            filter.reset();
        }
        self.drive.snap();
        self.output.snap();
        self.mix.snap();
    }
}

// ---------------------------------------------------------------------------
// Chorus / flanger
// ---------------------------------------------------------------------------

struct ChorusEffect {
    sample_rate: f32,
    channels: usize,
    lines: [DelayLine; 2],
    phase: f32,
    rate: f32,
    depth: Smoothed,
    delay: Smoothed,
    feedback: Smoothed,
    mix: Smoothed,
    store: ParamStore<5>,
}

impl ChorusEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            sample_rate,
            channels: channels.max(1),
            lines: [DelayLine::new(4), DelayLine::new(4)],
            phase: 0.0,
            rate: 0.5,
            depth: Smoothed::new(3.0, 30.0, sample_rate),
            delay: Smoothed::new(15.0, 60.0, sample_rate),
            feedback: Smoothed::new(0.0, 20.0, sample_rate),
            mix: Smoothed::new(0.35, 20.0, sample_rate),
            store: ParamStore::new(&CHORUS_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &CHORUS_PARAMS) else {
            return;
        };
        match id {
            0 => self.rate = value,
            1 => self.depth.set_target(value * self.sample_rate / 1_000.0),
            2 => self.delay.set_target(value * self.sample_rate / 1_000.0),
            3 => self.feedback.set_target(value),
            4 => self.mix.set_target(value),
            _ => {}
        }
    }
}

impl BuiltinEffect for ChorusEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        let length = (self.sample_rate * 0.1).ceil() as usize + 8;
        for line in &mut self.lines {
            *line = DelayLine::new(length);
        }
        self.phase = 0.0;
        self.rate = self.store.get(0);
        self.depth.set_time(30.0, self.sample_rate);
        self.depth
            .set_target(self.store.get(1) * self.sample_rate / 1_000.0);
        self.depth.snap();
        self.delay.set_time(60.0, self.sample_rate);
        self.delay
            .set_target(self.store.get(2) * self.sample_rate / 1_000.0);
        self.delay.snap();
        self.feedback.set_time(20.0, self.sample_rate);
        self.feedback.set_target(self.store.get(3));
        self.feedback.snap();
        self.mix.set_time(20.0, self.sample_rate);
        self.mix.set_target(self.store.get(4));
        self.mix.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        let phase_increment = self.rate.max(0.0) / self.sample_rate.max(1.0);
        for frame in slice.chunks_exact_mut(self.channels) {
            let (input_left, input_right) = stereo_frame(frame);
            let depth = self.depth.next();
            let base_delay = self.delay.next();
            let feedback = self.feedback.next();
            let mix = self.mix.next();

            let left_lfo = (TAU * self.phase).sin();
            let right_lfo = (TAU * (self.phase + 0.25)).sin();
            let delay_left = (base_delay + depth * left_lfo).max(1.0);
            let delay_right = (base_delay + depth * right_lfo).max(1.0);

            let left = self.lines[0].read_frac(delay_left);
            let right = self.lines[1].read_frac(delay_right);
            self.lines[0].write(input_left + left * feedback);
            self.lines[1].write(input_right + right * feedback);

            if self.channels == 1 {
                let output = input_left * (1.0 - mix) + left * mix;
                store_frame(frame, output, 0.0);
            } else {
                store_frame(
                    frame,
                    input_left * (1.0 - mix) + left * mix,
                    input_right * (1.0 - mix) + right * mix,
                );
            }

            self.phase += phase_increment;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.lines[0].reset();
        self.lines[1].reset();
        self.phase = 0.0;
        self.depth.snap();
        self.delay.snap();
        self.feedback.snap();
        self.mix.snap();
    }
}

struct FlangerEffect {
    sample_rate: f32,
    channels: usize,
    lines: [DelayLine; 2],
    phase: f32,
    rate: f32,
    depth: Smoothed,
    feedback: Smoothed,
    mix: Smoothed,
    store: ParamStore<4>,
}

impl FlangerEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            sample_rate,
            channels: channels.max(1),
            lines: [DelayLine::new(4), DelayLine::new(4)],
            phase: 0.0,
            rate: 0.25,
            depth: Smoothed::new(3.0, 30.0, sample_rate),
            feedback: Smoothed::new(0.5, 20.0, sample_rate),
            mix: Smoothed::new(0.5, 20.0, sample_rate),
            store: ParamStore::new(&FLANGER_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &FLANGER_PARAMS) else {
            return;
        };
        match id {
            0 => self.rate = value,
            1 => self.depth.set_target(value * self.sample_rate / 1_000.0),
            2 => self.feedback.set_target(value),
            3 => self.mix.set_target(value),
            _ => {}
        }
    }
}

impl BuiltinEffect for FlangerEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        let length = (self.sample_rate * 0.03).ceil() as usize + 8;
        for line in &mut self.lines {
            *line = DelayLine::new(length);
        }
        self.phase = 0.0;
        self.rate = self.store.get(0);
        self.depth.set_time(30.0, self.sample_rate);
        self.depth
            .set_target(self.store.get(1) * self.sample_rate / 1_000.0);
        self.depth.snap();
        self.feedback.set_time(20.0, self.sample_rate);
        self.feedback.set_target(self.store.get(2));
        self.feedback.snap();
        self.mix.set_time(20.0, self.sample_rate);
        self.mix.set_target(self.store.get(3));
        self.mix.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        let phase_increment = self.rate.max(0.0) / self.sample_rate.max(1.0);
        let base_delay = 0.5 * self.sample_rate / 1_000.0;
        for frame in slice.chunks_exact_mut(self.channels) {
            let (input_left, input_right) = stereo_frame(frame);
            let depth = self.depth.next();
            let feedback = self.feedback.next();
            let mix = self.mix.next();

            let left_lfo = 0.5 + 0.5 * (TAU * self.phase).sin();
            let right_lfo = 0.5 + 0.5 * (TAU * (self.phase + 0.5)).sin();
            let delay_left = (base_delay + depth * left_lfo).max(1.0);
            let delay_right = (base_delay + depth * right_lfo).max(1.0);

            let left = self.lines[0].read_frac(delay_left);
            let right = self.lines[1].read_frac(delay_right);
            self.lines[0].write(input_left + left * feedback);
            self.lines[1].write(input_right + right * feedback);

            if self.channels == 1 {
                let output = input_left * (1.0 - mix) + left * mix;
                store_frame(frame, output, 0.0);
            } else {
                store_frame(
                    frame,
                    input_left * (1.0 - mix) + left * mix,
                    input_right * (1.0 - mix) + right * mix,
                );
            }

            self.phase += phase_increment;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.lines[0].reset();
        self.lines[1].reset();
        self.phase = 0.0;
        self.depth.snap();
        self.feedback.snap();
        self.mix.snap();
    }
}

// ---------------------------------------------------------------------------
// Phaser
// ---------------------------------------------------------------------------

const MAX_PHASER_STAGES: usize = 12;
const PHASER_CONTROL_INTERVAL: usize = 16;
const PHASER_STAGE_SPREAD: [f32; MAX_PHASER_STAGES] =
    [0.6, 0.8, 1.0, 1.2, 1.5, 1.8, 2.2, 2.6, 3.0, 3.5, 4.0, 4.6];

struct PhaserEffect {
    sample_rate: f32,
    channels: usize,
    phase: f32,
    rate: f32,
    stages: usize,
    x_history: [[f32; MAX_PHASER_STAGES]; 2],
    y_history: [[f32; MAX_PHASER_STAGES]; 2],
    coefficients: [[f32; MAX_PHASER_STAGES]; 2],
    feedback_memory: [f32; 2],
    control_counter: usize,
    depth: Smoothed,
    feedback: Smoothed,
    mix: Smoothed,
    store: ParamStore<5>,
}

impl PhaserEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            sample_rate,
            channels: channels.max(1),
            phase: 0.0,
            rate: 0.4,
            stages: 6,
            x_history: [[0.0; MAX_PHASER_STAGES]; 2],
            y_history: [[0.0; MAX_PHASER_STAGES]; 2],
            coefficients: [[0.0; MAX_PHASER_STAGES]; 2],
            feedback_memory: [0.0; 2],
            control_counter: 0,
            depth: Smoothed::new(0.7, 30.0, sample_rate),
            feedback: Smoothed::new(0.3, 20.0, sample_rate),
            mix: Smoothed::new(0.5, 20.0, sample_rate),
            store: ParamStore::new(&PHASER_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &PHASER_PARAMS) else {
            return;
        };
        match id {
            0 => self.rate = value,
            1 => self.depth.set_target(value),
            2 => self.feedback.set_target(value),
            3 => {
                let stages = value.round().clamp(2.0, MAX_PHASER_STAGES as f32) as usize;
                self.stages = stages & !1;
            }
            4 => self.mix.set_target(value),
            _ => {}
        }
    }

    fn update_coefficients(&mut self) {
        let depth = self.depth.next();
        let left_lfo = (TAU * self.phase).sin();
        let right_lfo = (TAU * (self.phase + 0.5)).sin();
        for (channel, lfo) in [left_lfo, right_lfo].iter().enumerate() {
            let sweep = 0.5 + 0.5 * lfo * depth;
            let center = 200.0 * 10f32.powf(sweep);
            for stage in 0..self.stages {
                let frequency =
                    (center * PHASER_STAGE_SPREAD[stage]).clamp(30.0, self.sample_rate * 0.45);
                let tangent = (PI * frequency / self.sample_rate.max(1.0)).tan();
                self.coefficients[channel][stage] = (tangent - 1.0) / (tangent + 1.0);
            }
        }
    }
}

impl BuiltinEffect for PhaserEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        self.phase = 0.0;
        self.rate = self.store.get(0);
        self.stages = (self.store.get(3).round() as usize).clamp(2, MAX_PHASER_STAGES) & !1;
        self.x_history = [[0.0; MAX_PHASER_STAGES]; 2];
        self.y_history = [[0.0; MAX_PHASER_STAGES]; 2];
        self.coefficients = [[0.0; MAX_PHASER_STAGES]; 2];
        self.feedback_memory = [0.0; 2];
        self.control_counter = 0;
        self.depth.set_time(30.0, self.sample_rate);
        self.depth.set_target(self.store.get(1));
        self.depth.snap();
        self.feedback.set_time(20.0, self.sample_rate);
        self.feedback.set_target(self.store.get(2));
        self.feedback.snap();
        self.mix.set_time(20.0, self.sample_rate);
        self.mix.set_target(self.store.get(4));
        self.mix.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        let phase_increment = self.rate.max(0.0) / self.sample_rate.max(1.0);
        for frame in slice.chunks_exact_mut(self.channels) {
            let (input_left, input_right) = stereo_frame(frame);
            if self.control_counter == 0 {
                self.update_coefficients();
                self.control_counter = PHASER_CONTROL_INTERVAL;
            }
            self.control_counter = self.control_counter.saturating_sub(1);

            let feedback = self.feedback.next();
            let mix = self.mix.next();

            let mut processed = [0.0; 2];
            for (channel, input) in [input_left, input_right].into_iter().enumerate() {
                let mut value = input + self.feedback_memory[channel] * feedback;
                for stage in 0..self.stages {
                    let coefficient = self.coefficients[channel][stage];
                    let output = coefficient * value + self.x_history[channel][stage]
                        - coefficient * self.y_history[channel][stage];
                    self.x_history[channel][stage] = value;
                    self.y_history[channel][stage] = output;
                    value = output;
                }
                self.feedback_memory[channel] = value;
                processed[channel] = value;
            }

            if self.channels == 1 {
                let output = input_left * (1.0 - mix) + processed[0] * mix;
                store_frame(frame, output, 0.0);
            } else {
                store_frame(
                    frame,
                    input_left * (1.0 - mix) + processed[0] * mix,
                    input_right * (1.0 - mix) + processed[1] * mix,
                );
            }

            self.phase += phase_increment;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.x_history = [[0.0; MAX_PHASER_STAGES]; 2];
        self.y_history = [[0.0; MAX_PHASER_STAGES]; 2];
        self.feedback_memory = [0.0; 2];
        self.phase = 0.0;
        self.control_counter = 0;
        self.depth.snap();
        self.feedback.snap();
        self.mix.snap();
    }
}

// ---------------------------------------------------------------------------
// Gain / trim
// ---------------------------------------------------------------------------

struct GainEffect {
    channels: usize,
    gain: Smoothed,
    store: ParamStore<1>,
}

impl GainEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            channels: channels.max(1),
            gain: Smoothed::new(1.0, 20.0, sample_rate),
            store: ParamStore::new(&GAIN_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }
}

impl BuiltinEffect for GainEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.channels = channels.max(1);
        let sample_rate = sanitize_sample_rate(sample_rate);
        self.gain.set_time(20.0, sample_rate);
        self.gain.set_target(db_to_gain(self.store.get(0)));
        self.gain.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        for frame in slice.chunks_exact_mut(self.channels) {
            let gain = self.gain.next();
            for sample in frame {
                *sample *= gain;
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        if let Some(value) = self.store.set(id, value, &GAIN_PARAMS) {
            self.gain.set_target(db_to_gain(value));
        }
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.gain.snap();
    }
}

// ---------------------------------------------------------------------------
// Spectrum analyzer
// ---------------------------------------------------------------------------

const SPECTRUM_FFT_SIZE: usize = 1_024;
const SPECTRUM_HOP: usize = 512;

struct SpectrumEffect {
    channels: usize,
    window: Vec<f32>,
    window_sum: f32,
    ring: Vec<f32>,
    ring_index: usize,
    since_fft: usize,
    fft_buffer: Vec<Complex32>,
    fft: Arc<dyn Fft<f32>>,
    magnitudes: Vec<f32>,
    smoothing: Smoothed,
    store: ParamStore<1>,
}

impl SpectrumEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(SPECTRUM_FFT_SIZE);
        let window: Vec<f32> = (0..SPECTRUM_FFT_SIZE)
            .map(|index| 0.5 - 0.5 * (TAU * index as f32 / (SPECTRUM_FFT_SIZE - 1) as f32).cos())
            .collect();
        let window_sum = window.iter().sum::<f32>().max(1e-6);
        let mut effect = Self {
            channels: channels.max(1),
            window,
            window_sum,
            ring: vec![0.0; SPECTRUM_FFT_SIZE],
            ring_index: 0,
            since_fft: 0,
            fft_buffer: vec![Complex32::ZERO; SPECTRUM_FFT_SIZE],
            fft,
            magnitudes: vec![0.0; SPECTRUM_FFT_SIZE / 2 + 1],
            smoothing: Smoothed::new(0.7, 20.0, sample_rate),
            store: ParamStore::new(&SPECTRUM_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn analyze(&mut self) {
        let norm = 2.0 / self.window_sum;
        for index in 0..SPECTRUM_FFT_SIZE {
            let sample = self.ring[(self.ring_index + index) % SPECTRUM_FFT_SIZE];
            self.fft_buffer[index] = Complex32::new(sample * self.window[index], 0.0);
        }
        self.fft.process(&mut self.fft_buffer);

        let smoothing = self.smoothing.next();
        for (bin, magnitude) in self.magnitudes.iter_mut().enumerate() {
            let mut value = self.fft_buffer[bin].norm() * norm;
            if bin == 0 || bin == SPECTRUM_FFT_SIZE / 2 {
                value *= 0.5;
            }
            *magnitude = smoothing * *magnitude + (1.0 - smoothing) * value;
        }
    }
}

impl BuiltinEffect for SpectrumEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.channels = channels.max(1);
        let sample_rate = sanitize_sample_rate(sample_rate);
        self.ring.fill(0.0);
        self.ring_index = 0;
        self.since_fft = 0;
        self.magnitudes.fill(0.0);
        self.smoothing.set_time(20.0, sample_rate);
        self.smoothing.set_target(self.store.get(0));
        self.smoothing.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        for frame in slice.chunks_exact(self.channels) {
            let mono = frame.iter().sum::<f32>() / self.channels as f32;
            self.ring[self.ring_index] = mono;
            self.ring_index = (self.ring_index + 1) % SPECTRUM_FFT_SIZE;
            self.since_fft += 1;
            if self.since_fft >= SPECTRUM_HOP {
                self.analyze();
                self.since_fft = 0;
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        if let Some(value) = self.store.set(id, value, &SPECTRUM_PARAMS) {
            self.smoothing.set_target(value);
        }
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.ring.fill(0.0);
        self.ring_index = 0;
        self.since_fft = 0;
        self.magnitudes.fill(0.0);
        self.smoothing.snap();
    }

    fn spectrum(&self) -> Option<&[f32]> {
        Some(&self.magnitudes)
    }
}

// ---------------------------------------------------------------------------
// Peak / LUFS meter
// ---------------------------------------------------------------------------

struct MeterEffect {
    sample_rate: f32,
    channels: usize,
    peak_envelopes: Vec<f32>,
    peak_release: f32,
    rms_squares: Vec<f32>,
    rms_coeff: f32,
    lufs_coeff: f32,
    k_shelf: Vec<Biquad>,
    k_highpass: Vec<Biquad>,
    mean_square: f32,
    peak_left_db: f32,
    peak_right_db: f32,
    rms_left_db: f32,
    rms_right_db: f32,
    store: ParamStore<2>,
}

impl MeterEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            sample_rate,
            channels: channels.max(1),
            peak_envelopes: Vec::new(),
            peak_release: smoothing_coeff(500.0, sample_rate),
            rms_squares: Vec::new(),
            rms_coeff: 1.0 - smoothing_coeff(300.0, sample_rate),
            lufs_coeff: 1.0 - smoothing_coeff(400.0, sample_rate),
            k_shelf: Vec::new(),
            k_highpass: Vec::new(),
            mean_square: 0.0,
            peak_left_db: -120.0,
            peak_right_db: -120.0,
            rms_left_db: -120.0,
            rms_right_db: -120.0,
            store: ParamStore::new(&METER_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn update_time_constants(&mut self) {
        self.peak_release = smoothing_coeff(self.store.get(0), self.sample_rate);
        self.lufs_coeff = 1.0 - smoothing_coeff(self.store.get(1), self.sample_rate);
    }
}

impl BuiltinEffect for MeterEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        self.peak_envelopes = vec![0.0; self.channels];
        self.rms_squares = vec![0.0; self.channels];
        self.rms_coeff = 1.0 - smoothing_coeff(300.0, self.sample_rate);

        // BS.1770 K-weighting, expressed as the two RBJ biquads that produce
        // the standard 48 kHz response (a +4 dB high shelf and a 38 Hz
        // high-pass). Deriving them from the sample rate keeps the meter
        // usable at other rates as well.
        let shelf = BiquadCoefficients::new(
            FilterKind::HighShelf,
            self.sample_rate,
            1_681.974_5,
            0.707_175_24,
            3.999_843_8,
        );
        let highpass = BiquadCoefficients::new(
            FilterKind::HighPass,
            self.sample_rate,
            38.135_47,
            0.500_327_04,
            0.0,
        );
        self.k_shelf = (0..self.channels).map(|_| Biquad::new(shelf)).collect();
        self.k_highpass = (0..self.channels).map(|_| Biquad::new(highpass)).collect();

        self.mean_square = 0.0;
        self.peak_left_db = -120.0;
        self.peak_right_db = -120.0;
        self.update_time_constants();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        let peak_release = self.peak_release;
        let rms_coeff = self.rms_coeff;
        let lufs_coeff = self.lufs_coeff;
        let mut block_left = -120.0f32;
        let mut block_right = -120.0f32;

        for frame in slice.chunks_exact_mut(self.channels) {
            let mut weighted_sum = 0.0;
            for (channel, sample) in frame.iter_mut().enumerate() {
                let raw = *sample;
                let level = raw.abs();
                if let Some(envelope) = self.peak_envelopes.get_mut(channel) {
                    if level > *envelope {
                        *envelope = level;
                    } else {
                        *envelope = level + (*envelope - level) * peak_release;
                    }
                    let level_db = db_floor(*envelope);
                    if channel == 0 {
                        block_left = level_db;
                    } else if channel == 1 {
                        block_right = level_db;
                    }
                }
                if let Some(mean_square) = self.rms_squares.get_mut(channel) {
                    *mean_square += (raw * raw - *mean_square) * rms_coeff;
                }

                let mut weighted = raw;
                if let (Some(shelf), Some(highpass)) = (
                    self.k_shelf.get_mut(channel),
                    self.k_highpass.get_mut(channel),
                ) {
                    weighted = highpass.process(shelf.process(weighted));
                }
                weighted_sum += weighted * weighted;
            }
            self.mean_square += (weighted_sum - self.mean_square) * lufs_coeff;
        }

        if self.channels == 1 {
            block_right = block_left;
        }
        if block_left > -120.0 || frames > 0 {
            self.peak_left_db = block_left;
            self.peak_right_db = block_right;
        }

        let left_rms = self
            .rms_squares
            .first()
            .copied()
            .unwrap_or(0.0)
            .max(0.0)
            .sqrt();
        let right_rms = if self.channels == 1 {
            left_rms
        } else {
            self.rms_squares
                .get(1)
                .copied()
                .unwrap_or(0.0)
                .max(0.0)
                .sqrt()
        };
        self.rms_left_db = db_floor(left_rms);
        self.rms_right_db = db_floor(right_rms);
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        if self.store.set(id, value, &METER_PARAMS).is_some() {
            self.update_time_constants();
        }
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.peak_envelopes.fill(0.0);
        self.rms_squares.fill(0.0);
        self.mean_square = 0.0;
        self.peak_left_db = -120.0;
        self.peak_right_db = -120.0;
        self.rms_left_db = -120.0;
        self.rms_right_db = -120.0;
        for filter in &mut self.k_shelf {
            filter.reset();
        }
        for filter in &mut self.k_highpass {
            filter.reset();
        }
    }

    fn peak_db(&self) -> Option<(f32, f32)> {
        Some((self.peak_left_db, self.peak_right_db))
    }

    fn rms_db(&self) -> Option<(f32, f32)> {
        Some((self.rms_left_db, self.rms_right_db))
    }

    fn lufs(&self) -> Option<f32> {
        let value = if self.mean_square > 1e-12 {
            -0.691 + 10.0 * self.mean_square.log10()
        } else {
            -120.0
        };
        Some(value)
    }
}

// ---------------------------------------------------------------------------
// De-esser
// ---------------------------------------------------------------------------

/// Wideband de-esser: a high-passed sidechain detector drives a broadband gain
/// reduction, which keeps the sibilant band under control without the phase
/// errors of a complementary band split. Mono and stereo share one detector so
/// the stereo image stays stable.
struct DeEsserEffect {
    sample_rate: f32,
    channels: usize,
    highpass: Vec<Biquad>,
    envelope: f32,
    attack: f32,
    release: f32,
    mix: Smoothed,
    store: ParamStore<6>,
}

impl DeEsserEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            sample_rate,
            channels: channels.max(1),
            highpass: Vec::new(),
            envelope: 1.0,
            attack: 0.0,
            release: 0.0,
            mix: Smoothed::new(1.0, 20.0, sample_rate),
            store: ParamStore::new(&DE_ESSER_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn update_filter(&mut self) {
        let coefficients = BiquadCoefficients::new(
            FilterKind::HighPass,
            self.sample_rate,
            self.store.get(1),
            0.707,
            0.0,
        );
        for filter in &mut self.highpass {
            filter.set_coeffs(coefficients);
        }
    }

    fn update_times(&mut self) {
        self.attack = smoothing_coeff(self.store.get(3), self.sample_rate);
        self.release = smoothing_coeff(self.store.get(4), self.sample_rate);
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &DE_ESSER_PARAMS) else {
            return;
        };
        match id {
            1 => self.update_filter(),
            3 | 4 => self.update_times(),
            5 => self.mix.set_target(value),
            _ => {}
        }
    }
}

impl BuiltinEffect for DeEsserEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        let base = Biquad::with_params(
            FilterKind::HighPass,
            self.sample_rate,
            self.store.get(1),
            0.707,
            0.0,
        );
        self.highpass = (0..self.channels).map(|_| base.clone()).collect();
        self.envelope = 1.0;
        self.update_times();
        self.mix.set_time(20.0, self.sample_rate);
        self.mix.set_target(self.store.get(5));
        self.mix.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        if self.highpass.len() != self.channels {
            return Err("de-esser is not prepared".to_owned());
        }
        let threshold = self.store.get(0);
        let slope = 1.0 - 1.0 / self.store.get(2).max(1.0);

        for frame in slice.chunks_exact_mut(self.channels) {
            let mut peak = 0.0f32;
            for (channel, sample) in frame.iter().enumerate() {
                let high = self.highpass[channel].process(*sample);
                peak = peak.max(high.abs());
            }

            let level_db = gain_to_db(peak.max(1e-9));
            let over = level_db - threshold;
            let target = if over > 0.0 {
                db_to_gain(-over * slope)
            } else {
                1.0
            };
            let coeff = if target < self.envelope {
                self.attack
            } else {
                self.release
            };
            self.envelope = coeff * self.envelope + (1.0 - coeff) * target;

            let mix = self.mix.next();
            for sample in frame.iter_mut() {
                let wet = *sample * self.envelope;
                *sample = *sample * (1.0 - mix) + wet * mix;
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        for filter in &mut self.highpass {
            filter.reset();
        }
        self.envelope = 1.0;
        self.mix.snap();
    }
}

// ---------------------------------------------------------------------------
// Stereo imager
// ---------------------------------------------------------------------------

/// Mid/side stereo width with an optional bass mono-maker. The side signal is
/// high-passed at `Bass Freq` before the mono-bass blend, so low side content
/// collapses towards the centre while the high side keeps its width.
struct StereoImagerEffect {
    sample_rate: f32,
    channels: usize,
    side_highpass: Biquad,
    width: Smoothed,
    mono_bass: Smoothed,
    mix: Smoothed,
    store: ParamStore<4>,
}

impl StereoImagerEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            sample_rate,
            channels: channels.max(1),
            side_highpass: Biquad::with_params(
                FilterKind::HighPass,
                sample_rate,
                120.0,
                0.707,
                0.0,
            ),
            width: Smoothed::new(1.0, 20.0, sample_rate),
            mono_bass: Smoothed::new(0.0, 20.0, sample_rate),
            mix: Smoothed::new(1.0, 20.0, sample_rate),
            store: ParamStore::new(&STEREO_IMAGER_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn update_filter(&mut self) {
        self.side_highpass.set_coeffs(BiquadCoefficients::new(
            FilterKind::HighPass,
            self.sample_rate,
            self.store.get(2),
            0.707,
            0.0,
        ));
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &STEREO_IMAGER_PARAMS) else {
            return;
        };
        match id {
            0 => self.width.set_target(value),
            1 => self.mono_bass.set_target(value),
            2 => self.update_filter(),
            3 => self.mix.set_target(value),
            _ => {}
        }
    }
}

impl BuiltinEffect for StereoImagerEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        self.side_highpass = Biquad::with_params(
            FilterKind::HighPass,
            self.sample_rate,
            self.store.get(2),
            0.707,
            0.0,
        );
        self.width.set_time(20.0, self.sample_rate);
        self.width.set_target(self.store.get(0));
        self.width.snap();
        self.mono_bass.set_time(20.0, self.sample_rate);
        self.mono_bass.set_target(self.store.get(1));
        self.mono_bass.snap();
        self.mix.set_time(20.0, self.sample_rate);
        self.mix.set_target(self.store.get(3));
        self.mix.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        for frame in slice.chunks_exact_mut(self.channels) {
            let (left, right) = stereo_frame(frame);
            let width = self.width.next();
            let mono_bass = self.mono_bass.next();
            let mix = self.mix.next();

            let middle = (left + right) * 0.5;
            let side = (left - right) * 0.5;
            let side_high = self.side_highpass.process(side);
            let side = (side * (1.0 - mono_bass) + side_high * mono_bass) * width;
            let wet_left = middle + side;
            let wet_right = middle - side;

            if self.channels == 1 {
                let dry = frame[0];
                frame[0] = dry * (1.0 - mix) + middle * mix;
            } else {
                store_frame(
                    frame,
                    left * (1.0 - mix) + wet_left * mix,
                    right * (1.0 - mix) + wet_right * mix,
                );
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.side_highpass.reset();
        self.width.snap();
        self.mono_bass.snap();
        self.mix.snap();
    }
}

// ---------------------------------------------------------------------------
// Tremolo / auto pan
// ---------------------------------------------------------------------------

/// Tremolo and equal-power auto-pan. `Mode` selects amplitude modulation
/// (0) or panning (1), `Shape` selects sine (0), triangle (1) or square (2).
/// Square edges are softened by a short gain smoother.
struct TremoloEffect {
    sample_rate: f32,
    channels: usize,
    phase: f32,
    rate: f32,
    mode: bool,
    shape: u8,
    depth: Smoothed,
    mix: Smoothed,
    gain_left: Smoothed,
    gain_right: Smoothed,
    store: ParamStore<5>,
}

impl TremoloEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            sample_rate,
            channels: channels.max(1),
            phase: 0.0,
            rate: 5.0,
            mode: false,
            shape: 0,
            depth: Smoothed::new(0.5, 20.0, sample_rate),
            mix: Smoothed::new(1.0, 20.0, sample_rate),
            gain_left: Smoothed::new(1.0, 2.0, sample_rate),
            gain_right: Smoothed::new(1.0, 2.0, sample_rate),
            store: ParamStore::new(&TREMOLO_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn shape_value(&self) -> f32 {
        match self.shape {
            0 => 0.5 - 0.5 * (TAU * self.phase).cos(),
            1 => {
                if self.phase < 0.5 {
                    self.phase * 2.0
                } else {
                    2.0 - self.phase * 2.0
                }
            }
            _ => {
                if self.phase < 0.5 {
                    0.0
                } else {
                    1.0
                }
            }
        }
    }

    fn gains(&self, depth: f32, shape: f32, mono: bool) -> (f32, f32) {
        if mono || !self.mode {
            let gain = 1.0 - depth + depth * shape;
            (gain, gain)
        } else {
            let left = (shape * PI * 0.5).cos();
            let right = (shape * PI * 0.5).sin();
            (1.0 - depth + depth * left, 1.0 - depth + depth * right)
        }
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &TREMOLO_PARAMS) else {
            return;
        };
        match id {
            0 => self.rate = value,
            1 => self.depth.set_target(value),
            2 => self.mode = value >= 0.5,
            3 => self.shape = value.round().clamp(0.0, 2.0) as u8,
            4 => self.mix.set_target(value),
            _ => {}
        }
    }
}

impl BuiltinEffect for TremoloEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        self.phase = 0.0;
        self.rate = self.store.get(0);
        self.mode = self.store.get(2) >= 0.5;
        self.shape = self.store.get(3).round().clamp(0.0, 2.0) as u8;
        self.depth.set_time(20.0, self.sample_rate);
        self.depth.set_target(self.store.get(1));
        self.depth.snap();
        self.mix.set_time(20.0, self.sample_rate);
        self.mix.set_target(self.store.get(4));
        self.mix.snap();
        let (left, right) = self.gains(self.store.get(1), self.shape_value(), self.channels == 1);
        self.gain_left.set_time(2.0, self.sample_rate);
        self.gain_left.set_target(left);
        self.gain_left.snap();
        self.gain_right.set_time(2.0, self.sample_rate);
        self.gain_right.set_target(right);
        self.gain_right.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        let phase_increment = self.rate.max(0.0) / self.sample_rate.max(1.0);
        for frame in slice.chunks_exact_mut(self.channels) {
            let depth = self.depth.next();
            let shape = self.shape_value();
            let (left_gain, right_gain) = self.gains(depth, shape, self.channels == 1);
            self.gain_left.set_target(left_gain);
            self.gain_right.set_target(right_gain);
            let left_gain = self.gain_left.next();
            let right_gain = self.gain_right.next();
            let mix = self.mix.next();

            if self.channels == 1 {
                let dry = frame[0];
                frame[0] = dry * (1.0 - mix) + dry * left_gain * mix;
            } else {
                let (left, right) = stereo_frame(frame);
                store_frame(
                    frame,
                    left * (1.0 - mix) + left * left_gain * mix,
                    right * (1.0 - mix) + right * right_gain * mix,
                );
            }

            self.phase += phase_increment;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.phase = 0.0;
        self.depth.snap();
        self.mix.snap();
        let (left, right) = self.gains(self.store.get(1), self.shape_value(), self.channels == 1);
        self.gain_left.set_target(left);
        self.gain_left.snap();
        self.gain_right.set_target(right);
        self.gain_right.snap();
    }
}

// ---------------------------------------------------------------------------
// Bitcrusher
// ---------------------------------------------------------------------------

/// Bit-depth quantiser followed by a sample-and-hold decimator.
struct BitcrusherEffect {
    channels: usize,
    held: Vec<f32>,
    counter: usize,
    period: usize,
    step: f32,
    mix: Smoothed,
    store: ParamStore<3>,
}

impl BitcrusherEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            channels: channels.max(1),
            held: Vec::new(),
            counter: 0,
            period: 1,
            step: 128.0,
            mix: Smoothed::new(1.0, 20.0, sample_rate),
            store: ParamStore::new(&BITCRUSHER_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn update_quantizer(&mut self) {
        let bits = self.store.get(0).round().clamp(1.0, 16.0);
        self.step = 2f32.powf(bits - 1.0);
        self.period = self.store.get(1).round().clamp(1.0, 64.0) as usize;
        self.counter = 0;
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &BITCRUSHER_PARAMS) else {
            return;
        };
        match id {
            0 | 1 => self.update_quantizer(),
            2 => self.mix.set_target(value),
            _ => {}
        }
    }
}

impl BuiltinEffect for BitcrusherEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.channels = channels.max(1);
        self.held = vec![0.0; self.channels];
        self.update_quantizer();
        self.mix.set_time(20.0, sanitize_sample_rate(sample_rate));
        self.mix.set_target(self.store.get(2));
        self.mix.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        if self.held.len() != self.channels {
            return Err("bitcrusher is not prepared".to_owned());
        }
        let step = self.step.max(1.0);
        let period = self.period.max(1);
        for frame in slice.chunks_exact_mut(self.channels) {
            if self.counter == 0 {
                self.held.copy_from_slice(frame);
            }
            self.counter += 1;
            if self.counter >= period {
                self.counter = 0;
            }
            let mix = self.mix.next();
            for (channel, sample) in frame.iter_mut().enumerate() {
                let dry = *sample;
                let quantized = ((self.held[channel] * step).round() / step).clamp(-1.0, 1.0);
                *sample = dry * (1.0 - mix) + quantized * mix;
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.held.fill(0.0);
        self.counter = 0;
        self.mix.snap();
    }
}

// ---------------------------------------------------------------------------
// Pitch shifter
// ---------------------------------------------------------------------------

/// Real-time granular pitch shifter with two crossfaded taps.
///
/// Each tap reads the delay line at a rate derived from `Semitones`; the taps
/// are half a grain apart and use triangular windows that sum to one, so the
/// crossfade is click-free. The grain length is 40 ms (clamped to 256..2048
/// samples), leaving a declared latency of `grain + 2` samples. At 0 semitones
/// the effect is an exact delay of `latency_samples()`, which makes the latency
/// easy to compensate and test. Mono and stereo use independent delay lines
/// with a shared grain phase.
struct PitchShifterEffect {
    sample_rate: f32,
    channels: usize,
    lines: [DelayLine; 2],
    phase: f32,
    grain: usize,
    latency: usize,
    ratio: Smoothed,
    mix: Smoothed,
    store: ParamStore<2>,
}

impl PitchShifterEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            sample_rate,
            channels: channels.max(1),
            lines: [DelayLine::new(4), DelayLine::new(4)],
            phase: 0.0,
            grain: 1_024,
            latency: 1_026,
            ratio: Smoothed::new(1.0, 30.0, sample_rate),
            mix: Smoothed::new(1.0, 20.0, sample_rate),
            store: ParamStore::new(&PITCH_SHIFTER_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn ratio_for(semitones: f32) -> f32 {
        2f32.powf(semitones / 12.0)
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &PITCH_SHIFTER_PARAMS) else {
            return;
        };
        match id {
            0 => self.ratio.set_target(Self::ratio_for(value)),
            1 => self.mix.set_target(value),
            _ => {}
        }
    }
}

impl BuiltinEffect for PitchShifterEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        self.grain = ((self.sample_rate * 0.04).round() as usize).clamp(256, 2_048);
        self.latency = self.grain + 2;
        let length = self.latency + self.grain + 16;
        for line in &mut self.lines {
            *line = DelayLine::new(length);
        }
        self.phase = 0.0;
        self.ratio.set_time(30.0, self.sample_rate);
        self.ratio.set_target(Self::ratio_for(self.store.get(0)));
        self.ratio.snap();
        self.mix.set_time(20.0, self.sample_rate);
        self.mix.set_target(self.store.get(1));
        self.mix.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        let grain = self.grain.max(1) as f32;
        let base = self.latency as f32;
        let phase_increment = 1.0 / grain;

        for frame in slice.chunks_exact_mut(self.channels) {
            let ratio = self.ratio.next().clamp(0.25, 4.0);
            let span = (1.0 - ratio) * grain;
            let second_phase = if self.phase + 0.5 >= 1.0 {
                self.phase - 0.5
            } else {
                self.phase + 0.5
            };
            let delay_first = (base + span * self.phase).max(0.0);
            let delay_second = (base + span * second_phase).max(0.0);
            let weight_first = 1.0 - (2.0 * self.phase - 1.0).abs();
            let weight_second = 1.0 - (2.0 * second_phase - 1.0).abs();
            let normalization = (weight_first + weight_second).max(1e-4);

            let (dry_left, dry_right) = stereo_frame(frame);
            let first = self.lines[0].read_frac(delay_first) * weight_first;
            let first_second = self.lines[0].read_frac(delay_second) * weight_second;
            self.lines[0].write(dry_left);

            let wet_left = (first + first_second) / normalization;
            let mix = self.mix.next();
            if self.channels == 1 {
                frame[0] = dry_left * (1.0 - mix) + wet_left * mix;
            } else {
                let right = self.lines[1].read_frac(delay_first) * weight_first;
                let right_second = self.lines[1].read_frac(delay_second) * weight_second;
                self.lines[1].write(dry_right);
                let wet_right = (right + right_second) / normalization;
                store_frame(
                    frame,
                    dry_left * (1.0 - mix) + wet_left * mix,
                    dry_right * (1.0 - mix) + wet_right * mix,
                );
            }

            self.phase += phase_increment;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        for line in &mut self.lines {
            line.reset();
        }
        self.phase = 0.0;
        self.ratio.snap();
        self.mix.snap();
    }

    fn latency_samples(&self) -> usize {
        self.latency
    }
}

// ---------------------------------------------------------------------------
// Time stretch (block-oriented insert)
// ---------------------------------------------------------------------------

const TIME_STRETCH_MAX_GRAIN: usize = 8_192;

/// Block-oriented time stretcher (offline-oriented insert).
///
/// A true duration-changing process cannot honour the fixed-length
/// [`BuiltinEffect::process`] contract in steady state, so this effect is
/// implemented as an offline-oriented insert: every call treats the supplied
/// block as source material and resynthesises a stretched or compressed
/// version into the same number of frames using windowed overlap-add grains.
/// `Ratio` is the stretch factor (`2` makes events happen twice as late).
/// Because the analysis positions may lie outside the current block
/// (`Ratio < 1` reads ahead into the block, `Ratio > 1` uses only the first
/// `frames / ratio` source frames), block boundaries are independent and the
/// tail is zero-padded. Use it for offline renders or block-sized repair, not
/// as a continuous real-time stretcher.
///
/// The output is delayed by one grain (`Window`, up to 200 ms) which is
/// reported through [`BuiltinEffect::latency_samples`]. At `Ratio = 1` the
/// effect is a transparent delay of exactly that latency. Blocks are processed
/// independently: source positions beyond the block (`Ratio < 1`) are
/// zero-padded rather than read from the next block, and for `Ratio > 1` the
/// unused tail of the source block is discarded. Overlap-add weights are
/// normalised per sample so there is no amplitude step at the block edges.
struct TimeStretchEffect {
    sample_rate: f32,
    channels: usize,
    grain: usize,
    grain_max: usize,
    hop: usize,
    latency: usize,
    pre_roll: usize,
    pre_roll_max: usize,
    max_block: usize,
    window: Vec<f32>,
    history: Vec<Vec<f32>>,
    source: Vec<Vec<f32>>,
    accum: Vec<Vec<f32>>,
    weight: Vec<f32>,
    ratio: f32,
    store: ParamStore<2>,
}

impl TimeStretchEffect {
    fn new(sample_rate: f32, channels: usize, max_block: usize) -> Self {
        let mut effect = Self {
            sample_rate,
            channels: channels.max(1),
            grain: 0,
            grain_max: 0,
            hop: 0,
            latency: 0,
            pre_roll: 0,
            pre_roll_max: 0,
            max_block: 0,
            window: Vec::new(),
            history: Vec::new(),
            source: Vec::new(),
            accum: Vec::new(),
            weight: Vec::new(),
            ratio: 1.0,
            store: ParamStore::new(&TIME_STRETCH_PARAMS),
        };
        effect.prepare(sample_rate, channels, max_block);
        effect
    }

    fn update_window(&mut self) {
        let grain = ((self.store.get(1) * self.sample_rate / 1_000.0).round() as usize)
            .clamp(64, self.grain_max.max(64));
        self.grain = grain;
        self.hop = (grain / 2).max(1);
        self.latency = grain;
        self.pre_roll = (grain * 4).min(self.pre_roll_max);
        for (index, sample) in self.window.iter_mut().take(grain).enumerate() {
            let phase = TAU * (index as f32 + 0.5) / grain as f32;
            *sample = 0.5 - 0.5 * phase.cos();
        }
        self.clear_state();
    }

    fn clear_state(&mut self) {
        for channel in &mut self.history {
            channel.fill(0.0);
        }
        for channel in &mut self.source {
            channel.fill(0.0);
        }
        for channel in &mut self.accum {
            channel.fill(0.0);
        }
        self.weight.fill(0.0);
    }

    fn read_source(&self, source: &[f32], position: f32) -> f32 {
        let virtual_position = self.pre_roll as f32 + position;
        if !virtual_position.is_finite() || virtual_position <= 0.0 {
            return source.first().copied().unwrap_or(0.0);
        }
        let last = source.len().saturating_sub(2);
        if virtual_position >= last as f32 {
            return 0.0;
        }
        let index = virtual_position as usize;
        let fraction = virtual_position - index as f32;
        let first = source[index];
        let second = source.get(index + 1).copied().unwrap_or(first);
        first + (second - first) * fraction
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &TIME_STRETCH_PARAMS) else {
            return;
        };
        match id {
            0 => self.ratio = value.clamp(0.25, 4.0),
            1 => self.update_window(),
            _ => {}
        }
    }

    fn process_chunk(&mut self, buffer: &mut [f32], frames: usize) {
        let channels = self.channels;
        let grain = self.grain;
        let hop = self.hop;
        let pre_roll = self.pre_roll;
        let pre_roll_max = self.pre_roll_max;
        let frames = frames.min(self.max_block);
        if grain == 0 || frames == 0 {
            return;
        }
        let processed = if channels == 1 { 1 } else { 2 };
        let ratio = self.ratio.clamp(0.25, 4.0);

        for channel in 0..processed {
            let source = &mut self.source[channel];
            let history = &self.history[channel];
            if pre_roll > 0 {
                let start = pre_roll_max - pre_roll;
                source[..pre_roll].copy_from_slice(&history[start..]);
            }
            for frame in 0..frames {
                source[pre_roll + frame] = buffer[frame * channels + channel];
            }
        }

        self.weight[..frames].fill(0.0);
        let first_start = -(grain as isize) - hop as isize;
        let mut start = first_start;
        while start + (grain as isize) < frames as isize {
            let mut k = 0usize;
            while k < grain {
                let output = start + grain as isize + k as isize;
                if (0..frames as isize).contains(&output) {
                    self.weight[output as usize] += self.window[k];
                }
                k += 1;
            }
            start += hop as isize;
        }

        for channel in 0..processed {
            self.accum[channel][..frames].fill(0.0);
            let source_len = pre_roll + frames;
            let mut start = first_start;
            while start + (grain as isize) < frames as isize {
                let source_start = start as f32 / ratio;
                let mut k = 0usize;
                while k < grain {
                    let output = start + grain as isize + k as isize;
                    if (0..frames as isize).contains(&output) {
                        let sample = self.read_source(
                            &self.source[channel][..source_len],
                            source_start + k as f32,
                        );
                        self.accum[channel][output as usize] += sample * self.window[k];
                    }
                    k += 1;
                }
                start += hop as isize;
            }
            let accum = &self.accum[channel];
            for frame in 0..frames {
                let weight = self.weight[frame].max(1e-6);
                buffer[frame * channels + channel] = accum[frame] / weight;
            }
        }

        for channel in 0..processed {
            let source = &self.source[channel];
            let history = &mut self.history[channel];
            if frames >= pre_roll_max {
                history
                    .copy_from_slice(&source[pre_roll + frames - pre_roll_max..pre_roll + frames]);
            } else {
                history.copy_within(frames.., 0);
                let start = pre_roll_max - frames;
                history[start..].copy_from_slice(&source[pre_roll..pre_roll + frames]);
            }
        }
    }
}

impl BuiltinEffect for TimeStretchEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        self.max_block = max_block.clamp(1_024, 65_536);
        self.grain_max = ((self.sample_rate * 0.2).round() as usize)
            .saturating_add(8)
            .clamp(256, TIME_STRETCH_MAX_GRAIN);
        self.pre_roll_max = self.grain_max * 4;
        self.window = vec![0.0; self.grain_max];
        self.history = vec![vec![0.0; self.pre_roll_max]; 2];
        self.source = vec![vec![0.0; self.pre_roll_max + self.max_block]; 2];
        self.accum = vec![vec![0.0; self.max_block]; 2];
        self.weight = vec![0.0; self.max_block];
        self.ratio = self.store.get(0);
        self.update_window();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        let channels = self.channels;
        let mut offset = 0;
        while offset < frames {
            let block = (frames - offset).min(self.max_block);
            let start = offset * channels;
            let end = start + block * channels;
            self.process_chunk(&mut slice[start..end], block);
            offset += block;
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.clear_state();
    }

    fn latency_samples(&self) -> usize {
        self.latency
    }
}

// ---------------------------------------------------------------------------
// Streaming STFT helper
// ---------------------------------------------------------------------------

/// Streaming analysis/synthesis engine with a declared latency of one FFT
/// frame. Frames are analysed over the most recent input, modified in place by
/// a callback, windowed and overlap-added into a delay-compensated output ring,
/// so the first `fft_size` output samples are the warm-up and every later output
/// sample corresponds to the input exactly one frame earlier.
struct StftStream {
    fft_size: usize,
    hop: usize,
    window: Vec<f32>,
    input: Vec<Vec<f32>>,
    dry: Vec<DelayLine>,
    input_index: usize,
    input_time: usize,
    since_hop: usize,
    ola: Vec<Vec<f32>>,
    weight: Vec<f32>,
    ring_len: usize,
    fft: Arc<dyn Fft<f32>>,
    ifft: Arc<dyn Fft<f32>>,
    spectrum: Vec<Complex32>,
    frame_count: usize,
}

impl StftStream {
    fn new(channels: usize, fft_size: usize, hop: usize) -> Self {
        let channels = channels.max(1);
        let fft_size = fft_size.max(32);
        let hop = hop.clamp(1, fft_size / 2).max(1);
        let window: Vec<f32> = (0..fft_size)
            .map(|index| {
                let phase = TAU * (index as f32 + 0.5) / fft_size as f32;
                0.5 - 0.5 * phase.cos()
            })
            .collect();
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(fft_size);
        let ifft = planner.plan_fft_inverse(fft_size);
        let ring_len = 2 * fft_size;
        Self {
            fft_size,
            hop,
            window,
            input: vec![vec![0.0; fft_size]; channels],
            dry: (0..channels)
                .map(|_| DelayLine::new(fft_size + 8))
                .collect(),
            input_index: 0,
            input_time: 0,
            since_hop: 0,
            ola: vec![vec![0.0; ring_len]; channels],
            weight: vec![0.0; ring_len],
            ring_len,
            fft,
            ifft,
            spectrum: vec![Complex32::ZERO; fft_size],
            frame_count: 0,
        }
    }

    fn reset(&mut self) {
        for channel in &mut self.input {
            channel.fill(0.0);
        }
        for line in &mut self.dry {
            line.reset();
        }
        for channel in &mut self.ola {
            channel.fill(0.0);
        }
        self.weight.fill(0.0);
        self.input_index = 0;
        self.input_time = 0;
        self.since_hop = 0;
        self.frame_count = 0;
    }

    fn process<F>(&mut self, buffer: &mut [f32], channels: usize, mix: f32, mut modify: F)
    where
        F: FnMut(usize, usize, &mut [Complex32]),
    {
        let channels = channels.min(self.input.len()).max(1);
        let mix = mix.clamp(0.0, 1.0);
        let frames = buffer.len() / channels;
        for frame in 0..frames {
            let input_base = frame * channels;
            for channel in 0..channels {
                let sample = buffer[input_base + channel];
                self.input[channel][self.input_index] = sample;
                self.dry[channel].write(sample);
            }
            self.input_index = (self.input_index + 1) % self.fft_size;
            self.input_time += 1;
            self.since_hop += 1;
            if self.since_hop >= self.hop {
                self.since_hop = 0;
                if self.input_time >= self.fft_size {
                    self.analyze(channels, &mut modify);
                }
            }

            if self.input_time > self.fft_size {
                let output_time = self.input_time - self.fft_size - 1;
                let index = output_time % self.ring_len;
                for channel in 0..channels {
                    let dry = self.dry[channel].read_frac(self.fft_size as f32);
                    let wet = self.ola[channel][index] / self.weight[index].max(1e-6);
                    buffer[input_base + channel] = dry * (1.0 - mix) + wet * mix;
                    self.ola[channel][index] = 0.0;
                }
                self.weight[index] = 0.0;
            } else {
                for channel in 0..channels {
                    buffer[input_base + channel] = 0.0;
                }
            }
        }
    }

    fn analyze<F>(&mut self, channels: usize, modify: &mut F)
    where
        F: FnMut(usize, usize, &mut [Complex32]),
    {
        let output_start = self.input_time - self.fft_size;
        for channel in 0..channels {
            for k in 0..self.fft_size {
                let index = (self.input_index + k) % self.fft_size;
                self.spectrum[k] = Complex32::new(self.input[channel][index] * self.window[k], 0.0);
            }
            self.fft.process(&mut self.spectrum);
            modify(self.frame_count, channel, &mut self.spectrum);
            self.ifft.process(&mut self.spectrum);
            let scale = 1.0 / self.fft_size as f32;
            for k in 0..self.fft_size {
                let index = (output_start + k) % self.ring_len;
                self.ola[channel][index] += self.spectrum[k].re * scale * self.window[k];
            }
        }
        for k in 0..self.fft_size {
            let index = (output_start + k) % self.ring_len;
            self.weight[index] += self.window[k] * self.window[k];
        }
        self.frame_count += 1;
    }
}

// ---------------------------------------------------------------------------
// Noise reduction
// ---------------------------------------------------------------------------

const NOISE_REDUCTION_FFT: usize = 1_024;
const NOISE_REDUCTION_HOP: usize = 256;

/// Adaptive spectral noise reducer.
///
/// Works on an STFT with 75% overlap. The first `Learn` milliseconds are used
/// to estimate a per-bin noise profile and are passed through unchanged; after
/// that the profile only tracks quieter material, so steady hiss is attenuated
/// while new or louder material is allowed through. Gains are smoothed per bin
/// to limit musical noise and the attenuation floor is set by `Reduction`.
/// Like any profile-based denoiser this assumes the first `Learn` milliseconds
/// contain noise rather than programme material. Processing is real-time safe
/// and reports an FFT-sized latency.
struct NoiseReductionEffect {
    sample_rate: f32,
    channels: usize,
    stream: StftStream,
    bins: usize,
    learn_frames: usize,
    gain_attack: f32,
    gain_release: f32,
    profile: Vec<f32>,
    gains: Vec<f32>,
    mix: Smoothed,
    store: ParamStore<4>,
}

impl NoiseReductionEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let bins = NOISE_REDUCTION_FFT / 2 + 1;
        let channels = channels.max(1);
        let mut effect = Self {
            sample_rate: sanitize_sample_rate(sample_rate),
            channels,
            stream: StftStream::new(channels, NOISE_REDUCTION_FFT, NOISE_REDUCTION_HOP),
            bins,
            learn_frames: 1,
            gain_attack: 0.0,
            gain_release: 0.0,
            profile: vec![0.0; bins * channels],
            gains: vec![1.0; bins * channels],
            mix: Smoothed::new(1.0, 20.0, sample_rate),
            store: ParamStore::new(&NOISE_REDUCTION_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn update_timing(&mut self) {
        let frame_rate = self.sample_rate / NOISE_REDUCTION_HOP as f32;
        self.gain_attack = smoothing_coeff(8.0, frame_rate);
        self.gain_release = smoothing_coeff(80.0, frame_rate);
        let seconds = self.store.get(2).max(1.0) / 1_000.0;
        self.learn_frames =
            ((seconds * self.sample_rate / NOISE_REDUCTION_HOP as f32).round() as usize).max(1);
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &NOISE_REDUCTION_PARAMS) else {
            return;
        };
        match id {
            2 => self.update_timing(),
            3 => self.mix.set_target(value),
            _ => {}
        }
    }
}

impl BuiltinEffect for NoiseReductionEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        self.stream = StftStream::new(self.channels, NOISE_REDUCTION_FFT, NOISE_REDUCTION_HOP);
        self.bins = NOISE_REDUCTION_FFT / 2 + 1;
        self.profile = vec![0.0; self.bins * self.channels];
        self.gains = vec![1.0; self.bins * self.channels];
        self.update_timing();
        self.mix.set_time(20.0, self.sample_rate);
        self.mix.set_target(self.store.get(3));
        self.mix.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        let mix = self.mix.next();
        let channels = self.channels;
        let bins = self.bins;
        let fft_size = self.stream.fft_size;
        let strength = self.store.get(0).clamp(0.0, 2.0);
        let floor = db_to_gain(-self.store.get(1).clamp(0.0, 60.0));
        let learn_frames = self.learn_frames;
        let attack = self.gain_attack;
        let release = self.gain_release;
        let profile = &mut self.profile;
        let gains = &mut self.gains;
        let stream = &mut self.stream;
        stream.process(slice, channels, mix, |frame, channel, spectrum| {
            let offset = channel * bins;
            let profile = &mut profile[offset..offset + bins];
            let gains = &mut gains[offset..offset + bins];
            let learning = frame < learn_frames;
            for bin in 0..bins {
                let magnitude = spectrum[bin].norm();
                let noise = profile[bin];
                let alpha = if learning {
                    0.2
                } else if magnitude < noise {
                    0.02
                } else {
                    0.000_5
                };
                profile[bin] = noise + (magnitude - noise) * alpha;

                let target = if learning || magnitude <= 1e-9 {
                    1.0
                } else {
                    let subtraction = (1.0 - strength * profile[bin] / magnitude).clamp(0.0, 1.0);
                    floor + (1.0 - floor) * subtraction
                };
                let coefficient = if target < gains[bin] { attack } else { release };
                gains[bin] = coefficient * gains[bin] + (1.0 - coefficient) * target;
                spectrum[bin] *= gains[bin];
                if bin > 0 && bin < bins - 1 {
                    spectrum[fft_size - bin] *= gains[bin];
                }
            }
        });
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.stream.reset();
        self.profile.fill(0.0);
        self.gains.fill(1.0);
        self.mix.snap();
    }

    fn latency_samples(&self) -> usize {
        self.stream.fft_size
    }
}

// ---------------------------------------------------------------------------
// Tuner
// ---------------------------------------------------------------------------

const TUNER_WINDOW: usize = 2_048;
const TUNER_MIN_HZ: f32 = 60.0;
const TUNER_MAX_HZ: f32 = 2_000.0;

/// Pass-through chromatic tuner.
///
/// A YIN detector runs over a 2048-sample mono mix every 2048 frames and
/// exposes the result through [`BuiltinEffect::tuner_note`]. Detection is
/// limited to roughly 60 Hz..2 kHz and requires the input to be above
/// `Sensitivity`. The audio itself is never modified.
struct TunerEffect {
    sample_rate: f32,
    channels: usize,
    window: Vec<f32>,
    write: usize,
    filled: usize,
    since_analyze: usize,
    difference: Vec<f32>,
    note: Option<(f32, &'static str, f32)>,
    store: ParamStore<2>,
}

impl TunerEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let mut effect = Self {
            sample_rate: sanitize_sample_rate(sample_rate),
            channels: channels.max(1),
            window: vec![0.0; TUNER_WINDOW],
            write: 0,
            filled: 0,
            since_analyze: 0,
            difference: Vec::new(),
            note: None,
            store: ParamStore::new(&TUNER_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn analyze(&mut self) {
        let size = TUNER_WINDOW;
        let max_lag = (self.sample_rate / TUNER_MIN_HZ).ceil() as usize;
        let max_lag = max_lag.min(size / 2).max(2);
        let min_lag = ((self.sample_rate / TUNER_MAX_HZ).floor() as usize).clamp(2, max_lag);
        if self.difference.len() <= max_lag {
            self.note = None;
            return;
        }

        let mut mean = 0.0f32;
        for index in 0..size {
            mean += self.window[(self.write + index) % size];
        }
        mean /= size as f32;
        let threshold = db_to_gain(self.store.get(1).clamp(-80.0, -20.0));
        let mut energy = 0.0f32;
        for index in 0..size {
            let value = self.window[(self.write + index) % size] - mean;
            energy += value * value;
        }
        if (energy / size as f32).sqrt() < threshold {
            self.note = None;
            return;
        }

        for lag in 1..=max_lag {
            let mut sum = 0.0f32;
            for index in 0..(size - lag) {
                let first = self.window[(self.write + index) % size] - mean;
                let second = self.window[(self.write + index + lag) % size] - mean;
                let difference = first - second;
                sum += difference * difference;
            }
            self.difference[lag] = sum;
        }

        let mut running = 0.0f32;
        let mut best = min_lag;
        let mut best_value = 1.0f32;
        for (lag, value) in self
            .difference
            .iter_mut()
            .enumerate()
            .take(max_lag + 1)
            .skip(1)
        {
            running += *value;
            *value = if running > 1e-12 {
                *value * lag as f32 / running
            } else {
                1.0
            };
        }
        for (lag, value) in self
            .difference
            .iter()
            .enumerate()
            .take(max_lag + 1)
            .skip(min_lag)
        {
            if *value < best_value {
                best_value = *value;
                best = lag;
            }
        }
        if best_value > 0.35 {
            self.note = None;
            return;
        }

        let mut refined = best as f32;
        if best > 1 && best < max_lag {
            let left = self.difference[best - 1];
            let center = self.difference[best];
            let right = self.difference[best + 1];
            let denominator = left - 2.0 * center + right;
            if denominator.abs() > 1e-9 {
                refined += 0.5 * (left - right) / denominator;
            }
        }
        let frequency = self.sample_rate / refined.max(1.0);
        if frequency.is_finite() && frequency > 0.0 {
            let reference = self.store.get(0);
            self.note = Some(note_for_frequency(frequency, reference));
        }
    }
}

impl BuiltinEffect for TunerEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        self.window.fill(0.0);
        self.write = 0;
        self.filled = 0;
        self.since_analyze = 0;
        self.note = None;
        let max_lag = (self.sample_rate / TUNER_MIN_HZ).ceil() as usize;
        self.difference = vec![0.0; max_lag.clamp(2, TUNER_WINDOW / 2) + 1];
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        let channels = self.channels;
        for frame in slice.chunks_exact(self.channels) {
            let mono = if channels == 1 {
                frame[0]
            } else {
                frame.iter().take(channels).sum::<f32>() / channels as f32
            };
            self.window[self.write] = mono;
            self.write = (self.write + 1) % TUNER_WINDOW;
            self.filled = (self.filled + 1).min(TUNER_WINDOW);
            self.since_analyze += 1;
            if self.filled >= TUNER_WINDOW && self.since_analyze >= TUNER_WINDOW {
                self.since_analyze = 0;
                self.analyze();
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.store.set(id, value, &TUNER_PARAMS);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.window.fill(0.0);
        self.write = 0;
        self.filled = 0;
        self.since_analyze = 0;
        self.note = None;
    }

    fn tuner_note(&self) -> Option<(f32, &'static str, f32)> {
        self.note
    }
}

// ---------------------------------------------------------------------------
// Spectral repair
// ---------------------------------------------------------------------------

const SPECTRAL_REPAIR_FFT: usize = 1_024;
const SPECTRAL_REPAIR_HOP: usize = 256;
const SPECTRAL_REPAIR_TIME_RADIUS: usize = 4;
const SPECTRAL_REPAIR_HISTORY: usize = SPECTRAL_REPAIR_TIME_RADIUS * 2 + 1;

/// Streaming spectral repair insert.
///
/// A continuous STFT (75 % overlap, Hann analysis and synthesis windows) looks
/// for time-frequency bins whose magnitude stands out from a median taken over
/// the current frame and the previous `2 * TIME_RADIUS` frames. Bins that
/// exceed `Threshold` above that median and are not negligible are replaced by
/// a linear prediction of the last clean frames at the same bin, which removes
/// clicks, pops and crackle while leaving sustained material untouched. The
/// state (input ring, hop phase, overlap-add accumulator and per-bin history)
/// survives across [`BuiltinEffect::process`] calls, so the output does not
/// depend on the host block size. The analysis/synthesis chain delays the
/// signal by one FFT frame, which is reported as latency.
struct SpectralRepairEffect {
    sample_rate: f32,
    channels: usize,
    stream: StftStream,
    bins: usize,
    magnitudes: Vec<f32>,
    last_clean: Vec<Complex32>,
    previous_clean: Vec<Complex32>,
    mix: Smoothed,
    store: ParamStore<2>,
}

impl SpectralRepairEffect {
    fn new(sample_rate: f32, channels: usize, max_block: usize) -> Self {
        let channels = channels.max(1);
        let bins = SPECTRAL_REPAIR_FFT / 2 + 1;
        let mut effect = Self {
            sample_rate: sanitize_sample_rate(sample_rate),
            channels,
            stream: StftStream::new(channels, SPECTRAL_REPAIR_FFT, SPECTRAL_REPAIR_HOP),
            bins,
            magnitudes: vec![0.0; channels * SPECTRAL_REPAIR_HISTORY * bins],
            last_clean: vec![Complex32::ZERO; channels * bins],
            previous_clean: vec![Complex32::ZERO; channels * bins],
            mix: Smoothed::new(1.0, 20.0, sample_rate),
            store: ParamStore::new(&SPECTRAL_REPAIR_PARAMS),
        };
        effect.prepare(sample_rate, channels, max_block);
        effect
    }
}

impl BuiltinEffect for SpectralRepairEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        self.bins = SPECTRAL_REPAIR_FFT / 2 + 1;
        self.stream = StftStream::new(self.channels, SPECTRAL_REPAIR_FFT, SPECTRAL_REPAIR_HOP);
        self.magnitudes = vec![0.0; self.channels * SPECTRAL_REPAIR_HISTORY * self.bins];
        self.last_clean = vec![Complex32::ZERO; self.channels * self.bins];
        self.previous_clean = vec![Complex32::ZERO; self.channels * self.bins];
        self.mix.set_time(20.0, self.sample_rate);
        self.mix.set_target(self.store.get(1));
        self.mix.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        let channels = self.channels;
        let bins = self.bins;
        let fft_size = self.stream.fft_size;
        let threshold = db_to_gain(self.store.get(0).clamp(3.0, 40.0));
        let mix = self.mix.next();
        let magnitudes = &mut self.magnitudes;
        let last_clean = &mut self.last_clean;
        let previous_clean = &mut self.previous_clean;
        let stream = &mut self.stream;
        stream.process(slice, channels, mix, |frame, channel, spectrum| {
            let base = channel * bins;
            let history_base =
                (channel * SPECTRAL_REPAIR_HISTORY + frame % SPECTRAL_REPAIR_HISTORY) * bins;
            for bin in 0..bins {
                magnitudes[history_base + bin] = spectrum[bin].norm();
            }
            let frames_seen = (frame + 1).min(SPECTRAL_REPAIR_HISTORY);
            let mut neighborhood = [0.0f32; SPECTRAL_REPAIR_HISTORY];
            for bin in 0..bins {
                let mut count = 0;
                for age in 0..frames_seen {
                    let slot = (frame + SPECTRAL_REPAIR_HISTORY - age) % SPECTRAL_REPAIR_HISTORY;
                    neighborhood[count] =
                        magnitudes[(channel * SPECTRAL_REPAIR_HISTORY + slot) * bins + bin];
                    count += 1;
                }
                let samples = &mut neighborhood[..count];
                samples.sort_unstable_by(f32::total_cmp);
                let median = samples[count / 2];
                let magnitude = spectrum[bin].norm();
                let index = base + bin;
                if magnitude > median * threshold && magnitude > 1e-4 {
                    let previous = previous_clean[index];
                    let last = last_clean[index];
                    let mut predicted = last + (last - previous);
                    let limit = last.norm() * 4.0 + 1e-6;
                    if !predicted.re.is_finite()
                        || !predicted.im.is_finite()
                        || predicted.norm() > limit
                    {
                        predicted = last;
                    }
                    spectrum[bin] = predicted;
                    if bin > 0 && bin < bins - 1 {
                        spectrum[fft_size - bin] = predicted.conj();
                    }
                    previous_clean[index] = last;
                    last_clean[index] = predicted;
                } else {
                    previous_clean[index] = last_clean[index];
                    last_clean[index] = spectrum[bin];
                }
            }
        });
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        if self.store.set(id, value, &SPECTRAL_REPAIR_PARAMS).is_some() && id == 1 {
            self.mix.set_target(self.store.get(1));
        }
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.stream.reset();
        self.magnitudes.fill(0.0);
        self.last_clean.fill(Complex32::ZERO);
        self.previous_clean.fill(Complex32::ZERO);
        self.mix.snap();
    }

    fn latency_samples(&self) -> usize {
        self.stream.fft_size
    }
}

// ---------------------------------------------------------------------------
// Amp simulator
// ---------------------------------------------------------------------------

/// Real-time guitar/bass amp simulator: input drive, `tanh` saturation, a
/// tone low-pass and a speaker-cabinet EQ (80 Hz high-pass, 4.5 kHz low-pass,
/// gentle 2.5 kHz presence peak). `Cabinet` blends the EQ in; `Output`
/// compensates the level. Symmetric saturation keeps the output DC-free.
struct AmpSimEffect {
    sample_rate: f32,
    channels: usize,
    pre_highpass: Vec<Biquad>,
    tone_filters: Vec<Biquad>,
    cabinet_highpass: Vec<Biquad>,
    cabinet_lowpass: Vec<Biquad>,
    cabinet_peak: Vec<Biquad>,
    drive: Smoothed,
    cabinet: Smoothed,
    output: Smoothed,
    store: ParamStore<4>,
}

impl AmpSimEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let store = ParamStore::new(&AMP_SIM_PARAMS);
        let mut effect = Self {
            sample_rate,
            channels: channels.max(1),
            pre_highpass: Vec::new(),
            tone_filters: Vec::new(),
            cabinet_highpass: Vec::new(),
            cabinet_lowpass: Vec::new(),
            cabinet_peak: Vec::new(),
            drive: Smoothed::new(db_to_gain(store.get(0)), 20.0, sample_rate),
            cabinet: Smoothed::new(store.get(2), 20.0, sample_rate),
            output: Smoothed::new(db_to_gain(store.get(3)), 20.0, sample_rate),
            store,
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn update_tone(&mut self) {
        let coefficients = BiquadCoefficients::new(
            FilterKind::LowPass,
            self.sample_rate,
            self.store.get(1),
            0.707,
            0.0,
        );
        for filter in &mut self.tone_filters {
            filter.set_coeffs(coefficients);
        }
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &AMP_SIM_PARAMS) else {
            return;
        };
        match id {
            0 => self.drive.set_target(db_to_gain(value)),
            1 => self.update_tone(),
            2 => self.cabinet.set_target(value),
            3 => self.output.set_target(db_to_gain(value)),
            _ => {}
        }
    }
}

impl BuiltinEffect for AmpSimEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        let count = self.channels;
        let pre = BiquadCoefficients::new(FilterKind::HighPass, self.sample_rate, 60.0, 0.707, 0.0);
        let cabinet_high =
            BiquadCoefficients::new(FilterKind::HighPass, self.sample_rate, 80.0, 0.707, 0.0);
        let cabinet_low =
            BiquadCoefficients::new(FilterKind::LowPass, self.sample_rate, 4_500.0, 0.707, 0.0);
        let cabinet_peak =
            BiquadCoefficients::new(FilterKind::Peak, self.sample_rate, 2_500.0, 1.0, 3.0);
        let tone = BiquadCoefficients::new(
            FilterKind::LowPass,
            self.sample_rate,
            self.store.get(1),
            0.707,
            0.0,
        );
        self.pre_highpass = (0..count).map(|_| Biquad::new(pre)).collect();
        self.tone_filters = (0..count).map(|_| Biquad::new(tone)).collect();
        self.cabinet_highpass = (0..count).map(|_| Biquad::new(cabinet_high)).collect();
        self.cabinet_lowpass = (0..count).map(|_| Biquad::new(cabinet_low)).collect();
        self.cabinet_peak = (0..count).map(|_| Biquad::new(cabinet_peak)).collect();
        self.drive.set_time(20.0, self.sample_rate);
        self.drive.set_target(db_to_gain(self.store.get(0)));
        self.drive.snap();
        self.cabinet.set_time(20.0, self.sample_rate);
        self.cabinet.set_target(self.store.get(2));
        self.cabinet.snap();
        self.output.set_time(20.0, self.sample_rate);
        self.output.set_target(db_to_gain(self.store.get(3)));
        self.output.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        if self.tone_filters.len() != self.channels {
            return Err("amp simulator is not prepared".to_owned());
        }
        for frame in slice.chunks_exact_mut(self.channels) {
            let drive = self.drive.next();
            let cabinet = self.cabinet.next();
            let output = self.output.next();
            for (channel, sample) in frame.iter_mut().enumerate() {
                let input = *sample;
                let highpassed = self.pre_highpass[channel].process(input);
                let shaped = (highpassed * drive).tanh();
                let toned = self.tone_filters[channel].process(shaped);
                let cabinet_signal = self.cabinet_highpass[channel].process(toned);
                let cabinet_signal = self.cabinet_lowpass[channel].process(cabinet_signal);
                let cabinet_signal = self.cabinet_peak[channel].process(cabinet_signal);
                let wet = toned * (1.0 - cabinet) + cabinet_signal * cabinet;
                *sample = (wet * output).clamp(-4.0, 4.0);
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        for filter in &mut self.pre_highpass {
            filter.reset();
        }
        for filter in &mut self.tone_filters {
            filter.reset();
        }
        for filter in &mut self.cabinet_highpass {
            filter.reset();
        }
        for filter in &mut self.cabinet_lowpass {
            filter.reset();
        }
        for filter in &mut self.cabinet_peak {
            filter.reset();
        }
        self.drive.snap();
        self.cabinet.snap();
        self.output.snap();
    }
}

// ---------------------------------------------------------------------------
// Formant shifter
// ---------------------------------------------------------------------------

const FORMANT_FFT: usize = 1_024;
const FORMANT_HOP: usize = 256;
const FORMANT_ENVELOPE_RADIUS: usize = 10;

/// Formant shifter built on a phase-preserving STFT.
///
/// The spectral envelope is estimated with a moving average (about 1 kHz wide)
/// and resampled along frequency according to `Semitones`; the per-bin ratio
/// between the shifted and original envelope is applied to the complex
/// spectrum. Harmonic partials therefore keep their original frequencies while
/// the formant peaks move, which is what distinguishes this from the granular
/// pitch shifter. `Mix` blends the reshaped spectrum with the dry signal, and
/// the analysis/synthesis latency is one FFT frame (reported).
struct FormantShifterEffect {
    sample_rate: f32,
    channels: usize,
    stream: StftStream,
    bins: usize,
    ratio: f32,
    magnitudes: Vec<f32>,
    envelope: Vec<f32>,
    mix: Smoothed,
    store: ParamStore<2>,
}

impl FormantShifterEffect {
    fn new(sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        let channels = channels.max(1);
        let bins = FORMANT_FFT / 2 + 1;
        let mut effect = Self {
            sample_rate: sanitize_sample_rate(sample_rate),
            channels,
            stream: StftStream::new(channels, FORMANT_FFT, FORMANT_HOP),
            bins,
            ratio: 1.0,
            magnitudes: vec![0.0; bins],
            envelope: vec![0.0; bins],
            mix: Smoothed::new(1.0, 20.0, sample_rate),
            store: ParamStore::new(&FORMANT_SHIFTER_PARAMS),
        };
        effect.prepare(sample_rate, channels, 0);
        effect
    }

    fn ratio_for(semitones: f32) -> f32 {
        2f32.powf(semitones / 12.0).clamp(0.25, 4.0)
    }

    fn apply_param(&mut self, id: u32, value: f32) {
        let Some(value) = self.store.set(id, value, &FORMANT_SHIFTER_PARAMS) else {
            return;
        };
        match id {
            0 => self.ratio = Self::ratio_for(value),
            1 => self.mix.set_target(value),
            _ => {}
        }
    }
}

impl BuiltinEffect for FormantShifterEffect {
    fn prepare(&mut self, sample_rate: f32, channels: usize, _max_block: usize) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.channels = channels.max(1);
        self.stream = StftStream::new(self.channels, FORMANT_FFT, FORMANT_HOP);
        self.bins = FORMANT_FFT / 2 + 1;
        self.magnitudes = vec![0.0; self.bins];
        self.envelope = vec![0.0; self.bins];
        self.ratio = Self::ratio_for(self.store.get(0));
        self.mix.set_time(20.0, self.sample_rate);
        self.mix.set_target(self.store.get(1));
        self.mix.snap();
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        let mix = self.mix.next();
        let channels = self.channels;
        let bins = self.bins;
        let fft_size = self.stream.fft_size;
        let ratio = self.ratio;
        let magnitudes = &mut self.magnitudes;
        let envelope = &mut self.envelope;
        let stream = &mut self.stream;
        stream.process(slice, channels, mix, |_frame, _channel, spectrum| {
            for (bin, magnitude) in magnitudes.iter_mut().enumerate() {
                *magnitude = spectrum[bin].norm();
            }
            for (bin, target) in envelope.iter_mut().enumerate() {
                let first = bin.saturating_sub(FORMANT_ENVELOPE_RADIUS);
                let last = (bin + FORMANT_ENVELOPE_RADIUS).min(bins - 1);
                let sum: f32 = magnitudes[first..=last].iter().sum();
                *target = sum / (last - first + 1) as f32;
            }
            for bin in 1..bins - 1 {
                let shifted = interpolate_clamped(envelope, bin as f32 / ratio);
                let original = envelope[bin];
                let gain = if original > 1e-9 {
                    (shifted / original).clamp(0.05, 20.0)
                } else {
                    1.0
                };
                spectrum[bin] *= gain;
                spectrum[fft_size - bin] *= gain;
            }
        });
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.apply_param(id, value);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {
        self.stream.reset();
        self.magnitudes.fill(0.0);
        self.envelope.fill(0.0);
        self.mix.snap();
    }

    fn latency_samples(&self) -> usize {
        self.stream.fft_size
    }
}

// ---------------------------------------------------------------------------
// De-click / de-crackle
// ---------------------------------------------------------------------------

/// Block-based de-click / de-crackle.
///
/// Each channel is scanned with a backward linear predictor (the last two
/// clean samples). Samples whose prediction error exceeds `Threshold` start a
/// repair run; the run grows while following samples stay far from the
/// extrapolated clean trajectory, up to `Max Length`. The run is replaced by a
/// straight line between the last clean and first clean sample. The detector
/// runs inside one [`BuiltinEffect::process`] call, so the first two and last
/// sample of a block are never edited and a click straddling a block boundary
/// is only repaired on the side that is visible. This is a deliberate
/// block-based trade-off; no latency is reported.
struct DeClickEffect {
    channels: usize,
    store: ParamStore<3>,
}

impl DeClickEffect {
    fn new(_sample_rate: f32, channels: usize, _max_block: usize) -> Self {
        Self {
            channels: channels.max(1),
            store: ParamStore::new(&DE_CLICK_PARAMS),
        }
    }
}

impl BuiltinEffect for DeClickEffect {
    fn prepare(&mut self, _sample_rate: f32, channels: usize, _max_block: usize) {
        self.channels = channels.max(1);
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let slice = validated_slice(buffer, frames, self.channels)?;
        let channels = self.channels;
        let threshold = self.store.get(0).clamp(0.01, 1.0);
        let max_length = self.store.get(1).round().clamp(1.0, 32.0) as usize;
        let mix = self.store.get(2).clamp(0.0, 1.0);
        if frames < 3 {
            return Ok(());
        }

        for channel in 0..channels {
            let mut index = 2usize;
            while index + 1 < frames {
                let previous = slice[(index - 1) * channels + channel];
                let previous_two = slice[(index - 2) * channels + channel];
                let current = slice[index * channels + channel];
                let slope = previous - previous_two;
                let expected = previous + slope;
                if (current - expected).abs() <= threshold {
                    index += 1;
                    continue;
                }

                let start = index;
                let mut end = index;
                let anchor = previous;
                while end + 1 < frames && end - start + 1 < max_length {
                    let predicted = anchor + slope * (end - start + 2) as f32;
                    let candidate = slice[(end + 1) * channels + channel];
                    if (candidate - predicted).abs() > threshold {
                        end += 1;
                    } else {
                        break;
                    }
                }

                let left = slice[(start - 1) * channels + channel];
                let right = slice[(end + 1) * channels + channel];
                let span = (end - start + 2) as f32;
                for position in start..=end {
                    let fraction = (position - (start - 1)) as f32 / span;
                    let repaired = left + (right - left) * fraction;
                    let sample = position * channels + channel;
                    slice[sample] = slice[sample] * (1.0 - mix) + repaired * mix;
                }
                index = end + 2;
            }
        }
        Ok(())
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.store.set(id, value, &DE_CLICK_PARAMS);
    }

    fn param(&self, id: u32) -> f32 {
        self.store.get(id)
    }

    fn reset(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_RATE: f32 = 48_000.0;

    fn sine(frequency: f32, amplitude: f32, frames: usize) -> Vec<f32> {
        (0..frames)
            .map(|index| amplitude * (TAU * frequency * index as f32 / SAMPLE_RATE).sin())
            .collect()
    }

    fn stereo(samples: &[f32]) -> Vec<f32> {
        let mut interleaved = Vec::with_capacity(samples.len() * 2);
        for sample in samples {
            interleaved.push(*sample);
            interleaved.push(*sample);
        }
        interleaved
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len().max(1) as f32)
            .sqrt()
    }

    fn peak(samples: &[f32]) -> f32 {
        samples
            .iter()
            .fold(0.0, |acc, sample| acc.max(sample.abs()))
    }

    fn assert_finite(samples: &[f32]) {
        assert!(samples.iter().all(|sample| sample.is_finite()));
    }

    fn make(id: &str) -> Box<dyn BuiltinEffect> {
        create(id, SAMPLE_RATE, 2, 2048).expect("effect should exist")
    }

    #[test]
    fn catalogue_is_consistent() {
        assert_eq!(catalog().len(), 26);
        for effect in catalog() {
            assert_eq!(descriptor(effect.id).map(|entry| entry.id), Some(effect.id));
            assert!(!effect.params.is_empty());
            for (index, param) in effect.params.iter().enumerate() {
                assert_eq!(param.id, index as u32);
                assert!(param.min <= param.default);
                assert!(param.default <= param.max);
            }
        }
        assert!(create("does-not-exist", SAMPLE_RATE, 2, 2048).is_none());
        assert!(descriptor("does-not-exist").is_none());
        for id in [
            "de_esser",
            "stereo_imager",
            "tremolo",
            "bitcrusher",
            "pitch_shifter",
            "time_stretch",
            "noise_reduction",
            "tuner",
        ] {
            assert_eq!(descriptor(id).unwrap().priority, EffectPriority::P1);
        }
        for id in ["spectral_repair", "amp_sim", "formant_shifter", "de_click"] {
            assert_eq!(descriptor(id).unwrap().priority, EffectPriority::P2);
        }
    }

    #[test]
    fn all_effects_process_finite_audio() {
        for descriptor in catalog() {
            let mut effect = create(descriptor.id, SAMPLE_RATE, 2, 2048)
                .expect("catalogue entry should be creatable");
            let mut samples = stereo(&sine(440.0, 0.5, 2048));
            for _ in 0..8 {
                effect
                    .process(&mut samples, 2048)
                    .expect("processing should succeed");
                assert_finite(&samples);
            }
        }
    }

    #[test]
    fn declared_latencies_are_stable() {
        for descriptor in catalog() {
            let effect = create(descriptor.id, SAMPLE_RATE, 2, 2048).unwrap();
            assert!(effect.latency_samples() < 48_000, "{}", descriptor.id);
        }
        for id in [
            "pitch_shifter",
            "time_stretch",
            "noise_reduction",
            "formant_shifter",
        ] {
            let effect = create(id, SAMPLE_RATE, 2, 2048).unwrap();
            assert!(effect.latency_samples() > 0, "{id} should report latency");
        }
        for id in [
            "gain",
            "tuner",
            "de_click",
            "amp_sim",
            "bitcrusher",
            "stereo_imager",
        ] {
            let effect = create(id, SAMPLE_RATE, 2, 2048).unwrap();
            assert_eq!(effect.latency_samples(), 0, "{id}");
        }
    }

    #[test]
    fn all_effects_handle_mono_and_silence() {
        for descriptor in catalog() {
            let mut effect = create(descriptor.id, SAMPLE_RATE, 1, 2048)
                .expect("catalogue entry should be creatable");
            let mut samples = vec![0.0; 2048];
            effect
                .process(&mut samples, 2048)
                .expect("silence should process");
            assert!(samples.iter().all(|sample| *sample == 0.0));

            let mut samples = sine(440.0, 0.25, 2048);
            effect
                .process(&mut samples, 2048)
                .expect("mono should process");
            assert_finite(&samples);
        }
    }

    #[test]
    fn rejects_short_buffers() {
        let mut effect = make("gain");
        let mut buffer = vec![0.0; 10];
        assert!(effect.process(&mut buffer, 16).is_err());
    }

    #[test]
    fn parameter_helpers_clamp_and_report() {
        let mut effect = make("gain");
        assert_eq!(effect.param(0), 0.0);
        effect.set_param(0, 100.0);
        assert_eq!(effect.param(0), 24.0);
        effect.set_param(0, -100.0);
        assert_eq!(effect.param(0), -60.0);
        effect.set_param(99, 1.0);
        assert_eq!(effect.param(99), 0.0);
        effect.set_param(0, f32::NAN);
        assert_eq!(effect.param(0), -60.0);
        effect.set_param(0, 6.0);
        assert!((effect.param(0) - 6.0).abs() < 1e-6);
    }

    #[test]
    fn eq_flat_is_transparent_and_boost_changes_level() {
        let mut effect = make("parametric_eq");
        let mut buffer = stereo(&sine(1_000.0, 0.25, 4096));
        let original = rms(&buffer);
        effect.process(&mut buffer, 4096).unwrap();
        assert!((rms(&buffer) - original).abs() < 1e-4);

        effect.set_param(3, 12.0);
        let mut boosted = stereo(&sine(1_000.0, 0.25, 8192));
        effect.process(&mut boosted, 8192).unwrap();
        assert!(rms(&boosted[2_000..]) > original * 1.5);
    }

    #[test]
    fn compressor_reduces_loud_signal() {
        let mut effect = make("compressor");
        effect.set_param(0, -24.0);
        effect.set_param(1, 8.0);
        let mut buffer = stereo(&sine(440.0, 1.0, 48_000));
        effect.process(&mut buffer, 48_000).unwrap();
        assert!(peak(&buffer[24_000..]) < 0.7);
    }

    #[test]
    fn limiter_respects_ceiling() {
        let mut effect = make("limiter");
        effect.set_param(0, -6.0);
        let mut buffer = stereo(&sine(440.0, 1.0, 24_000));
        effect.process(&mut buffer, 24_000).unwrap();
        assert!(peak(&buffer) <= db_to_gain(-6.0) + 1e-4);
    }

    #[test]
    fn gate_closes_quiet_signal() {
        let mut effect = make("noise_gate");
        effect.set_param(0, -30.0);
        effect.set_param(1, 1.0);
        effect.set_param(2, 10.0);
        let mut buffer = stereo(&sine(440.0, 0.001, 24_000));
        effect.process(&mut buffer, 24_000).unwrap();
        assert!(peak(&buffer[12_000..]) < 1e-4);
    }

    #[test]
    fn reverb_produces_tail_and_handles_silence() {
        let mut effect = make("reverb");
        effect.set_param(5, 1.0);
        effect.set_param(3, 0.0);
        let mut impulse = vec![0.0; 4096];
        impulse[0] = 0.5;
        impulse[1] = 0.5;
        effect.process(&mut impulse, 2048).unwrap();
        assert_finite(&impulse);
        assert!(peak(&impulse) > 0.0);

        let mut silence = vec![0.0; 4096];
        for _ in 0..8 {
            effect.process(&mut silence, 2048).unwrap();
        }
        assert_finite(&silence);
        assert!(peak(&silence) > 1e-5, "reverb should have a tail");
    }

    #[test]
    fn delay_produces_tail_at_requested_time() {
        let mut effect = make("delay");
        effect.set_param(0, 20.0);
        effect.set_param(1, 0.0);
        effect.set_param(3, 20_000.0);
        effect.set_param(4, 1.0);
        // Let the time/mix smoothers settle before injecting the impulse.
        let mut warmup = vec![0.0; 2_048];
        for _ in 0..24 {
            effect.process(&mut warmup, 1_024).unwrap();
        }

        let mut first = vec![0.0; 2048];
        first[0] = 1.0;
        first[1] = 1.0;
        effect.process(&mut first, 512).unwrap();
        assert!(peak(&first[..1_024]) < 1e-4);

        let mut second = vec![0.0; 2048];
        effect.process(&mut second, 1024).unwrap();
        assert!(peak(&second) > 0.3, "delay tail was {}", peak(&second));
    }

    #[test]
    fn saturation_and_distortion_change_signal() {
        for id in ["saturation", "distortion"] {
            let mut effect = make(id);
            let mut samples = stereo(&sine(220.0, 0.5, 8192));
            let before = samples.clone();
            effect.process(&mut samples, 4096).unwrap();
            assert_finite(&samples);
            assert!(peak(&samples) > 0.4);
            assert!(
                samples
                    .iter()
                    .zip(before.iter())
                    .any(|(a, b)| (a - b).abs() > 1e-3),
                "{id} should alter the signal"
            );
        }
    }

    #[test]
    fn modulation_effects_produce_wet_signal() {
        for id in ["chorus", "flanger", "phaser"] {
            let mut effect = make(id);
            let mut samples = stereo(&sine(440.0, 0.25, 24_000));
            effect.process(&mut samples, 12_000).unwrap();
            assert_finite(&samples);
            assert!(peak(&samples) > 0.01, "{id} produced no output");
        }
    }

    #[test]
    fn gain_applies_db_change() {
        let mut effect = make("gain");
        effect.set_param(0, 6.0);
        let mut samples = stereo(&sine(440.0, 0.1, 24_000));
        effect.process(&mut samples, 12_000).unwrap();
        let expected = 0.1 * db_to_gain(6.0);
        let actual = peak(&samples[12_000..]);
        assert!((actual - expected).abs() < 0.005);
    }

    #[test]
    fn spectrum_is_a_pass_through_analyzer() {
        let mut effect = make("spectrum");
        let original = stereo(&sine(1_000.0, 0.5, 2048));
        let mut samples = original.clone();
        effect.process(&mut samples, 2048).unwrap();
        assert_eq!(samples, original);
        let spectrum = effect.spectrum().expect("spectrum should be available");
        assert_eq!(spectrum.len(), SPECTRUM_FFT_SIZE / 2 + 1);
        assert!(spectrum.iter().all(|value| value.is_finite()));
        assert!(spectrum.iter().any(|value| *value > 0.01));
    }

    #[test]
    fn meter_reports_peak_rms_and_lufs_without_changing_audio() {
        let mut effect = make("meter");
        let original = stereo(&sine(1_000.0, 0.5, 48_000));
        let mut samples = original.clone();
        effect.process(&mut samples, 48_000).unwrap();
        assert_eq!(samples, original);

        let (left, right) = effect.peak_db().expect("peak should be available");
        assert!((left + 6.02).abs() < 0.2, "left peak was {left}");
        assert!((right + 6.02).abs() < 0.2, "right peak was {right}");
        let (rms_left, rms_right) = effect.rms_db().expect("rms should be available");
        assert!((rms_left + 9.03).abs() < 0.3, "left rms was {rms_left}");
        assert!((rms_right + 9.03).abs() < 0.3, "right rms was {rms_right}");
        let lufs = effect.lufs().expect("lufs should be available");
        assert!(lufs.is_finite());
        assert!(lufs > -30.0);
    }

    #[test]
    fn meter_silence_reports_floor() {
        let mut effect = make("meter");
        let mut samples = vec![0.0; 4096];
        effect.process(&mut samples, 2048).unwrap();
        let (left, right) = effect.peak_db().unwrap();
        assert!(left <= -119.0);
        assert!(right <= -119.0);
        let (rms_left, rms_right) = effect.rms_db().unwrap();
        assert!(rms_left <= -119.0);
        assert!(rms_right <= -119.0);
        assert!(effect.lufs().unwrap() <= -119.0);
    }

    #[test]
    fn prepare_and_reset_are_reusable() {
        let mut effect = make("delay");
        let mut samples = stereo(&sine(440.0, 0.5, 1024));
        effect.process(&mut samples, 512).unwrap();
        effect.reset();
        effect.prepare(44_100.0, 1, 512);
        let mut mono = sine(440.0, 0.5, 1024);
        effect.process(&mut mono, 1024).unwrap();
        assert_finite(&mono);
    }

    #[test]
    fn processes_blocks_up_to_2048_at_48k() {
        for descriptor in catalog() {
            let mut effect = create(descriptor.id, SAMPLE_RATE, 2, 2048).unwrap();
            let mut samples = stereo(&sine(997.0, 0.3, 2048));
            for _ in 0..4 {
                effect.process(&mut samples, 2048).unwrap();
            }
            assert_finite(&samples);
        }
    }

    #[test]
    fn create_sanitizes_invalid_format_and_effects_can_reprepare() {
        for descriptor in catalog() {
            let mut effect = create(descriptor.id, 0.0, 0, 0).unwrap();
            let mut mono = sine(440.0, 0.25, 1024);
            effect.process(&mut mono, 1024).unwrap();
            assert_finite(&mono);

            effect.prepare(44_100.0, 1, 512);
            let mut mono = sine(440.0, 0.25, 512);
            effect.process(&mut mono, 512).unwrap();
            assert_finite(&mono);

            effect.prepare(96_000.0, 2, 2048);
            let mut stereo_buffer = stereo(&sine(440.0, 0.25, 2048));
            effect.process(&mut stereo_buffer, 2048).unwrap();
            assert_finite(&stereo_buffer);
        }
    }

    #[test]
    fn param_descriptors_cover_expected_ids() {
        let expectations: [(&str, usize); 26] = [
            ("parametric_eq", 9),
            ("compressor", 6),
            ("limiter", 2),
            ("noise_gate", 3),
            ("reverb", 6),
            ("delay", 5),
            ("saturation", 4),
            ("distortion", 4),
            ("chorus", 5),
            ("flanger", 4),
            ("phaser", 5),
            ("gain", 1),
            ("spectrum", 1),
            ("meter", 2),
            ("de_esser", 6),
            ("stereo_imager", 4),
            ("tremolo", 5),
            ("bitcrusher", 3),
            ("pitch_shifter", 2),
            ("time_stretch", 2),
            ("noise_reduction", 4),
            ("tuner", 2),
            ("spectral_repair", 2),
            ("amp_sim", 4),
            ("formant_shifter", 2),
            ("de_click", 3),
        ];
        for (id, count) in expectations {
            let effect = descriptor(id).expect("descriptor should exist");
            assert_eq!(effect.params.len(), count, "{id}");
        }
    }

    #[test]
    fn all_parameter_extremes_are_safe() {
        for descriptor in catalog() {
            let mut effect = create(descriptor.id, SAMPLE_RATE, 2, 2048).unwrap();
            for param in descriptor.params {
                effect.set_param(param.id, param.min);
                let mut samples = stereo(&sine(440.0, 0.3, 2048));
                effect.process(&mut samples, 2048).unwrap();
                assert_finite(&samples);

                effect.set_param(param.id, param.max);
                let mut samples = stereo(&sine(440.0, 0.3, 2048));
                effect.process(&mut samples, 2048).unwrap();
                assert_finite(&samples);

                effect.set_param(param.id, param.default);
            }
            effect.reset();
        }
    }

    // ------------------------------------------------------------------
    // P1 / P2 tests
    // ------------------------------------------------------------------

    const NEW_EFFECTS: [&str; 12] = [
        "de_esser",
        "stereo_imager",
        "tremolo",
        "bitcrusher",
        "pitch_shifter",
        "time_stretch",
        "noise_reduction",
        "tuner",
        "spectral_repair",
        "amp_sim",
        "formant_shifter",
        "de_click",
    ];

    fn seeded_noise(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((*seed >> 8) as f32 / 8_388_608.0) - 1.0
    }

    fn side_rms(samples: &[f32]) -> f32 {
        if samples.len() < 2 {
            return 0.0;
        }
        let mut sum = 0.0f32;
        let mut frames = 0usize;
        for frame in samples.as_chunks::<2>().0 {
            let side = (frame[0] - frame[1]) * 0.5;
            sum += side * side;
            frames += 1;
        }
        (sum / frames.max(1) as f32).sqrt()
    }

    fn windowed_channel_rms(samples: &[f32], start_frame: usize, frames: usize) -> (f32, f32) {
        let mut left = 0.0f32;
        let mut right = 0.0f32;
        for frame in 0..frames {
            let index = (start_frame + frame) * 2;
            if index + 1 >= samples.len() {
                break;
            }
            left += samples[index] * samples[index];
            right += samples[index + 1] * samples[index + 1];
        }
        let divisor = frames.max(1) as f32;
        ((left / divisor).sqrt(), (right / divisor).sqrt())
    }

    fn crossing_frequency(samples: &[f32], sample_rate: f32) -> f32 {
        let mut first = None;
        let mut last = 0usize;
        let mut count = 0usize;
        for index in 1..samples.len() {
            if samples[index - 1] <= 0.0 && samples[index] > 0.0 {
                if first.is_none() {
                    first = Some(index);
                }
                last = index;
                count += 1;
            }
        }
        match first {
            Some(first) if count > 1 && last > first => {
                (count - 1) as f32 * sample_rate / (last - first) as f32
            }
            _ => 0.0,
        }
    }

    fn energy_centroid(samples: &[f32]) -> f32 {
        let mut weighted = 0.0f32;
        let mut total = 0.0f32;
        for (index, sample) in samples.iter().enumerate() {
            let energy = sample * sample;
            weighted += index as f32 * energy;
            total += energy;
        }
        if total > 1e-12 { weighted / total } else { 0.0 }
    }

    #[test]
    fn new_effects_are_safe_for_extremes_silence_and_nan() {
        for id in NEW_EFFECTS {
            let descriptor = descriptor(id).expect("descriptor should exist");
            let mut effect = create(id, SAMPLE_RATE, 2, 2048).unwrap();
            let mut samples = stereo(&sine(440.0, 0.3, 2048));
            for _ in 0..4 {
                effect.process(&mut samples, 2048).unwrap();
                assert_finite(&samples);
            }

            for param in descriptor.params {
                effect.set_param(param.id, param.min);
                let mut samples = stereo(&sine(997.0, 0.4, 2048));
                effect.process(&mut samples, 2048).unwrap();
                assert_finite(&samples);

                effect.set_param(param.id, param.max);
                let mut samples = stereo(&sine(997.0, 0.4, 2048));
                effect.process(&mut samples, 2048).unwrap();
                assert_finite(&samples);

                let before = effect.param(param.id);
                effect.set_param(param.id, f32::NAN);
                assert_eq!(effect.param(param.id), before, "{id} param {}", param.id);
                effect.set_param(param.id, param.default);
            }
            effect.reset();

            let mut mono = create(id, SAMPLE_RATE, 1, 2048).unwrap();
            let mut silence = vec![0.0; 2048];
            mono.process(&mut silence, 2048).unwrap();
            assert!(
                silence.iter().all(|sample| *sample == 0.0),
                "{id} should keep silence silent"
            );
            let mut mono_sine = sine(440.0, 0.25, 2048);
            mono.process(&mut mono_sine, 2048).unwrap();
            assert_finite(&mono_sine);
        }
    }

    #[test]
    fn de_esser_attenuates_sibilance_but_not_low_tones() {
        let mut high = make("de_esser");
        for (id, value) in [
            (0, -40.0),
            (1, 5_000.0),
            (2, 10.0),
            (3, 1.0),
            (4, 50.0),
            (5, 1.0),
        ] {
            high.set_param(id, value);
        }
        let mut sibilant = stereo(&sine(7_000.0, 0.5, 48_000));
        let before = rms(&sibilant);
        high.process(&mut sibilant, 48_000).unwrap();
        let after = rms(&sibilant[48_000..]);
        assert!(
            after < before * 0.35,
            "de-esser should attenuate highs: {before} -> {after}"
        );

        let mut low = make("de_esser");
        for (id, value) in [
            (0, -40.0),
            (1, 5_000.0),
            (2, 10.0),
            (3, 1.0),
            (4, 50.0),
            (5, 1.0),
        ] {
            low.set_param(id, value);
        }
        let mut tone = stereo(&sine(300.0, 0.5, 48_000));
        let before = rms(&tone);
        low.process(&mut tone, 48_000).unwrap();
        let after = rms(&tone[48_000..]);
        assert!(
            after > before * 0.9,
            "low tones should pass: {before} -> {after}"
        );
    }

    #[test]
    fn stereo_imager_changes_width_and_monos_bass() {
        let mut wide = make("stereo_imager");
        wide.set_param(0, 2.0);
        wide.set_param(1, 0.0);
        wide.set_param(3, 1.0);
        let mut buffer = stereo(&sine(440.0, 0.25, 8_192));
        for frame in buffer.as_chunks_mut::<2>().0 {
            frame[1] = -frame[0];
        }
        let mut warmup = stereo(&sine(440.0, 0.25, 16_384));
        wide.process(&mut warmup, 16_384).unwrap();
        let before = side_rms(&buffer);
        wide.process(&mut buffer, 8_192).unwrap();
        let after = side_rms(&buffer);
        assert!(
            (after / before - 2.0).abs() < 0.1,
            "width 2 should double side content: {before} -> {after}"
        );

        let mut mono = make("stereo_imager");
        mono.set_param(0, 0.0);
        let mut buffer = stereo(&sine(440.0, 0.25, 8_192));
        for frame in buffer.as_chunks_mut::<2>().0 {
            frame[1] = -frame[0];
        }
        let mut warmup = stereo(&sine(440.0, 0.25, 16_384));
        mono.process(&mut warmup, 16_384).unwrap();
        mono.process(&mut buffer, 8_192).unwrap();
        assert!(peak(&buffer) < 1e-5, "width 0 should collapse the side");

        let build_side = |frequency: f32, frames: usize| {
            let mut buffer = stereo(&sine(frequency, 0.25, frames));
            for frame in buffer.as_chunks_mut::<2>().0 {
                frame[1] = -frame[0];
            }
            buffer
        };

        let mut low = make("stereo_imager");
        low.set_param(1, 1.0);
        low.set_param(2, 150.0);
        let mut bass = build_side(80.0, 24_000);
        let before = side_rms(&bass);
        low.process(&mut bass, 24_000).unwrap();
        let after = side_rms(&bass[24_000..]);
        assert!(
            after < before * 0.3,
            "mono bass should remove low side: {before} -> {after}"
        );

        let mut high = make("stereo_imager");
        high.set_param(1, 1.0);
        high.set_param(2, 150.0);
        let mut treble = build_side(6_000.0, 24_000);
        let before = side_rms(&treble);
        high.process(&mut treble, 24_000).unwrap();
        let after = side_rms(&treble[24_000..]);
        assert!(
            after > before * 0.9,
            "mono bass should keep high side: {before} -> {after}"
        );

        let mut mono_effect = create("stereo_imager", SAMPLE_RATE, 1, 1024).unwrap();
        let mut mono_signal = sine(440.0, 0.25, 1_024);
        let original = mono_signal.clone();
        mono_effect.process(&mut mono_signal, 1_024).unwrap();
        assert_eq!(mono_signal, original);
    }

    #[test]
    fn tremolo_modulates_and_auto_pans() {
        let mut tremolo = create("tremolo", SAMPLE_RATE, 1, 2048).unwrap();
        tremolo.set_param(0, 5.0);
        tremolo.set_param(1, 1.0);
        tremolo.set_param(2, 0.0);
        tremolo.set_param(4, 1.0);
        let mut sample = sine(440.0, 0.3, 48_000);
        tremolo.process(&mut sample, 48_000).unwrap();
        let mut minimum = f32::MAX;
        let mut maximum = 0.0f32;
        let mut start = 4_800;
        while start + 1_024 <= sample.len() {
            let level = rms(&sample[start..start + 1_024]);
            minimum = minimum.min(level);
            maximum = maximum.max(level);
            start += 1_024;
        }
        assert!(
            maximum > 0.1 && maximum > minimum * 4.0,
            "tremolo should modulate: min {minimum}, max {maximum}"
        );

        let mut pan = make("tremolo");
        pan.set_param(0, 5.0);
        pan.set_param(1, 1.0);
        pan.set_param(2, 1.0);
        pan.set_param(4, 1.0);
        let mut buffer = stereo(&sine(440.0, 0.3, 48_000));
        pan.process(&mut buffer, 48_000).unwrap();
        let mut min_total = f32::MAX;
        let mut max_total = 0.0f32;
        let mut max_ratio = 0.0f32;
        let mut start = 4_800;
        while start + 2_048 <= 48_000 {
            let (left, right) = windowed_channel_rms(&buffer, start, 2_048);
            let total = (left * left + right * right).sqrt();
            min_total = min_total.min(total);
            max_total = max_total.max(total);
            if right > 1e-6 {
                max_ratio = max_ratio.max(left / right);
            }
            start += 2_048;
        }
        assert!(max_ratio > 3.0, "auto-pan should sweep: ratio {max_ratio}");
        assert!(
            max_total < min_total * 2.5,
            "equal-power pan should keep energy: {min_total} .. {max_total}"
        );
    }

    #[test]
    fn bitcrusher_quantizes_and_holds_samples() {
        let mut crushed = create("bitcrusher", SAMPLE_RATE, 1, 2048).unwrap();
        crushed.set_param(0, 2.0);
        crushed.set_param(1, 1.0);
        crushed.set_param(2, 1.0);
        let mut sample = sine(440.0, 1.0, 4_096);
        crushed.process(&mut sample, 4_096).unwrap();
        for value in &sample {
            let quantized = (value * 2.0).round() / 2.0;
            assert!(
                (value - quantized).abs() < 1e-5,
                "value {value} should be quantized to half steps"
            );
            assert!(value.abs() <= 1.0 + 1e-6);
        }

        let mut held = create("bitcrusher", SAMPLE_RATE, 1, 2048).unwrap();
        held.set_param(0, 16.0);
        held.set_param(1, 8.0);
        held.set_param(2, 1.0);
        let mut sample = sine(997.0, 0.5, 4_096);
        held.process(&mut sample, 4_096).unwrap();
        let group = &sample[64..72];
        assert!(
            group.iter().all(|value| (*value - group[0]).abs() < 1e-6),
            "downsampled samples should be held: {group:?}"
        );
        assert!(
            (sample[72] - sample[64]).abs() > 1e-6,
            "the next sample period should change"
        );
    }

    #[test]
    fn pitch_shifter_reports_latency_and_shifts_octave() {
        let mut unison = create("pitch_shifter", SAMPLE_RATE, 1, 2048).unwrap();
        unison.set_param(0, 0.0);
        unison.set_param(1, 1.0);
        let latency = unison.latency_samples();
        assert!(latency > 0);
        let input = sine(440.0, 0.3, 8_192);
        let mut buffer = input.clone();
        unison.process(&mut buffer, 8_192).unwrap();
        for index in latency..8_192 {
            assert!(
                (buffer[index] - input[index - latency]).abs() < 1e-3,
                "unison shift should be a pure delay at {index}"
            );
        }

        let mut octave = create("pitch_shifter", SAMPLE_RATE, 1, 2048).unwrap();
        octave.set_param(0, 12.0);
        octave.set_param(1, 1.0);
        let mut buffer = sine(440.0, 0.3, 48_000);
        octave.process(&mut buffer, 48_000).unwrap();
        let frequency = crossing_frequency(&buffer[latency + 9_600..], SAMPLE_RATE);
        assert!(
            (frequency - 880.0).abs() < 44.0,
            "octave shift should reach 880 Hz, got {frequency}"
        );
    }

    #[test]
    fn time_stretch_has_declared_latency_and_moves_events() {
        let mut unison = create("time_stretch", SAMPLE_RATE, 1, 8_192).unwrap();
        unison.set_param(0, 1.0);
        let latency = unison.latency_samples();
        assert!(latency > 0);
        let input = sine(440.0, 0.3, 8_192);
        let mut buffer = input.clone();
        unison.process(&mut buffer, 8_192).unwrap();
        assert!(peak(&buffer[..latency]) < 1e-5);
        for index in latency..8_192 {
            assert!(
                (buffer[index] - input[index - latency]).abs() < 1e-3,
                "ratio 1 should be transparent at {index}"
            );
        }

        let build = |ratio: f32| {
            let mut effect = create("time_stretch", SAMPLE_RATE, 1, 32_768).unwrap();
            effect.set_param(0, ratio);
            let mut buffer = vec![0.0f32; 24_000];
            let burst = sine(1_000.0, 0.5, 600);
            buffer[6_000..6_600].copy_from_slice(&burst);
            effect.process(&mut buffer, 24_000).unwrap();
            energy_centroid(&buffer)
        };
        let slow = build(2.0);
        let normal = build(1.0);
        let fast = build(0.5);
        assert!(
            slow > normal + 1_000.0,
            "stretching should move the event later: {fast} {normal} {slow}"
        );
        assert!(
            fast < normal - 1_000.0,
            "compressing should move the event earlier: {fast} {normal} {slow}"
        );
    }

    #[test]
    fn noise_reduction_attenuates_learned_noise() {
        let mut effect = create("noise_reduction", SAMPLE_RATE, 2, 1_024).unwrap();
        effect.set_param(0, 2.0);
        effect.set_param(1, 40.0);
        effect.set_param(2, 250.0);
        effect.set_param(3, 1.0);
        let mut seed = 11u32;
        let mut frames = Vec::with_capacity(96_000);
        for _ in 0..96_000 {
            let value = seeded_noise(&mut seed) * 0.15;
            frames.push(value);
        }
        let mut buffer = stereo(&frames);
        let before = rms(&buffer[48_000..86_000]);
        let mut offset = 0usize;
        while offset < 48_000 {
            let block = (48_000 - offset).min(1_024);
            let start = offset * 2;
            let end = start + block * 2;
            effect.process(&mut buffer[start..end], block).unwrap();
            offset += block;
        }
        let after = rms(&buffer[48_000..86_000]);
        assert_finite(&buffer);
        assert!(
            after < before * 0.6,
            "noise reduction should lower learned noise: {before} -> {after}"
        );
    }

    #[test]
    fn tuner_reports_note_while_passing_audio() {
        let mut effect = make("tuner");
        let input = stereo(&sine(440.0, 0.5, 8_192));
        let mut buffer = input.clone();
        effect.process(&mut buffer, 8_192).unwrap();
        assert_eq!(buffer, input);

        let (frequency, note, cents) = effect.tuner_note().expect("A4 should be detected");
        assert!(
            (frequency - 440.0).abs() < 3.0,
            "detected frequency was {frequency}"
        );
        assert_eq!(note, "A");
        assert!(cents.abs() < 5.0, "cents offset was {cents}");
        assert_eq!(effect.param(0), 440.0);
        assert!(make("gain").tuner_note().is_none());

        let mut silence = vec![0.0; 8_192];
        effect.process(&mut silence, 4_096).unwrap();
        assert!(effect.tuner_note().is_none());
    }

    #[test]
    fn spectral_repair_removes_clicks_and_keeps_steady_tones() {
        let mut effect = create("spectral_repair", SAMPLE_RATE, 1, 8_192).unwrap();
        let mut buffer = sine(440.0, 0.05, 8_192);
        buffer[5_000] = 1.0;
        effect.process(&mut buffer, 8_192).unwrap();
        assert_finite(&buffer);
        let click_peak = peak(&buffer[4_800..5_300]);
        assert!(
            click_peak < 0.2,
            "the click should be repaired, peak was {click_peak}"
        );

        let mut steady = create("spectral_repair", SAMPLE_RATE, 1, 8_192).unwrap();
        let mut buffer = sine(440.0, 0.1, 8_192);
        steady.process(&mut buffer, 8_192).unwrap();
        let before = rms(&sine(440.0, 0.1, 6_000));
        let after = rms(&buffer[1_024..7_024]);
        assert!(
            (after - before).abs() < before * 0.2,
            "steady tones should survive: {before} -> {after}"
        );
    }

    fn process_in_blocks(
        effect: &mut dyn BuiltinEffect,
        input: &[f32],
        channels: usize,
        mut next_block: impl FnMut(usize) -> usize,
    ) -> Vec<f32> {
        let mut output = input.to_vec();
        let frames = output.len() / channels;
        let mut offset = 0;
        while offset < frames {
            let block = next_block(frames - offset).clamp(1, frames - offset);
            let start = offset * channels;
            let end = start + block * channels;
            effect.process(&mut output[start..end], block).unwrap();
            offset += block;
        }
        output
    }

    fn max_difference(first: &[f32], second: &[f32]) -> f32 {
        first
            .iter()
            .zip(second.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn spectral_repair_is_block_size_independent() {
        let signals = [
            ("sine", sine(440.0, 0.1, 16_384)),
            ("DC", vec![0.5f32; 16_384]),
        ];
        for (name, input) in signals {
            let mut reference_effect = create("spectral_repair", SAMPLE_RATE, 1, 16_384).unwrap();
            let reference =
                process_in_blocks(reference_effect.as_mut(), &input, 1, |remaining| remaining);

            for block in [512usize, 1_024, 4_096] {
                let mut effect = create("spectral_repair", SAMPLE_RATE, 1, 16_384).unwrap();
                let output = process_in_blocks(effect.as_mut(), &input, 1, |_| block);
                let difference = max_difference(&reference, &output);
                assert!(
                    difference < 1e-3,
                    "{name} block size {block} changed the output by {difference}"
                );
            }

            let irregular = [300usize, 212, 512, 128, 333];
            let mut effect = create("spectral_repair", SAMPLE_RATE, 1, 16_384).unwrap();
            let mut cursor = 0usize;
            let output = process_in_blocks(effect.as_mut(), &input, 1, |_| {
                let block = irregular[cursor % irregular.len()];
                cursor += 1;
                block
            });
            let difference = max_difference(&reference, &output);
            assert!(
                difference < 1e-3,
                "irregular blocks changed the {name} output by {difference}"
            );
        }
    }

    #[test]
    fn spectral_repair_has_continuous_block_edges_and_aligned_latency() {
        let input = vec![0.5f32; 8_192];
        let mut effect = create("spectral_repair", SAMPLE_RATE, 1, 8_192).unwrap();
        let output = process_in_blocks(effect.as_mut(), &input, 1, |_| 512);
        let latency = effect.latency_samples();
        assert!(latency > 0, "the STFT should report its latency");
        assert_finite(&output);

        let warmup = latency + 1_024;
        let steady = &output[warmup..];
        assert!(
            steady.iter().all(|sample| (sample - 0.5).abs() < 1e-3),
            "DC should pass through unchanged after the warm-up"
        );
        let largest_step = steady
            .windows(2)
            .map(|window| (window[1] - window[0]).abs())
            .fold(0.0, f32::max);
        assert!(
            largest_step < 1e-3,
            "block edges should not step, largest step was {largest_step}"
        );

        let clean = sine(440.0, 0.1, 8_192);
        let mut effect = create("spectral_repair", SAMPLE_RATE, 1, 8_192).unwrap();
        let output = process_in_blocks(effect.as_mut(), &clean, 1, |_| 512);
        let latency = effect.latency_samples();
        let start = latency + 2_048;
        let difference = clean[2_048..clean.len() - latency]
            .iter()
            .zip(output[start..].iter())
            .map(|(dry, wet)| (dry - wet).abs())
            .fold(0.0, f32::max);
        assert!(
            difference < 1e-3,
            "declared latency should align clean audio after the warm-up, difference was {difference}"
        );
    }

    #[test]
    fn spectral_repair_removes_click_after_declared_latency() {
        let mut input = sine(440.0, 0.05, 8_192);
        input[5_000] = 1.0;
        let mut effect = create("spectral_repair", SAMPLE_RATE, 1, 8_192).unwrap();
        let output = process_in_blocks(effect.as_mut(), &input, 1, |_| 512);
        let latency = effect.latency_samples();
        let center = latency + 5_000;
        let click_peak = peak(&output[center - 200..center + 200]);
        assert!(
            click_peak < 0.2,
            "the click should be repaired, peak was {click_peak}"
        );
        assert_finite(&output);
    }

    #[test]
    fn amp_sim_saturates_and_cabinet_rolls_off_highs() {
        let mut amp = create("amp_sim", SAMPLE_RATE, 1, 2048).unwrap();
        amp.set_param(0, 30.0);
        let mut buffer = sine(220.0, 0.5, 8_192);
        let dry = buffer.clone();
        amp.process(&mut buffer, 8_192).unwrap();
        assert_finite(&buffer);
        assert!(
            buffer
                .iter()
                .zip(dry.iter())
                .any(|(a, b)| (a - b).abs() > 1e-2),
            "amp sim should change the waveform"
        );
        assert!(
            peak(&buffer) > 0.05 && peak(&buffer) <= 1.5,
            "peak was {}",
            peak(&buffer)
        );

        let build = |cabinet: f32| {
            let mut effect = create("amp_sim", SAMPLE_RATE, 1, 2048).unwrap();
            effect.set_param(0, 6.0);
            effect.set_param(1, 12_000.0);
            effect.set_param(2, cabinet);
            effect.set_param(3, 0.0);
            effect
        };
        let mut direct = sine(8_000.0, 0.2, 16_384);
        let mut filtered = direct.clone();
        build(0.0).process(&mut direct, 16_384).unwrap();
        build(1.0).process(&mut filtered, 16_384).unwrap();
        let direct_level = rms(&direct[8_192..]);
        let filtered_level = rms(&filtered[8_192..]);
        assert!(
            filtered_level < direct_level * 0.6,
            "cabinet should roll off high frequencies: {direct_level} -> {filtered_level}"
        );
    }

    #[test]
    fn formant_shifter_changes_envelope_without_moving_pitch() {
        let mut effect = create("formant_shifter", SAMPLE_RATE, 1, 2048).unwrap();
        effect.set_param(0, 12.0);
        effect.set_param(1, 1.0);
        let input = sine(500.0, 0.3, 48_000);
        let mut buffer = input.clone();
        effect.process(&mut buffer, 48_000).unwrap();
        let latency = effect.latency_samples();
        assert!(latency > 0);
        let frequency = crossing_frequency(&buffer[latency + 4_800..], SAMPLE_RATE);
        assert!(
            (frequency - 500.0).abs() < 15.0,
            "formant shift should not move pitch, got {frequency}"
        );
        let before = rms(&input[4_800..]);
        let after = rms(&buffer[latency + 4_800..]);
        assert!(
            (after - before).abs() > before * 0.05,
            "formant shift should reshape the envelope: {before} -> {after}"
        );

        let mut flat = create("formant_shifter", SAMPLE_RATE, 1, 2048).unwrap();
        flat.set_param(0, 0.0);
        flat.set_param(1, 1.0);
        let input = sine(500.0, 0.3, 8_192);
        let mut buffer = input.clone();
        flat.process(&mut buffer, 8_192).unwrap();
        let latency = flat.latency_samples();
        for index in (latency * 2)..(8_192 - latency) {
            assert!(
                (buffer[index] - input[index - latency]).abs() < 1e-2,
                "zero formant shift should be transparent at {index}"
            );
        }
    }

    #[test]
    fn de_click_repairs_spikes_and_leaves_clean_audio() {
        let mut effect = create("de_click", SAMPLE_RATE, 1, 2048).unwrap();
        let mut buffer = sine(440.0, 0.2, 4_096);
        buffer[1_000] = 1.0;
        effect.process(&mut buffer, 4_096).unwrap();
        assert_finite(&buffer);
        assert!(
            buffer[1_000].abs() < 0.25,
            "spike should be interpolated, got {}",
            buffer[1_000]
        );

        let mut crackle = create("de_click", SAMPLE_RATE, 1, 2048).unwrap();
        let mut buffer = sine(440.0, 0.2, 4_096);
        buffer[2_000] = 1.0;
        buffer[2_001] = 1.2;
        buffer[2_002] = -1.0;
        buffer[2_003] = 0.9;
        crackle.process(&mut buffer, 4_096).unwrap();
        assert_finite(&buffer);
        assert!(
            peak(&buffer[2_000..2_004]) < 0.3,
            "a short crackle run should be interpolated, peak was {}",
            peak(&buffer[2_000..2_004])
        );

        let mut clean = create("de_click", SAMPLE_RATE, 1, 2048).unwrap();
        let original = sine(440.0, 0.2, 4_096);
        let mut buffer = original.clone();
        clean.process(&mut buffer, 4_096).unwrap();
        assert_eq!(buffer, original, "clean audio should be untouched");
    }
}
