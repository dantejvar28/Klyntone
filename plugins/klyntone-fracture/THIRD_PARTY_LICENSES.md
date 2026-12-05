# Third-party licenses

Klyntone Fracture is distributed under **GPL-3.0-or-later** (see the repository
root `LICENSE`). The following third-party crates and interfaces are used at
build time:

| Component | Version | License | Use |
| --- | --- | --- | --- |
| `nice-plug` | 0.4.2 | ISC | VST3/CLAP wrapper and parameter framework |
| `nice-plug-egui` | 0.6.0 | ISC | egui editor host integration |
| `nice-plug-core` | 0.4.2 | ISC | Core plugin traits and audio setup |
| `egui` | 0.37 | MIT OR Apache-2.0 | Immediate-mode editor |
| `serde` | 1 | MIT OR Apache-2.0 | Preset serialization |
| `serde_json` | 1 | MIT OR Apache-2.0 | Preset JSON parsing |
| VST3 SDK / trait surface | via `nice-plug` | GPL-3.0-compatible | Plugin ABI (`GetPluginFactory`, `ModuleEntry`, `ModuleExit`) |

First-party Klyntone crates:

| Crate | License | Use |
| --- | --- | --- |
| `klyntone-plugin-common` | GPL-3.0-or-later | Shared theme and widgets |
| `klyntone-synth-core` | GPL-3.0-or-later | PolyBLEP, SVF, ADSR, RNG, noise, drift, decimator, tuning helpers |

Fracture is 100 % DSP. It uses **no samples**, no WAV/SFZ/SF2 playback, no audio
codec, no sampler engine and no sample-decoding dependency. It does not read
audio files at runtime, and no third-party recordings or presets are embedded.
