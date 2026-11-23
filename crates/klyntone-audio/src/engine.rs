//! cpal output stream, transport control and real-time callback.
//!
//! Everything in the callback is allocation-free and lock-free: the mix
//! snapshot is read through [`arc_swap::ArcSwap`], transport state and meters
//! use atomics, and commands arrive through a preallocated
//! [`rtrb::RingBuffer`].  The only lock is on the control side of the command
//! producer.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};

use arc_swap::ArcSwap;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, FromSample, I24, SampleFormat, SizedSample, StreamConfig, SupportedBufferSize,
    SupportedStreamConfig, U24,
};
use parking_lot::Mutex;
use rtrb::{Consumer, Producer, RingBuffer};

use crate::input::MonitorConsumer;
use crate::mix::{MAX_GAIN_DB, MIN_GAIN_DB, db_to_linear, mix_block, soft_limit};
use crate::processor::{MasterProcessor, ProjectProcessor};
use crate::tone::ToneGenerator;
use crate::{AudioError, EngineConfig, EngineStatus, MixSnapshot};

/// Capacity of the transport command queue.
///
/// Transport changes are rare compared to audio callbacks; 256 entries are
/// plenty and are drained at the beginning of every callback.
const COMMAND_CAPACITY: usize = 256;

/// Maximum number of stereo frames rendered per scratch pass.
///
/// Device buffers can be larger than this; the callback simply renders them in
/// several passes, so the scratch buffer never grows and never allocates.
const SCRATCH_FRAMES: usize = 1024;

/// Meter decay applied once per audio callback.
const PEAK_DECAY: f32 = 0.9;

/// Sample formats the engine knows how to write, best first.
///
/// F32 is preferred, then the other common formats.  DSD formats are not
/// supported; a device that only offers DSD will produce [`AudioError::DeviceConfig`].
fn sample_format_rank(format: SampleFormat) -> Option<u8> {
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

fn channel_count_rank(channels: u16) -> u8 {
    match channels {
        2 => 0,
        3..=u16::MAX => 1,
        1 => 2,
        _ => 3,
    }
}

/// One way of opening the device.  Several plans are tried in order so that a
/// rejected buffer size or rate can fall back without user intervention.
#[derive(Debug, Clone, Copy)]
struct OutputPlan {
    config: StreamConfig,
    sample_format: SampleFormat,
}

impl OutputPlan {
    /// 0 means the backend/default buffer size could not be pinned down.
    fn reported_buffer_size(&self) -> u32 {
        match self.config.buffer_size {
            BufferSize::Fixed(frames) => frames,
            BufferSize::Default => 0,
        }
    }
}

/// A transport command sent from the control thread to the audio callback.
///
/// Commands are advisory when the callback is not running; the shared atomics
/// used by [`EngineHandle`] still reflect the latest control intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCommand {
    Play,
    Pause,
    /// Stop playback and reset the playhead to zero.
    Stop,
    /// Move the playhead.  Negative values clamp to zero.
    Seek(i64),
}

/// Internal queue entry.  The sequence number lets the callback ignore commands
/// that were already superseded (the queue is allowed to fill and drop pushes;
/// the atomics always hold the newest intent).
#[derive(Debug, Clone, Copy)]
struct QueuedCommand {
    sequence: u64,
    command: AudioCommand,
}

/// The cpal output stream plus a snapshot of its negotiated configuration.
///
/// The stream starts running as soon as [`AudioEngine::start`] returns; the
/// transport is stopped until [`EngineHandle::play`] is called.
pub struct AudioEngine {
    status: EngineStatus,
    _stream: cpal::Stream,
}

impl AudioEngine {
    /// Open the default output device and start its callback.
    ///
    /// The engine tries to open the device at `config.sample_rate` with the
    /// requested `config.buffer_size`.  If the rate is not supported the device
    /// default configuration is used and
    /// [`EngineStatus::sample_rate`] reports the actual rate.  Snapshots are not
    /// resampled; build them for the reported rate (or resample the PCM first).
    ///
    /// A sample rate or buffer size of `0` means "device default".
    ///
    /// Returns gracefully with [`AudioError::NoOutputDevice`] when the host has
    /// no output device.  The caller can keep running without audio.
    pub fn start(config: EngineConfig) -> Result<(Self, EngineHandle), AudioError> {
        Self::start_with_processor(config, None, None)
    }

    /// Open the default output device and route an optional live monitor signal
    /// through it.
    ///
    /// `monitor` comes from [`crate::InputEngine::start`].  The output callback
    /// drains it once per output frame and adds the samples after the master
    /// stage at unity gain (adjustable with
    /// [`EngineHandle::set_monitor_gain_db`]).  Missing samples are treated as
    /// silence, so an underrun never blocks or allocates.  The input callback
    /// only fills the ring while [`crate::InputHandle::set_monitoring`] is
    /// enabled, so passing a consumer has no audible effect until monitoring is
    /// turned on.
    ///
    /// No latency compensation and no resampling are performed.  Input and
    /// output run on independent device clocks; measuring the round-trip delay
    /// is the application's job.  If the input and output rates differ the
    /// monitor signal plays at the wrong pitch.
    ///
    /// Configuration retries behave like [`AudioEngine::start`].  If an attempt
    /// fails after taking the monitor consumer, later fallback attempts run
    /// without monitoring; this is logged as a warning.
    pub fn start_with_monitor(
        config: EngineConfig,
        monitor: Option<MonitorConsumer>,
    ) -> Result<(Self, EngineHandle), AudioError> {
        Self::start_with_processor(config, monitor, None)
    }

    /// Like [`Self::start_with_monitor`], with an optional real-time master
    /// processor that runs after the mixer and before the master fader.
    pub fn start_with_processor(
        config: EngineConfig,
        monitor: Option<MonitorConsumer>,
        processor: Option<Box<dyn MasterProcessor>>,
    ) -> Result<(Self, EngineHandle), AudioError> {
        Self::start_with_processors(config, monitor, processor, None)
    }

    /// Opens the output device with a complete project processor.
    ///
    /// The processor is responsible for rendering tracks, buses and inserts.
    /// The engine still applies the live master gain and soft limiter.
    pub fn start_with_project_processor(
        config: EngineConfig,
        monitor: Option<MonitorConsumer>,
        processor: Option<Box<dyn ProjectProcessor>>,
    ) -> Result<(Self, EngineHandle), AudioError> {
        Self::start_with_processors(config, monitor, None, processor)
    }

    fn start_with_processors(
        config: EngineConfig,
        monitor: Option<MonitorConsumer>,
        mut processor: Option<Box<dyn MasterProcessor>>,
        mut project_processor: Option<Box<dyn ProjectProcessor>>,
    ) -> Result<(Self, EngineHandle), AudioError> {
        let host = checked_default_host().ok_or(AudioError::NoOutputDevice)?;
        let device = host
            .default_output_device()
            .ok_or(AudioError::NoOutputDevice)?;
        let device_name = device_name(&device);
        let plans = output_plans(&device, &config)?;
        let mut monitor = monitor;

        let mut last_error = None;
        for plan in &plans {
            // Each attempt owns its state so the successful stream reports the
            // rate it really negotiated, even when an earlier plan failed.
            let shared = Arc::new(SharedState::new(plan.config.sample_rate));
            let plan_monitor = monitor.take();
            let has_monitor = plan_monitor.is_some();
            match open_output_stream(
                &device,
                plan,
                shared.clone(),
                plan_monitor,
                processor.take(),
                project_processor.take(),
            ) {
                Ok((stream, producer)) => {
                    if let Err(error) = stream.play() {
                        if has_monitor {
                            tracing::warn!(
                                target: "klyntone_audio",
                                "output stream failed to start; the monitor consumer was consumed and monitoring is unavailable"
                            );
                        }
                        last_error = Some(AudioError::StreamPlay(error.to_string()));
                        continue;
                    }

                    let status = EngineStatus {
                        device_name: device_name.clone(),
                        sample_rate: plan.config.sample_rate,
                        channels: plan.config.channels,
                        buffer_size: plan.reported_buffer_size(),
                    };
                    tracing::info!(
                        target: "klyntone_audio",
                        device = %status.device_name,
                        sample_rate = status.sample_rate,
                        channels = status.channels,
                        buffer_size = status.buffer_size,
                        format = ?plan.sample_format,
                        monitoring = has_monitor,
                        "audio output stream started"
                    );

                    let handle = EngineHandle {
                        shared,
                        commands: Arc::new(Mutex::new(producer)),
                    };
                    return Ok((
                        Self {
                            status,
                            _stream: stream,
                        },
                        handle,
                    ));
                }
                Err(error) => {
                    if has_monitor {
                        tracing::warn!(
                            target: "klyntone_audio",
                            "output stream configuration was rejected; the monitor consumer was consumed and fallback attempts will run without monitoring"
                        );
                    }
                    tracing::warn!(
                        target: "klyntone_audio",
                        %error,
                        "could not open audio output stream, trying next configuration"
                    );
                    last_error = Some(error);
                }
            }
        }

        Err(last_error.unwrap_or_else(|| {
            AudioError::DeviceConfig("no usable output configuration".to_string())
        }))
    }

    /// The negotiated device configuration.
    pub fn status(&self) -> &EngineStatus {
        &self.status
    }
}

/// Cloneable control/query handle for a running [`AudioEngine`].
///
/// The handle is `Send + Sync`.  Transport calls update the shared state
/// immediately (so `is_playing`/`playhead_samples` react without waiting for the
/// audio thread) and enqueue a command for the next callback.  The callback is
/// still the authority on how many frames were actually rendered.
#[derive(Clone)]
pub struct EngineHandle {
    shared: Arc<SharedState>,
    commands: Arc<Mutex<Producer<QueuedCommand>>>,
}

impl EngineHandle {
    /// Start playback from the current playhead.
    pub fn play(&self) {
        let _ = self.send_command(AudioCommand::Play);
    }

    /// Stop rendering the mix but keep the playhead where it is.
    pub fn pause(&self) {
        let _ = self.send_command(AudioCommand::Pause);
    }

    /// Stop playback and reset the playhead to zero.
    pub fn stop(&self) {
        let _ = self.send_command(AudioCommand::Stop);
    }

    /// Move the playhead in samples.  Negative values clamp to zero.
    pub fn seek_samples(&self, samples: i64) {
        let _ = self.send_command(AudioCommand::Seek(samples));
    }

    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Acquire)
    }

    /// Current transport position in frames.
    pub fn playhead_samples(&self) -> i64 {
        self.shared.playhead.load(Ordering::Acquire).max(0)
    }

    /// Set the live master gain in decibels.
    ///
    /// This does not require rebuilding the snapshot.  Values outside
    /// -120..=+24 dB are clamped when rendering; NaN is treated as 0 dB.
    pub fn set_master_gain_db(&self, gain_db: f32) {
        let gain_db = if gain_db.is_nan() {
            0.0
        } else {
            gain_db.clamp(MIN_GAIN_DB, MAX_GAIN_DB)
        };
        self.shared
            .master_gain_db
            .store(gain_db.to_bits(), Ordering::Release);
    }

    /// Set the software-monitoring gain in decibels (default `0.0`, unity).
    ///
    /// The monitor signal is added after the master stage, so this control is
    /// independent of the project master gain.  Values outside
    /// -120..=+24 dB are clamped; NaN is treated as 0 dB.  The output stage
    /// soft-limits the sum, so very loud monitor signals cannot clip.
    pub fn set_monitor_gain_db(&self, gain_db: f32) {
        let gain_db = if gain_db.is_nan() {
            0.0
        } else {
            gain_db.clamp(MIN_GAIN_DB, MAX_GAIN_DB)
        };
        self.shared
            .monitor_gain_db
            .store(gain_db.to_bits(), Ordering::Release);
    }

    /// Last rendered block's peak level per channel, linear (0.0..=1.0).
    ///
    /// The callback stores `max(block_peak, previous * 0.9)` once per buffer, so
    /// the meter decays instead of flickering to zero between reads.  Values
    /// are always finite.
    pub fn master_peak(&self) -> (f32, f32) {
        (
            f32::from_bits(self.shared.peak_left.load(Ordering::Relaxed)),
            f32::from_bits(self.shared.peak_right.load(Ordering::Relaxed)),
        )
    }

    /// Enable or disable the 440 Hz test tone.
    ///
    /// The tone is mixed on top of the snapshot (before master gain) and has a
    /// 10 ms fade in/out.  It is audible even while the transport is stopped.
    pub fn set_test_tone(&self, enabled: bool) {
        self.shared.test_tone.store(enabled, Ordering::Release);
    }

    /// Replace the mix snapshot atomically.
    ///
    /// The snapshot's `master_gain_db` becomes the live master gain.  Call
    /// [`EngineHandle::set_master_gain_db`] afterwards if the user changes the
    /// master gain without rebuilding the snapshot.  The playhead is not
    /// changed.
    ///
    /// The engine does not resample.  If `snapshot.sample_rate` differs from
    /// [`EngineHandle::sample_rate`] a warning is logged and playback will be
    /// pitched/timed incorrectly; resample the PCM or build the snapshot at the
    /// engine rate.
    pub fn load_snapshot(&self, snapshot: Arc<MixSnapshot>) {
        if snapshot.sample_rate != self.shared.sample_rate {
            tracing::warn!(
                target: "klyntone_audio",
                snapshot_rate = snapshot.sample_rate,
                engine_rate = self.shared.sample_rate,
                "mix snapshot sample rate differs from the audio device rate; the engine does not resample"
            );
        }

        let gain_db = if snapshot.master_gain_db.is_nan() {
            0.0
        } else {
            snapshot.master_gain_db.clamp(MIN_GAIN_DB, MAX_GAIN_DB)
        };
        self.shared
            .master_gain_db
            .store(gain_db.to_bits(), Ordering::Release);
        self.shared.snapshot.store(snapshot);
    }

    /// Sample rate the device is actually running at.
    ///
    /// Positions in snapshots must use this rate.
    pub fn sample_rate(&self) -> u32 {
        self.shared.sample_rate
    }

    /// Send an explicit transport command.
    ///
    /// The shared state is updated immediately even if the queue happens to be
    /// full; a full queue returns [`AudioError::CommandQueueFull`] but the
    /// callback still observes the newest state through the shared atomics.
    pub fn send_command(&self, command: AudioCommand) -> Result<(), AudioError> {
        // The mutex serialises sequence allocation with queue insertion, so
        // sequence order always matches queue order.
        let mut commands = self.commands.lock();
        self.apply_control(command);
        let sequence = self
            .shared
            .command_sequence
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        commands
            .push(QueuedCommand { sequence, command })
            .map_err(|_| AudioError::CommandQueueFull)
    }

    /// Number of stream errors reported by cpal since startup.
    ///
    /// Errors are not logged from the audio thread in order to keep it
    /// allocation-free; the application can poll this counter for diagnostics.
    pub fn stream_error_count(&self) -> u64 {
        self.shared.stream_errors.load(Ordering::Relaxed)
    }

    /// True when the optional master processor returned an error.
    pub fn processor_error(&self) -> bool {
        self.shared.processor_error.load(Ordering::Relaxed)
    }

    /// Clears the master-processor error flag.
    pub fn clear_processor_error(&self) {
        self.shared.processor_error.store(false, Ordering::Relaxed);
    }

    fn apply_control(&self, command: AudioCommand) {
        match command {
            AudioCommand::Play => {
                self.shared.playing.store(true, Ordering::Release);
                bump(&self.shared.transport_epoch);
            }
            AudioCommand::Pause => {
                self.shared.playing.store(false, Ordering::Release);
                bump(&self.shared.transport_epoch);
            }
            AudioCommand::Stop => {
                self.shared.playing.store(false, Ordering::Release);
                self.shared.playhead.store(0, Ordering::Release);
                bump(&self.shared.transport_epoch);
                bump(&self.shared.seek_epoch);
            }
            AudioCommand::Seek(samples) => {
                self.shared
                    .playhead
                    .store(samples.max(0), Ordering::Release);
                bump(&self.shared.seek_epoch);
            }
        }
    }
}

fn bump(epoch: &AtomicU64) {
    epoch.fetch_add(1, Ordering::AcqRel);
}

struct SharedState {
    snapshot: ArcSwap<MixSnapshot>,
    sample_rate: u32,
    playing: AtomicBool,
    playhead: AtomicI64,
    /// Bumped when a command changes the position (seek/stop).  The callback
    /// skips publishing its position when this changes during a block.
    seek_epoch: AtomicU64,
    /// Bumped when a command changes play/pause.  Used the same way for
    /// `playing`.
    transport_epoch: AtomicU64,
    /// Sequence number of the newest control operation.  If the callback sees
    /// that it did not receive every queued command, it resynchronises from the
    /// atomics instead.
    command_sequence: AtomicU64,
    master_gain_db: AtomicU32,
    monitor_gain_db: AtomicU32,
    test_tone: AtomicBool,
    peak_left: AtomicU32,
    peak_right: AtomicU32,
    stream_errors: AtomicU64,
    processor_error: AtomicBool,
}

impl SharedState {
    fn new(sample_rate: u32) -> Self {
        let sample_rate = sample_rate.max(1);
        Self {
            snapshot: ArcSwap::from_pointee(MixSnapshot {
                sample_rate,
                ..MixSnapshot::default()
            }),
            sample_rate,
            playing: AtomicBool::new(false),
            playhead: AtomicI64::new(0),
            seek_epoch: AtomicU64::new(0),
            transport_epoch: AtomicU64::new(0),
            command_sequence: AtomicU64::new(0),
            master_gain_db: AtomicU32::new(0.0_f32.to_bits()),
            monitor_gain_db: AtomicU32::new(0.0_f32.to_bits()),
            test_tone: AtomicBool::new(false),
            peak_left: AtomicU32::new(0.0_f32.to_bits()),
            peak_right: AtomicU32::new(0.0_f32.to_bits()),
            stream_errors: AtomicU64::new(0),
            processor_error: AtomicBool::new(false),
        }
    }
}

/// Per-stream state.  Created on the control thread and moved into the cpal
/// callback; everything it needs is preallocated.
struct CallbackState {
    shared: Arc<SharedState>,
    commands: Consumer<QueuedCommand>,
    monitor: Option<MonitorConsumer>,
    processor: Option<Box<dyn MasterProcessor>>,
    project_processor: Option<Box<dyn ProjectProcessor>>,
    tone: ToneGenerator,
    channels: usize,
    last_sequence: u64,
    scratch: [f32; SCRATCH_FRAMES * 2],
}

impl CallbackState {
    #[cfg(test)]
    fn new(
        shared: Arc<SharedState>,
        commands: Consumer<QueuedCommand>,
        channels: usize,
        sample_rate: u32,
    ) -> Self {
        Self::new_with_processor(shared, commands, channels, sample_rate, None, None)
    }

    #[cfg(test)]
    fn new_with_monitor(
        shared: Arc<SharedState>,
        commands: Consumer<QueuedCommand>,
        channels: usize,
        sample_rate: u32,
        monitor: Option<MonitorConsumer>,
    ) -> Self {
        Self::new_with_processor(shared, commands, channels, sample_rate, monitor, None)
    }

    #[cfg(test)]
    fn new_with_processor(
        shared: Arc<SharedState>,
        commands: Consumer<QueuedCommand>,
        channels: usize,
        sample_rate: u32,
        monitor: Option<MonitorConsumer>,
        processor: Option<Box<dyn MasterProcessor>>,
    ) -> Self {
        Self::new_with_processors(
            shared,
            commands,
            channels,
            sample_rate,
            monitor,
            processor,
            None,
        )
    }

    fn new_with_processors(
        shared: Arc<SharedState>,
        commands: Consumer<QueuedCommand>,
        channels: usize,
        sample_rate: u32,
        monitor: Option<MonitorConsumer>,
        processor: Option<Box<dyn MasterProcessor>>,
        project_processor: Option<Box<dyn ProjectProcessor>>,
    ) -> Self {
        Self {
            shared,
            commands,
            monitor,
            processor,
            project_processor,
            tone: ToneGenerator::new(sample_rate),
            channels,
            last_sequence: 0,
            scratch: [0.0; SCRATCH_FRAMES * 2],
        }
    }

    /// Fill one device buffer.  Must not allocate, lock or block.
    fn process<T>(&mut self, data: &mut [T])
    where
        T: SizedSample + FromSample<f32>,
    {
        let channels = self.channels;
        if channels == 0 || data.is_empty() {
            return;
        }

        let transport_epoch = self.shared.transport_epoch.load(Ordering::Acquire);
        let seek_epoch = self.shared.seek_epoch.load(Ordering::Acquire);
        let mut playing = self.shared.playing.load(Ordering::Acquire);
        let mut position = self.shared.playhead.load(Ordering::Acquire).max(0);

        // Drain all pending commands in order, ignoring ones that a later
        // control call has already superseded.
        let mut applied_sequence = self.last_sequence;
        while let Ok(queued) = self.commands.pop() {
            if queued.sequence <= applied_sequence {
                continue;
            }
            match queued.command {
                AudioCommand::Play => playing = true,
                AudioCommand::Pause => playing = false,
                AudioCommand::Stop => {
                    playing = false;
                    position = 0;
                }
                AudioCommand::Seek(samples) => position = samples.max(0),
            }
            applied_sequence = queued.sequence;
        }

        // A full queue can drop a push.  The shared atomics always contain the
        // newest intent, so use them when a sequence number is missing.
        let latest_sequence = self.shared.command_sequence.load(Ordering::Acquire);
        if applied_sequence < latest_sequence {
            playing = self.shared.playing.load(Ordering::Acquire);
            position = self.shared.playhead.load(Ordering::Acquire).max(0);
        }
        self.last_sequence = latest_sequence.max(applied_sequence);

        let tone_enabled = self.shared.test_tone.load(Ordering::Acquire);
        let master_db = f32::from_bits(self.shared.master_gain_db.load(Ordering::Relaxed));
        let master = db_to_linear(master_db);
        let monitor_db = f32::from_bits(self.shared.monitor_gain_db.load(Ordering::Relaxed));
        let monitor_gain = db_to_linear(monitor_db);
        // `load` uses a guard instead of cloning the Arc: the old snapshot is
        // released by the control thread, never deallocated on the audio
        // thread.
        let snapshot = if playing {
            Some(self.shared.snapshot.load())
        } else {
            None
        };
        // While stopped the timeline is frozen, but instrument tracks still need
        // the mix settings (mute, gain, pan) to render live MIDI.  `process_live`
        // deliberately ignores clips, so the snapshot only feeds the live path.
        let live_snapshot = if !playing && self.project_processor.is_some() {
            Some(self.shared.snapshot.load())
        } else {
            None
        };

        let frames = data.len() / channels;
        let mut peak_left = 0.0_f32;
        let mut peak_right = 0.0_f32;
        let mut frame = 0;

        while frame < frames {
            let block = (frames - frame).min(SCRATCH_FRAMES);
            let scratch = &mut self.scratch[..block * 2];
            let tone = &mut self.tone;

            match snapshot.as_ref() {
                Some(snapshot) => {
                    if let Some(project_processor) = self.project_processor.as_mut() {
                        if project_processor
                            .process(
                                snapshot,
                                position.saturating_add(frame as i64),
                                scratch,
                                block,
                            )
                            .is_err()
                        {
                            self.shared.processor_error.store(true, Ordering::Relaxed);
                        }
                    } else {
                        mix_block(
                            snapshot,
                            position.saturating_add(frame as i64),
                            block,
                            scratch,
                        );
                    }
                }
                None => {
                    // Transport stopped: render live instrument input (piano
                    // roll preview, external MIDI keyboard) without clips and
                    // without moving the playhead.  The buffer starts zeroed so
                    // a processor that writes nothing leaves silence.
                    scratch.fill(0.0);
                    if let (Some(project_processor), Some(live_snapshot)) =
                        (self.project_processor.as_mut(), live_snapshot.as_ref())
                        && project_processor
                            .process_live(live_snapshot, position, scratch, block)
                            .is_err()
                    {
                        self.shared.processor_error.store(true, Ordering::Relaxed);
                    }
                }
            }

            if snapshot.is_some()
                && let Some(processor) = self.processor.as_mut()
                && processor.process(scratch, block).is_err()
            {
                self.shared.processor_error.store(true, Ordering::Relaxed);
            }

            for offset in 0..block {
                let tone_sample = tone.next(tone_enabled);
                let mut left = soft_limit((scratch[offset * 2] + tone_sample) * master);
                let mut right = soft_limit((scratch[offset * 2 + 1] + tone_sample) * master);

                // Software monitoring: drain one input frame per output frame.
                // An underrun contributes silence and never blocks.  The input
                // ring and the output stream are not rate-synchronised, so the
                // application owns latency compensation (see the crate docs).
                if let Some(monitor) = self.monitor.as_mut()
                    && let Some((monitor_left, monitor_right)) = monitor.next_frame()
                {
                    left = soft_limit(left + monitor_left * monitor_gain);
                    right = soft_limit(right + monitor_right * monitor_gain);
                }

                scratch[offset * 2] = left;
                scratch[offset * 2 + 1] = right;
                peak_left = peak_left.max(left.abs());
                peak_right = peak_right.max(right.abs());
            }

            for offset in 0..block {
                let left = scratch[offset * 2];
                let right = scratch[offset * 2 + 1];
                let base = (frame + offset) * channels;

                if channels == 1 {
                    data[base] = T::from_sample(0.5 * (left + right));
                } else {
                    data[base] = T::from_sample(left);
                    data[base + 1] = T::from_sample(right);
                    for channel in 2..channels {
                        data[base + channel] = T::EQUILIBRIUM;
                    }
                }
            }

            frame += block;
        }

        let end_position = if playing {
            position.saturating_add(frames as i64)
        } else {
            position
        };

        // If the control thread issued a newer seek/stop (or play/pause) while
        // this block was rendering, its optimistic value wins.  Otherwise the
        // callback publishes the authoritative frame count.
        if self.shared.seek_epoch.load(Ordering::Acquire) == seek_epoch {
            self.shared.playhead.store(end_position, Ordering::Release);
        }
        if self.shared.transport_epoch.load(Ordering::Acquire) == transport_epoch {
            self.shared.playing.store(playing, Ordering::Release);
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

fn open_output_stream(
    device: &cpal::Device,
    plan: &OutputPlan,
    shared: Arc<SharedState>,
    monitor: Option<MonitorConsumer>,
    processor: Option<Box<dyn MasterProcessor>>,
    project_processor: Option<Box<dyn ProjectProcessor>>,
) -> Result<(cpal::Stream, Producer<QueuedCommand>), AudioError> {
    let (producer, consumer) = RingBuffer::new(COMMAND_CAPACITY);
    let state = CallbackState::new_with_processors(
        shared,
        consumer,
        plan.config.channels as usize,
        plan.config.sample_rate,
        monitor,
        processor,
        project_processor,
    );

    let result = match plan.sample_format {
        SampleFormat::F32 => build_stream::<f32>(device, plan.config, state),
        SampleFormat::I16 => build_stream::<i16>(device, plan.config, state),
        SampleFormat::U16 => build_stream::<u16>(device, plan.config, state),
        SampleFormat::I32 => build_stream::<i32>(device, plan.config, state),
        SampleFormat::U32 => build_stream::<u32>(device, plan.config, state),
        SampleFormat::F64 => build_stream::<f64>(device, plan.config, state),
        SampleFormat::I24 => build_stream::<I24>(device, plan.config, state),
        SampleFormat::U24 => build_stream::<U24>(device, plan.config, state),
        SampleFormat::I8 => build_stream::<i8>(device, plan.config, state),
        SampleFormat::U8 => build_stream::<u8>(device, plan.config, state),
        other => {
            return Err(AudioError::DeviceConfig(format!(
                "unsupported sample format {other:?}"
            )));
        }
    };

    result
        .map(|stream| (stream, producer))
        .map_err(|error| AudioError::StreamBuild(error.to_string()))
}

fn build_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut state: CallbackState,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let errors = state.shared.clone();
    device.build_output_stream::<T, _, _>(
        config,
        move |data, _info| state.process(data),
        move |_error| {
            // This runs on the backend's error path.  Keep it allocation-free
            // and lock-free too; the app can poll the counter.
            errors.stream_errors.fetch_add(1, Ordering::Relaxed);
        },
        None,
    )
}

/// Build the ordered list of configurations to try.
fn output_plans(
    device: &cpal::Device,
    requested: &EngineConfig,
) -> Result<Vec<OutputPlan>, AudioError> {
    let mut plans = Vec::new();

    if requested.sample_rate > 0
        && let Some(config) = preferred_config_at(device, requested.sample_rate)
    {
        plans.extend(plans_for(config, requested.buffer_size));
    }

    match device.default_output_config() {
        Ok(default) => {
            if sample_format_rank(default.sample_format()).is_some() {
                plans.extend(plans_for(default, requested.buffer_size));
            } else if let Some(config) = preferred_config_at(device, default.sample_rate()) {
                plans.extend(plans_for(config, requested.buffer_size));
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
            "device exposes no usable output configuration".to_string(),
        ));
    }

    // Remove duplicates while preserving preference order.
    let mut unique: Vec<OutputPlan> = Vec::with_capacity(plans.len());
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
fn preferred_config_at(device: &cpal::Device, sample_rate: u32) -> Option<SupportedStreamConfig> {
    let ranges = device.supported_output_configs().ok()?;
    let mut best: Option<(u8, u8, SupportedStreamConfig)> = None;

    for range in ranges {
        let Some(config) = range.try_with_sample_rate(sample_rate) else {
            continue;
        };
        let Some(format_rank) = sample_format_rank(config.sample_format()) else {
            continue;
        };
        let channel_rank = channel_count_rank(config.channels());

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
fn plans_for(config: SupportedStreamConfig, requested_buffer: u32) -> Vec<OutputPlan> {
    let (buffer_size, _) = choose_buffer_size(*config.buffer_size(), requested_buffer);
    let sample_format = config.sample_format();
    let mut stream_config = config.config();
    stream_config.buffer_size = buffer_size;

    let mut plans = vec![OutputPlan {
        config: stream_config,
        sample_format,
    }];

    if matches!(buffer_size, BufferSize::Fixed(_)) {
        let mut fallback = stream_config;
        fallback.buffer_size = BufferSize::Default;
        plans.push(OutputPlan {
            config: fallback,
            sample_format,
        });
    }

    plans
}

pub(crate) fn choose_buffer_size(
    supported: SupportedBufferSize,
    requested: u32,
) -> (BufferSize, u32) {
    if requested == 0 {
        return (BufferSize::Default, 0);
    }

    match supported {
        SupportedBufferSize::Range { min, max } => {
            let frames = requested.clamp(min, max);
            (BufferSize::Fixed(frames), frames)
        }
        // The backend cannot report its limits; try what the project wants and
        // fall back to `Default` if the stream rejects it.
        SupportedBufferSize::Unknown => (BufferSize::Fixed(requested), requested),
    }
}

pub(crate) fn device_name(device: &cpal::Device) -> String {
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

/// `cpal::default_host` panics when no backend can be initialised (for example
/// a Linux system without ALSA).  Catch that so the application can continue
/// without audio, then try the explicitly advertised hosts.
pub(crate) fn checked_default_host() -> Option<cpal::Host> {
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

/// Enumerate output devices by human-readable name.
///
/// Returns an empty list when no host/device can be queried; this function
/// never panics.
pub fn list_output_devices() -> Vec<String> {
    let Some(host) = checked_default_host() else {
        return Vec::new();
    };

    match host.output_devices() {
        Ok(devices) => collect_device_names(devices),
        Err(error) => {
            tracing::debug!(
                target: "klyntone_audio",
                %error,
                "failed to enumerate output devices"
            );
            Vec::new()
        }
    }
}

/// Enumerate input devices by human-readable name.
///
/// Used by device-selection UIs and by [`crate::InputEngine`] when a device is
/// chosen by name.  Returns an empty list on failure; never panics.
pub fn list_input_devices() -> Vec<String> {
    let Some(host) = checked_default_host() else {
        return Vec::new();
    };

    match host.input_devices() {
        Ok(devices) => collect_device_names(devices),
        Err(error) => {
            tracing::debug!(
                target: "klyntone_audio",
                %error,
                "failed to enumerate input devices"
            );
            Vec::new()
        }
    }
}

fn collect_device_names(devices: impl Iterator<Item = cpal::Device>) -> Vec<String> {
    let mut names = Vec::new();
    for device in devices {
        let name = device_name(&device);
        if !names.iter().any(|existing| existing == &name) {
            names.push(name);
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mix::{ClipMix, TrackMix};
    use std::sync::atomic::AtomicUsize;

    fn test_handle() -> (EngineHandle, Consumer<QueuedCommand>) {
        let shared = Arc::new(SharedState::new(48_000));
        let (producer, consumer) = RingBuffer::new(8);
        (
            EngineHandle {
                shared,
                commands: Arc::new(Mutex::new(producer)),
            },
            consumer,
        )
    }

    #[test]
    fn handle_is_clone_send_sync() {
        fn assert_traits<T: Clone + Send + Sync>() {}
        assert_traits::<EngineHandle>();
    }

    #[test]
    fn transport_queries_update_immediately() {
        let (handle, _consumer) = test_handle();
        assert!(!handle.is_playing());
        assert_eq!(handle.playhead_samples(), 0);

        handle.play();
        assert!(handle.is_playing());

        handle.pause();
        assert!(!handle.is_playing());

        handle.seek_samples(1_234);
        assert_eq!(handle.playhead_samples(), 1_234);

        handle.stop();
        assert!(!handle.is_playing());
        assert_eq!(handle.playhead_samples(), 0);
    }

    #[test]
    fn negative_seek_clamps_to_zero() {
        let (handle, _consumer) = test_handle();
        handle.seek_samples(-42);
        assert_eq!(handle.playhead_samples(), 0);
    }

    #[test]
    fn master_gain_and_snapshot_are_shared() {
        let (handle, _consumer) = test_handle();
        handle.set_master_gain_db(f32::NAN);
        assert_eq!(
            f32::from_bits(handle.shared.master_gain_db.load(Ordering::Acquire)),
            0.0
        );

        let snapshot = Arc::new(MixSnapshot {
            sample_rate: 44_100,
            master_gain_db: -6.0,
            tracks: Vec::new(),
        });
        handle.load_snapshot(snapshot.clone());
        assert_eq!(
            f32::from_bits(handle.shared.master_gain_db.load(Ordering::Acquire)),
            -6.0
        );
        assert_eq!(handle.shared.snapshot.load().sample_rate, 44_100);
    }

    #[test]
    fn full_command_queue_is_reported() {
        let (handle, _consumer) = test_handle();
        let mut saw_full = false;
        for _ in 0..64 {
            if handle.send_command(AudioCommand::Play).is_err() {
                saw_full = true;
                break;
            }
        }
        assert!(saw_full);
        // Optimistic local state is still updated.
        assert!(handle.is_playing());
    }

    #[test]
    fn sample_format_preferences_put_f32_first() {
        let ranks = [
            SampleFormat::F32,
            SampleFormat::I16,
            SampleFormat::U16,
            SampleFormat::I32,
            SampleFormat::F64,
            SampleFormat::U32,
            SampleFormat::I24,
            SampleFormat::U24,
            SampleFormat::I8,
            SampleFormat::U8,
        ];
        let mut previous = None;
        for format in ranks {
            let rank = sample_format_rank(format).unwrap();
            if let Some(previous) = previous {
                assert!(
                    rank > previous,
                    "{format:?} should rank after the previous format"
                );
            }
            previous = Some(rank);
        }
        assert_eq!(sample_format_rank(SampleFormat::DsdU8), None);
    }

    #[test]
    fn stereo_channels_are_preferred() {
        assert_eq!(channel_count_rank(2), 0);
        assert!(channel_count_rank(3) > channel_count_rank(2));
        assert!(channel_count_rank(1) > channel_count_rank(3));
    }

    #[test]
    fn buffer_size_is_clamped_to_supported_range() {
        let (buffer, reported) =
            choose_buffer_size(SupportedBufferSize::Range { min: 64, max: 512 }, 1_024);
        assert_eq!(buffer, BufferSize::Fixed(512));
        assert_eq!(reported, 512);

        let (buffer, reported) = choose_buffer_size(SupportedBufferSize::Unknown, 256);
        assert_eq!(buffer, BufferSize::Fixed(256));
        assert_eq!(reported, 256);

        let (buffer, reported) = choose_buffer_size(SupportedBufferSize::Unknown, 0);
        assert_eq!(buffer, BufferSize::Default);
        assert_eq!(reported, 0);
    }

    #[test]
    fn callback_renders_snapshot_and_advances_playhead() {
        let shared = Arc::new(SharedState::new(48_000));
        let (mut producer, consumer) = RingBuffer::new(8);
        producer
            .push(QueuedCommand {
                sequence: 1,
                command: AudioCommand::Play,
            })
            .unwrap();
        shared.command_sequence.store(1, Ordering::Release);
        shared.playing.store(true, Ordering::Release);

        shared.snapshot.store(Arc::new(MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![crate::TrackMix {
                clips: vec![crate::ClipMix {
                    start: 0,
                    offset: 0,
                    duration: 8,
                    fade_in: 0,
                    fade_out: 0,
                    gain_db: 0.0,
                    volume_envelope: Vec::new(),
                    pan_envelope: Vec::new(),
                    channels: 1,
                    pcm: Arc::new(vec![0.5; 8]),
                }],
                ..crate::TrackMix::default()
            }],
        }));

        let mut state = CallbackState::new(shared.clone(), consumer, 2, 48_000);
        let mut data = [0.0_f32; 8]; // four stereo frames
        state.process(&mut data);

        for frame in data.chunks_exact(2) {
            assert!((frame[0] - 0.5 * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
            assert!((frame[1] - 0.5 * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
        }
        assert_eq!(shared.playhead.load(Ordering::Acquire), 4);
        assert!(shared.playing.load(Ordering::Acquire));
        let (left, right) = {
            (
                f32::from_bits(shared.peak_left.load(Ordering::Relaxed)),
                f32::from_bits(shared.peak_right.load(Ordering::Relaxed)),
            )
        };
        assert!(left > 0.0 && right > 0.0);
    }

    #[test]
    fn callback_paused_emits_silence_and_does_not_advance() {
        let shared = Arc::new(SharedState::new(48_000));
        let (_producer, consumer) = RingBuffer::new(8);
        let mut state = CallbackState::new(shared.clone(), consumer, 2, 48_000);
        let mut data = [1.0_f32; 8];
        state.process(&mut data);
        assert!(data.iter().all(|sample| *sample == 0.0));
        assert_eq!(shared.playhead.load(Ordering::Acquire), 0);
    }

    /// Fake project processor used to check which entry point the callback uses.
    struct LiveTestProcessor {
        clip_calls: Arc<AtomicUsize>,
        live_calls: Arc<AtomicUsize>,
        sample: f32,
    }

    impl ProjectProcessor for LiveTestProcessor {
        fn process(
            &mut self,
            _snapshot: &MixSnapshot,
            _playhead: i64,
            out: &mut [f32],
            frames: usize,
        ) -> Result<(), String> {
            self.clip_calls.fetch_add(1, Ordering::Relaxed);
            out[..frames * 2].fill(self.sample);
            Ok(())
        }

        fn process_live(
            &mut self,
            _snapshot: &MixSnapshot,
            _playhead: i64,
            out: &mut [f32],
            frames: usize,
        ) -> Result<(), String> {
            self.live_calls.fetch_add(1, Ordering::Relaxed);
            out[..frames * 2].fill(self.sample);
            Ok(())
        }
    }

    fn live_test_processor(
        sample: f32,
    ) -> (
        Box<dyn ProjectProcessor>,
        Arc<AtomicUsize>,
        Arc<AtomicUsize>,
    ) {
        let clip_calls = Arc::new(AtomicUsize::new(0));
        let live_calls = Arc::new(AtomicUsize::new(0));
        let processor = LiveTestProcessor {
            clip_calls: Arc::clone(&clip_calls),
            live_calls: Arc::clone(&live_calls),
            sample,
        };
        (Box::new(processor), clip_calls, live_calls)
    }

    fn empty_snapshot() -> Arc<MixSnapshot> {
        Arc::new(MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: Vec::new(),
        })
    }

    #[test]
    fn callback_stopped_renders_project_processor_live_path() {
        let shared = Arc::new(SharedState::new(48_000));
        let (_producer, consumer) = RingBuffer::new(8);
        shared.snapshot.store(empty_snapshot());
        let (processor, clip_calls, live_calls) = live_test_processor(0.25);

        let mut state = CallbackState::new_with_processors(
            shared.clone(),
            consumer,
            2,
            48_000,
            None,
            None,
            Some(processor),
        );
        let mut data = [0.0_f32; 8];
        state.process(&mut data);

        // The live path wrote its samples through the master stage untouched.
        assert!(data.iter().all(|sample| (*sample - 0.25).abs() < 1e-6));
        assert_eq!(live_calls.load(Ordering::Relaxed), 1);
        assert_eq!(clip_calls.load(Ordering::Relaxed), 0);
        // Stopped: the playhead must not move.
        assert_eq!(shared.playhead.load(Ordering::Acquire), 0);
        assert!(!shared.playing.load(Ordering::Acquire));
    }

    #[test]
    fn callback_stopped_without_project_processor_stays_silent() {
        let shared = Arc::new(SharedState::new(48_000));
        let (_producer, consumer) = RingBuffer::new(8);
        let mut state = CallbackState::new(shared.clone(), consumer, 2, 48_000);
        let mut data = [0.5_f32; 8];
        state.process(&mut data);
        assert!(data.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn callback_playing_uses_project_processor_without_live_path() {
        let shared = Arc::new(SharedState::new(48_000));
        let (mut producer, consumer) = RingBuffer::new(8);
        producer
            .push(QueuedCommand {
                sequence: 1,
                command: AudioCommand::Play,
            })
            .unwrap();
        shared.command_sequence.store(1, Ordering::Release);
        shared.playing.store(true, Ordering::Release);
        shared.snapshot.store(empty_snapshot());
        let (processor, clip_calls, live_calls) = live_test_processor(0.25);

        let mut state = CallbackState::new_with_processors(
            shared.clone(),
            consumer,
            2,
            48_000,
            None,
            None,
            Some(processor),
        );
        let mut data = [0.0_f32; 8];
        state.process(&mut data);

        assert!(data.iter().all(|sample| (*sample - 0.25).abs() < 1e-6));
        assert_eq!(clip_calls.load(Ordering::Relaxed), 1);
        assert_eq!(live_calls.load(Ordering::Relaxed), 0);
        assert_eq!(shared.playhead.load(Ordering::Acquire), 4);
    }

    #[test]
    fn callback_accepts_large_device_buffers() {
        let shared = Arc::new(SharedState::new(48_000));
        let (mut producer, consumer) = RingBuffer::new(8);
        producer
            .push(QueuedCommand {
                sequence: 1,
                command: AudioCommand::Play,
            })
            .unwrap();
        shared.command_sequence.store(1, Ordering::Release);
        shared.playing.store(true, Ordering::Release);

        let mut state = CallbackState::new(shared.clone(), consumer, 1, 48_000);
        let mut data = vec![0.0_f32; SCRATCH_FRAMES * 2 + 17];
        state.process(&mut data);
        assert_eq!(shared.playhead.load(Ordering::Acquire), data.len() as i64);
    }

    #[test]
    fn missing_commands_fall_back_to_shared_state() {
        let shared = Arc::new(SharedState::new(48_000));
        let (mut producer, consumer) = RingBuffer::new(8);
        // Simulate a queue that dropped the newest commands: only an old
        // Pause is queued, while the atomics say "playing from 100".
        producer
            .push(QueuedCommand {
                sequence: 1,
                command: AudioCommand::Pause,
            })
            .unwrap();
        shared.command_sequence.store(5, Ordering::Release);
        shared.playing.store(true, Ordering::Release);
        shared.playhead.store(100, Ordering::Release);

        let mut state = CallbackState::new(shared.clone(), consumer, 1, 48_000);
        let mut data = [0.0_f32; 4];
        state.process(&mut data);

        assert!(shared.playing.load(Ordering::Acquire));
        assert_eq!(shared.playhead.load(Ordering::Acquire), 104);
    }

    #[test]
    fn test_tone_is_mixed_when_enabled() {
        let shared = Arc::new(SharedState::new(48_000));
        let (_producer, consumer) = RingBuffer::new(8);
        shared.test_tone.store(true, Ordering::Release);
        let mut state = CallbackState::new(shared.clone(), consumer, 2, 48_000);
        let mut data = [0.0_f32; 2 * 64];
        state.process(&mut data);
        assert!(data.iter().any(|sample| sample.abs() > 0.0));
    }

    #[test]
    fn monitor_frames_are_mixed_at_unity() {
        let shared = Arc::new(SharedState::new(48_000));
        let (_producer, commands) = RingBuffer::new(8);
        let (mut monitor_producer, monitor_consumer) = RingBuffer::new(8);
        monitor_producer.push(0.25).unwrap();
        monitor_producer.push(-0.25).unwrap();
        monitor_producer.push(0.5).unwrap();
        monitor_producer.push(-0.5).unwrap();

        let mut state = CallbackState::new_with_monitor(
            shared.clone(),
            commands,
            2,
            48_000,
            Some(MonitorConsumer::new(monitor_consumer, 2)),
        );
        let mut data = [0.0_f32; 4];
        state.process(&mut data);

        assert!((data[0] - 0.25).abs() < 1e-6);
        assert!((data[1] + 0.25).abs() < 1e-6);
        assert!((data[2] - 0.5).abs() < 1e-6);
        assert!((data[3] + 0.5).abs() < 1e-6);
    }

    #[test]
    fn monitor_gain_is_applied_after_the_master_stage() {
        let shared = Arc::new(SharedState::new(48_000));
        let (_producer, commands) = RingBuffer::new(8);
        let (mut monitor_producer, monitor_consumer) = RingBuffer::new(8);
        monitor_producer.push(0.5).unwrap();
        monitor_producer.push(0.5).unwrap();
        shared
            .monitor_gain_db
            .store((-6.020_6_f32).to_bits(), Ordering::Release);

        let mut state = CallbackState::new_with_monitor(
            shared.clone(),
            commands,
            2,
            48_000,
            Some(MonitorConsumer::new(monitor_consumer, 2)),
        );
        let mut data = [0.0_f32; 2];
        state.process(&mut data);

        assert!((data[0] - 0.25).abs() < 1e-3);
        assert!((data[1] - 0.25).abs() < 1e-3);
    }

    #[test]
    fn monitor_underrun_is_silence() {
        let shared = Arc::new(SharedState::new(48_000));
        let (_producer, commands) = RingBuffer::new(8);
        let (_monitor_producer, monitor_consumer) = RingBuffer::new(8);
        let mut state = CallbackState::new_with_monitor(
            shared.clone(),
            commands,
            2,
            48_000,
            Some(MonitorConsumer::new(monitor_consumer, 2)),
        );
        let mut data = [0.0_f32; 8];
        state.process(&mut data);
        assert!(data.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn mono_monitor_is_duplicated_to_both_output_channels() {
        let shared = Arc::new(SharedState::new(48_000));
        let (_producer, commands) = RingBuffer::new(8);
        let (mut monitor_producer, monitor_consumer) = RingBuffer::new(8);
        monitor_producer.push(0.4).unwrap();
        monitor_producer.push(0.6).unwrap();

        let mut state = CallbackState::new_with_monitor(
            shared.clone(),
            commands,
            2,
            48_000,
            Some(MonitorConsumer::new(monitor_consumer, 1)),
        );
        let mut data = [0.0_f32; 4];
        state.process(&mut data);

        assert!((data[0] - 0.4).abs() < 1e-6);
        assert!((data[1] - 0.4).abs() < 1e-6);
        assert!((data[2] - 0.6).abs() < 1e-6);
        assert!((data[3] - 0.6).abs() < 1e-6);
    }

    struct HalfProcessor;

    impl MasterProcessor for HalfProcessor {
        fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
            for sample in &mut buffer[..frames * 2] {
                *sample *= 0.5;
            }
            Ok(())
        }
    }

    #[test]
    fn master_processor_runs_before_the_master_stage() {
        let shared = Arc::new(SharedState::new(48_000));
        let (_producer, commands) = RingBuffer::new(8);
        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![TrackMix {
                gain_db: 0.0,
                pan: 0.0,
                muted: false,
                clips: vec![ClipMix {
                    start: 0,
                    offset: 0,
                    duration: 8,
                    fade_in: 0,
                    fade_out: 0,
                    gain_db: 0.0,
                    volume_envelope: Vec::new(),
                    pan_envelope: Vec::new(),
                    channels: 1,
                    pcm: Arc::new(vec![1.0; 8]),
                }],
            }],
        };
        shared.snapshot.store(Arc::new(snapshot));
        shared.playing.store(true, Ordering::Release);
        let mut state = CallbackState::new_with_processor(
            shared,
            commands,
            2,
            48_000,
            None,
            Some(Box::new(HalfProcessor)),
        );
        let mut data = [0.0_f32; 2];
        state.process(&mut data);
        let expected = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
        assert!((data[0] - expected).abs() < 1e-5);
        assert!((data[1] - expected).abs() < 1e-5);
    }

    struct FailingProcessor;

    impl MasterProcessor for FailingProcessor {
        fn process(&mut self, _buffer: &mut [f32], _frames: usize) -> Result<(), String> {
            Err("boom".to_string())
        }
    }

    #[test]
    fn master_processor_error_is_flagged() {
        let shared = Arc::new(SharedState::new(48_000));
        let (_producer, commands) = RingBuffer::new(8);
        shared.snapshot.store(Arc::new(MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![TrackMix {
                clips: vec![ClipMix {
                    start: 0,
                    offset: 0,
                    duration: 8,
                    fade_in: 0,
                    fade_out: 0,
                    gain_db: 0.0,
                    volume_envelope: Vec::new(),
                    pan_envelope: Vec::new(),
                    channels: 1,
                    pcm: Arc::new(vec![0.1; 8]),
                }],
                ..TrackMix::default()
            }],
        }));
        shared.playing.store(true, Ordering::Release);
        let mut state = CallbackState::new_with_processor(
            shared.clone(),
            commands,
            2,
            48_000,
            None,
            Some(Box::new(FailingProcessor)),
        );
        let mut data = [0.0_f32; 2];
        state.process(&mut data);
        assert!(shared.processor_error.load(Ordering::Relaxed));
    }
}
