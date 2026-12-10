use std::path::Path;
use std::process::Command;

use crate::MediaError;

/// Time-stretches and/or pitch-shifts a WAV file using the Rubber Band CLI.
///
/// `time_ratio` is the output/input duration ratio (2.0 = twice as long) and
/// `pitch_semitones` is the pitch offset. At least one must be non-neutral.
/// The output is a WAV file at the same sample rate and channel count as the
/// input.
pub fn rubberband_stretch(
    input: &Path,
    output: &Path,
    time_ratio: f64,
    pitch_semitones: f64,
) -> Result<(), MediaError> {
    if !time_ratio.is_finite() || time_ratio <= 0.0 {
        return Err(MediaError::Process(
            "time ratio must be finite and greater than zero".to_string(),
        ));
    }
    if !pitch_semitones.is_finite() {
        return Err(MediaError::Process(
            "pitch offset must be finite".to_string(),
        ));
    }
    if (time_ratio - 1.0).abs() < 1e-9 && pitch_semitones.abs() < 1e-9 {
        return Err(MediaError::Process("time or pitch must change".to_string()));
    }
    if !input.exists() {
        return Err(MediaError::Process(format!(
            "input file does not exist: {}",
            input.display()
        )));
    }

    let mut command = Command::new(crate::tools::rubberband());
    command
        .arg("--fine")
        .arg("--time")
        .arg(format!("{time_ratio:.9}"));
    if pitch_semitones.abs() > 1e-9 {
        command.arg("--pitch").arg(format!("{pitch_semitones:.9}"));
    }
    command.arg(input).arg(output);

    let result = command.output().map_err(|error| {
        MediaError::Process(format!(
            "could not run rubberband (is it installed?): {error}"
        ))
    })?;
    if !result.status.success() {
        return Err(MediaError::Process(format!(
            "rubberband exited with {}: {}",
            result.status,
            String::from_utf8_lossy(&result.stderr).trim()
        )));
    }
    if !output.exists() {
        return Err(MediaError::Process(
            "rubberband did not create the output file".to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write_wav_f32;
    use std::f32::consts::TAU;

    fn make_wav(path: &Path, seconds: f64, sample_rate: u32) {
        let frames = (seconds * sample_rate as f64) as usize;
        let mut samples = Vec::with_capacity(frames * 2);
        for index in 0..frames {
            let value = 0.25 * (TAU * 440.0 * index as f32 / sample_rate as f32).sin();
            samples.push(value);
            samples.push(value);
        }
        write_wav_f32(path, sample_rate, 2, &samples).unwrap();
    }

    #[test]
    fn rubberband_stretch_doubles_duration() {
        if Command::new(crate::tools::rubberband())
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("rubberband not installed; skipping");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in.wav");
        let output = dir.path().join("out.wav");
        make_wav(&input, 1.0, 48_000);
        rubberband_stretch(&input, &output, 2.0, 0.0).unwrap();
        let probe = crate::probe(&output).unwrap();
        assert!(
            (probe.duration_seconds - 2.0).abs() < 0.1,
            "duration was {}",
            probe.duration_seconds
        );
    }

    #[test]
    fn neutral_stretch_is_rejected() {
        let missing = std::env::temp_dir().join("klyntone-missing-input.wav");
        let output = std::env::temp_dir().join("klyntone-missing-output.wav");
        let error = rubberband_stretch(&missing, &output, 1.0, 0.0);
        assert!(matches!(error, Err(MediaError::Process(_))));
    }
}
