#![allow(clippy::chunks_exact_to_as_chunks)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::collapsible_if)]

//! Reusable egui widgets for Klyntone.

pub mod agent_panel;
pub mod eq_editor;
pub mod gradient;
pub mod icons;
pub mod knob;
pub mod markdown;
pub mod piano_roll;
pub mod sample_editor;
pub mod theme;
pub mod timeline;
pub mod ui_kit;
pub mod video_monitor;
pub mod zoom;

pub use agent_panel::{
    AgentChatEntry, AgentPanel, AgentPanelAction, AgentPanelState, AgentSettingsDraft,
    AgentWorkspaceTab, PendingApproval, PresetOption, ProjectTrackBrief, ProviderOption,
    SavedThreadSummary, SttSettingsDraft, ToolCallCardState, ToolCallStatus, VoiceCaptureUiMode,
};
pub use eq_editor::{
    EqBandValues, EqEditor, EqEditorResponse, EqEditorState, EqParamIds, band_param_ids,
};
pub use gradient::{
    master_volume, paint_horizontal_gradient, paint_pill_gradient, paint_vertical_gradient,
};
pub use icons::{
    IconSet, icon_button, icon_button_active, icon_button_framed, icon_label, paint_badge,
    paint_icon,
};
pub use knob::{Knob, knob_angle};
pub use piano_roll::{PianoRoll, PreviewEvent};
pub use sample_editor::SampleEditor;
pub use theme::apply_theme;
pub use timeline::{
    MAX_TRACK_HEIGHT, MIN_TRACK_HEIGHT, TimelineAction, TimelineState, TimelineWidget,
    clamp_track_height,
};
pub use video_monitor::{VideoMonitor, VideoPanelPosition};
pub use zoom::{zoom_slider, zoom_slider_sized};
