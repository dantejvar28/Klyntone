//! Reusable, thread-safe microphone capture for the Klyntone AI agent.
//!
//! Used by both Speech-to-Text and Hum-to-MIDI workflows. Opens a `cpal` input
//! device (matching an optional preferred device name or falling back to the
//! system default), downmixes multi-channel audio to mono `f32` in real time,
//! updates an atomic smoothed RMS level for UI metering, and caps recorded
//! samples at `max_duration_secs` to bound memory usage.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use cpal::Sample;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, FromSample, SampleFormat, SizedSample, StreamConfig, SupportedStreamConfig,
};
use parking_lot::Mutex;

/// Maximum pre-allocated capture duration (in seconds) when reserving buffer
/// capacity upfront to avoid allocations inside the real-time audio callback.
const MAX_PREALLOC_SECS: usize = 60;

/// Fast attack factor for UI meter smoothing.
const LEVEL_ATTACK_ALPHA: f32 = 0.6;

/// Smooth release decay factor for UI meter smoothing.
const LEVEL_RELEASE_DECAY: f32 = 0.85;

/// Common sample rates tried if a device's default input config is unusable.
const FALLBACK_SAMPLE_RATES: &[u32] = &[48_000, 44_100, 16_000, 32_000, 22_050, 96_000];

/// Intended consumer for a voice capture session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapturePurpose {
    SpeechToText,
    HumToMidi,
}

/// Mono `f32` audio buffer returned when a [`VoiceCaptureHandle`] stops.
#[derive(Debug, Clone)]
pub struct CapturedAudio {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub duration_secs: f32,
    pub purpose: CapturePurpose,
}

/// Active microphone capture session.
///
/// Dropping the handle (or calling [`VoiceCaptureHandle::stop`]) drops the
/// underlying `cpal::Stream` before touching the recorded buffer.
pub struct VoiceCaptureHandle {
    // Field order matters: `stream` is declared before `shared` so an implicit
    // drop tears down the audio stream before dropping shared state.
    stream: cpal::Stream,
    device_name: String,
    purpose: CapturePurpose,
    sample_rate: u32,
    live_level_bits: Arc<AtomicU32>,
    shared: Arc<SharedCaptureState>,
}

impl std::fmt::Debug for VoiceCaptureHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VoiceCaptureHandle")
            .field("purpose", &self.purpose)
            .field("sample_rate", &self.sample_rate)
            .field("elapsed_secs", &self.elapsed_secs())
            .field("is_limit_reached", &self.is_limit_reached())
            .finish()
    }
}

impl VoiceCaptureHandle {
    /// Open an input stream and begin capturing mono `f32` audio.
    ///
    /// Selects `preferred_device` if present and available (exact match first,
    /// then ASCII case-insensitive), falling back to the host's default input
    /// device when `preferred_device` is `None`/empty or cannot be found.
    pub fn start(
        preferred_device: Option<&str>,
        purpose: CapturePurpose,
        max_duration_secs: f32,
    ) -> Result<Self, String> {
        if !max_duration_secs.is_finite() || max_duration_secs <= 0.0 {
            return Err("max_duration_secs must be finite and greater than zero".to_string());
        }

        let host = checked_default_host()
            .ok_or_else(|| "no audio host backend is available".to_string())?;
        let device = select_input_device(&host, preferred_device)?;
        let selected_name = device_name(&device);
        let candidates = collect_candidate_configs(&device)?;

        let mut last_error = None;
        for candidate in candidates {
            let sample_rate = candidate.sample_rate();
            let channels = candidate.channels();
            let sample_format = candidate.sample_format();
            if sample_rate == 0 || channels == 0 {
                continue;
            }

            let base_config = candidate.config();
            let mut configs_to_try = vec![base_config];
            if !matches!(base_config.buffer_size, BufferSize::Default) {
                let mut fallback = base_config;
                fallback.buffer_size = BufferSize::Default;
                configs_to_try.push(fallback);
            }

            for stream_config in configs_to_try {
                let max_samples = compute_max_samples(sample_rate, max_duration_secs);
                let live_level_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
                let shared = Arc::new(SharedCaptureState::new(
                    sample_rate,
                    max_samples,
                    live_level_bits.clone(),
                ));

                match open_capture_stream(
                    &device,
                    stream_config,
                    sample_format,
                    channels as usize,
                    shared.clone(),
                ) {
                    Ok(stream) => {
                        if let Err(err) = stream.play() {
                            last_error = Some(format!("failed to start audio input stream: {err}"));
                            continue;
                        }

                        tracing::info!(
                            device = %selected_name,
                            sample_rate,
                            channels,
                            ?sample_format,
                            ?purpose,
                            max_duration_secs,
                            "voice capture stream started"
                        );

                        return Ok(Self {
                            stream,
                            device_name: selected_name,
                            purpose,
                            sample_rate,
                            live_level_bits,
                            shared,
                        });
                    }
                    Err(err) => {
                        tracing::debug!(
                            device = %selected_name,
                            sample_rate,
                            channels,
                            ?sample_format,
                            %err,
                            "voice capture stream config rejected, trying fallback"
                        );
                        last_error = Some(err);
                    }
                }
            }
        }

        Err(last_error
            .unwrap_or_else(|| format!("no usable input configuration for '{selected_name}'")))
    }

    /// Return the purpose configured when capture started.
    #[allow(dead_code)]
    pub fn purpose(&self) -> CapturePurpose {
        self.purpose
    }

    /// Name of the active audio input device capturing audio.
    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    /// Lists available audio input device names on the current host.
    pub fn list_input_devices() -> Vec<String> {
        let Some(host) = checked_default_host() else {
            return Vec::new();
        };
        let Ok(devices) = host.input_devices() else {
            return Vec::new();
        };
        let mut names: Vec<String> = devices.map(|d| device_name(&d)).collect();
        names.sort();
        names.dedup();
        names
    }

    /// Smoothed RMS input level in `0.0..=1.0` for live UI metering.
    pub fn live_level(&self) -> f32 {
        let level = f32::from_bits(self.live_level_bits.load(Ordering::Relaxed));
        if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Seconds of audio captured so far.
    pub fn elapsed_secs(&self) -> f32 {
        let samples = self.shared.recorded_samples.load(Ordering::Acquire);
        samples as f32 / self.sample_rate.max(1) as f32
    }

    /// Whether the recording buffer has reached `max_duration_secs`.
    pub fn is_limit_reached(&self) -> bool {
        self.shared.limit_reached.load(Ordering::Acquire)
    }

    /// Stop the audio stream cleanly and return the captured mono audio.
    pub fn stop(self) -> CapturedAudio {
        let Self {
            stream,
            device_name: _,
            purpose,
            sample_rate,
            live_level_bits: _,
            shared,
        } = self;

        // Drop the stream before touching the buffer so no audio callback can
        // remain active while we drain the samples.
        drop(stream);

        let samples = std::mem::take(&mut *shared.samples.lock());
        let duration_secs = if sample_rate > 0 {
            samples.len() as f32 / sample_rate as f32
        } else {
            0.0
        };

        let error_count = shared.stream_errors.load(Ordering::Relaxed);
        if error_count > 0 {
            tracing::warn!(error_count, "voice capture stream reported backend errors");
        }

        CapturedAudio {
            samples,
            sample_rate,
            duration_secs,
            purpose,
        }
    }
}

struct SharedCaptureState {
    samples: Mutex<Vec<f32>>,
    max_samples: usize,
    recorded_samples: AtomicUsize,
    limit_reached: AtomicBool,
    live_level_bits: Arc<AtomicU32>,
    stream_errors: AtomicU64,
}

impl SharedCaptureState {
    fn new(sample_rate: u32, max_samples: usize, live_level_bits: Arc<AtomicU32>) -> Self {
        let prealloc_cap =
            max_samples.min((sample_rate as usize).saturating_mul(MAX_PREALLOC_SECS));
        Self {
            samples: Mutex::new(Vec::with_capacity(prealloc_cap)),
            max_samples,
            recorded_samples: AtomicUsize::new(0),
            limit_reached: AtomicBool::new(false),
            live_level_bits,
            stream_errors: AtomicU64::new(0),
        }
    }

    /// Process one interleaved callback buffer in real time without blocking.
    fn process_input<T>(&self, data: &[T], channels: usize)
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        if data.is_empty() || channels == 0 || data.len() < channels {
            return;
        }

        let Some(mut buffer) = self.samples.try_lock() else {
            return;
        };

        let remaining = self.max_samples.saturating_sub(buffer.len());
        if remaining == 0 {
            self.limit_reached.store(true, Ordering::Release);
            update_smoothed_level(&self.live_level_bits, 0.0);
            return;
        }

        let start = buffer.len();
        append_downmixed_mono_f32(data, channels, &mut buffer, remaining);
        let end = buffer.len();

        self.recorded_samples.store(end, Ordering::Release);
        if end >= self.max_samples {
            self.limit_reached.store(true, Ordering::Release);
        }

        let block_rms = compute_rms_level(&buffer[start..end]);
        update_smoothed_level(&self.live_level_bits, block_rms);
    }
}

/// Convert interleaved multi-channel samples into a mono `f32` vector.
///
/// Non-finite values are sanitised to `0.0`. Trailing samples that do not form
/// a complete frame are ignored, and `channels == 0` yields an empty vector.
#[cfg(test)]
pub fn downmix_interleaved_to_mono_f32<T>(samples: &[T], channels: usize) -> Vec<f32>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    if channels == 0 || samples.len() < channels {
        return Vec::new();
    }
    let frame_count = samples.len() / channels;
    let mut out = Vec::with_capacity(frame_count);
    append_downmixed_mono_f32(samples, channels, &mut out, frame_count);
    out
}

/// Compute the root-mean-square level of a mono `f32` buffer, normalised to `0.0..=1.0`.
///
/// Returns `0.0` for an empty slice. Non-finite samples are treated as `0.0`.
pub fn compute_rms_level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }

    let mut sum_sq = 0.0_f64;
    for &sample in samples {
        let clean = sanitise(sample) as f64;
        sum_sq += clean * clean;
    }

    let rms = (sum_sq / samples.len() as f64).sqrt() as f32;
    if rms.is_finite() {
        rms.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn append_downmixed_mono_f32<T>(
    samples: &[T],
    channels: usize,
    out: &mut Vec<f32>,
    max_frames: usize,
) where
    T: SizedSample,
    f32: FromSample<T>,
{
    if channels == 0 || max_frames == 0 || samples.len() < channels {
        return;
    }

    if channels == 1 {
        for &sample in samples.iter().take(max_frames) {
            out.push(sanitise(f32::from_sample(sample)));
        }
        return;
    }

    let inv_channels = 1.0 / (channels as f32);
    for frame in samples.chunks_exact(channels).take(max_frames) {
        let mut sum = 0.0_f32;
        for &sample in frame {
            sum += sanitise(f32::from_sample(sample));
        }
        out.push(sum * inv_channels);
    }
}

#[inline]
fn sanitise(sample: f32) -> f32 {
    if sample.is_finite() { sample } else { 0.0 }
}

fn update_smoothed_level(target: &AtomicU32, block_rms: f32) {
    let incoming = if block_rms.is_finite() {
        block_rms.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let prev = sanitise(f32::from_bits(target.load(Ordering::Relaxed))).clamp(0.0, 1.0);
    let smoothed = if incoming >= prev {
        prev + (incoming - prev) * LEVEL_ATTACK_ALPHA
    } else {
        prev * LEVEL_RELEASE_DECAY + incoming * (1.0 - LEVEL_RELEASE_DECAY)
    };
    target.store(smoothed.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

fn compute_max_samples(sample_rate: u32, max_duration_secs: f32) -> usize {
    let exact = (sample_rate as f64) * (max_duration_secs as f64);
    if !exact.is_finite() || exact <= 1.0 {
        return 1;
    }
    exact.round().min(usize::MAX as f64) as usize
}

/// Safely initialise the default cpal host without panicking when no backend
/// can be initialised (e.g. headless CI environments).
fn checked_default_host() -> Option<cpal::Host> {
    if let Ok(host) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(cpal::default_host)) {
        return Some(host);
    }

    std::panic::catch_unwind(|| {
        for id in cpal::available_hosts() {
            if let Ok(host) = cpal::host_from_id(id) {
                return Some(host);
            }
        }
        None
    })
    .ok()
    .flatten()
}

fn device_name(device: &cpal::Device) -> String {
    let name = device
        .description()
        .map(|description| description.name().to_string())
        .unwrap_or_else(|_| device.to_string());

    if name.trim().is_empty() {
        "Unknown audio device".to_string()
    } else {
        name
    }
}

fn select_input_device(
    host: &cpal::Host,
    preferred_device: Option<&str>,
) -> Result<cpal::Device, String> {
    let wanted = preferred_device
        .map(str::trim)
        .filter(|name| !name.is_empty());
    if let Some(wanted_name) = wanted {
        match host.input_devices() {
            Ok(devices) => {
                let mut case_insensitive = None;
                for device in devices {
                    let actual = device_name(&device);
                    if actual == wanted_name {
                        return Ok(device);
                    }
                    if case_insensitive.is_none() && actual.eq_ignore_ascii_case(wanted_name) {
                        case_insensitive = Some(device);
                    }
                }
                if let Some(device) = case_insensitive {
                    return Ok(device);
                }
                tracing::warn!(
                    preferred = %wanted_name,
                    "preferred input device not found, falling back to default input device"
                );
            }
            Err(err) => {
                tracing::warn!(
                    preferred = %wanted_name,
                    %err,
                    "failed to enumerate input devices, falling back to default input device"
                );
            }
        }
    }

    host.default_input_device()
        .ok_or_else(|| "no audio input device is available".to_string())
}

fn sample_format_rank(format: SampleFormat) -> Option<u8> {
    match format {
        SampleFormat::F32 => Some(0),
        SampleFormat::I16 => Some(1),
        SampleFormat::U16 => Some(2),
        SampleFormat::I32 => Some(3),
        SampleFormat::F64 => Some(4),
        _ => None,
    }
}

fn channel_count_rank(channels: u16) -> u8 {
    match channels {
        1 => 0,
        2 => 1,
        3..=u16::MAX => 2,
        _ => 3,
    }
}

fn collect_candidate_configs(device: &cpal::Device) -> Result<Vec<SupportedStreamConfig>, String> {
    let mut candidates = Vec::new();
    let mut preferred_rate = None;

    if let Ok(default) = device.default_input_config() {
        preferred_rate = Some(default.sample_rate());
        if sample_format_rank(default.sample_format()).is_some() && default.channels() > 0 {
            candidates.push(default);
        }
    }

    if let Ok(ranges) = device.supported_input_configs() {
        let collected: Vec<_> = ranges.collect();
        let mut ranked: Vec<(u8, u8, SupportedStreamConfig)> = Vec::new();

        let mut rates = Vec::new();
        if let Some(rate) = preferred_rate {
            rates.push(rate);
        }
        for &rate in FALLBACK_SAMPLE_RATES {
            if !rates.contains(&rate) {
                rates.push(rate);
            }
        }

        for rate in rates {
            for range in &collected {
                let Some(config) = range.try_with_sample_rate(rate) else {
                    continue;
                };
                let Some(format_rank) = sample_format_rank(config.sample_format()) else {
                    continue;
                };
                if config.channels() == 0 {
                    continue;
                }
                let ch_rank = channel_count_rank(config.channels());
                ranked.push((format_rank, ch_rank, config));
            }
            if !ranked.is_empty() {
                break;
            }
        }

        ranked.sort_by_key(|(format_rank, ch_rank, _)| (*format_rank, *ch_rank));
        for (_, _, config) in ranked {
            let duplicate = candidates.iter().any(|existing: &SupportedStreamConfig| {
                existing.sample_format() == config.sample_format()
                    && existing.channels() == config.channels()
                    && existing.sample_rate() == config.sample_rate()
            });
            if !duplicate {
                candidates.push(config);
            }
        }
    }

    if candidates.is_empty() {
        return Err("input device exposes no supported stream configuration".to_string());
    }

    Ok(candidates)
}

fn open_capture_stream(
    device: &cpal::Device,
    config: StreamConfig,
    sample_format: SampleFormat,
    channels: usize,
    shared: Arc<SharedCaptureState>,
) -> Result<cpal::Stream, String> {
    match sample_format {
        SampleFormat::F32 => build_capture_stream::<f32>(device, config, channels, shared),
        SampleFormat::I16 => build_capture_stream::<i16>(device, config, channels, shared),
        SampleFormat::U16 => build_capture_stream::<u16>(device, config, channels, shared),
        SampleFormat::I32 => build_capture_stream::<i32>(device, config, channels, shared),
        SampleFormat::F64 => build_capture_stream::<f64>(device, config, channels, shared),
        other => Err(format!("unsupported input sample format {other:?}")),
    }
}

fn build_capture_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    channels: usize,
    shared: Arc<SharedCaptureState>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let error_state = shared.clone();
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data, _info| {
                shared.process_input(data, channels);
            },
            move |_err| {
                error_state.stream_errors.fetch_add(1, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|err| format!("failed to build audio input stream: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmix_mono_f32_passthrough_and_sanitise() {
        let input = [0.25_f32, -0.5, f32::NAN, f32::INFINITY, 0.75];
        let mono = downmix_interleaved_to_mono_f32(&input, 1);
        assert_eq!(mono, vec![0.25, -0.5, 0.0, 0.0, 0.75]);
    }

    #[test]
    fn downmix_stereo_and_multichannel_f32() {
        let stereo = [1.0_f32, -1.0, 0.5, 0.25, -0.4, -0.6];
        let mono = downmix_interleaved_to_mono_f32(&stereo, 2);
        assert_eq!(mono.len(), 3);
        assert!((mono[0] - 0.0).abs() < 1e-6);
        assert!((mono[1] - 0.375).abs() < 1e-6);
        assert!((mono[2] + 0.5).abs() < 1e-6);

        let quad = [1.0_f32, 0.0, 0.5, 0.5, -1.0, -1.0, 0.0, 0.0];
        let mono_quad = downmix_interleaved_to_mono_f32(&quad, 4);
        assert_eq!(mono_quad.len(), 2);
        assert!((mono_quad[0] - 0.5).abs() < 1e-6);
        assert!((mono_quad[1] + 0.5).abs() < 1e-6);
    }

    #[test]
    fn downmix_i16_and_u16_samples() {
        let i16_stereo = [i16::MAX, i16::MAX, 0, 0, i16::MIN, i16::MIN];
        let mono_i16 = downmix_interleaved_to_mono_f32(&i16_stereo, 2);
        assert_eq!(mono_i16.len(), 3);
        assert!((mono_i16[0] - 1.0).abs() < 1e-3);
        assert!(mono_i16[1].abs() < 1e-6);
        assert!((mono_i16[2] + 1.0).abs() < 1e-3);

        let u16_stereo = [u16::MAX, u16::MAX, 32_768_u16, 32_768_u16, 0_u16, 0_u16];
        let mono_u16 = downmix_interleaved_to_mono_f32(&u16_stereo, 2);
        assert_eq!(mono_u16.len(), 3);
        assert!((mono_u16[0] - 1.0).abs() < 1e-3);
        assert!(mono_u16[1].abs() < 1e-3);
        assert!((mono_u16[2] + 1.0).abs() < 1e-3);
    }

    #[test]
    fn downmix_edge_cases_zero_channels_and_partial_frames() {
        let data = [0.2_f32, 0.4, 0.6];
        assert!(downmix_interleaved_to_mono_f32(&data, 0).is_empty());
        assert!(downmix_interleaved_to_mono_f32::<f32>(&[], 2).is_empty());
        assert!(downmix_interleaved_to_mono_f32(&[0.5_f32], 2).is_empty());

        // 3 samples with 2 channels -> 1 complete frame, 1 trailing sample ignored.
        let mono = downmix_interleaved_to_mono_f32(&data, 2);
        assert_eq!(mono.len(), 1);
        assert!((mono[0] - 0.3).abs() < 1e-6);
    }

    #[test]
    fn compute_rms_level_cases() {
        assert_eq!(compute_rms_level(&[]), 0.0);
        assert_eq!(compute_rms_level(&[0.0, 0.0, 0.0]), 0.0);
        assert!((compute_rms_level(&[0.5, 0.5, 0.5, 0.5]) - 0.5).abs() < 1e-6);
        assert!((compute_rms_level(&[-0.5, 0.5, -0.5, 0.5]) - 0.5).abs() < 1e-6);
        assert!((compute_rms_level(&[1.0, -1.0, 1.0, -1.0]) - 1.0).abs() < 1e-6);
        assert_eq!(compute_rms_level(&[2.5, -2.5]), 1.0);

        let with_nan = [f32::NAN, f32::NEG_INFINITY, 0.5, -0.5];
        let expected = (0.5_f32 * 0.5 / 2.0).sqrt();
        assert!((compute_rms_level(&with_nan) - expected).abs() < 1e-6);
    }

    #[test]
    fn shared_state_caps_samples_and_tracks_live_level() {
        let level_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
        let max_samples = compute_max_samples(10, 0.5);
        assert_eq!(max_samples, 5);

        let state = SharedCaptureState::new(10, max_samples, level_bits.clone());

        // First block: 3 stereo frames -> 3 mono samples at 0.5 amplitude.
        state.process_input(&[0.5_f32, 0.5, 0.5, 0.5, 0.5, 0.5], 2);
        assert_eq!(state.recorded_samples.load(Ordering::Acquire), 3);
        assert!(!state.limit_reached.load(Ordering::Acquire));

        let level_after_first = f32::from_bits(level_bits.load(Ordering::Relaxed));
        assert!(level_after_first > 0.2 && level_after_first <= 0.5);

        // Second block: 4 stereo frames, only 2 fit before cap of 5.
        state.process_input(&[0.8_f32, 0.8, 0.8, 0.8, 0.8, 0.8, 0.8, 0.8], 2);
        assert_eq!(state.recorded_samples.load(Ordering::Acquire), 5);
        assert!(state.limit_reached.load(Ordering::Acquire));

        let stored = state.samples.lock();
        assert_eq!(stored.len(), 5);
        assert!((stored[0] - 0.5).abs() < 1e-6);
        assert!((stored[3] - 0.8).abs() < 1e-6);
        assert!((stored[4] - 0.8).abs() < 1e-6);
        drop(stored);

        // Subsequent callbacks after hitting limit do not append and decay meter.
        let level_before_decay = f32::from_bits(level_bits.load(Ordering::Relaxed));
        state.process_input(&[1.0_f32, 1.0], 2);
        assert_eq!(state.recorded_samples.load(Ordering::Acquire), 5);
        let level_after_decay = f32::from_bits(level_bits.load(Ordering::Relaxed));
        assert!(level_after_decay < level_before_decay);
    }

    #[test]
    fn start_rejects_invalid_max_duration() {
        for invalid in [0.0_f32, -1.5, f32::NAN, f32::INFINITY] {
            let result = VoiceCaptureHandle::start(None, CapturePurpose::SpeechToText, invalid);
            assert!(result.is_err());
        }
    }
}
