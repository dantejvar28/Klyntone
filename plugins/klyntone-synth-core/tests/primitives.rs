//! Integration tests for the shared synth primitives.

use klyntone_synth_core::{
    Adsr, Decimator, Drift, EnvSettings, Noise, OnePole, PolyBlepOsc, SvfMode, TptSvf, Waveform,
    XorShift32, flush_denormal, midi_note_to_hz,
};

fn rising_crossings(samples: &[f32], level: f32) -> usize {
    samples
        .windows(2)
        .filter(|window| window[0] < level && window[1] >= level)
        .count()
}

#[test]
fn polyblep_is_bounded_and_has_correct_pitch() {
    let sample_rate = 48_000.0;
    for note in [36.0_f32, 57.0, 69.0, 81.0] {
        let frequency = midi_note_to_hz(note, 440.0);
        let mut osc = PolyBlepOsc::new(sample_rate);
        let seconds = 2.0_f32;
        let frames = (sample_rate * seconds) as usize;
        let mut samples = Vec::with_capacity(frames);
        let mut peak = 0.0_f32;

        for _ in 0..frames {
            let value = osc.next(frequency, Waveform::Saw, 0.5);
            assert!(value.is_finite());
            peak = peak.max(value.abs());
            samples.push(value);
        }

        assert!(peak <= 1.2, "saw peak {peak} at note {note}");
        let measured = rising_crossings(&samples, 0.5) as f32 / seconds;
        let error = (measured - frequency).abs() / frequency;
        assert!(
            error < 0.02,
            "note {note}: expected {frequency:.1} Hz, measured {measured:.1} Hz"
        );
    }
}

#[test]
fn every_waveform_is_bounded() {
    let sample_rate = 48_000.0;
    for waveform in Waveform::ALL {
        let mut osc = PolyBlepOsc::new(sample_rate);
        let mut peak = 0.0_f32;
        for _ in 0..48_000 {
            let value = osc.next(220.0, waveform, 0.25);
            assert!(
                value.is_finite(),
                "{waveform:?} produced a non-finite value"
            );
            peak = peak.max(value.abs());
        }
        assert!(peak <= 1.25, "{waveform:?} peak {peak}");
        assert!(peak > 0.5, "{waveform:?} is unexpectedly quiet ({peak})");
    }
}

#[test]
fn tpt_svf_is_stable_at_high_q() {
    let sample_rate = 48_000.0;
    let mut filter = TptSvf::default();
    let mut peak = 0.0_f32;
    for index in 0..96_000 {
        let input = if index % 2 == 0 { 1.0 } else { -1.0 };
        let output = filter.process(input, 440.0, 80.0, sample_rate, SvfMode::LowPass);
        assert!(output.is_finite());
        peak = peak.max(output.abs());
    }
    assert!(peak < 100.0, "high-Q SVF peak {peak}");
}

#[test]
fn one_pole_approaches_target() {
    let mut smoother = OnePole::new(0.1, 0.0);
    for _ in 0..500 {
        smoother.process(1.0);
    }
    assert!((smoother.value() - 1.0).abs() < 1e-4);
}

#[test]
fn adsr_reaches_zero_after_release() {
    let sample_rate = 48_000.0;
    let settings = EnvSettings {
        attack_ms: 1.0,
        decay_ms: 5.0,
        sustain: 0.6,
        release_ms: 20.0,
    };
    let mut env = Adsr::new(settings, sample_rate);
    env.note_on();
    for _ in 0..(0.05 * sample_rate) as usize {
        env.process();
    }
    assert!(!env.is_idle());
    env.note_off();
    for _ in 0..(0.03 * sample_rate) as usize {
        env.process();
    }
    assert!(env.value() == 0.0, "envelope value {}", env.value());
    assert!(env.is_idle());
}

#[test]
fn decimator_reports_fifty_samples_of_latency() {
    let mut decimator = Decimator::new();
    assert_eq!(decimator.latency_samples(), 0);
    decimator.prepare(48_000.0);
    assert_eq!(decimator.latency_samples(), 0);

    decimator.set_factor(2);
    assert_eq!(decimator.factor(), 2);
    assert_eq!(decimator.latency_samples(), 50);

    decimator.set_factor(4);
    assert_eq!(decimator.factor(), 4);
    assert_eq!(decimator.latency_samples(), 50);
}

#[test]
fn decimator_passes_dc_with_unity_gain() {
    let mut decimator = Decimator::new();
    decimator.prepare(48_000.0);
    decimator.set_factor(2);
    for _ in 0..2_000 {
        decimator.push(0.5);
    }
    let output = decimator.output();
    assert!((output - 0.5).abs() < 0.02, "decimated DC {output}");
}

#[test]
fn xorshift_is_deterministic_and_never_zero() {
    let mut first = XorShift32::new(42);
    let mut second = XorShift32::new(42);
    let mut zero_seed = XorShift32::new(0);
    for _ in 0..10_000 {
        assert_eq!(first.next_u32(), second.next_u32());
        assert_ne!(zero_seed.next_u32(), 0);
    }
    assert_ne!(first.state(), 0);
}

#[test]
fn noise_stays_bounded() {
    let mut noise = Noise::new(7);
    for index in 0..100_000 {
        let value = noise.next(index % 2 == 0);
        assert!(value.is_finite());
        assert!(value.abs() <= 4.0, "noise value {value}");
    }
}

#[test]
fn drift_is_deterministic_and_bounded() {
    let mut first = Drift::new(9);
    let mut second = Drift::new(9);
    for _ in 0..10_000 {
        let a = first.next(7.0);
        let b = second.next(7.0);
        assert!((a - b).abs() < f32::EPSILON);
        assert!(a.abs() <= 7.0);
    }
}

#[test]
fn flush_denormal_zeroes_tiny_values_only() {
    assert_eq!(flush_denormal(1e-30), 0.0);
    assert_eq!(flush_denormal(-1e-30), 0.0);
    assert_eq!(flush_denormal(1e-19), 1e-19);
    assert!(flush_denormal(f32::NAN).is_nan());
}

#[test]
fn midi_tuning_reference_is_honored() {
    assert!((midi_note_to_hz(69.0, 440.0) - 440.0).abs() < 1e-3);
    assert!((midi_note_to_hz(81.0, 440.0) - 880.0).abs() < 1e-3);
    assert!((midi_note_to_hz(69.0, 432.0) - 432.0).abs() < 1e-3);
    assert_eq!(midi_note_to_hz(69.0, 0.0), 0.0);
}
