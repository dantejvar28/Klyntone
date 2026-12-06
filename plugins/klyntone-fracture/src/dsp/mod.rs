//! Fracture DSP tree.
//!
//! WP0 creates the module layout and the frozen type/const surface from
//! architecture §4 and §8. Engines, voice allocation and the real-time engine
//! are implemented in WP2–WP9; the stubs here compile and render silence.

pub mod chain;
pub mod decimator;
pub mod engine;
pub mod engines;
pub mod identity;
pub mod mod_matrix;
pub mod shared;
pub mod temporal;
pub mod voice;
pub mod voice_manager;

pub use chain::Chain;
pub use decimator::Decimator;
pub use engine::Engine;
pub use identity::{IdentityEngine, IdentityEvent, Stage};
pub use mod_matrix::ModMatrix;
pub use shared::{CommandRing, SharedState, UiCommand};
pub use temporal::collapse::TemporalCollapse;
pub use temporal::modulation::TemporalModulation;
pub use voice::{StealFade, Voice, VoiceState};
pub use voice_manager::VoiceManager;

/// Maps the frozen `oversample` enum (`0 = 1×`, `1 = 2×`, `2 = 4×`) to a
/// concrete factor.
#[inline]
#[must_use]
pub const fn normalize_oversample(value: i32) -> usize {
    match value {
        0 => 1,
        1 => 2,
        _ => 4,
    }
}

// Frozen WP0 primitives consumed by WP3–WP9. Re-exported here so engine modules
// only need `crate::dsp::...` paths.
pub use klyntone_synth_core::{
    Adsr, Drift, EnvSettings, Noise, OnePole, PolyBlepOsc, SvfMode, TptSvf, XorShift32,
    flush_denormal, midi_note_to_hz,
};

/// Hard polyphony limit.
pub const MAX_VOICES: usize = 16;
/// Hard modal-resonator limit per voice.
pub const MAX_RESONATOR_MODES: usize = 16;
/// Hard air-voice limit per voice.
pub const MAX_AIR_VOICES: usize = 4;
/// Maximum frames in one host block before subdivision.
pub const MAX_BLOCK_FRAMES: usize = 2048;
/// Maximum number of MIDI events collected per block.
pub const MAX_EVENTS: usize = 2048;
/// Control-rate block for temporal modulation.
pub const CONTROL_BLOCK: usize = 16;
/// Maximum oversampling factor.
pub const MAX_OVERSAMPLE: usize = 4;
/// Step-sequencer length.
pub const MAX_STEPS: usize = 16;

/// Everything a voice engine needs at note-on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NoteContext {
    /// MIDI note number.
    pub note: u8,
    /// Normalized velocity in `0..1`.
    pub velocity: f32,
    /// MIDI channel.
    pub channel: u8,
    /// Host note ID, or `note | channel << 16` fallback.
    pub note_id: i32,
    /// Per-note tuning in semitones (MPE).
    pub tuning_semitones: f32,
    /// Per-note timbre in `0..1` (MPE/CC74).
    pub timbre: f32,
    /// Per-note pressure in `0..1`.
    pub pressure: f32,
    /// Deterministic seed for this voice.
    pub seed: u32,
}

/// Transport snapshot read once per block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TransportSnapshot {
    /// Whether the host transport is running.
    pub playing: bool,
    /// Host tempo in BPM.
    pub tempo_bpm: f64,
    /// Whether `tempo_bpm` is valid.
    pub tempo_valid: bool,
    /// Host position in quarter notes.
    pub pos_beats: f64,
    /// Host position in samples.
    pub pos_samples: i64,
    /// Whether `pos_beats` is valid.
    pub position_valid: bool,
    /// Time-signature numerator.
    pub time_sig_num: i32,
    /// Time-signature denominator.
    pub time_sig_den: i32,
    /// Current sample rate.
    pub sample_rate: f32,
}

/// Internal sample-accurate event.
///
/// The wrapper maps `nice-plug` `NoteEvent`s into this fixed-size enum before
/// calling [`engine::Engine::process_block`]. No `Vec` is used on the audio
/// thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SynthEvent {
    /// Start a note at `timing` samples into the block.
    NoteOn {
        /// Offset in samples from the start of the block.
        timing: u32,
        /// MIDI note number.
        note: u8,
        /// Normalized velocity.
        velocity: f32,
        /// MIDI channel.
        channel: u8,
        /// Host note ID or fallback identity.
        note_id: i32,
    },
    /// Release a note.
    NoteOff {
        /// Offset in samples from the start of the block.
        timing: u32,
        /// MIDI note number.
        note: u8,
        /// MIDI channel.
        channel: u8,
        /// Host note ID or fallback identity.
        note_id: i32,
    },
    /// Per-note pressure.
    PolyPressure {
        /// Offset in samples from the start of the block.
        timing: u32,
        /// MIDI note number.
        note: u8,
        /// Normalized pressure.
        pressure: f32,
        /// MIDI channel.
        channel: u8,
        /// Host note ID or fallback identity.
        note_id: i32,
    },
    /// Channel pressure.
    ChannelPressure {
        /// Offset in samples from the start of the block.
        timing: u32,
        /// Normalized pressure.
        pressure: f32,
        /// MIDI channel.
        channel: u8,
    },
    /// Pitch bend.
    PitchBend {
        /// Offset in samples from the start of the block.
        timing: u32,
        /// Normalized bend value.
        value: f32,
        /// MIDI channel.
        channel: u8,
    },
    /// Per-note or channel timbre (CC74).
    Timbre {
        /// Offset in samples from the start of the block.
        timing: u32,
        /// Normalized timbre.
        value: f32,
        /// MIDI channel.
        channel: u8,
    },
    /// Per-note tuning (MPE).
    Tuning {
        /// Offset in samples from the start of the block.
        timing: u32,
        /// MIDI note number.
        note: u8,
        /// Tuning in semitones.
        semitones: f32,
        /// MIDI channel.
        channel: u8,
        /// Host note ID or fallback identity.
        note_id: i32,
    },
    /// Sustain pedal (CC64).
    Sustain {
        /// Offset in samples from the start of the block.
        timing: u32,
        /// Whether the pedal is down.
        down: bool,
    },
    /// Mod wheel (CC1) in `0..1`.
    ModWheel {
        /// Offset in samples from the start of the block.
        timing: u32,
        /// Normalized wheel value.
        value: f32,
    },
    /// Panic: silence immediately.
    AllSoundOff,
    /// Release all held notes.
    AllNotesOff,
}

impl SynthEvent {
    /// Sample offset of the event inside the current block.
    ///
    /// `AllSoundOff` and `AllNotesOff` apply at the start of the block; they
    /// carry no timing field in the frozen contract.
    #[must_use]
    pub const fn timing(self) -> u32 {
        match self {
            SynthEvent::NoteOn { timing, .. }
            | SynthEvent::NoteOff { timing, .. }
            | SynthEvent::PolyPressure { timing, .. }
            | SynthEvent::ChannelPressure { timing, .. }
            | SynthEvent::PitchBend { timing, .. }
            | SynthEvent::Timbre { timing, .. }
            | SynthEvent::Tuning { timing, .. }
            | SynthEvent::Sustain { timing, .. }
            | SynthEvent::ModWheel { timing, .. } => timing,
            SynthEvent::AllSoundOff | SynthEvent::AllNotesOff => 0,
        }
    }
}

/// Global modulation clock, updated once per control block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModClock {
    /// LFO 1 value.
    pub lfo1: f32,
    /// LFO 2 / drift value.
    pub lfo2: f32,
    /// Step-sequencer value.
    pub step: f32,
    /// Chaos random-walk value.
    pub chaos: f32,
    /// Normalized phase.
    pub phase: f32,
}

/// Per-voice modulation frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModFrame {
    /// Pitch offset in semitones.
    pub pitch_semitones: f32,
    /// Cutoff offset in octaves.
    pub cutoff_octaves: f32,
    /// Resonance offset in `-1..1`.
    pub resonance: f32,
    /// Pan offset in `-1..1`.
    pub pan: f32,
    /// Collapse offset in `0..1`.
    pub collapse: f32,
}

/// Stereo sample pair.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StereoFrame {
    /// Left sample.
    pub left: f32,
    /// Right sample.
    pub right: f32,
}

/// Buffer allocation contract computed in `prepare`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrepareContext {
    /// Host sample rate.
    pub sample_rate: f32,
    /// Maximum host block size.
    pub max_block_frames: usize,
    /// Maximum oversampling factor.
    pub max_oversample: usize,
}

impl Default for PrepareContext {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            max_block_frames: MAX_BLOCK_FRAMES,
            max_oversample: MAX_OVERSAMPLE,
        }
    }
}

/// Global stereo stage (Temporal Collapse, Chain).
///
/// Dispatch is static; the trait documents the contract and is used by
/// conformance tests. `dyn` is never used on the audio path.
pub trait StereoStage<P: Copy> {
    /// Allocates buffers and caches sample-rate-dependent values.
    fn prepare(&mut self, ctx: &PrepareContext);
    /// Clears delay lines and filter state.
    fn reset(&mut self);
    /// Copies the effective parameters.
    fn set_params(&mut self, params: &P);
    /// Processes an in-place stereo buffer.
    fn process(&mut self, left: &mut [f32], right: &mut [f32], frames: usize);
    /// True while the stage still has an audible tail.
    fn tail_active(&self) -> bool;
}

/// Voice engine (Digital Fracture, Cinematic Resonance, Cosmic Atmosphere,
/// Procedural Transient).
pub trait VoiceEngine<P: Copy> {
    /// Allocates buffers and caches sample-rate-dependent values.
    fn prepare(&mut self, ctx: &PrepareContext);
    /// Clears all state.
    fn reset(&mut self);
    /// Starts a note.
    fn note_on(&mut self, ctx: &NoteContext, params: &P);
    /// Releases a note.
    fn note_off(&mut self);
    /// Copies the effective parameters.
    fn set_params(&mut self, params: &P);
    /// Adds the engine output to a stereo voice bus.
    fn render_add(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        params: &P,
        mods: &ModFrame,
    );
}

/// Preset application sink used by the UI thread, never by the engine.
pub trait PresetSink {
    /// Applies one native parameter value. Returns `false` for unknown IDs.
    fn apply_native(&mut self, id: &str, value: f32) -> bool;
}
