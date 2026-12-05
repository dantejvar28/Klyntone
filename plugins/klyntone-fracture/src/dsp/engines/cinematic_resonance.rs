//! Cinematic Resonance engine (WP4).
//!
//! A bank of up to 16 parallel modal resonators excited by Digital Fracture,
//! the Procedural Transient and an optional filtered-noise bow. Every mode is a
//! topology-preserving state-variable band-pass with `f64` coefficients, so the
//! decay-derived `Q` can reach 8000 without losing stability.
//!
//! The public surface is the one frozen by §6.3. The engine is allocation- and
//! lock-free on the audio path: all buffers and coefficients live inline.

use core::f64::consts::{PI, TAU};

use crate::dsp::{MAX_BLOCK_FRAMES, MAX_RESONATOR_MODES, ModFrame, NoteContext, XorShift32};
use crate::params::CrParams;

/// Hard modal-resonator limit per voice.
pub const MAX_MODES: usize = MAX_RESONATOR_MODES;

/// Upper `Q` bound from §3.3 of the DSP spec.
const Q_MAX: f64 = 8000.0;
/// Lower `Q` bound; keeps the SVF critically damped at minimum.
const Q_MIN: f64 = 0.5;
/// Hard feedback ceiling (`0.40` from §3.5).
const FB_MAX: f64 = 0.40;
/// Per-sample output clamp from §3.7.
const OUT_LIMIT: f64 = 8.0;
/// `-90 dBFS` silence threshold used for the note-off tail.
const SILENCE_THRESHOLD: f32 = 3.162_277_7e-5;
/// How long the tail stays "active" after the last audible sample.
const TAIL_HOLD_SECONDS: f64 = 0.35;
/// Coefficient smoothing time constant (§3.3: 20 ms in log2).
const SMOOTH_SECONDS: f64 = 0.020;
/// DC-blocker corner frequency.
const DC_HZ: f64 = 5.0;
/// `ln(1000)`, the `T60` constant in §3.3.
const LN_1000: f64 = 6.907_755_278_982_137;
/// Consecutive clipping time that trims feedback (§3.7).
const CLIP_TRIM_SECONDS: f64 = 0.010;
/// Feedback trim floor after repeated clipping events.
const FB_TRIM_FLOOR: f64 = 0.10;
/// Internal `f64` denormal flush.
const DENORMAL_F64: f64 = 1e-30;
/// Output denormal flush (well below `f32` normal range).
const DENORMAL_OUT: f64 = 1e-20;
/// Excitation hard clamp, prevents pathological drives from saturating states.
const EXC_LIMIT: f64 = 16.0;

/// Material ratio tables from §3.2 (constant design data, never samples).
#[rustfmt::skip]
const MATERIAL_RATIOS: [[f64; MAX_MODES]; 5] = [
    // String
    [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0,
     9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0],
    // Glass
    [1.000, 2.760, 5.400, 8.930, 13.340, 18.640, 24.820, 31.880,
     39.820, 48.640, 58.340, 68.920, 80.380, 92.720, 105.940, 120.040],
    // Metal
    [1.000, 2.320, 4.250, 6.630, 9.380, 12.500, 15.990, 19.850,
     24.080, 28.680, 33.650, 38.990, 44.700, 50.780, 57.230, 64.050],
    // Wood
    [1.000, 3.900, 9.200, 15.100, 22.300, 30.800, 40.600, 51.700,
     64.100, 77.800, 92.800, 109.100, 126.700, 145.600, 165.800, 187.300],
    // Stone
    [1.000, 1.700, 3.100, 5.200, 7.800, 10.900, 14.500, 18.600,
     23.200, 28.300, 33.900, 40.000, 46.600, 53.700, 61.300, 69.400],
];

/// Cached TPT SVF coefficients for one mode.
#[derive(Clone, Copy, Debug, Default)]
struct ModeCoeffs {
    /// Effective resonator frequency in Hz.
    freq: f64,
    /// Effective quality factor.
    q: f64,
    /// Normalised bank gain (sum over active modes is 1).
    gain: f64,
    /// Left equal-power pan gain.
    pan_l: f64,
    /// Right equal-power pan gain.
    pan_r: f64,
    /// TPT coefficient `a1`.
    a1: f64,
    /// TPT coefficient `a2`.
    a2: f64,
    /// TPT coefficient `a3`.
    a3: f64,
    /// Damping term `k = 1 / Q`.
    k: f64,
    /// Left output scale: `gain * k * pan_l`.
    out_l: f64,
    /// Right output scale: `gain * k * pan_r`.
    out_r: f64,
}

/// Integrator state of one TPT SVF (`f64` for the high-`Q` modal range).
#[derive(Clone, Copy, Debug, Default)]
struct SvfState {
    ic1: f64,
    ic2: f64,
}

impl SvfState {
    /// Processes one sample and returns the raw band-pass output `v1`.
    #[inline]
    fn process(&mut self, input: f64, coeffs: &ModeCoeffs) -> f64 {
        let v3 = input - self.ic2;
        let v1 = coeffs.a1 * self.ic1 + coeffs.a2 * v3;
        let v2 = self.ic2 + coeffs.a2 * self.ic1 + coeffs.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        v1
    }

    fn reset(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }
}

/// One mode, with independent left/right integrators (§3.1).
#[derive(Clone, Copy, Debug, Default)]
struct ModeState {
    left: SvfState,
    right: SvfState,
}

/// One-pole DC blocker (§3.8).
#[derive(Clone, Copy, Debug, Default)]
struct DcBlocker {
    state: f64,
    coeff: f64,
}

impl DcBlocker {
    fn set_rate(&mut self, sample_rate: f64) {
        self.coeff = if sample_rate.is_finite() && sample_rate > 0.0 {
            1.0 - (-TAU * DC_HZ / sample_rate).exp()
        } else {
            0.0
        };
    }

    #[inline]
    fn process(&mut self, input: f64) -> f64 {
        if !input.is_finite() {
            self.state = 0.0;
            return 0.0;
        }
        self.state += self.coeff * (input - self.state);
        self.state = flush64(self.state);
        flush64(input - self.state)
    }

    fn reset(&mut self) {
        self.state = 0.0;
    }
}

/// Modal resonator bank.
#[derive(Clone, Copy, Debug)]
pub struct CinematicResonance {
    seed: u32,
    rng: XorShift32,
    sample_rate: f32,
    max_oversample: usize,
    note: u8,
    velocity: f32,
    tuning: f32,
    pitch_offset: f32,
    tuning_reference: f32,
    mode_limit: usize,
    quality_cap: usize,
    active_modes: usize,
    coeff_ready: bool,
    modes: [ModeState; MAX_MODES],
    coeffs: [ModeCoeffs; MAX_MODES],
    smooth_log_f: [f64; MAX_MODES],
    smooth_q: [f64; MAX_MODES],
    smooth_gain: [f64; MAX_MODES],
    smooth_pan_l: [f64; MAX_MODES],
    smooth_pan_r: [f64; MAX_MODES],
    bow_coeffs: ModeCoeffs,
    bow_state: SvfState,
    bow_phase: f64,
    pending: [f32; MAX_BLOCK_FRAMES],
    pending_len: usize,
    prev_out: f64,
    fb_trim: f64,
    clip_run: u32,
    dc_l: DcBlocker,
    dc_r: DcBlocker,
    tail_hold: u32,
    nan_events: u64,
    stability_events: u64,
    params: CrParams,
}

impl Default for CinematicResonance {
    fn default() -> Self {
        Self::new(0)
    }
}

impl CinematicResonance {
    /// Creates the bank with a deterministic per-voice seed.
    #[must_use]
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            rng: XorShift32::new(seed),
            sample_rate: 48_000.0,
            max_oversample: 1,
            note: 0,
            velocity: 0.0,
            tuning: 0.0,
            pitch_offset: 0.0,
            tuning_reference: 440.0,
            mode_limit: MAX_MODES,
            // §7.10: Normal = 8 modes, Draft = 4, High = 16.
            quality_cap: 8,
            active_modes: 0,
            coeff_ready: false,
            modes: [ModeState::default(); MAX_MODES],
            coeffs: [ModeCoeffs::default(); MAX_MODES],
            smooth_log_f: [0.0; MAX_MODES],
            smooth_q: [0.0; MAX_MODES],
            smooth_gain: [0.0; MAX_MODES],
            smooth_pan_l: [0.0; MAX_MODES],
            smooth_pan_r: [0.0; MAX_MODES],
            bow_coeffs: ModeCoeffs::default(),
            bow_state: SvfState::default(),
            bow_phase: 0.0,
            pending: [0.0; MAX_BLOCK_FRAMES],
            pending_len: 0,
            prev_out: 0.0,
            fb_trim: 1.0,
            clip_run: 0,
            dc_l: DcBlocker::default(),
            dc_r: DcBlocker::default(),
            tail_hold: 0,
            nan_events: 0,
            stability_events: 0,
            params: CrParams {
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
            },
        }
    }

    /// Prepares sample-rate-dependent coefficients.
    pub fn prepare(&mut self, sample_rate: f32, max_oversample: usize) {
        if sample_rate.is_finite() && sample_rate > 0.0 {
            self.sample_rate = sample_rate;
        }
        self.max_oversample = max_oversample.max(1);
        self.dc_l.set_rate(f64::from(self.sample_rate));
        self.dc_r.set_rate(f64::from(self.sample_rate));
        self.reset();
    }

    /// Clears every mode and the bow state.
    pub fn reset(&mut self) {
        self.clear_audio_state();
        self.nan_events = 0;
        self.stability_events = 0;
        self.fb_trim = 1.0;
        self.rng.reset(self.seed);
        self.coeff_ready = false;
    }

    /// Starts a note.
    pub fn note_on(&mut self, ctx: &NoteContext, params: &CrParams) {
        self.note = ctx.note;
        self.velocity = sanitize_unit(ctx.velocity);
        self.tuning = sanitize_semitones(ctx.tuning_semitones);
        self.params = *params;
        self.rng.reset(
            self.seed ^ (u32::from(self.note) << 8) ^ (u32::from(ctx.channel) << 16) ^ 0x9E37_79B9,
        );
        // Snap the new pitch on a fresh strike; the tail itself is preserved.
        self.coeff_ready = false;
        self.tail_hold = 0;
        self.pending_len = 0;
    }

    /// Releases the note and lets the modal tail continue.
    pub fn note_off(&mut self) {
        // §3.7: the bank is not changed on note-off; `T60` governs the tail.
    }

    /// Copies the effective parameters.
    pub fn set_params(&mut self, params: &CrParams) {
        self.params = *params;
    }

    /// Copies of the last effective parameters.
    #[must_use]
    pub const fn params(&self) -> CrParams {
        self.params
    }

    /// Sets the hard mode limit and the quality-derived cap (§7.10).
    ///
    /// `resonator_modes` is a hard limit in `4..=16`; `quality` is
    /// `0 = Draft`, `1 = Normal`, `2 = High` and caps the effective count at
    /// `4`, `8` and `16` respectively. The stored `resonator_modes` value is
    /// never modified.
    pub fn set_mode_limit(&mut self, resonator_modes: i32, quality: i32) {
        let quality_cap = match quality.clamp(0, 2) {
            0 => 4,
            1 => 8,
            _ => MAX_MODES,
        };
        let requested = resonator_modes.clamp(4, MAX_MODES as i32) as usize;
        self.mode_limit = requested.min(MAX_MODES);
        self.quality_cap = quality_cap;
    }

    /// Effective number of resonators after the hard limit and quality cap.
    #[must_use]
    pub fn effective_modes(&self) -> usize {
        self.mode_limit.min(self.quality_cap).clamp(1, MAX_MODES)
    }

    /// Sets the tuning reference used for key tracking (default `440 Hz`).
    pub fn set_tuning_reference(&mut self, hz: f32) {
        if hz.is_finite() && hz > 0.0 {
            let hz = hz.clamp(415.0, 465.0);
            if (hz - self.tuning_reference).abs() > f32::EPSILON {
                self.tuning_reference = hz;
                self.coeff_ready = false;
            }
        }
    }

    /// Sets an external pitch offset in semitones (pitch bend / MPE).
    pub fn set_pitch_offset(&mut self, semitones: f32) {
        let semitones = sanitize_semitones(semitones);
        if (semitones - self.pitch_offset).abs() > f32::EPSILON {
            self.pitch_offset = semitones;
            self.coeff_ready = false;
        }
    }

    /// Injects one sample of excitation into the bank.
    ///
    /// `sample` is the source signal and `amount` its send gain. The caller is
    /// expected to feed the pre-send source; `CrParams::excitation` is applied
    /// once by the caller in the current voice hook.
    pub fn excite(&mut self, sample: f32, amount: f32) {
        if self.pending_len >= MAX_BLOCK_FRAMES {
            return;
        }
        // Non-finite excitation is kept so the render path can flag it and
        // reset the bank instead of silently swallowing it.
        let input = if sample.is_finite() {
            f64::from(sample)
        } else {
            f64::NAN
        };
        let gain = if amount.is_finite() {
            f64::from(amount).clamp(0.0, 4.0)
        } else {
            0.0
        };
        self.pending[self.pending_len] = (input * gain) as f32;
        self.pending_len += 1;
    }

    /// Adds the stereo modal output to the voice bus.
    ///
    /// `cr_level` is applied by the voice after this call (§2.5 integration),
    /// so the bank contributes its unlevelled stereo body here.
    pub fn render_add_stereo(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        mods: &ModFrame,
        params: &CrParams,
    ) {
        let frames = frames.min(left.len()).min(right.len());
        if frames == 0 {
            return;
        }

        if !params.on {
            self.pending_len = 0;
            self.tail_hold = 0;
            self.prev_out = 0.0;
            return;
        }

        let fs = f64::from(self.sample_rate);
        if !fs.is_finite() || fs <= 0.0 {
            return;
        }

        self.update_targets(frames, mods, params);
        self.params = *params;

        let resonance = sanitize_unit(params.resonance)
            + if mods.resonance.is_finite() {
                mods.resonance.clamp(-1.0, 1.0)
            } else {
                0.0
            };
        let feedback = FB_MAX * f64::from(resonance.clamp(0.0, 1.0)) * self.fb_trim;

        let bow_on = params.bow > 1e-6;
        let bow_gain = 0.5 * f64::from(sanitize_unit(params.bow));
        let n_modes = self.active_modes.min(MAX_MODES);

        // The voice may push DF and PT excitation for the same frame; when the
        // queue is an exact multiple of the frame count, sum the sources.
        let groups = if self.pending_len > frames
            && frames > 0
            && self.pending_len.is_multiple_of(frames)
            && self.pending_len / frames <= 8
        {
            self.pending_len / frames
        } else {
            1
        };

        let mut invalid = false;
        let hold_frames = (fs * TAIL_HOLD_SECONDS) as u32;
        let used_excitation = self.pending_len;

        for index in 0..frames {
            let mut excitation = if self.pending_len == 0 {
                0.0
            } else if groups > 1 {
                let mut sum = 0.0_f64;
                for group in 0..groups {
                    sum += f64::from(self.pending[group * frames + index]);
                }
                sum
            } else if index < self.pending_len {
                f64::from(self.pending[index])
            } else {
                0.0
            };

            if !excitation.is_finite() {
                invalid = true;
                excitation = 0.0;
            }

            let bow = if bow_on {
                let noise = f64::from(self.rng.next_bipolar());
                let filtered = self.bow_state.process(noise, &self.bow_coeffs);
                let tremolo = 0.7 + 0.3 * (TAU * self.bow_phase).sin();
                self.bow_phase = (self.bow_phase + 4.0 / fs).fract();
                bow_gain * filtered * tremolo
            } else {
                0.0
            };

            let x = (excitation + bow + feedback * self.prev_out).clamp(-EXC_LIMIT, EXC_LIMIT);
            if !x.is_finite() {
                invalid = true;
                continue;
            }

            let mut l = 0.0_f64;
            let mut r = 0.0_f64;
            for (state, coeffs) in self.modes[..n_modes]
                .iter_mut()
                .zip(self.coeffs[..n_modes].iter())
            {
                let bl = state.left.process(x, coeffs);
                let br = state.right.process(x, coeffs);
                // `gain * k * pan` is folded into the cached output scales.
                l += coeffs.out_l * bl;
                r += coeffs.out_r * br;
            }

            if !l.is_finite() || !r.is_finite() {
                invalid = true;
                continue;
            }

            if l.abs() > OUT_LIMIT || r.abs() > OUT_LIMIT {
                self.clip_run += 1;
                if f64::from(self.clip_run) >= CLIP_TRIM_SECONDS * fs {
                    self.fb_trim = (self.fb_trim * 0.9).max(FB_TRIM_FLOOR);
                    self.stability_events += 1;
                    self.clip_run = 0;
                }
            } else {
                self.clip_run = 0;
            }

            l = l.clamp(-OUT_LIMIT, OUT_LIMIT);
            r = r.clamp(-OUT_LIMIT, OUT_LIMIT);
            self.prev_out = 0.5 * (l + r);

            let out_l = self.dc_l.process(l);
            let out_r = self.dc_r.process(r);
            let peak = out_l.abs().max(out_r.abs());
            if peak > f64::from(SILENCE_THRESHOLD) {
                self.tail_hold = hold_frames;
            } else if self.tail_hold > 0 {
                self.tail_hold -= 1;
            }

            left[index] += to_f32(out_l);
            right[index] += to_f32(out_r);
        }

        self.pending[..used_excitation].fill(0.0);
        self.pending_len = 0;

        if invalid {
            self.clear_audio_state();
            self.fb_trim = 1.0;
            self.nan_events += 1;
            self.tail_hold = 0;
        }
    }

    /// True while the modal tail is above the silence threshold.
    #[must_use]
    pub const fn tail_active(&self) -> bool {
        self.tail_hold > 0
    }

    /// Deterministic seed for mode spread.
    #[must_use]
    pub const fn seed(&self) -> u32 {
        self.seed
    }

    /// Note the bank is currently tuned to.
    #[must_use]
    pub const fn note(&self) -> u8 {
        self.note
    }

    /// Velocity captured at note-on.
    #[must_use]
    pub const fn velocity(&self) -> f32 {
        self.velocity
    }

    /// Render rate stored by [`CinematicResonance::prepare`].
    #[must_use]
    pub const fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Maximum oversampling factor the bank was prepared for.
    #[must_use]
    pub const fn max_oversample(&self) -> usize {
        self.max_oversample
    }

    /// Number of non-finite-reset events since the last [`Self::reset`].
    #[must_use]
    pub const fn nan_events(&self) -> u64 {
        self.nan_events
    }

    /// Number of feedback-trim events since the last [`Self::reset`].
    #[must_use]
    pub const fn stability_events(&self) -> u64 {
        self.stability_events
    }

    fn clear_audio_state(&mut self) {
        for mode in &mut self.modes {
            mode.left.reset();
            mode.right.reset();
        }
        self.bow_state.reset();
        self.bow_phase = 0.0;
        self.dc_l.reset();
        self.dc_r.reset();
        self.prev_out = 0.0;
        self.pending.fill(0.0);
        self.pending_len = 0;
        self.clip_run = 0;
        self.tail_hold = 0;
    }

    /// Recomputes targets and smooths them in log2 domain (§3.3, §7.12).
    fn update_targets(&mut self, frames: usize, mods: &ModFrame, params: &CrParams) {
        let fs = f64::from(self.sample_rate);
        if !fs.is_finite() || fs <= 0.0 {
            return;
        }

        let mode_count = self.effective_modes();
        let nyquist = fs * 0.45;
        let key_track = f64::from(sanitize_unit(params.key_track));
        let pitch = f64::from(sanitize_semitones(params.pitch));
        let mod_pitch = if mods.pitch_semitones.is_finite() {
            f64::from(mods.pitch_semitones).clamp(-96.0, 96.0)
        } else {
            0.0
        };
        let base = 60.0
            + (f64::from(self.note)
                + f64::from(sanitize_semitones(self.tuning))
                + f64::from(sanitize_semitones(self.pitch_offset))
                - 60.0)
                * key_track;
        let semitones = base + pitch + mod_pitch;
        let mut f0 = f64::from(self.tuning_reference) * (2.0_f64).powf((semitones - 69.0) / 12.0);
        if !f0.is_finite() || f0 <= 0.0 {
            f0 = 440.0;
        }
        f0 = f0.clamp(8.0, nyquist);

        let material = params.material.clamp(0, 4) as usize;
        let inharmonic = f64::from(sanitize_unit(params.inharmonic));
        let stretch = f64::from(if params.stretch.is_finite() {
            params.stretch.clamp(0.5, 2.0)
        } else {
            1.0
        });
        let brightness = f64::from(sanitize_unit(params.brightness));
        let damping = f64::from(sanitize_unit(params.damping));
        let decay = f64::from(if params.decay_s.is_finite() {
            params.decay_s.clamp(0.05, 20.0)
        } else {
            3.0
        });
        let spread = f64::from(sanitize_unit(params.spread));

        let span = if mode_count > 1 {
            (mode_count - 1) as f64
        } else {
            1.0
        };

        let mut gains = [0.0_f64; MAX_MODES];
        let mut freqs = [0.0_f64; MAX_MODES];
        let mut sum = 0.0_f64;
        let mut active = 0_usize;

        for index in 0..MAX_MODES {
            if index >= mode_count {
                gains[index] = 0.0;
                freqs[index] = f0;
                continue;
            }
            let harmonic = (index + 1) as f64;
            let ratio =
                (1.0 - inharmonic) * harmonic + inharmonic * MATERIAL_RATIOS[material][index];
            let raw = f0 * (1.0 + (ratio - 1.0) * stretch);
            let freq = raw.clamp(20.0, nyquist);
            freqs[index] = freq;

            if raw < nyquist && ratio > 0.0 {
                // §3.4: `g_raw = ratio^(-(1.5 - brightness))`.
                let gain = ratio.powf(-(1.5 - brightness));
                gains[index] = gain;
                sum += gain;
                active = index + 1;
            } else {
                gains[index] = 0.0;
            }
        }

        if sum <= 0.0 || !sum.is_finite() {
            sum = 1.0;
        }

        // §3.6: even modes to the left, odd modes to the right.
        let smooth = if self.coeff_ready && frames > 0 {
            (1.0 - (-(frames as f64) / (SMOOTH_SECONDS * fs)).exp()).clamp(0.0, 1.0)
        } else {
            1.0
        };

        for index in 0..mode_count {
            let freq = freqs[index];
            let t60 = decay * (-4.0 * damping * index as f64 / span).exp();
            let q = (PI * freq * t60 / LN_1000).clamp(Q_MIN, Q_MAX);
            let gain = gains[index] / sum;
            let sign = if index % 2 == 0 { -1.0 } else { 1.0 };
            let pan = (spread * sign).clamp(-1.0, 1.0);
            let pan_l = ((pan + 1.0) * PI * 0.25).cos();
            let pan_r = ((pan + 1.0) * PI * 0.25).sin();

            let target_log_f = freq.max(1.0).log2();
            if smooth >= 1.0
                || !self.smooth_log_f[index].is_finite()
                || self.smooth_log_f[index] <= 0.0
            {
                self.smooth_log_f[index] = target_log_f;
                self.smooth_q[index] = q;
                self.smooth_gain[index] = gain;
                self.smooth_pan_l[index] = pan_l;
                self.smooth_pan_r[index] = pan_r;
            } else {
                self.smooth_log_f[index] += smooth * (target_log_f - self.smooth_log_f[index]);
                self.smooth_q[index] += smooth * (q - self.smooth_q[index]);
                self.smooth_gain[index] += smooth * (gain - self.smooth_gain[index]);
                self.smooth_pan_l[index] += smooth * (pan_l - self.smooth_pan_l[index]);
                self.smooth_pan_r[index] += smooth * (pan_r - self.smooth_pan_r[index]);
            }

            let freq_s = (2.0_f64.powf(self.smooth_log_f[index])).clamp(20.0, nyquist);
            let q_s = self.smooth_q[index].clamp(Q_MIN, Q_MAX);
            let g = (PI * freq_s / fs).tan();
            let k = 1.0 / q_s;
            let a1 = 1.0 / (1.0 + g * (g + k));
            let a2 = g * a1;
            let a3 = g * a2;

            let coeffs = &mut self.coeffs[index];
            coeffs.freq = freq_s;
            coeffs.q = q_s;
            coeffs.gain = self.smooth_gain[index];
            coeffs.pan_l = self.smooth_pan_l[index];
            coeffs.pan_r = self.smooth_pan_r[index];
            coeffs.a1 = a1;
            coeffs.a2 = a2;
            coeffs.a3 = a3;
            coeffs.k = k;
            let scaled = self.smooth_gain[index] * k;
            coeffs.out_l = scaled * self.smooth_pan_l[index];
            coeffs.out_r = scaled * self.smooth_pan_r[index];
        }

        // §3.5: bow noise band-passes at the fundamental with `Q = 2`.
        let bow_freq = f0.clamp(20.0, nyquist);
        let bow_g = (PI * bow_freq / fs).tan();
        let bow_k = 0.5;
        let bow_a1 = 1.0 / (1.0 + bow_g * (bow_g + bow_k));
        let bow = &mut self.bow_coeffs;
        bow.freq = bow_freq;
        bow.q = 2.0;
        bow.a1 = bow_a1;
        bow.a2 = bow_g * bow_a1;
        bow.a3 = bow_g * bow.a2;
        bow.k = bow_k;

        self.active_modes = active.min(mode_count);
        self.coeff_ready = true;
    }
}

#[inline]
fn sanitize_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_semitones(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-96.0, 96.0)
    } else {
        0.0
    }
}

#[inline]
fn flush64(value: f64) -> f64 {
    if value.is_finite() && value.abs() < DENORMAL_F64 {
        0.0
    } else {
        value
    }
}

#[inline]
fn to_f32(value: f64) -> f32 {
    if !value.is_finite() {
        return 0.0;
    }
    if value.abs() < DENORMAL_OUT {
        0.0
    } else {
        value as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn params(material: i32, inharmonic: f32, decay: f32) -> CrParams {
        CrParams {
            on: true,
            level: 1.0,
            pitch: 0.0,
            material,
            decay_s: decay,
            damping: 0.0,
            brightness: 0.5,
            inharmonic,
            excitation: 1.0,
            bow: 0.0,
            stretch: 1.0,
            spread: 0.0,
            resonance: 0.0,
            key_track: 1.0,
        }
    }

    fn ctx(note: u8) -> NoteContext {
        NoteContext {
            note,
            velocity: 1.0,
            ..NoteContext::default()
        }
    }

    fn bank(modes: usize, quality: i32) -> CinematicResonance {
        let mut cr = CinematicResonance::new(0x1234_5678);
        cr.prepare(SR, 1);
        cr.set_mode_limit(modes as i32, quality);
        cr
    }

    fn render_into(
        cr: &mut CinematicResonance,
        p: &CrParams,
        mods: &ModFrame,
        left: &mut [f32],
        right: &mut [f32],
    ) {
        let frames = left.len().min(right.len());
        cr.render_add_stereo(left, right, frames, mods, p);
    }

    macro_rules! render {
        ($cr:expr, $p:expr, $mods:expr, $n:expr) => {{
            let mods = $mods;
            let mut left = vec![0.0_f32; $n];
            let mut right = vec![0.0_f32; $n];
            render_into(&mut $cr, &$p, &mods, &mut left, &mut right);
            (left, right)
        }};
    }

    fn rms(samples: &[f32]) -> f64 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
        (sum / samples.len() as f64).sqrt()
    }

    fn db(value: f64) -> f64 {
        20.0 * value.max(1e-12).log10()
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0_f32, |acc, &s| acc.max(s.abs()))
    }

    #[test]
    fn cr_material_ratios() {
        let note = 36_u8;
        let f0 = 440.0 * 2.0_f64.powf((note as f64 - 69.0) / 12.0);
        for material in 0..5_i32 {
            let mut p = params(material, 1.0, 3.0);
            p.key_track = 1.0;
            let mut cr = bank(16, 2);
            cr.note_on(&ctx(note), &p);
            cr.excite(1.0, 1.0);
            let _ = render!(cr, p, ModFrame::default(), 64);

            for mode in 0..MAX_MODES {
                let expected = f0 * MATERIAL_RATIOS[material as usize][mode];
                let actual = cr.coeffs[mode].freq;
                let error = (actual - expected).abs() / expected;
                assert!(
                    error < 0.01,
                    "material {material} mode {mode}: {actual} vs {expected} ({error})"
                );
            }
            // Fundamental is exactly `f0` regardless of material.
            assert!((cr.coeffs[0].freq - f0).abs() / f0 < 1e-6);
            // String must be the purely harmonic table.
            if material == 0 {
                for (mode, coeff) in cr.coeffs.iter().take(MAX_MODES).enumerate() {
                    assert!((coeff.freq - f0 * (mode + 1) as f64).abs() / f0 < 1e-6);
                }
            }
        }
    }

    #[test]
    fn cr_decay_t60() {
        for decay in [0.5_f32, 1.0, 3.0] {
            let p = params(0, 0.0, decay);
            let mut cr = bank(8, 1);
            cr.note_on(&ctx(36), &p);
            cr.excite(1.0, 1.0);
            let total = (SR as f64 * 1.6) as usize;
            let (left, _) = render!(cr, p, ModFrame::default(), total);

            let window = (SR as f64 * 0.10) as usize;
            let at = |seconds: f64| {
                let start = (SR as f64 * seconds) as usize;
                db(rms(&left[start..start + window]))
            };
            let level_0 = at(0.15);
            let level_1 = at(0.85);
            let slope = (level_1 - level_0) / 0.70; // dB per second
            let measured = 60.0 / (-slope);
            let error = (measured / f64::from(decay) - 1.0).abs();
            assert!(
                error < 0.15,
                "decay {decay}s measured T60 {measured}s (error {error})"
            );

            // Damping makes high modes die first.
            let mut p_damped = p;
            p_damped.damping = 0.8;
            let mut damped = bank(8, 1);
            damped.note_on(&ctx(36), &p_damped);
            damped.excite(1.0, 1.0);
            let _ = render!(damped, p_damped, ModFrame::default(), 2048);
            let low = damped.coeffs[0].q;
            let high = damped.coeffs[7].q;
            assert!(low > high, "damping must shorten high-mode T60");
        }
    }

    #[test]
    fn cr_inharmonic_interpolation() {
        let mut previous: [f64; MAX_MODES] = [0.0; MAX_MODES];
        let mut previous_ready = false;
        for step in 0..=1000 {
            let inharmonic = step as f32 / 1000.0;
            let mut p = params(1, inharmonic, 3.0);
            p.key_track = 1.0;
            let mut cr = bank(16, 2);
            cr.note_on(&ctx(60), &p);
            cr.excite(1.0, 1.0);
            let _ = render!(cr, p, ModFrame::default(), 32);

            for mode in 0..MAX_MODES {
                assert!(cr.coeffs[mode].freq.is_finite());
                if previous_ready {
                    let jump = (cr.coeffs[mode].freq - previous[mode]).abs() / previous[mode];
                    assert!(
                        jump < 0.02,
                        "step {step} mode {mode} jumped {jump} ({previous:?})"
                    );
                }
                previous[mode] = cr.coeffs[mode].freq;
            }
            previous_ready = true;
        }
    }

    #[test]
    fn cr_stretch() {
        let mut base = params(2, 0.0, 3.0);
        base.key_track = 1.0;
        let mut cr_base = bank(16, 2);
        cr_base.note_on(&ctx(48), &base);
        cr_base.excite(1.0, 1.0);
        let _ = render!(cr_base, base, ModFrame::default(), 32);

        let mut stretched = base;
        stretched.stretch = 1.5;
        let mut cr_stretch = bank(16, 2);
        cr_stretch.note_on(&ctx(48), &stretched);
        cr_stretch.excite(1.0, 1.0);
        let _ = render!(cr_stretch, stretched, ModFrame::default(), 32);

        // The fundamental is preserved; every other mode is stretched.
        assert!((cr_stretch.coeffs[0].freq - cr_base.coeffs[0].freq).abs() < 1e-6);
        let ratio = 2.0_f64; // Metal mode 1 ratio is 2.32.
        let expected = cr_base.coeffs[0].freq * (1.0 + (ratio - 1.0) * 1.5);
        assert!((cr_stretch.coeffs[1].freq - expected).abs() / expected < 1e-3);
        for mode in 1..MAX_MODES {
            assert!(
                cr_stretch.coeffs[mode].freq > cr_base.coeffs[mode].freq,
                "mode {mode} did not stretch"
            );
        }
    }

    #[test]
    fn cr_key_track_octave() {
        for (tracking, expected_ratio) in [(1.0_f32, 2.0_f64), (0.0, 1.0), (0.7, 2.0_f64.powf(0.7))]
        {
            let mut p = params(0, 0.0, 3.0);
            p.key_track = tracking;
            let mut low = bank(4, 1);
            low.note_on(&ctx(60), &p);
            low.excite(1.0, 1.0);
            let _ = render!(low, p, ModFrame::default(), 32);

            let mut high = bank(4, 1);
            high.note_on(&ctx(72), &p);
            high.excite(1.0, 1.0);
            let _ = render!(high, p, ModFrame::default(), 32);

            let ratio = high.coeffs[0].freq / low.coeffs[0].freq;
            assert!(
                (ratio - expected_ratio).abs() / expected_ratio < 0.01,
                "tracking {tracking}: ratio {ratio} vs {expected_ratio}"
            );
        }
    }

    #[test]
    fn cr_mode_count_quality() {
        let cases = [
            (4, 2, 4),
            (16, 0, 4),
            (8, 1, 8),
            (16, 1, 8),
            (16, 2, 16),
            (12, 2, 12),
        ];
        for (modes, quality, expected) in cases {
            let mut cr = bank(modes, quality);
            assert_eq!(cr.effective_modes(), expected);
            let p = params(3, 0.5, 3.0);
            cr.note_on(&ctx(60), &p);
            cr.excite(1.0, 1.0);
            let _ = render!(cr, p, ModFrame::default(), 32);
            // Pitch never depends on the mode count (§7.10).
            let f0 = 440.0 * 2.0_f64.powf((60.0 - 69.0) / 12.0);
            assert!((cr.coeffs[0].freq - f0).abs() / f0 < 1e-6);
        }
    }

    #[test]
    fn cr_stereo_spread() {
        let mut mono = params(1, 1.0, 3.0);
        mono.spread = 0.0;
        let mut cr = bank(16, 2);
        cr.note_on(&ctx(48), &mono);
        cr.excite(1.0, 1.0);
        let (left, right) = render!(cr, mono, ModFrame::default(), 8192);
        for index in 0..left.len() {
            assert!(
                (left[index] - right[index]).abs() < 1e-6,
                "spread 0 must be centred"
            );
        }

        let mut wide = mono;
        wide.spread = 1.0;
        let mut cr = bank(16, 2);
        cr.note_on(&ctx(48), &wide);
        cr.excite(1.0, 1.0);
        let (left, right) = render!(cr, wide, ModFrame::default(), 8192);
        let diff: f64 = left
            .iter()
            .zip(right.iter())
            .map(|(&l, &r)| (f64::from(l) - f64::from(r)).abs())
            .sum();
        assert!(diff > 1e-3, "spread 1 must produce an L/R difference");
        assert!(peak(&left) > 0.0 && peak(&right) > 0.0);
    }

    #[test]
    fn cr_excitation_routing() {
        let p = params(0, 0.0, 3.0);

        // No excitation and no bow: silence.
        let mut silent = bank(8, 1);
        silent.note_on(&ctx(60), &p);
        let (left, right) = render!(silent, p, ModFrame::default(), 1024);
        assert!(peak(&left) == 0.0 && peak(&right) == 0.0);
        assert!(!silent.tail_active());

        // Impulse excitation produces a body. The impulse response of a
        // high-Q narrow band-pass has a small per-sample peak, so the test
        // uses a strong impulse.
        let mut impulse = bank(8, 1);
        impulse.note_on(&ctx(60), &p);
        impulse.excite(1000.0, 1.0);
        let (left, _) = render!(impulse, p, ModFrame::default(), 4096);
        assert!(peak(&left) > 1e-3);

        // Bow alone excites the bank with filtered noise.
        let mut bowed = p;
        bowed.bow = 1.0;
        let mut bow = bank(8, 1);
        bow.note_on(&ctx(60), &bowed);
        let (left, right) = render!(bow, bowed, ModFrame::default(), 8192);
        assert!(peak(&left) > 1e-4, "bow excitation must be audible");
        assert!(peak(&right) > 1e-4);

        // A zero send injects nothing.
        let mut zero = bank(8, 1);
        zero.note_on(&ctx(60), &p);
        zero.excite(1.0, 0.0);
        let (left, _) = render!(zero, p, ModFrame::default(), 512);
        assert!(peak(&left) == 0.0);
    }

    #[test]
    fn cr_excitation_multiple_sources() {
        // The voice pushes DF and PT sends for the same frame.
        let p = params(0, 0.0, 3.0);
        let mut single = bank(8, 1);
        single.note_on(&ctx(60), &p);
        single.excite(0.5, 1.0);
        let (a, _) = render!(single, p, ModFrame::default(), 512);

        let mut dual = bank(8, 1);
        dual.note_on(&ctx(60), &p);
        dual.excite(0.5, 1.0);
        dual.excite(0.0, 1.0);
        let (b, _) = render!(dual, p, ModFrame::default(), 512);

        let diff: f32 = a
            .iter()
            .zip(b.iter())
            .fold(0.0, |acc, (&x, &y)| acc.max((x - y).abs()));
        assert!(
            diff < 1e-6,
            "an empty second send must not alter the signal"
        );
    }

    #[test]
    fn cr_note_off_tail() {
        let p = params(1, 0.5, 2.0);
        let mut cr = bank(16, 2);
        cr.note_on(&ctx(48), &p);
        cr.excite(1.0, 1.0);
        let (early, _) = render!(cr, p, ModFrame::default(), 4096);
        assert!(cr.tail_active());
        cr.note_off();
        let (tail, _) = render!(cr, p, ModFrame::default(), 4096);
        assert!(peak(&tail) > 0.0, "note-off must not cut the modal tail");
        assert!(rms(&tail) < rms(&early), "tail must decay after note-off");
        assert!(!cr_tail_after_silence(&mut cr, &p));
    }

    fn cr_tail_after_silence(cr: &mut CinematicResonance, p: &CrParams) -> bool {
        let _ = render!(*cr, p, ModFrame::default(), (SR as usize) * 2);
        cr.tail_active()
    }

    #[test]
    fn cr_pitch_modulation() {
        let p = params(0, 0.0, 3.0);
        let mut base = bank(4, 1);
        base.note_on(&ctx(60), &p);
        base.excite(1.0, 1.0);
        let _ = render!(base, p, ModFrame::default(), 32);

        let mods = ModFrame {
            pitch_semitones: 12.0,
            ..ModFrame::default()
        };
        let mut octave = bank(4, 1);
        octave.note_on(&ctx(60), &p);
        octave.excite(1.0, 1.0);
        let _ = render!(octave, p, mods, 32);

        let ratio = octave.coeffs[0].freq / base.coeffs[0].freq;
        assert!((ratio - 2.0).abs() / 2.0 < 0.01, "mods.pitch ratio {ratio}");
    }

    #[test]
    fn cr_stability_max_decay_feedback() {
        let mut p = params(1, 1.0, 20.0);
        p.resonance = 1.0;
        p.key_track = 1.0;

        let mut cr = bank(16, 2);
        cr.note_on(&ctx(36), &p);
        cr.excite(1.0, 1.0);
        let total = (SR as usize) * 10;
        let (left, right) = render!(cr, p, ModFrame::default(), total);

        assert!(left.iter().chain(right.iter()).all(|s| s.is_finite()));
        assert!(peak(&left) <= 8.0 + 1e-4 && peak(&right) <= 8.0 + 1e-4);
        assert_eq!(cr.nan_events(), 0);

        // No unbounded growth: the last second is quieter than the first.
        let edge = SR as usize;
        let first = rms(&left[..edge]);
        let last = rms(&left[total - edge..]);
        assert!(last <= first * 1.05, "bank grew: {first} -> {last}");

        // A minimum-Q run must be finite too.
        let mut min_q = params(0, 0.0, 20.0);
        min_q.damping = 1.0;
        min_q.resonance = 1.0;
        let mut low = bank(16, 2);
        low.note_on(&ctx(36), &min_q);
        low.excite(1.0, 1.0);
        let (left, _) = render!(low, min_q, ModFrame::default(), (SR as usize) * 2);
        assert!(left.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn cr_extreme_input_finite() {
        let mut p = params(0, 0.5, 20.0);
        p.resonance = 1.0;
        let mut cr = bank(16, 2);
        cr.note_on(&ctx(36), &p);

        let block = 64;
        let mut seed = 0xDEAD_BEEF_u32;
        for step in 0..((SR as usize) / block) {
            for frame in 0..block {
                let sign = if (step + frame) % 2 == 0 { 1.0 } else { -1.0 };
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let noise = (seed >> 8) as f32 / 8_388_608.0 - 1.0;
                cr.excite(sign * 10.0 + noise, 1.0);
            }
            let mut left = [0.0_f32; 64];
            let mut right = [0.0_f32; 64];
            cr.render_add_stereo(&mut left, &mut right, block, &ModFrame::default(), &p);
            assert!(left.iter().chain(right.iter()).all(|s| s.is_finite()));
            assert!(peak(&left) <= 8.0 + 1e-4 && peak(&right) <= 8.0 + 1e-4);
        }
        assert_eq!(cr.nan_events(), 0);
    }

    #[test]
    fn cr_nan_guard_and_recovery() {
        let p = params(0, 0.0, 3.0);
        let mut cr = bank(8, 1);
        cr.note_on(&ctx(60), &p);
        cr.excite(f32::NAN, 1.0);
        let (left, right) = render!(cr, p, ModFrame::default(), 256);
        assert!(left.iter().chain(right.iter()).all(|s| s.is_finite()));
        assert_eq!(cr.nan_events(), 1);
        assert!(!cr.tail_active());

        // The bank must recover on the next note.
        cr.note_on(&ctx(60), &p);
        cr.excite(1000.0, 1.0);
        let (left, _) = render!(cr, p, ModFrame::default(), 2048);
        assert!(peak(&left) > 1e-3);
    }

    #[test]
    fn cr_denormals_flushed() {
        let p = params(0, 0.0, 0.2);
        let mut cr = bank(4, 1);
        cr.note_on(&ctx(36), &p);
        cr.excite(1e-30, 1.0);
        let (left, right) = render!(cr, p, ModFrame::default(), 4096);
        for &sample in left.iter().chain(right.iter()) {
            assert!(sample.is_finite());
            assert!(
                sample == 0.0 || sample.abs() >= 1e-20,
                "denormal escaped: {sample}"
            );
        }
    }

    #[test]
    fn cr_reset_clears_state() {
        let p = params(0, 0.0, 3.0);
        let mut cr = bank(8, 1);
        cr.note_on(&ctx(60), &p);
        cr.excite(1.0, 1.0);
        let (left, _) = render!(cr, p, ModFrame::default(), 512);
        assert!(peak(&left) > 0.0);
        cr.reset();
        assert!(!cr.tail_active());
        let (left, right) = render!(cr, p, ModFrame::default(), 512);
        assert!(peak(&left) == 0.0 && peak(&right) == 0.0);
    }

    #[test]
    fn cr_deterministic_bow() {
        let mut p = params(0, 0.0, 3.0);
        p.bow = 1.0;
        let mut a = bank(8, 1);
        a.note_on(&ctx(60), &p);
        let (la, _) = render!(a, p, ModFrame::default(), 2048);

        let mut b = bank(8, 1);
        b.note_on(&ctx(60), &p);
        let (lb, _) = render!(b, p, ModFrame::default(), 2048);

        assert_eq!(la, lb, "same seed and note must be bit-exact");
    }

    #[test]
    fn cr_cpu_budget() {
        let p = params(2, 0.5, 8.0);
        let mut cr = bank(8, 1);
        cr.note_on(&ctx(48), &p);
        cr.excite(1.0, 1.0);

        let frames = SR as usize; // one second of audio
        let start = std::time::Instant::now();
        let (left, right) = render!(cr, p, ModFrame::default(), frames);
        let elapsed = start.elapsed().as_secs_f64();
        assert!(peak(&left) > 0.0 && peak(&right) > 0.0);
        // Very generous bound: 8 modes must beat real time by a wide margin.
        assert!(elapsed < 1.0, "1 s of 8-mode CR took {elapsed:.3} s");
    }

    #[test]
    fn cr_mode_limit_matches_table_length() {
        // Sanity check that every table is complete and monotonic.
        for table in &MATERIAL_RATIOS {
            assert_eq!(table.len(), MAX_MODES);
            assert_eq!(table[0], 1.0);
            for pair in table.windows(2) {
                assert!(pair[1] > pair[0], "material table must increase");
            }
        }
    }

    #[test]
    fn cr_tail_threshold() {
        // A short decay must fall below -90 dBFS and report the tail inactive.
        let p = params(0, 0.0, 0.05);
        let mut cr = bank(4, 1);
        cr.note_on(&ctx(36), &p);
        cr.excite(1.0, 1.0);
        let _ = render!(cr, p, ModFrame::default(), 4096);
        assert!(cr.tail_active());
        let _ = render!(cr, p, ModFrame::default(), SR as usize);
        assert!(!cr.tail_active());
    }
}
