//! Standalone GUI target for visual and audio QA of Klyntone Percussion.

use klyntone_percussion::KlyntonePercussion;
use nice_plug::prelude::*;

fn main() {
    if !nice_export_standalone::<KlyntonePercussion>() {
        std::process::exit(1);
    }
}
