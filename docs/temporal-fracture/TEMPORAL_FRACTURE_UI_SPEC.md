# Fracture — Especificación de UI

**Producto:** Klyntone Fracture  
**Documento:** especificación visual, de interacción y de contratos UI↔audio  
**Fuente de verdad:** `TEMPORAL_FRACTURE_ARCHITECTURE.md` §7 (contrato de 133 IDs), §8.7 (SharedState), §10 (UI)  
**Base de widgets:** `plugins/klyntone-plugin-common` (egui 0.37)  
**Canvas de referencia:** 1280 × 800 lógicos  
**Estado:** previa a implementación; no define código final  
**Alcance:** este documento **no** modifica archivos existentes ni implementa código.

---

## 0. Resumen y decisiones de diseño

Fracture se presenta como una **consola cinematográfica de tiempo
fracturado**: superficies oscuras, un campo temporal vivo, tipografía técnica y
un acento de fractura reservado para lo que se rompe. La UI no copia la
disposición de NOCTYRA ni de la DAW: comparte tokens, widgets y disciplina de
accesibilidad, pero organiza la información alrededor de **seis motores**
(DF, CR, CA, PT, TM, TC) y de una cadena de salida.

Decisiones que este documento fija:

1. **Canvas 1280 × 800**, no 1100 × 700. Se justifica en §2.1: 12 controles de
   performance en la rail y un visualizador temporal legible no entran en
   1100 × 700 sin scroll o sin reducir el campo por debajo de 320 × 160.
2. **Siete páginas**: MAIN, FRACTURE, RESONANCE, ATMOSPHERE, TRANSIENT,
   TEMPORAL (con sub-tabs MOD / COLLAPSE) y OUTPUT. La página COLLAPSE de §10.3
   se integra como sub-tab de TEMPORAL para no duplicar el reloj y el editor de
   pasos.
3. **Cero IDs nuevos.** Los 133 IDs de §7 se distribuyen sin huérfanos; el
   apéndice A prueba la cobertura. La rail muestra **12 controles** (6 macros
   reales + 6 controles de performance ya existentes), no 12 parámetros
   `macro_*` inexistentes.
4. **Escalado por transformación de capa**, nunca `set_zoom_factor`. Se replica
   el patrón de NOCTYRA (`TSTransform` + `set_transform_layer`) para que dibujo
   y hit-testing compartan la misma matriz.
5. **Visualizadores derivados de parámetros/atomics**, no de buffers de audio.
   No bloquean el hilo de audio, no alocan por frame y se apagan si la ventana
   no es visible.
6. **La UI no inventa estado musical.** Todo valor que suena es un parámetro de
   §7 o telemetría de `SharedState`. Lo único que vive solo en UI es navegación,
   búsqueda de presets, A/B, undo de acciones destructivas y preferencias de
   accesibilidad.

---

## 1. Concepto visual

### 1.1 Idea rectora: "el tiempo se rompe, no se decora"

La metáfora no es un synthwave de sol y palmeras ni un panel de laboratorio. Es
**material cinematográfico que se agrieta y se recompone**: una línea temporal
principal (cian) que en algún punto se desplaza, se duplica y se congela
(magenta/violeta/ámbar). La fractura se expresa con geometría, no con ruido
visual:

- una **línea base** continua que representa el presente;
- una **copia desplazada** de esa línea, con quiebres suaves, que representa la
  señal fracturada;
- un **anillo de colapso** que se detiene cuando `tc_freeze` está activo;
- **marcas de evento** (note-on, paso de secuenciador) como ticks verticales
  finos.

La UI debe sentirse sofisticada y quieta en reposo. El movimiento ocurre en los
visualizadores y en los medidores, no en el chrome.

### 1.2 Paleta

Se usa exclusivamente la paleta de `klyntone-plugin-common::theme::palette`. No
se agregan colores hardcodeados al editor. El acento propio de Fracture se
construye con `Accent::new` y se documenta en `design/README.md`:

```text
accent::FRACTURE = Accent::new(
    palette::VIOLET,        // #7C4DFF base
    palette::MAGENTA_DARK,  // #7A2E9E dark
    palette::PINK_LIGHT,    // #FFD1F2 light
)
```

Asignación semántica por motor (el color nunca es el único indicador; siempre
hay texto, forma o posición):

| Rol | Token | Uso |
| --- | --- | --- |
| Fondo / ventana | `BG` `#0B0714` | Canvas y letterbox |
| Superficie de panel | `PANEL` / gradiente `PANEL_TOP`→`PANEL_BOTTOM` | Cards |
| Pozos de visualización | `WELL` `#0B0616` | Scopes, step editor, preset well |
| Texto primario | `TEXT` `#E8F7FA` | Etiquetas y valores |
| Texto secundario | `MUTED` `#7FA3B8` | Unidades, hints |
| DF / fuente | `CYAN` `#22D3EE` | Scope principal, acento de FRACTURE |
| CR / cuerpo | `MAGENTA` `#C04CF0` | Barras modales, acento de RESONANCE |
| CA / aire | `VIOLET` `#7C4DFF` | Espectro y washes (nunca texto) |
| PT / ataque | `AMBER` `#DC9E4C` | Envolvente de transient, aftertouch |
| TC / colapso | `PINK` `#FF5CA8` | Anillo de freeze, pulso |
| Fractura | `accent::FRACTURE` | Copia fracturada, grietas, selección de página |
| Éxito / error / warning | `SUCCESS` / `DANGER` / `AMBER` | Badges y estados |
| Foco | `CYAN` | Anillo de 2 px, siempre cian |

Reglas duras:

- `VIOLET` y `DIM` **no** se usan para texto normal (contraste 4.0:1 y 3.8:1).
- El foco es siempre **cian**; magenta nunca significa foco.
- El estado seleccionado agrega **barra superior de 2 px + relleno**, no solo
  color.
- El glow son **dos trazos translúcidos**, nunca blur y nunca detrás de texto.

### 1.3 Tipografía

Se usan las familias embebidas por el tema común. No se carga ninguna fuente
nueva.

| Rol | Helper | Tamaño / peso | Ejemplo |
| --- | --- | --- | --- |
| Wordmark | `font_wordmark` | 22 px | `FRACTURE` |
| Título de página | `font_ui_semibold` | 12 px | `FRACTURE` |
| Título de card | `font_ui_semibold` | 10.5–11 px | `SOURCE` |
| Etiqueta de parámetro | `font_data` | 7 px, mayúsculas | `FRACTURE` |
| Valor | `font_data` | 8.5 px | `0.42` / `−6.0 dB` |
| Valor grande | `font_data_medium` | 16 px | `04 / 16` voces |
| HUD / meta | `font_data` | 7 px | `DF · SOURCE` |
| Key label | `font_data` | 6.5 px | `C3` |

Los valores en vivo (dB, Hz, ms, CPU, aftertouch, tiempo) son siempre
monoespaciados para que los dígitos no desplacen el layout.

### 1.4 Radios, bordes y grid

Se reutilizan los tokens:

```text
radius::PANEL   = 8    cards, popovers, preset browser
radius::CONTROL = 6    botones, chips, segmented
radius::WELL    = 4    displays, step cells, knob wells
radius::PILL    = 255  tags, LEDs virtuales, ribbon handle

spacing: XS 4 · SM 8 · MD 12 · LG 16 · XL 24
grid: 4 px; todo layout nuevo cae en múltiplo de 4
```

Bordes: 1 px `LINE` en reposo; 1 px del acento al hover/selección; anillo de
foco de 2 px `CYAN` con 1 px de separación.

### 1.5 Glow, scanlines y texturas

- **Glow:** halo de 5 px al 30 % + trazo nítido de 2–3 px. En cards, tres
  trazos expandidos a ≤ 30 % alpha, por fuera del borde.
- **Scanlines:** solo dentro de pozos de visualización (`WELL`), líneas
  horizontales de 1 px cada 4 px con alpha 8–12. Son estáticas; no scrollean y
  no usan RNG por frame. Se desactivan con *reduced motion*.
- **Grietas abstractas:** 3–5 polilíneas finas (1 px, alpha 40) con quiebres de
  2–6 px, precalculadas una vez a partir de una semilla constante y dibujadas
  con `Shape::line`. No son imágenes ni texturas raster.
- **Grano:** opcional y estático (patrón const de 8 × 8), alpha ≤ 6, solo en el
  fondo del canvas. Se apaga en *reduced motion* y en el modo compacto.
- **Sin assets:** prohibido PNG/JPG/SVG de fondo, logos de terceros o capturas.
  Todo es vectorial, igual que la boundary de `klyntone-plugin-common` §9.

### 1.6 Animación

| Elemento | Duración / tasa | Nota |
| --- | --- | --- |
| Hover / focus / selección | 120 ms (`animation_time`) | Token del tema |
| Cambio de página | 120 ms crossfade de opacidad | Sin desplazamiento |
| LEDs de voz | 80 ms attack, 300 ms release | Solo opacidad |
| Medidores | 20 px/s de caída de peak | Igual que `StereoMeter` |
| Visualizadores | 20–30 fps (33–50 ms) | Se detienen si no son visibles |
| Ribbon / trail | 300 ms de desvanecimiento | Igual que el widget común |
| Freeze ring | Sin animación continua; solo transición de estado | El anillo "se detiene" |

**Reduced motion** es una preferencia de UI (no un parámetro de audio), accesible
desde el menú de la rueda dentada del header. Desactiva halos animados,
scanlines, grano y el crossfade de página; los visualizadores siguen a 10 fps
con formas estáticas. No altera el audio.

---

## 2. Layout 1280 × 800

### 2.1 Por qué 1280 × 800 y no 1100 × 700

`klyntone-plugin-common` propone 1100 × 700 para NOCTYRA. Fracture necesita más
ancho y algo más de alto por tres razones concretas:

1. **Rail de 12 controles.** 2 columnas × 6 filas de knobs de 52 px con etiqueta
   y valor ocupan 208 × 568 px. En 1100 de ancho, la rail de 224 px deja 844 px
   de página; el visualizador temporal cae por debajo de 320 px y el scope de 2
   ciclos se vuelve ilegible.
2. **Visualizador temporal como elemento central.** MAIN necesita un campo de
   ~356 × 240 px para mostrar forma de onda, anillo de colapso y ticks de evento
   sin amontonarlos.
3. **Footer completo.** Keyboard de 2 octavas (14 teclas blancas), 16 LEDs de
   voz, 16 barras de aftertouch y medidor estéreo no entran en 700 de alto sin
   recortar el footer o reducir el teclado por debajo de 72 px.

1280 × 800 conserva la relación 16:10, es múltiplo de 4 y deja 64 px de header +
112 px de footer + 624 px de cuerpo. El mínimo sigue siendo **1000 × 640** y el
máximo **1920 × 1200** (§3.5 de la arquitectura).

No se cambia `spacing::WINDOW_W/H` de `klyntone-plugin-common`. El editor define
constantes locales:

```text
DESIGN_W = 1280.0
DESIGN_H = 800.0
MIN_W    = 1000.0
MIN_H    = 640.0
```

### 2.2 Zonas del canvas

```text
┌──────────────────────────────────────────────────────────────────────────────┐ y=0
│ HEADER                                                              1280×64  │
├──────────────┬───────────────────────────────────────────────────────────────┤ y=64
│ MACRO RAIL   │ PAGE                                                          │
│ 224×624      │ 1024×624                                                      │
│ x=16..240    │ x=252..1276                                                   │
│              │                                                               │
│              │                                                               │
├──────────────┴───────────────────────────────────────────────────────────────┤ y=688
│ FOOTER                                                              1280×112 │
└──────────────────────────────────────────────────────────────────────────────┘ y=800
```

| Zona | Rect | Contenido |
| --- | --- | --- |
| Header | `0, 0, 1280 × 64` | Marca, preset, prev/next, categoría, SYNC/BPM, CPU, voces, MPE, A/B, ADV, settings |
| Rail | `16, 80, 224 × 600` | 12 knobs (2 × 6), label de banco, ribbon de colapso al pie |
| Página | `252, 80, 1024 × 600` | Título, tabs internos, cards, visualizador, hints |
| Footer | `0, 688, 1280 × 112` | Keyboard 2 octavas, 16 LEDs, 16 AT bars, meter L/R, latencia |

Dentro de la página:

```text
x=252 ─────────────────────────────────────────────── x=1276
  título (24 px) + meta a la derecha
  ┌──────────────────────────────┐  ┌──────────────────────┐
  │ CONTROLES  640 × 520         │  │ VISUALIZADOR 356×520 │
  │ cards apiladas / 2 columnas  │  │ pozo + lecturas      │
  └──────────────────────────────┘  └──────────────────────┘
  gap 16 px
```

### 2.3 Escalado y responsive (sin `set_zoom_factor`)

La UI se autora en puntos lógicos de 1280 × 800. En runtime:

```text
scale = min(viewport.w / 1280, viewport.h / 800).clamp(0.05, 4.0)
if scale < 0.78:
    scale = 0.78
    habilitar ScrollArea en ambos ejes
else:
    centrar y letterboxear con BG
```

Reglas:

1. **Nunca** llamar `egui::Context::set_zoom_factor`. Es global, pelea con el
   `pixels_per_point` del host, altera otras capas y produce desalineación entre
   el dibujo y el puntero. La lección de NOCTYRA es usar una **capa
   transformada**.
2. El canvas vive en `LayerId::new(Order::Middle, Id::unique("fracture-canvas"))`.
3. `ui.ctx().set_transform_layer(layer_id, TSTransform::new(origin, scale))`
   aplica la misma matriz a pintura e interacción.
4. Todo el contenido se construye dentro de un `UiBuilder` con
   `.layer_id(layer_id).max_rect(Rect::from_min_size(Pos2::ZERO, vec2(1280, 800)))`.
5. `ui.set_clip_rect(canvas_rect)` para que el glow no invada el letterbox.
6. Si `scale < 0.78`, no se reduce más el texto: se envuelve el canvas en
   `ScrollArea::both()` con un viewport mínimo de 1000 × 640. El footer sigue
   alcanzable.
7. HiDPI: no hay assets raster; egui re-tesela los vectores. Los snapshots de
   test se generan a 1.0, 1.25 y 2.0 `pixels_per_point`.
8. **Modo compacto** (viewport < 1000 × 640 o altura < 640): se apaga
   `SynthwaveBackdrop`-equivalente (campo decorativo), scanlines y grano; se
   mantiene la disposición y se habilita scroll. No se reflowan controles: un
   solo layout evita dos sistemas de coordenadas.

### 2.4 Grid y espaciado

| Elemento | Valor |
| --- | --- |
| Margen externo del canvas | 16 px |
| Padding interno de card | 12 px |
| Gap entre cards | 8 px (vertical), 16 px (columnas) |
| Altura de header de card | 18 px |
| Gap título → primer control | 8 px |
| Gap entre filas de knobs | 12 px |
| Separación label / knob / valor | 4 px / 2 px |
| Altura de fila de control | 28 px (mínimo hit 24) |
| Ancho de columna de knob | 88 px |
| Altura de slider | 20 px (track 5) |
| Altura de segmented | 26 px |
| Altura de botón | 26 px |
| Altura de chip | 22 px |

---

## 3. Páginas, secciones y navegación

### 3.1 Navegación principal

Siete tabs en una barra horizontal debajo del título de página, alineadas a la
izquierda, con meta a la derecha. La tab activa lleva barra superior de 2 px y
relleno del acento; las inactivas son texto `MUTED`.

```text
MAIN · FRACTURE · RESONANCE · ATMOSPHERE · TRANSIENT · TEMPORAL · OUTPUT
```

- **MAIN** — performance, 12 controles, campo temporal, keyboard.
- **FRACTURE** — Digital Fracture (`df_*`).
- **RESONANCE** — Cinematic Resonance (`cr_*` + `resonator_modes`).
- **ATMOSPHERE** — Cosmic Atmosphere (`ca_*`).
- **TRANSIENT** — Procedural Transient (`pt_*`).
- **TEMPORAL** — Temporal Modulation (`tm_*`, `tm2_*`) y Temporal Collapse
  (`tc_*`) en sub-tabs `MOD` / `COLLAPSE`.
- **OUTPUT** — cadena (`chain_*`, `chorus_*`, `reverb_*`) + master y limiter.

La página es estado de UI (`UiPage`), no parámetro. Se recuerda durante la sesión
del editor; no se serializa en el estado VST3.

Atajos (§10.6, sin cambios):

| Acción | Atajo |
| --- | --- |
| Página siguiente / anterior | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| Página 1..7 | `Ctrl+1`..`Ctrl+7` |
| Sub-tab MOD / COLLAPSE | `Ctrl+Shift+1` / `Ctrl+Shift+2` (solo en TEMPORAL) |
| Preset browser | `Ctrl+P` |
| Preset anterior / siguiente | `[` / `]` |
| Cerrar popover / browser | `Esc` |
| Ajuste fino | `Shift` + drag |
| Reset de control | doble click |
| Foco siguiente / anterior | `Tab` / `Shift+Tab` |
| Ajustar con teclado | flechas; `PageUp/Down` coarse; `Home/End` min/max |
| Panic | `Ctrl+.` |
| A/B | `Ctrl+B` (conmutar), `Ctrl+Shift+B` (copiar A→B) |
| Init | `Ctrl+Shift+I` (con confirmación) |
| Undo de UI | `Ctrl+Z` (solo acciones destructivas de UI) |

No hay atajos de una sola tecla sin foco, salvo `Esc`.

### 3.2 MAIN — performance

**Objetivo:** tocar y entender el instrumento en una sola pantalla.

Controles (IDs exactos):

| Grupo | ID | Control |
| --- | --- | --- |
| Macro 1 | `macro_fracture` | Knob L 78, 0..1, neutral 0.5 |
| Macro 2 | `macro_resonance` | Knob L 78 |
| Macro 3 | `macro_atmosphere` | Knob L 78 |
| Macro 4 | `macro_collapse` | Knob L 78 + ribbon |
| Macro 5 | `macro_motion` | Knob L 78 |
| Macro 6 | `macro_tone` | Knob L 78 |
| Perform 1 | `velocity_sens` | Knob M 52 |
| Perform 2 | `key_track` | Knob M 52 |
| Perform 3 | `aftertouch_vca` | Knob M 52 |
| Perform 4 | `aftertouch_resonance` | Knob M 52 |
| Perform 5 | `aftertouch_collapse` | Knob M 52 |
| Perform 6 | `modwheel_collapse` | Knob M 52 |
| Voz | `voice_mode` | Segmented `POLY / MONO / LEGATO` |
| Voz | `voice_count` | Knob M 52, 1..16, paso 1 |
| Voz | `glide_ms` | Knob M 52, 0..2000 ms, log |
| Voz | `pitch_bend_range` | Knob S 38, 0..24 st |
| Voz | `tuning_ref_hz` | Knob S 38, 415..465 Hz |

**Nota de contrato — "12 macros":** §7 define exactamente **seis** parámetros
`macro_*`. Para no inventar IDs ni romper el conteo de 133, la rail muestra 12
knobs en dos bancos: **MACRO** (los 6 `macro_*`) y **PERFORM** (6 parámetros de
performance ya existentes). El segundo banco no es un offset de macro; se
etiqueta `PERFORM` y su tooltip lo aclara. Si en el futuro se quieren 12 macros
reales, requiere un bump de schema y 6 IDs nuevos (fuera de v1).

Visualizador: **Temporal Field** (ver §6.1).  
Extras: ribbon `TEMPORAL SCRUB` ligado a `macro_collapse` (gesto relativo, retorno
suave al centro en 300 ms); keyboard de audición C3–B4; LEDs de 16 voces; 16
barras de aftertouch; meter L/R.

El ribbon no es pitch bend. Escribe un **delta** sobre `macro_collapse` mientras
se arrastra y vuelve al centro; no compite con la automatización del host porque
solo actúa durante el gesto (pointer down). Etiqueta visible: `TEMPORAL SCRUB`.

### 3.3 FRACTURE — Digital Fracture

Controles (15 IDs):

| Fila | IDs | Presentación |
| --- | --- | --- |
| Fuente | `df_on`, `df_level` | LED toggle + knob L |
| Afinación | `df_pitch`, `df_fine` | Knob L bipolar + Knob M |
| Forma | `df_wave` | Segmented de 6 con glifo: SAW / SQR / PLS / TRI / SIN / FRC |
| Forma | `df_pulse_width` | Knob M (solo activo en PLS; en otras, atenuado pero editable) |
| Fractura | `df_fracture`, `df_fold`, `df_drive` | Knobs L |
| Copia | `df_detune`, `df_phase` | Knobs M |
| Sub | `df_sub_level`, `df_sub_octave` | Knob M + Segmented `−1 / −2` |
| Ruido | `df_noise_level`, `df_noise_color` | Knob M + Segmented `WHITE / PINK` |

Card `SOURCE` (esencial) y card `FRACTURE` (esencial). `SUB / NOISE` y `DRIVE`
van en un disclosure `ADV` dentro de la página, cerrado por defecto.

Visualizador: **DF Scope** (2 ciclos, principal cian, copia fracturada magenta).

### 3.4 RESONANCE — Cinematic Resonance

Controles (14 `cr_*` + `resonator_modes`):

| Fila | IDs |
| --- | --- |
| Cuerpo | `cr_on`, `cr_level`, `cr_pitch` |
| Material | `cr_material` (Segmented 5: STRING / GLASS / METAL / WOOD / STONE) |
| Decaimiento | `cr_decay_s`, `cr_damping`, `cr_brightness` |
| Inarmónico | `cr_inharmonic`, `cr_stretch`, `cr_spread` |
| Excitación | `cr_excitation`, `cr_bow`, `cr_resonance` |
| Tracking | `cr_key_track` |
| Avanzado | `resonator_modes` (4..16; en `ADV`) |

`resonator_modes` es categoría Advanced en §7.10 pero su hogar natural es esta
página. Se muestra en el disclosure `ADV` de RESONANCE y se enlaza desde el
drawer Advanced (sin duplicar el control).

Visualizador: **Modal Bars** (8 o 16 barras de decay ordenadas por frecuencia;
la distribución cambia con el material).

### 3.5 ATMOSPHERE — Cosmic Atmosphere

Controles (13 IDs):

| Fila | IDs |
| --- | --- |
| Capa | `ca_on`, `ca_level`, `ca_pitch` |
| Air voices | `ca_voices` (1..4), `ca_detune`, `ca_spread` |
| Timbre | `ca_formant`, `ca_air`, `ca_noise` |
| Movimiento | `ca_evolution`, `ca_choir`, `ca_octave_mix`, `ca_phase` |

Card `AIR` (esencial: on, level, voices, formant, air, evolution) y card
`VOICE` (detune, spread, noise, choir, octave, phase) en `ADV`.

Visualizador: **CA Spectrum** (espectro suave de air voices y formantes a 20 Hz).

### 3.6 TRANSIENT — Procedural Transient

Controles (9 IDs):

| Fila | IDs |
| --- | --- |
| Ataque | `pt_on`, `pt_character` (Segmented 5: CLICK / STRIKE / BOW / BREATH / SHATTER) |
| Envolvente | `pt_level`, `pt_decay_ms`, `pt_tone` |
| Performance | `pt_velocity`, `pt_random` |
| Ruteo | `pt_resonator_send`, `pt_direct_send` |

Visualizador: **Transient Scope** (envolvente del carácter seleccionado).

### 3.7 TEMPORAL — modulación y colapso

Sub-tabs:

- **MOD** — 18 IDs: `tm_on`, `tm_rate_hz`, `tm_sync`, `tm_division`, `tm_shape`,
  `tm_phase`, `tm_pitch_depth`, `tm_cutoff_depth`, `tm_resonance_depth`,
  `tm_pan_depth`, `tm_collapse_depth`, `tm_chaos`, `tm_step_count`,
  `tm_step_smooth`, `tm_per_voice`, `tm2_rate_hz`, `tm2_shape`, `tm2_depth`.
- **COLLAPSE** — 15 IDs: `tc_on`, `tc_amount`, `tc_freeze`, `tc_freeze_amount`,
  `tc_time`, `tc_feedback`, `tc_diffusion`, `tc_damping`, `tc_pitch_drift`,
  `tc_pitch_quantize`, `tc_pulse_division`, `tc_pulse_depth`, `tc_blur`,
  `tc_mix`, `tc_routing`.

**MOD** layout: LFO1 card (`tm_rate_hz` / `tm_division` según `tm_sync`,
`tm_shape`, `tm_phase`, `tm_pitch_depth`, `tm_cutoff_depth`, `tm_resonance_depth`,
`tm_pan_depth`, `tm_collapse_depth`, `tm_chaos`); Sequencer card (16 celdas,
`tm_step_count`, `tm_step_smooth`, `tm_per_voice`); Drift card (`tm2_rate_hz`,
`tm2_shape`, `tm2_depth`).

**COLLAPSE** layout: Collapse card (`tc_on`, `tc_amount`, `tc_mix`,
`tc_routing`); Freeze card (`tc_freeze`, `tc_freeze_amount`, `tc_time`,
`tc_feedback`, `tc_diffusion`, `tc_damping`); Warp card (`tc_pitch_drift`,
`tc_pitch_quantize`, `tc_pulse_division`, `tc_pulse_depth`, `tc_blur`).

Visualizadores: **LFO/Step Clock** y **Collapse Field** (el anillo se detiene con
`tc_freeze`).

**Nota de contrato — step editor:** los valores de los 16 pasos son
deterministas (`hash(seed + índice)`), **no** parámetros de §7. Por eso el step
editor es **de solo lectura**: muestra la forma generada y resalta el paso
actual. Arrastrar sobre las celdas mueve la fase de audición (estado de UI) y
`tm_step_count` se edita con drag en el borde derecho. Editar valores por paso
requeriría 16 IDs nuevos y un bump de schema; queda fuera de v1.

### 3.8 OUTPUT — cadena, master y limiter

Controles (17 `chain_*` + 4 master = 21 IDs):

| Sección | IDs |
| --- | --- |
| Master | `master_gain`, `master_width`, `limiter_on`, `limiter_ceiling_db` |
| Drive / Tone | `chain_drive`, `chain_tone` |
| EQ | `chain_eq_low_db`, `chain_eq_mid_db`, `chain_eq_high_db` |
| Chorus | `chorus_on`, `chorus_rate`, `chorus_depth`, `chorus_mix` |
| Reverb | `reverb_on`, `reverb_mode`, `reverb_size`, `reverb_decay_s`, `reverb_damping`, `reverb_predelay_ms`, `reverb_mix`, `reverb_width` |

`reverb_mode` es Segmented `PLATE / HALL / GATED`. El resto son knobs/sliders.
La señal se dibuja como un **flow horizontal** de 6 etapas
(`DRIVE → EQ → CHORUS → REVERB → WIDTH → LIMIT`) con bypass tachado cuando
`chorus_on`/`reverb_on`/`limiter_on` están apagados.

Visualizador: **Output Meter** (L/R + correlación) y el flow de cadena.

### 3.9 Drawer ADVANCED y settings

El drawer se abre desde el icono de engranaje del header o `Ctrl+,` (no es una
página). Contiene los 11 IDs Advanced, con `resonator_modes` enlazado:

| Grupo | IDs |
| --- | --- |
| Calidad | `oversample` (1× / 2× / 4×), `quality` (DRAFT / NORMAL / HIGH) |
| Determinismo | `rng_seed`, `phase_random`, `osc_drift` |
| Suavizado | `smoothing_ms`, `dc_block_on` |
| Voces | `voice_steal_mode` (OLDEST / QUIETEST / LOWEST), `mono_retrigger` |
| MIDI | `midi_channel` (OMNI / 1..16) |

`oversample`, `quality`, `rng_seed` y `resonator_modes` muestran un badge
`RESET` y un tooltip que advierte que cambiarlos durante una nota puede producir
un click/reset controlado (§11.5).

Preferencias de UI (no parámetros): `reduced_motion`, `show_tooltips`,
`compact_backdrop`, `keyboard_octave` (C2–C4 de audición). Se guardan solo en la
sesión del editor.

---

## 4. Jerarquía de información

### 4.1 Regla de tres niveles

Cada página tiene como máximo:

1. **Esencial (siempre visible):** 5–7 controles que definen el carácter.
2. **Secundario (visible):** 3–5 controles de ajuste fino.
3. **Avanzado (disclosure `ADV`):** el resto, cerrado por defecto.

Ninguna página muestra más de **12 knobs simultáneos** ni más de **3 cards
abiertas**. Si un motor supera ese número, el excedente va a `ADV`.

| Página | Esencial | Avanzado (`ADV`) |
| --- | --- | --- |
| MAIN | 6 macros + 6 perform | voice_mode, voice_count, glide, bend, tuning (card aparte, no disclosure) |
| FRACTURE | on, level, wave, fracture, fold, pitch | fine, pw, detune, phase, sub, noise, drive |
| RESONANCE | on, level, material, decay, damping, excitation | brightness, inharmonic, bow, stretch, spread, resonance, key_track, modes |
| ATMOSPHERE | on, level, voices, formant, air, evolution | pitch, detune, spread, noise, choir, octave, phase |
| TRANSIENT | on, character, level, decay, tone | velocity, random, sends |
| TEMPORAL MOD | on, rate/div, shape, cutoff depth, steps, chaos | pitch/reso/pan/collapse depths, smooth, per-voice, drift |
| TEMPORAL COLLAPSE | on, amount, freeze, time, mix, routing | freeze amount, feedback, diffusion, damping, drift, quantize, pulse, blur |
| OUTPUT | master, width, limiter, drive, tone, reverb mix | EQ, chorus, reverb size/decay/damp/predelay/width |

### 4.2 Preset browser

- Se abre con click en el nombre del preset, `Ctrl+P`, o la categoría.
- Tamaño 720 × 520, centrado en el canvas, `GlowPanel` con acento magenta.
- Búsqueda por nombre, categoría, descripción y tags (mismo criterio que
  NOCTYRA).
- Filtros por las 8 categorías del schema: `IMPACT`, `DRONE`, `PULSE`, `GLASS`,
  `NOIR`, `COSMIC`, `COLLAPSE`, `HYBRID`.
- Lista agrupada por categoría, filas de 24 px, selección con barra + relleno.
- Navegación: `↑`/`↓`, `Enter` aplica, `Esc` cierra, `Home`/`End` extremos.
- Estado vacío: "No presets match this search." con acción `CLEAR FILTER`.
- Sin "Save" en v1: chip `READ-ONLY BANK` + texto "El host guarda la edición".
- Aplicar un preset es una acción destructiva para el undo de UI: empuja el
  estado actual al stack de undo (1 nivel).

### 4.3 A/B, Init y undo de UI

No hay parámetros nuevos. Todo se implementa en memoria de UI sobre los 133 IDs.

- **A/B:** dos slots `[(String, f32); 133]` capturados con el adaptador de
  presets (normalizado). `Ctrl+B` conmuta aplicando el slot con
  `_internal_set_normalized_value`; `Ctrl+Shift+B` copia A→B. La UI muestra
  `A` o `B` en el header. No mueve parámetros que el host esté automatizando de
  forma agresiva: si el host tiene automatización activa, el slot igual se
  aplica (es una acción explícita del usuario) y se muestra un toast
  `A/B APPLIED`.
- **Init:** aplica `FractureParams::default()` mapeado por ID. Pide confirmación
  (`APPLY INIT?` / `CANCEL`) porque descarta la edición.
- **Undo de UI:** un solo nivel, solo para `preset apply`, `init` y `A/B switch`.
  No se implementa undo por knob (el host ya lo hace y duplicarlo genera
  conflictos). `Ctrl+Z` restaura el snapshot previo y muestra `UNDO: <acción>`.
  El stack se limpia al cambiar de página o al cerrar el editor.

### 4.4 Anti-sobrecarga

- No se muestran dos controles para el mismo ID en la misma página.
- Los controles deshabilitados por contexto (`df_pulse_width` fuera de PLS,
  `tm_rate_hz` con `tm_sync` activo, `tm_division` con `tm_sync` apagado) se
  **atenúan al 47 %** pero siguen siendo editables y accesibles; nunca se
  ocultan, para que el preset no cambie de layout.
- Los valores derivados (efectivos por macro) se muestran como una **línea
  fantasma** en el knob base y como texto en el tooltip; no se crean knobs
  duplicados.
- Los hints de página son una sola línea de 7 px `MUTED` bajo el título; no hay
  párrafos de ayuda dentro del canvas.

---

## 5. Componentes

Todos los componentes respetan la convención de `klyntone-plugin-common`:
getter `&dyn Fn() -> T` una vez por frame, setter `&mut dyn FnMut(T)` solo si el
valor cambió, IDs explícitos, sin estado de audio.

### 5.1 Macro knob (L)

- Tamaño 78 px, arco de 270°.
- Rango 0..1, `default_value(0.5)` para que doble click vuelva al neutro.
- Marca central en 0.5 (detent visual); mitad izquierda = offset negativo, mitad
  derecha = positivo.
- Valor grande 16 px debajo; label 7 px arriba; unidad `%` implícita.
- Tooltip: destinos exactos de §7.11, p. ej. `DF LEVEL +100% · FRACTURE +60% ·
  FOLD +50%`.
- Estado neutro: si `|v − 0.5| < 0.005`, se dibuja `NEUTRAL` en `MUTED` y el
  arco no se rellena.
- Hover: halo + ticks brillantes. Drag vertical 1 px = 1/180 del rango; Shift
  10× fino; rueda 1 %; doble click = 0.5.
- Acceso: `WidgetInfo::slider` con valor `0.50`, unidad `%`.

### 5.2 Knob estándar (M / S)

- M = 52 px (síntesis), S = 38 px (avanzados).
- Mismo comportamiento que el macro pero sin marca de neutro salvo que el
  parámetro sea bipolar (`chain_tone`, `df_pitch`, `cr_pitch`, `ca_pitch`).
- Curva: **la misma que el parámetro**. Los parámetros logarítmicos (Hz, ms, s,
  decay) usan el helper `log_knob` con `log_norm`/`log_value`; los lineales usan
  `linear_knob`. No se inventa una curva distinta en UI.
- Bipolar: el arco se llena desde el centro hacia el lado del valor.
- Unidad y decimales por ID (ver §5.10).

### 5.3 Slider

- `NeonSlider` de 5 px de track, gradiente cian→magenta→pink recortado al valor.
- Se usa para profundidades, mixes y envíos donde el recorrido horizontal
  comunica mejor la mezcla (`tc_mix`, `reverb_mix`, `chorus_mix`,
  `pt_resonator_send`, `pt_direct_send`, `tm_*_depth`).
- Click/drag absoluto; doble click al default; flechas cuando tiene foco.
- Altura de hit 20 px; label a la izquierda, valor a la derecha en mono.

### 5.4 Toggle / LED

- `NeonButton` con LED o `NeonTag` para estados.
- Siempre muestra `ON` / `OFF` (texto), además del color. El LED encendido
  agrega glow; el apagado es un anillo `LINE_BRIGHT`.
- Los `*_on` (`df_on`, `cr_on`, `ca_on`, `pt_on`, `tm_on`, `tc_on`,
  `chorus_on`, `reverb_on`, `limiter_on`, `dc_block_on`) usan este componente.
- Al apagar un motor, su card muestra `BYPASS` en el header y el contenido se
  atenúa al 60 %, pero sigue editable.

### 5.5 Segmented

- Celdas de 26 px de alto; selección con relleno + barra superior de 2 px.
- `voice_mode`: `POLY / MONO / LEGATO` (3).
- `df_wave`: 6 celdas con glifo + abreviatura.
- `df_sub_octave`: `−1 / −2`.
- `df_noise_color`: `WHITE / PINK`.
- `cr_material`: 5 celdas con glifo abstracto (cuerda, vidrio, metal, madera,
  piedra); el glifo es geométrico, no un icono raster.
- `pt_character`: 5 celdas.
- `tc_pitch_quantize`: `OFF / SEMI / FIFTH / OCT`.
- `tc_routing`: `SERIAL / SEND / PARALLEL`.
- `reverb_mode`: `PLATE / HALL / GATED`.
- `quality`: `DRAFT / NORMAL / HIGH`; `oversample`: `1× / 2× / 4×`.
- Teclado: `←`/`→`, `Home`/`End`.

### 5.6 Selector de waveform / material

- Waveform: fila de 6 `NeonButton` de 58 × 24 con glifo dibujado (saw, square,
  pulse, triangle, sine, fractured). El glifo se pinta con `Shape::line` y 24
  puntos; no es SVG.
- Material: fila de 5 celdas de 72 × 26 con glifo abstracto + label. El glifo
  cambia de patrón (líneas paralelas, retícula, hexágonos, anillos, bloques)
  para no depender del color.
- El selector activo muestra label completo y el `meta` de la card
  (`SAW`, `GLASS`, etc.).

### 5.7 Step editor

- 16 celdas de 22 × 44 px, gap 4, dentro de un pozo de 16 × 48 + padding.
- Altura del step = valor determinista 0..1 (hash de `rng_seed` + índice).
- El paso actual se resalta con un marco cian de 2 px y un tick superior; si
  `tm_sync` está apagado, se resalta con un punto en vez de marco (para no
  sugerir sync).
- Solo lectura de valores. Drag horizontal mueve el playhead de audición (estado
  de UI); drag en el borde derecho ajusta `tm_step_count` (1..16). `tm_step_smooth`
  es un slider aparte.
- Tooltip por celda: `STEP 07 · 0.62 · deterministic`.
- Acceso: `WidgetInfo::labeled(Role::Group, ...)` con `STEP 7, 0.62`; las celdas
  no son focos individuales para no inflar el orden de tabulación.

### 5.8 Collapse curve / freeze ring

- **Collapse curve:** gráfico de 356 × 120 en `WELL`. Eje X = `tc_time`
  (5..500 ms, log), eje Y = `tc_feedback` (0..0.95). La curva muestra el tiempo
  efectivo y una zona de inestabilidad (> 0.85) en ámbar. El punto actual es un
  círculo de 4 px con halo.
- **Freeze ring:** anillo de 96 px de diámetro. Gira lentamente cuando
  `tc_freeze = false` y `tc_amount > 0`; se **detiene** y pasa a ámbar cuando
  `tc_freeze = true`, con el texto `FROZEN` y `tc_freeze_amount` en el centro.
- `tc_pulse_depth` se dibuja como un tick que late al ritmo de
  `tc_pulse_division`; sin transporte, late a 120 BPM y muestra `FREE 120`.

### 5.9 Meters, voice LEDs y aftertouch/MPE

- **StereoMeter** común, 24 × 96 px en el footer, escala 0/−6/−12/−30/−60 dB;
  peak lines `MIST`, caída 20 px/s, click resetea.
- **Voice LEDs (16):** `klyntone-plugin-common::VoiceLeds` es fijo de **8** LEDs
  (`VOICES = 8`). No se modifica el crate común. El editor implementa
  `VoiceLeds16` local (2 filas de 8) con los mismos tokens, leyendo
  `SharedState.voice_mask` y `voice_pressure`. Cada LED tiene número 1..16;
  activo = relleno + glow; idle = anillo. La presión > 60 % pasa a ámbar.
- **Aftertouch/MPE (16):** `AftertouchBars` común también es de 8. Se implementa
  `AftertouchBars16` local (2 filas de 8) con el mismo gradiente ámbar. Muestra
  presión por voz.
- **Indicador MPE:** chip `MPE` en el header. Estados:
  - `MPE · 0` (omni, sin notas MPE) → `MUTED`;
  - `MPE · n` con n = voces con `note_id`/presión por nota → `AMBER`;
  - si `midi_channel != 0`, `MPE` se muestra tachado y `CH n` en su lugar,
    porque MPE requiere omni (§7.10).
- **Indicador de aftertouch global:** barra fina de 14 px con el promedio de
  presión, solo lectura.

### 5.10 Formato de valores por ID

| Tipo | Formato | Ejemplo |
| --- | --- | --- |
| dB | 1 decimal + `dB` | `−6.0 dB` |
| % | entero + `%` | `42%` |
| Hz | < 1000: 1 decimal; ≥ 1000: `k` | `0.50 Hz`, `1.2 kHz` |
| ms | entero + `ms`; ≥ 1000 → `s` | `180 ms`, `2.5 s` |
| s | 2 decimales + `s` | `3.00 s` |
| st | signo + 1 decimal + `st` | `+12.0 st` |
| ct | signo + entero + `ct` | `+7 ct` |
| ratio | 2 decimales + `×` | `1.00×` |
| enum | label exacto de §7 | `GLASS`, `1/8`, `SERIAL` |
| bool | `ON` / `OFF` | `ON` |
| voices / steps | entero | `04 / 16` |

Los enums usan los labels de §7.7–§7.10, no abreviaturas inventadas. `tc_time`
se muestra en ms aunque el parámetro sea 0..1 (mapeo log 5..500 ms).

### 5.11 Teclado de audición

- `PianoKeyboard` común, 2 octavas, C3–B4 por defecto, altura 72, ancho 776.
- Emite `NoteEvent::On/Off` al `CommandRing` (`UiCommand::NoteOn/NoteOff`), nunca
  toca el engine directamente.
- Velocidad por posición vertical (0.45 arriba, 1.0 abajo).
- `NoteTracker` garantiza un On por press y un Off por release; arrastrar emite
  Off(antiguo) + On(nuevo).
- Cambio de octava de audición: `−` / `+` en el footer, rango C1–C6; es estado
  de UI, no parámetro. Se muestra `OCT 3`.
- Teclas negras ganan el hit-test donde se superponen.
- `Ctrl+.` y `Panic` envían `AllNotesOff` + `Panic` por el ring.

---

## 6. Visualizadores

Reglas comunes:

- Leen **snapshots de UI** (parámetros) y **atomics** (`SharedState`). Nunca
  leen el buffer de audio ni toman un lock.
- Se dibujan con `Painter` + `Shape::line`/`Mesh`; buffers de puntos
  preasignados en el estado del editor (capacidad fija, `clear()` + `push`).
- Tasa: 30 fps por defecto, 20 fps para espectros, 10 fps en reduced motion.
- Se apagan si `!ui.is_rect_visible(rect)` o si la ventana está minimizada;
  `request_repaint_after` solo se pide mientras la página está visible.
- Costo objetivo: ≤ 1 ms por visualizador, ≤ 4 ms el frame completo de UI.
- Sin RNG por frame; las formas decorativas son deterministas.

### 6.1 Temporal Field (MAIN)

Combina tres capas en un pozo de 356 × 240:

1. **Waveform** de 2 ciclos, derivada de `df_wave`, `df_pulse_width`,
   `df_fracture` y `df_fold` (misma función de forma que el scope de DF, sin
   reproducir audio).
2. **Copia fracturada** desplazada por `df_phase` y `df_detune`, en magenta.
3. **Anillo de colapso** detrás, con radio proporcional a `tc_amount` y
   detenido si `tc_freeze`.

Ticks de evento: marcas verticales finas cuando hay note-on reciente
(`voice_mask` cambia) y un pulso tenue al ritmo de `tc_pulse_division`.

### 6.2 DF Scope (FRACTURE)

- 2 ciclos, 356 × 180.
- Principal en cian; copia fracturada en magenta; línea de cero en `LINE`.
- `df_fracture` controla la discontinuidad; `df_fold` el wavefold; `df_drive`
  la saturación visual (no altera el audio dibujado).
- No es un osciloscopio del host: es la fase actual del modelo.

### 6.3 Modal Bars (RESONANCE)

- 8 o 16 barras verticales ordenadas por frecuencia, según `resonator_modes`.
- Altura = decay efectivo; color = magenta con intensidad por `cr_brightness`.
- La distribución de ratios cambia con `cr_material` y `cr_inharmonic`
  (tablas de §6.3 de la arquitectura, replicadas como constantes de dibujo).
- `cr_spread` desplaza pares/nones a izquierda/derecha; se muestra como un
  leve offset horizontal por barra.

### 6.4 CA Spectrum (ATMOSPHERE)

- Espectro suave de 64 bins, 356 × 160, actualizado a 20 Hz.
- Picos en las frecuencias de formantes (`ca_formant`, `ca_choir`) y una cola de
  aire (`ca_air`, `ca_noise`).
- Color violeta con núcleo pink; sin texto encima.
- En reduced motion, se dibuja como 3 curvas estáticas.

### 6.5 Transient Scope (TRANSIENT)

- Envolvente de 356 × 140: ataque, decay y cola según `pt_character`,
  `pt_decay_ms`, `pt_tone`.
- Click = impulso; Strike = bandpass con decay medio; Bow = ataque lento;
  Breath = ruido rosa con formante; Shatter = varios granos internos.
- Color ámbar; el cuerpo se rellena con un mesh de alpha decreciente.

### 6.6 LFO / Step Clock (TEMPORAL · MOD)

- Onda del LFO (356 × 120) según `tm_shape`, con la fase actual y el próximo
  paso resaltado.
- 16 celdas de step debajo (ver §5.7).
- `tm_sync` muestra el divisor (`1/8`) y un candado; sin sync muestra `FREE` y
  la tasa en Hz.
- `tm2_*` se dibuja como una segunda traza punteada más lenta.

### 6.7 Collapse Field (TEMPORAL · COLLAPSE)

- 356 × 220: dos líneas de delay (L/R) con el tiempo actual, un anillo de
  freeze y la profundidad de pulso.
- `tc_routing` cambia el diagrama:
  - `SERIAL`: dry → TC → out, con crossfade;
  - `SEND`: dry → out y un send a TC;
  - `PARALLEL`: dos ramas equal-power.
- `tc_freeze` detiene el anillo y muestra `FROZEN`; `tc_freeze_amount` se lee en
  el centro.

### 6.8 Output Meter (OUTPUT)

- `StereoMeter` de 24 × 120 + lectura numérica de peak L/R.
- Correlación estéreo como una barra horizontal de −1..+1.
- `limiter_on` muestra una línea de ceiling (`limiter_ceiling_db`) en el meter;
  si el peak la supera, el borde parpadea en ámbar (una vez, no en loop).
- Flow de cadena de 6 etapas con bypass tachado.

---

## 7. Interacción

### 7.1 Estados visuales

Se hereda la tabla de `klyntone-plugin-common` §4:

| Estado | Relleno | Borde | Texto / glifo |
| --- | --- | --- | --- |
| Rest | `PANEL` / gradiente | `LINE` | `TEXT` |
| Hover | `PANEL_HOVER` | acento 55–80 % | `TEXT_BRIGHT` |
| Active (press/drag) | acento dark | acento | acento light |
| Focus (teclado) | sin cambio | anillo 2 px `CYAN` + gap 1 px | sin cambio |
| Selected / on | acento dark 60 % | acento | acento light + barra superior |
| Disabled | `PANEL` | `LINE` 50 % | `MUTED` 50 % |

Transiciones de 120 ms. El estado se anima con `animate_bool_with_time`; el
pintado es stateless.

### 7.2 Hover, active, focus, disabled

- **Hover:** halo tenue + cursor `PointingHand` en clickables.
- **Active:** el control sigue al puntero; si el drag sale del rect, se mantiene
  capturado hasta soltar.
- **Focus:** anillo cian de 2 px, visible solo con navegación por teclado
  (`ui.ctx().memory` distingue foco por teclado vs click). En click no se dibuja
  anillo para no ensuciar.
- **Disabled:** 47 % de opacidad, sin hover, sin foco, `WidgetInfo` con
  `enabled = false`. Un control disabled no se usa para “no aplica”: para eso
  se usa el estado atenuado editable (p. ej. `df_pulse_width` fuera de PLS).

### 7.3 Drag

| Control | Gesto | Sensibilidad |
| --- | --- | --- |
| Knob | vertical | 1 px = 1/180 del rango; Shift 10× fino |
| Knob bipolar | vertical | igual, desde el centro |
| Slider | absoluto | x → valor |
| Ribbon | absoluto con retorno | x → −1..+1; doble click centra |
| Step editor | horizontal | mueve playhead; borde derecho = step count |
| Collapse curve | click | fija `tc_time`/`tc_feedback` en el punto |
| Keyboard | press + drag | nota por posición; velocity por Y |

Durante un drag no se abre ningún tooltip que tape el control. Al soltar, el
tooltip se rearma.

### 7.4 Teclado

- `Tab` / `Shift+Tab` recorren controles en orden de lectura (header → rail →
  página → footer).
- `←`/`→` ajustan 1 %; `Shift` 0.1 %; `PageUp/Down` coarse (10 %);
  `Home`/`End` mínimo/máximo.
- `Enter`/`Space` activan toggles y botones; `Enter` aplica preset en el
  browser.
- `Esc` cierra popover/browser y cancela un drag de ribbon.
- Las tabs de página usan `Role::Tab` y `←`/`→` cuando la barra tiene foco.
- El orden de tabulación **no** incluye las 16 celdas del step editor ni cada
  LED; esos son grupos con un solo foco y descripción agregada.

### 7.5 Tooltips

- `on_hover_text` con ID estable (`param:df_fracture`, `macro:macro_collapse`).
- Contenido: nombre, valor nativo, unidad, rango y, para macros, destinos.
- Para parámetros Advanced con reset: `Cambiar esto puede producir un click;
  el engine aplica crossfade/reset.`
- Delay de 500 ms; se ocultan durante drag.
- En `reduced_motion` no hay fade del tooltip.

### 7.6 Doble click

- Knob/slider: vuelve al `default_value` del parámetro.
- Macro: vuelve a 0.5 (neutro).
- Ribbon: centra en 0.
- Peak del meter: resetea la línea de peak.
- Nombre de preset: abre el browser (no resetea).

### 7.7 Accesibilidad

- Cada control llama `response.widget_info(|| WidgetInfo::...)`:
  - `Slider` para knobs/sliders, con `value`, `min`, `max` y unidad en el label;
  - `Button` para toggles y chips;
  - `ComboBox` para enums/segmented;
  - `Tab` para páginas;
  - `CheckBox` para bools;
  - `Group` para cards y step editor.
- Los medidores anuncian `−12.3 dB` / `−18.0 dB`, no solo una barra.
- Los LEDs de voz anuncian `Voice 4, active, pressure 62%`.
- Los errores tienen icono + texto, no solo color.
- Contraste de texto ≥ 4.5:1; se valida con `theme::contrast_ratio` en tests.
- El canvas escala; el texto usa la escala de egui.
- Reduced motion accesible por teclado y persistido en la sesión.
- `accesskit` debe anunciar el cambio de página (`Page FRACTURE`) y el preset
  aplicado (`Preset First Fracture`).

### 7.8 Escalado 1.25× / 2× e hit-testing

- Todo se autora en puntos lógicos; los radios, strokes y tamaños se multiplican
  por el `TSTransform` de la capa.
- El hit-testing usa la **misma** capa transformada. Nunca se calcula con
  coordenadas de pantalla sin transformar.
- Los targets mínimos son 24 × 24 lógicos (recomendado 28 × 28). En 1.25× y 2×
  crecen proporcionalmente; no se reducen.
- Los textos de 7 px a 1× son el mínimo aceptable; a 2× se ven a 14 px físicos.
  No se permite bajar de 6.5 px lógicos.
- Los popovers se dibujan en la misma capa transformada para que su hit-testing
  siga el zoom.
- Tests de snapshot a `pixels_per_point` 1.0, 1.25 y 2.0; el test falla si un
  rect de control sale del canvas, si dos labels se solapan o si un hit target
  baja de 24 lógicos.
- El letterbox no tiene zonas muertas: el canvas intercepta solo su rect; el
  resto es `BG` sin respuesta.

### 7.9 Feedback y prevención de errores

- Los cambios de enum audible (waveform, material, routing) muestran un toast
  breve `WAVE → FRC` y el engine hace crossfade de 5 ms.
- `oversample`/`quality`/`rng_seed`/`resonator_modes` muestran el badge `RESET`
  antes de aplicarse.
- Init pide confirmación; A/B no (es reversible).
- Si el ring de comandos está lleno, el teclado muestra `DROP` en el footer por
  1 s y el comando se descarta (no se bloquea).

---

## 8. Contratos UI ↔ audio

### 8.1 Principio

La UI **nunca** toca el engine ni el buffer de audio. La comunicación es:

```text
UI (hilo egui)                    Audio (hilo del host)
──────────────                    ─────────────────────
ParamSetter ──► Params ──► snapshot() por bloque
SharedState ◄── atomics ◄── telemetría por bloque
CommandRing ──► UiCommand ──► audición / panic
```

- Parámetros musicales: `ParamSetter::begin/set/end` → `FractureParamsNicePlug`
  → `snapshot()` al inicio del bloque. Sin ring, sin locks.
- Audición y panic: `CommandRing` SPSC de `AtomicU64`, array fijo, descarta si
  está lleno.
- Telemetría: `SharedState` con `AtomicU32`/`AtomicBool`, `Relaxed` para
  lectura, `Acquire/Release` para el ring.

### 8.2 Snapshots

- `FractureParams` es `Copy`, sin `Vec`/`String`/`Arc`; se copia una vez por
  bloque.
- `.effective()` aplica macros, `key_track`, aftertouch y modwheel una vez por
  bloque, no por sample.
- La UI lee valores **nativos** de los `Param` para dibujar; para A/B y presets
  usa el adaptador normalizado (`preview_normalized` /
  `_internal_set_normalized_value`) encapsulado en un solo lugar, como NOCTYRA.
- La UI no llama `snapshot()` por frame: sería una copia de 133 campos y no
  refleja cambios de host en tiempo real. Lee los `Param` individuales.

### 8.3 Atomics y qué se muestra

| Atómico | Tipo | UI |
| --- | --- | --- |
| `active_voices` | `AtomicU32` | `VOICES 04 / 16` en header y footer |
| `voice_notes[16]` | `AtomicU32` | LED número + tooltip de nota |
| `voice_pressure[16]` | `AtomicU32` (f32 bits) | barras AT y color ámbar |
| `voice_mask[16]` | `AtomicU32` | LEDs activos y ticks de evento |
| `peak_left/right` | `AtomicU32` (f32 bits) | `StereoMeter` y lectura dB |
| `cpu_percent` | `AtomicU32` (f32 bits) | `CPU 12%` + badge ámbar > 80 % |
| `freeze_active` | `AtomicBool` | anillo detenido + `FROZEN` |
| `tempo_bpm` | `AtomicU32` (f32 bits) | `SYNC 120.0` o `120 BPM (fallback)` |
| `nan_events` | `AtomicU32` (propuesto) | contador en ADVANCED + badge `NaN` |
| `dropped_commands` | `AtomicU32` (propuesto) | `DROP` transitorio en footer |

Los bits f32 se leen con `f32::from_bits`; no hay `Mutex` ni `RwLock`.

### 8.4 Comandos

```text
UiCommand::NoteOn { note, velocity }
UiCommand::NoteOff { note }
UiCommand::AllNotesOff
UiCommand::PitchBend { value }
UiCommand::ModWheel { value }
UiCommand::Panic
```

- Solo audición y panic. Ningún parámetro musical viaja por el ring.
- El ring tiene capacidad fija (p. ej. 256); si se llena, descarta y publica
  `dropped_commands`.
- El hilo de audio drena el ring al inicio del bloque, antes de procesar
  eventos del host; el orden es host → ring → note-on.

### 8.5 Sin locks, sin allocations

- Prohibido `Mutex`, `RwLock`, `parking_lot`, `Vec`, `String`, `format!`,
  `println!` en el camino de audio.
- La UI puede usar `Vec`/`String`/`BTreeMap` (presets, búsqueda, A/B, undo).
- El editor no reserva buffers por frame: los visualizadores reutilizan
  `Vec<Pos2>` con capacidad fija y `clear()`.
- El audio no espera a la UI: si el editor está cerrado, `SharedState` sigue
  publicando y el render no cambia.

### 8.6 Cómo se muestran voices / CPU / meters

- **Voces:** `active_voices` y `voice_mask`. El header muestra `04 / 16`; el
  footer, 16 LEDs. Una voz robada pasa por `Stealing` y su LED parpadea en
  ámbar 80 ms; nunca se muestra como libre hasta que el fade termina.
- **CPU:** `cpu_percent` se mide por bloque (no por sample), se suaviza con una
  media móvil de 500 ms en UI y se muestra con 0 decimales. > 80 % → badge
  ámbar; > 95 % → `DANGER`. No cambia el audio.
- **Meters:** `peak_left/right` en dB; `StereoMeter` con caída de 20 px/s.
  Click resetea el peak. El limiter dibuja el ceiling.
- **Latencia:** chip en footer `LAT 0` o `LAT 50` (samples) según
  `oversample`; se actualiza si el engine reporta cambio.
- **Oversample:** chip `2×` junto a latencia; `4×` en ámbar.
- **Freeze:** `FROZEN` en el anillo y en el header de TEMPORAL.
- **Tempo fallback:** si `position_valid = false`, `SYNC` en ámbar y
  `120 BPM (fallback)`.

### 8.7 Carga de presets y estado

- El banco se parsea una vez con `OnceLock`, en UI/hilo de carga.
- Aplicar un preset usa `ParamSetter` y el adaptador unsafe encapsulado; valida
  `is_finite` y clampa 0..1.
- Si un preset referencia un ID desconocido, se ignora con warning; no rompe.
- `preset_epoch` atómico: el engine resetea voces/efectos en el próximo bloque
  para evitar estados mezclados.
- El estado del host guarda los 133 parámetros; la UI no guarda estado opaco.

---

## 9. Estados

### 9.1 Sin preset / fábrica

- Al crear la instancia, el header muestra `Init` y `FACTORY DEFAULT` en
  `MUTED`; la categoría es `—`.
- La rail y las páginas muestran los defaults de §7.
- No es un preset del banco; no se lista en el browser.
- Si el host restaura un estado, se muestra el nombre del preset si coincide; si
  no, `EDITED` con un punto ámbar.

### 9.2 Loading

- El banco se carga con `OnceLock` en el primer frame. Si tarda más de un frame,
  el browser muestra 5 filas skeleton y `LOADING BANK…`.
- Los controles están disponibles con defaults mientras carga; no se bloquea el
  audio.
- Al terminar, el browser se rellena sin cerrar.

### 9.3 Error

| Error | UI | Acción |
| --- | --- | --- |
| Banco vacío / parse fallido | `PRESET BANK EMPTY` ámbar + “Engine uses defaults” | El engine sigue con defaults; el browser muestra el error y `RETRY` |
| Preset con ID desconocido | Toast `UNKNOWN ID: <id>` 3 s | Se ignora ese ID |
| NaN/Inf en una voz | Badge `NaN 1` en ADVANCED + LED de la voz en `DANGER` | El engine mata la voz; la UI no oculta el contador |
| CPU > 80 % | Badge ámbar `CPU` | Solo informativo |
| Tempo no reportado | `SYNC` ámbar + `120 BPM (fallback)` | Free-run |
| Ring lleno | `DROP` 1 s en footer | Se descarta el comando |
| Bundle no cargado | Fuera del editor; el host muestra su error | — |

Los errores nunca usan solo color: icono + texto + `Role::Alert` (o
`WidgetInfo::labeled` con `Role::Label` y texto `Error:`).

### 9.4 Freeze / collapse

- `tc_freeze = true`: el anillo se detiene, pasa a ámbar, aparece `FROZEN` y
  `tc_freeze_amount`. El header de TEMPORAL muestra un chip `FREEZE`.
- `tc_amount` alto sin freeze: el anillo gira más rápido y el campo se comprime
  visualmente; no hay parpadeo.
- `tc_on = false`: la card COLLAPSE muestra `BYPASS`, el anillo se apaga y el
  flow de OUTPUT salta TC.

### 9.5 Bypass

- Cada motor tiene su `*_on`. Al apagarlo:
  - header de la card: `BYPASS` en `AMBER`;
  - controles al 60 % de opacidad, todavía editables;
  - el visualizador muestra la forma “apagada” (línea plana o gris) y el texto
    `BYPASS`;
  - el flow de señal tacha la etapa.
- `limiter_on = false`: el ceiling se dibuja punteado y el meter no parpadea.
- El bypass no borra el estado del motor ni los parámetros.

### 9.6 Edición y automatización

- Si un parámetro está siendo automatizado por el host, el knob muestra un
  **anillo exterior punteado** y el valor sigue al host; el drag del usuario
  escribe igual (el host decide quién gana). No se bloquea el control.
- `EDITED` aparece cuando el estado difiere del preset cargado (comparación de
  los 133 valores normalizados, con tolerancia 1e-4).
- A/B y undo muestran toast; no cambian el nombre del preset a menos que el
  snapshot coincida exactamente con uno del banco.

---

## 10. Mockups y especificaciones de tamaño

Los mockups son textuales y usan caracteres ASCII; las coordenadas son lógicas
en el canvas de 1280 × 800.

### 10.1 Header (0, 0, 1280 × 64)

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│  ◠ KLYNTONE //          ┌──────────────────────────────────────────────┐    │
│  FRACTURE      │ PRESET 01/10   First Fracture        [IMPACT]│    │
│                         │ ◀                                              ▶│    │
│                         └──────────────────────────────────────────────┘    │
│  [A] [B]  SYNC 120.0  CPU 12%  VOICES 04/16  MPE·3  LAT 50  2×   [⚙] [ADV]  │
└──────────────────────────────────────────────────────────────────────────────┘
```

| Elemento | Rect | Tamaño |
| --- | --- | --- |
| Logo + wordmark | `16, 8, 220 × 48` | wordmark 22 |
| Preset well | `296, 12, 520 × 40` | radius CONTROL |
| Prev / next | `272, 20, 20 × 28` / `820, 20, 20 × 28` | glifo 1.5 px |
| Categoría | `832, 22, 72 × 20` | chip 7 px |
| A/B | `960, 20, 56 × 24` | segmented |
| SYNC/CPU/VOICES/MPE | `16..900, y=48` | mono 7 px |
| Gear / ADV | `1192, 16, 32 × 32` / `1232, 16, 32 × 32` | iconos vectoriales |

La franja inferior del header lleva un gradiente cian→magenta→pink de 1 px, como
NOCTYRA, pero más tenue (alpha 90) para no competir con el campo temporal.

### 10.2 MAIN

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ HEADER                                                                       │
├──────────────────────┬───────────────────────────────────────────────────────┤
│ MACRO DECK           │ MAIN                                    [ADV] [A/B]  │
│ ┌────────┬─────────┐ │ ┌───────────────────────────────────────────────────┐ │
│ │FRACTURE│RESONANCE│ │ │                                                   │ │
│ │   ◯    │    ◯    │ │ │            TEMPORAL FIELD                         │ │
│ │  0.50  │   0.50  │ │ │      waveform · collapse ring · event ticks        │ │
│ ├────────┼─────────┤ │ │                                                   │ │
│ │ATMOSPH.│COLLAPSE │ │ └───────────────────────────────────────────────────┘ │
│ │   ◯    │    ◯    │ │ ┌──────────────────────┐ ┌─────────────────────────┐ │
│ │  0.50  │   0.50  │ │ │ PERFORM              │ │ VOICE / GLOBAL          │ │
│ ├────────┼─────────┤ │ │ VELOCITY     ◯ 0.65  │ │ MODE [POLY|MONO|LEG]    │ │
│ │ MOTION │  TONE   │ │ │ KEY TRACK    ◯ 0.50  │ │ COUNT ◯ 16  GLIDE ◯ 0   │ │
│ │   ◯    │    ◯    │ │ │ AT→VCA       ◯ 0.20  │ │ BEND  ◯ 2   TUNE ◯ 440  │ │
│ │  0.50  │   0.50  │ │ │ AT→RESO      ◯ 0.35  │ └─────────────────────────┘ │
│ ├────────┼─────────┤ │ │ AT→COLLAPSE  ◯ 0.00  │                             │
│ │VELOCITY│KEYTRACK │ │ │ MW→COLLAPSE  ◯ 0.00  │                             │
│ │   ◯    │    ◯    │ │ └──────────────────────┘                             │
│ ├────────┼─────────┤ │ ┌───────────────────────────────────────────────────┐ │
│ │AT→VCA  │AT→RESO  │ │ │ TEMPORAL SCRUB  ────────────●──────────────        │ │
│ ├────────┼─────────┤ │ └───────────────────────────────────────────────────┘ │
│ │AT→COLL │MW→COLL  │ │                                                       │
│ └────────┴─────────┘ │                                                       │
├──────────────────────┴───────────────────────────────────────────────────────┤
│ [ C3 .. B4 keyboard 776×72 ]      VOICES ●●●○  AT ▁▂▃  [meter] LAT 50 2×     │
└──────────────────────────────────────────────────────────────────────────────┘
```

Medidas:

- Rail: `16, 80, 224 × 600`; padding 8; celda 100 × 88; gap 8 × 8.
- Knob macro 78; knob perform 52.
- Temporal Field: `252, 112, 1004 × 240` (full width de página), pozo.
- Perform card: `252, 368, 488 × 224`.
- Voice card: `756, 368, 500 × 224`.
- Ribbon: `252, 608, 1004 × 32`.
- Footer keyboard: `16, 716, 776 × 72`; voices/AT: `808, 700, 200 × 60`;
  meter: `1232, 696, 24 × 96`.

### 10.3 FRACTURE

```text
│ FRACTURE                                             DF · SOURCE     [ADV] │
│ ┌──────────────────────────────────────┐ ┌───────────────────────────────┐ │
│ │ SOURCE                       [ON]    │ │ DF SCOPE                      │ │
│ │  LEVEL ◯ 0.70    PITCH ◯ 0 st        │ │   ╱╲    main cyan             │ │
│ │  WAVE [SAW][SQR][PLS][TRI][SIN][FRC] │ │  ╱  ╲   fractured magenta     │ │
│ │  WIDTH ◯ 0.50    FRACTURE ◯ 0.15     │ │ ╱    ╲                        │ │
│ │  FOLD  ◯ 0.00    DRIVE    ◯ 0.20     │ │ 2 cycles · 356×180            │ │
│ │                                      │ └───────────────────────────────┘ │
│ │  ▸ ADV: FINE · DETUNE · PHASE · SUB · NOISE                           │ │
│ └──────────────────────────────────────┘                                   │
```

- Card SOURCE: `252, 112, 620 × 360`.
- Scope: `888, 112, 368 × 240`.
- ADV disclosure: `252, 484, 620 × 120` (cerrado 32, abierto 120).
- Knobs: 52; fila de 4 columnas de 148; labels 7 px.

### 10.4 RESONANCE

```text
│ RESONANCE                                       CR · BODY        [ADV]    │
│ ┌──────────────────────────────────────┐ ┌───────────────────────────────┐ │
│ │ BODY                         [ON]    │ │ MODAL BARS                    │ │
│ │  LEVEL ◯ 0.50   PITCH ◯ 0 st         │ │  █ █▆ █▄ █▃ █▂ █▁             │ │
│ │  MATERIAL [STRING][GLASS][METAL]     │ │  8 / 16 modes                 │ │
│ │           [WOOD][STONE]              │ │  freq →                       │ │
│ │  DECAY ◯ 3.00 s  DAMP ◯ 0.35         │ └───────────────────────────────┘ │
│ │  EXCITATION ◯ 0.60                   │                                   │
│ │  ▸ ADV: BRIGHT · INHARM · BOW · STRETCH · SPREAD · RESO · KEYTRK · MODES│
│ └──────────────────────────────────────┘                                   │
```

- Card BODY: `252, 112, 620 × 380`.
- Modal bars: `888, 112, 368 × 220`.
- Material: 5 celdas de 108 × 26 en dos filas (3 + 2).

### 10.5 ATMOSPHERE

```text
│ ATMOSPHERE                                      CA · AIR         [ADV]    │
│ ┌──────────────────────────────────────┐ ┌───────────────────────────────┐ │
│ │ AIR                          [ON]    │ │ CA SPECTRUM                   │ │
│ │  LEVEL ◯ 0.20   VOICES ◯ 2           │ │   ╱╲    ╱╲                    │ │
│ │  FORMANT ◯ 0.30  AIR ◯ 0.50          │ │  ╱  ╲  ╱  ╲   formants         │ │
│ │  EVOLUTION ◯ 0.30                    │ │ ╱    ╲╱    ╲                  │ │
│ │  ▸ ADV: PITCH · DETUNE · SPREAD · NOISE · CHOIR · OCTAVE · PHASE       │ │
│ └──────────────────────────────────────┘ └───────────────────────────────┘ │
```

- Card AIR: `252, 112, 620 × 300`.
- Spectrum: `888, 112, 368 × 260`.

### 10.6 TRANSIENT

```text
│ TRANSIENT                                      PT · ATTACK       [ADV]    │
│ ┌──────────────────────────────────────┐ ┌───────────────────────────────┐ │
│ │ ATTACK                       [ON]    │ │ TRANSIENT SCOPE               │ │
│ │  CHARACTER [CLICK][STRIKE][BOW]      │ │      ╱╲                       │ │
│ │            [BREATH][SHATTER]         │ │     ╱  ╲___                   │ │
│ │  LEVEL ◯ 0.40   DECAY ◯ 180 ms       │ │    ╱       ╲___               │ │
│ │  TONE  ◯ 0.50                        │ │  356×140                      │ │
│ │  ▸ ADV: VELOCITY · RANDOM · PT→CR · PT DIRECT                        │ │
│ └──────────────────────────────────────┘ └───────────────────────────────┘ │
```

- Card ATTACK: `252, 112, 620 × 300`.
- Scope: `888, 112, 368 × 200`.

### 10.7 TEMPORAL · MOD

```text
│ TEMPORAL                                      TM · MOTION              │
│  [ MOD ] [ COLLAPSE ]                                                   │
│ ┌──────────────────────────────────────┐ ┌───────────────────────────────┐ │
│ │ LFO                                  │ │ LFO / STEP CLOCK              │ │
│ │  [ON]  SYNC  DIV [1/8]  SHAPE [SIN]  │ │   ╱╲╱╲╱╲   phase             │ │
│ │  RATE ◯ 0.50 Hz   PHASE ◯ 0.00       │ │  ▁▃▅▇▅▃▁▃▅▇▅▃▁▃▅▇              │ │
│ │  PITCH ◯  CUTOFF ◯  RESO ◯  PAN ◯    │ │  16 steps · current 07        │ │
│ │  COLLAPSE ◯  CHAOS ◯                 │ └───────────────────────────────┘ │
│ ├──────────────────────────────────────┤                                   │
│ │ SEQUENCER                            │                                   │
│ │  STEPS ◯ 8   SMOOTH ◯ 0.50  [PER VOICE]                              │ │
│ │  ▁▃▅▇▅▃▁▃▅▇▅▃▁▃▅▇  (read-only, playhead)                              │ │
│ ├──────────────────────────────────────┤                                   │
│ │ DRIFT                                │                                   │
│ │  RATE ◯ 0.08 Hz  SHAPE [TRI]  DEPTH ◯ 0.15                           │ │
│ └──────────────────────────────────────┘                                   │
```

- LFO card: `252, 148, 620 × 300`.
- Clock: `888, 148, 368 × 220`.
- Sequencer: `252, 456, 620 × 120`.
- Drift: `252, 584, 620 × 64`.

### 10.8 TEMPORAL · COLLAPSE

```text
│ TEMPORAL                                      TC · COLLAPSE            │
│  [ MOD ] [ COLLAPSE ]                                                   │
│ ┌──────────────────────────────────────┐ ┌───────────────────────────────┐ │
│ │ COLLAPSE                     [ON]    │ │ COLLAPSE FIELD                │ │
│ │  AMOUNT ◯ 0.25   MIX ◯ 0.30          │ │      ◯  FROZEN                │ │
│ │  ROUTING [SERIAL][SEND][PARALLEL]    │ │     ╱ ╲   delay L/R           │ │
│ ├──────────────────────────────────────┤ │    ╱   ╲                      │ │
│ │ FREEZE          [FREEZE]  AMOUNT ◯   │ │   ╱     ╲   356×220           │ │
│ │  TIME ◯ 5..500 ms  FEEDBACK ◯ 0.35   │ └───────────────────────────────┘ │
│ │  DIFFUSION ◯ 0.40  DAMPING ◯ 0.50    │                                   │
│ ├──────────────────────────────────────┤                                   │
│ │ WARP                                 │                                   │
│ │  DRIFT ◯  QUANT [OFF]  PULSE [1/8]   │                                   │
│ │  DEPTH ◯  BLUR ◯                     │                                   │
│ └──────────────────────────────────────┘                                   │
```

- Collapse card: `252, 148, 620 × 240`.
- Freeze card: `252, 396, 620 × 160`.
- Warp card: `252, 564, 620 × 84`.
- Field: `888, 148, 368 × 260`.

### 10.9 OUTPUT

```text
│ OUTPUT                                    CHAIN · MASTER           │
│ ┌──────────────────────────────────────────────────────────────────┐ │
│ │ FLOW  DRIVE ── EQ ── CHORUS ── REVERB ── WIDTH ── LIMIT          │ │
│ ├───────────────────────────────┬──────────────────────────────────┤ │
│ │ DRIVE / TONE / EQ             │ REVERB                           │ │
│ │  DRIVE ◯ 0.10  TONE ◯ 0.00    │  MODE [PLATE][HALL][GATED]       │ │
│ │  LOW ◯  MID ◯  HIGH ◯         │  SIZE ◯  DECAY ◯  DAMP ◯         │ │
│ │ CHORUS                        │  PRE ◯  MIX ◯  WIDTH ◯           │ │
│ │  [ON] RATE ◯ DEPTH ◯ MIX ◯    │                                  │ │
│ ├───────────────────────────────┴──────────────────────────────────┤ │
│ │ MASTER  GAIN ◯ -6.0 dB  WIDTH ◯ 1.00  [LIMITER] CEIL ◯ -1.0 dB   │ │
│ └──────────────────────────────────────────────────────────────────┘ │
│ ┌───────────────────────────────┐                                     │
│ │ OUTPUT METER  L ████  R ███   │   CORR  +0.12                       │
│ └───────────────────────────────┘                                     │
```

- Flow: `252, 112, 1004 × 40`.
- Left card: `252, 160, 620 × 300`.
- Reverb card: `888, 160, 368 × 300`.
- Master card: `252, 476, 1004 × 100`.
- Meter: `252, 592, 368 × 100`.

### 10.10 Preset browser

```text
┌──────────────────────────────────────────────────────────────┐
│ PRESET BROWSER                                    10 PRESETS │
│ [ Search name, category, description or tag              ]   │
│ [ALL][IMPACT][DRONE][PULSE][GLASS][NOIR][COSMIC][COLLAPSE]   │
│ ── IMPACT ─────────────────────────────────────────────────  │
│  01   First Fracture                              ●          │
│  02   …                                                       │
│ ── DRONE ──────────────────────────────────────────────────  │
│  03   Obsidian Choir                                          │
│ …                                                             │
│ [READ-ONLY BANK]                                    [CLOSE]   │
└──────────────────────────────────────────────────────────────┘
```

- Panel 720 × 520, centrado (`x=280, y=140`).
- Search 24 px; filtros 20 px; filas 24 px; listado 320 px.
- `Ctrl+P` abre; `Esc` cierra; `Enter` aplica.

### 10.11 Drawer ADVANCED

```text
┌──────────────────────────────────────────────┐
│ ADVANCED                            [CLOSE]  │
│ QUALITY   [1×][2×][4×]  [DRAFT][NORMAL][HIGH]│
│ DETERM.   SEED ◯ 0     PHASE RAND ◯ 0.40     │
│           OSC DRIFT ◯ 0.15                   │
│ SMOOTH    SMOOTHING ◯ 12 ms  [DC BLOCK]      │
│ VOICES    STEAL [OLDEST][QUIETEST][LOWEST]   │
│           [MONO RETRIG]                      │
│ MIDI      CHANNEL [OMNI][1..16]              │
│ CR        MODES ◯ 8   (link to RESONANCE)    │
│ DIAG      NaN 0   DROPPED 0   CPU 12%        │
└──────────────────────────────────────────────┘
```

- Panel 420 × 560, anclado a la derecha (`x=844, y=120`).
- Fondo `PANEL`, borde `LINE`, sin halo fuerte.

---

## 11. Criterios de aceptación

### 11.1 Visuales

1. El canvas 1280 × 800 se dibuja completo a 1.0× sin clipping, sin scroll y sin
   que el footer se corte.
2. A 1000 × 640 el contenido sigue alcanzable por scroll; no hay controles
   fuera del canvas lógico ni textos solapados.
3. A 1.25× y 2.0× todos los textos son legibles, los strokes escalan y ningún
   hit target baja de 24 × 24 lógicos.
4. Ningún color fuera de `theme::palette`; `VIOLET`/`DIM` no se usan como texto.
5. Contraste ≥ 4.5:1 en todo texto; ≥ 3:1 en anillos de foco. Test con
   `theme::contrast_ratio`.
6. El glow no tapa texto: dos trazos, sin blur detrás de labels.
7. Las siete páginas comparten header, rail, título, tabs y footer en la misma
   posición; cambiar de página no desplaza el chrome.
8. El estado seleccionado se distingue sin color (barra superior + relleno).
9. Los 16 LEDs y las 16 barras de AT se dibujan en 2 filas de 8 y caben en el
   footer sin invadir el keyboard.
10. El wordmark y la marca no copian logos de terceros; todo es vectorial.

### 11.2 Usabilidad

1. Los 133 IDs de §7 son alcanzables y están ligados a un control (apéndice A).
2. Ninguna página muestra más de 12 knobs simultáneos ni más de 3 cards
   abiertas.
3. Todo control tiene tooltip con ID y valor nativo; todo control tiene
   `WidgetInfo` con rol, nombre, valor y unidad.
4. `Tab` recorre todos los controles interactivos; `Esc` cierra popovers;
   `Ctrl+1..7` cambia de página; `Ctrl+P` abre el browser.
5. Doble click resetea knobs/sliders/macros al default; el ribbon centra.
6. El teclado de audición no duplica note-on mientras se mantiene la tecla y
   emite off al salir.
7. El preset browser filtra por texto y categoría, aplica con `Enter`, cierra
   con `Esc` y muestra estado vacío.
8. A/B conmuta en < 1 frame de UI; Init pide confirmación; `Ctrl+Z` restaura la
   última acción destructiva.
9. Un usuario nuevo puede identificar los 6 motores y la cadena sin abrir el
   manual: los tabs y los acentos lo dicen.
10. Reduced motion desactiva halos animados, scanlines, grano y crossfade; la
    UI sigue siendo operable.

### 11.3 Técnicos de UI

1. No se llama `set_zoom_factor` en ningún camino.
2. Dibujo y hit-testing usan la misma capa transformada; un click en un knob a
   2× ajusta el knob correcto.
3. Los visualizadores no leen buffers de audio, no toman locks y no alocan por
   frame (verificado con un contador de allocations en `cfg(test)`).
4. El frame de UI se mantiene ≤ 4 ms en la máquina de referencia con los 7
   visualizadores activos.
5. `request_repaint_after(33ms)` solo se pide con la ventana visible; al
   ocultarse, no hay repintado.
6. `ui_snapshot.rs` genera PNG a 1280 × 800 y 2× para las 7 páginas y falla si
   hay rects fuera del canvas, solapamiento de labels o hit targets < 24.
7. El árbol de accesibilidad expone páginas como `Tab`, knobs como `Slider`,
   toggles como `Button`, enums como `ComboBox` y medidores con dB.
8. El editor no modifica `klyntone-plugin-common`; los widgets de 16 voces/AT
   son locales.
9. Aplicar un preset no bloquea el hilo de audio y no produce allocations en
   `process`.
10. El estado `EDITED` se calcula con tolerancia 1e-4 y no parpadea.

### 11.4 Estados

1. Sin preset: `Init` + `FACTORY DEFAULT`, sin error.
2. Banco vacío: `PRESET BANK EMPTY` + defaults, sin crash.
3. Error de preset: toast + `RETRY`, sin bloquear.
4. Freeze: anillo detenido + `FROZEN` + chip en header.
5. Bypass: `BYPASS` + atenuación 60 % + flow tachado.
6. CPU > 80 %: badge ámbar; > 95 %: `DANGER`.
7. NaN: contador visible en ADVANCED y LED de la voz en `DANGER`.
8. Tempo fallback: `SYNC` ámbar + `120 BPM (fallback)`.

---

## 12. Riesgos de UI y qué se prototipa

### 12.1 Riesgos

| # | Riesgo | Impacto | Mitigación |
| --- | --- | --- | --- |
| R1 | "12 macros" no existen en §7 (solo 6 `macro_*`) | Alto: rompería el contrato de 133 IDs | Rail 6 MACRO + 6 PERFORM, documentado; 12 macros reales = schema bump |
| R2 | `VoiceLeds` y `AftertouchBars` comunes son de 8 | Medio: no alcanzan para 16 voces | Widgets locales `VoiceLeds16` / `AftertouchBars16` con los mismos tokens; no tocar el crate |
| R3 | Step editor de §10.5 sugiere editar valores, pero no hay IDs por paso | Medio: funcionalidad fantasma | Editor de solo lectura + playhead; edición real = 16 IDs nuevos |
| R4 | Canvas 1280 × 800 vs `WINDOW_W/H` 1100 × 700 del común | Bajo: confusión de tokens | Constantes locales; no redefinir el crate; documentar en `design/README.md` |
| R5 | Texto de 6.5–7 px a 1× puede ser ilegible | Medio: accesibilidad | Mínimo 7 px para labels; 8.5 para valores; test a 1.0/1.25/2.0; permitir zoom del host |
| R6 | Visualizadores caros o que parezcan leer audio | Medio: CPU de UI y expectativa falsa | Formas derivadas de parámetros; 20–30 fps; ≤ 4 ms; sin buffers de audio |
| R7 | Hit-testing desalineado por transformación | Alto: clicks en el control equivocado | Una sola capa transformada; test de click a 1.25×/2× |
| R8 | Glow/scanlines sobre texto | Medio: contraste | Glow solo detrás de formas; scanlines solo en `WELL`; clip por rect |
| R9 | Aplicar 133 params por preset puede sentirse lento | Bajo: latencia percibida | Batch en un frame; medir; no aplicar por frame |
| R10 | `tc_time` 0..1 log se muestra mal si se usa lineal | Medio: lectura incorrecta | Helper log compartido con el parámetro; test de valor |
| R11 | MPE vs `midi_channel != 0` | Bajo: indicador confuso | Chip `MPE` tachado + `CH n`; tooltip explicativo |
| R12 | Undo de UI compite con undo del host | Medio: comportamiento inesperado | Undo solo para preset/init/A-B; nunca por knob |
| R13 | Modo compacto con dos layouts | Alto: deuda y bugs | Un solo layout + scroll; solo se apagan capas decorativas |
| R14 | Presets con IDs desconocidos o fuera de rango | Bajo: carga parcial | Parser tolerante + toast + defaults |
| R15 | Colores de estado dependientes solo del color | Medio: accesibilidad | Texto `ON/OFF`, `BYPASS`, `FROZEN`, badges con icono |

### 12.2 Qué se prototipa (en orden)

1. **Snapshot estático headless** de las 7 páginas a 1280 × 800 y 2×. Es el
   primer entregable visual y la base de `ui_snapshot.rs`.
2. **Macro deck + MAIN** en el bin `standalone` (sin DAW): valida la rail de 12,
   el ribbon y el campo temporal.
3. **VoiceLeds16 / AftertouchBars16**: prototipo local con 16 LEDs/barras y
   lectura de `SharedState`; confirma que caben en el footer.
4. **Step editor read-only + playhead**: valida la decisión de no editar valores
   y el costo de dibujo.
5. **Collapse Field + freeze ring**: valida la metáfora visual y el estado
   `FROZEN`.
6. **Preset browser**: búsqueda, filtros, teclado y estado vacío.
7. **A/B + Init + Undo**: flujo de acciones destructivas y confirmación.
8. **Accesibilidad**: volcado del árbol accesskit y navegación completa por
   teclado.
9. **Costo de UI**: harness de 7 visualizadores a 30 fps con contador de
   allocations y medición de frame.
10. **Reduced motion + 1.25×/2×**: snapshots comparativos y test de hit target.

Cada prototipo se valida contra los criterios de §11 antes de pasar a
implementación. Ninguno requiere modificar `klyntone-plugin-common` ni el engine.

---

## Apéndice A — Cobertura de los 133 IDs

La suma por página es 133 y no hay duplicados. `resonator_modes` vive en
RESONANCE (ADV) y se enlaza desde el drawer; se cuenta una sola vez.

| Página / grupo | IDs | Cantidad |
| --- | --- | --- |
| MAIN · Macro | `macro_fracture`, `macro_resonance`, `macro_atmosphere`, `macro_collapse`, `macro_motion`, `macro_tone` | 6 |
| MAIN · Perform | `velocity_sens`, `key_track`, `aftertouch_vca`, `aftertouch_resonance`, `aftertouch_collapse`, `modwheel_collapse` | 6 |
| MAIN · Voice/Global | `voice_mode`, `voice_count`, `glide_ms`, `pitch_bend_range`, `tuning_ref_hz` | 5 |
| FRACTURE | `df_on`, `df_level`, `df_pitch`, `df_fine`, `df_wave`, `df_pulse_width`, `df_fracture`, `df_fold`, `df_detune`, `df_phase`, `df_sub_level`, `df_sub_octave`, `df_noise_level`, `df_noise_color`, `df_drive` | 15 |
| RESONANCE | `cr_on`, `cr_level`, `cr_pitch`, `cr_material`, `cr_decay_s`, `cr_damping`, `cr_brightness`, `cr_inharmonic`, `cr_excitation`, `cr_bow`, `cr_stretch`, `cr_spread`, `cr_resonance`, `cr_key_track`, `resonator_modes` | 15 |
| ATMOSPHERE | `ca_on`, `ca_level`, `ca_pitch`, `ca_detune`, `ca_voices`, `ca_formant`, `ca_air`, `ca_noise`, `ca_evolution`, `ca_spread`, `ca_choir`, `ca_octave_mix`, `ca_phase` | 13 |
| TRANSIENT | `pt_on`, `pt_level`, `pt_character`, `pt_decay_ms`, `pt_tone`, `pt_velocity`, `pt_random`, `pt_resonator_send`, `pt_direct_send` | 9 |
| TEMPORAL · MOD | `tm_on`, `tm_rate_hz`, `tm_sync`, `tm_division`, `tm_shape`, `tm_phase`, `tm_pitch_depth`, `tm_cutoff_depth`, `tm_resonance_depth`, `tm_pan_depth`, `tm_collapse_depth`, `tm_chaos`, `tm_step_count`, `tm_step_smooth`, `tm_per_voice`, `tm2_rate_hz`, `tm2_shape`, `tm2_depth` | 18 |
| TEMPORAL · COLLAPSE | `tc_on`, `tc_amount`, `tc_freeze`, `tc_freeze_amount`, `tc_time`, `tc_feedback`, `tc_diffusion`, `tc_damping`, `tc_pitch_drift`, `tc_pitch_quantize`, `tc_pulse_division`, `tc_pulse_depth`, `tc_blur`, `tc_mix`, `tc_routing` | 15 |
| OUTPUT · Master | `master_gain`, `master_width`, `limiter_on`, `limiter_ceiling_db` | 4 |
| OUTPUT · Chain | `chain_drive`, `chain_tone`, `chain_eq_low_db`, `chain_eq_mid_db`, `chain_eq_high_db`, `chorus_on`, `chorus_rate`, `chorus_depth`, `chorus_mix`, `reverb_on`, `reverb_mode`, `reverb_size`, `reverb_decay_s`, `reverb_damping`, `reverb_predelay_ms`, `reverb_mix`, `reverb_width` | 17 |
| ADVANCED | `oversample`, `quality`, `rng_seed`, `smoothing_ms`, `dc_block_on`, `phase_random`, `voice_steal_mode`, `mono_retrigger`, `midi_channel`, `osc_drift` | 10 |
| **Total** | | **133** |

Comprobación aritmética: 6 + 6 + 5 + 15 + 15 + 13 + 9 + 18 + 15 + 4 + 17 + 10
= **133**.

## Apéndice B — Correspondencia con §10.3 de la arquitectura

| §10.3 (arquitectura) | Este documento | Motivo |
| --- | --- | --- |
| PERFORM | MAIN | Nombre de página más claro para el usuario; conserva macros, keyboard, ribbon y medidores |
| FRACTURE | FRACTURE | Sin cambios |
| RESONANCE | RESONANCE | Sin cambios |
| ATMOSPHERE | ATMOSPHERE | Sin cambios |
| TRANSIENT | TRANSIENT | Sin cambios |
| TEMPORAL | TEMPORAL · MOD | Se separa la modulación |
| COLLAPSE | TEMPORAL · COLLAPSE | Sub-tab: comparte reloj, step editor y visualizador de tiempo |
| CHAIN | OUTPUT | Incluye master y limiter, que §10.3 dejaba en el header |

## Apéndice C — Controles que **no** se agregan

Para proteger el contrato de §7 y evitar deuda:

- No hay `macro_1..macro_12`; solo los 6 `macro_*` de §7.
- No hay parámetros de UI (`ui_zoom`, `ui_theme`, `ui_reduced_motion`); son
  estado de sesión del editor.
- No hay parámetros por paso (`tm_step_1..16`); los pasos son deterministas.
- No hay `ab_slot`, `undo_depth` ni `preset_dirty`; son estado de UI.
- No hay `mpe_on`; MPE es always-on (§6.1) y el chip solo informa.
- No hay `keyboard_octave`; es estado de UI.
- No hay `viz_fps`; la tasa es una constante de UI con reduced motion.
