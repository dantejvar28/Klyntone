use std::path::Path;
use std::process::Command;

use crate::MediaError;

/// Normalizes a WAV file to an EBU R128 loudness target with FFmpeg's
/// `loudnorm` filter. The output is 32-bit float WAV at the requested rate and
/// channel count.
pub fn ffmpeg_loudnorm(
    input: &Path,
    output: &Path,
    sample_rate: u32,
    channels: u16,
    target_lufs: f64,
) -> Result<(), MediaError> {
    if !target_lufs.is_finite() || !(-40.0..=-5.0).contains(&target_lufs) {
        return Err(MediaError::Process(
            "loudness target must be between -40 and -5 LUFS".to_string(),
        ));
    }
    if !input.exists() {
        return Err(MediaError::Process(format!(
            "input file does not exist: {}",
            input.display()
        )));
    }
    let mut command = Command::new(crate::tools::ffmpeg());
    command
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(input)
        .arg("-af")
        .arg(format!("loudnorm=I={target_lufs:.1}:TP=-1.5:LRA=11"))
        .args([
            "-ar",
            &sample_rate.to_string(),
            "-ac",
            &channels.to_string(),
        ])
        .args(["-c:a", "pcm_f32le"])
        .arg(output);
    let result = command
        .output()
        .map_err(|error| MediaError::Process(format!("could not run ffmpeg loudnorm: {error}")))?;
    if !result.status.success() {
        return Err(MediaError::Process(format!(
            "ffmpeg loudnorm exited with {}: {}",
            result.status,
            String::from_utf8_lossy(&result.stderr).trim()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write_wav_f32;

    #[test]
    fn loudnorm_raises_quiet_audio() {
        if Command::new(crate::tools::ffmpeg())
            .arg("-version")
            .output()
            .is_err()
        {
            eprintln!("ffmpeg not installed; skipping");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in.wav");
        let output = dir.path().join("out.wav");
        let mut samples = Vec::new();
        for index in 0..48_000 {
            let value = 0.01 * (std::f32::consts::TAU * 440.0 * index as f32 / 48_000.0).sin();
            samples.push(value);
            samples.push(value);
        }
        write_wav_f32(&input, 48_000, 2, &samples).unwrap();
        let before = rms(&samples);
        ffmpeg_loudnorm(&input, &output, 48_000, 2, -16.0).unwrap();
        let decoded = crate::decode_audio(&output, 48_000).unwrap();
        let after = rms(&decoded.samples);
        assert!(after > before * 2.0, "before={before}, after={after}");
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
    }
}
