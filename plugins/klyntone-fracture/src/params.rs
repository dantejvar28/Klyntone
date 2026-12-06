//! Frozen parameter contract for Klyntone Fracture.
//!
//! WP1 defines the stable 144-ID surface from architecture §7.2–§7.10, the
//! flat `Copy` snapshot consumed by the audio thread, and the exact §7.11
//! macro mapping (`FractureParams::effective()` delegates to
//! [`crate::dsp::mod_matrix`]).
//!
//! IDs are appended-only after gate M1: never rename or reuse one. Defaults and
//! ranges in [`PARAM_SPECS`] are the machine-readable contract used by
//! `tests/parameter_contract.rs`, the preset validator and the UI.

use std::sync::Arc;

use nice_plug::prelude::*;

/// Number of frozen parameter IDs.
pub const PARAM_COUNT: usize = 144;
/// Identity controls appended by the v2 contract.
pub const IDENTITY_COUNT: usize = 11;

/// Parameter value type in the host contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamKind {
    /// `FloatParam`.
    Float,
    /// `IntParam` used as a plain integer.
    Int,
    /// `IntParam` used as a discrete enum.
    Enum,
    /// `BoolParam`.
    Bool,
}

/// Unit shown by the host and by the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamUnit {
    /// Normalized `0..1` percentage.
    Percent,
    /// Decibels.
    Db,
    /// Milliseconds.
    Ms,
    /// Seconds.
    Seconds,
    /// Hertz.
    Hz,
    /// Cents.
    Cent,
    /// Semitones.
    Semitone,
    /// Bipolar `-1..1` control.
    Bipolar,
    /// Frequency or gain ratio.
    Ratio,
    /// Discrete enum.
    Enum,
    /// Boolean.
    Bool,
    /// Voice count.
    Voices,
    /// Step-sequencer length.
    Steps,
    /// Modal-resonator count.
    Modes,
    /// Octave count.
    Octave,
    /// MIDI channel.
    Channel,
    /// Plain integer.
    Int,
}

impl ParamUnit {
    /// Host unit string. Semantic units such as `Bool` and `Enum` add nothing.
    pub const fn display_unit(self) -> &'static str {
        match self {
            ParamUnit::Percent
            | ParamUnit::Bipolar
            | ParamUnit::Enum
            | ParamUnit::Bool
            | ParamUnit::Int => "",
            ParamUnit::Db => " dB",
            ParamUnit::Ms => " ms",
            ParamUnit::Seconds => " s",
            ParamUnit::Hz => " Hz",
            ParamUnit::Cent => " ct",
            ParamUnit::Semitone => " st",
            ParamUnit::Ratio => " ratio",
            ParamUnit::Voices => " voices",
            ParamUnit::Steps => " steps",
            ParamUnit::Modes => " modes",
            ParamUnit::Octave => " oct",
            ParamUnit::Channel => " ch",
        }
    }
}

/// Mixing category from §7.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamCategory {
    /// Main page / global mix.
    Main,
    /// Temporal modulation and collapse.
    Temporal,
    /// Voice synthesis engines.
    Synthesis,
    /// Performance mapping.
    Performance,
    /// Identity controls (v2).
    Identity,
    /// Quality and configuration.
    Advanced,
}

/// Engine that consumes the parameter (§7.1 legend).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamEngine {
    /// Voice manager / engine / master.
    Global,
    /// Digital Fracture.
    Df,
    /// Cinematic Resonance.
    Cr,
    /// Cosmic Atmosphere.
    Ca,
    /// Procedural Transient.
    Pt,
    /// Temporal Modulation.
    Tm,
    /// Temporal Collapse.
    Tc,
    /// Chain / chorus / reverb.
    Chain,
    /// Advanced configuration.
    Adv,
    /// Identity stage, scheduler and layers A–E.
    Identity,
}

/// Group used by the snapshot structs and the per-group contract counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamGroup {
    /// Main / performance (21).
    Main,
    /// Digital Fracture (15).
    Df,
    /// Cinematic Resonance (14).
    Cr,
    /// Cosmic Atmosphere (13).
    Ca,
    /// Procedural Transient (9).
    Pt,
    /// Temporal Modulation (18).
    Tm,
    /// Temporal Collapse (15).
    Tc,
    /// Chain (17).
    Chain,
    /// Advanced (11).
    Adv,
    /// Identity controls (11).
    Identity,
}

/// One row of the frozen parameter manifest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamSpec {
    /// Stable snake_case ID.
    pub id: &'static str,
    /// Human-readable UI name.
    pub name: &'static str,
    /// Host parameter type.
    pub kind: ParamKind,
    /// Minimum native value (inclusive).
    pub min: f32,
    /// Maximum native value (inclusive).
    pub max: f32,
    /// Factory default native value.
    pub default: f32,
    /// Semantic unit.
    pub unit: ParamUnit,
    /// Mixing category.
    pub category: ParamCategory,
    /// Consuming engine.
    pub engine: ParamEngine,
    /// Snapshot group.
    pub group: ParamGroup,
}

/// Returns the manifest row for `id`, if it exists.
pub fn spec_for(id: &str) -> Option<&'static ParamSpec> {
    PARAM_SPECS.iter().find(|spec| spec.id == id)
}

const SMOOTH_GAIN_MS: f32 = 15.0;
const SMOOTH_TIME_MS: f32 = 25.0;
const SMOOTH_FREQ_MS: f32 = 20.0;
const SMOOTH_RATIO_MS: f32 = 20.0;
const SMOOTH_PITCH_MS: f32 = 15.0;

fn float_param(
    name: &'static str,
    default: f32,
    min: f32,
    max: f32,
    unit: ParamUnit,
) -> FloatParam {
    // §7.12: levels/mixes linear 15 ms, times logarithmic 25 ms,
    // frequencies/ratios logarithmic 20 ms, pitch linear 15 ms.
    let style = match unit {
        ParamUnit::Ms | ParamUnit::Seconds if min > 0.0 => {
            SmoothingStyle::Logarithmic(SMOOTH_TIME_MS)
        }
        ParamUnit::Ms | ParamUnit::Seconds => SmoothingStyle::Linear(SMOOTH_GAIN_MS),
        ParamUnit::Hz if min > 0.0 => SmoothingStyle::Logarithmic(SMOOTH_FREQ_MS),
        ParamUnit::Hz => SmoothingStyle::Linear(SMOOTH_FREQ_MS),
        ParamUnit::Ratio if min > 0.0 => SmoothingStyle::Logarithmic(SMOOTH_RATIO_MS),
        ParamUnit::Ratio => SmoothingStyle::Linear(SMOOTH_GAIN_MS),
        ParamUnit::Cent | ParamUnit::Semitone => SmoothingStyle::Linear(SMOOTH_PITCH_MS),
        ParamUnit::Percent | ParamUnit::Db | ParamUnit::Bipolar => {
            SmoothingStyle::Linear(SMOOTH_GAIN_MS)
        }
        _ => SmoothingStyle::Linear(SMOOTH_GAIN_MS),
    };

    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_smoother(style)
        .with_unit(unit.display_unit())
}

fn int_param(name: &'static str, default: i32, min: i32, max: i32, unit: ParamUnit) -> IntParam {
    IntParam::new(name, default, IntRange::Linear { min, max }).with_unit(unit.display_unit())
}

fn enum_param(
    name: &'static str,
    default: i32,
    min: i32,
    max: i32,
    label: fn(i32) -> &'static str,
) -> IntParam {
    IntParam::new(name, default, IntRange::Linear { min, max })
        .with_value_to_string(Arc::new(move |value| label(value).to_string()))
}

fn bool_param(name: &'static str, default: bool) -> BoolParam {
    BoolParam::new(name, default)
}

/// `voice_mode` labels.
pub fn label_voice_mode(value: i32) -> &'static str {
    match value {
        0 => "Poly",
        1 => "Mono",
        2 => "Legato",
        _ => "?",
    }
}

/// `df_wave` labels (§A.4).
pub fn label_df_wave(value: i32) -> &'static str {
    match value {
        0 => "Saw",
        1 => "Square",
        2 => "Pulse",
        3 => "Triangle",
        4 => "Sine",
        5 => "Fractured",
        _ => "?",
    }
}

/// `df_noise_color` labels.
pub fn label_df_noise_color(value: i32) -> &'static str {
    match value {
        0 => "White",
        1 => "Pink",
        _ => "?",
    }
}

/// `cr_material` labels (§A.2).
pub fn label_cr_material(value: i32) -> &'static str {
    match value {
        0 => "String",
        1 => "Glass",
        2 => "Metal",
        3 => "Wood",
        4 => "Stone",
        _ => "?",
    }
}

/// `pt_character` labels (§A.3).
pub fn label_pt_character(value: i32) -> &'static str {
    match value {
        0 => "Click",
        1 => "Strike",
        2 => "Bow",
        3 => "Breath",
        4 => "Shatter",
        _ => "?",
    }
}

/// Tempo-division labels (§A.1).
pub fn label_division(value: i32) -> &'static str {
    match value {
        0 => "1/1",
        1 => "1/2",
        2 => "1/4",
        3 => "1/8",
        4 => "1/16",
        5 => "1/4T",
        6 => "1/8T",
        7 => "1/16T",
        8 => "1/32",
        _ => "?",
    }
}

/// LFO/drift shape labels.
pub fn label_lfo_shape(value: i32) -> &'static str {
    match value {
        0 => "Sine",
        1 => "Triangle",
        2 => "Saw Up",
        3 => "Saw Down",
        4 => "Square",
        5 => "Random",
        _ => "?",
    }
}

/// `tc_pitch_quantize` labels.
pub fn label_pitch_quantize(value: i32) -> &'static str {
    match value {
        0 => "Off",
        1 => "Semitone",
        2 => "Fifth",
        3 => "Octave",
        _ => "?",
    }
}

/// `tc_routing` labels.
pub fn label_routing(value: i32) -> &'static str {
    match value {
        0 => "Serial",
        1 => "Send",
        2 => "Parallel",
        _ => "?",
    }
}

/// `reverb_mode` labels (§A.5).
pub fn label_reverb_mode(value: i32) -> &'static str {
    match value {
        0 => "Plate",
        1 => "Hall",
        2 => "Gated",
        _ => "?",
    }
}

/// `oversample` labels.
pub fn label_oversample(value: i32) -> &'static str {
    match value {
        0 => "1x",
        1 => "2x",
        2 => "4x",
        _ => "?",
    }
}

/// `quality` labels.
pub fn label_quality(value: i32) -> &'static str {
    match value {
        0 => "Draft",
        1 => "Normal",
        2 => "High",
        _ => "?",
    }
}

/// `voice_steal_mode` labels.
pub fn label_steal_mode(value: i32) -> &'static str {
    match value {
        0 => "Oldest",
        1 => "Quietest",
        2 => "Lowest",
        _ => "?",
    }
}

/// Main and performance parameters (§7.2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MainParams {
    /// `master_gain` (Master).
    pub master_gain: f32,
    /// `master_width` (Width).
    pub master_width: f32,
    /// `limiter_on` (Limiter).
    pub limiter_on: bool,
    /// `limiter_ceiling_db` (Ceiling).
    pub limiter_ceiling_db: f32,
    /// `voice_mode` (Voice Mode).
    pub voice_mode: i32,
    /// `voice_count` (Voices).
    pub voice_count: i32,
    /// `glide_ms` (Glide).
    pub glide_ms: f32,
    /// `pitch_bend_range` (Bend Range).
    pub pitch_bend_range: f32,
    /// `tuning_ref_hz` (Tuning).
    pub tuning_ref_hz: f32,
    /// `key_track` (Key Track).
    pub key_track: f32,
    /// `velocity_sens` (Velocity).
    pub velocity_sens: f32,
    /// `aftertouch_vca` (AT to VCA).
    pub aftertouch_vca: f32,
    /// `aftertouch_resonance` (AT to Reso).
    pub aftertouch_resonance: f32,
    /// `aftertouch_collapse` (AT to Collapse).
    pub aftertouch_collapse: f32,
    /// `modwheel_collapse` (MW to Collapse).
    pub modwheel_collapse: f32,
    /// `macro_fracture` (Macro Fracture).
    pub macro_fracture: f32,
    /// `macro_resonance` (Macro Resonance).
    pub macro_resonance: f32,
    /// `macro_atmosphere` (Macro Atmosphere).
    pub macro_atmosphere: f32,
    /// `macro_collapse` (Macro Collapse).
    pub macro_collapse: f32,
    /// `macro_motion` (Macro Motion).
    pub macro_motion: f32,
    /// `macro_tone` (Macro Tone).
    pub macro_tone: f32,
    // Live performance state. These fields are not host parameters and do
    // not count towards the 144-ID contract; the voice manager sets them
    // from MIDI before calling `effective()`.
    /// Current channel/poly aftertouch in `0..1` (neutral `0`).
    pub aftertouch: f32,
    /// Current mod wheel in `0..1` (neutral `0`).
    pub modwheel: f32,
    /// Current MPE timbre / CC74 in `0..1` (neutral `0`).
    pub timbre: f32,
    /// Current MIDI note for key tracking, or `-1` when no note is held.
    pub key_note: f32,
}

impl Default for MainParams {
    fn default() -> Self {
        Self {
            master_gain: -6.0,
            master_width: 1.0,
            limiter_on: true,
            limiter_ceiling_db: -1.0,
            voice_mode: 0,
            voice_count: 16,
            glide_ms: 0.0,
            pitch_bend_range: 2.0,
            tuning_ref_hz: 440.0,
            key_track: 0.5,
            velocity_sens: 0.65,
            aftertouch_vca: 0.2,
            aftertouch_resonance: 0.35,
            aftertouch_collapse: 0.0,
            modwheel_collapse: 0.0,
            macro_fracture: 0.5,
            macro_resonance: 0.5,
            macro_atmosphere: 0.5,
            macro_collapse: 0.5,
            macro_motion: 0.5,
            macro_tone: 0.5,
            aftertouch: 0.0,
            modwheel: 0.0,
            timbre: 0.0,
            key_note: -1.0,
        }
    }
}

/// Digital Fracture parameters (§7.3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DfParams {
    /// `df_on` (DF On).
    pub on: bool,
    /// `df_level` (DF Level).
    pub level: f32,
    /// `df_pitch` (DF Pitch).
    pub pitch: f32,
    /// `df_fine` (DF Fine).
    pub fine: f32,
    /// `df_wave` (DF Wave).
    pub wave: i32,
    /// `df_pulse_width` (DF Width).
    pub pulse_width: f32,
    /// `df_fracture` (Fracture).
    pub fracture: f32,
    /// `df_fold` (Fold).
    pub fold: f32,
    /// `df_detune` (DF Detune).
    pub detune: f32,
    /// `df_phase` (DF Phase).
    pub phase: f32,
    /// `df_sub_level` (Sub).
    pub sub_level: f32,
    /// `df_sub_octave` (Sub Oct).
    pub sub_octave: i32,
    /// `df_noise_level` (DF Noise).
    pub noise_level: f32,
    /// `df_noise_color` (Noise Color).
    pub noise_color: i32,
    /// `df_drive` (DF Drive).
    pub drive: f32,
}

impl Default for DfParams {
    fn default() -> Self {
        Self {
            on: true,
            level: 0.7,
            pitch: 0.0,
            fine: 0.0,
            wave: 0,
            pulse_width: 0.5,
            fracture: 0.15,
            fold: 0.0,
            detune: 7.0,
            phase: 0.0,
            sub_level: 0.0,
            sub_octave: 1,
            noise_level: 0.0,
            noise_color: 0,
            drive: 0.2,
        }
    }
}

/// Cinematic Resonance parameters (§7.4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrParams {
    /// `cr_on` (CR On).
    pub on: bool,
    /// `cr_level` (CR Level).
    pub level: f32,
    /// `cr_pitch` (CR Pitch).
    pub pitch: f32,
    /// `cr_material` (Material).
    pub material: i32,
    /// `cr_decay_s` (Decay).
    pub decay_s: f32,
    /// `cr_damping` (Damping).
    pub damping: f32,
    /// `cr_brightness` (Brightness).
    pub brightness: f32,
    /// `cr_inharmonic` (Inharmonic).
    pub inharmonic: f32,
    /// `cr_excitation` (Excitation).
    pub excitation: f32,
    /// `cr_bow` (Bow).
    pub bow: f32,
    /// `cr_stretch` (Stretch).
    pub stretch: f32,
    /// `cr_spread` (Spread).
    pub spread: f32,
    /// `cr_resonance` (Resonance).
    pub resonance: f32,
    /// `cr_key_track` (CR Key Track).
    pub key_track: f32,
}

impl Default for CrParams {
    fn default() -> Self {
        Self {
            on: true,
            level: 0.5,
            pitch: 0.0,
            material: 0,
            decay_s: 3.0,
            damping: 0.35,
            brightness: 0.5,
            inharmonic: 0.25,
            excitation: 0.6,
            bow: 0.0,
            stretch: 1.0,
            spread: 0.5,
            resonance: 0.5,
            key_track: 0.7,
        }
    }
}

/// Cosmic Atmosphere parameters (§7.5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaParams {
    /// `ca_on` (CA On).
    pub on: bool,
    /// `ca_level` (CA Level).
    pub level: f32,
    /// `ca_pitch` (CA Pitch).
    pub pitch: f32,
    /// `ca_detune` (CA Detune).
    pub detune: f32,
    /// `ca_voices` (Air Voices).
    pub voices: i32,
    /// `ca_formant` (Formant).
    pub formant: f32,
    /// `ca_air` (Air).
    pub air: f32,
    /// `ca_noise` (CA Noise).
    pub noise: f32,
    /// `ca_evolution` (Evolution).
    pub evolution: f32,
    /// `ca_spread` (CA Spread).
    pub spread: f32,
    /// `ca_choir` (Choir).
    pub choir: f32,
    /// `ca_octave_mix` (Octave).
    pub octave_mix: f32,
    /// `ca_phase` (CA Phase).
    pub phase: f32,
}

impl Default for CaParams {
    fn default() -> Self {
        Self {
            on: true,
            level: 0.2,
            pitch: 0.0,
            detune: 12.0,
            voices: 2,
            formant: 0.3,
            air: 0.5,
            noise: 0.2,
            evolution: 0.3,
            spread: 0.6,
            choir: 0.0,
            octave_mix: 0.0,
            phase: 0.0,
        }
    }
}

/// Procedural Transient parameters (§7.6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PtParams {
    /// `pt_on` (PT On).
    pub on: bool,
    /// `pt_level` (PT Level).
    pub level: f32,
    /// `pt_character` (Character).
    pub character: i32,
    /// `pt_decay_ms` (PT Decay).
    pub decay_ms: f32,
    /// `pt_tone` (PT Tone).
    pub tone: f32,
    /// `pt_velocity` (PT Velocity).
    pub velocity: f32,
    /// `pt_random` (PT Random).
    pub random: f32,
    /// `pt_resonator_send` (PT to CR).
    pub resonator_send: f32,
    /// `pt_direct_send` (PT Direct).
    pub direct_send: f32,
}

impl Default for PtParams {
    fn default() -> Self {
        Self {
            on: true,
            level: 0.4,
            character: 0,
            decay_ms: 180.0,
            tone: 0.5,
            velocity: 0.6,
            random: 0.1,
            resonator_send: 0.7,
            direct_send: 0.3,
        }
    }
}

/// Temporal Modulation parameters (§7.7).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TmParams {
    /// `tm_on` (TM On).
    pub on: bool,
    /// `tm_rate_hz` (Rate).
    pub rate_hz: f32,
    /// `tm_sync` (Sync).
    pub sync: bool,
    /// `tm_division` (Division).
    pub division: i32,
    /// `tm_shape` (Shape).
    pub shape: i32,
    /// `tm_phase` (Phase).
    pub phase: f32,
    /// `tm_pitch_depth` (Pitch Depth).
    pub pitch_depth: f32,
    /// `tm_cutoff_depth` (Cutoff Depth).
    pub cutoff_depth: f32,
    /// `tm_resonance_depth` (Reso Depth).
    pub resonance_depth: f32,
    /// `tm_pan_depth` (Pan Depth).
    pub pan_depth: f32,
    /// `tm_collapse_depth` (Collapse Depth).
    pub collapse_depth: f32,
    /// `tm_chaos` (Chaos).
    pub chaos: f32,
    /// `tm_step_count` (Steps).
    pub step_count: i32,
    /// `tm_step_smooth` (Step Smooth).
    pub step_smooth: f32,
    /// `tm_per_voice` (Per Voice).
    pub per_voice: bool,
    /// `tm2_rate_hz` (Drift Rate).
    pub tm2_rate_hz: f32,
    /// `tm2_shape` (Drift Shape).
    pub tm2_shape: i32,
    /// `tm2_depth` (Drift Depth).
    pub tm2_depth: f32,
}

impl Default for TmParams {
    fn default() -> Self {
        Self {
            on: true,
            rate_hz: 0.5,
            sync: true,
            division: 3,
            shape: 0,
            phase: 0.0,
            pitch_depth: 0.08,
            cutoff_depth: 0.15,
            resonance_depth: 0.1,
            pan_depth: 0.2,
            collapse_depth: 0.15,
            chaos: 0.1,
            step_count: 8,
            step_smooth: 0.5,
            per_voice: true,
            tm2_rate_hz: 0.08,
            tm2_shape: 1,
            tm2_depth: 0.15,
        }
    }
}

/// Temporal Collapse parameters (§7.8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TcParams {
    /// `tc_on` (TC On).
    pub on: bool,
    /// `tc_amount` (Collapse).
    pub amount: f32,
    /// `tc_freeze` (Freeze).
    pub freeze: bool,
    /// `tc_freeze_amount` (Freeze Amount).
    pub freeze_amount: f32,
    /// `tc_time` (Time).
    pub time: f32,
    /// `tc_feedback` (Feedback).
    pub feedback: f32,
    /// `tc_diffusion` (Diffusion).
    pub diffusion: f32,
    /// `tc_damping` (Damping).
    pub damping: f32,
    /// `tc_pitch_drift` (Pitch Drift).
    pub pitch_drift: f32,
    /// `tc_pitch_quantize` (Quantize).
    pub pitch_quantize: i32,
    /// `tc_pulse_division` (Pulse Div).
    pub pulse_division: i32,
    /// `tc_pulse_depth` (Pulse Depth).
    pub pulse_depth: f32,
    /// `tc_blur` (Blur).
    pub blur: f32,
    /// `tc_mix` (Mix).
    pub mix: f32,
    /// `tc_routing` (Routing).
    pub routing: i32,
}

impl Default for TcParams {
    fn default() -> Self {
        Self {
            on: true,
            amount: 0.25,
            freeze: false,
            freeze_amount: 0.5,
            time: 0.35,
            feedback: 0.35,
            diffusion: 0.4,
            damping: 0.5,
            pitch_drift: 0.15,
            pitch_quantize: 0,
            pulse_division: 4,
            pulse_depth: 0.0,
            blur: 0.3,
            mix: 0.3,
            routing: 0,
        }
    }
}

/// Chain, chorus and reverb parameters (§7.9).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChainParams {
    /// `chain_drive` (Drive).
    pub drive: f32,
    /// `chain_tone` (Tone).
    pub tone: f32,
    /// `chain_eq_low_db` (EQ Low).
    pub eq_low_db: f32,
    /// `chain_eq_mid_db` (EQ Mid).
    pub eq_mid_db: f32,
    /// `chain_eq_high_db` (EQ High).
    pub eq_high_db: f32,
    /// `chorus_on` (Chorus).
    pub chorus_on: bool,
    /// `chorus_rate` (Chorus Rate).
    pub chorus_rate: f32,
    /// `chorus_depth` (Chorus Depth).
    pub chorus_depth: f32,
    /// `chorus_mix` (Chorus Mix).
    pub chorus_mix: f32,
    /// `reverb_on` (Reverb).
    pub reverb_on: bool,
    /// `reverb_mode` (Reverb Mode).
    pub reverb_mode: i32,
    /// `reverb_size` (Reverb Size).
    pub reverb_size: f32,
    /// `reverb_decay_s` (Reverb Decay).
    pub reverb_decay_s: f32,
    /// `reverb_damping` (Reverb Damp).
    pub reverb_damping: f32,
    /// `reverb_predelay_ms` (Pre-Delay).
    pub reverb_predelay_ms: f32,
    /// `reverb_mix` (Reverb Mix).
    pub reverb_mix: f32,
    /// `reverb_width` (Reverb Width).
    pub reverb_width: f32,
}

impl Default for ChainParams {
    fn default() -> Self {
        Self {
            drive: 0.1,
            tone: 0.0,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.0,
            chorus_on: true,
            chorus_rate: 0.4,
            chorus_depth: 0.3,
            chorus_mix: 0.2,
            reverb_on: true,
            reverb_mode: 0,
            reverb_size: 0.6,
            reverb_decay_s: 4.0,
            reverb_damping: 0.5,
            reverb_predelay_ms: 20.0,
            reverb_mix: 0.3,
            reverb_width: 0.9,
        }
    }
}

/// Advanced and quality parameters (§7.10).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdvParams {
    /// `oversample` (Oversample).
    pub oversample: i32,
    /// `quality` (Quality).
    pub quality: i32,
    /// `rng_seed` (RNG Seed).
    pub rng_seed: i32,
    /// `resonator_modes` (Modes).
    pub resonator_modes: i32,
    /// `smoothing_ms` (Smoothing).
    pub smoothing_ms: f32,
    /// `dc_block_on` (DC Block).
    pub dc_block_on: bool,
    /// `phase_random` (Phase Random).
    pub phase_random: f32,
    /// `voice_steal_mode` (Steal Mode).
    pub voice_steal_mode: i32,
    /// `mono_retrigger` (Mono Retrig).
    pub mono_retrigger: bool,
    /// `midi_channel` (MIDI Channel).
    pub midi_channel: i32,
    /// `osc_drift` (Osc Drift).
    pub osc_drift: f32,
}

impl Default for AdvParams {
    fn default() -> Self {
        Self {
            oversample: 1,
            quality: 1,
            rng_seed: 0,
            resonator_modes: 8,
            smoothing_ms: 12.0,
            dc_block_on: true,
            phase_random: 0.4,
            voice_steal_mode: 0,
            mono_retrigger: true,
            midi_channel: 0,
            osc_drift: 0.15,
        }
    }
}

/// Identity controls added by the v2 contract (§7.11).
///
/// Values are normalized `0..1`. The compatibility default is
/// `density = 0.50` and every other control at `0.0`; with that state the
/// identity path is bypassed and the engine renders the v0.2.1 surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IdentityParams {
    /// `id_fracture` — stage and global fracture amount.
    pub fracture: f32,
    /// `id_shatter` — layer A burst density.
    pub shatter: f32,
    /// `id_density` — scheduler event rate.
    pub density: f32,
    /// `id_instability` — clock jitter and phase resets.
    pub instability: f32,
    /// `id_metallic` — layer B material.
    pub metallic: f32,
    /// `id_suction` — layer C sub drop and implosion.
    pub suction: f32,
    /// `id_tearing` — layer B spectral tearing.
    pub tearing: f32,
    /// `id_collapse` — freeze and time smear.
    pub collapse: f32,
    /// `id_evolution` — autonomous drift.
    pub evolution: f32,
    /// `id_void` — silence and ducking.
    pub void: f32,
    /// `id_resonance` — modal body and tail.
    pub resonance: f32,
}

impl Default for IdentityParams {
    fn default() -> Self {
        Self {
            fracture: 0.0,
            shatter: 0.0,
            density: 0.5,
            instability: 0.0,
            metallic: 0.0,
            suction: 0.0,
            tearing: 0.0,
            collapse: 0.0,
            evolution: 0.0,
            void: 0.0,
            resonance: 0.0,
        }
    }
}

impl IdentityParams {
    /// True when every new control is at its compatibility default.
    #[must_use]
    pub fn is_bypass(self) -> bool {
        self.fracture == 0.0
            && self.shatter == 0.0
            && (self.density - 0.5).abs() < 1e-6
            && self.instability == 0.0
            && self.metallic == 0.0
            && self.suction == 0.0
            && self.tearing == 0.0
            && self.collapse == 0.0
            && self.evolution == 0.0
            && self.void == 0.0
            && self.resonance == 0.0
    }

    /// Stage target derived from FRACTURE and EVOLUTION (UI spec §3.12).
    #[must_use]
    pub fn stage_target(self) -> f32 {
        (self.fracture + 0.25 * (self.evolution - 0.5)).clamp(0.0, 1.0)
    }
}

/// Flat, `Copy` parameter snapshot consumed by the audio thread.
///
/// Contains no `Vec`, `String`, `Box`, `Arc` or references. The engine copies it
/// once at the start of a block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FractureParams {
    /// Main and performance parameters.
    pub main: MainParams,
    /// Digital Fracture parameters.
    pub df: DfParams,
    /// Cinematic Resonance parameters.
    pub cr: CrParams,
    /// Cosmic Atmosphere parameters.
    pub ca: CaParams,
    /// Procedural Transient parameters.
    pub pt: PtParams,
    /// Temporal Modulation parameters.
    pub tm: TmParams,
    /// Temporal Collapse parameters.
    pub tc: TcParams,
    /// Chain / chorus / reverb parameters.
    pub chain: ChainParams,
    /// Advanced parameters.
    pub adv: AdvParams,
    /// Identity controls (v2).
    pub identity: IdentityParams,
}

impl FractureParams {
    /// Applies §7.11 macros, live performance offsets and range clamps.
    ///
    /// Pure and deterministic: no allocations, no I/O, no locks. It is called
    /// once per audio block before the engine splits the block.
    #[must_use]
    pub fn effective(&self) -> Self {
        let mut out = *self;
        crate::dsp::mod_matrix::apply_macros(&mut out);
        crate::dsp::mod_matrix::apply_identity(&mut out);
        crate::dsp::mod_matrix::apply_performance(&mut out);
        out.clamp_all();
        out
    }

    /// Clamps every stored value to its frozen range.
    fn clamp_all(&mut self) {
        // MainParams
        self.main.master_gain = self.main.master_gain.clamp(-60.0, 12.0);
        self.main.master_width = self.main.master_width.clamp(0.0, 2.0);
        self.main.limiter_ceiling_db = self.main.limiter_ceiling_db.clamp(-12.0, 0.0);
        self.main.voice_mode = self.main.voice_mode.clamp(0, 2);
        self.main.voice_count = self.main.voice_count.clamp(1, 16);
        self.main.glide_ms = self.main.glide_ms.clamp(0.0, 2000.0);
        self.main.pitch_bend_range = self.main.pitch_bend_range.clamp(0.0, 24.0);
        self.main.tuning_ref_hz = self.main.tuning_ref_hz.clamp(415.0, 465.0);
        self.main.key_track = self.main.key_track.clamp(0.0, 1.0);
        self.main.velocity_sens = self.main.velocity_sens.clamp(0.0, 1.0);
        self.main.aftertouch_vca = self.main.aftertouch_vca.clamp(0.0, 1.0);
        self.main.aftertouch_resonance = self.main.aftertouch_resonance.clamp(0.0, 1.0);
        self.main.aftertouch_collapse = self.main.aftertouch_collapse.clamp(0.0, 1.0);
        self.main.modwheel_collapse = self.main.modwheel_collapse.clamp(0.0, 1.0);
        self.main.macro_fracture = self.main.macro_fracture.clamp(0.0, 1.0);
        self.main.macro_resonance = self.main.macro_resonance.clamp(0.0, 1.0);
        self.main.macro_atmosphere = self.main.macro_atmosphere.clamp(0.0, 1.0);
        self.main.macro_collapse = self.main.macro_collapse.clamp(0.0, 1.0);
        self.main.macro_motion = self.main.macro_motion.clamp(0.0, 1.0);
        self.main.macro_tone = self.main.macro_tone.clamp(0.0, 1.0);
        // DfParams
        self.df.level = self.df.level.clamp(0.0, 1.0);
        self.df.pitch = self.df.pitch.clamp(-24.0, 24.0);
        self.df.fine = self.df.fine.clamp(-100.0, 100.0);
        self.df.wave = self.df.wave.clamp(0, 5);
        self.df.pulse_width = self.df.pulse_width.clamp(0.05, 0.95);
        self.df.fracture = self.df.fracture.clamp(0.0, 1.0);
        self.df.fold = self.df.fold.clamp(0.0, 1.0);
        self.df.detune = self.df.detune.clamp(0.0, 50.0);
        self.df.phase = self.df.phase.clamp(0.0, 1.0);
        self.df.sub_level = self.df.sub_level.clamp(0.0, 1.0);
        self.df.sub_octave = self.df.sub_octave.clamp(1, 2);
        self.df.noise_level = self.df.noise_level.clamp(0.0, 1.0);
        self.df.noise_color = self.df.noise_color.clamp(0, 1);
        self.df.drive = self.df.drive.clamp(0.0, 1.0);
        // CrParams
        self.cr.level = self.cr.level.clamp(0.0, 1.0);
        self.cr.pitch = self.cr.pitch.clamp(-24.0, 24.0);
        self.cr.material = self.cr.material.clamp(0, 4);
        self.cr.decay_s = self.cr.decay_s.clamp(0.05, 20.0);
        self.cr.damping = self.cr.damping.clamp(0.0, 1.0);
        self.cr.brightness = self.cr.brightness.clamp(0.0, 1.0);
        self.cr.inharmonic = self.cr.inharmonic.clamp(0.0, 1.0);
        self.cr.excitation = self.cr.excitation.clamp(0.0, 1.0);
        self.cr.bow = self.cr.bow.clamp(0.0, 1.0);
        self.cr.stretch = self.cr.stretch.clamp(0.5, 2.0);
        self.cr.spread = self.cr.spread.clamp(0.0, 1.0);
        self.cr.resonance = self.cr.resonance.clamp(0.0, 1.0);
        self.cr.key_track = self.cr.key_track.clamp(0.0, 1.0);
        // CaParams
        self.ca.level = self.ca.level.clamp(0.0, 1.0);
        self.ca.pitch = self.ca.pitch.clamp(-24.0, 24.0);
        self.ca.detune = self.ca.detune.clamp(0.0, 50.0);
        self.ca.voices = self.ca.voices.clamp(1, 4);
        self.ca.formant = self.ca.formant.clamp(0.0, 1.0);
        self.ca.air = self.ca.air.clamp(0.0, 1.0);
        self.ca.noise = self.ca.noise.clamp(0.0, 1.0);
        self.ca.evolution = self.ca.evolution.clamp(0.0, 1.0);
        self.ca.spread = self.ca.spread.clamp(0.0, 1.0);
        self.ca.choir = self.ca.choir.clamp(0.0, 1.0);
        self.ca.octave_mix = self.ca.octave_mix.clamp(0.0, 1.0);
        self.ca.phase = self.ca.phase.clamp(0.0, 1.0);
        // PtParams
        self.pt.level = self.pt.level.clamp(0.0, 1.0);
        self.pt.character = self.pt.character.clamp(0, 4);
        self.pt.decay_ms = self.pt.decay_ms.clamp(1.0, 2000.0);
        self.pt.tone = self.pt.tone.clamp(0.0, 1.0);
        self.pt.velocity = self.pt.velocity.clamp(0.0, 1.0);
        self.pt.random = self.pt.random.clamp(0.0, 1.0);
        self.pt.resonator_send = self.pt.resonator_send.clamp(0.0, 1.0);
        self.pt.direct_send = self.pt.direct_send.clamp(0.0, 1.0);
        // TmParams
        self.tm.rate_hz = self.tm.rate_hz.clamp(0.01, 20.0);
        self.tm.division = self.tm.division.clamp(0, 8);
        self.tm.shape = self.tm.shape.clamp(0, 5);
        self.tm.phase = self.tm.phase.clamp(0.0, 1.0);
        self.tm.pitch_depth = self.tm.pitch_depth.clamp(0.0, 1.0);
        self.tm.cutoff_depth = self.tm.cutoff_depth.clamp(0.0, 1.0);
        self.tm.resonance_depth = self.tm.resonance_depth.clamp(0.0, 1.0);
        self.tm.pan_depth = self.tm.pan_depth.clamp(0.0, 1.0);
        self.tm.collapse_depth = self.tm.collapse_depth.clamp(0.0, 1.0);
        self.tm.chaos = self.tm.chaos.clamp(0.0, 1.0);
        self.tm.step_count = self.tm.step_count.clamp(1, 16);
        self.tm.step_smooth = self.tm.step_smooth.clamp(0.0, 1.0);
        self.tm.tm2_rate_hz = self.tm.tm2_rate_hz.clamp(0.01, 2.0);
        self.tm.tm2_shape = self.tm.tm2_shape.clamp(0, 5);
        self.tm.tm2_depth = self.tm.tm2_depth.clamp(0.0, 1.0);
        // TcParams
        self.tc.amount = self.tc.amount.clamp(0.0, 1.0);
        self.tc.freeze_amount = self.tc.freeze_amount.clamp(0.0, 1.0);
        self.tc.time = self.tc.time.clamp(0.0, 1.0);
        self.tc.feedback = self.tc.feedback.clamp(0.0, 0.95);
        self.tc.diffusion = self.tc.diffusion.clamp(0.0, 1.0);
        self.tc.damping = self.tc.damping.clamp(0.0, 1.0);
        self.tc.pitch_drift = self.tc.pitch_drift.clamp(0.0, 1.0);
        self.tc.pitch_quantize = self.tc.pitch_quantize.clamp(0, 3);
        self.tc.pulse_division = self.tc.pulse_division.clamp(0, 8);
        self.tc.pulse_depth = self.tc.pulse_depth.clamp(0.0, 1.0);
        self.tc.blur = self.tc.blur.clamp(0.0, 1.0);
        self.tc.mix = self.tc.mix.clamp(0.0, 1.0);
        self.tc.routing = self.tc.routing.clamp(0, 2);
        // ChainParams
        self.chain.drive = self.chain.drive.clamp(0.0, 1.0);
        self.chain.tone = self.chain.tone.clamp(-1.0, 1.0);
        self.chain.eq_low_db = self.chain.eq_low_db.clamp(-12.0, 12.0);
        self.chain.eq_mid_db = self.chain.eq_mid_db.clamp(-12.0, 12.0);
        self.chain.eq_high_db = self.chain.eq_high_db.clamp(-12.0, 12.0);
        self.chain.chorus_rate = self.chain.chorus_rate.clamp(0.05, 8.0);
        self.chain.chorus_depth = self.chain.chorus_depth.clamp(0.0, 1.0);
        self.chain.chorus_mix = self.chain.chorus_mix.clamp(0.0, 1.0);
        self.chain.reverb_mode = self.chain.reverb_mode.clamp(0, 2);
        self.chain.reverb_size = self.chain.reverb_size.clamp(0.0, 1.0);
        self.chain.reverb_decay_s = self.chain.reverb_decay_s.clamp(0.2, 20.0);
        self.chain.reverb_damping = self.chain.reverb_damping.clamp(0.0, 1.0);
        self.chain.reverb_predelay_ms = self.chain.reverb_predelay_ms.clamp(0.0, 200.0);
        self.chain.reverb_mix = self.chain.reverb_mix.clamp(0.0, 1.0);
        self.chain.reverb_width = self.chain.reverb_width.clamp(0.0, 1.0);
        // AdvParams
        self.adv.oversample = self.adv.oversample.clamp(0, 2);
        self.adv.quality = self.adv.quality.clamp(0, 2);
        self.adv.rng_seed = self.adv.rng_seed.clamp(0, 65535);
        self.adv.resonator_modes = self.adv.resonator_modes.clamp(4, 16);
        self.adv.smoothing_ms = self.adv.smoothing_ms.clamp(1.0, 100.0);
        self.adv.phase_random = self.adv.phase_random.clamp(0.0, 1.0);
        self.adv.voice_steal_mode = self.adv.voice_steal_mode.clamp(0, 2);
        self.adv.midi_channel = self.adv.midi_channel.clamp(0, 16);
        self.adv.osc_drift = self.adv.osc_drift.clamp(0.0, 1.0);
        // Identity params
        self.identity.fracture = self.identity.fracture.clamp(0.0, 1.0);
        self.identity.shatter = self.identity.shatter.clamp(0.0, 1.0);
        self.identity.density = self.identity.density.clamp(0.0, 1.0);
        self.identity.instability = self.identity.instability.clamp(0.0, 1.0);
        self.identity.metallic = self.identity.metallic.clamp(0.0, 1.0);
        self.identity.suction = self.identity.suction.clamp(0.0, 1.0);
        self.identity.tearing = self.identity.tearing.clamp(0.0, 1.0);
        self.identity.collapse = self.identity.collapse.clamp(0.0, 1.0);
        self.identity.evolution = self.identity.evolution.clamp(0.0, 1.0);
        self.identity.void = self.identity.void.clamp(0.0, 1.0);
        self.identity.resonance = self.identity.resonance.clamp(0.0, 1.0);
        self.main.aftertouch = self.main.aftertouch.clamp(0.0, 1.0);
        self.main.modwheel = self.main.modwheel.clamp(0.0, 1.0);
        self.main.timbre = self.main.timbre.clamp(0.0, 1.0);
    }

    /// Reads one frozen parameter by stable ID.
    ///
    /// Returns `None` for unknown IDs. Used by preset validation and tests;
    /// not called on the audio hot path.
    #[must_use]
    pub fn param_value(&self, id: &str) -> Option<f32> {
        Some(match id {
            "master_gain" => self.main.master_gain,
            "master_width" => self.main.master_width,
            "limiter_on" => u8::from(self.main.limiter_on) as f32,
            "limiter_ceiling_db" => self.main.limiter_ceiling_db,
            "voice_mode" => self.main.voice_mode as f32,
            "voice_count" => self.main.voice_count as f32,
            "glide_ms" => self.main.glide_ms,
            "pitch_bend_range" => self.main.pitch_bend_range,
            "tuning_ref_hz" => self.main.tuning_ref_hz,
            "key_track" => self.main.key_track,
            "velocity_sens" => self.main.velocity_sens,
            "aftertouch_vca" => self.main.aftertouch_vca,
            "aftertouch_resonance" => self.main.aftertouch_resonance,
            "aftertouch_collapse" => self.main.aftertouch_collapse,
            "modwheel_collapse" => self.main.modwheel_collapse,
            "macro_fracture" => self.main.macro_fracture,
            "macro_resonance" => self.main.macro_resonance,
            "macro_atmosphere" => self.main.macro_atmosphere,
            "macro_collapse" => self.main.macro_collapse,
            "macro_motion" => self.main.macro_motion,
            "macro_tone" => self.main.macro_tone,
            "df_on" => u8::from(self.df.on) as f32,
            "df_level" => self.df.level,
            "df_pitch" => self.df.pitch,
            "df_fine" => self.df.fine,
            "df_wave" => self.df.wave as f32,
            "df_pulse_width" => self.df.pulse_width,
            "df_fracture" => self.df.fracture,
            "df_fold" => self.df.fold,
            "df_detune" => self.df.detune,
            "df_phase" => self.df.phase,
            "df_sub_level" => self.df.sub_level,
            "df_sub_octave" => self.df.sub_octave as f32,
            "df_noise_level" => self.df.noise_level,
            "df_noise_color" => self.df.noise_color as f32,
            "df_drive" => self.df.drive,
            "cr_on" => u8::from(self.cr.on) as f32,
            "cr_level" => self.cr.level,
            "cr_pitch" => self.cr.pitch,
            "cr_material" => self.cr.material as f32,
            "cr_decay_s" => self.cr.decay_s,
            "cr_damping" => self.cr.damping,
            "cr_brightness" => self.cr.brightness,
            "cr_inharmonic" => self.cr.inharmonic,
            "cr_excitation" => self.cr.excitation,
            "cr_bow" => self.cr.bow,
            "cr_stretch" => self.cr.stretch,
            "cr_spread" => self.cr.spread,
            "cr_resonance" => self.cr.resonance,
            "cr_key_track" => self.cr.key_track,
            "ca_on" => u8::from(self.ca.on) as f32,
            "ca_level" => self.ca.level,
            "ca_pitch" => self.ca.pitch,
            "ca_detune" => self.ca.detune,
            "ca_voices" => self.ca.voices as f32,
            "ca_formant" => self.ca.formant,
            "ca_air" => self.ca.air,
            "ca_noise" => self.ca.noise,
            "ca_evolution" => self.ca.evolution,
            "ca_spread" => self.ca.spread,
            "ca_choir" => self.ca.choir,
            "ca_octave_mix" => self.ca.octave_mix,
            "ca_phase" => self.ca.phase,
            "pt_on" => u8::from(self.pt.on) as f32,
            "pt_level" => self.pt.level,
            "pt_character" => self.pt.character as f32,
            "pt_decay_ms" => self.pt.decay_ms,
            "pt_tone" => self.pt.tone,
            "pt_velocity" => self.pt.velocity,
            "pt_random" => self.pt.random,
            "pt_resonator_send" => self.pt.resonator_send,
            "pt_direct_send" => self.pt.direct_send,
            "tm_on" => u8::from(self.tm.on) as f32,
            "tm_rate_hz" => self.tm.rate_hz,
            "tm_sync" => u8::from(self.tm.sync) as f32,
            "tm_division" => self.tm.division as f32,
            "tm_shape" => self.tm.shape as f32,
            "tm_phase" => self.tm.phase,
            "tm_pitch_depth" => self.tm.pitch_depth,
            "tm_cutoff_depth" => self.tm.cutoff_depth,
            "tm_resonance_depth" => self.tm.resonance_depth,
            "tm_pan_depth" => self.tm.pan_depth,
            "tm_collapse_depth" => self.tm.collapse_depth,
            "tm_chaos" => self.tm.chaos,
            "tm_step_count" => self.tm.step_count as f32,
            "tm_step_smooth" => self.tm.step_smooth,
            "tm_per_voice" => u8::from(self.tm.per_voice) as f32,
            "tm2_rate_hz" => self.tm.tm2_rate_hz,
            "tm2_shape" => self.tm.tm2_shape as f32,
            "tm2_depth" => self.tm.tm2_depth,
            "tc_on" => u8::from(self.tc.on) as f32,
            "tc_amount" => self.tc.amount,
            "tc_freeze" => u8::from(self.tc.freeze) as f32,
            "tc_freeze_amount" => self.tc.freeze_amount,
            "tc_time" => self.tc.time,
            "tc_feedback" => self.tc.feedback,
            "tc_diffusion" => self.tc.diffusion,
            "tc_damping" => self.tc.damping,
            "tc_pitch_drift" => self.tc.pitch_drift,
            "tc_pitch_quantize" => self.tc.pitch_quantize as f32,
            "tc_pulse_division" => self.tc.pulse_division as f32,
            "tc_pulse_depth" => self.tc.pulse_depth,
            "tc_blur" => self.tc.blur,
            "tc_mix" => self.tc.mix,
            "tc_routing" => self.tc.routing as f32,
            "chain_drive" => self.chain.drive,
            "chain_tone" => self.chain.tone,
            "chain_eq_low_db" => self.chain.eq_low_db,
            "chain_eq_mid_db" => self.chain.eq_mid_db,
            "chain_eq_high_db" => self.chain.eq_high_db,
            "chorus_on" => u8::from(self.chain.chorus_on) as f32,
            "chorus_rate" => self.chain.chorus_rate,
            "chorus_depth" => self.chain.chorus_depth,
            "chorus_mix" => self.chain.chorus_mix,
            "reverb_on" => u8::from(self.chain.reverb_on) as f32,
            "reverb_mode" => self.chain.reverb_mode as f32,
            "reverb_size" => self.chain.reverb_size,
            "reverb_decay_s" => self.chain.reverb_decay_s,
            "reverb_damping" => self.chain.reverb_damping,
            "reverb_predelay_ms" => self.chain.reverb_predelay_ms,
            "reverb_mix" => self.chain.reverb_mix,
            "reverb_width" => self.chain.reverb_width,
            "oversample" => self.adv.oversample as f32,
            "quality" => self.adv.quality as f32,
            "rng_seed" => self.adv.rng_seed as f32,
            "resonator_modes" => self.adv.resonator_modes as f32,
            "smoothing_ms" => self.adv.smoothing_ms,
            "dc_block_on" => u8::from(self.adv.dc_block_on) as f32,
            "phase_random" => self.adv.phase_random,
            "voice_steal_mode" => self.adv.voice_steal_mode as f32,
            "mono_retrigger" => u8::from(self.adv.mono_retrigger) as f32,
            "midi_channel" => self.adv.midi_channel as f32,
            "osc_drift" => self.adv.osc_drift,
            "id_fracture" => self.identity.fracture,
            "id_shatter" => self.identity.shatter,
            "id_density" => self.identity.density,
            "id_instability" => self.identity.instability,
            "id_metallic" => self.identity.metallic,
            "id_suction" => self.identity.suction,
            "id_tearing" => self.identity.tearing,
            "id_collapse" => self.identity.collapse,
            "id_evolution" => self.identity.evolution,
            "id_void" => self.identity.void,
            "id_resonance" => self.identity.resonance,
            _ => return None,
        })
    }
}

/// `#[derive(Params)]` root for the plugin wrapper (§8.8).
///
/// Exactly 144 fields carry a stable `#[id]`; none of them may be renamed or
/// reused after the M1 gate.
#[derive(Params)]
pub struct FractureParamsNicePlug {
    /// `master_gain` — Master.
    #[id = "master_gain"]
    pub master_gain: FloatParam,
    /// `master_width` — Width.
    #[id = "master_width"]
    pub master_width: FloatParam,
    /// `limiter_on` — Limiter.
    #[id = "limiter_on"]
    pub limiter_on: BoolParam,
    /// `limiter_ceiling_db` — Ceiling.
    #[id = "limiter_ceiling_db"]
    pub limiter_ceiling_db: FloatParam,
    /// `voice_mode` — Voice Mode.
    #[id = "voice_mode"]
    pub voice_mode: IntParam,
    /// `voice_count` — Voices.
    #[id = "voice_count"]
    pub voice_count: IntParam,
    /// `glide_ms` — Glide.
    #[id = "glide_ms"]
    pub glide_ms: FloatParam,
    /// `pitch_bend_range` — Bend Range.
    #[id = "pitch_bend_range"]
    pub pitch_bend_range: FloatParam,
    /// `tuning_ref_hz` — Tuning.
    #[id = "tuning_ref_hz"]
    pub tuning_ref_hz: FloatParam,
    /// `key_track` — Key Track.
    #[id = "key_track"]
    pub key_track: FloatParam,
    /// `velocity_sens` — Velocity.
    #[id = "velocity_sens"]
    pub velocity_sens: FloatParam,
    /// `aftertouch_vca` — AT to VCA.
    #[id = "aftertouch_vca"]
    pub aftertouch_vca: FloatParam,
    /// `aftertouch_resonance` — AT to Reso.
    #[id = "aftertouch_resonance"]
    pub aftertouch_resonance: FloatParam,
    /// `aftertouch_collapse` — AT to Collapse.
    #[id = "aftertouch_collapse"]
    pub aftertouch_collapse: FloatParam,
    /// `modwheel_collapse` — MW to Collapse.
    #[id = "modwheel_collapse"]
    pub modwheel_collapse: FloatParam,
    /// `macro_fracture` — Macro Fracture.
    #[id = "macro_fracture"]
    pub macro_fracture: FloatParam,
    /// `macro_resonance` — Macro Resonance.
    #[id = "macro_resonance"]
    pub macro_resonance: FloatParam,
    /// `macro_atmosphere` — Macro Atmosphere.
    #[id = "macro_atmosphere"]
    pub macro_atmosphere: FloatParam,
    /// `macro_collapse` — Macro Collapse.
    #[id = "macro_collapse"]
    pub macro_collapse: FloatParam,
    /// `macro_motion` — Macro Motion.
    #[id = "macro_motion"]
    pub macro_motion: FloatParam,
    /// `macro_tone` — Macro Tone.
    #[id = "macro_tone"]
    pub macro_tone: FloatParam,
    /// `df_on` — DF On.
    #[id = "df_on"]
    pub df_on: BoolParam,
    /// `df_level` — DF Level.
    #[id = "df_level"]
    pub df_level: FloatParam,
    /// `df_pitch` — DF Pitch.
    #[id = "df_pitch"]
    pub df_pitch: FloatParam,
    /// `df_fine` — DF Fine.
    #[id = "df_fine"]
    pub df_fine: FloatParam,
    /// `df_wave` — DF Wave.
    #[id = "df_wave"]
    pub df_wave: IntParam,
    /// `df_pulse_width` — DF Width.
    #[id = "df_pulse_width"]
    pub df_pulse_width: FloatParam,
    /// `df_fracture` — Fracture.
    #[id = "df_fracture"]
    pub df_fracture: FloatParam,
    /// `df_fold` — Fold.
    #[id = "df_fold"]
    pub df_fold: FloatParam,
    /// `df_detune` — DF Detune.
    #[id = "df_detune"]
    pub df_detune: FloatParam,
    /// `df_phase` — DF Phase.
    #[id = "df_phase"]
    pub df_phase: FloatParam,
    /// `df_sub_level` — Sub.
    #[id = "df_sub_level"]
    pub df_sub_level: FloatParam,
    /// `df_sub_octave` — Sub Oct.
    #[id = "df_sub_octave"]
    pub df_sub_octave: IntParam,
    /// `df_noise_level` — DF Noise.
    #[id = "df_noise_level"]
    pub df_noise_level: FloatParam,
    /// `df_noise_color` — Noise Color.
    #[id = "df_noise_color"]
    pub df_noise_color: IntParam,
    /// `df_drive` — DF Drive.
    #[id = "df_drive"]
    pub df_drive: FloatParam,
    /// `cr_on` — CR On.
    #[id = "cr_on"]
    pub cr_on: BoolParam,
    /// `cr_level` — CR Level.
    #[id = "cr_level"]
    pub cr_level: FloatParam,
    /// `cr_pitch` — CR Pitch.
    #[id = "cr_pitch"]
    pub cr_pitch: FloatParam,
    /// `cr_material` — Material.
    #[id = "cr_material"]
    pub cr_material: IntParam,
    /// `cr_decay_s` — Decay.
    #[id = "cr_decay_s"]
    pub cr_decay_s: FloatParam,
    /// `cr_damping` — Damping.
    #[id = "cr_damping"]
    pub cr_damping: FloatParam,
    /// `cr_brightness` — Brightness.
    #[id = "cr_brightness"]
    pub cr_brightness: FloatParam,
    /// `cr_inharmonic` — Inharmonic.
    #[id = "cr_inharmonic"]
    pub cr_inharmonic: FloatParam,
    /// `cr_excitation` — Excitation.
    #[id = "cr_excitation"]
    pub cr_excitation: FloatParam,
    /// `cr_bow` — Bow.
    #[id = "cr_bow"]
    pub cr_bow: FloatParam,
    /// `cr_stretch` — Stretch.
    #[id = "cr_stretch"]
    pub cr_stretch: FloatParam,
    /// `cr_spread` — Spread.
    #[id = "cr_spread"]
    pub cr_spread: FloatParam,
    /// `cr_resonance` — Resonance.
    #[id = "cr_resonance"]
    pub cr_resonance: FloatParam,
    /// `cr_key_track` — CR Key Track.
    #[id = "cr_key_track"]
    pub cr_key_track: FloatParam,
    /// `ca_on` — CA On.
    #[id = "ca_on"]
    pub ca_on: BoolParam,
    /// `ca_level` — CA Level.
    #[id = "ca_level"]
    pub ca_level: FloatParam,
    /// `ca_pitch` — CA Pitch.
    #[id = "ca_pitch"]
    pub ca_pitch: FloatParam,
    /// `ca_detune` — CA Detune.
    #[id = "ca_detune"]
    pub ca_detune: FloatParam,
    /// `ca_voices` — Air Voices.
    #[id = "ca_voices"]
    pub ca_voices: IntParam,
    /// `ca_formant` — Formant.
    #[id = "ca_formant"]
    pub ca_formant: FloatParam,
    /// `ca_air` — Air.
    #[id = "ca_air"]
    pub ca_air: FloatParam,
    /// `ca_noise` — CA Noise.
    #[id = "ca_noise"]
    pub ca_noise: FloatParam,
    /// `ca_evolution` — Evolution.
    #[id = "ca_evolution"]
    pub ca_evolution: FloatParam,
    /// `ca_spread` — CA Spread.
    #[id = "ca_spread"]
    pub ca_spread: FloatParam,
    /// `ca_choir` — Choir.
    #[id = "ca_choir"]
    pub ca_choir: FloatParam,
    /// `ca_octave_mix` — Octave.
    #[id = "ca_octave_mix"]
    pub ca_octave_mix: FloatParam,
    /// `ca_phase` — CA Phase.
    #[id = "ca_phase"]
    pub ca_phase: FloatParam,
    /// `pt_on` — PT On.
    #[id = "pt_on"]
    pub pt_on: BoolParam,
    /// `pt_level` — PT Level.
    #[id = "pt_level"]
    pub pt_level: FloatParam,
    /// `pt_character` — Character.
    #[id = "pt_character"]
    pub pt_character: IntParam,
    /// `pt_decay_ms` — PT Decay.
    #[id = "pt_decay_ms"]
    pub pt_decay_ms: FloatParam,
    /// `pt_tone` — PT Tone.
    #[id = "pt_tone"]
    pub pt_tone: FloatParam,
    /// `pt_velocity` — PT Velocity.
    #[id = "pt_velocity"]
    pub pt_velocity: FloatParam,
    /// `pt_random` — PT Random.
    #[id = "pt_random"]
    pub pt_random: FloatParam,
    /// `pt_resonator_send` — PT to CR.
    #[id = "pt_resonator_send"]
    pub pt_resonator_send: FloatParam,
    /// `pt_direct_send` — PT Direct.
    #[id = "pt_direct_send"]
    pub pt_direct_send: FloatParam,
    /// `tm_on` — TM On.
    #[id = "tm_on"]
    pub tm_on: BoolParam,
    /// `tm_rate_hz` — Rate.
    #[id = "tm_rate_hz"]
    pub tm_rate_hz: FloatParam,
    /// `tm_sync` — Sync.
    #[id = "tm_sync"]
    pub tm_sync: BoolParam,
    /// `tm_division` — Division.
    #[id = "tm_division"]
    pub tm_division: IntParam,
    /// `tm_shape` — Shape.
    #[id = "tm_shape"]
    pub tm_shape: IntParam,
    /// `tm_phase` — Phase.
    #[id = "tm_phase"]
    pub tm_phase: FloatParam,
    /// `tm_pitch_depth` — Pitch Depth.
    #[id = "tm_pitch_depth"]
    pub tm_pitch_depth: FloatParam,
    /// `tm_cutoff_depth` — Cutoff Depth.
    #[id = "tm_cutoff_depth"]
    pub tm_cutoff_depth: FloatParam,
    /// `tm_resonance_depth` — Reso Depth.
    #[id = "tm_resonance_depth"]
    pub tm_resonance_depth: FloatParam,
    /// `tm_pan_depth` — Pan Depth.
    #[id = "tm_pan_depth"]
    pub tm_pan_depth: FloatParam,
    /// `tm_collapse_depth` — Collapse Depth.
    #[id = "tm_collapse_depth"]
    pub tm_collapse_depth: FloatParam,
    /// `tm_chaos` — Chaos.
    #[id = "tm_chaos"]
    pub tm_chaos: FloatParam,
    /// `tm_step_count` — Steps.
    #[id = "tm_step_count"]
    pub tm_step_count: IntParam,
    /// `tm_step_smooth` — Step Smooth.
    #[id = "tm_step_smooth"]
    pub tm_step_smooth: FloatParam,
    /// `tm_per_voice` — Per Voice.
    #[id = "tm_per_voice"]
    pub tm_per_voice: BoolParam,
    /// `tm2_rate_hz` — Drift Rate.
    #[id = "tm2_rate_hz"]
    pub tm2_rate_hz: FloatParam,
    /// `tm2_shape` — Drift Shape.
    #[id = "tm2_shape"]
    pub tm2_shape: IntParam,
    /// `tm2_depth` — Drift Depth.
    #[id = "tm2_depth"]
    pub tm2_depth: FloatParam,
    /// `tc_on` — TC On.
    #[id = "tc_on"]
    pub tc_on: BoolParam,
    /// `tc_amount` — Collapse.
    #[id = "tc_amount"]
    pub tc_amount: FloatParam,
    /// `tc_freeze` — Freeze.
    #[id = "tc_freeze"]
    pub tc_freeze: BoolParam,
    /// `tc_freeze_amount` — Freeze Amount.
    #[id = "tc_freeze_amount"]
    pub tc_freeze_amount: FloatParam,
    /// `tc_time` — Time.
    #[id = "tc_time"]
    pub tc_time: FloatParam,
    /// `tc_feedback` — Feedback.
    #[id = "tc_feedback"]
    pub tc_feedback: FloatParam,
    /// `tc_diffusion` — Diffusion.
    #[id = "tc_diffusion"]
    pub tc_diffusion: FloatParam,
    /// `tc_damping` — Damping.
    #[id = "tc_damping"]
    pub tc_damping: FloatParam,
    /// `tc_pitch_drift` — Pitch Drift.
    #[id = "tc_pitch_drift"]
    pub tc_pitch_drift: FloatParam,
    /// `tc_pitch_quantize` — Quantize.
    #[id = "tc_pitch_quantize"]
    pub tc_pitch_quantize: IntParam,
    /// `tc_pulse_division` — Pulse Div.
    #[id = "tc_pulse_division"]
    pub tc_pulse_division: IntParam,
    /// `tc_pulse_depth` — Pulse Depth.
    #[id = "tc_pulse_depth"]
    pub tc_pulse_depth: FloatParam,
    /// `tc_blur` — Blur.
    #[id = "tc_blur"]
    pub tc_blur: FloatParam,
    /// `tc_mix` — Mix.
    #[id = "tc_mix"]
    pub tc_mix: FloatParam,
    /// `tc_routing` — Routing.
    #[id = "tc_routing"]
    pub tc_routing: IntParam,
    /// `chain_drive` — Drive.
    #[id = "chain_drive"]
    pub chain_drive: FloatParam,
    /// `chain_tone` — Tone.
    #[id = "chain_tone"]
    pub chain_tone: FloatParam,
    /// `chain_eq_low_db` — EQ Low.
    #[id = "chain_eq_low_db"]
    pub chain_eq_low_db: FloatParam,
    /// `chain_eq_mid_db` — EQ Mid.
    #[id = "chain_eq_mid_db"]
    pub chain_eq_mid_db: FloatParam,
    /// `chain_eq_high_db` — EQ High.
    #[id = "chain_eq_high_db"]
    pub chain_eq_high_db: FloatParam,
    /// `chorus_on` — Chorus.
    #[id = "chorus_on"]
    pub chorus_on: BoolParam,
    /// `chorus_rate` — Chorus Rate.
    #[id = "chorus_rate"]
    pub chorus_rate: FloatParam,
    /// `chorus_depth` — Chorus Depth.
    #[id = "chorus_depth"]
    pub chorus_depth: FloatParam,
    /// `chorus_mix` — Chorus Mix.
    #[id = "chorus_mix"]
    pub chorus_mix: FloatParam,
    /// `reverb_on` — Reverb.
    #[id = "reverb_on"]
    pub reverb_on: BoolParam,
    /// `reverb_mode` — Reverb Mode.
    #[id = "reverb_mode"]
    pub reverb_mode: IntParam,
    /// `reverb_size` — Reverb Size.
    #[id = "reverb_size"]
    pub reverb_size: FloatParam,
    /// `reverb_decay_s` — Reverb Decay.
    #[id = "reverb_decay_s"]
    pub reverb_decay_s: FloatParam,
    /// `reverb_damping` — Reverb Damp.
    #[id = "reverb_damping"]
    pub reverb_damping: FloatParam,
    /// `reverb_predelay_ms` — Pre-Delay.
    #[id = "reverb_predelay_ms"]
    pub reverb_predelay_ms: FloatParam,
    /// `reverb_mix` — Reverb Mix.
    #[id = "reverb_mix"]
    pub reverb_mix: FloatParam,
    /// `reverb_width` — Reverb Width.
    #[id = "reverb_width"]
    pub reverb_width: FloatParam,
    /// `oversample` — Oversample.
    #[id = "oversample"]
    pub oversample: IntParam,
    /// `quality` — Quality.
    #[id = "quality"]
    pub quality: IntParam,
    /// `rng_seed` — RNG Seed.
    #[id = "rng_seed"]
    pub rng_seed: IntParam,
    /// `resonator_modes` — Modes.
    #[id = "resonator_modes"]
    pub resonator_modes: IntParam,
    /// `smoothing_ms` — Smoothing.
    #[id = "smoothing_ms"]
    pub smoothing_ms: FloatParam,
    /// `dc_block_on` — DC Block.
    #[id = "dc_block_on"]
    pub dc_block_on: BoolParam,
    /// `phase_random` — Phase Random.
    #[id = "phase_random"]
    pub phase_random: FloatParam,
    /// `voice_steal_mode` — Steal Mode.
    #[id = "voice_steal_mode"]
    pub voice_steal_mode: IntParam,
    /// `mono_retrigger` — Mono Retrig.
    #[id = "mono_retrigger"]
    pub mono_retrigger: BoolParam,
    /// `midi_channel` — MIDI Channel.
    #[id = "midi_channel"]
    pub midi_channel: IntParam,
    /// `osc_drift` — Osc Drift.
    #[id = "osc_drift"]
    pub osc_drift: FloatParam,
    /// `id_fracture` — Fracture.
    #[id = "id_fracture"]
    pub id_fracture: FloatParam,
    /// `id_shatter` — Shatter.
    #[id = "id_shatter"]
    pub id_shatter: FloatParam,
    /// `id_density` — Density.
    #[id = "id_density"]
    pub id_density: FloatParam,
    /// `id_instability` — Instability.
    #[id = "id_instability"]
    pub id_instability: FloatParam,
    /// `id_metallic` — Metallic.
    #[id = "id_metallic"]
    pub id_metallic: FloatParam,
    /// `id_suction` — Suction.
    #[id = "id_suction"]
    pub id_suction: FloatParam,
    /// `id_tearing` — Tearing.
    #[id = "id_tearing"]
    pub id_tearing: FloatParam,
    /// `id_collapse` — Collapse.
    #[id = "id_collapse"]
    pub id_collapse: FloatParam,
    /// `id_evolution` — Evolution.
    #[id = "id_evolution"]
    pub id_evolution: FloatParam,
    /// `id_void` — Void.
    #[id = "id_void"]
    pub id_void: FloatParam,
    /// `id_resonance` — Resonance.
    #[id = "id_resonance"]
    pub id_resonance: FloatParam,
}

impl Default for FractureParamsNicePlug {
    fn default() -> Self {
        Self {
            master_gain: float_param("Master", -6.0, -60.0, 12.0, ParamUnit::Db),
            master_width: float_param("Width", 1.0, 0.0, 2.0, ParamUnit::Ratio),
            limiter_on: bool_param("Limiter", true),
            limiter_ceiling_db: float_param("Ceiling", -1.0, -12.0, 0.0, ParamUnit::Db),
            voice_mode: enum_param("Voice Mode", 0, 0, 2, label_voice_mode),
            voice_count: int_param("Voices", 16, 1, 16, ParamUnit::Voices),
            glide_ms: float_param("Glide", 0.0, 0.0, 2000.0, ParamUnit::Ms),
            pitch_bend_range: float_param("Bend Range", 2.0, 0.0, 24.0, ParamUnit::Semitone),
            tuning_ref_hz: float_param("Tuning", 440.0, 415.0, 465.0, ParamUnit::Hz),
            key_track: float_param("Key Track", 0.5, 0.0, 1.0, ParamUnit::Percent),
            velocity_sens: float_param("Velocity", 0.65, 0.0, 1.0, ParamUnit::Percent),
            aftertouch_vca: float_param("AT → VCA", 0.2, 0.0, 1.0, ParamUnit::Percent),
            aftertouch_resonance: float_param("AT → Reso", 0.35, 0.0, 1.0, ParamUnit::Percent),
            aftertouch_collapse: float_param("AT → Collapse", 0.0, 0.0, 1.0, ParamUnit::Percent),
            modwheel_collapse: float_param("MW → Collapse", 0.0, 0.0, 1.0, ParamUnit::Percent),
            macro_fracture: float_param("Macro Fracture", 0.5, 0.0, 1.0, ParamUnit::Percent),
            macro_resonance: float_param("Macro Resonance", 0.5, 0.0, 1.0, ParamUnit::Percent),
            macro_atmosphere: float_param("Macro Atmosphere", 0.5, 0.0, 1.0, ParamUnit::Percent),
            macro_collapse: float_param("Macro Collapse", 0.5, 0.0, 1.0, ParamUnit::Percent),
            macro_motion: float_param("Macro Motion", 0.5, 0.0, 1.0, ParamUnit::Percent),
            macro_tone: float_param("Macro Tone", 0.5, 0.0, 1.0, ParamUnit::Percent),
            df_on: bool_param("DF On", true),
            df_level: float_param("DF Level", 0.7, 0.0, 1.0, ParamUnit::Percent),
            df_pitch: float_param("DF Pitch", 0.0, -24.0, 24.0, ParamUnit::Semitone),
            df_fine: float_param("DF Fine", 0.0, -100.0, 100.0, ParamUnit::Cent),
            df_wave: enum_param("DF Wave", 0, 0, 5, label_df_wave),
            df_pulse_width: float_param("DF Width", 0.5, 0.05, 0.95, ParamUnit::Percent),
            df_fracture: float_param("Fracture", 0.15, 0.0, 1.0, ParamUnit::Percent),
            df_fold: float_param("Fold", 0.0, 0.0, 1.0, ParamUnit::Percent),
            df_detune: float_param("DF Detune", 7.0, 0.0, 50.0, ParamUnit::Cent),
            df_phase: float_param("DF Phase", 0.0, 0.0, 1.0, ParamUnit::Percent),
            df_sub_level: float_param("Sub", 0.0, 0.0, 1.0, ParamUnit::Percent),
            df_sub_octave: int_param("Sub Oct", 1, 1, 2, ParamUnit::Octave),
            df_noise_level: float_param("DF Noise", 0.0, 0.0, 1.0, ParamUnit::Percent),
            df_noise_color: enum_param("Noise Color", 0, 0, 1, label_df_noise_color),
            df_drive: float_param("DF Drive", 0.2, 0.0, 1.0, ParamUnit::Percent),
            cr_on: bool_param("CR On", true),
            cr_level: float_param("CR Level", 0.5, 0.0, 1.0, ParamUnit::Percent),
            cr_pitch: float_param("CR Pitch", 0.0, -24.0, 24.0, ParamUnit::Semitone),
            cr_material: enum_param("Material", 0, 0, 4, label_cr_material),
            cr_decay_s: float_param("Decay", 3.0, 0.05, 20.0, ParamUnit::Seconds),
            cr_damping: float_param("Damping", 0.35, 0.0, 1.0, ParamUnit::Percent),
            cr_brightness: float_param("Brightness", 0.5, 0.0, 1.0, ParamUnit::Percent),
            cr_inharmonic: float_param("Inharmonic", 0.25, 0.0, 1.0, ParamUnit::Percent),
            cr_excitation: float_param("Excitation", 0.6, 0.0, 1.0, ParamUnit::Percent),
            cr_bow: float_param("Bow", 0.0, 0.0, 1.0, ParamUnit::Percent),
            cr_stretch: float_param("Stretch", 1.0, 0.5, 2.0, ParamUnit::Ratio),
            cr_spread: float_param("Spread", 0.5, 0.0, 1.0, ParamUnit::Percent),
            cr_resonance: float_param("Resonance", 0.5, 0.0, 1.0, ParamUnit::Percent),
            cr_key_track: float_param("CR Key Track", 0.7, 0.0, 1.0, ParamUnit::Percent),
            ca_on: bool_param("CA On", true),
            ca_level: float_param("CA Level", 0.2, 0.0, 1.0, ParamUnit::Percent),
            ca_pitch: float_param("CA Pitch", 0.0, -24.0, 24.0, ParamUnit::Semitone),
            ca_detune: float_param("CA Detune", 12.0, 0.0, 50.0, ParamUnit::Cent),
            ca_voices: int_param("Air Voices", 2, 1, 4, ParamUnit::Voices),
            ca_formant: float_param("Formant", 0.3, 0.0, 1.0, ParamUnit::Percent),
            ca_air: float_param("Air", 0.5, 0.0, 1.0, ParamUnit::Percent),
            ca_noise: float_param("CA Noise", 0.2, 0.0, 1.0, ParamUnit::Percent),
            ca_evolution: float_param("Evolution", 0.3, 0.0, 1.0, ParamUnit::Percent),
            ca_spread: float_param("CA Spread", 0.6, 0.0, 1.0, ParamUnit::Percent),
            ca_choir: float_param("Choir", 0.0, 0.0, 1.0, ParamUnit::Percent),
            ca_octave_mix: float_param("Octave", 0.0, 0.0, 1.0, ParamUnit::Percent),
            ca_phase: float_param("CA Phase", 0.0, 0.0, 1.0, ParamUnit::Percent),
            pt_on: bool_param("PT On", true),
            pt_level: float_param("PT Level", 0.4, 0.0, 1.0, ParamUnit::Percent),
            pt_character: enum_param("Character", 0, 0, 4, label_pt_character),
            pt_decay_ms: float_param("PT Decay", 180.0, 1.0, 2000.0, ParamUnit::Ms),
            pt_tone: float_param("PT Tone", 0.5, 0.0, 1.0, ParamUnit::Percent),
            pt_velocity: float_param("PT Velocity", 0.6, 0.0, 1.0, ParamUnit::Percent),
            pt_random: float_param("PT Random", 0.1, 0.0, 1.0, ParamUnit::Percent),
            pt_resonator_send: float_param("PT → CR", 0.7, 0.0, 1.0, ParamUnit::Percent),
            pt_direct_send: float_param("PT Direct", 0.3, 0.0, 1.0, ParamUnit::Percent),
            tm_on: bool_param("TM On", true),
            tm_rate_hz: float_param("Rate", 0.5, 0.01, 20.0, ParamUnit::Hz),
            tm_sync: bool_param("Sync", true),
            tm_division: enum_param("Division", 3, 0, 8, label_division),
            tm_shape: enum_param("Shape", 0, 0, 5, label_lfo_shape),
            tm_phase: float_param("Phase", 0.0, 0.0, 1.0, ParamUnit::Percent),
            tm_pitch_depth: float_param("Pitch Depth", 0.08, 0.0, 1.0, ParamUnit::Percent),
            tm_cutoff_depth: float_param("Cutoff Depth", 0.15, 0.0, 1.0, ParamUnit::Percent),
            tm_resonance_depth: float_param("Reso Depth", 0.1, 0.0, 1.0, ParamUnit::Percent),
            tm_pan_depth: float_param("Pan Depth", 0.2, 0.0, 1.0, ParamUnit::Percent),
            tm_collapse_depth: float_param("Collapse Depth", 0.15, 0.0, 1.0, ParamUnit::Percent),
            tm_chaos: float_param("Chaos", 0.1, 0.0, 1.0, ParamUnit::Percent),
            tm_step_count: int_param("Steps", 8, 1, 16, ParamUnit::Steps),
            tm_step_smooth: float_param("Step Smooth", 0.5, 0.0, 1.0, ParamUnit::Percent),
            tm_per_voice: bool_param("Per Voice", true),
            tm2_rate_hz: float_param("Drift Rate", 0.08, 0.01, 2.0, ParamUnit::Hz),
            tm2_shape: enum_param("Drift Shape", 1, 0, 5, label_lfo_shape),
            tm2_depth: float_param("Drift Depth", 0.15, 0.0, 1.0, ParamUnit::Percent),
            tc_on: bool_param("TC On", true),
            tc_amount: float_param("Collapse", 0.25, 0.0, 1.0, ParamUnit::Percent),
            tc_freeze: bool_param("Freeze", false),
            tc_freeze_amount: float_param("Freeze Amount", 0.5, 0.0, 1.0, ParamUnit::Percent),
            tc_time: float_param("Time", 0.35, 0.0, 1.0, ParamUnit::Percent),
            tc_feedback: float_param("Feedback", 0.35, 0.0, 0.95, ParamUnit::Percent),
            tc_diffusion: float_param("Diffusion", 0.4, 0.0, 1.0, ParamUnit::Percent),
            tc_damping: float_param("Damping", 0.5, 0.0, 1.0, ParamUnit::Percent),
            tc_pitch_drift: float_param("Pitch Drift", 0.15, 0.0, 1.0, ParamUnit::Percent),
            tc_pitch_quantize: enum_param("Quantize", 0, 0, 3, label_pitch_quantize),
            tc_pulse_division: enum_param("Pulse Div", 4, 0, 8, label_division),
            tc_pulse_depth: float_param("Pulse Depth", 0.0, 0.0, 1.0, ParamUnit::Percent),
            tc_blur: float_param("Blur", 0.3, 0.0, 1.0, ParamUnit::Percent),
            tc_mix: float_param("Mix", 0.3, 0.0, 1.0, ParamUnit::Percent),
            tc_routing: enum_param("Routing", 0, 0, 2, label_routing),
            chain_drive: float_param("Drive", 0.1, 0.0, 1.0, ParamUnit::Percent),
            chain_tone: float_param("Tone", 0.0, -1.0, 1.0, ParamUnit::Bipolar),
            chain_eq_low_db: float_param("EQ Low", 0.0, -12.0, 12.0, ParamUnit::Db),
            chain_eq_mid_db: float_param("EQ Mid", 0.0, -12.0, 12.0, ParamUnit::Db),
            chain_eq_high_db: float_param("EQ High", 0.0, -12.0, 12.0, ParamUnit::Db),
            chorus_on: bool_param("Chorus", true),
            chorus_rate: float_param("Chorus Rate", 0.4, 0.05, 8.0, ParamUnit::Hz),
            chorus_depth: float_param("Chorus Depth", 0.3, 0.0, 1.0, ParamUnit::Percent),
            chorus_mix: float_param("Chorus Mix", 0.2, 0.0, 1.0, ParamUnit::Percent),
            reverb_on: bool_param("Reverb", true),
            reverb_mode: enum_param("Reverb Mode", 0, 0, 2, label_reverb_mode),
            reverb_size: float_param("Reverb Size", 0.6, 0.0, 1.0, ParamUnit::Percent),
            reverb_decay_s: float_param("Reverb Decay", 4.0, 0.2, 20.0, ParamUnit::Seconds),
            reverb_damping: float_param("Reverb Damp", 0.5, 0.0, 1.0, ParamUnit::Percent),
            reverb_predelay_ms: float_param("Pre-Delay", 20.0, 0.0, 200.0, ParamUnit::Ms),
            reverb_mix: float_param("Reverb Mix", 0.3, 0.0, 1.0, ParamUnit::Percent),
            reverb_width: float_param("Reverb Width", 0.9, 0.0, 1.0, ParamUnit::Percent),
            oversample: enum_param("Oversample", 1, 0, 2, label_oversample),
            quality: enum_param("Quality", 1, 0, 2, label_quality),
            rng_seed: int_param("RNG Seed", 0, 0, 65535, ParamUnit::Int),
            resonator_modes: int_param("Modes", 8, 4, 16, ParamUnit::Modes),
            smoothing_ms: float_param("Smoothing", 12.0, 1.0, 100.0, ParamUnit::Ms),
            dc_block_on: bool_param("DC Block", true),
            phase_random: float_param("Phase Random", 0.4, 0.0, 1.0, ParamUnit::Percent),
            voice_steal_mode: enum_param("Steal Mode", 0, 0, 2, label_steal_mode),
            mono_retrigger: bool_param("Mono Retrig", true),
            midi_channel: int_param("MIDI Channel", 0, 0, 16, ParamUnit::Channel),
            osc_drift: float_param("Osc Drift", 0.15, 0.0, 1.0, ParamUnit::Percent),
            id_fracture: float_param("Fracture", 0.0, 0.0, 1.0, ParamUnit::Percent),
            id_shatter: float_param("Shatter", 0.0, 0.0, 1.0, ParamUnit::Percent),
            id_density: float_param("Density", 0.5, 0.0, 1.0, ParamUnit::Percent),
            id_instability: float_param("Instability", 0.0, 0.0, 1.0, ParamUnit::Percent),
            id_metallic: float_param("Metallic", 0.0, 0.0, 1.0, ParamUnit::Percent),
            id_suction: float_param("Suction", 0.0, 0.0, 1.0, ParamUnit::Percent),
            id_tearing: float_param("Tearing", 0.0, 0.0, 1.0, ParamUnit::Percent),
            id_collapse: float_param("Collapse", 0.0, 0.0, 1.0, ParamUnit::Percent),
            id_evolution: float_param("Evolution", 0.0, 0.0, 1.0, ParamUnit::Percent),
            id_void: float_param("Void", 0.0, 0.0, 1.0, ParamUnit::Percent),
            id_resonance: float_param("Resonance", 0.0, 0.0, 1.0, ParamUnit::Percent),
        }
    }
}

impl FractureParamsNicePlug {
    /// Copies all 144 host values into the flat audio-thread snapshot.
    ///
    /// Live performance fields start neutral; the engine overwrites them from
    /// MIDI events before calling [`FractureParams::effective`].
    #[must_use]
    pub fn snapshot(&self) -> FractureParams {
        FractureParams {
            main: MainParams {
                master_gain: self.master_gain.value(),
                master_width: self.master_width.value(),
                limiter_on: self.limiter_on.value(),
                limiter_ceiling_db: self.limiter_ceiling_db.value(),
                voice_mode: self.voice_mode.value(),
                voice_count: self.voice_count.value(),
                glide_ms: self.glide_ms.value(),
                pitch_bend_range: self.pitch_bend_range.value(),
                tuning_ref_hz: self.tuning_ref_hz.value(),
                key_track: self.key_track.value(),
                velocity_sens: self.velocity_sens.value(),
                aftertouch_vca: self.aftertouch_vca.value(),
                aftertouch_resonance: self.aftertouch_resonance.value(),
                aftertouch_collapse: self.aftertouch_collapse.value(),
                modwheel_collapse: self.modwheel_collapse.value(),
                macro_fracture: self.macro_fracture.value(),
                macro_resonance: self.macro_resonance.value(),
                macro_atmosphere: self.macro_atmosphere.value(),
                macro_collapse: self.macro_collapse.value(),
                macro_motion: self.macro_motion.value(),
                macro_tone: self.macro_tone.value(),
                aftertouch: 0.0,
                modwheel: 0.0,
                timbre: 0.0,
                key_note: -1.0,
            },
            df: DfParams {
                on: self.df_on.value(),
                level: self.df_level.value(),
                pitch: self.df_pitch.value(),
                fine: self.df_fine.value(),
                wave: self.df_wave.value(),
                pulse_width: self.df_pulse_width.value(),
                fracture: self.df_fracture.value(),
                fold: self.df_fold.value(),
                detune: self.df_detune.value(),
                phase: self.df_phase.value(),
                sub_level: self.df_sub_level.value(),
                sub_octave: self.df_sub_octave.value(),
                noise_level: self.df_noise_level.value(),
                noise_color: self.df_noise_color.value(),
                drive: self.df_drive.value(),
            },
            cr: CrParams {
                on: self.cr_on.value(),
                level: self.cr_level.value(),
                pitch: self.cr_pitch.value(),
                material: self.cr_material.value(),
                decay_s: self.cr_decay_s.value(),
                damping: self.cr_damping.value(),
                brightness: self.cr_brightness.value(),
                inharmonic: self.cr_inharmonic.value(),
                excitation: self.cr_excitation.value(),
                bow: self.cr_bow.value(),
                stretch: self.cr_stretch.value(),
                spread: self.cr_spread.value(),
                resonance: self.cr_resonance.value(),
                key_track: self.cr_key_track.value(),
            },
            ca: CaParams {
                on: self.ca_on.value(),
                level: self.ca_level.value(),
                pitch: self.ca_pitch.value(),
                detune: self.ca_detune.value(),
                voices: self.ca_voices.value(),
                formant: self.ca_formant.value(),
                air: self.ca_air.value(),
                noise: self.ca_noise.value(),
                evolution: self.ca_evolution.value(),
                spread: self.ca_spread.value(),
                choir: self.ca_choir.value(),
                octave_mix: self.ca_octave_mix.value(),
                phase: self.ca_phase.value(),
            },
            pt: PtParams {
                on: self.pt_on.value(),
                level: self.pt_level.value(),
                character: self.pt_character.value(),
                decay_ms: self.pt_decay_ms.value(),
                tone: self.pt_tone.value(),
                velocity: self.pt_velocity.value(),
                random: self.pt_random.value(),
                resonator_send: self.pt_resonator_send.value(),
                direct_send: self.pt_direct_send.value(),
            },
            tm: TmParams {
                on: self.tm_on.value(),
                rate_hz: self.tm_rate_hz.value(),
                sync: self.tm_sync.value(),
                division: self.tm_division.value(),
                shape: self.tm_shape.value(),
                phase: self.tm_phase.value(),
                pitch_depth: self.tm_pitch_depth.value(),
                cutoff_depth: self.tm_cutoff_depth.value(),
                resonance_depth: self.tm_resonance_depth.value(),
                pan_depth: self.tm_pan_depth.value(),
                collapse_depth: self.tm_collapse_depth.value(),
                chaos: self.tm_chaos.value(),
                step_count: self.tm_step_count.value(),
                step_smooth: self.tm_step_smooth.value(),
                per_voice: self.tm_per_voice.value(),
                tm2_rate_hz: self.tm2_rate_hz.value(),
                tm2_shape: self.tm2_shape.value(),
                tm2_depth: self.tm2_depth.value(),
            },
            tc: TcParams {
                on: self.tc_on.value(),
                amount: self.tc_amount.value(),
                freeze: self.tc_freeze.value(),
                freeze_amount: self.tc_freeze_amount.value(),
                time: self.tc_time.value(),
                feedback: self.tc_feedback.value(),
                diffusion: self.tc_diffusion.value(),
                damping: self.tc_damping.value(),
                pitch_drift: self.tc_pitch_drift.value(),
                pitch_quantize: self.tc_pitch_quantize.value(),
                pulse_division: self.tc_pulse_division.value(),
                pulse_depth: self.tc_pulse_depth.value(),
                blur: self.tc_blur.value(),
                mix: self.tc_mix.value(),
                routing: self.tc_routing.value(),
            },
            chain: ChainParams {
                drive: self.chain_drive.value(),
                tone: self.chain_tone.value(),
                eq_low_db: self.chain_eq_low_db.value(),
                eq_mid_db: self.chain_eq_mid_db.value(),
                eq_high_db: self.chain_eq_high_db.value(),
                chorus_on: self.chorus_on.value(),
                chorus_rate: self.chorus_rate.value(),
                chorus_depth: self.chorus_depth.value(),
                chorus_mix: self.chorus_mix.value(),
                reverb_on: self.reverb_on.value(),
                reverb_mode: self.reverb_mode.value(),
                reverb_size: self.reverb_size.value(),
                reverb_decay_s: self.reverb_decay_s.value(),
                reverb_damping: self.reverb_damping.value(),
                reverb_predelay_ms: self.reverb_predelay_ms.value(),
                reverb_mix: self.reverb_mix.value(),
                reverb_width: self.reverb_width.value(),
            },
            adv: AdvParams {
                oversample: self.oversample.value(),
                quality: self.quality.value(),
                rng_seed: self.rng_seed.value(),
                resonator_modes: self.resonator_modes.value(),
                smoothing_ms: self.smoothing_ms.value(),
                dc_block_on: self.dc_block_on.value(),
                phase_random: self.phase_random.value(),
                voice_steal_mode: self.voice_steal_mode.value(),
                mono_retrigger: self.mono_retrigger.value(),
                midi_channel: self.midi_channel.value(),
                osc_drift: self.osc_drift.value(),
            },
            identity: IdentityParams {
                fracture: self.id_fracture.value(),
                shatter: self.id_shatter.value(),
                density: self.id_density.value(),
                instability: self.id_instability.value(),
                metallic: self.id_metallic.value(),
                suction: self.id_suction.value(),
                tearing: self.id_tearing.value(),
                collapse: self.id_collapse.value(),
                evolution: self.id_evolution.value(),
                void: self.id_void.value(),
                resonance: self.id_resonance.value(),
            },
        }
    }
}

#[allow(clippy::too_many_arguments)]
const fn spec(
    id: &'static str,
    name: &'static str,
    kind: ParamKind,
    min: f32,
    max: f32,
    default: f32,
    unit: ParamUnit,
    category: ParamCategory,
    engine: ParamEngine,
    group: ParamGroup,
) -> ParamSpec {
    ParamSpec {
        id,
        name,
        kind,
        min,
        max,
        default,
        unit,
        category,
        engine,
        group,
    }
}

/// Machine-readable manifest of the frozen 144 IDs.
pub static PARAM_SPECS: [ParamSpec; PARAM_COUNT] = [
    spec(
        "master_gain",
        "Master",
        ParamKind::Float,
        -60.0,
        12.0,
        -6.0,
        ParamUnit::Db,
        ParamCategory::Main,
        ParamEngine::Chain,
        ParamGroup::Main,
    ),
    spec(
        "master_width",
        "Width",
        ParamKind::Float,
        0.0,
        2.0,
        1.0,
        ParamUnit::Ratio,
        ParamCategory::Main,
        ParamEngine::Chain,
        ParamGroup::Main,
    ),
    spec(
        "limiter_on",
        "Limiter",
        ParamKind::Bool,
        0.0,
        1.0,
        1.0,
        ParamUnit::Bool,
        ParamCategory::Main,
        ParamEngine::Chain,
        ParamGroup::Main,
    ),
    spec(
        "limiter_ceiling_db",
        "Ceiling",
        ParamKind::Float,
        -12.0,
        0.0,
        -1.0,
        ParamUnit::Db,
        ParamCategory::Main,
        ParamEngine::Chain,
        ParamGroup::Main,
    ),
    spec(
        "voice_mode",
        "Voice Mode",
        ParamKind::Enum,
        0.0,
        2.0,
        0.0,
        ParamUnit::Enum,
        ParamCategory::Main,
        ParamEngine::Global,
        ParamGroup::Main,
    ),
    spec(
        "voice_count",
        "Voices",
        ParamKind::Int,
        1.0,
        16.0,
        16.0,
        ParamUnit::Voices,
        ParamCategory::Main,
        ParamEngine::Global,
        ParamGroup::Main,
    ),
    spec(
        "glide_ms",
        "Glide",
        ParamKind::Float,
        0.0,
        2000.0,
        0.0,
        ParamUnit::Ms,
        ParamCategory::Main,
        ParamEngine::Global,
        ParamGroup::Main,
    ),
    spec(
        "pitch_bend_range",
        "Bend Range",
        ParamKind::Float,
        0.0,
        24.0,
        2.0,
        ParamUnit::Semitone,
        ParamCategory::Main,
        ParamEngine::Global,
        ParamGroup::Main,
    ),
    spec(
        "tuning_ref_hz",
        "Tuning",
        ParamKind::Float,
        415.0,
        465.0,
        440.0,
        ParamUnit::Hz,
        ParamCategory::Main,
        ParamEngine::Global,
        ParamGroup::Main,
    ),
    spec(
        "key_track",
        "Key Track",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Performance,
        ParamEngine::Global,
        ParamGroup::Main,
    ),
    spec(
        "velocity_sens",
        "Velocity",
        ParamKind::Float,
        0.0,
        1.0,
        0.65,
        ParamUnit::Percent,
        ParamCategory::Performance,
        ParamEngine::Global,
        ParamGroup::Main,
    ),
    spec(
        "aftertouch_vca",
        "AT → VCA",
        ParamKind::Float,
        0.0,
        1.0,
        0.2,
        ParamUnit::Percent,
        ParamCategory::Performance,
        ParamEngine::Global,
        ParamGroup::Main,
    ),
    spec(
        "aftertouch_resonance",
        "AT → Reso",
        ParamKind::Float,
        0.0,
        1.0,
        0.35,
        ParamUnit::Percent,
        ParamCategory::Performance,
        ParamEngine::Cr,
        ParamGroup::Main,
    ),
    spec(
        "aftertouch_collapse",
        "AT → Collapse",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Performance,
        ParamEngine::Tc,
        ParamGroup::Main,
    ),
    spec(
        "modwheel_collapse",
        "MW → Collapse",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Performance,
        ParamEngine::Tc,
        ParamGroup::Main,
    ),
    spec(
        "macro_fracture",
        "Macro Fracture",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Main,
        ParamEngine::Df,
        ParamGroup::Main,
    ),
    spec(
        "macro_resonance",
        "Macro Resonance",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Main,
        ParamEngine::Cr,
        ParamGroup::Main,
    ),
    spec(
        "macro_atmosphere",
        "Macro Atmosphere",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Main,
        ParamEngine::Ca,
        ParamGroup::Main,
    ),
    spec(
        "macro_collapse",
        "Macro Collapse",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Main,
        ParamEngine::Tc,
        ParamGroup::Main,
    ),
    spec(
        "macro_motion",
        "Macro Motion",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Main,
        ParamEngine::Tm,
        ParamGroup::Main,
    ),
    spec(
        "macro_tone",
        "Macro Tone",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Main,
        ParamEngine::Chain,
        ParamGroup::Main,
    ),
    spec(
        "df_on",
        "DF On",
        ParamKind::Bool,
        0.0,
        1.0,
        1.0,
        ParamUnit::Bool,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_level",
        "DF Level",
        ParamKind::Float,
        0.0,
        1.0,
        0.7,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_pitch",
        "DF Pitch",
        ParamKind::Float,
        -24.0,
        24.0,
        0.0,
        ParamUnit::Semitone,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_fine",
        "DF Fine",
        ParamKind::Float,
        -100.0,
        100.0,
        0.0,
        ParamUnit::Cent,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_wave",
        "DF Wave",
        ParamKind::Enum,
        0.0,
        5.0,
        0.0,
        ParamUnit::Enum,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_pulse_width",
        "DF Width",
        ParamKind::Float,
        0.05,
        0.95,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_fracture",
        "Fracture",
        ParamKind::Float,
        0.0,
        1.0,
        0.15,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_fold",
        "Fold",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_detune",
        "DF Detune",
        ParamKind::Float,
        0.0,
        50.0,
        7.0,
        ParamUnit::Cent,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_phase",
        "DF Phase",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_sub_level",
        "Sub",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_sub_octave",
        "Sub Oct",
        ParamKind::Int,
        1.0,
        2.0,
        1.0,
        ParamUnit::Octave,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_noise_level",
        "DF Noise",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_noise_color",
        "Noise Color",
        ParamKind::Enum,
        0.0,
        1.0,
        0.0,
        ParamUnit::Enum,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "df_drive",
        "DF Drive",
        ParamKind::Float,
        0.0,
        1.0,
        0.2,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Df,
        ParamGroup::Df,
    ),
    spec(
        "cr_on",
        "CR On",
        ParamKind::Bool,
        0.0,
        1.0,
        1.0,
        ParamUnit::Bool,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "cr_level",
        "CR Level",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "cr_pitch",
        "CR Pitch",
        ParamKind::Float,
        -24.0,
        24.0,
        0.0,
        ParamUnit::Semitone,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "cr_material",
        "Material",
        ParamKind::Enum,
        0.0,
        4.0,
        0.0,
        ParamUnit::Enum,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "cr_decay_s",
        "Decay",
        ParamKind::Float,
        0.05,
        20.0,
        3.0,
        ParamUnit::Seconds,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "cr_damping",
        "Damping",
        ParamKind::Float,
        0.0,
        1.0,
        0.35,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "cr_brightness",
        "Brightness",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "cr_inharmonic",
        "Inharmonic",
        ParamKind::Float,
        0.0,
        1.0,
        0.25,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "cr_excitation",
        "Excitation",
        ParamKind::Float,
        0.0,
        1.0,
        0.6,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "cr_bow",
        "Bow",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "cr_stretch",
        "Stretch",
        ParamKind::Float,
        0.5,
        2.0,
        1.0,
        ParamUnit::Ratio,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "cr_spread",
        "Spread",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "cr_resonance",
        "Resonance",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "cr_key_track",
        "CR Key Track",
        ParamKind::Float,
        0.0,
        1.0,
        0.7,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Cr,
        ParamGroup::Cr,
    ),
    spec(
        "ca_on",
        "CA On",
        ParamKind::Bool,
        0.0,
        1.0,
        1.0,
        ParamUnit::Bool,
        ParamCategory::Synthesis,
        ParamEngine::Ca,
        ParamGroup::Ca,
    ),
    spec(
        "ca_level",
        "CA Level",
        ParamKind::Float,
        0.0,
        1.0,
        0.2,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Ca,
        ParamGroup::Ca,
    ),
    spec(
        "ca_pitch",
        "CA Pitch",
        ParamKind::Float,
        -24.0,
        24.0,
        0.0,
        ParamUnit::Semitone,
        ParamCategory::Synthesis,
        ParamEngine::Ca,
        ParamGroup::Ca,
    ),
    spec(
        "ca_detune",
        "CA Detune",
        ParamKind::Float,
        0.0,
        50.0,
        12.0,
        ParamUnit::Cent,
        ParamCategory::Synthesis,
        ParamEngine::Ca,
        ParamGroup::Ca,
    ),
    spec(
        "ca_voices",
        "Air Voices",
        ParamKind::Int,
        1.0,
        4.0,
        2.0,
        ParamUnit::Voices,
        ParamCategory::Synthesis,
        ParamEngine::Ca,
        ParamGroup::Ca,
    ),
    spec(
        "ca_formant",
        "Formant",
        ParamKind::Float,
        0.0,
        1.0,
        0.3,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Ca,
        ParamGroup::Ca,
    ),
    spec(
        "ca_air",
        "Air",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Ca,
        ParamGroup::Ca,
    ),
    spec(
        "ca_noise",
        "CA Noise",
        ParamKind::Float,
        0.0,
        1.0,
        0.2,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Ca,
        ParamGroup::Ca,
    ),
    spec(
        "ca_evolution",
        "Evolution",
        ParamKind::Float,
        0.0,
        1.0,
        0.3,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Ca,
        ParamGroup::Ca,
    ),
    spec(
        "ca_spread",
        "CA Spread",
        ParamKind::Float,
        0.0,
        1.0,
        0.6,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Ca,
        ParamGroup::Ca,
    ),
    spec(
        "ca_choir",
        "Choir",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Ca,
        ParamGroup::Ca,
    ),
    spec(
        "ca_octave_mix",
        "Octave",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Ca,
        ParamGroup::Ca,
    ),
    spec(
        "ca_phase",
        "CA Phase",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Ca,
        ParamGroup::Ca,
    ),
    spec(
        "pt_on",
        "PT On",
        ParamKind::Bool,
        0.0,
        1.0,
        1.0,
        ParamUnit::Bool,
        ParamCategory::Synthesis,
        ParamEngine::Pt,
        ParamGroup::Pt,
    ),
    spec(
        "pt_level",
        "PT Level",
        ParamKind::Float,
        0.0,
        1.0,
        0.4,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Pt,
        ParamGroup::Pt,
    ),
    spec(
        "pt_character",
        "Character",
        ParamKind::Enum,
        0.0,
        4.0,
        0.0,
        ParamUnit::Enum,
        ParamCategory::Synthesis,
        ParamEngine::Pt,
        ParamGroup::Pt,
    ),
    spec(
        "pt_decay_ms",
        "PT Decay",
        ParamKind::Float,
        1.0,
        2000.0,
        180.0,
        ParamUnit::Ms,
        ParamCategory::Synthesis,
        ParamEngine::Pt,
        ParamGroup::Pt,
    ),
    spec(
        "pt_tone",
        "PT Tone",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Pt,
        ParamGroup::Pt,
    ),
    spec(
        "pt_velocity",
        "PT Velocity",
        ParamKind::Float,
        0.0,
        1.0,
        0.6,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Pt,
        ParamGroup::Pt,
    ),
    spec(
        "pt_random",
        "PT Random",
        ParamKind::Float,
        0.0,
        1.0,
        0.1,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Pt,
        ParamGroup::Pt,
    ),
    spec(
        "pt_resonator_send",
        "PT → CR",
        ParamKind::Float,
        0.0,
        1.0,
        0.7,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Pt,
        ParamGroup::Pt,
    ),
    spec(
        "pt_direct_send",
        "PT Direct",
        ParamKind::Float,
        0.0,
        1.0,
        0.3,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Pt,
        ParamGroup::Pt,
    ),
    spec(
        "tm_on",
        "TM On",
        ParamKind::Bool,
        0.0,
        1.0,
        1.0,
        ParamUnit::Bool,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_rate_hz",
        "Rate",
        ParamKind::Float,
        0.01,
        20.0,
        0.5,
        ParamUnit::Hz,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_sync",
        "Sync",
        ParamKind::Bool,
        0.0,
        1.0,
        1.0,
        ParamUnit::Bool,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_division",
        "Division",
        ParamKind::Enum,
        0.0,
        8.0,
        3.0,
        ParamUnit::Enum,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_shape",
        "Shape",
        ParamKind::Enum,
        0.0,
        5.0,
        0.0,
        ParamUnit::Enum,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_phase",
        "Phase",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_pitch_depth",
        "Pitch Depth",
        ParamKind::Float,
        0.0,
        1.0,
        0.08,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_cutoff_depth",
        "Cutoff Depth",
        ParamKind::Float,
        0.0,
        1.0,
        0.15,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_resonance_depth",
        "Reso Depth",
        ParamKind::Float,
        0.0,
        1.0,
        0.1,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_pan_depth",
        "Pan Depth",
        ParamKind::Float,
        0.0,
        1.0,
        0.2,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_collapse_depth",
        "Collapse Depth",
        ParamKind::Float,
        0.0,
        1.0,
        0.15,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_chaos",
        "Chaos",
        ParamKind::Float,
        0.0,
        1.0,
        0.1,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_step_count",
        "Steps",
        ParamKind::Int,
        1.0,
        16.0,
        8.0,
        ParamUnit::Steps,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_step_smooth",
        "Step Smooth",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm_per_voice",
        "Per Voice",
        ParamKind::Bool,
        0.0,
        1.0,
        1.0,
        ParamUnit::Bool,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm2_rate_hz",
        "Drift Rate",
        ParamKind::Float,
        0.01,
        2.0,
        0.08,
        ParamUnit::Hz,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm2_shape",
        "Drift Shape",
        ParamKind::Enum,
        0.0,
        5.0,
        1.0,
        ParamUnit::Enum,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tm2_depth",
        "Drift Depth",
        ParamKind::Float,
        0.0,
        1.0,
        0.15,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tm,
        ParamGroup::Tm,
    ),
    spec(
        "tc_on",
        "TC On",
        ParamKind::Bool,
        0.0,
        1.0,
        1.0,
        ParamUnit::Bool,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_amount",
        "Collapse",
        ParamKind::Float,
        0.0,
        1.0,
        0.25,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_freeze",
        "Freeze",
        ParamKind::Bool,
        0.0,
        1.0,
        0.0,
        ParamUnit::Bool,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_freeze_amount",
        "Freeze Amount",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_time",
        "Time",
        ParamKind::Float,
        0.0,
        1.0,
        0.35,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_feedback",
        "Feedback",
        ParamKind::Float,
        0.0,
        0.95,
        0.35,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_diffusion",
        "Diffusion",
        ParamKind::Float,
        0.0,
        1.0,
        0.4,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_damping",
        "Damping",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_pitch_drift",
        "Pitch Drift",
        ParamKind::Float,
        0.0,
        1.0,
        0.15,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_pitch_quantize",
        "Quantize",
        ParamKind::Enum,
        0.0,
        3.0,
        0.0,
        ParamUnit::Enum,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_pulse_division",
        "Pulse Div",
        ParamKind::Enum,
        0.0,
        8.0,
        4.0,
        ParamUnit::Enum,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_pulse_depth",
        "Pulse Depth",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_blur",
        "Blur",
        ParamKind::Float,
        0.0,
        1.0,
        0.3,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_mix",
        "Mix",
        ParamKind::Float,
        0.0,
        1.0,
        0.3,
        ParamUnit::Percent,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "tc_routing",
        "Routing",
        ParamKind::Enum,
        0.0,
        2.0,
        0.0,
        ParamUnit::Enum,
        ParamCategory::Temporal,
        ParamEngine::Tc,
        ParamGroup::Tc,
    ),
    spec(
        "chain_drive",
        "Drive",
        ParamKind::Float,
        0.0,
        1.0,
        0.1,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "chain_tone",
        "Tone",
        ParamKind::Float,
        -1.0,
        1.0,
        0.0,
        ParamUnit::Bipolar,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "chain_eq_low_db",
        "EQ Low",
        ParamKind::Float,
        -12.0,
        12.0,
        0.0,
        ParamUnit::Db,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "chain_eq_mid_db",
        "EQ Mid",
        ParamKind::Float,
        -12.0,
        12.0,
        0.0,
        ParamUnit::Db,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "chain_eq_high_db",
        "EQ High",
        ParamKind::Float,
        -12.0,
        12.0,
        0.0,
        ParamUnit::Db,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "chorus_on",
        "Chorus",
        ParamKind::Bool,
        0.0,
        1.0,
        1.0,
        ParamUnit::Bool,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "chorus_rate",
        "Chorus Rate",
        ParamKind::Float,
        0.05,
        8.0,
        0.4,
        ParamUnit::Hz,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "chorus_depth",
        "Chorus Depth",
        ParamKind::Float,
        0.0,
        1.0,
        0.3,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "chorus_mix",
        "Chorus Mix",
        ParamKind::Float,
        0.0,
        1.0,
        0.2,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "reverb_on",
        "Reverb",
        ParamKind::Bool,
        0.0,
        1.0,
        1.0,
        ParamUnit::Bool,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "reverb_mode",
        "Reverb Mode",
        ParamKind::Enum,
        0.0,
        2.0,
        0.0,
        ParamUnit::Enum,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "reverb_size",
        "Reverb Size",
        ParamKind::Float,
        0.0,
        1.0,
        0.6,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "reverb_decay_s",
        "Reverb Decay",
        ParamKind::Float,
        0.2,
        20.0,
        4.0,
        ParamUnit::Seconds,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "reverb_damping",
        "Reverb Damp",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "reverb_predelay_ms",
        "Pre-Delay",
        ParamKind::Float,
        0.0,
        200.0,
        20.0,
        ParamUnit::Ms,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "reverb_mix",
        "Reverb Mix",
        ParamKind::Float,
        0.0,
        1.0,
        0.3,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "reverb_width",
        "Reverb Width",
        ParamKind::Float,
        0.0,
        1.0,
        0.9,
        ParamUnit::Percent,
        ParamCategory::Synthesis,
        ParamEngine::Chain,
        ParamGroup::Chain,
    ),
    spec(
        "oversample",
        "Oversample",
        ParamKind::Enum,
        0.0,
        2.0,
        1.0,
        ParamUnit::Enum,
        ParamCategory::Advanced,
        ParamEngine::Adv,
        ParamGroup::Adv,
    ),
    spec(
        "quality",
        "Quality",
        ParamKind::Enum,
        0.0,
        2.0,
        1.0,
        ParamUnit::Enum,
        ParamCategory::Advanced,
        ParamEngine::Adv,
        ParamGroup::Adv,
    ),
    spec(
        "rng_seed",
        "RNG Seed",
        ParamKind::Int,
        0.0,
        65535.0,
        0.0,
        ParamUnit::Int,
        ParamCategory::Advanced,
        ParamEngine::Adv,
        ParamGroup::Adv,
    ),
    spec(
        "resonator_modes",
        "Modes",
        ParamKind::Int,
        4.0,
        16.0,
        8.0,
        ParamUnit::Modes,
        ParamCategory::Advanced,
        ParamEngine::Cr,
        ParamGroup::Adv,
    ),
    spec(
        "smoothing_ms",
        "Smoothing",
        ParamKind::Float,
        1.0,
        100.0,
        12.0,
        ParamUnit::Ms,
        ParamCategory::Advanced,
        ParamEngine::Adv,
        ParamGroup::Adv,
    ),
    spec(
        "dc_block_on",
        "DC Block",
        ParamKind::Bool,
        0.0,
        1.0,
        1.0,
        ParamUnit::Bool,
        ParamCategory::Advanced,
        ParamEngine::Adv,
        ParamGroup::Adv,
    ),
    spec(
        "phase_random",
        "Phase Random",
        ParamKind::Float,
        0.0,
        1.0,
        0.4,
        ParamUnit::Percent,
        ParamCategory::Advanced,
        ParamEngine::Df,
        ParamGroup::Adv,
    ),
    spec(
        "voice_steal_mode",
        "Steal Mode",
        ParamKind::Enum,
        0.0,
        2.0,
        0.0,
        ParamUnit::Enum,
        ParamCategory::Advanced,
        ParamEngine::Global,
        ParamGroup::Adv,
    ),
    spec(
        "mono_retrigger",
        "Mono Retrig",
        ParamKind::Bool,
        0.0,
        1.0,
        1.0,
        ParamUnit::Bool,
        ParamCategory::Performance,
        ParamEngine::Global,
        ParamGroup::Adv,
    ),
    spec(
        "midi_channel",
        "MIDI Channel",
        ParamKind::Int,
        0.0,
        16.0,
        0.0,
        ParamUnit::Channel,
        ParamCategory::Advanced,
        ParamEngine::Global,
        ParamGroup::Adv,
    ),
    spec(
        "osc_drift",
        "Osc Drift",
        ParamKind::Float,
        0.0,
        1.0,
        0.15,
        ParamUnit::Percent,
        ParamCategory::Advanced,
        ParamEngine::Df,
        ParamGroup::Adv,
    ),
    spec(
        "id_fracture",
        "Fracture",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Identity,
        ParamEngine::Identity,
        ParamGroup::Identity,
    ),
    spec(
        "id_shatter",
        "Shatter",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Identity,
        ParamEngine::Identity,
        ParamGroup::Identity,
    ),
    spec(
        "id_density",
        "Density",
        ParamKind::Float,
        0.0,
        1.0,
        0.5,
        ParamUnit::Percent,
        ParamCategory::Identity,
        ParamEngine::Identity,
        ParamGroup::Identity,
    ),
    spec(
        "id_instability",
        "Instability",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Identity,
        ParamEngine::Identity,
        ParamGroup::Identity,
    ),
    spec(
        "id_metallic",
        "Metallic",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Identity,
        ParamEngine::Identity,
        ParamGroup::Identity,
    ),
    spec(
        "id_suction",
        "Suction",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Identity,
        ParamEngine::Identity,
        ParamGroup::Identity,
    ),
    spec(
        "id_tearing",
        "Tearing",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Identity,
        ParamEngine::Identity,
        ParamGroup::Identity,
    ),
    spec(
        "id_collapse",
        "Collapse",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Identity,
        ParamEngine::Identity,
        ParamGroup::Identity,
    ),
    spec(
        "id_evolution",
        "Evolution",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Identity,
        ParamEngine::Identity,
        ParamGroup::Identity,
    ),
    spec(
        "id_void",
        "Void",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Identity,
        ParamEngine::Identity,
        ParamGroup::Identity,
    ),
    spec(
        "id_resonance",
        "Resonance",
        ParamKind::Float,
        0.0,
        1.0,
        0.0,
        ParamUnit::Percent,
        ParamCategory::Identity,
        ParamEngine::Identity,
        ParamGroup::Identity,
    ),
];
