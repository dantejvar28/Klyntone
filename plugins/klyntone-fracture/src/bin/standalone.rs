//! Standalone GUI target for visual/audio QA of Klyntone Fracture.
//!
//! Only built with `--features standalone`. The real editor arrives in WP11;
//! this target exists so the workspace can grow a standalone harness without
//! changing the plugin crate layout.

use klyntone_fracture::KlyntoneFracture;
use nice_plug::prelude::*;

fn main() {
    if !nice_export_standalone::<KlyntoneFracture>() {
        std::process::exit(1);
    }
}
