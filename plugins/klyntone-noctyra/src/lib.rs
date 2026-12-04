//! Klyntone NOCTYRA — 8-voice, CS-80-inspired polyphonic synthesizer.
//!
//! The DSP core lives in [`dsp`] and is completely independent from the plugin
//! wrapper: two PolyBLEP VCOs per voice, sub oscillator, noise, ring modulator,
//! HPF and switchable 12/24 dB LPF, filter and VCA envelopes, poly aftertouch,
//! glide, unison, per-voice LFOs, a post-filter tone chain and a basic stereo
//! chorus/tremolo/brilliance section.
//!
//! The editor is a minimal shell over the approved synthwave mockup; the final
//! visual polish is a separate milestone.

use std::sync::Arc;
use std::time::Instant;

use nice_plug::prelude::*;
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, RepaintNotifier, create_egui_editor,
};

pub mod dsp;
mod editor;
mod presets;
pub mod theme;

use dsp::arp::{ArpMode, ArpParams, ArpRate};
use dsp::engine::{Engine, SharedState};
use dsp::envelope::EnvSettings;
use dsp::lfo::LfoShape;
use dsp::oscillator::Waveform;
use dsp::reverb::{ReverbMode, ReverbParams};
use dsp::voice::{LayerParams, OscParams, SynthParams};
use editor::NoctyraApp;

// ---------------------------------------------------------------------------
// Parameter helpers
// ---------------------------------------------------------------------------

fn unit_param(name: &'static str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_smoother(SmoothingStyle::Linear(20.0))
}

fn percent_param(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(15.0))
}

fn bipolar_param(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Linear {
            min: -1.0,
            max: 1.0,
        },
    )
    .with_smoother(SmoothingStyle::Linear(15.0))
}

fn time_param(name: &'static str, default: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max })
        .with_smoother(SmoothingStyle::Linear(20.0))
        .with_unit(" ms")
}

fn freq_param(name: &'static str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Skewed {
            min,
            max,
            factor: FloatRange::skew_factor(-2.0),
        },
    )
    .with_smoother(SmoothingStyle::Logarithmic(30.0))
    .with_unit(" Hz")
}

fn int_param(name: &'static str, default: i32, min: i32, max: i32) -> IntParam {
    IntParam::new(name, default, IntRange::Linear { min, max })
}

fn bool_param(name: &'static str, default: bool) -> BoolParam {
    BoolParam::new(name, default)
}

fn arp_mode_param() -> IntParam {
    int_param("Arp Mode", 0, 0, 5).with_value_to_string(Arc::new(|value| {
        ArpMode::from_index(value).label().to_string()
    }))
}

fn arp_rate_param() -> IntParam {
    int_param("Arp Rate", 1, 0, 5).with_value_to_string(Arc::new(|value| {
        ArpRate::from_index(value).label().to_string()
    }))
}

fn reverb_mode_param() -> IntParam {
    int_param("Reverb Mode", 0, 0, 2).with_value_to_string(Arc::new(|value| {
        ReverbMode::from_index(value).label().to_string()
    }))
}

fn lpf_slope_param() -> IntParam {
    int_param("LPF Slope", 12, 12, 24).with_value_to_string(Arc::new(|value| {
        crate::dsp::filter::FilterSlope::from_db(value)
            .label()
            .to_string()
    }))
}

fn lfo_shape_param() -> IntParam {
    int_param("LFO Shape", 0, 0, 2).with_value_to_string(Arc::new(|value| {
        crate::dsp::lfo::LfoShape::from_index(value)
            .label()
            .to_string()
    }))
}

fn eq_db_param(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Linear {
            min: -12.0,
            max: 12.0,
        },
    )
    .with_smoother(SmoothingStyle::Linear(20.0))
    .with_unit(" dB")
}

// ---------------------------------------------------------------------------
// Parameters
// ---------------------------------------------------------------------------

#[derive(Params)]
pub struct NoctyraParams {
    #[id = "master_gain"]
    pub master_gain: FloatParam,
    #[id = "pitch_range"]
    pub pitch_bend_range: FloatParam,
    #[id = "portamento"]
    pub portamento_ms: FloatParam,
    #[id = "layer_mode"]
    pub layer_mode: IntParam,
    #[id = "layer_balance"]
    pub layer_balance: FloatParam,
    #[id = "layer1_transpose"]
    pub layer1_transpose: FloatParam,
    #[id = "layer2_transpose"]
    pub layer2_transpose: FloatParam,
    #[id = "split_point"]
    pub split_point: IntParam,
    #[id = "arp_on"]
    pub arp_on: BoolParam,
    #[id = "arp_mode"]
    pub arp_mode: IntParam,
    #[id = "arp_rate"]
    pub arp_rate: IntParam,
    #[id = "arp_octaves"]
    pub arp_octaves: IntParam,
    #[id = "arp_gate"]
    pub arp_gate: FloatParam,
    #[id = "arp_latch"]
    pub arp_latch: BoolParam,
    #[id = "arp_swing"]
    pub arp_swing: FloatParam,
    #[id = "ribbon"]
    pub ribbon: FloatParam,
    #[id = "at_cutoff"]
    pub at_cutoff: FloatParam,
    #[id = "at_vca"]
    pub at_vca: FloatParam,
    #[id = "at_vibrato"]
    pub at_vibrato: FloatParam,
    #[id = "velocity_sens"]
    pub velocity_sens: FloatParam,
    #[id = "brilliance"]
    pub brilliance: FloatParam,
    #[id = "chorus_rate"]
    pub chorus_rate: FloatParam,
    #[id = "chorus_depth"]
    pub chorus_depth: FloatParam,
    #[id = "chorus_mix"]
    pub chorus_mix: FloatParam,
    #[id = "tremolo_rate"]
    pub tremolo_rate: FloatParam,
    #[id = "tremolo_depth"]
    pub tremolo_depth: FloatParam,

    #[id = "unison_voices"]
    pub unison_voices: IntParam,
    #[id = "unison_detune"]
    pub unison_detune: FloatParam,
    #[id = "unison_spread"]
    pub unison_spread: FloatParam,
    #[id = "unison_phase"]
    pub unison_phase: FloatParam,
    #[id = "lpf_slope"]
    pub lpf_slope: IntParam,
    #[id = "lfo_pitch_rate"]
    pub lfo_pitch_rate: FloatParam,
    #[id = "lfo_pitch_depth"]
    pub lfo_pitch_depth: FloatParam,
    #[id = "lfo_filter_rate"]
    pub lfo_filter_rate: FloatParam,
    #[id = "lfo_filter_depth"]
    pub lfo_filter_depth: FloatParam,
    #[id = "lfo_shape"]
    pub lfo_shape: IntParam,
    #[id = "random_pitch"]
    pub random_pitch: FloatParam,
    #[id = "random_filter"]
    pub random_filter: FloatParam,
    #[id = "slow_mod_rate"]
    pub slow_mod_rate: FloatParam,
    #[id = "slow_mod_depth"]
    pub slow_mod_depth: FloatParam,
    #[id = "note_phase_random"]
    pub note_phase_random: FloatParam,
    #[id = "attack_variation"]
    pub attack_variation: FloatParam,
    #[id = "pitch_drift"]
    pub pitch_drift: FloatParam,
    #[id = "velocity_brightness"]
    pub velocity_brightness: FloatParam,
    #[id = "sat_amount"]
    pub sat_amount: FloatParam,
    #[id = "dist_amount"]
    pub dist_amount: FloatParam,
    #[id = "eq_low_db"]
    pub eq_low_db: FloatParam,
    #[id = "eq_mid_db"]
    pub eq_mid_db: FloatParam,
    #[id = "eq_high_db"]
    pub eq_high_db: FloatParam,
    #[id = "stereo_width"]
    pub stereo_width: FloatParam,

    #[id = "reverb_on"]
    pub reverb_on: BoolParam,
    #[id = "reverb_mode"]
    pub reverb_mode: IntParam,
    #[id = "reverb_mix"]
    pub reverb_mix: FloatParam,
    #[id = "reverb_size"]
    pub reverb_size: FloatParam,
    #[id = "reverb_decay"]
    pub reverb_decay: FloatParam,
    #[id = "reverb_damp"]
    pub reverb_damp: FloatParam,
    #[id = "reverb_predelay"]
    pub reverb_predelay: FloatParam,
    #[id = "reverb_width"]
    pub reverb_width: FloatParam,
    #[id = "reverb_mod"]
    pub reverb_mod: FloatParam,

    #[id = "oversample"]
    pub oversample: IntParam,

    #[id = "vco_a_wave"]
    pub vco_a_wave: IntParam,
    #[id = "vco_a_on"]
    pub vco_a_on: BoolParam,
    #[id = "vco_a_tune"]
    pub vco_a_tune: FloatParam,
    #[id = "vco_a_fine"]
    pub vco_a_fine: FloatParam,
    #[id = "vco_a_pw"]
    pub vco_a_pw: FloatParam,
    #[id = "vco_a_level"]
    pub vco_a_level: FloatParam,

    #[id = "vco_b_wave"]
    pub vco_b_wave: IntParam,
    #[id = "vco_b_on"]
    pub vco_b_on: BoolParam,
    #[id = "vco_b_tune"]
    pub vco_b_tune: FloatParam,
    #[id = "vco_b_fine"]
    pub vco_b_fine: FloatParam,
    #[id = "vco_b_pw"]
    pub vco_b_pw: FloatParam,
    #[id = "vco_b_level"]
    pub vco_b_level: FloatParam,

    #[id = "sub_level"]
    pub sub_level: FloatParam,
    #[id = "sub_octave"]
    pub sub_octave: IntParam,
    #[id = "noise_level"]
    pub noise_level: FloatParam,
    #[id = "noise_pink"]
    pub noise_pink: BoolParam,
    #[id = "ring_level"]
    pub ring_level: FloatParam,

    #[id = "hpf_cutoff"]
    pub hpf_cutoff: FloatParam,
    #[id = "hpf_res"]
    pub hpf_res: FloatParam,
    #[id = "lpf_cutoff"]
    pub lpf_cutoff: FloatParam,
    #[id = "lpf_res"]
    pub lpf_res: FloatParam,
    #[id = "filter_drive"]
    pub filter_drive: FloatParam,
    #[id = "filter_env_amt"]
    pub filter_env_amount: FloatParam,
    #[id = "filter_kbd"]
    pub filter_kbd_track: FloatParam,

    #[id = "fenv_il"]
    pub fenv_il: FloatParam,
    #[id = "fenv_al"]
    pub fenv_al: FloatParam,
    #[id = "fenv_a"]
    pub fenv_a: FloatParam,
    #[id = "fenv_d"]
    pub fenv_d: FloatParam,
    #[id = "fenv_s"]
    pub fenv_s: FloatParam,
    #[id = "fenv_r"]
    pub fenv_r: FloatParam,

    #[id = "aenv_a"]
    pub aenv_a: FloatParam,
    #[id = "aenv_d"]
    pub aenv_d: FloatParam,
    #[id = "aenv_s"]
    pub aenv_s: FloatParam,
    #[id = "aenv_r"]
    pub aenv_r: FloatParam,

    // Layer II has its own complete patch. The shell does not draw these yet,
    // but they are real, automatable and persisted parameters so dual/split
    // patches are independent at the DSP level.
    #[id = "l2_vco_a_wave"]
    pub l2_vco_a_wave: IntParam,
    #[id = "l2_vco_a_on"]
    pub l2_vco_a_on: BoolParam,
    #[id = "l2_vco_a_tune"]
    pub l2_vco_a_tune: FloatParam,
    #[id = "l2_vco_a_fine"]
    pub l2_vco_a_fine: FloatParam,
    #[id = "l2_vco_a_pw"]
    pub l2_vco_a_pw: FloatParam,
    #[id = "l2_vco_a_level"]
    pub l2_vco_a_level: FloatParam,

    #[id = "l2_vco_b_wave"]
    pub l2_vco_b_wave: IntParam,
    #[id = "l2_vco_b_on"]
    pub l2_vco_b_on: BoolParam,
    #[id = "l2_vco_b_tune"]
    pub l2_vco_b_tune: FloatParam,
    #[id = "l2_vco_b_fine"]
    pub l2_vco_b_fine: FloatParam,
    #[id = "l2_vco_b_pw"]
    pub l2_vco_b_pw: FloatParam,
    #[id = "l2_vco_b_level"]
    pub l2_vco_b_level: FloatParam,

    #[id = "l2_sub_level"]
    pub l2_sub_level: FloatParam,
    #[id = "l2_sub_octave"]
    pub l2_sub_octave: IntParam,
    #[id = "l2_noise_level"]
    pub l2_noise_level: FloatParam,
    #[id = "l2_noise_pink"]
    pub l2_noise_pink: BoolParam,
    #[id = "l2_ring_level"]
    pub l2_ring_level: FloatParam,

    #[id = "l2_hpf_cutoff"]
    pub l2_hpf_cutoff: FloatParam,
    #[id = "l2_hpf_res"]
    pub l2_hpf_res: FloatParam,
    #[id = "l2_lpf_cutoff"]
    pub l2_lpf_cutoff: FloatParam,
    #[id = "l2_lpf_res"]
    pub l2_lpf_res: FloatParam,
    #[id = "l2_filter_drive"]
    pub l2_filter_drive: FloatParam,
    #[id = "l2_filter_env_amt"]
    pub l2_filter_env_amount: FloatParam,
    #[id = "l2_filter_kbd"]
    pub l2_filter_kbd_track: FloatParam,

    #[id = "l2_fenv_il"]
    pub l2_fenv_il: FloatParam,
    #[id = "l2_fenv_al"]
    pub l2_fenv_al: FloatParam,
    #[id = "l2_fenv_a"]
    pub l2_fenv_a: FloatParam,
    #[id = "l2_fenv_d"]
    pub l2_fenv_d: FloatParam,
    #[id = "l2_fenv_s"]
    pub l2_fenv_s: FloatParam,
    #[id = "l2_fenv_r"]
    pub l2_fenv_r: FloatParam,

    #[id = "l2_aenv_a"]
    pub l2_aenv_a: FloatParam,
    #[id = "l2_aenv_d"]
    pub l2_aenv_d: FloatParam,
    #[id = "l2_aenv_s"]
    pub l2_aenv_s: FloatParam,
    #[id = "l2_aenv_r"]
    pub l2_aenv_r: FloatParam,

    #[id = "l2_at_cutoff"]
    pub l2_at_cutoff: FloatParam,
    #[id = "l2_at_vca"]
    pub l2_at_vca: FloatParam,
    #[id = "l2_at_vibrato"]
    pub l2_at_vibrato: FloatParam,
    #[id = "l2_velocity_sens"]
    pub l2_velocity_sens: FloatParam,
}

impl Default for NoctyraParams {
    fn default() -> Self {
        Self {
            master_gain: FloatParam::new(
                "Master Gain",
                -6.0,
                FloatRange::Linear {
                    min: -60.0,
                    max: 12.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit(" dB"),
            pitch_bend_range: unit_param("Pitch Bend Range", 2.0, 0.0, 24.0).with_unit(" st"),
            portamento_ms: time_param("Portamento", 0.0, 2_000.0),
            layer_mode: int_param("Layer Mode", 0, 0, 2),
            layer_balance: percent_param("Layer Balance", 0.5),
            layer1_transpose: unit_param("Layer I Transpose", 0.0, -24.0, 24.0).with_unit(" st"),
            layer2_transpose: unit_param("Layer II Transpose", 0.0, -24.0, 24.0).with_unit(" st"),
            split_point: int_param("Split Point", 60, 0, 127),
            arp_on: bool_param("Arp On", false),
            arp_mode: arp_mode_param(),
            arp_rate: arp_rate_param(),
            arp_octaves: int_param("Arp Octaves", 1, 1, 4),
            arp_gate: FloatParam::new(
                "Arp Gate",
                0.5,
                FloatRange::Linear {
                    min: 0.05,
                    max: 1.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(10.0)),
            arp_latch: bool_param("Arp Latch", false),
            arp_swing: FloatParam::new(
                "Arp Swing",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 0.75,
                },
            )
            .with_smoother(SmoothingStyle::Linear(10.0)),
            ribbon: FloatParam::new(
                "Ribbon",
                0.0,
                FloatRange::Linear {
                    min: -12.0,
                    max: 12.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(15.0))
            .with_unit(" st"),
            at_cutoff: percent_param("AT to Cutoff", 0.38),
            at_vca: percent_param("AT to VCA", 0.22),
            at_vibrato: percent_param("AT to Vibrato", 0.12),
            velocity_sens: percent_param("Velocity Sensitivity", 0.6),
            brilliance: bipolar_param("Brilliance", 0.0),
            chorus_rate: unit_param("Chorus Rate", 0.5, 0.05, 8.0).with_unit(" Hz"),
            chorus_depth: percent_param("Chorus Depth", 0.35),
            chorus_mix: percent_param("Chorus Mix", 0.3),
            tremolo_rate: unit_param("Tremolo Rate", 4.5, 0.05, 12.0).with_unit(" Hz"),
            tremolo_depth: percent_param("Tremolo Depth", 0.0),
            unison_voices: int_param("Unison Voices", 1, 1, 5),
            unison_detune: FloatParam::new(
                "Unison Detune",
                12.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 50.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit(" ct"),
            unison_spread: percent_param("Unison Spread", 0.6),
            unison_phase: percent_param("Unison Phase", 0.5),
            lpf_slope: lpf_slope_param(),
            lfo_pitch_rate: unit_param("Pitch LFO Rate", 5.2, 0.01, 20.0).with_unit(" Hz"),
            lfo_pitch_depth: percent_param("Pitch LFO Depth", 0.0),
            lfo_filter_rate: unit_param("Filter LFO Rate", 0.6, 0.01, 20.0).with_unit(" Hz"),
            lfo_filter_depth: percent_param("Filter LFO Depth", 0.0),
            lfo_shape: lfo_shape_param(),
            random_pitch: percent_param("Random Pitch", 0.0),
            random_filter: percent_param("Random Filter", 0.0),
            slow_mod_rate: unit_param("Slow Mod Rate", 0.12, 0.01, 2.0).with_unit(" Hz"),
            slow_mod_depth: percent_param("Slow Mod Depth", 0.0),
            note_phase_random: percent_param("Note Phase Random", 0.5),
            attack_variation: percent_param("Attack Variation", 0.0),
            pitch_drift: percent_param("Pitch Drift", 0.2),
            velocity_brightness: percent_param("Velocity Brightness", 0.0),
            sat_amount: percent_param("Saturation", 0.0),
            dist_amount: percent_param("Distortion", 0.0),
            eq_low_db: eq_db_param("EQ Low", 0.0),
            eq_mid_db: eq_db_param("EQ Mid", 0.0),
            eq_high_db: eq_db_param("EQ High", 0.0),
            stereo_width: FloatParam::new(
                "Stereo Width",
                1.0,
                FloatRange::Linear { min: 0.0, max: 2.0 },
            )
            .with_smoother(SmoothingStyle::Linear(20.0)),
            reverb_on: bool_param("Reverb On", true),
            reverb_mode: reverb_mode_param(),
            reverb_mix: percent_param("Reverb Mix", 0.25),
            reverb_size: percent_param("Reverb Size", 0.55),
            reverb_decay: FloatParam::new(
                "Reverb Decay",
                2.5,
                FloatRange::Linear {
                    min: 0.2,
                    max: 20.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(30.0))
            .with_unit(" s"),
            reverb_damp: percent_param("Reverb Damping", 0.45),
            reverb_predelay: time_param("Reverb Pre-Delay", 20.0, 200.0),
            reverb_width: percent_param("Reverb Width", 0.9),
            reverb_mod: percent_param("Reverb Modulation", 0.35),
            oversample: int_param("Oversampling", 2, 1, 4),

            vco_a_wave: int_param("VCO A Waveform", 0, 0, 3),
            vco_a_on: bool_param("VCO A On", true),
            vco_a_tune: unit_param("VCO A Tune", 0.0, -24.0, 24.0).with_unit(" st"),
            vco_a_fine: unit_param("VCO A Fine", 0.0, -100.0, 100.0).with_unit(" ct"),
            vco_a_pw: unit_param("VCO A Pulse Width", 0.5, 0.05, 0.95),
            vco_a_level: percent_param("VCO A Level", 0.8),

            vco_b_wave: int_param("VCO B Waveform", 0, 0, 3),
            vco_b_on: bool_param("VCO B On", true),
            vco_b_tune: unit_param("VCO B Tune", 0.0, -24.0, 24.0).with_unit(" st"),
            vco_b_fine: unit_param("VCO B Fine", 7.0, -100.0, 100.0).with_unit(" ct"),
            vco_b_pw: unit_param("VCO B Pulse Width", 0.5, 0.05, 0.95),
            vco_b_level: percent_param("VCO B Level", 0.7),

            sub_level: percent_param("Sub Level", 0.25),
            sub_octave: int_param("Sub Octave", 1, 1, 2),
            noise_level: percent_param("Noise Level", 0.0),
            noise_pink: bool_param("Pink Noise", false),
            ring_level: percent_param("Ring Level", 0.0),

            hpf_cutoff: freq_param("HPF Cutoff", 30.0, 20.0, 2_000.0),
            hpf_res: percent_param("HPF Resonance", 0.1),
            lpf_cutoff: freq_param("LPF Cutoff", 4_000.0, 40.0, 18_000.0),
            lpf_res: percent_param("LPF Resonance", 0.2),
            filter_drive: percent_param("Filter Drive", 0.25),
            filter_env_amount: percent_param("Filter Env Amount", 0.45),
            filter_kbd_track: percent_param("Filter Key Track", 0.3),

            fenv_il: percent_param("Filter Env Initial Level", 0.0),
            fenv_al: percent_param("Filter Env Attack Level", 0.8),
            fenv_a: time_param("Filter Attack", 800.0, 5_000.0),
            fenv_d: time_param("Filter Decay", 1_200.0, 8_000.0),
            fenv_s: percent_param("Filter Sustain", 0.35),
            fenv_r: time_param("Filter Release", 900.0, 8_000.0),

            aenv_a: time_param("Amp Attack", 20.0, 5_000.0),
            aenv_d: time_param("Amp Decay", 600.0, 8_000.0),
            aenv_s: percent_param("Amp Sustain", 0.8),
            aenv_r: time_param("Amp Release", 500.0, 8_000.0),

            l2_vco_a_wave: int_param("Layer II VCO A Waveform", 0, 0, 3),
            l2_vco_a_on: bool_param("Layer II VCO A On", true),
            l2_vco_a_tune: unit_param("Layer II VCO A Tune", 0.0, -24.0, 24.0).with_unit(" st"),
            l2_vco_a_fine: unit_param("Layer II VCO A Fine", 0.0, -100.0, 100.0).with_unit(" ct"),
            l2_vco_a_pw: unit_param("Layer II VCO A Pulse Width", 0.5, 0.05, 0.95),
            l2_vco_a_level: percent_param("Layer II VCO A Level", 0.8),

            l2_vco_b_wave: int_param("Layer II VCO B Waveform", 0, 0, 3),
            l2_vco_b_on: bool_param("Layer II VCO B On", true),
            l2_vco_b_tune: unit_param("Layer II VCO B Tune", 0.0, -24.0, 24.0).with_unit(" st"),
            l2_vco_b_fine: unit_param("Layer II VCO B Fine", 7.0, -100.0, 100.0).with_unit(" ct"),
            l2_vco_b_pw: unit_param("Layer II VCO B Pulse Width", 0.5, 0.05, 0.95),
            l2_vco_b_level: percent_param("Layer II VCO B Level", 0.7),

            l2_sub_level: percent_param("Layer II Sub Level", 0.25),
            l2_sub_octave: int_param("Layer II Sub Octave", 1, 1, 2),
            l2_noise_level: percent_param("Layer II Noise Level", 0.0),
            l2_noise_pink: bool_param("Layer II Pink Noise", false),
            l2_ring_level: percent_param("Layer II Ring Level", 0.0),

            l2_hpf_cutoff: freq_param("Layer II HPF Cutoff", 30.0, 20.0, 2_000.0),
            l2_hpf_res: percent_param("Layer II HPF Resonance", 0.1),
            l2_lpf_cutoff: freq_param("Layer II LPF Cutoff", 4_000.0, 40.0, 18_000.0),
            l2_lpf_res: percent_param("Layer II LPF Resonance", 0.2),
            l2_filter_drive: percent_param("Layer II Filter Drive", 0.25),
            l2_filter_env_amount: percent_param("Layer II Filter Env Amount", 0.45),
            l2_filter_kbd_track: percent_param("Layer II Filter Key Track", 0.3),

            l2_fenv_il: percent_param("Layer II Filter Env Initial Level", 0.0),
            l2_fenv_al: percent_param("Layer II Filter Env Attack Level", 0.8),
            l2_fenv_a: time_param("Layer II Filter Attack", 800.0, 5_000.0),
            l2_fenv_d: time_param("Layer II Filter Decay", 1_200.0, 8_000.0),
            l2_fenv_s: percent_param("Layer II Filter Sustain", 0.35),
            l2_fenv_r: time_param("Layer II Filter Release", 900.0, 8_000.0),

            l2_aenv_a: time_param("Layer II Amp Attack", 20.0, 5_000.0),
            l2_aenv_d: time_param("Layer II Amp Decay", 600.0, 8_000.0),
            l2_aenv_s: percent_param("Layer II Amp Sustain", 0.8),
            l2_aenv_r: time_param("Layer II Amp Release", 500.0, 8_000.0),

            l2_at_cutoff: percent_param("Layer II AT to Cutoff", 0.38),
            l2_at_vca: percent_param("Layer II AT to VCA", 0.22),
            l2_at_vibrato: percent_param("Layer II AT to Vibrato", 0.12),
            l2_velocity_sens: percent_param("Layer II Velocity Sensitivity", 0.6),
        }
    }
}

impl NoctyraParams {
    fn osc_params(on: bool, wave: i32, tune: f32, fine: f32, pw: f32, level: f32) -> OscParams {
        OscParams {
            on,
            wave: Waveform::from_index(wave),
            tune,
            fine,
            pulse_width: pw,
            level,
        }
    }

    fn layer_one(&self) -> LayerParams {
        LayerParams {
            vco: [
                Self::osc_params(
                    self.vco_a_on.value(),
                    self.vco_a_wave.value(),
                    self.vco_a_tune.value(),
                    self.vco_a_fine.value(),
                    self.vco_a_pw.value(),
                    self.vco_a_level.value(),
                ),
                Self::osc_params(
                    self.vco_b_on.value(),
                    self.vco_b_wave.value(),
                    self.vco_b_tune.value(),
                    self.vco_b_fine.value(),
                    self.vco_b_pw.value(),
                    self.vco_b_level.value(),
                ),
            ],
            sub_level: self.sub_level.value(),
            sub_octave: self.sub_octave.value(),
            noise_level: self.noise_level.value(),
            noise_pink: self.noise_pink.value(),
            ring_level: self.ring_level.value(),
            hpf_cutoff: self.hpf_cutoff.value(),
            hpf_res: self.hpf_res.value(),
            lpf_cutoff: self.lpf_cutoff.value(),
            lpf_res: self.lpf_res.value(),
            filter_drive: self.filter_drive.value(),
            filter_env_amount: self.filter_env_amount.value(),
            filter_kbd_track: self.filter_kbd_track.value(),
            aftertouch_cutoff: self.at_cutoff.value(),
            aftertouch_vca: self.at_vca.value(),
            aftertouch_vibrato: self.at_vibrato.value(),
            velocity_sens: self.velocity_sens.value(),
            filter_env: EnvSettings {
                attack_ms: self.fenv_a.value(),
                decay_ms: self.fenv_d.value(),
                sustain: self.fenv_s.value(),
                release_ms: self.fenv_r.value(),
                initial_level: self.fenv_il.value(),
                attack_level: self.fenv_al.value(),
            },
            amp_env: EnvSettings {
                attack_ms: self.aenv_a.value(),
                decay_ms: self.aenv_d.value(),
                sustain: self.aenv_s.value(),
                release_ms: self.aenv_r.value(),
                initial_level: 0.0,
                attack_level: 1.0,
            },
        }
    }

    fn layer_two(&self) -> LayerParams {
        LayerParams {
            vco: [
                Self::osc_params(
                    self.l2_vco_a_on.value(),
                    self.l2_vco_a_wave.value(),
                    self.l2_vco_a_tune.value(),
                    self.l2_vco_a_fine.value(),
                    self.l2_vco_a_pw.value(),
                    self.l2_vco_a_level.value(),
                ),
                Self::osc_params(
                    self.l2_vco_b_on.value(),
                    self.l2_vco_b_wave.value(),
                    self.l2_vco_b_tune.value(),
                    self.l2_vco_b_fine.value(),
                    self.l2_vco_b_pw.value(),
                    self.l2_vco_b_level.value(),
                ),
            ],
            sub_level: self.l2_sub_level.value(),
            sub_octave: self.l2_sub_octave.value(),
            noise_level: self.l2_noise_level.value(),
            noise_pink: self.l2_noise_pink.value(),
            ring_level: self.l2_ring_level.value(),
            hpf_cutoff: self.l2_hpf_cutoff.value(),
            hpf_res: self.l2_hpf_res.value(),
            lpf_cutoff: self.l2_lpf_cutoff.value(),
            lpf_res: self.l2_lpf_res.value(),
            filter_drive: self.l2_filter_drive.value(),
            filter_env_amount: self.l2_filter_env_amount.value(),
            filter_kbd_track: self.l2_filter_kbd_track.value(),
            aftertouch_cutoff: self.l2_at_cutoff.value(),
            aftertouch_vca: self.l2_at_vca.value(),
            aftertouch_vibrato: self.l2_at_vibrato.value(),
            velocity_sens: self.l2_velocity_sens.value(),
            filter_env: EnvSettings {
                attack_ms: self.l2_fenv_a.value(),
                decay_ms: self.l2_fenv_d.value(),
                sustain: self.l2_fenv_s.value(),
                release_ms: self.l2_fenv_r.value(),
                initial_level: self.l2_fenv_il.value(),
                attack_level: self.l2_fenv_al.value(),
            },
            amp_env: EnvSettings {
                attack_ms: self.l2_aenv_a.value(),
                decay_ms: self.l2_aenv_d.value(),
                sustain: self.l2_aenv_s.value(),
                release_ms: self.l2_aenv_r.value(),
                initial_level: 0.0,
                attack_level: 1.0,
            },
        }
    }

    /// Copies the audio-thread subset of the parameters into a plain struct.
    pub fn snapshot(&self) -> SynthParams {
        SynthParams {
            pitch_bend: 0.0,
            pitch_bend_range: self.pitch_bend_range.value(),
            portamento_ms: self.portamento_ms.value(),
            ribbon: self.ribbon.value(),
            mod_wheel: 0.0,
            layer_mode: self.layer_mode.value(),
            layer_balance: self.layer_balance.value(),
            layer1_transpose: self.layer1_transpose.value(),
            layer2_transpose: self.layer2_transpose.value(),
            split_point: self.split_point.value(),
            arp: ArpParams {
                on: self.arp_on.value(),
                mode: ArpMode::from_index(self.arp_mode.value()),
                rate: ArpRate::from_index(self.arp_rate.value()),
                octaves: self.arp_octaves.value().clamp(1, 4) as u8,
                gate: self.arp_gate.value(),
                latch: self.arp_latch.value(),
                swing: self.arp_swing.value(),
            },
            layers: [self.layer_one(), self.layer_two()],
            vibrato_rate: 5.5,
            unison_voices: self.unison_voices.value().clamp(1, 5),
            unison_detune: self.unison_detune.value(),
            unison_spread: self.unison_spread.value(),
            unison_phase: self.unison_phase.value(),
            lpf_slope: self.lpf_slope.value(),
            lfo_pitch_rate: self.lfo_pitch_rate.value(),
            lfo_pitch_depth: self.lfo_pitch_depth.value(),
            lfo_filter_rate: self.lfo_filter_rate.value(),
            lfo_filter_depth: self.lfo_filter_depth.value(),
            lfo_shape: LfoShape::from_index(self.lfo_shape.value()),
            random_pitch: self.random_pitch.value(),
            random_filter: self.random_filter.value(),
            slow_mod_rate: self.slow_mod_rate.value(),
            slow_mod_depth: self.slow_mod_depth.value(),
            note_phase_random: self.note_phase_random.value(),
            attack_variation: self.attack_variation.value(),
            pitch_drift: self.pitch_drift.value(),
            velocity_brightness: self.velocity_brightness.value(),
            sat_amount: self.sat_amount.value(),
            dist_amount: self.dist_amount.value(),
            eq_low_db: self.eq_low_db.value(),
            eq_mid_db: self.eq_mid_db.value(),
            eq_high_db: self.eq_high_db.value(),
            stereo_width: self.stereo_width.value(),
            master_gain: 10.0_f32.powf(self.master_gain.value() / 20.0),
            oversample: self.oversample.value(),
            brilliance: self.brilliance.value(),
            chorus_rate: self.chorus_rate.value(),
            chorus_depth: self.chorus_depth.value(),
            chorus_mix: self.chorus_mix.value(),
            tremolo_rate: self.tremolo_rate.value(),
            tremolo_depth: self.tremolo_depth.value(),
        }
    }

    /// Audio-thread snapshot of the global 80s reverb.
    pub fn reverb_params(&self) -> ReverbParams {
        ReverbParams {
            on: self.reverb_on.value(),
            mode: ReverbMode::from_index(self.reverb_mode.value()),
            mix: self.reverb_mix.value(),
            size: self.reverb_size.value(),
            decay_s: self.reverb_decay.value(),
            damp: self.reverb_damp.value(),
            predelay_ms: self.reverb_predelay.value(),
            width: self.reverb_width.value(),
            modulation: self.reverb_mod.value(),
        }
    }
}

// ---------------------------------------------------------------------------
// MIDI events
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
enum TimedKind {
    #[default]
    None,
    NoteOn {
        note: u8,
        velocity: u8,
        channel: u8,
        note_id: i32,
    },
    NoteOff {
        note: u8,
        channel: u8,
        note_id: i32,
    },
    PolyPressure {
        note: u8,
        pressure: u8,
        channel: u8,
        note_id: i32,
    },
    PolyTimbre {
        note: u8,
        value: f32,
        channel: u8,
        note_id: i32,
    },
    PolyTuning {
        note: u8,
        tuning: f32,
        channel: u8,
        note_id: i32,
    },
    PitchBend {
        value: f32,
        channel: u8,
    },
    ModWheel {
        value: f32,
    },
    ChannelPressure {
        value: f32,
        channel: u8,
    },
    Timbre {
        value: f32,
        channel: u8,
    },
    AllSoundOff,
}

#[derive(Clone, Copy, Default)]
struct TimedEvent {
    timing: u32,
    kind: TimedKind,
}

// ---------------------------------------------------------------------------
// Plugin
// ---------------------------------------------------------------------------

pub struct KlyntoneNoctyra {
    params: Arc<NoctyraParams>,
    shared: Arc<SharedState>,
    engine: Engine,
}

impl Default for KlyntoneNoctyra {
    fn default() -> Self {
        let shared = SharedState::new();
        Self {
            params: Arc::new(NoctyraParams::default()),
            shared: shared.clone(),
            engine: Engine::new(shared),
        }
    }
}

impl KlyntoneNoctyra {
    fn collect_events(
        context: &mut impl ProcessContext<Self>,
        events: &mut [TimedEvent; 1024],
    ) -> usize {
        let mut count = 0;
        while let Some(event) = context.next_event() {
            if count >= events.len() {
                break;
            }

            let kind = match event {
                NoteEvent::NoteOn {
                    key,
                    velocity,
                    channel,
                    voice_id,
                    ..
                } => key.number().map(|note| {
                    let channel = channel.number().unwrap_or(0);
                    let note_id = voice_id
                        .id()
                        .unwrap_or_else(|| note as i32 | ((channel as i32) << 16));
                    TimedKind::NoteOn {
                        note,
                        velocity: (velocity.clamp(0.0, 1.0) * 127.0).round() as u8,
                        channel,
                        note_id,
                    }
                }),
                NoteEvent::NoteOff {
                    key,
                    channel,
                    voice_id,
                    ..
                }
                | NoteEvent::Choke {
                    key,
                    channel,
                    voice_id,
                    ..
                } => key.number().map(|note| {
                    let channel = channel.number().unwrap_or(0);
                    let note_id = voice_id
                        .id()
                        .unwrap_or_else(|| note as i32 | ((channel as i32) << 16));
                    TimedKind::NoteOff {
                        note,
                        channel,
                        note_id,
                    }
                }),
                NoteEvent::PolyPressure {
                    key,
                    pressure,
                    channel,
                    voice_id,
                    ..
                } => key.number().map(|note| {
                    let channel = channel.number().unwrap_or(0);
                    let note_id = voice_id
                        .id()
                        .unwrap_or_else(|| note as i32 | ((channel as i32) << 16));
                    TimedKind::PolyPressure {
                        note,
                        pressure: (pressure.clamp(0.0, 1.0) * 127.0).round() as u8,
                        channel,
                        note_id,
                    }
                }),
                NoteEvent::PolyBrightness {
                    key,
                    brightness,
                    channel,
                    voice_id,
                    ..
                } => key.number().map(|note| {
                    let channel = channel.number().unwrap_or(0);
                    let note_id = voice_id
                        .id()
                        .unwrap_or_else(|| note as i32 | ((channel as i32) << 16));
                    TimedKind::PolyTimbre {
                        note,
                        value: brightness.clamp(0.0, 1.0),
                        channel,
                        note_id,
                    }
                }),
                NoteEvent::PolyTuning {
                    key,
                    tuning,
                    channel,
                    voice_id,
                    ..
                } => key.number().map(|note| {
                    let channel = channel.number().unwrap_or(0);
                    let note_id = voice_id
                        .id()
                        .unwrap_or_else(|| note as i32 | ((channel as i32) << 16));
                    TimedKind::PolyTuning {
                        note,
                        tuning,
                        channel,
                        note_id,
                    }
                }),
                NoteEvent::MidiPitchBend { value, channel, .. } => Some(TimedKind::PitchBend {
                    value: value.clamp(0.0, 1.0),
                    channel,
                }),
                NoteEvent::MidiChannelPressure {
                    pressure, channel, ..
                } => Some(TimedKind::ChannelPressure {
                    value: pressure.clamp(0.0, 1.0),
                    channel,
                }),
                NoteEvent::MidiCC {
                    cc, value, channel, ..
                } => match cc {
                    1 => Some(TimedKind::ModWheel {
                        value: value.clamp(0.0, 1.0),
                    }),
                    74 => Some(TimedKind::Timbre {
                        value: value.clamp(0.0, 1.0),
                        channel,
                    }),
                    120 | 123 => Some(TimedKind::AllSoundOff),
                    _ => None,
                },
                _ => None,
            };

            if let Some(kind) = kind {
                events[count] = TimedEvent {
                    timing: event.timing(),
                    kind,
                };
                count += 1;
            }
        }
        count
    }

    fn apply_event(&mut self, kind: TimedKind) {
        match kind {
            TimedKind::NoteOn {
                note,
                velocity,
                channel,
                note_id,
            } => self
                .engine
                .play_note_on(note, velocity as f32 / 127.0, channel, note_id),
            TimedKind::NoteOff {
                note,
                channel,
                note_id,
            } => self.engine.play_note_off(note, channel, note_id),
            TimedKind::PolyPressure {
                note,
                pressure,
                channel,
                note_id,
            } => self
                .engine
                .poly_pressure_channel(note, pressure as f32 / 127.0, channel, note_id),
            TimedKind::PolyTimbre {
                note,
                value,
                channel,
                note_id,
            } => self.engine.poly_timbre(note, value, channel, note_id),
            TimedKind::PolyTuning {
                note,
                tuning,
                channel,
                note_id,
            } => self.engine.poly_tuning(note, tuning, channel, note_id),
            TimedKind::PitchBend { value, channel } => {
                self.engine.channel_pitch_bend(channel, value)
            }
            TimedKind::ModWheel { value } => self.engine.set_mod_wheel(value),
            TimedKind::ChannelPressure { value, channel } => {
                self.engine.channel_pressure(channel, value)
            }
            TimedKind::Timbre { value, channel } => self.engine.channel_timbre(channel, value),
            TimedKind::AllSoundOff => self.engine.all_sound_off(),
            TimedKind::None => {}
        }
    }
}

impl Plugin for KlyntoneNoctyra {
    const NAME: &'static str = "Klyntone Noctyra";
    const VENDOR: &'static str = "Klyntone";
    const URL: &'static str = "https://github.com/dantejvar28/Klyntone";
    const EMAIL: &'static str = "hello@klyntone.local";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();
    type Editor = EguiEditor<NoctyraApp>;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let egui_state = EguiEditorState::from_size(
            nice_plug::editor::dpi::LogicalSize {
                width: 1100.0,
                height: 700.0,
            },
            1.0,
        );
        let settings = EguiNiceSettings::new()
            .with_tile("Klyntone Noctyra")
            .with_resize_hint(ResizeHint::resizable().with_min_max_logical_size(
                Some(nice_plug::editor::dpi::LogicalSize {
                    width: 700.0,
                    height: 500.0,
                }),
                Some(nice_plug::editor::dpi::LogicalSize {
                    width: 1920.0,
                    height: 1200.0,
                }),
            ));
        let app = NoctyraApp::new(self.params.clone(), self.shared.clone());
        create_egui_editor(egui_state, RepaintNotifier::new(), settings, app)
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.engine.set_params(self.params.snapshot());
        self.engine.set_reverb_params(self.params.reverb_params());
        self.engine.prepare(
            buffer_config.sample_rate,
            buffer_config.max_buffer_size as usize,
        );
        context.set_latency_samples(self.engine.latency_samples());
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
    }

    fn stop_processing(&mut self) {
        self.engine.all_sound_off();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let num_samples = buffer.samples();
        self.engine.set_params(self.params.snapshot());
        self.engine.set_reverb_params(self.params.reverb_params());
        // The arpeggiator follows host tempo; 120 BPM when the host does not
        // report one.
        self.engine.set_arp_tempo(context.transport().tempo);
        // Safe to call every block: the wrapper only restarts if it changed.
        context.set_latency_samples(self.engine.latency_samples());
        self.engine.drain_ui_commands();

        let mut events = [TimedEvent::default(); 1024];
        let event_count = Self::collect_events(context, &mut events);

        let output = buffer.as_slice();
        if output.len() < 2 {
            for channel in output.iter_mut() {
                channel[..num_samples].fill(0.0);
            }
            return ProcessStatus::Normal;
        }
        let (left, rest) = output.split_first_mut().unwrap();
        let (right, _) = rest.split_first_mut().unwrap();

        let started = Instant::now();
        let mut position = 0usize;

        for event in events.iter().take(event_count) {
            let target = (event.timing as usize).min(num_samples);
            if target > position {
                self.engine.render(
                    &mut left[position..target],
                    &mut right[position..target],
                    target - position,
                );
                position = target;
            }
            self.apply_event(event.kind);
        }

        if position < num_samples {
            self.engine.render(
                &mut left[position..num_samples],
                &mut right[position..num_samples],
                num_samples - position,
            );
        }

        let elapsed = started.elapsed().as_secs_f32();
        let budget = num_samples as f32 / self.engine.sample_rate().max(1.0);
        if budget > 0.0 {
            let instant = (elapsed / budget) * 100.0;
            let smoothed = self.shared.cpu() * 0.85 + instant * 0.15;
            self.shared.set_cpu(smoothed);
        }

        if self.engine.active_voice_count() > 0
            || self.engine.arp_has_pending()
            || self.engine.reverb_is_active()
        {
            ProcessStatus::KeepAlive
        } else {
            ProcessStatus::Normal
        }
    }
}

impl Vst3Plugin for KlyntoneNoctyra {
    const VST3_CLASS_ID: [u8; 16] = *b"KlyntoneNoctyra!";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth];
}

nice_plug::nice_export_vst3!(KlyntoneNoctyra);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_have_stable_ids() {
        let params = NoctyraParams::default();
        let ids: Vec<String> = params
            .param_map()
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();
        for expected in [
            "master_gain",
            "pitch_range",
            "portamento",
            "layer_mode",
            "layer_balance",
            "layer1_transpose",
            "layer2_transpose",
            "split_point",
            "arp_on",
            "arp_mode",
            "arp_rate",
            "arp_octaves",
            "arp_gate",
            "arp_latch",
            "arp_swing",
            "ribbon",
            "at_cutoff",
            "at_vca",
            "at_vibrato",
            "velocity_sens",
            "brilliance",
            "chorus_rate",
            "chorus_depth",
            "chorus_mix",
            "tremolo_rate",
            "tremolo_depth",
            "unison_voices",
            "unison_detune",
            "unison_spread",
            "unison_phase",
            "lpf_slope",
            "lfo_pitch_rate",
            "lfo_pitch_depth",
            "lfo_filter_rate",
            "lfo_filter_depth",
            "lfo_shape",
            "random_pitch",
            "random_filter",
            "slow_mod_rate",
            "slow_mod_depth",
            "note_phase_random",
            "attack_variation",
            "pitch_drift",
            "velocity_brightness",
            "sat_amount",
            "dist_amount",
            "eq_low_db",
            "eq_mid_db",
            "eq_high_db",
            "stereo_width",
            "reverb_on",
            "reverb_mode",
            "reverb_mix",
            "reverb_size",
            "reverb_decay",
            "reverb_damp",
            "reverb_predelay",
            "reverb_width",
            "reverb_mod",
            "oversample",
            "vco_a_wave",
            "vco_a_on",
            "vco_a_tune",
            "vco_a_fine",
            "vco_a_pw",
            "vco_a_level",
            "vco_b_wave",
            "vco_b_on",
            "vco_b_tune",
            "vco_b_fine",
            "vco_b_pw",
            "vco_b_level",
            "sub_level",
            "sub_octave",
            "noise_level",
            "noise_pink",
            "ring_level",
            "hpf_cutoff",
            "hpf_res",
            "lpf_cutoff",
            "lpf_res",
            "filter_drive",
            "filter_env_amt",
            "filter_kbd",
            "fenv_il",
            "fenv_al",
            "fenv_a",
            "fenv_d",
            "fenv_s",
            "fenv_r",
            "aenv_a",
            "aenv_d",
            "aenv_s",
            "aenv_r",
        ] {
            assert!(
                ids.contains(&expected.to_owned()),
                "missing param {expected}"
            );
        }
    }

    #[test]
    fn arp_params_have_musical_defaults_and_stable_indices() {
        let params = NoctyraParams::default();
        assert!(!params.arp_on.value());
        assert_eq!(params.arp_mode.value(), ArpMode::Up.index());
        assert_eq!(params.arp_rate.value(), ArpRate::Eighth.index());
        assert_eq!(params.arp_octaves.value(), 1);
        assert!((params.arp_gate.value() - 0.5).abs() < 1e-6);
        assert!(!params.arp_latch.value());
        assert!((params.arp_swing.value()).abs() < 1e-6);

        let snapshot = params.snapshot();
        assert!(!snapshot.arp.on);
        assert_eq!(snapshot.arp.mode, ArpMode::Up);
        assert_eq!(snapshot.arp.rate, ArpRate::Eighth);
        assert_eq!(snapshot.arp.octaves, 1);
        assert!((snapshot.arp.gate - 0.5).abs() < 1e-6);

        // Every enum position maps to the documented name and back.
        for (index, mode) in [
            (0, ArpMode::Up),
            (1, ArpMode::Down),
            (2, ArpMode::UpDown),
            (3, ArpMode::DownUp),
            (4, ArpMode::Random),
            (5, ArpMode::AsPlayed),
        ] {
            assert_eq!(ArpMode::from_index(index), mode);
            assert_eq!(mode.index(), index);
        }
        for (index, rate) in [
            (0, ArpRate::Quarter),
            (1, ArpRate::Eighth),
            (2, ArpRate::EighthTriplet),
            (3, ArpRate::Sixteenth),
            (4, ArpRate::SixteenthTriplet),
            (5, ArpRate::ThirtySecond),
        ] {
            assert_eq!(ArpRate::from_index(index), rate);
            assert_eq!(rate.index(), index);
        }
        assert!((ArpRate::Quarter.beats_per_step() - 1.0).abs() < 1e-9);
        assert!((ArpRate::Eighth.beats_per_step() - 0.5).abs() < 1e-9);
        assert!((ArpRate::EighthTriplet.beats_per_step() - 1.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn reverb_params_have_musical_defaults_and_stable_indices() {
        let params = NoctyraParams::default();
        assert!(params.reverb_on.value());
        assert_eq!(params.reverb_mode.value(), ReverbMode::Plate.index());
        assert!((params.reverb_mix.value() - 0.25).abs() < 1e-6);
        assert!((params.reverb_size.value() - 0.55).abs() < 1e-6);
        assert!((params.reverb_decay.value() - 2.5).abs() < 1e-6);
        assert!((params.reverb_damp.value() - 0.45).abs() < 1e-6);
        assert!((params.reverb_predelay.value() - 20.0).abs() < 1e-6);
        assert!((params.reverb_width.value() - 0.9).abs() < 1e-6);
        assert!((params.reverb_mod.value() - 0.35).abs() < 1e-6);

        let snapshot = params.reverb_params();
        assert!(snapshot.on);
        assert_eq!(snapshot.mode, ReverbMode::Plate);
        assert!((snapshot.mix - 0.25).abs() < 1e-6);
        assert!((snapshot.size - 0.55).abs() < 1e-6);
        assert!((snapshot.decay_s - 2.5).abs() < 1e-6);
        assert!((snapshot.damp - 0.45).abs() < 1e-6);
        assert!((snapshot.predelay_ms - 20.0).abs() < 1e-6);
        assert!((snapshot.width - 0.9).abs() < 1e-6);
        assert!((snapshot.modulation - 0.35).abs() < 1e-6);

        for (index, mode) in [
            (0, ReverbMode::Plate),
            (1, ReverbMode::Hall),
            (2, ReverbMode::Gated),
        ] {
            assert_eq!(ReverbMode::from_index(index), mode);
            assert_eq!(mode.index(), index);
            assert!(!mode.label().is_empty());
        }
    }

    #[test]
    fn snapshot_maps_waveforms_and_levels() {
        let mut params = NoctyraParams::default();
        params.vco_a_wave = int_param("VCO A Waveform", 3, 0, 3);
        params.vco_b_wave = int_param("VCO B Waveform", 1, 0, 3);
        params.vco_a_level = percent_param("VCO A Level", 0.42);
        params.lpf_cutoff = freq_param("LPF Cutoff", 1_234.0, 40.0, 18_000.0);
        let snapshot = params.snapshot();
        assert_eq!(snapshot.layers[0].vco[0].wave, Waveform::Triangle);
        assert_eq!(snapshot.layers[0].vco[1].wave, Waveform::Square);
        assert!((snapshot.layers[0].vco[0].level - 0.42).abs() < 1e-4);
        assert!((snapshot.layers[0].lpf_cutoff - 1_234.0).abs() < 1.0);
    }

    #[test]
    fn layer_two_snapshot_is_independent_from_layer_one() {
        let mut params = NoctyraParams::default();
        params.vco_a_wave = int_param("VCO A Waveform", 0, 0, 3);
        params.l2_vco_a_wave = int_param("Layer II VCO A Waveform", 3, 0, 3);
        params.vco_a_level = percent_param("VCO A Level", 0.2);
        params.l2_vco_a_level = percent_param("Layer II VCO A Level", 0.9);
        params.lpf_cutoff = freq_param("LPF Cutoff", 900.0, 40.0, 18_000.0);
        params.l2_lpf_cutoff = freq_param("Layer II LPF Cutoff", 7_000.0, 40.0, 18_000.0);
        let snapshot = params.snapshot();
        assert_eq!(snapshot.layers[0].vco[0].wave, Waveform::Saw);
        assert_eq!(snapshot.layers[1].vco[0].wave, Waveform::Triangle);
        assert!((snapshot.layers[0].vco[0].level - 0.2).abs() < 1e-4);
        assert!((snapshot.layers[1].vco[0].level - 0.9).abs() < 1e-4);
        assert!((snapshot.layers[0].lpf_cutoff - 900.0).abs() < 1.0);
        assert!((snapshot.layers[1].lpf_cutoff - 7_000.0).abs() < 1.0);
    }

    #[test]
    fn atomic_brass_parameters_snapshot_into_the_engine() {
        let mut params = NoctyraParams::default();
        params.unison_voices = int_param("Unison Voices", 5, 1, 5);
        params.unison_detune = unit_param("Unison Detune", 37.0, 0.0, 50.0);
        params.unison_spread = percent_param("Unison Spread", 0.9);
        params.unison_phase = percent_param("Unison Phase", 0.8);
        params.lpf_slope = int_param("LPF Slope", 24, 12, 24);
        params.lfo_pitch_rate = unit_param("Pitch LFO Rate", 6.0, 0.01, 20.0);
        params.lfo_pitch_depth = percent_param("Pitch LFO Depth", 0.3);
        params.lfo_filter_rate = unit_param("Filter LFO Rate", 0.8, 0.01, 20.0);
        params.lfo_filter_depth = percent_param("Filter LFO Depth", 0.4);
        params.lfo_shape = int_param("LFO Shape", 2, 0, 2);
        params.random_pitch = percent_param("Random Pitch", 0.2);
        params.random_filter = percent_param("Random Filter", 0.25);
        params.slow_mod_rate = unit_param("Slow Mod Rate", 0.15, 0.01, 2.0);
        params.slow_mod_depth = percent_param("Slow Mod Depth", 0.35);
        params.note_phase_random = percent_param("Note Phase Random", 0.7);
        params.attack_variation = percent_param("Attack Variation", 0.5);
        params.pitch_drift = percent_param("Pitch Drift", 0.4);
        params.velocity_brightness = percent_param("Velocity Brightness", 0.6);
        params.sat_amount = percent_param("Saturation", 0.45);
        params.dist_amount = percent_param("Distortion", 0.2);
        params.eq_low_db = eq_db_param("EQ Low", 4.0);
        params.eq_mid_db = eq_db_param("EQ Mid", -3.0);
        params.eq_high_db = eq_db_param("EQ High", 5.0);
        params.stereo_width = FloatParam::new(
            "Stereo Width",
            1.5,
            FloatRange::Linear { min: 0.0, max: 2.0 },
        );

        let snapshot = params.snapshot();
        assert_eq!(snapshot.unison_voices, 5);
        assert!((snapshot.unison_detune - 37.0).abs() < 1e-6);
        assert!((snapshot.unison_spread - 0.9).abs() < 1e-6);
        assert!((snapshot.unison_phase - 0.8).abs() < 1e-6);
        assert_eq!(snapshot.lpf_slope, 24);
        assert_eq!(snapshot.lfo_shape, LfoShape::Random);
        assert!((snapshot.lfo_pitch_depth - 0.3).abs() < 1e-6);
        assert!((snapshot.lfo_filter_depth - 0.4).abs() < 1e-6);
        assert!((snapshot.random_pitch - 0.2).abs() < 1e-6);
        assert!((snapshot.random_filter - 0.25).abs() < 1e-6);
        assert!((snapshot.slow_mod_depth - 0.35).abs() < 1e-6);
        assert!((snapshot.note_phase_random - 0.7).abs() < 1e-6);
        assert!((snapshot.attack_variation - 0.5).abs() < 1e-6);
        assert!((snapshot.pitch_drift - 0.4).abs() < 1e-6);
        assert!((snapshot.velocity_brightness - 0.6).abs() < 1e-6);
        assert!((snapshot.sat_amount - 0.45).abs() < 1e-6);
        assert!((snapshot.dist_amount - 0.2).abs() < 1e-6);
        assert!((snapshot.eq_low_db - 4.0).abs() < 1e-6);
        assert!((snapshot.eq_mid_db + 3.0).abs() < 1e-6);
        assert!((snapshot.eq_high_db - 5.0).abs() < 1e-6);
        assert!((snapshot.stereo_width - 1.5).abs() < 1e-6);
    }

    #[test]
    fn default_patch_is_audible_when_played() {
        let shared = SharedState::new();
        let mut engine = Engine::new(shared);
        engine.prepare(48_000.0, 512);
        engine.set_params(NoctyraParams::default().snapshot());
        engine.note_on(60, 0.9);
        let mut peak = 0.0_f32;
        for _ in 0..16 {
            let mut left = [0.0_f32; 512];
            let mut right = [0.0_f32; 512];
            engine.render(&mut left, &mut right, 512);
            peak = peak.max(left.iter().fold(0.0_f32, |p, s| p.max(s.abs())));
        }
        assert!(peak > 0.001, "default patch rendered silence, peak {peak}");
    }
}
