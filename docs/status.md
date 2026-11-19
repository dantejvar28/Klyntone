# Estado del proyecto

Actualizado: 2026-11-17

## Resumen

Klyntone ya cubre el flujo principal completo: importar video/audio, editar en
timeline, grabar, procesar, reproducir con video sincronizado y exportar audio o
video. Los plugins VST3/VST2 funcionan como procesamiento offline y como cadena
maestra en tiempo real. La grabación, el sample editor, el piano roll y las
herramientas de restauración están operativos.

## Fases

| Fase | Estado | Detalle |
|---|---|---|
| F0 Fundaciones | ✅ | App, audio, FFmpeg, scanner, VST2/VST3 spikes |
| F1 Timeline | ✅ | Import, peaks, playback, proyecto, export WAV |
| F2 Edición/grabación | ✅ | Rec 1-2 entradas, monitoreo, sample editor, EQ/comp/res/gate |
| F3 Video | ✅ | Filmstrip, monitor embebido, sync, mux y export de audio |
| F4 Plugins | 🚧 | VST3/VST2 offline y master FX; CLAP sin plugin; falta automatización/PDC/track inserts |
| F5 MIDI/VSTi | 🚧 | Piano roll y render VST2 offline; falta grabación MIDI y tiempo real |
| F6 Restauración | 🚧 | Noise reduction, de-hum, de-click, rubberband, loudness; falta reparación espectral |
| F7 Empaquetado | 🚧 | PKGBUILD validado, desktop/icono, AppDir; falta AppImage autocontenido y presets |

## Verificado en esta sesión

- 60 tests de audio (incluye input/monitoreo/grabación y master processor).
- 19+ tests de DSP (EQ, compresión, gate, noise reduction, de-hum, de-click).
- 8 tests de media + time-stretch/loudness.
- 16 tests de VST2 (mock + Zyn real).
- VST3 SPAN carga, procesa, guarda estado y funciona a través de yabridge.
- Master FX en tiempo real: ZynChorus cargado en el callback, reproducción sin
  crash, medidor activo.
- VSTi offline: ZynAddSubFX renderiza un acorde C4/E4/G4/C5 a WAV 48 kHz estéreo
  (pico -16.8 dB).
- Grabación: 3.008 s desde la entrada por defecto, clip añadido a la timeline.
- Sample editor: normalización, fades, EQ, compresor, gate, noise reduction,
  de-hum, de-click, time/pitch y loudness; aplica como nueva versión WAV.
- Export: WAV 9 s 48 kHz estéreo, MP4 H.264 1080p + AAC.
- 160 tests en total (workspace completo), 0 fallos, 6 ignorados.
- Capturas de la UI tomadas en un workspace dedicado y en pantalla completa
  (1920×1080) para que la app se vea entera, sin otras ventanas.
- `cargo clippy --workspace --all-targets -- -D warnings` limpio.
- `cargo fmt --all -- --check` limpio.
- `cargo build --release --locked` y paquete `klyntone-git-0.1.0-1-x86_64.pkg.tar.zst`
  generados.
- Autosave cada 30 s y recuperación desde el menú Archivo (probado con
  `KLYNTONE_AUTOSAVE_SECS=1`).
- Iconos vectoriales de transporte, pistas, logo y volumen (SVG + PNG)
  generados con Inkscape/MCP; reemplazan los glifos de texto. Evidencia:
  `docs/screenshots/icons.png`.
- Rediseño visual inspirado en la referencia de `examples/`: fila de menú
  superior normal, barra de controles con fondo degradado, logo y volumen master
  con degradé, tiempo, BPM, zoom, transporte y medidor; tema más oscuro y
  compacto, cabeceras de pista de 145 px con pan, inspector de 190 px y monitor
  con fondo de cuadros y círculos. Evidencia: `docs/screenshots/ui-modern.png`.
- Control de volumen master interactivo: píldora con degradé azul→cian,
  medidor de picos, arrastre para fijar la ganancia y doble click para volver a
  0 dB; enlazado a `Project.master_gain_db` y al motor de audio.
- Tipografía e iconos de encabezados de pista 30% más grandes (nombre 16 px,
  badges de 26×24 e iconos de 20 px), con fondo degradado tintado por color de
  pista y acento vertical. Los badges son altavoz muteado, auriculares y
  micrófono, exportados desde Inkscape. Evidencia:
  `docs/screenshots/headers.png`.
- Controles de mute/solo/arm, pan, ganancia, snap y zoom con iconos SVG
  generados con Inkscape; se reemplazaron las etiquetas de caracteres C/L/R,
  2/2k y S/M.
- Rail de zoom con iconos de lupa, base visible, topes, handle arrastrable y
  doble click para volver a 80 px/s. La timeline también hace zoom con
  Ctrl+scroll, anclado a la posición del puntero.
- Botones de transporte con base, hover, estado presionado, estado activo y
  tooltips; todos usan el mismo tamaño. Evidencia: `docs/screenshots/ui-hover.png`.
- Export CLI release verificado (WAV 48 kHz estéreo, 9 s).
- **Botón + de pistas**: fijo al pie de la columna de encabezados, con menú de
  audio/instrumento/video/bus, checkbox para insertar después de la seleccionada
  y atajo `Ctrl+T`. El estado vacío ofrece agregar la primera pista.
- **Host LV2**: descubrimiento existente, carga de efectos LV2 en Master FX,
  puertos de audio/control, URID map/unmap y feature `options` para plugins
  como ZynChorus. Probado con `ZynChorus.lv2` en master (render y proceso).
- **Catálogo open source**: ventana `Ayuda > Plugins recomendados`, filtros por
  categoría/formato, detección de plugins instalados, comando `pacman` para
  instalación individual, botón “Instalar todos” y opción de incluir orquestas.
  Evidencia: `docs/screenshots/catalog.png`.
- **Orquestas**: catálogo con VSCO 2 CE (CC0), Sonatina (CC Sampling Plus 1.0)
  y Virtual Playing Orchestra; descarga de VSCO/Sonatina mediante
  `scripts/install_orchestra.sh` y descarga externa de VPO.
- **Empaquetado**: `PKGBUILD` incluye `lilv` como dependencia, script de
  orquestas y `optdepends` para la suite de plugins recomendada.

## Limitaciones conocidas

- Edirol Orchestra no está instalado en el prefix Wine; el camino VST2 está
  probado con ZynAddSubFX/ZynChorus y un mock.
- CLAP compila y tiene probe, pero no hay plugin CLAP instalado para probar.
- LV2 está soportado en Master FX; los inserts LV2 por pista, la persistencia
  de estado y el panel genérico de parámetros siguen pendientes.
- La cadena maestra es en tiempo real; los inserts por pista y la automatización
  de parámetros todavía no están implementados.
- El render VSTi es offline (bounce a audio), no playback MIDI en tiempo real.
  Las orquestas descargadas ya se pueden usar con sfizz, pero el playback
  orquestal en vivo depende de F5.
- La UI de parámetros de plugins es una lista + master rack; falta el panel
  genérico de parámetros y la automatización.
- El render VSTi es offline; no hay entrada MIDI ni transporte MIDI en tiempo real.
- El AppImage todavía no bundlea todas las dependencias del sistema.
- F6: reparación espectral queda pendiente.

## Próximos pasos

1. F4: inserts por pista, panel genérico de parámetros, estado/automatización y
   PDC.
2. F5: entrada MIDI, grabación y transporte en tiempo real a VSTi.
3. F6: reparación espectral.
4. F7: AppImage autocontenido, presets y pulido final.
