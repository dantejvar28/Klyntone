use std::path::Path;
use std::process::Command;

use klyntone_media::{
    AudioStreamInfo, MediaError, PEAK_BUCKET_SIZES, compute_peaks, decode_audio, extract_frame,
    extract_frame_scaled, init, mux_video_with_audio, probe, write_wav_f32, write_wav_pcm16,
};

/// Runs the system `ffmpeg` CLI and panics on failure.
fn ffmpeg(args: &[&str]) {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .output()
        .expect("failed to spawn the ffmpeg CLI (is ffmpeg installed?)");

    assert!(
        output.status.success(),
        "ffmpeg failed with {}:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Writes a 1 second, 440 Hz stereo 16-bit PCM sine WAV with hound.
fn write_sine_wav(path: &Path, sample_rate: u32) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };

    let mut writer = hound::WavWriter::create(path, spec).expect("create wav");
    let frames = sample_rate;
    for frame in 0..frames {
        let phase = 2.0 * std::f32::consts::PI * 440.0 * frame as f32 / sample_rate as f32;
        let sample = (phase.sin() * 0.5 * f32::from(i16::MAX)) as i16;
        writer.write_sample(sample).expect("write left");
        writer.write_sample(sample).expect("write right");
    }
    writer.finalize().expect("finalize wav");
}

fn make_sine_samples(sample_rate: u32, channels: u16, seconds: f32) -> Vec<f32> {
    let frames = (sample_rate as f32 * seconds) as usize;
    let mut samples = Vec::with_capacity(frames * usize::from(channels));
    for frame in 0..frames {
        let phase = 2.0 * std::f32::consts::PI * 440.0 * frame as f32 / sample_rate as f32;
        let value = phase.sin() * 0.4;
        for _ in 0..channels {
            samples.push(value);
        }
    }
    samples
}

/// 1 s 320x240 H.264 + AAC fixture.
fn make_av_mp4(path: &Path) {
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=320x240:rate=25:duration=1",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=1",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-b:a",
        "128k",
        "-ac",
        "2",
        "-shortest",
        path.to_str().unwrap(),
    ]);
}

fn make_video_only_mp4(path: &Path) {
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=320x240:rate=25:duration=1",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-pix_fmt",
        "yuv420p",
        "-an",
        path.to_str().unwrap(),
    ]);
}

fn assert_audio(info: &AudioStreamInfo, sample_rate: u32, channels: u16) {
    assert_eq!(info.sample_rate, sample_rate);
    assert_eq!(info.channels, channels);
    assert!(!info.codec.is_empty());
}

#[test]
fn init_is_idempotent() {
    init().expect("first init");
    init().expect("second init");
}

#[test]
fn wav_probe_and_resample() {
    let dir = tempfile::tempdir().expect("tempdir");
    let wav = dir.path().join("sine.wav");
    write_sine_wav(&wav, 44_100);

    let probed = probe(&wav).expect("probe wav");
    assert!(
        (probed.duration_seconds - 1.0).abs() < 0.05,
        "unexpected duration: {}",
        probed.duration_seconds
    );
    let audio = probed.audio.expect("audio stream");
    assert_audio(&audio, 44_100, 2);
    assert!(audio.codec.starts_with("pcm_"), "codec was {}", audio.codec);
    assert!(probed.video.is_none());

    let decoded = decode_audio(&wav, 48_000).expect("decode wav");
    assert_eq!(decoded.sample_rate, 48_000);
    assert_eq!(decoded.channels, 2);
    assert!(!decoded.samples.is_empty());
    assert_eq!(decoded.samples.len() % 2, 0);

    let frames = decoded.samples.len() / 2;
    assert!(
        (frames as f64 / 48_000.0 - 1.0).abs() < 0.01,
        "unexpected decoded duration: {}",
        frames as f64 / 48_000.0
    );

    let peak = decoded
        .samples
        .iter()
        .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    assert!(peak > 0.1, "decoded audio appears silent (peak {peak})");

    assert!(matches!(
        extract_frame(&wav, 0.0),
        Err(MediaError::NoVideoStream)
    ));
}

#[test]
fn stereo_channels_stay_separated() {
    let dir = tempfile::tempdir().expect("tempdir");
    let wav = dir.path().join("left_only.wav");

    // Left channel: 440 Hz tone. Right channel: silence.
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 44_100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&wav, spec).expect("create wav");
    for frame in 0..44_100 {
        let phase = 2.0 * std::f32::consts::PI * 440.0 * frame as f32 / 44_100.0;
        writer
            .write_sample((phase.sin() * 0.5 * f32::from(i16::MAX)) as i16)
            .expect("write left");
        writer.write_sample(0i16).expect("write right");
    }
    writer.finalize().expect("finalize wav");

    let decoded = decode_audio(&wav, 48_000).expect("decode left-only wav");
    assert_eq!(decoded.channels, 2);

    let left_peak = decoded
        .samples
        .as_chunks::<2>()
        .0
        .iter()
        .fold(0.0f32, |peak, frame| peak.max(frame[0].abs()));
    let right_peak = decoded
        .samples
        .as_chunks::<2>()
        .0
        .iter()
        .fold(0.0f32, |peak, frame| peak.max(frame[1].abs()));

    assert!(left_peak > 0.3, "left channel was lost (peak {left_peak})");
    assert!(
        right_peak < 0.02,
        "left channel leaked into the right channel (peak {right_peak})"
    );

    // 440 Hz over ~1 s means ~880 zero crossings in the left channel.
    let crossings = decoded
        .samples
        .as_chunks::<2>()
        .0
        .iter()
        .map(|frame| frame[0])
        .collect::<Vec<_>>()
        .windows(2)
        .filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0))
        .count();
    assert!(
        (700..=1_060).contains(&crossings),
        "unexpected zero-crossing count for 440 Hz: {crossings}"
    );
}

#[test]
fn mp4_probe_frame_and_peaks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mp4 = dir.path().join("av.mp4");
    make_av_mp4(&mp4);

    let probed = probe(&mp4).expect("probe mp4");
    assert!(
        (probed.duration_seconds - 1.0).abs() < 0.2,
        "unexpected duration: {}",
        probed.duration_seconds
    );

    let video = probed.video.expect("video stream");
    assert_eq!(video.width, 320);
    assert_eq!(video.height, 240);
    assert_eq!(video.codec, "h264");
    assert!(video.fps_num > 0 && video.fps_den > 0);
    assert!(video.duration_seconds > 0.0);

    let audio = probed.audio.expect("audio stream");
    assert_eq!(audio.channels, 2);
    assert_eq!(audio.sample_rate, 48_000);
    assert_eq!(audio.codec, "aac");

    let frame = extract_frame(&mp4, 0.5).expect("extract frame");
    assert_eq!(frame.width, 320);
    assert_eq!(frame.height, 240);
    assert_eq!(frame.pixels.len(), 320 * 240 * 4);
    assert!(
        frame.pixels.iter().any(|&byte| byte != 0),
        "extracted frame is entirely transparent/black"
    );
    assert!(
        frame.pixels.chunks(4).any(|px| px[3] == 255),
        "RGBA alpha channel was not populated"
    );

    let scaled = extract_frame_scaled(&mp4, 0.5, 160).expect("extract scaled frame");
    assert_eq!(scaled.width, 160);
    assert_eq!(scaled.height, 120);
    assert_eq!(scaled.pixels.len(), 160 * 120 * 4);

    // Asking for a larger width must not upscale.
    let native = extract_frame_scaled(&mp4, 0.25, 10_000).expect("extract native frame");
    assert_eq!(native.width, 320);
    assert_eq!(native.height, 240);

    // Timestamps past EOF fall back to the last decoded frame.
    let past_eof = extract_frame(&mp4, 5.0).expect("extract frame past EOF");
    assert_eq!(past_eof.width, 320);
    assert_eq!(past_eof.height, 240);
    assert_eq!(past_eof.pixels.len(), 320 * 240 * 4);

    let decoded = decode_audio(&mp4, 48_000).expect("decode mp4 audio");
    assert_eq!(decoded.channels, 2);
    assert!(!decoded.samples.is_empty());

    let peaks = compute_peaks(&decoded.samples, decoded.channels);
    assert_eq!(peaks.levels.len(), PEAK_BUCKET_SIZES.len());
    for (level, &bucket_size) in peaks.levels.iter().zip(PEAK_BUCKET_SIZES.iter()) {
        assert_eq!(level.samples_per_bucket, bucket_size);
        assert!(!level.peaks.is_empty());
        assert!(level.peaks.iter().all(|(min, max)| min <= max));
    }
}

#[test]
fn wav_writers_round_trip() {
    let dir = tempfile::tempdir().expect("tempdir");
    let samples = make_sine_samples(48_000, 2, 1.0);

    let float_wav = dir.path().join("float.wav");
    write_wav_f32(&float_wav, 48_000, 2, &samples).expect("write float wav");

    let probed = probe(&float_wav).expect("probe float wav");
    assert!((probed.duration_seconds - 1.0).abs() < 0.05);
    let audio = probed.audio.expect("audio stream");
    assert_audio(&audio, 48_000, 2);

    let decoded = decode_audio(&float_wav, 48_000).expect("decode float wav");
    assert_eq!(decoded.sample_rate, 48_000);
    assert_eq!(decoded.channels, 2);
    assert_eq!(decoded.samples.len(), samples.len());
    let rms: f32 = (decoded
        .samples
        .iter()
        .map(|sample| sample * sample)
        .sum::<f32>()
        / decoded.samples.len() as f32)
        .sqrt();
    assert!(rms > 0.1, "float WAV round-trip lost the signal");

    let pcm_wav = dir.path().join("pcm16.wav");
    write_wav_pcm16(&pcm_wav, 48_000, 2, &samples).expect("write pcm16 wav");
    let probed = probe(&pcm_wav).expect("probe pcm16 wav");
    let audio = probed.audio.expect("audio stream");
    assert_audio(&audio, 48_000, 2);
    assert!(audio.codec.starts_with("pcm_"), "codec was {}", audio.codec);
    let decoded = decode_audio(&pcm_wav, 44_100).expect("decode pcm16 wav");
    assert_eq!(decoded.sample_rate, 44_100);
    assert!(!decoded.samples.is_empty());
}

#[test]
fn decodes_common_audio_formats() {
    let dir = tempfile::tempdir().expect("tempdir");
    let wav = dir.path().join("sine.wav");
    write_sine_wav(&wav, 44_100);

    let targets = [
        ("sine.mp3", vec!["-c:a", "libmp3lame", "-b:a", "128k"]),
        ("sine.flac", vec!["-c:a", "flac"]),
        ("sine.ogg", vec!["-c:a", "libvorbis"]),
        ("sine.m4a", vec!["-c:a", "aac", "-b:a", "128k"]),
        ("sine.mkv", vec!["-c:a", "aac", "-b:a", "128k"]),
    ];

    for (name, codec_args) in targets {
        let output = dir.path().join(name);
        let mut args = vec![
            "-i".to_string(),
            wav.to_str().unwrap().to_string(),
            "-vn".to_string(),
        ];
        args.extend(codec_args.into_iter().map(str::to_string));
        args.push(output.to_str().unwrap().to_string());

        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        ffmpeg(&refs);

        let probed = probe(&output).unwrap_or_else(|error| {
            panic!("probe failed for {}: {error}", output.display());
        });
        let audio = probed
            .audio
            .unwrap_or_else(|| panic!("missing audio stream in {}", output.display()));
        assert_eq!(audio.channels, 2, "wrong channels for {}", output.display());
        assert!(
            audio.sample_rate > 0,
            "missing sample rate for {}",
            output.display()
        );

        let decoded = decode_audio(&output, 48_000)
            .unwrap_or_else(|error| panic!("decode failed for {}: {error}", output.display()));
        assert_eq!(decoded.channels, 2);
        assert!(
            !decoded.samples.is_empty(),
            "no decoded samples for {}",
            output.display()
        );
    }
}

#[test]
fn extracts_1080p_h264_frame() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mp4 = dir.path().join("hd.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=1920x1080:rate=24:duration=0.5",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-pix_fmt",
        "yuv420p",
        "-an",
        mp4.to_str().unwrap(),
    ]);

    let frame = extract_frame(&mp4, 0.2).expect("extract 1080p frame");
    assert_eq!(frame.width, 1920);
    assert_eq!(frame.height, 1080);
    assert_eq!(frame.pixels.len(), 1920 * 1080 * 4);
    assert!(frame.pixels.iter().any(|&byte| byte != 0));

    let scaled = extract_frame_scaled(&mp4, 0.2, 640).expect("extract scaled 1080p frame");
    assert_eq!(scaled.width, 640);
    assert_eq!(scaled.height, 360);
    assert_eq!(scaled.pixels.len(), 640 * 360 * 4);
}

#[test]
fn mux_video_with_audio_round_trip() {
    let dir = tempfile::tempdir().expect("tempdir");
    let video = dir.path().join("video.mp4");
    make_video_only_mp4(&video);

    assert!(matches!(
        decode_audio(&video, 48_000),
        Err(MediaError::NoAudioStream)
    ));

    let wav = dir.path().join("audio.wav");
    let samples = make_sine_samples(48_000, 2, 1.0);
    write_wav_pcm16(&wav, 48_000, 2, &samples).expect("write mux audio");

    let output = dir.path().join("muxed.mp4");
    mux_video_with_audio(&video, &wav, &output, 128).expect("mux with ffmpeg CLI");

    let probed = probe(&output).expect("probe muxed file");
    let video_info = probed.video.expect("muxed video stream");
    assert_eq!(video_info.width, 320);
    assert_eq!(video_info.height, 240);
    assert_eq!(video_info.codec, "h264");

    let audio_info = probed.audio.expect("muxed audio stream");
    assert_eq!(audio_info.codec, "aac");
    assert_eq!(audio_info.channels, 2);
    assert!(audio_info.sample_rate > 0);
    assert!(probed.duration_seconds > 0.5);

    let decoded = decode_audio(&output, 48_000).expect("decode muxed audio");
    assert_eq!(decoded.channels, 2);
    assert!(!decoded.samples.is_empty());
}
