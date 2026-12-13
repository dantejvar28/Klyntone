//! Integration tests for headless offline project rendering.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use klyntone_audio::{
    OfflineRenderOptions, RenderRange, TrackSelection, WavSampleFormat, render_project_offline,
    render_project_stems, render_project_to_wav,
};
use klyntone_core::{
    Asset, AssetId, AssetKind, Clip, EffectSlot, PluginFormat, PluginSlotId, Project, TrackKind,
};

fn write_sine_wav(path: &std::path::Path, sample_rate: u32, frames: usize, freq_hz: f32, amp: f32) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).expect("create source wav");
    for frame in 0..frames {
        let phase = TAU * freq_hz * frame as f32 / sample_rate as f32;
        writer
            .write_sample(amp * phase.sin())
            .expect("write sample");
    }
    writer.finalize().expect("finalize source wav");
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    (sum_sq / samples.len() as f64).sqrt() as f32
}

#[test]
fn headless_loads_project_and_renders_four_bar_range_and_stems_to_wav() {
    let dir = tempfile::tempdir().expect("create tempdir");
    let sample_rate = 48_000u32;

    // 120 BPM in 4/4 => 24_000 samples/beat => 96_000 samples/bar => 4 bars = 384_000 samples (8 s).
    // Use 240 BPM in 4/4 so 4 bars is 4.0 seconds (192_000 frames): fast to decode and verify.
    let mut project = Project::new("headless-integration", sample_rate);
    project.tempo.bpm = 240.0;
    project.tempo.time_sig_num = 4;
    project.tempo.time_sig_den = 4;

    let samples_per_bar = (project.tempo.samples_per_beat(sample_rate) * 4.0).round() as usize;
    assert_eq!(samples_per_bar, 48_000);
    let four_bars_frames = samples_per_bar * 4;

    // Track 1: 440 Hz tone across bars 0..2, plus a built-in gain insert (-6 dB).
    let wav_a = dir.path().join("tone_a.wav");
    write_sine_wav(&wav_a, sample_rate, samples_per_bar * 2, 440.0, 0.6);
    let asset_a = AssetId::new();
    project.add_asset(Asset {
        id: asset_a,
        path: wav_a,
        kind: AssetKind::Audio,
        name: "tone_a".to_string(),
        sample_rate,
        channels: 1,
        duration_samples: (samples_per_bar * 2) as i64,
        video: None,
    });
    let track_a = project.add_track(TrackKind::Audio, "Lead");
    project
        .add_clip(
            track_a,
            Clip::new(asset_a, "Lead A", 0, (samples_per_bar * 2) as i64),
        )
        .expect("add clip A");
    let mut gain_params = BTreeMap::new();
    gain_params.insert(0, -6.0f32);
    project
        .track_mut(track_a)
        .unwrap()
        .effects
        .push(EffectSlot {
            id: PluginSlotId::new(),
            name: "Gain / Trim".to_string(),
            format: PluginFormat::Builtin,
            path: std::path::PathBuf::new(),
            bypassed: false,
            state_path: None,
            builtin: Some("gain".to_string()),
            params: gain_params,
        });

    // Track 2: 880 Hz tone across bars 2..4.
    let wav_b = dir.path().join("tone_b.wav");
    write_sine_wav(&wav_b, sample_rate, samples_per_bar * 2, 880.0, 0.5);
    let asset_b = AssetId::new();
    project.add_asset(Asset {
        id: asset_b,
        path: wav_b,
        kind: AssetKind::Audio,
        name: "tone_b".to_string(),
        sample_rate,
        channels: 1,
        duration_samples: (samples_per_bar * 2) as i64,
        video: None,
    });
    let track_b = project.add_track(TrackKind::Audio, "Pad");
    project
        .add_clip(
            track_b,
            Clip::new(
                asset_b,
                "Pad B",
                (samples_per_bar * 2) as i64,
                (samples_per_bar * 2) as i64,
            ),
        )
        .expect("add clip B");

    // Save and reload project from disk to exercise full headless deserialization.
    let project_path = dir.path().join("song.klyntone");
    project.save(&project_path).expect("save project");
    let loaded = Project::load(&project_path).expect("load project");

    // Render 4 bars (0..4) directly to a 16-bit PCM WAV file via hound.
    let output_wav = dir.path().join("out_4bars.wav");
    let options = OfflineRenderOptions {
        range: RenderRange::Bars {
            start_bar: 0.0,
            end_bar: 4.0,
        },
        project_path: Some(project_path.clone()),
        ..Default::default()
    };
    let rendered = render_project_to_wav(&loaded, &options, &output_wav, WavSampleFormat::Pcm16)
        .expect("render 4 bars to wav");

    assert_eq!(rendered.sample_rate, sample_rate);
    assert_eq!(rendered.channels, 2);
    assert_eq!(rendered.frames, four_bars_frames);
    assert_eq!(rendered.samples.len(), four_bars_frames * 2);

    // Verify the WAV file on disk using hound::WavReader.
    let mut reader = hound::WavReader::open(&output_wav).expect("open output wav");
    let spec = reader.spec();
    assert_eq!(spec.sample_rate, sample_rate);
    assert_eq!(spec.channels, 2);
    assert_eq!(spec.bits_per_sample, 16);
    assert_eq!(spec.sample_format, hound::SampleFormat::Int);
    let wav_samples: Vec<f32> = reader
        .samples::<i16>()
        .map(|s| s.expect("valid i16 sample") as f32 / i16::MAX as f32)
        .collect();
    assert_eq!(wav_samples.len(), four_bars_frames * 2);

    // Both halves of the 4-bar WAV must contain audible signal (bars 0..2 from Track A, bars 2..4 from Track B).
    let midpoint = samples_per_bar * 2 * 2;
    let first_half_rms = rms(&wav_samples[..midpoint]);
    let second_half_rms = rms(&wav_samples[midpoint..]);
    assert!(
        first_half_rms > 0.05,
        "expected audible Track A in bars 0..2, got RMS {first_half_rms}"
    );
    assert!(
        second_half_rms > 0.1,
        "expected audible Track B in bars 2..4, got RMS {second_half_rms}"
    );
    // Track A has -6 dB gain vs Track B at 0 dB (0.6 * 0.5 ≈ 0.3 vs 0.5), so second half is louder.
    assert!(
        second_half_rms > first_half_rms * 1.3,
        "expected Track A -6 dB insert to attenuate first half ({first_half_rms} vs {second_half_rms})"
    );

    // Verify sub-range rendering in seconds (only bars 2..4, i.e. 2.0..4.0 s) on Track A only is silent.
    let track_a_late = render_project_offline(
        &loaded,
        &OfflineRenderOptions {
            range: RenderRange::Seconds {
                start_sec: 2.0,
                end_sec: 4.0,
            },
            tracks: TrackSelection::Tracks(vec![track_a]),
            project_path: Some(project_path.clone()),
            ..Default::default()
        },
    )
    .expect("render Track A late range");
    assert_eq!(track_a_late.frames, samples_per_bar * 2);
    assert!(
        rms(&track_a_late.samples) < 1e-6,
        "Track A should be silent in seconds 2..4"
    );

    // Verify stem rendering across both tracks in a single call.
    let stems = render_project_stems(
        &loaded,
        &[track_a, track_b],
        &OfflineRenderOptions {
            range: RenderRange::Beats {
                start_beat: 0.0,
                end_beat: 16.0,
            },
            project_path: Some(project_path),
            ..Default::default()
        },
    )
    .expect("render stems");
    assert_eq!(stems.len(), 2);
    assert_eq!(stems[0].0, track_a);
    assert_eq!(stems[1].0, track_b);
    assert!(rms(&stems[0].1.samples[..midpoint]) > 0.05);
    assert!(rms(&stems[0].1.samples[midpoint..]) < 1e-6);
    assert!(rms(&stems[1].1.samples[..midpoint]) < 1e-6);
    assert!(rms(&stems[1].1.samples[midpoint..]) > 0.1);
}
