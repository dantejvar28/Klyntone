//! Media import, decode and export helpers for Klyntone.
//!
//! The crate wraps the subset of FFmpeg needed by the application:
//!
//! * [`probe`] reports container duration and stream properties.
//! * [`decode_audio`] decodes any supported audio stream to interleaved `f32`
//!   at a requested sample rate using libswresample. [`decode_audio_with_progress`]
//!   and [`decode_audio_with_control`] add progress reporting and cancellation.
//! * [`extract_frame`] / [`extract_frame_scaled`] decode a video frame at a
//!   timestamp and convert it to RGBA8 using libswscale.
//! * [`VideoFrameReader`] keeps a video file open for low-latency sequential
//!   frame previews.
//! * [`compute_peaks`] builds multi-resolution waveform data.
//! * [`write_wav_f32`] / [`write_wav_pcm16`] / [`write_wav_pcm24`] export WAV
//!   files.
//! * [`encode_audio_file`] encodes FLAC/OGG/MP3 through the `ffmpeg` CLI, and
//!   [`resample_audio`] / [`downmix_to_mono`] / [`normalize_peak`] implement
//!   the export options.
//! * [`mux_video_with_audio`] attaches audio to a video using the `ffmpeg`
//!   CLI.
//!
//! Decoding uses software codecs only; no hardware acceleration is requested.

mod audio;
mod error;
mod export;
mod frame;
mod loudness;
mod mux;
mod peaks;
mod probe;
mod stretch;
pub mod tools;

use std::sync::OnceLock;

pub use audio::{
    DecodedAudio, decode_audio, decode_audio_with_control, decode_audio_with_progress,
    write_wav_f32, write_wav_pcm16,
};
pub use error::MediaError;
pub use export::{
    EncodeFormat, EncoderSupport, downmix_to_mono, encode_audio_file,
    encode_audio_file_with_control, ffmpeg_cli_encoders, normalize_peak, resample_audio,
    write_wav_pcm24,
};
pub use frame::{RgbaFrame, VideoFrame, VideoFrameReader, extract_frame, extract_frame_scaled};
pub use loudness::ffmpeg_loudnorm;
pub use mux::mux_video_with_audio;
pub use peaks::{PEAK_BUCKET_SIZES, PeakLevel, PeakPyramid, compute_peaks};
pub use probe::{AudioStreamInfo, MediaProbe, VideoStreamInfo, probe};
pub use stretch::rubberband_stretch;

/// Initialises FFmpeg once per process.
///
/// Subsequent calls are cheap and always return the result of the first
/// initialisation. FFmpeg (and `ffmpeg-next` 9) make this effectively
/// infallible, but the `Result` is kept so callers can propagate failures if
/// that ever changes.
pub fn init() -> Result<(), MediaError> {
    static INIT: OnceLock<Result<(), ffmpeg_next::Error>> = OnceLock::new();

    match INIT.get_or_init(ffmpeg_next::init) {
        Ok(()) => Ok(()),
        Err(error) => Err(MediaError::Ffmpeg(*error)),
    }
}
