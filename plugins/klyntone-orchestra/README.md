# Klyntone Orchestra

VST3 instrument shell for the Klyntone orchestral sample player.

This package is an **independent Cargo workspace** (`[workspace]` in its
`Cargo.toml`) so it can be built without touching the main Klyntone workspace.
It uses:

- `nice-plug` 0.4.2
- `nice-plug-egui` 0.6.0 (egui 0.37)
- `sfizz-sys` (hand-written libsfizz bindings, `pkg-config sfizz` / `sfizz-lib`)
- `serde_json` for the embedded Sonatina manifest
- VST3 export through `nice_export_vst3!`

## Current status

The plugin is functional as a **stereo SFZ orchestral player** driven by
[libsfizz](https://github.com/sfztools/sfizz). The sine test synth has been
replaced by a real SFZ engine.

Implemented:

- Stereo instrument, **0 audio inputs / 2 audio outputs**, `MidiConfig::MidiCCs`.
- libsfizz engine: note on/off, choke, CCs, all-sound-off, stereo block render,
  buffer sanitising and the `Output Gain` parameter in dB.
- Off-audio-thread SFZ loading on a dedicated `klyntone-sfz-loader` thread. The
  finished synth is installed at a block boundary with a non-blocking
  `try_recv()`; the previous synth keeps playing until the new one is ready
  (small swap click is the documented v1 trade-off).
- `presets/sonatina.json` is embedded and parsed with `serde_json`. The editor
  shows the real group/instrument tree and the articulation list.
- Articulation clicks load that articulation's SFZ. Keyswitch pills send a real
  note on/off pair to libsfizz and also select the articulation.
- Header shows the current preset, `sfizz_get_num_active_voices()` and an
  approximate CPU load; the footer shows sample rate, block size, latency and
  the SFZ engine status.
- Macros are real MIDI CCs: Dinámica → CC1, Expresión → CC11, Vibrato → CC21,
  Modulación → CC74.
- Gain, instrument, articulation and the synthetic mixer levels are stable
  plugin parameters, so the DAW session restores them when the editor or the
  plugin is reopened.
- Close/Room/Hall are an honest synthetic mix, not multi-mic: CLOSE is the dry
  level and ROOM/HALL feed two preallocated Freeverb-style reverbs. The UI
  labels the section as synthetic because Sonatina exposes a single
  perspective.
- The local `src/theme.rs` mirrors the Klyntone palette and embeds the same
  Inter / JetBrains Mono fonts as the application.

### Locating the sample library

The plugin resolves `presets/sonatina.json` paths against, in order:

1. `$KLYNTONE_ORCHESTRA_ROOT` (an SSO checkout, or the
   `Sonatina Symphonic Orchestra` directory itself),
2. `$XDG_DATA_HOME/klyntone/orchestra/sonatina`,
3. `~/.local/share/klyntone/orchestra/sonatina`.

When no library is found the plugin starts in silence and the editor displays
**Sonatina no instalada** with the expected path. No samples are downloaded or
bundled.

```sh
# Point the plugin at an SSO checkout for a local session:
export KLYNTONE_ORCHESTRA_ROOT=/path/to/sso

# Or install the library from the catalog (same downloader the app uses):
./scripts/install_orchestra.sh sonatina
# destination: ${XDG_DATA_HOME:-$HOME/.local/share}/klyntone/orchestra/sonatina
```

### Tests

`cargo test --release` covers:

- manifest parsing (7 groups / 110 instruments / 518 articulations);
- path resolution when a library is installed (set
  `KLYNTONE_ORCHESTRA_ROOT` to exercise it);
- keyswitch MIDI note numbers (C2 = 36 … A2 = 45 for 1st Violins);
- note-on/off rendering with the fixture SFZ in `tests/fixtures/`;
- gain in dB, the UI→audio command ring and the async loader (against a real
  Sonatina articulation when available);
- a headless 1100 × 700 editor render with no panel overflow.


## Build

The build needs libsfizz 1.2.x and `pkg-config` (Arch: `sfizz-lib`; Debian:
`libsfizz-dev`). `sfizz-sys/build.rs` fails with a clear message when
`pkg-config sfizz` is unavailable.

```sh
cd plugins/klyntone-orchestra

cargo fmt --all -- --check
cargo build --release
```

The release library is:

```text
target/release/libklyntone_orchestra.so
```

### Bundle (no external bundler needed)

```sh
./scripts/bundle-linux.sh
```

The script runs `cargo build --release --locked` in this workspace and assembles
the bundle by hand at:

```text
target/bundles/Klyntone Orchestra.vst3/
└── Contents/
    └── x86_64-linux/
        └── Klyntone Orchestra.so
```

`cargo-nice-plug` is **not required** (it cannot bundle this crate reliably while
it lives inside the main repository). The script verifies the
`GetPluginFactory`, `ModuleEntry` and `ModuleExit` exports before finishing.
`moduleinfo.json` is optional for Linux hosts, so it is not generated; the
Klyntone scanner and `vst3-host` load the bundle from the shared object.

### Manual bundle

```sh
cargo build --release

BUNDLE="target/bundles/Klyntone Orchestra.vst3"
rm -rf "$BUNDLE"
mkdir -p "$BUNDLE/Contents/x86_64-linux"
cp target/release/libklyntone_orchestra.so \
   "$BUNDLE/Contents/x86_64-linux/Klyntone Orchestra.so"
```

## Install

### Per-user (`~/.vst3`)

```sh
cd plugins/klyntone-orchestra
./scripts/bundle-linux.sh
mkdir -p ~/.vst3
cp -a "target/bundles/Klyntone Orchestra.vst3" ~/.vst3/
```

From the repository root, `./scripts/install-user.sh` builds both the app and
the plugin, copies the bundle to `~/.vst3` and refreshes the KDE/desktop caches
(`update-desktop-database`, `gtk-update-icon-cache`, `kbuildsycoca6`). It also
reports whether Sonatina is installed.

### System-wide (`/usr/lib/vst3`)

The repository `PKGBUILD` (`klyntone-git`) builds the plugin in `build()` and
installs the bundle to:

```text
/usr/lib/vst3/Klyntone Orchestra.vst3/Contents/x86_64-linux/Klyntone Orchestra.so
```

Requirements: `sfizz-lib` and `pugixml` (runtime), `rust`/`cargo`/`pkgconf`
(build).

### AppImage

`./packaging/build-appimage.sh` embeds the bundle in the AppDir at
`usr/lib/klyntone/plugins/Klyntone Orchestra.vst3` and ships
`usr/lib/klyntone/plugins/install-vst3.sh`, which copies it to `~/.vst3`:

```sh
./squashfs-root/usr/lib/klyntone/plugins/install-vst3.sh
```

## Load in a host

Klyntone scans the standard VST3 directories (`~/.vst3`, `~/.vst3/yabridge`,
`/usr/lib/vst3`, `/usr/local/lib/vst3`). After installing, the bundle is at
`~/.vst3/Klyntone Orchestra.vst3` (or `/usr/lib/vst3/...`).

Then verify discovery and loading from the repository root:

```sh
cargo run -p klyntone-plugin --bin klyntone-scan -- --json
cargo run -p klyntone-plugin --bin klyntone-vst3-probe -- \
  "plugins/klyntone-orchestra/target/bundles/Klyntone Orchestra.vst3"
```

Expected probe output:

```text
name        : Klyntone Orchestra
vendor      : Klyntone
version     : 0.1.0
category    : Instrument|Sampler|Synth
buses       : 0 audio in / 1 audio out, midi in: true, midi out: false, gui: true
editor size : 1100x700
parameters  : 2087
```

In a DAW, insert the instrument, send it MIDI notes and use the orchestra tree /
articulation list to choose a sound. The library must be installed or
`KLYNTONE_ORCHESTRA_ROOT` must point at it; otherwise the plugin is silent by
design. The `Output Gain` slider in the mixer's output section controls the
level.

## Validation

```sh
cd plugins/klyntone-orchestra
cargo fmt --all -- --check
cargo test --release
cargo build --release
./scripts/bundle-linux.sh
file "target/bundles/Klyntone Orchestra.vst3/Contents/x86_64-linux/Klyntone Orchestra.so"
```

`cargo test` covers the SFZ engine (fixture render, note on/off, gain), the
manifest and keyswitch mapping, and renders the complete 1100 × 700 editor
headlessly, asserting that no panel overflows its inner rectangle.

## Licenses

Klyntone Orchestra is GPL-3.0-or-later. Third-party notices (sfizz BSD-2,
nice-plug ISC, egui MIT/Apache-2.0, VST3 SDK GPL-3.0, Inter/JetBrains Mono
OFL-1.1 and Sonatina CC Sampling Plus 1.0) are in
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md). Sonatina samples are never
packaged with the plugin.

## Layout

```text
src/lib.rs      plugin, parameters, MIDI forwarding, VST3 export
src/engine.rs   libsfizz engine, loader thread, UI command ring
src/manifest.rs sonatina.json schema, library-root resolution
src/editor.rs   egui editor wired to the manifest and engine
src/theme.rs    local Klyntone palette, fonts and egui style
tests/fixtures  minimal SFZ + WAV used by the audio tests
scripts/        Linux bundle helper
bundler.toml    cargo-nice-plug display name (optional; unused by default)
```
