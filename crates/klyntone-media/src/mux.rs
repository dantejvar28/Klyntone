use std::path::Path;
use std::process::Command;

use crate::MediaError;

/// Muxes a video file with a WAV audio file, copying the video stream and
/// encoding the audio as AAC using the system `ffmpeg` CLI.
///
/// The resulting container is determined by the extension of `output`.
/// `aac_bitrate_kbps` is passed as `-b:a Nk`.
pub fn mux_video_with_audio(
    video: &Path,
    audio_wav: &Path,
    output: &Path,
    aac_bitrate_kbps: u32,
) -> Result<(), MediaError> {
    if aac_bitrate_kbps == 0 {
        return Err(MediaError::FfmpegCli(
            "AAC bitrate must be greater than zero".into(),
        ));
    }

    let result = Command::new(crate::tools::ffmpeg())
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .arg("-i")
        .arg(video)
        .arg("-i")
        .arg(audio_wav)
        .args(["-map", "0:v:0", "-map", "1:a:0"])
        .args(["-c:v", "copy", "-c:a", "aac"])
        .arg("-b:a")
        .arg(format!("{aac_bitrate_kbps}k"))
        .arg(output)
        .output()
        .map_err(MediaError::Io)?;

    if !result.status.success() {
        let stderr = String::from_utf8_lossy(&result.stderr);
        return Err(MediaError::FfmpegCli(format!(
            "ffmpeg exited with {} while muxing {} and {} into {}: {}",
            result.status,
            video.display(),
            audio_wav.display(),
            output.display(),
            stderr.trim()
        )));
    }

    Ok(())
}
