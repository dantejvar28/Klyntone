//! Shared validation, ID parsing, and time-unit conversion helpers.

use klyntone_audio::{MAX_GAIN_DB, MIN_GAIN_DB};
use klyntone_core::{ClipId, MidiNoteId, PluginSlotId, Project, TrackId};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::error::{ToolError, ToolResult};

/// Target mixer channel or insert chain: either the master bus or a specific track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelTarget {
    Master,
    Track(TrackId),
}

/// Deserializes an optional JSON field while distinguishing `omitted` (`None`)
/// from explicit `null` (`Some(None)`) and a value (`Some(Some(T))`).
pub fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Deserialize::deserialize(deserializer).map(Some)
}

/// Deserializes typed arguments from `serde_json::Value`, accepting `null` as `{}`.
pub fn parse_args<T: DeserializeOwned>(args: serde_json::Value) -> ToolResult<T> {
    let value = if args.is_null() {
        serde_json::Value::Object(serde_json::Map::new())
    } else {
        args
    };
    serde_json::from_value(value).map_err(|err| ToolError::InvalidArguments(err.to_string()))
}

fn parse_uuid(kind: &'static str, raw: &str) -> ToolResult<Uuid> {
    Uuid::parse_str(raw.trim()).map_err(|err| ToolError::InvalidId {
        kind,
        value: raw.to_string(),
        reason: err.to_string(),
    })
}

pub fn parse_track_id(raw: &str) -> ToolResult<TrackId> {
    parse_uuid("track", raw).map(TrackId)
}

pub fn parse_clip_id(raw: &str) -> ToolResult<ClipId> {
    parse_uuid("clip", raw).map(ClipId)
}

pub fn parse_note_id(raw: &str) -> ToolResult<MidiNoteId> {
    parse_uuid("midi_note", raw).map(MidiNoteId)
}

pub fn parse_slot_id(raw: &str) -> ToolResult<PluginSlotId> {
    parse_uuid("plugin_slot", raw).map(PluginSlotId)
}

pub fn parse_channel_target(raw: &str) -> ToolResult<ChannelTarget> {
    if raw.trim().eq_ignore_ascii_case("master") {
        Ok(ChannelTarget::Master)
    } else {
        parse_track_id(raw).map(ChannelTarget::Track)
    }
}

pub fn ensure_track_exists(project: &Project, id: TrackId) -> ToolResult<&klyntone_core::Track> {
    project
        .track(id)
        .ok_or_else(|| ToolError::NotFound(format!("track {id}")))
}

pub fn validate_gain_db(gain_db: f32) -> ToolResult<f32> {
    if !gain_db.is_finite() || !(MIN_GAIN_DB..=MAX_GAIN_DB).contains(&gain_db) {
        return Err(ToolError::Validation(format!(
            "gain_db must be finite and in {MIN_GAIN_DB}..={MAX_GAIN_DB}, got {gain_db}"
        )));
    }
    Ok(gain_db)
}

pub fn validate_pan(pan: f32) -> ToolResult<f32> {
    if !pan.is_finite() || !(-1.0..=1.0).contains(&pan) {
        return Err(ToolError::Validation(format!(
            "pan must be finite and in -1.0..=1.0, got {pan}"
        )));
    }
    Ok(pan)
}

pub fn validate_non_empty_name<'a>(name: &'a str, field: &str) -> ToolResult<&'a str> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(ToolError::Validation(format!("{field} must not be empty")));
    }
    Ok(trimmed)
}

pub fn beats_to_samples(beats: f64, project: &Project) -> ToolResult<i64> {
    if !beats.is_finite() || beats < 0.0 {
        return Err(ToolError::Validation(format!(
            "beats must be finite and >= 0, got {beats}"
        )));
    }
    let samples = (beats * project.tempo.samples_per_beat(project.sample_rate.max(1))).round();
    Ok(samples as i64)
}

pub fn bars_to_samples(bars: f64, project: &Project) -> ToolResult<i64> {
    if !bars.is_finite() || bars < 0.0 {
        return Err(ToolError::Validation(format!(
            "bars must be finite and >= 0, got {bars}"
        )));
    }
    let beats_per_bar = f64::from(project.tempo.time_sig_num.max(1));
    beats_to_samples(bars * beats_per_bar, project)
}

pub fn samples_to_beats(samples: i64, project: &Project) -> f64 {
    project.tempo.beat_at(samples, project.sample_rate.max(1))
}

/// Resolves a start position given at most one of `samples`, `beats`, or `bars`.
pub fn resolve_optional_start_samples(
    samples: Option<i64>,
    beats: Option<f64>,
    bars: Option<f64>,
    project: &Project,
) -> ToolResult<Option<i64>> {
    let count =
        usize::from(samples.is_some()) + usize::from(beats.is_some()) + usize::from(bars.is_some());
    if count > 1 {
        return Err(ToolError::InvalidArguments(
            "specify at most one of start_samples, start_beats, or start_bars".to_string(),
        ));
    }
    if let Some(s) = samples {
        if s < 0 {
            return Err(ToolError::Validation(format!(
                "start_samples must be >= 0, got {s}"
            )));
        }
        return Ok(Some(s));
    }
    if let Some(b) = beats {
        return beats_to_samples(b, project).map(Some);
    }
    if let Some(bars_val) = bars {
        return bars_to_samples(bars_val, project).map(Some);
    }
    Ok(None)
}

/// Resolves a positive duration given at most one of `samples`, `beats`, or `bars`.
pub fn resolve_optional_duration_samples(
    samples: Option<i64>,
    beats: Option<f64>,
    bars: Option<f64>,
    project: &Project,
) -> ToolResult<Option<i64>> {
    let count =
        usize::from(samples.is_some()) + usize::from(beats.is_some()) + usize::from(bars.is_some());
    if count > 1 {
        return Err(ToolError::InvalidArguments(
            "specify at most one of duration_samples, duration_beats, or duration_bars".to_string(),
        ));
    }
    if let Some(s) = samples {
        if s <= 0 {
            return Err(ToolError::Validation(format!(
                "duration_samples must be > 0, got {s}"
            )));
        }
        return Ok(Some(s));
    }
    if let Some(b) = beats {
        if !b.is_finite() || b <= 0.0 {
            return Err(ToolError::Validation(format!(
                "duration_beats must be finite and > 0, got {b}"
            )));
        }
        let resolved = beats_to_samples(b, project)?.max(1);
        return Ok(Some(resolved));
    }
    if let Some(bars_val) = bars {
        if !bars_val.is_finite() || bars_val <= 0.0 {
            return Err(ToolError::Validation(format!(
                "duration_bars must be finite and > 0, got {bars_val}"
            )));
        }
        let resolved = bars_to_samples(bars_val, project)?.max(1);
        return Ok(Some(resolved));
    }
    Ok(None)
}
