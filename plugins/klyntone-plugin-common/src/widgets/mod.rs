//! Reusable synthwave widgets for the NOCTYRA editor.
//!
//! Every widget reads its colors from [`crate::theme`], paints with vectors and
//! takes closures for values and drags, so it can drive nice-plug parameters
//! without owning a global state.

pub mod backdrop;
pub mod keyboard;
pub mod knob;
pub mod leds;
pub mod meter;
pub mod panel;
pub mod ribbon;
pub mod segmented;
pub mod shape;
pub mod slider;

pub use backdrop::SynthwaveBackdrop;
pub use keyboard::{NoteChange, NoteEvent, NoteTracker, PianoKeyboard, hit_test};
pub use knob::{Knob, KnobSize, drag_value};
pub use leds::{VOICES, VoiceLeds};
pub use meter::{AftertouchBars, StereoMeter, db_to_norm};
pub use panel::{GlowPanel, NeonButton, NeonTag, SectionHeader};
pub use ribbon::Ribbon;
pub use segmented::Segmented;
pub use shape::{chamfer_points, chamfer_points_all, paint_chamfer, paint_rounded_fill};
pub use slider::NeonSlider;
