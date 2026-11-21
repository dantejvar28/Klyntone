# Estado del proyecto

Actualizado: 2026-11-20

## Resumen

Klyntone ya cubre el flujo principal completo: importar video/audio, editar en
timeline, grabar, procesar, reproducir con video sincronizado y exportar audio o
video. El mixer tiene racks por pista, buses y Master; los 26 efectos built-in y
los plugins VST2/VST3/LV2 procesan en tiempo real. VST2/VST3 pueden abrir su
editor nativo sobre la instancia que está sonando, y las pistas de instrumento
reproducen clips MIDI con VSTi. La grabación, el sample editor, el piano roll y
las herramientas de restauración están operativos.

## Fases

| Fase | Estado | Detalle |
|---|---|---|
| F0 Fundaciones | ✅ | App, audio, FFmpeg, scanner, VST2/VST3 spikes |
| F1 Timeline | ✅ | Import, peaks, playback, proyecto, export WAV |
| F2 Edición/grabación | ✅ | Rec 1-2 entradas, monitoreo, sample editor, EQ/comp/res/gate |
| F3 Video | ✅ | Filmstrip, monitor embebido, sync, mux y export de audio |
| F4 Plugins | ✅ | Racks, VST2/VST3/LV2, editores nativos flotantes, estado, panel genérico, automatización y PDC |
| F5 MIDI/VSTi | 🚧 | Piano roll, playback VST2/VST3, entrada ALSA, grabación y cuantización; falta clock/transporte MIDI |
| F6 Restauración | 🚧 | Noise reduction, de-hum, de-click, reparación espectral offline, rubberband y loudness |
| F7 Empaquetado | 🚧 | PKGBUILD validado, desktop/icono, AppDir; falta AppImage autocontenido |

## Verificado en esta sesión

- 260 tests del workspace, 0 fallos, 6 ignorados.
- 55 tests de DSP que cubren los 26 efectos built-in (P0/P1/P2), silencio,
  valores extremos, NaN, latencias y comportamiento de cada familia.
- 8 tests de media + time-stretch/loudness.
- 16 tests de VST2 (mock + Zyn real).
- VST3 SPAN carga, procesa, guarda estado y funciona a través de yabridge.
- Inserts por pista, buses y Master en tiempo real: cadenas built-in y
  VST2/VST3/LV2, routing con detección de ciclos y medidores por canal.
- Editores nativos: SPAN VST3 (yabridge) abre su GUI X11 y comparte la instancia
  que procesa audio. Evidencia: `docs/screenshots/native-editor-vst3.png`.
- Panel genérico de parámetros: VST2/VST3/LV2 exponen sus controles como perillas,
  se aplican en vivo y se guardan en `EffectSlot.params`. Evidencia:
  `docs/screenshots/generic-parameters.png`.
- VST2 nativo implementado con ventana X11 propia; ZynChorus no declara editor,
  por lo que la ruta visual se validó con VST3.
- Bounce VSTi: ZynAddSubFX renderiza un acorde C4/E4/G4/C5 a WAV 48 kHz estéreo
  (pico -16.8 dB); el mismo instrumento también suena en tiempo real.
- Grabación: 3.008 s desde la entrada por defecto, clip añadido a la timeline.
- Sample editor: normalización, fades, EQ, compresor, gate, noise reduction,
  de-hum, de-click, time/pitch y loudness; aplica como nueva versión WAV.
- Export: WAV 9 s 48 kHz estéreo, MP4 H.264 1080p + AAC. El render offline usa
  el mismo `ProjectProcessor` que el playback (inserts, buses, VSTi y Master).
- Export verificado con proyecto built-in, con ZynChorus VST2 y con ZynAddSubFX
  VSTi (WAV con señal no silenciosa).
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
- **Rack de mezcla**: inserts por pista (built-in y VST2/VST3/LV2), buses con
  routing y detección de ciclos, strip Master con medidor e inserts. El audio
  del proyecto se renderiza por pista antes de sumar al bus/master y cada canal
  publica su medidor de picos. Evidencia: `docs/screenshots/mixer.png`.
- **Efectos nativos P0**: EQ paramétrico, compresor, limiter, gate, reverb,
  delay, saturación, distorsión, chorus, flanger, phaser, gain, spectrum y
  meter. UI con perillas virtuales, bypass, reset y parámetros en vivo.
  Evidencia: `docs/screenshots/fx-knobs.png`.
- **Efectos nativos P1/P2**: de-esser, stereo imager, tremolo/auto-pan,
  bitcrusher, pitch shifter, time stretch, noise reduction, tuner, spectral
  repair, amp sim, formant shifter y de-click, con latencias declaradas y
  parámetros propios.
- **Analizadores**: spectrum en vivo, peak/RMS/LUFS y tuner dentro del editor
  de cada efecto. Evidencia: `docs/screenshots/analyzer.png`.
- **Instrumentos en tiempo real**: playback VST2/VST3 con envío MIDI por bloque,
  programa inicial, preview MIDI en vivo y bounce offline; ZynAddSubFX verificado.
- **Entrada MIDI**: motor ALSA sequencer con lista de puertos, preview al
  instrumento seleccionado/armado, grabación de clips y cuantización. Probado de
  punta a punta con `Midi Through`: nota C4 grabada en un clip MIDI. Evidencia:
  `docs/screenshots/midi-recording.png`.
- **Automatización**: lanes por parámetro, gain/pan de pista y bus con editor de
  curvas, puntos arrastrables y actualización en vivo sin reconstruir el motor.
  Evidencia: `docs/screenshots/automation.png`.
- **PDC**: latencia declarada por insert/instrumento, delay lines por nodo para
  alinear pistas y buses, latencia total reportada y recorte del render offline.
- **Estado de plugins**: sidecars con magic/versión/checksum y escritura atómica;
  VST2 chunks/programa/parámetros, VST3 `save_state`, LV2 controles + estado lilv.
  Se guardan al guardar/autoguardar/salir y se restauran al abrir el proyecto.
- **Presets de usuario**: guardar/cargar presets built-in en JSON y estados de
  plugins externos como sidecars. Evidencia: `docs/screenshots/presets.png`.
- **Ventanas de plugins**: editores X11 con hint `_NET_WM_WINDOW_TYPE_DIALOG`,
  `WM_TRANSIENT_FOR`, clase común y fallback de flotado en Hyprland. Verificado
  con SPAN VST3: abre flotante y centrado. Evidencia:
  `docs/screenshots/native-editor-vst3.png`.
- **Apertura segura de VST2**: los editores yabridge se abren en un hilo aparte y
  el callback de audio usa `try_lock`, así un diálogo modal de Wine no congela
  la UI ni detiene el motor.
- **Piano roll**: modo dock inferior y flotante; tabs Video/Piano roll
  mutuamente excluyentes, altura y geometría flotante persistidas, layout estable
  al hacer hover y botón de cuantización. Evidencia:
  `docs/screenshots/piano-roll-dock.png`.
- **Calidad**: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings` y
  `cargo test --workspace` limpios tras la integración.
- **Botón + de pistas**: fijo al pie de la columna de encabezados, con menú de
  audio/instrumento/video/bus, checkbox para insertar después de la seleccionada
  y atajo `Ctrl+T`. El estado vacío ofrece agregar la primera pista.
- **Host LV2**: descubrimiento existente, carga de efectos LV2 en racks de
  pista, buses y Master FX, puertos de audio/control, URID map/unmap y feature
  `options` para plugins como ZynChorus. Probado con `ZynChorus.lv2` en master y
  como insert, con panel genérico de 10 controles editables en vivo.
- **Catálogo open source**: ventana `Ayuda > Plugins recomendados`, filtros por
  categoría/formato, detección de plugins instalados, comando `pacman` para
  instalación individual, botón “Instalar todos” y opción de incluir orquestas.
  Evidencia: `docs/screenshots/catalog.png`.
- **Orquestas**: catálogo con VSCO 2 CE (CC0), Sonatina (CC Sampling Plus 1.0)
  y Virtual Playing Orchestra; descarga de VSCO/Sonatina mediante
  `scripts/install_orchestra.sh` y descarga externa de VPO.
- **Empaquetado**: `PKGBUILD` incluye `lilv` como dependencia, script de
  orquestas y `optdepends` para yabridge, Wine y la suite de plugins recomendada.
- **Puente Windows VST**: ventana integrada que detecta yabridge/Wine, permite
  instalar dependencias con `pkexec`, agregar carpetas, sincronizar wrappers,
  elegir el prefijo Wine y reescanear. Se instalaron 10 plugins Windows de la
  carpeta del usuario: SPAN VST3, Zebralette, Zebra2, ZRev, Zebrify, LABS, BBC
  Symphony Orchestra, SINE Player, Serenity 2 Lite y Moduless 2. Los plugins de
  contenido necesitan sus librerías; los de 32 bits necesitan wine32.
  Evidencia: `docs/screenshots/windows-bridge.png`.

## Limitaciones conocidas

- Edirol Orchestra no está instalado en el prefix Wine; el camino VST2 está
  probado con ZynAddSubFX/ZynChorus, un mock y plugins Windows vía yabridge.
- Los VST de Windows de 32 bits (Art Pyrite, Moduless 2) requieren `wine32`
  multilib; los plugins de contenido (BBC/LABS/SINE/Serenity) cargan pero
  necesitan sus librerías de samples instaladas para producir audio.
- CLAP compila y tiene probe, pero no hay plugin CLAP instalado para probar.
- LV2 está soportado en Master FX y en racks de pista/bus; su estado guarda
  controles y estado lilv, pero no copia archivos externos del plugin al proyecto.
- Los editores nativos VST2 usan X11/XWayland; un plugin sin `effFlagsHasEditor`
  no tiene ventana y cae al panel genérico. La ventana VST2 se validó con el
  plugin mock de la suite de tests; no hay un VST2 comercial con GUI instalado.
- El panel genérico de VST2 usa valores normalizados 0..1 porque el wrapper no
  expone rangos con unidades. La automatización de VST2/LV2 se aplica por bloque,
  no sample-accurate.
- Time Stretch, Spectral Repair y De-Click son inserts orientados a bloques:
  procesan audio real y declaran su latencia, pero no son un estiramiento
  continuo ni una reparación espectral con contexto futuro arbitrario.
- El tuner devuelve nombres de nota sin octava y analiza una suma mono.
- El AppImage todavía no bundlea todas las dependencias del sistema.
- La entrada MIDI usa ALSA sequencer; no hay JACK MIDI, reconexión automática por
  hot-unplug ni clock/transporte MIDI. El preview en vivo suena mientras el
  transporte está reproduciendo.
- La compensación de latencia cubre inserts, buses, instrumentos y Master; la
  latencia de entrada de grabación sigue siendo un ajuste manual.

## Próximos pasos

1. F4: automatización sample-accurate y automatización de transporte.
2. F5: clock/transporte MIDI y JACK.
3. F7: AppImage autocontenido y pulido final.
4. Validar el editor nativo VST2 con un plugin que declare GUI.
