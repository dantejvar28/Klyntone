use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::automation::{AutomationLane, AutomationTarget};
use crate::ids::{AssetId, AutomationLaneId, ClipId, MarkerId, MidiNoteId, PluginSlotId, TrackId};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("track {0} not found")]
    TrackNotFound(TrackId),
    #[error("clip {0} not found")]
    ClipNotFound(ClipId),
    #[error("asset {0} not found")]
    AssetNotFound(AssetId),
    #[error("invalid edit: {0}")]
    InvalidEdit(&'static str),
    #[error("project schema version {0} is newer than supported version {1}")]
    UnsupportedSchema(u32, u32),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

pub type ProjectResult<T> = Result<T, ProjectError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    #[default]
    Audio,
    Instrument,
    Video,
    Bus,
}

impl TrackKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Audio => "Audio",
            Self::Instrument => "Instrumento",
            Self::Video => "Video",
            Self::Bus => "Bus",
        }
    }

    pub fn default_color(self) -> [u8; 3] {
        match self {
            Self::Audio => [61, 156, 190],
            Self::Instrument => [181, 138, 74],
            Self::Video => [128, 103, 181],
            Self::Bus => [94, 148, 112],
        }
    }

    pub fn default_height(self) -> f32 {
        match self {
            Self::Audio | Self::Instrument => 88.0,
            Self::Video => 132.0,
            Self::Bus => 64.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    #[default]
    Audio,
    Video,
    Midi,
}

impl AssetKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Audio => "Audio",
            Self::Video => "Video",
            Self::Midi => "MIDI",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PluginFormat {
    #[default]
    Builtin,
    Vst2,
    Vst3,
    Clap,
    Lv2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InputSource {
    #[default]
    None,
    /// Zero-based hardware input channel.
    Mono(u16),
    /// Zero-based left and right hardware input channels.
    Stereo(u16, u16),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TempoMap {
    pub bpm: f64,
    pub time_sig_num: u8,
    pub time_sig_den: u8,
}

impl Default for TempoMap {
    fn default() -> Self {
        Self {
            bpm: 120.0,
            time_sig_num: 4,
            time_sig_den: 4,
        }
    }
}

impl TempoMap {
    pub fn seconds_per_beat(&self) -> f64 {
        60.0 / self.bpm.max(1.0)
    }

    pub fn samples_per_beat(&self, sample_rate: u32) -> f64 {
        self.seconds_per_beat() * sample_rate as f64
    }

    pub fn beat_at(&self, samples: i64, sample_rate: u32) -> f64 {
        samples as f64 / self.samples_per_beat(sample_rate).max(1.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub codec: String,
    pub duration_samples: i64,
}

impl VideoInfo {
    pub fn fps(&self) -> f64 {
        if self.fps_den == 0 {
            0.0
        } else {
            self.fps_num as f64 / self.fps_den as f64
        }
    }

    pub fn duration_seconds(&self, sample_rate: u32) -> f64 {
        self.duration_samples as f64 / sample_rate.max(1) as f64
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub id: AssetId,
    pub path: PathBuf,
    pub kind: AssetKind,
    pub name: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_samples: i64,
    #[serde(default)]
    pub video: Option<VideoInfo>,
}

impl Asset {
    pub fn is_video(&self) -> bool {
        self.kind == AssetKind::Video
    }

    pub fn duration_seconds(&self) -> f64 {
        self.duration_samples as f64 / self.sample_rate.max(1) as f64
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectSlot {
    pub id: PluginSlotId,
    pub name: String,
    pub format: PluginFormat,
    pub path: PathBuf,
    #[serde(default)]
    pub bypassed: bool,
    /// Optional sidecar file (relative to the project) containing the plugin state.
    #[serde(default)]
    pub state_path: Option<PathBuf>,
    /// Built-in effect identifier. `None` for external plugins.
    #[serde(default)]
    pub builtin: Option<String>,
    /// Normalized parameter values for the generic/built-in editor.
    #[serde(default)]
    pub params: BTreeMap<u32, f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: ClipId,
    pub asset_id: AssetId,
    pub name: String,
    /// Timeline position in samples.
    pub start: i64,
    /// Offset into the source asset in samples.
    pub offset: i64,
    /// Playback length in samples.
    pub duration: i64,
    pub fade_in: i64,
    pub fade_out: i64,
    pub gain_db: f32,
    #[serde(default)]
    pub color: Option<[u8; 3]>,
}

impl Clip {
    pub fn new(asset_id: AssetId, name: impl Into<String>, start: i64, duration: i64) -> Self {
        Self {
            id: ClipId::new(),
            asset_id,
            name: name.into(),
            start,
            offset: 0,
            duration,
            fade_in: 0,
            fade_out: 0,
            gain_db: 0.0,
            color: None,
        }
    }

    pub fn end(&self) -> i64 {
        self.start + self.duration
    }

    pub fn source_end(&self) -> i64 {
        self.offset + self.duration
    }

    pub fn contains(&self, sample: i64) -> bool {
        sample >= self.start && sample < self.end()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MidiNote {
    pub id: MidiNoteId,
    pub pitch: u8,
    pub velocity: u8,
    /// Start relative to the MIDI clip, in beats.
    pub start_beats: f64,
    /// Duration in beats.
    pub duration_beats: f64,
}

impl MidiNote {
    pub fn new(pitch: u8, velocity: u8, start_beats: f64, duration_beats: f64) -> Self {
        Self {
            id: MidiNoteId::new(),
            pitch: pitch.min(127),
            velocity: velocity.clamp(1, 127),
            start_beats: start_beats.max(0.0),
            duration_beats: duration_beats.max(0.01),
        }
    }

    pub fn end_beats(&self) -> f64 {
        self.start_beats + self.duration_beats
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MidiClip {
    pub id: ClipId,
    pub name: String,
    /// Timeline position in samples.
    pub start: i64,
    /// Clip length in samples.
    pub duration: i64,
    #[serde(default)]
    pub notes: Vec<MidiNote>,
}

impl MidiClip {
    pub fn new(name: impl Into<String>, start: i64, duration: i64) -> Self {
        Self {
            id: ClipId::new(),
            name: name.into(),
            start,
            duration: duration.max(1),
            notes: Vec::new(),
        }
    }

    pub fn end(&self) -> i64 {
        self.start + self.duration
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: TrackId,
    pub name: String,
    pub kind: TrackKind,
    pub gain_db: f32,
    /// -1.0 (left) ..= 1.0 (right)
    pub pan: f32,
    pub muted: bool,
    pub solo: bool,
    pub armed: bool,
    pub input: InputSource,
    pub height: f32,
    pub color: [u8; 3],
    #[serde(default)]
    pub clips: Vec<Clip>,
    #[serde(default)]
    pub midi_clips: Vec<MidiClip>,
    #[serde(default)]
    pub effects: Vec<EffectSlot>,
    /// Instrument plugin for instrument tracks.
    #[serde(default)]
    pub instrument: Option<EffectSlot>,
    /// Audio output destination. `None` is the master bus.
    #[serde(default)]
    pub output: Option<TrackId>,
}

impl Track {
    pub fn new(kind: TrackKind, name: impl Into<String>) -> Self {
        Self {
            id: TrackId::new(),
            name: name.into(),
            kind,
            gain_db: 0.0,
            pan: 0.0,
            muted: false,
            solo: false,
            armed: false,
            input: InputSource::None,
            height: kind.default_height(),
            color: kind.default_color(),
            clips: Vec::new(),
            midi_clips: Vec::new(),
            effects: Vec::new(),
            instrument: None,
            output: None,
        }
    }

    pub fn clip(&self, id: ClipId) -> Option<&Clip> {
        self.clips.iter().find(|c| c.id == id)
    }

    pub fn clip_mut(&mut self, id: ClipId) -> Option<&mut Clip> {
        self.clips.iter_mut().find(|c| c.id == id)
    }

    pub fn add_clip(&mut self, clip: Clip) -> ClipId {
        let id = clip.id;
        self.clips.push(clip);
        self.clips.sort_by_key(|c| c.start);
        id
    }

    pub fn remove_clip(&mut self, id: ClipId) -> Option<Clip> {
        let index = self.clips.iter().position(|c| c.id == id)?;
        Some(self.clips.remove(index))
    }

    pub fn midi_clip(&self, id: ClipId) -> Option<&MidiClip> {
        self.midi_clips.iter().find(|clip| clip.id == id)
    }

    pub fn midi_clip_mut(&mut self, id: ClipId) -> Option<&mut MidiClip> {
        self.midi_clips.iter_mut().find(|clip| clip.id == id)
    }

    pub fn add_midi_clip(&mut self, clip: MidiClip) -> ClipId {
        let id = clip.id;
        self.midi_clips.push(clip);
        self.midi_clips.sort_by_key(|clip| clip.start);
        id
    }

    pub fn remove_midi_clip(&mut self, id: ClipId) -> Option<MidiClip> {
        let index = self.midi_clips.iter().position(|clip| clip.id == id)?;
        Some(self.midi_clips.remove(index))
    }

    pub fn duration_samples(&self) -> i64 {
        self.clips
            .iter()
            .map(Clip::end)
            .chain(self.midi_clips.iter().map(MidiClip::end))
            .max()
            .unwrap_or(0)
    }

    pub fn clips_at(&self, sample: i64) -> impl Iterator<Item = &Clip> {
        self.clips.iter().filter(move |c| c.contains(sample))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub id: MarkerId,
    pub position: i64,
    pub name: String,
    pub color: [u8; 3],
}

impl Marker {
    pub fn new(position: i64, name: impl Into<String>) -> Self {
        Self {
            id: MarkerId::new(),
            position,
            name: name.into(),
            color: [235, 190, 80],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub schema_version: u32,
    pub name: String,
    pub sample_rate: u32,
    pub tempo: TempoMap,
    pub master_gain_db: f32,
    pub tracks: Vec<Track>,
    pub assets: Vec<Asset>,
    #[serde(default)]
    pub master_effects: Vec<EffectSlot>,
    #[serde(default)]
    pub markers: Vec<Marker>,
    #[serde(default)]
    pub video_asset: Option<AssetId>,
    #[serde(default)]
    pub automation: Vec<AutomationLane>,
}

impl Project {
    pub fn new(name: impl Into<String>, sample_rate: u32) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            name: name.into(),
            sample_rate,
            tempo: TempoMap::default(),
            master_gain_db: 0.0,
            tracks: Vec::new(),
            assets: Vec::new(),
            master_effects: Vec::new(),
            markers: Vec::new(),
            video_asset: None,
            automation: Vec::new(),
        }
    }

    pub fn automation_lane(&self, id: AutomationLaneId) -> Option<&AutomationLane> {
        self.automation.iter().find(|lane| lane.id == id)
    }

    pub fn automation_lane_mut(&mut self, id: AutomationLaneId) -> Option<&mut AutomationLane> {
        self.automation.iter_mut().find(|lane| lane.id == id)
    }

    /// Returns the lane that already controls `target`, or creates one with the
    /// supplied display metadata.
    pub fn ensure_automation_lane(
        &mut self,
        target: AutomationTarget,
        name: impl Into<String>,
        min: f32,
        max: f32,
        default: f32,
        unit: impl Into<String>,
    ) -> AutomationLaneId {
        if let Some(lane) = self.automation.iter().find(|lane| lane.target == target) {
            return lane.id;
        }
        let lane = AutomationLane::new(target, name).with_range(min, max, default, unit);
        let id = lane.id;
        self.automation.push(lane);
        id
    }

    pub fn track(&self, id: TrackId) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn track_mut(&mut self, id: TrackId) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }

    /// Returns true if routing `track` to `output` would create a cycle.
    pub fn would_create_route_cycle(&self, track: TrackId, output: Option<TrackId>) -> bool {
        let mut current = output;
        while let Some(id) = current {
            if id == track {
                return true;
            }
            current = self.track(id).and_then(|candidate| candidate.output);
        }
        false
    }

    /// Validates and applies an audio output route.
    pub fn set_track_output(
        &mut self,
        track: TrackId,
        output: Option<TrackId>,
    ) -> ProjectResult<()> {
        let Some(source) = self.track(track) else {
            return Err(ProjectError::TrackNotFound(track));
        };
        if source.kind == TrackKind::Video {
            return Err(ProjectError::InvalidEdit(
                "las pistas de video no tienen salida de audio",
            ));
        }
        if let Some(destination) = output {
            let Some(target) = self.track(destination) else {
                return Err(ProjectError::TrackNotFound(destination));
            };
            if target.kind != TrackKind::Bus {
                return Err(ProjectError::InvalidEdit(
                    "la salida de audio debe ser un bus",
                ));
            }
            if self.would_create_route_cycle(track, output) {
                return Err(ProjectError::InvalidEdit("routing circular"));
            }
        }
        if let Some(source) = self.track_mut(track) {
            source.output = output;
        }
        Ok(())
    }

    /// Audio tracks/buses in a stable topological order (leaves first).
    pub fn audio_tracks_in_order(&self) -> Vec<TrackId> {
        fn visit(
            project: &Project,
            id: TrackId,
            visiting: &mut Vec<TrackId>,
            done: &mut Vec<TrackId>,
        ) {
            if done.contains(&id) || visiting.contains(&id) {
                return;
            }
            visiting.push(id);
            let output = project.track(id).and_then(|track| track.output);
            if let Some(output) = output {
                visit(project, output, visiting, done);
            }
            visiting.retain(|candidate| *candidate != id);
            done.push(id);
        }

        let mut done = Vec::new();
        for track in &self.tracks {
            if matches!(
                track.kind,
                TrackKind::Audio | TrackKind::Instrument | TrackKind::Bus
            ) {
                visit(self, track.id, &mut Vec::new(), &mut done);
            }
        }
        done
    }

    pub fn track_index(&self, id: TrackId) -> Option<usize> {
        self.tracks.iter().position(|t| t.id == id)
    }

    pub fn add_track(&mut self, kind: TrackKind, name: impl Into<String>) -> TrackId {
        let track = Track::new(kind, name);
        let id = track.id;
        self.tracks.push(track);
        id
    }

    pub fn remove_track(&mut self, id: TrackId) -> Option<Track> {
        let index = self.track_index(id)?;
        Some(self.tracks.remove(index))
    }

    pub fn move_track(&mut self, id: TrackId, new_index: usize) -> ProjectResult<()> {
        let index = self
            .track_index(id)
            .ok_or(ProjectError::TrackNotFound(id))?;
        let track = self.tracks.remove(index);
        let target = new_index.min(self.tracks.len());
        self.tracks.insert(target, track);
        Ok(())
    }

    pub fn asset(&self, id: AssetId) -> Option<&Asset> {
        self.assets.iter().find(|a| a.id == id)
    }

    pub fn asset_mut(&mut self, id: AssetId) -> Option<&mut Asset> {
        self.assets.iter_mut().find(|a| a.id == id)
    }

    pub fn midi_clip(&self, track_id: TrackId, clip_id: ClipId) -> Option<&MidiClip> {
        self.track(track_id)?.midi_clip(clip_id)
    }

    pub fn midi_clip_mut(&mut self, track_id: TrackId, clip_id: ClipId) -> Option<&mut MidiClip> {
        self.track_mut(track_id)?.midi_clip_mut(clip_id)
    }

    pub fn add_midi_clip(&mut self, track_id: TrackId, clip: MidiClip) -> ProjectResult<ClipId> {
        let track = self
            .track_mut(track_id)
            .ok_or(ProjectError::TrackNotFound(track_id))?;
        Ok(track.add_midi_clip(clip))
    }

    pub fn remove_midi_clip(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
    ) -> ProjectResult<MidiClip> {
        let track = self
            .track_mut(track_id)
            .ok_or(ProjectError::TrackNotFound(track_id))?;
        track
            .remove_midi_clip(clip_id)
            .ok_or(ProjectError::ClipNotFound(clip_id))
    }

    pub fn add_asset(&mut self, asset: Asset) -> AssetId {
        let id = asset.id;
        self.assets.push(asset);
        id
    }

    pub fn clip(&self, track_id: TrackId, clip_id: ClipId) -> Option<&Clip> {
        self.track(track_id)?.clip(clip_id)
    }

    pub fn clip_mut(&mut self, track_id: TrackId, clip_id: ClipId) -> Option<&mut Clip> {
        self.track_mut(track_id)?.clip_mut(clip_id)
    }

    pub fn add_clip(&mut self, track_id: TrackId, clip: Clip) -> ProjectResult<ClipId> {
        let track = self
            .track_mut(track_id)
            .ok_or(ProjectError::TrackNotFound(track_id))?;
        let id = track.add_clip(clip);
        Ok(id)
    }

    pub fn remove_clip(&mut self, track_id: TrackId, clip_id: ClipId) -> ProjectResult<Clip> {
        let track = self
            .track_mut(track_id)
            .ok_or(ProjectError::TrackNotFound(track_id))?;
        track
            .remove_clip(clip_id)
            .ok_or(ProjectError::ClipNotFound(clip_id))
    }

    pub fn split_clip(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
        at: i64,
    ) -> ProjectResult<ClipId> {
        let track = self
            .track_mut(track_id)
            .ok_or(ProjectError::TrackNotFound(track_id))?;
        let index = track
            .clips
            .iter()
            .position(|c| c.id == clip_id)
            .ok_or(ProjectError::ClipNotFound(clip_id))?;

        let original = track.clips[index].clone();
        if at <= original.start || at >= original.end() {
            return Err(ProjectError::InvalidEdit(
                "split point must be strictly inside the clip",
            ));
        }

        let left_len = at - original.start;
        let right_len = original.duration - left_len;

        let mut left = original.clone();
        left.duration = left_len;
        left.fade_in = left.fade_in.clamp(0, left_len);
        left.fade_out = 0;

        let mut right = original.clone();
        right.id = ClipId::new();
        right.start = at;
        right.offset = original.offset + left_len;
        right.duration = right_len;
        right.fade_in = 0;
        right.fade_out = right.fade_out.clamp(0, right_len);

        let right_id = right.id;
        track.clips[index] = left;
        track.clips.insert(index + 1, right);
        Ok(right_id)
    }

    pub fn move_clip(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
        new_start: i64,
    ) -> ProjectResult<()> {
        let clip = self
            .clip_mut(track_id, clip_id)
            .ok_or(ProjectError::ClipNotFound(clip_id))?;
        clip.start = new_start.max(0);
        if let Some(track) = self.track_mut(track_id) {
            track.clips.sort_by_key(|c| c.start);
        }
        Ok(())
    }

    pub fn trim_clip_start(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
        new_start: i64,
    ) -> ProjectResult<()> {
        let clip = self
            .clip_mut(track_id, clip_id)
            .ok_or(ProjectError::ClipNotFound(clip_id))?;
        let max = clip.end();
        let new_start = new_start.clamp(0, max - 1);
        let delta = new_start - clip.start;
        clip.start = new_start;
        clip.offset = (clip.offset + delta).max(0);
        clip.duration = (clip.duration - delta).max(1);
        clip.fade_in = clip.fade_in.clamp(0, clip.duration);
        clip.fade_out = clip.fade_out.clamp(0, clip.duration);
        Ok(())
    }

    pub fn trim_clip_end(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
        new_end: i64,
    ) -> ProjectResult<()> {
        let clip = self
            .clip_mut(track_id, clip_id)
            .ok_or(ProjectError::ClipNotFound(clip_id))?;
        let new_end = new_end.max(clip.start + 1);
        clip.duration = new_end - clip.start;
        clip.fade_in = clip.fade_in.clamp(0, clip.duration);
        clip.fade_out = clip.fade_out.clamp(0, clip.duration);
        Ok(())
    }

    pub fn duration_samples(&self) -> i64 {
        self.tracks
            .iter()
            .map(Track::duration_samples)
            .max()
            .unwrap_or(0)
    }

    pub fn duration_seconds(&self) -> f64 {
        self.duration_samples() as f64 / self.sample_rate.max(1) as f64
    }

    /// Returns true when at least one track is soloed. Tracks that are not
    /// soloed should be muted in that case.
    pub fn any_solo(&self) -> bool {
        self.tracks.iter().any(|t| t.solo)
    }

    pub fn track_is_audible(&self, track: &Track) -> bool {
        !track.muted && (!self.any_solo() || track.solo)
    }

    /// Tracks that must be rendered when solo is considered.
    ///
    /// Soloing a track keeps its routing ancestors (the buses it feeds) alive,
    /// while soloing a bus also keeps every track routed into it. Muted tracks
    /// are still returned here; callers combine this set with [`Track::muted`].
    pub fn mix_audible_tracks(&self) -> HashSet<TrackId> {
        let candidates: Vec<&Track> = self
            .tracks
            .iter()
            .filter(|track| {
                matches!(
                    track.kind,
                    TrackKind::Audio | TrackKind::Instrument | TrackKind::Bus
                )
            })
            .collect();
        if !self.any_solo() {
            return candidates.into_iter().map(|track| track.id).collect();
        }

        let mut keep: HashSet<TrackId> = candidates
            .iter()
            .filter(|track| track.solo)
            .map(|track| track.id)
            .collect();
        let soloed_buses: HashSet<TrackId> = candidates
            .iter()
            .filter(|track| track.solo && track.kind == TrackKind::Bus)
            .map(|track| track.id)
            .collect();

        // Soloing a bus makes everything routed into it audible.
        for track in &candidates {
            let mut current = track.output;
            while let Some(id) = current {
                if soloed_buses.contains(&id) {
                    keep.insert(track.id);
                    break;
                }
                current = self.track(id).and_then(|candidate| candidate.output);
            }
        }

        // Keep every bus that receives audio from a kept track.
        loop {
            let mut changed = false;
            let current: Vec<TrackId> = keep.iter().copied().collect();
            for id in current {
                if let Some(output) = self.track(id).and_then(|track| track.output)
                    && keep.insert(output)
                {
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        keep
    }

    pub fn validate(&self) -> ProjectResult<()> {
        if self.schema_version > SCHEMA_VERSION {
            return Err(ProjectError::UnsupportedSchema(
                self.schema_version,
                SCHEMA_VERSION,
            ));
        }
        if self.sample_rate == 0 {
            return Err(ProjectError::InvalidEdit("sample rate must be non-zero"));
        }
        for track in &self.tracks {
            for clip in &track.midi_clips {
                if clip.duration <= 0 {
                    return Err(ProjectError::InvalidEdit(
                        "MIDI clip duration must be positive",
                    ));
                }
                for note in &clip.notes {
                    if note.pitch > 127 || note.velocity == 0 {
                        return Err(ProjectError::InvalidEdit("invalid MIDI note"));
                    }
                    if note.start_beats < 0.0 || note.duration_beats <= 0.0 {
                        return Err(ProjectError::InvalidEdit("invalid MIDI note timing"));
                    }
                }
            }
            for clip in &track.clips {
                if clip.duration <= 0 {
                    return Err(ProjectError::InvalidEdit("clip duration must be positive"));
                }
                if clip.offset < 0 {
                    return Err(ProjectError::InvalidEdit(
                        "clip offset must be non-negative",
                    ));
                }
                if self.asset(clip.asset_id).is_none() {
                    return Err(ProjectError::AssetNotFound(clip.asset_id));
                }
            }
        }
        if self.automation.iter().any(|lane| !lane.valid()) {
            return Err(ProjectError::InvalidEdit(
                "automation points must be finite, sorted and non-negative",
            ));
        }
        Ok(())
    }

    pub fn to_json(&self) -> ProjectResult<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json(json: &str) -> ProjectResult<Self> {
        let mut project: Project = serde_json::from_str(json)?;
        project.migrate()?;
        project.validate()?;
        Ok(project)
    }

    fn migrate(&mut self) -> ProjectResult<()> {
        if self.schema_version > SCHEMA_VERSION {
            return Err(ProjectError::UnsupportedSchema(
                self.schema_version,
                SCHEMA_VERSION,
            ));
        }
        // Future migrations go here, one step at a time.
        self.schema_version = SCHEMA_VERSION;
        Ok(())
    }

    pub fn save(&self, path: &Path) -> ProjectResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut copy = self.clone();
        let base = path.parent().unwrap_or_else(|| Path::new("."));
        copy.relativize_paths(base);
        let json = copy.to_json()?;
        let tmp = path.with_extension("klyntone.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn load(path: &Path) -> ProjectResult<Self> {
        let json = std::fs::read_to_string(path)?;
        let mut project = Self::from_json(&json)?;
        let base = path.parent().unwrap_or_else(|| Path::new("."));
        project.absolutize_paths(base);
        Ok(project)
    }

    fn relativize_paths(&mut self, base: &Path) {
        for asset in &mut self.assets {
            if let Ok(relative) = asset.path.strip_prefix(base) {
                asset.path = relative.to_path_buf();
            }
        }
        for track in &mut self.tracks {
            for effect in &mut track.effects {
                relativize_effect(effect, base);
            }
            if let Some(instrument) = &mut track.instrument {
                relativize_effect(instrument, base);
            }
        }
        for effect in &mut self.master_effects {
            relativize_effect(effect, base);
        }
    }

    fn absolutize_paths(&mut self, base: &Path) {
        for asset in &mut self.assets {
            if asset.path.is_relative() {
                asset.path = base.join(&asset.path);
            }
        }
        for track in &mut self.tracks {
            for effect in &mut track.effects {
                absolutize_effect(effect, base);
            }
            if let Some(instrument) = &mut track.instrument {
                absolutize_effect(instrument, base);
            }
        }
        for effect in &mut self.master_effects {
            absolutize_effect(effect, base);
        }
    }
}

fn relativize_effect(effect: &mut EffectSlot, base: &Path) {
    if let Ok(relative) = effect.path.strip_prefix(base) {
        effect.path = relative.to_path_buf();
    }
    if let Some(state) = &effect.state_path
        && let Ok(relative) = state.strip_prefix(base)
    {
        effect.state_path = Some(relative.to_path_buf());
    }
}

fn absolutize_effect(effect: &mut EffectSlot, base: &Path) {
    if effect.path.is_relative() {
        effect.path = base.join(&effect.path);
    }
    if let Some(state) = &effect.state_path
        && state.is_relative()
    {
        effect.state_path = Some(base.join(state));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_project() -> (Project, TrackId, AssetId) {
        let mut project = Project::new("Test", 48_000);
        let track = project.add_track(TrackKind::Audio, "Audio 1");
        let asset = Asset {
            id: AssetId::new(),
            path: PathBuf::from("/tmp/test.wav"),
            kind: AssetKind::Audio,
            name: "test.wav".to_string(),
            sample_rate: 48_000,
            channels: 2,
            duration_samples: 48_000 * 10,
            video: None,
        };
        let asset_id = project.add_asset(asset);
        (project, track, asset_id)
    }

    #[test]
    fn add_and_split_clip() {
        let (mut project, track, asset) = fixture_project();
        let clip = Clip {
            offset: 1_000,
            ..Clip::new(asset, "clip", 2_000, 8_000)
        };
        let clip_id = project.add_clip(track, clip).unwrap();
        let right = project.split_clip(track, clip_id, 6_000).unwrap();

        let left = project.clip(track, clip_id).unwrap();
        let right = project.clip(track, right).unwrap();
        assert_eq!(left.start, 2_000);
        assert_eq!(left.duration, 4_000);
        assert_eq!(left.offset, 1_000);
        assert_eq!(right.start, 6_000);
        assert_eq!(right.duration, 4_000);
        assert_eq!(right.offset, 5_000);
        assert_eq!(project.duration_samples(), 10_000);
    }

    #[test]
    fn split_outside_clip_is_rejected() {
        let (mut project, track, asset) = fixture_project();
        let clip_id = project
            .add_clip(track, Clip::new(asset, "clip", 2_000, 1_000))
            .unwrap();
        assert!(project.split_clip(track, clip_id, 2_000).is_err());
        assert!(project.split_clip(track, clip_id, 3_000).is_err());
    }

    #[test]
    fn trim_and_move_clip() {
        let (mut project, track, asset) = fixture_project();
        let clip_id = project
            .add_clip(track, Clip::new(asset, "clip", 1_000, 5_000))
            .unwrap();
        project.trim_clip_start(track, clip_id, 2_000).unwrap();
        let clip = project.clip(track, clip_id).unwrap();
        assert_eq!(clip.start, 2_000);
        assert_eq!(clip.offset, 1_000);
        assert_eq!(clip.duration, 4_000);

        project.trim_clip_end(track, clip_id, 5_000).unwrap();
        assert_eq!(project.clip(track, clip_id).unwrap().duration, 3_000);

        project.move_clip(track, clip_id, 10_000).unwrap();
        assert_eq!(project.clip(track, clip_id).unwrap().start, 10_000);
    }

    #[test]
    fn save_and_load_roundtrip_relativizes_paths() {
        let dir = tempfile::tempdir().unwrap();
        let project_path = dir.path().join("song.klyntone");
        let (mut project, _track, _asset) = fixture_project();
        project.assets[0].path = dir.path().join("media").join("test.wav");
        project.save(&project_path).unwrap();

        let raw = std::fs::read_to_string(&project_path).unwrap();
        assert!(raw.contains("media/test.wav") || raw.contains("media\\test.wav"));

        let loaded = Project::load(&project_path).unwrap();
        assert_eq!(loaded.name, "Test");
        assert_eq!(loaded.sample_rate, 48_000);
        assert_eq!(
            loaded.assets[0].path,
            dir.path().join("media").join("test.wav")
        );
    }

    #[test]
    fn save_and_load_roundtrip_relativizes_instrument_paths() {
        let dir = tempfile::tempdir().unwrap();
        let project_path = dir.path().join("instrument.klyntone");
        let mut project = Project::new("Instrument", 48_000);
        let track = project.add_track(TrackKind::Instrument, "Synth");
        let instrument = EffectSlot {
            id: PluginSlotId::new(),
            name: "Synth".to_string(),
            format: PluginFormat::Vst3,
            path: dir.path().join("plugins").join("synth.vst3"),
            bypassed: false,
            state_path: Some(dir.path().join("states").join("synth.bin")),
            builtin: None,
            params: BTreeMap::new(),
        };
        project.track_mut(track).unwrap().instrument = Some(instrument);
        project.save(&project_path).unwrap();

        let raw = std::fs::read_to_string(&project_path).unwrap();
        assert!(raw.contains("plugins/synth.vst3") || raw.contains("plugins\\synth.vst3"));
        assert!(raw.contains("states/synth.bin") || raw.contains("states\\synth.bin"));

        let loaded = Project::load(&project_path).unwrap();
        let instrument = loaded
            .track(track)
            .and_then(|track| track.instrument.as_ref())
            .expect("instrument survives roundtrip");
        assert_eq!(
            instrument.path,
            dir.path().join("plugins").join("synth.vst3")
        );
        assert_eq!(
            instrument.state_path.as_deref(),
            Some(dir.path().join("states").join("synth.bin").as_path())
        );
    }

    #[test]
    fn duration_and_solo() {
        let (mut project, track, asset) = fixture_project();
        project
            .add_clip(track, Clip::new(asset, "one", 0, 1_000))
            .unwrap();
        project
            .add_clip(track, Clip::new(asset, "two", 5_000, 2_000))
            .unwrap();
        assert_eq!(project.duration_samples(), 7_000);
        assert!(!project.any_solo());
        project.track_mut(track).unwrap().solo = true;
        assert!(project.any_solo());
        assert!(project.track_is_audible(project.track(track).unwrap()));
    }

    #[test]
    fn automation_roundtrip_preserves_lanes() {
        let mut project = Project::new("Automation", 48_000);
        let track = project.add_track(TrackKind::Audio, "Audio");
        let gain = project.ensure_automation_lane(
            AutomationTarget::TrackGain { track },
            "Volumen",
            -60.0,
            24.0,
            0.0,
            "dB",
        );
        let lane = project.automation_lane_mut(gain).unwrap();
        lane.set_point(0.0, -12.0);
        lane.set_point(4.0, 0.0);

        let slot = PluginSlotId::new();
        let effect = project.ensure_automation_lane(
            AutomationTarget::Effect {
                track: None,
                slot,
                param: 1,
            },
            "Mezcla",
            0.0,
            1.0,
            0.5,
            "",
        );
        project
            .automation_lane_mut(effect)
            .unwrap()
            .set_point(2.0, 0.25);

        let loaded = Project::from_json(&project.to_json().unwrap()).unwrap();
        assert_eq!(loaded.automation, project.automation);
        assert_eq!(
            loaded.automation_lane(gain).unwrap().value_at(2.0),
            Some(-6.0)
        );
        assert_eq!(
            loaded.automation_lane(effect).unwrap().target,
            AutomationTarget::Effect {
                track: None,
                slot,
                param: 1,
            }
        );
    }

    #[test]
    fn ensure_automation_lane_reuses_existing_target() {
        let mut project = Project::new("Automation", 48_000);
        let track = project.add_track(TrackKind::Audio, "Audio");
        let first = project.ensure_automation_lane(
            AutomationTarget::TrackGain { track },
            "Volumen",
            -60.0,
            24.0,
            0.0,
            "dB",
        );
        let again = project.ensure_automation_lane(
            AutomationTarget::TrackGain { track },
            "Otro nombre",
            -12.0,
            12.0,
            0.0,
            "dB",
        );
        assert_eq!(first, again);
        assert_eq!(project.automation.len(), 1);
        assert_eq!(project.automation_lane(first).unwrap().name, "Volumen");

        let pan = project.ensure_automation_lane(
            AutomationTarget::TrackPan { track },
            "Pan",
            -1.0,
            1.0,
            0.0,
            "",
        );
        assert_ne!(pan, first);
        assert_eq!(project.automation.len(), 2);
    }

    #[test]
    fn validate_rejects_invalid_automation_points() {
        use crate::automation::AutomationPoint;

        let mut project = Project::new("Automation", 48_000);
        let track = project.add_track(TrackKind::Audio, "Audio");
        let id = project.ensure_automation_lane(
            AutomationTarget::TrackGain { track },
            "Volumen",
            -60.0,
            24.0,
            0.0,
            "dB",
        );
        project.automation_lane_mut(id).unwrap().points.extend([
            AutomationPoint {
                beat: 4.0,
                value: 0.0,
            },
            AutomationPoint {
                beat: 2.0,
                value: -6.0,
            },
        ]);
        assert!(project.validate().is_err(), "unsorted points must fail");

        let lane = project.automation_lane_mut(id).unwrap();
        lane.points.clear();
        lane.points.push(AutomationPoint {
            beat: 1.0,
            value: f32::NAN,
        });
        assert!(project.validate().is_err(), "non-finite values must fail");
    }
}

#[cfg(test)]
mod routing_tests {
    use super::*;

    #[test]
    fn new_track_defaults_to_master_and_no_instrument() {
        let track = Track::new(TrackKind::Audio, "Audio");
        assert_eq!(track.output, None);
        assert!(track.instrument.is_none());
        assert!(track.effects.is_empty());
    }

    #[test]
    fn bus_routing_rejects_cycles_and_non_buses() {
        let mut project = Project::new("routing", 48_000);
        let audio = project.add_track(TrackKind::Audio, "Audio");
        let bus_a = project.add_track(TrackKind::Bus, "Bus A");
        let bus_b = project.add_track(TrackKind::Bus, "Bus B");

        project.set_track_output(audio, Some(bus_a)).unwrap();
        project.set_track_output(bus_a, Some(bus_b)).unwrap();

        assert!(
            project.set_track_output(bus_b, Some(bus_a)).is_err(),
            "bus A -> bus B -> bus A must be rejected"
        );
        assert!(
            project.set_track_output(audio, Some(audio)).is_err(),
            "a track cannot route to itself"
        );
        assert!(project.set_track_output(audio, Some(bus_a)).is_ok());
    }

    #[test]
    fn audio_order_places_buses_before_their_children() {
        let mut project = Project::new("routing", 48_000);
        let bus = project.add_track(TrackKind::Bus, "Bus");
        let audio = project.add_track(TrackKind::Audio, "Audio");
        project.set_track_output(audio, Some(bus)).unwrap();

        let order = project.audio_tracks_in_order();
        let bus_pos = order.iter().position(|id| *id == bus).unwrap();
        let audio_pos = order.iter().position(|id| *id == audio).unwrap();
        assert!(bus_pos < audio_pos);
    }

    #[test]
    fn bus_solo_keeps_its_children_audible() {
        let mut project = Project::new("solo", 48_000);
        let bus = project.add_track(TrackKind::Bus, "Bus");
        let first = project.add_track(TrackKind::Audio, "A");
        let second = project.add_track(TrackKind::Audio, "B");
        project.set_track_output(first, Some(bus)).unwrap();
        project.set_track_output(second, Some(bus)).unwrap();
        project.track_mut(bus).unwrap().solo = true;

        let audible = project.mix_audible_tracks();
        assert!(audible.contains(&bus));
        assert!(audible.contains(&first));
        assert!(audible.contains(&second));
    }

    #[test]
    fn track_solo_keeps_its_bus_but_not_siblings() {
        let mut project = Project::new("solo", 48_000);
        let bus = project.add_track(TrackKind::Bus, "Bus");
        let first = project.add_track(TrackKind::Audio, "A");
        let second = project.add_track(TrackKind::Audio, "B");
        project.set_track_output(first, Some(bus)).unwrap();
        project.set_track_output(second, Some(bus)).unwrap();
        project.track_mut(first).unwrap().solo = true;

        let audible = project.mix_audible_tracks();
        assert!(audible.contains(&bus));
        assert!(audible.contains(&first));
        assert!(!audible.contains(&second));
    }

    #[test]
    fn legacy_effect_slots_deserialize_with_defaults() {
        let json = r#"{
            "id": "00000000-0000-4000-8000-000000000001",
            "name": "Legacy",
            "format": "builtin",
            "path": ""
        }"#;
        let slot: EffectSlot = serde_json::from_str(json).unwrap();
        assert!(slot.builtin.is_none());
        assert!(slot.params.is_empty());
        assert!(!slot.bypassed);
    }
}
