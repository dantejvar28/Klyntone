//! Temporal Modulation (architecture §6.6, DSP §6).
//!
//! The modulation source is control-rate: [`TemporalModulation::update`] runs
//! once per segment/block and produces a [`ModClock`], while
//! [`TemporalModulation::frame_for_voice`] derives a [`ModFrame`] per voice.
//! Phases, the step sequencer and the chaos random walk are stored explicitly,
//! so the output is deterministic for a given seed and transport.
//!
//! Real-time contract: no allocation, no I/O, no system time and no locks.
//! `update` costs a handful of math operations regardless of the audio block
//! size; the per-voice frame is a few hash lookups and multiplications.

use crate::dsp::{
    CONTROL_BLOCK, MAX_STEPS, ModClock, ModFrame, NoteContext, OnePole, TransportSnapshot,
    XorShift32, flush_denormal,
};
use crate::params::TmParams;

/// Control-rate block in frames.
pub const BLOCK_FRAMES: usize = CONTROL_BLOCK;
/// Step-sequencer length.
pub const STEPS: usize = MAX_STEPS;

/// Beats per LFO cycle for `tm_division` `0..8` (DSP §6.1).
pub const DIVISION_BEATS: [f32; 9] = [
    4.0,
    2.0,
    1.0,
    0.5,
    0.25,
    2.0 / 3.0,
    1.0 / 3.0,
    1.0 / 6.0,
    0.125,
];

const FALLBACK_TEMPO: f32 = 120.0;
const RESYNC_FADE_SECONDS: f32 = 0.005;
const CHAOS_HZ: f32 = 200.0;
const CHAOS_DECAY_SECONDS: f32 = 0.8;
const TAU: f32 = core::f32::consts::TAU;

/// Autonomous modulation source.
#[derive(Clone, Copy, Debug)]
pub struct TemporalModulation {
    seed: u32,
    sample_rate: f32,
    params: TmParams,
    phase: f32,
    phase2: f32,
    samples_per_cycle: f32,
    lfo1: f32,
    lfo2: f32,
    step: f32,
    chaos: f32,
    chaos_walk: f32,
    chaos_accum: f32,
    chaos_rng: XorShift32,
    sh_rng: XorShift32,
    sh_target: f32,
    sh_cycle: u32,
    step_seed: u32,
    smooth1: OnePole,
    smooth2: OnePole,
    fade_from1: f32,
    fade_from2: f32,
    fade_remaining: f32,
    last_pos_beats: f64,
    last_pos_valid: bool,
    note_seed: u32,
}

impl TemporalModulation {
    /// Creates the modulation source with a deterministic seed.
    pub fn new(seed: u32) -> Self {
        let mut modulation = Self {
            seed,
            sample_rate: 48_000.0,
            params: TmParams::default(),
            phase: 0.0,
            phase2: 0.0,
            samples_per_cycle: 0.0,
            lfo1: 0.0,
            lfo2: 0.0,
            step: 0.0,
            chaos: 0.0,
            chaos_walk: 0.0,
            chaos_accum: 0.0,
            chaos_rng: XorShift32::new(stream_seed(seed, 1)),
            sh_rng: XorShift32::new(stream_seed(seed, 2)),
            sh_target: 0.0,
            sh_cycle: 0,
            step_seed: stream_seed(seed, 6),
            smooth1: OnePole::new(0.0, 0.0),
            smooth2: OnePole::new(0.0, 0.0),
            fade_from1: 0.0,
            fade_from2: 0.0,
            fade_remaining: 0.0,
            last_pos_beats: 0.0,
            last_pos_valid: false,
            note_seed: 0,
        };
        modulation.reset();
        modulation
    }

    /// Prepares sample-rate-dependent state.
    pub fn prepare(&mut self, sample_rate: f32) {
        if sample_rate.is_finite() && sample_rate > 0.0 {
            self.sample_rate = sample_rate.clamp(8_000.0, 384_000.0);
        }
        self.reset();
    }

    /// Clears phases, sequencer position and chaos state.
    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.phase2 = 0.0;
        self.samples_per_cycle = 0.0;
        self.lfo1 = 0.0;
        self.lfo2 = 0.0;
        self.step = 0.0;
        self.chaos = 0.0;
        self.chaos_walk = 0.0;
        self.chaos_accum = 0.0;
        self.chaos_rng.reset(stream_seed(self.seed, 1));
        self.sh_rng.reset(stream_seed(self.seed, 2));
        self.sh_target = 0.0;
        self.sh_cycle = 0;
        self.step_seed = stream_seed(self.seed, 6);
        self.smooth1.reset(0.0);
        self.smooth2.reset(0.0);
        self.fade_from1 = 0.0;
        self.fade_from2 = 0.0;
        self.fade_remaining = 0.0;
        self.last_pos_beats = 0.0;
        self.last_pos_valid = false;
        self.note_seed = 0;
    }

    /// Starts per-voice modulation.
    ///
    /// The phase itself stays global: per-voice offsets are derived
    /// deterministically from the voice seed in [`Self::frame_for_voice`].
    pub fn note_on(&mut self, ctx: &NoteContext, _params: &TmParams) {
        self.note_seed = ctx.seed;
    }

    /// Copies the effective parameters.
    pub fn set_params(&mut self, params: &TmParams) {
        self.params = sanitize(params);
    }

    /// Advances the global clock once per control block.
    pub fn update(
        &mut self,
        transport: &TransportSnapshot,
        params: &TmParams,
        frames: usize,
    ) -> ModClock {
        let p = sanitize(params);
        self.params = p;
        let fs = self.sample_rate.max(1.0);
        let frames = frames.min(1_048_576);
        let dt = frames as f32 / fs;
        let tempo = tempo_or_fallback(transport);
        let division = p.division.clamp(0, 8) as usize;
        let cycle_beats = DIVISION_BEATS[division];

        let previous_phase = self.phase;
        let mut jumped = false;

        if p.sync
            && transport.playing
            && transport.position_valid
            && transport.pos_beats.is_finite()
        {
            let rate = (tempo / 60.0) / cycle_beats;
            self.samples_per_cycle = fs / rate.max(1e-9);
            let position = transport.pos_beats;
            let target = frac64(position / f64::from(cycle_beats) + f64::from(p.phase)) as f32;
            let position_changed =
                !self.last_pos_valid || (position - self.last_pos_beats).abs() > 1e-9;
            if position_changed {
                let position_delta = (position - self.last_pos_beats).abs();
                let expected = if self.last_pos_valid {
                    frac(self.phase + (position_delta / f64::from(cycle_beats)) as f32)
                } else {
                    self.phase
                };
                let phase_delta = wrap_distance(target, expected);
                if position_delta > f64::from(cycle_beats) || phase_delta > 0.02 {
                    jumped = true;
                }
                self.phase = target;
                self.last_pos_beats = position;
                self.last_pos_valid = true;
            } else {
                self.phase = frac(self.phase + rate * dt);
            }
        } else {
            let rate = if p.sync {
                (tempo / 60.0) / cycle_beats
            } else {
                p.rate_hz.clamp(0.01, 20.0)
            };
            self.samples_per_cycle = fs / rate.max(1e-9);
            self.phase = frac(self.phase + rate * dt);
            self.last_pos_valid = false;
        }

        let rate2 = p.tm2_rate_hz.clamp(0.01, 2.0);
        self.phase2 = frac(self.phase2 + rate2 * dt);

        let wrapped = jumped || self.phase < previous_phase;
        if wrapped {
            self.sh_cycle = self.sh_cycle.wrapping_add(1);
            self.sh_target = self.sh_rng.next_bipolar();
        }

        let old1 = self.lfo1;
        let old2 = self.lfo2;
        let raw1 = self.shape_value(p.shape, self.phase);
        let raw2 = self.shape_value(p.tm2_shape, self.phase2);
        self.smooth1
            .set_coeff(block_coeff(shape_smooth_seconds(p.shape), frames, fs));
        self.smooth2
            .set_coeff(block_coeff(shape_smooth_seconds(p.tm2_shape), frames, fs));
        self.lfo1 = self.smooth1.process(raw1);
        self.lfo2 = self.smooth2.process(raw2);
        self.step = self.step_value(self.phase, p.step_count, p.step_smooth);

        if jumped && self.fade_remaining <= 0.0 {
            self.fade_from1 = old1;
            self.fade_from2 = old2;
            self.fade_remaining = RESYNC_FADE_SECONDS;
        }
        if self.fade_remaining > 0.0 {
            let elapsed = (RESYNC_FADE_SECONDS - self.fade_remaining).max(0.0);
            let blend = smoothstep((elapsed / RESYNC_FADE_SECONDS).clamp(0.0, 1.0));
            self.lfo1 = self.fade_from1 + (self.lfo1 - self.fade_from1) * blend;
            self.lfo2 = self.fade_from2 + (self.lfo2 - self.fade_from2) * blend;
            self.fade_remaining = (self.fade_remaining - dt).max(0.0);
        }

        self.update_chaos(frames, fs);

        if !p.on {
            self.lfo1 = 0.0;
            self.lfo2 = 0.0;
            self.step = 0.0;
            self.chaos = 0.0;
            return ModClock::default();
        }

        ModClock {
            lfo1: finite_or_zero(self.lfo1),
            lfo2: finite_or_zero(self.lfo2),
            step: finite_or_zero(self.step),
            chaos: finite_or_zero(self.chaos),
            phase: self.phase,
        }
    }

    /// Builds the modulation frame for one voice.
    ///
    /// Applies `tm_per_voice` phase offset and all depth mappings. No
    /// allocation and no mutation: the same voice seed always yields the same
    /// frame for the current clock.
    pub fn frame_for_voice(&self, voice_seed: u32, params: &TmParams) -> ModFrame {
        let p = sanitize(params);
        if !p.on {
            return ModFrame::default();
        }
        let phase1 = if p.per_voice {
            frac(self.phase + u01(stream_seed(voice_seed ^ self.seed, 7)))
        } else {
            self.phase
        };
        let l1 = if p.per_voice {
            self.shape_value_voice(p.shape, phase1, voice_seed)
        } else {
            self.lfo1
        };
        self.frame_from_values(
            &p,
            l1,
            self.lfo2,
            self.step_value(phase1, p.step_count, p.step_smooth),
            self.chaos,
        )
    }

    /// Builds the global modulation frame used by Temporal Collapse.
    ///
    /// `tm_per_voice` deliberately does not move this frame: the collapse bus is
    /// global and `tm_collapse_depth` is applied once.
    pub fn global_frame(&self, params: &TmParams) -> ModFrame {
        let p = sanitize(params);
        if !p.on {
            return ModFrame::default();
        }
        self.frame_from_values(
            &p,
            self.lfo1,
            self.lfo2,
            self.step_value(self.phase, p.step_count, p.step_smooth),
            self.chaos,
        )
    }

    /// Deterministic seed.
    #[must_use]
    pub const fn seed(&self) -> u32 {
        self.seed
    }

    /// Current sample rate.
    #[must_use]
    pub const fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Samples per LFO cycle computed by the last [`Self::update`].
    #[must_use]
    pub const fn samples_per_cycle(&self) -> f32 {
        self.samples_per_cycle
    }

    /// Normalized LFO phase in `0..1`.
    #[must_use]
    pub const fn phase(&self) -> f32 {
        self.phase
    }

    /// Samples until the next sequencer step boundary.
    ///
    /// The engine can split a render at `min(CONTROL_BLOCK, this value)` so a
    /// step change lands on the exact sample instead of the next control block
    /// (DSP §6.2). Returns 1 when no clock has been established yet.
    #[must_use]
    pub fn samples_to_step_boundary(&self, params: &TmParams) -> usize {
        let p = sanitize(params);
        if self.samples_per_cycle <= 0.0 || !self.samples_per_cycle.is_finite() {
            return 1;
        }
        let steps = p.step_count.clamp(1, MAX_STEPS as i32) as f32;
        let phase = frac(self.phase);
        let position = phase * steps;
        let next = (position.floor() + 1.0) / steps;
        let delta = frac(next - phase);
        let samples = (delta * self.samples_per_cycle).ceil();
        (samples.max(1.0) as usize).max(1)
    }

    /// Seed captured by the last note-on.
    #[must_use]
    pub const fn note_seed(&self) -> u32 {
        self.note_seed
    }

    fn frame_from_values(&self, p: &TmParams, l1: f32, l2: f32, step: f32, chaos: f32) -> ModFrame {
        let chaos = chaos.clamp(-1.0, 1.0) * p.chaos;
        let pitch = 2.0 * p.pitch_depth * l1 + 0.5 * p.tm2_depth * l2 + 0.25 * chaos;
        let cutoff = 4.0 * p.cutoff_depth * l1
            + 0.5 * p.tm2_depth * l2
            + 0.25 * chaos
            + 0.5 * p.cutoff_depth * step;
        let resonance = p.resonance_depth * l1;
        let pan = p.pan_depth * l1 + 0.25 * p.pan_depth * step;
        let collapse = p.collapse_depth * l1;
        ModFrame {
            pitch_semitones: finite_or_zero(pitch),
            cutoff_octaves: finite_or_zero(cutoff),
            resonance: finite_or_zero(resonance),
            pan: finite_or_zero(pan.clamp(-1.0, 1.0)),
            collapse: finite_or_zero(collapse.clamp(-1.0, 1.0)),
        }
    }

    fn shape_value(&self, shape: i32, phase: f32) -> f32 {
        let p = frac(phase);
        match shape.clamp(0, 5) {
            0 => (TAU * p).sin(),
            1 => 1.0 - 4.0 * (frac(p + 0.25) - 0.5).abs(),
            2 => 2.0 * p - 1.0,
            3 => 1.0 - 2.0 * p,
            4 => {
                if p < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            _ => self.sh_target,
        }
    }

    fn shape_value_voice(&self, shape: i32, phase: f32, voice_seed: u32) -> f32 {
        if shape.clamp(0, 5) == 5 {
            bipolar(hash32(
                stream_seed(voice_seed ^ self.seed, 5) ^ self.sh_cycle,
            ))
        } else {
            self.shape_value(shape, phase)
        }
    }

    fn step_value(&self, phase: f32, count: i32, smooth: f32) -> f32 {
        let steps = count.clamp(1, MAX_STEPS as i32) as usize;
        if steps <= 1 {
            return self.step_hash(0);
        }
        let pos = (frac(phase) * steps as f32).clamp(0.0, steps as f32 - 1e-6);
        let index = (pos.floor() as usize).min(steps - 1);
        let part = pos - index as f32;
        let next = if index + 1 >= steps { 0 } else { index + 1 };
        let smooth_frac = smooth.clamp(0.0, 1.0).max(0.002);
        let weight = smoothstep((part / smooth_frac).clamp(0.0, 1.0));
        let a = self.step_hash(index);
        let b = self.step_hash(next);
        a + (b - a) * weight
    }

    fn step_hash(&self, index: usize) -> f32 {
        bipolar(hash32(
            self.step_seed ^ (index as u32).wrapping_mul(0x9E37_79B9),
        ))
    }

    fn update_chaos(&mut self, frames: usize, fs: f32) {
        self.chaos_accum += frames as f32 / fs;
        let period = 1.0 / CHAOS_HZ;
        let alpha = 1.0 - (-1.0 / (CHAOS_DECAY_SECONDS * CHAOS_HZ)).exp();
        let mut guard = 0u32;
        while self.chaos_accum >= period && guard < 4_096 {
            self.chaos_accum -= period;
            let target = self.chaos_rng.next_bipolar();
            self.chaos_walk += alpha * (target - self.chaos_walk);
            self.chaos_walk = self.chaos_walk.clamp(-1.0, 1.0);
            guard += 1;
        }
        self.chaos = self.chaos_walk;
    }
}

fn sanitize(p: &TmParams) -> TmParams {
    let d = TmParams::default();
    TmParams {
        on: p.on,
        rate_hz: finite_or(p.rate_hz, d.rate_hz).clamp(0.01, 20.0),
        sync: p.sync,
        division: p.division.clamp(0, 8),
        shape: p.shape.clamp(0, 5),
        phase: finite_or(p.phase, d.phase).clamp(0.0, 1.0),
        pitch_depth: finite_or(p.pitch_depth, d.pitch_depth).clamp(0.0, 1.0),
        cutoff_depth: finite_or(p.cutoff_depth, d.cutoff_depth).clamp(0.0, 1.0),
        resonance_depth: finite_or(p.resonance_depth, d.resonance_depth).clamp(0.0, 1.0),
        pan_depth: finite_or(p.pan_depth, d.pan_depth).clamp(0.0, 1.0),
        collapse_depth: finite_or(p.collapse_depth, d.collapse_depth).clamp(0.0, 1.0),
        chaos: finite_or(p.chaos, d.chaos).clamp(0.0, 1.0),
        step_count: p.step_count.clamp(1, MAX_STEPS as i32),
        step_smooth: finite_or(p.step_smooth, d.step_smooth).clamp(0.0, 1.0),
        per_voice: p.per_voice,
        tm2_rate_hz: finite_or(p.tm2_rate_hz, d.tm2_rate_hz).clamp(0.01, 2.0),
        tm2_shape: p.tm2_shape.clamp(0, 5),
        tm2_depth: finite_or(p.tm2_depth, d.tm2_depth).clamp(0.0, 1.0),
    }
}

#[inline]
fn tempo_or_fallback(transport: &TransportSnapshot) -> f32 {
    if transport.tempo_valid
        && transport.tempo_bpm.is_finite()
        && transport.tempo_bpm > 0.0
        && transport.tempo_bpm <= 1_000.0
    {
        transport.tempo_bpm as f32
    } else {
        FALLBACK_TEMPO
    }
}

#[inline]
fn shape_smooth_seconds(shape: i32) -> f32 {
    if shape.clamp(0, 5) == 5 { 0.005 } else { 0.002 }
}

/// One-pole coefficient for a block of `frames`.
#[inline]
fn block_coeff(time_seconds: f32, frames: usize, sample_rate: f32) -> f32 {
    if frames == 0 || !time_seconds.is_finite() || time_seconds <= 0.0 {
        return 0.0;
    }
    let x = frames as f32 / (time_seconds * sample_rate.max(1.0));
    (1.0 - (-x).exp()).clamp(0.0, 1.0)
}

#[inline]
fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
fn frac(x: f32) -> f32 {
    if x.is_finite() { x - x.floor() } else { 0.0 }
}

#[inline]
fn frac64(x: f64) -> f64 {
    if x.is_finite() { x - x.floor() } else { 0.0 }
}

#[inline]
fn wrap_distance(a: f32, b: f32) -> f32 {
    let d = (a - b).abs();
    if d > 0.5 { 1.0 - d } else { d }
}

#[inline]
fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

#[inline]
fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() {
        flush_denormal(value)
    } else {
        0.0
    }
}

#[inline]
fn u01(seed: u32) -> f32 {
    (seed >> 8) as f32 * (1.0 / 16_777_216.0)
}

#[inline]
fn bipolar(seed: u32) -> f32 {
    u01(seed) * 2.0 - 1.0
}

/// Deterministic integer hash used by the step sequencer and voice offsets.
#[inline]
fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

/// Decorrelates independent random streams that share one seed.
#[inline]
fn stream_seed(seed: u32, stream: u32) -> u32 {
    hash32(seed ^ stream.wrapping_mul(0x9E37_79B9)).max(1)
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn transport(playing: bool, position_valid: bool, pos_beats: f64) -> TransportSnapshot {
        TransportSnapshot {
            playing,
            tempo_bpm: 120.0,
            tempo_valid: true,
            pos_beats,
            position_valid,
            sample_rate: 48_000.0,
            ..TransportSnapshot::default()
        }
    }

    fn params() -> TmParams {
        let mut p = TmParams::default();
        p.sync = true;
        p.division = 3;
        p.shape = 0;
        p.chaos = 0.0;
        p.tm2_depth = 0.0;
        p.step_smooth = 0.5;
        p
    }

    #[test]
    fn division_table_matches_spec() {
        let mut tm = TemporalModulation::new(7);
        tm.prepare(48_000.0);
        let mut p = params();
        for division in 0..9 {
            p.division = division;
            tm.set_params(&p);
            tm.reset();
            let clock = tm.update(&transport(true, true, 0.0), &p, 16);
            assert!(clock.phase.is_finite());
            let expected = DIVISION_BEATS[division as usize] * 60.0 / 120.0 * 48_000.0;
            let actual = tm.samples_per_cycle();
            assert!(
                (actual - expected).abs() < 0.5,
                "division {division}: expected {expected}, got {actual}"
            );
        }
    }

    #[test]
    fn sync_uses_transport_position() {
        let mut tm = TemporalModulation::new(7);
        tm.prepare(48_000.0);
        let mut p = params();
        p.division = 2; // one beat per cycle
        tm.set_params(&p);
        let _ = tm.update(&transport(true, true, 0.25), &p, 0);
        assert!((tm.phase() - 0.25).abs() < 1e-6);
        let _ = tm.update(&transport(true, true, 1.25), &p, 0);
        assert!(
            (tm.phase() - 0.25).abs() < 1e-6,
            "phase wraps with the transport: {}",
            tm.phase()
        );
    }

    #[test]
    fn free_run_fallback_120() {
        let mut tm = TemporalModulation::new(7);
        tm.prepare(48_000.0);
        let mut p = params();
        p.division = 2;
        tm.set_params(&p);
        tm.reset();
        let _ = tm.update(&TransportSnapshot::default(), &p, 4_800);
        assert!((tm.samples_per_cycle() - 24_000.0).abs() < 0.5);
        assert!((tm.phase() - 0.2).abs() < 1e-4);
    }

    #[test]
    fn free_rate_hz_when_unsynced() {
        let mut tm = TemporalModulation::new(7);
        tm.prepare(48_000.0);
        let mut p = params();
        p.sync = false;
        p.rate_hz = 2.0;
        tm.set_params(&p);
        tm.reset();
        let _ = tm.update(&transport(false, false, 0.0), &p, 4_800);
        assert!((tm.samples_per_cycle() - 24_000.0).abs() < 0.5);
        assert!((tm.phase() - 0.2).abs() < 1e-4);
    }

    #[test]
    fn phase_continuity_on_start_stop() {
        let mut tm = TemporalModulation::new(7);
        tm.prepare(48_000.0);
        let mut p = params();
        p.sync = true;
        p.division = 2;
        p.shape = 0;
        tm.set_params(&p);
        tm.reset();
        for _ in 0..1_000 {
            let _ = tm.update(&transport(false, false, 0.0), &p, 16);
        }
        let before = tm.update(&transport(true, true, 0.0), &p, 16).lfo1;
        let after = tm.update(&transport(true, true, 0.0), &p, 16).lfo1;
        assert!(
            (after - before).abs() < 0.1,
            "transport restart must not click: {before} -> {after}"
        );
        let stopped = tm.update(&transport(false, false, 0.0), &p, 16).lfo1;
        assert!((stopped - after).abs() < 0.1);
    }

    #[test]
    fn per_voice_phase_offset() {
        let mut tm = TemporalModulation::new(7);
        tm.prepare(48_000.0);
        let mut p = params();
        p.per_voice = true;
        p.pitch_depth = 1.0;
        p.step_count = 1;
        p.step_smooth = 0.0;
        tm.phase = 0.25;
        let first = tm.frame_for_voice(1, &p).pitch_semitones;
        let mut distinct = false;
        for seed in 2..16 {
            if (tm.frame_for_voice(seed, &p).pitch_semitones - first).abs() > 1e-4 {
                distinct = true;
            }
        }
        assert!(distinct, "per-voice phases must differ");

        p.per_voice = false;
        let shared = tm.frame_for_voice(1, &p).pitch_semitones;
        for seed in 2..16 {
            assert!((tm.frame_for_voice(seed, &p).pitch_semitones - shared).abs() < 1e-6);
        }
    }

    #[test]
    fn global_frame_ignores_per_voice() {
        let mut tm = TemporalModulation::new(7);
        tm.prepare(48_000.0);
        let mut p = params();
        p.per_voice = true;
        p.pitch_depth = 1.0;
        tm.phase = 0.2;
        tm.lfo1 = 0.5;
        tm.lfo2 = -0.25;
        tm.chaos = 0.0;
        let global = tm.global_frame(&p);
        p.per_voice = false;
        let global_off = tm.global_frame(&p);
        assert_eq!(global, global_off);
        assert!((global.pitch_semitones - tm.frame_for_voice(9, &p).pitch_semitones).abs() < 1e-6);
    }

    #[test]
    fn chaos_deterministic() {
        let mut a = TemporalModulation::new(42);
        let mut b = TemporalModulation::new(42);
        let mut c = TemporalModulation::new(43);
        a.prepare(48_000.0);
        b.prepare(48_000.0);
        c.prepare(48_000.0);
        let mut p = params();
        p.sync = false;
        p.rate_hz = 3.0;
        p.chaos = 1.0;
        let mut differs = false;
        for _ in 0..2_000 {
            let va = a.update(&transport(false, false, 0.0), &p, 16).chaos;
            let vb = b.update(&transport(false, false, 0.0), &p, 16).chaos;
            let vc = c.update(&transport(false, false, 0.0), &p, 16).chaos;
            assert_eq!(va, vb);
            assert!(va.abs() <= 1.0 && va.is_finite());
            if (va - vc).abs() > 1e-6 {
                differs = true;
            }
        }
        assert!(differs, "different seeds should produce different chaos");
    }

    #[test]
    fn step_sequence_smooth_and_deterministic() {
        let mut tm = TemporalModulation::new(11);
        tm.prepare(48_000.0);
        let mut p = params();
        p.step_count = 4;
        p.step_smooth = 1.0;
        let a = tm.step_value(0.10, 4, 1.0);
        let b = tm.step_value(0.20, 4, 1.0);
        assert!((a - b).abs() > 1e-4, "smooth steps should move");
        assert!(a.abs() <= 1.0 && b.abs() <= 1.0);
        assert_eq!(tm.step_value(0.10, 4, 1.0), a);

        // Smooth 0 holds the value inside a step (except the 0.2 % de-click).
        let hold_a = tm.step_value(0.10, 4, 0.0);
        let hold_b = tm.step_value(0.22, 4, 0.0);
        assert!((hold_a - hold_b).abs() < 1e-6);
        for count in 1..=16 {
            let value = tm.step_value(0.37, count, 0.5);
            assert!(value.is_finite() && value.abs() <= 1.0);
        }
        let _ = &mut p;
    }

    #[test]
    fn control_block_interpolation() {
        let tm = TemporalModulation::new(5);
        // With a 4-step pattern and full smoothing, half a step is halfway.
        let value = tm.step_value(0.125, 4, 1.0);
        let a = tm.step_value(0.0, 4, 1.0);
        let b = tm.step_value(0.25, 4, 1.0);
        assert!((value - 0.5 * (a + b)).abs() < 1e-5);
    }

    #[test]
    fn step_scheduler_boundary() {
        let mut tm = TemporalModulation::new(7);
        tm.prepare(48_000.0);
        let mut p = params();
        p.division = 2; // 24 000 samples per cycle at 120 BPM
        p.step_count = 8;
        let _ = tm.update(&transport(true, true, 0.0), &p, 0);
        assert_eq!(tm.samples_to_step_boundary(&p), 3_000);

        tm.phase = 0.1;
        // 0.1 of an 8-step cycle is 0.8 of a step, so 0.2 steps remain.
        assert_eq!(tm.samples_to_step_boundary(&p), 600);

        p.step_count = 1;
        tm.phase = 0.25;
        assert_eq!(tm.samples_to_step_boundary(&p), 18_000);
    }

    #[test]
    fn depth_mapping() {
        let mut tm = TemporalModulation::new(3);
        tm.prepare(48_000.0);
        let mut p = params();
        p.per_voice = false;
        p.step_count = 1;
        p.step_smooth = 0.0;
        p.chaos = 0.0;
        p.tm2_depth = 0.0;
        tm.lfo1 = 1.0;
        tm.lfo2 = 0.0;
        tm.chaos = 0.0;

        p.pitch_depth = 1.0;
        p.cutoff_depth = 0.0;
        p.resonance_depth = 0.0;
        p.pan_depth = 0.0;
        p.collapse_depth = 0.0;
        assert!((tm.global_frame(&p).pitch_semitones - 2.0).abs() < 1e-6);

        p.pitch_depth = 0.0;
        p.cutoff_depth = 1.0;
        let step = tm.step_value(0.0, 1, 0.0);
        let expected = 4.0 + 0.5 * step;
        assert!((tm.global_frame(&p).cutoff_octaves - expected).abs() < 1e-6);

        p.cutoff_depth = 0.0;
        p.pan_depth = 0.5;
        assert!((tm.global_frame(&p).pan - (0.5 + 0.125 * step)).abs() < 1e-6);

        p.pan_depth = 0.0;
        p.collapse_depth = 1.0;
        assert!((tm.global_frame(&p).collapse - 1.0).abs() < 1e-6);
    }

    #[test]
    fn nan_and_extreme_params_are_safe() {
        let mut tm = TemporalModulation::new(9);
        tm.prepare(f32::NAN);
        let mut p = params();
        p.rate_hz = f32::NAN;
        p.phase = f32::INFINITY;
        p.step_count = 999;
        p.division = 99;
        p.shape = 99;
        let clock = tm.update(&transport(true, true, f64::NAN), &p, 16);
        assert!(clock.lfo1.is_finite() && clock.step.is_finite());
        let frame = tm.frame_for_voice(1, &p);
        assert!(
            frame.pitch_semitones.is_finite()
                && frame.cutoff_octaves.is_finite()
                && frame.resonance.is_finite()
                && frame.pan.is_finite()
                && frame.collapse.is_finite()
        );
    }

    #[test]
    fn control_path_cpu_budget() {
        let mut tm = TemporalModulation::new(1);
        tm.prepare(48_000.0);
        let p = params();
        let tr = transport(true, true, 0.0);
        let started = Instant::now();
        for _ in 0..100_000 {
            let _ = tm.update(&tr, &p, 16);
            for seed in 0..16 {
                let _ = tm.frame_for_voice(seed, &p);
            }
        }
        let elapsed = started.elapsed().as_secs_f32();
        assert!(elapsed < 2.0, "TM control path too slow: {elapsed}s");
    }
}
