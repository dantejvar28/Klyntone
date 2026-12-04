//! A single NOCTYRA voice: two VCOs, sub, noise, ring, HPF/LPF, two envelopes
//! and the per-voice expression path (velocity, poly aftertouch, glide, MPE
//! pitch bend and timbre).
//!
//! Each voice belongs to one of the two dual/split layers and stores its own
//! MIDI channel and note ID so MPE events can be routed per note even when the
//! same key is played twice on different channels.

use crate::dsp::arp::ArpParams;
use crate::dsp::envelope::{Adsr, EnvSettings};
use crate::dsp::filter::{FilterMode, OnePole, Svf};
use crate::dsp::oscillator::{Drift, Noise, Oscillator, Waveform, midi_to_hz};

pub const MAX_VOICES: usize = 8;
const DRIFT_CENTS: f32 = 4.0;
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

    osc_a: Oscillator,
    osc_b: Oscillator,
    sub: Oscillator,
    drift_a: Drift,
    drift_b: Drift,
    noise: Noise,

    hpf: Svf,
    lpf: Svf,
    amp_env: Adsr,
    filter_env: Adsr,

    vibrato_phase: f32,
    at_smoother: OnePole,
    level_a: OnePole,
    level_b: OnePole,
    level_sub: OnePole,
    level_noise: OnePole,
    level_ring: OnePole,

    drift_a_cents: f32,
    drift_b_cents: f32,
    params: SynthParams,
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
            sample_rate: sr,
            target_freq: 0.0,
            current_freq: 0.0,
            glide_coeff: 0.0,
            aftertouch: 0.0,
            aftertouch_target: 0.0,
            note_bend: 0.0,
            note_tuning: 0.0,
            timbre: 0.5,
            osc_a: Oscillator::new(0.0),
            osc_b: Oscillator::new(0.37),
            sub: Oscillator::new(0.5),
            drift_a: Drift::new(seed.wrapping_mul(2).wrapping_add(1)),
            drift_b: Drift::new(seed.wrapping_mul(2).wrapping_add(77)),
            noise: Noise::new(seed.wrapping_mul(3).wrapping_add(11)),
            hpf: Svf::default(),
            lpf: Svf::default(),
            amp_env: Adsr::new(EnvSettings::AMP, sr),
            filter_env: Adsr::new(EnvSettings::FILTER, sr),
            vibrato_phase: 0.0,
            at_smoother: OnePole::new(at_coeff, 0.0),
            level_a: OnePole::new(0.002, 0.0),
            level_b: OnePole::new(0.002, 0.0),
            level_sub: OnePole::new(0.002, 0.0),
            level_noise: OnePole::new(0.002, 0.0),
            level_ring: OnePole::new(0.002, 0.0),
            drift_a_cents: 0.0,
            drift_b_cents: 0.0,
            params: SynthParams::default(),
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        self.amp_env.set_sample_rate(self.sample_rate);
        self.filter_env.set_sample_rate(self.sample_rate);
        let at_coeff = 1.0 - (-1.0 / (0.015 * self.sample_rate)).exp();
        self.at_smoother.set_coeff(at_coeff);
    }

    pub fn set_layer(&mut self, layer: u8) {
        self.layer = layer.min(1);
    }

    pub fn set_params(&mut self, params: &SynthParams) {
        self.params = *params;
        let layer = self.params.layers[self.layer.min(1) as usize];
        self.amp_env.set_settings(layer.amp_env);
        self.filter_env.set_settings(layer.filter_env);

        if params.portamento_ms > 0.0 {
            let seconds = params.portamento_ms * 0.001;
            self.glide_coeff =
                (1.0 - (-1.0 / (seconds * self.sample_rate).max(1e-6)).exp()).clamp(0.0, 1.0);
        } else {
            self.glide_coeff = 0.0;
        }

        if self.active {
            self.drift_a_cents = self.drift_a.next(DRIFT_CENTS);
            self.drift_b_cents = self.drift_b.next(DRIFT_CENTS);
        }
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

        // A little phase variation keeps stacked layers from phase-locking.
        let spread = (seq as f32 * 0.173).fract();
        self.osc_a.reset(spread);
        self.osc_b.reset((spread + 0.37).fract());
        self.sub.reset((spread + 0.5).fract());
        self.vibrato_phase = spread;
        self.hpf.reset();
        self.lpf.reset();
        self.amp_env.note_on();
        self.filter_env.note_on();
        let layer = self.params.layers[self.layer.min(1) as usize];
        self.level_a.reset(layer.vco[0].level);
        self.level_b.reset(layer.vco[1].level);
        self.level_sub.reset(layer.sub_level);
        self.level_noise.reset(layer.noise_level);
        self.level_ring.reset(layer.ring_level);
        self.drift_a_cents = self.drift_a.next(DRIFT_CENTS);
        self.drift_b_cents = self.drift_b.next(DRIFT_CENTS);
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
        self.hpf.reset();
        self.lpf.reset();
        self.aftertouch = 0.0;
        self.aftertouch_target = 0.0;
        self.note_bend = 0.0;
        self.note_tuning = 0.0;
        self.timbre = 0.5;
    }

    #[inline]
    fn osc_freq(&self, base: f32, osc: &OscParams, drift_cents: f32) -> f32 {
        let semis = osc.tune + osc.fine / 100.0 + drift_cents / 100.0;
        base * 2.0_f32.powf(semis / 12.0)
    }

    /// Renders one sample. The caller accumulates the return value.
    #[inline]
    pub fn render(&mut self) -> f32 {
        if !self.active {
            return 0.0;
        }

        let sr = self.sample_rate;
        let p = &self.params;
        let lp = &p.layers[self.layer.min(1) as usize];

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

        // Master bend + MPE per-note bend + poly tuning + ribbon + vibrato.
        let bend_semis = p.pitch_bend * p.pitch_bend_range
            + self.note_bend * p.pitch_bend_range
            + self.note_tuning
            + p.ribbon
            + vibrato_semis;
        let bend = 2.0_f32.powf(bend_semis / 12.0);
        let base_freq = (self.current_freq * bend).clamp(0.01, sr * 0.49);

        let freq_a = self.osc_freq(base_freq, &lp.vco[0], self.drift_a_cents);
        let freq_b = self.osc_freq(base_freq, &lp.vco[1], self.drift_b_cents);

        let raw_a = if lp.vco[0].on {
            self.osc_a
                .next(freq_a, sr, lp.vco[0].wave, lp.vco[0].pulse_width)
        } else {
            0.0
        };
        let raw_b = if lp.vco[1].on {
            self.osc_b
                .next(freq_b, sr, lp.vco[1].wave, lp.vco[1].pulse_width)
        } else {
            0.0
        };

        let sub_divisor = if lp.sub_octave >= 2 { 4.0 } else { 2.0 };
        let sub = self
            .sub
            .next(base_freq / sub_divisor, sr, Waveform::Square, 0.5);
        let noise = self.noise.next(lp.noise_pink);

        let level_a = self.level_a.process(lp.vco[0].level);
        let level_b = self.level_b.process(lp.vco[1].level);
        let level_sub = self.level_sub.process(lp.sub_level);
        let level_noise = self.level_noise.process(lp.noise_level);
        let level_ring = self.level_ring.process(lp.ring_level);

        let ring = raw_a * raw_b * level_ring;
        let mix = raw_a * level_a + raw_b * level_b + sub * level_sub + noise * level_noise + ring;

        // Filter contour: IL/AL + ADSR, aftertouch, timbre and keyboard tracking.
        let fenv = self.filter_env.process();
        let env_octaves = lp.filter_env_amount * 5.0 * (fenv - 1.0);
        let at_octaves = lp.aftertouch_cutoff * self.aftertouch * 3.0;
        let kbd_octaves = lp.filter_kbd_track * (self.sounding_note as f32 - 60.0) / 12.0;
        let timbre_octaves = (self.timbre - 0.5) * 2.0 * TIMBRE_OCTAVES;
        let cutoff = (lp.lpf_cutoff
            * 2.0_f32.powf(env_octaves + at_octaves + kbd_octaves + timbre_octaves))
        .clamp(15.0, sr * 0.45);

        let hpf = self
            .hpf
            .process(mix, lp.hpf_cutoff, lp.hpf_res, sr, FilterMode::HighPass);

        let drive = lp.filter_drive.clamp(0.0, 1.0);
        let saturated = if drive > 0.0 {
            ((hpf * (1.0 + drive * 2.5)).tanh()) / (1.0 + drive * 0.6)
        } else {
            hpf
        };

        let lp_out = self
            .lpf
            .process(saturated, cutoff, lp.lpf_res, sr, FilterMode::LowPass);

        let amp = self.amp_env.process();
        let vel_gain = 1.0 - lp.velocity_sens + lp.velocity_sens * self.velocity;
        let expression = 1.0 + lp.aftertouch_vca * self.aftertouch;
        let out = lp_out * amp * vel_gain * expression * self.layer_gain;

        if self.released && self.amp_env.is_idle() {
            self.active = false;
        }

        if out.is_finite() {
            // Flush values that would otherwise decay into denormals.
            if out.abs() < 1e-20 { 0.0 } else { out }
        } else {
            self.kill();
            0.0
        }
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

    #[test]
    fn voice_renders_audible_signal() {
        let params = SynthParams::default();
        let samples = render_note(&params, 60, 24_000);
        let peak = samples.iter().fold(0.0_f32, |p, s| p.max(s.abs()));
        let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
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
}
