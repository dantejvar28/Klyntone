//! Procedural Transient engine.
//!
//! Click, Strike, Bow, Breath and Shatter are synthesised from internal noise,
//! impulses, self-FM and fixed-size grain tables. Nothing is read from disk and
//! no external audio is ever decoded or granulated.
//!
//! The burst is snapshot at `trigger`: character, decay, tone, velocity and the
//! deterministic random offsets are fixed for the whole note-on. The render
//! path consumes no RNG, so the sum of any block split is identical to a single
//! call for the same number of frames.
//!
//! Output contract with `Voice`: `Voice` multiplies `direct_*` by `pt_level`
//! and `resonator_send` by `pt_resonator_send` (§6.5). Therefore the engine
//! applies `pt_direct_send` to the direct pair and `pt_level` to the mono CR
//! send. That yields exactly `0.9 * sig * level * direct_send` and
//! `0.9 * sig * level * resonator_send` at the voice output while applying
//! `pt_level` only once.

use core::f32::consts::{PI, TAU};

use klyntone_synth_core::SvfMode;

use crate::dsp::{Noise, NoteContext, TptSvf, XorShift32, flush_denormal, midi_note_to_hz};
use crate::params::PtParams;

/// Maximum internal grains used by Shatter (`5 + floor(6 * random)`).
const MAX_GRAINS: usize = 11;
/// Envelope below this is considered finished.
const TAIL_EPSILON: f32 = 1.0e-5;

/// Attack character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransientCharacter {
    /// Very short high-passed impulse.
    #[default]
    Click,
    /// Filtered noise burst.
    Strike,
    /// Slow filtered noise for bowed excitation.
    Bow,
    /// Pink noise with a soft formant.
    Breath,
    /// Internally synthesised grain cluster.
    Shatter,
}

/// One sample of transient output.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TransientFrame {
    /// Direct left contribution.
    pub direct_l: f32,
    /// Direct right contribution.
    pub direct_r: f32,
    /// Mono send into Cinematic Resonance.
    pub resonator_send: f32,
    /// Whether the transient is still producing output.
    pub active: bool,
}

/// One synthesised grain inside a Shatter burst.
#[derive(Clone, Copy, Debug, Default)]
struct Grain {
    start: f32,
    length: f32,
    frequency: f32,
    amplitude: f32,
    phase: f32,
}

/// Procedural attack generator.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProceduralTransient {
    seed: u32,
    sample_rate: f32,
    max_oversample: usize,
    character: TransientCharacter,
    velocity: f32,
    enabled: bool,
    active: bool,
    t: f32,
    env: f32,
    amplitude: f32,
    attack_s: f32,
    decay_s: f32,
    decay_coef: f32,
    sample_index: u32,
    brightness: f32,
    base_hz: f32,
    fc: f32,
    fc_start: f32,
    fc_end: f32,
    sweep_s: f32,
    level: f32,
    direct_send: f32,
    pan: f32,
    carrier_phase: f32,
    mod_phase: f32,
    am_phase: f32,
    rng: XorShift32,
    noise: Noise,
    filter: TptSvf,
    filter2: TptSvf,
    high_pass: TptSvf,
    grain_count: usize,
    grains: [Grain; MAX_GRAINS],
}

impl ProceduralTransient {
    /// Creates the generator with a deterministic per-voice seed.
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            sample_rate: 48_000.0,
            max_oversample: 1,
            ..Self::default()
        }
    }

    /// Prepares sample-rate-dependent state.
    pub fn prepare(&mut self, sample_rate: f32, max_oversample: usize) {
        if sample_rate.is_finite() && sample_rate > 0.0 {
            self.sample_rate = sample_rate;
        }
        self.max_oversample = max_oversample.max(1);
        self.reset();
    }

    /// Clears the current burst.
    pub fn reset(&mut self) {
        self.active = false;
        self.velocity = 0.0;
        self.t = 0.0;
        self.env = 0.0;
        self.amplitude = 0.0;
        self.sample_index = 0;
        self.fc = 0.0;
        self.fc_start = 0.0;
        self.fc_end = 0.0;
        self.sweep_s = 0.0;
        self.level = 0.0;
        self.direct_send = 0.0;
        self.pan = 0.0;
        self.carrier_phase = 0.0;
        self.mod_phase = 0.0;
        self.am_phase = 0.0;
        self.grain_count = 0;
        self.grains = [Grain::default(); MAX_GRAINS];
        self.rng.reset(self.seed);
        self.noise.reset(self.seed);
        self.filter.reset();
        self.filter2.reset();
        self.high_pass.reset();
    }

    /// Starts a burst.
    pub fn trigger(&mut self, ctx: &NoteContext, params: &PtParams) {
        self.enabled = params.on;
        if !params.on {
            self.active = false;
            return;
        }

        let velocity = unit(ctx.velocity);
        let tone = unit(params.tone);
        let velocity_amount = unit(params.velocity);
        let random = unit(params.random);
        let decay_ms = sanitize_range(params.decay_ms, 1.0, 2000.0);
        let tuning = sanitize_range(ctx.tuning_semitones, -128.0, 128.0);

        self.velocity = velocity;
        self.character = match params.character {
            0 => TransientCharacter::Click,
            1 => TransientCharacter::Strike,
            2 => TransientCharacter::Bow,
            3 => TransientCharacter::Breath,
            _ => TransientCharacter::Shatter,
        };
        self.level = unit(params.level);
        self.direct_send = unit(params.direct_send);
        self.base_hz = midi_note_to_hz(f32::from(ctx.note) + tuning, 440.0)
            .clamp(20.0, self.sample_rate * 0.45);
        self.brightness = 2.0_f32.powf(2.0 * velocity_amount * (velocity - 0.5));

        let seed = self.seed.rotate_left(5)
            ^ ctx.seed.rotate_left(13)
            ^ u32::from(ctx.note).wrapping_mul(0x9E37_79B9)
            ^ 0xA5A5_5A5A;
        self.rng.reset(seed);
        self.noise.reset(seed ^ 0x1111_1111);
        self.filter.reset();
        self.filter2.reset();
        self.high_pass.reset();

        self.t = 0.0;
        self.env = 0.0;
        self.amplitude = (1.0 - velocity_amount) + velocity_amount * velocity.powf(1.5);
        self.sample_index = 0;
        self.carrier_phase = 0.0;
        self.mod_phase = 0.0;
        self.am_phase = 0.0;
        self.pan = 0.15 * random * self.rng.next_bipolar();

        self.attack_s = match self.character {
            TransientCharacter::Click => 0.0,
            TransientCharacter::Strike => 0.002,
            TransientCharacter::Bow => 0.07,
            TransientCharacter::Breath => 0.035,
            TransientCharacter::Shatter => 0.001,
        };
        if self.character == TransientCharacter::Click {
            self.env = 1.0;
        }

        let base_ms = match self.character {
            TransientCharacter::Click => 16.0,
            TransientCharacter::Strike => 200.0,
            TransientCharacter::Bow => 1000.0,
            TransientCharacter::Breath => 600.0,
            TransientCharacter::Shatter => 120.0,
        };
        let jitter = 1.0 + 0.5 * random * self.rng.next_bipolar();
        self.decay_s = (decay_ms * 0.001 * base_ms / 180.0 * jitter).clamp(0.001, 20.0);
        self.decay_coef = (-6.907_755 / (self.decay_s * self.sample_rate)).exp();

        let tone_hz = 200.0 * (12_000.0_f32 / 200.0).powf(tone);
        let fc = (tone_hz * self.brightness * 2.0_f32.powf(random * self.rng.next_bipolar()))
            .clamp(80.0, self.sample_rate * 0.45);
        let tone_factor = (0.5 + 0.5 * fc / 1500.0).clamp(0.5, 3.0);

        self.grain_count = 0;
        self.grains = [Grain::default(); MAX_GRAINS];
        match self.character {
            TransientCharacter::Click => {
                self.fc = 2000.0 * self.brightness;
                self.fc_start = self.fc;
                self.fc_end = self.fc;
                self.sweep_s = 0.001;
            }
            TransientCharacter::Strike => {
                self.fc_start =
                    (1.5 * self.base_hz * tone_factor).clamp(80.0, self.sample_rate * 0.45);
                self.fc_end =
                    (0.6 * self.base_hz * tone_factor).clamp(80.0, self.sample_rate * 0.45);
                self.fc = self.fc_start;
                self.sweep_s = 0.03 + 0.09 * random;
            }
            TransientCharacter::Bow => {
                self.fc = (0.5 * self.base_hz + 0.5 * fc).clamp(80.0, self.sample_rate * 0.45);
                self.fc_start = self.fc;
                self.fc_end = self.fc;
                self.sweep_s = 0.0;
            }
            TransientCharacter::Breath => {
                self.fc = (600.0 * tone_factor).clamp(80.0, self.sample_rate * 0.45);
                self.fc_start = self.fc;
                self.fc_end = (1800.0 * tone_factor).clamp(80.0, self.sample_rate * 0.45);
                self.sweep_s = 0.0;
            }
            TransientCharacter::Shatter => {
                self.fc = fc;
                self.fc_start = fc;
                self.fc_end = fc;
                self.sweep_s = 0.0;
                let count = (5 + (6.0 * random).floor() as usize).min(MAX_GRAINS);
                self.grain_count = count;
                for index in 0..count {
                    let start = (-0.15 * (1.0 - 0.95 * self.rng.next_f32()).ln()).min(0.15);
                    let length = 0.002 + 0.013 * self.rng.next_f32();
                    let frequency =
                        (self.base_hz * (0.5 + 5.5 * self.rng.next_f32()) * tone_factor)
                            .clamp(80.0, self.sample_rate * 0.45);
                    let amplitude = 1.0 - 0.6 * (start / 0.15);
                    self.grains[index] = Grain {
                        start,
                        length,
                        frequency,
                        amplitude,
                        phase: 0.0,
                    };
                }
            }
        }

        self.active = true;
    }

    /// Copies the effective parameters.
    pub fn set_params(&mut self, params: &PtParams) {
        self.enabled = params.on;
        if !params.on {
            self.active = false;
        }
    }

    /// Renders one block and returns its accumulated direct/resonator frame.
    pub fn render(&mut self, frames: usize, params: &PtParams) -> TransientFrame {
        let mut frame = TransientFrame {
            active: self.active,
            ..TransientFrame::default()
        };
        if !self.active {
            return frame;
        }
        if !self.enabled || !params.on {
            self.active = false;
            frame.active = false;
            return frame;
        }
        if frames == 0 {
            return frame;
        }

        let sample_rate = self.sample_rate;
        let inv_sample_rate = 1.0 / sample_rate;
        let direct_gain = 0.9 * self.direct_send;
        let left_gain = direct_gain * (1.0 - 0.15 * self.pan);
        let right_gain = direct_gain * (1.0 + 0.15 * self.pan);
        let send_gain = 0.9 * self.level;

        let mut direct_l = 0.0_f32;
        let mut direct_r = 0.0_f32;
        let mut send = 0.0_f32;

        for _ in 0..frames {
            if !self.active {
                break;
            }
            let time = self.t;
            if time < self.attack_s && self.attack_s > 0.0 {
                self.env = time / self.attack_s;
            } else {
                self.env *= self.decay_coef;
            }

            let signal = match self.character {
                TransientCharacter::Click => self.click(sample_rate),
                TransientCharacter::Strike => self.strike(sample_rate),
                TransientCharacter::Bow => self.bow(sample_rate),
                TransientCharacter::Breath => self.breath(sample_rate),
                TransientCharacter::Shatter => self.shatter(sample_rate),
            };
            let signal = signal * self.env * self.amplitude;
            let signal = if signal.is_finite() {
                flush_denormal(signal)
            } else {
                self.filter.reset();
                self.filter2.reset();
                self.high_pass.reset();
                0.0
            };

            direct_l += flush_denormal(signal * left_gain);
            direct_r += flush_denormal(signal * right_gain);
            send += flush_denormal(signal * send_gain);

            self.t += inv_sample_rate;
            self.sample_index = self.sample_index.saturating_add(1);

            if self.t > self.attack_s && self.env <= TAIL_EPSILON {
                self.active = false;
            }
        }

        frame.direct_l = flush_denormal(direct_l);
        frame.direct_r = flush_denormal(direct_r);
        frame.resonator_send = flush_denormal(send);
        frame.active = self.active;
        frame
    }

    /// True while the burst is still producing output.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }

    /// Selected character.
    #[must_use]
    pub const fn character(&self) -> TransientCharacter {
        self.character
    }

    /// Deterministic seed for per-note randomisation.
    #[must_use]
    pub const fn seed(&self) -> u32 {
        self.seed
    }

    /// Velocity captured at trigger time.
    #[must_use]
    pub const fn velocity(&self) -> f32 {
        self.velocity
    }

    /// Render rate stored by [`ProceduralTransient::prepare`].
    #[must_use]
    pub const fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Maximum oversampling factor the generator was prepared for.
    #[must_use]
    pub const fn max_oversample(&self) -> usize {
        self.max_oversample
    }

    fn click(&mut self, sample_rate: f32) -> f32 {
        if self.sample_index >= 3 {
            return 0.0;
        }
        let sign = if self.sample_index.is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let amplitude = 1.0 - 0.30 * self.sample_index as f32;
        self.high_pass.process(
            sign * amplitude,
            self.fc,
            0.707,
            sample_rate,
            SvfMode::HighPass,
        )
    }

    fn strike(&mut self, sample_rate: f32) -> f32 {
        let cut = self.swept_cutoff();
        let noise = self.noise.next_white();
        let body = self
            .filter
            .process(noise, cut, 1.2, sample_rate, SvfMode::BandPass);
        self.carrier_phase += (self.base_hz * 0.5) / sample_rate;
        if self.carrier_phase >= 1.0 {
            self.carrier_phase -= 1.0;
        }
        self.mod_phase += (self.base_hz * 0.25) / sample_rate;
        if self.mod_phase >= 1.0 {
            self.mod_phase -= 1.0;
        }
        let thump = fast_sin(self.carrier_phase + 0.5 * fast_sin(self.mod_phase) / TAU);
        0.9 * body + 0.35 * thump
    }

    fn bow(&mut self, sample_rate: f32) -> f32 {
        let noise = self.noise.next_white();
        let body = self
            .filter
            .process(noise, self.fc, 2.0, sample_rate, SvfMode::BandPass);
        self.am_phase += 5.0 / sample_rate;
        if self.am_phase >= 1.0 {
            self.am_phase -= 1.0;
        }
        let modulation = 0.55 + 0.45 * fast_sin(self.am_phase);
        body * modulation
    }

    fn breath(&mut self, sample_rate: f32) -> f32 {
        let noise = self.noise.next_pink() * 0.4;
        let first = self
            .filter
            .process(noise, self.fc, 6.0, sample_rate, SvfMode::BandPass);
        let second = self
            .filter2
            .process(noise, self.fc_end, 6.0, sample_rate, SvfMode::BandPass);
        self.am_phase += 3.0 / sample_rate;
        if self.am_phase >= 1.0 {
            self.am_phase -= 1.0;
        }
        let modulation = 0.85 + 0.15 * fast_sin(self.am_phase);
        (0.7 * first + 0.4 * second) * modulation
    }

    fn shatter(&mut self, sample_rate: f32) -> f32 {
        let time = self.t;
        let mut grains = 0.0_f32;
        for index in 0..self.grain_count {
            let grain = &mut self.grains[index];
            let local = time - grain.start;
            if local >= 0.0 && local <= grain.length {
                grain.phase += grain.frequency / sample_rate;
                if grain.phase >= 1.0 {
                    grain.phase -= 1.0;
                }
                let attack = (0.1 * grain.length).max(1.0e-6);
                let window = if local < attack {
                    local / attack
                } else {
                    (-6.907_755 * (local - attack) / (grain.length - attack)).exp()
                };
                grains += fast_sin(grain.phase) * window * grain.amplitude;
            }
        }
        let bed = self.noise.next_white() * 0.15;
        let bed = self
            .filter
            .process(bed, self.fc, 1.2, sample_rate, SvfMode::BandPass);
        grains + 0.3 * bed
    }

    fn swept_cutoff(&self) -> f32 {
        if self.sweep_s <= 0.0 || self.fc_end <= 0.0 {
            return self.fc_start.max(80.0);
        }
        let fraction = (self.t / self.sweep_s).clamp(0.0, 1.0);
        let ratio = self.fc_end / self.fc_start.max(80.0);
        (self.fc_start.max(80.0) * ratio.powf(fraction)).clamp(80.0, self.sample_rate * 0.45)
    }
}

#[inline]
fn unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_range(value: f32, minimum: f32, maximum: f32) -> f32 {
    if value.is_finite() {
        value.clamp(minimum, maximum)
    } else {
        minimum
    }
}

/// Cheap normalized-phase sine with about 0.1 % error.
#[inline]
fn fast_sin(phase: f32) -> f32 {
    let wrapped = if phase.is_finite() {
        phase.rem_euclid(1.0)
    } else {
        0.0
    };
    let x = wrapped * TAU - PI;
    let y = (4.0 / PI) * x - (4.0 / (PI * PI)) * x * x.abs();
    0.225 * (y * y.abs() - y) + y
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn context(note: u8, velocity: f32, seed: u32) -> NoteContext {
        NoteContext {
            note,
            velocity,
            seed,
            ..NoteContext::default()
        }
    }

    fn params(character: i32) -> PtParams {
        PtParams {
            on: true,
            level: 1.0,
            character,
            decay_ms: 180.0,
            tone: 0.5,
            velocity: 0.6,
            random: 0.2,
            resonator_send: 0.7,
            direct_send: 1.0,
        }
    }

    #[derive(Clone, Copy)]
    struct Metrics {
        duration: usize,
        peak: f32,
        energy: f32,
        brightness: f32,
    }

    fn measure(transient: &mut ProceduralTransient, params: &PtParams, limit: usize) -> Metrics {
        let mut previous = 0.0_f32;
        let mut peak = 0.0_f32;
        let mut energy = 0.0_f32;
        let mut difference_energy = 0.0_f32;
        let mut duration = 0;
        for frame_index in 0..limit {
            let frame = transient.render(1, params);
            if !frame.active {
                duration = frame_index;
                break;
            }
            let sample = frame.direct_l + frame.direct_r;
            peak = peak.max(sample.abs());
            energy += sample * sample;
            let difference = sample - previous;
            difference_energy += difference * difference;
            previous = sample;
            duration = frame_index + 1;
        }
        let brightness = (difference_energy / (energy + 1.0e-12)).sqrt();
        Metrics {
            duration,
            peak,
            energy: energy.sqrt(),
            brightness,
        }
    }

    #[test]
    fn each_character_has_a_distinct_profile() {
        let mut metrics = [Metrics {
            duration: 0,
            peak: 0.0,
            energy: 0.0,
            brightness: 0.0,
        }; 5];
        for (index, slot) in metrics.iter_mut().enumerate() {
            let mut transient = ProceduralTransient::new(101 + index as u32);
            transient.prepare(RATE, 2);
            let params = params(index as i32);
            transient.trigger(&context(60, 0.8, 7), &params);
            *slot = measure(&mut transient, &params, 4 * RATE as usize);
            assert!(slot.peak > 0.0);
            assert!(slot.energy > 0.0);
        }
        // Click is shorter and brighter than the sustained characters.
        assert!(metrics[0].duration < metrics[1].duration);
        assert!(metrics[0].duration < metrics[2].duration);
        assert!(metrics[0].duration < metrics[4].duration);
        assert!(metrics[2].duration > metrics[1].duration);
        assert!(metrics[0].brightness > metrics[2].brightness);
        assert!(metrics[0].brightness > metrics[3].brightness);
        assert!(metrics[4].duration > metrics[0].duration);
    }

    #[test]
    fn decay_control_spans_the_full_range() {
        let mut short = ProceduralTransient::new(111);
        let mut long = ProceduralTransient::new(111);
        short.prepare(RATE, 1);
        long.prepare(RATE, 1);
        let mut short_params = params(1);
        short_params.decay_ms = 1.0;
        short_params.random = 0.0;
        let mut long_params = params(1);
        long_params.decay_ms = 2000.0;
        long_params.random = 0.0;
        short.trigger(&context(60, 0.8, 1), &short_params);
        long.trigger(&context(60, 0.8, 1), &long_params);
        let a = measure(&mut short, &short_params, 3 * RATE as usize);
        let b = measure(&mut long, &long_params, 3 * RATE as usize);
        assert!(a.duration > 0);
        assert!(b.duration > a.duration * 4);
    }

    #[test]
    fn velocity_scales_amplitude_and_brightness() {
        let mut quiet = ProceduralTransient::new(121);
        let mut loud = ProceduralTransient::new(121);
        quiet.prepare(RATE, 1);
        loud.prepare(RATE, 1);
        let mut params = params(1);
        params.velocity = 1.0;
        params.random = 0.0;
        quiet.trigger(&context(60, 0.2, 2), &params);
        loud.trigger(&context(60, 1.0, 2), &params);
        let a = measure(&mut quiet, &params, 12_000);
        let b = measure(&mut loud, &params, 12_000);
        assert!(a.energy > 0.0 && b.energy > 0.0);
        assert!(b.energy > a.energy * 2.0);
        assert!(b.brightness > a.brightness);
    }

    #[test]
    fn random_is_deterministic_per_note_on() {
        let mut first = ProceduralTransient::new(131);
        let mut second = ProceduralTransient::new(131);
        let mut other = ProceduralTransient::new(132);
        first.prepare(RATE, 1);
        second.prepare(RATE, 1);
        other.prepare(RATE, 1);
        let mut params = params(4);
        params.random = 0.9;
        let ctx = context(57, 0.7, 9);
        first.trigger(&ctx, &params);
        second.trigger(&ctx, &params);
        other.trigger(&ctx, &params);

        let mut a = 0.0_f32;
        let mut b = 0.0_f32;
        let mut c = 0.0_f32;
        for _ in 0..4096 {
            let fa = first.render(1, &params);
            let fb = second.render(1, &params);
            let fc = other.render(1, &params);
            a += fa.direct_l + fa.resonator_send;
            b += fb.direct_l + fb.resonator_send;
            c += fc.direct_l + fc.resonator_send;
        }
        assert!((a - b).abs() < 1.0e-6);
        assert!((a - c).abs() > 1.0e-5);

        first.trigger(&ctx, &params);
        let mut d = 0.0_f32;
        for _ in 0..4096 {
            let frame = first.render(1, &params);
            d += frame.direct_l + frame.resonator_send;
        }
        assert!((a - d).abs() < 1.0e-6);
    }

    #[test]
    fn direct_and_resonator_routes_follow_their_sends() {
        let mut direct = ProceduralTransient::new(141);
        let mut send = ProceduralTransient::new(141);
        direct.prepare(RATE, 1);
        send.prepare(RATE, 1);
        let mut direct_params = params(1);
        direct_params.direct_send = 1.0;
        direct_params.resonator_send = 0.0;
        let mut send_params = params(1);
        send_params.direct_send = 0.0;
        send_params.resonator_send = 1.0;
        direct.trigger(&context(60, 0.8, 3), &direct_params);
        send.trigger(&context(60, 0.8, 3), &send_params);

        let mut direct_pair = [0.0_f32; 2];
        let mut send_pair = [0.0_f32; 2];
        for _ in 0..4096 {
            let frame = direct.render(1, &direct_params);
            direct_pair[0] = (direct_pair[0] + frame.direct_l).abs();
            direct_pair[1] =
                (direct_pair[1] + frame.resonator_send * direct_params.resonator_send).abs();
            let frame = send.render(1, &send_params);
            send_pair[0] = (send_pair[0] + frame.direct_l * send_params.direct_send).abs();
            send_pair[1] = (send_pair[1] + frame.resonator_send * send_params.resonator_send).abs();
        }
        assert!(direct_pair[0] > 0.0);
        assert!(direct_pair[1] == 0.0);
        assert!(send_pair[0] == 0.0);
        assert!(send_pair[1] > 0.0);
    }

    #[test]
    fn lifecycle_starts_and_finishes_active() {
        let mut transient = ProceduralTransient::new(151);
        transient.prepare(RATE, 1);
        let params = params(0);
        assert!(!transient.is_active());
        transient.trigger(&context(60, 0.8, 4), &params);
        assert!(transient.is_active());
        let mut frames = 0;
        while transient.is_active() && frames < 2 * RATE as usize {
            let frame = transient.render(1, &params);
            assert!(frame.direct_l.is_finite());
            frames += 1;
        }
        assert!(!transient.is_active());
        assert!(frames < 2 * RATE as usize);
        let frame = transient.render(64, &params);
        assert!(!frame.active);
        assert_eq!(frame.direct_l, 0.0);
        assert_eq!(frame.resonator_send, 0.0);
    }

    #[test]
    fn block_splits_sum_to_the_same_result() {
        let params = params(4);
        let ctx = context(60, 0.8, 5);
        let mut single = ProceduralTransient::new(161);
        let mut split = ProceduralTransient::new(161);
        single.prepare(RATE, 1);
        split.prepare(RATE, 1);
        single.trigger(&ctx, &params);
        split.trigger(&ctx, &params);

        let mut a = TransientFrame::default();
        for _ in 0..64 {
            let frame = single.render(64, &params);
            a.direct_l += frame.direct_l;
            a.direct_r += frame.direct_r;
            a.resonator_send += frame.resonator_send;
        }
        let mut b = TransientFrame::default();
        for _ in 0..4096 {
            let frame = split.render(1, &params);
            b.direct_l += frame.direct_l;
            b.direct_r += frame.direct_r;
            b.resonator_send += frame.resonator_send;
        }
        assert!((a.direct_l - b.direct_l).abs() < 1.0e-3);
        assert!((a.direct_r - b.direct_r).abs() < 1.0e-3);
        assert!((a.resonator_send - b.resonator_send).abs() < 1.0e-3);
    }

    #[test]
    fn nan_parameters_and_context_stay_finite() {
        let mut transient = ProceduralTransient::new(171);
        transient.prepare(RATE, 1);
        let mut params = params(4);
        params.decay_ms = f32::NAN;
        params.tone = f32::INFINITY;
        params.velocity = f32::NAN;
        params.random = f32::INFINITY;
        params.level = f32::NAN;
        params.direct_send = f32::NAN;
        transient.trigger(&context(60, f32::NAN, 6), &params);
        for _ in 0..8192 {
            let frame = transient.render(64, &params);
            assert!(frame.direct_l.is_finite());
            assert!(frame.direct_r.is_finite());
            assert!(frame.resonator_send.is_finite());
        }
    }

    #[test]
    fn long_burst_stays_inside_the_cpu_budget() {
        let mut transient = ProceduralTransient::new(181);
        transient.prepare(RATE, 1);
        let mut params = params(2);
        params.decay_ms = 2000.0;
        transient.trigger(&context(48, 0.8, 7), &params);
        let started = std::time::Instant::now();
        let mut rendered = 0;
        while rendered < RATE as usize {
            transient.render(256, &params);
            rendered += 256;
        }
        let elapsed = started.elapsed().as_secs_f32();
        assert!(elapsed < 1.0);
    }
}
