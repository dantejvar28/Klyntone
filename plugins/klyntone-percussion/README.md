# Klyntone Percussion

Hybrid SFZ + DSP cinematic trailer percussion VST3 instrument (`Klyntone Percussion.vst3`, GPL-3.0-or-later).

## Architecture

- **Layer A (SFZ Acoustic Body):** `sfizz-sys` renders `kit.sfz` on a dedicated asynchronous worker thread (`engine/sfz.rs`), never parsing SFZ on the audio thread. When no external SFZ kit is found, the plugin seamlessly enters `DSP ONLY` mode without panicking.
- **Layer B (DSP Sub-Drop & Cinematic Synth):** 64-voice polyphonic voice pool built on `klyntone-synth-core` (`engine/dsp.rs`) with custom percussion synthesis recipes across all 8 pads.
- **Per-Pad & Master Bus:** Per-pad `BODY`, `SUB`, `SMASH`, `PUNCH` (transient shaper), `DRIVE` (asymmetric saturator + tone filter), `DECAY`, and `WIDTH` (Mid/Side), followed by the **Trailer Space** algorithmic canyon/hall reverb (`engine/reverb.rs`) and output soft limiter.

## 8-Pad Kit (`C1` – `C2`, MIDI `36..=43`)

| MIDI Note | Label | Pad | Layer B DSP |
|---|---|---|---|
| `36` | `C1` | **SUB BOOM** | 95→38 Hz pitch-drop sine/tri + air burst |
| `37` | `D1` | **TAIKO ENS** | 44 Hz sub-drop + ensemble detune + stick snap |
| `38` | `E1` | **GRAN CASSA** | 48 Hz symphonic bass drop + beater thump |
| `39` | `F1` | **WAR TOMS** | 68 Hz tom pitch-drop + skin mode |
| `40` | `G1` | **ANVIL HIT** | Inharmonic metallic modal bank + clang noise |
| `41` | `A1` | **STEEL SLAM** | Plate modes + band-passed industrial clang |
| `42` | `B1` | **CYM SWELL** | Swept shimmer noise + bell harmonics |
| `43` | `C2` | **RISER HIT** | Upward pitch/filter sweep + low impact hit |

## Sample Path Resolution

`kit.sfz` is searched in order:
1. `$KLYNTONE_PERCUSSION_SAMPLES/kit.sfz`
2. `<module_dir>/../Resources/samples/kit.sfz`
3. `<exe_dir>/samples/kit.sfz`

## Validation

```sh
cargo fmt --manifest-path plugins/klyntone-percussion/Cargo.toml --all -- --check
cargo clippy --manifest-path plugins/klyntone-percussion/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path plugins/klyntone-percussion/Cargo.toml --locked
```
