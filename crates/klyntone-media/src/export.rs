//! Audio export helpers.
//!
//! The application renders the project mix as interleaved `f32` samples and
//! then hands them to this module, which provides:
//!
//! * [`write_wav_pcm24`] for 24-bit integer WAV files (hound only writes
//!   16/32-bit for the existing helpers).
//! * [`resample_audio`] and [`downmix_to_mono`] for the export sample rate and
//!   channel options.
//! * [`normalize_peak`] for the optional peak normalisation.
//! * [`encode_audio_file_with_control`] for FLAC/OGG/MP3, which runs the system
//!   `ffmpeg` CLI (the same approach used by [`crate::mux_video_with_audio`])
//!   and can be cancelled while it encodes.
//! * [`ffmpeg_cli_encoders`] to find out which of those encoders the installed
//!   `ffmpeg` actually provides.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ffmpeg_next::format::sample::{Sample, Type};
use ffmpeg_next::{ChannelLayout, frame, software};

use crate::MediaError;
use crate::error::from_hound;

/// Compressed formats that are encoded through the system `ffmpeg` binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeFormat {
    Flac,
    OggVorbis,
    Mp3,
}

impl EncodeFormat {
    /// Codec name passed to `ffmpeg -c:a`.
    pub fn ffmpeg_codec(self) -> &'static str {
        match self {
            Self::Flac => "flac",
            Self::OggVorbis => "libvorbis",
            Self::Mp3 => "libmp3lame",
        }
    }

    /// Encoder name as listed by `ffmpeg -encoders`.
    pub fn encoder_name(self) -> &'static str {
        match self {
            Self::Flac => "flac",
            Self::OggVorbis => "libvorbis",
            Self::Mp3 => "libmp3lame",
        }
    }

    /// Human readable name used in error messages.
    pub fn label(self) -> &'static str {
        match self {
            Self::Flac => "FLAC",
            Self::OggVorbis => "OGG Vorbis",
            Self::Mp3 => "MP3",
        }
    }
}

/// Which compressed encoders the installed `ffmpeg` binary supports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EncoderSupport {
    pub flac: bool,
    pub vorbis: bool,
    pub mp3: bool,
}

impl EncoderSupport {
    /// Returns whether `format` can be produced on this system.
    pub fn supports(self, format: EncodeFormat) -> bool {
        match format {
            EncodeFormat::Flac => self.flac,
            EncodeFormat::OggVorbis => self.vorbis,
            EncodeFormat::Mp3 => self.mp3,
        }
    }

    /// Whether at least one compressed format can be encoded.
    pub fn any(self) -> bool {
        self.flac || self.vorbis || self.mp3
    }
}

/// Detects the compressed encoders available in the `ffmpeg` CLI.
///
/// The result is cached for the lifetime of the process because probing spawns
/// a subprocess. A missing/unusable `ffmpeg` reports no encoders instead of
/// failing: the UI then disables the compressed formats and WAV still works.
pub fn ffmpeg_cli_encoders() -> EncoderSupport {
    static SUPPORT: OnceLock<EncoderSupport> = OnceLock::new();
    *SUPPORT.get_or_init(probe_cli_encoders)
}

fn probe_cli_encoders() -> EncoderSupport {
    let output = match Command::new(crate::tools::ffmpeg())
        .args(["-hide_banner", "-loglevel", "error", "-encoders"])
        .output()
    {
        Ok(output) if output.status.success() => output,
        _ => return EncoderSupport::default(),
    };

    let text = String::from_utf8_lossy(&output.stdout);
    EncoderSupport {
        flac: lists_encoder(&text, EncodeFormat::Flac.encoder_name()),
        vorbis: lists_encoder(&text, EncodeFormat::OggVorbis.encoder_name()),
        mp3: lists_encoder(&text, EncodeFormat::Mp3.encoder_name()),
    }
}

/// `ffmpeg -encoders` prints ` <flags> <name> <description>`, one per line.
fn lists_encoder(text: &str, name: &str) -> bool {
    text.lines()
        .any(|line| line.split_whitespace().nth(1) == Some(name))
}

/// Writes interleaved `f32` samples to a 24-bit integer PCM WAV file.
///
/// Values are clamped to `[-1.0, 1.0]`; non-finite values become silence.
pub fn write_wav_pcm24(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    samples: &[f32],
) -> Result<(), MediaError> {
    crate::audio::validate_wav_args(sample_rate, channels, samples.len())?;

    let spec = hound::WavSpec {
        channels,
        sample_rate,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };

    // 24-bit signed range.
    const SCALE: f32 = 8_388_607.0;

    let mut writer = hound::WavWriter::create(path, spec).map_err(from_hound)?;
    for &sample in samples {
        let value = if sample.is_finite() {
            (sample.clamp(-1.0, 1.0) * SCALE).round() as i32
        } else {
            0
        };
        writer.write_sample(value).map_err(from_hound)?;
    }
    writer.finalize().map_err(from_hound)?;

    Ok(())
}

/// Resamples interleaved `f32` samples with libswresample.
///
/// The channel layout is preserved; `channels` must be 1 or 2 for the layouts
/// used by the exporter. The output length is roughly
/// `samples / channels * to_rate / from_rate`.
pub fn resample_audio(
    samples: &[f32],
    channels: u16,
    from_rate: u32,
    to_rate: u32,
) -> Result<Vec<f32>, MediaError> {
    let channel_count = usize::from(channels);
    if channels == 0 || from_rate == 0 || to_rate == 0 {
        return Err(MediaError::Resample(
            "invalid sample rate or channel count".into(),
        ));
    }
    if !samples.len().is_multiple_of(channel_count) {
        return Err(MediaError::Resample(
            "sample count is not a multiple of the channel count".into(),
        ));
    }
    if from_rate == to_rate || samples.is_empty() {
        return Ok(samples.to_vec());
    }

    crate::init()?;

    let layout = ChannelLayout::default(i32::from(channels));
    let mut resampler = software::resampling::Context::get(
        Sample::F32(Type::Packed),
        layout,
        from_rate,
        Sample::F32(Type::Packed),
        layout,
        to_rate,
    )
    .map_err(|error| MediaError::Resample(error.to_string()))?;

    // Work in bounded chunks so a long project does not need a second full
    // copy of the mix in the resampler and keeps memory predictable.
    const CHUNK_FRAMES: usize = 16_384;
    let chunk_values = CHUNK_FRAMES * channel_count;
    let frames = samples.len() / channel_count;
    let capacity = output_capacity(frames, from_rate, to_rate, channel_count);
    let mut output = Vec::with_capacity(capacity);

    for chunk in samples.chunks(chunk_values) {
        let input_frames = chunk.len() / channel_count;
        let mut input = frame::Audio::new(Sample::F32(Type::Packed), input_frames, layout);
        input.set_rate(from_rate);
        input.set_channel_layout(layout);
        input.plane_mut::<f32>(0)[..chunk.len()].copy_from_slice(chunk);

        let out_frames = resample_output_frames(input_frames, from_rate, to_rate);
        let mut converted = frame::Audio::new(Sample::F32(Type::Packed), out_frames, layout);
        converted.set_rate(to_rate);
        converted.set_channel_layout(layout);

        resampler
            .run(&input, &mut converted)
            .map_err(|error| MediaError::Resample(error.to_string()))?;
        append_frame(&converted, channel_count, &mut output)?;
    }

    // libswresample keeps a small delay; drain it.
    for _ in 0..1024 {
        let mut converted = frame::Audio::new(Sample::F32(Type::Packed), 4096, layout);
        converted.set_rate(to_rate);
        converted.set_channel_layout(layout);
        let delay = resampler
            .flush(&mut converted)
            .map_err(|error| MediaError::Resample(error.to_string()))?;
        let produced = converted.samples();
        if produced == 0 {
            break;
        }
        append_frame(&converted, channel_count, &mut output)?;
        if produced < 4096 && delay.is_none() {
            break;
        }
    }

    Ok(output)
}

fn output_capacity(frames: usize, from_rate: u32, to_rate: u32, channels: usize) -> usize {
    let scaled = (frames as u64)
        .saturating_mul(u64::from(to_rate))
        .saturating_div(u64::from(from_rate))
        .saturating_add(4096);
    usize::try_from(scaled)
        .unwrap_or(usize::MAX)
        .saturating_mul(channels)
}

fn resample_output_frames(input_frames: usize, from_rate: u32, to_rate: u32) -> usize {
    let scaled = (input_frames as u64)
        .saturating_mul(u64::from(to_rate))
        .saturating_div(u64::from(from_rate))
        .saturating_add(64);
    usize::try_from(scaled).unwrap_or(usize::MAX)
}

fn append_frame(
    frame: &frame::Audio,
    channels: usize,
    output: &mut Vec<f32>,
) -> Result<(), MediaError> {
    let produced = frame.samples();
    if produced == 0 {
        return Ok(());
    }
    let count = produced
        .checked_mul(channels)
        .ok_or_else(|| MediaError::Resample("resampled frame size overflowed".into()))?;
    let plane = frame.plane::<f32>(0);
    if count > plane.len() {
        return Err(MediaError::Resample(
            "resampler produced a frame larger than its buffer".into(),
        ));
    }
    output.extend_from_slice(&plane[..count]);
    Ok(())
}

/// Downmixes interleaved samples to mono by averaging every channel.
///
/// Stereo L/R become `(L + R) / 2`; already-mono input is returned unchanged.
pub fn downmix_to_mono(samples: &[f32], channels: u16) -> Vec<f32> {
    let channel_count = usize::from(channels.max(1));
    if channel_count == 1 {
        return samples.to_vec();
    }

    let mono: Vec<f32> = samples
        .chunks_exact(channel_count)
        .map(|frame| frame.iter().sum::<f32>() / channel_count as f32)
        .collect();
    mono
}

/// Scales `samples` so their absolute peak sits at `target_db` dBFS.
///
/// Returns the gain that was applied (1.0 for silence). Non-finite values are
/// treated as silence. A target of -1 dBFS leaves headroom without clipping.
pub fn normalize_peak(samples: &mut [f32], target_db: f32) -> f32 {
    let peak = samples
        .iter()
        .filter(|sample| sample.is_finite())
        .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    if peak <= f32::EPSILON {
        for sample in samples.iter_mut() {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        return 1.0;
    }

    let target = 10.0f32.powf(target_db / 20.0).clamp(0.0, 1.0);
    let gain = target / peak;
    for sample in samples.iter_mut() {
        *sample = if sample.is_finite() {
            (*sample * gain).clamp(-1.0, 1.0)
        } else {
            0.0
        };
    }
    gain
}

/// Encodes `input` (typically a float WAV) to a compressed file with `ffmpeg`.
///
/// `bitrate_kbps` is used for OGG/MP3; `compression_level` (0..=8) is used for
/// FLAC. When `cancel` is set the child process is killed and a partial output
/// file is removed.
pub fn encode_audio_file_with_control(
    input: &Path,
    output: &Path,
    format: EncodeFormat,
    bitrate_kbps: u32,
    compression_level: u32,
    cancel: Option<&AtomicBool>,
) -> Result<(), MediaError> {
    let mut command = Command::new(crate::tools::ffmpeg());
    command
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(input)
        .args(["-map", "0:a:0", "-vn"])
        .args(["-c:a", format.ffmpeg_codec()]);

    match format {
        EncodeFormat::Flac => {
            command
                // The flac encoder defaults to 16-bit; keep the 24-bit depth of
                // the float mix so "sin pérdida" does not downgrade quality.
                .args(["-sample_fmt", "s32"])
                .arg("-compression_level")
                .arg(compression_level.min(8).to_string());
        }
        EncodeFormat::OggVorbis | EncodeFormat::Mp3 => {
            if bitrate_kbps == 0 {
                return Err(MediaError::FfmpegCli(format!(
                    "{} bitrate must be greater than zero",
                    format.label()
                )));
            }
            command
                .arg("-b:a")
                .arg(format!("{}k", bitrate_kbps.min(512)));
        }
    }

    command
        .arg(output)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let mut child = command.spawn().map_err(MediaError::Io)?;
    let stderr_reader = child.stderr.take().map(|mut stderr| {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.read_to_string(&mut text);
            text
        })
    });

    let status = loop {
        if is_cancelled(cancel) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(output);
            return Err(MediaError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(output);
                return Err(MediaError::Io(error));
            }
        }
    };

    let stderr = stderr_reader
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();

    if !status.success() {
        let _ = std::fs::remove_file(output);
        return Err(MediaError::FfmpegCli(format!(
            "ffmpeg exited with {status} while encoding {} to {}: {}",
            input.display(),
            output.display(),
            stderr.trim()
        )));
    }

    Ok(())
}

/// Convenience wrapper around [`encode_audio_file_with_control`] without
/// cancellation.
pub fn encode_audio_file(
    input: &Path,
    output: &Path,
    format: EncodeFormat,
    bitrate_kbps: u32,
    compression_level: u32,
) -> Result<(), MediaError> {
    encode_audio_file_with_control(input, output, format, bitrate_kbps, compression_level, None)
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(samples: &[f32]) -> f32 {
        samples
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
    }

    fn sine(frames: usize, rate: u32, frequency: f32, amplitude: f32) -> Vec<f32> {
        let mut samples = Vec::with_capacity(frames * 2);
        for frame in 0..frames {
            let phase = std::f32::consts::TAU * frequency * frame as f32 / rate as f32;
            let value = amplitude * phase.sin();
            samples.push(value);
            samples.push(value);
        }
        samples
    }

    #[test]
    fn downmix_averages_stereo_pairs() {
        let samples = [1.0, -1.0, 0.5, 0.25, -0.25, -0.5];
        let mono = downmix_to_mono(&samples, 2);
        assert_eq!(mono, vec![0.0, 0.375, -0.375]);
        assert_eq!(downmix_to_mono(&[0.25, 0.5], 1), vec![0.25, 0.5]);
    }

    #[test]
    fn normalize_peak_hits_target_and_leaves_silence_alone() {
        let mut samples = vec![0.25, -0.5, 0.1];
        let gain = normalize_peak(&mut samples, -1.0);
        assert!((gain - (10.0f32.powf(-1.0 / 20.0) / 0.5)).abs() < 1e-5);
        assert!((peak(&samples) - 10.0f32.powf(-1.0 / 20.0)).abs() < 1e-5);

        let mut silence = vec![0.0, 0.0];
        assert_eq!(normalize_peak(&mut silence, -1.0), 1.0);
        assert_eq!(silence, vec![0.0, 0.0]);
    }

    #[test]
    fn resample_preserves_length_and_signal() {
        let frames = 48_000usize;
        let input = sine(frames, 48_000, 440.0, 0.5);

        let down = resample_audio(&input, 2, 48_000, 24_000).expect("resample down");
        let mono_input: Vec<f32> = input.iter().step_by(2).copied().collect();
        let mono_down: Vec<f32> = down.iter().step_by(2).copied().collect();
        let expected = frames / 2;
        let tolerance = 64;
        assert!(
            mono_down.len().abs_diff(expected) <= tolerance,
            "downsampled to {} frames, expected about {expected}",
            mono_down.len()
        );
        let input_peak = peak(&mono_input);
        let down_peak = peak(&mono_down);
        assert!(
            (down_peak - input_peak).abs() < 0.05,
            "peak changed from {input_peak} to {down_peak}"
        );

        let up = resample_audio(&input, 2, 48_000, 96_000).expect("resample up");
        let expected = frames * 2;
        assert!(
            (up.len() / 2).abs_diff(expected) <= tolerance,
            "upsampled to {} frames, expected about {expected}",
            up.len() / 2
        );
    }

    #[test]
    fn wav_pcm24_round_trips_through_hound() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out24.wav");
        let samples = [0.0, 0.5, -0.5, 1.0, -1.0, 0.25, -0.25, 0.0];
        write_wav_pcm24(&path, 44_100, 2, &samples).expect("write 24-bit wav");

        let mut reader = hound::WavReader::open(&path).expect("read 24-bit wav");
        assert_eq!(reader.spec().bits_per_sample, 24);
        assert_eq!(reader.spec().sample_format, hound::SampleFormat::Int);
        assert_eq!(reader.spec().channels, 2);
        assert_eq!(reader.spec().sample_rate, 44_100);

        let decoded: Vec<i32> = reader.samples::<i32>().map(|s| s.unwrap()).collect();
        assert_eq!(decoded.len(), samples.len());
        const SCALE: f32 = 8_388_607.0;
        for (decoded, original) in decoded.iter().zip(samples.iter()) {
            let expected = (original * SCALE).round() as i32;
            assert!(
                (decoded - expected).abs() <= 1,
                "24-bit value {decoded} should be close to {expected}"
            );
        }
    }

    #[test]
    fn compressed_export_round_trips_when_ffmpeg_is_available() {
        let support = ffmpeg_cli_encoders();
        if !support.any() {
            eprintln!("ffmpeg CLI with encoders not available; skipping");
            return;
        }

        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("input.wav");
        let samples = sine(24_000, 48_000, 440.0, 0.4);
        crate::write_wav_f32(&wav, 48_000, 2, &samples).expect("write temp wav");

        for format in [
            EncodeFormat::Flac,
            EncodeFormat::OggVorbis,
            EncodeFormat::Mp3,
        ] {
            if !support.supports(format) {
                eprintln!("{} encoder not available; skipping", format.label());
                continue;
            }
            let output = dir.path().join(format!("out.{}", extension(format)));
            encode_audio_file(&wav, &output, format, 192, 5).expect("encode");
            assert!(output.is_file(), "{} file was not created", format.label());
            let decoded = crate::decode_audio(&output, 48_000).expect("decode exported file");
            assert!(
                peak(&decoded.samples) > 0.01,
                "{} export is silent",
                format.label()
            );
        }
    }

    fn extension(format: EncodeFormat) -> &'static str {
        match format {
            EncodeFormat::Flac => "flac",
            EncodeFormat::OggVorbis => "ogg",
            EncodeFormat::Mp3 => "mp3",
        }
    }
}
