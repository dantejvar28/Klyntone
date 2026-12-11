//! Layer B polyphonic DSP percussion voices and per-pad shaping chain.
//!
//! Up to [`MAX_DSP_VOICES`] (64) voices synthesize distinct cinematic percussion
//! layers per pad (`SUB BOOM`, `TAIKO ENS`, `GRAN CASSA`, `WAR TOMS`,
//! `ANVIL HIT`, `STEEL SLAM`, `CYM SWELL`, `RISER HIT`) using
//! `klyntone_synth_core` primitives. Each pad then runs through a dedicated
//! [`PadBusShaper`] (`PUNCH`, `DRIVE`, `SMASH`, `WIDTH`).

use klyntone_synth_core::{
    Adsr, EnvSettings, Noise, PolyBlepOsc, SvfMode, TptSvf, Waveform, flush_denormal,
};

use crate::params::{NUM_PADS, PadParamValues};

/// Maximum polyphonic DSP voices in Layer B.
pub const MAX_DSP_VOICES: usize = 64;

/// Maximum polyphonic Apotheosis Layer B voices (`kit_ensemble > 0.05`).
pub const MAX_APOTHEOSIS_VOICES: usize = 16;

#[derive(Clone, Copy, Debug)]
struct VoiceRecipe {
    start_hz: f32,
    end_hz: f32,
    pitch_ms: f32,
    attack_ms: f32,
    decay_ms: f32,
    release_ms: f32,
    noise_ms: f32,
    noise_cutoff_hz: f32,
    noise_q: f32,
    noise_level: f32,
    osc_level: f32,
    pan: f32,
}

const RECIPES: [VoiceRecipe; NUM_PADS] = [
    // 0: SUB BOOM (95 Hz -> 38 Hz sine/tri drop + filtered air burst)
    VoiceRecipe {
        start_hz: 95.0,
        end_hz: 38.0,
        pitch_ms: 95.0,
        attack_ms: 2.0,
        decay_ms: 1350.0,
        release_ms: 260.0,
        noise_ms: 140.0,
        noise_cutoff_hz: 240.0,
        noise_q: 0.9,
        noise_level: 0.28,
        osc_level: 0.92,
        pan: -0.04,
    },
    // 1: TAIKO ENS (44 Hz fundamental + detuned ensemble + stick snap)
    VoiceRecipe {
        start_hz: 112.0,
        end_hz: 44.0,
        pitch_ms: 58.0,
        attack_ms: 1.5,
        decay_ms: 820.0,
        release_ms: 220.0,
        noise_ms: 65.0,
        noise_cutoff_hz: 340.0,
        noise_q: 1.4,
        noise_level: 0.34,
        osc_level: 0.88,
        pan: -0.14,
    },
    // 2: GRAN CASSA (48 Hz symphonic bass drum + wool beater thump)
    VoiceRecipe {
        start_hz: 98.0,
        end_hz: 48.0,
        pitch_ms: 68.0,
        attack_ms: 2.5,
        decay_ms: 1050.0,
        release_ms: 260.0,
        noise_ms: 85.0,
        noise_cutoff_hz: 190.0,
        noise_q: 0.85,
        noise_level: 0.32,
        osc_level: 0.90,
        pan: 0.08,
    },
    // 3: WAR TOMS (68 Hz tom pitch drop + skin overtone)
    VoiceRecipe {
        start_hz: 148.0,
        end_hz: 68.0,
        pitch_ms: 48.0,
        attack_ms: 1.0,
        decay_ms: 680.0,
        release_ms: 180.0,
        noise_ms: 50.0,
        noise_cutoff_hz: 520.0,
        noise_q: 1.7,
        noise_level: 0.30,
        osc_level: 0.85,
        pan: 0.18,
    },
    // 4: ANVIL HIT (inharmonic metallic modal bank + clang noise)
    VoiceRecipe {
        start_hz: 120.0,
        end_hz: 58.0,
        pitch_ms: 32.0,
        attack_ms: 0.5,
        decay_ms: 920.0,
        release_ms: 240.0,
        noise_ms: 90.0,
        noise_cutoff_hz: 2400.0,
        noise_q: 2.4,
        noise_level: 0.38,
        osc_level: 0.82,
        pan: -0.22,
    },
    // 5: STEEL SLAM (low body + plate modes + BP industrial clang)
    VoiceRecipe {
        start_hz: 132.0,
        end_hz: 52.0,
        pitch_ms: 42.0,
        attack_ms: 0.5,
        decay_ms: 880.0,
        release_ms: 230.0,
        noise_ms: 170.0,
        noise_cutoff_hz: 1450.0,
        noise_q: 1.5,
        noise_level: 0.45,
        osc_level: 0.80,
        pan: 0.22,
    },
    // 6: CYM SWELL (filtered shimmer noise swell + metallic bell shimmer)
    VoiceRecipe {
        start_hz: 780.0,
        end_hz: 780.0,
        pitch_ms: 200.0,
        attack_ms: 180.0,
        decay_ms: 1150.0,
        release_ms: 350.0,
        noise_ms: 1100.0,
        noise_cutoff_hz: 2200.0,
        noise_q: 1.1,
        noise_level: 0.78,
        osc_level: 0.26,
        pan: -0.26,
    },
    // 7: RISER HIT (upward pitch/filter sweep + low impact hit)
    VoiceRecipe {
        start_hz: 58.0,
        end_hz: 250.0,
        pitch_ms: 360.0,
        attack_ms: 1.5,
        decay_ms: 980.0,
        release_ms: 240.0,
        noise_ms: 420.0,
        noise_cutoff_hz: 600.0,
        noise_q: 1.6,
        noise_level: 0.48,
        osc_level: 0.84,
        pan: 0.24,
    },
];

#[derive(Clone, Copy, Debug)]
struct DspVoice {
    active: bool,
    pad: usize,
    age: u64,
    sample_rate: f32,
    velocity: f32,
    pan: f32,
    decay_scale: f32,
    osc1: PolyBlepOsc,
    osc2: PolyBlepOsc,
    osc3: PolyBlepOsc,
    osc4: PolyBlepOsc,
    noise_l: Noise,
    noise_r: Noise,
    filter_l: TptSvf,
    filter_r: TptSvf,
    amp_env: Adsr,
    pitch_env: Adsr,
    noise_env: Adsr,
}

impl DspVoice {
    fn new(sample_rate: f32, seed_offset: u32) -> Self {
        Self {
            active: false,
            pad: 0,
            age: 0,
            sample_rate,
            velocity: 0.0,
            pan: 0.0,
            decay_scale: 1.0,
            osc1: PolyBlepOsc::new(sample_rate),
            osc2: PolyBlepOsc::new(sample_rate),
            osc3: PolyBlepOsc::new(sample_rate),
            osc4: PolyBlepOsc::new(sample_rate),
            noise_l: Noise::new(0x1357_9BDFu32.wrapping_add(seed_offset * 97)),
            noise_r: Noise::new(0x2468_ACE1u32.wrapping_add(seed_offset * 131)),
            filter_l: TptSvf::default(),
            filter_r: TptSvf::default(),
            amp_env: Adsr::new(EnvSettings::default(), sample_rate),
            pitch_env: Adsr::new(EnvSettings::default(), sample_rate),
            noise_env: Adsr::new(EnvSettings::default(), sample_rate),
        }
    }

    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.osc1.prepare(sample_rate);
        self.osc2.prepare(sample_rate);
        self.osc3.prepare(sample_rate);
        self.osc4.prepare(sample_rate);
        self.amp_env.set_sample_rate(sample_rate);
        self.pitch_env.set_sample_rate(sample_rate);
        self.noise_env.set_sample_rate(sample_rate);
    }

    fn reset(&mut self) {
        self.active = false;
        self.amp_env.reset();
        self.pitch_env.reset();
        self.noise_env.reset();
        self.filter_l.reset();
        self.filter_r.reset();
    }

    fn trigger(&mut self, pad: usize, velocity: f32, decay_scale: f32, age: u64) {
        let pad = pad.min(NUM_PADS - 1);
        let recipe = RECIPES[pad];
        let decay_scale = decay_scale.clamp(0.15, 2.0);

        self.active = true;
        self.pad = pad;
        self.age = age;
        self.velocity = velocity.clamp(0.0, 1.0);
        self.decay_scale = decay_scale;
        // Alternate slight pan per trigger for stereo richness.
        let jitter = if age.is_multiple_of(2) { 0.05 } else { -0.05 };
        self.pan = (recipe.pan + jitter).clamp(-0.6, 0.6);

        self.osc1.reset(0.0);
        self.osc2.reset(0.05);
        self.osc3.reset(0.11);
        self.osc4.reset(0.19);
        self.noise_l
            .reset((age as u32).wrapping_mul(7919).wrapping_add(17));
        self.noise_r
            .reset((age as u32).wrapping_mul(6271).wrapping_add(53));
        self.filter_l.reset();
        self.filter_r.reset();

        self.amp_env.reset();
        self.amp_env.set_settings(EnvSettings {
            attack_ms: recipe.attack_ms,
            decay_ms: recipe.decay_ms * decay_scale,
            sustain: 0.0,
            release_ms: recipe.release_ms * decay_scale,
        });
        self.amp_env.note_on();

        self.pitch_env.reset();
        self.pitch_env.set_settings(EnvSettings {
            attack_ms: 0.0,
            decay_ms: recipe.pitch_ms,
            sustain: 0.0,
            release_ms: 40.0,
        });
        self.pitch_env.note_on();

        self.noise_env.reset();
        self.noise_env.set_settings(EnvSettings {
            attack_ms: if pad == 6 { recipe.attack_ms } else { 0.5 },
            decay_ms: recipe.noise_ms * decay_scale.min(1.5),
            sustain: 0.0,
            release_ms: 80.0 * decay_scale,
        });
        self.noise_env.note_on();
    }

    fn update_decay_scale(&mut self, decay_scale: f32) {
        let clamped = decay_scale.clamp(0.15, 2.0);
        if (clamped - self.decay_scale).abs() > 1e-3 {
            self.decay_scale = clamped;
            let recipe = RECIPES[self.pad];
            self.amp_env.set_settings(EnvSettings {
                attack_ms: recipe.attack_ms,
                decay_ms: recipe.decay_ms * clamped,
                sustain: 0.0,
                release_ms: recipe.release_ms * clamped,
            });
        }
    }

    fn release(&mut self) {
        if self.active {
            // Percussion hits let their natural decay breathe unless choked,
            // while long swells release cleanly.
            if self.pad == 6 || self.pad == 7 {
                self.amp_env.note_off();
                self.noise_env.note_off();
            }
        }
    }

    #[inline]
    fn process_sample(&mut self, decay_scale: f32, pitch_ratio: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }

        self.update_decay_scale(decay_scale);
        let amp = self.amp_env.process();
        if !self.amp_env.is_active() {
            self.active = false;
            return (0.0, 0.0);
        }

        let p_env = self.pitch_env.process();
        let n_env = self.noise_env.process();
        let recipe = RECIPES[self.pad];
        let pr = pitch_ratio.clamp(0.45, 2.25);

        let (osc_l, osc_r) = match self.pad {
            // 0: SUB BOOM
            0 => {
                let hz = (recipe.end_hz + (recipe.start_hz - recipe.end_hz) * (p_env * p_env)) * pr;
                let s1 = self.osc1.next(hz, Waveform::Sine, 0.5);
                let s2 = self.osc2.next(hz, Waveform::Triangle, 0.5) * 0.26;
                let mono = s1 + s2;
                (mono, mono)
            }
            // 1: TAIKO ENS
            1 => {
                let hz = (recipe.end_hz + (recipe.start_hz - recipe.end_hz) * (p_env * p_env)) * pr;
                let s1 = self.osc1.next(hz, Waveform::Sine, 0.5);
                let s2 = self.osc2.next(hz * 1.014, Waveform::Triangle, 0.5) * 0.35;
                let s3 = self.osc3.next(hz * 1.498, Waveform::Sine, 0.5) * 0.22 * p_env;
                (s1 + s2 * 0.8 + s3, s1 + s2 * 1.1 - s3 * 0.4)
            }
            // 2: GRAN CASSA
            2 => {
                let hz = (recipe.end_hz + (recipe.start_hz - recipe.end_hz) * (p_env * p_env)) * pr;
                let s1 = self.osc1.next(hz, Waveform::Sine, 0.5);
                let s2 = self.osc2.next(hz * 2.02, Waveform::Sine, 0.5) * 0.28 * p_env;
                let mono = s1 + s2;
                (mono, mono)
            }
            // 3: WAR TOMS
            3 => {
                let hz = (recipe.end_hz + (recipe.start_hz - recipe.end_hz) * (p_env * p_env)) * pr;
                let s1 = self.osc1.next(hz, Waveform::Sine, 0.5);
                let s2 = self.osc2.next(hz * 1.008, Waveform::Triangle, 0.5) * 0.34;
                let s3 = self.osc3.next(hz * 2.15, Waveform::Sine, 0.5) * 0.20 * p_env;
                (s1 + s2 + s3 * 0.5, s1 + s2 * 0.9 - s3 * 0.3)
            }
            // 4: ANVIL HIT (inharmonic metallic modal bank + low impact weight)
            4 => {
                let low_hz =
                    (recipe.end_hz + (recipe.start_hz - recipe.end_hz) * (p_env * p_env)) * pr;
                let m1 = self.osc1.next(310.0 * pr, Waveform::Sine, 0.5) * 0.46;
                let m2 = self.osc2.next(854.0 * pr, Waveform::Sine, 0.5) * 0.32;
                let m3 = self.osc3.next(1274.0 * pr, Waveform::Triangle, 0.5) * 0.22;
                let sub = self.osc4.next(low_hz, Waveform::Sine, 0.5) * 0.48;
                let l = sub + m1 + m2 * 0.8 + m3;
                let r = sub + m1 * 0.9 + m2 + m3 * 0.7;
                (l, r)
            }
            // 5: STEEL SLAM (low slam + industrial plate modes)
            5 => {
                let low_hz =
                    (recipe.end_hz + (recipe.start_hz - recipe.end_hz) * (p_env * p_env)) * pr;
                let sub = self.osc1.next(low_hz, Waveform::Triangle, 0.5) * 0.62;
                let p1 = self.osc2.next(218.0 * pr, Waveform::Sine, 0.5) * 0.34;
                let p2 = self.osc3.next(347.0 * pr, Waveform::Triangle, 0.5) * 0.24;
                let p3 = self.osc4.next(589.0 * pr, Waveform::Sine, 0.5) * 0.18;
                (sub + p1 + p2, sub + p1 * 0.85 + p3)
            }
            // 6: CYM SWELL (bell shimmer oscillators)
            6 => {
                let m1 = self.osc1.next(780.0 * pr, Waveform::Sine, 0.5) * 0.42;
                let m2 = self.osc2.next(1190.0 * pr, Waveform::Sine, 0.5) * 0.34;
                let m3 = self.osc3.next(1840.0 * pr, Waveform::Triangle, 0.5) * 0.24;
                (m1 + m2, m1 * 0.85 + m3)
            }
            // 7: RISER HIT (initial impact + upward sweep)
            _ => {
                let sweep = 1.0 - p_env;
                let rise_hz =
                    (recipe.start_hz + (recipe.end_hz - recipe.start_hz) * (sweep * sweep)) * pr;
                let impact_hz = (40.0 + 48.0 * (p_env * p_env)) * pr;
                let riser =
                    self.osc1.next(rise_hz, Waveform::Saw, 0.5) * 0.40 * (0.35 + 0.65 * sweep);
                let impact = self.osc2.next(impact_hz, Waveform::Sine, 0.5) * 0.72 * p_env.sqrt();
                let harm = self.osc3.next(rise_hz * 1.5, Waveform::Triangle, 0.5) * 0.22 * sweep;
                (impact + riser + harm, impact + riser * 0.9 - harm * 0.5)
            }
        };

        // Filtered noise burst / swell.
        let noise_cutoff = match self.pad {
            0 => recipe.noise_cutoff_hz * (0.4 + 0.8 * n_env),
            6 => recipe.noise_cutoff_hz + 3800.0 * (1.0 - n_env),
            7 => recipe.noise_cutoff_hz + 4000.0 * (1.0 - p_env),
            _ => recipe.noise_cutoff_hz,
        } * pr;
        let mode = match self.pad {
            0 | 2 => SvfMode::LowPass,
            6 => SvfMode::HighPass,
            _ => SvfMode::BandPass,
        };

        let nl = self.filter_l.process(
            self.noise_l.next_white(),
            noise_cutoff,
            recipe.noise_q,
            self.sample_rate,
            mode,
        ) * n_env
            * recipe.noise_level;
        let nr = self.filter_r.process(
            self.noise_r.next_white(),
            noise_cutoff,
            recipe.noise_q,
            self.sample_rate,
            mode,
        ) * n_env
            * recipe.noise_level;

        let mix_l = osc_l * recipe.osc_level + nl;
        let mix_r = osc_r * recipe.osc_level + nr;

        // Constant-ish stereo pan placement per pad.
        let gain_l = (1.0 - self.pan).clamp(0.2, 1.4);
        let gain_r = (1.0 + self.pan).clamp(0.2, 1.4);

        let vel_gain = 0.25 + 0.75 * self.velocity;
        let env_gain = amp * vel_gain;
        (
            flush_denormal(mix_l * gain_l * env_gain),
            flush_denormal(mix_r * gain_r * env_gain),
        )
    }
}

/// Colossal Layer B augmentation voice triggered when `kit_ensemble > 0.05`:
/// 2-stage cinema sub-earthquake (135->52 Hz punch + 52->28 Hz seismic tail
/// with warm 2nd/3rd harmonics), stereo stage-air explosion burst
/// (7.5 kHz -> 260 Hz), and wide detuned brass/anvil shimmer on hard hits.
#[derive(Clone, Copy, Debug)]
struct ApotheosisVoice {
    active: bool,
    pad: usize,
    age: u64,
    sample_rate: f32,
    velocity: f32,
    hard_shimmer: f32,
    decay_scale: f32,
    elapsed_sec: f32,
    osc_sub1: PolyBlepOsc,
    osc_sub2: PolyBlepOsc,
    osc_shim_l1: PolyBlepOsc,
    osc_shim_l2: PolyBlepOsc,
    osc_shim_r1: PolyBlepOsc,
    osc_shim_r2: PolyBlepOsc,
    noise_l: Noise,
    noise_r: Noise,
    air_filter_l: TptSvf,
    air_filter_r: TptSvf,
    sub_env: Adsr,
    air_env: Adsr,
    shim_env: Adsr,
}

impl ApotheosisVoice {
    fn new(sample_rate: f32, seed_offset: u32) -> Self {
        Self {
            active: false,
            pad: 0,
            age: 0,
            sample_rate,
            velocity: 0.0,
            hard_shimmer: 0.0,
            decay_scale: 1.0,
            elapsed_sec: 0.0,
            osc_sub1: PolyBlepOsc::new(sample_rate),
            osc_sub2: PolyBlepOsc::new(sample_rate),
            osc_shim_l1: PolyBlepOsc::new(sample_rate),
            osc_shim_l2: PolyBlepOsc::new(sample_rate),
            osc_shim_r1: PolyBlepOsc::new(sample_rate),
            osc_shim_r2: PolyBlepOsc::new(sample_rate),
            noise_l: Noise::new(0x9E37_79B9u32.wrapping_add(seed_offset * 193)),
            noise_r: Noise::new(0x85EB_CA6Bu32.wrapping_add(seed_offset * 257)),
            air_filter_l: TptSvf::default(),
            air_filter_r: TptSvf::default(),
            sub_env: Adsr::new(EnvSettings::default(), sample_rate),
            air_env: Adsr::new(EnvSettings::default(), sample_rate),
            shim_env: Adsr::new(EnvSettings::default(), sample_rate),
        }
    }

    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.osc_sub1.prepare(sample_rate);
        self.osc_sub2.prepare(sample_rate);
        self.osc_shim_l1.prepare(sample_rate);
        self.osc_shim_l2.prepare(sample_rate);
        self.osc_shim_r1.prepare(sample_rate);
        self.osc_shim_r2.prepare(sample_rate);
        self.sub_env.set_sample_rate(sample_rate);
        self.air_env.set_sample_rate(sample_rate);
        self.shim_env.set_sample_rate(sample_rate);
    }

    fn reset(&mut self) {
        self.active = false;
        self.elapsed_sec = 0.0;
        self.sub_env.reset();
        self.air_env.reset();
        self.shim_env.reset();
        self.air_filter_l.reset();
        self.air_filter_r.reset();
    }

    fn trigger(
        &mut self,
        pad: usize,
        velocity_norm: f32,
        raw_velocity: u8,
        decay_scale: f32,
        age: u64,
    ) {
        let pad = pad.min(NUM_PADS - 1);
        let decay_scale = decay_scale.clamp(0.15, 2.0);
        let tail_ms = (1650.0 * decay_scale.clamp(0.85, 1.45)).clamp(1400.0, 2400.0);
        let air_ms = (1050.0 * decay_scale.clamp(0.76, 1.43)).clamp(800.0, 1500.0);

        self.active = true;
        self.pad = pad;
        self.age = age;
        self.velocity = velocity_norm.clamp(0.0, 1.0);
        self.hard_shimmer = if raw_velocity > 85 {
            0.55 + 0.45 * ((raw_velocity as f32 - 85.0) / 42.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.decay_scale = decay_scale;
        self.elapsed_sec = 0.0;

        self.osc_sub1.reset(0.0);
        self.osc_sub2.reset(0.0);
        self.osc_shim_l1.reset(0.07);
        self.osc_shim_l2.reset(0.23);
        self.osc_shim_r1.reset(0.13);
        self.osc_shim_r2.reset(0.31);
        self.noise_l
            .reset((age as u32).wrapping_mul(10_472).wrapping_add(31));
        self.noise_r
            .reset((age as u32).wrapping_mul(8_191).wrapping_add(73));
        self.air_filter_l.reset();
        self.air_filter_r.reset();

        self.sub_env.reset();
        self.sub_env.set_settings(EnvSettings {
            attack_ms: 2.0,
            decay_ms: tail_ms,
            sustain: 0.0,
            release_ms: 280.0,
        });
        self.sub_env.note_on();

        self.air_env.reset();
        self.air_env.set_settings(EnvSettings {
            attack_ms: 1.5,
            decay_ms: air_ms,
            sustain: 0.0,
            release_ms: 180.0,
        });
        self.air_env.note_on();

        self.shim_env.reset();
        if self.hard_shimmer > 0.0 {
            self.shim_env.set_settings(EnvSettings {
                attack_ms: 6.0,
                decay_ms: (680.0 * decay_scale.clamp(0.5, 1.6)).clamp(340.0, 1100.0),
                sustain: 0.0,
                release_ms: 160.0,
            });
            self.shim_env.note_on();
        }
    }

    #[inline]
    fn process_sample(&mut self, pitch_ratio: f32, kit_ensemble: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        if kit_ensemble <= 0.001 {
            self.reset();
            return (0.0, 0.0);
        }

        let sub_a = self.sub_env.process();
        let air_a = self.air_env.process();
        let shim_a = if self.hard_shimmer > 0.0 {
            self.shim_env.process()
        } else {
            0.0
        };

        if !self.sub_env.is_active()
            && !self.air_env.is_active()
            && (self.hard_shimmer <= 0.0 || !self.shim_env.is_active())
        {
            self.active = false;
            return (0.0, 0.0);
        }

        let pr = pitch_ratio.clamp(0.45, 2.25);

        // 1. 2-Stage Cinema Sub-Earthquake:
        //    Stage 1: 135 Hz -> 52 Hz chest-punch sweep in ~32 ms.
        //    Stage 2: 52 Hz -> 28 Hz seismic tail over 1.4-2.4 s.
        const PUNCH_DUR_SEC: f32 = 0.032;
        let tail_dur_sec = (1.65 * self.decay_scale.clamp(0.85, 1.45)).clamp(1.4, 2.4);
        let sub_base_hz = if self.elapsed_sec < PUNCH_DUR_SEC {
            let u = (self.elapsed_sec / PUNCH_DUR_SEC).clamp(0.0, 1.0);
            let inv = 1.0 - u;
            52.0 + (135.0 - 52.0) * inv * inv
        } else {
            let u = ((self.elapsed_sec - PUNCH_DUR_SEC) / tail_dur_sec).clamp(0.0, 1.0);
            28.0 + (52.0 - 28.0) * (1.0 - u).powf(1.5)
        };
        let sub_pr = (1.0 + (pr - 1.0) * 0.45).clamp(0.68, 1.5);
        let sub_hz = (sub_base_hz * sub_pr).max(24.0);

        let s1 = self.osc_sub1.next(sub_hz, Waveform::Sine, 0.5);
        let s2 = self.osc_sub2.next(sub_hz * 2.0, Waveform::Sine, 0.5);
        // Subtle warm 2nd + 3rd harmonic tanh saturation audible on headphones.
        let sub_warm = (s1 * 1.75 + s2 * 0.34).tanh();

        // 2. Stage-Air Explosion Burst: stereo decorrelated 7.5 kHz -> 260 Hz sweep over 0.8-1.5 s.
        let air_dur_sec = (1.05 * self.decay_scale.clamp(0.76, 1.43)).clamp(0.8, 1.5);
        let air_u = (self.elapsed_sec / air_dur_sec).clamp(0.0, 1.0);
        let air_cutoff = (7_500.0 * (260.0_f32 / 7_500.0).powf(air_u.powf(0.55)))
            .clamp(220.0, self.sample_rate * 0.45);
        let air_l = self.air_filter_l.process(
            self.noise_l.next_white(),
            air_cutoff,
            0.85,
            self.sample_rate,
            SvfMode::LowPass,
        );
        let air_r = self.air_filter_r.process(
            self.noise_r.next_white(),
            air_cutoff,
            0.85,
            self.sample_rate,
            SvfMode::LowPass,
        );

        // 3. Wide Detuned Brass/Anvil Shimmer on hard hits (velocity > 85).
        let (shim_l, shim_r) = if self.hard_shimmer > 0.0 && shim_a > 1e-5 {
            let l1 = self.osc_shim_l1.next(146.8 * pr, Waveform::Saw, 0.5) * 0.50;
            let l2 = self.osc_shim_l2.next(311.1 * pr, Waveform::Triangle, 0.5) * 0.42;
            let r1 = self.osc_shim_r1.next(148.3 * pr, Waveform::Saw, 0.5) * 0.50;
            let r2 = self.osc_shim_r2.next(466.2 * pr, Waveform::Triangle, 0.5) * 0.38;
            let sl = (l1 + l2 * 0.85 + r1 * 0.25).tanh() * self.hard_shimmer;
            let sr = (r1 + r2 * 0.85 + l1 * 0.25).tanh() * self.hard_shimmer;
            (sl, sr)
        } else {
            (0.0, 0.0)
        };

        self.elapsed_sec += 1.0 / self.sample_rate;

        let vel_gain = 0.25 + 0.75 * self.velocity;
        let ens = kit_ensemble.clamp(0.0, 1.0);
        let scale = vel_gain * ens;

        let out_l =
            (sub_warm * sub_a * 0.46 + air_l * air_a * 0.34 + shim_l * shim_a * 0.24) * scale;
        let out_r =
            (sub_warm * sub_a * 0.46 + air_r * air_a * 0.34 + shim_r * shim_a * 0.24) * scale;

        (flush_denormal(out_l), flush_denormal(out_r))
    }
}

/// Fixed 64-voice polyphonic DSP synthesizer pool for Layer B, plus zero-alloc
/// Apotheosis stereo voices for `kit_ensemble > 0.05`.
pub struct DspVoicePool {
    voices: Vec<DspVoice>,
    apotheosis: [ApotheosisVoice; MAX_APOTHEOSIS_VOICES],
    next_age: u64,
    sample_rate: f32,
}

impl DspVoicePool {
    /// Allocates the 64-voice pool at the given sample rate.
    pub fn new(sample_rate: f32) -> Self {
        let sr = sanitize_rate(sample_rate);
        let voices = (0..MAX_DSP_VOICES)
            .map(|i| DspVoice::new(sr, i as u32))
            .collect();
        let apotheosis = std::array::from_fn(|i| ApotheosisVoice::new(sr, i as u32));
        Self {
            voices,
            apotheosis,
            next_age: 1,
            sample_rate: sr,
        }
    }

    /// Updates sample rate on all voices.
    pub fn prepare(&mut self, sample_rate: f32) {
        let sr = sanitize_rate(sample_rate);
        self.sample_rate = sr;
        for v in &mut self.voices {
            v.prepare(sr);
        }
        for av in &mut self.apotheosis {
            av.prepare(sr);
        }
    }

    /// Stops and resets all active voices.
    pub fn clear(&mut self) {
        for v in &mut self.voices {
            v.reset();
        }
        for av in &mut self.apotheosis {
            av.reset();
        }
    }

    /// Triggers a new voice for `pad` (`0..8`), stealing the oldest voice if full.
    /// When `kit_ensemble > 0.05`, also triggers an Apotheosis stereo voice.
    pub fn note_on(
        &mut self,
        pad: usize,
        velocity_norm: f32,
        raw_velocity: u8,
        decay_scale: f32,
        kit_ensemble: f32,
    ) {
        let age = self.next_age;
        self.next_age = self.next_age.wrapping_add(1);

        let slot_idx = self
            .voices
            .iter()
            .position(|v| !v.active)
            .unwrap_or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, v)| v.age)
                    .map(|(i, _)| i)
                    .unwrap_or(0)
            });

        self.voices[slot_idx].trigger(pad, velocity_norm, decay_scale, age);

        if kit_ensemble > 0.05 {
            let apoth_slot = self
                .apotheosis
                .iter()
                .position(|v| !v.active)
                .unwrap_or_else(|| {
                    self.apotheosis
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, v)| v.age)
                        .map(|(i, _)| i)
                        .unwrap_or(0)
                });
            self.apotheosis[apoth_slot].trigger(pad, velocity_norm, raw_velocity, decay_scale, age);
        }
    }

    /// Releases voices belonging to `pad`.
    pub fn note_off(&mut self, pad: usize) {
        for v in &mut self.voices {
            if v.active && v.pad == pad {
                v.release();
            }
        }
    }

    /// Number of currently sounding DSP voices.
    pub fn active_voices(&self) -> u32 {
        let base = self.voices.iter().filter(|v| v.active).count() as u32;
        let apoth = self.apotheosis.iter().filter(|v| v.active).count() as u32;
        base + apoth
    }

    /// Advances all active voices by one sample and accumulates into per-pad
    /// stereo buffers (`out_*` for primary Layer B, `apoth_*` for Apotheosis).
    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub fn render_sample(
        &mut self,
        pad_params: &[PadParamValues; NUM_PADS],
        kit_tune_st: f32,
        kit_ensemble: f32,
        out_l: &mut [f32; NUM_PADS],
        out_r: &mut [f32; NUM_PADS],
        apoth_l: &mut [f32; NUM_PADS],
        apoth_r: &mut [f32; NUM_PADS],
    ) {
        out_l.fill(0.0);
        out_r.fill(0.0);
        apoth_l.fill(0.0);
        apoth_r.fill(0.0);
        let pitch_ratio = 2.0_f32.powf(kit_tune_st.clamp(-12.0, 12.0) / 12.0);
        for v in &mut self.voices {
            if v.active {
                let pad = v.pad;
                let (l, r) = v.process_sample(pad_params[pad].decay, pitch_ratio);
                out_l[pad] += l;
                out_r[pad] += r;
            }
        }
        if kit_ensemble > 0.001 {
            for av in &mut self.apotheosis {
                if av.active {
                    let pad = av.pad;
                    let (l, r) = av.process_sample(pitch_ratio, kit_ensemble);
                    apoth_l[pad] += l;
                    apoth_r[pad] += r;
                }
            }
        }
    }
}

/// Per-pad DSP shaping chain: `PUNCH` transient shaper, `DRIVE` asymmetric
/// saturator + tone filter, `SMASH` parallel compressor, and `WIDTH` M/S matrix.
#[derive(Clone, Copy, Debug)]
pub struct PadBusShaper {
    fast_env: f32,
    slow_env: f32,
    smash_env: f32,
    fast_atk: f32,
    fast_rel: f32,
    slow_atk: f32,
    slow_rel: f32,
    smash_atk: f32,
    smash_rel: f32,
    tone_l: TptSvf,
    tone_r: TptSvf,
}

impl PadBusShaper {
    pub fn new(sample_rate: f32) -> Self {
        let mut s = Self {
            fast_env: 0.0,
            slow_env: 0.0,
            smash_env: 0.0,
            fast_atk: 0.0,
            fast_rel: 0.0,
            slow_atk: 0.0,
            slow_rel: 0.0,
            smash_atk: 0.0,
            smash_rel: 0.0,
            tone_l: TptSvf::default(),
            tone_r: TptSvf::default(),
        };
        s.prepare(sample_rate);
        s
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        let sr = sanitize_rate(sample_rate);
        self.fast_atk = coeff_ms(1.0, sr);
        self.fast_rel = coeff_ms(24.0, sr);
        self.slow_atk = coeff_ms(22.0, sr);
        self.slow_rel = coeff_ms(140.0, sr);
        self.smash_atk = coeff_ms(1.5, sr);
        self.smash_rel = coeff_ms(65.0, sr);
    }

    pub fn clear(&mut self) {
        self.fast_env = 0.0;
        self.slow_env = 0.0;
        self.smash_env = 0.0;
        self.tone_l.reset();
        self.tone_r.reset();
    }

    #[inline]
    pub fn process(
        &mut self,
        mut l: f32,
        mut r: f32,
        params: &PadParamValues,
        sample_rate: f32,
    ) -> (f32, f32) {
        // 1. PUNCH transient shaper (fast vs slow envelope detector).
        let level = 0.5 * (l.abs() + r.abs());
        let f_coef = if level > self.fast_env {
            self.fast_atk
        } else {
            self.fast_rel
        };
        let s_coef = if level > self.slow_env {
            self.slow_atk
        } else {
            self.slow_rel
        };
        self.fast_env = flush_denormal(self.fast_env + f_coef * (level - self.fast_env));
        self.slow_env = flush_denormal(self.slow_env + s_coef * (level - self.slow_env));

        let punch = params.punch.clamp(-1.0, 1.0);
        if punch.abs() > 1e-4 {
            let transient = (self.fast_env - self.slow_env).max(0.0);
            let punch_gain = if punch >= 0.0 {
                1.0 + punch * (transient * 10.0).min(2.2)
            } else {
                (1.0 + punch * (transient * 8.0).min(0.85)).max(0.15)
            };
            l *= punch_gain;
            r *= punch_gain;
        }

        // 2. DRIVE fierce asymmetric saturator + odd-harmonic grit + presence shelf.
        let drive = params.drive.clamp(0.0, 1.0);
        if drive > 1e-4 {
            let pre = 1.0 + drive * 14.0 + drive * drive * 16.0;
            let bias = drive * 0.26;
            let bias_offset = bias.tanh();
            let fold_amt = drive * drive * 0.34;
            let sat = |x: f32| -> f32 {
                let driven = x * pre;
                let asym = (driven + bias).tanh() - bias_offset;
                let grit = (driven * 0.55).sin() * fold_amt;
                (asym * (1.0 - 0.25 * fold_amt) + grit).tanh() * 0.92
            };
            let wet_l = sat(l);
            let wet_r = sat(r);
            let pres_l = self
                .tone_l
                .process(wet_l, 2_800.0, 0.707, sample_rate, SvfMode::HighPass);
            let pres_r = self
                .tone_r
                .process(wet_r, 2_800.0, 0.707, sample_rate, SvfMode::HighPass);
            let pres_boost = 0.65 * drive + 0.55 * drive * drive;
            let driven_l = wet_l + pres_l * pres_boost;
            let driven_r = wet_r + pres_r * pres_boost;
            let wet_mix = drive.powf(0.75);
            l = l * (1.0 - wet_mix) + driven_l * wet_mix;
            r = r * (1.0 - wet_mix) + driven_r * wet_mix;
        }

        // 3. SMASH heavy parallel room-crushing compressor & makeup punch.
        let smash = params.smash.clamp(0.0, 1.0);
        if smash > 1e-4 {
            let post_lvl = 0.5 * (l.abs() + r.abs());
            let sc = if post_lvl > self.smash_env {
                self.smash_atk
            } else {
                self.smash_rel
            };
            self.smash_env = flush_denormal(self.smash_env + sc * (post_lvl - self.smash_env));

            let comp_gain = (1.0 / (1.0 + self.smash_env * 22.0)).clamp(0.08, 1.0);
            let crushed_l = (l * comp_gain * 7.5).tanh() * 0.88;
            let crushed_r = (r * comp_gain * 7.5).tanh() * 0.88;
            let dry_keep = 1.0 - 0.35 * smash;
            let crush_add = 1.15 * smash;
            l = l * dry_keep + crushed_l * crush_add;
            r = r * dry_keep + crushed_r * crush_add;
        }

        // 4. WIDTH Mid/Side matrix.
        let width = params.width.clamp(0.0, 2.0);
        let mid = 0.5 * (l + r);
        let side = 0.5 * (l - r) * width;
        (flush_denormal(mid + side), flush_denormal(mid - side))
    }
}

#[inline]
fn coeff_ms(time_ms: f32, sample_rate: f32) -> f32 {
    let seconds = (time_ms * 0.001).max(1e-5);
    (1.0 - (-1.0 / (seconds * sample_rate)).exp()).clamp(0.0, 1.0)
}

#[inline]
fn sanitize_rate(sample_rate: f32) -> f32 {
    if sample_rate.is_finite() && sample_rate > 0.0 {
        sample_rate
    } else {
        48_000.0
    }
}
