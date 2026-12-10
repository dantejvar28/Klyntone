# sfizz-sys

Dependency-free Rust FFI for **libsfizz 1.2.3** (SFZ sampler), plus a small safe
wrapper. Hand-written `extern "C"` declarations — no bindgen, no crates.io
dependencies.

This is an **independent Cargo workspace** (`[workspace]` in `Cargo.toml`) so it
never affects the main Klyntone workspace or its lockfile.

## Requirement

The system `sfizz-lib` development package (provides `libsfizz.so`, `sfizz.h`
and `sfizz.pc`). On Arch/CachyOS:

```bash
sudo pacman -S sfizz-lib   # 1.2.3, pulls pugixml + abseil-cpp
pkg-config --modversion sfizz   # -> 1.2.3
```

No package is downloaded or vendored by this crate.

## Layout

```
src/lib.rs    extern "C" + checked `Synth` wrapper
build.rs      pkg-config discovery, link flags, recorded version
```

## API exposed

| Rust | C |
|---|---|
| `Synth::new(rate, block)` | `sfizz_create_synth`, `sfizz_set_sample_rate`, `sfizz_set_samples_per_block` |
| `load_sfz` / `load_sfz_string` | `sfizz_load_file` / `sfizz_load_string` |
| `set_volume` | `sfizz_set_volume` |
| `note_on` / `note_off` / `all_sound_off` | `sfizz_send_note_on` / `sfizz_send_note_off` / `sfizz_all_sound_off` |
| `render(&mut l, &mut r)` | `sfizz_render_block` (stereo, non-interleaved f32) |
| `active_voices` / `num_regions` | `sfizz_get_num_active_voices` / `sfizz_get_num_regions` |
| `Drop` | `sfizz_free` |

`Synth` is `Send` but not `Sync`: sfizz allows one control thread and one
real-time thread, never two renderers.

## Library resolution (build.rs)

### Linux / Unix

1. `SFIZZ_PREFIX` (`$prefix/lib/libsfizz.so`, `$prefix/include`) — explicit local build
2. `pkg-config sfizz` — normal path (`--modversion`, `--variable=libdir`,
   `--variable=includedir`)

`build.rs` emits `cargo:rustc-link-search` + `cargo:rustc-link-lib=dylib=sfizz`
and records `SFIZZ_VERSION`, `SFIZZ_LIB_DIR` and `SFIZZ_LINK_SOURCE` as compile
time env vars (readable as `sfizz_sys::VERSION`, etc.).

The sfizz C API has no version symbol, so the version comes from `SFIZZ_VERSION`
(if set) or `pkg-config --modversion sfizz` / `sfizz.pc`.

### Windows (`target_os = "windows"`)

1. `SFIZZ_PREFIX` is **required** (prepared via `packaging/windows/prepare-sfizz.ps1`;
   see `packaging/windows/README.md > Orchestra`).
2. `build.rs` searches `<SFIZZ_PREFIX>/{bin,bin/Release,lib,lib/Release,.}` for
   `sfizz.dll` and emits `SFIZZ_LIB_DIR`, `SFIZZ_DLL_PATH`, `SFIZZ_LINK_SOURCE`,
   `SFIZZ_VERSION` (from `SFIZZ_VERSION`, `<prefix>/VERSION`, or `sfizz.pc`), and
   `SFIZZ_INCLUDE_DIR` (if `<prefix>/include` exists).
3. `build.rs` intentionally emits **no** `cargo:rustc-link-lib` directive: on Windows,
   `sfizz-sys` loads `sfizz.dll` dynamically at runtime via `kernel32`
   (`LoadLibraryExW` + `GetProcAddress`) so `.vst3` bundles carry no static
   `sfizz.dll` import table entry that could cause host `LoadLibraryW` failures.

At runtime on Windows, `sfizz-sys` searches for `sfizz.dll` in order:
1. `<current_module_dir>\sfizz.dll` (sibling inside `Contents/x86_64-win/`)
2. `%SFIZZ_PREFIX%\{bin,bin\Release,lib}\sfizz.dll`
3. Compile-time `SFIZZ_DLL_PATH` (for local `cargo test` runs)
4. Standard `LoadLibraryExW("sfizz.dll", NULL, 0)` search order

If `sfizz.dll` cannot be loaded, `Synth::new` returns `Err(Error::LibraryNotFound(_))`.

### RPATH

`/usr/lib` is a default loader directory, so binaries need **no RPATH** and the
system `libsfizz.so.1` is used directly (its `libpugixml.so.1` and
`libabsl_*.so.2608.0.0` deps resolve from `/usr/lib`). If `SFIZZ_PREFIX` points
to a non-default directory, `sfizz-spike/build.rs` adds
`-Wl,--disable-new-dtags,-rpath,<libdir>` for the consumer binary, because
`cargo:rustc-link-arg` does not propagate out of a library crate.

## Static vendoring for a release / VST3 bundle

1. **Bundle the shared objects (recommended).** Ship `libsfizz.so.1.2.3`,
   `libpugixml.so.1.16` and the required `libabsl_*.so.2608.0.0` alongside the
   plugin (or omit absl when targeting a distro that provides it), then build
   with an `$ORIGIN`-relative RPATH (`-Wl,--disable-new-dtags,-rpath,'$ORIGIN/../lib'`).
   All are BSD-2-Clause; keep their LICENSE files. This matches the AppImage
   layout already used by packaging.
2. **Build libsfizz statically from source.** Requires `cmake` (not installed
   here; use a cmake binary release or the `cmake` Python wheel — no sudo).
   Build with `SFIZZ_SHARED=OFF`, `SFIZZ_JACK=OFF`, `SFIZZ_LV2=OFF`,
   `SFIZZ_VST=OFF`, `SFIZZ_TESTS=OFF`, then link with
   `cargo:rustc-link-lib=static=sfizz` plus static `pugixml`/absl and
   `-lstdc++`.
