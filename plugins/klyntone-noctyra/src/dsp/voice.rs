//! A single NOCTYRA voice: two VCOs, sub, noise, ring, HPF/LPF, two envelopes
//! and the per-voice expression path (velocity, poly aftertouch, glide, MPE
//! pitch bend and timbre).
//!
//! Unison is internal to the voice: up to five detuned/phase-offset copies are
//! summed and panned, but the note still owns one filter pair and one of the
//! eight physical voices. That keeps voice stealing and CPU predictable.

use core::f32::consts::PI;

use crate::dsp::arp::ArpParams;
use crate::dsp::envelope::{Adsr, EnvSettings};
use crate::dsp::filter::{FilterMode, FilterSlope, LowPassBank, OnePole, Svf};
use crate::dsp::lfo::{Lfo, LfoShape, hash_unit};
use crate::dsp::oscillator::{Drift, Noise, Oscillator, Waveform, midi_to_hz};

pub const MAX_VOICES: usize = 8;
pub const MAX_UNISON: usize = 5;
/// How much CC74/timbre moves the cutoff at full deflection, in octaves.
const TIMBRE_OCTAVES: f32 = 2.0;

#[derive(Clone, Copy, Debug)]
pub struct OscParams {
    pub on: bool,
    pub wave: Waveform,
    pub tune: f32,
    pub fine: f32,
    pub pulse_width: f32,
    pub level: f32,
}

impl Default for OscParams {
    fn default() -> Self {
        Self {
            on: true,
            wave: Waveform::Saw,
            tune: 0.0,
            fine: 0.0,
            pulse_width: 0.5,
            level: 0.8,
        }
    }
}

/// The complete sound of one layer. Layer I and layer II each own one of these,
/// which is what makes dual/split patches independent rather than just
/// transposed copies.
#[derive(Clone, Copy, Debug)]
pub struct LayerParams {
    pub vco: [OscParams; 2],
    pub sub_level: f32,
    pub sub_octave: i32,
    pub noise_level: f32,
    pub noise_pink: bool,
    pub ring_level: f32,

    pub hpf_cutoff: f32,
    pub hpf_res: f32,
    pub lpf_cutoff: f32,
    pub lpf_res: f32,
    pub filter_drive: f32,
    pub filter_env_amount: f32,
    pub filter_kbd_track: f32,

    pub aftertouch_cutoff: f32,
    pub aftertouch_vca: f32,
    pub aftertouch_vibrato: f32,
    pub velocity_sens: f32,

    pub filter_env: EnvSettings,
    pub amp_env: EnvSettings,
}

impl Default for LayerParams {
    fn default() -> Self {
        Self {
            vco: [
                OscParams::default(),
                OscParams {
                    level: 0.7,
                    fine: 7.0,
                    ..OscParams::default()
                },
            ],
            sub_level: 0.25,
            sub_octave: 1,
            noise_level: 0.0,
            noise_pink: false,
            ring_level: 0.0,
            hpf_cutoff: 30.0,
            hpf_res: 0.1,
            lpf_cutoff: 4_000.0,
            lpf_res: 0.2,
            filter_drive: 0.25,
            filter_env_amount: 0.45,
            filter_kbd_track: 0.3,
            aftertouch_cutoff: 0.38,
            aftertouch_vca: 0.22,
            aftertouch_vibrato: 0.12,
            velocity_sens: 0.6,
            filter_env: EnvSettings::FILTER,
            amp_env: EnvSettings::AMP,
        }
    }
}

/// Everything the audio thread needs for one block of synthesis. Copyable and
/// free of allocations so it can be snapshotted from the parameter store.
#[derive(Clone, Copy, Debug)]
pub struct SynthParams {
    pub pitch_bend: f32,
    pub pitch_bend_range: f32,
    pub portamento_ms: f32,
    pub ribbon: f32,
    pub mod_wheel: f32,

    pub layer_mode: i32,
    pub layer_balance: f32,
    pub layer1_transpose: f32,
    pub layer2_transpose: f32,
    pub split_point: i32,

    pub arp: ArpParams,

    pub layers: [LayerParams; 2],

    pub vibrato_rate: f32,

    // Unison.
    pub unison_voices: i32,
    pub unison_detune: f32,
    pub unison_spread: f32,
    pub unison_phase: f32,

    // Filter.
    pub lpf_slope: i32,

    // Modulation.
    pub lfo_pitch_rate: f32,
    pub lfo_pitch_depth: f32,
    pub lfo_filter_rate: f32,
    pub lfo_filter_depth: f32,
    pub lfo_shape: LfoShape,
    pub random_pitch: f32,
    pub random_filter: f32,
    pub slow_mod_rate: f32,
    pub slow_mod_depth: f32,

    // Organic per-note variation.
    pub note_phase_random: f32,
    pub attack_variation: f32,
    pub pitch_drift: f32,
    pub velocity_brightness: f32,

    // Global tone chain.
    pub sat_amount: f32,
    pub dist_amount: f32,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub eq_high_db: f32,
    pub stereo_width: f32,

    pub master_gain: f32,
    pub oversample: i32,
    pub brilliance: f32,
    pub chorus_rate: f32,
    pub chorus_depth: f32,
    pub chorus_mix: f32,
    pub tremolo_rate: f32,
    pub tremolo_depth: f32,
}

impl Default for SynthParams {
    fn default() -> Self {
        Self {
            pitch_bend: 0.0,
            pitch_bend_range: 2.0,
            portamento_ms: 0.0,
            ribbon: 0.0,
            mod_wheel: 0.0,
            layer_mode: 0,
            layer_balance: 0.5,
            layer1_transpose: 0.0,
            layer2_transpose: 0.0,
            split_point: 60,
            arp: ArpParams::default(),
            layers: [LayerParams::default(), LayerParams::default()],
            vibrato_rate: 5.5,
            unison_voices: 1,
            unison_detune: 12.0,
            unison_spread: 0.6,
            unison_phase: 0.5,
            lpf_slope: 12,
            lfo_pitch_rate: 5.2,
            lfo_pitch_depth: 0.0,
            lfo_filter_rate: 0.6,
            lfo_filter_depth: 0.0,
            lfo_shape: LfoShape::Sine,
            random_pitch: 0.0,
            random_filter: 0.0,
            slow_mod_rate: 0.12,
            slow_mod_depth: 0.0,
            note_phase_random: 0.5,
            attack_variation: 0.0,
            pitch_drift: 0.2,
            velocity_brightness: 0.0,
            sat_amount: 0.0,
            dist_amount: 0.0,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.0,
            stereo_width: 1.0,
            master_gain: 0.5,
            oversample: 2,
            brilliance: 0.0,
            chorus_rate: 0.5,
            chorus_depth: 0.35,
            chorus_mix: 0.3,
            tremolo_rate: 4.5,
            tremolo_depth: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
struct UnisonCopy {
    osc_a: Oscillator,
    osc_b: Oscillator,
    sub: Oscillator,
    drift_a: Drift,
    drift_b: Drift,
    detune_cents: f32,
    pan_l: f32,
    pan_r: f32,
    drift_a_cents: f32,
    drift_b_cents: f32,
}

impl UnisonCopy {
    fn new(seed: u32) -> Self {
        Self {
            osc_a: Oscillator::new(0.0),
            osc_b: Oscillator::new(0.37),
            sub: Oscillator::new(0.5),
            drift_a: Drift::new(seed.wrapping_mul(2).wrapping_add(1)),
            drift_b: Drift::new(seed.wrapping_mul(2).wrapping_add(77)),
            detune_cents: 0.0,
            pan_l: 1.0,
            pan_r: 1.0,
            drift_a_cents: 0.0,
            drift_b_cents: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Voice {
    active: bool,
    released: bool,
    pub source_note: u8,
    pub sounding_note: u8,
    /// MIDI channel of the note (MPE member channel).
    pub channel: u8,
    /// Host note ID, or a deterministic key/channel fallback.
    pub note_id: i32,
    /// 0 = layer I, 1 = layer II.
    pub layer: u8,
    velocity: f32,
    layer_gain: f32,
    seq: u64,
    seed: u32,
    sample_rate: f32,

    target_freq: f32,
    current_freq: f32,
    glide_coeff: f32,
    aftertouch: f32,
    aftertouch_target: f32,
    /// Per-note MPE pitch bend in [-1, 1], scaled by `pitch_bend_range`.
    note_bend: f32,
    /// Per-note MPE tuning in semitones.
    note_tuning: f32,
    /// Per-note CC74/timbre in [0, 1], 0.5 is neutral.
    timbre: f32,

    copies: [UnisonCopy; MAX_UNISON],
    unison_count: usize,
    noise: Noise,

    hpf_l: Svf,
    hpf_r: Svf,
    lpf_l: LowPassBank,
    lpf_r: LowPassBank,
    cutoff_smoother: OnePole,
    res_smoother: OnePole,
    hpf_cutoff_smoother: OnePole,
    hpf_res_smoother: OnePole,

    amp_env: Adsr,
    filter_env: Adsr,
    amp_env_scale: f32,
    filter_env_scale: f32,

    vibrato_phase: f32,
    pitch_lfo: Lfo,
    filter_lfo: Lfo,
    slow_lfo: Lfo,
    random_pitch_cents: f32,
    random_filter_octaves: f32,
    at_smoother: OnePole,
    level_a: OnePole,
    level_b: OnePole,
    level_sub: OnePole,
    level_noise: OnePole,
    level_ring: OnePole,

    params: SynthParams,
}

#[inline]
fn smoothing_coeff(ms: f32, sample_rate: f32) -> f32 {
    (1.0 - (-1.0 / ((ms * 0.001).max(1e-5) * sample_rate.max(1.0))).exp()).clamp(0.0, 1.0)
}

#[inline]
fn varied_env(env: EnvSettings, scale: f32) -> EnvSettings {
    let scale = scale.clamp(0.35, 2.5);
    EnvSettings {
        attack_ms: env.attack_ms * scale,
        decay_ms: env.decay_ms * (1.0 + (scale - 1.0) * 0.35),
        ..env
    }
}

#[inline]
fn osc_freq_for(base: f32, osc: &OscParams, extra_cents: f32) -> f32 {
    let semis = osc.tune + osc.fine / 100.0 + extra_cents / 100.0;
    base * 2.0_f32.powf(semis / 12.0)
}

impl Voice {
    pub fn new(seed: u32, sample_rate: f32) -> Self {
        let sr = sample_rate.max(1.0);
        let at_coeff = 1.0 - (-1.0 / (0.015 * sr)).exp();
        Self {
            active: false,
            released: false,
            source_note: 0,
            sounding_note: 0,
            channel: 0,
            note_id: -1,
            layer: 0,
            velocity: 0.0,
            layer_gain: 1.0,
            seq: 0,
            seed: seed.max(1),
            sample_rate: sr,
            target_freq: 0.0,
            current_freq: 0.0,
            glide_coeff: 0.0,
            aftertouch: 0.0,
            aftertouch_target: 0.0,
            note_bend: 0.0,
            note_tuning: 0.0,
            timbre: 0.5,
            copies: std::array::from_fn(|i| {
                UnisonCopy::new(seed.wrapping_mul(7).wrapping_add(i as u32 * 131))
            }),
            unison_count: 1,
            noise: Noise::new(seed.wrapping_mul(3).wrapping_add(11)),
            hpf_l: Svf::default(),
            hpf_r: Svf::default(),
            lpf_l: LowPassBank::default(),
            lpf_r: LowPassBank::default(),
            cutoff_smoother: OnePole::new(
                smoothing_coeff(1.5, sr),
                4_000.0_f32.ln() / 2.0_f32.ln(),
            ),
            res_smoother: OnePole::new(smoothing_coeff(3.0, sr), 0.2),
            hpf_cutoff_smoother: OnePole::new(
                smoothing_coeff(3.0, sr),
                30.0_f32.ln() / 2.0_f32.ln(),
            ),
            hpf_res_smoother: OnePole::new(smoothing_coeff(3.0, sr), 0.1),
            amp_env: Adsr::new(EnvSettings::AMP, sr),
            filter_env: Adsr::new(EnvSettings::FILTER, sr),
            amp_env_scale: 1.0,
            filter_env_scale: 1.0,
            vibrato_phase: 0.0,
            pitch_lfo: Lfo::new(seed.wrapping_mul(5).wrapping_add(17)),
            filter_lfo: Lfo::new(seed.wrapping_mul(5).wrapping_add(41)),
            slow_lfo: Lfo::new(seed.wrapping_mul(5).wrapping_add(73)),
            random_pitch_cents: 0.0,
            random_filter_octaves: 0.0,
            at_smoother: OnePole::new(at_coeff, 0.0),
            level_a: OnePole::new(0.002, 0.0),
            level_b: OnePole::new(0.002, 0.0),
            level_sub: OnePole::new(0.002, 0.0),
            level_noise: OnePole::new(0.002, 0.0),
            level_ring: OnePole::new(0.002, 0.0),
            params: SynthParams::default(),
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        self.amp_env.set_sample_rate(self.sample_rate);
        self.filter_env.set_sample_rate(self.sample_rate);
        let at_coeff = 1.0 - (-1.0 / (0.015 * self.sample_rate)).exp();
        self.at_smoother.set_coeff(at_coeff);
        self.cutoff_smoother
            .set_coeff(smoothing_coeff(1.5, self.sample_rate));
        self.res_smoother
            .set_coeff(smoothing_coeff(3.0, self.sample_rate));
        self.hpf_cutoff_smoother
            .set_coeff(smoothing_coeff(3.0, self.sample_rate));
        self.hpf_res_smoother
            .set_coeff(smoothing_coeff(3.0, self.sample_rate));
        self.pitch_lfo.set_sample_rate(self.sample_rate);
        self.filter_lfo.set_sample_rate(self.sample_rate);
        self.slow_lfo.set_sample_rate(self.sample_rate);
    }

    pub fn set_layer(&mut self, layer: u8) {
        self.layer = layer.min(1);
    }

    pub fn set_params(&mut self, params: &SynthParams) {
        self.params = *params;
        self.unison_count = params.unison_voices.clamp(1, MAX_UNISON as i32) as usize;
        self.update_unison_layout(params);
        self.apply_env_settings();

        if params.portamento_ms > 0.0 {
            let seconds = params.portamento_ms * 0.001;
            self.glide_coeff =
                (1.0 - (-1.0 / (seconds * self.sample_rate).max(1e-6)).exp()).clamp(0.0, 1.0);
        } else {
            self.glide_coeff = 0.0;
        }

        if self.active {
            let amount = self.drift_amount();
            for copy in &mut self.copies {
                copy.drift_a_cents = copy.drift_a.next(amount);
                copy.drift_b_cents = copy.drift_b.next(amount);
            }
        }
    }

    fn apply_env_settings(&mut self) {
        let layer = self.params.layers[self.layer.min(1) as usize];
        self.amp_env
            .set_settings(varied_env(layer.amp_env, self.amp_env_scale));
        self.filter_env
            .set_settings(varied_env(layer.filter_env, self.filter_env_scale));
    }

    fn update_unison_layout(&mut self, params: &SynthParams) {
        let count = self.unison_count.max(1);
        let detune = params.unison_detune.clamp(0.0, 50.0);
        let spread = params.unison_spread.clamp(0.0, 1.0);
        let norm = if count == 1 {
            1.0
        } else {
            1.0 / (count as f32).sqrt()
        };
        for (i, copy) in self.copies.iter_mut().enumerate() {
            if i >= count {
                copy.detune_cents = 0.0;
                copy.pan_l = 1.0;
                copy.pan_r = 1.0;
                continue;
            }
            let position = if count <= 1 {
                0.0
            } else {
                (i as f32 / (count - 1) as f32 - 0.5) * 2.0
            };
            copy.detune_cents = position * detune;
            if count == 1 {
                copy.pan_l = 1.0;
                copy.pan_r = 1.0;
            } else {
                let pan = position * spread;
                let angle = (pan + 1.0) * PI * 0.25;
                copy.pan_l = angle.cos() * norm;
                copy.pan_r = angle.sin() * norm;
            }
        }
    }

    fn drift_amount(&self) -> f32 {
        2.0 + self.params.pitch_drift.clamp(0.0, 1.0) * 10.0
    }

    #[inline]
    fn layer_params(&self) -> &LayerParams {
        &self.params.layers[self.layer.min(1) as usize]
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn is_released(&self) -> bool {
        self.released
    }

    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn aftertouch(&self) -> f32 {
        self.aftertouch
    }

    pub fn note_bend(&self) -> f32 {
        self.note_bend
    }

    pub fn note_tuning(&self) -> f32 {
        self.note_tuning
    }

    pub fn timbre(&self) -> f32 {
        self.timbre
    }

    pub fn layer_gain(&self) -> f32 {
        self.layer_gain
    }

    pub fn unison_count(&self) -> usize {
        self.unison_count
    }

    pub fn unison_detune_cents(&self) -> [f32; MAX_UNISON] {
        std::array::from_fn(|i| self.copies[i].detune_cents)
    }

    pub fn unison_pan(&self) -> ([f32; MAX_UNISON], [f32; MAX_UNISON]) {
        (
            std::array::from_fn(|i| self.copies[i].pan_l),
            std::array::from_fn(|i| self.copies[i].pan_r),
        )
    }

    /// Starts a fresh note on this voice. `glide_from` is the previous pitch in
    /// Hz when portamento should apply.
    #[allow(clippy::too_many_arguments)]
    pub fn note_on(
        &mut self,
        source_note: u8,
        sounding_note: u8,
        velocity: f32,
        layer_gain: f32,
        channel: u8,
        note_id: i32,
        layer: u8,
        glide_from: Option<f32>,
        seq: u64,
        params: &SynthParams,
    ) {
        self.layer = layer.min(1);
        self.amp_env_scale = 1.0;
        self.filter_env_scale = 1.0;
        self.set_params(params);
        self.source_note = source_note;
        self.sounding_note = sounding_note;
        self.channel = channel;
        self.note_id = note_id;
        self.velocity = velocity.clamp(0.0, 1.0);
        self.layer_gain = layer_gain.clamp(0.0, 1.0);
        self.seq = seq;
        self.active = true;
        self.released = false;
        self.aftertouch = 0.0;
        self.aftertouch_target = 0.0;
        self.note_bend = 0.0;
        self.note_tuning = 0.0;
        self.timbre = 0.5;
        self.at_smoother.reset(0.0);

        self.target_freq = midi_to_hz(sounding_note as f32);
        self.current_freq = match glide_from {
            Some(from) if from.is_finite() && from > 0.0 => from,
            _ => self.target_freq,
        };

        let note_seed = self
            .seed
            .wrapping_mul(0x9e37_79b9)
            .wrapping_add((seq as u32).wrapping_mul(0x85eb_ca6b))
            .wrapping_add(source_note as u32);
        let random_base = hash_unit(note_seed);
        let phase_base = params.note_phase_random.clamp(0.0, 1.0) * random_base;
        let phase_spread = params.unison_phase.clamp(0.0, 1.0);

        for (i, copy) in self.copies.iter_mut().enumerate() {
            let copy_phase = hash_unit(note_seed ^ (i as u32).wrapping_mul(0x27d4_eb2d));
            let phase = (phase_base + phase_spread * copy_phase).rem_euclid(1.0);
            copy.osc_a.reset(phase);
            copy.osc_b.reset((phase + 0.37).rem_euclid(1.0));
            copy.sub.reset((phase + 0.5).rem_euclid(1.0));
        }

        let pitch_random = hash_unit(note_seed ^ 0x68bc_21eb) * 2.0 - 1.0;
        self.random_pitch_cents = pitch_random * params.random_pitch.clamp(0.0, 1.0) * 20.0;
        let filter_random = hash_unit(note_seed ^ 0x1b87_3593) * 2.0 - 1.0;
        self.random_filter_octaves = filter_random * params.random_filter.clamp(0.0, 1.0) * 1.5;

        let attack_random = hash_unit(note_seed ^ 0x2545_f491) * 2.0 - 1.0;
        let variation = params.attack_variation.clamp(0.0, 1.0);
        self.amp_env_scale = (1.0 + attack_random * variation * 0.6).clamp(0.35, 2.5);
        let filter_attack_random = hash_unit(note_seed ^ 0x7f4a_7c15) * 2.0 - 1.0;
        self.filter_env_scale = (1.0 + filter_attack_random * variation * 0.8).clamp(0.35, 2.5);
        self.apply_env_settings();

        self.vibrato_phase = phase_base;
        self.pitch_lfo.reset((phase_base + 0.13).rem_euclid(1.0));
        self.filter_lfo.reset((phase_base + 0.41).rem_euclid(1.0));
        self.slow_lfo.reset((phase_base + 0.73).rem_euclid(1.0));

        self.hpf_l.reset();
        self.hpf_r.reset();
        self.lpf_l.reset();
        self.lpf_r.reset();
        let lp = self.params.layers[self.layer.min(1) as usize];
        self.cutoff_smoother.reset(lp.lpf_cutoff.max(15.0).log2());
        self.res_smoother.reset(lp.lpf_res);
        self.hpf_cutoff_smoother
            .reset(lp.hpf_cutoff.max(15.0).log2());
        self.hpf_res_smoother.reset(lp.hpf_res);

        self.amp_env.note_on();
        self.filter_env.note_on();
        let layer = self.params.layers[self.layer.min(1) as usize];
        self.level_a.reset(layer.vco[0].level);
        self.level_b.reset(layer.vco[1].level);
        self.level_sub.reset(layer.sub_level);
        self.level_noise.reset(layer.noise_level);
        self.level_ring.reset(layer.ring_level);
        let amount = self.drift_amount();
        for copy in &mut self.copies {
            copy.drift_a_cents = copy.drift_a.next(amount);
            copy.drift_b_cents = copy.drift_b.next(amount);
        }
    }

    pub fn note_off(&mut self) {
        if !self.active || self.released {
            return;
        }
        self.released = true;
        self.amp_env.note_off();
        self.filter_env.note_off();
    }

    pub fn set_aftertouch(&mut self, pressure: f32) {
        self.aftertouch_target = pressure.clamp(0.0, 1.0);
    }

    pub fn set_note_bend(&mut self, bend: f32) {
        self.note_bend = if bend.is_finite() {
            bend.clamp(-1.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn set_note_tuning(&mut self, semitones: f32) {
        self.note_tuning = if semitones.is_finite() {
            semitones.clamp(-128.0, 128.0)
        } else {
            0.0
        };
    }

    pub fn set_timbre(&mut self, timbre: f32) {
        self.timbre = if timbre.is_finite() {
            timbre.clamp(0.0, 1.0)
        } else {
            0.5
        };
    }

    pub fn kill(&mut self) {
        self.active = false;
        self.released = false;
        self.amp_env.reset();
        self.filter_env.reset();
        self.hpf_l.reset();
        self.hpf_r.reset();
        self.lpf_l.reset();
        self.lpf_r.reset();
        self.aftertouch = 0.0;
        self.aftertouch_target = 0.0;
        self.note_bend = 0.0;
        self.note_tuning = 0.0;
        self.timbre = 0.5;
    }

    /// Renders one stereo sample. Unison pan is preserved; both channels share
    /// one filter pair per note instead of one filter per unison copy.
    #[inline]
    pub fn render_stereo(&mut self) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }

        let sr = self.sample_rate;
        let p = &self.params;
        let lp = p.layers[self.layer.min(1) as usize];

        // Portamento.
        if self.glide_coeff > 0.0 {
            self.current_freq += (self.target_freq - self.current_freq) * self.glide_coeff;
        } else {
            self.current_freq = self.target_freq;
        }

        self.aftertouch = self.at_smoother.process(self.aftertouch_target);

        // Vibrato: mod wheel plus poly aftertouch (the CS-80 gesture).
        self.vibrato_phase += p.vibrato_rate / sr;
        if self.vibrato_phase >= 1.0 {
            self.vibrato_phase -= 1.0;
        }
        let vibrato_semis = (self.vibrato_phase * core::f32::consts::TAU).sin()
            * (p.mod_wheel * 0.35 + self.aftertouch * lp.aftertouch_vibrato * 1.4);

        let pitch_lfo = self.pitch_lfo.process(p.lfo_pitch_rate, sr, p.lfo_shape);
        let filter_lfo = self.filter_lfo.process(p.lfo_filter_rate, sr, p.lfo_shape);
        let slow_lfo = self.slow_lfo.process(p.slow_mod_rate, sr, p.lfo_shape);

        // Master bend + MPE per-note bend + poly tuning + ribbon + LFOs +
        // organic random offset.
        let bend_semis = p.pitch_bend * p.pitch_bend_range
            + self.note_bend * p.pitch_bend_range
            + self.note_tuning
            + p.ribbon
            + vibrato_semis
            + pitch_lfo * p.lfo_pitch_depth.clamp(0.0, 1.0) * 2.0
            + slow_lfo * p.slow_mod_depth.clamp(0.0, 1.0) * 0.35
            + self.random_pitch_cents / 100.0;
        let bend = 2.0_f32.powf(bend_semis / 12.0);
        let base_freq = (self.current_freq * bend).clamp(0.01, sr * 0.49);

        let level_a = self.level_a.process(lp.vco[0].level);
        let level_b = self.level_b.process(lp.vco[1].level);
        let level_sub = self.level_sub.process(lp.sub_level);
        let level_noise = self.level_noise.process(lp.noise_level);
        let level_ring = self.level_ring.process(lp.ring_level);
        let noise = self.noise.next(lp.noise_pink);
        let sub_divisor = if lp.sub_octave >= 2 { 4.0 } else { 2.0 };

        let mut mix_l = 0.0_f32;
        let mut mix_r = 0.0_f32;
        let unison_count = self.unison_count.min(MAX_UNISON);
        for copy in self.copies.iter_mut().take(unison_count) {
            let freq_a = osc_freq_for(
                base_freq,
                &lp.vco[0],
                copy.drift_a_cents + copy.detune_cents,
            );
            let freq_b = osc_freq_for(
                base_freq,
                &lp.vco[1],
                copy.drift_b_cents + copy.detune_cents,
            );
            let raw_a = if lp.vco[0].on {
                copy.osc_a
                    .next(freq_a, sr, lp.vco[0].wave, lp.vco[0].pulse_width)
            } else {
                0.0
            };
            let raw_b = if lp.vco[1].on {
                copy.osc_b
                    .next(freq_b, sr, lp.vco[1].wave, lp.vco[1].pulse_width)
            } else {
                0.0
            };
            let sub_freq = base_freq * 2.0_f32.powf(copy.detune_cents / 1_200.0) / sub_divisor;
            let sub = copy.sub.next(sub_freq, sr, Waveform::Square, 0.5);
            let ring = raw_a * raw_b * level_ring;
            let sample =
                raw_a * level_a + raw_b * level_b + sub * level_sub + noise * level_noise + ring;
            mix_l += sample * copy.pan_l;
            mix_r += sample * copy.pan_r;
        }

        // Filter contour: IL/AL + ADSR, aftertouch, timbre, keyboard tracking,
        // LFOs, velocity brightness and the per-note random offset.
        let fenv = self.filter_env.process();
        let env_octaves = lp.filter_env_amount * 5.0 * (fenv - 1.0);
        let at_octaves = lp.aftertouch_cutoff * self.aftertouch * 3.0;
        let kbd_octaves = lp.filter_kbd_track * (self.sounding_note as f32 - 60.0) / 12.0;
        let timbre_octaves = (self.timbre - 0.5) * 2.0 * TIMBRE_OCTAVES;
        let lfo_octaves = filter_lfo * p.lfo_filter_depth.clamp(0.0, 1.0) * 4.0;
        let slow_octaves = slow_lfo * p.slow_mod_depth.clamp(0.0, 1.0) * 1.5;
        let velocity_octaves = p.velocity_brightness.clamp(0.0, 1.0) * (self.velocity - 0.5) * 2.0;
        let cutoff_target = (lp.lpf_cutoff
            * 2.0_f32.powf(
                env_octaves
                    + at_octaves
                    + kbd_octaves
                    + timbre_octaves
                    + lfo_octaves
                    + slow_octaves
                    + velocity_octaves
                    + self.random_filter_octaves,
            ))
        .clamp(15.0, sr * 0.45);
        let cutoff = 2.0_f32
            .powf(self.cutoff_smoother.process(cutoff_target.log2()))
            .clamp(15.0, sr * 0.45);
        let resonance = self.res_smoother.process(lp.lpf_res);

        let hpf_target = (lp.hpf_cutoff).clamp(15.0, sr * 0.45);
        let hpf_cutoff = 2.0_f32
            .powf(self.hpf_cutoff_smoother.process(hpf_target.log2()))
            .clamp(15.0, sr * 0.45);
        let hpf_res = self.hpf_res_smoother.process(lp.hpf_res);

        let hpf_l = self
            .hpf_l
            .process(mix_l, hpf_cutoff, hpf_res, sr, FilterMode::HighPass);
        let hpf_r = self
            .hpf_r
            .process(mix_r, hpf_cutoff, hpf_res, sr, FilterMode::HighPass);

        let drive = lp.filter_drive.clamp(0.0, 1.0);
        let (sat_l, sat_r) = if drive > 0.0 {
            let gain = 1.0 + drive * 2.5;
            let makeup = 1.0 + drive * 0.6;
            (
                (hpf_l * gain).tanh() / makeup,
                (hpf_r * gain).tanh() / makeup,
            )
        } else {
            (hpf_l, hpf_r)
        };

        let slope = FilterSlope::from_db(p.lpf_slope);
        let lp_out_l = self.lpf_l.process(sat_l, cutoff, resonance, sr, slope);
        let lp_out_r = self.lpf_r.process(sat_r, cutoff, resonance, sr, slope);

        let amp = self.amp_env.process();
        let vel_gain = 1.0 - lp.velocity_sens + lp.velocity_sens * self.velocity;
        let expression = 1.0 + lp.aftertouch_vca * self.aftertouch;
        let gain = amp * vel_gain * expression * self.layer_gain;
        let mut out_l = lp_out_l * gain;
        let mut out_r = lp_out_r * gain;

        if self.released && self.amp_env.is_idle() {
            self.active = false;
        }

        if !out_l.is_finite() || !out_r.is_finite() {
            self.kill();
            return (0.0, 0.0);
        }
        // Flush values that would otherwise decay into denormals.
        if out_l.abs() < 1e-20 {
            out_l = 0.0;
        }
        if out_r.abs() < 1e-20 {
            out_r = 0.0;
        }
        (out_l, out_r)
    }

    /// Mono convenience wrapper used by offline tests and analysis.
    #[inline]
    pub fn render(&mut self) -> f32 {
        let (left, right) = self.render_stereo();
        (left + right) * 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render_note(params: &SynthParams, note: u8, samples: usize) -> Vec<f32> {
        let sr = 48_000.0;
        let mut voice = Voice::new(1, sr);
        voice.set_params(params);
        voice.note_on(note, note, 0.8, 1.0, 0, -1, 0, None, 1, params);
        (0..samples).map(|_| voice.render()).collect()
    }

    fn render_stereo_note(
        params: &SynthParams,
        note: u8,
        samples: usize,
        seq: u64,
    ) -> (Vec<f32>, Vec<f32>) {
        let sr = 48_000.0;
        let mut voice = Voice::new(1, sr);
        voice.set_params(params);
        voice.note_on(note, note, 0.8, 1.0, 0, -1, 0, None, seq, params);
        let mut left = Vec::with_capacity(samples);
        let mut right = Vec::with_capacity(samples);
        for _ in 0..samples {
            let (l, r) = voice.render_stereo();
            left.push(l);
            right.push(r);
        }
        (left, right)
    }

    fn unison_patch(voices: i32, detune: f32, spread: f32, phase: f32) -> SynthParams {
        SynthParams {
            unison_voices: voices,
            unison_detune: detune,
            unison_spread: spread,
            unison_phase: phase,
            ..SynthParams::default()
        }
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
    }

    #[test]
    fn voice_renders_audible_signal() {
        let params = SynthParams::default();
        let samples = render_note(&params, 60, 24_000);
        let peak = samples.iter().fold(0.0_f32, |p, s| p.max(s.abs()));
        let rms = rms(&samples);
        assert!(peak > 0.02, "peak {peak}");
        assert!(rms > 0.005, "rms {rms}");
        assert!(samples.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn voice_releases_to_silence() {
        let params = SynthParams::default();
        let sr = 48_000.0;
        let mut voice = Voice::new(1, sr);
        voice.set_params(&params);
        voice.note_on(60, 60, 0.8, 1.0, 0, -1, 0, None, 1, &params);
        for _ in 0..4_800 {
            voice.render();
        }
        voice.note_off();
        for _ in 0..(1.2 * sr) as usize {
            voice.render();
        }
        assert!(!voice.is_active());
    }

    #[test]
    fn aftertouch_changes_the_output() {
        let params = SynthParams {
            layers: [
                LayerParams {
                    aftertouch_cutoff: 1.0,
                    aftertouch_vca: 1.0,
                    ..LayerParams::default()
                },
                LayerParams::default(),
            ],
            ..SynthParams::default()
        };
        let sr = 48_000.0;
        let mut voice = Voice::new(1, sr);
        voice.set_params(&params);
        voice.note_on(48, 48, 0.8, 1.0, 0, -1, 0, None, 1, &params);
        for _ in 0..4_800 {
            voice.render();
        }
        let before: f32 = (0..2_000).map(|_| voice.render().abs()).sum();
        voice.set_aftertouch(1.0);
        for _ in 0..2_000 {
            voice.render();
        }
        let after: f32 = (0..2_000).map(|_| voice.render().abs()).sum();
        assert!(after > before * 1.2, "before {before} after {after}");
    }

    #[test]
    fn glide_moves_towards_target() {
        let params = SynthParams {
            portamento_ms: 200.0,
            ..SynthParams::default()
        };
        let sr = 48_000.0;
        let mut voice = Voice::new(1, sr);
        voice.set_params(&params);
        voice.note_on(
            60,
            60,
            0.8,
            1.0,
            0,
            -1,
            0,
            Some(midi_to_hz(48.0)),
            1,
            &params,
        );
        let start = voice.current_freq;
        for _ in 0..(0.2 * sr) as usize {
            voice.render();
        }
        let end = voice.current_freq;
        assert!(start < 150.0);
        assert!(end > 200.0, "glide did not move: {start} -> {end}");
    }

    #[test]
    fn mpe_bend_tuning_and_timbre_are_stored_per_voice() {
        let params = SynthParams::default();
        let sr = 48_000.0;
        let mut voice = Voice::new(1, sr);
        voice.set_params(&params);
        voice.note_on(60, 60, 0.8, 1.0, 3, 700, 0, None, 1, &params);
        voice.set_note_bend(-1.0);
        voice.set_note_tuning(2.0);
        voice.set_timbre(1.0);
        assert_eq!(voice.channel, 3);
        assert_eq!(voice.note_id, 700);
        assert!((voice.note_bend() + 1.0).abs() < 1e-6);
        assert!((voice.note_tuning() - 2.0).abs() < 1e-6);
        assert!((voice.timbre() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn layer_two_uses_its_own_patch() {
        let params = SynthParams {
            layers: [
                LayerParams::default(),
                LayerParams {
                    vco: [
                        OscParams {
                            on: false,
                            ..OscParams::default()
                        },
                        OscParams {
                            on: false,
                            ..OscParams::default()
                        },
                    ],
                    sub_level: 0.0,
                    noise_level: 0.0,
                    ring_level: 0.0,
                    ..LayerParams::default()
                },
            ],
            ..SynthParams::default()
        };
        let sr = 48_000.0;
        let mut voice = Voice::new(1, sr);
        voice.set_params(&params);
        voice.note_on(60, 60, 0.8, 1.0, 0, -1, 1, None, 1, &params);
        let peak = (0..4_800).fold(0.0_f32, |p, _| p.max(voice.render().abs()));
        assert!(peak < 1e-6, "layer II should be silent, peak {peak}");
    }

    #[test]
    fn unison_count_detune_and_spread_are_applied_per_note() {
        let params = unison_patch(5, 30.0, 1.0, 0.0);
        let sr = 48_000.0;
        let mut voice = Voice::new(1, sr);
        voice.set_params(&params);
        voice.note_on(60, 60, 0.8, 1.0, 0, -1, 0, None, 1, &params);
        assert_eq!(voice.unison_count(), 5);
        let detune = voice.unison_detune_cents();
        assert!((detune[0] + 30.0).abs() < 1e-5, "first {detune:?}");
        assert!(detune[2].abs() < 1e-5, "center {detune:?}");
        assert!((detune[4] - 30.0).abs() < 1e-5, "last {detune:?}");

        let (pan_l, pan_r) = voice.unison_pan();
        assert!(pan_l[0] > pan_r[0], "left copy should lean left");
        assert!(pan_r[4] > pan_l[4], "right copy should lean right");
        assert!(pan_l[4] < pan_l[0]);

        let samples = (0..4_800).map(|_| voice.render()).collect::<Vec<_>>();
        assert!(samples.iter().all(|s| s.is_finite()));
        assert!(rms(&samples) > 0.001);

        // A single unison copy is centered.
        let single = unison_patch(1, 50.0, 1.0, 1.0);
        let mut voice = Voice::new(1, sr);
        voice.set_params(&single);
        voice.note_on(60, 60, 0.8, 1.0, 0, -1, 0, None, 1, &single);
        let (pan_l, pan_r) = voice.unison_pan();
        assert!((pan_l[0] - pan_r[0]).abs() < 1e-6);
    }

    #[test]
    fn unison_detune_creates_beating_and_stereo_motion() {
        fn side_energy(params: &SynthParams) -> f32 {
            let (left, right) = render_stereo_note(params, 60, 24_000, 3);
            let side: Vec<f32> = left
                .iter()
                .zip(right.iter())
                .map(|(l, r)| (l - r) * 0.5)
                .collect();
            rms(&side)
        }

        let phase_locked = unison_patch(5, 0.0, 1.0, 0.0);
        let detuned = unison_patch(5, 40.0, 1.0, 0.0);
        let locked_side = side_energy(&phase_locked);
        let detuned_side = side_energy(&detuned);
        assert!(
            detuned_side > locked_side * 1.05,
            "detune should decorrelate the copies: {locked_side} -> {detuned_side}"
        );
    }

    #[test]
    fn lfo_filter_modulation_changes_the_voice() {
        let base = SynthParams {
            lfo_filter_depth: 0.0,
            lfo_filter_rate: 6.0,
            ..SynthParams::default()
        };
        let modulated = SynthParams {
            lfo_filter_depth: 1.0,
            lfo_filter_rate: 6.0,
            ..SynthParams::default()
        };
        let a = render_note(&base, 60, 24_000);
        let b = render_note(&modulated, 60, 24_000);
        let difference: Vec<f32> = a.iter().zip(b.iter()).map(|(x, y)| x - y).collect();
        assert!(rms(&difference) > 0.001, "filter LFO had no effect");
        assert!(b.iter().all(|s| s.is_finite()));

        let pitch = SynthParams {
            lfo_pitch_depth: 1.0,
            lfo_pitch_rate: 5.0,
            ..SynthParams::default()
        };
        let c = render_note(&pitch, 60, 24_000);
        let difference: Vec<f32> = a.iter().zip(c.iter()).map(|(x, y)| x - y).collect();
        assert!(rms(&difference) > 0.001, "pitch LFO had no effect");
    }

    #[test]
    fn random_pitch_and_filter_vary_between_notes() {
        let params = SynthParams {
            random_pitch: 1.0,
            random_filter: 1.0,
            note_phase_random: 0.0,
            ..SynthParams::default()
        };
        let (a_l, _) = render_stereo_note(&params, 60, 4_800, 1);
        let (b_l, _) = render_stereo_note(&params, 60, 4_800, 2);
        let difference: Vec<f32> = a_l.iter().zip(b_l.iter()).map(|(x, y)| x - y).collect();
        assert!(rms(&difference) > 1e-4, "random per-note offsets missing");

        let deterministic = SynthParams {
            random_pitch: 0.0,
            random_filter: 0.0,
            note_phase_random: 0.0,
            unison_phase: 0.0,
            attack_variation: 0.0,
            pitch_drift: 0.0,
            ..SynthParams::default()
        };
        let (a_l, _) = render_stereo_note(&deterministic, 60, 4_800, 1);
        let (b_l, _) = render_stereo_note(&deterministic, 60, 4_800, 2);
        let difference: Vec<f32> = a_l.iter().zip(b_l.iter()).map(|(x, y)| x - y).collect();
        assert!(rms(&difference) < 1e-6, "unexpected random variation");
    }

    #[test]
    fn attack_variation_and_drift_are_bounded() {
        let params = SynthParams {
            attack_variation: 1.0,
            pitch_drift: 1.0,
            ..SynthParams::default()
        };
        for seq in 1..16 {
            let samples = render_stereo_note(&params, 60, 12_000, seq);
            assert!(samples.0.iter().all(|s| s.is_finite()));
            assert!(samples.1.iter().all(|s| s.is_finite()));
            let peak = samples
                .0
                .iter()
                .chain(samples.1.iter())
                .fold(0.0_f32, |p, s| p.max(s.abs()));
            assert!(peak < 8.0, "runaway peak {peak}");
        }
    }

    #[test]
    fn twenty_four_db_filter_changes_the_voice_spectrum() {
        let mut twelve = SynthParams::default();
        twelve.layers[0].lpf_cutoff = 600.0;
        twelve.layers[0].lpf_res = 0.0;
        twelve.layers[0].filter_env_amount = 0.0;
        twelve.lpf_slope = 12;
        let mut twenty_four = twelve;
        twenty_four.lpf_slope = 24;
        let a = render_note(&twelve, 72, 24_000);
        let b = render_note(&twenty_four, 72, 24_000);
        let difference: Vec<f32> = a.iter().zip(b.iter()).map(|(x, y)| x - y).collect();
        assert!(rms(&difference) > 1e-4, "filter slope had no effect");
        assert!(b.iter().all(|s| s.is_finite()));
    }
}
