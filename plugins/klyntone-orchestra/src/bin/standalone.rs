//! Standalone GUI target for visual QA of the Klyntone Orchestra editor.
//!
//! This opens the real editor without a DAW. Point it at the Sonatina library
//! with `KLYNTONE_ORCHESTRA_ROOT` before launching, for example:
//!
//! ```sh
//! KLYNTONE_ORCHESTRA_ROOT=$HOME/.local/share/klyntone/orchestra/sonatina \
//!   cargo run --release --features standalone --bin standalone
//! ```
//!
//! Build it with `cargo build --release --features standalone --bin standalone`.

use klyntone_orchestra::KlyntoneOrchestra;
use nice_plug::prelude::*;

fn main() {
    if !nice_export_standalone::<KlyntoneOrchestra>() {
        std::process::exit(1);
    }
}
