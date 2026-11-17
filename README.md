# Klyntone

Editor de audio multipista para Linux con timeline de video integrada y host de
plugins VST3, CLAP y VST2.

Klyntone está pensado para editar el audio de un video: importás el video, ves
su imagen sincronizada dentro del workspace, editás el audio en una timeline no
destructiva y exportás el audio solo o el video original con el audio nuevo.

## Estado

El proyecto está en desarrollo activo. La hoja de ruta y el estado de cada fase
viven en:

- [`docs/plan.md`](docs/plan.md)
- [`docs/status.md`](docs/status.md)

## Stack

- Rust (edition 2024)
- `egui` + `wgpu` para la interfaz
- `cpal` para audio
- FFmpeg (`ffmpeg-next`) para media
- VST3/CLAP y VST2 vía VeSTige
- yabridge para plugins de Windows en Linux

## Dependencias del sistema (Arch/CachyOS)

```bash
sudo pacman -S --needed base-devel rust ffmpeg pkgconf alsa-lib \
  libx11 libxkbcommon wayland vulkan-icd-loader clang
```

Rubber Band se usa para time-stretch/pitch (fase F6):

```bash
sudo pacman -S --needed rubberband
```

Para plugins de Windows, instalá y configurá
[yabridge](https://github.com/robbert-vdh/yabridge). Klyntone escanea
`~/.vst3/yabridge`, `~/.vst/yabridge` y `~/.clap/yabridge`.

## Compilar y ejecutar

```bash
cargo build --release
cargo run -p klyntone-app --release
```

## Tests

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
```

## Licencia

GPL-3.0-or-later. Klyntone usa el header VeSTige (GPL-2.0-or-later) para VST2 y
Rubber Band (GPL-2.0-or-later) para time-stretch. VST es una marca registrada de
Steinberg Media Technologies GmbH. Klyntone no está afiliado a Steinberg.
