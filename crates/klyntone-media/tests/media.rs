use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use klyntone_media::{
    AudioStreamInfo, MediaError, PEAK_BUCKET_SIZES, VideoFrameReader, compute_peaks, decode_audio,
    decode_audio_with_control, decode_audio_with_progress, extract_frame, extract_frame_scaled,
    init, mux_video_with_audio, probe, write_wav_f32, write_wav_pcm16,
};

/// Whether the system `ffmpeg` CLI is installed and usable.
fn ffmpeg_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        Command::new("ffmpeg")
            .arg("-version")
            .output()
            .is_ok_and(|output| output.status.success())
    })
}

/// Returns `true` when the test must stop because it needs the `ffmpeg` CLI.
///
/// Building video fixtures with the CLI is not guaranteed on every CI target
/// (Windows ships the libraries through vcpkg, not the `ffmpeg.exe` binary),
/// so those tests skip instead of failing on a missing tool.
fn skip_without_ffmpeg(test: &str) -> bool {
    if ffmpeg_available() {
        return false;
    }
    eprintln!("ffmpeg CLI not available; skipping {test}");
    true
}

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

/// 1 s 320x240 dark-grey fixture encoded as the deprecated full-range
/// `yuvj420p` format (the kind produced by many cameras and JPEG pipelines).
fn make_yuvj_mp4(path: &Path) {
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=0x202020:size=320x240:rate=25:duration=1",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-pix_fmt",
        "yuvj420p",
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
    if skip_without_ffmpeg("mp4_probe_frame_and_peaks") {
        return;
    }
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
    if skip_without_ffmpeg("decodes_common_audio_formats") {
        return;
    }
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
    if skip_without_ffmpeg("extracts_1080p_h264_frame") {
        return;
    }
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
fn frame_reader_keeps_file_open_and_matches_extract_frame() {
    if skip_without_ffmpeg("frame_reader_keeps_file_open_and_matches_extract_frame") {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mp4 = dir.path().join("reader.mp4");
    make_av_mp4(&mp4);

    let mut reader = VideoFrameReader::open(&mp4).expect("open frame reader");
    assert_eq!(reader.file_opens(), 1);
    assert_eq!(reader.path(), mp4.as_path());

    // Small forward steps decode sequentially without reopening the file.
    for time in [0.0, 0.2, 0.4] {
        let decoded = reader.frame_at(time, 160).expect("reader frame");
        assert_eq!(
            reader.file_opens(),
            1,
            "reader reopened the file at {time}s"
        );
        let expected = extract_frame_scaled(&mp4, time, 160).expect("reference frame");
        assert_eq!(
            decoded.frame, expected,
            "reader frame differs from extract_frame_scaled at {time}s"
        );
        assert!(
            (decoded.timestamp_seconds - time).abs() < 0.05,
            "unexpected timestamp {} for {time}s",
            decoded.timestamp_seconds
        );
    }

    // A jump forward beyond the threshold seeks but still reuses the open
    // decoder and produces the same frame as the one-shot path.
    let jumped = reader.frame_at(0.9, 160).expect("reader frame after jump");
    assert_eq!(reader.file_opens(), 1);
    assert_eq!(
        jumped.frame,
        extract_frame_scaled(&mp4, 0.9, 160).expect("reference frame after jump")
    );

    // Times beyond the end keep returning the last frame, like the one-shot
    // path, without seeking or reopening.
    let past_eof = reader.frame_at(5.0, 160).expect("frame past EOF");
    let further_past_eof = reader.frame_at(6.0, 160).expect("frame further past EOF");
    assert_eq!(past_eof.frame, further_past_eof.frame);
    assert_eq!(
        past_eof.frame,
        extract_frame_scaled(&mp4, 5.0, 160).expect("reference frame past EOF")
    );
    assert_eq!(reader.file_opens(), 1);
}

#[test]
fn frame_reader_seeks_backwards_and_matches_extract_frame() {
    if skip_without_ffmpeg("frame_reader_seeks_backwards_and_matches_extract_frame") {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mp4 = dir.path().join("reader_back.mp4");
    make_av_mp4(&mp4);

    let mut reader = VideoFrameReader::open(&mp4).expect("open frame reader");
    reader.frame_at(0.8, 160).expect("forward frame");

    let backward = reader.frame_at(0.2, 160).expect("backward frame");
    assert_eq!(reader.file_opens(), 1, "backward seek reopened the file");
    assert_eq!(
        backward.frame,
        extract_frame_scaled(&mp4, 0.2, 160).expect("reference backward frame")
    );

    // Repeating the same timestamp is served from the cached conversion.
    let repeated = reader.frame_at(0.2, 160).expect("repeated frame");
    assert_eq!(repeated.frame, backward.frame);
    assert_eq!(reader.file_opens(), 1);
}

#[test]
fn frame_reader_next_frame_advances_monotonically() {
    if skip_without_ffmpeg("frame_reader_next_frame_advances_monotonically") {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mp4 = dir.path().join("reader_next.mp4");
    make_av_mp4(&mp4);

    let mut reader = VideoFrameReader::open(&mp4).expect("open frame reader");
    let mut previous = -1.0f64;
    let mut decoded = 0usize;

    while let Some(frame) = reader.next_frame_scaled(160).expect("next frame") {
        assert_eq!(frame.frame.width, 160);
        assert!(
            frame.timestamp_seconds > previous,
            "timestamps did not advance: {previous} -> {}",
            frame.timestamp_seconds
        );
        previous = frame.timestamp_seconds;
        decoded += 1;
    }

    assert!(
        decoded >= 24,
        "expected a full second of frames, got {decoded}"
    );
    assert_eq!(reader.file_opens(), 1);
}

#[test]
fn mux_video_with_audio_round_trip() {
    if skip_without_ffmpeg("mux_video_with_audio_round_trip") {
        return;
    }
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

#[test]
fn yuvj_fixture_decodes_with_full_range_colors() {
    if skip_without_ffmpeg("yuvj_fixture_decodes_with_full_range_colors") {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mp4 = dir.path().join("yuvj.mp4");
    make_yuvj_mp4(&mp4);

    let frame = extract_frame(&mp4, 0.2).expect("extract yuvj frame");
    assert_eq!((frame.width, frame.height), (320, 240));

    // The fixture is RGB(32, 32, 32). Treating its full-range samples as
    // limited range would darken it to roughly RGB(19, 19, 19).
    let center = ((frame.height / 2) * frame.width + frame.width / 2) * 4;
    let rgb = &frame.pixels[center..center + 3];
    for (channel, value) in rgb.iter().enumerate() {
        assert!(
            (26..=38).contains(value),
            "channel {channel} = {value}, expected about 32 (full range)"
        );
    }
}

#[test]
fn yuvj_fixture_does_not_emit_the_deprecated_pixel_format_warning() {
    // Child mode: the test re-executes itself so the parent can inspect the
    // process-level stderr that libswscale writes to.
    if let Ok(path) = std::env::var("KLYNTONE_YUVJ_FIXTURE") {
        init().expect("init");
        extract_frame(Path::new(&path), 0.2).expect("extract yuvj frame");
        return;
    }

    if skip_without_ffmpeg("yuvj_fixture_does_not_emit_the_deprecated_pixel_format_warning") {
        return;
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let mp4 = dir.path().join("yuvj-warning.mp4");
    make_yuvj_mp4(&mp4);

    let output = Command::new(std::env::current_exe().expect("current test exe"))
        .arg("yuvj_fixture_does_not_emit_the_deprecated_pixel_format_warning")
        .arg("--exact")
        .arg("--nocapture")
        .env("KLYNTONE_YUVJ_FIXTURE", &mp4)
        .output()
        .expect("run the extraction in a child test process");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "child extraction failed with {}:\n{stderr}",
        output.status
    );
    assert!(
        !stderr.contains("deprecated pixel format"),
        "libswscale still emits the deprecated format warning:\n{stderr}"
    );
}

#[test]
fn decode_progress_is_monotonic_and_reaches_one() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("progress.wav");
    let samples = make_sine_samples(44_100, 2, 2.0);
    write_wav_pcm16(&path, 44_100, 2, &samples).expect("write wav");

    let mut reported = Vec::new();
    let audio = decode_audio_with_progress(&path, 48_000, |fraction| reported.push(fraction))
        .expect("decode with progress");
    assert!(!audio.samples.is_empty(), "decoded audio must not be empty");
    assert!(!reported.is_empty(), "progress callback was never called");

    let mut previous = 0.0;
    for fraction in &reported {
        assert!(
            (0.0..=1.0).contains(fraction),
            "progress out of range: {fraction}"
        );
        assert!(
            *fraction >= previous,
            "progress regressed: {previous} -> {fraction}"
        );
        previous = *fraction;
    }
    assert_eq!(reported.last().copied(), Some(1.0));
}

#[test]
fn cancelling_decode_stops_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("cancel.wav");
    let samples = make_sine_samples(44_100, 2, 2.0);
    write_wav_pcm16(&path, 44_100, 2, &samples).expect("write wav");

    let cancel = AtomicBool::new(false);
    let mut calls = 0usize;
    let result = decode_audio_with_control(&path, 48_000, Some(&cancel), |fraction| {
        calls += 1;
        if fraction >= 0.05 {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert!(
        matches!(result, Err(MediaError::Cancelled)),
        "expected cancellation, got {:?}",
        result.map(|audio| audio.samples.len())
    );
    assert!(calls > 0, "cancellation happened before decoding started");

    let already_cancelled = AtomicBool::new(true);
    assert!(matches!(
        decode_audio_with_control(&path, 48_000, Some(&already_cancelled), |_| {}),
        Err(MediaError::Cancelled)
    ));
}
