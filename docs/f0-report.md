# Reporte F0 + F1

Fecha: 2026-11-17
Entorno: CachyOS, kernel 7.3, Rust 1.100, FFmpeg 9.0.2, Wayland (Hyprland),
NVIDIA GTX 1650, PipeWire 1.6.11.

## F0 — Fundaciones

### Verificado

- La app abre en Wayland con eframe/wgpu.
- Motor de audio cpal a 48 kHz, 2 canales, buffer 256, formato F32.
- Monitor de video embebido en el workspace (panel inferior configurable).
- Video 1080p decodificado y mostrado a 960×540 en el monitor.
- Prueba VST3 con SPAN a través de yabridge:
  - nombre/vendor: SPAN / Voxengo
  - 3 parámetros, estado de 1105 bytes, render offline correcto.
- Prueba VST2:
  - 11 tests con plugin mock C/VeSTige.
  - 5 tests unitarios de host.
  - Prueba real con `ZynChorus.so` y `ZynAddSubFX.so`.
- 40 tests del motor de audio.
- 12 tests de media (incluye frame 1080p H.264 y mux AAC).
- 14 tests del scanner de plugins.
- `cargo clippy --workspace --all-targets -- -D warnings` limpio.
- `cargo fmt --all -- --check` limpio.

### Evidencia

- `docs/screenshots/f0-video-monitor.png`
- `cargo run -p klyntone-audio --example smoke`:
  - `status: 48000 Hz, 2 ch, 512 buffer`
  - `tone peak=(0.24999999, 0.24999999)`
  - `clip peak=(0.03278048, 0.022157332) playing=true pos=11776 errors=0`
- `cargo test -p klyntone-plugin-vst2 --test real_plugins -- --ignored --nocapture`
- `klyntone-vst3-probe` contra `/home/daniel/.vst3/yabridge/SPAN.vst3`.

## F1 — Timeline y reproducción

### Verificado

- Importación de audio WAV/MP3/FLAC y decodificación a la tasa del proyecto.
- Peaks multiresolución y waveform en la timeline.
- Tres pistas de audio con clips en posiciones distintas.
- Playback multipista desde snapshots atómicos.
- Playhead, auto-scroll, zoom, snap, selección, movimiento y recorte de clips.
- Undo/redo por snapshots.
- Guardar/cargar proyecto JSON versionado.
- Export WAV del mix completo.
- Proyecto demo con video + audio abierto desde CLI.

### Evidencia

- `docs/screenshots/f1-playback.png` (timecode 00:00:03.045, playhead y medidor activos).
- `cargo test --workspace` (todos los tests en verde).
- `cargo run -p klyntone-app -- --play /tmp/klyntone-audio-demo.klyntone`.

## Limitaciones conocidas

- Edirol Orchestra VST2 no está instalado en el prefix de Wine; el host VST2 se
  probó con plugins nativos Zyn y un mock.
- Las GUIs nativas de plugins en Wayland se abren como ventanas flotantes.
  El panel genérico de parámetros embebido es parte de F4.
- La decodificación de video para el monitor es síncrona en el hilo de UI.
  F3 la mueve a un worker con caché de frames.
- La grabación se está implementando en F2.
- El sample editor ya tiene normalizar, amplificar, fades, reverse, invertir,
  DC, EQ, compresor, cortar/copiar/pegar/borrar y undo/redo; falta integrarlo
  visualmente en el flujo de la app y probarlo con audio real.

## Siguiente

F2:
- grabación 1-2 entradas con monitoreo y WAV,
- sample editor integrado y aplicado como nueva versión,
- probar edición de un podcast con EQ/compresión,
- medición de latencia.

## F2 — Edición, grabación y procesamiento

### Verificado

- Grabación end-to-end desde la app:
  - entrada por defecto 48 kHz / 2 canales / buffer 256,
  - salida reiniciada con monitoreo,
  - 3.008 s grabados y añadidos como clip en la pista seleccionada,
  - archivo WAV 32-bit float.
- Monitoreo por software: `monitoring=true` en el motor de salida; el ejemplo
  `monitor_smoke` del crate de audio verificó input→monitor→output→record.
- Sample editor:
  - normalizar, amplificar, fades, reverse, invertir, DC, EQ, compresor y gate,
  - cortar/copiar/pegar/borrar con undo/redo,
  - selección por frames y zoom,
  - “Aplicar” crea una nueva versión WAV y actualiza el clip.
  - Verificado: `sample-*.wav` de 1.92 MB, 48 kHz, 2 canales.
- 60 tests del motor de audio (incluye input/monitoreo/grabación y master processor).
- 6 tests del sample editor (incluye time-stretch).
- 19 tests de DSP y 2 tests de piano roll.

### Evidencia

- `docs/screenshots/f2-recording.png`
- `docs/screenshots/f2-sample-editor.png`
- `cargo run -p klyntone-audio --example monitor_smoke`

## F3 — Video integrado

### Verificado

- Pista de video con filmstrip de 8 miniaturas.
- Monitor embebido configurable (abajo/arriba/izquierda/derecha/oculto).
- Preview asíncrono con worker y caché de frame; la UI no se bloquea.
- Sync con el reloj de audio (playhead), auto-scroll y actualización cada 1/8 s.
- Export de audio solo: WAV 48 kHz estéreo, 9.0 s.
- Export de video: MP4 H.264 1920×1080 + AAC 48 kHz estéreo.
- Comandos verificados:
  - `klyntone --project /tmp/klyntone-audio-demo.klyntone --export-audio /tmp/klyntone-export.wav`
  - `klyntone --project /tmp/klyntone-demo.klyntone --export-video /tmp/klyntone-export.mp4`
  - `ffprobe` confirma H.264/AAC.

### Evidencia

- `docs/screenshots/f3-video-preview.png`
- `ffprobe` sobre `/tmp/klyntone-export.mp4` y `.wav`.
