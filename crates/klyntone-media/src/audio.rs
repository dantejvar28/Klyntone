use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use ffmpeg_next::format::sample::{Sample, Type};
use ffmpeg_next::{ChannelLayout, codec, format, frame, media, software};

use crate::MediaError;
use crate::error::{from_hound, is_again};

/// Audio decoded to interleaved 32-bit float samples.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedAudio {
    /// Sample rate of `samples`, which equals the requested target rate.
    pub sample_rate: u32,
    /// Number of interleaved channels.
    pub channels: u16,
    /// Interleaved `f32` samples.
    pub samples: Vec<f32>,
}

/// Upper bound on the number of interleaved samples produced for a single
/// decoded/resampled frame. This keeps malformed files from requesting
/// enormous allocations.
const MAX_RESAMPLED_VALUES: usize = 8 * 1024 * 1024;

/// Decodes the best audio stream of `path` into interleaved `f32` samples at
/// `target_sample_rate`.
///
/// Planar and packed source formats are accepted; libswresample performs
/// sample-format conversion and (if necessary) sample-rate conversion.
///
/// This is a convenience wrapper around [`decode_audio_with_progress`] for
/// callers that do not need progress reporting.
pub fn decode_audio(path: &Path, target_sample_rate: u32) -> Result<DecodedAudio, MediaError> {
    decode_audio_with_progress(path, target_sample_rate, |_| {})
}

/// Decodes the best audio stream of `path` while reporting progress in `0..=1`.
///
/// `on_progress` is called with the fraction of the container duration decoded
/// so far. Values are monotonic and the final call is always `1.0`. Files with
/// an unknown duration only report the final value.
pub fn decode_audio_with_progress<F>(
    path: &Path,
    target_sample_rate: u32,
    on_progress: F,
) -> Result<DecodedAudio, MediaError>
where
    F: FnMut(f32),
{
    decode_audio_with_control(path, target_sample_rate, None, on_progress)
}

/// Decodes the best audio stream of `path`, reporting progress and honouring an
/// optional cancellation flag.
///
/// The flag is checked between packets and decoded frames, so cancelling a long
/// import stops the decode promptly without producing a partial result. When
/// `cancel` is set, [`MediaError::Cancelled`] is returned.
pub fn decode_audio_with_control<F>(
    path: &Path,
    target_sample_rate: u32,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<DecodedAudio, MediaError>
where
    F: FnMut(f32),
{
    crate::init()?;

    if target_sample_rate == 0 {
        return Err(MediaError::Resample(
            "target sample rate must be greater than zero".into(),
        ));
    }

    let mut input = format::input(path)?;
    let duration_seconds = input_duration_seconds(&input);

    let (stream_index, mut decoder) = {
        let stream = input
            .streams()
            .best(media::Type::Audio)
            .ok_or(MediaError::NoAudioStream)?;

        let context = codec::context::Context::from_parameters(stream.parameters())?;
        let mut decoder = context.decoder().audio()?;
        decoder.set_packet_time_base(stream.time_base());
        (stream.index(), decoder)
    };

    let decoder_channels = decoder.channels();
    let decoder_rate = decoder.rate();

    let mut state = ResampleState::new(target_sample_rate, decoder_channels, decoder_rate);
    let mut samples = Vec::new();

    if let Some(capacity) = estimate_output_samples(&input, target_sample_rate, decoder_channels) {
        samples.reserve(capacity);
    }

    let mut reached_eof = false;
    let mut progress = ProgressTracker::new(duration_seconds);

    for (stream, packet) in input.packets() {
        if is_cancelled(cancel) {
            return Err(MediaError::Cancelled);
        }
        if stream.index() != stream_index {
            continue;
        }

        let mut retries = 0;
        loop {
            match decoder.send_packet(&packet) {
                Ok(()) => break,
                Err(ref error) if is_again(error) => {
                    // The decoder wants its pending frames drained before it
                    // accepts another packet.
                    let progressed =
                        drain_audio_frames(&mut decoder, &mut state, &mut samples, cancel)?;
                    retries += 1;
                    if !progressed || retries > 16 {
                        return Err(MediaError::Decode(
                            "audio decoder rejected a packet without making progress".into(),
                        ));
                    }
                }
                Err(ffmpeg_next::Error::Eof) => {
                    reached_eof = true;
                    break;
                }
                Err(error) => return Err(error.into()),
            }
        }

        if reached_eof {
            break;
        }

        drain_audio_frames(&mut decoder, &mut state, &mut samples, cancel)?;
        progress.report(
            samples.len(),
            state.channels,
            target_sample_rate,
            &mut on_progress,
        );
    }

    if is_cancelled(cancel) {
        return Err(MediaError::Cancelled);
    }

    // Signal EOF and drain any frames/leftover resampler delay.
    let _ = decoder.send_eof();
    drain_audio_frames(&mut decoder, &mut state, &mut samples, cancel)?;
    state.flush(&mut samples)?;

    let channels = if state.channels == 0 {
        decoder_channels
    } else {
        state.channels
    };
    if channels == 0 {
        return Err(MediaError::Decode(
            "could not determine the audio channel count".into(),
        ));
    }

    progress.finish(&mut on_progress);

    Ok(DecodedAudio {
        sample_rate: target_sample_rate,
        channels,
        samples,
    })
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

/// Container duration used to turn decoded sample counts into progress.
fn input_duration_seconds(input: &format::context::Input) -> Option<f64> {
    let seconds = if input.duration() > 0 {
        input.duration() as f64 / f64::from(ffmpeg_next::ffi::AV_TIME_BASE)
    } else {
        0.0
    };
    if seconds.is_finite() && seconds > 0.0 {
        return Some(seconds);
    }

    let stream = input.streams().best(media::Type::Audio)?;
    let duration = stream.duration();
    let time_base = stream.time_base();
    if duration <= 0 || time_base.numerator() <= 0 || time_base.denominator() <= 0 {
        return None;
    }
    let seconds =
        duration as f64 * f64::from(time_base.numerator()) / f64::from(time_base.denominator());
    (seconds.is_finite() && seconds > 0.0).then_some(seconds)
}

/// Emits monotonic decode progress based on decoded frames versus duration.
struct ProgressTracker {
    duration_seconds: Option<f64>,
    last: f32,
}

impl ProgressTracker {
    fn new(duration_seconds: Option<f64>) -> Self {
        Self {
            duration_seconds,
            last: 0.0,
        }
    }

    fn report(
        &mut self,
        interleaved_samples: usize,
        channels: u16,
        target_rate: u32,
        on_progress: &mut impl FnMut(f32),
    ) {
        let Some(duration) = self.duration_seconds else {
            return;
        };
        if duration <= 0.0 || channels == 0 || target_rate == 0 {
            return;
        }
        let frames = interleaved_samples as f64 / f64::from(channels);
        let total = duration * f64::from(target_rate);
        if !total.is_finite() || total <= 0.0 {
            return;
        }
        self.emit((frames / total).clamp(0.0, 1.0) as f32, on_progress);
    }

    fn finish(&mut self, on_progress: &mut impl FnMut(f32)) {
        self.emit(1.0, on_progress);
    }

    fn emit(&mut self, fraction: f32, on_progress: &mut impl FnMut(f32)) {
        // Rounding can make an estimate go slightly backwards; never let the
        // reported value regress and never exceed 1.0.
        let fraction = fraction.clamp(self.last, 1.0);
        if fraction > self.last + 0.001 || (fraction >= 1.0 && self.last < 1.0) {
            self.last = fraction;
            on_progress(fraction);
        }
    }
}

fn estimate_output_samples(
    input: &format::context::Input,
    target_rate: u32,
    channels: u16,
) -> Option<usize> {
    if input.duration() <= 0 || channels == 0 {
        return None;
    }

    let seconds = input.duration() as f64 / f64::from(ffmpeg_next::ffi::AV_TIME_BASE);
    if !seconds.is_finite() || seconds <= 0.0 {
        return None;
    }

    let values = (seconds * f64::from(target_rate) * f64::from(channels)).ceil();
    if !values.is_finite() || values <= 0.0 {
        return None;
    }

    // Reserve at most ~256 MiB worth of f32 values up front. The vector may
    // grow beyond this, but this avoids a bogus duration requesting a huge
    // allocation before decoding starts.
    Some((values as usize).min(64 * 1024 * 1024))
}

fn drain_audio_frames(
    decoder: &mut codec::decoder::Audio,
    state: &mut ResampleState,
    output: &mut Vec<f32>,
    cancel: Option<&AtomicBool>,
) -> Result<bool, MediaError> {
    let mut frame = frame::Audio::empty();
    let mut progressed = false;

    loop {
        if is_cancelled(cancel) {
            return Err(MediaError::Cancelled);
        }
        match decoder.receive_frame(&mut frame) {
            Ok(()) => {
                progressed = true;
                state.push(&mut frame, output)?;
            }
            Err(ref error) if is_again(error) => break,
            Err(ffmpeg_next::Error::Eof) => break,
            Err(error) => return Err(error.into()),
        }
    }

    Ok(progressed)
}

struct ResampleState {
    target_rate: u32,
    decoder_rate: u32,
    channels: u16,
    layout: ChannelLayout,
    resampler: Option<software::resampling::Context>,
    out: frame::Audio,
    out_capacity: usize,
}

impl ResampleState {
    fn new(target_rate: u32, decoder_channels: u16, decoder_rate: u32) -> Self {
        let layout = ChannelLayout::default(i32::from(decoder_channels));

        Self {
            target_rate,
            decoder_rate,
            channels: decoder_channels,
            layout,
            resampler: None,
            out: frame::Audio::empty(),
            out_capacity: 0,
        }
    }

    fn push(&mut self, frame: &mut frame::Audio, output: &mut Vec<f32>) -> Result<(), MediaError> {
        let frame_layout = frame.channel_layout();
        let frame_channels = frame_layout.channels();
        if frame_channels <= 0 {
            return Err(MediaError::Decode(
                "decoded audio frame has no channels".into(),
            ));
        }

        if self.resampler.is_none() {
            self.channels = frame_channels as u16;
            self.layout = if frame_layout.is_empty() {
                ChannelLayout::default(frame_channels)
            } else {
                frame_layout
            };
        } else if frame_channels as u16 != self.channels {
            return Err(MediaError::Decode(
                "channel count changed in the middle of the audio stream".into(),
            ));
        }

        // Older/simple demuxers may leave the layout unspecified even though
        // the channel count is valid; give libswresample a concrete layout.
        if frame.channel_layout() != self.layout {
            frame.set_channel_layout(self.layout);
        }

        let mut source_rate = frame.rate();
        if source_rate == 0 {
            source_rate = self.decoder_rate;
            frame.set_rate(source_rate);
        }
        if source_rate == 0 {
            return Err(MediaError::Decode(
                "decoded audio frame has no sample rate".into(),
            ));
        }

        if let Some(resampler) = self.resampler.as_ref()
            && resampler.input().rate != source_rate
        {
            return Err(MediaError::Resample(
                "sample rate changed in the middle of the audio stream".into(),
            ));
        }

        let input_samples = frame.samples();
        if input_samples == 0 {
            return Ok(());
        }
        if frame.format() == Sample::None {
            return Err(MediaError::Decode(
                "decoded audio frame has no sample format".into(),
            ));
        }
        if frame.planes() == 0 {
            return Err(MediaError::Decode(
                "decoded audio frame has no sample planes".into(),
            ));
        }

        let channels = usize::from(self.channels);
        let capacity = resample_capacity(input_samples, source_rate, self.target_rate, channels)?;

        if self.out.planes() == 0
            || self.out_capacity < capacity
            || self.out.format() != Sample::F32(Type::Packed)
        {
            self.out = frame::Audio::new(Sample::F32(Type::Packed), capacity, self.layout);
            self.out_capacity = capacity;
            if self.out.planes() == 0 {
                return Err(MediaError::Resample(
                    "failed to allocate the resampler output frame".into(),
                ));
            }
        }

        self.out.set_samples(capacity);
        self.out.set_rate(self.target_rate);
        self.out.set_channel_layout(self.layout);

        if self.resampler.is_none() {
            let resampler = software::resampling::Context::get(
                frame.format(),
                self.layout,
                source_rate,
                Sample::F32(Type::Packed),
                self.layout,
                self.target_rate,
            )
            .map_err(|error| MediaError::Resample(error.to_string()))?;
            self.resampler = Some(resampler);
        }

        {
            let resampler = self.resampler.as_mut().expect("resampler was just set");
            resampler
                .run(frame, &mut self.out)
                .map_err(|error| MediaError::Resample(error.to_string()))?;
        }

        self.copy_output(output)
    }

    fn flush(&mut self, output: &mut Vec<f32>) -> Result<(), MediaError> {
        if self.resampler.is_none() {
            return Ok(());
        }
        if self.out.planes() == 0 || self.out_capacity == 0 {
            return Ok(());
        }

        // libswresample buffers a small amount for rate conversion; flush it
        // in bounded iterations.
        for _ in 0..1024 {
            self.out.set_samples(self.out_capacity);
            self.out.set_rate(self.target_rate);
            self.out.set_channel_layout(self.layout);

            let delay = {
                let resampler = self.resampler.as_mut().expect("checked above");
                resampler
                    .flush(&mut self.out)
                    .map_err(|error| MediaError::Resample(error.to_string()))?
            };

            let produced = self.out.samples();
            if produced == 0 {
                break;
            }

            self.copy_output(output)?;

            if produced < self.out_capacity && delay.is_none() {
                break;
            }
        }

        Ok(())
    }

    fn copy_output(&mut self, output: &mut Vec<f32>) -> Result<(), MediaError> {
        if self.out.format() != Sample::F32(Type::Packed) {
            return Err(MediaError::Resample(
                "resampler produced an unexpected sample format".into(),
            ));
        }

        let produced = self.out.samples();
        if produced == 0 {
            return Ok(());
        }

        let channels = usize::from(self.channels);
        let count = produced
            .checked_mul(channels)
            .ok_or_else(|| MediaError::Resample("resampled frame size overflowed".into()))?;

        let plane = self.out.plane::<f32>(0);
        if count > plane.len() {
            return Err(MediaError::Resample(
                "resampler produced a frame larger than its buffer".into(),
            ));
        }

        output.extend_from_slice(&plane[..count]);
        Ok(())
    }
}

fn resample_capacity(
    input_samples: usize,
    source_rate: u32,
    target_rate: u32,
    channels: usize,
) -> Result<usize, MediaError> {
    if source_rate == 0 || target_rate == 0 || channels == 0 {
        return Err(MediaError::Resample(
            "invalid sample rate or channel count".into(),
        ));
    }

    let numerator = (input_samples as u64)
        .checked_mul(u64::from(target_rate))
        .ok_or_else(|| MediaError::Resample("resampler size estimate overflowed".into()))?;
    let denominator = u64::from(source_rate);
    let scaled = numerator
        .checked_add(denominator - 1)
        .ok_or_else(|| MediaError::Resample("resampler size estimate overflowed".into()))?
        / denominator;
    let capacity = scaled
        .checked_add(64)
        .ok_or_else(|| MediaError::Resample("resampler size estimate overflowed".into()))?;

    let total = capacity.saturating_mul(channels as u64);
    if total > MAX_RESAMPLED_VALUES as u64 {
        return Err(MediaError::Resample(format!(
            "resampled frame would require {total} samples, exceeding the safety limit"
        )));
    }

    Ok(capacity as usize)
}

/// Writes interleaved `f32` samples to a 32-bit IEEE-float WAV file.
pub fn write_wav_f32(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    samples: &[f32],
) -> Result<(), MediaError> {
    validate_wav_args(sample_rate, channels, samples.len())?;

    let spec = hound::WavSpec {
        channels,
        sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };

    let mut writer = hound::WavWriter::create(path, spec).map_err(from_hound)?;
    for &sample in samples {
        writer.write_sample(sample).map_err(from_hound)?;
    }
    writer.finalize().map_err(from_hound)?;

    Ok(())
}

/// Writes interleaved `f32` samples to a 16-bit integer PCM WAV file.
///
/// Values are clamped to `[-1.0, 1.0]`; non-finite values become silence.
pub fn write_wav_pcm16(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    samples: &[f32],
) -> Result<(), MediaError> {
    validate_wav_args(sample_rate, channels, samples.len())?;

    let spec = hound::WavSpec {
        channels,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };

    let mut writer = hound::WavWriter::create(path, spec).map_err(from_hound)?;
    for &sample in samples {
        let value = if sample.is_finite() {
            (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16
        } else {
            0
        };
        writer.write_sample(value).map_err(from_hound)?;
    }
    writer.finalize().map_err(from_hound)?;

    Ok(())
}

pub(crate) fn validate_wav_args(
    sample_rate: u32,
    channels: u16,
    sample_count: usize,
) -> Result<(), MediaError> {
    if sample_rate == 0 {
        return Err(MediaError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "sample rate must be greater than zero",
        )));
    }
    if channels == 0 {
        return Err(MediaError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "channel count must be greater than zero",
        )));
    }
    if !sample_count.is_multiple_of(usize::from(channels)) {
        return Err(MediaError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "sample count is not a multiple of the channel count",
        )));
    }

    Ok(())
}
