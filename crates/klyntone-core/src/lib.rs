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
    Asset, AssetKind, Clip, EffectSlot, InputSource, Marker, MidiClip, MidiNote, PluginFormat,
    Project, ProjectError, ProjectResult, SCHEMA_VERSION, TempoMap, Track, TrackKind, VideoInfo,
};
pub use time::{
    beat_grid_samples, format_ruler, format_timecode, samples_to_seconds, seconds_to_samples,
    snap_samples,
};
