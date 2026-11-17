/// Converts seconds to samples using round-to-nearest.
pub fn seconds_to_samples(seconds: f64, sample_rate: u32) -> i64 {
    (seconds * sample_rate.max(1) as f64).round() as i64
}

pub fn samples_to_seconds(samples: i64, sample_rate: u32) -> f64 {
    samples as f64 / sample_rate.max(1) as f64
}

/// Formats `HH:MM:SS.mmm`.
pub fn format_timecode(samples: i64, sample_rate: u32) -> String {
    let negative = samples < 0;
    let samples = samples.abs();
    let rate = sample_rate.max(1) as i64;
    let total_ms = samples * 1000 / rate;
    let ms = total_ms % 1000;
    let total_seconds = total_ms / 1000;
    let seconds = total_seconds % 60;
    let minutes = (total_seconds / 60) % 60;
    let hours = total_seconds / 3600;
    format!(
        "{}{:02}:{:02}:{:02}.{:03}",
        if negative { "-" } else { "" },
        hours,
        minutes,
        seconds,
        ms
    )
}

/// Formats a compact ruler label. The caller decides how much precision is
/// useful for the current zoom level.
pub fn format_ruler(samples: i64, sample_rate: u32, show_ms: bool) -> String {
    let negative = samples < 0;
    let samples = samples.abs();
    let rate = sample_rate.max(1) as i64;
    let total_ms = samples * 1000 / rate;
    let ms = total_ms % 1000;
    let total_seconds = total_ms / 1000;
    let seconds = total_seconds % 60;
    let minutes = (total_seconds / 60) % 60;
    let hours = total_seconds / 3600;
    let prefix = if negative { "-" } else { "" };
    if hours > 0 {
        format!("{prefix}{hours}:{minutes:02}:{seconds:02}")
    } else if show_ms {
        format!("{prefix}{minutes:02}:{seconds:02}.{ms:03}")
    } else {
        format!("{prefix}{minutes:02}:{seconds:02}")
    }
}

/// Snaps a sample position to the nearest multiple of `grid_samples`.
pub fn snap_samples(samples: i64, grid_samples: i64) -> i64 {
    if grid_samples <= 1 {
        return samples;
    }
    let half = grid_samples / 2;
    if samples >= 0 {
        ((samples + half) / grid_samples) * grid_samples
    } else {
        -(((-samples + half) / grid_samples) * grid_samples)
    }
}

/// Computes a musically useful grid in samples for the current tempo.
pub fn beat_grid_samples(bpm: f64, sample_rate: u32, subdivision: u32) -> i64 {
    let beats_per_second = bpm.max(1.0) / 60.0;
    let sub = subdivision.max(1) as f64;
    (sample_rate as f64 / (beats_per_second * sub)).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timecode() {
        assert_eq!(format_timecode(0, 48_000), "00:00:00.000");
        assert_eq!(format_timecode(48_000, 48_000), "00:00:01.000");
        assert_eq!(format_timecode(48_000 * 61, 48_000), "00:01:01.000");
        assert_eq!(format_timecode(48_000 * 3600, 48_000), "01:00:00.000");
    }

    #[test]
    fn snapping() {
        assert_eq!(snap_samples(0, 100), 0);
        assert_eq!(snap_samples(49, 100), 0);
        assert_eq!(snap_samples(50, 100), 100);
        assert_eq!(snap_samples(149, 100), 100);
        assert_eq!(snap_samples(-49, 100), 0);
        assert_eq!(snap_samples(-50, 100), -100);
    }

    #[test]
    fn beat_grid() {
        // 120 BPM, quarter notes at 48 kHz: 0.5 s per beat.
        assert_eq!(beat_grid_samples(120.0, 48_000, 1), 24_000);
        assert_eq!(beat_grid_samples(120.0, 48_000, 2), 12_000);
    }
}
