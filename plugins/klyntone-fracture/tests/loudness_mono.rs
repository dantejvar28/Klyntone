//! WP14 loudness and mono compatibility of the ten QA renders (AQ-08, AQ-11,
//! I-MONO-01/02).
//!
//! This is an `#[ignore]` release check because it needs the rendered WAVs and
//! `ffmpeg` on `PATH`:
//!
//! ```sh
//! cargo test --release --test render_presets -- --ignored --nocapture
//! cargo test --release --test loudness_mono -- --ignored --nocapture
//! ```
//!
//! `FRACTURE_RENDER_DIR` overrides the render directory. Integrated loudness
//! and true peak come from `ffmpeg ebur128=peak=true`; stereo correlation and
//! the mono fold are computed from the 16-bit PCM samples. The factory bank is
//! gain-staged to the −18 LUFS target (Gravity Well and Signal Void floor at
//! −20 LUFS for the sub/void headroom rule), so the test gates the 3 LU spread
//! target from the test plan instead of only reporting it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn render_dir() -> PathBuf {
    match std::env::var("FRACTURE_RENDER_DIR") {
        Ok(path) => PathBuf::from(path),
        Err(_) => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("renders"),
    }
}

fn wav_files(directory: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(directory)
        .unwrap_or_else(|error| {
            panic!(
                "cannot read render directory {}: {error}; run render_presets first",
                directory.display()
            )
        })
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "wav"))
        .collect();
    files.sort();
    files
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

/// Minimal RIFF reader for the known render format: 16-bit stereo PCM.
fn read_stereo_i16(path: &Path) -> (Vec<i16>, Vec<i16>) {
    let bytes = fs::read(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    assert!(
        bytes.len() >= 44,
        "{} is too short for a WAV",
        path.display()
    );
    assert_eq!(&bytes[0..4], b"RIFF", "{} is not RIFF", path.display());
    assert_eq!(&bytes[8..12], b"WAVE", "{} is not WAVE", path.display());

    let mut offset = 12usize;
    let mut channels = 0u16;
    let mut bits = 0u16;
    let mut data: Option<&[u8]> = None;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = read_u32(&bytes, offset + 4) as usize;
        let body = offset + 8;
        if body + size > bytes.len() {
            break;
        }
        match id {
            b"fmt " => {
                channels = u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]);
                bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
            }
            b"data" => data = Some(&bytes[body..body + size]),
            _ => {}
        }
        // Chunks are word-aligned.
        offset = body + size + (size & 1);
    }

    assert_eq!(channels, 2, "{} is not stereo", path.display());
    assert_eq!(bits, 16, "{} is not 16-bit PCM", path.display());
    let data = data.unwrap_or_else(|| panic!("{} has no data chunk", path.display()));
    assert_eq!(
        data.len() % 4,
        0,
        "{} has an odd sample count",
        path.display()
    );

    let mut left = Vec::with_capacity(data.len() / 4);
    let mut right = Vec::with_capacity(data.len() / 4);
    for frame in data.as_chunks::<4>().0 {
        left.push(i16::from_le_bytes([frame[0], frame[1]]));
        right.push(i16::from_le_bytes([frame[2], frame[3]]));
    }
    (left, right)
}

fn db_from_i16(value: f64) -> f64 {
    if value > 0.0 {
        20.0 * (value / 32_768.0).log10()
    } else {
        f64::NEG_INFINITY
    }
}

fn pearson(left: &[i16], right: &[i16]) -> f64 {
    let count = left.len().min(right.len());
    assert!(count > 0, "empty stereo render");
    let mean_l = left[..count].iter().map(|&x| f64::from(x)).sum::<f64>() / count as f64;
    let mean_r = right[..count].iter().map(|&x| f64::from(x)).sum::<f64>() / count as f64;
    let mut covariance = 0.0;
    let mut variance_l = 0.0;
    let mut variance_r = 0.0;
    for index in 0..count {
        let l = f64::from(left[index]) - mean_l;
        let r = f64::from(right[index]) - mean_r;
        covariance += l * r;
        variance_l += l * l;
        variance_r += r * r;
    }
    if variance_l <= 0.0 || variance_r <= 0.0 {
        f64::NAN
    } else {
        covariance / (variance_l.sqrt() * variance_r.sqrt())
    }
}

fn ebur128(path: &Path) -> (f64, f64) {
    let mut command = Command::new("ffmpeg");
    command.args(["-hide_banner", "-nostats", "-i"]);
    command.arg(path);
    command.args(["-filter_complex", "ebur128=peak=true", "-f", "null", "-"]);
    let output = command.output().unwrap_or_else(|error| {
        panic!("ffmpeg is required for the loudness gate but could not run: {error}")
    });
    assert!(
        output.status.success(),
        "ffmpeg failed for {}: {}",
        path.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stderr);
    let mut integrated = None;
    let mut true_peak = None;
    let mut section = "";
    for line in text.lines() {
        let line = line.trim();
        if line == "Integrated loudness:" {
            section = "loudness";
        } else if line == "True peak:" {
            section = "peak";
        } else if section == "loudness" && line.starts_with("I:") {
            integrated = line[2..]
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<f64>().ok());
        } else if section == "peak" && line.starts_with("Peak:") {
            true_peak = line[5..]
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<f64>().ok());
        }
    }
    (
        integrated.expect("ffmpeg summary has no integrated loudness"),
        true_peak.expect("ffmpeg summary has no true peak"),
    )
}

#[test]
#[ignore = "needs the rendered WAVs and ffmpeg; run explicitly"]
fn ten_renders_report_loudness_true_peak_and_mono_compatibility() {
    let directory = render_dir();
    let files = wav_files(&directory);
    assert_eq!(
        files.len(),
        10,
        "expected 10 QA WAVs in {}, found {}; run render_presets first",
        directory.display(),
        files.len()
    );

    println!(
        "\n| # | Render | LUFS-I | True peak | Correlation | Mono Δ RMS | Mono peak | Result |"
    );
    println!("| ---: | --- | ---: | ---: | ---: | ---: | ---: | --- |");

    let mut loudness = Vec::with_capacity(files.len());
    for (index, path) in files.iter().enumerate() {
        let (lufs, true_peak) = ebur128(path);
        let (left, right) = read_stereo_i16(path);
        let correlation = pearson(&left, &right);

        let stereo_sum_squares: f64 = left
            .iter()
            .chain(right.iter())
            .map(|&sample| f64::from(sample) * f64::from(sample))
            .sum();
        let stereo_rms = (stereo_sum_squares / (2 * left.len()) as f64).sqrt();

        let mut mono_sum_squares = 0.0;
        let mut mono_peak = 0.0_f64;
        for (&l, &r) in left.iter().zip(&right) {
            let mono = (f64::from(l) + f64::from(r)) / 2.0;
            mono_sum_squares += mono * mono;
            mono_peak = mono_peak.max(mono.abs());
        }
        let mono_rms = (mono_sum_squares / left.len() as f64).sqrt();
        let mono_delta = if stereo_rms > 0.0 && mono_rms > 0.0 {
            20.0 * (mono_rms / stereo_rms).log10()
        } else {
            f64::NEG_INFINITY
        };

        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let pass = true_peak <= 0.0
            && correlation > -0.2
            && mono_delta >= -6.0
            && db_from_i16(mono_peak).is_finite();
        println!(
            "| {} | {} | {:.1} | {:.1} | {:+.3} | {:+.2} | {:.2} | {} |",
            index + 1,
            name,
            lufs,
            true_peak,
            correlation,
            mono_delta,
            db_from_i16(mono_peak),
            if pass { "pass" } else { "FAIL" }
        );

        assert!(
            lufs.is_finite(),
            "{name}: integrated loudness is not finite"
        );
        assert!(
            true_peak <= 0.0,
            "{name}: true peak {true_peak:.1} dBFS is above full scale"
        );
        assert!(
            correlation > -0.2,
            "{name}: stereo correlation {correlation:.3} cancels in mono"
        );
        assert!(
            mono_delta >= -6.0,
            "{name}: mono fold loses {mono_delta:.2} dB"
        );
        assert!(
            db_from_i16(mono_peak) <= 0.0,
            "{name}: mono fold exceeds full scale"
        );
        loudness.push(lufs);
    }

    let minimum = loudness.iter().copied().fold(f64::INFINITY, f64::min);
    let maximum = loudness.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let spread = maximum - minimum;
    println!(
        "\nIntegrated loudness spread: {:.1} LU ({:.1}..{:.1} LUFS). Target AQ-08 is <= 3 LU.\n",
        spread, minimum, maximum
    );
    assert!(
        spread <= 3.0,
        "integrated loudness spread {spread:.1} LU exceeds the 3 LU target"
    );
}
