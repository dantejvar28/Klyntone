//! Per-voice source engines.
//!
//! WP3–WP6 replace these stubs. The module paths and public type names are
//! frozen now so `voice.rs` can depend on them without churn.

pub mod cinematic_resonance;
pub mod cosmic_atmosphere;
pub mod digital_fracture;
pub mod procedural_transient;

pub use cinematic_resonance::CinematicResonance;
pub use cosmic_atmosphere::CosmicAtmosphere;
pub use digital_fracture::DigitalFracture;
pub use procedural_transient::{ProceduralTransient, TransientCharacter, TransientFrame};
