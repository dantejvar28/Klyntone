# Klyntone

Editor de audio multipista para Linux con timeline de video integrada y host de
plugins VST3/VST2/LV2. Está pensado para editar el audio de un video: importás
el video, ves su imagen sincronizada dentro del workspace, editás el audio en
una timeline no destructiva y exportás el audio solo o el video original con el
audio nuevo.

## Estado

Fases F0–F3 completas; F4–F7 parciales. Ver:

- [`docs/plan.md`](docs/plan.md)
- [`docs/status.md`](docs/status.md)
- [`docs/f0-report.md`](docs/f0-report.md)

Capturas en [`docs/screenshots/`](docs/screenshots/).

## Funciones actuales

- **UI compacta**: fila de menú superior (`Archivo/Editar/Pista/Ver/Ayuda`) y
  barra de controles con fondo degradado, logo degradado, volumen master con
  píldora degradada y medidor; tema oscuro y paneles ajustables.
- **Gestión de pistas**: botón `+` fijo al pie de los encabezados y menú para
  crear pistas de audio, instrumento, video o bus (`Ctrl+T` abre el menú).
- **Racks de mezcla**: inserts por pista/bus y Master, instrumento por pista,
  routing a buses con detección de ciclos, medidores por canal, PDC, automatización
  de parámetros/gain/pan y strip Master.
- **Efectos built-in**: 26 efectos nativos en tres prioridades (P0/P1/P2) con
  perillas virtuales, bypass, reset, parámetros en vivo y analizadores de
  spectrum, peak/RMS/LUFS y tuner.
- **Plugins open source**: host VST2/VST3/LV2 con editores nativos VST2/VST3
  flotantes que comparten la instancia de audio, estado/presets en sidecars,
  panel genérico de parámetros como fallback y para LV2, catálogo recomendado
  con instalación por paquetes y descarga de orquestas.
- **Timeline multipista**: zoom con Ctrl+scroll anclado al puntero, rail visible
  y topes, scroll, ruler, playhead, snap, selección, mover, recortar, dividir,
  fades, undo/redo.
- **Audio**: import WAV/FLAC/MP3/OGG/M4A, reproducción multipista, mezclador,
  medidores, export WAV.
- **Grabación**: 1–2 entradas, monitoreo por software, WAV 32-bit float,
  compensación manual de latencia.
- **Video**: pista con filmstrip, monitor embebido configurable, preview
  asíncrono, sync por reloj de audio, export MP4 con audio nuevo.
- **Sample editor**: normalizar, amplificar, fades, reverse, invertir, DC, EQ,
  compresor, gate, reducción de ruido, de-hum, de-click, loudness EBU R128,
  time-stretch/pitch con Rubber Band, cortar/copiar/pegar/borrar. Las ediciones
  se aplican como una nueva versión del audio.
- **Plugins**:
  - Inserts VST2/VST3/LV2 por pista, bus y Master en tiempo real, con bypass,
    reordenamiento, editores nativos flotantes, estado persistido, presets de
    usuario y panel genérico de parámetros.
  - Cadena completa de proyecto: clips → inserts → buses → Master FX.
  - CLAP compila y tiene probe, pero no hay plugin instalado para probar.
  - Plugins de Windows vía yabridge con administrador integrado: instalar,
    agregar carpetas, sincronizar puentes y escanear. Verificado con SPAN VST3,
    Zebralette/Zebra2, ZRev, Zebrify, LABS, BBC Symphony Orchestra, SINE Player
    y Serenity 2 Lite (los sample players requieren sus librerías).
- **MIDI/VSTi**: pistas de instrumento, clips MIDI, piano roll dockeable o
  flotante con geometría persistida, entrada ALSA, grabación y cuantización,
  playback VST2/VST3 en tiempo real y bounce/export offline con ZynAddSubFX.
- **Plugins incluidos**: Klyntone Orchestra (sampler VST3 basado en sfizz),
  Klyntone NOCTYRA v0.5.0 (sintetizador VST3 de 8 voces inspirado en el carácter
  del CS-80, sin samples, con 50 presets originales —incluido el pack
  cinematográfico y **Atomic Brass**—, arpegiador, reverb 80s, unison, LPF
  12/24 dB, LFOs/orgánico y cadena de saturación/distorsión/EQ) y Klyntone
  Fracture v0.2.1 (sintetizador cinematográfico autónomo de 16 voces, 100 % DSP
  y sin samples, con 133 parámetros, 11 presets, renders QA, matriz de sample
  rates y perfil de CPU documentados en `plugins/klyntone-fracture/README.md`).
- **Proyecto**: JSON versionado, autosave cada 30 s, recuperación de autosave,
  export por CLI.
- **Empaquetado**: PKGBUILD validado (`.pkg.tar.zst`), AppDir y script de
  AppImage.

## Dependencias del sistema

### Arch/CachyOS

```bash
sudo pacman -S --needed base-devel rust ffmpeg pkgconf clang \
  alsa-lib libx11 libxkbcommon wayland vulkan-icd-loader rubberband \
  sfizz-lib pugixml
```

### Windows (x64)

- Windows 10 22H2 / Windows 11 x64.
- Rust estable (`rustup`) con el target MSVC:
  ```powershell
  rustup target add x86_64-pc-windows-msvc
  ```
- Visual Studio Build Tools 2022 con la carga **Desktop development with C++** (`link.exe` y Windows SDK).
- [vcpkg](https://github.com/microsoft/vcpkg) con FFmpeg para `x64-windows`:
  ```powershell
  vcpkg install ffmpeg:x64-windows
  ```
- PowerShell 7 (`pwsh`) o Windows PowerShell 5.1.
- *(Opcional, solo para empaquetar el MSI)*: .NET 8 SDK y WiX v4:
  ```powershell
  dotnet tool install --global wix --version 4.*
  ```

## Compilar y ejecutar

### Linux

```bash
cargo build --release --locked
cargo run -p klyntone-app --release
```

### Windows (PowerShell)

Exportá las rutas de FFmpeg desde vcpkg (ajustando `C:\vcpkg` si lo instalaste en otra ruta) para que `cargo` enlace las librerías y los ejecutables encuentren las DLLs en runtime:

```powershell
$vcpkgPrefix = "C:\vcpkg\installed\x64-windows"
$env:FFMPEG_DIR = $vcpkgPrefix
$env:PKG_CONFIG_PATH = "$vcpkgPrefix\lib\pkgconfig"
$env:PATH = "$vcpkgPrefix\bin;$vcpkgPrefix\tools\pkgconf;$env:PATH"

cargo build --release --locked --target x86_64-pc-windows-msvc
cargo run -p klyntone-app --release --target x86_64-pc-windows-msvc
```

## Uso rápido

```bash
# Abrir un proyecto
klyntone mi-proyecto.klyntone

# Reproducir al abrir
klyntone --play mi-proyecto.klyntone

# Exportar sin abrir la UI
klyntone --project mi-proyecto.klyntone --export-audio salida.wav
klyntone --project mi-proyecto.klyntone --export-video salida.mp4
```

El proyecto guarda referencias a medios y `master_effects`; el caché de audio
editado y grabaciones vive en `<proyecto>.cache/`.

## Plugins

Klyntone escanea `~/.vst3`, `~/.vst`, `~/.clap`, `/usr/lib/{vst,vst3,clap,lv2}`
y las carpetas de yabridge (`~/.vst3/yabridge`, `~/.vst/yabridge`,
`~/.clap/yabridge`). El scanner clasifica Klyntone Fracture como instrumento
por nombre, sin cargar el plugin; `crates/klyntone-plugin/tests/discovery.rs`
cubre ese caso.

Para plugins de Windows, Klyntone trae su propio **yabridge fijado** (commit
`7529c2d`, el que incluye el embebido de ventanas nuevo y arregla los clicks
en los editores con Wine 9.22+). No hace falta instalar `yabridge` ni
`yabridgectl` del sistema:

- El paquete instala el puente en `/usr/lib/klyntone/yabridge`.
- La instalación de usuario lo compila con
  [`scripts/build-yabridge-bridge.sh`](scripts/build-yabridge-bridge.sh) en
  `~/.local/share/klyntone/yabridge`.

Klyntone antepone ese directorio al `PATH` al arrancar, así que el paquete
`yabridge` de la distribución (5.1.1, roto con Wine 9.22+) no lo pisa aunque
esté instalado. Después alcanza con agregar la carpeta de plugins de Windows
desde el panel **Puente Windows VST** y pulsar *Sincronizar puentes*; el
`yabridgectl` incluido se encarga de los symlinks.

```bash
# Solo la instalación de usuario necesita compilar el puente una vez:
./scripts/build-yabridge-bridge.sh
```

En la pestaña **Mezclador** podés:

- añadir efectos built-in o externos a cualquier pista, bus o al Master,
- reordenarlos, hacer bypass o abrir su editor nativo (VST2/VST3),
- asignar un VSTi a una pista de instrumento y reproducir sus clips MIDI,
- enrutar la salida de una pista a un bus o al Master.

El export WAV/MP4 usa el mismo rack que el playback: inserts, buses, VSTi,
automatización, PDC y Master, con la ganancia y el limitador finales. El MIDI se
configura en Ajustes → MIDI y se graba armando una pista de instrumento.

Edirol Orchestra se cargaría por el mismo camino VST2 una vez instalado y
puenteado con yabridge. El host fue probado con ZynAddSubFX y ZynChorus.

## Iconos

Los iconos de la UI viven como maestros SVG en `assets/icons/src/{24,16}/`
(trazo 1.5 px en 24 y 1.25 px redibujado en 16) y se exportan a
`assets/icons/png/{16,20,24,32}/` con Inkscape:

```bash
./packaging/generate-ui-icons.sh
```

El detalle del estilo, los gates de calidad y la tabla de tamaños están en
[`assets/icons/src/README.md`](assets/icons/src/README.md) y en
[`docs/ui-redesign-plan.md`](docs/ui-redesign-plan.md) §11.

El logo de marca es la excepción: `assets/icons/png/logo.png` (junto a
`assets/icons/logo.svg`) es intocable y no lo genera el script de iconos de UI.
Los iconos de la aplicación (Linux, Windows, macOS y favicon) se generan aparte
desde [`assets/branding/klyntone-icon.svg`](assets/branding/klyntone-icon.svg)
con `./packaging/generate-icons.sh`.

La UI embebe los PNG en el binario y los tiñe según el tema; no depende de
Inkscape en tiempo de ejecución. Los botones tienen base, hover, estado
presionado, estado activo y tooltips; cada barra usa un tamaño uniforme.

## Empaquetado

Arch/Manjaro/CachyOS:

```bash
makepkg -si
```

El `PKGBUILD` está en la raíz y compila con `cargo build --release --locked`.
También compila los plugins **Klyntone Orchestra**, **Klyntone NOCTYRA** y
**Klyntone Fracture** y los instala en `/usr/lib/vst3/Klyntone Orchestra.vst3`,
`/usr/lib/vst3/Klyntone Noctyra.vst3` y
`/usr/lib/vst3/Klyntone Fracture.vst3`. Orchestra requiere `sfizz-lib` y
`pugixml`; NOCTYRA y Fracture no tienen dependencias de audio externas.

Instalación sin sudo (app + los tres plugins en `~/.local/bin` y `~/.vst3`):

```bash
./scripts/install-user.sh
```

AppImage/AppDir:

```bash
./packaging/build-appimage.sh
```

Crea `packaging/Klyntone.AppDir`; si `appimagetool` está instalado, genera el
`.AppImage`. El AppDir incluye los bundles VST3 de Orchestra, NOCTYRA y Fracture
en `usr/lib/klyntone/plugins/` y el helper
`usr/lib/klyntone/plugins/install-vst3.sh`, que copia los tres a `~/.vst3`. El
AppDir todavía no bundlea todas las bibliotecas del sistema.

Los iconos de la app (Linux, Windows, macOS y favicon) se generan desde
[`assets/branding/klyntone-icon.svg`](assets/branding/klyntone-icon.svg) con:

```bash
./packaging/generate-icons.sh
```

Los tamaños y archivos incluidos están documentados en
[`packaging/icons/README.md`](packaging/icons/README.md).

Windows x64 (app, DLLs de FFmpeg, herramientas `ffmpeg.exe`/`rubberband.exe`, plugins VST3 propios, instalador `.msi` con WiX v4 y `.zip` portable en `packaging/windows/out/`):

```powershell
# Compilar solo los bundles VST3 (descarga libsfizz 1.2.3 automáticamente)
pwsh -NoProfile -File packaging/windows/build-plugins.ps1

# Build completo: app + dependencias + plugins + MSI + zip portable
pwsh -NoProfile -File packaging/windows/build-installer.ps1
```

La documentación completa de empaquetado, parámetros y verificación en Windows está en [`packaging/windows/README.md`](packaging/windows/README.md).

## Tests

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Licencia

GPL-3.0-or-later. Ver [`LICENSE`](LICENSE) y
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md).
