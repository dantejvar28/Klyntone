use std::io;

/// Errors produced by the media import/decode/export utilities.
#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    /// An underlying filesystem or process I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),

    /// An error reported by an FFmpeg library.
    #[error("FFmpeg error: {0}")]
    Ffmpeg(#[from] ffmpeg_next::Error),

    /// The input does not contain an audio stream.
    #[error("input has no audio stream")]
    NoAudioStream,

    /// The input does not contain a video stream.
    #[error("input has no video stream")]
    NoVideoStream,

    /// The audio/video data could not be decoded.
    #[error("decode error: {0}")]
    Decode(String),

    /// The caller asked to stop a long-running decode.
    #[error("decode cancelled")]
    Cancelled,

    /// Resampling or sample-format conversion failed.
    #[error("resample error: {0}")]
    Resample(String),

    /// Pixel-format conversion or scaling failed.
    #[error("scale error: {0}")]
    Scale(String),

    /// The external `ffmpeg` CLI failed.
    #[error("ffmpeg command failed: {0}")]
    FfmpegCli(String),

    /// An external audio-processing command (e.g. Rubber Band) failed.
    #[error("audio process failed: {0}")]
    Process(String),
}

/// Returns `true` for the `EAGAIN`-style error FFmpeg uses to signal that a
/// decoder currently has no frame (or no room for a packet).
pub(crate) fn is_again(error: &ffmpeg_next::Error) -> bool {
    matches!(
        error,
        ffmpeg_next::Error::Other { errno } if *errno == ffmpeg_next::ffi::EAGAIN
    )
}

/// Converts a hound error into a [`MediaError`], preserving real I/O errors.
pub(crate) fn from_hound(error: hound::Error) -> MediaError {
    match error {
        hound::Error::IoError(error) => MediaError::Io(error),
        other => MediaError::Io(io::Error::new(io::ErrorKind::InvalidData, other)),
    }
}
