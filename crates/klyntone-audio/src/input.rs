//! Input capture, software monitoring and WAV recording.
//!
//! The capture callback is allocation-free, lock-free and non-blocking.  It
//! downmixes the device channels to one or two interleaved f32 channels, updates
//! the input meters, pushes frames into an SPSC recording ring and, when
//! monitoring is enabled, into an SPSC monitor ring.  Full rings drop frames and
//! bump an overflow counter instead of waiting.
//!
//! A dedicated writer thread drains the recording ring into a 32-bit float WAV
//! with [`hound`].  [`InputEngine::start`] never panics when no input device is
//! available; it returns [`AudioError::NoInputDevice`] and the application can
//! keep running without input.
//!
//! # Monitoring
//!
//! The monitor consumer returned by [`InputEngine::start`] is handed to
//! [`crate::AudioEngine::start_with_monitor`].  The output callback drains it at
//! unity gain (adjustable through
//! [`crate::EngineHandle::set_monitor_gain_db`]).  The two streams run on
//! independent device clocks and may use different rates; this module performs
//! no resampling and no latency compensation.  Keep input and output at the same
//! rate and compensate the round-trip delay in the application.

use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, FromSample, Sample, SampleFormat, SizedSample, StreamConfig, SupportedStreamConfig,
};
use parking_lot::Mutex;
use rtrb::{Consumer, Producer, RingBuffer};

use crate::AudioError;
use crate::engine::{checked_default_host, choose_buffer_size, device_name};

/// Meter decay applied once per capture callback.
const PEAK_DECAY: f32 = 0.9;
/// Recording ring capacity in f32 samples (about 5.5 s of stereo at 48 kHz).
const RECORD_RING_CAPACITY: usize = 1 << 19;
/// Monitor ring capacity in f32 samples (about 170 ms of stereo at 48 kHz).
///
/// Keeping this short bounds the worst-case monitoring latency when the output
/// stream stalls; excess input is dropped rather than queued indefinitely.
const MONITOR_RING_CAPACITY: usize = 1 << 14;
/// Samples fetched from the recording ring per writer iteration.
const WRITER_BLOCK_SAMPLES: usize = 4096;
/// Idle poll interval of the writer thread.
const WRITER_IDLE_SLEEP: Duration = Duration::from_millis(2);
/// Grace period after `stop_recording` so an in-flight callback can finish.
const WRITER_STOP_GRACE: Duration = Duration::from_millis(20);

/// Requested input configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputConfig {
    /// Input device name as returned by [`crate::list_input_devices`].
    ///
    /// `None` or an empty string selects the default input device.
    pub device_name: Option<String>,
    /// Requested sample rate.  `0` asks for the device default.
    pub sample_rate: u32,
    /// Preferred callback buffer size.  `0` asks for the device default.
    pub buffer_size: u32,
    /// Capture channel count, clamped to 1 or 2.
    pub channels: u16,
}

impl Default for InputConfig {
    fn default() -> Self {
        Self {
            device_name: None,
            sample_rate: 48_000,
            buffer_size: 512,
            channels: 2,
        }
    }
}

/// Configuration actually negotiated with the input device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputStatus {
    pub device_name: String,
    /// Actual device sample rate, which may differ from the requested one.
    pub sample_rate: u32,
    /// Captured/monitored channel count: 1 or 2.  Devices with more physical
    /// channels are reduced to the first two.
    pub channels: u16,
    /// Fixed callback buffer size, or `0` if the backend chose its own default.
    pub buffer_size: u32,
}

/// Result of a finished recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingResult {
    pub path: PathBuf,
    /// Sample rate written to the WAV header (the input device rate).
    pub sample_rate: u32,
    /// Interleaved channel count written to the WAV header (1 or 2).
    pub channels: u16,
    /// Number of frames successfully written.
    pub frames: u64,
}

/// Opaque consumer for the live monitor ring.
///
/// Pass it to [`crate::AudioEngine::start_with_monitor`].  It is intentionally
/// single-consumer and is not `Clone`; the output stream owns it.
pub struct MonitorConsumer {
    consumer: Consumer<f32>,
    channels: u16,
}

impl MonitorConsumer {
    pub(crate) fn new(consumer: Consumer<f32>, channels: u16) -> Self {
        Self { consumer, channels }
    }

    /// Interleaved channel count of the monitor samples (1 or 2).
    pub fn channels(&self) -> u16 {
        self.channels
    }

    /// Pop one complete frame.  Returns `None` on underrun without blocking.
    ///
    /// Checking `slots()` before popping keeps the producer/consumer frame
    /// aligned: a partially written frame is treated as an underrun.
    pub(crate) fn next_frame(&mut self) -> Option<(f32, f32)> {
        let channels = self.channels.max(1) as usize;
        if self.consumer.slots() < channels {
            return None;
        }
        let left = self.consumer.pop().ok()?;
        if channels == 1 {
            Some((left, left))
        } else {
            let right = self.consumer.pop().ok()?;
            Some((left, right))
        }
    }
}

/// Running input stream.  Keep it alive for as long as capture is wanted.
///
/// Dropping the engine stops the stream, disables recording and wakes the
/// writer thread (which finalizes the WAV it was writing, if any).
pub struct InputEngine {
    status: InputStatus,
    shared: Arc<InputShared>,
    _stream: cpal::Stream,
}

impl InputEngine {
    /// Open an input device and start its callback.
    ///
    /// The device is chosen by [`InputConfig::device_name`] or defaults to the
    /// host default input.  The engine prefers F32, then I16/U16 and falls back
    /// to other common integer/float formats.  It tries the requested sample
    /// rate before the device default.  The requested buffer size is clamped to
    /// the supported range.  [`InputStatus`] reports the negotiated values.
    ///
    /// Returns [`AudioError::NoInputDevice`] when no usable device exists and
    /// never panics for a missing device.
    pub fn start(config: InputConfig) -> Result<(Self, InputHandle, MonitorConsumer), AudioError> {
        let host = checked_default_host().ok_or(AudioError::NoInputDevice)?;
        let device = select_input_device(
            &host,
            config
                .device_name
                .as_deref()
                .filter(|name| !name.is_empty()),
        )?;
        let device_name = device_name(&device);
        let target_channels = config.channels.clamp(1, 2);
        let plans = input_plans(&device, &config, target_channels)?;

        let mut last_error = None;
        for plan in &plans {
            let device_channels = plan.config.channels;
            if device_channels == 0 {
                continue;
            }
            let actual_channels = target_channels.min(device_channels).max(1);

            let (record_producer, record_consumer) = RingBuffer::new(RECORD_RING_CAPACITY);
            let (monitor_producer, monitor_consumer) = RingBuffer::new(MONITOR_RING_CAPACITY);
            let shared = Arc::new(InputShared::new(
                record_consumer,
                plan.config.sample_rate,
                actual_channels,
            ));
            let state = InputCallbackState::new(
                shared.clone(),
                record_producer,
                monitor_producer,
                device_channels,
                actual_channels,
            );

            match open_input_stream(&device, plan, state) {
                Ok(stream) => {
                    if let Err(error) = stream.play() {
                        last_error = Some(AudioError::StreamPlay(error.to_string()));
                        continue;
                    }

                    let status = InputStatus {
                        device_name: device_name.clone(),
                        sample_rate: plan.config.sample_rate,
                        channels: actual_channels,
                        buffer_size: plan.reported_buffer_size(),
                    };
                    tracing::info!(
                        target: "klyntone_audio",
                        device = %status.device_name,
                        sample_rate = status.sample_rate,
                        channels = status.channels,
                        device_channels,
                        buffer_size = status.buffer_size,
                        format = ?plan.sample_format,
                        "audio input stream started"
                    );

                    let handle = InputHandle {
                        shared: shared.clone(),
                    };
                    let monitor = MonitorConsumer::new(monitor_consumer, actual_channels);
                    return Ok((
                        Self {
                            status,
                            shared,
                            _stream: stream,
                        },
                        handle,
                        monitor,
                    ));
                }
                Err(error) => {
                    tracing::warn!(
                        target: "klyntone_audio",
                        %error,
                        "could not open audio input stream, trying next configuration"
                    );
                    last_error = Some(error);
                }
            }
        }

        Err(last_error.unwrap_or_else(|| {
            AudioError::DeviceConfig("no usable input configuration".to_string())
        }))
    }

    /// The negotiated device configuration.
    pub fn status(&self) -> &InputStatus {
        &self.status
    }
}

impl Drop for InputEngine {
    fn drop(&mut self) {
        // Serialise with start/stop so a recording cannot be re-enabled after
        // the stream has gone away.  Wake a writer that may still be polling;
        // the writer always finalizes its file on exit.
        let _control = self.shared.recording_ctl.lock();
        self.shared.recording.store(false, Ordering::Release);
        self.shared.record_stop.store(true, Ordering::Release);
    }
}

/// Cloneable control/query handle for a running [`InputEngine`].
///
/// The handle is `Send + Sync`.  Recording control is serialised internally;
/// query methods use atomics and never block the capture callback.
#[derive(Clone)]
pub struct InputHandle {
    shared: Arc<InputShared>,
}

impl InputHandle {
    /// Enable or disable software monitoring.
    ///
    /// The capture callback only fills the monitor ring while this is true, so
    /// an engine started with a monitor consumer stays silent until monitoring
    /// is enabled.  Enable monitoring after the output stream is running: if
    /// nothing drains the monitor ring it fills and drops input, and monitoring
    /// starts with a backlog.  Latency compensation is the application's
    /// responsibility.
    pub fn set_monitoring(&self, enabled: bool) {
        self.shared.monitoring.store(enabled, Ordering::Release);
    }

    pub fn is_monitoring(&self) -> bool {
        self.shared.monitoring.load(Ordering::Acquire)
    }

    /// Start recording to a 32-bit float WAV at the input device rate.
    ///
    /// Missing parent directories are created.  Returns
    /// [`AudioError::RecordingAlreadyActive`] if a recording is running.
    /// File-system errors are returned immediately and also stored for
    /// [`InputHandle::record_error`].
    pub fn start_recording(&self, path: PathBuf) -> Result<(), AudioError> {
        let mut control = self.shared.recording_ctl.lock();
        if control.writer.is_some() {
            return Err(AudioError::RecordingAlreadyActive);
        }
        let Some(mut consumer) = control.consumer.take() else {
            return Err(self.recording_error(
                "recording ring is unavailable because a previous writer thread was lost"
                    .to_string(),
            ));
        };

        // Discard anything left by a previous session so the new file starts at
        // the first frame captured after this call.
        while consumer.pop().is_ok() {}

        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            control.consumer = Some(consumer);
            return Err(self.recording_error(format!(
                "could not create recording directory {}: {error}",
                parent.display()
            )));
        }

        let spec = hound::WavSpec {
            channels: self.shared.channels,
            sample_rate: self.shared.sample_rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let writer = match hound::WavWriter::create(&path, spec) {
            Ok(writer) => writer,
            Err(error) => {
                control.consumer = Some(consumer);
                let _ = std::fs::remove_file(&path);
                return Err(self.recording_error(format!(
                    "could not create WAV file {}: {error}",
                    path.display()
                )));
            }
        };

        self.shared.writer.frames.store(0, Ordering::Release);
        *self.shared.writer.error.lock() = None;
        self.shared.overflow_samples.store(0, Ordering::Relaxed);
        self.shared.record_stop.store(false, Ordering::Release);
        control.path = Some(path.clone());

        let job = WriterJob {
            consumer,
            writer,
            channels: self.shared.channels,
            stop: self.shared.record_stop.clone(),
            recording: self.shared.recording.clone(),
            shared: self.shared.writer.clone(),
            scratch: vec![0.0; WRITER_BLOCK_SAMPLES],
        };

        // Enable capture before the thread starts so no early frames are lost.
        self.shared.recording.store(true, Ordering::Release);
        match thread::Builder::new()
            .name("klyntone-audio-recorder".to_string())
            .spawn(move || job.run())
        {
            Ok(writer) => {
                control.writer = Some(writer);
                Ok(())
            }
            Err(error) => {
                self.shared.recording.store(false, Ordering::Release);
                control.path = None;
                let _ = std::fs::remove_file(&path);
                Err(self
                    .recording_error(format!("could not start recording writer thread: {error}")))
            }
        }
    }

    /// Stop the active recording, wait for the writer to finish and return the
    /// final file information.
    ///
    /// Returns [`AudioError::RecordingNotActive`] when nothing is recording.
    /// Write/finalize failures are returned here and are also available from
    /// [`InputHandle::record_error`].
    pub fn stop_recording(&self) -> Result<RecordingResult, AudioError> {
        let mut control = self.shared.recording_ctl.lock();
        let Some(writer) = control.writer.take() else {
            return Err(AudioError::RecordingNotActive);
        };

        self.shared.recording.store(false, Ordering::Release);
        self.shared.record_stop.store(true, Ordering::Release);
        let path = control.path.take().unwrap_or_default();

        match writer.join() {
            Ok(outcome) => {
                control.consumer = Some(outcome.consumer);
                match outcome.result {
                    Ok(()) => Ok(RecordingResult {
                        path,
                        sample_rate: self.shared.sample_rate,
                        channels: self.shared.channels,
                        frames: outcome.frames,
                    }),
                    Err(message) => Err(AudioError::Recording(message)),
                }
            }
            Err(_) => {
                let message = "recording writer thread panicked".to_string();
                *self.shared.writer.error.lock() = Some(message.clone());
                Err(AudioError::Recording(message))
            }
        }
    }

    pub fn is_recording(&self) -> bool {
        self.shared.recording.load(Ordering::Acquire)
    }

    /// Frames the writer has successfully written so far.  Lags capture by at
    /// most one writer batch (a few milliseconds).
    pub fn recorded_frames(&self) -> u64 {
        self.shared.writer.frames.load(Ordering::Acquire)
    }

    /// Last capture block's peak level per channel, linear (0..=1 or above).
    ///
    /// The value decays by 10% per callback, like the output meter.
    pub fn input_peak(&self) -> (f32, f32) {
        (
            f32::from_bits(self.shared.peak_left.load(Ordering::Relaxed)),
            f32::from_bits(self.shared.peak_right.load(Ordering::Relaxed)),
        )
    }

    /// Last recording error, or `None`.  Cleared when a recording starts.
    pub fn record_error(&self) -> Option<String> {
        self.shared.writer.error.lock().clone()
    }

    /// Samples dropped because a ring was full (recording plus monitoring).
    pub fn overflow_samples(&self) -> u64 {
        self.shared.overflow_samples.load(Ordering::Relaxed)
    }

    /// Number of input errors reported by cpal since startup.
    pub fn stream_error_count(&self) -> u64 {
        self.shared.stream_errors.load(Ordering::Relaxed)
    }

    /// Sample rate negotiated with the input device.
    pub fn sample_rate(&self) -> u32 {
        self.shared.sample_rate
    }

    /// Captured/monitored channel count (1 or 2).
    pub fn channels(&self) -> u16 {
        self.shared.channels
    }

    fn recording_error(&self, message: String) -> AudioError {
        *self.shared.writer.error.lock() = Some(message.clone());
        AudioError::Recording(message)
    }
}

struct InputShared {
    sample_rate: u32,
    channels: u16,
    recording: Arc<AtomicBool>,
    record_stop: Arc<AtomicBool>,
    monitoring: AtomicBool,
    peak_left: AtomicU32,
    peak_right: AtomicU32,
    overflow_samples: AtomicU64,
    stream_errors: AtomicU64,
    writer: Arc<WriterShared>,
    recording_ctl: Mutex<RecordingControl>,
}

impl InputShared {
    fn new(record_consumer: Consumer<f32>, sample_rate: u32, channels: u16) -> Self {
        Self {
            sample_rate: sample_rate.max(1),
            channels: channels.clamp(1, 2),
            recording: Arc::new(AtomicBool::new(false)),
            record_stop: Arc::new(AtomicBool::new(false)),
            monitoring: AtomicBool::new(false),
            peak_left: AtomicU32::new(0.0_f32.to_bits()),
            peak_right: AtomicU32::new(0.0_f32.to_bits()),
            overflow_samples: AtomicU64::new(0),
            stream_errors: AtomicU64::new(0),
            writer: Arc::new(WriterShared::new()),
            recording_ctl: Mutex::new(RecordingControl {
                consumer: Some(record_consumer),
                writer: None,
                path: None,
            }),
        }
    }
}

#[derive(Default)]
struct RecordingControl {
    /// Present while idle; moved into the writer thread while recording.
    consumer: Option<Consumer<f32>>,
    writer: Option<JoinHandle<WriterOutcome>>,
    path: Option<PathBuf>,
}

struct WriterShared {
    frames: AtomicU64,
    error: Mutex<Option<String>>,
}

impl WriterShared {
    fn new() -> Self {
        Self {
            frames: AtomicU64::new(0),
            error: Mutex::new(None),
        }
    }
}

struct WriterOutcome {
    consumer: Consumer<f32>,
    frames: u64,
    result: Result<(), String>,
}

/// Per-stream capture state.  Created on the control thread and moved into the
/// cpal callback; everything it needs is preallocated.
struct InputCallbackState {
    shared: Arc<InputShared>,
    record: Producer<f32>,
    monitor: Producer<f32>,
    device_channels: usize,
    target_channels: usize,
}

impl InputCallbackState {
    fn new(
        shared: Arc<InputShared>,
        record: Producer<f32>,
        monitor: Producer<f32>,
        device_channels: u16,
        target_channels: u16,
    ) -> Self {
        Self {
            shared,
            record,
            monitor,
            device_channels: device_channels as usize,
            target_channels: target_channels.clamp(1, 2) as usize,
        }
    }

    /// Convert and route one device buffer.  Must not allocate, lock, log or
    /// block.
    fn process<T>(&mut self, data: &[T])
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        if data.is_empty() || self.device_channels == 0 {
            return;
        }
        let frames = data.len() / self.device_channels;
        if frames == 0 {
            return;
        }

        let recording = self.shared.recording.load(Ordering::Relaxed);
        let monitoring = self.shared.monitoring.load(Ordering::Relaxed);
        let target = self.target_channels;
        let mut peak_left = 0.0_f32;
        let mut peak_right = 0.0_f32;
        let mut dropped = 0_u64;
        let mut frame_values = [0.0_f32; 2];

        for frame in 0..frames {
            let base = frame * self.device_channels;
            // Only the first two device channels are used; a mono device is
            // duplicated.  Non-finite samples are sanitised to silence.
            let left = sanitise(f32::from_sample(data[base]));
            let right = if self.device_channels > 1 {
                sanitise(f32::from_sample(data[base + 1]))
            } else {
                left
            };

            peak_left = peak_left.max(left.abs());
            peak_right = peak_right.max(right.abs());

            if target == 1 {
                frame_values[0] = 0.5 * (left + right);
                if recording {
                    dropped += push_frame(&mut self.record, &frame_values, 1);
                }
                if monitoring {
                    dropped += push_frame(&mut self.monitor, &frame_values, 1);
                }
            } else {
                frame_values[0] = left;
                frame_values[1] = right;
                if recording {
                    dropped += push_frame(&mut self.record, &frame_values, 2);
                }
                if monitoring {
                    dropped += push_frame(&mut self.monitor, &frame_values, 2);
                }
            }
        }

        if dropped > 0 {
            self.shared
                .overflow_samples
                .fetch_add(dropped, Ordering::Relaxed);
        }

        let previous_left = f32::from_bits(self.shared.peak_left.load(Ordering::Relaxed));
        let previous_right = f32::from_bits(self.shared.peak_right.load(Ordering::Relaxed));
        let peak_left = peak_left.max(previous_left * PEAK_DECAY);
        let peak_right = peak_right.max(previous_right * PEAK_DECAY);
        self.shared
            .peak_left
            .store(peak_left.to_bits(), Ordering::Relaxed);
        self.shared
            .peak_right
            .store(peak_right.to_bits(), Ordering::Relaxed);
    }
}

/// Push one complete interleaved frame, dropping it whole when the ring cannot
/// take every sample.  Returns the number of dropped samples.
fn push_frame(producer: &mut Producer<f32>, frame: &[f32; 2], channels: usize) -> u64 {
    if producer.slots() < channels {
        return channels as u64;
    }

    // The slots check above guarantees both pushes succeed: rtrb is SPSC and
    // this is the only producer.
    for sample in frame.iter().take(channels) {
        let _ = producer.push(*sample);
    }
    0
}

#[inline]
fn sanitise(sample: f32) -> f32 {
    if sample.is_finite() { sample } else { 0.0 }
}

/// Writer-thread job: drain the recording ring into a float WAV.
struct WriterJob {
    consumer: Consumer<f32>,
    writer: hound::WavWriter<BufWriter<File>>,
    channels: u16,
    stop: Arc<AtomicBool>,
    recording: Arc<AtomicBool>,
    shared: Arc<WriterShared>,
    scratch: Vec<f32>,
}

impl WriterJob {
    fn run(self) -> WriterOutcome {
        let Self {
            mut consumer,
            mut writer,
            channels,
            stop,
            recording,
            shared,
            mut scratch,
        } = self;
        let channels = channels.clamp(1, 2) as usize;
        let mut frames = 0_u64;
        let mut error: Option<String> = None;
        let mut final_drain = false;

        'write: loop {
            if !final_drain && stop.load(Ordering::Acquire) {
                // Let a callback that already started finish its buffer before
                // the last drain, so the file ends at the stop boundary.
                thread::sleep(WRITER_STOP_GRACE);
                final_drain = true;
            }

            let available = consumer.slots();
            if available >= channels {
                let take = (available.min(scratch.len()) / channels) * channels;
                let mut got = 0;
                for slot in &mut scratch[..take] {
                    match consumer.pop() {
                        Ok(sample) => {
                            *slot = sample;
                            got += 1;
                        }
                        Err(_) => break,
                    }
                }
                let got = (got / channels) * channels;

                if got > 0 {
                    let written = scratch[..got]
                        .iter()
                        .try_for_each(|sample| writer.write_sample(*sample));
                    match written {
                        Ok(()) => {
                            frames = frames.saturating_add((got / channels) as u64);
                            shared.frames.store(frames, Ordering::Release);
                        }
                        Err(write_error) => {
                            error = Some(format!("WAV write failed: {write_error}"));
                            recording.store(false, Ordering::Release);
                            break 'write;
                        }
                    }
                }
                continue;
            }

            if final_drain {
                break;
            }
            thread::sleep(WRITER_IDLE_SLEEP);
        }

        if let Err(finalize_error) = writer.finalize() {
            let message = format!("could not finalize WAV file: {finalize_error}");
            error = Some(match error {
                Some(existing) => format!("{existing}; {message}"),
                None => message,
            });
        }

        if let Some(message) = &error {
            *shared.error.lock() = Some(message.clone());
        }

        WriterOutcome {
            consumer,
            frames,
            result: error.map_or(Ok(()), Err),
        }
    }
}

/// Build the input stream and move the callback state into it.
fn open_input_stream(
    device: &cpal::Device,
    plan: &InputPlan,
    state: InputCallbackState,
) -> Result<cpal::Stream, AudioError> {
    let result = match plan.sample_format {
        SampleFormat::F32 => build_input_stream::<f32>(device, plan.config, state),
        SampleFormat::I16 => build_input_stream::<i16>(device, plan.config, state),
        SampleFormat::U16 => build_input_stream::<u16>(device, plan.config, state),
        SampleFormat::I32 => build_input_stream::<i32>(device, plan.config, state),
        SampleFormat::U32 => build_input_stream::<u32>(device, plan.config, state),
        SampleFormat::F64 => build_input_stream::<f64>(device, plan.config, state),
        SampleFormat::I24 => build_input_stream::<cpal::I24>(device, plan.config, state),
        SampleFormat::U24 => build_input_stream::<cpal::U24>(device, plan.config, state),
        SampleFormat::I8 => build_input_stream::<i8>(device, plan.config, state),
        SampleFormat::U8 => build_input_stream::<u8>(device, plan.config, state),
        other => {
            return Err(AudioError::DeviceConfig(format!(
                "unsupported input sample format {other:?}"
            )));
        }
    };

    result.map_err(|error| AudioError::StreamBuild(error.to_string()))
}

fn build_input_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut state: InputCallbackState,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let errors = state.shared.clone();
    device.build_input_stream::<T, _, _>(
        config,
        move |data, _info| state.process(data),
        move |_error| {
            // Backend error path: stay allocation-free and lock-free; the app
            // can poll the counter.
            errors.stream_errors.fetch_add(1, Ordering::Relaxed);
        },
        None,
    )
}

/// One way of opening the input device.  Plans are tried in order so a rejected
/// buffer size or rate can fall back without user intervention.
#[derive(Debug, Clone, Copy)]
struct InputPlan {
    config: StreamConfig,
    sample_format: SampleFormat,
}

impl InputPlan {
    fn reported_buffer_size(&self) -> u32 {
        match self.config.buffer_size {
            BufferSize::Fixed(frames) => frames,
            BufferSize::Default => 0,
        }
    }
}

fn select_input_device(
    host: &cpal::Host,
    wanted: Option<&str>,
) -> Result<cpal::Device, AudioError> {
    let Some(wanted) = wanted else {
        return host.default_input_device().ok_or(AudioError::NoInputDevice);
    };

    let devices = host
        .input_devices()
        .map_err(|error| AudioError::DeviceConfig(error.to_string()))?;
    let mut case_insensitive = None;
    for device in devices {
        let actual = device_name(&device);
        if actual == wanted {
            return Ok(device);
        }
        if case_insensitive.is_none() && actual.eq_ignore_ascii_case(wanted) {
            case_insensitive = Some(device);
        }
    }

    case_insensitive.ok_or(AudioError::NoInputDevice)
}

/// Input sample formats the engine knows how to read, best first.
fn input_sample_format_rank(format: SampleFormat) -> Option<u8> {
    match format {
        SampleFormat::F32 => Some(0),
        SampleFormat::I16 => Some(1),
        SampleFormat::U16 => Some(2),
        SampleFormat::I32 => Some(3),
        SampleFormat::F64 => Some(4),
        SampleFormat::U32 => Some(5),
        SampleFormat::I24 => Some(6),
        SampleFormat::U24 => Some(7),
        SampleFormat::I8 => Some(8),
        SampleFormat::U8 => Some(9),
        _ => None,
    }
}

/// Prefer exactly the requested width, then wider devices, then mono.
fn input_channel_rank(channels: u16, target: u16) -> u8 {
    if target >= 2 {
        match channels {
            2 => 0,
            3..=u16::MAX => 1,
            1 => 2,
            _ => 3,
        }
    } else {
        match channels {
            1 => 0,
            2 => 1,
            3..=u16::MAX => 2,
            _ => 3,
        }
    }
}

fn input_plans(
    device: &cpal::Device,
    requested: &InputConfig,
    target_channels: u16,
) -> Result<Vec<InputPlan>, AudioError> {
    let mut plans = Vec::new();

    if requested.sample_rate > 0
        && let Some(config) =
            preferred_input_config_at(device, requested.sample_rate, target_channels)
    {
        plans.extend(input_plans_for(config, requested.buffer_size));
    }

    match device.default_input_config() {
        Ok(default) => {
            if input_sample_format_rank(default.sample_format()).is_some() {
                plans.extend(input_plans_for(default, requested.buffer_size));
            } else if let Some(config) =
                preferred_input_config_at(device, default.sample_rate(), target_channels)
            {
                plans.extend(input_plans_for(config, requested.buffer_size));
            }
        }
        Err(error) => {
            if plans.is_empty() {
                return Err(AudioError::DeviceConfig(error.to_string()));
            }
        }
    }

    if plans.is_empty() {
        return Err(AudioError::DeviceConfig(
            "device exposes no usable input configuration".to_string(),
        ));
    }

    let mut unique: Vec<InputPlan> = Vec::with_capacity(plans.len());
    for plan in plans {
        if !unique.iter().any(|existing| {
            existing.config == plan.config && existing.sample_format == plan.sample_format
        }) {
            unique.push(plan);
        }
    }
    Ok(unique)
}

/// Pick the preferred format/channel combination at a fixed sample rate.
fn preferred_input_config_at(
    device: &cpal::Device,
    sample_rate: u32,
    target_channels: u16,
) -> Option<SupportedStreamConfig> {
    let ranges = device.supported_input_configs().ok()?;
    let mut best: Option<(u8, u8, SupportedStreamConfig)> = None;

    for range in ranges {
        let Some(config) = range.try_with_sample_rate(sample_rate) else {
            continue;
        };
        let Some(format_rank) = input_sample_format_rank(config.sample_format()) else {
            continue;
        };
        let channel_rank = input_channel_rank(config.channels(), target_channels);

        let better = match &best {
            None => true,
            Some((best_format, best_channels, _)) => {
                (format_rank, channel_rank) < (*best_format, *best_channels)
            }
        };
        if better {
            best = Some((format_rank, channel_rank, config));
        }
    }

    best.map(|(_, _, config)| config)
}

/// Turn a negotiated configuration into one or two plans (fixed buffer first,
/// then the backend default as a retry).
fn input_plans_for(config: SupportedStreamConfig, requested_buffer: u32) -> Vec<InputPlan> {
    let (buffer_size, _) = choose_buffer_size(*config.buffer_size(), requested_buffer);
    let sample_format = config.sample_format();
    let mut stream_config = config.config();
    stream_config.buffer_size = buffer_size;

    let mut plans = vec![InputPlan {
        config: stream_config,
        sample_format,
    }];

    if matches!(buffer_size, BufferSize::Fixed(_)) {
        let mut fallback = stream_config;
        fallback.buffer_size = BufferSize::Default;
        plans.push(InputPlan {
            config: fallback,
            sample_format,
        });
    }

    plans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "klyntone-audio-input-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn capture_state(
        target: u16,
        device_channels: u16,
        capacity: usize,
    ) -> (
        Arc<InputShared>,
        InputCallbackState,
        Consumer<f32>,
        Consumer<f32>,
    ) {
        let (record_producer, record_consumer) = RingBuffer::new(capacity);
        let (monitor_producer, monitor_consumer) = RingBuffer::new(capacity);
        let shared = Arc::new(InputShared::new(record_consumer, 48_000, target));
        let record_consumer = shared
            .recording_ctl
            .lock()
            .consumer
            .take()
            .expect("test recording consumer");
        let state = InputCallbackState::new(
            shared.clone(),
            record_producer,
            monitor_producer,
            device_channels,
            target,
        );
        (shared, state, record_consumer, monitor_consumer)
    }

    fn drain(consumer: &mut Consumer<f32>) -> Vec<f32> {
        let mut samples = Vec::new();
        while let Ok(sample) = consumer.pop() {
            samples.push(sample);
        }
        samples
    }

    #[test]
    fn input_handle_is_clone_send_sync() {
        fn assert_traits<T: Clone + Send + Sync>() {}
        assert_traits::<InputHandle>();
    }

    #[test]
    fn input_config_defaults_are_stereo_48k() {
        let config = InputConfig::default();
        assert_eq!(config.channels, 2);
        assert_eq!(config.sample_rate, 48_000);
        assert_eq!(config.buffer_size, 512);
        assert!(config.device_name.is_none());
    }

    #[test]
    fn input_sample_format_preferences_put_f32_first() {
        assert_eq!(input_sample_format_rank(SampleFormat::F32), Some(0));
        assert!(
            input_sample_format_rank(SampleFormat::I16)
                > input_sample_format_rank(SampleFormat::F32)
        );
        assert!(
            input_sample_format_rank(SampleFormat::U16)
                > input_sample_format_rank(SampleFormat::I16)
        );
        assert_eq!(input_sample_format_rank(SampleFormat::DsdU8), None);
    }

    #[test]
    fn stereo_input_downmixes_to_mono() {
        let (shared, mut state, mut record, _monitor) = capture_state(1, 2, 64);
        shared.recording.store(true, Ordering::Release);

        state.process(&[0.5_f32, -0.5, 0.25, 0.75]);

        assert_eq!(drain(&mut record), vec![0.0, 0.5]);
    }

    #[test]
    fn multichannel_input_uses_the_first_two_channels() {
        let (shared, mut state, mut record, _monitor) = capture_state(2, 4, 64);
        shared.recording.store(true, Ordering::Release);

        state.process(&[
            0.1_f32, 0.2, 9.0, -9.0, // first frame, channels 3-4 ignored
            0.3, 0.4, -9.0, 9.0, // second frame
        ]);

        assert_eq!(drain(&mut record), vec![0.1, 0.2, 0.3, 0.4]);
    }

    #[test]
    fn mono_input_is_duplicated_to_stereo() {
        let (shared, mut state, mut record, _monitor) = capture_state(2, 1, 64);
        shared.recording.store(true, Ordering::Release);

        state.process(&[0.2_f32, -0.1]);

        assert_eq!(drain(&mut record), vec![0.2, 0.2, -0.1, -0.1]);
    }

    #[test]
    fn i16_input_is_converted_to_float() {
        let (shared, mut state, mut record, _monitor) = capture_state(2, 2, 64);
        shared.recording.store(true, Ordering::Release);

        state.process(&[i16::MAX, 0, i16::MIN, 0]);

        let samples = drain(&mut record);
        assert_eq!(samples.len(), 4);
        assert!((samples[0] - 1.0).abs() < 1e-4);
        assert_eq!(samples[1], 0.0);
        assert!((samples[2] + 1.0).abs() < 1e-6);
        assert_eq!(samples[3], 0.0);
    }

    #[test]
    fn peaks_follow_the_input_and_decay_between_blocks() {
        let (_shared, mut state, _record, _monitor) = capture_state(2, 2, 64);

        state.process(&[0.5_f32, -0.25, 0.125, -0.75]);
        let (left, right) = (0.5_f32, 0.75_f32);
        let shared = state.shared.clone();
        assert!((f32::from_bits(shared.peak_left.load(Ordering::Relaxed)) - left).abs() < 1e-6);
        assert!((f32::from_bits(shared.peak_right.load(Ordering::Relaxed)) - right).abs() < 1e-6);

        state.process(&[0.0_f32; 4]);
        assert!(
            (f32::from_bits(shared.peak_left.load(Ordering::Relaxed)) - left * PEAK_DECAY).abs()
                < 1e-6
        );
        assert!(
            (f32::from_bits(shared.peak_right.load(Ordering::Relaxed)) - right * PEAK_DECAY).abs()
                < 1e-6
        );
    }

    #[test]
    fn non_finite_input_never_reaches_the_rings() {
        let (shared, mut state, mut record, _monitor) = capture_state(2, 2, 64);
        shared.recording.store(true, Ordering::Release);

        state.process(&[f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.5]);

        assert_eq!(drain(&mut record), vec![0.0, 0.0, 0.0, 0.5]);
        let (left, right) = (
            f32::from_bits(shared.peak_left.load(Ordering::Relaxed)),
            f32::from_bits(shared.peak_right.load(Ordering::Relaxed)),
        );
        assert!((left - 0.0).abs() < 1e-6);
        assert!((right - 0.5).abs() < 1e-6);
    }

    #[test]
    fn full_recording_ring_drops_frames_and_counts_overflow() {
        let (shared, mut state, mut record, _monitor) = capture_state(2, 2, 4);
        shared.recording.store(true, Ordering::Release);

        // Capacity is four samples (two stereo frames); eight samples arrive.
        state.process(&[0.1_f32, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8]);

        assert_eq!(drain(&mut record), vec![0.1, 0.2, 0.3, 0.4]);
        assert_eq!(shared.overflow_samples.load(Ordering::Relaxed), 4);
    }

    #[test]
    fn monitoring_only_fills_the_ring_when_enabled() {
        let (shared, mut state, _record, mut monitor) = capture_state(2, 2, 64);

        state.process(&[0.2_f32, 0.3]);
        assert!(drain(&mut monitor).is_empty());

        shared.monitoring.store(true, Ordering::Release);
        state.process(&[0.4_f32, 0.5]);
        assert_eq!(drain(&mut monitor), vec![0.4, 0.5]);
    }

    #[test]
    fn writer_thread_writes_a_float_wav() {
        let dir = temp_dir("writer");
        let path = dir.join("nested").join("take.wav");
        let (mut producer, consumer) = RingBuffer::new(2_048);
        let shared = Arc::new(InputShared::new(consumer, 44_100, 1));
        let handle = InputHandle { shared };

        handle.start_recording(path.clone()).unwrap();
        let frames = 480_u32;
        for frame in 0..frames {
            let sample = (frame as f32 * 0.05).sin() * 0.5;
            producer.push(sample).unwrap();
        }
        let result = handle.stop_recording().unwrap();

        assert_eq!(result.path, path);
        assert_eq!(result.sample_rate, 44_100);
        assert_eq!(result.channels, 1);
        assert_eq!(result.frames, u64::from(frames));
        assert!(handle.record_error().is_none());
        assert!(!handle.is_recording());

        let mut reader = hound::WavReader::open(&path).unwrap();
        let spec = reader.spec();
        assert_eq!(spec.sample_rate, 44_100);
        assert_eq!(spec.channels, 1);
        assert_eq!(spec.bits_per_sample, 32);
        assert_eq!(spec.sample_format, hound::SampleFormat::Float);

        let written: Vec<f32> = reader.samples::<f32>().map(|s| s.unwrap()).collect();
        assert_eq!(written.len() as u32, frames);
        for (index, sample) in written.iter().enumerate() {
            let expected = (index as f32 * 0.05).sin() * 0.5;
            assert!(
                (sample - expected).abs() < 1e-6,
                "frame {index}: {sample} != {expected}"
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recording_control_rejects_invalid_state_transitions() {
        let dir = temp_dir("transitions");
        let path = dir.join("take.wav");
        let (_producer, consumer) = RingBuffer::new(64);
        let shared = Arc::new(InputShared::new(consumer, 48_000, 2));
        let handle = InputHandle { shared };

        assert!(matches!(
            handle.stop_recording(),
            Err(AudioError::RecordingNotActive)
        ));

        handle.start_recording(path.clone()).unwrap();
        assert!(handle.is_recording());
        assert!(matches!(
            handle.start_recording(path.clone()),
            Err(AudioError::RecordingAlreadyActive)
        ));
        handle.stop_recording().unwrap();
        assert!(!handle.is_recording());
        assert!(matches!(
            handle.stop_recording(),
            Err(AudioError::RecordingNotActive)
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recording_create_errors_are_reported() {
        let dir = temp_dir("create-error");
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, b"not a directory").unwrap();
        let (_producer, consumer) = RingBuffer::new(64);
        let shared = Arc::new(InputShared::new(consumer, 48_000, 2));
        let handle = InputHandle { shared };

        let error = handle
            .start_recording(blocker.join("nested").join("take.wav"))
            .unwrap_err();
        assert!(matches!(error, AudioError::Recording(_)));
        assert!(handle.record_error().is_some());
        assert!(!handle.is_recording());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Manual check against a real input device.  Silence is acceptable; only
    /// the negotiated header values are asserted.
    #[test]
    #[ignore = "requires an audio input device; run manually"]
    fn manual_record_default_input_for_one_second() {
        let dir = temp_dir("manual");
        let path = dir.join("manual.wav");
        let (engine, handle, _monitor) = match InputEngine::start(InputConfig::default()) {
            Ok(started) => started,
            Err(error) => {
                eprintln!("no input device available, skipping manual test: {error}");
                return;
            }
        };
        eprintln!("recording from {:?}", engine.status());

        handle.start_recording(path.clone()).unwrap();
        thread::sleep(Duration::from_secs(1));
        let result = handle.stop_recording().unwrap();

        assert!(path.exists());
        assert_eq!(result.sample_rate, engine.status().sample_rate);
        assert_eq!(result.channels, engine.status().channels);
        assert!(result.frames > 0, "no input frames were captured");

        let reader = hound::WavReader::open(&path).unwrap();
        assert_eq!(reader.spec().sample_rate, engine.status().sample_rate);
        assert_eq!(reader.spec().channels, engine.status().channels);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
