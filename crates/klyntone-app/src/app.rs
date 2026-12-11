use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use eframe::egui;
use egui::{Align, Color32, CornerRadius, Frame, Layout, RichText, Sense, Stroke, TextStyle, Vec2};
use klyntone_audio::{
    AudioEngine, ClipMix, EngineConfig, EngineHandle, InputConfig, InputEngine, InputHandle,
    MixSnapshot, ProjectProcessor as ProjectProcessorTrait, TrackMix, list_input_devices,
    list_output_devices,
};
use klyntone_core::{
    Asset, AssetId, AssetKind, AutomationLaneId, AutomationTarget, Clip, ClipId, EffectSlot,
    InputSource, MidiClip, MidiNoteId, PluginFormat, PluginSlotId, Project, ProjectError,
    ProjectHistory, ProjectResult, TrackId, TrackKind, format_timecode, samples_to_seconds,
    seconds_to_samples,
};
use klyntone_dsp::builtin::{
    EffectDescriptor, ParamDescriptor, catalog as builtin_catalog, descriptor as builtin_descriptor,
};
use klyntone_media::{PeakPyramid, RgbaFrame, VideoFrameReader};
use klyntone_plugin::{
    MidiNoteSpec, OfflineRenderOptions, PluginCache, PluginInfo, PluginScanner,
    render_plugin_offline, render_vst2_instrument_offline,
};
use klyntone_ui::{
    EqBandValues, EqEditor, EqEditorState, IconSet, Knob, PianoRoll, PreviewEvent, SampleEditor,
    TimelineAction, TimelineState, TimelineWidget, VideoMonitor, VideoPanelPosition, apply_theme,
    clamp_track_height, icon_button, icon_button_framed, icon_label, master_volume,
    paint_horizontal_gradient, paint_icon, paint_vertical_gradient, theme, ui_kit,
    zoom_slider_sized,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::automation_editor::{
    AutomationEditorAction, AutomationEditorState, show_automation_curve,
};
use crate::catalog::{self, CatalogEntry, CatalogFilter};
use crate::editor_control_bar::{self, BarAction};
use crate::export_job::{ExportFailure, ExportJob, ExportMessage};
use crate::export_settings::{
    BITRATES_KBPS, ExportChannels, ExportFormat, ExportSettings, MAX_FLAC_COMPRESSION, SAMPLE_RATES,
};
use crate::import::{ImportFailure, ImportJob, ImportKind, ImportMessage, ImportedMedia};
use crate::midi_input::{self, MidiEvent, MidiInputConfig, MidiInputEngine, MidiInputHandle};
use crate::native_editor::NativeEditor;
use crate::plugin_instances::{PluginInstances, SharedPlugin, load_for_slot};
use crate::project_load::{
    LoadedAsset, LoadedProject, ProjectLoadFailure, ProjectLoadJob, ProjectLoadMessage,
};
use crate::project_processor::{
    AnalysisFrame, BuiltinParamCommand, LiveMidiCommand, LiveMidiMessage, MidiClipStore,
    ProjectProcessor, midi_clips_by_track,
};
use crate::screen_keyboard::ScreenKeyboard;
use crate::settings::{BottomDockTab, PianoRollMode, Settings};
use crate::setup_check::{self, DepStatus, Dependency, SetupMessage};
use crate::windows_bridge::{self, BridgeStatus};

type AudioCache = HashMap<AssetId, Arc<Vec<f32>>>;
type ChannelMap = HashMap<AssetId, u16>;

const STATUS_DURATION: Duration = Duration::from_secs(7);
const ORCHESTRA_SCRIPT: &str = include_str!("../../../scripts/install_orchestra.sh");
/// Smallest usable height for the bottom dock (tabs + editor).
const MIN_BOTTOM_DOCK_HEIGHT: f32 = 160.0;

/// Caps the bottom dock so the central timeline keeps
/// [`MIN_TIMELINE_ONE_TRACK_HEIGHT`] and never clips a whole track.
fn bottom_dock_max_height(available_height: f32) -> f32 {
    (available_height - klyntone_ui::timeline::MIN_TIMELINE_ONE_TRACK_HEIGHT)
        .clamp(MIN_BOTTOM_DOCK_HEIGHT, 900.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InspectorTab {
    Inspector,
    Mixer,
    Plugins,
}

/// Sections of the settings dialog (§7.19). The list is fixed and mirrors the
/// navigation column on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsSection {
    Audio,
    Video,
    Plugins,
    Appearance,
    Shortcuts,
}

impl SettingsSection {
    const ALL: [Self; 5] = [
        Self::Audio,
        Self::Video,
        Self::Plugins,
        Self::Appearance,
        Self::Shortcuts,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Audio => "Audio",
            Self::Video => "Video",
            Self::Plugins => "Plugins",
            Self::Appearance => "Apariencia",
            Self::Shortcuts => "Atajos",
        }
    }

    fn icon(self, icons: &IconSet) -> &egui::TextureHandle {
        match self {
            Self::Audio => &icons.volume,
            Self::Video => &icons.film_export,
            Self::Plugins => &icons.puzzle,
            Self::Appearance => &icons.settings,
            Self::Shortcuts => &icons.keyboard,
        }
    }
}

impl InspectorTab {
    fn label(self) -> &'static str {
        match self {
            Self::Inspector => "Inspector",
            Self::Mixer => "Mezclador",
            Self::Plugins => "Plugins",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    New,
    Open,
    Save,
    SaveAs,
    RecoverAutosave,
    ImportAudio,
    ImportVideo,
    ExportAudio,
    ExportVideo,
    Undo,
    Redo,
    SplitAtPlayhead,
    DeleteClip,
    SampleEditor,
    AddTrack(TrackKind),
    AddMidiClip,
    ZoomFit,
    ToggleComputerKeyboard,
    ShowKeyboardTab,
    SetVideoPanel(VideoPanelPosition),
    Settings,
    Catalog,
    WindowsBridge,
    SetupCheck,
    About,
    Quit,
}

/// Groups used by the Ctrl+K palette (§7.3). They follow the menu order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum CommandCategory {
    Project,
    Track,
    Edit,
    View,
    Plugins,
    Help,
}

impl CommandCategory {
    fn label(self) -> &'static str {
        match self {
            Self::Project => "Proyecto",
            Self::Track => "Pista",
            Self::Edit => "Edición",
            Self::View => "Ver",
            Self::Plugins => "Plugins",
            Self::Help => "Ayuda",
        }
    }
}

/// Icon used by a palette row. The palette and the menus read the same
/// inventory (§11.5), so adding an icon to a command wires it in both places.
#[derive(Debug, Clone, Copy)]
enum CommandIcon {
    FilePlus,
    FolderOpen,
    Save,
    SaveAs,
    HistoryRestore,
    AudioImport,
    FilmImport,
    AudioExport,
    FilmExport,
    LogOut,
    Undo,
    Redo,
    Scissors,
    Trash,
    WaveformEdit,
    TrackAudio,
    TrackInstrument,
    TrackVideo,
    TrackBus,
    MidiClip,
    FitWidth,
    Keyboard,
    Settings,
    ShieldCheck,
    Puzzle,
    PlugBridge,
    Info,
    Monitor,
}

impl CommandIcon {
    fn texture(self, icons: &IconSet) -> &egui::TextureHandle {
        match self {
            Self::FilePlus => &icons.file_plus,
            Self::FolderOpen => &icons.folder_open,
            Self::Save => &icons.save,
            Self::SaveAs => &icons.save_as,
            Self::HistoryRestore => &icons.history_restore,
            Self::AudioImport => &icons.audio_import,
            Self::FilmImport => &icons.film_import,
            Self::AudioExport => &icons.audio_export,
            Self::FilmExport => &icons.film_export,
            Self::LogOut => &icons.log_out,
            Self::Undo => &icons.undo,
            Self::Redo => &icons.redo,
            Self::Scissors => &icons.scissors,
            Self::Trash => &icons.trash,
            Self::WaveformEdit => &icons.waveform_edit,
            Self::TrackAudio => &icons.track_add_audio,
            Self::TrackInstrument => &icons.track_add_instrument,
            Self::TrackVideo => &icons.track_add_video,
            Self::TrackBus => &icons.track_add_bus,
            Self::MidiClip => &icons.midi_clip,
            Self::FitWidth => &icons.fit_width,
            Self::Keyboard => &icons.keyboard,
            Self::Settings => &icons.settings,
            Self::ShieldCheck => &icons.shield_check,
            Self::Puzzle => &icons.puzzle,
            Self::PlugBridge => &icons.plug_bridge,
            Self::Info => &icons.info,
            Self::Monitor => &icons.film_export,
        }
    }
}

/// One entry of the command palette. Each action appears exactly once; the menu
/// bar and Ctrl+K both render from this table (§7.3).
struct CommandSpec {
    action: MenuAction,
    name: &'static str,
    category: CommandCategory,
    shortcut: Option<&'static str>,
    icon: CommandIcon,
}

impl CommandSpec {
    /// Commands that only exist on some targets are filtered here, so the
    /// palette and the menus stay in sync without `cfg` in this file.
    fn is_available(&self) -> bool {
        !matches!(self.action, MenuAction::WindowsBridge) || crate::platform::bridge_supported()
    }
}

const COMMANDS: &[CommandSpec] = &[
    // Proyecto.
    CommandSpec {
        action: MenuAction::New,
        name: "Nuevo proyecto",
        category: CommandCategory::Project,
        shortcut: None,
        icon: CommandIcon::FilePlus,
    },
    CommandSpec {
        action: MenuAction::Open,
        name: "Abrir…",
        category: CommandCategory::Project,
        shortcut: Some("Ctrl+O"),
        icon: CommandIcon::FolderOpen,
    },
    CommandSpec {
        action: MenuAction::Save,
        name: "Guardar",
        category: CommandCategory::Project,
        shortcut: Some("Ctrl+S"),
        icon: CommandIcon::Save,
    },
    CommandSpec {
        action: MenuAction::SaveAs,
        name: "Guardar como…",
        category: CommandCategory::Project,
        shortcut: None,
        icon: CommandIcon::SaveAs,
    },
    CommandSpec {
        action: MenuAction::RecoverAutosave,
        name: "Recuperar autosave",
        category: CommandCategory::Project,
        shortcut: None,
        icon: CommandIcon::HistoryRestore,
    },
    CommandSpec {
        action: MenuAction::ImportAudio,
        name: "Importar audio…",
        category: CommandCategory::Project,
        shortcut: None,
        icon: CommandIcon::AudioImport,
    },
    CommandSpec {
        action: MenuAction::ImportVideo,
        name: "Importar video…",
        category: CommandCategory::Project,
        shortcut: None,
        icon: CommandIcon::FilmImport,
    },
    CommandSpec {
        action: MenuAction::ExportAudio,
        name: "Exportar audio…",
        category: CommandCategory::Project,
        shortcut: None,
        icon: CommandIcon::AudioExport,
    },
    CommandSpec {
        action: MenuAction::ExportVideo,
        name: "Exportar video…",
        category: CommandCategory::Project,
        shortcut: None,
        icon: CommandIcon::FilmExport,
    },
    CommandSpec {
        action: MenuAction::Quit,
        name: "Salir",
        category: CommandCategory::Project,
        shortcut: None,
        icon: CommandIcon::LogOut,
    },
    // Pista.
    CommandSpec {
        action: MenuAction::AddTrack(TrackKind::Audio),
        name: "Añadir pista de audio",
        category: CommandCategory::Track,
        shortcut: None,
        icon: CommandIcon::TrackAudio,
    },
    CommandSpec {
        action: MenuAction::AddTrack(TrackKind::Instrument),
        name: "Añadir pista de instrumento",
        category: CommandCategory::Track,
        shortcut: None,
        icon: CommandIcon::TrackInstrument,
    },
    CommandSpec {
        action: MenuAction::AddTrack(TrackKind::Video),
        name: "Añadir pista de video",
        category: CommandCategory::Track,
        shortcut: None,
        icon: CommandIcon::TrackVideo,
    },
    CommandSpec {
        action: MenuAction::AddTrack(TrackKind::Bus),
        name: "Añadir pista de bus",
        category: CommandCategory::Track,
        shortcut: None,
        icon: CommandIcon::TrackBus,
    },
    CommandSpec {
        action: MenuAction::AddMidiClip,
        name: "Añadir clip MIDI",
        category: CommandCategory::Track,
        shortcut: None,
        icon: CommandIcon::MidiClip,
    },
    // Edición.
    CommandSpec {
        action: MenuAction::Undo,
        name: "Deshacer",
        category: CommandCategory::Edit,
        shortcut: Some("Ctrl+Z"),
        icon: CommandIcon::Undo,
    },
    CommandSpec {
        action: MenuAction::Redo,
        name: "Rehacer",
        category: CommandCategory::Edit,
        shortcut: Some("Ctrl+Shift+Z"),
        icon: CommandIcon::Redo,
    },
    CommandSpec {
        action: MenuAction::SplitAtPlayhead,
        name: "Dividir en el playhead",
        category: CommandCategory::Edit,
        shortcut: Some("Ctrl+E"),
        icon: CommandIcon::Scissors,
    },
    CommandSpec {
        action: MenuAction::DeleteClip,
        name: "Eliminar clip",
        category: CommandCategory::Edit,
        shortcut: Some("Supr"),
        icon: CommandIcon::Trash,
    },
    CommandSpec {
        action: MenuAction::SampleEditor,
        name: "Editor de muestra…",
        category: CommandCategory::Edit,
        shortcut: None,
        icon: CommandIcon::WaveformEdit,
    },
    // Ver.
    CommandSpec {
        action: MenuAction::ZoomFit,
        name: "Ajustar zoom a la ventana",
        category: CommandCategory::View,
        shortcut: Some("F"),
        icon: CommandIcon::FitWidth,
    },
    CommandSpec {
        action: MenuAction::ShowKeyboardTab,
        name: "Mostrar teclado en pantalla",
        category: CommandCategory::View,
        shortcut: None,
        icon: CommandIcon::Keyboard,
    },
    CommandSpec {
        action: MenuAction::ToggleComputerKeyboard,
        name: "Teclado MIDI de computadora",
        category: CommandCategory::View,
        shortcut: None,
        icon: CommandIcon::Keyboard,
    },
    CommandSpec {
        action: MenuAction::SetVideoPanel(VideoPanelPosition::Bottom),
        name: "Monitor de video: abajo",
        category: CommandCategory::View,
        shortcut: None,
        icon: CommandIcon::Monitor,
    },
    CommandSpec {
        action: MenuAction::SetVideoPanel(VideoPanelPosition::Top),
        name: "Monitor de video: arriba",
        category: CommandCategory::View,
        shortcut: None,
        icon: CommandIcon::Monitor,
    },
    CommandSpec {
        action: MenuAction::SetVideoPanel(VideoPanelPosition::Right),
        name: "Monitor de video: derecha",
        category: CommandCategory::View,
        shortcut: None,
        icon: CommandIcon::Monitor,
    },
    CommandSpec {
        action: MenuAction::SetVideoPanel(VideoPanelPosition::Left),
        name: "Monitor de video: izquierda",
        category: CommandCategory::View,
        shortcut: None,
        icon: CommandIcon::Monitor,
    },
    CommandSpec {
        action: MenuAction::SetVideoPanel(VideoPanelPosition::Hidden),
        name: "Ocultar monitor de video",
        category: CommandCategory::View,
        shortcut: None,
        icon: CommandIcon::Monitor,
    },
    // Plugins.
    CommandSpec {
        action: MenuAction::Catalog,
        name: "Plugins recomendados…",
        category: CommandCategory::Plugins,
        shortcut: None,
        icon: CommandIcon::Puzzle,
    },
    CommandSpec {
        action: MenuAction::WindowsBridge,
        name: "Puente Windows VST…",
        category: CommandCategory::Plugins,
        shortcut: None,
        icon: CommandIcon::PlugBridge,
    },
    // Ayuda.
    CommandSpec {
        action: MenuAction::Settings,
        name: "Ajustes…",
        category: CommandCategory::Help,
        shortcut: None,
        icon: CommandIcon::Settings,
    },
    CommandSpec {
        action: MenuAction::SetupCheck,
        name: "Comprobar dependencias…",
        category: CommandCategory::Help,
        shortcut: None,
        icon: CommandIcon::ShieldCheck,
    },
    CommandSpec {
        action: MenuAction::About,
        name: "Acerca de Klyntone",
        category: CommandCategory::Help,
        shortcut: None,
        icon: CommandIcon::Info,
    },
];

/// State of the Ctrl+K overlay. Kept in the app so the focus and the query
/// survive frames while the window is open.
#[derive(Default)]
struct CommandPaletteState {
    open: bool,
    query: String,
    last_query: String,
    selected: usize,
    focus_search: bool,
    previous_focus: Option<egui::Id>,
}

/// A notification from §7.16. They are derived from the existing status/error
/// messages; no new event sources are introduced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToastKind {
    Info,
    Warning,
    Error,
}

impl ToastKind {
    fn accent(self) -> Color32 {
        match self {
            Self::Info => theme::palette::A500,
            Self::Warning => theme::palette::WARNING,
            Self::Error => theme::palette::DANGER,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Info => "Klyntone",
            Self::Warning => "Aviso",
            Self::Error => "Error",
        }
    }
}

#[derive(Debug, Clone)]
struct Toast {
    id: u64,
    kind: ToastKind,
    text: String,
    /// `None` for errors: they stay until the user dismisses them.
    expires_at: Option<Instant>,
}

#[derive(Debug, Clone)]
enum MasterAction {
    Add(PluginInfo),
    Remove(PluginSlotId),
    Toggle(PluginSlotId, bool),
}

#[derive(Debug, Clone, Copy)]
enum TransportAction {
    PlayPause,
    Stop,
    Home,
    ToggleRecord,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PluginPickerTarget {
    Instrument(klyntone_core::TrackId),
    TrackInserts(klyntone_core::TrackId),
    MasterInserts,
}

#[derive(Debug, Clone)]
struct PluginPickerState {
    target: PluginPickerTarget,
    search: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EffectTarget {
    Track(klyntone_core::TrackId),
    Instrument(klyntone_core::TrackId),
    Master,
}

#[derive(Debug, Clone, Copy)]
struct EffectEditorState {
    target: EffectTarget,
    slot_id: PluginSlotId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BuiltinPresetFile {
    name: String,
    builtin: String,
    params: BTreeMap<u32, f32>,
}

#[derive(Debug, Clone)]
struct AutomationParamSpec {
    id: u32,
    name: String,
    min: f32,
    max: f32,
    default: f32,
    unit: String,
    value: f32,
}

/// Track ids that take part in the mix, in project order.
///
/// [`ProjectProcessor`] builds its node layout from this list when the audio
/// engine starts.  If a project edit adds, removes, duplicates or reorders
/// audio tracks, the live processor no longer matches the project and must be
/// rebuilt ([`KlyntoneApp::restart_audio_preserving_transport`]); reloading the
/// snapshot alone is not enough because the new track has no node in the
/// processor and would stay silent.
fn mix_track_ids(project: &Project) -> Vec<TrackId> {
    project
        .tracks
        .iter()
        .filter(|track| {
            matches!(
                track.kind,
                TrackKind::Audio | TrackKind::Instrument | TrackKind::Bus
            )
        })
        .map(|track| track.id)
        .collect()
}

/// What [`KlyntoneApp::rebuild_snapshot`] must do for the current project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SnapshotRefresh {
    /// Only the mixer state changed; reload the snapshot.
    Reload,
    /// The track graph changed; the live processor has no nodes for the new
    /// tracks and must be rebuilt before the snapshot is published.
    RebuildProcessor,
}

fn snapshot_refresh(
    project: &Project,
    built_track_ids: &[TrackId],
    processor_available: bool,
    engine_available: bool,
) -> SnapshotRefresh {
    if processor_available && engine_available && mix_track_ids(project) != built_track_ids {
        SnapshotRefresh::RebuildProcessor
    } else {
        SnapshotRefresh::Reload
    }
}

/// What the main thread must do once an off-thread project load finishes.
#[derive(Debug, Clone)]
enum ProjectLoadPurpose {
    /// Regular open: adopt `project_path`, recents and saved state.
    Open,
    /// Autosave recovery: keep the original project path and mark it dirty.
    RecoverAutosave { original: Option<PathBuf> },
}

fn audio_envelope(points: &[klyntone_core::EnvelopePoint]) -> Vec<klyntone_audio::EnvelopePoint> {
    points
        .iter()
        .map(|point| klyntone_audio::EnvelopePoint {
            position: point.position,
            value: point.value,
        })
        .collect()
}

fn build_mix_snapshot(
    project: &Project,
    audio_cache: &AudioCache,
    asset_channels: &ChannelMap,
) -> MixSnapshot {
    let audible = project.mix_audible_tracks();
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
                    let pcm = audio_cache.get(&clip.asset_id)?.clone();
                    let channels = *asset_channels.get(&clip.asset_id).unwrap_or(&2);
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
            TrackMix {
                gain_db: track.gain_db,
                pan: track.pan,
                muted: track.muted || !audible.contains(&track.id),
                clips,
            }
        })
        .collect();

    MixSnapshot {
        sample_rate: project.sample_rate,
        master_gain_db: project.master_gain_db,
        tracks,
    }
}

/// External plugin slots the offline render will open, in project order.
///
/// Mirrors the processor graph: instrument slots always load, and effect slots
/// load only when they are not bypassed. Built-in effects come from the DSP
/// catalog and need no instance.
fn render_plugin_slots(project: &Project) -> Vec<EffectSlot> {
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
    for effect in &project.master_effects {
        if effect.builtin.is_none() && !effect.bypassed {
            slots.push(effect.clone());
        }
    }
    slots
}

/// Directory where sidecars live for slots without an explicit `state_path`.
fn plugin_state_cache_dir(project_path: Option<&Path>) -> PathBuf {
    project_path
        .and_then(Path::parent)
        .map(|parent| parent.join(".klyntone.cache").join("plugin-state"))
        .unwrap_or_else(|| std::env::temp_dir().join("klyntone-plugin-state"))
}

/// Sidecar file holding a slot's opaque state.
///
/// An explicit `state_path` wins; a relative one resolves against the project
/// file. Slots without one use the app's cache directory, matching what
/// playback saves and restores.
fn plugin_state_sidecar(slot: &EffectSlot, project_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = &slot.state_path {
        if path.is_absolute() {
            return Some(path.clone());
        }
        return project_path
            .and_then(Path::parent)
            .map(|parent| parent.join(path));
    }
    Some(plugin_state_cache_dir(project_path).join(crate::plugin_state::state_file_name(slot.id)))
}

/// One external plugin to open for an offline render and the state to apply.
#[derive(Debug, Clone, PartialEq)]
struct ExportPluginState {
    slot: EffectSlot,
    state: Option<Vec<u8>>,
}

/// Chooses the state blob for every plugin the render will open.
///
/// Memory (the live instances' serialised state) wins over the sidecar on
/// disk, so an export made while the project is open matches what is being
/// heard. A missing sidecar is not an error: the plugin opens with its
/// defaults, exactly like a project that never saved state. A sidecar that
/// exists but cannot be read is reported and skipped instead of aborting the
/// export.
fn plan_export_plugin_states(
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
                                "no se pudo leer el estado del plugin para el export"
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

/// Opens one private instance per external slot used by the render and applies
/// the state chosen by [`plan_export_plugin_states`].
///
/// The registry is local to the export: the live engine keeps its own
/// instances, so rendering offline can neither lock nor mutate playback.
fn prepare_export_instances(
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
                "no se pudo restaurar el estado del plugin para el export; se usa su sonido por defecto"
            );
        }
    }
    Ok(instances)
}

/// Renders the project with private, state-restored instances, then drops them.
fn render_project_mix_with_plugin_state(
    project: &Project,
    snapshot: &MixSnapshot,
    project_path: Option<&Path>,
    memory: &HashMap<PluginSlotId, Vec<u8>>,
) -> Result<(Vec<f32>, u16), String> {
    const BLOCK_FRAMES: usize = 512;
    if project.duration_samples().max(0) == 0 {
        return Ok((Vec::new(), 2));
    }
    let slots = render_plugin_slots(project);
    let plan = plan_export_plugin_states(
        &slots,
        project_path,
        memory,
        crate::plugin_state::load_state_file,
    );
    let instances = prepare_export_instances(project, BLOCK_FRAMES, &plan)?;
    render_project_mix_blocks_with_instances(project, snapshot, BLOCK_FRAMES, Some(&instances))
}

#[cfg(test)]
fn render_project_mix(
    project: &Project,
    snapshot: &MixSnapshot,
) -> Result<(Vec<f32>, u16), String> {
    const BLOCK_FRAMES: usize = 512;
    render_project_mix_blocks(project, snapshot, BLOCK_FRAMES)
}

/// Renders the project in blocks of `block_frames` samples.
///
/// `block_frames` is a parameter so tests can prove the render is block-size
/// independent. External plugins are opened with this same block size, and
/// every block (including the trailing partial one) is processed with its real
/// frame count.
#[cfg(test)]
fn render_project_mix_blocks(
    project: &Project,
    snapshot: &MixSnapshot,
    block_frames: usize,
) -> Result<(Vec<f32>, u16), String> {
    render_project_mix_blocks_with_instances(project, snapshot, block_frames, None)
}

fn render_project_mix_blocks_with_instances(
    project: &Project,
    snapshot: &MixSnapshot,
    block_frames: usize,
    instances: Option<&PluginInstances>,
) -> Result<(Vec<f32>, u16), String> {
    render_project_mix_blocks_controlled(project, snapshot, block_frames, instances, None, |_| {})
}

/// Renders the whole project to interleaved `f32` samples for an export.
///
/// Unlike the plain render used by tests, this opens the plugin instances with
/// the saved state and reports block progress so the export modal can show a
/// bar. `cancel` is checked once per block, and the error message is left for
/// the caller to classify as cancellation or failure.
pub(crate) fn render_project_mix_for_export(
    project: &Project,
    snapshot: &MixSnapshot,
    project_path: Option<&Path>,
    memory: &HashMap<PluginSlotId, Vec<u8>>,
    cancel: &AtomicBool,
    on_progress: impl FnMut(f32),
) -> Result<(Vec<f32>, u16), String> {
    const BLOCK_FRAMES: usize = 512;
    if project.duration_samples().max(0) == 0 {
        return Ok((Vec::new(), 2));
    }
    let slots = render_plugin_slots(project);
    let plan = plan_export_plugin_states(
        &slots,
        project_path,
        memory,
        crate::plugin_state::load_state_file,
    );
    let instances = prepare_export_instances(project, BLOCK_FRAMES, &plan)?;
    render_project_mix_blocks_controlled(
        project,
        snapshot,
        BLOCK_FRAMES,
        Some(&instances),
        Some(cancel),
        on_progress,
    )
}

fn render_project_mix_blocks_controlled(
    project: &Project,
    snapshot: &MixSnapshot,
    block_frames: usize,
    instances: Option<&PluginInstances>,
    cancel: Option<&AtomicBool>,
    mut on_progress: impl FnMut(f32),
) -> Result<(Vec<f32>, u16), String> {
    let block_frames = block_frames.max(1);
    let duration = project.duration_samples().max(0);
    let channels = 2usize;
    if duration == 0 {
        return Ok((vec![0.0; 0], channels as u16));
    }
    let (mut processor, _params) = match instances {
        Some(instances) => ProjectProcessor::new_with_instances(project, block_frames, instances)?,
        None => ProjectProcessor::new(project, block_frames)?,
    };
    let latency = processor.latency_samples() as i64;
    let render_samples = duration.saturating_add(latency);
    let mut rendered = vec![0.0f32; render_samples as usize * channels];
    let mut position = 0i64;
    while position < render_samples {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err("exportación cancelada".to_string());
        }
        let frames = ((render_samples - position) as usize).min(block_frames);
        let start = position as usize * channels;
        let end = start + frames * channels;
        processor.process(snapshot, position, &mut rendered[start..end], frames)?;
        klyntone_audio::apply_master_stage(snapshot, &mut rendered[start..end], frames);
        position += frames as i64;
        if render_samples > 0 {
            on_progress(position as f32 / render_samples as f32);
        }
    }
    let start = (latency.max(0) as usize * channels).min(rendered.len());
    let end = (start + duration as usize * channels).min(rendered.len());
    Ok((rendered[start..end].to_vec(), channels as u16))
}

/// Ensures a save-dialog path ends with the extension of the chosen format.
///
/// `rfd` may return a path without the extension (or with the one the user
/// typed) even when a filter is selected, so the exporter normalises it here.
fn ensure_extension(path: PathBuf, extension: &str) -> PathBuf {
    match path.extension().and_then(|value| value.to_str()) {
        Some(current) if current.eq_ignore_ascii_case(extension) => path,
        _ => path.with_extension(extension),
    }
}

fn decode_project_assets(project: &Project) -> (AudioCache, ChannelMap) {
    let mut audio_cache = HashMap::new();
    let mut asset_channels = HashMap::new();
    for asset in &project.assets {
        if !matches!(asset.kind, AssetKind::Audio | AssetKind::Video) {
            continue;
        }
        match klyntone_media::decode_audio(&asset.path, project.sample_rate) {
            Ok(audio) if !audio.samples.is_empty() => {
                asset_channels.insert(asset.id, audio.channels);
                audio_cache.insert(asset.id, Arc::new(audio.samples));
            }
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(%error, path = %asset.path.display(), "asset decode failed");
            }
        }
    }
    (audio_cache, asset_channels)
}

/// Inserts the media decoded by [`ProjectLoadJob`] into the app caches.
///
/// A single place for the project-open path and its tests, so both prove the
/// samples/peaks land where the processor and the timeline read them.
fn install_loaded_assets(
    assets: Vec<LoadedAsset>,
    audio_cache: &mut AudioCache,
    asset_channels: &mut ChannelMap,
    peaks: &mut HashMap<AssetId, Arc<PeakPyramid>>,
) {
    for asset in assets {
        asset_channels.insert(asset.asset_id, asset.channels);
        peaks.insert(asset.asset_id, Arc::new(asset.peaks));
        audio_cache.insert(asset.asset_id, Arc::new(asset.samples));
    }
}

pub fn export_audio_project(project_path: &Path, output: &Path) -> Result<(), String> {
    let project = Project::load(project_path).map_err(|error| error.to_string())?;
    let (audio_cache, asset_channels) = decode_project_assets(&project);
    let snapshot = build_mix_snapshot(&project, &audio_cache, &asset_channels);
    let (samples, channels) = render_project_mix_with_plugin_state(
        &project,
        &snapshot,
        Some(project_path),
        &HashMap::new(),
    )?;
    if samples.is_empty() {
        return Err("el proyecto no tiene audio para exportar".to_string());
    }
    klyntone_media::write_wav_pcm16(output, project.sample_rate, channels, &samples)
        .map_err(|error| error.to_string())
}

pub fn export_video_project(project_path: &Path, output: &Path) -> Result<(), String> {
    let project = Project::load(project_path).map_err(|error| error.to_string())?;
    let video_asset = project
        .video_asset
        .and_then(|id| project.asset(id))
        .ok_or_else(|| "el proyecto no tiene video".to_string())?;
    let video_path = video_asset.path.clone();
    let (audio_cache, asset_channels) = decode_project_assets(&project);
    let snapshot = build_mix_snapshot(&project, &audio_cache, &asset_channels);
    let (samples, channels) = render_project_mix_with_plugin_state(
        &project,
        &snapshot,
        Some(project_path),
        &HashMap::new(),
    )?;
    if samples.is_empty() {
        return Err("el proyecto no tiene audio para exportar".to_string());
    }
    let temp_dir = std::env::temp_dir();
    let wav_path = temp_dir.join(format!("klyntone-export-{}.wav", std::process::id()));
    klyntone_media::write_wav_pcm16(&wav_path, project.sample_rate, channels, &samples)
        .map_err(|error| error.to_string())?;
    let result = klyntone_media::mux_video_with_audio(&video_path, &wav_path, output, 256)
        .map_err(|error| error.to_string());
    let _ = std::fs::remove_file(&wav_path);
    result
}

struct VstiRenderOutcome {
    track_id: klyntone_core::TrackId,
    midi_clip_id: klyntone_core::ClipId,
    start_sample: i64,
    result: Result<Vec<f32>, String>,
}

struct PluginRenderOutcome {
    track_id: klyntone_core::TrackId,
    clip_id: klyntone_core::ClipId,
    channels: u16,
    sample_rate: u32,
    result: Result<Vec<f32>, String>,
}

struct VideoRequest {
    id: u64,
    path: PathBuf,
    time: f64,
    sample: i64,
    max_width: u32,
}

struct VideoFrameMessage {
    id: u64,
    sample: i64,
    frame: RgbaFrame,
}

struct VideoWorker {
    path: PathBuf,
    request_tx: Sender<VideoRequest>,
    frame_rx: Receiver<VideoFrameMessage>,
    next_id: u64,
    last_accepted_id: u64,
    last_accepted_sample: Option<i64>,
    last_requested_sample: Option<i64>,
}

impl VideoWorker {
    fn new(path: PathBuf) -> Self {
        let (request_tx, request_rx) = mpsc::channel::<VideoRequest>();
        let (frame_tx, frame_rx) = mpsc::channel::<VideoFrameMessage>();
        std::thread::Builder::new()
            .name("klyntone-video-preview".to_string())
            .spawn(move || {
                // Kept alive across requests so the demuxer, decoder and file
                // handle are reused for every frame of the same video.
                let mut reader: Option<(PathBuf, VideoFrameReader)> = None;
                while let Ok(mut request) = request_rx.recv() {
                    while let Ok(newer) = request_rx.try_recv() {
                        request = newer;
                    }
                    let needs_open = reader
                        .as_ref()
                        .map(|(path, _)| path != &request.path)
                        .unwrap_or(true);
                    if needs_open {
                        match VideoFrameReader::open(&request.path) {
                            Ok(opened) => reader = Some((request.path.clone(), opened)),
                            Err(error) => {
                                reader = None;
                                tracing::warn!(%error, "video preview reader failed");
                                continue;
                            }
                        }
                    }
                    let Some((_, reader)) = reader.as_mut() else {
                        continue;
                    };
                    match reader.frame_at(request.time, request.max_width) {
                        Ok(frame) => {
                            if frame_tx
                                .send(VideoFrameMessage {
                                    id: request.id,
                                    sample: request.sample,
                                    frame: frame.frame,
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                        Err(error) => {
                            tracing::warn!(%error, "video preview frame failed");
                        }
                    }
                }
            })
            .ok();
        Self {
            path,
            request_tx,
            frame_rx,
            next_id: 1,
            last_accepted_id: 0,
            last_accepted_sample: None,
            last_requested_sample: None,
        }
    }

    fn request(&mut self, sample: i64, sample_rate: u32, max_width: u32) {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.last_requested_sample = Some(sample);
        let _ = self.request_tx.send(VideoRequest {
            id,
            path: self.path.clone(),
            time: samples_to_seconds(sample.max(0), sample_rate).max(0.0),
            sample,
            max_width,
        });
    }

    fn should_request(&self, sample: i64, sample_rate: u32, playing: bool) -> bool {
        if self.last_accepted_sample == Some(sample) {
            return false;
        }
        let Some(last) = self.last_requested_sample else {
            return true;
        };
        // During playback, one frame every 1/30 s is enough for a smooth
        // preview and keeps the decoder from being flooded.
        let threshold = if playing {
            (sample_rate as i64 / 30).max(1)
        } else {
            1
        };
        (sample - last).abs() >= threshold
    }

    fn poll(&mut self) -> Option<(i64, RgbaFrame)> {
        let mut accepted = None;
        while let Ok(message) = self.frame_rx.try_recv() {
            if message.id > self.last_accepted_id {
                self.last_accepted_id = message.id;
                self.last_accepted_sample = Some(message.sample);
                accepted = Some((message.sample, message.frame));
            }
        }
        accepted
    }
}

pub struct KlyntoneApp {
    history: ProjectHistory,
    settings: Settings,
    engine: Option<AudioEngine>,
    handle: Option<EngineHandle>,
    input_engine: Option<InputEngine>,
    input_handle: Option<InputHandle>,
    audio_error: Option<String>,
    master_fx_error: Option<String>,
    timeline: TimelineState,
    icons: IconSet,
    monitor: VideoMonitor,
    video_texture: Option<egui::TextureHandle>,
    video_worker: Option<VideoWorker>,
    import_job: Option<ImportJob>,
    project_load_job: Option<ProjectLoadJob>,
    project_load_purpose: Option<ProjectLoadPurpose>,
    /// Draft options while the "Exportar audio" dialog is open.
    export_dialog: Option<ExportSettings>,
    export_job: Option<ExportJob>,
    /// Compressed encoders available in the system `ffmpeg`.
    ffmpeg_encoders: klyntone_media::EncoderSupport,
    /// Set at startup (`--project X --recover-autosave`) so the autosave is
    /// loaded as soon as the initial project finishes opening.
    recover_after_open: bool,
    audio_cache: AudioCache,
    asset_channels: ChannelMap,
    peaks: HashMap<AssetId, Arc<PeakPyramid>>,
    video_thumbnails: HashMap<AssetId, Arc<Vec<egui::TextureHandle>>>,
    video_thumbnail_attempts: HashSet<AssetId>,
    plugins: Vec<PluginInfo>,
    plugins_error: Option<String>,
    selected_plugin: Option<usize>,
    catalog_filter: CatalogFilter,
    catalog_include_orchestras: bool,
    catalog_busy: bool,
    catalog_status: String,
    catalog_install_rx: Option<Receiver<Result<String, String>>>,
    /// Whether sfizz was found the last time the catalog refreshed its probe.
    catalog_sfizz_present: bool,
    catalog_sampler_checked: bool,
    processor_params: Option<rtrb::Producer<BuiltinParamCommand>>,
    track_peaks: Option<crate::project_processor::TrackPeakMeters>,
    analysis_consumer: Option<rtrb::Consumer<AnalysisFrame>>,
    analysis_frames: HashMap<(Option<usize>, usize), AnalysisFrame>,
    plugin_instances: PluginInstances,
    /// Latest state captured from closed native editors when the project has no
    /// path yet, so rebuilding the audio engine does not lose it.
    pending_plugin_states: HashMap<PluginSlotId, Vec<u8>>,
    native_editors: HashMap<PluginSlotId, NativeEditor>,
    native_parent_x11: Option<u32>,
    pending_native_editors: HashMap<PluginSlotId, Receiver<Result<NativeEditor, String>>>,
    /// Editors that were open when the audio engine restarted, with the hidden
    /// (minimized) flag they had, so `start_audio` can reopen them afterwards.
    native_editors_to_reopen: Vec<(PluginSlotId, bool)>,
    /// Reopened editors that must be hidden again as soon as their window
    /// exists (they were minimized before the restart).
    native_editors_reopen_hidden: HashSet<PluginSlotId>,
    missing_uhe_data: Option<PluginSlotId>,
    midi_engine: Option<MidiInputEngine>,
    midi_handle: Option<MidiInputHandle>,
    midi_events: Option<Receiver<MidiEvent>>,
    midi_ports: Vec<midi_input::MidiInputPortInfo>,
    midi_ports_error: Option<String>,
    midi_recording: bool,
    midi_record_track: Option<klyntone_core::TrackId>,
    midi_record_start: Option<i64>,
    midi_pending_notes: HashMap<u8, (i64, u8)>,
    midi_recorded_notes: Vec<(i64, i64, u8, u8)>,
    automation_store: crate::project_processor::AutomationStore,
    midi_clips_store: MidiClipStore,
    automation_editor_lane: Option<AutomationLaneId>,
    automation_editor_state: AutomationEditorState,
    automation_choice: Option<u32>,
    live_midi_producer: Option<rtrb::Producer<LiveMidiCommand>>,
    computer_keyboard: crate::computer_keyboard::KeyboardState,
    computer_keyboard_track: Option<klyntone_core::TrackId>,
    screen_keyboard: ScreenKeyboard,
    screen_keyboard_track: Option<klyntone_core::TrackId>,
    show_windows_bridge: bool,
    windows_bridge_status: BridgeStatus,
    windows_bridge_busy: bool,
    windows_bridge_rx: Option<Receiver<Result<String, String>>>,
    windows_bridge_log: String,
    installer_rx: Option<Receiver<windows_bridge::InstallerMessage>>,
    installer_busy: bool,
    installer_cancel: Option<Arc<AtomicBool>>,
    installer_stage: Option<windows_bridge::InstallerStage>,
    installer_outcome: Option<windows_bridge::InstallerOutcome>,
    installer_new_plugins: Option<usize>,
    fonts_rx: Option<Receiver<Result<String, String>>>,
    fonts_busy: bool,
    fonts_result: Option<Result<String, String>>,
    windows_fonts_count: usize,
    installed_windows_apps: Vec<windows_bridge::InstalledApp>,
    app_launch_rx: Option<Receiver<Result<windows_bridge::AppLaunchOutcome, String>>>,
    launching_app: Option<PathBuf>,
    running_apps: Vec<PathBuf>,
    sync_rescan_pending: bool,
    sync_plugins_before: usize,
    sync_new_plugins: Option<usize>,
    setup_dependencies: Vec<Dependency>,
    setup_has_pacman: bool,
    show_setup_check: bool,
    setup_busy: bool,
    setup_rx: Option<Receiver<SetupMessage>>,
    setup_current_step: Option<String>,
    setup_results: Vec<(String, bool)>,
    setup_output: String,
    preset_name: String,
    preset_choice: Option<PathBuf>,
    plugin_picker: Option<PluginPickerState>,
    effect_editor: Option<EffectEditorState>,
    eq_editor_state: EqEditorState,
    plugin_render_rx: Option<Receiver<PluginRenderOutcome>>,
    plugin_render_in_flight: bool,
    vsti_render_rx: Option<Receiver<VstiRenderOutcome>>,
    vsti_render_in_flight: bool,
    vsti_program: u8,
    vsti_send_program: bool,
    sample_editor: SampleEditor,
    piano_roll: PianoRoll,
    dock_resize_dragging: bool,
    project_path: Option<PathBuf>,
    inspector_tab: InspectorTab,
    show_settings: bool,
    settings_section: SettingsSection,
    show_catalog_window: bool,
    show_about: bool,
    confirm_new: bool,
    rename_track: Option<(TrackId, String)>,
    rename_track_needs_focus: bool,
    confirm_delete_track: Option<TrackId>,
    status: String,
    status_time: Instant,
    /// Ctrl+K overlay (§7.3).
    command_palette: CommandPaletteState,
    /// Recently executed commands, newest first. Used by the empty query view.
    command_recents: Vec<MenuAction>,
    /// Bottom-right notifications (§7.16), newest first.
    toasts: Vec<Toast>,
    next_toast_id: u64,
    last_snapshot_revision: u64,
    /// Track graph the live [`ProjectProcessor`] was built from.  A mismatch
    /// with the current project means the processor needs a restart.
    processor_track_ids: Vec<TrackId>,
    recording: bool,
    record_track: Option<klyntone_core::TrackId>,
    record_start_sample: Option<i64>,
    auto_record_deadline: Option<Instant>,
    last_autosave: Instant,
    autosave_interval: Duration,
    recovery_available: Option<PathBuf>,
    last_window_title: String,
    was_playing: bool,
    /// `--play` requested while the initial project was still loading.
    play_after_open: bool,
}

impl KlyntoneApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_project: Option<PathBuf>) -> Self {
        apply_theme(&cc.egui_ctx);
        let settings = Settings::load();
        let wine_prefix = settings
            .windows_wine_prefix
            .clone()
            .unwrap_or_else(windows_bridge::default_wine_prefix);
        windows_bridge::ensure_wine_prefix(&wine_prefix);
        let windows_bridge_status = windows_bridge::detect(&wine_prefix);
        let setup_dependencies = setup_check::detect(&wine_prefix);
        let setup_has_pacman = setup_check::pacman_available();
        let show_setup_check =
            setup_check::should_show_automatically(settings.setup_dismissed, &setup_dependencies);
        let mut project = Project::new("Sin título", settings.sample_rate);
        project.add_track(TrackKind::Audio, "Audio 1");
        let automation_store =
            crate::project_processor::automation_store(project.automation.clone());
        let midi_clips_store = crate::project_processor::midi_clip_store(&project);

        let mut timeline = TimelineState::default();
        timeline.pixels_per_second = settings.timeline_zoom.clamp(2.0, 6000.0);

        let monitor = VideoMonitor {
            position: settings.video_panel,
            ..Default::default()
        };

        let mut app = Self {
            history: ProjectHistory::new(project),
            engine: None,
            handle: None,
            input_engine: None,
            input_handle: None,
            audio_error: None,
            master_fx_error: None,
            timeline,
            icons: IconSet::load(&cc.egui_ctx),
            monitor,
            video_texture: None,
            video_worker: None,
            import_job: None,
            project_load_job: None,
            project_load_purpose: None,
            export_dialog: None,
            export_job: None,
            ffmpeg_encoders: klyntone_media::ffmpeg_cli_encoders(),
            recover_after_open: false,
            audio_cache: HashMap::new(),
            asset_channels: HashMap::new(),
            peaks: HashMap::new(),
            video_thumbnails: HashMap::new(),
            video_thumbnail_attempts: HashSet::new(),
            plugins: Vec::new(),
            plugins_error: None,
            selected_plugin: None,
            catalog_filter: CatalogFilter::All,
            catalog_include_orchestras: false,
            catalog_busy: false,
            catalog_status: String::new(),
            catalog_install_rx: None,
            catalog_sfizz_present: false,
            catalog_sampler_checked: false,
            processor_params: None,
            track_peaks: None,
            analysis_consumer: None,
            analysis_frames: HashMap::new(),
            plugin_instances: PluginInstances::default(),
            pending_plugin_states: HashMap::new(),
            native_editors: HashMap::new(),
            native_parent_x11: None,
            pending_native_editors: HashMap::new(),
            native_editors_to_reopen: Vec::new(),
            native_editors_reopen_hidden: HashSet::new(),
            missing_uhe_data: None,
            midi_engine: None,
            midi_handle: None,
            midi_events: None,
            midi_ports: Vec::new(),
            midi_ports_error: None,
            midi_recording: false,
            midi_record_track: None,
            midi_record_start: None,
            midi_pending_notes: HashMap::new(),
            midi_recorded_notes: Vec::new(),
            automation_store,
            midi_clips_store,
            automation_editor_lane: None,
            automation_editor_state: AutomationEditorState::default(),
            automation_choice: None,
            live_midi_producer: None,
            computer_keyboard: crate::computer_keyboard::KeyboardState::default(),
            computer_keyboard_track: None,
            screen_keyboard: ScreenKeyboard::default(),
            screen_keyboard_track: None,
            show_windows_bridge: false,
            windows_bridge_status,
            windows_bridge_busy: false,
            windows_bridge_rx: None,
            windows_bridge_log: String::new(),
            installer_rx: None,
            installer_busy: false,
            installer_cancel: None,
            installer_stage: None,
            installer_outcome: None,
            installer_new_plugins: None,
            fonts_rx: None,
            fonts_busy: false,
            fonts_result: None,
            windows_fonts_count: 0,
            installed_windows_apps: Vec::new(),
            app_launch_rx: None,
            launching_app: None,
            running_apps: Vec::new(),
            sync_rescan_pending: false,
            sync_plugins_before: 0,
            sync_new_plugins: None,
            setup_dependencies,
            setup_has_pacman,
            show_setup_check,
            setup_busy: false,
            setup_rx: None,
            setup_current_step: None,
            setup_results: Vec::new(),
            setup_output: String::new(),
            preset_name: String::new(),
            preset_choice: None,
            plugin_picker: None,
            effect_editor: None,
            eq_editor_state: EqEditorState::default(),
            plugin_render_rx: None,
            plugin_render_in_flight: false,
            vsti_render_rx: None,
            vsti_render_in_flight: false,
            vsti_program: 0,
            vsti_send_program: true,
            sample_editor: SampleEditor::default(),
            piano_roll: PianoRoll::default(),
            dock_resize_dragging: false,
            project_path: None,
            inspector_tab: InspectorTab::Inspector,
            show_settings: false,
            settings_section: SettingsSection::Audio,
            show_catalog_window: false,
            show_about: false,
            confirm_new: false,
            rename_track: None,
            rename_track_needs_focus: false,
            confirm_delete_track: None,
            status: "Listo. Importá audio o video para comenzar.".to_string(),
            status_time: Instant::now(),
            command_palette: CommandPaletteState::default(),
            command_recents: Vec::new(),
            toasts: Vec::new(),
            next_toast_id: 0,
            last_snapshot_revision: u64::MAX,
            processor_track_ids: Vec::new(),
            recording: false,
            record_track: None,
            record_start_sample: None,
            auto_record_deadline: None,
            last_autosave: Instant::now(),
            autosave_interval: Duration::from_secs(
                std::env::var("KLYNTONE_AUTOSAVE_SECS")
                    .ok()
                    .and_then(|value| value.parse::<u64>().ok())
                    .unwrap_or(30)
                    .max(1),
            ),
            recovery_available: None,
            last_window_title: String::new(),
            was_playing: false,
            play_after_open: false,
            settings,
        };

        // El teclado MIDI arranca activo: mostrar el piano en el dock desde el
        // primer frame, aunque la configuración guardada apunte a otra pestaña.
        app.settings.bottom_dock_tab = bottom_dock_tab_for_keyboard(
            app.computer_keyboard.enabled(),
            app.settings.bottom_dock_tab,
        );
        app.start_audio();
        app.refresh_midi_ports();
        if app.settings.midi_input_enabled {
            app.start_midi_input();
        }
        app.scan_plugins_cached();
        if let Some(path) = initial_project {
            app.open_project_path(path);
        }
        app
    }

    // ------------------------------------------------------------------ audio

    fn start_audio(&mut self) {
        if self.recording {
            self.stop_recording();
        }
        self.capture_native_editors_for_reopen();
        self.close_native_editors();
        self.plugin_instances.clear();
        self.input_engine = None;
        self.input_handle = None;
        self.engine = None;
        self.handle = None;
        let sample_rate = self.history.project().sample_rate;
        self.track_peaks = None;
        self.analysis_consumer = None;
        self.analysis_frames.clear();
        self.live_midi_producer = None;
        // Record the graph this processor will be built from.  `rebuild_snapshot`
        // compares against it so edits that add/remove/reorder tracks trigger a
        // real processor rebuild instead of leaving the new track unrouted.
        self.processor_track_ids = mix_track_ids(self.history.project());
        let processor = match ProjectProcessor::new_with_automation(
            self.history.project(),
            1024,
            &self.plugin_instances,
            Arc::clone(&self.automation_store),
        ) {
            Ok((mut processor, producer)) => {
                self.master_fx_error = None;
                self.midi_clips_store = processor.midi_clip_store();
                self.processor_params = Some(producer);
                self.track_peaks = Some(processor.track_peaks());
                self.analysis_consumer = processor.take_analysis_consumer();
                self.live_midi_producer = processor.take_live_midi_producer();
                self.computer_keyboard.forget_notes();
                self.computer_keyboard_track = None;
                self.screen_keyboard = ScreenKeyboard::default();
                self.screen_keyboard_track = None;
                Some(Box::new(processor) as Box<dyn klyntone_audio::ProjectProcessor>)
            }
            Err(error) => {
                self.master_fx_error = Some(error.clone());
                self.set_status(format!("Cadena de plugins no cargada: {error}"));
                self.processor_params = None;
                None
            }
        };
        if processor.is_some() {
            self.restore_plugin_states();
        }
        match AudioEngine::start_with_project_processor(
            EngineConfig {
                sample_rate,
                buffer_size: self.settings.buffer_size,
            },
            None,
            processor,
        ) {
            Ok((engine, handle)) => {
                self.engine = Some(engine);
                self.handle = Some(handle);
                self.audio_error = None;
                self.set_status("Motor de audio iniciado");
                self.rebuild_snapshot();
                self.reopen_native_editors();
            }
            Err(error) => {
                self.audio_error = Some(error.to_string());
                self.set_status(format!("Audio deshabilitado: {error}"));
                tracing::warn!(%error, "could not start audio engine");
            }
        }
    }

    fn restart_audio_preserving_transport(&mut self) {
        let playhead = self.playhead_samples();
        let playing = self.is_playing();
        self.start_audio();
        if let Some(handle) = &self.handle {
            handle.seek_samples(playhead);
            if playing {
                handle.play();
            }
        }
    }

    fn is_playing(&self) -> bool {
        self.handle.as_ref().is_some_and(EngineHandle::is_playing)
    }

    fn playhead_samples(&self) -> i64 {
        self.handle
            .as_ref()
            .map(EngineHandle::playhead_samples)
            .unwrap_or(0)
    }

    /// Feeds the playhead position (in clip beats) to the piano roll so its
    /// view follows playback. Outside playback the marker is hidden.
    fn sync_piano_roll_playhead(&mut self) {
        if !self.piano_roll.is_open() {
            return;
        }
        let beat = if self.is_playing() {
            self.piano_roll.target().and_then(|(track_id, clip_id)| {
                let project = self.history.project();
                let clip = project.midi_clip(track_id, clip_id)?;
                let samples_per_beat = project.tempo.samples_per_beat(project.sample_rate);
                let playhead = self.playhead_samples();
                Some((playhead - clip.start) as f64 / samples_per_beat.max(1.0))
            })
        } else {
            None
        };
        self.piano_roll.set_playhead_beat(beat);
    }

    pub fn open_first_clip_editor(&mut self) {
        let Some(track) = self
            .history
            .project()
            .tracks
            .iter()
            .find(|track| matches!(track.kind, TrackKind::Audio) && !track.clips.is_empty())
        else {
            return;
        };
        let Some(clip) = track.clips.first() else {
            return;
        };
        self.timeline.selected_track = Some(track.id);
        self.timeline.selected_clip = Some((track.id, clip.id));
        self.open_sample_editor();
    }

    pub fn open_first_midi_clip(&mut self) {
        let Some(track) = self.history.project().tracks.iter().find(|track| {
            matches!(track.kind, TrackKind::Instrument) && !track.midi_clips.is_empty()
        }) else {
            return;
        };
        let Some(clip) = track.midi_clips.first() else {
            return;
        };
        self.timeline.selected_track = Some(track.id);
        self.timeline.selected_midi = Some((track.id, clip.id));
        self.timeline.selected_clip = None;
        self.open_piano_roll();
    }

    fn add_midi_clip_at_playhead(&mut self) {
        let sample_rate = self.history.project().sample_rate;
        let samples_per_beat = self.history.project().tempo.samples_per_beat(sample_rate);
        let duration = (samples_per_beat * 16.0) as i64;
        let start = self.playhead_samples();
        let clip = MidiClip::new("MIDI", start, duration);
        let clip_id = clip.id;
        let selected_instrument = self.timeline.selected_track.filter(|id| {
            self.history
                .project()
                .track(*id)
                .is_some_and(|track| matches!(track.kind, TrackKind::Instrument))
        });
        let result = if let Some(track_id) = selected_instrument {
            self.history
                .edit("Añadir clip MIDI", move |project| {
                    project.add_midi_clip(track_id, clip)?;
                    Ok(())
                })
                .map(|_| track_id)
        } else {
            let track = klyntone_core::Track::new(TrackKind::Instrument, "Instrumento MIDI");
            let track_id = track.id;
            self.history
                .edit("Añadir pista y clip MIDI", move |project| {
                    project.tracks.push(track);
                    project.add_midi_clip(track_id, clip)?;
                    Ok(())
                })
                .map(|_| track_id)
        };
        match result {
            Ok(track_id) => {
                self.timeline.selected_track = Some(track_id);
                self.timeline.selected_midi = Some((track_id, clip_id));
                self.timeline.selected_clip = None;
                self.open_piano_roll();
            }
            Err(error) => self.set_status(format!("No se pudo crear el clip MIDI: {error}")),
        }
    }

    pub fn create_midi_demo(&mut self) {
        let sample_rate = self.history.project().sample_rate;
        let samples_per_beat = self.history.project().tempo.samples_per_beat(sample_rate);
        let duration = (samples_per_beat * 16.0) as i64;
        let mut clip = MidiClip::new("Demo MIDI", 0, duration);
        for (index, pitch) in [60u8, 64, 67, 72].into_iter().enumerate() {
            clip.notes.push(klyntone_core::MidiNote::new(
                pitch,
                100,
                1.0 + index as f64 * 0.5,
                1.0,
            ));
        }
        let track = klyntone_core::Track::new(TrackKind::Instrument, "Instrumento MIDI");
        let track_id = track.id;
        let result = self.history.edit("Crear demo MIDI", move |project| {
            project.tracks.push(track);
            project.add_midi_clip(track_id, clip)?;
            Ok(())
        });
        if result.is_ok() {
            self.timeline.selected_track = Some(track_id);
            self.timeline.selected_midi = self
                .history
                .project()
                .track(track_id)
                .and_then(|track| track.midi_clips.first())
                .map(|clip| (track_id, clip.id));
            self.timeline.selected_clip = None;
            self.open_piano_roll();
            // The demo notes sit in C4–C5; frame them so the first frame is not
            // an empty C2 grid. Other opens keep the historical framing.
            self.piano_roll.frame_notes_on_open();
        }
    }

    fn open_piano_roll_for_track(&mut self, track_id: klyntone_core::TrackId) {
        let (existing_clip, samples_per_beat) = {
            let project = self.history.project();
            let Some(track) = project.track(track_id) else {
                self.set_status("La pista no existe");
                return;
            };
            if !matches!(track.kind, TrackKind::Instrument) {
                self.set_status("El piano roll es para pistas de instrumento");
                return;
            }
            let selected_clip = self
                .timeline
                .selected_midi
                .and_then(|(selected_track, id)| (selected_track == track_id).then_some(id));
            let clip = selected_clip
                .and_then(|id| track.midi_clips.iter().find(|clip| clip.id == id))
                .or_else(|| track.midi_clips.first())
                .map(|clip| (clip.id, clip.name.clone()));
            (clip, project.tempo.samples_per_beat(project.sample_rate))
        };
        let clip_id = if let Some((clip_id, _)) = existing_clip {
            clip_id
        } else {
            let start = self.playhead_samples();
            let duration = (samples_per_beat * 16.0).max(1.0) as i64;
            let mut clip = MidiClip::new("MIDI", start, duration);
            let clip_id = clip.id;
            // Keep the first edit focused so the user immediately sees notes.
            clip.name = format!(
                "MIDI {}",
                self.history
                    .project()
                    .track(track_id)
                    .map(|track| track.name.as_str())
                    .unwrap_or("Instrumento")
            );
            let result = self.history.edit("Crear clip MIDI", move |project| {
                project.add_midi_clip(track_id, clip)?;
                Ok(())
            });
            match result {
                Ok(()) => clip_id,
                Err(error) => {
                    self.set_status(format!("No se pudo crear el clip MIDI: {error}"));
                    return;
                }
            }
        };
        self.timeline.selected_track = Some(track_id);
        self.timeline.selected_midi = Some((track_id, clip_id));
        self.timeline.selected_clip = None;
        self.open_piano_roll();
    }

    pub fn open_piano_roll(&mut self) {
        let Some((track_id, clip_id)) = self.timeline.selected_midi else {
            self.set_status("Seleccioná un clip MIDI");
            return;
        };
        let (clip, sample_rate, bpm) = {
            let project = self.history.project();
            let Some(clip) = project.midi_clip(track_id, clip_id).cloned() else {
                self.set_status("El clip MIDI no existe");
                return;
            };
            (clip, project.sample_rate, project.tempo.bpm)
        };
        if self.piano_roll.is_open() {
            self.release_piano_roll_preview();
        }
        self.piano_roll.open(
            track_id,
            clip_id,
            clip.name,
            clip.notes,
            sample_rate,
            bpm,
            clip.duration,
        );
        if self.settings.piano_roll_mode == PianoRollMode::Dock {
            self.settings.bottom_dock_tab = BottomDockTab::PianoRoll;
            self.settings.save();
        }
    }

    pub fn start_playback(&mut self) {
        if self.project_load_job.is_some() {
            // `--play` runs before the async open finishes; start playback once
            // the decoded project is installed.
            self.play_after_open = true;
            return;
        }
        if let Some(handle) = &self.handle {
            handle.play();
        }
    }

    pub fn auto_apply_plugin(&mut self, name: &str) {
        if self.timeline.selected_clip.is_none()
            && let Some(track) = self
                .history
                .project()
                .tracks
                .iter()
                .find(|track| matches!(track.kind, TrackKind::Audio) && !track.clips.is_empty())
            && let Some(clip) = track.clips.first()
        {
            let track_id = track.id;
            let clip_id = clip.id;
            self.timeline.selected_track = Some(track_id);
            self.timeline.selected_clip = Some((track_id, clip_id));
        }
        let needle = name.to_lowercase();
        let plugin = self
            .plugins
            .iter()
            .find(|plugin| {
                plugin.name.to_lowercase().contains(&needle)
                    && matches!(
                        plugin.format,
                        PluginFormat::Vst2 | PluginFormat::Vst3 | PluginFormat::Lv2
                    )
            })
            .or_else(|| {
                self.plugins
                    .iter()
                    .find(|plugin| plugin.name.to_lowercase().contains(&needle))
            })
            .cloned();
        if let Some(plugin) = plugin {
            self.selected_plugin = self
                .plugins
                .iter()
                .position(|candidate| candidate.id == plugin.id);
            self.apply_plugin_to_selected_clip(plugin);
        } else {
            self.set_status(format!("No se encontró el plugin {name}"));
        }
    }

    pub fn auto_render_vsti(&mut self, name: &str) {
        let needle = name.to_lowercase();
        let plugin = self
            .plugins
            .iter()
            .find(|plugin| {
                plugin.name.to_lowercase().contains(&needle)
                    && matches!(plugin.format, PluginFormat::Vst2)
            })
            .or_else(|| {
                self.plugins
                    .iter()
                    .find(|plugin| plugin.name.to_lowercase().contains(&needle))
            })
            .cloned();
        let Some(plugin) = plugin else {
            self.set_status(format!("No se encontró el plugin {name}"));
            return;
        };
        self.selected_plugin = self
            .plugins
            .iter()
            .position(|candidate| candidate.id == plugin.id);
        self.render_selected_midi_to_audio(plugin);
    }

    pub fn auto_add_master_plugin(&mut self, name: &str) {
        let needle = name.to_lowercase();
        let plugin = self
            .plugins
            .iter()
            .find(|plugin| {
                plugin.name.to_lowercase().contains(&needle)
                    && !plugin.is_instrument
                    && matches!(
                        plugin.format,
                        PluginFormat::Vst2 | PluginFormat::Vst3 | PluginFormat::Lv2
                    )
            })
            .cloned();
        let Some(plugin) = plugin else {
            self.set_status(format!("No se encontró un efecto compatible {name}"));
            return;
        };
        self.inspector_tab = InspectorTab::Plugins;
        let slot = EffectSlot {
            id: PluginSlotId::new(),
            name: plugin.name.clone(),
            format: plugin.format,
            path: plugin.path.clone(),
            bypassed: false,
            state_path: None,
            builtin: None,
            params: std::collections::BTreeMap::new(),
        };
        let result = self.history.edit("Añadir master FX", move |project| {
            project.master_effects.push(slot);
            Ok(())
        });
        if result.is_ok() {
            self.restart_audio_preserving_transport();
            self.set_status(format!("{} añadido al master", plugin.name));
        }
    }

    pub fn auto_normalize_sample(&mut self) {
        if !self.sample_editor.open {
            self.open_first_clip_editor();
        }
        if self.sample_editor.open {
            self.sample_editor.normalize();
            self.apply_sample_editor();
        }
    }

    pub fn schedule_auto_record(&mut self, seconds: f32) {
        if self.timeline.selected_track.is_none() {
            self.timeline.selected_track = self
                .history
                .project()
                .tracks
                .iter()
                .find(|track| matches!(track.kind, TrackKind::Audio | TrackKind::Instrument))
                .map(|track| track.id);
        }
        self.start_recording();
        if self.recording {
            self.auto_record_deadline =
                Some(Instant::now() + Duration::from_secs_f32(seconds.max(0.5)));
        }
    }

    fn toggle_play(&mut self) {
        if self.recording {
            self.stop_recording();
        }
        let Some(playing) = self.handle.as_ref().map(EngineHandle::is_playing) else {
            self.set_status("No hay dispositivo de audio disponible");
            return;
        };
        if playing {
            self.panic_live_midi();
            if let Some(handle) = &self.handle {
                handle.pause();
            }
        } else if let Some(handle) = &self.handle {
            handle.play();
        }
    }

    fn stop(&mut self) {
        if self.midi_recording {
            self.stop_midi_recording();
        }
        if self.recording {
            self.stop_recording();
        }
        self.panic_live_midi();
        if let Some(handle) = &self.handle {
            handle.stop();
            handle.seek_samples(0);
        }
        self.recording = false;
    }

    fn recording_dir(&self) -> PathBuf {
        if let Some(path) = &self.project_path {
            path.parent()
                .unwrap_or_else(|| Path::new("."))
                .join(".klyntone.cache")
                .join("recordings")
        } else {
            std::env::temp_dir().join("klyntone-recordings")
        }
    }

    fn target_record_track(&self) -> Option<klyntone_core::TrackId> {
        let project = self.history.project();
        let is_audio = |track: &klyntone_core::Track| {
            matches!(track.kind, TrackKind::Audio | TrackKind::Instrument)
        };
        if let Some(track) = project
            .tracks
            .iter()
            .find(|track| track.armed && is_audio(track))
        {
            return Some(track.id);
        }
        self.timeline
            .selected_track
            .filter(|id| project.track(*id).is_some_and(is_audio))
    }

    fn toggle_record(&mut self) {
        if self.midi_recording {
            self.stop_midi_recording();
            return;
        }
        if self.recording {
            self.stop_recording();
        } else {
            self.start_recording();
        }
    }

    fn start_recording(&mut self) {
        if let Some(track_id) = self.target_midi_track()
            && self
                .history
                .project()
                .track(track_id)
                .is_some_and(|track| matches!(track.kind, TrackKind::Instrument))
        {
            self.start_midi_recording(track_id);
            return;
        }
        let Some(track_id) = self.target_record_track() else {
            self.set_status("Armá o seleccioná una pista de audio para grabar");
            return;
        };
        let sample_rate = self.history.project().sample_rate;
        let input_channels = self.settings.input_channels.clamp(1, 2);

        if self.input_engine.is_none() {
            let config = InputConfig {
                device_name: self.settings.input_device.clone(),
                sample_rate,
                buffer_size: self.settings.buffer_size,
                channels: input_channels,
            };
            match InputEngine::start(config) {
                Ok((input_engine, input_handle, monitor)) => {
                    let playhead = self.playhead_samples();
                    let was_playing = self.is_playing();
                    self.engine = None;
                    self.handle = None;
                    self.capture_native_editors_for_reopen();
                    self.close_native_editors();
                    self.plugin_instances.clear();
                    self.processor_params = None;
                    self.track_peaks = None;
                    self.analysis_consumer = None;
                    self.analysis_frames.clear();
                    let processor = match ProjectProcessor::new_with_automation(
                        self.history.project(),
                        1024,
                        &self.plugin_instances,
                        Arc::clone(&self.automation_store),
                    ) {
                        Ok((mut processor, producer)) => {
                            self.processor_params = Some(producer);
                            self.track_peaks = Some(processor.track_peaks());
                            self.analysis_consumer = processor.take_analysis_consumer();
                            self.midi_clips_store = processor.midi_clip_store();
                            self.live_midi_producer = processor.take_live_midi_producer();
                            self.computer_keyboard.forget_notes();
                            self.computer_keyboard_track = None;
                            self.screen_keyboard = ScreenKeyboard::default();
                            self.screen_keyboard_track = None;
                            Some(Box::new(processor) as Box<dyn klyntone_audio::ProjectProcessor>)
                        }
                        Err(error) => {
                            self.set_status(format!(
                                "Cadena de plugins no cargada al grabar: {error}"
                            ));
                            None
                        }
                    };
                    if processor.is_some() {
                        self.restore_plugin_states();
                    }
                    match AudioEngine::start_with_project_processor(
                        EngineConfig {
                            sample_rate,
                            buffer_size: self.settings.buffer_size,
                        },
                        Some(monitor),
                        processor,
                    ) {
                        Ok((engine, handle)) => {
                            handle.seek_samples(playhead);
                            if was_playing {
                                handle.play();
                            }
                            self.engine = Some(engine);
                            self.handle = Some(handle);
                            self.audio_error = None;
                            self.rebuild_snapshot();
                            self.reopen_native_editors();
                        }
                        Err(error) => {
                            self.audio_error = Some(error.to_string());
                            tracing::warn!(%error, "could not restart output with monitoring");
                        }
                    }
                    self.input_engine = Some(input_engine);
                    self.input_handle = Some(input_handle);
                }
                Err(error) => {
                    self.set_status(format!("No se pudo abrir la entrada: {error}"));
                    return;
                }
            }
        }

        let Some(input_rate) = self.input_handle.as_ref().map(InputHandle::sample_rate) else {
            self.set_status("La entrada de audio no está disponible");
            return;
        };
        let rates_match = input_rate == sample_rate;
        let monitoring = self.settings.input_monitoring && rates_match;
        if let Some(input_handle) = &self.input_handle {
            input_handle.set_monitoring(monitoring);
        }
        if self.settings.input_monitoring && !rates_match {
            self.set_status("Monitoreo desactivado: la entrada y la salida usan tasas distintas");
        }

        let dir = self.recording_dir();
        if let Err(error) = std::fs::create_dir_all(&dir) {
            self.set_status(format!(
                "No se pudo crear el directorio de grabación: {error}"
            ));
            return;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = dir.join(format!("recording-{stamp}.wav"));
        let Some(input_handle) = self.input_handle.as_ref() else {
            self.set_status("La entrada de audio no está disponible");
            return;
        };
        if let Err(error) = input_handle.start_recording(path) {
            self.set_status(format!("No se pudo iniciar la grabación: {error}"));
            return;
        }
        self.record_track = Some(track_id);
        self.record_start_sample = Some(self.playhead_samples());
        self.recording = true;
        if let Some(handle) = &self.handle {
            handle.play();
        }
        self.set_status("Grabando…");
    }

    fn stop_recording(&mut self) {
        if self.midi_recording {
            self.stop_midi_recording();
            return;
        }
        let Some(input_handle) = &self.input_handle else {
            self.recording = false;
            return;
        };
        let result = input_handle.stop_recording();
        input_handle.set_monitoring(false);
        self.recording = false;
        let track_id = self.record_track.take();
        let start = self.record_start_sample.take().unwrap_or(0);
        match result {
            Ok(recording) => {
                if let Some(track_id) = track_id {
                    self.import_recording(recording, track_id, start);
                }
            }
            Err(error) => {
                self.set_status(format!("No se pudo detener la grabación: {error}"));
            }
        }
    }

    fn import_recording(
        &mut self,
        recording: klyntone_audio::RecordingResult,
        track_id: klyntone_core::TrackId,
        record_start: i64,
    ) {
        let project_rate = self.history.project().sample_rate;
        let audio = match klyntone_media::decode_audio(&recording.path, project_rate) {
            Ok(audio) if !audio.samples.is_empty() => audio,
            Ok(_) => {
                self.set_status("La grabación está vacía");
                return;
            }
            Err(error) => {
                self.set_status(format!("No se pudo decodificar la grabación: {error}"));
                return;
            }
        };
        let channels = audio.channels.max(1);
        let frames = audio.samples.len() / channels as usize;
        if frames == 0 {
            self.set_status("La grabación está vacía");
            return;
        }
        let name = recording
            .path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("Grabación")
            .to_string();
        let latency_samples =
            (self.settings.input_latency_ms * project_rate as f32 / 1000.0).round() as i64;
        let start = (record_start - latency_samples).max(0);
        let asset_id = AssetId::new();
        let asset = Asset {
            id: asset_id,
            path: recording.path,
            kind: AssetKind::Audio,
            name: name.clone(),
            sample_rate: project_rate,
            channels,
            duration_samples: frames as i64,
            video: None,
        };
        let peaks = Arc::new(klyntone_media::compute_peaks(&audio.samples, channels));
        let result = self.history.edit("Grabar audio", move |project| {
            project.add_asset(asset);
            project.add_clip(track_id, Clip::new(asset_id, name, start, frames as i64))?;
            Ok(())
        });
        match result {
            Ok(()) => {
                self.audio_cache.insert(asset_id, Arc::new(audio.samples));
                self.asset_channels.insert(asset_id, channels);
                self.peaks.insert(asset_id, peaks);
                self.timeline.selected_track = Some(track_id);
                self.timeline.selected_clip = self
                    .history
                    .project()
                    .track(track_id)
                    .and_then(|track| track.clips.iter().find(|clip| clip.asset_id == asset_id))
                    .map(|clip| (track_id, clip.id));
                self.restart_audio_preserving_transport();
                self.set_status("Grabación añadida a la timeline");
            }
            Err(error) => self.set_status(format!("No se pudo añadir la grabación: {error}")),
        }
    }

    fn build_snapshot(&self) -> MixSnapshot {
        build_mix_snapshot(
            self.history.project(),
            &self.audio_cache,
            &self.asset_channels,
        )
    }

    fn rebuild_snapshot(&mut self) {
        let revision = self.history.revision();
        // Adding/removing/reordering tracks changes the processor's node graph,
        // which is only built in `start_audio`.  Reloading the snapshot would
        // leave the new track without a node (silent), so rebuild the engine
        // first.  `start_audio` records the new graph and reloads the snapshot.
        if snapshot_refresh(
            self.history.project(),
            &self.processor_track_ids,
            self.processor_params.is_some(),
            self.handle.is_some(),
        ) == SnapshotRefresh::RebuildProcessor
        {
            self.restart_audio_preserving_transport();
            return;
        }
        let snapshot = self.build_snapshot();
        if let Some(handle) = &self.handle {
            handle.load_snapshot(Arc::new(snapshot));
        }
        self.last_snapshot_revision = revision;
    }

    /// Publishes the current MIDI clips to the processor without rebuilding the
    /// audio graph, so native plugin editors stay open.
    fn publish_midi_clips(&self) {
        self.midi_clips_store
            .store(Arc::new(midi_clips_by_track(self.history.project())));
    }

    fn render_project_audio(&self) -> Result<(Vec<f32>, u16), String> {
        let memory = self.export_plugin_memory_states();
        render_project_mix_with_plugin_state(
            self.history.project(),
            &self.build_snapshot(),
            self.project_path.as_deref(),
            &memory,
        )
    }

    /// Serialises the live plugins' current state for an offline export.
    ///
    /// The export gets its own instances (it never shares them with playback);
    /// copying the state here is what makes the rendered timbre match what the
    /// user hears. Editors that were closed while the project had no path keep
    /// their latest blob in `pending_plugin_states`, which is newer than disk.
    fn export_plugin_memory_states(&self) -> HashMap<PluginSlotId, Vec<u8>> {
        let mut states = HashMap::new();
        for slot in self.plugin_slots() {
            if let Some(plugin) = self.plugin_instances.get(slot.id) {
                match plugin.save_state() {
                    Ok(data) => {
                        states.insert(slot.id, data);
                    }
                    Err(error) => tracing::warn!(
                        %error,
                        plugin = %slot.name,
                        "no se pudo serializar el estado del plugin para el export"
                    ),
                }
            } else if let Some(data) = self.pending_plugin_states.get(&slot.id) {
                states.insert(slot.id, data.clone());
            }
        }
        states
    }

    // ------------------------------------------------------------------ video

    fn update_video_frame(&mut self, ctx: &egui::Context) {
        if self.monitor.position == VideoPanelPosition::Hidden {
            return;
        }
        let (video_id, path, sample_rate, asset_duration_seconds) = {
            let project = self.history.project();
            let Some(video_id) = project.video_asset else {
                self.video_worker = None;
                return;
            };
            let Some(asset) = project.asset(video_id) else {
                return;
            };
            (
                video_id,
                asset.path.clone(),
                project.sample_rate,
                asset.duration_seconds(),
            )
        };

        let needs_worker = self
            .video_worker
            .as_ref()
            .map(|worker| worker.path != path)
            .unwrap_or(true);
        if needs_worker {
            self.video_worker = Some(VideoWorker::new(path.clone()));
        }
        if !self.video_thumbnails.contains_key(&video_id)
            && self.video_thumbnail_attempts.insert(video_id)
        {
            self.generate_video_thumbnails(ctx, video_id, &path, asset_duration_seconds);
        }

        let playhead = self.playhead_samples();
        let playing = self.is_playing();
        // Past the end of the video asset there is no real frame to show, so
        // keep the monitor black instead of holding the last decoded frame.
        if asset_duration_seconds > 0.0
            && samples_to_seconds(playhead, sample_rate) >= asset_duration_seconds
        {
            self.video_texture = None;
            self.monitor.set_blank();
            return;
        }
        // Request only as much resolution as the monitor can show. 960 px is a
        // good default for HD footage; small panels drop to 640 px so decoding
        // and conversion stay cheap.
        let panel_pixels = self.settings.video_panel_size * ctx.pixels_per_point();
        let frame_width = if panel_pixels < 640.0 { 640 } else { 960 };
        let frame = self.video_worker.as_mut().and_then(VideoWorker::poll);
        if let Some((sample, frame)) = frame {
            self.set_video_frame(ctx, frame, sample);
        }
        if let Some(worker) = &mut self.video_worker
            && worker.should_request(playhead, sample_rate, playing)
        {
            worker.request(playhead, sample_rate, frame_width);
        }
    }

    fn generate_video_thumbnails(
        &mut self,
        ctx: &egui::Context,
        asset_id: AssetId,
        path: &Path,
        duration_seconds: f64,
    ) {
        let count = 8usize;
        let mut textures = Vec::with_capacity(count);
        for index in 0..count {
            let time = duration_seconds * index as f64 / count as f64;
            if let Ok(frame) = klyntone_media::extract_frame_scaled(path, time, 160) {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [frame.width, frame.height],
                    &frame.pixels,
                );
                textures.push(ctx.load_texture(
                    format!("klyntone-thumb-{asset_id}-{index}"),
                    image,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        if !textures.is_empty() {
            self.video_thumbnails.insert(asset_id, Arc::new(textures));
        }
    }

    fn set_video_frame(&mut self, ctx: &egui::Context, frame: RgbaFrame, sample: i64) {
        let image =
            egui::ColorImage::from_rgba_unmultiplied([frame.width, frame.height], &frame.pixels);
        if let Some(texture) = &mut self.video_texture {
            texture.set(image, egui::TextureOptions::LINEAR);
        } else {
            self.video_texture =
                Some(ctx.load_texture("klyntone-video-frame", image, egui::TextureOptions::LINEAR));
        }
        self.monitor.set_frame(
            frame.width as u32,
            frame.height as u32,
            samples_to_seconds(sample, self.history.project().sample_rate),
        );
    }

    // -------------------------------------------------------------- importing

    fn import_audio_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Audio",
                &[
                    "wav", "flac", "mp3", "ogg", "oga", "m4a", "aac", "opus", "aiff",
                ],
            )
            .pick_file()
        else {
            return;
        };
        self.import_audio_path(path);
    }

    fn import_audio_path(&mut self, path: PathBuf) {
        self.start_import(ImportKind::Audio, path);
    }

    fn start_import(&mut self, kind: ImportKind, path: PathBuf) {
        if let Some(job) = &self.project_load_job {
            let name = job.name.clone();
            self.set_status(format!("Esperá: se está abriendo «{name}»"));
            return;
        }
        if let Some(job) = &self.import_job {
            let name = job.name.clone();
            self.set_status(format!("Esperá: se está importando «{name}»"));
            return;
        }
        let sample_rate = self.history.project().sample_rate;
        let job = ImportJob::start(kind, path, sample_rate);
        self.set_status(format!("Importando {} «{}»…", kind.label(), job.name));
        self.import_job = Some(job);
    }

    fn poll_import_job(&mut self, ctx: &egui::Context) {
        let mut finished = None;
        let mut disconnected = false;
        if let Some(job) = &mut self.import_job {
            loop {
                match job.try_recv() {
                    Ok(ImportMessage::Progress(progress)) => job.progress = progress,
                    Ok(ImportMessage::Finished(result)) => {
                        finished = Some(*result);
                        break;
                    }
                    Err(TryRecvError::Empty) => {
                        ctx.request_repaint_after(Duration::from_millis(60));
                        break;
                    }
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }

        if disconnected {
            self.import_job = None;
            self.set_status("La importación se interrumpió inesperadamente");
            return;
        }

        let Some(result) = finished else {
            return;
        };
        let Some(job) = self.import_job.take() else {
            return;
        };
        match result {
            Ok(media) => match job.kind {
                ImportKind::Audio => self.apply_audio_import(media),
                ImportKind::Video => self.apply_video_import(ctx, media),
            },
            Err(ImportFailure::Cancelled) => self.set_status("Importación cancelada"),
            Err(ImportFailure::Failed(message)) => self.set_status(message),
        }
        ctx.request_repaint();
    }

    fn apply_audio_import(&mut self, media: ImportedMedia) {
        let ImportedMedia {
            path,
            probe,
            audio: Some(audio),
            peaks,
            ..
        } = media
        else {
            self.set_status("El archivo no contiene audio");
            return;
        };
        let asset_id = AssetId::new();
        let start = self.snap_import_position();
        let result: ProjectResult<()> = self.history.edit("Importar audio", |project| {
            crate::import::insert_audio_import(project, asset_id, path, &probe, &audio, start)?;
            Ok(())
        });
        match result {
            Ok(()) => {
                self.audio_cache.insert(asset_id, Arc::new(audio.samples));
                self.asset_channels.insert(asset_id, audio.channels);
                if let Some(peaks) = peaks {
                    self.peaks.insert(asset_id, Arc::new(peaks));
                }
                self.timeline.selected_track = self.history.project().tracks.last().map(|t| t.id);
                self.rebuild_snapshot();
                self.set_status("Audio importado");
            }
            Err(error) => self.set_status(format!("No se pudo importar: {error}")),
        }
    }

    fn apply_video_import(&mut self, ctx: &egui::Context, media: ImportedMedia) {
        let ImportedMedia {
            path,
            probe,
            audio,
            peaks,
            thumbnails,
            warning,
            ..
        } = media;
        let Some(video) = probe.video.as_ref() else {
            self.set_status("El archivo no contiene una pista de video");
            return;
        };
        let sample_rate = self.history.project().sample_rate;
        let duration_samples = (probe.duration_seconds * sample_rate as f64).round() as i64;
        if duration_samples <= 0 {
            self.set_status("El video tiene una duración inválida");
            return;
        }
        let asset_id = AssetId::new();
        let result: ProjectResult<()> = self.history.edit("Importar video", |project| {
            crate::import::insert_video_import(
                project,
                asset_id,
                path,
                video,
                sample_rate,
                duration_samples,
                audio.as_ref(),
            )
        });
        match result {
            Ok(()) => {
                if let Some(audio) = audio {
                    self.asset_channels.insert(asset_id, audio.channels);
                    self.audio_cache.insert(asset_id, Arc::new(audio.samples));
                }
                if let Some(peaks) = peaks {
                    self.peaks.insert(asset_id, Arc::new(peaks));
                }
                if !thumbnails.is_empty() {
                    let textures = thumbnails
                        .into_iter()
                        .enumerate()
                        .map(|(index, frame)| {
                            let image = egui::ColorImage::from_rgba_unmultiplied(
                                [frame.width, frame.height],
                                &frame.pixels,
                            );
                            ctx.load_texture(
                                format!("klyntone-thumb-{asset_id}-{index}"),
                                image,
                                egui::TextureOptions::LINEAR,
                            )
                        })
                        .collect();
                    self.video_thumbnails.insert(asset_id, Arc::new(textures));
                    self.video_thumbnail_attempts.insert(asset_id);
                }
                self.rebuild_snapshot();
                self.set_status(warning.unwrap_or_else(|| "Video importado".to_string()));
            }
            Err(error) => self.set_status(format!("No se pudo importar el video: {error}")),
        }
    }

    fn import_video_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Video",
                &["mp4", "mkv", "mov", "avi", "webm", "m4v", "ts", "mts"],
            )
            .pick_file()
        else {
            return;
        };
        self.import_video_path(path);
    }

    fn import_video_path(&mut self, path: PathBuf) {
        self.start_import(ImportKind::Video, path);
    }

    fn snap_import_position(&self) -> i64 {
        let project = self.history.project();
        if project.tracks.iter().all(|track| track.clips.is_empty()) {
            0
        } else {
            let playhead = self.playhead_samples();
            if playhead > 0 {
                playhead
            } else {
                project.duration_samples()
            }
        }
    }

    // ------------------------------------------------------------- project I/O

    fn new_project(&mut self) {
        if self.project_load_job.is_some() {
            self.set_status("Esperá: se está abriendo un proyecto");
            return;
        }
        if self.recording {
            self.stop_recording();
        }
        let mut project = Project::new("Sin título", self.settings.sample_rate);
        project.add_track(TrackKind::Audio, "Audio 1");
        // Persist the open editors against the old project before its slots go away.
        self.close_native_editors();
        self.history.replace(project);
        self.pending_plugin_states.clear();
        self.audio_cache.clear();
        self.asset_channels.clear();
        self.peaks.clear();
        self.video_texture = None;
        self.monitor.last_frame_time = 0.0;
        self.project_path = None;
        self.recovery_available = None;
        self.timeline = TimelineState::default();
        self.timeline.pixels_per_second = self.settings.timeline_zoom;
        self.start_audio();
        self.set_status("Proyecto nuevo");
    }

    fn open_project_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Klyntone", &["klyntone"])
            .pick_file()
        else {
            return;
        };
        self.open_project_path(path);
    }

    fn open_project_path(&mut self, path: PathBuf) {
        self.start_project_load(path, ProjectLoadPurpose::Open);
    }

    /// Starts decoding/analysing the project on a worker thread.
    ///
    /// The caller's project stays untouched until the load finishes and
    /// [`Self::apply_loaded_project`] runs on the UI thread, so cancelling is
    /// always safe.
    fn start_project_load(&mut self, path: PathBuf, purpose: ProjectLoadPurpose) {
        if let Some(job) = &self.project_load_job {
            let name = job.name.clone();
            self.set_status(format!("Esperá: se está abriendo «{name}»"));
            return;
        }
        if let Some(job) = &self.import_job {
            let name = job.name.clone();
            self.set_status(format!("Esperá: se está importando «{name}»"));
            return;
        }
        if self.recording {
            self.stop_recording();
        }
        let job = ProjectLoadJob::start(path);
        self.set_status(format!("Abriendo «{}»…", job.name));
        self.project_load_job = Some(job);
        self.project_load_purpose = Some(purpose);
    }

    fn poll_project_load_job(&mut self, ctx: &egui::Context) {
        let mut finished = None;
        let mut disconnected = false;
        if let Some(job) = &mut self.project_load_job {
            loop {
                match job.try_recv() {
                    Ok(ProjectLoadMessage::Progress { fraction, stage }) => {
                        job.progress = fraction;
                        job.stage = stage;
                    }
                    Ok(ProjectLoadMessage::Finished(result)) => {
                        finished = Some(*result);
                        break;
                    }
                    Err(TryRecvError::Empty) => {
                        ctx.request_repaint_after(Duration::from_millis(60));
                        break;
                    }
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }

        if disconnected {
            self.project_load_job = None;
            self.project_load_purpose = None;
            self.recover_after_open = false;
            self.play_after_open = false;
            self.set_status("La apertura del proyecto se interrumpió inesperadamente");
            return;
        }

        let Some(result) = finished else {
            return;
        };
        let Some(_job) = self.project_load_job.take() else {
            return;
        };
        let purpose = self
            .project_load_purpose
            .take()
            .unwrap_or(ProjectLoadPurpose::Open);
        let is_open = matches!(purpose, ProjectLoadPurpose::Open);
        match result {
            Ok(loaded) => self.apply_loaded_project(ctx, loaded, purpose),
            Err(ProjectLoadFailure::Cancelled) => {
                // Nothing was applied: the current project is still intact.
                self.recover_after_open = false;
                self.play_after_open = false;
                self.set_status("Apertura cancelada");
            }
            Err(ProjectLoadFailure::Failed(message)) => {
                self.recover_after_open = false;
                self.play_after_open = false;
                self.set_status(message);
            }
        }
        if is_open {
            self.maybe_recover_after_open();
        }
        if self.project_load_job.is_none() && self.play_after_open {
            self.play_after_open = false;
            self.start_playback();
        }
        ctx.request_repaint();
    }

    /// Installs a fully decoded project. Runs on the UI thread because it
    /// closes native editors, restarts the audio engine and uploads textures.
    fn apply_loaded_project(
        &mut self,
        ctx: &egui::Context,
        loaded: LoadedProject,
        purpose: ProjectLoadPurpose,
    ) {
        tracing::debug!(
            stage = ?loaded.last_stage,
            path = %loaded.path.display(),
            "proyecto cargado"
        );
        let LoadedProject {
            path,
            project,
            assets,
            thumbnails,
            warnings,
            ..
        } = loaded;

        for warning in &warnings {
            tracing::warn!(%warning, "al abrir el proyecto");
        }

        self.audio_cache.clear();
        self.asset_channels.clear();
        self.peaks.clear();
        self.video_texture = None;
        self.monitor.last_frame_time = 0.0;
        self.automation_store
            .store(Arc::new(project.automation.clone()));
        // Persist the open editors against the old project before its slots go away.
        self.close_native_editors();
        self.history.replace(project);
        self.pending_plugin_states.clear();

        install_loaded_assets(
            assets,
            &mut self.audio_cache,
            &mut self.asset_channels,
            &mut self.peaks,
        );

        self.video_thumbnails.clear();
        self.video_thumbnail_attempts.clear();
        for thumbs in thumbnails {
            let textures = thumbs
                .frames
                .into_iter()
                .enumerate()
                .map(|(index, frame)| {
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [frame.width, frame.height],
                        &frame.pixels,
                    );
                    ctx.load_texture(
                        format!("klyntone-thumb-{}-{index}", thumbs.asset_id),
                        image,
                        egui::TextureOptions::LINEAR,
                    )
                })
                .collect::<Vec<_>>();
            if !textures.is_empty() {
                self.video_thumbnails
                    .insert(thumbs.asset_id, Arc::new(textures));
                self.video_thumbnail_attempts.insert(thumbs.asset_id);
            }
        }

        if self.timeline.selected_track.is_none() {
            self.timeline.selected_track = self
                .history
                .project()
                .tracks
                .iter()
                .find(|track| !matches!(track.kind, TrackKind::Video))
                .map(|track| track.id);
        }

        let warnings_suffix = match warnings.len() {
            0 => String::new(),
            1 => format!("; {}", warnings[0]),
            count => format!("; {count} medios no se pudieron cargar"),
        };

        match purpose {
            ProjectLoadPurpose::Open => {
                self.project_path = Some(path.clone());
                let autosave = self.autosave_path_for(&path);
                self.recovery_available = autosave.exists().then_some(autosave);
                self.settings.sample_rate = self.history.project().sample_rate;
                self.settings.push_recent(path);
                self.settings.save();
                self.history.mark_saved();
                self.start_audio();
                self.set_status(format!("Proyecto abierto{warnings_suffix}"));
            }
            ProjectLoadPurpose::RecoverAutosave { original } => {
                self.project_path = original;
                self.recovery_available = None;
                if let Some(path) = self.project_path.clone() {
                    self.settings.push_recent(path);
                    self.settings.save();
                }
                self.history.mark_dirty();
                self.start_audio();
                self.set_status(format!(
                    "Autosave recuperado; guardá el proyecto{warnings_suffix}"
                ));
            }
        }
    }

    fn maybe_recover_after_open(&mut self) {
        if !self.recover_after_open {
            return;
        }
        self.recover_after_open = false;
        self.recover_autosave();
    }

    fn autosave_path_for(&self, project_path: &Path) -> PathBuf {
        project_path.with_extension("klyntone.autosave")
    }

    fn maybe_autosave(&mut self) {
        if !self.history.is_dirty() || self.last_autosave.elapsed() < self.autosave_interval {
            return;
        }
        let base = self
            .project_path
            .clone()
            .unwrap_or_else(|| Settings::config_dir().join("untitled.klyntone"));
        self.save_plugin_states_for(Some(&base));
        let path = self.autosave_path_for(&base);
        match self.history.project().save(&path) {
            Ok(()) => {
                self.last_autosave = Instant::now();
                tracing::debug!(path = %path.display(), "autosave written");
            }
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "autosave failed");
            }
        }
    }

    pub fn recover_autosave(&mut self) {
        if self.project_load_job.is_some() {
            // Startup with `--project X --recover-autosave`: the autosave path
            // is only known after the project finishes opening.  Do not queue a
            // second recovery while one is already running.
            let already_recovering = matches!(
                self.project_load_purpose,
                Some(ProjectLoadPurpose::RecoverAutosave { .. })
            );
            if !already_recovering {
                self.recover_after_open = true;
            }
            return;
        }
        let Some(autosave) = self.recovery_available.take() else {
            return;
        };
        let original = self.project_path.clone();
        self.start_project_load(autosave, ProjectLoadPurpose::RecoverAutosave { original });
    }

    fn save_project(&mut self, save_as: bool) {
        let path = if save_as || self.project_path.is_none() {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("Klyntone", &["klyntone"])
                .set_file_name("proyecto.klyntone")
                .save_file()
            else {
                return;
            };
            path
        } else {
            self.project_path.clone().unwrap()
        };
        self.save_plugin_states_for(Some(&path));
        match self.history.project().save(&path) {
            Ok(()) => {
                let autosave = self.autosave_path_for(&path);
                let _ = std::fs::remove_file(&autosave);
                if self.recovery_available.as_deref() == Some(autosave.as_path()) {
                    self.recovery_available = None;
                }
                self.project_path = Some(path.clone());
                self.settings.push_recent(path);
                self.settings.save();
                self.history.mark_saved();
                self.pending_plugin_states.clear();
                self.set_status("Proyecto guardado");
            }
            Err(error) => self.set_status(format!("No se pudo guardar: {error}")),
        }
    }

    // ---------------------------------------------------------------- export

    fn open_export_dialog(&mut self) {
        if self.export_job.is_some() {
            self.set_status("Ya hay una exportación en curso");
            return;
        }
        self.export_dialog = Some(self.settings.export.sanitized());
    }

    /// Opens the save dialog once the options are accepted and starts the
    /// background render/encode job.
    fn start_export(&mut self, settings: ExportSettings) {
        let format = settings.format;
        if !format.is_available(self.ffmpeg_encoders) {
            self.set_status(format!(
                "El codificador para {} no está disponible en el ffmpeg del sistema",
                format.filter_name()
            ));
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter(format.filter_name(), &[format.extension()])
            .set_file_name(settings.file_name("klyntone-export"))
            .save_file()
        else {
            return;
        };
        let path = ensure_extension(path, format.extension());

        let project = self.history.project().clone();
        if project.duration_samples().max(0) == 0 {
            self.set_status("No hay audio para exportar");
            return;
        }

        let snapshot = self.build_snapshot();
        let memory = self.export_plugin_memory_states();
        let project_path = self.project_path.clone();

        self.settings.export = settings;
        self.settings.save();
        self.export_job = Some(ExportJob::start(
            project,
            snapshot,
            project_path,
            memory,
            settings,
            path,
        ));
        self.set_status("Exportando…");
    }

    fn poll_export_job(&mut self, ctx: &egui::Context) {
        let mut finished = None;
        let mut disconnected = false;
        if let Some(job) = &mut self.export_job {
            loop {
                match job.try_recv() {
                    Ok(ExportMessage::Progress { fraction, stage }) => {
                        job.progress = fraction;
                        job.stage = stage;
                    }
                    Ok(ExportMessage::Finished(result)) => {
                        finished = Some(*result);
                        break;
                    }
                    Err(TryRecvError::Empty) => {
                        ctx.request_repaint_after(Duration::from_millis(60));
                        break;
                    }
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }

        if disconnected {
            self.export_job = None;
            self.set_status("La exportación se interrumpió inesperadamente");
            return;
        }

        let Some(result) = finished else {
            return;
        };
        self.export_job = None;
        match result {
            Ok(path) => self.set_status(format!("Audio exportado: {}", path.display())),
            Err(ExportFailure::Cancelled) => self.set_status("Exportación cancelada"),
            Err(ExportFailure::Failed(message)) => {
                self.set_status(format!("No se pudo exportar: {message}"));
            }
        }
        ctx.request_repaint();
    }

    fn export_video_dialog(&mut self) {
        let video_path = {
            let project = self.history.project();
            let Some(video_id) = project.video_asset else {
                self.set_status("El proyecto no tiene video");
                return;
            };
            let Some(video_asset) = project.asset(video_id) else {
                return;
            };
            video_asset.path.clone()
        };

        let Some(path) = rfd::FileDialog::new()
            .add_filter("MP4", &["mp4"])
            .set_file_name("klyntone-export.mp4")
            .save_file()
        else {
            return;
        };
        let cache_dir = self
            .project_path
            .as_ref()
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .unwrap_or_else(std::env::temp_dir);
        let wav_path = cache_dir.join("klyntone-export-audio.wav");
        let (samples, channels) = match self.render_project_audio() {
            Ok(rendered) => rendered,
            Err(error) => {
                self.set_status(format!("No se pudo renderizar el audio: {error}"));
                return;
            }
        };
        if samples.is_empty() {
            self.set_status("No hay audio para exportar");
            return;
        }
        let project_rate = self.history.project().sample_rate;
        // The video export follows the sample rate chosen in the audio export
        // dialog; the video stream itself is copied untouched.
        let sample_rate = self.settings.export.resolved_sample_rate(project_rate);
        let samples = if sample_rate == project_rate {
            samples
        } else {
            match klyntone_media::resample_audio(&samples, channels, project_rate, sample_rate) {
                Ok(resampled) => resampled,
                Err(error) => {
                    self.set_status(format!("No se pudo remuestrear el audio: {error}"));
                    return;
                }
            }
        };
        if let Err(error) =
            klyntone_media::write_wav_pcm16(&wav_path, sample_rate, channels, &samples)
        {
            self.set_status(format!("No se pudo renderizar el audio: {error}"));
            return;
        }
        match klyntone_media::mux_video_with_audio(&video_path, &wav_path, &path, 256) {
            Ok(()) => self.set_status(format!("Video exportado: {}", path.display())),
            Err(error) => self.set_status(format!("No se pudo exportar el video: {error}")),
        }
        let _ = std::fs::remove_file(&wav_path);
    }

    // --------------------------------------------------------------- plugins

    fn scan_plugins_cached(&mut self) {
        let scanner = PluginScanner::new();
        match PluginCache::new() {
            Ok(cache) => {
                self.plugins = cache.load_or_scan(&scanner);
            }
            Err(error) => {
                self.plugins = scanner.scan();
                self.plugins_error = Some(error.to_string());
            }
        }
    }

    fn rescan_plugins(&mut self) {
        self.selected_plugin = None;
        let scanner = PluginScanner::new();
        match PluginCache::new() {
            Ok(cache) => match cache.scan_and_cache(&scanner) {
                Ok(plugins) => {
                    self.plugins = plugins;
                    self.plugins_error = None;
                    self.set_status("Plugins escaneados");
                }
                Err(error) => {
                    self.plugins_error = Some(error.to_string());
                    self.set_status(format!("No se pudo guardar el cache: {error}"));
                }
            },
            Err(error) => {
                self.plugins = scanner.scan();
                self.plugins_error = Some(error.to_string());
            }
        }
    }

    fn poll_catalog_install(&mut self) {
        let Some(rx) = &self.catalog_install_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(message)) => {
                self.catalog_install_rx = None;
                self.catalog_busy = false;
                self.catalog_status = message;
                // A package install may have added sfizz: probe again.
                self.catalog_sampler_checked = false;
                self.rescan_plugins();
            }
            Ok(Err(error)) => {
                self.catalog_install_rx = None;
                self.catalog_busy = false;
                self.catalog_status = error;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.catalog_install_rx = None;
                self.catalog_busy = false;
                self.catalog_status = "El instalador terminó inesperadamente".to_string();
            }
        }
    }

    fn start_catalog_install(&mut self, packages: Vec<String>, include_orchestras: bool) {
        if self.catalog_busy {
            return;
        }
        if packages.is_empty() && !include_orchestras {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.catalog_install_rx = Some(rx);
        self.catalog_busy = true;
        self.catalog_status = if include_orchestras {
            "Instalando plugins y descargando orquestas…".to_string()
        } else {
            format!("Instalando {}…", packages.join(", "))
        };
        std::thread::spawn(move || {
            let result = (|| -> Result<String, String> {
                let mut messages = Vec::new();
                if !packages.is_empty() {
                    messages.push(catalog::install_packages(&packages)?);
                }
                if include_orchestras {
                    for id in ["vsco2", "sonatina"] {
                        messages.push(catalog::install_orchestra(ORCHESTRA_SCRIPT, id)?);
                    }
                }
                Ok(messages.join(" · "))
            })();
            let _ = tx.send(result);
        });
    }

    fn start_catalog_orchestra(&mut self, id: &'static str) {
        if self.catalog_busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.catalog_install_rx = Some(rx);
        self.catalog_busy = true;
        self.catalog_status = format!("Preparando descarga de orquesta ({id})…");
        std::thread::spawn(move || {
            let _ = tx.send(catalog::install_orchestra(ORCHESTRA_SCRIPT, id));
        });
    }

    fn catalog_entry_installed(&self, entry: &CatalogEntry) -> bool {
        if entry.orchestra {
            return catalog::is_orchestra_installed(entry.id);
        }
        entry.match_names.iter().any(|needle| {
            let needle = needle.to_lowercase();
            self.plugins
                .iter()
                .any(|plugin| plugin.name.to_lowercase().contains(&needle))
        })
    }

    fn show_catalog(&mut self, ui: &mut egui::Ui) {
        enum CatalogAction {
            Packages(Vec<String>),
            Orchestra(&'static str),
            OpenUrl(&'static str),
            OpenPath(std::path::PathBuf),
            CopyCommand(String),
        }

        ui.label(
            RichText::new("Plugins y librerías open source recomendados. No se empaquetan binarios de terceros.")
                .small()
                .color(theme::TEXT_DIM),
        );
        ui.horizontal_wrapped(|ui| {
            for filter in catalog::filters().iter().copied() {
                if ui
                    .selectable_label(self.catalog_filter == filter, filter.label())
                    .clicked()
                {
                    self.catalog_filter = filter;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            let enabled = !self.catalog_busy;
            if icon_text_button(ui, &self.icons.download, "Instalar todos", enabled).clicked() {
                let packages = catalog::ENTRIES
                    .iter()
                    .filter_map(|entry| entry.package.map(str::to_string))
                    .collect();
                self.start_catalog_install(packages, self.catalog_include_orchestras);
            }
            ui.add_enabled(
                enabled,
                egui::Checkbox::new(
                    &mut self.catalog_include_orchestras,
                    "Incluir orquestas (VSCO + Sonatina)",
                ),
            );
            if self.catalog_busy {
                ui.spinner();
            }
        });
        if !self.catalog_status.is_empty() {
            ui.label(
                RichText::new(&self.catalog_status)
                    .small()
                    .color(theme::ACCENT_WARM),
            );
        }
        let mut action = None;
        let installed_orchestras: Vec<&str> = catalog::ENTRIES
            .iter()
            .filter(|entry| entry.orchestra && catalog::is_orchestra_installed(entry.id))
            .map(|entry| entry.id)
            .collect();
        if catalog::should_warn_missing_sampler(&installed_orchestras, self.catalog_sfizz_present) {
            Frame::new()
                .fill(theme::palette::N3)
                .stroke(Stroke::new(1.0, theme::palette::WARNING))
                .corner_radius(CornerRadius::same(theme::radius::CONTROL))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Falta el sampler SFZ (sfizz)")
                            .font(theme::font_ui_medium(12.5))
                            .color(theme::palette::WARNING),
                    );
                    ui.label(
                        RichText::new(
                            "Tenés una librería de orquesta instalada, pero sfizz no está detectado. Sin él no se pueden cargar los archivos SFZ.",
                        )
                        .small()
                        .color(theme::palette::N7),
                    );
                    let sfizz_package = catalog::ENTRIES
                        .iter()
                        .find(|entry| entry.id == "sfizz")
                        .and_then(|entry| entry.package);
                    if let Some(package) = sfizz_package
                        && icon_text_button(
                            ui,
                            &self.icons.download,
                            "Instalar sfizz",
                            !self.catalog_busy,
                        )
                        .clicked()
                    {
                        action = Some(CatalogAction::Packages(vec![package.to_string()]));
                    }
                });
        }
        egui::ScrollArea::vertical()
            .max_height(430.0)
            .show(ui, |ui| {
                for entry in catalog::ENTRIES.iter() {
                    let installed = self.catalog_entry_installed(entry);
                    if !self.catalog_filter.matches(entry, installed) {
                        continue;
                    }
                    Frame::new()
                        .fill(theme::palette::N2)
                        .stroke(Stroke::new(1.0, theme::palette::N5))
                        .corner_radius(CornerRadius::same(theme::radius::CONTROL))
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            // §7.15: 32px row with a 16px icon and the metadata
                            // on the right, plus a text+color status chip.
                            let header_rect = egui::Rect::from_min_size(
                                egui::pos2(ui.max_rect().left(), ui.cursor().top()),
                                egui::vec2(ui.available_width(), 32.0),
                            );
                            if ui.rect_contains_pointer(header_rect) {
                                ui.painter().rect_filled(
                                    header_rect,
                                    CornerRadius::same(theme::radius::CONTROL),
                                    theme::palette::N4,
                                );
                            }
                            ui.allocate_ui_with_layout(
                                header_rect.size(),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    let icon = if entry.orchestra {
                                        &self.icons.folder
                                    } else {
                                        &self.icons.puzzle
                                    };
                                    icon_label(ui, icon, 16.0, theme::palette::N7);
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(entry.name)
                                            .font(theme::font_ui_medium(13.0))
                                            .color(theme::palette::N9),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let (label, tone) = if installed {
                                            ("OK", ui_kit::ChipTone::Success)
                                        } else {
                                            ("Falta", ui_kit::ChipTone::Warning)
                                        };
                                        ui_kit::chip(ui, label, tone);
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {} · {} · {}",
                                                entry.vendor,
                                                entry.category.label(),
                                                entry.format,
                                                entry.license
                                            ))
                                            .font(theme::font_ui(11.0))
                                            .color(theme::palette::N7),
                                        );
                                    });
                                },
                            );
                            ui.label(
                                RichText::new(entry.description)
                                    .font(theme::font_ui(11.5))
                                    .color(theme::palette::N7),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if installed {
                                    if entry.orchestra
                                        && icon_text_button(
                                            ui,
                                            &self.icons.folder,
                                            "Abrir carpeta",
                                            true,
                                        )
                                        .clicked()
                                    {
                                        action = Some(CatalogAction::OpenPath(
                                            catalog::orchestra_dir(entry.id),
                                        ));
                                    }
                                } else if let Some(package) = entry.package {
                                    if icon_text_button(
                                        ui,
                                        &self.icons.download,
                                        "Instalar",
                                        !self.catalog_busy,
                                    )
                                    .clicked()
                                    {
                                        action = Some(CatalogAction::Packages(vec![
                                            package.to_string(),
                                        ]));
                                    }
                                } else if entry.orchestra
                                    && icon_text_button(
                                        ui,
                                        &self.icons.download,
                                        "Descargar",
                                        !self.catalog_busy,
                                    )
                                    .clicked()
                                {
                                    action = Some(CatalogAction::Orchestra(entry.id));
                                }
                                if let Some(url) = entry.url
                                    && icon_text_button(
                                        ui,
                                        &self.icons.external_link,
                                        "Página",
                                        true,
                                    )
                                    .clicked()
                                {
                                    action = Some(CatalogAction::OpenUrl(url));
                                }
                                if let Some(package) = entry.package
                                    && icon_text_button(
                                        ui,
                                        &self.icons.copy,
                                        "Copiar comando",
                                        true,
                                    )
                                    .clicked()
                                {
                                    action = Some(CatalogAction::CopyCommand(package.to_string()));
                                }
                                ui.label(
                                    RichText::new(entry.size)
                                        .font(theme::font_data(10.5))
                                        .color(theme::palette::N7),
                                );
                            });
                        });
                    ui.add_space(4.0);
                }
            });
        match action {
            Some(CatalogAction::Packages(packages)) => {
                self.start_catalog_install(packages, false);
            }
            Some(CatalogAction::Orchestra(id)) => self.start_catalog_orchestra(id),
            Some(CatalogAction::OpenUrl(url)) => {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
            Some(CatalogAction::OpenPath(path)) => {
                let _ = std::process::Command::new("xdg-open").arg(&path).spawn();
            }
            Some(CatalogAction::CopyCommand(package)) => {
                let command = catalog::pacman_command(&[package]);
                ui.ctx().copy_text(command.clone());
                self.catalog_status = format!("Comando copiado: {command}");
            }
            None => {}
        }
    }

    // ------------------------------------------------------------------- UI

    fn set_status(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.status = message.clone();
        self.status_time = Instant::now();
        self.push_toast(&message);
    }

    /// Turns a status message into a toast (§7.16). Errors stay until dismissed;
    /// info and warning toasts close themselves after 6 s.
    fn push_toast(&mut self, message: &str) {
        if message.trim().is_empty() {
            return;
        }
        let kind = toast_kind_for(message);
        let expires_at = match kind {
            ToastKind::Error => None,
            ToastKind::Info | ToastKind::Warning => Some(Instant::now() + Duration::from_secs(6)),
        };
        if let Some(toast) = self.toasts.first_mut()
            && toast.text == message
        {
            toast.expires_at = expires_at;
            return;
        }
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.insert(
            0,
            Toast {
                id,
                kind,
                text: message.to_owned(),
                expires_at,
            },
        );
        // Keep the stack short so it never covers the inspector.
        while self.toasts.len() > 4 {
            self.toasts.pop();
        }
    }

    fn record_command_recent(&mut self, action: MenuAction) {
        self.command_recents.retain(|recent| *recent != action);
        self.command_recents.insert(0, action);
        self.command_recents.truncate(8);
    }

    /// `None` when the command can run; otherwise the reason shown in the
    /// palette and used to dim the row (§7.3).
    fn command_unavailable(&self, action: MenuAction) -> Option<&'static str> {
        match action {
            MenuAction::Undo if !self.history.can_undo() => Some("No hay cambios para deshacer"),
            MenuAction::Redo if !self.history.can_redo() => Some("No hay cambios para rehacer"),
            MenuAction::RecoverAutosave if self.recovery_available.is_none() => {
                Some("No hay autosave disponible")
            }
            MenuAction::SplitAtPlayhead | MenuAction::DeleteClip | MenuAction::SampleEditor
                if self.timeline.selected_clip.is_none() =>
            {
                Some("Requiere un clip seleccionado")
            }
            _ => None,
        }
    }

    fn open_command_palette(&mut self, ctx: &egui::Context) {
        if self.command_palette.open {
            return;
        }
        self.command_palette.open = true;
        self.command_palette.query.clear();
        self.command_palette.last_query.clear();
        self.command_palette.selected = 0;
        self.command_palette.focus_search = true;
        self.command_palette.previous_focus = ctx.memory(|memory| memory.focused());
        ctx.memory_mut(|memory| memory.request_focus(command_search_id()));
        ctx.request_repaint();
    }

    fn close_command_palette(&mut self, ctx: &egui::Context) {
        if !self.command_palette.open {
            return;
        }
        self.command_palette.open = false;
        if let Some(focus) = self.command_palette.previous_focus.take() {
            ctx.memory_mut(|memory| memory.request_focus(focus));
        }
    }

    /// Ctrl+K is global: it is handled before the regular shortcuts so it also
    /// works while a text field has focus.
    fn handle_command_palette_shortcut(&mut self, ctx: &egui::Context) {
        let pressed = ctx.input(|input| input.modifiers.command && input.key_pressed(egui::Key::K));
        if pressed {
            self.open_command_palette(ctx);
        }
    }

    fn current_status(&self) -> &str {
        if self.status_time.elapsed() < STATUS_DURATION {
            &self.status
        } else if self.history.is_dirty() {
            "Cambios sin guardar"
        } else {
            "Listo"
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // The palette owns the keyboard while it is open (arrows, Enter, Esc).
        if self.command_palette.open {
            return;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (space, home, escape, delete, ctrl_s, ctrl_o, ctrl_z, ctrl_shift_z, ctrl_e, ctrl_t, f) =
            ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::Home),
                    i.key_pressed(egui::Key::Escape),
                    i.key_pressed(egui::Key::Delete),
                    i.modifiers.command && i.key_pressed(egui::Key::S),
                    i.modifiers.command && i.key_pressed(egui::Key::O),
                    i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                    i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::Z),
                    i.modifiers.command && i.key_pressed(egui::Key::E),
                    i.modifiers.command && i.key_pressed(egui::Key::T),
                    i.key_pressed(egui::Key::F),
                )
            });
        if space {
            self.toggle_play();
        }
        if home
            && !self.timeline.has_keyboard_focus
            && let Some(handle) = &self.handle
        {
            handle.seek_samples(0);
        }
        if escape {
            self.stop();
        }
        if delete {
            self.delete_selected_clip();
        }
        if ctrl_s {
            self.save_project(false);
        }
        if ctrl_o {
            self.open_project_dialog();
        }
        if ctrl_z {
            self.undo();
        }
        if ctrl_shift_z {
            self.redo();
        }
        if ctrl_e {
            self.split_selected_at_playhead();
        }
        if ctrl_t {
            self.timeline.open_add_menu = true;
        }
        if f {
            self.zoom_fit();
        }
    }

    fn undo(&mut self) {
        if self.history.undo() {
            self.publish_midi_clips();
            self.rebuild_snapshot();
            self.set_status("Deshacer");
        }
    }

    fn redo(&mut self) {
        if self.history.redo() {
            self.publish_midi_clips();
            self.rebuild_snapshot();
            self.set_status("Rehacer");
        }
    }

    fn zoom_fit(&mut self) {
        let duration = self.history.project().duration_seconds().max(1.0);
        let width = 1000.0;
        self.timeline.zoom_to_fit(duration, width);
        self.settings.timeline_zoom = self.timeline.pixels_per_second;
    }

    fn delete_selected_clip(&mut self) {
        let Some((track_id, clip_id)) = self.timeline.selected_clip else {
            return;
        };
        let result = self.history.edit("Eliminar clip", |project| {
            project.remove_clip(track_id, clip_id)?;
            Ok(())
        });
        match result {
            Ok(()) => {
                self.timeline.selected_clip = None;
                self.rebuild_snapshot();
                self.set_status("Clip eliminado");
            }
            Err(error) => self.set_status(format!("No se pudo eliminar: {error}")),
        }
    }

    fn split_selected_at_playhead(&mut self) {
        let Some((track_id, clip_id)) = self.timeline.selected_clip else {
            return;
        };
        let at = self.playhead_samples();
        let result = self.history.edit("Dividir clip", |project| {
            project.split_clip(track_id, clip_id, at)?;
            Ok(())
        });
        match result {
            Ok(()) => {
                self.rebuild_snapshot();
                self.set_status("Clip dividido");
            }
            Err(error) => self.set_status(format!("No se pudo dividir: {error}")),
        }
    }

    fn show_menu_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut action = None;
        let can_undo = self.history.can_undo();
        let can_redo = self.history.can_redo();
        let has_recovery = self.recovery_available.is_some();
        let video_position = self.monitor.position;
        let mut test_tone = self.settings.test_tone;
        let mut computer_keyboard = self.computer_keyboard.enabled();
        let project_name = self.history.project().name.clone();
        let project_dirty = self.history.is_dirty();
        let audio_error = self.audio_error.clone();
        let engine_info = self.engine.as_ref().map(|engine| {
            let status = engine.status();
            format!(
                "{} · {} Hz · {} ch",
                status.device_name, status.sample_rate, status.channels
            )
        });
        let (engine_tone, engine_label, engine_tooltip) = if let Some(error) = &audio_error {
            (theme::palette::WARNING, "Audio con error", error.clone())
        } else if let Some(info) = &engine_info {
            (theme::palette::SUCCESS, "Audio activo", info.clone())
        } else {
            (
                theme::palette::N7,
                "Audio inactivo",
                "Sin motor de audio".to_owned(),
            )
        };

        egui::Panel::top("menu_bar")
            .exact_size(28.0)
            .frame(Frame::NONE.fill(theme::palette::N0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().button_padding = egui::vec2(10.0, 4.0);
                ui.style_mut()
                    .text_styles
                    .insert(TextStyle::Button, theme::font_ui_medium(12.5));
                ui.style_mut()
                    .text_styles
                    .insert(TextStyle::Body, theme::font_ui(12.5));
                ui.horizontal_centered(|ui| {
                    ui.add_space(6.0);
                    chrome_menu_button(ui, "Archivo", |ui| {
                        let width = 248.0;
                        menu_begin(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Nuevo proyecto",
                            Some(&self.icons.file_plus),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::New);
                            ui.close();
                        }
                        if menu_entry(
                            ui,
                            width,
                            "Abrir…",
                            Some(&self.icons.folder_open),
                            Some("Ctrl+O"),
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::Open);
                            ui.close();
                        }
                        if menu_entry(
                            ui,
                            width,
                            "Guardar",
                            Some(&self.icons.save),
                            Some("Ctrl+S"),
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::Save);
                            ui.close();
                        }
                        if menu_entry(
                            ui,
                            width,
                            "Guardar como…",
                            Some(&self.icons.save_as),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::SaveAs);
                            ui.close();
                        }
                        if has_recovery
                            && menu_entry(
                                ui,
                                width,
                                "Recuperar autosave",
                                Some(&self.icons.history_restore),
                                None,
                                true,
                                None,
                            )
                            .clicked()
                        {
                            action = Some(MenuAction::RecoverAutosave);
                            ui.close();
                        }
                        menu_separator(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Importar audio…",
                            Some(&self.icons.audio_import),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::ImportAudio);
                            ui.close();
                        }
                        if menu_entry(
                            ui,
                            width,
                            "Importar video…",
                            Some(&self.icons.film_import),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::ImportVideo);
                            ui.close();
                        }
                        menu_separator(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Exportar audio…",
                            Some(&self.icons.audio_export),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::ExportAudio);
                            ui.close();
                        }
                        if menu_entry(
                            ui,
                            width,
                            "Exportar video…",
                            Some(&self.icons.film_export),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::ExportVideo);
                            ui.close();
                        }
                        menu_separator(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Salir",
                            Some(&self.icons.log_out),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::Quit);
                            ui.close();
                        }
                    });
                    chrome_menu_button(ui, "Editar", |ui| {
                        let width = 240.0;
                        menu_begin(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Deshacer",
                            Some(&self.icons.undo),
                            Some("Ctrl+Z"),
                            can_undo,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::Undo);
                            ui.close();
                        }
                        if menu_entry(
                            ui,
                            width,
                            "Rehacer",
                            Some(&self.icons.redo),
                            Some("Ctrl+Shift+Z"),
                            can_redo,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::Redo);
                            ui.close();
                        }
                        menu_separator(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Dividir en el playhead",
                            Some(&self.icons.scissors),
                            Some("Ctrl+E"),
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::SplitAtPlayhead);
                            ui.close();
                        }
                        if menu_entry(
                            ui,
                            width,
                            "Eliminar clip",
                            Some(&self.icons.trash),
                            Some("Supr"),
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::DeleteClip);
                            ui.close();
                        }
                        menu_separator(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Editor de muestra…",
                            Some(&self.icons.waveform_edit),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::SampleEditor);
                            ui.close();
                        }
                    });
                    chrome_menu_button(ui, "Pista", |ui| {
                        let width = 252.0;
                        menu_begin(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Añadir pista de audio",
                            Some(&self.icons.track_add_audio),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::AddTrack(TrackKind::Audio));
                            ui.close();
                        }
                        if menu_entry(
                            ui,
                            width,
                            "Añadir pista de instrumento",
                            Some(&self.icons.track_add_instrument),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::AddTrack(TrackKind::Instrument));
                            ui.close();
                        }
                        if menu_entry(
                            ui,
                            width,
                            "Añadir pista de video",
                            Some(&self.icons.track_add_video),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::AddTrack(TrackKind::Video));
                            ui.close();
                        }
                        if menu_entry(
                            ui,
                            width,
                            "Añadir pista de bus",
                            Some(&self.icons.track_add_bus),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::AddTrack(TrackKind::Bus));
                            ui.close();
                        }
                        menu_separator(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Añadir clip MIDI",
                            Some(&self.icons.midi_clip),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::AddMidiClip);
                            ui.close();
                        }
                    });
                    chrome_menu_button(ui, "Ver", |ui| {
                        let width = 268.0;
                        menu_begin(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Ajustar zoom a la ventana",
                            Some(&self.icons.fit_width),
                            Some("F"),
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::ZoomFit);
                            ui.close();
                        }
                        menu_separator(ui, width);
                        menu_heading(ui, width, "Monitor de video");
                        for position in VideoPanelPosition::all() {
                            if menu_entry(
                                ui,
                                width,
                                position.label(),
                                None,
                                None,
                                true,
                                Some(video_position == position),
                            )
                            .clicked()
                            {
                                action = Some(MenuAction::SetVideoPanel(position));
                                ui.close();
                            }
                        }
                        menu_separator(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Tono de prueba 440 Hz",
                            Some(&self.icons.volume),
                            None,
                            true,
                            Some(test_tone),
                        )
                        .clicked()
                        {
                            test_tone = !test_tone;
                        }
                        menu_separator(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Teclado MIDI de computadora",
                            Some(&self.icons.keyboard),
                            None,
                            true,
                            Some(computer_keyboard),
                        )
                        .on_hover_text(
                            "Toca el instrumento seleccionado con Z/S/X… y Q/2/W…; \
                             octava con [ y ]. El piano aparece en la pestaña Teclado.",
                        )
                        .clicked()
                        {
                            computer_keyboard = !computer_keyboard;
                        }
                        if menu_entry(
                            ui,
                            width,
                            "Mostrar teclado en pantalla",
                            Some(&self.icons.keyboard),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::ShowKeyboardTab);
                            ui.close();
                        }
                        menu_separator(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Ajustes…",
                            Some(&self.icons.settings),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::Settings);
                            ui.close();
                        }
                    });
                    chrome_menu_button(ui, "Ayuda", |ui| {
                        let width = 248.0;
                        menu_begin(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Comprobar dependencias…",
                            Some(&self.icons.shield_check),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::SetupCheck);
                            ui.close();
                        }
                        if menu_entry(
                            ui,
                            width,
                            "Plugins recomendados…",
                            Some(&self.icons.puzzle),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::Catalog);
                            ui.close();
                        }
                        if crate::platform::bridge_supported()
                            && menu_entry(
                                ui,
                                width,
                                "Puente Windows VST…",
                                Some(&self.icons.plug_bridge),
                                None,
                                true,
                                None,
                            )
                            .clicked()
                        {
                            action = Some(MenuAction::WindowsBridge);
                            ui.close();
                        }
                        menu_separator(ui, width);
                        if menu_entry(
                            ui,
                            width,
                            "Acerca de Klyntone",
                            Some(&self.icons.info),
                            None,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            action = Some(MenuAction::About);
                            ui.close();
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(8.0);
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter()
                            .circle_filled(dot_rect.center(), 3.5, engine_tone);
                        ui.label(
                            RichText::new(engine_label)
                                .size(11.5)
                                .color(theme::palette::N7),
                        )
                        .on_hover_text(&engine_tooltip);
                        Self::paint_vertical_separator(ui, 16.0);
                        if project_dirty {
                            ui.label(RichText::new("*").size(12.0).color(theme::palette::WARNING));
                        }
                        ui.label(
                            RichText::new(&project_name)
                                .font(theme::font_ui_medium(12.0))
                                .color(theme::palette::N8),
                        );
                    });
                });
            });

        if test_tone != self.settings.test_tone {
            self.settings.test_tone = test_tone;
            if let Some(handle) = &self.handle {
                handle.set_test_tone(test_tone);
            }
            self.settings.save();
        }
        if computer_keyboard != self.computer_keyboard.enabled() {
            action = Some(MenuAction::ToggleComputerKeyboard);
        }
        if let Some(action) = action {
            self.handle_menu_action(&ctx, action);
        }
    }

    fn show_control_bar(&mut self, ui: &mut egui::Ui) {
        let mut transport_action = None;
        let playing = self.is_playing();
        let playhead = self.playhead_samples();
        let sample_rate = self.history.project().sample_rate;
        let mut bpm = self.history.project().tempo.bpm;
        let (time_sig_num, time_sig_den) = {
            let tempo = &self.history.project().tempo;
            (tempo.time_sig_num, tempo.time_sig_den)
        };
        let mut zoom = self.timeline.pixels_per_second;
        let mut snap = self.timeline.snap_enabled;
        let mut master_db = self.history.project().master_gain_db;
        let peaks = self
            .handle
            .as_ref()
            .map(EngineHandle::master_peak)
            .unwrap_or((0.0, 0.0));
        let logo_size = self.icons.logo.size();
        let logo_aspect = logo_size[0] as f32 / logo_size[1].max(1) as f32;

        let timecode = format_timecode(playhead, sample_rate);

        egui::Panel::top("control_bar")
            .exact_size(42.0)
            .frame(Frame::NONE.fill(theme::palette::N0))
            .show(ui, |ui| {
                paint_control_bar_background(ui.painter(), ui.max_rect());
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.spacing_mut().button_padding = egui::vec2(3.0, 2.0);
                ui.style_mut()
                    .text_styles
                    .insert(TextStyle::Button, theme::font_ui_medium(11.0));
                ui.style_mut()
                    .text_styles
                    .insert(TextStyle::Body, theme::font_ui(11.5));
                ui.style_mut()
                    .text_styles
                    .insert(TextStyle::Monospace, theme::font_data(11.0));
                ui.horizontal_centered(|ui| {
                    // 1. Marca.
                    ui.add_space(8.0);
                    let logo_height = 18.0;
                    let (logo_rect, _) = ui.allocate_exact_size(
                        egui::vec2(logo_height * logo_aspect, logo_height),
                        Sense::hover(),
                    );
                    paint_icon(ui.painter(), &self.icons.logo, logo_rect, Color32::WHITE);
                    ui.add_space(4.0);
                    Self::paint_vertical_separator(ui, 20.0);
                    ui.add_space(4.0);

                    // 2. Pozo de tiempo.
                    time_well(ui, &timecode, "HH:MM:SS.mmm");
                    ui.add_space(4.0);
                    Self::paint_vertical_separator(ui, 20.0);
                    ui.add_space(4.0);

                    // 3. Tempo.
                    Frame::new()
                        .fill(theme::palette::N0)
                        .stroke(Stroke::new(1.0, theme::palette::N5))
                        .corner_radius(CornerRadius::same(theme::radius::CONTROL))
                        .inner_margin(egui::Margin::symmetric(6, 1))
                        .show(ui, |ui| {
                            ui.style_mut().visuals.widgets.inactive = chrome_widget_visuals(
                                Color32::TRANSPARENT,
                                theme::palette::N8,
                                Color32::TRANSPARENT,
                            );
                            ui.style_mut().visuals.widgets.hovered = chrome_widget_visuals(
                                theme::palette::N4,
                                theme::palette::N9,
                                Color32::TRANSPARENT,
                            );
                            ui.style_mut().visuals.widgets.active = chrome_widget_visuals(
                                theme::palette::A700,
                                theme::palette::A200,
                                theme::palette::A400,
                            );
                            ui.spacing_mut().item_spacing.x = 3.0;
                            ui.label(
                                RichText::new("BPM")
                                    .font(theme::font_data(9.0))
                                    .color(theme::palette::N7),
                            );
                            ui.add(
                                egui::DragValue::new(&mut bpm)
                                    .speed(0.1)
                                    .range(20.0..=300.0)
                                    .fixed_decimals(1),
                            );
                        });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("{time_sig_num}/{time_sig_den}"))
                            .font(theme::font_data(11.0))
                            .color(theme::palette::N7),
                    );
                    ui.add_space(4.0);
                    Self::paint_vertical_separator(ui, 20.0);
                    ui.add_space(4.0);

                    // 4. Herramientas.
                    if chrome_toggle(ui, &self.icons.snap, snap, "Snap al grid").clicked() {
                        snap = !snap;
                    }
                    ui.add_space(2.0);
                    zoom_slider_sized(
                        ui,
                        &mut zoom,
                        2.0,
                        2000.0,
                        120.0,
                        &self.icons.zoom_out,
                        &self.icons.zoom_in,
                    );
                    ui.label(
                        RichText::new(format!("{zoom:.0} px/s"))
                            .font(theme::font_data(10.0))
                            .color(theme::palette::N7),
                    );
                    ui.add_space(4.0);
                    Self::paint_vertical_separator(ui, 20.0);
                    ui.add_space(4.0);

                    // 5. Transporte: botones contiguos de 30 px.
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let play_icon = if playing {
                            &self.icons.pause
                        } else {
                            &self.icons.play
                        };
                        if chrome_transport_button(
                            ui,
                            play_icon,
                            playing,
                            theme::palette::A500,
                            theme::palette::N0,
                            "Reproducir / pausar (Espacio)",
                            false,
                        )
                        .clicked()
                        {
                            transport_action = Some(TransportAction::PlayPause);
                        }
                        if chrome_transport_button(
                            ui,
                            &self.icons.stop,
                            false,
                            theme::palette::A500,
                            theme::palette::N0,
                            "Detener y volver al inicio",
                            false,
                        )
                        .clicked()
                        {
                            transport_action = Some(TransportAction::Stop);
                        }
                        if chrome_transport_button(
                            ui,
                            &self.icons.skip_start,
                            false,
                            theme::palette::A500,
                            theme::palette::N0,
                            "Ir al inicio",
                            false,
                        )
                        .clicked()
                        {
                            transport_action = Some(TransportAction::Home);
                        }
                        let record_active = self.recording || self.midi_recording;
                        if chrome_transport_button(
                            ui,
                            &self.icons.record,
                            record_active,
                            theme::palette::REC,
                            theme::palette::N9,
                            if record_active {
                                "Detener grabación"
                            } else {
                                "Grabar en la pista armada o seleccionada"
                            },
                            self.recording,
                        )
                        .clicked()
                        {
                            transport_action = Some(TransportAction::ToggleRecord);
                        }
                    });

                    // 6. Salida: medidor master al extremo derecho.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(8.0);
                        master_volume(ui, &mut master_db, peaks, &self.icons.volume);
                        Self::paint_vertical_separator(ui, 20.0);
                    });
                });
            });

        if bpm != self.history.project().tempo.bpm {
            let _ = self.history.edit("Cambiar tempo", |project| {
                project.tempo.bpm = bpm;
                Ok(())
            });
        }
        if snap != self.timeline.snap_enabled {
            self.timeline.snap_enabled = snap;
        }
        if zoom != self.timeline.pixels_per_second {
            self.timeline.pixels_per_second = zoom;
            self.settings.timeline_zoom = zoom;
        }
        if (master_db - self.history.project().master_gain_db).abs() > 0.001 {
            let value = master_db.clamp(-60.0, 6.0);
            if self
                .history
                .edit("Ajustar volumen master", |project| {
                    project.master_gain_db = value;
                    Ok(())
                })
                .is_ok()
                && let Some(handle) = &self.handle
            {
                handle.set_master_gain_db(value);
            }
        }
        if let Some(action) = transport_action {
            match action {
                TransportAction::PlayPause => self.toggle_play(),
                TransportAction::Stop => self.stop(),
                TransportAction::Home => {
                    if let Some(handle) = &self.handle {
                        handle.seek_samples(0);
                    }
                    self.timeline.scroll_seconds = 0.0;
                }
                TransportAction::ToggleRecord => self.toggle_record(),
            }
        }
    }

    fn paint_vertical_separator(ui: &mut egui::Ui, height: f32) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(1.0, height), Sense::hover());
        let border = theme::palette::COMMAND_BAR_BORDER;
        ui.painter().rect_filled(
            rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(border.r(), border.g(), border.b(), 153),
        );
    }

    fn add_track(&mut self, kind: TrackKind, after_selected: bool) {
        let selected = if after_selected {
            self.timeline.selected_track
        } else {
            None
        };
        let mut created = None;
        let result = self.history.edit(
            format!("Añadir pista de {}", kind.label().to_lowercase()),
            |project| {
                let id = project.add_track(kind, kind.label());
                if let Some(selected) = selected
                    && let Some(index) = project.track_index(selected)
                {
                    project.move_track(id, index + 1)?;
                }
                created = Some(id);
                Ok(())
            },
        );
        match result {
            Ok(()) => {
                self.timeline.selected_track = created;
                self.rebuild_snapshot();
                self.set_status(format!("Pista de {} añadida", kind.label().to_lowercase()));
            }
            Err(error) => self.set_status(format!("No se pudo añadir la pista: {error}")),
        }
    }

    fn begin_rename_track(&mut self, track: TrackId) {
        let Some(name) = self
            .history
            .project()
            .track(track)
            .map(|track| track.name.clone())
        else {
            return;
        };
        self.timeline.selected_track = Some(track);
        self.rename_track = Some((track, name));
        self.rename_track_needs_focus = true;
    }

    fn duplicate_track(&mut self, track: TrackId) {
        let Some(source) = self.history.project().track(track) else {
            return;
        };
        let had_plugins = !source.effects.is_empty() || source.instrument.is_some();
        let mut created = None;
        let result = self.history.edit("Duplicar pista", |project| {
            created = Some(duplicate_track_in_project(project, track)?);
            Ok(())
        });
        match result {
            Ok(()) => {
                if let Some(created) = created {
                    self.timeline.selected_track = Some(created);
                }
                if had_plugins {
                    self.restart_audio_preserving_transport();
                } else {
                    self.rebuild_snapshot();
                }
                self.set_status("Pista duplicada");
            }
            Err(error) => self.set_status(format!("No se pudo duplicar la pista: {error}")),
        }
    }

    fn request_delete_track(&mut self, track: TrackId) {
        let Some(track_ref) = self.history.project().track(track) else {
            return;
        };
        let has_clips = !track_ref.clips.is_empty() || !track_ref.midi_clips.is_empty();
        if has_clips {
            self.confirm_delete_track = Some(track);
        } else {
            self.delete_track_now(track);
        }
    }

    fn delete_track_now(&mut self, track: TrackId) {
        let Some(track_ref) = self.history.project().track(track) else {
            return;
        };
        let had_plugins = !track_ref.effects.is_empty() || track_ref.instrument.is_some();
        let result = self.history.edit("Eliminar pista", |project| {
            remove_track_in_project(project, track)
        });
        match result {
            Ok(()) => {
                if self.timeline.selected_track == Some(track) {
                    self.timeline.selected_track = None;
                }
                if self
                    .timeline
                    .selected_clip
                    .is_some_and(|(selected, _)| selected == track)
                {
                    self.timeline.selected_clip = None;
                }
                if self
                    .timeline
                    .selected_midi
                    .is_some_and(|(selected, _)| selected == track)
                {
                    self.timeline.selected_midi = None;
                }
                self.confirm_delete_track = None;
                if had_plugins {
                    self.restart_audio_preserving_transport();
                } else {
                    self.rebuild_snapshot();
                }
                self.set_status("Pista eliminada");
            }
            Err(error) => self.set_status(format!("No se pudo eliminar la pista: {error}")),
        }
    }

    fn move_track(&mut self, track: TrackId, delta: i32) {
        let result = self.history.edit("Mover pista", |project| {
            move_track_in_project(project, track, delta)
        });
        match result {
            Ok(()) => self.rebuild_snapshot(),
            Err(error) => self.set_status(format!("No se pudo mover la pista: {error}")),
        }
    }

    fn set_track_color(&mut self, track: TrackId, color: [u8; 3]) {
        let _ = self.history.edit("Color de pista", |project| {
            if let Some(track) = project.track_mut(track) {
                track.color = color;
            }
            Ok(())
        });
    }

    fn handle_menu_action(&mut self, ctx: &egui::Context, action: MenuAction) {
        self.record_command_recent(action);
        match action {
            MenuAction::New => {
                if self.history.is_dirty() {
                    self.confirm_new = true;
                } else {
                    self.new_project();
                }
            }
            MenuAction::Open => self.open_project_dialog(),
            MenuAction::Save => self.save_project(false),
            MenuAction::SaveAs => self.save_project(true),
            MenuAction::RecoverAutosave => self.recover_autosave(),
            MenuAction::ImportAudio => self.import_audio_dialog(),
            MenuAction::ImportVideo => self.import_video_dialog(),
            MenuAction::ExportAudio => self.open_export_dialog(),
            MenuAction::ExportVideo => self.export_video_dialog(),
            MenuAction::Undo => self.undo(),
            MenuAction::Redo => self.redo(),
            MenuAction::SplitAtPlayhead => self.split_selected_at_playhead(),
            MenuAction::DeleteClip => self.delete_selected_clip(),
            MenuAction::SampleEditor => self.open_sample_editor(),
            MenuAction::AddTrack(kind) => self.add_track(kind, false),
            MenuAction::AddMidiClip => self.add_midi_clip_at_playhead(),
            MenuAction::ZoomFit => self.zoom_fit(),
            MenuAction::ToggleComputerKeyboard => {
                self.set_computer_keyboard_enabled(!self.computer_keyboard.enabled());
            }
            MenuAction::ShowKeyboardTab => {
                self.settings.bottom_dock_tab = BottomDockTab::Keyboard;
                self.settings.save();
                self.set_status("Piano en pantalla: pestaña Teclado");
            }
            MenuAction::SetVideoPanel(position) => {
                self.monitor.position = position;
                self.settings.video_panel = position;
                self.settings.save();
            }
            MenuAction::Settings => self.show_settings = true,
            MenuAction::Catalog => self.show_catalog_window = true,
            MenuAction::WindowsBridge => {
                self.show_windows_bridge = true;
                self.refresh_windows_bridge();
            }
            MenuAction::SetupCheck => self.open_setup_check(),
            MenuAction::About => self.show_about = true,
            MenuAction::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    fn show_bottom_dock(&mut self, ui: &mut egui::Ui) {
        let timecode = format_timecode(self.playhead_samples(), self.history.project().sample_rate);
        let playing = self.is_playing();
        // Keep one full timeline track (with its fader) visible no matter how
        // tall the saved dock is or how small the window gets. This is a layout
        // rule for the whole dock, not a demo-only tweak.
        let max_dock = bottom_dock_max_height(ui.available_height());
        let requested = self
            .settings
            .video_panel_size
            .clamp(MIN_BOTTOM_DOCK_HEIGHT, 900.0);
        let size = requested.min(max_dock);
        let response = egui::Panel::bottom("bottom_dock")
            .resizable(true)
            .default_size(size)
            .min_size(MIN_BOTTOM_DOCK_HEIGHT)
            .max_size(max_dock)
            .frame(Frame::NONE.fill(theme::BG_DARKEST))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut tabs: Vec<(BottomDockTab, &str)> =
                        vec![(BottomDockTab::Video, "Video")];
                    if self.piano_roll.is_open()
                        && self.settings.piano_roll_mode == PianoRollMode::Dock
                    {
                        tabs.push((BottomDockTab::PianoRoll, "Piano roll"));
                    }
                    tabs.push((BottomDockTab::Keyboard, "Teclado"));
                    let names: Vec<&str> = tabs.iter().map(|(_, name)| *name).collect();
                    let active = tabs
                        .iter()
                        .position(|(tab, _)| *tab == self.settings.bottom_dock_tab)
                        .unwrap_or(0);
                    let width = names.len() as f32 * 92.0 + 6.0;
                    if let Some(index) =
                        segmented_tabs(ui, "bottom_dock_tabs", &names, active, Some(width))
                    {
                        let tab = tabs[index].0;
                        self.settings.bottom_dock_tab = tab;
                        self.settings.save();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.settings.bottom_dock_tab != BottomDockTab::Keyboard
                            && ui
                                .button("Flotar")
                                .on_hover_text("Abrir el piano roll en una ventana flotante")
                                .clicked()
                        {
                            self.settings.piano_roll_mode = PianoRollMode::Floating;
                            self.settings.save();
                        }
                        ui.label(
                            RichText::new("Dock inferior")
                                .small()
                                .color(theme::TEXT_DIM),
                        );
                    });
                });
                ui.separator();
                if self.settings.bottom_dock_tab == BottomDockTab::PianoRoll
                    && self.piano_roll.is_open()
                    && self.settings.piano_roll_mode == PianoRollMode::Dock
                {
                    self.sync_piano_roll_playhead();
                    self.piano_roll.show_docked(ui);
                } else if self.settings.bottom_dock_tab == BottomDockTab::Keyboard {
                    self.show_keyboard_tab(ui);
                } else {
                    self.release_screen_keyboard_note();
                    self.monitor
                        .show(ui, self.video_texture.as_ref(), &timecode, playing);
                }
            });
        let new_size = response.response.rect.height();
        let top = response.response.rect.top();
        let (pressed, released, pointer_pos) = ui.input(|input| {
            (
                input.pointer.any_pressed(),
                input.pointer.any_released(),
                input.pointer.interact_pos(),
            )
        });
        // Persist the dock height only when a drag on the top edge ends, so
        // content-driven growth can never make it into the settings.
        if pressed
            && !self.dock_resize_dragging
            && pointer_pos.is_some_and(|pos| (pos.y - top).abs() <= 10.0)
        {
            self.dock_resize_dragging = true;
        }
        if self.dock_resize_dragging && released {
            if (new_size - self.settings.video_panel_size).abs() > 1.0 {
                self.settings.video_panel_size = new_size;
                self.settings.save();
            }
            self.dock_resize_dragging = false;
        }
    }

    /// Piano en pantalla (pestaña «Teclado» del dock inferior).
    fn show_keyboard_tab(&mut self, ui: &mut egui::Ui) {
        let target = self.computer_keyboard_target();
        let target_info = target
            .and_then(|id| self.history.project().track(id))
            .map(|track| (track.name.clone(), track.instrument.is_some(), track.muted));
        let mut enabled = self.computer_keyboard.enabled();
        let mut octave_delta = 0i8;
        ui.horizontal(|ui| {
            ui.checkbox(&mut enabled, "Teclado MIDI activo")
                .on_hover_text("También en Ver → Teclado MIDI de computadora");
            if ui
                .small_button("−")
                .on_hover_text("Bajar octava ([)")
                .clicked()
            {
                octave_delta = -1;
            }
            ui.label(format!("Octava {}", self.computer_keyboard.octave()));
            if ui
                .small_button("+")
                .on_hover_text("Subir octava (])")
                .clicked()
            {
                octave_delta = 1;
            }
            ui.separator();
            match &target_info {
                Some((name, true, false)) => {
                    ui.label(RichText::new(format!("Pista: {name}")).small());
                }
                Some((name, false, _)) => {
                    ui.colored_label(
                        theme::ACCENT_WARM,
                        RichText::new(format!("«{name}» no tiene instrumento")).small(),
                    );
                }
                Some((name, _, true)) => {
                    ui.colored_label(
                        theme::ACCENT_WARM,
                        RichText::new(format!("«{name}» está silenciada")).small(),
                    );
                }
                None => {
                    ui.colored_label(
                        theme::ACCENT_WARM,
                        RichText::new(
                            "Sin pista de instrumento: agregá o seleccioná una para sonar",
                        )
                        .small(),
                    );
                }
            }
        });
        if enabled != self.computer_keyboard.enabled() {
            self.set_computer_keyboard_enabled(enabled);
        }
        if octave_delta != 0 {
            self.shift_computer_keyboard_octave(octave_delta);
        }
        ui.label(
            RichText::new(format!(
                "Teclas: {}  ·  octava con [ ]  ·  click en el piano para tocar",
                crate::screen_keyboard::shortcut_hint()
            ))
            .small()
            .color(theme::TEXT_DIM),
        );
        let held: Vec<u8> = self.computer_keyboard.held_notes().collect();
        let commands = self
            .screen_keyboard
            .show(ui, self.computer_keyboard.octave(), &held);
        self.send_screen_keyboard_commands(commands);
    }

    fn show_video_panel(&mut self, ui: &mut egui::Ui) {
        if self.settings.piano_roll_mode == PianoRollMode::Dock
            || self.settings.bottom_dock_tab == BottomDockTab::Keyboard
        {
            self.show_bottom_dock(ui);
            if self.settings.piano_roll_mode == PianoRollMode::Dock {
                return;
            }
        }
        let position = self.monitor.position;
        if position == VideoPanelPosition::Hidden {
            return;
        }
        let timecode = format_timecode(self.playhead_samples(), self.history.project().sample_rate);
        let playing = self.is_playing();
        let size = self.settings.video_panel_size.clamp(120.0, 900.0);
        let panel = match position {
            VideoPanelPosition::Bottom => egui::Panel::bottom("video_monitor")
                .resizable(true)
                .default_size(size)
                .min_size(120.0),
            VideoPanelPosition::Top => egui::Panel::top("video_monitor")
                .resizable(true)
                .default_size(size)
                .min_size(120.0),
            VideoPanelPosition::Right => egui::Panel::right("video_monitor")
                .resizable(true)
                .default_size(size)
                .min_size(160.0),
            VideoPanelPosition::Left => egui::Panel::left("video_monitor")
                .resizable(true)
                .default_size(size)
                .min_size(160.0),
            VideoPanelPosition::Hidden => return,
        };
        let response = panel
            .frame(Frame::NONE.fill(Color32::BLACK))
            .show(ui, |ui| {
                self.monitor
                    .show(ui, self.video_texture.as_ref(), &timecode, playing);
            });
        let new_size = match position {
            VideoPanelPosition::Bottom | VideoPanelPosition::Top => response.response.rect.height(),
            VideoPanelPosition::Right | VideoPanelPosition::Left => response.response.rect.width(),
            VideoPanelPosition::Hidden => size,
        };
        let dragging_separator = ui.input(|input| {
            input.pointer.primary_down()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pointer| match position {
                        VideoPanelPosition::Bottom => {
                            (pointer.y - response.response.rect.top()).abs() <= 10.0
                        }
                        VideoPanelPosition::Top => {
                            (pointer.y - response.response.rect.bottom()).abs() <= 10.0
                        }
                        VideoPanelPosition::Right => {
                            (pointer.x - response.response.rect.left()).abs() <= 10.0
                        }
                        VideoPanelPosition::Left => {
                            (pointer.x - response.response.rect.right()).abs() <= 10.0
                        }
                        VideoPanelPosition::Hidden => false,
                    })
        });
        if dragging_separator && (new_size - self.settings.video_panel_size).abs() > 1.0 {
            self.settings.video_panel_size = new_size;
        }
    }

    fn show_inspector(&mut self, ui: &mut egui::Ui) {
        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(200.0)
            .min_size(160.0)
            .frame(
                Frame::NONE
                    .fill(theme::palette::N2)
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(ui, |ui| {
                // egui derives a resizable panel's persisted width from its
                // content rect. Pin the content to the available width so the
                // tab that is open can never push the panel wider (§7.7).
                inspector_content(ui);
                let labels = [
                    InspectorTab::Inspector,
                    InspectorTab::Mixer,
                    InspectorTab::Plugins,
                ];
                let names: Vec<&str> = labels.iter().map(|tab| tab.label()).collect();
                let active = labels
                    .iter()
                    .position(|tab| *tab == self.inspector_tab)
                    .unwrap_or(0);
                if let Some(index) = segmented_tabs(ui, "inspector_tabs", &names, active, None) {
                    self.inspector_tab = labels[index];
                }
                ui.add_space(6.0);
                match self.inspector_tab {
                    InspectorTab::Inspector => self.show_inspector_tab(ui),
                    InspectorTab::Mixer => self.show_mixer_tab(ui),
                    InspectorTab::Plugins => self.show_plugins_tab(ui),
                }
            });
    }

    fn show_inspector_tab(&mut self, ui: &mut egui::Ui) {
        let mut open_piano = false;
        let mut delete_midi = false;
        let mut render_vsti = None;
        let mut add_audio_track = false;
        let sample_rate = self.history.project().sample_rate;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if let Some(track_id) = self.timeline.selected_track {
                    let Some(original) = self.history.project().track(track_id).cloned() else {
                        return;
                    };
                    let mut track = original.clone();
                    ui_kit::section_header(ui, "Pista");
                    inspector_row(ui, "Nombre", |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut track.name)
                                .desired_width(ui.available_width()),
                        );
                    });
                    inspector_row(ui, "Ganancia", |ui| {
                        panel_slider(ui, &mut track.gain_db, -60.0..=12.0, " dB", 1, 0.0);
                    });
                    inspector_row(ui, "Pan", |ui| {
                        panel_slider(ui, &mut track.pan, -1.0..=1.0, "", 2, 0.0);
                    });
                    field_caption(ui, "Estado");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if icon_button_framed(
                            ui,
                            &self.icons.mute,
                            15.0,
                            theme::palette::N7,
                            "Mute",
                            track.muted,
                            theme::palette::MUTE,
                        )
                        .clicked()
                        {
                            track.muted = !track.muted;
                        }
                        if icon_button_framed(
                            ui,
                            &self.icons.solo,
                            15.0,
                            theme::palette::N7,
                            "Solo",
                            track.solo,
                            theme::palette::SOLO,
                        )
                        .clicked()
                        {
                            track.solo = !track.solo;
                        }
                        if icon_button_framed(
                            ui,
                            &self.icons.arm,
                            15.0,
                            theme::palette::N7,
                            "Armar para grabar",
                            track.armed,
                            theme::palette::REC,
                        )
                        .clicked()
                        {
                            track.armed = !track.armed;
                        }
                    });
                    inspector_row(ui, "Entrada", |ui| {
                        field_scope(ui);
                        let width = ui.available_width();
                        let selected = elide_text(
                            ui,
                            &input_label(&track.input),
                            theme::font_ui_medium(14.0),
                            (width - 34.0).max(8.0),
                        );
                        egui::ComboBox::from_id_salt("input_source")
                            .selected_text(selected)
                            .width(width)
                            .show_ui(ui, |ui| {
                                for option in [
                                    InputSource::None,
                                    InputSource::Mono(0),
                                    InputSource::Mono(1),
                                    InputSource::Stereo(0, 1),
                                ] {
                                    ui.selectable_value(
                                        &mut track.input,
                                        option,
                                        input_label(&option),
                                    );
                                }
                            });
                    });

                    if track.kind == TrackKind::Instrument {
                        ui.add_space(8.0);
                        ui_kit::section_header(ui, "Instrumento");
                        if let Some(instrument) = &track.instrument {
                            if panel_button(ui, ui_kit::ButtonKind::Secondary, &instrument.name)
                                .clicked()
                            {
                                self.effect_editor = Some(EffectEditorState {
                                    target: EffectTarget::Instrument(track.id),
                                    slot_id: instrument.id,
                                });
                            }
                            ui.horizontal_wrapped(|ui| {
                                if icon_text_button(ui, &self.icons.waveform_edit, "Editor", true)
                                    .on_hover_text("Abrir el editor nativo del VSTi")
                                    .clicked()
                                {
                                    self.open_native_editor(instrument.id);
                                }
                                if icon_button(
                                    ui,
                                    &self.icons.close,
                                    10.0,
                                    theme::palette::N7,
                                    "Quitar instrumento",
                                )
                                .clicked()
                                {
                                    let track_id = track.id;
                                    let _ = self.history.edit("Quitar instrumento", |project| {
                                        if let Some(track) = project.track_mut(track_id) {
                                            track.instrument = None;
                                        }
                                        Ok(())
                                    });
                                    self.restart_audio_preserving_transport();
                                }
                            });
                        } else if panel_icon_text_button(ui, &self.icons.plus, "Agregar VSTi", true)
                            .clicked()
                        {
                            self.open_plugin_picker(PluginPickerTarget::Instrument(track.id));
                        }
                        if panel_icon_text_button(ui, &self.icons.piano, "Abrir piano roll", true)
                            .on_hover_text(
                                "Abre el clip MIDI de esta pista; si no hay clip, crea uno",
                            )
                            .clicked()
                        {
                            self.open_piano_roll_for_track(track.id);
                        }
                    }

                    ui.add_space(8.0);
                    ui_kit::section_header(ui, "Insertos");
                    self.show_effect_rows(
                        ui,
                        EffectTarget::Track(track.id),
                        track.effects.clone(),
                        "+ Añadir efecto",
                    );
                    self.track_output_selector(ui, track.id, track.output);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "{} clips · {} efectos",
                            track.clips.len(),
                            track.effects.len()
                        ))
                        .font(theme::font_data(10.5))
                        .color(theme::palette::N7),
                    );
                    if track != original {
                        let _ = self.history.edit("Editar pista", |project| {
                            if let Some(slot) = project.track_mut(track_id) {
                                slot.name = track.name;
                                slot.gain_db = track.gain_db;
                                slot.pan = track.pan;
                                slot.muted = track.muted;
                                slot.solo = track.solo;
                                slot.armed = track.armed;
                                slot.input = track.input;
                            }
                            Ok(())
                        });
                        self.rebuild_snapshot();
                    }
                } else if empty_state(
                    ui,
                    Some(&self.icons.gain),
                    "Sin selección",
                    "Seleccioná una pista o un clip en la timeline para editarlo.",
                    Some("Agregar pista"),
                ) {
                    add_audio_track = true;
                }

                ui.add_space(12.0);
                ui_kit::section_header(ui, "Automatización");
                let lanes = self.history.project().automation.clone();
                if lanes.is_empty() {
                    ui.label(
                        RichText::new("Sin lanes. Usá el botón A en un parámetro.")
                            .font(theme::font_ui(11.0))
                            .color(theme::palette::N7),
                    );
                } else {
                    let mut open_lane = None;
                    let mut delete_lane = None;
                    for lane in &lanes {
                        ui.horizontal_wrapped(|ui| {
                            let reserved = 27.0 + ui.spacing().item_spacing.x * 2.0;
                            let name = elide_text(
                                ui,
                                &lane.name,
                                theme::font_ui_medium(14.0),
                                (ui.available_width() - reserved).max(24.0),
                            );
                            if ui_kit::button(ui, ui_kit::ButtonKind::Ghost, name)
                                .on_hover_text(&lane.name)
                                .clicked()
                            {
                                open_lane = Some(lane.id);
                            }
                            ui.label(
                                RichText::new(format!("{} puntos", lane.points.len()))
                                    .font(theme::font_data(10.0))
                                    .color(theme::palette::N7),
                            );
                            if icon_button(
                                ui,
                                &self.icons.close,
                                10.0,
                                theme::palette::N7,
                                "Eliminar automatización",
                            )
                            .clicked()
                            {
                                delete_lane = Some(lane.id);
                            }
                        });
                    }
                    if let Some(id) = open_lane {
                        self.automation_editor_lane = Some(id);
                    }
                    if let Some(id) = delete_lane {
                        let _ = self.history.edit("Eliminar automatización", |project| {
                            project.automation.retain(|lane| lane.id != id);
                            Ok(())
                        });
                        self.automation_store
                            .store(Arc::new(self.history.project().automation.clone()));
                        if self.automation_editor_lane == Some(id) {
                            self.automation_editor_lane = None;
                        }
                    }
                }

                ui.add_space(12.0);
                if let Some((track_id, clip_id)) = self.timeline.selected_clip {
                    let Some(original) = self.history.project().clip(track_id, clip_id).cloned()
                    else {
                        return;
                    };
                    let mut clip = original.clone();
                    let sample_rate = self.history.project().sample_rate;
                    ui_kit::section_header(ui, "Clip");
                    inspector_row(ui, "Nombre", |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut clip.name)
                                .desired_width(ui.available_width()),
                        );
                    });
                    inspector_row(ui, "Inicio", |ui| {
                        ui.label(
                            RichText::new(format_timecode(clip.start, sample_rate))
                                .font(theme::font_data(11.5))
                                .color(theme::palette::N8),
                        );
                    });
                    inspector_row(ui, "Duración", |ui| {
                        ui.label(
                            RichText::new(format_timecode(clip.duration, sample_rate))
                                .font(theme::font_data(11.5))
                                .color(theme::palette::N8),
                        );
                    });
                    inspector_row(ui, "Fade in", |ui| {
                        mono_scope(ui, |ui| {
                            let mut fade_in = samples_to_seconds(clip.fade_in, sample_rate);
                            if ui
                                .add_sized(
                                    [ui.available_width(), 22.0],
                                    egui::DragValue::new(&mut fade_in)
                                        .speed(0.01)
                                        .range(0.0..=60.0)
                                        .suffix(" s"),
                                )
                                .changed()
                            {
                                clip.fade_in = seconds_to_samples(fade_in, sample_rate)
                                    .clamp(0, clip.duration);
                            }
                        });
                    });
                    inspector_row(ui, "Fade out", |ui| {
                        mono_scope(ui, |ui| {
                            let mut fade_out = samples_to_seconds(clip.fade_out, sample_rate);
                            if ui
                                .add_sized(
                                    [ui.available_width(), 22.0],
                                    egui::DragValue::new(&mut fade_out)
                                        .speed(0.01)
                                        .range(0.0..=60.0)
                                        .suffix(" s"),
                                )
                                .changed()
                            {
                                clip.fade_out = seconds_to_samples(fade_out, sample_rate)
                                    .clamp(0, clip.duration);
                            }
                        });
                    });
                    inspector_row(ui, "Ganancia", |ui| {
                        panel_slider(ui, &mut clip.gain_db, -60.0..=24.0, " dB", 1, 0.0);
                    });
                    ui.horizontal_wrapped(|ui| {
                        if panel_icon_text_button(
                            ui,
                            &self.icons.scissors,
                            "Dividir en playhead",
                            true,
                        )
                        .clicked()
                        {
                            self.split_selected_at_playhead();
                        }
                        if panel_button(ui, ui_kit::ButtonKind::Danger, "Eliminar").clicked() {
                            self.delete_selected_clip();
                        }
                    });
                    if clip != original {
                        let _ = self.history.edit("Editar clip", |project| {
                            if let Some(slot) = project.clip_mut(track_id, clip_id) {
                                slot.name = clip.name;
                                slot.fade_in = clip.fade_in;
                                slot.fade_out = clip.fade_out;
                                slot.gain_db = clip.gain_db;
                            }
                            Ok(())
                        });
                        self.rebuild_snapshot();
                    }
                }

                if let Some((track_id, clip_id)) = self.timeline.selected_midi
                    && let Some(clip) = self.history.project().midi_clip(track_id, clip_id).cloned()
                {
                    ui.add_space(12.0);
                    ui_kit::section_header(ui, "Clip MIDI");
                    inspector_row(ui, "Nombre", |ui| {
                        let name =
                            elide_text(ui, &clip.name, theme::font_ui(12.0), ui.available_width());
                        ui.label(
                            RichText::new(name)
                                .font(theme::font_ui(12.0))
                                .color(theme::palette::N8),
                        )
                        .on_hover_text(&clip.name);
                    });
                    inspector_row(ui, "Inicio", |ui| {
                        ui.label(
                            RichText::new(format_timecode(clip.start, sample_rate))
                                .font(theme::font_data(11.5))
                                .color(theme::palette::N8),
                        );
                    });
                    inspector_row(ui, "Duración", |ui| {
                        ui.label(
                            RichText::new(format_timecode(clip.duration, sample_rate))
                                .font(theme::font_data(11.5))
                                .color(theme::palette::N8),
                        );
                    });
                    inspector_row(ui, "Notas", |ui| {
                        ui.label(
                            RichText::new(format!("{}", clip.notes.len()))
                                .font(theme::font_data(11.5))
                                .color(theme::palette::N8),
                        );
                    });
                    ui.horizontal_wrapped(|ui| {
                        if panel_icon_text_button(ui, &self.icons.piano, "Abrir piano roll", true)
                            .clicked()
                        {
                            open_piano = true;
                        }
                        if panel_button(ui, ui_kit::ButtonKind::Danger, "Eliminar clip MIDI")
                            .clicked()
                        {
                            delete_midi = true;
                        }
                    });
                    inspector_row(ui, "Program change", |ui| {
                        let _ = toggle_switch(ui, &mut self.vsti_send_program);
                    });
                    inspector_row(ui, "Programa", |ui| {
                        mono_scope(ui, |ui| {
                            ui.add_sized(
                                [ui.available_width(), 22.0],
                                egui::DragValue::new(&mut self.vsti_program)
                                    .speed(1.0)
                                    .range(0..=127)
                                    .prefix("#"),
                            );
                        });
                    });
                    let plugin = self.selected_or_default_vst2();
                    let enabled = plugin.is_some() && !self.vsti_render_in_flight;
                    let clicked = ui
                        .add_enabled_ui(enabled, |ui| {
                            panel_button(
                                ui,
                                ui_kit::ButtonKind::Secondary,
                                "Renderizar VSTi a audio",
                            )
                        })
                        .inner
                        .clicked();
                    if clicked && let Some(plugin) = plugin.clone() {
                        render_vsti = Some(plugin);
                    }
                    if let Some(plugin) = &plugin {
                        ui.label(
                            RichText::new(format!("VSTi: {} (VST2)", plugin.name))
                                .font(theme::font_data(10.0))
                                .color(theme::palette::N7),
                        );
                    } else {
                        ui.label(
                            RichText::new("Seleccioná un VST2 en Plugins o instalá ZynAddSubFX")
                                .font(theme::font_ui(11.0))
                                .color(theme::palette::N7),
                        );
                    }
                }
            });
        if add_audio_track {
            self.add_track(TrackKind::Audio, false);
        }
        if open_piano {
            self.open_piano_roll();
        }
        if delete_midi && let Some((track_id, clip_id)) = self.timeline.selected_midi {
            let _ = self.history.edit("Eliminar MIDI", |project| {
                project.remove_midi_clip(track_id, clip_id)?;
                Ok(())
            });
            self.timeline.selected_midi = None;
            self.set_status("Clip MIDI eliminado");
        }
        if let Some(plugin) = render_vsti {
            self.render_selected_midi_to_audio(plugin);
        }
    }

    fn show_mixer_tab(&mut self, ui: &mut egui::Ui) {
        let tracks: Vec<_> = self
            .history
            .project()
            .tracks
            .iter()
            .filter(|track| track.kind != TrackKind::Video)
            .cloned()
            .collect();
        let selected = self.timeline.selected_track;
        let mut add_audio_track = false;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                if tracks.is_empty()
                    && empty_state(
                        ui,
                        Some(&self.icons.volume),
                        "Sin pistas",
                        "Agregá una pista de audio para empezar a mezclar.",
                        Some("Agregar pista"),
                    )
                {
                    add_audio_track = true;
                }

                for original in tracks {
                    let mut track = original.clone();
                    let is_selected = selected == Some(track.id);
                    let peak = self.track_peak(track.id);
                    Frame::new()
                        .fill(theme::palette::N2)
                        .stroke(Stroke::new(1.0, theme::palette::N5))
                        .corner_radius(CornerRadius::same(theme::radius::PANEL))
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let name_max = (ui.available_width() - 70.0).max(24.0);
                                let name = elide_text(
                                    ui,
                                    &track.name,
                                    theme::font_ui_semibold(12.0),
                                    name_max,
                                );
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.label(
                                        RichText::new(name)
                                            .font(theme::font_ui_semibold(12.0))
                                            .color(theme::palette::N9),
                                    )
                                    .on_hover_text(&track.name);
                                    ui.label(
                                        RichText::new(track.kind.label())
                                            .font(theme::font_ui(10.0))
                                            .color(theme::palette::N7),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if icon_button_framed(
                                        ui,
                                        &self.icons.solo,
                                        15.0,
                                        theme::palette::N7,
                                        "Solo",
                                        track.solo,
                                        theme::palette::SOLO,
                                    )
                                    .clicked()
                                    {
                                        track.solo = !track.solo;
                                    }
                                    if icon_button_framed(
                                        ui,
                                        &self.icons.mute,
                                        15.0,
                                        theme::palette::N7,
                                        "Mute",
                                        track.muted,
                                        theme::palette::MUTE,
                                    )
                                    .clicked()
                                    {
                                        track.muted = !track.muted;
                                    }
                                });
                            });

                            // §7.10: 84px strip with a vertical meter and fader.
                            let mut gain = track.gain_db;
                            ui.add_space(4.0);
                            ui.vertical_centered(|ui| {
                                let strip = Frame::new()
                                    .fill(theme::palette::N1)
                                    .corner_radius(CornerRadius::same(theme::radius::CONTROL))
                                    .inner_margin(egui::Margin::symmetric(6, 6))
                                    .show(ui, |ui| {
                                        ui.set_min_width(72.0);
                                        ui.vertical_centered(|ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!("{gain:+.1} dB"))
                                                        .font(theme::font_data(11.0))
                                                        .color(if is_selected {
                                                            theme::palette::A500
                                                        } else {
                                                            theme::palette::N8
                                                        }),
                                                );
                                                if chrome_text_button(ui, "A")
                                                    .on_hover_text("Automatizar ganancia")
                                                    .clicked()
                                                {
                                                    self.create_automation_lane(
                                                        AutomationTarget::TrackGain {
                                                            track: track.id,
                                                        },
                                                        format!("{} · Volumen", track.name),
                                                        -60.0,
                                                        24.0,
                                                        0.0,
                                                        "dB",
                                                        gain,
                                                    );
                                                }
                                            });
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 2.0;
                                                vertical_meter(ui, peak, 84.0);
                                                vertical_fader(ui, &mut gain, -60.0..=12.0, 84.0);
                                            });
                                        });
                                    });
                                if is_selected {
                                    let rect = strip.response.rect;
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_max(
                                            rect.min,
                                            egui::pos2(rect.right(), rect.top() + 2.0),
                                        ),
                                        CornerRadius {
                                            nw: theme::radius::CONTROL,
                                            ne: theme::radius::CONTROL,
                                            sw: 0,
                                            se: 0,
                                        },
                                        theme::palette::A500,
                                    );
                                }
                            });
                            track.gain_db = gain;

                            if track.kind == TrackKind::Instrument {
                                field_caption(ui, "Instrumento");
                                if let Some(instrument) = &track.instrument {
                                    if panel_button(
                                        ui,
                                        ui_kit::ButtonKind::Secondary,
                                        &instrument.name,
                                    )
                                    .clicked()
                                    {
                                        self.effect_editor = Some(EffectEditorState {
                                            target: EffectTarget::Instrument(track.id),
                                            slot_id: instrument.id,
                                        });
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        if icon_text_button(
                                            ui,
                                            &self.icons.waveform_edit,
                                            "Editor",
                                            true,
                                        )
                                        .on_hover_text("Abrir el editor nativo del VSTi")
                                        .clicked()
                                        {
                                            self.open_native_editor(instrument.id);
                                        }
                                        if icon_button(
                                            ui,
                                            &self.icons.close,
                                            10.0,
                                            theme::palette::N7,
                                            "Quitar instrumento",
                                        )
                                        .clicked()
                                        {
                                            let track_id = track.id;
                                            let _ = self.history.edit(
                                                "Quitar instrumento",
                                                |project| {
                                                    if let Some(track) = project.track_mut(track_id)
                                                    {
                                                        track.instrument = None;
                                                    }
                                                    Ok(())
                                                },
                                            );
                                            self.restart_audio_preserving_transport();
                                        }
                                    });
                                } else if panel_icon_text_button(
                                    ui,
                                    &self.icons.plus,
                                    "Agregar VSTi",
                                    true,
                                )
                                .clicked()
                                {
                                    self.open_plugin_picker(PluginPickerTarget::Instrument(
                                        track.id,
                                    ));
                                }
                                if panel_icon_text_button(ui, &self.icons.piano, "Piano roll", true)
                                    .on_hover_text("Abre o crea el clip MIDI de esta pista")
                                    .clicked()
                                {
                                    self.open_piano_roll_for_track(track.id);
                                }
                            }

                            field_caption(ui, "Insertos");
                            self.show_effect_rows(
                                ui,
                                EffectTarget::Track(track.id),
                                track.effects.clone(),
                                "+ Añadir efecto",
                            );

                            self.track_output_selector(ui, track.id, track.output);

                            ui.horizontal(|ui| {
                                icon_label(ui, &self.icons.pan_center, 15.0, theme::palette::N7)
                                    .on_hover_text("Pan");
                                // Leave room for the automation button so the
                                // slider never pushes the panel wider.
                                let reserved = ui.spacing().item_spacing.x * 2.0 + 24.0;
                                let width = (ui.available_width() - reserved).max(24.0);
                                panel_slider_sized(
                                    ui,
                                    &mut track.pan,
                                    -1.0..=1.0,
                                    "",
                                    2,
                                    0.0,
                                    width,
                                );
                                if chrome_text_button(ui, "A")
                                    .on_hover_text("Automatizar pan")
                                    .clicked()
                                {
                                    self.create_automation_lane(
                                        AutomationTarget::TrackPan { track: track.id },
                                        format!("{} · Pan", track.name),
                                        -1.0,
                                        1.0,
                                        0.0,
                                        "",
                                        track.pan,
                                    );
                                }
                            });
                        });
                    let track_changed = track.gain_db != original.gain_db
                        || track.pan != original.pan
                        || track.muted != original.muted
                        || track.solo != original.solo;
                    if track_changed {
                        let id = track.id;
                        let gain = track.gain_db;
                        let pan = track.pan;
                        let muted = track.muted;
                        let solo = track.solo;
                        let _ = self.history.edit("Mezclar", |project| {
                            if let Some(slot) = project.track_mut(id) {
                                slot.gain_db = gain;
                                slot.pan = pan;
                                slot.muted = muted;
                                slot.solo = solo;
                            }
                            Ok(())
                        });
                        self.rebuild_snapshot();
                    }
                }

                ui.add_space(8.0);
                ui_kit::section_header(ui, "Master");
                let master_peaks = self
                    .handle
                    .as_ref()
                    .map(EngineHandle::master_peak)
                    .unwrap_or((0.0, 0.0));
                Self::paint_master_meter(ui, master_peaks);
                let mut master_gain = self.history.project().master_gain_db;
                let master_response = ui
                    .horizontal(|ui| {
                        icon_label(ui, &self.icons.gain, 15.0, theme::palette::N7)
                            .on_hover_text("Ganancia master");
                        panel_slider(ui, &mut master_gain, -60.0..=6.0, " dB", 1, 0.0)
                    })
                    .inner;
                if master_response.changed() {
                    let _ = self.history.edit("Ganancia master", |project| {
                        project.master_gain_db = master_gain;
                        Ok(())
                    });
                    if let Some(handle) = &self.handle {
                        handle.set_master_gain_db(master_gain);
                    }
                }
                self.show_effect_rows(
                    ui,
                    EffectTarget::Master,
                    self.history.project().master_effects.clone(),
                    "+ Añadir efecto al master",
                );
            });
        if add_audio_track {
            self.add_track(TrackKind::Audio, false);
        }
    }

    fn track_peak(&self, track_id: klyntone_core::TrackId) -> f32 {
        let Some(index) = self.filtered_track_index(track_id) else {
            return 0.0;
        };
        self.track_peaks
            .as_ref()
            .and_then(|meters| meters.get(index))
            .map(|peak| f32::from_bits(peak.load(std::sync::atomic::Ordering::Relaxed)))
            .unwrap_or(0.0)
    }

    fn filtered_track_index(&self, track_id: klyntone_core::TrackId) -> Option<usize> {
        self.history
            .project()
            .tracks
            .iter()
            .filter(|track| {
                matches!(
                    track.kind,
                    TrackKind::Audio | TrackKind::Instrument | TrackKind::Bus
                )
            })
            .position(|track| track.id == track_id)
    }

    fn effect_slot(&self, target: EffectTarget, slot_id: PluginSlotId) -> Option<EffectSlot> {
        match target {
            EffectTarget::Track(track_id) => {
                self.history.project().track(track_id).and_then(|track| {
                    track
                        .effects
                        .iter()
                        .find(|slot| slot.id == slot_id)
                        .cloned()
                })
            }
            EffectTarget::Instrument(track_id) => self
                .history
                .project()
                .track(track_id)
                .and_then(|track| track.instrument.clone())
                .filter(|slot| slot.id == slot_id),
            EffectTarget::Master => self
                .history
                .project()
                .master_effects
                .iter()
                .find(|slot| slot.id == slot_id)
                .cloned(),
        }
    }

    fn effect_slot_index(&self, target: EffectTarget, slot_id: PluginSlotId) -> Option<usize> {
        match target {
            EffectTarget::Track(track_id) => self
                .history
                .project()
                .track(track_id)
                .and_then(|track| track.effects.iter().position(|slot| slot.id == slot_id)),
            EffectTarget::Instrument(_) => None,
            EffectTarget::Master => self
                .history
                .project()
                .master_effects
                .iter()
                .position(|slot| slot.id == slot_id),
        }
    }

    fn open_plugin_picker(&mut self, target: PluginPickerTarget) {
        self.plugin_picker = Some(PluginPickerState {
            target,
            search: String::new(),
        });
    }

    fn add_builtin_effect(&mut self, target: PluginPickerTarget, id: &str) {
        let Some(info) = builtin_descriptor(id) else {
            self.set_status(format!("No se encontró el efecto integrado {id}"));
            return;
        };
        let mut params = BTreeMap::new();
        for param in info.params {
            params.insert(param.id, param.default);
        }
        let slot = EffectSlot {
            id: PluginSlotId::new(),
            name: info.name.to_string(),
            format: PluginFormat::Builtin,
            path: PathBuf::new(),
            bypassed: false,
            state_path: None,
            builtin: Some(id.to_string()),
            params,
        };
        self.add_effect_slot(target, slot);
    }

    fn add_external_effect(&mut self, target: PluginPickerTarget, plugin: &PluginInfo) {
        let slot = EffectSlot {
            id: PluginSlotId::new(),
            name: plugin.name.clone(),
            format: plugin.format,
            path: plugin.path.clone(),
            bypassed: false,
            state_path: None,
            builtin: None,
            params: BTreeMap::new(),
        };
        self.add_effect_slot(target, slot);
    }

    fn add_effect_slot(&mut self, target: PluginPickerTarget, slot: EffectSlot) {
        let slot_id = slot.id;
        let result = self.history.edit("Añadir plugin", |project| match target {
            PluginPickerTarget::Instrument(track_id) => {
                let track = project
                    .track_mut(track_id)
                    .ok_or(klyntone_core::ProjectError::TrackNotFound(track_id))?;
                track.instrument = Some(slot);
                Ok(())
            }
            PluginPickerTarget::TrackInserts(track_id) => {
                let track = project
                    .track_mut(track_id)
                    .ok_or(klyntone_core::ProjectError::TrackNotFound(track_id))?;
                track.effects.push(slot);
                Ok(())
            }
            PluginPickerTarget::MasterInserts => {
                project.master_effects.push(slot);
                Ok(())
            }
        });
        match result {
            Ok(()) => {
                self.plugin_picker = None;
                if let PluginPickerTarget::TrackInserts(track_id) = target {
                    self.effect_editor = Some(EffectEditorState {
                        target: EffectTarget::Track(track_id),
                        slot_id,
                    });
                } else if target == PluginPickerTarget::MasterInserts {
                    self.effect_editor = Some(EffectEditorState {
                        target: EffectTarget::Master,
                        slot_id,
                    });
                }
                self.restart_audio_preserving_transport();
                if let Some(error) = self.master_fx_error.clone() {
                    // Do not leave a broken plugin in the project and do not
                    // disable the whole engine: remove it and report the real
                    // load error.
                    let effect_target = match target {
                        PluginPickerTarget::Instrument(track_id) => {
                            EffectTarget::Instrument(track_id)
                        }
                        PluginPickerTarget::TrackInserts(track_id) => EffectTarget::Track(track_id),
                        PluginPickerTarget::MasterInserts => EffectTarget::Master,
                    };
                    self.remove_effect_slot(effect_target, slot_id);
                    self.set_status(format!("No se pudo cargar el plugin: {error}"));
                } else {
                    self.set_status("Plugin añadido");
                }
            }
            Err(error) => self.set_status(format!("No se pudo añadir el plugin: {error}")),
        }
    }

    fn remove_effect_slot(&mut self, target: EffectTarget, slot_id: PluginSlotId) {
        let result = self.history.edit("Quitar plugin", |project| match target {
            EffectTarget::Track(track_id) => {
                if let Some(track) = project.track_mut(track_id) {
                    track.effects.retain(|slot| slot.id != slot_id);
                }
                Ok(())
            }
            EffectTarget::Instrument(track_id) => {
                if let Some(track) = project.track_mut(track_id)
                    && track
                        .instrument
                        .as_ref()
                        .is_some_and(|slot| slot.id == slot_id)
                {
                    track.instrument = None;
                }
                Ok(())
            }
            EffectTarget::Master => {
                project.master_effects.retain(|slot| slot.id != slot_id);
                Ok(())
            }
        });
        if result.is_ok() {
            if self
                .effect_editor
                .is_some_and(|editor| editor.target == target && editor.slot_id == slot_id)
            {
                self.effect_editor = None;
            }
            self.restart_audio_preserving_transport();
        }
    }

    fn set_effect_bypassed(&mut self, target: EffectTarget, slot_id: PluginSlotId, bypassed: bool) {
        let result = self.history.edit("Bypass plugin", |project| match target {
            EffectTarget::Track(track_id) => {
                if let Some(slot) = project
                    .track_mut(track_id)
                    .and_then(|track| track.effects.iter_mut().find(|slot| slot.id == slot_id))
                {
                    slot.bypassed = bypassed;
                }
                Ok(())
            }
            EffectTarget::Instrument(track_id) => {
                if let Some(slot) = project
                    .track_mut(track_id)
                    .and_then(|track| track.instrument.as_mut())
                    .filter(|slot| slot.id == slot_id)
                {
                    slot.bypassed = bypassed;
                }
                Ok(())
            }
            EffectTarget::Master => {
                if let Some(slot) = project
                    .master_effects
                    .iter_mut()
                    .find(|slot| slot.id == slot_id)
                {
                    slot.bypassed = bypassed;
                }
                Ok(())
            }
        });
        if result.is_ok() {
            self.restart_audio_preserving_transport();
        }
    }

    fn move_effect_slot(&mut self, target: EffectTarget, slot_id: PluginSlotId, delta: isize) {
        let result = self.history.edit("Reordenar plugins", |project| {
            let slots = match target {
                EffectTarget::Track(track_id) => project
                    .track_mut(track_id)
                    .map(|track| &mut track.effects)
                    .ok_or(klyntone_core::ProjectError::TrackNotFound(track_id))?,
                EffectTarget::Instrument(_) => return Ok(()),
                EffectTarget::Master => &mut project.master_effects,
            };
            let Some(index) = slots.iter().position(|slot| slot.id == slot_id) else {
                return Ok(());
            };
            let destination =
                (index as isize + delta).clamp(0, slots.len().saturating_sub(1) as isize) as usize;
            if destination != index {
                slots.swap(index, destination);
            }
            Ok(())
        });
        if result.is_ok() {
            self.restart_audio_preserving_transport();
        }
    }

    fn update_builtin_param(
        &mut self,
        target: EffectTarget,
        slot_id: PluginSlotId,
        param: u32,
        value: f32,
    ) {
        let track_index = match target {
            EffectTarget::Track(track_id) => self.filtered_track_index(track_id),
            EffectTarget::Instrument(_) => None,
            EffectTarget::Master => None,
        };
        let slot_index = self.effect_slot_index(target, slot_id);
        if let (Some(slot_index), Some(producer)) = (slot_index, self.processor_params.as_mut()) {
            let _ = producer.push(BuiltinParamCommand {
                track: track_index,
                slot: slot_index,
                param,
                value,
            });
        }
        let _ = self.history.edit("Ajustar plugin", |project| {
            let slots = match target {
                EffectTarget::Track(track_id) => project
                    .track_mut(track_id)
                    .map(|track| &mut track.effects)
                    .ok_or(klyntone_core::ProjectError::TrackNotFound(track_id))?,
                EffectTarget::Instrument(_) => return Ok(()),
                EffectTarget::Master => &mut project.master_effects,
            };
            if let Some(slot) = slots.iter_mut().find(|slot| slot.id == slot_id) {
                slot.params.insert(param, value);
            }
            Ok(())
        });
    }

    /// Sends a parameter change to the live audio processor without touching
    /// the project history.  Used while dragging EQ nodes so that a whole drag
    /// produces a single undo entry.
    fn push_builtin_param(
        &mut self,
        target: EffectTarget,
        slot_id: PluginSlotId,
        param: u32,
        value: f32,
    ) {
        let track_index = match target {
            EffectTarget::Track(track_id) => self.filtered_track_index(track_id),
            EffectTarget::Instrument(_) => None,
            EffectTarget::Master => None,
        };
        if let (Some(slot_index), Some(producer)) = (
            self.effect_slot_index(target, slot_id),
            self.processor_params.as_mut(),
        ) {
            let _ = producer.push(BuiltinParamCommand {
                track: track_index,
                slot: slot_index,
                param,
                value,
            });
        }
    }

    /// Stores already-applied parameter values in one history entry.
    fn commit_builtin_params(
        &mut self,
        target: EffectTarget,
        slot_id: PluginSlotId,
        values: &[(u32, f32)],
    ) {
        let _ = self.history.edit("Ajustar EQ", |project| {
            let slots = match target {
                EffectTarget::Track(track_id) => project
                    .track_mut(track_id)
                    .map(|track| &mut track.effects)
                    .ok_or(klyntone_core::ProjectError::TrackNotFound(track_id))?,
                EffectTarget::Instrument(_) => return Ok(()),
                EffectTarget::Master => &mut project.master_effects,
            };
            if let Some(slot) = slots.iter_mut().find(|slot| slot.id == slot_id) {
                for (param, value) in values {
                    slot.params.insert(*param, *value);
                }
            }
            Ok(())
        });
    }

    fn update_external_param(
        &mut self,
        target: EffectTarget,
        slot_id: PluginSlotId,
        param: u32,
        value: f32,
    ) {
        if let Some(plugin) = self.plugin_instances.get(slot_id)
            && let Err(error) = plugin.set_parameter(param, value)
        {
            tracing::debug!(%error, "external plugin parameter update failed");
        }
        let _ = self.history.edit("Ajustar plugin", |project| {
            if let Some(slot) = match target {
                EffectTarget::Track(track_id) => project
                    .track_mut(track_id)
                    .and_then(|track| track.effects.iter_mut().find(|slot| slot.id == slot_id)),
                EffectTarget::Instrument(track_id) => project
                    .track_mut(track_id)
                    .and_then(|track| track.instrument.as_mut())
                    .filter(|slot| slot.id == slot_id),
                EffectTarget::Master => project
                    .master_effects
                    .iter_mut()
                    .find(|slot| slot.id == slot_id),
            } {
                slot.params.insert(param, value);
            }
            Ok(())
        });
    }

    fn reset_builtin_params(&mut self, target: EffectTarget, slot: &EffectSlot) {
        let Some(id) = slot.builtin.as_deref() else {
            return;
        };
        let Some(info) = builtin_descriptor(id) else {
            return;
        };
        for param in info.params {
            self.update_builtin_param(target, slot.id, param.id, param.default);
        }
    }

    fn show_effect_rows(
        &mut self,
        ui: &mut egui::Ui,
        target: EffectTarget,
        slots: Vec<EffectSlot>,
        add_label: &str,
    ) {
        enum Action {
            Toggle(PluginSlotId, bool),
            Remove(PluginSlotId),
            Config(PluginSlotId),
            Move(PluginSlotId, isize),
            Add,
        }
        let mut action = None;
        for slot in &slots {
            ui.horizontal_wrapped(|ui| {
                let mut bypassed = slot.bypassed;
                if toggle_switch(ui, &mut bypassed)
                    .on_hover_text("Bypass")
                    .changed()
                {
                    action = Some(Action::Toggle(slot.id, bypassed));
                }
                let name = format!(
                    "{}  [{}]",
                    slot.name,
                    slot.builtin
                        .as_deref()
                        .and_then(builtin_descriptor)
                        .map(|info| format!("{:?}", info.priority))
                        .unwrap_or_else(|| format!("{:?}", slot.format))
                );
                // Reserve the bypass toggle plus the selectable label padding so
                // the row never asks for more width than the panel has.
                let name = elide_text(
                    ui,
                    &name,
                    theme::font_ui_medium(14.0),
                    (ui.available_width() - 48.0).max(24.0),
                );
                if ui
                    .selectable_label(false, name)
                    .on_hover_text(&slot.name)
                    .clicked()
                {
                    action = Some(Action::Config(slot.id));
                }
                if icon_button(
                    ui,
                    &self.icons.chevron_up,
                    10.0,
                    theme::palette::N7,
                    "Subir",
                )
                .clicked()
                {
                    action = Some(Action::Move(slot.id, -1));
                }
                if icon_button(
                    ui,
                    &self.icons.chevron_down,
                    10.0,
                    theme::palette::N7,
                    "Bajar",
                )
                .clicked()
                {
                    action = Some(Action::Move(slot.id, 1));
                }
                if icon_button(
                    ui,
                    &self.icons.close,
                    10.0,
                    theme::palette::N7,
                    "Quitar efecto",
                )
                .clicked()
                {
                    action = Some(Action::Remove(slot.id));
                }
            });
        }
        if slots.is_empty() {
            ui.label(
                RichText::new("Sin efectos")
                    .font(theme::font_ui(11.0))
                    .color(theme::palette::N7),
            );
        }
        if panel_button(ui, ui_kit::ButtonKind::Secondary, add_label).clicked() {
            action = Some(Action::Add);
        }
        match action {
            Some(Action::Toggle(slot, bypassed)) => {
                self.set_effect_bypassed(target, slot, bypassed)
            }
            Some(Action::Remove(slot)) => self.remove_effect_slot(target, slot),
            Some(Action::Config(slot)) => {
                self.effect_editor = Some(EffectEditorState {
                    target,
                    slot_id: slot,
                });
            }
            Some(Action::Move(slot, delta)) => self.move_effect_slot(target, slot, delta),
            Some(Action::Add) => {
                let picker_target = match target {
                    EffectTarget::Track(track_id) => PluginPickerTarget::TrackInserts(track_id),
                    EffectTarget::Instrument(_) | EffectTarget::Master => {
                        PluginPickerTarget::MasterInserts
                    }
                };
                self.open_plugin_picker(picker_target);
            }
            None => {}
        }
    }

    fn show_plugin_picker_window(&mut self, ctx: &egui::Context) {
        let Some(picker) = self.plugin_picker.clone() else {
            return;
        };
        let mut open = true;
        let mut search = picker.search.clone();
        let mut builtin_choice = None;
        let mut external_choice = None;
        let instrument_picker = matches!(picker.target, PluginPickerTarget::Instrument(_));
        let external_plugins = self.plugins.clone();
        dialog_window("Agregar plugin")
            .open(&mut open)
            .default_size(egui::vec2(560.0, 520.0))
            .min_size(egui::vec2(420.0, 320.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Buscar");
                    ui.text_edit_singleline(&mut search);
                });
                ui.separator();
                if !instrument_picker {
                    ui.heading("Efectos Klyntone");
                    let query = search.to_lowercase();
                    let mut effects: Vec<&EffectDescriptor> = builtin_catalog()
                        .iter()
                        .filter(|effect| {
                            query.is_empty()
                                || effect.name.to_lowercase().contains(&query)
                                || effect.id.contains(&query)
                        })
                        .collect();
                    effects.sort_by_key(|effect| (effect.priority, effect.name));
                    egui::ScrollArea::vertical()
                        .id_salt("plugin_picker_builtin")
                        .max_height(210.0)
                        .show(ui, |ui| {
                            for effect in effects {
                                let meta = format!(
                                    "{:?} · {}",
                                    effect.priority,
                                    effect_category_label(effect.category)
                                );
                                if plugin_list_row(
                                    ui,
                                    &self.icons.puzzle,
                                    effect.name,
                                    &meta,
                                    false,
                                    false,
                                )
                                .clicked()
                                {
                                    builtin_choice = Some(effect.id);
                                }
                            }
                        });
                    ui.separator();
                }
                ui.heading(if instrument_picker {
                    "Instrumentos externos"
                } else {
                    "Plugins externos"
                });
                let query = search.to_lowercase();
                egui::ScrollArea::vertical()
                    .id_salt("plugin_picker_external")
                    .show(ui, |ui| {
                        for plugin in external_plugins.iter().filter(|plugin| {
                            let name_ok = query.is_empty()
                                || plugin.name.to_lowercase().contains(&query)
                                || plugin.format_label().to_lowercase().contains(&query);
                            let kind_ok = match picker.target {
                                PluginPickerTarget::Instrument(_) => {
                                    matches!(plugin.format, PluginFormat::Vst2 | PluginFormat::Vst3)
                                }
                                _ => !plugin.is_instrument,
                            };
                            name_ok && kind_ok
                        }) {
                            if plugin_list_row(
                                ui,
                                if plugin.is_instrument {
                                    &self.icons.piano
                                } else {
                                    &self.icons.puzzle
                                },
                                &plugin.name,
                                plugin.format_label(),
                                plugin.is_instrument,
                                false,
                            )
                            .clicked()
                            {
                                external_choice = Some(plugin.clone());
                            }
                        }
                    });
            });
        if !open {
            self.plugin_picker = None;
            return;
        }
        if let Some(picker) = &mut self.plugin_picker {
            picker.search = search;
        }
        if let Some(id) = builtin_choice {
            self.add_builtin_effect(picker.target, id);
        } else if let Some(plugin) = external_choice {
            self.add_external_effect(picker.target, &plugin);
        }
    }

    fn drain_analysis(&mut self) {
        let Some(consumer) = self.analysis_consumer.as_mut() else {
            return;
        };
        while let Ok(frame) = consumer.pop() {
            self.analysis_frames
                .insert((frame.track, frame.slot), frame);
        }
    }

    fn effect_slot_by_id(&self, slot_id: PluginSlotId) -> Option<EffectSlot> {
        let target = self.effect_target_for_slot(slot_id)?;
        self.effect_slot(target, slot_id)
    }

    fn effect_target_for_slot(&self, slot_id: PluginSlotId) -> Option<EffectTarget> {
        let project = self.history.project();
        for track in &project.tracks {
            if track.effects.iter().any(|slot| slot.id == slot_id) {
                return Some(EffectTarget::Track(track.id));
            }
            if track
                .instrument
                .as_ref()
                .is_some_and(|slot| slot.id == slot_id)
            {
                return Some(EffectTarget::Instrument(track.id));
            }
        }
        if project.master_effects.iter().any(|slot| slot.id == slot_id) {
            return Some(EffectTarget::Master);
        }
        None
    }

    fn preset_directory(&self, slot: &EffectSlot) -> PathBuf {
        fn sanitize(value: &str) -> String {
            value
                .chars()
                .map(|character| {
                    if character.is_alphanumeric() || matches!(character, '-' | '_') {
                        character
                    } else {
                        '_'
                    }
                })
                .collect()
        }
        Settings::config_dir()
            .join("presets")
            .join(match slot.format {
                PluginFormat::Builtin => "builtin",
                PluginFormat::Vst2 => "vst2",
                PluginFormat::Vst3 => "vst3",
                PluginFormat::Lv2 => "lv2",
                PluginFormat::Clap => "clap",
            })
            .join(sanitize(&slot.name))
    }

    fn preset_files(&self, slot: &EffectSlot) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(self.preset_directory(slot)) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file()
                    && path
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .is_some_and(|extension| extension == "json" || extension == "bin")
            })
            .collect();
        files.sort();
        files
    }

    fn save_preset(&mut self, _target: EffectTarget, slot: &EffectSlot) {
        let name = if self.preset_name.trim().is_empty() {
            "preset".to_string()
        } else {
            self.preset_name.trim().to_string()
        };
        let directory = self.preset_directory(slot);
        if let Err(error) = std::fs::create_dir_all(&directory) {
            self.set_status(format!(
                "No se pudo crear el directorio de presets: {error}"
            ));
            return;
        }
        if let Some(id) = slot.builtin.as_deref() {
            let preset = BuiltinPresetFile {
                name: name.clone(),
                builtin: id.to_string(),
                params: slot.params.clone(),
            };
            let path = directory.join(format!("{name}.json"));
            match serde_json::to_vec_pretty(&preset)
                .map_err(|error| error.to_string())
                .and_then(|data| std::fs::write(&path, data).map_err(|error| error.to_string()))
            {
                Ok(()) => {
                    self.preset_choice = Some(path);
                    self.set_status(format!("Preset «{name}» guardado"));
                }
                Err(error) => self.set_status(format!("No se pudo guardar el preset: {error}")),
            }
        } else {
            let Some(plugin) = self.plugin_instances.get(slot.id) else {
                self.set_status("El plugin no está cargado; no se puede guardar su preset");
                return;
            };
            let path = directory.join(format!("{name}.bin"));
            match plugin
                .save_state()
                .and_then(|data| crate::plugin_state::save_state_file(&path, &data))
            {
                Ok(()) => {
                    self.preset_choice = Some(path);
                    self.set_status(format!("Preset «{name}» guardado"));
                }
                Err(error) => self.set_status(format!("No se pudo guardar el preset: {error}")),
            }
        }
    }

    fn load_preset(&mut self, target: EffectTarget, slot: &EffectSlot, path: &Path) {
        let result: Result<(), String> = (|| {
            if path.extension().and_then(|extension| extension.to_str()) == Some("json") {
                let preset: BuiltinPresetFile = std::fs::read(path)
                    .map_err(|error| error.to_string())
                    .and_then(|data| {
                        serde_json::from_slice(&data).map_err(|error| error.to_string())
                    })?;
                if slot.builtin.as_deref() != Some(preset.builtin.as_str()) {
                    return Err("El preset pertenece a otro efecto".to_string());
                }
                for (param, value) in preset.params {
                    self.update_builtin_param(target, slot.id, param, value);
                }
            } else {
                let data = crate::plugin_state::load_state_file(path)?;
                let plugin = self.plugin_instances.get(slot.id).ok_or_else(|| {
                    "El plugin no está cargado; no se puede cargar su preset".to_string()
                })?;
                plugin.load_state(&data)?;
                // The preset is newer than any state captured from a closed editor.
                self.pending_plugin_states.remove(&slot.id);
                self.sync_external_params(slot.id);
            }
            Ok(())
        })();
        match result {
            Ok(()) => self.set_status("Preset cargado"),
            Err(error) => self.set_status(format!("No se pudo cargar el preset: {error}")),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn create_automation_lane(
        &mut self,
        target: AutomationTarget,
        name: String,
        min: f32,
        max: f32,
        default: f32,
        unit: &str,
        value: f32,
    ) {
        let unit = unit.to_string();
        let mut created = None;
        let result = self.history.edit("Crear automatización", |project| {
            let id = project.ensure_automation_lane(target, name, min, max, default, unit);
            let samples_per_beat = project.sample_rate as f64 * 60.0 / project.tempo.bpm.max(1.0);
            let end = (project.duration_samples() as f64 / samples_per_beat).max(4.0);
            if let Some(lane) = project.automation_lane_mut(id)
                && lane.points.is_empty()
            {
                lane.set_point(0.0, value);
                lane.set_point(end, value);
            }
            created = Some(id);
            Ok(())
        });
        if result.is_ok()
            && let Some(id) = created
        {
            self.automation_editor_lane = Some(id);
            self.automation_store
                .store(Arc::new(self.history.project().automation.clone()));
        }
    }

    fn sync_external_params(&mut self, slot_id: PluginSlotId) {
        let Some(plugin) = self.plugin_instances.get(slot_id) else {
            return;
        };
        let parameters = plugin.parameters();
        if parameters.is_empty() {
            return;
        }
        let Some(target) = self.effect_target_for_slot(slot_id) else {
            return;
        };
        let current = self
            .effect_slot(target, slot_id)
            .map(|slot| slot.params)
            .unwrap_or_default();
        let changed = parameters.iter().any(|param| {
            current
                .get(&param.id)
                .is_none_or(|value| (*value - param.value).abs() > 1e-6)
        });
        if !changed {
            return;
        }
        let _ = self.history.edit("Sincronizar plugin", |project| {
            let slot = match target {
                EffectTarget::Track(track_id) => project
                    .track_mut(track_id)
                    .and_then(|track| track.effects.iter_mut().find(|slot| slot.id == slot_id)),
                EffectTarget::Instrument(track_id) => project
                    .track_mut(track_id)
                    .and_then(|track| track.instrument.as_mut())
                    .filter(|slot| slot.id == slot_id),
                EffectTarget::Master => project
                    .master_effects
                    .iter_mut()
                    .find(|slot| slot.id == slot_id),
            };
            if let Some(slot) = slot {
                for param in parameters {
                    slot.params.insert(param.id, param.value);
                }
            }
            Ok(())
        });
    }

    fn close_native_editors(&mut self) {
        let open: Vec<PluginSlotId> = self.native_editors.keys().copied().collect();
        for slot_id in &open {
            self.sync_external_params(*slot_id);
        }
        self.persist_plugin_states(&open);
        self.native_editors.clear();
        self.native_editors_reopen_hidden.clear();
    }

    /// Remembers the editors that are open right now (and whether they were
    /// minimized) so they can be reopened after the audio engine restarts.
    ///
    /// Must run before [`Self::close_native_editors`], which empties the live map.
    fn capture_native_editors_for_reopen(&mut self) {
        self.native_editors_to_reopen = editors_to_reopen(
            self.native_editors
                .iter()
                .map(|(slot_id, editor)| (*slot_id, editor.is_hidden())),
        );
    }

    /// Reopens the editors captured by [`Self::capture_native_editors_for_reopen`]
    /// once the new audio engine (and its plugin instances) is live.
    ///
    /// Slots whose plugin no longer exists after the restart are skipped. A
    /// failed open is reported once by [`Self::open_native_editor`]; the list is
    /// consumed here, so it is never retried from the frame loop.
    fn reopen_native_editors(&mut self) {
        let captured = std::mem::take(&mut self.native_editors_to_reopen);
        let candidates = reopen_candidates(captured, |slot_id| {
            self.plugin_instances.get(slot_id).is_some()
        });
        for (slot_id, hidden) in candidates {
            self.open_native_editor(slot_id);
            if !hidden {
                continue;
            }
            // VST2/yabridge editors open asynchronously; hide them as soon as
            // the window exists in `poll_native_editors`.
            if let Some(editor) = self.native_editors.get_mut(&slot_id) {
                editor.hide();
            } else if self.pending_native_editors.contains_key(&slot_id) {
                self.native_editors_reopen_hidden.insert(slot_id);
            }
        }
    }

    /// Same path as the editor's `WM_DELETE_WINDOW`: close the plugin editor,
    /// then capture its parameters and state.
    fn close_native_editor(&mut self, slot_id: PluginSlotId) {
        if let Some(mut editor) = self.native_editors.remove(&slot_id) {
            editor.close();
        }
        self.sync_external_params(slot_id);
        self.persist_plugin_states(&[slot_id]);
    }

    fn capture_native_parent(&mut self, frame: &eframe::Frame) {
        if self.native_parent_x11.is_some() {
            return;
        }
        let Ok(handle) = frame.window_handle() else {
            return;
        };
        match handle.as_raw() {
            RawWindowHandle::Xlib(handle) => {
                self.native_parent_x11 = Some(handle.window as u32);
            }
            RawWindowHandle::Xcb(handle) => {
                self.native_parent_x11 = Some(handle.window.get());
            }
            _ => {}
        }
    }

    fn poll_native_editors(&mut self, ctx: &egui::Context) {
        let pending_ids: Vec<PluginSlotId> = self.pending_native_editors.keys().copied().collect();
        for slot_id in pending_ids {
            let result = self
                .pending_native_editors
                .get(&slot_id)
                .map(Receiver::try_recv);
            match result {
                Some(Ok(Ok(editor))) => {
                    self.pending_native_editors.remove(&slot_id);
                    self.native_editors.insert(slot_id, editor);
                    let hidden = self.native_editors_reopen_hidden.remove(&slot_id);
                    if hidden && let Some(editor) = self.native_editors.get_mut(&slot_id) {
                        editor.hide();
                    }
                    self.set_status(if hidden {
                        "Editor nativo reabierto (minimizado)"
                    } else {
                        "Editor nativo abierto"
                    });
                }
                Some(Ok(Err(error))) => {
                    self.pending_native_editors.remove(&slot_id);
                    self.native_editors_reopen_hidden.remove(&slot_id);
                    self.set_status(error);
                }
                Some(Err(TryRecvError::Disconnected)) => {
                    self.pending_native_editors.remove(&slot_id);
                    self.native_editors_reopen_hidden.remove(&slot_id);
                    self.set_status("El editor nativo terminó inesperadamente");
                }
                Some(Err(TryRecvError::Empty)) | None => {
                    ctx.request_repaint_after(Duration::from_millis(60));
                }
            }
        }
        if self.native_editors.is_empty() && self.pending_native_editors.is_empty() {
            return;
        }
        let mut closed = Vec::new();
        for (slot_id, editor) in &mut self.native_editors {
            editor.poll();
            if !editor.is_open() {
                closed.push(*slot_id);
            }
        }
        for slot_id in closed {
            self.close_native_editor(slot_id);
        }
        if !self.native_editors.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    /// Draws one control bar per open editor (minimize/restore and close).
    fn show_native_editor_control_bars(&mut self, ctx: &egui::Context) {
        if self.native_editors.is_empty() {
            return;
        }
        let entries: Vec<(PluginSlotId, String)> = self
            .native_editors
            .keys()
            .copied()
            .map(|slot_id| {
                let name = self
                    .effect_slot_by_id(slot_id)
                    .map(|slot| slot.name)
                    .unwrap_or_else(|| "Plugin".to_string());
                (slot_id, name)
            })
            .collect();
        let screen = ctx.content_rect();
        let mut actions = Vec::new();
        for (index, (slot_id, name)) in entries.iter().enumerate() {
            let Some(editor) = self.native_editors.get(slot_id) else {
                continue;
            };
            let default_pos = egui::pos2(
                (screen.right() - 280.0).max(screen.left() + 8.0),
                (screen.bottom() - 120.0 - 56.0 * index as f32).max(screen.top() + 8.0),
            );
            if let Some(action) = editor_control_bar::show(
                ctx,
                egui::Id::unique(("native_editor_control_bar", slot_id)),
                name,
                editor.is_hidden(),
                default_pos,
            ) {
                actions.push((*slot_id, action));
            }
        }
        for (slot_id, action) in actions {
            match action {
                BarAction::Hide => {
                    if let Some(editor) = self.native_editors.get_mut(&slot_id) {
                        editor.hide();
                    }
                    self.set_status("Editor nativo minimizado");
                }
                BarAction::Show => {
                    if let Some(editor) = self.native_editors.get_mut(&slot_id) {
                        editor.show();
                    }
                    self.set_status("Editor nativo restaurado");
                }
                BarAction::Close => self.close_native_editor(slot_id),
            }
        }
    }

    fn drain_midi_events(&mut self) {
        let Some(receiver) = self.midi_events.as_ref() else {
            return;
        };
        let live_track = live_midi_track(
            self.is_playing(),
            self.midi_recording,
            self.target_midi_track(),
        );
        let mut live = Vec::new();
        while let Ok(event) = receiver.try_recv() {
            if self.midi_recording {
                let playhead = self.playhead_samples();
                match event.message {
                    midi_input::MidiMessage::NoteOn { note, velocity, .. } if velocity > 0 => {
                        self.midi_pending_notes.insert(note, (playhead, velocity));
                    }
                    midi_input::MidiMessage::NoteOff { note, .. }
                    | midi_input::MidiMessage::NoteOn {
                        note, velocity: 0, ..
                    } => {
                        if let Some((start, velocity)) = self.midi_pending_notes.remove(&note)
                            && playhead > start
                        {
                            self.midi_recorded_notes
                                .push((start, playhead, note, velocity));
                        }
                    }
                    _ => {}
                }
            }
            if let Some(message) = live_midi_message(&event.message) {
                live.push(message);
            }
        }
        if let (Some(track), Some(producer)) = (live_track, self.live_midi_producer.as_mut()) {
            for message in live {
                let _ = producer.push(LiveMidiCommand { track, message });
            }
        }
    }

    fn panic_live_midi(&mut self) {
        // Release the computer keyboard and on-screen piano first, so their
        // held-note highlighting matches the audio state while paused.
        let commands = self.computer_keyboard.release_all();
        let keyboard_track = self
            .computer_keyboard_track
            .or_else(|| self.computer_keyboard_target());
        self.send_computer_keyboard_commands(keyboard_track, commands);
        self.release_screen_keyboard_note();

        // All instruments get All-Notes-Off, not only the current target:
        // other tracks may be sustaining notes from their timeline clips.
        let tracks: Vec<klyntone_core::TrackId> = self
            .history
            .project()
            .tracks
            .iter()
            .filter(|track| matches!(track.kind, TrackKind::Instrument))
            .filter(|track| track.instrument.is_some())
            .map(|track| track.id)
            .collect();
        if let Some(producer) = self.live_midi_producer.as_mut() {
            for track in tracks {
                let _ = producer.push(LiveMidiCommand {
                    track,
                    message: LiveMidiMessage::AllNotesOff { channel: 0 },
                });
            }
        }
    }

    /// Encola un único comando MIDI en vivo para `track`.
    fn push_live_command(
        &mut self,
        track: Option<klyntone_core::TrackId>,
        command: crate::computer_keyboard::KeyboardCommand,
    ) {
        use crate::computer_keyboard::KeyboardCommand;

        let Some(track) = track else {
            return;
        };
        let Some(producer) = self.live_midi_producer.as_mut() else {
            return;
        };
        let message = match command {
            KeyboardCommand::NoteOn { note, velocity } => LiveMidiMessage::NoteOn {
                channel: 0,
                note,
                velocity,
            },
            KeyboardCommand::NoteOff { note } => LiveMidiMessage::NoteOff { channel: 0, note },
            KeyboardCommand::AllNotesOff => LiveMidiMessage::AllNotesOff { channel: 0 },
        };
        let _ = producer.push(LiveMidiCommand { track, message });
    }

    fn send_computer_keyboard_commands(
        &mut self,
        track: Option<klyntone_core::TrackId>,
        commands: Vec<crate::computer_keyboard::KeyboardCommand>,
    ) {
        for command in commands {
            self.push_live_command(track, command);
        }
    }

    /// Envía los cambios del piano en pantalla. Cada NoteOn usa la pista
    /// objetivo actual; los NoteOff vuelven a la pista que recibió el NoteOn
    /// para no dejar notas colgadas si la selección cambió.
    fn send_screen_keyboard_commands(
        &mut self,
        commands: Vec<crate::computer_keyboard::KeyboardCommand>,
    ) {
        use crate::computer_keyboard::KeyboardCommand;

        for command in commands {
            let is_note_on = matches!(command, KeyboardCommand::NoteOn { .. });
            let target = if is_note_on {
                self.computer_keyboard_target()
            } else {
                self.screen_keyboard_track
                    .or_else(|| self.computer_keyboard_target())
            };
            if is_note_on {
                self.screen_keyboard_track = target;
                if target.is_none() {
                    self.set_status(self.keyboard_target_problem().unwrap_or_else(|| {
                        "Piano: no hay pista de instrumento para reproducir la nota".to_string()
                    }));
                }
            }
            self.push_live_command(target, command);
            if !is_note_on && self.screen_keyboard.held().is_none() {
                self.screen_keyboard_track = None;
            }
        }
    }

    fn release_screen_keyboard_note(&mut self) {
        let commands = self.screen_keyboard.release();
        if commands.is_empty() {
            return;
        }
        let track = self
            .screen_keyboard_track
            .or_else(|| self.computer_keyboard_target());
        self.send_computer_keyboard_commands(track, commands);
        self.screen_keyboard_track = None;
    }

    /// Pista destino del teclado MIDI de computadora y del piano en pantalla.
    fn computer_keyboard_target(&self) -> Option<klyntone_core::TrackId> {
        computer_keyboard_target_track(self.history.project(), self.timeline.selected_track)
    }

    /// Explica por qué el teclado podría no sonar, para la barra de estado.
    fn keyboard_target_problem(&self) -> Option<String> {
        let project = self.history.project();
        let Some(track_id) = self.computer_keyboard_target() else {
            return Some(
                "Teclado MIDI: agregá una pista de instrumento para escuchar las notas".to_string(),
            );
        };
        let track = project.track(track_id)?;
        if track.instrument.is_none() {
            return Some(format!(
                "Teclado MIDI: «{}» no tiene un instrumento cargado",
                track.name
            ));
        }
        if track.muted {
            return Some(format!("Teclado MIDI: «{}» está silenciada", track.name));
        }
        None
    }

    fn announce_computer_keyboard_target(&mut self) {
        if let Some(problem) = self.keyboard_target_problem() {
            self.set_status(problem);
            return;
        }
        let name = self
            .computer_keyboard_target()
            .and_then(|id| self.history.project().track(id))
            .map(|track| track.name.clone());
        if let Some(name) = name {
            self.set_status(format!("Teclado MIDI → {name}"));
        }
    }

    fn process_computer_keyboard(&mut self, ctx: &egui::Context) {
        if !self.computer_keyboard.enabled() || self.command_palette.open {
            return;
        }
        let target = self.computer_keyboard_target();
        if target != self.computer_keyboard_track {
            let commands = self.computer_keyboard.release_all();
            self.send_computer_keyboard_commands(self.computer_keyboard_track, commands);
            self.computer_keyboard_track = target;
            self.announce_computer_keyboard_target();
        }
        // Sólo un campo de texto (o un DragValue en modo edición) puede
        // tragarse las teclas de nota. Un botón, slider o menú con foco no
        // debe impedir tocar el instrumento.
        if ctx.text_edit_focused() {
            let commands = self.computer_keyboard.release_all();
            self.send_computer_keyboard_commands(target, commands);
            return;
        }
        let events = ctx.input(|input| input.events.clone());
        let mut commands = Vec::new();
        for event in events {
            if let egui::Event::Key {
                key,
                pressed,
                repeat,
                modifiers,
                ..
            } = event
            {
                commands.extend(
                    self.computer_keyboard
                        .handle_key(key, pressed, repeat, modifiers, true),
                );
            }
        }
        self.send_computer_keyboard_commands(target, commands);
    }

    fn set_computer_keyboard_enabled(&mut self, enabled: bool) {
        let commands = self.computer_keyboard.set_enabled(enabled);
        let track = self
            .computer_keyboard_track
            .or_else(|| self.computer_keyboard_target());
        self.send_computer_keyboard_commands(track, commands);
        if enabled {
            self.computer_keyboard_track = self.computer_keyboard_target();
            // El piano en pantalla aparece en la pestaña Teclado del dock,
            // también cuando el piano roll está flotando.
            self.settings.bottom_dock_tab =
                bottom_dock_tab_for_keyboard(true, self.settings.bottom_dock_tab);
            self.settings.save();
            if let Some(problem) = self.keyboard_target_problem() {
                self.set_status(problem);
            } else if self.live_midi_producer.is_none() {
                self.set_status("Teclado MIDI activado, pero el motor de audio no está disponible");
            } else {
                self.set_status(format!(
                    "Teclado MIDI activado (octava {}). Tocá Z/S/X… o el piano de la pestaña Teclado.",
                    self.computer_keyboard.octave()
                ));
            }
        } else {
            self.computer_keyboard_track = None;
            self.release_screen_keyboard_note();
            self.set_status("Teclado MIDI desactivado");
        }
    }

    fn shift_computer_keyboard_octave(&mut self, delta: i8) {
        let commands = self.computer_keyboard.shift_octave(delta);
        let track = self
            .computer_keyboard_track
            .or_else(|| self.computer_keyboard_target());
        self.send_computer_keyboard_commands(track, commands);
        if self.computer_keyboard.enabled() {
            self.set_status(format!(
                "Octava del teclado MIDI: {}",
                self.computer_keyboard.octave()
            ));
        }
    }

    fn send_piano_roll_preview(&mut self, track: klyntone_core::TrackId, events: &[PreviewEvent]) {
        let Some(producer) = self.live_midi_producer.as_mut() else {
            return;
        };
        for event in events {
            let _ = producer.push(LiveMidiCommand {
                track,
                message: preview_live_message(*event),
            });
        }
    }

    fn drain_piano_roll_preview(&mut self) {
        let Some((track, _)) = self.piano_roll.target() else {
            return;
        };
        let events = self.piano_roll.take_preview();
        self.send_piano_roll_preview(track, &events);
    }

    fn release_piano_roll_preview(&mut self) {
        let Some((track, _)) = self.piano_roll.target() else {
            return;
        };
        self.piano_roll.queue_all_notes_off();
        let events = self.piano_roll.take_preview();
        self.send_piano_roll_preview(track, &events);
    }

    fn close_piano_roll(&mut self) {
        self.release_piano_roll_preview();
        self.piano_roll.close();
    }

    fn target_midi_track(&self) -> Option<klyntone_core::TrackId> {
        let project = self.history.project();
        if let Some(track) = project
            .tracks
            .iter()
            .find(|track| track.armed && matches!(track.kind, TrackKind::Instrument))
        {
            return Some(track.id);
        }
        self.timeline.selected_track.filter(|id| {
            project
                .track(*id)
                .is_some_and(|track| matches!(track.kind, TrackKind::Instrument))
        })
    }

    fn start_midi_recording(&mut self, track_id: klyntone_core::TrackId) {
        if self.midi_engine.is_none() {
            self.start_midi_input();
        }
        if self.midi_engine.is_none() {
            self.set_status("Conectá una entrada MIDI en Ajustes");
            return;
        }
        self.midi_recording = true;
        self.midi_record_track = Some(track_id);
        self.midi_record_start = Some(self.playhead_samples());
        self.midi_pending_notes.clear();
        self.midi_recorded_notes.clear();
        if let Some(handle) = &self.handle {
            handle.play();
        }
        self.set_status("Grabando MIDI…");
    }

    fn stop_midi_recording(&mut self) {
        if !self.midi_recording {
            return;
        }
        let now = self.playhead_samples();
        for (note, (start, velocity)) in self.midi_pending_notes.drain() {
            if now > start {
                self.midi_recorded_notes.push((start, now, note, velocity));
            }
        }
        self.midi_recording = false;
        let track_id = self.midi_record_track.take();
        let record_start = self.midi_record_start.take().unwrap_or(0);
        let notes = std::mem::take(&mut self.midi_recorded_notes);
        let Some(track_id) = track_id else {
            return;
        };
        if notes.is_empty() {
            self.set_status("No se recibieron notas MIDI");
            return;
        }
        let project = self.history.project();
        let sample_rate = project.sample_rate.max(1);
        let samples_per_beat = sample_rate as f64 * 60.0 / project.tempo.bpm.max(1.0);
        let grid = self.settings.midi_quantize.max(0.0);
        let quantized = |value: f64| {
            if grid > 0.0 {
                (value / grid).round() * grid
            } else {
                value
            }
        };
        let mut clip_notes = Vec::with_capacity(notes.len());
        let mut clip_end = record_start;
        for (start, end, pitch, velocity) in notes {
            let start_beats = quantized((start - record_start) as f64 / samples_per_beat).max(0.0);
            let mut duration_beats =
                quantized((end - record_start) as f64 / samples_per_beat) - start_beats;
            duration_beats = duration_beats
                .max(if grid > 0.0 { grid } else { 0.05 })
                .max(0.01);
            clip_end = clip_end.max(end);
            clip_notes.push(klyntone_core::MidiNote::new(
                pitch,
                velocity.max(1),
                start_beats,
                duration_beats,
            ));
        }
        let duration = (clip_end - record_start)
            .max((samples_per_beat * 4.0).round() as i64)
            .max(1);
        let mut clip = klyntone_core::MidiClip::new("Grabación MIDI", record_start, duration);
        clip.notes = clip_notes;
        let clip_id = clip.id;
        let result = self.history.edit("Grabar MIDI", move |project| {
            project.add_midi_clip(track_id, clip)?;
            Ok(())
        });
        match result {
            Ok(()) => {
                self.timeline.selected_track = Some(track_id);
                self.timeline.selected_midi = Some((track_id, clip_id));
                self.timeline.selected_clip = None;
                self.restart_audio_preserving_transport();
                self.open_piano_roll();
                self.set_status("Clip MIDI grabado");
            }
            Err(error) => self.set_status(format!("No se pudo crear el clip MIDI: {error}")),
        }
    }

    fn open_native_editor(&mut self, slot_id: PluginSlotId) {
        // Reopening from the app is also the restore path: no separate
        // "restore" button is needed.
        if let Some(editor) = self.native_editors.get_mut(&slot_id)
            && editor.is_open()
        {
            let hidden = editor.is_hidden();
            if hidden {
                editor.show();
            }
            self.set_status(if hidden {
                "Editor nativo restaurado"
            } else {
                "El editor nativo ya está abierto"
            });
            return;
        }
        self.native_editors.remove(&slot_id);
        let Some(plugin) = self.plugin_instances.get(slot_id) else {
            self.set_status("El plugin no está cargado en el motor de audio");
            return;
        };
        let slot = self.effect_slot_by_id(slot_id);
        if let Some(slot) = &slot
            && uhe_needs_data(slot)
            && !uhe_data_available(slot, self.native_parent_x11)
        {
            self.missing_uhe_data = Some(slot_id);
            self.set_status(
                "Zebralette/Zebra2 necesita la carpeta Zebra2.data. Instalala o elegí su ubicación.",
            );
            return;
        }
        let title = format!(
            "{} · editor",
            slot.as_ref()
                .map(|slot| slot.name.clone())
                .unwrap_or_else(|| "Plugin".to_string())
        );
        let async_vst2 = slot.as_ref().is_some_and(|slot| {
            matches!(slot.format, PluginFormat::Vst2)
                && slot.path.to_string_lossy().contains("yabridge")
        });
        if async_vst2 {
            let SharedPlugin::Vst2(shared) = plugin else {
                self.set_status("Formato de plugin inesperado");
                return;
            };
            self.pending_native_editors.insert(
                slot_id,
                NativeEditor::open_vst2_async(
                    shared,
                    title,
                    self.native_parent_x11,
                    self.native_editors.len() as i32,
                    self.settings.native_plugin_windows_float,
                ),
            );
            self.set_status("Abriendo editor nativo…");
            return;
        }
        match NativeEditor::open(
            &plugin,
            &title,
            self.native_parent_x11,
            self.native_editors.len() as i32,
            self.settings.native_plugin_windows_float,
        ) {
            Ok(editor) => {
                self.native_editors.insert(slot_id, editor);
                self.set_status("Editor nativo abierto");
            }
            Err(error) => self.set_status(error),
        }
    }

    fn show_automation_editor_window(&mut self, ctx: &egui::Context) {
        let Some(lane_id) = self.automation_editor_lane else {
            return;
        };
        let Some(mut lane) = self.history.project().automation_lane(lane_id).cloned() else {
            self.automation_editor_lane = None;
            return;
        };
        let samples_per_beat = self.history.project().sample_rate as f64 * 60.0
            / self.history.project().tempo.bpm.max(1.0);
        let duration_beats =
            (self.history.project().duration_samples() as f64 / samples_per_beat).max(4.0);
        let mut open = true;
        let mut action = AutomationEditorAction::None;
        dialog_window(&format!("Automatización · {}", lane.name))
            .open(&mut open)
            .default_size(egui::vec2(760.0, 380.0))
            .min_size(egui::vec2(480.0, 260.0))
            .show(ctx, |ui| {
                action = show_automation_curve(
                    ui,
                    &mut lane,
                    duration_beats,
                    &mut self.automation_editor_state,
                );
            });
        match action {
            AutomationEditorAction::Changed => {
                let updated = lane.clone();
                let _ = self.history.edit("Editar automatización", |project| {
                    if let Some(lane) = project.automation_lane_mut(lane_id) {
                        *lane = updated;
                    }
                    Ok(())
                });
                self.automation_store
                    .store(Arc::new(self.history.project().automation.clone()));
            }
            AutomationEditorAction::Delete => {
                let _ = self.history.edit("Eliminar automatización", |project| {
                    project.automation.retain(|lane| lane.id != lane_id);
                    Ok(())
                });
                self.automation_store
                    .store(Arc::new(self.history.project().automation.clone()));
                self.automation_editor_lane = None;
                open = false;
            }
            AutomationEditorAction::None => {}
        }
        if !open {
            self.automation_editor_lane = None;
        }
    }

    fn show_effect_editor_window(&mut self, ctx: &egui::Context) {
        let Some(editor) = self.effect_editor else {
            return;
        };
        let Some(slot) = self.effect_slot(editor.target, editor.slot_id) else {
            self.effect_editor = None;
            return;
        };
        let analysis = self
            .effect_slot_index(editor.target, slot.id)
            .map(|slot_index| {
                let track = match editor.target {
                    EffectTarget::Track(track_id) => self.filtered_track_index(track_id),
                    EffectTarget::Instrument(_) | EffectTarget::Master => None,
                };
                (track, slot_index)
            })
            .and_then(|key| self.analysis_frames.get(&key).copied());
        let external_parameters = if slot.builtin.is_none() {
            self.plugin_instances
                .get(slot.id)
                .map(|plugin| plugin.parameters())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let native_editor_available = self
            .plugin_instances
            .get(slot.id)
            .is_some_and(|plugin| plugin.has_native_editor());
        let automation_params: Vec<AutomationParamSpec> = if let Some(id) = slot.builtin.as_deref()
        {
            builtin_descriptor(id)
                .map(|info| {
                    info.params
                        .iter()
                        .map(|param| AutomationParamSpec {
                            id: param.id,
                            name: param.name.to_string(),
                            min: param.min,
                            max: param.max,
                            default: param.default,
                            unit: param.unit.to_string(),
                            value: slot.params.get(&param.id).copied().unwrap_or(param.default),
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            external_parameters
                .iter()
                .map(|param| AutomationParamSpec {
                    id: param.id,
                    name: param.name.clone(),
                    min: param.min,
                    max: param.max,
                    default: param.default,
                    unit: param.unit.clone(),
                    value: param.value,
                })
                .collect()
        };
        let automation_track = match editor.target {
            EffectTarget::Track(track_id) | EffectTarget::Instrument(track_id) => Some(track_id),
            EffectTarget::Master => None,
        };
        let automation_target = |param: u32| AutomationTarget::Effect {
            track: automation_track,
            slot: slot.id,
            param,
        };
        let mut open = true;
        dialog_window(&format!("{} · configuración", slot.name))
            .open(&mut open)
            .default_size(egui::vec2(580.0, 420.0))
            .min_size(egui::vec2(360.0, 260.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let mut bypassed = slot.bypassed;
                    if ui.checkbox(&mut bypassed, "Bypass").changed() {
                        self.set_effect_bypassed(editor.target, slot.id, bypassed);
                    }
                    if icon_text_button(ui, &self.icons.trash, "Quitar", true).clicked() {
                        self.remove_effect_slot(editor.target, slot.id);
                    }
                });
                ui.label(
                    RichText::new(format!("{:?} · {}", slot.format, slot.path.display()))
                        .small()
                        .color(theme::TEXT_DIM),
                );
                if let Some(id) = slot.builtin.as_deref() {
                    let Some(info) = builtin_descriptor(id) else {
                        ui.label("Efecto integrado desconocido");
                        return;
                    };
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "{:?} · {}",
                                info.priority,
                                effect_category_label(info.category)
                            ))
                            .small()
                            .color(theme::ACCENT_WARM),
                        );
                        if icon_text_button(ui, &self.icons.rotate_ccw, "Reset", true).clicked() {
                            self.reset_builtin_params(editor.target, &slot);
                        }
                    });
                    if id == "parametric_eq" {
                        if !self.eq_editor_state.is_dragging() {
                            let defaults = EqEditorState::default();
                            let bands: [EqBandValues; 3] = std::array::from_fn(|index| {
                                let Some(ids) = klyntone_ui::band_param_ids(index) else {
                                    return defaults.bands[index];
                                };
                                EqBandValues {
                                    gain_db: slot
                                        .params
                                        .get(&ids.gain)
                                        .copied()
                                        .unwrap_or(defaults.bands[index].gain_db),
                                    frequency: slot
                                        .params
                                        .get(&ids.frequency)
                                        .copied()
                                        .unwrap_or(defaults.bands[index].frequency),
                                    q: slot
                                        .params
                                        .get(&ids.q)
                                        .copied()
                                        .unwrap_or(defaults.bands[index].q),
                                }
                            });
                            self.eq_editor_state.bands = bands;
                        }
                        let sample_rate = self.history.project().sample_rate as f32;
                        let result = EqEditor::new(&mut self.eq_editor_state)
                            .sample_rate(sample_rate)
                            .show(ui);
                        let bands = self.eq_editor_state.bands;
                        if result.changed || result.committed {
                            let mut changes = Vec::with_capacity(9);
                            for (index, band) in bands.iter().enumerate() {
                                if let Some(ids) = klyntone_ui::band_param_ids(index) {
                                    changes.push((ids.gain, band.gain_db));
                                    changes.push((ids.frequency, band.frequency));
                                    changes.push((ids.q, band.q));
                                }
                            }
                            for (param, value) in &changes {
                                self.push_builtin_param(editor.target, slot.id, *param, *value);
                            }
                            if result.committed {
                                self.commit_builtin_params(editor.target, slot.id, &changes);
                            }
                        }
                    }
                    egui::CollapsingHeader::new("Perillas")
                        .default_open(id != "parametric_eq")
                        .show(ui, |ui| {
                            let mut values: Vec<(ParamDescriptor, f32)> = info
                                .params
                                .iter()
                                .map(|param| {
                                    (
                                        *param,
                                        slot.params.get(&param.id).copied().unwrap_or(param.default),
                                    )
                                })
                                .collect();
                            let mut changed = Vec::new();
                            ui.horizontal_wrapped(|ui| {
                                for (param, value) in &mut values {
                                    let response = Knob::new(
                                        value,
                                        param.min,
                                        param.max,
                                        param.default,
                                        param.name,
                                    )
                                    .unit(param.unit)
                                    .size(56.0)
                                    .decimals(if param.max - param.min > 100.0 { 0 } else { 2 })
                                    .show(ui);
                                    if response.changed() {
                                        changed.push((param.id, *value));
                                    }
                                }
                            });
                            for (param, value) in changed {
                                self.update_builtin_param(editor.target, slot.id, param, value);
                            }
                        });
                    if let Some(frame) = analysis.as_ref() {
                        ui.separator();
                        ui.label(
                            RichText::new("Análisis en vivo")
                                .small()
                                .color(theme::TEXT_DIM),
                        );
                        paint_analysis(ui, frame);
                    }
                } else {
                    ui.separator();
                    if native_editor_available {
                        ui.label(
                            RichText::new(
                                "Editor nativo: el plugin se configura desde su propia ventana.",
                            )
                            .small()
                            .color(theme::TEXT_DIM),
                        );
                        if ui
                            .button("Abrir editor nativo")
                            .on_hover_text(
                                "El editor se abre en una ventana X11/XWayland compartiendo la instancia de audio",
                            )
                            .clicked()
                        {
                            self.open_native_editor(slot.id);
                        }
                    } else {
                        ui.label(
                            RichText::new(
                                "Sin editor nativo: usá los parámetros del plugin.",
                            )
                            .small()
                            .color(theme::TEXT_DIM),
                        );
                    }
                    let mut parameter_changes = Vec::new();
                    egui::CollapsingHeader::new("Parámetros del plugin")
                        .default_open(!native_editor_available)
                        .show(ui, |ui| {
                            if external_parameters.is_empty() {
                                ui.label(
                                    RichText::new("El plugin no expone parámetros.")
                                        .small()
                                        .color(theme::TEXT_DIM),
                                );
                                return;
                            }
                            egui::ScrollArea::vertical()
                                .max_height(190.0)
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        for param in &external_parameters {
                                            let mut value = param.value;
                                            let response = Knob::new(
                                                &mut value,
                                                param.min,
                                                param.max,
                                                param.default,
                                                &param.name,
                                            )
                                            .unit(&param.unit)
                                            .size(50.0)
                                            .decimals(if param.max - param.min > 20.0 {
                                                1
                                            } else {
                                                2
                                            })
                                            .show(ui);
                                            if response.changed() {
                                                parameter_changes.push((param.id, value));
                                            }
                                        }
                                    });
                                });
                        });
                    for (param, value) in parameter_changes {
                        self.update_external_param(editor.target, slot.id, param, value);
                    }
                }
                if !automation_params.is_empty() {
                    ui.separator();
                    ui.label(
                        RichText::new("Automatización")
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                    let selected_id = self
                        .automation_choice
                        .filter(|id| automation_params.iter().any(|param| param.id == *id))
                        .unwrap_or(automation_params[0].id);
                    let selected_name = automation_params
                        .iter()
                        .find(|param| param.id == selected_id)
                        .map(|param| param.name.clone())
                        .unwrap_or_default();
                    let mut chosen = selected_id;
                    egui::ComboBox::from_id_salt(("automation_param", slot.id))
                        .selected_text(selected_name)
                        .show_ui(ui, |ui| {
                            for param in &automation_params {
                                ui.selectable_value(&mut chosen, param.id, &param.name);
                            }
                        });
                    if chosen != selected_id {
                        self.automation_choice = Some(chosen);
                    }
                    let Some(param) = automation_params
                        .iter()
                        .find(|param| param.id == chosen)
                    else {
                        return;
                    };
                    let target = automation_target(param.id);
                    let existing = self
                        .history
                        .project()
                        .automation
                        .iter()
                        .find(|lane| lane.target == target)
                        .map(|lane| lane.id);
                    if let Some(lane_id) = existing {
                        if icon_text_button(
                            ui,
                            &self.icons.curve,
                            "Abrir automatización",
                            true,
                        )
                        .clicked()
                        {
                            self.automation_editor_lane = Some(lane_id);
                        }
                    } else if icon_text_button(
                        ui,
                        &self.icons.curve,
                        "Crear automatización",
                        true,
                    )
                    .clicked()
                    {
                        let name = format!("{} · {}", slot.name, param.name);
                        let min = param.min;
                        let max = param.max;
                        let default = param.default;
                        let unit = param.unit.clone();
                        let value = param.value;
                        let mut created = None;
                        let result = self.history.edit("Crear automatización", |project| {
                            let id = project.ensure_automation_lane(
                                target, name, min, max, default, unit,
                            );
                            let samples_per_beat = project.sample_rate as f64 * 60.0
                                / project.tempo.bpm.max(1.0);
                            let end = (project.duration_samples() as f64
                                / samples_per_beat)
                                .max(4.0);
                            if let Some(lane) = project.automation_lane_mut(id)
                                && lane.points.is_empty()
                            {
                                lane.set_point(0.0, value);
                                lane.set_point(end, value);
                            }
                            created = Some(id);
                            Ok(())
                        });
                        if result.is_ok()
                            && let Some(id) = created
                        {
                            self.automation_editor_lane = Some(id);
                            self.automation_store.store(Arc::new(
                                self.history.project().automation.clone(),
                            ));
                        }
                    }
                }
                ui.separator();
                ui.label(
                    RichText::new("Presets")
                        .small()
                        .color(theme::TEXT_DIM),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.preset_name)
                            .hint_text("Nombre del preset")
                            .desired_width(180.0),
                    );
                    if icon_text_button(ui, &self.icons.preset_save, "Guardar preset", true)
                        .clicked()
                    {
                        self.save_preset(editor.target, &slot);
                    }
                });
                let presets = self.preset_files(&slot);
                if !presets.is_empty() {
                    let selected = self
                        .preset_choice
                        .clone()
                        .filter(|path| presets.contains(path))
                        .unwrap_or_else(|| presets[0].clone());
                    let selected_label = selected
                        .file_stem()
                        .and_then(|name| name.to_str())
                        .unwrap_or("preset")
                        .to_string();
                    let mut chosen = selected.clone();
                    egui::ComboBox::from_id_salt(("preset_choice", slot.id))
                        .selected_text(selected_label)
                        .show_ui(ui, |ui| {
                            for preset in &presets {
                                let label = preset
                                    .file_stem()
                                    .and_then(|name| name.to_str())
                                    .unwrap_or("preset");
                                ui.selectable_value(&mut chosen, preset.clone(), label);
                            }
                        });
                    self.preset_choice = Some(chosen.clone());
                    if icon_text_button(ui, &self.icons.preset_load, "Cargar preset", true)
                        .clicked()
                    {
                        self.load_preset(editor.target, &slot, &chosen);
                    }
                }
            });
        if !open {
            self.effect_editor = None;
        }
    }

    fn track_output_selector(
        &mut self,
        ui: &mut egui::Ui,
        track_id: klyntone_core::TrackId,
        output: Option<klyntone_core::TrackId>,
    ) {
        let project = self.history.project();
        let buses: Vec<(klyntone_core::TrackId, String)> = project
            .tracks
            .iter()
            .filter(|track| track.kind == TrackKind::Bus)
            .filter(|track| {
                track.id != track_id && !project.would_create_route_cycle(track_id, Some(track.id))
            })
            .map(|track| (track.id, track.name.clone()))
            .collect();
        let current_label = output
            .and_then(|id| project.track(id))
            .map(|track| track.name.clone())
            .unwrap_or_else(|| "Master".to_string());
        let mut chosen = output;
        ui.horizontal(|ui| {
            field_scope(ui);
            ui.label(
                RichText::new("Salida")
                    .font(theme::font_ui(12.0))
                    .color(theme::palette::N8),
            );
            let width = ui.available_width();
            let selected = elide_text(
                ui,
                &current_label,
                theme::font_ui_medium(14.0),
                (width - 34.0).max(8.0),
            );
            egui::ComboBox::from_id_salt(("track_output", track_id))
                .selected_text(selected)
                .width(width)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, None, "Master");
                    for (id, name) in &buses {
                        ui.selectable_value(&mut chosen, Some(*id), name);
                    }
                });
        });
        if chosen != output {
            let result = self.history.edit("Cambiar salida", |project| {
                project.set_track_output(track_id, chosen)
            });
            match result {
                Ok(()) => self.restart_audio_preserving_transport(),
                Err(error) => self.set_status(format!("Routing inválido: {error}")),
            }
        }
    }

    fn paint_master_meter(ui: &mut egui::Ui, peaks: (f32, f32)) {
        let width = ui.available_width().clamp(48.0, 160.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 18.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(4), theme::palette::N0);
        for (index, peak) in [peaks.0, peaks.1].into_iter().enumerate() {
            let y = rect.top() + 4.0 + index as f32 * 6.0;
            let bar = egui::Rect::from_min_size(
                egui::pos2(rect.left() + 4.0, y),
                egui::vec2((rect.width() - 10.0).max(8.0), 4.0),
            );
            painter.rect_filled(bar, CornerRadius::same(2), theme::palette::N2);
            let db = 20.0 * peak.max(1e-6).log10();
            let amount = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
            let filled =
                egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * amount, bar.height()));
            let color = if db > -6.0 {
                theme::palette::REC
            } else if db > -18.0 {
                theme::palette::WARNING
            } else {
                theme::palette::SUCCESS
            };
            painter.rect_filled(filled, CornerRadius::same(2), color);
        }
        painter.text(
            egui::pos2(rect.right() - 3.0, rect.bottom() + 1.0),
            egui::Align2::RIGHT_TOP,
            format!(
                "{:.0} / {:.0} dB",
                20.0 * peaks.0.max(1e-6).log10(),
                20.0 * peaks.1.max(1e-6).log10()
            ),
            theme::font_data(8.0),
            theme::palette::N7,
        );
    }

    fn setup_wine_prefix(&self) -> PathBuf {
        self.settings
            .windows_wine_prefix
            .clone()
            .unwrap_or_else(windows_bridge::default_wine_prefix)
    }

    fn refresh_setup_dependencies(&mut self) {
        let prefix = self.setup_wine_prefix();
        self.setup_dependencies = setup_check::detect(&prefix);
        self.setup_has_pacman = setup_check::pacman_available();
    }

    fn open_setup_check(&mut self) {
        self.refresh_setup_dependencies();
        self.show_setup_check = true;
    }

    fn start_setup_install(&mut self) {
        if self.setup_busy {
            return;
        }
        let plan = setup_check::build_install_plan(&self.setup_dependencies);
        if plan.is_empty() {
            self.set_status("No falta ninguna dependencia");
            return;
        }
        let prefix = self.setup_wine_prefix();
        if !self.setup_has_pacman {
            self.setup_output = setup_check::manual_commands(&self.setup_dependencies, &prefix);
            self.set_status("No se encontró pacman: instalá las dependencias a mano");
            return;
        }
        let (sender, receiver) = mpsc::channel();
        self.setup_rx = Some(receiver);
        self.setup_busy = true;
        self.setup_current_step = None;
        self.setup_results.clear();
        self.setup_output.clear();
        let spawned = std::thread::Builder::new()
            .name("klyntone-setup".to_string())
            .spawn(move || setup_check::run_install_plan(&plan, &prefix, &sender));
        if let Err(error) = spawned {
            self.setup_busy = false;
            self.setup_rx = None;
            self.set_status(format!("No se pudo iniciar la instalación: {error}"));
        }
    }

    fn poll_setup_check(&mut self, ctx: &egui::Context) {
        let Some(receiver) = self.setup_rx.take() else {
            return;
        };
        loop {
            match receiver.try_recv() {
                Ok(SetupMessage::StepStarted {
                    index,
                    total,
                    title,
                }) => {
                    self.setup_current_step = Some(format!("Paso {}/{total}: {title}", index + 1));
                }
                Ok(SetupMessage::StepFinished {
                    title,
                    success,
                    output,
                    ..
                }) => {
                    self.setup_results.push((title, success));
                    if !output.is_empty() {
                        if !self.setup_output.is_empty() {
                            self.setup_output.push('\n');
                        }
                        self.setup_output.push_str(&output);
                    }
                }
                Ok(SetupMessage::Finished { success }) => {
                    self.setup_busy = false;
                    self.setup_current_step = None;
                    self.refresh_setup_dependencies();
                    self.set_status(if success {
                        "Dependencias listas"
                    } else {
                        "La instalación no terminó bien: revisá el detalle"
                    });
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.setup_busy = false;
                    self.setup_current_step = None;
                    break;
                }
            }
        }
        if self.setup_busy {
            self.setup_rx = Some(receiver);
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    fn show_setup_check_window(&mut self, ctx: &egui::Context) {
        self.poll_setup_check(ctx);
        if !self.show_setup_check {
            return;
        }
        let mut open = self.show_setup_check;
        let mut install = false;
        let mut later = false;
        let mut never_show = false;
        let mut refresh = false;
        let missing = self
            .setup_dependencies
            .iter()
            .any(|dependency| dependency.status.is_missing());
        let all_installed = self
            .setup_dependencies
            .iter()
            .all(|dependency| dependency.status == DepStatus::Installed);
        let prefix = self.setup_wine_prefix();
        dialog_window("Configuración inicial")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size(egui::vec2(700.0, 600.0))
            .min_size(egui::vec2(560.0, 420.0))
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "Klyntone usa herramientas del sistema para plugins de Windows, \
                         fuentes y multimedia. Revisá qué falta y, si querés, instalalo ahora.",
                    )
                    .font(theme::font_ui(11.5))
                    .color(theme::palette::N7),
                );
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("setup_dependencies")
                    .max_height(300.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for dependency in &self.setup_dependencies {
                            let (chip_label, chip_icon, tone) = match dependency.status {
                                DepStatus::Installed => {
                                    ("OK", &self.icons.shield_check, ui_kit::ChipTone::Success)
                                }
                                DepStatus::Missing => {
                                    ("Falta", &self.icons.info, ui_kit::ChipTone::Warning)
                                }
                                DepStatus::Unknown => {
                                    ("Error", &self.icons.close, ui_kit::ChipTone::Danger)
                                }
                            };
                            let detail = if matches!(dependency.status, DepStatus::Unknown) {
                                dependency.status.label()
                            } else {
                                ""
                            };
                            dependency_card(
                                ui,
                                dependency.name,
                                dependency.description,
                                chip_icon,
                                chip_label,
                                tone,
                                detail,
                            );
                            ui.add_space(8.0);
                        }
                    });
                if all_installed {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui_kit::chip(ui, "OK", ui_kit::ChipTone::Success);
                        ui.label(
                            RichText::new("Todo listo: no falta nada.")
                                .font(theme::font_ui(11.5))
                                .color(theme::palette::SUCCESS),
                        );
                    });
                }
                if missing && !self.setup_has_pacman {
                    ui.add_space(6.0);
                    ui_kit::section_header(ui, "Instalación manual");
                    ui.label(
                        RichText::new(
                            "No se encontró pacman. Este asistente instala automáticamente en \
                             Arch, Manjaro y CachyOS; en esta distribución ejecutá estos \
                             comandos en una terminal:",
                        )
                        .font(theme::font_ui(11.5))
                        .color(theme::palette::WARNING),
                    );
                    let mut commands =
                        setup_check::manual_commands(&self.setup_dependencies, &prefix);
                    ui.scope(|ui| {
                        field_scope(ui);
                        ui.add(
                            egui::TextEdit::multiline(&mut commands)
                                .desired_width(f32::INFINITY)
                                .font(TextStyle::Monospace)
                                .interactive(false),
                        );
                    });
                }
                if self.setup_busy {
                    ui.add_space(6.0);
                    ui_kit::section_header(ui, "Instalando");
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new(
                                self.setup_current_step.as_deref().unwrap_or("Preparando…"),
                            )
                            .font(theme::font_ui(11.5))
                            .color(theme::palette::N8),
                        );
                    });
                }
                if !self.setup_results.is_empty() {
                    ui.add_space(6.0);
                    ui_kit::section_header(ui, "Resultado");
                    for (title, success) in &self.setup_results {
                        ui.horizontal(|ui| {
                            let (label, tone) = if *success {
                                ("OK", ui_kit::ChipTone::Success)
                            } else {
                                ("Falló", ui_kit::ChipTone::Danger)
                            };
                            ui_kit::chip(ui, label, tone);
                            ui.label(
                                RichText::new(title)
                                    .font(theme::font_ui(11.5))
                                    .color(theme::palette::N8),
                            );
                        });
                    }
                }
                if !self.setup_output.is_empty() {
                    ui.add_space(6.0);
                    ui_kit::section_header(ui, "Salida");
                    egui::ScrollArea::vertical()
                        .id_salt("setup_output")
                        .max_height(120.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(&self.setup_output)
                                    .monospace()
                                    .color(theme::palette::N8),
                            );
                        });
                }
                dialog_footer(ui, |ui| {
                    if ui
                        .add_enabled_ui(
                            missing && !self.setup_busy && self.setup_has_pacman,
                            |ui| {
                                ui_kit::button(
                                    ui,
                                    ui_kit::ButtonKind::Primary,
                                    "Instalar todo lo que falta",
                                )
                            },
                        )
                        .inner
                        .clicked()
                    {
                        install = true;
                    }
                    if icon_text_button(
                        ui,
                        &self.icons.refresh,
                        "Volver a comprobar",
                        !self.setup_busy,
                    )
                    .clicked()
                    {
                        refresh = true;
                    }
                    if ui_kit::button(ui, ui_kit::ButtonKind::Ghost, "Más tarde").clicked() {
                        later = true;
                    }
                    if ui_kit::button(ui, ui_kit::ButtonKind::Ghost, "No volver a mostrar")
                        .clicked()
                    {
                        never_show = true;
                    }
                });
            });
        self.show_setup_check = open;
        if refresh {
            self.refresh_setup_dependencies();
        }
        if later {
            self.show_setup_check = false;
        }
        if never_show {
            self.show_setup_check = false;
            self.settings.setup_dismissed = true;
            self.settings.save();
            self.set_status("No se volverá a mostrar la configuración inicial");
        }
        if install {
            self.start_setup_install();
        }
    }

    fn refresh_windows_bridge(&mut self) {
        let prefix = self
            .settings
            .windows_wine_prefix
            .clone()
            .unwrap_or_else(windows_bridge::default_wine_prefix);
        self.windows_bridge_status = windows_bridge::detect(&prefix);
        self.windows_fonts_count = windows_bridge::contar_fuentes_windows(&prefix);
        self.installed_windows_apps = windows_bridge::list_installed_apps(&prefix);
    }

    fn poll_windows_bridge(&mut self) {
        let Some(receiver) = &self.windows_bridge_rx else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(output)) => {
                self.windows_bridge_rx = None;
                self.windows_bridge_busy = false;
                if self.sync_rescan_pending {
                    self.sync_rescan_pending = false;
                    let before = self.sync_plugins_before;
                    self.rescan_plugins();
                    let discovered = self.plugins.len().saturating_sub(before);
                    self.sync_new_plugins = Some(discovered);
                    let summary = if output.is_empty() {
                        "Puentes sincronizados.".to_string()
                    } else {
                        output
                    };
                    self.windows_bridge_log = format!(
                        "{summary}\n{discovered} plugin(s) nuevo(s) detectado(s) al volver a escanear."
                    );
                    self.set_status(format!(
                        "Sincronización completada: {discovered} plugin(s) nuevo(s)"
                    ));
                } else {
                    self.windows_bridge_log = if output.is_empty() {
                        "Operación completada".to_string()
                    } else {
                        output
                    };
                }
                self.refresh_windows_bridge();
            }
            Ok(Err(error)) => {
                self.windows_bridge_rx = None;
                self.windows_bridge_busy = false;
                self.sync_rescan_pending = false;
                self.windows_bridge_log = error;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.windows_bridge_rx = None;
                self.windows_bridge_busy = false;
                self.sync_rescan_pending = false;
                self.windows_bridge_log =
                    "El proceso del puente terminó inesperadamente".to_string();
            }
        }
    }

    fn poll_app_launch(&mut self) {
        let Some(receiver) = &self.app_launch_rx else {
            return;
        };
        match receiver.try_recv() {
            Ok(result) => {
                self.app_launch_rx = None;
                self.launching_app = None;
                match result {
                    Ok(outcome) => {
                        self.windows_bridge_log = outcome.summary();
                        if outcome.still_running
                            && !self.running_apps.iter().any(|path| path == &outcome.app)
                        {
                            self.running_apps.push(outcome.app);
                        }
                    }
                    Err(error) => self.windows_bridge_log = error,
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.app_launch_rx = None;
                self.launching_app = None;
                self.windows_bridge_log =
                    "El proceso que abría la aplicación terminó inesperadamente".to_string();
            }
        }
    }

    fn poll_installer(&mut self) {
        let mut finished = None;
        loop {
            let message = match &self.installer_rx {
                Some(receiver) => match receiver.try_recv() {
                    Ok(message) => Some(message),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => {
                        self.installer_rx = None;
                        self.installer_busy = false;
                        self.installer_cancel = None;
                        self.installer_stage = None;
                        self.windows_bridge_log =
                            "El instalador terminó inesperadamente".to_string();
                        return;
                    }
                },
                None => return,
            };
            let Some(message) = message else {
                break;
            };
            match message {
                windows_bridge::InstallerMessage::Stage(stage) => {
                    self.installer_stage = Some(stage);
                    self.windows_bridge_log = stage.label().to_string();
                }
                windows_bridge::InstallerMessage::Finished(result) => {
                    finished = Some(result);
                    break;
                }
            }
        }
        let Some(result) = finished else {
            return;
        };
        self.installer_rx = None;
        self.installer_busy = false;
        self.installer_cancel = None;
        self.installer_stage = None;
        match result {
            Ok(outcome) => {
                let before = self.plugins.len();
                self.rescan_plugins();
                let discovered = self.plugins.len().saturating_sub(before);
                self.installer_new_plugins = Some(discovered);
                self.windows_bridge_log = outcome.summary();
                self.installer_outcome = Some(outcome);
                self.refresh_windows_bridge();
                self.set_status(format!(
                    "Instalador completado: {discovered} plugin(s) nuevo(s)"
                ));
            }
            Err(error) => {
                self.installer_outcome = None;
                self.installer_new_plugins = None;
                self.windows_bridge_log = error;
            }
        }
    }

    fn start_windows_installer(&mut self, installer: PathBuf) {
        if self.windows_bridge_busy || self.installer_busy || self.fonts_busy {
            return;
        }
        let prefix = self
            .settings
            .windows_wine_prefix
            .clone()
            .unwrap_or_else(windows_bridge::default_wine_prefix);
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::channel();
        self.installer_busy = true;
        self.installer_rx = Some(receiver);
        self.installer_cancel = Some(Arc::clone(&cancel));
        self.installer_stage = Some(windows_bridge::InstallerStage::Starting);
        self.installer_outcome = None;
        self.installer_new_plugins = None;
        self.windows_bridge_log =
            format!("Ejecutando instalador con Wine: {}", installer.display());
        self.settings.last_windows_installer = Some(installer.clone());
        self.settings.save();

        let spawned = std::thread::Builder::new()
            .name("klyntone-wine-installer".to_string())
            .spawn(move || {
                let mut on_stage = |stage| {
                    let _ = sender.send(windows_bridge::InstallerMessage::Stage(stage));
                };
                let result = windows_bridge::run_installer_with_cancel(
                    &installer,
                    &prefix,
                    &cancel,
                    &mut on_stage,
                );
                let _ = sender.send(windows_bridge::InstallerMessage::Finished(result));
            });
        if let Err(error) = spawned {
            self.installer_busy = false;
            self.installer_rx = None;
            self.installer_cancel = None;
            self.installer_stage = None;
            self.windows_bridge_log = format!("No se pudo iniciar el instalador: {error}");
        }
    }

    fn cancel_windows_installer(&mut self) {
        if let Some(cancel) = &self.installer_cancel {
            cancel.store(true, Ordering::Relaxed);
            self.windows_bridge_log = "Cancelando instalación…".to_string();
        }
    }

    fn poll_fonts_install(&mut self) {
        let Some(receiver) = &self.fonts_rx else {
            return;
        };
        match receiver.try_recv() {
            Ok(result) => {
                let success = result.is_ok();
                self.fonts_rx = None;
                self.fonts_busy = false;
                match &result {
                    Ok(output) => self.windows_bridge_log = output.clone(),
                    Err(error) => self.windows_bridge_log = error.clone(),
                }
                self.fonts_result = Some(result);
                self.refresh_windows_bridge();
                self.set_status(if success {
                    "Fuentes de Windows actualizadas"
                } else {
                    "No se pudieron instalar las fuentes de Windows"
                });
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.fonts_rx = None;
                self.fonts_busy = false;
                self.windows_bridge_log =
                    "La instalación de fuentes terminó inesperadamente".to_string();
            }
        }
    }

    fn start_windows_fonts_install(&mut self) {
        if self.fonts_busy || self.windows_bridge_busy || self.installer_busy {
            return;
        }
        let prefix = self
            .settings
            .windows_wine_prefix
            .clone()
            .unwrap_or_else(windows_bridge::default_wine_prefix);
        let (sender, receiver) = mpsc::channel();
        self.fonts_busy = true;
        self.fonts_rx = Some(receiver);
        self.fonts_result = None;
        self.windows_bridge_log =
            "Instalando fuentes de Windows (corefonts) con winetricks…".to_string();

        let spawned = std::thread::Builder::new()
            .name("klyntone-wine-fonts".to_string())
            .spawn(move || {
                let _ = sender.send(windows_bridge::instalar_fuentes_windows(&prefix));
            });
        if let Err(error) = spawned {
            self.fonts_busy = false;
            self.fonts_rx = None;
            self.windows_bridge_log =
                format!("No se pudo iniciar la instalación de fuentes: {error}");
        }
    }

    fn start_windows_app(&mut self, app: PathBuf) {
        if self.launching_app.is_some() || self.fonts_busy {
            return;
        }
        let prefix = self
            .settings
            .windows_wine_prefix
            .clone()
            .unwrap_or_else(windows_bridge::default_wine_prefix);
        let display = app
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("la aplicación")
            .to_string();
        let (sender, receiver) = mpsc::channel();
        self.launching_app = Some(app.clone());
        self.app_launch_rx = Some(receiver);
        self.windows_bridge_log = format!("Abriendo «{display}» con Wine…");
        let spawned = std::thread::Builder::new()
            .name("klyntone-wine-app".to_string())
            .spawn(move || {
                let _ = sender.send(windows_bridge::run_windows_app(&app, &prefix));
            });
        if let Err(error) = spawned {
            self.launching_app = None;
            self.app_launch_rx = None;
            self.windows_bridge_log = format!("No se pudo iniciar el lanzador de Wine: {error}");
        }
    }

    fn start_windows_bridge_install(&mut self) {
        if self.windows_bridge_busy || self.installer_busy || self.fonts_busy {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        self.windows_bridge_busy = true;
        self.windows_bridge_rx = Some(receiver);
        self.windows_bridge_log = "Instalando yabridge y Wine…".to_string();
        std::thread::spawn(move || {
            let _ = sender.send(windows_bridge::install_bridge());
        });
    }

    fn start_windows_bridge_add(&mut self, directory: PathBuf) {
        if self.windows_bridge_busy || self.installer_busy || self.fonts_busy {
            return;
        }
        let prefix = self
            .settings
            .windows_wine_prefix
            .clone()
            .unwrap_or_else(windows_bridge::default_wine_prefix);
        let (sender, receiver) = mpsc::channel();
        self.windows_bridge_busy = true;
        self.windows_bridge_rx = Some(receiver);
        self.windows_bridge_log = format!("Agregando {}…", directory.display());
        std::thread::spawn(move || {
            let _ = sender.send(windows_bridge::add_plugin_dir(&prefix, &directory));
        });
    }

    fn start_windows_bridge_sync(&mut self) {
        if self.windows_bridge_busy || self.installer_busy || self.fonts_busy {
            return;
        }
        let prefix = self
            .settings
            .windows_wine_prefix
            .clone()
            .unwrap_or_else(windows_bridge::default_wine_prefix);
        let (sender, receiver) = mpsc::channel();
        self.windows_bridge_busy = true;
        self.windows_bridge_rx = Some(receiver);
        self.sync_rescan_pending = false;
        self.sync_new_plugins = None;
        self.windows_bridge_log = "Sincronizando puentes de plugins…".to_string();
        std::thread::spawn(move || {
            let _ = sender.send(windows_bridge::sync(&prefix));
        });
    }

    /// Runs `yabridgectl sync` and then rescans, reporting how many new plugins
    /// appeared.  This is the "Ya descargué el contenido" flow after a content
    /// manager downloaded sample libraries.
    fn start_windows_bridge_sync_and_scan(&mut self) {
        if self.windows_bridge_busy
            || self.installer_busy
            || self.fonts_busy
            || self.launching_app.is_some()
        {
            return;
        }
        let prefix = self
            .settings
            .windows_wine_prefix
            .clone()
            .unwrap_or_else(windows_bridge::default_wine_prefix);
        let (sender, receiver) = mpsc::channel();
        self.windows_bridge_busy = true;
        self.windows_bridge_rx = Some(receiver);
        self.sync_rescan_pending = true;
        self.sync_plugins_before = self.plugins.len();
        self.sync_new_plugins = None;
        self.windows_bridge_log = "Sincronizando puentes y escaneando plugins nuevos…".to_string();
        std::thread::spawn(move || {
            let _ = sender.send(windows_bridge::sync(&prefix));
        });
    }

    fn show_missing_uhe_data_window(&mut self, ctx: &egui::Context) {
        let Some(slot_id) = self.missing_uhe_data else {
            return;
        };
        let mut open = true;
        let mut chosen = None;
        let mut cancel = false;
        dialog_window("Datos de u-he faltantes")
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(
                    "Zebralette y Zebra2 no incluyen su base de datos dentro del DLL: necesitan la carpeta Zebra2.data.",
                );
                ui.label(
                    RichText::new(
                        "Instalá el paquete gratuito oficial de Zebralette/Zebra2 o elegí una carpeta Zebra2.data existente.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                );
                ui.label(
                    RichText::new(
                        "Klyntone la enlazará en ~/Documentos/u-he/Zebra2.data, que Wine ve como C:\\users\\<usuario>\\Documents\\u-he\\Zebra2.data.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                );
                dialog_footer(ui, |ui| {
                    if ui_kit::button(
                        ui,
                        ui_kit::ButtonKind::Primary,
                        "Elegir carpeta Zebra2.data…",
                    )
                    .clicked()
                    {
                        chosen = rfd::FileDialog::new().pick_folder();
                    }
                    if ui_kit::button(
                        ui,
                        ui_kit::ButtonKind::Secondary,
                        "Abrir página de descarga",
                    )
                    .clicked()
                    {
                        let _ = std::process::Command::new("xdg-open")
                            .arg("https://u-he.com/products/zebralette/")
                            .spawn();
                    }
                    if ui_kit::button(ui, ui_kit::ButtonKind::Secondary, "Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });
        if cancel || !open {
            self.missing_uhe_data = None;
            return;
        }
        if let Some(folder) = chosen {
            let source = if folder
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case("Zebra2.data"))
            {
                folder
            } else {
                folder.join("Zebra2.data")
            };
            if !source.is_dir() {
                self.set_status("La carpeta elegida no contiene Zebra2.data");
                return;
            }
            let target = uhe_data_target();
            if target.exists() {
                let _ = std::fs::remove_dir_all(&target);
                let _ = std::fs::remove_file(&target);
            }
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match crate::platform::symlink_dir(&source, &target) {
                Ok(()) => {
                    self.missing_uhe_data = None;
                    self.open_native_editor(slot_id);
                }
                Err(error) => self.set_status(format!("No se pudo enlazar Zebra2.data: {error}")),
            }
        }
    }

    fn show_windows_bridge_window(&mut self, ctx: &egui::Context) {
        // Windows loads the plugins natively: no bridge panel and no yabridge
        // input warning.
        if !crate::platform::bridge_supported() || !self.show_windows_bridge {
            return;
        }
        self.poll_windows_bridge();
        self.poll_installer();
        self.poll_fonts_install();
        self.poll_app_launch();
        if self.windows_bridge_busy
            || self.installer_busy
            || self.fonts_busy
            || self.launching_app.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        let mut open = self.show_windows_bridge;
        let common_dirs = windows_bridge::common_windows_plugin_dirs();
        let installed_apps = self.installed_windows_apps.clone();
        let bridge_prefix = self
            .settings
            .windows_wine_prefix
            .clone()
            .unwrap_or_else(windows_bridge::default_wine_prefix);
        let plugin_names: Vec<String> = self
            .plugins
            .iter()
            .map(|plugin| plugin.name.clone())
            .collect();
        let missing_content =
            windows_bridge::missing_content_warning(&plugin_names, &bridge_prefix);
        dialog_window("Puente Windows VST (yabridge)")
            .open(&mut open)
            .default_size(egui::vec2(900.0, 760.0))
            .min_size(egui::vec2(600.0, 440.0))
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "Ejecutá plugins VST de Windows dentro de Klyntone mediante yabridge y Wine.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                );
                ui.horizontal_wrapped(|ui| {
                    if self.windows_bridge_status.runtime.is_some()
                        || self.windows_bridge_status.yabridgectl.is_some()
                    {
                        ui.label(
                            RichText::new(format!(
                                "yabridge {}",
                                self.windows_bridge_status
                                    .version
                                    .as_deref()
                                    .unwrap_or("instalado")
                            ))
                            .small()
                            .color(theme::palette::SUCCESS),
                        );
                    } else {
                        ui.label(
                            RichText::new("yabridge no instalado")
                                .small()
                                .color(theme::palette::DANGER),
                        );
                    }
                    if let Some(wine) = &self.windows_bridge_status.wine {
                        ui.label(RichText::new(wine).small().color(theme::TEXT_DIM));
                    }
                });
                let input_warning = windows_bridge::bridge_input_warning(&self.windows_bridge_status)
                    .filter(|warning| {
                        self.settings.bridge_input_warning_dismissed.as_deref()
                            != Some(warning.signature.as_str())
                    });
                if let Some(warning) = input_warning {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(&warning.message)
                            .small()
                            .color(theme::palette::WARNING),
                    );
                    if ui.small_button("Ocultar aviso").clicked() {
                        self.settings.bridge_input_warning_dismissed = Some(warning.signature);
                        self.settings.save();
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Prefijo Wine: {}",
                            self.windows_bridge_status.wine_prefix.display()
                        ))
                        .small()
                        .color(theme::TEXT_DIM),
                    );
                    if ui.small_button("Cambiar…").clicked()
                        && let Some(directory) = rfd::FileDialog::new().pick_folder()
                    {
                        self.settings.windows_wine_prefix = Some(directory.clone());
                        self.settings.save();
                        self.refresh_windows_bridge();
                        self.set_status("Prefijo Wine guardado; reiniciá Klyntone para aplicarlo");
                    }
                });
                if let Some(vst2) = &self.windows_bridge_status.vst2_dir {
                    ui.label(
                        RichText::new(format!("Puentes VST2: {}", vst2.display()))
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                }
                if let Some(vst3) = &self.windows_bridge_status.vst3_dir {
                    ui.label(
                        RichText::new(format!("Puentes VST3: {}", vst3.display()))
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                }
                ui.horizontal(|ui| {
                    if (self.windows_bridge_status.yabridgectl.is_none()
                        || self.windows_bridge_status.wine.is_none())
                        && icon_text_button(
                            ui,
                            &self.icons.download,
                            "Instalar yabridge + Wine",
                            true,
                        )
                        .clicked()
                    {
                        self.start_windows_bridge_install();
                    }
                    if icon_text_button(
                        ui,
                        &self.icons.folder,
                        "Agregar carpeta de plugins…",
                        true,
                    )
                    .clicked()
                        && let Some(directory) = rfd::FileDialog::new().pick_folder()
                    {
                        self.start_windows_bridge_add(directory);
                    }
                    if icon_text_button(ui, &self.icons.refresh, "Sincronizar puentes", true)
                        .clicked()
                    {
                        self.start_windows_bridge_sync();
                    }
                    if icon_text_button(ui, &self.icons.refresh, "Escanear plugins", true)
                        .clicked()
                    {
                        self.rescan_plugins();
                    }
                });
                ui.separator();
                ui.heading("Fuentes de Windows");
                ui.horizontal_wrapped(|ui| {
                    if self.windows_fonts_count > 0 {
                        ui.label(
                            RichText::new(format!(
                                "Fuentes instaladas: {} archivo(s) en el prefijo",
                                self.windows_fonts_count
                            ))
                            .small()
                            .color(theme::palette::SUCCESS),
                        );
                    } else {
                        ui.label(
                            RichText::new("Fuentes de Windows faltantes")
                                .small()
                                .color(theme::palette::DANGER),
                        );
                    }
                    let can_install_fonts = !self.fonts_busy
                        && !self.windows_bridge_busy
                        && !self.installer_busy;
                    if ui
                        .add_enabled(
                            can_install_fonts,
                            egui::Button::new("Instalar fuentes (corefonts)"),
                        )
                        .clicked()
                    {
                        self.start_windows_fonts_install();
                    }
                    if self.fonts_busy {
                        ui.spinner();
                        ui.label(RichText::new("Instalando con winetricks…").small());
                    }
                });
                ui.label(
                    RichText::new(
                        "Si el texto de un instalador o de una app de Windows se ve incompleto (letras faltantes o cuadros), casi siempre son las fuentes: instalalas acá.",
                    )
                    .small()
                    .color(theme::palette::WARNING),
                );
                ui.label(
                    RichText::new(
                        "Después de instalar, cerrá y volvé a abrir la app del plugin (por ej. Spitfire) para que use las fuentes nuevas.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                );
                if let Some(result) = &self.fonts_result {
                    let (text, color) = match result {
                        Ok(output) => (
                            output.lines().next().unwrap_or("Fuentes instaladas"),
                            theme::palette::SUCCESS,
                        ),
                        Err(error) => (
                            error
                                .lines()
                                .next()
                                .unwrap_or("No se pudieron instalar las fuentes"),
                            theme::palette::DANGER,
                        ),
                    };
                    ui.label(RichText::new(text).small().color(color));
                }
                ui.separator();
                ui.heading("Instalar instalador de Windows");
                ui.label(
                    RichText::new(
                        "Elegí el instalador .exe o .msi que descargaste (Spitfire Audio, Kontakt, LABS…). Klyntone lo ejecuta con Wine en el prefijo de arriba, agrega las carpetas VST3 nuevas, sincroniza yabridge y vuelve a escanear los plugins.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                );
                ui.label(
                    RichText::new(
                        "Aviso: la mayoría de estas librerías instalan además un gestor propietario (Spitfire Audio App, Native Access) que descarga el contenido con una cuenta. Klyntone solo ejecuta el instalador y puentea los VST3 resultantes.",
                    )
                    .small()
                    .color(theme::palette::WARNING),
                );
                let selected_installer = self.settings.last_windows_installer.clone();
                ui.horizontal(|ui| {
                    if ui.button("Elegir instalador (.exe/.msi)…").clicked()
                        && let Some(file) = rfd::FileDialog::new()
                            .add_filter("Instaladores de Windows", &["exe", "msi", "bat", "cmd"])
                            .pick_file()
                    {
                        self.settings.last_windows_installer = Some(file);
                        self.settings.save();
                        self.installer_outcome = None;
                        self.installer_new_plugins = None;
                    }
                    match &selected_installer {
                        Some(installer) => {
                            ui.label(
                                installer
                                    .file_name()
                                    .and_then(|name| name.to_str())
                                    .unwrap_or("instalador"),
                            );
                        }
                        None => {
                            ui.label(
                                RichText::new("Ningún instalador elegido")
                                    .small()
                                    .color(theme::TEXT_DIM),
                            );
                        }
                    }
                });
                if let Some(hint) = selected_installer
                    .as_deref()
                    .and_then(windows_bridge::content_manager_hint)
                {
                    ui.label(
                        RichText::new(hint)
                            .small()
                            .color(theme::palette::WARNING),
                    );
                }
                ui.horizontal(|ui| {
                    let prefix = self
                        .settings
                        .windows_wine_prefix
                        .clone()
                        .unwrap_or_else(windows_bridge::default_wine_prefix);
                    ui.label(
                        RichText::new(format!("Se instalará en: {}", prefix.display()))
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                    let can_install = selected_installer.is_some()
                        && !self.installer_busy
                        && !self.windows_bridge_busy;
                    if ui
                        .add_enabled(can_install, egui::Button::new("Instalar con Wine"))
                        .clicked()
                        && let Some(installer) = selected_installer.clone()
                    {
                        self.start_windows_installer(installer);
                    }
                    if self.installer_busy && ui.button("Cancelar instalación").clicked() {
                        self.cancel_windows_installer();
                    }
                });
                if self.installer_busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new(
                                self.installer_stage
                                    .map(windows_bridge::InstallerStage::label)
                                    .unwrap_or("Ejecutando instalador…"),
                            )
                            .small(),
                        );
                    });
                }
                if let Some(outcome) = &self.installer_outcome {
                    ui.label(
                        RichText::new(format!(
                            "Instalador terminado (código {}).",
                            outcome.exit_code
                        ))
                        .small()
                        .color(theme::palette::SUCCESS),
                    );
                    match &outcome.bridge_sync {
                        windows_bridge::BridgeSync::Failed(error) => {
                            ui.label(
                                RichText::new(format!(
                                    "El instalador terminó, pero yabridgectl sync falló: {error}"
                                ))
                                .small()
                                .color(theme::palette::DANGER),
                            );
                        }
                        windows_bridge::BridgeSync::NotInstalled => {
                            ui.label(
                                RichText::new(
                                    "El instalador terminó, pero yabridgectl no está instalado: no se crearon puentes.",
                                )
                                .small()
                                .color(theme::palette::DANGER),
                            );
                        }
                        windows_bridge::BridgeSync::Synced(_) => {}
                    }
                }
                if let Some(count) = self.installer_new_plugins {
                    let message = if count == 0 {
                        "No aparecieron plugins nuevos. Revisá que el VST3 se haya instalado y volvé a sincronizar.".to_string()
                    } else {
                        format!("{count} plugin(s) nuevo(s) detectado(s) después de sincronizar.")
                    };
                    ui.label(
                        RichText::new(message)
                            .small()
                            .color(theme::palette::SUCCESS),
                    );
                }
                ui.separator();
                ui.heading("Aplicaciones de Windows instaladas");
                if installed_apps.is_empty() {
                    ui.label(
                        RichText::new(
                            "No se encontraron aplicaciones instaladas en el prefijo Wine.",
                        )
                        .small()
                        .color(theme::TEXT_DIM),
                    );
                } else {
                    for app in &installed_apps {
                        ui.horizontal(|ui| {
                            ui.label(app.name.as_str());
                            let running = self.running_apps.iter().any(|path| path == &app.path);
                            let launching =
                                self.launching_app.as_deref() == Some(app.path.as_path());
                            if running {
                                ui.label(
                                    RichText::new("Ejecutando…")
                                        .small()
                                        .color(theme::palette::SUCCESS),
                                );
                            } else if launching {
                                ui.spinner();
                                ui.label(
                                    RichText::new("Iniciando…")
                                        .small()
                                        .color(theme::ACCENT_WARM),
                                );
                            } else if ui.button("Abrir").clicked() {
                                self.start_windows_app(app.path.clone());
                            }
                        });
                        ui.label(
                            RichText::new(app.path.display().to_string())
                                .small()
                                .color(theme::TEXT_DIM),
                        );
                    }
                }
                ui.label(
                    RichText::new(
                        "Algunas librerías (Spitfire BBC SO, LABS, Kontakt) instalan una aplicación gestora: abrila, iniciá sesión y descargá el contenido; después volvé y pulsá Sincronizar y escanear.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                );
                if let Some(warning) = &missing_content {
                    ui.label(
                        RichText::new(warning)
                            .small()
                            .color(theme::palette::WARNING),
                    );
                }
                ui.horizontal(|ui| {
                    let can_sync = !self.windows_bridge_busy
                        && !self.installer_busy
                        && !self.fonts_busy
                        && self.launching_app.is_none();
                    if ui
                        .add_enabled(
                            can_sync,
                            egui::Button::new(
                                "Ya descargué el contenido: sincronizar y escanear",
                            ),
                        )
                        .clicked()
                    {
                        self.start_windows_bridge_sync_and_scan();
                    }
                });
                if let Some(count) = self.sync_new_plugins {
                    let message = if count == 0 {
                        "No aparecieron plugins nuevos. Verificá que la descarga haya terminado y volvé a intentarlo."
                            .to_string()
                    } else {
                        format!("{count} plugin(s) nuevo(s) detectado(s) después de sincronizar.")
                    };
                    ui.label(
                        RichText::new(message)
                            .small()
                            .color(theme::palette::SUCCESS),
                    );
                }
                if self.windows_bridge_busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(&self.windows_bridge_log).small());
                    });
                }
                ui.separator();
                ui.heading("Carpetas configuradas");
                if self.windows_bridge_status.plugin_dirs.is_empty() {
                    ui.label(
                        RichText::new("Todavía no agregaste carpetas de plugins Windows.")
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                } else {
                    for directory in &self.windows_bridge_status.plugin_dirs {
                        ui.label(directory.display().to_string());
                    }
                }
                ui.separator();
                ui.heading("Carpetas detectadas");
                if common_dirs.is_empty() {
                    ui.label(
                        RichText::new("No se encontraron carpetas típicas de VST de Windows.")
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                } else {
                    egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                        for directory in &common_dirs {
                            ui.horizontal(|ui| {
                                ui.label(directory.display().to_string());
                                if ui.small_button("Agregar").clicked() {
                                    self.start_windows_bridge_add(directory.clone());
                                }
                            });
                        }
                    });
                }
                ui.separator();
                ui.label(
                    RichText::new(
                        "Los plugins de 32 bits requieren wine32/multilib. yabridge puede tardar varios segundos por plugin.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                );
                if !self.windows_bridge_log.is_empty() {
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .max_height(150.0)
                        .show(ui, |ui| {
                            ui.monospace(&self.windows_bridge_log);
                        });
                }
            });
        self.show_windows_bridge = open;
    }

    fn show_catalog_window(&mut self, ctx: &egui::Context) {
        if !self.show_catalog_window {
            return;
        }
        if !self.catalog_sampler_checked {
            self.catalog_sfizz_present = catalog::sfizz_detected();
            self.catalog_sampler_checked = true;
        }
        let mut open = self.show_catalog_window;
        dialog_window("Catálogo de plugins open source")
            .open(&mut open)
            .default_size(egui::vec2(760.0, 560.0))
            .min_size(egui::vec2(560.0, 360.0))
            .show(ctx, |ui| {
                self.show_catalog(ui);
            });
        self.show_catalog_window = open;
        if self.catalog_busy {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    fn show_plugins_tab(&mut self, ui: &mut egui::Ui) {
        self.poll_catalog_install();
        if self.catalog_busy {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        let mut rescan = false;
        ui.horizontal_wrapped(|ui| {
            if panel_icon_text_button(ui, &self.icons.puzzle, "Catálogo de plugins…", true)
                .clicked()
            {
                self.show_catalog_window = true;
            }
            if crate::platform::bridge_supported()
                && panel_icon_text_button(ui, &self.icons.plug_bridge, "Puente Windows VST…", true)
                    .clicked()
            {
                self.show_windows_bridge = true;
                self.refresh_windows_bridge();
            }
            if self.catalog_busy {
                ui.spinner();
            }
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if panel_icon_text_button(ui, &self.icons.refresh, "Reescanear", true).clicked() {
                rescan = true;
            }
            ui.label(
                RichText::new(format!("{} plugins", self.plugins.len()))
                    .font(theme::font_data(10.5))
                    .color(theme::palette::N7),
            );
            if self.plugin_render_in_flight {
                ui.spinner();
                ui.label(
                    RichText::new("procesando…")
                        .font(theme::font_ui(11.0))
                        .color(theme::palette::WARNING),
                );
            }
        });
        if let Some(error) = &self.plugins_error {
            ui.colored_label(theme::palette::DANGER, error);
        }
        ui.add_space(8.0);
        ui_kit::section_header(ui, "Master FX");
        let master_effects = self.history.project().master_effects.clone();
        let mut master_action = None;
        if master_effects.is_empty() {
            ui.label(
                RichText::new("Sin plugins en el master")
                    .font(theme::font_ui(11.0))
                    .color(theme::palette::N7),
            );
        }
        for slot in &master_effects {
            ui.horizontal(|ui| {
                let mut bypassed = slot.bypassed;
                if toggle_switch(ui, &mut bypassed).changed() {
                    master_action = Some(MasterAction::Toggle(slot.id, bypassed));
                }
                let format = format!("{:?}", slot.format);
                let format_width = ui
                    .painter()
                    .layout_no_wrap(format.clone(), theme::font_data(10.0), theme::palette::N7)
                    .size()
                    .x;
                let name_max = (ui.available_width() - format_width - 27.0 - 24.0).max(24.0);
                let name = elide_text(ui, &slot.name, theme::font_ui(12.0), name_max);
                ui.label(
                    RichText::new(name)
                        .font(theme::font_ui(12.0))
                        .color(theme::palette::N8),
                )
                .on_hover_text(&slot.name);
                ui.label(
                    RichText::new(format)
                        .font(theme::font_data(10.0))
                        .color(theme::palette::N7),
                );
                if icon_button(
                    ui,
                    &self.icons.close,
                    11.0,
                    theme::palette::N7,
                    "Quitar del master",
                )
                .clicked()
                {
                    master_action = Some(MasterAction::Remove(slot.id));
                }
            });
            let path = slot.path.display().to_string();
            let path = elide_text(ui, &path, theme::font_data(10.0), ui.available_width());
            ui.label(
                RichText::new(path)
                    .font(theme::font_data(10.0))
                    .color(theme::palette::N7),
            )
            .on_hover_text(slot.path.display().to_string());
        }
        if let Some(index) = self.selected_plugin
            && let Some(plugin) = self.plugins.get(index)
            && !plugin.is_instrument
            && matches!(
                plugin.format,
                PluginFormat::Vst2 | PluginFormat::Vst3 | PluginFormat::Lv2
            )
            && panel_button(
                ui,
                ui_kit::ButtonKind::Secondary,
                "Añadir plugin seleccionado al master",
            )
            .clicked()
        {
            master_action = Some(MasterAction::Add(plugin.clone()));
        }
        if let Some(action) = master_action {
            self.apply_master_action(action);
        }
        ui.add_space(8.0);
        let plugins = self.plugins.clone();
        let clip_selected = self.timeline.selected_clip.is_some();
        let mut apply_plugin = None;
        let mut empty_action = false;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if plugins.is_empty()
                    && empty_state(
                        ui,
                        Some(&self.icons.volume),
                        "Sin plugins",
                        "Escaneá los plugins instalados o abrí el catálogo recomendado.",
                        Some("Reescanear"),
                    )
                {
                    empty_action = true;
                }
                for (index, plugin) in plugins.iter().enumerate() {
                    let selected = self.selected_plugin == Some(index);
                    let response = plugin_list_row(
                        ui,
                        if plugin.is_instrument {
                            &self.icons.piano
                        } else {
                            &self.icons.puzzle
                        },
                        &plugin.name,
                        plugin.format_label(),
                        plugin.is_instrument,
                        selected,
                    );
                    if response.clicked() {
                        self.selected_plugin = Some(index);
                    }
                    if selected {
                        Frame::new()
                            .fill(theme::palette::N3)
                            .corner_radius(CornerRadius::same(theme::radius::CONTROL))
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                let path = plugin.path.display().to_string();
                                let path = elide_text(
                                    ui,
                                    &path,
                                    theme::font_data(10.0),
                                    ui.available_width(),
                                );
                                ui.label(
                                    RichText::new(path)
                                        .font(theme::font_data(10.0))
                                        .color(theme::palette::N7),
                                )
                                .on_hover_text(plugin.path.display().to_string());
                                if plugin.is_instrument {
                                    ui.label(
                                        RichText::new(
                                            "Instrumento virtual: usá Piano roll para programarlo.",
                                        )
                                        .font(theme::font_ui(11.0))
                                        .color(theme::palette::WARNING),
                                    );
                                } else if matches!(
                                    plugin.format,
                                    PluginFormat::Vst2 | PluginFormat::Vst3
                                ) {
                                    let enabled =
                                        clip_selected && !self.plugin_render_in_flight;
                                    let clicked = ui
                                        .add_enabled_ui(enabled, |ui| {
                                            panel_button(
                                                ui,
                                                ui_kit::ButtonKind::Secondary,
                                                "Aplicar al clip seleccionado",
                                            )
                                        })
                                        .inner
                                        .on_hover_text(
                                            "Renderiza el clip a través del plugin y crea una nueva versión",
                                        )
                                        .clicked();
                                    if clicked {
                                        apply_plugin = Some(plugin.clone());
                                    }
                                } else {
                                    ui.label(
                                        RichText::new("Hosting CLAP/LV2 pendiente para F4.")
                                            .font(theme::font_ui(11.0))
                                            .color(theme::palette::N7),
                                    );
                                }
                            });
                    }
                }
            });
        if empty_action {
            rescan = true;
        }
        if rescan {
            self.rescan_plugins();
        }
        if let Some(plugin) = apply_plugin {
            self.apply_plugin_to_selected_clip(plugin);
        }
    }

    fn show_timeline(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(theme::BG_DARKEST))
            .show(ui, |ui| {
                let playhead = self.playhead_samples();
                let actions = {
                    let project = self.history.project();
                    TimelineWidget {
                        project,
                        state: &mut self.timeline,
                        waveforms: &self.peaks,
                        video_thumbnails: &self.video_thumbnails,
                        icons: &self.icons,
                        playhead,
                        recording: self.recording,
                    }
                    .show(ui)
                    .actions
                };
                for action in actions {
                    self.apply_timeline_action(action);
                }
            });
    }

    fn apply_timeline_action(&mut self, action: TimelineAction) {
        match action {
            TimelineAction::Seek(sample) => {
                if let Some(handle) = &self.handle {
                    handle.seek_samples(sample.max(0));
                }
            }
            TimelineAction::SelectTrack(track) => {
                self.timeline.selected_track = track;
            }
            TimelineAction::SelectClip(clip) => {
                self.timeline.selected_clip = clip;
                if clip.is_some() {
                    self.timeline.selected_midi = None;
                }
            }
            TimelineAction::ToggleMute(track_id) => {
                let _ = self.history.edit("Mute", |project| {
                    if let Some(track) = project.track_mut(track_id) {
                        track.muted = !track.muted;
                    }
                    Ok(())
                });
                self.rebuild_snapshot();
            }
            TimelineAction::ToggleSolo(track_id) => {
                let _ = self.history.edit("Solo", |project| {
                    if let Some(track) = project.track_mut(track_id) {
                        track.solo = !track.solo;
                    }
                    Ok(())
                });
                self.rebuild_snapshot();
            }
            TimelineAction::ToggleArm(track_id) => {
                let _ = self.history.edit("Arm", |project| {
                    if let Some(track) = project.track_mut(track_id) {
                        track.armed = !track.armed;
                    }
                    Ok(())
                });
            }
            TimelineAction::AddTrack {
                kind,
                after_selected,
            } => self.add_track(kind, after_selected),
            TimelineAction::RenameTrack { track } => self.begin_rename_track(track),
            TimelineAction::DuplicateTrack { track } => self.duplicate_track(track),
            TimelineAction::DeleteTrack { track } => self.request_delete_track(track),
            TimelineAction::MoveTrack { track, delta } => self.move_track(track, delta),
            TimelineAction::SetTrackColor { track, color } => {
                self.set_track_color(track, color);
            }
            TimelineAction::ResizeTrack { track, height } => {
                let result = self.history.edit("Altura de pista", |project| {
                    resize_track_in_project(project, track, height)
                });
                if let Err(error) = result {
                    self.set_status(format!("No se pudo cambiar la altura: {error}"));
                }
            }
            TimelineAction::SetWaveformScale { track, scale } => {
                let result = self.history.edit("Amplitud de onda", |project| {
                    if let Some(track) = project.track_mut(track) {
                        track.set_waveform_scale(scale);
                    }
                    Ok(())
                });
                if let Err(error) = result {
                    self.set_status(format!(
                        "No se pudo cambiar la amplitud de la onda: {error}"
                    ));
                }
            }
            TimelineAction::SetClipEnvelopes {
                track,
                clip,
                volume,
                pan,
            } => {
                let result = self.history.edit("Envolvente de clip", |project| {
                    let edited = project
                        .clip_mut(track, clip)
                        .ok_or(ProjectError::ClipNotFound(clip))?;
                    edited.set_volume_envelope(volume);
                    edited.set_pan_envelope(pan);
                    Ok(())
                });
                if let Err(error) = result {
                    self.set_status(format!("No se pudo editar la envolvente: {error}"));
                }
                self.rebuild_snapshot();
            }
            TimelineAction::OpenTrackEditor { track } => {
                self.timeline.selected_track = Some(track);
                self.open_piano_roll_for_track(track);
            }
            TimelineAction::MoveClip {
                track,
                clip,
                new_start,
            } => {
                let result = self.history.edit("Mover clip", |project| {
                    project.move_clip(track, clip, new_start)
                });
                if let Err(error) = result {
                    self.set_status(format!("No se pudo mover: {error}"));
                }
                self.rebuild_snapshot();
            }
            TimelineAction::TrimClipStart {
                track,
                clip,
                new_start,
            } => {
                let result = self.history.edit("Recortar clip", |project| {
                    project.trim_clip_start(track, clip, new_start)
                });
                if let Err(error) = result {
                    self.set_status(format!("No se pudo recortar: {error}"));
                }
                self.rebuild_snapshot();
            }
            TimelineAction::TrimClipEnd {
                track,
                clip,
                new_end,
            } => {
                let result = self.history.edit("Recortar clip", |project| {
                    project.trim_clip_end(track, clip, new_end)
                });
                if let Err(error) = result {
                    self.set_status(format!("No se pudo recortar: {error}"));
                }
                self.rebuild_snapshot();
            }
            TimelineAction::TrimMidiClipStart {
                track,
                clip,
                new_start,
            } => {
                let result = self.history.edit("Recortar clip MIDI", |project| {
                    project.trim_midi_clip_start(track, clip, new_start)
                });
                if let Err(error) = result {
                    self.set_status(format!("No se pudo recortar el clip MIDI: {error}"));
                }
                self.rebuild_snapshot();
            }
            TimelineAction::TrimMidiClipEnd {
                track,
                clip,
                new_end,
            } => {
                let result = self.history.edit("Recortar clip MIDI", |project| {
                    project.trim_midi_clip_end(track, clip, new_end)
                });
                if let Err(error) = result {
                    self.set_status(format!("No se pudo recortar el clip MIDI: {error}"));
                }
                self.rebuild_snapshot();
            }
            TimelineAction::DeleteClip { track, clip } => {
                let result = self.history.edit("Eliminar clip", |project| {
                    project.remove_clip(track, clip)?;
                    Ok(())
                });
                if result.is_ok() {
                    self.timeline.selected_clip = None;
                    self.rebuild_snapshot();
                }
            }
            TimelineAction::SelectMidiClip(selection) => {
                self.timeline.selected_midi = selection;
                if selection.is_some() {
                    self.timeline.selected_clip = None;
                }
            }
            TimelineAction::OpenClip { track, clip } => {
                self.timeline.selected_track = Some(track);
                self.timeline.selected_clip = Some((track, clip));
                self.timeline.selected_midi = None;
                self.inspector_tab = InspectorTab::Inspector;
                let is_video = self
                    .history
                    .project()
                    .track(track)
                    .is_some_and(|track| track.kind == TrackKind::Video);
                if is_video {
                    self.settings.bottom_dock_tab = BottomDockTab::Video;
                    self.settings.save();
                    self.set_status("Clip de video seleccionado");
                } else {
                    self.open_sample_editor();
                }
            }
            TimelineAction::OpenMidiClip { track, clip } => {
                self.inspector_tab = InspectorTab::Inspector;
                self.timeline.selected_midi = Some((track, clip));
                self.timeline.selected_clip = None;
                self.open_piano_roll();
            }
        }
    }

    fn open_sample_editor(&mut self) {
        let Some((track_id, clip_id)) = self.timeline.selected_clip else {
            self.set_status("Seleccioná un clip de audio");
            return;
        };
        let Some(clip) = self.history.project().clip(track_id, clip_id).cloned() else {
            return;
        };
        let Some(track) = self.history.project().track(track_id) else {
            return;
        };
        if !matches!(track.kind, TrackKind::Audio | TrackKind::Instrument) {
            self.set_status("El editor de muestra solo funciona con clips de audio");
            return;
        }
        let Some(pcm) = self.audio_cache.get(&clip.asset_id).cloned() else {
            self.set_status("El audio del clip no está cargado");
            return;
        };
        let channels = *self.asset_channels.get(&clip.asset_id).unwrap_or(&2);
        if channels == 0 {
            self.set_status("El clip no tiene canales de audio");
            return;
        }
        let channels_usize = channels as usize;
        let start = (clip.offset.max(0) as usize).saturating_mul(channels_usize);
        let frames = clip.duration.max(0) as usize;
        let end = (start + frames.saturating_mul(channels_usize)).min(pcm.len());
        if end <= start {
            self.set_status("El clip está vacío");
            return;
        }
        self.sample_editor.open(
            track_id,
            clip_id,
            clip.name.clone(),
            self.history.project().sample_rate,
            channels,
            pcm[start..end].to_vec(),
        );
    }

    fn apply_sample_editor(&mut self) {
        let Some(track_id) = self.sample_editor.track_id else {
            return;
        };
        let Some(clip_id) = self.sample_editor.clip_id else {
            return;
        };
        let sample_rate = self.sample_editor.sample_rate();
        let channels = self.sample_editor.channels();
        let samples = self.sample_editor.samples().to_vec();
        if samples.is_empty() {
            self.set_status("El editor está vacío");
            return;
        }
        match self.replace_clip_audio(
            track_id,
            clip_id,
            samples,
            channels,
            sample_rate,
            "Editar muestra",
        ) {
            Ok(()) => {
                self.sample_editor.close();
                self.set_status("Edición aplicada como nueva versión");
            }
            Err(error) => self.set_status(error),
        }
    }

    fn replace_clip_audio(
        &mut self,
        track_id: klyntone_core::TrackId,
        clip_id: klyntone_core::ClipId,
        samples: Vec<f32>,
        channels: u16,
        sample_rate: u32,
        label: &str,
    ) -> Result<(), String> {
        let frames = samples.len() / channels.max(1) as usize;
        if frames == 0 {
            return Err("El audio está vacío".to_string());
        }
        let dir = self.sample_cache_dir();
        std::fs::create_dir_all(&dir)
            .map_err(|error| format!("No se pudo crear el cache: {error}"))?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = dir.join(format!("sample-{stamp}.wav"));
        klyntone_media::write_wav_f32(&path, sample_rate, channels, &samples)
            .map_err(|error| format!("No se pudo escribir el audio: {error}"))?;
        let asset_id = AssetId::new();
        let name = self
            .history
            .project()
            .clip(track_id, clip_id)
            .map(|clip| format!("{} ({label})", clip.name))
            .unwrap_or_else(|| format!("Audio ({label})"));
        let asset = Asset {
            id: asset_id,
            path,
            kind: AssetKind::Audio,
            name,
            sample_rate,
            channels,
            duration_samples: frames as i64,
            video: None,
        };
        let peaks = Arc::new(klyntone_media::compute_peaks(&samples, channels));
        let label_owned = label.to_string();
        let result: ProjectResult<()> = self.history.edit(label_owned, move |project| {
            project.add_asset(asset);
            if let Some(clip) = project.clip_mut(track_id, clip_id) {
                clip.asset_id = asset_id;
                clip.offset = 0;
                clip.duration = frames as i64;
                clip.fade_in = clip.fade_in.clamp(0, clip.duration);
                clip.fade_out = clip.fade_out.clamp(0, clip.duration);
            }
            Ok(())
        });
        result.map_err(|error| format!("No se pudo aplicar: {error}"))?;
        self.audio_cache.insert(asset_id, Arc::new(samples));
        self.asset_channels.insert(asset_id, channels);
        self.peaks.insert(asset_id, peaks);
        self.timeline.selected_clip = Some((track_id, clip_id));
        self.rebuild_snapshot();
        Ok(())
    }

    fn apply_plugin_to_selected_clip(&mut self, plugin: PluginInfo) {
        if self.plugin_render_in_flight {
            self.set_status("Ya hay un plugin procesándose");
            return;
        }
        if plugin.is_instrument {
            self.set_status("El render de instrumentos VSTi llega en F5");
            return;
        }
        if !matches!(plugin.format, PluginFormat::Vst2 | PluginFormat::Vst3) {
            self.set_status("Hosting CLAP/LV2 pendiente para F4");
            return;
        }
        let Some((track_id, clip_id)) = self.timeline.selected_clip else {
            self.set_status("Seleccioná un clip de audio");
            return;
        };
        let Some(track) = self.history.project().track(track_id) else {
            return;
        };
        if !matches!(track.kind, TrackKind::Audio | TrackKind::Instrument) {
            self.set_status("El plugin solo se puede aplicar a clips de audio");
            return;
        }
        let Some(clip) = self.history.project().clip(track_id, clip_id).cloned() else {
            return;
        };
        let Some(pcm) = self.audio_cache.get(&clip.asset_id).cloned() else {
            self.set_status("El audio del clip no está cargado");
            return;
        };
        let channels = *self.asset_channels.get(&clip.asset_id).unwrap_or(&2);
        let channels_usize = channels.max(1) as usize;
        let start = (clip.offset.max(0) as usize).saturating_mul(channels_usize);
        let frames = clip.duration.max(0) as usize;
        let end = (start + frames.saturating_mul(channels_usize)).min(pcm.len());
        if end <= start {
            self.set_status("El clip está vacío");
            return;
        }
        let input = pcm[start..end].to_vec();
        let sample_rate = self.history.project().sample_rate;
        let path = plugin.path.clone();
        let format = plugin.format;
        let (tx, rx) = mpsc::channel();
        self.plugin_render_rx = Some(rx);
        self.plugin_render_in_flight = true;
        self.set_status(format!("Procesando {}…", plugin.name));
        std::thread::Builder::new()
            .name("klyntone-plugin-render".to_string())
            .spawn(move || {
                let result = render_plugin_offline(
                    &path,
                    format,
                    &input,
                    OfflineRenderOptions {
                        sample_rate,
                        channels,
                        block_size: 512,
                    },
                )
                .map_err(|error| error.to_string());
                let _ = tx.send(PluginRenderOutcome {
                    track_id,
                    clip_id,
                    channels,
                    sample_rate,
                    result,
                });
            })
            .ok();
    }

    fn handle_plugin_render(&mut self, outcome: PluginRenderOutcome) {
        match outcome.result {
            Ok(samples) => {
                match self.replace_clip_audio(
                    outcome.track_id,
                    outcome.clip_id,
                    samples,
                    outcome.channels,
                    outcome.sample_rate,
                    "Plugin",
                ) {
                    Ok(()) => self.set_status("Plugin aplicado al clip"),
                    Err(error) => self.set_status(error),
                }
            }
            Err(error) => self.set_status(format!("El plugin falló: {error}")),
        }
    }

    fn sample_cache_dir(&self) -> PathBuf {
        if let Some(path) = &self.project_path {
            path.parent()
                .unwrap_or_else(|| Path::new("."))
                .join(".klyntone.cache")
                .join("sample-edits")
        } else {
            std::env::temp_dir().join("klyntone-sample-edits")
        }
    }

    fn refresh_midi_ports(&mut self) {
        match midi_input::list_midi_port_infos() {
            Ok(ports) => {
                self.midi_ports = ports;
                self.midi_ports_error = None;
            }
            Err(error) => {
                self.midi_ports.clear();
                self.midi_ports_error = Some(error);
            }
        }
    }

    fn start_midi_input(&mut self) {
        self.stop_midi_input();
        match midi_input::start(MidiInputConfig {
            port_name: self.settings.midi_input_port.clone(),
            client_name: "Klyntone".to_string(),
        }) {
            Ok((engine, handle, events)) => {
                self.midi_engine = Some(engine);
                self.midi_handle = Some(handle);
                self.midi_events = Some(events);
                self.set_status("Entrada MIDI conectada");
            }
            Err(error) => {
                self.settings.midi_input_enabled = false;
                self.set_status(format!("No se pudo abrir la entrada MIDI: {error}"));
            }
        }
    }

    fn stop_midi_input(&mut self) {
        self.midi_events = None;
        self.midi_handle = None;
        self.midi_engine = None;
    }

    fn apply_midi_settings(&mut self, previous_enabled: bool, previous_port: Option<String>) {
        let changed = previous_enabled != self.settings.midi_input_enabled
            || previous_port != self.settings.midi_input_port;
        if !changed {
            return;
        }
        if !self.settings.midi_input_enabled {
            self.stop_midi_input();
            return;
        }
        if let Some(handle) = &self.midi_handle
            && handle
                .set_port(self.settings.midi_input_port.clone())
                .is_ok()
        {
            return;
        }
        self.start_midi_input();
    }

    fn plugin_slots(&self) -> Vec<EffectSlot> {
        let project = self.history.project();
        let mut slots = Vec::new();
        for track in &project.tracks {
            if let Some(instrument) = &track.instrument
                && instrument.builtin.is_none()
            {
                slots.push(instrument.clone());
            }
            for effect in &track.effects {
                if effect.builtin.is_none() {
                    slots.push(effect.clone());
                }
            }
        }
        for effect in &project.master_effects {
            if effect.builtin.is_none() {
                slots.push(effect.clone());
            }
        }
        slots
    }

    fn plugin_state_path(&self, slot: &EffectSlot, project_path: Option<&Path>) -> Option<PathBuf> {
        plugin_state_sidecar(slot, project_path)
    }

    fn save_plugin_states_for(&self, project_path: Option<&Path>) {
        for slot in self.plugin_slots() {
            let Some(plugin) = self.plugin_instances.get(slot.id) else {
                continue;
            };
            let Some(path) = self.plugin_state_path(&slot, project_path) else {
                continue;
            };
            match plugin.save_state() {
                Ok(data) => {
                    if let Err(error) = crate::plugin_state::save_state_file(&path, &data) {
                        tracing::warn!(%error, path = %path.display(), "plugin state save failed");
                    }
                }
                Err(error) => {
                    tracing::warn!(%error, plugin = %slot.name, "plugin state serialisation failed");
                }
            }
        }
    }

    /// Captures the live state of the given plugins before they are closed or
    /// recreated by an engine rebuild.
    ///
    /// With a project path the state is written to the usual sidecar. Without
    /// one it stays in memory and is re-applied by [`Self::restore_plugin_states`],
    /// so an untitled project does not lose changes made in a native editor.
    fn persist_plugin_states(&mut self, slot_ids: &[PluginSlotId]) {
        let project_path = self.project_path.clone();
        for slot_id in slot_ids {
            let Some(slot) = self.effect_slot_by_id(*slot_id) else {
                continue;
            };
            let Some(plugin) = self.plugin_instances.get(*slot_id) else {
                continue;
            };
            let data = match plugin.save_state() {
                Ok(data) => data,
                Err(error) => {
                    tracing::warn!(
                        %error,
                        plugin = %slot.name,
                        "plugin editor state serialisation failed"
                    );
                    continue;
                }
            };
            let sidecar = project_path
                .as_deref()
                .and_then(|project_path| self.plugin_state_path(&slot, Some(project_path)));
            persist_plugin_state(
                *slot_id,
                &slot.name,
                &data,
                sidecar.as_deref(),
                &mut self.pending_plugin_states,
            );
        }
    }

    fn restore_plugin_states(&mut self) {
        let project_path = self.project_path.clone();
        let slots = self.plugin_slots();
        let mut restored = 0usize;
        let mut failed = 0usize;
        for slot in slots {
            let Some(plugin) = self.plugin_instances.get(slot.id) else {
                continue;
            };
            // State captured from a closed editor (untitled or failed sidecar
            // write) is newer than anything already on disk.
            if let Some(data) = self.pending_plugin_states.get(&slot.id).cloned() {
                match plugin.load_state(&data) {
                    Ok(()) => restored += 1,
                    Err(error) => {
                        failed += 1;
                        tracing::warn!(%error, plugin = %slot.name, "plugin state restore from memory failed");
                    }
                }
                continue;
            }
            let Some(path) = self.plugin_state_path(&slot, project_path.as_deref()) else {
                continue;
            };
            if !path.is_file() {
                continue;
            }
            match crate::plugin_state::load_state_file(&path)
                .and_then(|data| plugin.load_state(&data))
            {
                Ok(()) => restored += 1,
                Err(error) => {
                    failed += 1;
                    tracing::warn!(%error, path = %path.display(), "plugin state restore failed");
                }
            }
        }
        if restored > 0 || failed > 0 {
            tracing::info!(restored, failed, "restored plugin state");
        }
    }

    fn selected_or_default_vst2(&self) -> Option<PluginInfo> {
        if let Some(plugin) = self
            .selected_plugin
            .and_then(|index| self.plugins.get(index))
            .filter(|plugin| matches!(plugin.format, PluginFormat::Vst2))
        {
            return Some(plugin.clone());
        }
        let hints = ["zynadd", "edirol", "orchestra", "synth", "instrument"];
        self.plugins
            .iter()
            .find(|plugin| {
                matches!(plugin.format, PluginFormat::Vst2)
                    && hints
                        .iter()
                        .any(|hint| plugin.name.to_lowercase().contains(hint))
            })
            .or_else(|| {
                self.plugins
                    .iter()
                    .find(|plugin| matches!(plugin.format, PluginFormat::Vst2))
            })
            .cloned()
    }

    fn render_selected_midi_to_audio(&mut self, plugin: PluginInfo) {
        if self.vsti_render_in_flight {
            self.set_status("Ya hay un VSTi renderizándose");
            return;
        }
        if !matches!(plugin.format, PluginFormat::Vst2) {
            self.set_status("El render VSTi de esta fase usa VST2");
            return;
        }
        let Some((track_id, midi_clip_id)) = self.timeline.selected_midi else {
            self.set_status("Seleccioná un clip MIDI");
            return;
        };
        let project = self.history.project();
        let Some(clip) = project.midi_clip(track_id, midi_clip_id).cloned() else {
            return;
        };
        let sample_rate = project.sample_rate;
        let seconds_per_beat = 60.0 / project.tempo.bpm.max(1.0);
        let notes: Vec<MidiNoteSpec> = clip
            .notes
            .iter()
            .map(|note| MidiNoteSpec {
                pitch: note.pitch,
                velocity: note.velocity,
                start_seconds: note.start_beats.max(0.0) * seconds_per_beat,
                duration_seconds: note.duration_beats.max(0.01) * seconds_per_beat,
            })
            .collect();
        if notes.is_empty() {
            self.set_status("El clip MIDI no tiene notas");
            return;
        }
        let start_sample = clip.start;
        let path = plugin.path.clone();
        let plugin_name = plugin.name.clone();
        let program = self.vsti_send_program.then_some(self.vsti_program);
        let (tx, rx) = mpsc::channel();
        self.vsti_render_rx = Some(rx);
        self.vsti_render_in_flight = true;
        self.set_status(format!("Renderizando {plugin_name}…"));
        std::thread::Builder::new()
            .name("klyntone-vsti-render".to_string())
            .spawn(move || {
                let result =
                    render_vst2_instrument_offline(&path, &notes, sample_rate, 2.0, program)
                        .map_err(|error| error.to_string());
                let _ = tx.send(VstiRenderOutcome {
                    track_id,
                    midi_clip_id,
                    start_sample,
                    result,
                });
            })
            .ok();
    }

    fn handle_vsti_render(&mut self, outcome: VstiRenderOutcome) {
        let samples = match outcome.result {
            Ok(samples) => samples,
            Err(error) => {
                self.set_status(format!("El VSTi falló: {error}"));
                return;
            }
        };
        if samples.is_empty() {
            self.set_status("El VSTi no produjo audio");
            return;
        }
        let channels = 2u16;
        let sample_rate = self.history.project().sample_rate;
        let frames = samples.len() / channels as usize;
        let name = self
            .history
            .project()
            .midi_clip(outcome.track_id, outcome.midi_clip_id)
            .map(|clip| format!("{} (VSTi)", clip.name))
            .unwrap_or_else(|| "VSTi".to_string());
        let dir = self.sample_cache_dir();
        if let Err(error) = std::fs::create_dir_all(&dir) {
            self.set_status(format!("No se pudo crear el cache: {error}"));
            return;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let wav_path = dir.join(format!("vsti-{stamp}.wav"));
        if let Err(error) =
            klyntone_media::write_wav_f32(&wav_path, sample_rate, channels, &samples)
        {
            self.set_status(format!("No se pudo escribir el VSTi: {error}"));
            return;
        }
        let asset_id = AssetId::new();
        let asset = Asset {
            id: asset_id,
            path: wav_path,
            kind: AssetKind::Audio,
            name: name.clone(),
            sample_rate,
            channels,
            duration_samples: frames as i64,
            video: None,
        };
        let peaks = Arc::new(klyntone_media::compute_peaks(&samples, channels));
        let result = self.history.edit("Renderizar VSTi", move |project| {
            project.add_asset(asset);
            project.add_clip(
                outcome.track_id,
                Clip::new(asset_id, name, outcome.start_sample, frames as i64),
            )?;
            Ok(())
        });
        match result {
            Ok(()) => {
                self.audio_cache.insert(asset_id, Arc::new(samples));
                self.asset_channels.insert(asset_id, channels);
                self.peaks.insert(asset_id, peaks);
                self.timeline.selected_track = Some(outcome.track_id);
                self.timeline.selected_clip =
                    Some((outcome.track_id, asset_id)).and_then(|(track, _)| {
                        self.history.project().track(track).and_then(|track| {
                            track
                                .clips
                                .iter()
                                .find(|clip| clip.asset_id == asset_id)
                                .map(|clip| (track.id, clip.id))
                        })
                    });
                self.rebuild_snapshot();
                self.set_status("VSTi renderizado a audio");
            }
            Err(error) => self.set_status(format!("No se pudo añadir el render: {error}")),
        }
    }

    fn apply_master_action(&mut self, action: MasterAction) {
        let result = match action {
            MasterAction::Add(plugin) => {
                let slot = EffectSlot {
                    id: PluginSlotId::new(),
                    name: plugin.name.clone(),
                    format: plugin.format,
                    path: plugin.path.clone(),
                    bypassed: false,
                    state_path: None,
                    builtin: None,
                    params: std::collections::BTreeMap::new(),
                };
                self.history.edit("Añadir master FX", move |project| {
                    project.master_effects.push(slot);
                    Ok(())
                })
            }
            MasterAction::Remove(id) => self.history.edit("Quitar master FX", move |project| {
                project.master_effects.retain(|slot| slot.id != id);
                Ok(())
            }),
            MasterAction::Toggle(id, bypassed) => {
                self.history.edit("Bypass master FX", move |project| {
                    if let Some(slot) = project.master_effects.iter_mut().find(|slot| slot.id == id)
                    {
                        slot.bypassed = bypassed;
                    }
                    Ok(())
                })
            }
        };
        match result {
            Ok(()) => {
                self.restart_audio_preserving_transport();
                self.set_status("Master FX actualizado");
            }
            Err(error) => self.set_status(format!("No se pudo actualizar el master: {error}")),
        }
    }

    fn apply_piano_roll(&mut self) {
        let Some((track_id, clip_id)) = self.piano_roll.target() else {
            self.close_piano_roll();
            return;
        };
        let notes = self.piano_roll.notes().to_vec();
        let result = self.history.edit("Editar MIDI", move |project| {
            if let Some(clip) = project.midi_clip_mut(track_id, clip_id) {
                clip.notes = notes;
            }
            Ok(())
        });
        match result {
            Ok(()) => {
                self.publish_midi_clips();
                self.set_status("MIDI actualizado");
            }
            Err(error) => self.set_status(format!("No se pudo guardar el MIDI: {error}")),
        }
    }

    fn show_status_bar(&mut self, ui: &mut egui::Ui) {
        let engine_info = self.engine.as_ref().map(|engine| {
            let status = engine.status();
            (
                status.device_name.clone(),
                status.sample_rate,
                status.channels,
            )
        });
        let input_peak_db = self.input_handle.as_ref().map(|input| {
            let peak = input.input_peak();
            20.0 * peak.0.max(peak.1).max(1e-6).log10()
        });
        let dirty = self.history.is_dirty();
        let status_text = self.current_status().to_owned();
        let project_path = self
            .project_path
            .as_ref()
            .map(|path| path.display().to_string());
        let audio_error = self.audio_error.clone();
        let master_fx_error = self.master_fx_error.clone();
        let has_recovery = self.recovery_available.is_some();
        let midi_enabled = self.computer_keyboard.enabled();
        let midi_octave = self.computer_keyboard.octave();
        let midi_has_target = self.computer_keyboard_target().is_some();
        let state_tone = if audio_error.is_some() || master_fx_error.is_some() {
            theme::palette::WARNING
        } else if engine_info.is_none() {
            theme::palette::N7
        } else if dirty {
            theme::palette::WARNING
        } else {
            theme::palette::SUCCESS
        };

        egui::Panel::bottom("status_bar")
            .exact_size(24.0)
            .frame(Frame::NONE.fill(theme::palette::N1))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                ui.painter().hline(
                    rect.left()..=rect.right(),
                    rect.top(),
                    Stroke::new(1.0, theme::palette::N4),
                );
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.horizontal_centered(|ui| {
                    ui.add_space(8.0);
                    let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    ui.painter()
                        .circle_filled(dot_rect.center(), 3.0, state_tone);
                    ui.label(
                        RichText::new(&status_text)
                            .font(theme::font_ui(11.0))
                            .color(theme::palette::N8),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(8.0);
                        if let Some(path) = &project_path {
                            ui.label(
                                RichText::new(ellipsize_middle(path, 56))
                                    .font(theme::font_data(10.5))
                                    .color(theme::palette::N7),
                            )
                            .on_hover_text(path);
                            status_dot(ui);
                        }
                        if let Some((_, _, channels)) = &engine_info {
                            ui.label(
                                RichText::new(format!("{channels} ch"))
                                    .font(theme::font_data(10.5))
                                    .color(theme::palette::N7),
                            );
                            status_dot(ui);
                        }
                        if let Some((_, rate, _)) = &engine_info {
                            ui.label(
                                RichText::new(format!("{rate} Hz"))
                                    .font(theme::font_data(10.5))
                                    .color(theme::palette::N7),
                            );
                            status_dot(ui);
                        }
                        if let Some((device, _, _)) = &engine_info {
                            ui.label(
                                RichText::new(device)
                                    .font(theme::font_ui(11.0))
                                    .color(theme::palette::N7),
                            );
                            status_dot(ui);
                        }
                        if let Some(db) = input_peak_db {
                            ui.label(
                                RichText::new(format!("IN {db:.0} dB"))
                                    .font(theme::font_data(10.5))
                                    .color(if db > -6.0 {
                                        theme::palette::DANGER
                                    } else {
                                        theme::palette::N7
                                    }),
                            );
                            status_dot(ui);
                        }
                        if let Some(error) = &master_fx_error {
                            ui.label(
                                RichText::new(format!("Master FX: {error}"))
                                    .font(theme::font_ui(11.0))
                                    .color(theme::palette::WARNING),
                            );
                        }
                        if let Some(error) = &audio_error {
                            ui.label(
                                RichText::new(format!("Audio: {error}"))
                                    .font(theme::font_ui(11.0))
                                    .color(theme::palette::DANGER),
                            );
                        }
                        if midi_enabled {
                            if chrome_text_button(ui, "+")
                                .on_hover_text("Subir octava (])")
                                .clicked()
                            {
                                self.shift_computer_keyboard_octave(1);
                            }
                            ui.label(
                                RichText::new(format!("Teclado MIDI · octava {midi_octave}"))
                                    .font(theme::font_ui(11.0))
                                    .color(theme::palette::WARNING),
                            );
                            if chrome_text_button(ui, "−")
                                .on_hover_text("Bajar octava ([)")
                                .clicked()
                            {
                                self.shift_computer_keyboard_octave(-1);
                            }
                            if !midi_has_target {
                                ui.label(
                                    RichText::new("sin pista de instrumento")
                                        .font(theme::font_ui(11.0))
                                        .color(theme::palette::WARNING),
                                );
                            }
                            status_dot(ui);
                        } else if chrome_text_button(ui, "Teclado MIDI")
                            .on_hover_text(
                                "Activar el teclado MIDI de computadora y mostrar el piano",
                            )
                            .clicked()
                        {
                            self.set_computer_keyboard_enabled(true);
                        }
                        if has_recovery {
                            ui.label(
                                RichText::new("autosave disponible")
                                    .font(theme::font_ui(11.0))
                                    .color(theme::palette::WARNING),
                            );
                            status_dot(ui);
                        }
                    });
                });
            });
    }

    /// Bottom-right notifications from §7.16, stacked newest at the bottom.
    fn show_toasts(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.toasts
            .retain(|toast| toast.expires_at.is_none_or(|deadline| deadline > now));
        if self.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(200));

        let icons = &self.icons;
        let toasts = &self.toasts;
        let mut dismiss: Vec<u64> = Vec::new();
        let shadow = egui::Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: theme::palette::SHADOW,
        };
        egui::Area::new(egui::Id::unique("klyntone-toasts"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -32.0))
            .show(ctx, |ui| {
                ui.set_width(320.0);
                for toast in toasts.iter().rev() {
                    let frame = Frame::new()
                        .fill(theme::palette::N3)
                        .stroke(Stroke::new(1.0, theme::palette::N5))
                        .corner_radius(CornerRadius::same(theme::radius::PANEL))
                        .shadow(shadow)
                        .inner_margin(egui::Margin {
                            left: 14,
                            right: 8,
                            top: 9,
                            bottom: 9,
                        });
                    let response = frame
                        .show(ui, |ui| {
                            ui.set_width(298.0);
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(252.0);
                                    ui.label(
                                        RichText::new(toast.kind.title())
                                            .font(theme::font_ui_semibold(12.5))
                                            .color(theme::palette::N9),
                                    );
                                    ui.label(
                                        RichText::new(&toast.text)
                                            .font(theme::font_ui(11.5))
                                            .color(theme::palette::N7),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                                    if icon_button(
                                        ui,
                                        &icons.close,
                                        10.0,
                                        theme::palette::N7,
                                        "Cerrar notificación",
                                    )
                                    .clicked()
                                    {
                                        dismiss.push(toast.id);
                                    }
                                });
                            });
                        })
                        .response;
                    let bar = egui::Rect::from_min_max(
                        response.rect.left_top(),
                        egui::pos2(response.rect.left() + 3.0, response.rect.bottom()),
                    );
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(2), toast.kind.accent());
                }
            });

        if !dismiss.is_empty() {
            self.toasts.retain(|toast| !dismiss.contains(&toast.id));
        }
    }

    /// Ctrl+K overlay (§7.3). It reads [`COMMANDS`], the same table the menus
    /// use, so both stay in sync.
    fn show_command_palette(&mut self, ctx: &egui::Context) {
        if !self.command_palette.open {
            return;
        }
        let mut query = self.command_palette.query.clone();
        let mut close = false;
        let mut execute: Option<MenuAction> = None;
        let mut scroll_to_selected = false;

        let empty_query = query.trim().is_empty();
        if query != self.command_palette.last_query {
            self.command_palette.last_query = query.clone();
            self.command_palette.selected = 0;
        }

        // Results in display order.
        let mut results: Vec<usize> = Vec::new();
        if empty_query {
            for recent in &self.command_recents {
                if let Some(index) = COMMANDS
                    .iter()
                    .position(|command| command.action == *recent && command.is_available())
                    && !results.contains(&index)
                {
                    results.push(index);
                }
            }
            for (index, command) in COMMANDS.iter().enumerate() {
                if results.len() >= 8 {
                    break;
                }
                if !command.is_available() {
                    continue;
                }
                if !results.contains(&index) {
                    results.push(index);
                }
            }
        } else {
            let needle = search_fold(query.trim());
            for (index, command) in COMMANDS.iter().enumerate() {
                if command.is_available() && search_fold(command.name).contains(&needle) {
                    results.push(index);
                }
            }
        }

        let mut selected = self
            .command_palette
            .selected
            .min(results.len().saturating_sub(1));

        // Keyboard first, so the same frame that receives the key paints the
        // new selection.
        let (up, down, enter, escape) = ctx.input(|input| {
            (
                input.key_pressed(egui::Key::ArrowUp),
                input.key_pressed(egui::Key::ArrowDown),
                input.key_pressed(egui::Key::Enter),
                input.key_pressed(egui::Key::Escape),
            )
        });
        if escape {
            close = true;
        }
        if !results.is_empty() {
            if up {
                selected = selected.saturating_sub(1);
                scroll_to_selected = true;
            }
            if down {
                selected = (selected + 1).min(results.len() - 1);
                scroll_to_selected = true;
            }
            if enter
                && let Some(&index) = results.get(selected)
                && self.command_unavailable(COMMANDS[index].action).is_none()
            {
                execute = Some(COMMANDS[index].action);
                close = true;
            }
        }

        let needle = (!empty_query).then(|| search_fold(query.trim()));
        let availability: Vec<(bool, Option<&'static str>)> = results
            .iter()
            .map(|&index| {
                let reason = self.command_unavailable(COMMANDS[index].action);
                (reason.is_none(), reason)
            })
            .collect();

        let shadow = egui::Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: theme::palette::SHADOW,
        };
        let frame = Frame::new()
            .fill(theme::palette::N2)
            .stroke(Stroke::new(1.0, theme::palette::N5))
            .corner_radius(CornerRadius::same(theme::radius::PANEL))
            .shadow(shadow);
        let icons = &self.icons;
        let mut focus_search = self.command_palette.focus_search;
        let recent_header = if self.command_recents.is_empty() {
            "Más usadas"
        } else {
            "Recientes"
        };

        egui::Window::new("Buscar comandos")
            .id(egui::Id::unique("klyntone-command-palette"))
            .title_bar(false)
            .movable(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(560.0);
                ui.spacing_mut().item_spacing = Vec2::ZERO;

                // Search field: 40px row with a magnifier drawn with the
                // painter because the icon inventory has no `search` glyph.
                let (header_rect, _) =
                    ui.allocate_exact_size(egui::vec2(560.0, 40.0), Sense::hover());
                let search_icon_center =
                    egui::pos2(header_rect.left() + 20.0, header_rect.center().y);
                ui.painter().circle_stroke(
                    search_icon_center,
                    5.5,
                    Stroke::new(1.5, theme::palette::N7),
                );
                ui.painter().line_segment(
                    [
                        egui::pos2(search_icon_center.x + 4.0, search_icon_center.y + 4.0),
                        egui::pos2(search_icon_center.x + 8.5, search_icon_center.y + 8.5),
                    ],
                    Stroke::new(1.5, theme::palette::N7),
                );
                let edit_rect = egui::Rect::from_min_max(
                    egui::pos2(header_rect.left() + 36.0, header_rect.top() + 6.0),
                    egui::pos2(header_rect.right() - 12.0, header_rect.bottom() - 6.0),
                );
                let edit = ui.put(
                    edit_rect,
                    egui::TextEdit::singleline(&mut query)
                        .id(command_search_id())
                        .frame(Frame::NONE)
                        .hint_text(
                            RichText::new("Buscar acciones…")
                                .font(theme::font_ui(14.0))
                                .color(theme::palette::N7),
                        )
                        .font(theme::font_ui(14.0)),
                );
                if focus_search {
                    edit.request_focus();
                    focus_search = false;
                }
                ui.painter().hline(
                    header_rect.left()..=header_rect.right(),
                    header_rect.bottom(),
                    Stroke::new(1.0, theme::palette::N4),
                );

                let mut last_category: Option<CommandCategory> = None;
                egui::ScrollArea::vertical()
                    .id_salt("command_palette_results")
                    .max_height(340.0)
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(560.0);
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        for (position, &index) in results.iter().enumerate() {
                            let command = &COMMANDS[index];
                            if empty_query {
                                if last_category.is_none() {
                                    command_group_header(ui, recent_header);
                                    last_category = Some(command.category);
                                }
                            } else if last_category != Some(command.category) {
                                command_group_header(ui, command.category.label());
                                last_category = Some(command.category);
                            }
                            let (available, reason) = availability[position];
                            let response = command_row(
                                ui,
                                icons,
                                command,
                                needle.as_deref(),
                                position == selected,
                                available,
                                reason,
                            );
                            if scroll_to_selected && position == selected {
                                response.scroll_to_me(Some(Align::Center));
                            }
                            if response.clicked() && available {
                                execute = Some(command.action);
                                close = true;
                            } else if response.hovered() {
                                selected = position;
                            }
                        }

                        if results.is_empty() {
                            let (rect, _) =
                                ui.allocate_exact_size(egui::vec2(560.0, 64.0), Sense::hover());
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "Sin coincidencias",
                                theme::font_ui_medium(12.5),
                                theme::palette::N8,
                            );
                        }
                    });

                // Footer hint row.
                let (footer_rect, _) =
                    ui.allocate_exact_size(egui::vec2(560.0, 28.0), Sense::hover());
                ui.painter().hline(
                    footer_rect.left()..=footer_rect.right(),
                    footer_rect.top(),
                    Stroke::new(1.0, theme::palette::N4),
                );
                let hint = "↑↓ navegar  ·  Enter ejecutar  ·  Esc cerrar";
                ui.painter().text(
                    egui::pos2(footer_rect.left() + 16.0, footer_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    hint,
                    theme::font_data(10.5),
                    theme::palette::N7,
                );
            });

        self.command_palette.query = query;
        self.command_palette.selected = selected;
        self.command_palette.focus_search = focus_search;
        if close {
            self.close_command_palette(ctx);
        }
        if let Some(action) = execute {
            self.handle_menu_action(ctx, action);
        }
    }

    fn show_settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut open = true;
        let mut settings = self.settings.clone();
        let mut restart = false;
        let mut refresh_midi = false;
        let mut section = self.settings_section;
        let midi_ports = self.midi_ports.clone();
        let previous_midi_enabled = self.settings.midi_input_enabled;
        let previous_midi_port = self.settings.midi_input_port.clone();
        dialog_window("Ajustes")
            .open(&mut open)
            .resizable(false)
            .default_size(egui::vec2(760.0, 560.0))
            .min_size(egui::vec2(620.0, 420.0))
            .show(ctx, |ui| {
                ui.set_width(720.0);
                ui.horizontal_top(|ui| {
                    // Left navigation column (§7.19): 200px, 32px rows.
                    ui.allocate_ui_with_layout(
                        egui::vec2(200.0, 430.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.label(
                                RichText::new("SECCIONES")
                                    .font(theme::font_ui_semibold(10.5))
                                    .color(theme::palette::N7),
                            );
                            ui.add_space(6.0);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for option in SettingsSection::ALL {
                                if settings_nav_item(
                                    ui,
                                    option.icon(&self.icons),
                                    option.label(),
                                    option == section,
                                )
                                .clicked()
                                {
                                    section = option;
                                }
                            }
                        },
                    );
                    let (rule, _) =
                        ui.allocate_exact_size(egui::vec2(1.0, 430.0), Sense::hover());
                    ui.painter().vline(
                        rule.center().x,
                        rule.y_range(),
                        Stroke::new(1.0, theme::palette::N4),
                    );
                    ui.add_space(8.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 430.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("settings_sections")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.spacing_mut().item_spacing.y = 4.0;
                                    match section {
                                        SettingsSection::Audio => {
                                            let devices = list_output_devices();
                                            let selected = settings
                                                .output_device
                                                .clone()
                                                .filter(|name| devices.contains(name))
                                                .or_else(|| devices.first().cloned())
                                                .unwrap_or_else(|| {
                                                    "Sin dispositivo".to_string()
                                                });
                                            ui_kit::section_header(ui, "Salida");
                                            settings_row(ui, "Dispositivo", |ui| {
                                                egui::ComboBox::from_id_salt(
                                                    "settings_output_device",
                                                )
                                                .selected_text(selected.as_str())
                                                .width(ui.available_width())
                                                .show_ui(ui, |ui| {
                                                    for device in &devices {
                                                        if ui
                                                            .selectable_label(
                                                                settings
                                                                    .output_device
                                                                    .as_deref()
                                                                    == Some(device.as_str()),
                                                                device,
                                                            )
                                                            .clicked()
                                                        {
                                                            settings.output_device =
                                                                Some(device.clone());
                                                        }
                                                    }
                                                });
                                            });
                                            if devices.is_empty() {
                                                ui.label(
                                                    RichText::new(
                                                        "No se detectaron dispositivos de salida. \
                                                         Se usará el predeterminado del sistema.",
                                                    )
                                                    .font(theme::font_ui(11.5))
                                                    .color(theme::palette::WARNING),
                                                );
                                            }
                                            settings_row(ui, "Buffer", |ui| {
                                                egui::ComboBox::from_id_salt("buffer_size")
                                                    .selected_text(format!(
                                                        "{} muestras",
                                                        settings.buffer_size
                                                    ))
                                                    .width(ui.available_width())
                                                    .show_ui(ui, |ui| {
                                                        for size in [64u32, 128, 256, 512, 1024] {
                                                            ui.selectable_value(
                                                                &mut settings.buffer_size,
                                                                size,
                                                                format!("{size} muestras"),
                                                            );
                                                        }
                                                    });
                                            });
                                            ui.add_space(4.0);
                                            if ui_kit::button(
                                                ui,
                                                ui_kit::ButtonKind::Secondary,
                                                "Reiniciar audio",
                                            )
                                            .clicked()
                                            {
                                                restart = true;
                                            }

                                            ui.add_space(4.0);
                                            let inputs = list_input_devices();
                                            let selected_input = settings
                                                .input_device
                                                .clone()
                                                .filter(|name| inputs.contains(name))
                                                .or_else(|| inputs.first().cloned())
                                                .unwrap_or_else(|| {
                                                    "Sin dispositivo".to_string()
                                                });
                                            ui_kit::section_header(ui, "Entrada");
                                            settings_row(ui, "Dispositivo", |ui| {
                                                egui::ComboBox::from_id_salt(
                                                    "settings_input_device",
                                                )
                                                .selected_text(selected_input.as_str())
                                                .width(ui.available_width())
                                                .show_ui(ui, |ui| {
                                                    for device in &inputs {
                                                        if ui
                                                            .selectable_label(
                                                                settings
                                                                    .input_device
                                                                    .as_deref()
                                                                    == Some(device.as_str()),
                                                                device,
                                                            )
                                                            .clicked()
                                                        {
                                                            settings.input_device =
                                                                Some(device.clone());
                                                        }
                                                    }
                                                });
                                            });
                                            if inputs.is_empty() {
                                                ui.label(
                                                    RichText::new(
                                                        "No se detectaron dispositivos de entrada.",
                                                    )
                                                    .font(theme::font_ui(11.5))
                                                    .color(theme::palette::WARNING),
                                                );
                                            }
                                            settings_row(ui, "Canales", |ui| {
                                                egui::ComboBox::from_id_salt(
                                                    "settings_input_channels",
                                                )
                                                .selected_text(format!(
                                                    "{} canal(es)",
                                                    settings.input_channels
                                                ))
                                                .width(ui.available_width())
                                                .show_ui(ui, |ui| {
                                                    ui.selectable_value(
                                                        &mut settings.input_channels,
                                                        1,
                                                        "1 (mono)",
                                                    );
                                                    ui.selectable_value(
                                                        &mut settings.input_channels,
                                                        2,
                                                        "2 (estéreo)",
                                                    );
                                                });
                                            });
                                            settings_toggle_row(
                                                ui,
                                                "Monitoreo",
                                                &mut settings.input_monitoring,
                                            );
                                            settings_row(ui, "Latencia", |ui| {
                                                ui.add(
                                                    egui::DragValue::new(
                                                        &mut settings.input_latency_ms,
                                                    )
                                                    .speed(0.1)
                                                    .range(-200.0..=200.0)
                                                    .suffix(" ms"),
                                                );
                                            });

                                            ui.add_space(4.0);
                                            ui_kit::section_header(ui, "MIDI");
                                            settings_toggle_row(
                                                ui,
                                                "Entrada MIDI",
                                                &mut settings.midi_input_enabled,
                                            );
                                            if icon_text_button(
                                                ui,
                                                &self.icons.refresh,
                                                "Actualizar puertos",
                                                true,
                                            )
                                            .clicked()
                                            {
                                                refresh_midi = true;
                                            }
                                            if let Some(error) = &self.midi_ports_error {
                                                ui.label(
                                                    RichText::new(error)
                                                        .font(theme::font_ui(11.5))
                                                        .color(theme::palette::DANGER),
                                                );
                                            }
                                            let selected_midi = settings
                                                .midi_input_port
                                                .clone()
                                                .unwrap_or_else(|| {
                                                    "Primer puerto disponible".to_string()
                                                });
                                            settings_row(ui, "Puerto", |ui| {
                                                egui::ComboBox::from_id_salt(
                                                    "settings_midi_port",
                                                )
                                                .selected_text(selected_midi.as_str())
                                                .width(ui.available_width())
                                                .show_ui(ui, |ui| {
                                                    if ui
                                                        .selectable_label(
                                                            settings.midi_input_port.is_none(),
                                                            "Primer puerto disponible",
                                                        )
                                                        .clicked()
                                                    {
                                                        settings.midi_input_port = None;
                                                    }
                                                    for port in &midi_ports {
                                                        if ui
                                                            .selectable_label(
                                                                settings
                                                                    .midi_input_port
                                                                    .as_deref()
                                                                    == Some(
                                                                        port.address().as_str(),
                                                                    ),
                                                                port.label(),
                                                            )
                                                            .clicked()
                                                        {
                                                            settings.midi_input_port =
                                                                Some(port.address());
                                                        }
                                                    }
                                                });
                                            });
                                            if midi_ports.is_empty() {
                                                ui.label(
                                                    RichText::new(
                                                        "No hay puertos MIDI disponibles.",
                                                    )
                                                    .font(theme::font_ui(11.5))
                                                    .color(theme::palette::N7),
                                                );
                                            }
                                            settings_row(ui, "Cuantización", |ui| {
                                                ui.add(
                                                    egui::DragValue::new(
                                                        &mut settings.midi_quantize,
                                                    )
                                                    .speed(0.01)
                                                    .range(0.0625..=4.0)
                                                    .suffix(" beats"),
                                                );
                                            });

                                            ui.add_space(4.0);
                                            ui_kit::section_header(ui, "Prueba");
                                            settings_toggle_row(
                                                ui,
                                                "Tono de prueba 440 Hz",
                                                &mut settings.test_tone,
                                            );
                                        }
                                        SettingsSection::Video => {
                                            ui_kit::section_header(ui, "Monitor de video");
                                            settings_row(ui, "Posición", |ui| {
                                                egui::ComboBox::from_id_salt(
                                                    "settings_video_position",
                                                )
                                                .selected_text(settings.video_panel.label())
                                                .width(ui.available_width())
                                                .show_ui(ui, |ui| {
                                                    for position in VideoPanelPosition::all() {
                                                        ui.selectable_value(
                                                            &mut settings.video_panel,
                                                            position,
                                                            position.label(),
                                                        );
                                                    }
                                                });
                                            });
                                            settings_row(ui, "Tamaño", |ui| {
                                                panel_slider(
                                                    ui,
                                                    &mut settings.video_panel_size,
                                                    120.0..=900.0,
                                                    " px",
                                                    0,
                                                    320.0,
                                                );
                                            });
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new(
                                                    "El tamaño también se puede ajustar arrastrando \
                                                     el borde del monitor en la ventana principal.",
                                                )
                                                .font(theme::font_ui(11.5))
                                                .color(theme::palette::N7),
                                            );
                                        }
                                        SettingsSection::Plugins => {
                                            ui_kit::section_header(ui, "Ventanas de plugins");
                                            settings_toggle_row(
                                                ui,
                                                "Flotar editores",
                                                &mut settings.native_plugin_windows_float,
                                            );
                                            ui.label(
                                                RichText::new(
                                                    "Fallback Hyprland para flotar los editores de \
                                                     plugins; los hints X11 se aplican siempre.",
                                                )
                                                .font(theme::font_ui(11.5))
                                                .color(theme::palette::N7),
                                            );
                                        }
                                        SettingsSection::Appearance => {
                                            ui_kit::section_header(ui, "Piano roll");
                                            settings_row(ui, "Ventana flotante", |ui| {
                                                ui.label(ui_kit::data_label(
                                                    format!(
                                                        "{:.0} × {:.0}",
                                                        settings.piano_roll_float_size[0],
                                                        settings.piano_roll_float_size[1]
                                                    ),
                                                    theme::palette::N8,
                                                ));
                                            });
                                            ui.add_space(4.0);
                                            if ui_kit::button(
                                                ui,
                                                ui_kit::ButtonKind::Secondary,
                                                "Restablecer tamaño",
                                            )
                                            .clicked()
                                            {
                                                settings.piano_roll_float_size = [980.0, 620.0];
                                                settings.piano_roll_float_pos = None;
                                            }
                                            ui.add_space(8.0);
                                            ui.label(
                                                RichText::new(
                                                    "El tamaño se recuerda la próxima vez que \
                                                     abras el piano roll flotante.",
                                                )
                                                .font(theme::font_ui(11.5))
                                                .color(theme::palette::N7),
                                            );
                                        }
                                        SettingsSection::Shortcuts => {
                                            ui_kit::section_header(ui, "Atajos de teclado");
                                            ui.label(
                                                RichText::new(
                                                    "Ctrl+K abre la búsqueda de comandos. Estos \
                                                     atajos funcionan en cualquier momento.",
                                                )
                                                .font(theme::font_ui(11.5))
                                                .color(theme::palette::N7),
                                            );
                                            ui.add_space(4.0);
                                            settings_shortcut_row(
                                                ui,
                                                "Buscar comandos",
                                                "Ctrl+K",
                                            );
                                            for command in
                                                COMMANDS.iter().filter(|command| {
                                                    command.shortcut.is_some()
                                                })
                                            {
                                                if let Some(shortcut) = command.shortcut {
                                                    settings_shortcut_row(
                                                        ui,
                                                        command.name,
                                                        shortcut,
                                                    );
                                                }
                                            }
                                        }
                                    }
                                });
                        },
                    );
                });
                dialog_footer(ui, |ui| {
                    if ui_kit::button(ui, ui_kit::ButtonKind::Primary, "Guardar").clicked() {
                        self.settings = settings.clone();
                        self.settings.save();
                        self.monitor.position = settings.video_panel;
                        if let Some(handle) = &self.handle {
                            handle.set_test_tone(settings.test_tone);
                        }
                        if !self.recording {
                            self.input_engine = None;
                            self.input_handle = None;
                        }
                        self.set_status("Ajustes guardados");
                    }
                });
            });
        self.settings_section = section;
        if restart {
            self.settings = settings;
            self.start_audio();
        } else {
            self.settings = settings;
        }
        if refresh_midi {
            self.refresh_midi_ports();
        }
        self.apply_midi_settings(previous_midi_enabled, previous_midi_port);
        self.show_settings = open;
    }

    fn show_export_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.export_dialog else {
            return;
        };
        let project_rate = self.history.project().sample_rate;
        let has_audio = self.history.project().duration_samples().max(0) > 0;
        let support = self.ffmpeg_encoders;
        let mut open = true;
        let mut accept = false;
        let mut cancel = false;

        dialog_window("Exportar audio")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(400.0);

                ui.horizontal(|ui| {
                    ui.label("Formato");
                    egui::ComboBox::from_id_salt("export_format")
                        .selected_text(draft.format.label())
                        .width(250.0)
                        .show_ui(ui, |ui| {
                            for format in ExportFormat::ALL {
                                let available = format.is_available(support);
                                ui.add_enabled_ui(available, |ui| {
                                    let response = ui.selectable_value(
                                        &mut draft.format,
                                        format,
                                        format.label(),
                                    );
                                    if !available {
                                        let _ = response.on_disabled_hover_text(format!(
                                            "El codificador para {} no está disponible en el ffmpeg del sistema",
                                            format.filter_name()
                                        ));
                                    }
                                });
                            }
                        });
                });

                ui.horizontal(|ui| {
                    ui.label("Muestreo");
                    let selected = draft
                        .sample_rate
                        .map(|rate| format!("{rate} Hz"))
                        .unwrap_or_else(|| format!("Del proyecto ({project_rate} Hz)"));
                    egui::ComboBox::from_id_salt("export_sample_rate")
                        .selected_text(selected)
                        .width(250.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(
                                    draft.sample_rate.is_none(),
                                    format!("Del proyecto ({project_rate} Hz)"),
                                )
                                .clicked()
                            {
                                draft.sample_rate = None;
                            }
                            for rate in SAMPLE_RATES {
                                if rate == project_rate {
                                    continue;
                                }
                                ui.selectable_value(
                                    &mut draft.sample_rate,
                                    Some(rate),
                                    format!("{rate} Hz"),
                                );
                            }
                        });
                });

                ui.horizontal(|ui| {
                    ui.label("Canales");
                    egui::ComboBox::from_id_salt("export_channels")
                        .selected_text(draft.channels.label())
                        .width(250.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut draft.channels,
                                ExportChannels::Stereo,
                                ExportChannels::Stereo.label(),
                            );
                            ui.selectable_value(
                                &mut draft.channels,
                                ExportChannels::Mono,
                                ExportChannels::Mono.label(),
                            );
                        });
                });

                match draft.format {
                    ExportFormat::Ogg | ExportFormat::Mp3 => {
                        ui.horizontal(|ui| {
                            ui.label("Calidad");
                            egui::ComboBox::from_id_salt("export_bitrate")
                                .selected_text(format!("{} kbps", draft.bitrate_kbps))
                                .width(250.0)
                                .show_ui(ui, |ui| {
                                    for bitrate in BITRATES_KBPS {
                                        ui.selectable_value(
                                            &mut draft.bitrate_kbps,
                                            bitrate,
                                            format!("{bitrate} kbps"),
                                        );
                                    }
                                });
                        });
                    }
                    ExportFormat::Flac => {
                        ui.add(
                            egui::Slider::new(
                                &mut draft.flac_compression_level,
                                0..=MAX_FLAC_COMPRESSION,
                            )
                            .text("Compresión FLAC"),
                        );
                    }
                    ExportFormat::Wav16
                    | ExportFormat::Wav24
                    | ExportFormat::Wav32f => {}
                }

                ui.add_space(4.0);
                ui.checkbox(&mut draft.normalize, "Normalizar pico a -1 dBFS");
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "{} · {} Hz · {}",
                        draft.format.label(),
                        draft.resolved_sample_rate(project_rate),
                        draft.channels.label()
                    ))
                    .small()
                    .color(theme::TEXT_DIM),
                );

                dialog_footer(ui, |ui| {
                    let format_available = draft.format.is_available(support);
                    let can_export = has_audio && format_available;
                    let export = ui.add_enabled_ui(can_export, |ui| {
                        ui_kit::button(ui, ui_kit::ButtonKind::Primary, "Exportar")
                    });
                    if export.inner.clicked() {
                        accept = true;
                    }
                    if !format_available {
                        let _ = export.response.on_disabled_hover_text(format!(
                            "El codificador para {} no está disponible en el ffmpeg del sistema",
                            draft.format.filter_name()
                        ));
                    } else if !has_audio {
                        let _ = export
                            .response
                            .on_disabled_hover_text("No hay audio en el proyecto");
                    }
                    if ui_kit::button(ui, ui_kit::ButtonKind::Secondary, "Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });

        if accept {
            self.export_dialog = None;
            self.start_export(draft);
            ctx.request_repaint();
        } else if cancel || !open {
            self.export_dialog = None;
        } else {
            self.export_dialog = Some(draft);
        }
    }

    fn show_export_progress(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.export_job else {
            return;
        };
        let progress = job.progress.clamp(0.0, 1.0);
        let stage = job.stage.label();
        let mut cancel = false;
        let _ = egui::Modal::new(egui::Id::unique("klyntone-export-progress"))
            .frame(dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(400.0);
                ui.heading("Exportando audio");
                ui.add_space(4.0);
                ui.label(format!("«{}»", job.name));
                ui.label(RichText::new(stage).small().color(theme::TEXT_DIM));
                ui.add_space(8.0);
                ui.add(
                    egui::ProgressBar::new(progress)
                        .show_percentage()
                        .animate(true),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "{:.0} % · {:.1} s",
                        progress * 100.0,
                        job.elapsed().as_secs_f32()
                    ))
                    .small()
                    .color(theme::TEXT_DIM),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancelar").clicked() {
                        cancel = true;
                    }
                    ui.label(
                        RichText::new("La UI sigue disponible mientras se exporta.")
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                });
            });
        if cancel {
            job.cancel();
            self.set_status("Cancelando exportación…");
        }
    }

    fn show_about_window(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let mut open = true;
        dialog_window("Acerca de Klyntone")
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading("Klyntone");
                ui.label(format!("Versión {}", env!("CARGO_PKG_VERSION")));
                ui.label("Editor de audio multipista con video integrado.");
                ui.label("Licencia GPL-3.0-or-later.");
                ui.separator();
                ui.label("Hecho con Rust, egui, cpal y FFmpeg.");
            });
        self.show_about = open;
    }

    fn show_import_progress(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.import_job else {
            return;
        };
        let progress = job.progress.clamp(0.0, 1.0);
        let mut cancel = false;
        let _ = egui::Modal::new(egui::Id::unique("klyntone-import-progress"))
            .frame(dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.heading(job.kind.heading());
                ui.add_space(4.0);
                ui.label(format!("«{}»", job.name));
                ui.add_space(8.0);
                ui.add(
                    egui::ProgressBar::new(progress)
                        .show_percentage()
                        .animate(true),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "{:.0} % · {:.1} s",
                        progress * 100.0,
                        job.elapsed().as_secs_f32()
                    ))
                    .small()
                    .color(theme::TEXT_DIM),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancelar").clicked() {
                        cancel = true;
                    }
                    ui.label(
                        RichText::new("La UI sigue disponible mientras se decodifica.")
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                });
            });
        if cancel {
            job.cancel();
            self.set_status("Cancelando importación…");
        }
    }

    fn show_project_load_progress(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.project_load_job else {
            return;
        };
        let progress = job.progress.clamp(0.0, 1.0);
        let stage = job.stage.label();
        let mut cancel = false;
        let _ = egui::Modal::new(egui::Id::unique("klyntone-project-load-progress"))
            .frame(dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.heading(format!("Abriendo «{}»…", job.name));
                ui.add_space(4.0);
                ui.label(&stage);
                ui.add_space(8.0);
                ui.add(
                    egui::ProgressBar::new(progress)
                        .show_percentage()
                        .animate(true),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "{:.0} % · {:.1} s",
                        progress * 100.0,
                        job.elapsed().as_secs_f32()
                    ))
                    .small()
                    .color(theme::TEXT_DIM),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancelar").clicked() {
                        cancel = true;
                    }
                    ui.label(
                        RichText::new(
                            "La UI sigue disponible. Si cancelás, el proyecto actual no cambia.",
                        )
                        .small()
                        .color(theme::TEXT_DIM),
                    );
                });
            });
        if cancel {
            job.cancel();
            self.set_status("Cancelando apertura…");
        }
    }

    fn show_confirm_new(&mut self, ctx: &egui::Context) {
        if !self.confirm_new {
            return;
        }
        let mut open = true;
        dialog_window("Cambios sin guardar")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label("El proyecto tiene cambios sin guardar.");
                dialog_footer(ui, |ui| {
                    if ui_kit::button(ui, ui_kit::ButtonKind::Danger, "Descartar y crear nuevo")
                        .clicked()
                    {
                        self.confirm_new = false;
                        self.new_project();
                    }
                    if ui_kit::button(ui, ui_kit::ButtonKind::Secondary, "Cancelar").clicked() {
                        self.confirm_new = false;
                    }
                });
            });
        self.confirm_new = open && self.confirm_new;
    }

    fn show_rename_track_window(&mut self, ctx: &egui::Context) {
        let Some((track_id, mut name)) = self.rename_track.clone() else {
            return;
        };
        let mut needs_focus = self.rename_track_needs_focus;
        let mut open = true;
        let mut accept = false;
        let mut cancel = false;
        dialog_window("Renombrar pista")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                let response = ui.text_edit_singleline(&mut name);
                if needs_focus {
                    response.request_focus();
                    needs_focus = false;
                }
                if ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    accept = true;
                }
                dialog_footer(ui, |ui| {
                    if ui_kit::button(ui, ui_kit::ButtonKind::Primary, "Aceptar").clicked() {
                        accept = true;
                    }
                    if ui_kit::button(ui, ui_kit::ButtonKind::Secondary, "Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });
        self.rename_track_needs_focus = needs_focus;
        if accept {
            self.rename_track = None;
            self.rename_track_now(track_id, name);
        } else if cancel || !open {
            self.rename_track = None;
        } else if let Some((_, current)) = &mut self.rename_track {
            *current = name;
        }
    }

    fn rename_track_now(&mut self, track: TrackId, name: String) {
        let name = name.trim().to_string();
        if name.is_empty() {
            self.set_status("El nombre de la pista no puede estar vacío");
            return;
        }
        let result = self.history.edit("Renombrar pista", |project| {
            let Some(slot) = project.track_mut(track) else {
                return Err(ProjectError::TrackNotFound(track));
            };
            slot.name = name.clone();
            Ok(())
        });
        match result {
            Ok(()) => self.set_status("Pista renombrada"),
            Err(error) => self.set_status(format!("No se pudo renombrar: {error}")),
        }
    }

    fn show_confirm_delete_track(&mut self, ctx: &egui::Context) {
        let Some(track_id) = self.confirm_delete_track else {
            return;
        };
        let Some(track) = self.history.project().track(track_id) else {
            self.confirm_delete_track = None;
            return;
        };
        let name = track.name.clone();
        let clips = track.clips.len() + track.midi_clips.len();
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        dialog_window("Eliminar pista")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(format!(
                    "La pista «{name}» tiene {clips} clip(s). ¿Eliminarla junto con sus clips?"
                ));
                ui.label("Podés deshacerlo con Ctrl+Z.");
                dialog_footer(ui, |ui| {
                    if ui_kit::button(ui, ui_kit::ButtonKind::Danger, "Eliminar").clicked() {
                        confirm = true;
                    }
                    if ui_kit::button(ui, ui_kit::ButtonKind::Secondary, "Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });
        if confirm {
            self.delete_track_now(track_id);
        } else if cancel || !open {
            self.confirm_delete_track = None;
        }
    }
}

impl eframe::App for KlyntoneApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        #[cfg(target_os = "windows")]
        crate::platform::hang_watchdog::beat();
        let ctx = ui.ctx().clone();
        self.handle_command_palette_shortcut(&ctx);
        if !self.command_palette.open
            && ctx.input(|input| input.modifiers.command && input.key_pressed(egui::Key::E))
            && let Some(track_id) = self.timeline.selected_track
            && let Some(slot) = self
                .history
                .project()
                .track(track_id)
                .and_then(|track| track.instrument.as_ref())
        {
            let slot_id = slot.id;
            self.open_native_editor(slot_id);
        }
        self.capture_native_parent(frame);
        self.poll_native_editors(&ctx);
        self.drain_analysis();
        self.drain_midi_events();
        if self.history.revision() != self.last_snapshot_revision {
            self.automation_store
                .store(Arc::new(self.history.project().automation.clone()));
            self.publish_midi_clips();
            self.rebuild_snapshot();
        }
        self.maybe_autosave();
        let title = format!(
            "Klyntone — {}{}",
            self.history.project().name,
            if self.history.is_dirty() { " *" } else { "" }
        );
        if title != self.last_window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_window_title = title;
        }

        if let Some(handle) = &self.handle
            && handle.processor_error()
        {
            self.master_fx_error = Some("un plugin del master devolvió un error".to_string());
            handle.clear_processor_error();
        }

        if let Some(rx) = &self.plugin_render_rx {
            match rx.try_recv() {
                Ok(outcome) => {
                    self.plugin_render_rx = None;
                    self.plugin_render_in_flight = false;
                    self.handle_plugin_render(outcome);
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
                Err(TryRecvError::Disconnected) => {
                    self.plugin_render_rx = None;
                    self.plugin_render_in_flight = false;
                    self.set_status("El proceso del plugin terminó inesperadamente");
                }
            }
        }

        if let Some(rx) = &self.vsti_render_rx {
            match rx.try_recv() {
                Ok(outcome) => {
                    self.vsti_render_rx = None;
                    self.vsti_render_in_flight = false;
                    self.handle_vsti_render(outcome);
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
                Err(TryRecvError::Disconnected) => {
                    self.vsti_render_rx = None;
                    self.vsti_render_in_flight = false;
                    self.set_status("El proceso VSTi terminó inesperadamente");
                }
            }
        }

        if let Some(deadline) = self.auto_record_deadline {
            if Instant::now() >= deadline {
                self.auto_record_deadline = None;
                if self.recording {
                    self.stop_recording();
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        let playing = self.is_playing();
        if playing || self.recording {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.was_playing {
            ctx.request_repaint();
        } else if self.history.is_dirty() {
            // Keep the UI ticking so autosave runs even when the user is idle.
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        self.was_playing = playing;

        self.handle_shortcuts(&ctx);
        self.process_computer_keyboard(&ctx);
        self.update_video_frame(&ctx);

        self.show_menu_bar(ui);
        self.show_control_bar(ui);
        self.poll_import_job(&ctx);
        self.poll_project_load_job(&ctx);
        self.poll_export_job(&ctx);
        self.show_status_bar(ui);
        self.show_video_panel(ui);
        self.show_inspector(ui);
        self.show_timeline(ui);

        self.show_settings_window(&ctx);
        self.show_setup_check_window(&ctx);
        self.show_catalog_window(&ctx);
        self.show_plugin_picker_window(&ctx);
        self.show_missing_uhe_data_window(&ctx);
        self.show_windows_bridge_window(&ctx);
        self.show_effect_editor_window(&ctx);
        self.show_automation_editor_window(&ctx);
        self.show_native_editor_control_bars(&ctx);
        self.show_about_window(&ctx);
        self.show_import_progress(&ctx);
        self.show_project_load_progress(&ctx);
        self.show_export_dialog(&ctx);
        self.show_export_progress(&ctx);
        self.show_confirm_new(&ctx);
        self.show_rename_track_window(&ctx);
        self.show_confirm_delete_track(&ctx);
        self.sample_editor.show(&ctx);
        if self.sample_editor.take_apply() {
            self.apply_sample_editor();
        }
        if self.sample_editor.take_cancel() {
            self.sample_editor.close();
        }
        if self.settings.piano_roll_mode == PianoRollMode::Floating {
            let size = egui::vec2(
                self.settings.piano_roll_float_size[0],
                self.settings.piano_roll_float_size[1],
            );
            let pos = self
                .settings
                .piano_roll_float_pos
                .map(|pos| egui::pos2(pos[0], pos[1]));
            self.piano_roll.set_window_geometry(size, pos);
            self.sync_piano_roll_playhead();
            self.piano_roll.show_window(&ctx);
            if let Some((size, pos)) = self.piano_roll.window_geometry() {
                let new_size = [size.x, size.y];
                let new_pos = pos.map(|pos| [pos.x, pos.y]);
                let size_changed = (new_size[0] - self.settings.piano_roll_float_size[0]).abs()
                    > 1.0
                    || (new_size[1] - self.settings.piano_roll_float_size[1]).abs() > 1.0;
                let pos_changed = match (new_pos, self.settings.piano_roll_float_pos) {
                    (Some(a), Some(b)) => (a[0] - b[0]).abs() > 1.0 || (a[1] - b[1]).abs() > 1.0,
                    (Some(_), None) => true,
                    _ => false,
                };
                if size_changed || pos_changed {
                    self.settings.piano_roll_float_size = new_size;
                    self.settings.piano_roll_float_pos = new_pos;
                    if !ctx.input(|input| input.pointer.any_down()) {
                        self.settings.save();
                    }
                }
            }
            if self.piano_roll.take_dock_request() {
                self.settings.piano_roll_mode = PianoRollMode::Dock;
                self.settings.bottom_dock_tab = BottomDockTab::PianoRoll;
                self.settings.save();
            }
        }
        if self.piano_roll.take_apply() {
            self.apply_piano_roll();
        }
        if self.piano_roll.take_cancel() {
            self.close_piano_roll();
            self.settings.bottom_dock_tab = BottomDockTab::Video;
        }
        self.piano_roll.poll_pointer_release(&ctx);
        self.drain_piano_roll_preview();
        self.show_command_palette(&ctx);
        self.show_toasts(&ctx);

        if let Some(handle) = &self.handle {
            handle.set_test_tone(self.settings.test_tone);
        }
    }

    fn on_exit(&mut self) {
        self.set_computer_keyboard_enabled(false);
        if self.midi_recording {
            self.stop_midi_recording();
        }
        if self.recording {
            self.stop_recording();
        }
        if self.history.is_dirty() {
            let base = self
                .project_path
                .clone()
                .unwrap_or_else(|| Settings::config_dir().join("untitled.klyntone"));
            let path = self.autosave_path_for(&base);
            if let Err(error) = self.history.project().save(&path) {
                tracing::warn!(%error, path = %path.display(), "final autosave failed");
            }
        }
        let project_path = self
            .project_path
            .clone()
            .unwrap_or_else(|| Settings::config_dir().join("untitled.klyntone"));
        self.save_plugin_states_for(Some(&project_path));
        self.settings.timeline_zoom = self.timeline.pixels_per_second;
        self.settings.save();
    }
}

/// Saves an editor's state to its sidecar, or keeps it in memory when the
/// project has no path yet.
///
/// The memory cache is what [`KlyntoneApp::restore_plugin_states`] applies
/// after rebuilding the engine, so untitled projects do not lose changes made
/// in a native editor.
fn persist_plugin_state(
    slot_id: PluginSlotId,
    slot_name: &str,
    data: &[u8],
    sidecar: Option<&Path>,
    cache: &mut HashMap<PluginSlotId, Vec<u8>>,
) {
    if let Some(path) = sidecar {
        match crate::plugin_state::save_state_file(path, data) {
            Ok(()) => {
                cache.remove(&slot_id);
                return;
            }
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "plugin state save failed");
            }
        }
    }
    cache.insert(slot_id, data.to_vec());
    tracing::debug!(plugin = %slot_name, "plugin editor state kept in memory");
}

fn command_search_id() -> egui::Id {
    egui::Id::unique("klyntone-command-search")
}

/// Case- and accent-insensitive folding for the palette search.
fn search_fold(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'Á' | 'À' | 'Ä' | 'Â' | 'Ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'Ó' | 'Ò' | 'Ö' | 'Ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => 'u',
            'ñ' | 'Ñ' => 'n',
            'ç' | 'Ç' => 'c',
            other => other.to_ascii_lowercase(),
        })
        .collect()
}

fn toast_kind_for(message: &str) -> ToastKind {
    let message = search_fold(message);
    let is_error = [
        "no se pudo",
        "error",
        "falló",
        "fallo",
        "terminó inesperadamente",
        "no está",
        "no se encontró",
        "deshabilitado",
        "inválid",
    ]
    .iter()
    .any(|needle| message.contains(needle));
    if is_error {
        ToastKind::Error
    } else if ["falta", "no hay", "sin pista", "advertencia"]
        .iter()
        .any(|needle| message.contains(needle))
    {
        ToastKind::Warning
    } else {
        ToastKind::Info
    }
}

/// 28px uppercase group header used inside the palette (§7.15).
fn command_group_header(ui: &mut egui::Ui, label: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(560.0, 28.0), Sense::hover());
    let galley = ui.painter().layout_no_wrap(
        label.to_uppercase(),
        theme::font_ui_semibold(10.5),
        theme::palette::N7,
    );
    let position = egui::pos2(rect.left() + 16.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(position, galley, theme::palette::N7);
}

/// One 36px palette row: icon, highlighted name, category and shortcut chip.
#[allow(clippy::too_many_arguments)]
fn command_row(
    ui: &mut egui::Ui,
    icons: &IconSet,
    command: &CommandSpec,
    needle: Option<&str>,
    selected: bool,
    available: bool,
    reason: Option<&str>,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(560.0, 36.0), Sense::click());
    let hovered = response.hovered();
    let painter = ui.painter();
    if selected {
        painter.rect_filled(
            rect,
            CornerRadius::same(theme::radius::CONTROL),
            theme::palette::A700,
        );
    } else if hovered {
        painter.rect_filled(
            rect,
            CornerRadius::same(theme::radius::CONTROL),
            theme::palette::N4,
        );
    }

    let icon_color = if !available {
        theme::palette::N7.gamma_multiply(0.45)
    } else if selected {
        theme::palette::A300
    } else {
        theme::palette::N7
    };
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 22.0, rect.center().y),
        Vec2::splat(16.0),
    );
    paint_icon(painter, command.icon.texture(icons), icon_rect, icon_color);

    // Right side: shortcut chip, then category (or the unavailable reason).
    let mut right = rect.right() - 12.0;
    if let Some(shortcut) = command.shortcut {
        let text_color = if available {
            theme::palette::N8
        } else {
            theme::palette::N7.gamma_multiply(0.5)
        };
        let galley =
            painter.layout_no_wrap(shortcut.to_owned(), theme::font_data(11.0), text_color);
        let chip_width = galley.size().x + 12.0;
        let chip_rect = egui::Rect::from_min_size(
            egui::pos2(right - chip_width, rect.center().y - 9.0),
            egui::vec2(chip_width, 18.0),
        );
        painter.rect_filled(
            chip_rect,
            CornerRadius::same(theme::radius::CONTROL),
            theme::palette::N3,
        );
        painter.galley(
            egui::pos2(
                chip_rect.center().x - galley.size().x / 2.0,
                chip_rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            text_color,
        );
        right = chip_rect.left() - 12.0;
    }
    let (category, category_color) = match reason {
        Some(reason) => (reason.to_owned(), theme::palette::N7.gamma_multiply(0.7)),
        None => (command.category.label().to_owned(), theme::palette::N7),
    };
    let category_galley = painter.layout_no_wrap(category, theme::font_ui(11.0), category_color);
    let category_x = right - category_galley.size().x;
    painter.galley(
        egui::pos2(category_x, rect.center().y - category_galley.size().y / 2.0),
        category_galley,
        category_color,
    );

    let name_color = if !available {
        theme::palette::N7.gamma_multiply(0.5)
    } else if selected {
        theme::palette::A200
    } else {
        theme::palette::N9
    };
    let match_color = if available {
        theme::palette::A300
    } else {
        theme::palette::N7.gamma_multiply(0.5)
    };
    paint_command_name(
        painter,
        egui::pos2(rect.left() + 38.0, rect.center().y),
        command.name,
        needle,
        name_color,
        match_color,
        (category_x - 12.0) - (rect.left() + 38.0),
    );

    if response.has_focus() {
        ui_kit::focus_ring_for(ui, &response, theme::radius::CONTROL);
    }
    response.on_hover_text(reason.unwrap_or(command.name))
}

/// Paints a command name, coloring the matched substring in `a300` (§7.3).
#[allow(clippy::too_many_arguments)]
fn paint_command_name(
    painter: &egui::Painter,
    center_left: egui::Pos2,
    name: &str,
    needle: Option<&str>,
    base_color: Color32,
    match_color: Color32,
    max_width: f32,
) {
    let characters: Vec<char> = name.chars().collect();
    let folded = search_fold(name);
    let range = needle
        .filter(|needle| !needle.is_empty())
        .and_then(|needle| {
            folded.find(needle).map(|byte_start| {
                let start = folded[..byte_start].chars().count();
                let end = start + needle.chars().count();
                (start, end)
            })
        });

    let mut segments: Vec<(usize, usize, Color32)> = Vec::new();
    match range {
        Some((start, end)) => {
            segments.push((0, start.min(characters.len()), base_color));
            segments.push((
                start.min(characters.len()),
                end.min(characters.len()),
                match_color,
            ));
            segments.push((end.min(characters.len()), characters.len(), base_color));
        }
        None => segments.push((0, characters.len(), base_color)),
    }

    let font = theme::font_ui_medium(13.0);
    let mut x = center_left.x;
    for (start, end, color) in segments {
        if start >= end {
            continue;
        }
        let text: String = characters[start..end].iter().collect();
        let galley = painter.layout_no_wrap(text, font.clone(), color);
        if x > center_left.x + max_width {
            break;
        }
        painter.galley(
            egui::pos2(x, center_left.y - galley.size().y / 2.0),
            galley.clone(),
            color,
        );
        x += galley.size().x;
    }
}

/// Dialog surface from §7.14: `n2` fill, `n5` border, 8px radius and 16px body
/// padding. The shadow is the one from §5 for popups and windows.
fn dialog_frame() -> Frame {
    Frame::new()
        .fill(theme::palette::N2)
        .stroke(Stroke::new(1.0, theme::palette::N5))
        .corner_radius(CornerRadius::same(theme::radius::PANEL))
        .inner_margin(egui::Margin::same(16))
        .shadow(egui::Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: theme::palette::SHADOW,
        })
}

/// 36px header: 20px title atom plus 8px of vertical padding per side.
fn dialog_title_frame() -> Frame {
    Frame::new().inner_margin(egui::Margin {
        left: 16,
        right: 12,
        top: 8,
        bottom: 8,
    })
}

/// Title rendered at 14px/600 (§7.14) instead of egui's global 18px heading.
fn dialog_title_atom(title: &str) -> egui::Atom<'static> {
    let title = title.to_owned();
    egui::Atom::paint(egui::vec2(240.0, 20.0), move |ui, args| {
        ui.painter().text(
            args.rect.left_center(),
            egui::Align2::LEFT_CENTER,
            &title,
            theme::font_ui_semibold(14.0),
            theme::palette::N9,
        );
    })
}

/// A styled dialog window. Callers keep their own `open` handling; the frame,
/// title size and radius come from §7.14.
fn dialog_window(title: &str) -> egui::Window<'static> {
    egui::Window::new(dialog_title_atom(title))
        .id(egui::Id::unique(("klyntone-dialog", title)))
        .collapsible(false)
        .frame(dialog_frame())
        .title_frame(dialog_title_frame())
}

/// 48px dialog footer: 1px `n4` rule and right-aligned buttons. The first
/// button added is the rightmost one, so callers add the primary action first.
fn dialog_footer<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(8.0);
    let (rule, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rule.x_range(),
        rule.center().y,
        Stroke::new(1.0, theme::palette::N4),
    );
    ui.add_space(4.0);
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 48.0),
        Layout::right_to_left(Align::Center),
        add,
    )
    .inner
}

/// Toolbar/catalog button with an icon and its text. Dialogs still keep the
/// text as the primary label (§11.1).
fn icon_text_button(
    ui: &mut egui::Ui,
    icon: &egui::TextureHandle,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let image = egui::Image::new(icon).fit_to_exact_size(Vec2::splat(14.0));
    let button = egui::Button::image_and_text(image, label)
        .image_tint_follows_text_color(true)
        .min_size(egui::vec2(0.0, 26.0));
    ui.add_enabled(enabled, button)
}

/// 32px catalog/list row (§7.15): icon, 13px name, metadata on the right and
/// an optional `INST` pill. Hover is `n4`; selection is `a700`/`a200`.
fn plugin_list_row(
    ui: &mut egui::Ui,
    icon: &egui::TextureHandle,
    name: &str,
    format: &str,
    instrument: bool,
    selected: bool,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), Sense::click());
    let painter = ui.painter();
    if selected {
        painter.rect_filled(
            rect,
            CornerRadius::same(theme::radius::CONTROL),
            theme::palette::A700,
        );
    } else if response.hovered() {
        painter.rect_filled(
            rect,
            CornerRadius::same(theme::radius::CONTROL),
            theme::palette::N4,
        );
    }
    let fg = if selected {
        theme::palette::A200
    } else {
        theme::palette::N8
    };
    paint_icon(
        painter,
        icon,
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 14.0, rect.center().y),
            Vec2::splat(16.0),
        ),
        if selected {
            theme::palette::A300
        } else {
            theme::palette::N7
        },
    );
    let name_max = (rect.width() - 126.0).max(16.0);
    let name = elide_text(ui, name, theme::font_ui_medium(13.0), name_max);
    let name_galley = painter.layout_no_wrap(name, theme::font_ui_medium(13.0), fg);
    painter.galley(
        egui::pos2(
            rect.left() + 30.0,
            rect.center().y - name_galley.size().y / 2.0,
        ),
        name_galley,
        fg,
    );

    let mut right = rect.right() - 8.0;
    if instrument {
        let galley = painter.layout_no_wrap(
            "INST".to_owned(),
            theme::font_ui_semibold(9.5),
            theme::palette::A200,
        );
        let chip_width = galley.size().x + 10.0;
        let chip = egui::Rect::from_min_size(
            egui::pos2(right - chip_width, rect.center().y - 8.0),
            egui::vec2(chip_width, 16.0),
        );
        painter.rect_filled(
            chip,
            CornerRadius::same(theme::radius::PILL),
            theme::palette::A800,
        );
        painter.galley(
            egui::pos2(
                chip.center().x - galley.size().x / 2.0,
                chip.center().y - galley.size().y / 2.0,
            ),
            galley,
            theme::palette::A200,
        );
        right = chip.left() - 8.0;
    }
    let format_galley = painter.layout_no_wrap(
        format.to_owned(),
        theme::font_data(10.5),
        theme::palette::N7,
    );
    painter.galley(
        egui::pos2(
            right - format_galley.size().x,
            rect.center().y - format_galley.size().y / 2.0,
        ),
        format_galley,
        theme::palette::N7,
    );

    if response.has_focus() {
        ui_kit::focus_ring_for(ui, &response, theme::radius::CONTROL);
    }
    response
}

/// One dependency card from §7.19: `n3` surface, `n5` border and 8px radius.
/// The status chip always carries an icon and text, so the state never depends
/// on color alone (§7.15).
fn dependency_card(
    ui: &mut egui::Ui,
    name: &str,
    description: &str,
    chip_icon: &egui::TextureHandle,
    chip_label: &str,
    tone: ui_kit::ChipTone,
    detail: &str,
) -> egui::Response {
    let chip_width = status_chip_width(ui, chip_label);
    Frame::new()
        .fill(theme::palette::N3)
        .stroke(Stroke::new(1.0, theme::palette::N5))
        .corner_radius(CornerRadius::same(theme::radius::PANEL))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            let left_width = (ui.available_width() - chip_width - 12.0).max(120.0);
            let painter = ui.painter();
            let name_galley = painter.layout_no_wrap(
                name.to_owned(),
                theme::font_ui_semibold(13.0),
                theme::palette::N9,
            );
            let description_galley = painter.layout(
                description.to_owned(),
                theme::font_ui(11.5),
                theme::palette::N7,
                left_width,
            );
            let mut content_height = name_galley.size().y + 2.0 + description_galley.size().y;
            if !detail.is_empty() {
                content_height += 2.0
                    + painter
                        .layout(
                            detail.to_owned(),
                            theme::font_ui(11.5),
                            theme::palette::N7,
                            left_width,
                        )
                        .size()
                        .y;
            }
            let row_height = content_height.max(20.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(left_width, row_height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.label(
                            RichText::new(name)
                                .font(theme::font_ui_semibold(13.0))
                                .color(theme::palette::N9),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(description)
                                .font(theme::font_ui(11.5))
                                .color(theme::palette::N7),
                        );
                        if !detail.is_empty() {
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(detail)
                                    .font(theme::font_ui(11.5))
                                    .color(theme::palette::N7),
                            );
                        }
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    status_chip_with_icon(ui, chip_icon, chip_label, tone);
                });
            });
        })
        .response
}

fn status_chip_width(ui: &egui::Ui, label: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(
            label.to_owned(),
            theme::font_ui_medium(11.0),
            theme::palette::N8,
        )
        .size()
        .x
        + 34.0
}

/// Pill chip with a 12px status icon and its label (§7.15).
fn status_chip_with_icon(
    ui: &mut egui::Ui,
    icon: &egui::TextureHandle,
    label: &str,
    tone: ui_kit::ChipTone,
) -> egui::Response {
    let colors = tone.colors();
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), theme::font_ui_medium(11.0), colors.fg);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(galley.size().x + 34.0, 20.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(theme::radius::PILL), colors.bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(theme::radius::PILL),
        Stroke::new(1.0, colors.border),
        egui::StrokeKind::Inside,
    );
    paint_icon(
        painter,
        icon,
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 14.0, rect.center().y),
            Vec2::splat(12.0),
        ),
        colors.fg,
    );
    painter.galley(
        egui::pos2(rect.left() + 26.0, rect.center().y - galley.size().y / 2.0),
        galley,
        colors.fg,
    );
    response
}

/// 32px navigation row for the settings column (§7.19): selected is `a700`
/// with `a200` text and an `a300` icon, hover is `n4` (§6).
fn settings_nav_item(
    ui: &mut egui::Ui,
    icon: &egui::TextureHandle,
    label: &str,
    selected: bool,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), Sense::click());
    if selected {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(theme::radius::CONTROL),
            theme::palette::A700,
        );
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(theme::radius::CONTROL),
            Stroke::new(1.0, theme::palette::A500),
            egui::StrokeKind::Inside,
        );
    } else if response.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(theme::radius::CONTROL),
            theme::palette::N4,
        );
    }
    let fg = if selected {
        theme::palette::A200
    } else {
        theme::palette::N8
    };
    paint_icon(
        ui.painter(),
        icon,
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 18.0, rect.center().y),
            Vec2::splat(16.0),
        ),
        if selected {
            theme::palette::A300
        } else {
            theme::palette::N7
        },
    );
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::font_ui_medium(13.0), fg);
    ui.painter().galley(
        egui::pos2(rect.left() + 34.0, rect.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
    if response.has_focus() {
        ui_kit::focus_ring_for(ui, &response, theme::radius::CONTROL);
    }
    response
}

/// 28px read-only row for the shortcuts section: name on the left, the
/// shortcut in a mono keycap chip on the right (§7.3, §7.8).
fn settings_shortcut_row(ui: &mut egui::Ui, label: &str, shortcut: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), Sense::hover());
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(label.to_owned(), theme::font_ui(12.0), theme::palette::N8);
    painter.galley(
        egui::pos2(rect.left() + 4.0, rect.center().y - galley.size().y / 2.0),
        galley,
        theme::palette::N8,
    );
    let chip_galley = painter.layout_no_wrap(
        shortcut.to_owned(),
        theme::font_data(11.0),
        theme::palette::N8,
    );
    let chip_width = chip_galley.size().x + 12.0;
    let chip = egui::Rect::from_min_size(
        egui::pos2(rect.right() - 4.0 - chip_width, rect.center().y - 9.0),
        egui::vec2(chip_width, 18.0),
    );
    painter.rect_filled(
        chip,
        CornerRadius::same(theme::radius::CONTROL),
        theme::palette::N3,
    );
    painter.rect_stroke(
        chip,
        CornerRadius::same(theme::radius::CONTROL),
        Stroke::new(1.0, theme::palette::N5),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        egui::pos2(
            chip.center().x - chip_galley.size().x / 2.0,
            chip.center().y - chip_galley.size().y / 2.0,
        ),
        chip_galley,
        theme::palette::N8,
    );
}

/// 28px settings form row from §7.8: fixed 112px label column and a control
/// with the `n0` well and `n5` border. Numeric values use the mono font.
fn settings_row<R>(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.set_height(28.0);
        ui.allocate_ui_with_layout(
            egui::vec2(112.0, 28.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(
                    RichText::new(label)
                        .font(theme::font_ui(12.0))
                        .color(theme::palette::N8),
                );
            },
        );
        ui.scope(|ui| {
            field_scope(ui);
            ui.style_mut()
                .text_styles
                .insert(TextStyle::Button, theme::font_data(12.0));
            add(ui)
        })
        .inner
    })
    .inner
}

fn settings_toggle_row(ui: &mut egui::Ui, label: &str, value: &mut bool) -> egui::Response {
    settings_row(ui, label, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            toggle_switch(ui, value)
        })
        .inner
    })
}

fn chrome_widget_visuals(bg: Color32, fg: Color32, border: Color32) -> egui::style::WidgetVisuals {
    egui::style::WidgetVisuals {
        bg_fill: bg,
        weak_bg_fill: bg,
        bg_stroke: Stroke::new(1.0, border),
        corner_radius: CornerRadius::same(theme::radius::CONTROL),
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    }
}

/// Shared setup for a dropdown menu: fixed content width, no gaps between rows
/// and the `n4` separator color from §7.1.
fn menu_begin(ui: &mut egui::Ui, width: f32) {
    ui.set_min_width(width);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    ui.style_mut().visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, theme::palette::N4);
}

/// Menu bar item: 22px ghost button that follows §7.1 (`n4` hover, `a800`/`a200`
/// while its menu is open) and hosts the dropdown menu.
fn chrome_menu_button<R>(
    ui: &mut egui::Ui,
    label: &str,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        theme::font_ui_medium(12.5),
        theme::palette::N8,
    );
    let size = egui::vec2(galley.size().x + 20.0, 22.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let popup_id = egui::Popup::default_response_id(&response);
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let (bg, fg) = if open {
        (theme::palette::A800, theme::palette::A200)
    } else if pressed {
        (theme::palette::A700, theme::palette::A200)
    } else if hovered {
        (theme::palette::N4, theme::palette::N9)
    } else {
        (Color32::TRANSPARENT, theme::palette::N8)
    };

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if bg.a() > 0 {
            painter.rect_filled(rect, CornerRadius::same(theme::radius::CONTROL), bg);
        }
        let galley = painter.layout_no_wrap(label.to_owned(), theme::font_ui_medium(12.5), fg);
        painter.galley(
            egui::pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            fg,
        );
    }
    if response.has_focus() {
        ui_kit::focus_ring_for(ui, &response, theme::radius::CONTROL);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label));

    let _ = egui::Popup::menu(&response).show(content);
    response
}

/// A 28px menu row with a fixed 20px icon column, an optional right-aligned
/// monospace shortcut and an optional selection dot (check items and radios).
/// Items without an icon keep the column empty so all labels stay aligned
/// (§7.1, §11.1).
fn menu_entry(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    icon: Option<&egui::TextureHandle>,
    shortcut: Option<&str>,
    enabled: bool,
    marker: Option<bool>,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 28.0), sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let (bg, fg) = if !enabled {
        (
            Color32::TRANSPARENT,
            theme::palette::N7.gamma_multiply(0.55),
        )
    } else if pressed {
        (theme::palette::A700, theme::palette::A200)
    } else if hovered {
        (theme::palette::N4, theme::palette::N9)
    } else {
        (Color32::TRANSPARENT, theme::palette::N8)
    };

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if bg.a() > 0 {
            painter.rect_filled(rect, CornerRadius::same(theme::radius::CONTROL), bg);
        }
        if marker == Some(true) {
            painter.circle_filled(
                egui::pos2(rect.left() + 11.0, rect.center().y),
                2.5,
                if enabled {
                    theme::palette::A500
                } else {
                    theme::palette::N7.gamma_multiply(0.55)
                },
            );
        }
        if let Some(icon) = icon {
            let icon_tint = if !enabled {
                theme::palette::N7.gamma_multiply(0.45)
            } else if pressed {
                theme::palette::A300
            } else {
                fg
            };
            paint_icon(
                painter,
                icon,
                egui::Rect::from_center_size(
                    egui::pos2(rect.left() + 26.0, rect.center().y),
                    Vec2::splat(16.0),
                ),
                icon_tint,
            );
        }
        let galley = painter.layout_no_wrap(label.to_owned(), theme::font_ui(12.5), fg);
        painter.galley(
            egui::pos2(rect.left() + 42.0, rect.center().y - galley.size().y / 2.0),
            galley,
            fg,
        );
        if let Some(shortcut) = shortcut {
            let shortcut_color = if enabled {
                theme::palette::N7
            } else {
                theme::palette::N7.gamma_multiply(0.5)
            };
            let galley =
                painter.layout_no_wrap(shortcut.to_owned(), theme::font_data(11.0), shortcut_color);
            painter.galley(
                egui::pos2(
                    rect.right() - 10.0 - galley.size().x,
                    rect.center().y - galley.size().y / 2.0,
                ),
                galley,
                shortcut_color,
            );
        }
    }

    if response.has_focus() {
        ui_kit::focus_ring_for(ui, &response, theme::radius::CONTROL);
    }
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, label));
    response
}

fn menu_separator(ui: &mut egui::Ui, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 9.0), Sense::hover());
    ui.painter().hline(
        rect.left() + 8.0..=rect.right() - 8.0,
        rect.center().y,
        Stroke::new(1.0, theme::palette::N4),
    );
}

fn menu_heading(ui: &mut egui::Ui, width: f32, label: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 26.0), Sense::hover());
    let galley = ui.painter().layout_no_wrap(
        label.to_uppercase(),
        theme::font_ui_semibold(9.5),
        theme::palette::N7,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0),
        galley,
        theme::palette::N7,
    );
}

/// §7.2 time box: 20px tabular timecode over its format hint, inside an `n0`
/// well with an `n5` border.
fn time_well(ui: &mut egui::Ui, timecode: &str, hint: &str) {
    let timecode_galley = ui.painter().layout_no_wrap(
        timecode.to_owned(),
        theme::font_timecode(20.0),
        theme::palette::N9,
    );
    let hint_galley =
        ui.painter()
            .layout_no_wrap(hint.to_owned(), theme::font_data(9.0), theme::palette::N7);
    let width = timecode_galley.size().x.max(hint_galley.size().x) + 20.0;
    // The timecode and hint must both fit inside the 42px command bar. Sized
    // from the real galleys so the 20px row's leading cannot push the hint
    // past the well and over the ruler.
    let content_height = timecode_galley.size().y + hint_galley.size().y;
    let height = (content_height + 4.0).clamp(34.0, 40.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let well = Color32::from_rgba_unmultiplied(
        theme::palette::N0.r(),
        theme::palette::N0.g(),
        theme::palette::N0.b(),
        217,
    );
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(theme::radius::CONTROL), well);
    painter.rect_stroke(
        rect,
        CornerRadius::same(theme::radius::CONTROL),
        Stroke::new(1.0, theme::palette::N5),
        egui::StrokeKind::Inside,
    );
    let timecode_size = timecode_galley.size();
    painter.galley(
        egui::pos2(rect.center().x - timecode_size.x / 2.0, rect.top() + 1.0),
        timecode_galley,
        theme::palette::N9,
    );
    let hint_size = hint_galley.size();
    // Anchor the hint to the bottom edge: its leading overlaps the timecode
    // row's descent (never the digits) while keeping a 1px margin inside the
    // well, so it is not clipped by the border or painted over the ruler.
    painter.galley(
        egui::pos2(
            rect.center().x - hint_size.x / 2.0,
            (rect.bottom() - hint_size.y - 1.0).max(rect.top() + 1.0),
        ),
        hint_galley,
        theme::palette::N7,
    );
}

/// Snap-style toggle: `a700`/`a500`/`a300` when on (§6 selected state).
fn chrome_toggle(
    ui: &mut egui::Ui,
    icon: &egui::TextureHandle,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let (bg, border, fg) = if active || pressed {
        (
            theme::palette::A700,
            theme::palette::A500,
            theme::palette::A300,
        )
    } else if hovered {
        (theme::palette::N4, theme::palette::N6, theme::palette::N9)
    } else {
        (
            Color32::TRANSPARENT,
            Color32::TRANSPARENT,
            theme::palette::N7,
        )
    };
    let painter = ui.painter();
    if bg.a() > 0 {
        painter.rect_filled(rect, CornerRadius::same(theme::radius::CONTROL), bg);
    }
    if border.a() > 0 {
        painter.rect_stroke(
            rect,
            CornerRadius::same(theme::radius::CONTROL),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
    }
    paint_icon(
        painter,
        icon,
        egui::Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
        fg,
    );
    if response.has_focus() {
        ui_kit::focus_ring_for(ui, &response, theme::radius::CONTROL);
    }
    response.on_hover_text(tooltip)
}

/// Transport button of 30px: primary `a500` fill when playing, `rec` when
/// recording, ghost otherwise (§7.2).
fn chrome_transport_button(
    ui: &mut egui::Ui,
    icon: &egui::TextureHandle,
    active: bool,
    active_fill: Color32,
    active_icon: Color32,
    tooltip: &str,
    pulse: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let (bg, border, fg) = if active {
        (active_fill, active_fill, active_icon)
    } else if pressed {
        (
            theme::palette::A700,
            theme::palette::A500,
            theme::palette::A200,
        )
    } else if hovered {
        (theme::palette::N4, theme::palette::N6, theme::palette::N9)
    } else {
        (
            Color32::TRANSPARENT,
            Color32::TRANSPARENT,
            theme::palette::N8,
        )
    };
    let painter = ui.painter();
    if bg.a() > 0 {
        painter.rect_filled(rect, CornerRadius::same(theme::radius::CONTROL), bg);
    }
    if border.a() > 0 {
        painter.rect_stroke(
            rect,
            CornerRadius::same(theme::radius::CONTROL),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
    }
    paint_icon(
        painter,
        icon,
        egui::Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
        fg,
    );
    if pulse {
        // 1 Hz recording dot (§7.2).
        let phase = (ui.input(|input| input.time) * std::f64::consts::TAU).sin() as f32;
        let alpha = (120.0 + 120.0 * (phase * 0.5 + 0.5)) as u8;
        let dot = Color32::from_rgba_unmultiplied(
            theme::palette::N9.r(),
            theme::palette::N9.g(),
            theme::palette::N9.b(),
            alpha,
        );
        painter.circle_filled(egui::pos2(rect.right() - 7.0, rect.top() + 7.0), 2.5, dot);
    }
    if response.has_focus() {
        ui_kit::focus_ring_for(ui, &response, theme::radius::CONTROL);
    }
    response.on_hover_text(tooltip)
}

/// Compact ghost text button for the status bar.
fn chrome_text_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        theme::font_ui_medium(11.0),
        theme::palette::N8,
    );
    let size = egui::vec2(galley.size().x + 12.0, 18.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let (bg, fg) = if pressed {
        (theme::palette::A700, theme::palette::A200)
    } else if hovered {
        (theme::palette::N4, theme::palette::N9)
    } else {
        (Color32::TRANSPARENT, theme::palette::N8)
    };
    let painter = ui.painter();
    if bg.a() > 0 {
        painter.rect_filled(rect, CornerRadius::same(theme::radius::CONTROL), bg);
    }
    let galley = painter.layout_no_wrap(label.to_owned(), theme::font_ui_medium(11.0), fg);
    painter.galley(
        egui::pos2(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        fg,
    );
    if response.has_focus() {
        ui_kit::focus_ring_for(ui, &response, theme::radius::CONTROL);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label));
    response
}

fn status_dot(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 2.0, theme::palette::N5);
}

/// Truncates a path in the middle with an ellipsis (§7.12).
fn ellipsize_middle(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_owned();
    }
    let keep = max_chars.saturating_sub(1);
    let head = keep.div_ceil(2);
    let tail = keep - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(chars[chars.len() - tail..].iter());
    out
}

fn paint_control_bar_background(painter: &egui::Painter, rect: egui::Rect) {
    paint_horizontal_gradient(
        painter,
        rect,
        &[
            (0.0, theme::palette::COMMAND_BAR_GRADIENT[0]),
            (0.26, theme::palette::COMMAND_BAR_GRADIENT[1]),
            (0.58, theme::palette::COMMAND_BAR_GRADIENT[2]),
            (0.82, theme::palette::COMMAND_BAR_GRADIENT[3]),
            (1.0, theme::palette::COMMAND_BAR_GRADIENT[4]),
        ],
    );
    paint_vertical_gradient(
        painter,
        rect,
        theme::palette::COMMAND_BAR_SHEEN,
        theme::palette::COMMAND_BAR_SHADE,
    );
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, theme::palette::COMMAND_BAR_BORDER),
    );
}

fn paint_analysis(ui: &mut egui::Ui, frame: &AnalysisFrame) {
    if frame.bins > 0 {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(430.0, 110.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(4), theme::BG_DARKEST);
        for division in 1..4 {
            let y = rect.top() + rect.height() * division as f32 / 4.0;
            painter.line_segment(
                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                Stroke::new(1.0, theme::GRID_FAINT),
            );
        }
        let bins = frame.bins as usize;
        let mut points = Vec::with_capacity(bins);
        for (index, value) in frame.spectrum.iter().enumerate().take(bins) {
            let magnitude = value.max(1e-6);
            let db = (20.0 * magnitude.log10()).clamp(-90.0, 0.0);
            let x = rect.left() + rect.width() * index as f32 / bins.max(1) as f32;
            let y = rect.bottom() - rect.height() * (db + 90.0) / 90.0;
            points.push(egui::pos2(x, y));
        }
        if points.len() >= 2 {
            painter.add(egui::Shape::line(
                points,
                Stroke::new(1.5, theme::ACCENT_WARM),
            ));
        }
    }
    ui.horizontal_wrapped(|ui| {
        if let Some((left, right)) = frame.peak_db {
            ui.label(format!("Peak {left:.1} / {right:.1} dBFS"));
        }
        if let Some((left, right)) = frame.rms_db {
            ui.label(format!("RMS {left:.1} / {right:.1} dBFS"));
        }
        if let Some(lufs) = frame.lufs {
            ui.label(format!("{lufs:.1} LUFS"));
        }
        if let Some((frequency, note, cents)) = frame.tuner {
            ui.label(format!("{note} {frequency:.1} Hz ({cents:+.0} cents)"));
        }
    });
}

/// Segmented pill tabs from §7.7: `n1` container, 3px padding, active `n4` with
/// `n9` text and a 2px `a500` indicator at the bottom.
///
/// Returns the index of the tab clicked in this frame. When `width` is `None`
/// the bar fills the available width; otherwise every tab gets `width / n`.
fn segmented_tabs(
    ui: &mut egui::Ui,
    id_salt: &str,
    labels: &[&str],
    active: usize,
    width: Option<f32>,
) -> Option<usize> {
    if labels.is_empty() {
        return None;
    }
    let total_width = width.unwrap_or_else(|| ui.available_width());
    let (rect, _) = ui.allocate_exact_size(egui::vec2(total_width, 30.0), Sense::hover());
    let inner = rect.shrink(3.0);
    let tab_width = inner.width() / labels.len() as f32;
    let mut clicked = None;

    ui.painter().rect_filled(
        rect,
        CornerRadius::same(theme::radius::PILL),
        theme::palette::N1,
    );

    for (index, label) in labels.iter().enumerate() {
        let tab_rect = egui::Rect::from_min_size(
            egui::pos2(inner.left() + tab_width * index as f32, inner.top()),
            egui::vec2(tab_width, inner.height()),
        );
        let response = ui.interact(
            tab_rect,
            ui.make_persistent_id((id_salt, index)),
            Sense::click(),
        );
        let selected = index == active;
        let hovered = response.hovered();
        let (bg, fg) = if selected {
            (theme::palette::N4, theme::palette::N9)
        } else if hovered {
            (theme::palette::N3, theme::palette::N8)
        } else {
            (Color32::TRANSPARENT, theme::palette::N7)
        };

        let painter = ui.painter();
        if bg.a() > 0 {
            painter.rect_filled(tab_rect, CornerRadius::same(theme::radius::PILL), bg);
        }
        let text = elide_text(
            ui,
            label,
            theme::font_ui_medium(10.5),
            (tab_width - 10.0).max(8.0),
        );
        let elided = text != *label;
        let galley = painter.layout_no_wrap(text, theme::font_ui_medium(10.5), fg);
        let text_pos = egui::pos2(
            tab_rect.center().x - galley.size().x / 2.0,
            tab_rect.center().y - galley.size().y / 2.0 - if selected { 1.0 } else { 0.0 },
        );
        painter
            .with_clip_rect(tab_rect.shrink(2.0))
            .galley(text_pos, galley, fg);
        if selected {
            let indicator_width = (tab_rect.width() - 20.0).clamp(12.0, 44.0);
            painter.rect_filled(
                egui::Rect::from_center_size(
                    egui::pos2(tab_rect.center().x, tab_rect.bottom() - 3.0),
                    egui::vec2(indicator_width, 2.0),
                ),
                CornerRadius::same(1),
                theme::palette::A500,
            );
        }
        let response = if elided {
            response.on_hover_text(*label)
        } else {
            response
        };
        if response.has_focus() {
            ui_kit::focus_ring_for(ui, &response, theme::radius::PILL);
        }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Tab, true, label));
        if response.clicked() {
            clicked = Some(index);
        }
    }

    clicked
}

/// 28px inspector row from §7.8: fixed label column on the left, control on the
/// right.
fn inspector_row<R>(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.set_height(28.0);
        ui.allocate_ui_with_layout(
            egui::vec2(76.0, 28.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(
                    RichText::new(label)
                        .font(theme::font_ui(12.0))
                        .color(theme::palette::N8),
                );
            },
        );
        add(ui)
    })
    .inner
}

/// Field chrome from §7.8: `n0` well with the `n5` control border.
fn field_scope(ui: &mut egui::Ui) {
    ui.style_mut().visuals.extreme_bg_color = theme::palette::N0;
    let widgets = &mut ui.style_mut().visuals.widgets;
    widgets.inactive.bg_fill = theme::palette::N0;
    widgets.inactive.bg_stroke = Stroke::new(1.0, theme::palette::N5);
    widgets.hovered.bg_fill = theme::palette::N3;
    widgets.hovered.bg_stroke = Stroke::new(1.0, theme::palette::N6);
    widgets.active.bg_fill = theme::palette::A700;
    widgets.active.bg_stroke = Stroke::new(1.0, theme::palette::A500);
}

/// Monospace data field: `n0` well with the `n5` control border (§7.8).
fn mono_scope<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        field_scope(ui);
        ui.style_mut()
            .text_styles
            .insert(TextStyle::Button, theme::font_data(12.0));
        ui.style_mut()
            .text_styles
            .insert(TextStyle::Body, theme::font_data(12.0));
        add(ui)
    })
    .inner
}

/// Pins the panel content to the width egui gave the panel.
///
/// A resizable `Panel::right` stores its width from the content rect, so any
/// child that asks for more width than available would grow the panel and
/// persist that width. Both limits keep the content inside the current panel.
fn inspector_content(ui: &mut egui::Ui) {
    let width = ui.available_width();
    ui.set_min_width(width);
    ui.set_max_width(width);
}

/// Shortens `text` with an ellipsis so it never measures wider than `max_width`.
fn elide_text(ui: &egui::Ui, text: &str, font: egui::FontId, max_width: f32) -> String {
    if max_width <= 0.0 {
        return String::new();
    }
    let painter = ui.painter();
    let measure = |value: &str| {
        painter
            .layout_no_wrap(value.to_owned(), font.clone(), theme::palette::N9)
            .size()
            .x
    };
    if measure(text) <= max_width {
        return text.to_owned();
    }
    if measure("…") > max_width {
        return String::new();
    }
    // Binary search the longest prefix that still fits with the ellipsis. Long
    // paths are capped so even pathological names stay cheap to measure.
    let chars: Vec<char> = text.chars().take(96).collect();
    let mut low = 0;
    let mut high = chars.len();
    while low < high {
        let mid = (low + high).div_ceil(2);
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        if measure(&candidate) <= max_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let mut result: String = chars[..low].iter().collect();
    result.push('…');
    result
}

/// `ui_kit::button` that elides its label to the available width instead of
/// pushing the panel wider. The full text stays in the hover tooltip.
fn panel_button(ui: &mut egui::Ui, kind: ui_kit::ButtonKind, label: &str) -> egui::Response {
    let max_text = (ui.available_width() - ui_kit::BUTTON_PADDING.x * 2.0).max(8.0);
    let text = elide_text(ui, label, theme::font_ui_medium(14.0), max_text);
    let elided = text != label;
    let response = ui_kit::button(ui, kind, text);
    if elided {
        response.on_hover_text(label)
    } else {
        response
    }
}

/// `icon_text_button` with an elided label so it never pushes the panel wider.
fn panel_icon_text_button(
    ui: &mut egui::Ui,
    icon: &egui::TextureHandle,
    label: &str,
    enabled: bool,
) -> egui::Response {
    // 14px icon + icon/text gap + button padding (see `icon_text_button`).
    let max_text = (ui.available_width() - 48.0).max(8.0);
    let text = elide_text(ui, label, theme::font_ui_medium(14.0), max_text);
    let elided = text != label;
    let response = icon_text_button(ui, icon, &text, enabled);
    if elided {
        response.on_hover_text(label)
    } else {
        response
    }
}

/// Horizontal inspector slider from §7.8: `n4` rail, `a500` fill, 12px `n9`
/// handle with an `n0` border and the value in monospace on the right.
fn panel_slider(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    decimals: usize,
    default: f32,
) -> egui::Response {
    let width = ui.available_width();
    panel_slider_sized(ui, value, range, suffix, decimals, default, width)
}

/// [`panel_slider`] with an explicit width, for rows that keep room for another
/// control (e.g. the mixer pan automation button).
fn panel_slider_sized(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    decimals: usize,
    default: f32,
    width: f32,
) -> egui::Response {
    let min = *range.start();
    let max = *range.end();
    let width = width.max(1.0);
    let (rect, mut response) =
        ui.allocate_exact_size(egui::vec2(width, 28.0), Sense::click_and_drag());
    // At narrow widths the suffix would overlap the rail, so it moves to the
    // tooltip and the value uses a smaller font.
    let compact = width < 110.0;
    let value_width = (width * 0.45).clamp(24.0, 52.0);
    let track_width = (width - value_width - 8.0).max(8.0);
    let track = egui::Rect::from_center_size(
        egui::pos2(rect.left() + track_width * 0.5, rect.center().y),
        egui::vec2(track_width, 4.0),
    );

    if (response.dragged() || response.clicked())
        && let Some(pointer) = response.interact_pointer_pos()
        && pointer.x <= track.right() + 4.0
    {
        let t = ((pointer.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
        *value = (min + (max - min) * t).clamp(min, max);
        response.mark_changed();
    }
    if response.double_clicked() {
        *value = default.clamp(min, max);
        response.mark_changed();
    }

    let t = ((*value - min) / (max - min).max(f32::EPSILON)).clamp(0.0, 1.0);
    let handle_x = track.left() + track.width() * t;
    let hovered = response.hovered();
    let painter = ui.painter();
    painter.rect_filled(track, CornerRadius::same(2), theme::palette::N4);
    painter.rect_filled(
        egui::Rect::from_min_max(track.min, egui::pos2(handle_x, track.bottom())),
        CornerRadius::same(2),
        theme::palette::A500,
    );
    let handle_radius = if hovered { 6.5 } else { 6.0 };
    let handle = egui::pos2(handle_x, track.center().y);
    painter.circle_filled(handle, handle_radius, theme::palette::N9);
    painter.circle_stroke(handle, handle_radius, Stroke::new(1.0, theme::palette::N0));
    let value_text = if compact {
        format!("{:.*}", decimals, *value)
    } else {
        format!("{:.*}{}", decimals, *value, suffix)
    };
    painter.text(
        egui::pos2(rect.right(), rect.center().y),
        egui::Align2::RIGHT_CENTER,
        value_text,
        theme::font_data(if compact { 9.5 } else { 10.5 }),
        theme::palette::N8,
    );
    if response.has_focus() {
        ui_kit::focus_ring_for(ui, &response, theme::radius::CONTROL);
    }
    response.on_hover_text(format!(
        "{:.*}{} · doble clic = {:.*}",
        decimals, *value, suffix, decimals, default
    ))
}

/// Vertical mixer fader from §7.10: `n4` rail, `a500` fill and an `n9` handle.
fn vertical_fader(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    height: f32,
) -> egui::Response {
    let min = *range.start();
    let max = *range.end();
    let (rect, mut response) =
        ui.allocate_exact_size(egui::vec2(24.0, height), Sense::click_and_drag());
    let rail = egui::Rect::from_center_size(rect.center(), egui::vec2(4.0, rect.height()));

    if (response.dragged() || response.clicked())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let t = ((rail.bottom() - pointer.y) / rail.height().max(1.0)).clamp(0.0, 1.0);
        *value = (min + (max - min) * t).clamp(min, max);
        response.mark_changed();
    }
    if response.double_clicked() {
        *value = 0.0_f32.clamp(min, max);
        response.mark_changed();
    }

    let t = ((*value - min) / (max - min).max(f32::EPSILON)).clamp(0.0, 1.0);
    let top = rail.bottom() - rail.height() * t;
    let painter = ui.painter();
    painter.rect_filled(rail, CornerRadius::same(2), theme::palette::N4);
    painter.rect_filled(
        egui::Rect::from_min_max(egui::pos2(rail.left(), top), rail.max),
        CornerRadius::same(2),
        theme::palette::A500,
    );
    let handle =
        egui::Rect::from_center_size(egui::pos2(rect.center().x, top), egui::vec2(18.0, 10.0));
    painter.rect_filled(handle, CornerRadius::same(3), theme::palette::N9);
    painter.rect_stroke(
        handle,
        CornerRadius::same(3),
        Stroke::new(1.0, theme::palette::N0),
        egui::StrokeKind::Inside,
    );
    if response.has_focus() {
        ui_kit::focus_ring_for(ui, &response, theme::radius::CONTROL);
    }
    response.on_hover_text(format!("{:.1} dB · doble clic = 0 dB", *value))
}

/// 6px vertical channel meter from §7.10: green → amber → red bands.
fn vertical_meter(ui: &mut egui::Ui, peak: f32, height: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(6.0, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), theme::palette::N0);
    if ui.is_rect_visible(rect) {
        let db = 20.0 * peak.max(1e-6).log10();
        let level = |bound: f32| ((bound + 60.0) / 60.0).clamp(0.0, 1.0);
        let y_for = |bound: f32| rect.bottom() - rect.height() * level(bound);
        let filled_top = y_for(db).max(rect.top());
        let fill = egui::Rect::from_min_max(egui::pos2(rect.left(), filled_top), rect.max);
        let clipped = painter.with_clip_rect(fill);
        for (color, top, bottom) in [
            (theme::palette::SUCCESS, y_for(-18.0), rect.bottom()),
            (theme::palette::WARNING, y_for(-6.0), y_for(-18.0)),
            (theme::palette::DANGER, rect.top(), y_for(-6.0)),
        ] {
            if bottom > top {
                clipped.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(rect.left(), top),
                        egui::pos2(rect.right(), bottom),
                    ),
                    CornerRadius::ZERO,
                    color,
                );
            }
        }
    }
    response
}

/// 32×18 toggle from §7.8: `a500` when on, `n4` when off, `n9` knob and a
/// 120 ms transition.
fn toggle_switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(32.0, 18.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("toggle"), *on, 0.12);
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(theme::radius::PILL),
        theme::palette::N4.lerp_to_gamma(theme::palette::A500, t),
    );
    let knob_x = rect.left() + 9.0 + (rect.width() - 18.0) * t;
    painter.circle_filled(egui::pos2(knob_x, rect.center().y), 6.0, theme::palette::N9);
    if response.has_focus() {
        ui_kit::focus_ring_for(ui, &response, theme::radius::PILL);
    }
    response
}

/// Empty state from §7.17: 40px `n6` icon, short title, one line of help and an
/// optional secondary action. Returns `true` when the action was clicked.
fn empty_state(
    ui: &mut egui::Ui,
    icon: Option<&egui::TextureHandle>,
    title: &str,
    help: &str,
    action: Option<&str>,
) -> bool {
    let mut clicked = false;
    ui.add_space(12.0);
    ui.vertical_centered(|ui| {
        if let Some(icon) = icon {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
            paint_icon(ui.painter(), icon, rect, theme::palette::N6);
        }
        ui.add_space(6.0);
        ui.label(
            RichText::new(title)
                .font(theme::font_ui_semibold(13.0))
                .color(theme::palette::N9),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(help)
                .font(theme::font_ui(11.5))
                .color(theme::palette::N7),
        );
        if let Some(action) = action {
            ui.add_space(8.0);
            if ui_kit::button(ui, ui_kit::ButtonKind::Secondary, action).clicked() {
                clicked = true;
            }
        }
    });
    clicked
}

/// Compact uppercase caption for the mixer strips.
fn field_caption(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(theme::font_ui_semibold(9.5))
            .color(theme::palette::N7),
    );
}

fn effect_category_label(category: klyntone_dsp::builtin::EffectCategory) -> &'static str {
    use klyntone_dsp::builtin::EffectCategory;
    match category {
        EffectCategory::Eq => "EQ",
        EffectCategory::Dynamics => "Dinámica",
        EffectCategory::Space => "Espacial",
        EffectCategory::Distortion => "Distorsión",
        EffectCategory::Modulation => "Modulación",
        EffectCategory::Utility => "Utilidad",
        EffectCategory::Analysis => "Análisis",
        EffectCategory::Metering => "Medición",
    }
}

fn uhe_data_target() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Documentos/u-he/Zebra2.data")
}

fn uhe_needs_data(slot: &EffectSlot) -> bool {
    let name = slot.name.to_ascii_lowercase();
    let path = slot.path.to_string_lossy().to_ascii_lowercase();
    name.contains("zebra") || path.contains("zebra")
}

fn uhe_data_available(slot: &EffectSlot, _parent_x11: Option<u32>) -> bool {
    let mut candidates = vec![uhe_data_target()];
    if let Some(parent) = slot.path.parent() {
        candidates.push(parent.join("Zebra2.data"));
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        candidates.push(home.join("OneDrive/Documentos/u-he/Zebra2.data"));
        candidates.push(home.join(".wine-vst/drive_c/users/daniel/Documents/u-he/Zebra2.data"));
    }
    fn contains_file(path: &Path, depth: usize) -> bool {
        if depth == 0 {
            return false;
        }
        let Ok(entries) = std::fs::read_dir(path) else {
            return false;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                return true;
            }
            if path.is_dir() && contains_file(&path, depth - 1) {
                return true;
            }
        }
        false
    }

    candidates
        .into_iter()
        .any(|path| path.is_dir() && contains_file(&path, 4))
}

/// Live MIDI follows the selected or armed instrument even while the transport
/// is stopped: the processor renders instrument tracks unconditionally.
fn live_midi_track(
    _playing: bool,
    _midi_recording: bool,
    target: Option<klyntone_core::TrackId>,
) -> Option<klyntone_core::TrackId> {
    target
}

/// Dock tab after a keyboard state change. Enabling the MIDI keyboard always
/// reveals the on-screen piano, regardless of the previously selected tab.
fn bottom_dock_tab_for_keyboard(enabled: bool, current: BottomDockTab) -> BottomDockTab {
    if enabled {
        BottomDockTab::Keyboard
    } else {
        current
    }
}

/// Resolves where the computer keyboard and the on-screen piano play.
///
/// Order: armed instrument, selected instrument, first instrument track. This
/// guarantees the keyboard still sounds when the project has an instrument
/// track but the user has neither armed nor selected it.
fn computer_keyboard_target_track(
    project: &klyntone_core::Project,
    selected: Option<klyntone_core::TrackId>,
) -> Option<klyntone_core::TrackId> {
    let is_instrument = |track: &klyntone_core::Track| matches!(track.kind, TrackKind::Instrument);
    if let Some(track) = project
        .tracks
        .iter()
        .find(|track| track.armed && is_instrument(track))
    {
        return Some(track.id);
    }
    if let Some(track) = selected.and_then(|id| project.track(id))
        && is_instrument(track)
    {
        return Some(track.id);
    }
    project
        .tracks
        .iter()
        .find(|track| is_instrument(track))
        .map(|track| track.id)
}

fn preview_live_message(event: PreviewEvent) -> LiveMidiMessage {
    match event {
        PreviewEvent::NoteOn { pitch, velocity } => LiveMidiMessage::NoteOn {
            channel: 0,
            note: pitch,
            velocity,
        },
        PreviewEvent::NoteOff { pitch } => LiveMidiMessage::NoteOff {
            channel: 0,
            note: pitch,
        },
        PreviewEvent::AllNotesOff => LiveMidiMessage::AllNotesOff { channel: 0 },
    }
}

fn live_midi_message(message: &midi_input::MidiMessage) -> Option<LiveMidiMessage> {
    match *message {
        midi_input::MidiMessage::NoteOn {
            channel,
            note,
            velocity,
        } if velocity > 0 => Some(LiveMidiMessage::NoteOn {
            channel,
            note,
            velocity,
        }),
        midi_input::MidiMessage::NoteOn { channel, note, .. }
        | midi_input::MidiMessage::NoteOff { channel, note } => {
            Some(LiveMidiMessage::NoteOff { channel, note })
        }
        midi_input::MidiMessage::ControlChange {
            channel,
            controller,
            value,
        } => Some(LiveMidiMessage::ControlChange {
            channel,
            controller,
            value,
        }),
        midi_input::MidiMessage::PitchBend { channel, value } => {
            Some(LiveMidiMessage::PitchBend { channel, value })
        }
        midi_input::MidiMessage::ProgramChange { channel, program } => {
            Some(LiveMidiMessage::ProgramChange { channel, program })
        }
        midi_input::MidiMessage::Clock
        | midi_input::MidiMessage::Start
        | midi_input::MidiMessage::Stop
        | midi_input::MidiMessage::Continue
        | midi_input::MidiMessage::Other(_) => None,
    }
}

fn input_label(input: &InputSource) -> String {
    match input {
        InputSource::None => "Ninguna".to_string(),
        InputSource::Mono(channel) => format!("Mono {}", channel + 1),
        InputSource::Stereo(left, right) => {
            format!("Estéreo {}-{}", left + 1, right + 1)
        }
    }
}

/// Snapshot of the editors that must be reopened after an audio restart.
///
/// The input is the set of editors open right now, with `true` meaning the
/// editor was hidden (minimized) by the control bar. The result is sorted by
/// slot id so the reopen order is stable, and duplicate slots keep the hidden
/// flag if any occurrence was hidden.
fn editors_to_reopen(
    open: impl IntoIterator<Item = (PluginSlotId, bool)>,
) -> Vec<(PluginSlotId, bool)> {
    let mut slots: BTreeMap<PluginSlotId, bool> = BTreeMap::new();
    for (slot_id, hidden) in open {
        let entry = slots.entry(slot_id).or_insert(false);
        *entry |= hidden;
    }
    slots.into_iter().collect()
}

fn remove_track_in_project(project: &mut Project, track: TrackId) -> ProjectResult<()> {
    project
        .remove_track(track)
        .map(|_| ())
        .ok_or(ProjectError::TrackNotFound(track))
}

fn duplicate_track_in_project(project: &mut Project, track: TrackId) -> ProjectResult<TrackId> {
    let index = project
        .track_index(track)
        .ok_or(ProjectError::TrackNotFound(track))?;
    let mut copy = project
        .track(track)
        .ok_or(ProjectError::TrackNotFound(track))?
        .clone();
    copy.id = TrackId::new();
    copy.name = format!("{} copia", copy.name);
    for clip in &mut copy.clips {
        clip.id = ClipId::new();
    }
    for clip in &mut copy.midi_clips {
        clip.id = ClipId::new();
        for note in &mut clip.notes {
            note.id = MidiNoteId::new();
        }
    }
    for effect in &mut copy.effects {
        effect.id = PluginSlotId::new();
    }
    if let Some(instrument) = &mut copy.instrument {
        instrument.id = PluginSlotId::new();
    }
    let new_id = copy.id;
    project.tracks.insert(index + 1, copy);
    Ok(new_id)
}

fn move_track_in_project(project: &mut Project, track: TrackId, delta: i32) -> ProjectResult<()> {
    let index = project
        .track_index(track)
        .ok_or(ProjectError::TrackNotFound(track))?;
    let last = project.tracks.len().saturating_sub(1);
    let target = (index as i64 + i64::from(delta)).clamp(0, last as i64) as usize;
    if target == index {
        return Ok(());
    }
    project.move_track(track, target)
}

/// Persists a track height chosen by a header drag or the context menu.
fn resize_track_in_project(
    project: &mut Project,
    track: TrackId,
    height: f32,
) -> ProjectResult<()> {
    let track = project
        .track_mut(track)
        .ok_or(ProjectError::TrackNotFound(track))?;
    track.height = clamp_track_height(height);
    Ok(())
}

/// Drops reopen candidates whose plugin is no longer loaded (`available`
/// returns false) while preserving the hidden flag of the remaining ones.
fn reopen_candidates(
    captured: Vec<(PluginSlotId, bool)>,
    available: impl Fn(PluginSlotId) -> bool,
) -> Vec<(PluginSlotId, bool)> {
    captured
        .into_iter()
        .filter(|(slot_id, _)| available(*slot_id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track_clip(track: &klyntone_core::Track) -> Option<ClipId> {
        track.clips.first().map(|clip| clip.id)
    }

    #[test]
    fn bottom_dock_leaves_room_for_one_full_timeline_track() {
        // The demo window used for the visual review: the dock must shrink so
        // the central panel keeps the timeline minimum.
        let min_timeline = klyntone_ui::timeline::MIN_TIMELINE_ONE_TRACK_HEIGHT;
        let max = bottom_dock_max_height(482.0);
        assert!((max - (482.0 - min_timeline)).abs() < 0.01);
        assert!(482.0 - max >= min_timeline);
        // A very short window still honours the dock's own minimum.
        assert_eq!(bottom_dock_max_height(200.0), MIN_BOTTOM_DOCK_HEIGHT);
        // Never grows past the previous hard cap.
        assert_eq!(bottom_dock_max_height(1200.0), 900.0);
    }

    #[test]
    fn delete_track_removes_its_clips_and_is_undoable() {
        let mut project = Project::new("test", 48_000);
        let track = project.add_track(TrackKind::Audio, "Audio 1");
        let clip = project
            .add_clip(track, Clip::new(AssetId::new(), "clip", 0, 1_000))
            .unwrap();
        let mut history = ProjectHistory::new(project);

        history
            .edit("Eliminar pista", |project| {
                remove_track_in_project(project, track)
            })
            .unwrap();
        assert!(history.project().track(track).is_none());
        assert!(history.project().tracks.is_empty());

        assert!(history.undo());
        let restored = history.project().track(track).expect("track is back");
        assert_eq!(restored.clips.len(), 1);
        assert_eq!(track_clip(restored), Some(clip));
    }

    #[test]
    fn duplicating_a_track_copies_clips_and_instrument_independently() {
        let mut project = Project::new("test", 48_000);
        let track = project.add_track(TrackKind::Instrument, "Synth");
        let clip = project
            .add_clip(track, Clip::new(AssetId::new(), "clip", 0, 1_000))
            .unwrap();
        let instrument_id = PluginSlotId::new();
        project.track_mut(track).unwrap().instrument = Some(EffectSlot {
            id: instrument_id,
            name: "Synth".to_string(),
            format: PluginFormat::Builtin,
            path: PathBuf::new(),
            bypassed: false,
            state_path: None,
            builtin: None,
            params: BTreeMap::new(),
        });

        let copy_id = duplicate_track_in_project(&mut project, track).unwrap();

        assert_eq!(project.tracks.len(), 2);
        assert_eq!(project.track_index(copy_id), Some(1));
        let original = project.track(track).unwrap();
        let copy = project.track(copy_id).unwrap();
        assert_eq!(copy.name, "Synth copia");
        assert_eq!(copy.clips.len(), original.clips.len());
        assert_ne!(copy.clips[0].id, clip);
        assert_eq!(copy.clips[0].asset_id, original.clips[0].asset_id);
        let copy_instrument = copy.instrument.as_ref().expect("instrument copied");
        assert_eq!(copy_instrument.name, "Synth");
        assert_ne!(copy_instrument.id, instrument_id);

        project.track_mut(copy_id).unwrap().clips[0].duration = 500;
        assert_eq!(project.track(track).unwrap().clips[0].duration, 1_000);
    }

    #[test]
    fn moving_a_track_reorders_the_track_list() {
        let mut project = Project::new("test", 48_000);
        let first = project.add_track(TrackKind::Audio, "A");
        let second = project.add_track(TrackKind::Audio, "B");
        let third = project.add_track(TrackKind::Audio, "C");
        let mut history = ProjectHistory::new(project);

        history
            .edit("Mover pista", |project| {
                move_track_in_project(project, second, -1)
            })
            .unwrap();
        let ids: Vec<TrackId> = history.project().tracks.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![second, first, third]);

        history
            .edit("Mover pista", |project| {
                move_track_in_project(project, second, 1)
            })
            .unwrap();
        let ids: Vec<TrackId> = history.project().tracks.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![first, second, third]);
    }

    #[test]
    fn resizing_a_track_persists_and_is_undoable() {
        let mut project = Project::new("test", 48_000);
        let track = project.add_track(TrackKind::Audio, "Audio 1");
        let original = project.track(track).unwrap().height;
        let mut history = ProjectHistory::new(project);

        history
            .edit("Altura de pista", |project| {
                resize_track_in_project(project, track, 160.0)
            })
            .unwrap();
        assert_eq!(history.project().track(track).unwrap().height, 160.0);

        assert!(history.undo());
        assert_eq!(history.project().track(track).unwrap().height, original);
    }

    #[test]
    fn live_midi_routes_with_transport_stopped() {
        let track = klyntone_core::TrackId::new();
        assert_eq!(
            live_midi_track(false, false, Some(track)),
            Some(track),
            "stopped transport must still reach the target instrument"
        );
        assert_eq!(live_midi_track(true, false, Some(track)), Some(track));
        assert_eq!(live_midi_track(false, true, Some(track)), Some(track));
        assert_eq!(live_midi_track(false, false, None), None);
    }

    #[test]
    fn enabling_the_keyboard_selects_the_keyboard_dock_tab() {
        // Both the startup path and the menu/shortcut path use this decision.
        for previous in [
            BottomDockTab::Video,
            BottomDockTab::PianoRoll,
            BottomDockTab::Keyboard,
        ] {
            assert_eq!(
                bottom_dock_tab_for_keyboard(true, previous),
                BottomDockTab::Keyboard,
                "enabling the keyboard must reveal the on-screen piano"
            );
            assert_eq!(
                bottom_dock_tab_for_keyboard(false, previous),
                previous,
                "disabling the keyboard must not steal the current tab"
            );
        }
    }

    #[test]
    fn computer_keyboard_routing_falls_back_to_instrument_tracks() {
        let mut project = Project::new("routing", 48_000);
        let audio = project.add_track(TrackKind::Audio, "Audio");
        assert_eq!(computer_keyboard_target_track(&project, None), None);

        let first = project.add_track(TrackKind::Instrument, "Piano");
        assert_eq!(
            computer_keyboard_target_track(&project, None),
            Some(first),
            "a project with only one instrument must play it without selecting it"
        );
        assert_eq!(
            computer_keyboard_target_track(&project, Some(audio)),
            Some(first),
            "an audio selection must fall back to the first instrument"
        );

        let second = project.add_track(TrackKind::Instrument, "Cuerdas");
        assert_eq!(
            computer_keyboard_target_track(&project, Some(second)),
            Some(second),
            "the selected instrument is preferred over the first one"
        );

        if let Some(track) = project.track_mut(first) {
            track.armed = true;
        }
        assert_eq!(
            computer_keyboard_target_track(&project, Some(second)),
            Some(first),
            "the armed instrument wins"
        );
        if let Some(track) = project.track_mut(first) {
            track.armed = false;
        }
        let second_audio = project.add_track(TrackKind::Audio, "Audio 2");
        assert_eq!(
            computer_keyboard_target_track(&project, Some(second_audio)),
            Some(first),
            "a selected non-instrument track falls back to the first instrument"
        );
    }

    #[test]
    fn preview_events_map_to_live_midi() {
        assert_eq!(
            preview_live_message(PreviewEvent::NoteOn {
                pitch: 60,
                velocity: 100
            }),
            LiveMidiMessage::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100
            }
        );
        assert_eq!(
            preview_live_message(PreviewEvent::NoteOff { pitch: 60 }),
            LiveMidiMessage::NoteOff {
                channel: 0,
                note: 60
            }
        );
        assert_eq!(
            preview_live_message(PreviewEvent::AllNotesOff),
            LiveMidiMessage::AllNotesOff { channel: 0 }
        );
    }

    #[test]
    fn editor_state_survives_rebuild_without_project_path() {
        use crate::plugin_instances::SharedVst2;

        let path = Path::new("/usr/lib/vst/ZynAddSubFX.so");
        if !path.is_file() {
            return;
        }
        let slot_id = PluginSlotId::new();
        let parameters = BTreeMap::new();
        let shared = SharedVst2::load(path, 48_000, 512, &parameters).expect("load Zyn");
        let state = SharedPlugin::Vst2(shared.clone())
            .save_state()
            .expect("serialise editor state");

        let mut cache = HashMap::new();
        persist_plugin_state(slot_id, "ZynAddSubFX", &state, None, &mut cache);
        assert_eq!(cache.get(&slot_id), Some(&state));

        // Simulate `start_audio`: a fresh instance receives the cached blob.
        let rebuilt = SharedVst2::load(path, 48_000, 512, &parameters).expect("reload Zyn");
        SharedPlugin::Vst2(rebuilt.clone())
            .load_state(cache.get(&slot_id).expect("cached state"))
            .expect("restore state");
        assert!(rebuilt.state_restored());
        assert_eq!(
            rebuilt.lock().get_chunk().expect("rebuilt chunk"),
            shared.lock().get_chunk().expect("original chunk")
        );
    }

    #[test]
    fn editor_state_is_written_to_sidecar_when_project_has_path() {
        use crate::plugin_instances::SharedVst2;

        let path = Path::new("/usr/lib/vst/ZynAddSubFX.so");
        if !path.is_file() {
            return;
        }
        let slot_id = PluginSlotId::new();
        let parameters = BTreeMap::new();
        let shared = SharedVst2::load(path, 48_000, 512, &parameters).expect("load Zyn");
        let plugin = SharedPlugin::Vst2(shared);
        let state = plugin.save_state().expect("serialise editor state");
        let directory = std::env::temp_dir().join(format!(
            "klyntone-editor-state-{}-{}",
            std::process::id(),
            slot_id
        ));
        std::fs::create_dir_all(&directory).expect("create temp dir");
        let sidecar = directory.join("state.bin");

        let mut cache = HashMap::from([(slot_id, vec![1, 2, 3])]);
        persist_plugin_state(slot_id, "ZynAddSubFX", &state, Some(&sidecar), &mut cache);
        assert!(
            !cache.contains_key(&slot_id),
            "sidecar write clears the cache"
        );
        assert_eq!(
            crate::plugin_state::load_state_file(&sidecar).expect("read sidecar"),
            state
        );

        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn editors_to_reopen_keeps_open_editors_and_hidden_state() {
        let visible = PluginSlotId::new();
        let minimized = PluginSlotId::new();
        let captured = editors_to_reopen([(visible, false), (minimized, true)]);
        let mut expected = vec![(visible, false), (minimized, true)];
        expected.sort();
        assert_eq!(captured, expected);
        assert!(editors_to_reopen(Vec::new()).is_empty());
    }

    #[test]
    fn restart_restore_plan_is_captured_before_editors_are_closed() {
        // `start_audio` cannot be driven without a live egui/X11 context, so
        // this exercises its pure part: snapshot the open editors, clear the
        // live map (what `close_native_editors` does), then rebuild the reopen
        // plan from the snapshot. A non-empty plan is what keeps
        // `native_editors` from staying empty after the restart.
        let minimized = PluginSlotId::new();
        let mut live: HashMap<PluginSlotId, bool> = HashMap::from([(minimized, true)]);
        let captured = editors_to_reopen(live.iter().map(|(id, hidden)| (*id, *hidden)));
        live.clear();
        assert!(live.is_empty());
        assert_eq!(
            reopen_candidates(captured, |_| true),
            vec![(minimized, true)]
        );
    }

    #[test]
    fn imported_wav_is_audible_through_the_project_processor() {
        let project_rate = 48_000;
        let path = std::env::temp_dir().join(format!(
            "klyntone-import-{}-{}.wav",
            std::process::id(),
            AssetId::new()
        ));
        let frames = 44_100usize / 4;
        let mut samples = Vec::with_capacity(frames * 2);
        for frame in 0..frames {
            let phase = 2.0 * std::f32::consts::PI * 440.0 * frame as f32 / 44_100.0;
            let value = phase.sin() * 0.5;
            samples.push(value);
            samples.push(value);
        }
        klyntone_media::write_wav_pcm16(&path, 44_100, 2, &samples).expect("write wav");
        let audio = klyntone_media::decode_audio(&path, project_rate).expect("decode wav");
        assert!(!audio.samples.is_empty(), "decoded audio must not be empty");

        // The audio engine builds its track graph once in `start_audio`.
        // Reproduce that: build the processor before the import adds a track.
        let mut initial = Project::new("prueba", project_rate);
        initial.add_track(TrackKind::Audio, "Audio 1");
        let built_track_ids = mix_track_ids(&initial);
        let (mut stale, _) = ProjectProcessor::new(&initial, 512).expect("initial processor");

        // Same edits as `import_audio_path`.
        let mut project = initial.clone();
        let asset_id = AssetId::new();
        let duration_samples = (audio.samples.len() / audio.channels.max(1) as usize) as i64;
        project.add_asset(Asset {
            id: asset_id,
            path: path.clone(),
            kind: AssetKind::Audio,
            name: "sine".to_string(),
            sample_rate: audio.sample_rate,
            channels: audio.channels,
            duration_samples,
            video: None,
        });
        let track_id = project.add_track(TrackKind::Audio, "sine");
        project
            .add_clip(track_id, Clip::new(asset_id, "sine", 0, duration_samples))
            .expect("add clip");

        let mut cache: AudioCache = HashMap::new();
        let mut channels: ChannelMap = HashMap::new();
        channels.insert(asset_id, audio.channels);
        cache.insert(asset_id, Arc::new(audio.samples));

        let snapshot = build_mix_snapshot(&project, &cache, &channels);
        assert_eq!(snapshot.tracks.len(), 2);
        assert_eq!(snapshot.tracks[1].clips.len(), 1);

        // The imported track is absent from the old processor graph: this is
        // the silence `rebuild_snapshot` must detect and fix with a restart.
        assert_ne!(
            mix_track_ids(&project),
            built_track_ids,
            "importing audio must invalidate the live processor graph"
        );
        let mut stale_out = vec![0.0f32; 512 * 2];
        stale
            .process(&snapshot, 0, &mut stale_out, 512)
            .expect("render stale");
        assert!(
            stale_out.iter().all(|sample| *sample == 0.0),
            "a processor built before the import has no node for the new track"
        );

        // After the restart, the fresh graph renders the imported audio.
        let (rendered, _) = render_project_mix(&project, &snapshot).expect("render");
        let peak = rendered
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        assert!(peak > 0.01, "imported wav rendered silence (peak {peak})");

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn imported_wav_from_the_import_worker_is_audible_through_the_project_processor() {
        let project_rate = 48_000;
        let path = std::env::temp_dir().join(format!(
            "klyntone-worker-import-{}-{}.wav",
            std::process::id(),
            AssetId::new()
        ));
        let frames = 44_100usize / 4;
        let mut samples = Vec::with_capacity(frames * 2);
        for frame in 0..frames {
            let phase = 2.0 * std::f32::consts::PI * 440.0 * frame as f32 / 44_100.0;
            let value = phase.sin() * 0.5;
            samples.push(value);
            samples.push(value);
        }
        klyntone_media::write_wav_pcm16(&path, 44_100, 2, &samples).expect("write wav");

        // Same path the UI uses: the worker decodes and computes peaks off the
        // UI thread, then the caller applies the import on the main thread.
        let job = ImportJob::start(ImportKind::Audio, path.clone(), project_rate);
        let media = loop {
            match job
                .recv_timeout(Duration::from_secs(30))
                .expect("import worker reply")
            {
                ImportMessage::Progress(_) => continue,
                ImportMessage::Finished(result) => break result.expect("import succeeds"),
            }
        };
        assert_eq!(job.kind, ImportKind::Audio);
        let audio = media.audio.as_ref().expect("decoded audio");
        assert!(!audio.samples.is_empty(), "decoded audio must not be empty");
        assert!(media.peaks.is_some(), "worker must compute peaks");

        let mut initial = Project::new("prueba", project_rate);
        initial.add_track(TrackKind::Audio, "Audio 1");
        let built_track_ids = mix_track_ids(&initial);
        let (mut stale, _) = ProjectProcessor::new(&initial, 512).expect("initial processor");

        let mut project = initial.clone();
        let asset_id = AssetId::new();
        crate::import::insert_audio_import(
            &mut project,
            asset_id,
            path.clone(),
            &media.probe,
            audio,
            0,
        )
        .expect("apply import");

        let mut cache: AudioCache = HashMap::new();
        let mut channels: ChannelMap = HashMap::new();
        channels.insert(asset_id, audio.channels);
        cache.insert(asset_id, Arc::new(audio.samples.clone()));

        let snapshot = build_mix_snapshot(&project, &cache, &channels);
        assert_eq!(snapshot.tracks.len(), 2);
        assert_eq!(snapshot.tracks[1].clips.len(), 1);
        assert_ne!(
            mix_track_ids(&project),
            built_track_ids,
            "importing audio must invalidate the live processor graph"
        );

        let mut stale_out = vec![0.0f32; 512 * 2];
        stale
            .process(&snapshot, 0, &mut stale_out, 512)
            .expect("render stale");
        assert!(
            stale_out.iter().all(|sample| *sample == 0.0),
            "a processor built before the import has no node for the new track"
        );

        let (rendered, _) = render_project_mix(&project, &snapshot).expect("render");
        let peak = rendered
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        assert!(
            peak > 0.01,
            "worker-imported wav rendered silence (peak {peak})"
        );

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn snapshot_refresh_rebuilds_the_processor_when_an_import_adds_a_track() {
        let mut project = Project::new("prueba", 48_000);
        let track = project.add_track(TrackKind::Audio, "Audio 1");
        let built = mix_track_ids(&project);
        assert_eq!(
            snapshot_refresh(&project, &built, true, true),
            SnapshotRefresh::Reload
        );

        // Moving/scrolling clips does not change the processor graph.
        project
            .add_clip(track, Clip::new(AssetId::new(), "clip", 0, 1_000))
            .expect("add clip");
        assert_eq!(
            snapshot_refresh(&project, &built, true, true),
            SnapshotRefresh::Reload
        );

        // `import_audio_path` appends a track; the old graph cannot mix it.
        project.add_track(TrackKind::Audio, "Importado");
        assert_eq!(
            snapshot_refresh(&project, &built, true, true),
            SnapshotRefresh::RebuildProcessor
        );

        // Without a processor or engine there is nothing to restart (and a
        // restart would loop if the processor failed to build).
        assert_eq!(
            snapshot_refresh(&project, &built, false, true),
            SnapshotRefresh::Reload
        );
        assert_eq!(
            snapshot_refresh(&project, &built, true, false),
            SnapshotRefresh::Reload
        );
    }

    #[test]
    fn opening_a_project_decodes_the_asset_into_the_cache_and_renders_it() {
        let project_rate = 48_000;
        let directory = std::env::temp_dir().join(format!(
            "klyntone-project-open-{}-{}",
            std::process::id(),
            AssetId::new()
        ));
        std::fs::create_dir_all(&directory).expect("create temp dir");
        let wav_path = directory.join("sine.wav");
        let frames = 44_100usize / 4;
        let mut samples = Vec::with_capacity(frames * 2);
        for frame in 0..frames {
            let phase = 2.0 * std::f32::consts::PI * 440.0 * frame as f32 / 44_100.0;
            let value = phase.sin() * 0.5;
            samples.push(value);
            samples.push(value);
        }
        klyntone_media::write_wav_pcm16(&wav_path, 44_100, 2, &samples).expect("write wav");

        let asset_id = AssetId::new();
        let duration = frames as i64;
        let mut project = Project::new("prueba", project_rate);
        project.add_asset(Asset {
            id: asset_id,
            path: wav_path,
            kind: AssetKind::Audio,
            name: "sine".to_string(),
            sample_rate: 44_100,
            channels: 2,
            duration_samples: duration,
            video: None,
        });
        let track = project.add_track(TrackKind::Audio, "sine");
        project
            .add_clip(track, Clip::new(asset_id, "sine", 0, duration))
            .expect("add clip");
        let project_path = directory.join("abrir.klyntone");
        project.save(&project_path).expect("save project");

        // Same path the UI uses: the worker reads/decodes off the UI thread,
        // then the main thread installs the result.
        let job = ProjectLoadJob::start(project_path.clone());
        let loaded = loop {
            match job
                .recv_timeout(Duration::from_secs(30))
                .expect("loader reply")
            {
                ProjectLoadMessage::Progress { .. } => continue,
                ProjectLoadMessage::Finished(result) => break result.expect("load succeeds"),
            }
        };
        assert_eq!(loaded.path, project_path);
        assert_eq!(loaded.project.assets.len(), 1);
        assert_eq!(loaded.assets.len(), 1);
        assert!(
            loaded.warnings.is_empty(),
            "unexpected warnings: {:?}",
            loaded.warnings
        );

        let mut audio_cache = AudioCache::new();
        let mut asset_channels = ChannelMap::new();
        let mut peaks = HashMap::new();
        install_loaded_assets(
            loaded.assets,
            &mut audio_cache,
            &mut asset_channels,
            &mut peaks,
        );

        assert!(
            audio_cache.contains_key(&asset_id),
            "the decoded asset must be cached"
        );
        assert_eq!(asset_channels.get(&asset_id), Some(&2));
        assert!(peaks.contains_key(&asset_id));

        // A loaded project must render its clip audibly, exactly like an
        // imported one.
        let snapshot = build_mix_snapshot(&loaded.project, &audio_cache, &asset_channels);
        assert_eq!(snapshot.tracks.len(), 1);
        assert_eq!(snapshot.tracks[0].clips.len(), 1);
        let (rendered, _) = render_project_mix(&loaded.project, &snapshot).expect("render");
        let peak = rendered
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        assert!(
            peak > 0.01,
            "the loaded project rendered silence (peak {peak})"
        );

        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn reopen_candidates_skip_plugins_that_disappeared_after_restart() {
        let still_loaded = PluginSlotId::new();
        let removed = PluginSlotId::new();
        let captured = editors_to_reopen([(still_loaded, true), (removed, false)]);
        let candidates = reopen_candidates(captured, |slot_id| slot_id == still_loaded);
        assert_eq!(candidates, vec![(still_loaded, true)]);
        assert!(reopen_candidates(vec![(removed, false)], |_| false).is_empty());
    }

    // ---------------------------------------------------------------- export

    /// Builds a project with one audio track rendering a constant sine.
    ///
    /// `sine` is 1 kHz at -6 dBFS, which makes the adjacent-sample step of the
    /// dry signal about 0.046: anything above [`SINE_STEP_LIMIT`] is a click, not
    /// the waveform.
    fn export_sine_project(frames: i64) -> (Project, MixSnapshot) {
        let pcm = (0..frames)
            .map(|frame| {
                let phase = std::f32::consts::TAU * 1_000.0 * frame as f32 / 48_000.0;
                0.5 * phase.sin()
            })
            .collect();
        export_project_with_source(frames, pcm)
    }

    /// Builds a project with one mono audio track playing `pcm`.
    fn export_project_with_source(frames: i64, pcm: Vec<f32>) -> (Project, MixSnapshot) {
        let rate = 48_000u32;
        let mut project = Project::new("export", rate);
        let track = project.add_track(TrackKind::Audio, "source");
        project
            .add_clip(track, Clip::new(AssetId::new(), "source", 0, frames))
            .expect("add clip");
        let clip = ClipMix {
            start: 0,
            offset: 0,
            duration: frames,
            fade_in: 0,
            fade_out: 0,
            gain_db: 0.0,
            volume_envelope: Vec::new(),
            pan_envelope: Vec::new(),
            channels: 1,
            pcm: Arc::new(pcm),
        };
        let snapshot = MixSnapshot {
            sample_rate: rate,
            master_gain_db: 0.0,
            tracks: vec![TrackMix {
                clips: vec![clip],
                ..TrackMix::default()
            }],
        };
        (project, snapshot)
    }

    /// Parametric EQ with every band at its 0 dB default.
    fn flat_eq_slot() -> EffectSlot {
        EffectSlot {
            id: PluginSlotId::new(),
            name: "Parametric EQ".to_string(),
            format: PluginFormat::Builtin,
            path: PathBuf::new(),
            bypassed: false,
            state_path: None,
            builtin: Some("parametric_eq".to_string()),
            params: BTreeMap::new(),
        }
    }

    /// Pitch shifter at its defaults: 0 semitones and full wet, which the DSP
    /// implements as an exact delay of its declared latency.
    fn pitch_shifter_slot() -> EffectSlot {
        EffectSlot {
            id: PluginSlotId::new(),
            name: "Pitch Shifter".to_string(),
            format: PluginFormat::Builtin,
            path: PathBuf::new(),
            bypassed: false,
            state_path: None,
            builtin: Some("pitch_shifter".to_string()),
            params: BTreeMap::new(),
        }
    }

    fn external_test_slot(
        format: PluginFormat,
        name: &str,
        state_path: Option<PathBuf>,
    ) -> EffectSlot {
        EffectSlot {
            id: PluginSlotId::new(),
            name: name.to_string(),
            format,
            path: std::env::temp_dir().join(name),
            bypassed: false,
            state_path,
            builtin: None,
            params: BTreeMap::new(),
        }
    }

    #[test]
    fn export_plugin_plan_prefers_memory_and_reads_sidecars_without_builtins() {
        let directory = std::env::temp_dir().join(format!(
            "klyntone-export-plan-{}-{}",
            std::process::id(),
            PluginSlotId::new()
        ));
        std::fs::create_dir_all(&directory).expect("create temp dir");

        let mut project = Project::new("export", 48_000);
        let track = project.add_track(TrackKind::Instrument, "synth");
        let instrument = external_test_slot(PluginFormat::Vst2, "synth", None);
        project.track_mut(track).unwrap().instrument = Some(instrument.clone());
        project
            .track_mut(track)
            .unwrap()
            .effects
            .push(flat_eq_slot());

        let insert_state = directory.join("insert.bin");
        crate::plugin_state::save_state_file(&insert_state, b"disk-insert")
            .expect("write insert sidecar");
        let insert = external_test_slot(PluginFormat::Vst3, "insert", Some(insert_state));
        project
            .track_mut(track)
            .unwrap()
            .effects
            .push(insert.clone());

        let mut bypassed = external_test_slot(PluginFormat::Lv2, "bypassed", None);
        bypassed.bypassed = true;
        project.track_mut(track).unwrap().effects.push(bypassed);

        let master = external_test_slot(
            PluginFormat::Lv2,
            "master",
            Some(directory.join("missing.bin")),
        );
        project.master_effects.push(master.clone());

        let memory = HashMap::from([(instrument.id, b"memory-synth".to_vec())]);
        let slots = render_plugin_slots(&project);
        assert_eq!(
            slots.len(),
            3,
            "built-ins and bypassed inserts must not get an instance"
        );

        let plan = plan_export_plugin_states(
            &slots,
            Some(&directory.join("project.klyntone")),
            &memory,
            crate::plugin_state::load_state_file,
        );
        assert_eq!(plan.len(), 3);
        let state_for = |id: PluginSlotId| {
            plan.iter()
                .find(|entry| entry.slot.id == id)
                .expect("slot in plan")
                .state
                .clone()
        };
        assert_eq!(
            state_for(instrument.id),
            Some(b"memory-synth".to_vec()),
            "live memory wins over disk"
        );
        assert_eq!(state_for(insert.id), Some(b"disk-insert".to_vec()));
        assert_eq!(
            state_for(master.id),
            None,
            "a missing sidecar opens the plugin with its defaults"
        );

        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn export_plugin_plan_reports_unreadable_state_without_aborting() {
        let directory = std::env::temp_dir().join(format!(
            "klyntone-export-broken-{}-{}",
            std::process::id(),
            PluginSlotId::new()
        ));
        std::fs::create_dir_all(&directory).expect("create temp dir");
        let sidecar = directory.join("corrupt.bin");
        std::fs::write(&sidecar, b"not a sidecar").expect("write corrupt sidecar");

        let slot = external_test_slot(PluginFormat::Vst2, "broken", Some(sidecar));
        let plan =
            plan_export_plugin_states(std::slice::from_ref(&slot), None, &HashMap::new(), |_| {
                Err("checksum inválido".to_string())
            });
        assert_eq!(
            plan.len(),
            1,
            "the export keeps the slot instead of aborting"
        );
        assert_eq!(plan[0].state, None);

        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn export_render_without_external_plugins_matches_plain_export() {
        let frames = 24_000i64;
        let (mut project, snapshot) = export_sine_project(frames);
        let track = project.tracks[0].id;
        project
            .track_mut(track)
            .expect("track")
            .effects
            .push(flat_eq_slot());

        let (plain, plain_channels) =
            render_project_mix(&project, &snapshot).expect("plain render");
        let (restored, restored_channels) =
            render_project_mix_with_plugin_state(&project, &snapshot, None, &HashMap::new())
                .expect("export render");
        assert_eq!(plain_channels, restored_channels);
        assert_eq!(plain, restored);
    }

    fn wait_export(job: ExportJob) -> PathBuf {
        loop {
            match job.recv_timeout(Duration::from_secs(120)) {
                Ok(ExportMessage::Progress { .. }) => {}
                Ok(ExportMessage::Finished(result)) => {
                    return result.expect("export succeeded");
                }
                Err(error) => panic!("export did not finish: {error}"),
            }
        }
    }

    #[test]
    fn export_paths_get_the_selected_extension() {
        let base = std::env::temp_dir().join("song");
        assert_eq!(
            ensure_extension(base.clone(), "flac"),
            base.with_extension("flac")
        );
        assert_eq!(
            ensure_extension(base.with_extension("WAV"), "wav"),
            base.with_extension("WAV")
        );
        assert_eq!(
            ensure_extension(base.with_extension("mp3"), "wav"),
            base.with_extension("wav")
        );
    }

    #[test]
    fn export_job_writes_a_non_silent_wav24_file() {
        let frames = 24_000i64;
        let (project, snapshot) = export_sine_project(frames);
        let output =
            std::env::temp_dir().join(format!("klyntone-export-wav24-{}.wav", AssetId::new()));
        let settings = ExportSettings {
            format: ExportFormat::Wav24,
            ..ExportSettings::default()
        };
        let job = ExportJob::start(
            project,
            snapshot,
            None,
            HashMap::new(),
            settings,
            output.clone(),
        );
        let path = wait_export(job);

        assert!(path.is_file(), "exported file does not exist");
        let decoded = klyntone_media::decode_audio(&path, 48_000).expect("decode export");
        assert_eq!(decoded.channels, 2);
        let peak = decoded
            .samples
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        assert!(peak > 0.01, "exported wav is silent (peak {peak})");

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn export_job_encodes_compressed_formats_when_available() {
        let support = klyntone_media::ffmpeg_cli_encoders();
        let formats: Vec<ExportFormat> = [ExportFormat::Flac, ExportFormat::Ogg, ExportFormat::Mp3]
            .into_iter()
            .filter(|format| format.is_available(support))
            .collect();
        if formats.is_empty() {
            eprintln!("ffmpeg CLI with encoders not available; skipping");
            return;
        }

        let frames = 24_000i64;
        for format in formats {
            let (project, snapshot) = export_sine_project(frames);
            let output = std::env::temp_dir().join(format!(
                "klyntone-export-compressed-{}.{}",
                AssetId::new(),
                format.extension()
            ));
            let settings = ExportSettings {
                format,
                ..ExportSettings::default()
            };
            let job = ExportJob::start(
                project,
                snapshot,
                None,
                HashMap::new(),
                settings,
                output.clone(),
            );
            let path = wait_export(job);

            assert!(path.is_file(), "{format:?} export does not exist");
            let decoded = klyntone_media::decode_audio(&path, 48_000)
                .unwrap_or_else(|error| panic!("decode {format:?}: {error}"));
            assert!(
                decoded.samples.len() > frames as usize,
                "{format:?} export decoded too few samples"
            );
            let peak = decoded
                .samples
                .iter()
                .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
            assert!(peak > 0.01, "{format:?} export is silent (peak {peak})");

            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn export_job_applies_mono_resample_and_normalization() {
        let frames = 24_000i64;
        let (project, snapshot) = export_sine_project(frames);
        let output =
            std::env::temp_dir().join(format!("klyntone-export-mono-{}.wav", AssetId::new()));
        let settings = ExportSettings {
            format: ExportFormat::Wav16,
            sample_rate: Some(24_000),
            channels: ExportChannels::Mono,
            normalize: true,
            ..ExportSettings::default()
        };
        let job = ExportJob::start(
            project,
            snapshot,
            None,
            HashMap::new(),
            settings,
            output.clone(),
        );
        let path = wait_export(job);

        let decoded = klyntone_media::decode_audio(&path, 24_000).expect("decode export");
        assert_eq!(decoded.channels, 1, "downmix must write one channel");
        let expected_frames = frames as usize / 2;
        assert!(
            decoded.samples.len().abs_diff(expected_frames) <= 64,
            "resampled to {} frames, expected about {expected_frames}",
            decoded.samples.len()
        );
        let peak = decoded
            .samples
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        let target = 10.0f32.powf(-1.0 / 20.0);
        assert!(
            (peak - target).abs() < 0.02,
            "normalised peak {peak} should be close to {target}"
        );

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn export_instances_restore_saved_plugin_state() {
        use crate::plugin_instances::load_vst2;

        let path = Path::new("/usr/lib/vst/ZynChorus.so");
        if !path.is_file() {
            return;
        }
        let sample_rate = 48_000;
        let block = 512;
        let mut project = Project::new("export", sample_rate);
        let slot = external_test_slot(PluginFormat::Vst2, "ZynChorus", None);
        let slot = EffectSlot {
            path: path.to_path_buf(),
            ..slot
        };
        project.master_effects.push(slot.clone());

        let source = SharedPlugin::Vst2(
            load_vst2(path, sample_rate, block, &BTreeMap::new()).expect("load ZynChorus"),
        );
        source.set_parameter(0, 0.8).expect("set parameter");
        let state = source.save_state().expect("serialise state");

        let slots = render_plugin_slots(&project);
        let memory = HashMap::from([(slot.id, state)]);
        let plan = plan_export_plugin_states(&slots, None, &memory, |_| {
            Err("no disk in this test".to_string())
        });
        let instances =
            prepare_export_instances(&project, block, &plan).expect("prepare instances");

        let restored = instances.get(slot.id).expect("instance registered");
        let value = restored.parameters()[0].value;
        assert!(
            (value - 0.8).abs() < 0.01,
            "export instance did not restore the saved parameter (got {value})"
        );

        // Building the export processor must reuse that instance, otherwise
        // the restored state would be replaced by a fresh default instance.
        let reused = load_for_slot(
            slot.id,
            slot.format,
            &slot.path,
            &slot.params,
            sample_rate,
            block,
            Some(&instances),
        )
        .expect("reuse registered instance");
        match (restored, reused) {
            (SharedPlugin::Vst2(a), SharedPlugin::Vst2(b)) => {
                assert!(
                    Arc::ptr_eq(&a, &b),
                    "the processor opened a second instance"
                );
            }
            _ => panic!("expected two VST2 handles"),
        }
    }

    /// Natural adjacent-sample step of `export_sine_project` (1 kHz, 0.5 peak
    /// amplitude, constant-power centre pan).
    const SINE_STEP_LIMIT: f32 = 0.05;

    /// Largest adjacent-sample step of one channel, with the frame indices that
    /// exceed `limit`.
    fn adjacent_steps(samples: &[f32], limit: f32) -> (f32, Vec<usize>) {
        let left = samples
            .as_chunks::<2>()
            .0
            .iter()
            .map(|frame| frame[0])
            .collect::<Vec<_>>();
        let mut worst = 0.0f32;
        let mut jumps = Vec::new();
        for index in 1..left.len() {
            let step = (left[index] - left[index - 1]).abs();
            worst = worst.max(step);
            if step > limit {
                jumps.push(index);
            }
        }
        (worst, jumps)
    }

    /// Largest curvature (second difference) of one channel.
    ///
    /// A smooth 1 kHz sine at 48 kHz stays around 1e-4, so a gain step injected
    /// at a block boundary stands out by two orders of magnitude even when it
    /// is too small for the adjacent-sample test.
    fn max_curvature(samples: &[f32]) -> (f32, usize) {
        let left = samples
            .as_chunks::<2>()
            .0
            .iter()
            .map(|frame| frame[0])
            .collect::<Vec<_>>();
        let mut worst = 0.0f32;
        let mut worst_index = 0;
        for index in 1..left.len() - 1 {
            let curvature =
                ((left[index + 1] - left[index]) - (left[index] - left[index - 1])).abs();
            if curvature > worst {
                worst = curvature;
                worst_index = index;
            }
        }
        (worst, worst_index)
    }

    #[test]
    fn export_render_is_block_size_independent_with_an_eq_insert() {
        let frames = 24_000i64;
        let (mut project, snapshot) = export_sine_project(frames);
        let track = project.tracks[0].id;
        project
            .track_mut(track)
            .expect("track")
            .effects
            .push(flat_eq_slot());

        let (small, _) = render_project_mix_blocks(&project, &snapshot, 512).expect("512 render");
        let (large, _) = render_project_mix_blocks(&project, &snapshot, 1024).expect("1024 render");
        assert_eq!(small.len(), large.len());
        let difference = small
            .iter()
            .zip(&large)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            difference < 1e-4,
            "the offline mix depends on the block size (max difference {difference})"
        );
    }

    #[test]
    fn export_render_has_no_click_at_block_boundaries_with_gain_automation() {
        let frames = 24_000i64;
        let (mut project, snapshot) = export_sine_project(frames);
        let track = project.tracks[0].id;
        project
            .track_mut(track)
            .expect("track")
            .effects
            .push(flat_eq_slot());
        // A 24 dB ride across half the clip: fast enough that a per-block gain
        // evaluation steps at every block boundary instead of following the
        // curve.
        project.automation.push(klyntone_core::AutomationLane {
            id: klyntone_core::AutomationLaneId::new(),
            name: "Gain".to_string(),
            target: AutomationTarget::TrackGain { track },
            points: vec![
                klyntone_core::AutomationPoint {
                    beat: 0.0,
                    value: 0.0,
                },
                klyntone_core::AutomationPoint {
                    beat: 2.0,
                    value: -24.0,
                },
            ],
            min: -60.0,
            max: 24.0,
            default: 0.0,
            unit: "dB".to_string(),
        });

        let (rendered, _) = render_project_mix_blocks(&project, &snapshot, 512).expect("render");
        let (worst, jumps) = adjacent_steps(&rendered, SINE_STEP_LIMIT);
        let (curvature, curvature_index) = max_curvature(&rendered);
        let at_block_edges = jumps.iter().filter(|index| **index % 512 == 0).count();
        // The lane must have moved, otherwise the assertions below prove
        // nothing about automation.
        let head = rendered[..2_000]
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        let tail = rendered[rendered.len() - 2_000..]
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        assert!(
            tail < head * 0.5,
            "gain automation did not move (head {head}, tail {tail})"
        );
        assert!(
            jumps.is_empty(),
            "{} discontinuities (worst step {worst}, {at_block_edges} at 512-frame block edges): {:?}",
            jumps.len(),
            &jumps[..jumps.len().min(16)]
        );
        assert!(
            curvature < 0.0075,
            "block-boundary step of {curvature} at frame {} (block edge: {})",
            curvature_index + 1,
            (curvature_index + 1) % 512 == 0
        );
    }

    #[test]
    fn export_render_compensates_insert_latency_without_clicks() {
        let frames = 24_000i64;
        let (mut project, snapshot) = export_sine_project(frames);
        let track = project.tracks[0].id;
        let (dry, _) = render_project_mix_blocks(&project, &snapshot, 512).expect("dry render");

        // The pitch shifter at 0 semitones is an exact delay of its declared
        // latency, so the latency-compensated export must line up with the dry
        // render instead of leaving a gap or a repeated tail.
        project
            .track_mut(track)
            .expect("track")
            .effects
            .push(pitch_shifter_slot());
        let (wet, _) = render_project_mix_blocks(&project, &snapshot, 512).expect("wet render");

        assert_eq!(dry.len(), wet.len());
        let settled = 4_800; // 100 ms, well past the effect's delay line
        let difference = dry[settled * 2..(frames as usize - settled) * 2]
            .iter()
            .zip(&wet[settled * 2..(frames as usize - settled) * 2])
            .map(|(dry, wet)| (dry - wet).abs())
            .fold(0.0f32, f32::max);
        assert!(
            difference < 0.01,
            "a latency insert shifted the export (max difference {difference})"
        );
        let (_, jumps) = adjacent_steps(&wet, SINE_STEP_LIMIT);
        assert!(
            jumps.is_empty(),
            "latency compensation clicks: {:?}",
            &jumps[..jumps.len().min(16)]
        );
        let (curvature, curvature_index) = max_curvature(&wet);
        assert!(
            curvature < 0.0075,
            "block-boundary step of {curvature} at frame {} (block edge: {})",
            curvature_index + 1,
            (curvature_index + 1) % 512 == 0
        );
    }
    /// Synthetic mixer content that mirrors the real layout (long names
    /// included) without needing an audio engine or textures.
    fn mixer_layout_probe(ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 8.0;
        for name in [
            "Audio WAV",
            "Guitarra eléctrica con un nombre de pista bastante largo",
        ] {
            Frame::new()
                .fill(theme::palette::N2)
                .stroke(Stroke::new(1.0, theme::palette::N5))
                .corner_radius(CornerRadius::same(theme::radius::PANEL))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let name_max = (ui.available_width() - 70.0).max(24.0);
                        let name = elide_text(ui, name, theme::font_ui_semibold(12.0), name_max);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(
                                RichText::new(name)
                                    .font(theme::font_ui_semibold(12.0))
                                    .color(theme::palette::N9),
                            );
                            ui.label(
                                RichText::new("Audio")
                                    .font(theme::font_ui(10.0))
                                    .color(theme::palette::N7),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let _ = ui.button("S");
                            let _ = ui.button("M");
                        });
                    });

                    let mut gain = -6.0;
                    ui.add_space(4.0);
                    ui.vertical_centered(|ui| {
                        Frame::new()
                            .fill(theme::palette::N1)
                            .corner_radius(CornerRadius::same(theme::radius::CONTROL))
                            .inner_margin(egui::Margin::symmetric(6, 6))
                            .show(ui, |ui| {
                                ui.set_min_width(72.0);
                                ui.vertical_centered(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{gain:+.1} dB"))
                                                .font(theme::font_data(11.0)),
                                        );
                                        let _ = chrome_text_button(ui, "A");
                                    });
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        vertical_meter(ui, 0.5, 84.0);
                                        vertical_fader(ui, &mut gain, -60.0..=12.0, 84.0);
                                    });
                                });
                            });
                    });

                    field_caption(ui, "Instrumento");
                    let _ = panel_button(
                        ui,
                        ui_kit::ButtonKind::Secondary,
                        "ZynAddSubFX con un nombre bastante largo",
                    );
                    ui.horizontal_wrapped(|ui| {
                        let _ = ui.button("Editor");
                        let _ = ui.button("Quitar");
                    });

                    field_caption(ui, "Insertos");
                    ui.horizontal_wrapped(|ui| {
                        let mut bypassed = false;
                        let _ = toggle_switch(ui, &mut bypassed);
                        let name = elide_text(
                            ui,
                            "Reverb  [P0] con un nombre largo",
                            theme::font_ui_medium(14.0),
                            (ui.available_width() - 48.0).max(24.0),
                        );
                        let _ = ui.selectable_label(false, name);
                        let _ = ui.button("↑");
                        let _ = ui.button("↓");
                        let _ = ui.button("x");
                    });
                    let _ = panel_button(ui, ui_kit::ButtonKind::Secondary, "+ Añadir efecto");

                    ui.horizontal(|ui| {
                        ui.label("Salida");
                        let _ = ui.button("Master");
                    });

                    ui.horizontal(|ui| {
                        ui.label("Pan");
                        let reserved = ui.spacing().item_spacing.x * 2.0 + 24.0;
                        let width = (ui.available_width() - reserved).max(24.0);
                        let _ = panel_slider_sized(ui, &mut gain, -1.0..=1.0, "", 2, 0.0, width);
                        let _ = chrome_text_button(ui, "A");
                    });
                });
        }

        let _ = ui_kit::section_header(ui, "Master");
        KlyntoneApp::paint_master_meter(ui, (0.5, 0.5));
        let mut master = -6.0;
        ui.horizontal(|ui| {
            ui.label("Gain");
            let _ = panel_slider(ui, &mut master, -60.0..=6.0, " dB", 1, 0.0);
        });
    }

    /// Reports the panel width after several frames, which is also the width
    /// egui persists for the next frame.
    fn mixer_panel_width(id: &'static str, default_width: f32) -> f32 {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut width = 0.0;
        for _ in 0..4 {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                let response = egui::Panel::right(id)
                    .resizable(true)
                    .default_size(default_width)
                    .min_size(160.0)
                    .frame(
                        Frame::NONE
                            .fill(theme::palette::N2)
                            .inner_margin(egui::Margin::same(8)),
                    )
                    .show(ui, |ui| {
                        inspector_content(ui);
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, mixer_layout_probe);
                    });
                width = response.response.rect.width();
            });
            output.textures_delta.clear();
        }
        width
    }

    #[test]
    fn mixer_content_never_grows_the_inspector_panel() {
        // Opening the mixer at the default width must keep it there.
        assert!(
            (mixer_panel_width("mixer_width_default", 200.0) - 200.0).abs() <= 1.0,
            "the mixer grew the default 200px panel"
        );
        // Dragging down to the minimum must stay at the minimum.
        assert!(
            (mixer_panel_width("mixer_width_min", 160.0) - 160.0).abs() <= 1.0,
            "the mixer grew the 160px panel"
        );
    }

    #[test]
    fn panel_helpers_fit_the_available_width() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let icon = ctx.load_texture(
            "probe_icon",
            egui::ColorImage::new([1, 1], vec![Color32::WHITE]),
            egui::TextureOptions::LINEAR,
        );
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let inner = ui.allocate_ui_with_layout(
                egui::vec2(150.0, 320.0),
                Layout::top_down(Align::Min),
                |ui| {
                    let mut value = -6.0;
                    let slider =
                        panel_slider_sized(ui, &mut value, -60.0..=12.0, " dB", 1, 0.0, 60.0);
                    assert!(
                        slider.rect.width() <= 60.5,
                        "slider asked for {}px in a 60px slot",
                        slider.rect.width()
                    );
                    let button = panel_button(
                        ui,
                        ui_kit::ButtonKind::Secondary,
                        "Un texto de botón bastante largo que no debería crecer el panel",
                    );
                    assert!(
                        button.rect.width() <= 150.5,
                        "button asked for {}px",
                        button.rect.width()
                    );
                    let combo_width = 60.0_f32;
                    let selected = elide_text(
                        ui,
                        "Estéreo 1/2",
                        theme::font_ui_medium(14.0),
                        (combo_width - 34.0).max(8.0),
                    );
                    let combo = egui::ComboBox::from_id_salt("probe_combo")
                        .selected_text(selected)
                        .width(combo_width)
                        .show_ui(ui, |_| {})
                        .response;
                    assert!(
                        combo.rect.width() <= combo_width + 0.5,
                        "combo asked for {}px in a {combo_width}px slot",
                        combo.rect.width()
                    );
                    let icon_button = panel_icon_text_button(
                        ui,
                        &icon,
                        "Un botón con icono y un texto bastante largo para el panel",
                        true,
                    );
                    assert!(
                        icon_button.rect.width() <= 150.5,
                        "icon button asked for {}px",
                        icon_button.rect.width()
                    );
                    let mut enabled = false;
                    let _ = toggle_switch(ui, &mut enabled);
                    let _ = vertical_fader(ui, &mut value, -60.0..=12.0, 84.0);
                    let _ = vertical_meter(ui, 0.5, 84.0);
                    ui.min_rect().width()
                },
            );
            assert!(
                inner.inner <= 150.5,
                "helpers overflowed the 150px content: {}px",
                inner.inner
            );
        });
        output.textures_delta.clear();
    }

    #[test]
    fn elide_text_never_exceeds_its_budget() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let font = theme::font_ui_medium(14.0);
            let short = "Corto";
            assert_eq!(elide_text(ui, short, font.clone(), 200.0), short);
            let text = elide_text(ui, "Un nombre de pista bastante largo", font.clone(), 60.0);
            assert!(text.ends_with('…'), "expected an ellipsis, got {text:?}");
            let width = ui
                .painter()
                .layout_no_wrap(text, font, theme::palette::N9)
                .size()
                .x;
            assert!(width <= 60.0 + 0.5, "elided text is {width}px wide");
        });
        output.textures_delta.clear();
    }
}
