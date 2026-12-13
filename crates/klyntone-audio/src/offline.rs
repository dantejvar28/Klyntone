//! Headless offline project rendering (no GUI or audio device required).
//!
//! Renders a [`Project`] (or a time/beat/bar range and optional track subset)
//! to interleaved stereo `f32` samples and/or WAV files via `hound`, supporting
//! audio clips, MIDI instrument tracks, built-in `klyntone-dsp` inserts,
//! external VST2/VST3/LV2 plugins, bus routing, automation, and latency
//! compensation.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use klyntone_core::{
    AssetId, AssetKind, EffectSlot, EnvelopePoint as CoreEnvelopePoint, PluginSlotId, Project,
    TrackId, TrackKind,
};

use crate::mix::{ClipMix, EnvelopePoint, MixSnapshot, TrackMix, apply_master_stage};
use crate::plugin_instances::{PluginInstances, load_for_slot};
use crate::plugin_state::{load_state_file, state_file_name};
use crate::processor::ProjectProcessor as ProjectProcessorTrait;
use crate::project_processor::ProjectProcessor;

/// Default block size in frames used for offline rendering.
pub const DEFAULT_OFFLINE_BLOCK_FRAMES: usize = 512;

/// Number of interleaved output channels produced by the project renderer.
pub const OFFLINE_CHANNELS: u16 = 2;

/// Errors returned by headless offline rendering.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OfflineRenderError {
    #[error("invalid render range: {0}")]
    InvalidRange(String),
    #[error("unknown track id: {0}")]
    TrackNotFound(TrackId),
    #[error("render cancelled")]
    Cancelled,
    #[error("audio processing failed: {0}")]
    Processor(String),
    #[error("failed to write WAV file: {0}")]
    Wav(String),
}

/// Time range to render from a [`Project`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum RenderRange {
    /// Render the full project from sample `0` to `project.duration_samples()`.
    #[default]
    FullProject,
    /// Render an explicit sample range `[start, end)` at `project.sample_rate`.
    Samples { start: i64, end: i64 },
    /// Render a time range in seconds `[start_sec, end_sec)`.
    Seconds { start_sec: f64, end_sec: f64 },
    /// Render a musical beat range `[start_beat, end_beat)` using `project.tempo`.
    Beats { start_beat: f64, end_beat: f64 },
    /// Render a 0-based bar range `[start_bar, end_bar)` using `project.tempo`
    /// (for example `0.0..4.0` renders the first 4 bars).
    Bars { start_bar: f64, end_bar: f64 },
}

impl RenderRange {
    /// Resolves this range to `[start_sample, end_sample)` at `project.sample_rate`.
    pub fn resolve_samples(&self, project: &Project) -> Result<(i64, i64), OfflineRenderError> {
        let sample_rate = project.sample_rate.max(1) as f64;
        match *self {
            Self::FullProject => Ok((0, project.duration_samples().max(0))),
            Self::Samples { start, end } => {
                if end < start {
                    return Err(OfflineRenderError::InvalidRange(format!(
                        "sample end ({end}) is before start ({start})"
                    )));
                }
                let start = start.max(0);
                let end = end.max(start);
                Ok((start, end))
            }
            Self::Seconds { start_sec, end_sec } => {
                if !start_sec.is_finite() || !end_sec.is_finite() {
                    return Err(OfflineRenderError::InvalidRange(
                        "seconds must be finite".to_string(),
                    ));
                }
                if end_sec < start_sec {
                    return Err(OfflineRenderError::InvalidRange(format!(
                        "end_sec ({end_sec}) is before start_sec ({start_sec})"
                    )));
                }
                let start = (start_sec.max(0.0) * sample_rate).round() as i64;
                let end = (end_sec.max(0.0) * sample_rate).round() as i64;
                Ok((start, end.max(start)))
            }
            Self::Beats {
                start_beat,
                end_beat,
            } => {
                if !start_beat.is_finite() || !end_beat.is_finite() {
                    return Err(OfflineRenderError::InvalidRange(
                        "beats must be finite".to_string(),
                    ));
                }
                if end_beat < start_beat {
                    return Err(OfflineRenderError::InvalidRange(format!(
                        "end_beat ({end_beat}) is before start_beat ({start_beat})"
                    )));
                }
                let samples_per_beat = project.tempo.samples_per_beat(project.sample_rate.max(1));
                let start = (start_beat.max(0.0) * samples_per_beat).round() as i64;
                let end = (end_beat.max(0.0) * samples_per_beat).round() as i64;
                Ok((start, end.max(start)))
            }
            Self::Bars { start_bar, end_bar } => {
                if !start_bar.is_finite() || !end_bar.is_finite() {
                    return Err(OfflineRenderError::InvalidRange(
                        "bars must be finite".to_string(),
                    ));
                }
                if end_bar < start_bar {
                    return Err(OfflineRenderError::InvalidRange(format!(
                        "end_bar ({end_bar}) is before start_bar ({start_bar})"
                    )));
                }
                let beats_per_bar = f64::from(project.tempo.time_sig_num.max(1));
                Self::Beats {
                    start_beat: start_bar * beats_per_bar,
                    end_beat: end_bar * beats_per_bar,
                }
                .resolve_samples(project)
            }
        }
    }
}

/// Which tracks to include in an offline render.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TrackSelection {
    /// Render all audible tracks according to the project's mute/solo state.
    #[default]
    AllAudible,
    /// Render only the specified tracks (plus any ancestor buses they route
    /// through, and unmuted children if a bus is selected).
    Tracks(Vec<TrackId>),
}

/// Output sample encoding when writing a WAV file with `hound`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WavSampleFormat {
    Pcm16,
    Pcm24,
    #[default]
    Float32,
}

/// Decoded audio assets ready to build [`MixSnapshot`]s without repeated disk I/O.
#[derive(Debug, Clone, Default)]
pub struct DecodedAssets {
    pub samples: HashMap<AssetId, Arc<Vec<f32>>>,
    pub channels: HashMap<AssetId, u16>,
}

impl DecodedAssets {
    pub fn from_maps(
        samples: HashMap<AssetId, Arc<Vec<f32>>>,
        channels: HashMap<AssetId, u16>,
    ) -> Self {
        Self { samples, channels }
    }

    /// Decodes all audio and video assets referenced by `project` at
    /// `project.sample_rate`.
    pub fn decode_from_project(project: &Project, project_path: Option<&Path>) -> Self {
        let mut samples = HashMap::new();
        let mut channels = HashMap::new();
        for asset in &project.assets {
            if !matches!(asset.kind, AssetKind::Audio | AssetKind::Video) {
                continue;
            }
            let resolved = resolve_asset_path(&asset.path, project_path);
            match klyntone_media::decode_audio(&resolved, project.sample_rate) {
                Ok(audio) if !audio.samples.is_empty() => {
                    channels.insert(asset.id, audio.channels);
                    samples.insert(asset.id, Arc::new(audio.samples));
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(
                        %error,
                        path = %resolved.display(),
                        "offline asset decode failed"
                    );
                }
            }
        }
        Self { samples, channels }
    }
}

fn resolve_asset_path<'a>(asset_path: &'a Path, project_path: Option<&Path>) -> Cow<'a, Path> {
    if asset_path.is_file() || !asset_path.is_relative() {
        return Cow::Borrowed(asset_path);
    }
    if let Some(parent) = project_path.and_then(Path::parent) {
        let candidate = parent.join(asset_path);
        if candidate.is_file() {
            return Cow::Owned(candidate);
        }
    }
    Cow::Borrowed(asset_path)
}

/// Options controlling headless offline rendering.
#[derive(Debug, Clone)]
pub struct OfflineRenderOptions {
    pub range: RenderRange,
    pub tracks: TrackSelection,
    pub block_frames: usize,
    /// Apply `project.master_effects`, `project.master_gain_db`, and the output soft limiter.
    pub include_master_fx: bool,
    /// Optional project file path used to resolve relative asset and plugin-state sidecars.
    pub project_path: Option<PathBuf>,
    /// Optional in-memory plugin state blobs overriding sidecar files on disk.
    pub plugin_states: HashMap<PluginSlotId, Vec<u8>>,
}

impl Default for OfflineRenderOptions {
    fn default() -> Self {
        Self {
            range: RenderRange::FullProject,
            tracks: TrackSelection::AllAudible,
            block_frames: DEFAULT_OFFLINE_BLOCK_FRAMES,
            include_master_fx: true,
            project_path: None,
            plugin_states: HashMap::new(),
        }
    }
}

/// Interleaved stereo `f32` audio produced by an offline render.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedAudio {
    pub sample_rate: u32,
    pub channels: u16,
    pub frames: usize,
    /// Interleaved samples (`frames * channels`).
    pub samples: Vec<f32>,
}

fn audio_envelope(points: &[CoreEnvelopePoint]) -> Vec<EnvelopePoint> {
    points
        .iter()
        .map(|point| EnvelopePoint {
            position: point.position,
            value: point.value,
        })
        .collect()
}

/// Builds a [`MixSnapshot`] for all audible tracks in `project` using pre-decoded `assets`.
pub fn build_mix_snapshot(project: &Project, assets: &DecodedAssets) -> MixSnapshot {
    build_filtered_mix_snapshot(project, assets, &TrackSelection::AllAudible, true)
        .expect("AllAudible selection cannot fail")
}

/// Builds a [`MixSnapshot`] applying `selection` and optional master gain.
pub fn build_filtered_mix_snapshot(
    project: &Project,
    assets: &DecodedAssets,
    selection: &TrackSelection,
    include_master_gain: bool,
) -> Result<MixSnapshot, OfflineRenderError> {
    let keep = resolve_kept_tracks(project, selection)?;
    let tracks = project
        .tracks
        .iter()
        .filter(|track| {
            matches!(
                track.kind,
                TrackKind::Audio | TrackKind::Instrument | TrackKind::Bus
            )
        })
        .map(|track| {
            let clips = track
                .clips
                .iter()
                .filter_map(|clip| {
                    let pcm = assets.samples.get(&clip.asset_id)?.clone();
                    let channels = *assets.channels.get(&clip.asset_id).unwrap_or(&2);
                    Some(ClipMix {
                        start: clip.start,
                        offset: clip.offset,
                        duration: clip.duration,
                        fade_in: clip.fade_in,
                        fade_out: clip.fade_out,
                        gain_db: clip.gain_db,
                        volume_envelope: audio_envelope(&clip.volume_envelope),
                        pan_envelope: audio_envelope(&clip.pan_envelope),
                        channels,
                        pcm,
                    })
                })
                .collect();
            let muted = match selection {
                TrackSelection::AllAudible => track.muted || !keep.contains(&track.id),
                TrackSelection::Tracks(_) => !keep.contains(&track.id),
            };
            TrackMix {
                gain_db: track.gain_db,
                pan: track.pan,
                muted,
                clips,
            }
        })
        .collect();

    Ok(MixSnapshot {
        sample_rate: project.sample_rate,
        master_gain_db: if include_master_gain {
            project.master_gain_db
        } else {
            0.0
        },
        tracks,
    })
}

fn resolve_kept_tracks(
    project: &Project,
    selection: &TrackSelection,
) -> Result<HashSet<TrackId>, OfflineRenderError> {
    match selection {
        TrackSelection::AllAudible => Ok(project.mix_audible_tracks()),
        TrackSelection::Tracks(selected_ids) => {
            for &id in selected_ids {
                if project.track(id).is_none() {
                    return Err(OfflineRenderError::TrackNotFound(id));
                }
            }
            let mut keep: HashSet<TrackId> = selected_ids.iter().copied().collect();
            let selected_buses: HashSet<TrackId> = selected_ids
                .iter()
                .copied()
                .filter(|id| {
                    project
                        .track(*id)
                        .is_some_and(|track| track.kind == TrackKind::Bus)
                })
                .collect();

            if !selected_buses.is_empty() {
                for track in &project.tracks {
                    if !matches!(
                        track.kind,
                        TrackKind::Audio | TrackKind::Instrument | TrackKind::Bus
                    ) || track.muted
                    {
                        continue;
                    }
                    let mut current = track.output;
                    while let Some(id) = current {
                        if selected_buses.contains(&id) {
                            keep.insert(track.id);
                            break;
                        }
                        current = project.track(id).and_then(|candidate| candidate.output);
                    }
                }
            }

            // Keep every ancestor bus that routes kept tracks to the master bus.
            loop {
                let mut changed = false;
                let current: Vec<TrackId> = keep.iter().copied().collect();
                for id in current {
                    if let Some(output) = project.track(id).and_then(|track| track.output)
                        && keep.insert(output)
                    {
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
            }

            Ok(keep)
        }
    }
}

/// External plugin slots an offline render will open, in project order.
pub fn render_plugin_slots(project: &Project, include_master_fx: bool) -> Vec<EffectSlot> {
    let mut slots = Vec::new();
    for track in project.tracks.iter().filter(|track| {
        matches!(
            track.kind,
            TrackKind::Audio | TrackKind::Instrument | TrackKind::Bus
        )
    }) {
        if let Some(instrument) = &track.instrument
            && instrument.builtin.is_none()
        {
            slots.push(instrument.clone());
        }
        for effect in &track.effects {
            if effect.builtin.is_none() && !effect.bypassed {
                slots.push(effect.clone());
            }
        }
    }
    if include_master_fx {
        for effect in &project.master_effects {
            if effect.builtin.is_none() && !effect.bypassed {
                slots.push(effect.clone());
            }
        }
    }
    slots
}

fn plugin_state_cache_dir(project_path: Option<&Path>) -> PathBuf {
    project_path
        .and_then(Path::parent)
        .map(|parent| parent.join(".klyntone.cache").join("plugin-state"))
        .unwrap_or_else(|| std::env::temp_dir().join("klyntone-plugin-state"))
}

/// Sidecar file holding a slot's opaque plugin state.
pub fn plugin_state_sidecar(slot: &EffectSlot, project_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = &slot.state_path {
        if path.is_absolute() {
            return Some(path.clone());
        }
        return project_path
            .and_then(Path::parent)
            .map(|parent| parent.join(path));
    }
    Some(plugin_state_cache_dir(project_path).join(state_file_name(slot.id)))
}

/// One external plugin to open for an offline render and the state blob to apply.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportPluginState {
    pub slot: EffectSlot,
    pub state: Option<Vec<u8>>,
}

/// Chooses the state blob for every external plugin an offline render will open.
pub fn plan_export_plugin_states(
    slots: &[EffectSlot],
    project_path: Option<&Path>,
    memory: &HashMap<PluginSlotId, Vec<u8>>,
    mut read_sidecar: impl FnMut(&Path) -> Result<Vec<u8>, String>,
) -> Vec<ExportPluginState> {
    slots
        .iter()
        .map(|slot| {
            let state = if let Some(data) = memory.get(&slot.id) {
                Some(data.clone())
            } else {
                plugin_state_sidecar(slot, project_path)
                    .filter(|path| path.is_file())
                    .and_then(|path| match read_sidecar(&path) {
                        Ok(data) => Some(data),
                        Err(error) => {
                            tracing::warn!(
                                %error,
                                path = %path.display(),
                                plugin = %slot.name,
                                "failed to read plugin state sidecar for offline render"
                            );
                            None
                        }
                    })
            };
            ExportPluginState {
                slot: slot.clone(),
                state,
            }
        })
        .collect()
}

/// Opens private instances for every external slot in `plan` and restores saved state.
pub fn prepare_export_instances(
    project: &Project,
    block_frames: usize,
    plan: &[ExportPluginState],
) -> Result<PluginInstances, String> {
    let instances = PluginInstances::default();
    for entry in plan {
        let slot = &entry.slot;
        let plugin = load_for_slot(
            slot.id,
            slot.format,
            &slot.path,
            &slot.params,
            project.sample_rate,
            block_frames,
            Some(&instances),
        )?;
        let Some(state) = &entry.state else {
            continue;
        };
        if let Err(error) = plugin.load_state(state) {
            tracing::warn!(
                %error,
                plugin = %slot.name,
                format = ?slot.format,
                "failed to restore plugin state for offline render; using defaults"
            );
        }
    }
    Ok(instances)
}

/// Renders a [`Project`] in headless mode using `options`, automatically decoding
/// project audio assets from disk and restoring any saved plugin state.
pub fn render_project_offline(
    project: &Project,
    options: &OfflineRenderOptions,
) -> Result<RenderedAudio, OfflineRenderError> {
    let assets = DecodedAssets::decode_from_project(project, options.project_path.as_deref());
    render_project_with_assets(project, &assets, options)
}

/// Renders a [`Project`] using pre-decoded `assets` (avoiding disk audio I/O).
pub fn render_project_with_assets(
    project: &Project,
    assets: &DecodedAssets,
    options: &OfflineRenderOptions,
) -> Result<RenderedAudio, OfflineRenderError> {
    render_project_with_control(project, Some(assets), None, options, None, None, |_| {})
}

/// Full-control headless render entry point shared by the offline API and `klyntone-app`.
///
/// - When `snapshot_override` is `Some`, it is used directly; otherwise a
///   filtered [`MixSnapshot`] is constructed from `assets` (or decoded if `None`).
/// - When `instances` is `None`, external plugin instances are opened privately
///   and restored from `options.plugin_states` / sidecar files.
pub fn render_project_with_control<F>(
    project: &Project,
    assets: Option<&DecodedAssets>,
    snapshot_override: Option<&MixSnapshot>,
    options: &OfflineRenderOptions,
    instances: Option<&PluginInstances>,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<RenderedAudio, OfflineRenderError>
where
    F: FnMut(f32),
{
    let block_frames = options.block_frames.max(1);
    let (start_sample, end_sample) = options.range.resolve_samples(project)?;
    let duration = (end_sample - start_sample).max(0);
    let channels = OFFLINE_CHANNELS as usize;

    if duration == 0 {
        // Still validate track selection even on a zero-length range.
        let _ = resolve_kept_tracks(project, &options.tracks)?;
        return Ok(RenderedAudio {
            sample_rate: project.sample_rate,
            channels: OFFLINE_CHANNELS,
            frames: 0,
            samples: Vec::new(),
        });
    }

    let owned_assets;
    let owned_snapshot;
    let snapshot: &MixSnapshot = if let Some(snapshot) = snapshot_override {
        snapshot
    } else {
        let resolved_assets = match assets {
            Some(assets) => assets,
            None => {
                owned_assets =
                    DecodedAssets::decode_from_project(project, options.project_path.as_deref());
                &owned_assets
            }
        };
        owned_snapshot = build_filtered_mix_snapshot(
            project,
            resolved_assets,
            &options.tracks,
            options.include_master_fx,
        )?;
        &owned_snapshot
    };

    let effective_project: Cow<'_, Project> = if options.include_master_fx {
        Cow::Borrowed(project)
    } else {
        let mut without_master = project.clone();
        without_master.master_effects.clear();
        Cow::Owned(without_master)
    };

    let owned_instances;
    let resolved_instances = if let Some(instances) = instances {
        instances
    } else {
        let slots = render_plugin_slots(&effective_project, options.include_master_fx);
        let plan = plan_export_plugin_states(
            &slots,
            options.project_path.as_deref(),
            &options.plugin_states,
            load_state_file,
        );
        owned_instances = prepare_export_instances(&effective_project, block_frames, &plan)
            .map_err(OfflineRenderError::Processor)?;
        &owned_instances
    };

    let (mut processor, _params) =
        ProjectProcessor::new_with_instances(&effective_project, block_frames, resolved_instances)
            .map_err(OfflineRenderError::Processor)?;

    let latency = processor.latency_samples() as i64;
    let render_samples = duration.saturating_add(latency);
    let mut rendered = vec![0.0f32; render_samples as usize * channels];
    let mut offset = 0i64;

    while offset < render_samples {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(OfflineRenderError::Cancelled);
        }
        let frames = ((render_samples - offset) as usize).min(block_frames);
        let start = offset as usize * channels;
        let end = start + frames * channels;
        let playhead = start_sample.saturating_add(offset);
        processor
            .process(snapshot, playhead, &mut rendered[start..end], frames)
            .map_err(OfflineRenderError::Processor)?;
        if options.include_master_fx {
            apply_master_stage(snapshot, &mut rendered[start..end], frames);
        }
        offset += frames as i64;
        if render_samples > 0 {
            on_progress(offset as f32 / render_samples as f32);
        }
    }

    let trim_start = (latency.max(0) as usize * channels).min(rendered.len());
    let trim_end = (trim_start + duration as usize * channels).min(rendered.len());
    let samples = rendered[trim_start..trim_end].to_vec();
    let frames = samples.len() / channels;

    Ok(RenderedAudio {
        sample_rate: project.sample_rate,
        channels: OFFLINE_CHANNELS,
        frames,
        samples,
    })
}

/// Renders one stem per requested [`TrackId`], decoding project audio assets once.
pub fn render_project_stems(
    project: &Project,
    track_ids: &[TrackId],
    options: &OfflineRenderOptions,
) -> Result<Vec<(TrackId, RenderedAudio)>, OfflineRenderError> {
    for &id in track_ids {
        if project.track(id).is_none() {
            return Err(OfflineRenderError::TrackNotFound(id));
        }
    }
    let assets = DecodedAssets::decode_from_project(project, options.project_path.as_deref());
    let mut stems = Vec::with_capacity(track_ids.len());
    for &track_id in track_ids {
        let mut stem_options = options.clone();
        stem_options.tracks = TrackSelection::Tracks(vec![track_id]);
        let audio = render_project_with_assets(project, &assets, &stem_options)?;
        stems.push((track_id, audio));
    }
    Ok(stems)
}

/// Writes [`RenderedAudio`] to a WAV file using `hound`.
pub fn write_wav_hound(
    path: &Path,
    audio: &RenderedAudio,
    format: WavSampleFormat,
) -> Result<(), OfflineRenderError> {
    if audio.sample_rate == 0 || audio.channels == 0 {
        return Err(OfflineRenderError::Wav(
            "sample rate and channel count must be non-zero".to_string(),
        ));
    }
    if !audio
        .samples
        .len()
        .is_multiple_of(usize::from(audio.channels))
    {
        return Err(OfflineRenderError::Wav(
            "sample count is not a multiple of channel count".to_string(),
        ));
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|error| OfflineRenderError::Wav(error.to_string()))?;
    }

    let (bits_per_sample, sample_format) = match format {
        WavSampleFormat::Pcm16 => (16, hound::SampleFormat::Int),
        WavSampleFormat::Pcm24 => (24, hound::SampleFormat::Int),
        WavSampleFormat::Float32 => (32, hound::SampleFormat::Float),
    };
    let spec = hound::WavSpec {
        channels: audio.channels,
        sample_rate: audio.sample_rate,
        bits_per_sample,
        sample_format,
    };
    let mut writer = hound::WavWriter::create(path, spec)
        .map_err(|error| OfflineRenderError::Wav(error.to_string()))?;

    match format {
        WavSampleFormat::Pcm16 => {
            const SCALE: f32 = i16::MAX as f32;
            for &sample in &audio.samples {
                let value = if sample.is_finite() {
                    (sample.clamp(-1.0, 1.0) * SCALE).round() as i16
                } else {
                    0
                };
                writer
                    .write_sample(value)
                    .map_err(|error| OfflineRenderError::Wav(error.to_string()))?;
            }
        }
        WavSampleFormat::Pcm24 => {
            const SCALE: f32 = 8_388_607.0;
            for &sample in &audio.samples {
                let value = if sample.is_finite() {
                    (sample.clamp(-1.0, 1.0) * SCALE).round() as i32
                } else {
                    0
                };
                writer
                    .write_sample(value)
                    .map_err(|error| OfflineRenderError::Wav(error.to_string()))?;
            }
        }
        WavSampleFormat::Float32 => {
            for &sample in &audio.samples {
                let value = if sample.is_finite() { sample } else { 0.0 };
                writer
                    .write_sample(value)
                    .map_err(|error| OfflineRenderError::Wav(error.to_string()))?;
            }
        }
    }

    writer
        .finalize()
        .map_err(|error| OfflineRenderError::Wav(error.to_string()))?;
    Ok(())
}

/// Convenience helper: renders `project` with `options` and writes the output to `output_path`.
pub fn render_project_to_wav(
    project: &Project,
    options: &OfflineRenderOptions,
    output_path: &Path,
    format: WavSampleFormat,
) -> Result<RenderedAudio, OfflineRenderError> {
    let audio = render_project_offline(project, options)?;
    write_wav_hound(output_path, &audio, format)?;
    Ok(audio)
}

#[cfg(test)]
mod tests {
    use super::*;
    use klyntone_core::Clip;

    #[test]
    fn resolve_ranges_converts_seconds_beats_and_bars() {
        let mut project = Project::new("range", 48_000);
        project.tempo.bpm = 120.0; // 2 beats/sec => 24_000 samples/beat
        project.tempo.time_sig_num = 4; // 4 beats/bar => 96_000 samples/bar

        assert_eq!(
            RenderRange::Seconds {
                start_sec: 0.5,
                end_sec: 1.5,
            }
            .resolve_samples(&project)
            .unwrap(),
            (24_000, 72_000)
        );

        assert_eq!(
            RenderRange::Beats {
                start_beat: 1.0,
                end_beat: 5.0,
            }
            .resolve_samples(&project)
            .unwrap(),
            (24_000, 120_000)
        );

        assert_eq!(
            RenderRange::Bars {
                start_bar: 0.0,
                end_bar: 4.0,
            }
            .resolve_samples(&project)
            .unwrap(),
            (0, 384_000)
        );
    }

    #[test]
    fn resolve_range_rejects_inverted_or_non_finite_bounds() {
        let project = Project::new("bad", 48_000);
        assert!(matches!(
            RenderRange::Seconds {
                start_sec: 2.0,
                end_sec: 1.0,
            }
            .resolve_samples(&project),
            Err(OfflineRenderError::InvalidRange(_))
        ));
        assert!(matches!(
            RenderRange::Beats {
                start_beat: f64::NAN,
                end_beat: 4.0,
            }
            .resolve_samples(&project),
            Err(OfflineRenderError::InvalidRange(_))
        ));
    }

    #[test]
    fn track_selection_keeps_ancestor_bus_and_rejects_unknown_track() {
        let mut project = Project::new("routing", 48_000);
        let bus = project.add_track(TrackKind::Bus, "Drum Bus");
        let kick = project.add_track(TrackKind::Audio, "Kick");
        let pad = project.add_track(TrackKind::Audio, "Pad");
        project.set_track_output(kick, Some(bus)).unwrap();

        let kept = resolve_kept_tracks(&project, &TrackSelection::Tracks(vec![kick])).unwrap();
        assert!(kept.contains(&kick));
        assert!(kept.contains(&bus));
        assert!(!kept.contains(&pad));

        let unknown = TrackId::new();
        assert_eq!(
            resolve_kept_tracks(&project, &TrackSelection::Tracks(vec![unknown])),
            Err(OfflineRenderError::TrackNotFound(unknown))
        );
    }

    #[test]
    fn filtered_render_isolates_selected_track_and_range() {
        let mut project = Project::new("stems", 48_000);
        let t1 = project.add_track(TrackKind::Audio, "Track 1");
        let t2 = project.add_track(TrackKind::Audio, "Track 2");
        let a1 = AssetId::new();
        let a2 = AssetId::new();
        project
            .add_clip(t1, Clip::new(a1, "c1", 0, 48_000))
            .unwrap();
        project
            .add_clip(t2, Clip::new(a2, "c2", 0, 48_000))
            .unwrap();

        let mut samples = HashMap::new();
        let mut channels = HashMap::new();
        // Track 1 has a signal in [0..24_000), silence in [24_000..48_000).
        let mut pcm1 = vec![0.4f32; 24_000];
        pcm1.resize(48_000, 0.0);
        samples.insert(a1, Arc::new(pcm1));
        channels.insert(a1, 1);
        // Track 2 has a signal in [24_000..48_000).
        let mut pcm2 = vec![0.0f32; 24_000];
        pcm2.resize(48_000, 0.4);
        samples.insert(a2, Arc::new(pcm2));
        channels.insert(a2, 1);

        let assets = DecodedAssets::from_maps(samples, channels);

        // First half second of Track 1 is active; Track 2 is excluded.
        let out_t1 = render_project_with_assets(
            &project,
            &assets,
            &OfflineRenderOptions {
                range: RenderRange::Seconds {
                    start_sec: 0.0,
                    end_sec: 0.5,
                },
                tracks: TrackSelection::Tracks(vec![t1]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(out_t1.frames, 24_000);
        assert!(out_t1.samples.iter().any(|s| s.abs() > 0.1));

        // First half second of Track 2 is silent.
        let out_t2 = render_project_with_assets(
            &project,
            &assets,
            &OfflineRenderOptions {
                range: RenderRange::Seconds {
                    start_sec: 0.0,
                    end_sec: 0.5,
                },
                tracks: TrackSelection::Tracks(vec![t2]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(out_t2.frames, 24_000);
        assert!(out_t2.samples.iter().all(|s| *s == 0.0));
    }
}
