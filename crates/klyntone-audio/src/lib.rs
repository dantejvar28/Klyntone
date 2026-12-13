#![allow(clippy::chunks_exact_to_as_chunks)]

//! Real-time-safe audio output engine for Klyntone.
//!
//! # Architecture
//!
//! [`AudioEngine::start`] opens the default cpal output device, starts its
//! callback and returns an [`EngineHandle`] for the UI/control thread.  The
//! callback is allocation-free and lock-free:
//!
//! * the current project mix lives in an [`arc_swap::ArcSwap`] and is replaced
//!   atomically by [`EngineHandle::load_snapshot`];
//! * transport commands and state use a small [`rtrb`] queue plus atomics;
//! * gain, test-tone and meter state use atomics;
//! * each stream preallocates its scratch buffers and renders large device
//!   buffers in fixed-size chunks.
//!
//! # Transport semantics
//!
//! * [`EngineHandle::play`] starts from the current playhead.
//! * [`EngineHandle::pause`] stops rendering the snapshot and keeps the
//!   playhead.
//! * [`EngineHandle::stop`] stops and resets the playhead to zero.
//! * [`EngineHandle::seek_samples`] clamps negative positions to zero.
//! * the playhead advances by frames actually rendered while playing.
//!
//! Control methods update the shared state immediately; the audio callback
//! applies the order on its next block.  A change made in the middle of a
//! callback can therefore take up to one buffer to affect playback.
//!
//! # Sample rates and snapshots
//!
//! The engine tries the project sample rate first and falls back to the device
//! default.  [`EngineStatus::sample_rate`] reports the real rate.  Snapshots are
//! not resampled: positions and PCM must use the reported rate.  Build a fresh
//! snapshot whenever the project changes; it may be shared with the callback
//! without copying.
//!
//! # Building snapshots from `klyntone-core`
//!
//! ```no_run
//! use std::sync::Arc;
//! use klyntone_audio::{ClipMix, MixSnapshot, TrackMix};
//!
//! // Positions come straight from the core `Clip`; `pcm` must already be
//! // decoded and resampled to the engine rate, interleaved by source channel.
//! let clip = ClipMix {
//!     start: 0,
//!     offset: 0,
//!     duration: 48_000,
//!     fade_in: 240,
//!     fade_out: 240,
//!     gain_db: 0.0,
//!     volume_envelope: Vec::new(),
//!     pan_envelope: Vec::new(),
//!     channels: 2,
//!     pcm: Arc::new(vec![0.0; 48_000 * 2]),
//! };
//!
//! let snapshot = MixSnapshot {
//!     sample_rate: 48_000,
//!     master_gain_db: 0.0,
//!     tracks: vec![TrackMix {
//!         gain_db: -3.0,
//!         pan: 0.25,
//!         muted: false,
//!         clips: vec![clip],
//!     }],
//! };
//! ```
//!
//! `klyntone_core::Project::any_solo`/`track_is_audible` should be resolved by
//! the caller before setting [`TrackMix::muted`], because the mixer has no
//! notion of solo.  Instrument tracks need to be rendered to PCM by the caller
//! as well.
//!
//! # Input capture, monitoring and recording
//!
//! [`InputEngine::start`] opens an input device (default or selected by name)
//! and returns an [`InputHandle`] plus a [`MonitorConsumer`].  Pass the consumer
//! to [`AudioEngine::start_with_monitor`] to route the live input through the
//! output stream while monitoring is enabled:
//!
//! ```no_run
//! use klyntone_audio::{AudioEngine, EngineConfig, InputConfig, InputEngine};
//!
//! let (input_engine, input, monitor) = InputEngine::start(InputConfig::default())?;
//! let (output_engine, output) =
//!     AudioEngine::start_with_monitor(EngineConfig::default(), Some(monitor))?;
//! input.set_monitoring(true);
//! # Ok::<(), klyntone_audio::AudioError>(())
//! ```
//!
//! Monitoring is not latency-compensated and is not resampled: the input and
//! output streams run on independent device clocks.  The application is
//! responsible for measuring and compensating the round-trip delay, and for
//! choosing an input rate that matches the output rate (otherwise the monitor
//! signal plays at the wrong pitch).  Monitoring mixes into the output after
//! the master stage at unity gain by default; see
//! [`EngineHandle::set_monitor_gain_db`].
//!
//! [`InputHandle::start_recording`] records the captured frames to a 32-bit
//! float WAV at the input device rate.  A dedicated writer thread drains an
//! SPSC ring so the input callback never blocks on disk I/O.  Recording and
//! monitoring are independent: either can be enabled without the other.

mod engine;
mod input;
pub mod master_fx;
mod mix;
pub mod offline;
pub mod plugin_instances;
pub mod plugin_state;
mod processor;
pub mod project_processor;
mod tone;

pub use engine::{
    AudioCommand, AudioEngine, EngineHandle, list_input_devices, list_output_devices,
};
pub use input::{
    InputConfig, InputEngine, InputHandle, InputStatus, MonitorConsumer, RecordingResult,
};
pub use mix::{
    ClipMix, EnvelopePoint, MAX_GAIN_DB, MIN_GAIN_DB, MixSnapshot, TrackMix, apply_master_stage,
    db_to_linear, linear_to_db, pan_gains, render_block, render_track_source,
};
pub use offline::{
    DEFAULT_OFFLINE_BLOCK_FRAMES, DecodedAssets, ExportPluginState, OFFLINE_CHANNELS,
    OfflineRenderError, OfflineRenderOptions, RenderRange, RenderedAudio, TrackSelection,
    WavSampleFormat, build_filtered_mix_snapshot, build_mix_snapshot, plan_export_plugin_states,
    plugin_state_sidecar, prepare_export_instances, render_plugin_slots, render_project_offline,
    render_project_stems, render_project_to_wav, render_project_with_assets,
    render_project_with_control, write_wav_hound,
};
pub use processor::{MasterProcessor, ProjectProcessor};

/// Requested output configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineConfig {
    /// Project sample rate.  `0` asks for the device default.
    pub sample_rate: u32,
    /// Preferred callback buffer size.  `0` asks for the device default.
    pub buffer_size: u32,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            buffer_size: 512,
        }
    }
}

/// Configuration actually negotiated with the output device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineStatus {
    pub device_name: String,
    /// Actual device sample rate, which may differ from the requested one.
    pub sample_rate: u32,
    /// Actual device output channel count.  Mono and stereo are mixed to that
    /// count; extra channels are silent.
    pub channels: u16,
    /// Fixed callback buffer size, or `0` if the backend chose its own default.
    pub buffer_size: u32,
}

/// Errors returned while opening or controlling the audio device.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AudioError {
    #[error("no output audio device is available")]
    NoOutputDevice,
    #[error("no input audio device is available")]
    NoInputDevice,
    #[error("audio device configuration error: {0}")]
    DeviceConfig(String),
    #[error("failed to build the audio stream: {0}")]
    StreamBuild(String),
    #[error("failed to start the audio stream: {0}")]
    StreamPlay(String),
    #[error("audio command queue is full")]
    CommandQueueFull,
    #[error("a recording is already active")]
    RecordingAlreadyActive,
    #[error("no recording is active")]
    RecordingNotActive,
    #[error("recording failed: {0}")]
    Recording(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_48k() {
        let config = EngineConfig::default();
        assert_eq!(config.sample_rate, 48_000);
        assert_eq!(config.buffer_size, 512);
    }

    #[test]
    fn error_display_is_useful() {
        assert!(AudioError::NoOutputDevice.to_string().contains("device"));
        assert!(AudioError::NoInputDevice.to_string().contains("input"));
        assert!(
            AudioError::StreamBuild("boom".to_string())
                .to_string()
                .contains("boom")
        );
        assert!(
            AudioError::Recording("disk full".to_string())
                .to_string()
                .contains("disk full")
        );
    }
}
