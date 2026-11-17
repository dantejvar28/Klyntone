#![allow(clippy::too_many_arguments)]
#![allow(clippy::collapsible_if)]

//! Reusable egui widgets for Klyntone.

pub mod sample_editor;
pub mod theme;
pub mod timeline;
pub mod video_monitor;

pub use sample_editor::SampleEditor;
pub use theme::apply_theme;
pub use timeline::{TimelineAction, TimelineState, TimelineWidget};
pub use video_monitor::{VideoMonitor, VideoPanelPosition};
