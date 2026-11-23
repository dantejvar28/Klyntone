//! Core domain model for Klyntone.
//!
//! Everything in this crate is independent from the UI, the audio device and
//! plugin backends.  The audio engine receives immutable snapshots of a
//! [`Project`] and the UI edits the project through [`ProjectHistory`].

pub mod automation;
pub mod history;
pub mod ids;
pub mod model;
pub mod time;

pub use automation::{AutomationLane, AutomationPoint, AutomationTarget};
pub use history::ProjectHistory;
pub use ids::{AssetId, AutomationLaneId, ClipId, MarkerId, MidiNoteId, PluginSlotId, TrackId};
pub use model::{
    Asset, AssetKind, Clip, DEFAULT_PAN_ENVELOPE, DEFAULT_VOLUME_ENVELOPE, DEFAULT_WAVEFORM_SCALE,
    ENVELOPE_POSITION_EPSILON, EffectSlot, EnvelopePoint, InputSource, MAX_PAN_ENVELOPE,
    MAX_VOLUME_ENVELOPE, MAX_WAVEFORM_SCALE, MIN_PAN_ENVELOPE, MIN_VOLUME_ENVELOPE,
    MIN_WAVEFORM_SCALE, Marker, MidiClip, MidiNote, PluginFormat, Project, ProjectError,
    ProjectResult, SCHEMA_VERSION, TempoMap, Track, TrackKind, VideoInfo, clamp_pan_envelope,
    clamp_volume_envelope, clamp_waveform_scale, envelope_value_at, insert_envelope_point,
    normalize_envelope, remove_envelope_point,
};
pub use time::{
    beat_grid_samples, format_ruler, format_timecode, samples_to_seconds, seconds_to_samples,
    snap_samples,
};
