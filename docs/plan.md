# Plan de desarrollo

## Visión

Klyntone es un editor de audio multipista para Linux con timeline de video
integrada y host de plugins. El caso de uso principal es editar el audio de un
video, verlo sincronizado dentro del workspace y exportar el resultado.

## Decisiones cerradas

| Decisión | Elección |
|---|---|
| Plataforma | Linux/Arch primero (CachyOS como referencia) |
| Licencia | GPL-3.0-or-later |
| Edición | Timeline no destructiva + editor de muestra tipo Audacity |
| Video | Un video fijo, referencia sincronizada + mux del audio procesado |
| MIDI | Piano roll completo |
| UI | egui + wgpu; monitor de video siempre embebido |
| Plugins | VST3, CLAP, VST2 (VeSTige); Windows vía yabridge |
| Grabación | 1-2 entradas, multipista con monitoreo |
| Video | 1080p por software; proxies/4K después |

## Fuera de alcance para v1

- Cortes, transiciones y composición multicapa de video.
- HDR/10-bit, 4K sin proxies.
- Windows/macOS.
- Colaboración en red.
- VST3 embebido dentro de la ventana en Wayland (se usan ventanas flotantes y
  un panel de parámetros genérico embebido).

## Arquitectura

```
crates/
├── klyntone-core         Modelo, timeline, comandos, undo/redo
├── klyntone-audio        Motor RT, mixer, cpal, grabación, PDC
├── klyntone-dsp          Biquads, EQ, compresor, limiter, gate, procesos
├── klyntone-media        FFmpeg, PCM cache, peaks, frames, export
├── klyntone-plugin       Descubrimiento/cache de plugins
├── klyntone-plugin-vst2  Host VST2 con VeSTige
├── klyntone-ui           Widgets: timeline, monitor de video, tema
└── klyntone-app          Binario, ventana, ajustes, integración
```

### Hilos

- UI principal: egui/wgpu.
- Audio callback: mezcla RT-safe, sin locks ni allocations.
- Decode de video: workers con caché de frames.
- Peaks/thumbnails: trabajos en background.
- Scanner de plugins: subproceso aislado.
- Grabación: writer thread a disco.
- Export: worker offline.

### Modelo de tiempo

- Muestras a la tasa del proyecto como unidad canónica.
- Segundos `f64` en la UI.
- PTS racionales para video.

## Fases

### F0 — Fundaciones (en curso)

- [x] Workspace y crates.
- [x] Modelo de proyecto, clips, tracks, undo/redo.
- [x] DSP básico (EQ, compresor, limiter, gate, procesos).
- [x] Motor de audio cpal y mixer.
- [x] Media FFmpeg: decode, frames, peaks, WAV.
- [x] Scanner de plugins.
- [x] Host VST2 con mock.
- [x] App shell con layout fijo y monitor de video embebido.
- [x] Spikes de VST3/CLAP y yabridge.
- [x] Criterios de aceptación y mediciones.

### F1 — Timeline y reproducción

- [x] Botón `+` fijo en encabezados para agregar pistas (audio/instrumento/video/bus) y `Ctrl+T`.
- [x] Importación de audio y video.
- [x] Peaks y waveforms.
- [x] Timeline con zoom, scroll, playhead, selección.
- [x] Reproducción multipista desde snapshots.
- [x] Guardar/cargar proyecto.
- [x] Export WAV.

### F2 — Edición y grabación

- [x] Split, trim, mover, fades, snap, undo/redo.
- [x] Grabación 1-2 entradas con monitoreo.
- [x] EQ/compresor/gate.
- [x] Sample editor básico.

### F3 — Video integrado

- [x] Pista de video y filmstrip.
- [x] Monitor embebido configurable.
- [x] Sync A/V con reloj de audio.
- [x] Mux video + audio y export de audio solo.

### F4 — Plugins (parcial)

- [x] VST3/CLAP. VST3 verificado; CLAP compila pero no hay plugin instalado.
- [x] VST2 (Edirol Orchestra y otros). Host verificado con Zyn; Edirol no instalado.
- [x] Host LV2 en Master FX (ZynChorus verificado) con URID/options.
- [x] Catálogo de plugins open source con instalación por paquetes y “Instalar todos”.
- [ ] Inserts LV2 por pista, parámetros, estado, automatización, PDC.
- [ ] Panel genérico embebido y editores nativos.

### F5 — MIDI y VSTi (parcial)

- [x] Instrument tracks, piano roll.
- [x] Catálogo/descarga de VSCO 2 CE, Sonatina y VPO; sfizz recomendado.
- [ ] Plantilla/demo orquestal y playback MIDI en tiempo real.
- [ ] Entrada MIDI, grabación, cuantización.
- [ ] Transporte a plugins.

### F6 — Restauración y avanzado (parcial)

- [x] Reducción de ruido, de-hum, de-click.
- [ ] Reparación espectral.
- [x] Time-stretch/pitch con Rubber Band.
- [x] Loudness EBU R128 (ffmpeg loudnorm).

### F7 — Empaquetado (en curso)

- [x] PKGBUILD/AppImage. PKGBUILD validado; AppDir/script AppImage (falta appimagetool).
- [x] `optdepends` de la suite open source, `lilv` en depends y script de orquestas instalado.
- [x] Integración yabridge (scanner + VST3 SPAN).
- [~] Recuperación de crash, presets, pulido. Autosave/recovery hecho; presets pendientes.
