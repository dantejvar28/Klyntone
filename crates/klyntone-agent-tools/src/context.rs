//! Session context passed to agent tools during execution.

use std::collections::HashMap;
use std::path::PathBuf;

use klyntone_core::{ClipId, MidiNoteId, PluginSlotId, Project, ProjectHistory, TrackId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Active UI selection context injected by the host (e.g. Live Bridge in Phase 4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SelectionContext {
    #[serde(default)]
    pub selected_track_id: Option<TrackId>,
    #[serde(default)]
    pub selected_clip_id: Option<ClipId>,
    #[serde(default)]
    pub selected_note_ids: Vec<MidiNoteId>,
    #[serde(default)]
    pub range_start_samples: Option<i64>,
    #[serde(default)]
    pub range_end_samples: Option<i64>,
    #[serde(default)]
    pub playhead_samples: Option<i64>,
}

/// Session-level transport loop configuration.
///
/// `klyntone-core::Project` does not persist loop state yet, so the agent
/// session tracks it here for transport inspection and live bridge forwarding.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LoopRange {
    pub enabled: bool,
    pub start_beats: f64,
    pub end_beats: f64,
}

/// Mutable state container shared across tool invocations in a session.
#[derive(Debug)]
pub struct ToolContext {
    pub history: ProjectHistory,
    pub project_path: Option<PathBuf>,
    pub snapshots: HashMap<String, Project>,
    pub selection: Option<SelectionContext>,
    pub render_dir: PathBuf,
    pub loop_range: Option<LoopRange>,
    /// In-memory serialized plugin states keyed by slot ID, forwarded to
    /// [`klyntone_audio::OfflineRenderOptions::plugin_states`].
    pub plugin_states: HashMap<PluginSlotId, Vec<u8>>,
    snapshot_counter: u64,
}

impl ToolContext {
    /// Creates a new tool context wrapping `project` and using a unique
    /// temporary directory under `std::env::temp_dir()` for scratch renders.
    pub fn new(project: Project) -> Self {
        let render_dir =
            std::env::temp_dir().join(format!("klyntone-agent-renders-{}", Uuid::new_v4()));
        Self {
            history: ProjectHistory::new(project),
            project_path: None,
            snapshots: HashMap::new(),
            selection: None,
            render_dir,
            loop_range: None,
            plugin_states: HashMap::new(),
            snapshot_counter: 0,
        }
    }

    /// Overrides the directory used for `render_range` and `render_stems` outputs.
    pub fn with_render_dir(mut self, render_dir: impl Into<PathBuf>) -> Self {
        self.render_dir = render_dir.into();
        self
    }

    /// Sets the associated on-disk project path.
    pub fn with_project_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.project_path = Some(path.into());
        self
    }

    /// Sets the active UI selection context.
    pub fn with_selection(mut self, selection: SelectionContext) -> Self {
        self.selection = Some(selection);
        self
    }

    /// Returns an immutable reference to the current project.
    pub fn project(&self) -> &Project {
        self.history.project()
    }

    /// Replaces the current project and resets snapshots/loop/selection/plugin_states state.
    pub fn replace_project(&mut self, project: Project, project_path: Option<PathBuf>) {
        self.history.replace(project);
        self.project_path = project_path;
        self.snapshots.clear();
        self.selection = None;
        self.loop_range = None;
        self.plugin_states.clear();
        self.snapshot_counter = 0;
    }

    /// Generates a unique default snapshot name when the caller omits one.
    pub fn next_snapshot_name(&mut self) -> String {
        loop {
            self.snapshot_counter += 1;
            let candidate = format!("snapshot-{}", self.snapshot_counter);
            if !self.snapshots.contains_key(&candidate) {
                return candidate;
            }
        }
    }
}
