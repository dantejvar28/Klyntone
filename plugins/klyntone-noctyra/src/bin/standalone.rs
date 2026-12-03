//! Standalone GUI target for visual/audio QA of Klyntone NOCTYRA.

use klyntone_noctyra::KlyntoneNoctyra;
use nice_plug::prelude::*;

fn main() {
    if !nice_export_standalone::<KlyntoneNoctyra>() {
        std::process::exit(1);
    }
}
