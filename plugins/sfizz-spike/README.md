# sfizz-spike

Proof of concept for driving **libsfizz 1.2.3** from Rust — the intended
sampler backend for the future Klyntone VST3. It links the **system**
`sfizz-lib` through `pkg-config` (no vendored copy, no downloads).

What it does:

1. Links `/usr/lib/libsfizz.so.1` through `sfizz-sys`.
2. Generates a minimal SFZ (`assets/demo.sfz`) and a C4 sample
   (`assets/samples/note_c4.wav`) if they do not exist.
3. Creates a 48 kHz / 512-frame stereo synth, loads the SFZ, plays note 60,
   releases at 80 % and renders exactly **1 second**.
4. Checks RMS/peak, writes `out.wav` (16-bit PCM stereo) and exits non-zero if
   the output is silent.

## Prerequisite

```bash
pkg-config --modversion sfizz   # must print 1.2.3 (package: sfizz-lib)
```

## Reproduce

```bash
cd plugins/sfizz-spike
cargo build --release
cargo run --release
```

Expected tail:

```
version (build metadata): 1.2.3
link source:              pkg-config (system sfizz-lib)
build lib dir:            /usr/lib
resolved libsfizz:        /usr/lib/libsfizz.so.1.2.3
load time:                0.4 ms
regions:                  1
rendered:                 94 blocks / 48000 frames
max active voices:        1
peak:                     0.10470
RMS:                      0.027493 (-31.2 dBFS)
wrote:                    out.wav
OK: non-silent audio rendered from SFIZZ
```

### Use a real instrument

```bash
cargo run --release -- --sfz ~/.local/share/klyntone/orchestra/sonatina/.../Some.sfz \
                        --out /tmp/sonatina.wav
```

Sonatina was not installed on this host (`~/.local/share/klyntone` was absent),
so the generated sine instrument is the default. Any SFZ works; samples are
resolved relative to the SFZ file.

## Validate

```bash
cargo build --release
cargo run --release                      # exit 0 + "OK: non-silent audio"
ldd target/release/sfizz-spike | grep -E 'sfizz|pugixml'
readelf -d target/release/sfizz-spike | grep -E 'RPATH|RUNPATH'   # none: system lib
ffmpeg -hide_banner -nostats -i out.wav -af volumedetect -f null - 2>&1 | grep volume
```

Observed on this machine (CachyOS, x86_64):

| check | result |
|---|---|
| lib used | `/usr/lib/libsfizz.so.1.2.3` (SONAME `libsfizz.so.1`, 1.5 MB) |
| version | 1.2.3 via `pkg-config --modversion sfizz` |
| API used | create/free, set_sample_rate, set_samples_per_block, load_file, send_note_on/off, render_block, get_num_active_voices, get_num_regions, all_sound_off |
| load time | ≈0.4 ms (1 region) |
| render | 48000 frames, peak 0.1047, RMS 0.027493 (-31.2 dBFS) |
| `ffmpeg volumedetect` | mean -31.2 dB, max -19.6 dB (non-silent) |
| `ldd` | `libsfizz.so.1 => /usr/lib/...`, `libpugixml.so.1 => /usr/lib/...` |
| `readelf -d` | no RPATH/RUNPATH (default loader path) |

## Release notes (static / bundled)

See `plugins/sfizz-sys/README.md` → *Static vendoring for a release*.
Short version: bundle `libsfizz.so.1.2.3` + `libpugixml` (+ absl when the target
distro lacks it) with an `$ORIGIN`-relative `DT_RPATH`, or rebuild sfizz with
`SFIZZ_SHARED=OFF` (cmake required) and link statically. Keep the BSD-2-Clause
license files.

## Ownership

Only `plugins/sfizz-sys/` and `plugins/sfizz-spike/` are part of this spike;
both are independent Cargo workspaces and do not touch `crates/` or
`klyntone-orchestra`.
