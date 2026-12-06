# Fracture — Especificación de UI

| Campo | Valor |
| --- | --- |
| Producto | Klyntone Fracture |
| Identidad | *Cinematic Temporal Distortion* |
| Documento | especificación visual, de interacción y de contratos UI↔audio |
| Fuente de verdad | `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §2–§7 y §7.15; `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md` §1–§8; `TEMPORAL_FRACTURE_ARCHITECTURE.md` §7 (contrato 133 + 11 = 144 IDs), §8.7, §10 |
| Base de widgets | `plugins/klyntone-plugin-common` (egui 0.37) |
| Canvas de referencia | 1280 × 800 lógicos |
| Contrato de parámetros | **144 IDs** (133 de v0.2.1 + 11 `id_*`) |
| Estado | previa a implementación; no define código final |
| Alcance | este documento **no** modifica código, DSP, presets, mockups ni archivos existentes. Solo fija la UI objetivo. |

---

## 0. Resumen y decisiones de diseño

Fracture deja de presentarse como “un sintetizador con seis motores y seis
macros” y pasa a presentarse como **una consola cinematográfica de distorsión
temporal**: un objeto masivo que dobla el tiempo, lo rompe, lo aspira, lo congela
y lo deja en silencio. La UI no decora el sonido: muestra el **gesto temporal**
—stutter/fracture, eventos, densidad, gaps y silencio— y usa el agujero negro y
la relatividad como metáfora visual del campo.

Decisiones que este documento fija:

1. **Once controles de identidad reemplazan a los seis macros en la rail.**
   La rail pasa a ser **IDENTITY RAIL** y muestra FRACTURE, SHATTER, DENSITY,
   INSTABILITY, METALLIC, SUCTION, TEARING, COLLAPSE, EVOLUTION, VOID y
   RESONANCE, con IDs `id_*`. Los seis `macro_*` de v0.2.1 **no se eliminan del
   contrato**: se conservan como offsets de compatibilidad y viven en
   `ADVANCED → LEGACY MACROS`, fuera de la rail.
2. **Ocho páginas:** MAIN, IDENTITY, FRACTURE, RESONANCE, ATMOSPHERE, TRANSIENT,
   TEMPORAL (sub-tabs MOD / COLLAPSE) y OUTPUT. IDENTITY es una página de mapa
   de identidad y la rail es su versión interactiva; la página no duplica los
   once knobs.
3. **MAIN se reorganiza alrededor del gesto de stutter/fracture**, no de un
   scope genérico. El visualizador central es el **Event Field**: agujero negro,
   horizonte de sucesos, disco de acreción, grilla espaciotemporal lensada,
   timelines fracturadas, ticks de evento, densidad, gaps y bandas de silencio.
4. **Cero IDs nuevos fuera de los once `id_*`.** El contrato pasa de 133 a
   **144 IDs** (133 + 11). No se renombra, no se reutiliza y no se elimina
   ningún ID existente. Los seis macros legacy siguen contando.
5. **Mapa explícito de páginas a capas A–E** y de capas a controles. Cada
   control de identidad declara qué capas modula y qué página lo expone.
6. **Controles esenciales vs avanzados** definidos por página, con disclosure
   `ADV` y presupuesto de cuerpo de página; la rail global se cuenta aparte.
7. **Escalado por transformación de capa**, nunca `set_zoom_factor`. El
   scale-to-fit usa `TSTransform` + `set_transform_layer` para que dibujo y
   hit-testing compartan la misma matriz.
8. **Visualizadores derivados de parámetros y telemetría**, no de buffers de
   audio. No bloquean el hilo de audio, no alocan por frame y se apagan si la
   ventana no es visible.
9. **La UI no inventa estado musical.** La etapa, la densidad, el silencio y el
   freeze se derivan de parámetros, de la histéresis documentada o de
   telemetría de `SharedState`. Lo único que vive solo en UI es navegación,
   búsqueda de presets, A/B, undo de acciones destructivas y preferencias de
   accesibilidad.

### 0.1 Delta de contrato respecto de la versión 133

| Bloque | IDs | Cantidad | Estado |
| --- | --- | --- | ---: |
| Contrato v0.2.1 | familias `master_*`, `voice_*`, `df_*`, `cr_*`, `ca_*`, `pt_*`, `tm_*`, `tc_*`, `chain_*`, `chorus_*`, `reverb_*`, `macro_*`, `*_on`, Advanced | 133 | Se conserva |
| Identidad nueva | `id_fracture`, `id_shatter`, `id_density`, `id_instability`, `id_metallic`, `id_suction`, `id_tearing`, `id_collapse`, `id_evolution`, `id_void`, `id_resonance` | 11 | Nuevo |
| **Total** | | **144** | **0 eliminados** |

Reglas del delta:

- Los once `id_*` se agregan al final del contrato, con default `0.00` salvo
  `id_density = 0.50`. Con todos en default, el motor queda en el path de
  compatibilidad v0.2.1.
- Los seis `macro_*` siguen existiendo como offsets de performance, pero ya no
  ocupan la rail. Su neutral sigue siendo `0.50`.
- Si un preset v1 no trae `id_*`, se cargan los defaults de compatibilidad; no se
  migra automáticamente a la identidad nueva.
- La UI muestra `COMPAT` si algún `macro_*` legacy está fuera de `0.50` o si
  `id_fracture = 0` con capas manuales activas.

### 0.2 Qué significa “Cinematic Temporal Distortion” en la UI

| Principio sonoro | Traducción visual |
| --- | --- |
| Tiempo, no textura | El elemento central es una línea de tiempo con eventos, no un osciloscopio de timbre |
| Gravedad | Horizonte de sucesos, sub, disco de acreción y reloj de dilatación |
| Cizalladura temporal | Ticks de burst, gaps, phase resets y timelines que se adelantan |
| Desgarro metálico | Parciales inarmónicos y una copia fracturada que se estira |
| Implosión | Curva de succión, estrechamiento estéreo y caída del centro |
| Espacio negativo | Bandas de silencio, reverb cortada y un horizonte que crece |
| Memoria | Freeze espectral, bloom y polvo; el tiempo se detiene sin avanzar |

La UI debe sentirse **quieta y cinematográfica en reposo**. El movimiento vive en
el Event Field, en los medidores de eventos y en los relojes de dilatación; el
chrome no se anima.

---

## 1. Concepto visual

### 1.1 Idea rectora: “el tiempo cae en un agujero negro”

La metáfora no es un synthwave de sol y palmeras ni un panel de laboratorio. Es
**relatividad alrededor de un horizonte de sucesos**:

- un **horizonte** negro con un **anillo de fotones** y dos halos translúcidos;
- un **disco de acreción** inclinado, con lado azul (blueshift) y lado ámbar
  (redshift);
- una **grilla espaciotemporal lensada** que se curva y se estira;
- **timelines** que se acercan al horizonte, se duplican y se congelan;
- un **reloj de dilatación** con anillos y ticks;
- **ticks de evento** (bursts, tears, gaps, resets, impactos, silencios);
- una **banda de silencio** que no es un gate: es un agujero con forma.

El gesto principal es el **stutter/fracture**: el usuario empuja FRACTURE y ve/oye
cómo el tiempo se adelanta, se rompe, cae y queda vacío. El scope de waveform
sigue existiendo, pero es una vista de fuente (FRACTURE · DF), no el centro de
MAIN.

### 1.2 Paleta

Se usa exclusivamente la paleta de `klyntone-plugin-common::theme::palette`. No
se agregan colores hardcodeados al editor. El acento de Fracture se construye con
`Accent::new` y se documenta en `design/README.md`:

```text
accent::FRACTURE = Accent::new(
    palette::VIOLET,        // #7C4DFF base
    palette::MAGENTA_DARK,  // #7A2E9E dark
    palette::PINK_LIGHT,    // #FFD1F2 light
)
```

Asignación semántica (el color nunca es el único indicador; siempre hay texto,
forma o posición):

| Rol | Token | Uso |
| --- | --- | --- |
| Fondo / espacio profundo | `BG` `#0B0714` | Canvas, letterbox, base del campo |
| Centro de fondo | `BG_CENTER` `#120A24` | Degradado de página |
| Superficie de panel | `PANEL_TOP` → `PANEL_BOTTOM` | Cards, header, footer |
| Pozos de visualización | `WELL` `#0B0616` | Event Field, scopes, step editor, preset well |
| Texto primario | `TEXT` `#E8F7FA` | Etiquetas y valores |
| Texto secundario | `MUTED` `#7FA3B8` | Unidades, hints, meta |
| Lente / cian | `CYAN` `#22D3EE` | Timeline base, grilla lensada, foco, capa A |
| Lente claro | `CYAN_LIGHT` `#8CF4FF` | Waveform, ticks, LEDs |
| Disco / ámbar | `AMBER` `#DC9E4C` | Acreción, aftertouch, capa E, avisos |
| Secundario / magenta | `MAGENTA` `#C04CF0` | Copia fracturada, cuerpo resonante, capa B |
| Frío profundo | `VIOLET` `#7C4DFF` | Relleno de espectro y grilla secundaria; nunca texto |
| Colapso / rosa | `PINK` `#FF5CA8` | Freeze, pulso, capa D, TC |
| Núcleo | `MIST` `#F3F8FB` | Anillo de fotones, picos de meter |
| Horizonte | `INK` `#05020A` | Disco negro, teclas negras |
| Éxito / error / warning | `SUCCESS` / `DANGER` / `AMBER` | Badges y estados |
| Foco | `CYAN` | Anillo de 2 px, siempre cian |

Reglas duras:

- `VIOLET` y `DIM` **no** se usan para texto normal.
- El foco es siempre **cian**; magenta nunca significa foco.
- El estado seleccionado agrega **barra superior de 2 px + relleno**, no solo
  color.
- El glow son **dos o tres trazos translúcidos**, nunca blur y nunca detrás de
  texto.
- El texto nunca se dibuja sobre el horizonte ni sobre el disco: va en el pozo,
  en el panel o en un gutter limpio.

### 1.3 Tipografía

Se usan las familias embebidas por el tema común. No se carga ninguna fuente
nueva.

| Rol | Helper | Tamaño / peso | Ejemplo |
| --- | --- | --- | --- |
| Wordmark | `font_wordmark` | 22 px (18 px en mockup por espacio) | `FRACTURE` |
| Título de página | `font_ui_semibold` | 12 px | `IDENTITY` |
| Título de card | `font_ui_semibold` | 10.5–11 px | `EVENT FIELD` |
| Etiqueta de parámetro | `font_data` | 7 px, mayúsculas | `FRACTURE` |
| Valor | `font_data` | 8.5 px | `0.62` / `−6.0 dB` |
| Valor grande | `font_data_medium` | 13.5–16 px | `0.62` en la rail |
| HUD / meta | `font_data` | 6.5–7 px | `A · TEMPORAL SHATTER` |
| Key label | `font_data` | 6.5 px | `C3` |
| Micro-lectura | `font_data` | 4.5–5 px | `FROZEN`, `T5`, número de voz |

Los valores en vivo (dB, Hz, ms, eventos/s, CV, silencio, CPU, aftertouch,
tiempo) son siempre monoespaciados para que los dígitos no desplacen el layout.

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

### 1.5 Glow, scanlines, grilla lensada y texturas

- **Glow:** halo de 5 px al 30 % + trazo nítido de 2–3 px. En cards, tres trazos
  expandidos a ≤ 30 % alpha, por fuera del borde. Nunca blur.
- **Scanlines:** solo dentro de pozos de visualización (`WELL`), líneas
  horizontales de 1 px cada 4 px con alpha 8–12. Son estáticas; no scrollean y
  no usan RNG por frame. Se desactivan con *reduced motion*.
- **Grilla espaciotemporal lensada:** líneas verticales y horizontales
  muestreadas cada 8 px (16 px en compacto) y desplazadas por una función
  determinista de lente: `s = 1 + k / (r² + 900)`, con tope 2,6 y giro tangencial
  de hasta 0,38 rad. Se dibuja con `Shape::line` sobre `Vec<Pos2>` preasignado.
  Sin RNG por frame. En *reduced motion* es estática.
- **Horizonte de sucesos:** disco `INK` con borde negro y anillo de fotones
  `MIST`/`AMBER` de 1,6 px, con dos halos translúcidos (4,8 px al 16 % y 2,6 px
  al 18 %). Sin blur.
- **Disco de acreción:** elipse inclinada −13°/−15°, capas magenta, ámbar y
  marfil. La mitad frontal es más brillante; el punto caliente está en el lado
  que se acerca. La mitad trasera es más fría y tenue.
- **Redshift / blueshift:** el lado izquierdo usa cian/azul de lente; el derecho,
  ámbar/naranja y magenta. Se rotula `BLUESHIFT` y `REDSHIFT` (más `z 0.37` en
  IDENTITY). El color no es el único indicador: el texto y la posición también lo
  dicen.
- **Grietas abstractas:** 3–5 polilíneas finas (1 px, alpha 40) con quiebres de
  2–6 px, precalculadas una vez a partir de una semilla constante. No son
  imágenes ni texturas raster.
- **Lluvia de datos:** segmentos verticales de 3–12 px con alpha 0,03–0,16 y
  polilíneas de fractura de 1 px. Decorativas, estáticas y deterministas.
- **Grano:** opcional y estático (patrón const de 8 × 8), alpha ≤ 6, solo en el
  fondo del canvas. Se apaga en *reduced motion* y en el modo compacto.

**Sin assets:** prohibido PNG/JPG/SVG de fondo, logos de terceros o capturas.
Todo es vectorial.

### 1.6 Animación

| Elemento | Duración / tasa | Nota |
| --- | --- | --- |
| Hover / focus / selección | 120 ms (`animation_time`) | Token del tema |
| Cambio de página | 120 ms crossfade de opacidad | Sin desplazamiento |
| LEDs de voz | 80 ms attack, 300 ms release | Solo opacidad |
| Medidores | 20 px/s de caída de peak | Igual que `StereoMeter` |
| Event Field | 30 fps; 20 fps para espectro | Se detiene si no es visible |
| Lensed grid | 30 fps; estática en reduced motion | Determinista |
| Reloj de dilatación | 10 fps; manecillas suaves | No es un parámetro |
| Freeze ring | Sin animación continua; solo transición de estado | El anillo “se detiene” |
| Stage transition | 0,3–2,5 s crossfade de capas | Histéresis, no salto |
| Ribbon / trail | 300 ms de desvanecimiento | Igual que el widget común |

**Reduced motion** es una preferencia de UI (no un parámetro de audio), accesible
desde el menú de la rueda dentada del header. Desactiva halos animados,
scanlines, grano, pulso de eventos y crossfade de página; la grilla lensada se
vuelve estática y los visualizadores siguen a 10 fps con formas estáticas. No
altera el audio.

---

## 2. Layout 1280 × 800

### 2.1 Por qué 1280 × 800 y no 1100 × 700

Fracture necesita más ancho y algo más de alto por tres razones concretas:

1. **Rail IDENTITY de 11 controles.** 2 columnas × 6 filas de knobs de 52–76 px
   con etiqueta, valor, chip de capa y etapa ocupan 208 × 568 px. En 1100 de
   ancho, la rail de 224 px deja 844 px de página; el Event Field cae por debajo
   de 320 px y los ticks de evento se vuelven ilegibles.
2. **Event Field como elemento central.** MAIN necesita un campo de
   ~1004 × 240 px para mostrar horizonte, disco, grilla lensada, timelines,
   ticks de evento, densidad y bandas de silencio sin amontonarlos.
3. **Footer completo.** Keyboard de 2 octavas (14 teclas blancas), 16 LEDs de
   voz, 16 barras de aftertouch y medidor estéreo no entran en 700 de alto sin
   recortar el footer o reducir el teclado por debajo de 72 px.

1280 × 800 conserva la relación 16:10, es múltiplo de 4 y deja 64 px de header +
112 px de footer + 624 px de cuerpo. El mínimo sigue siendo **1000 × 640** y el
máximo **1920 × 1200**.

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
│ IDENTITY     │ PAGE                                                          │
│ RAIL 224×624 │ 1024×624                                                      │
│ x=16..240    │ x=252..1276                                                   │
│              │                                                               │
│              │                                                               │
├──────────────┴───────────────────────────────────────────────────────────────┤ y=688
│ FOOTER                                                              1280×112 │
└──────────────────────────────────────────────────────────────────────────────┘ y=800
```

| Zona | Rect | Contenido |
| --- | --- | --- |
| Header | `0, 0, 1280 × 64` | Marca, preset, prev/next, categoría, STAGE, SYNC/BPM, CPU, voces, MPE, A/B, ADV, settings |
| Rail | `16, 80, 224 × 600` | 11 knobs de identidad (2 × 6) + celda STAGE |
| Página | `252, 80, 1024 × 600` | Título, tabs internos, cards, visualizador, hints |
| Footer | `0, 688, 1280 × 112` | Keyboard 2 octavas, 16 LEDs, 16 AT bars, meter L/R, latencia |

Dentro de la página:

```text
x=252 ─────────────────────────────────────────────── x=1276
  título (24 px) + meta a la derecha + chip STAGE
  ┌──────────────────────────────────────────────┐  ┌──────────────────┐
  │ CONTENIDO / EVENT FIELD  1004 × 240–520      │  │ lectura / leyenda│
  │ cards apiladas o 2 columnas                  │  │ 368 o full width │
  └──────────────────────────────────────────────┘  └──────────────────┘
  gap 16 px
```

En páginas de motor, el contenido se organiza en dos columnas: card de controles
`620–640 px` y visualizador `356–368 px`. En MAIN e IDENTITY, el Event Field y el
mapa ocupan el ancho completo de la página.

### 2.3 Escalado y responsive (scale-to-fit, sin `set_zoom_factor`)

La UI se autora en puntos lógicos de 1280 × 800. En runtime:

```text
fit   = min(viewport.w / 1280, viewport.h / 800)
scale = fit.clamp(0.05, 4.0)
if fit < 0.78:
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
5. `ui.set_clip_rect(canvas_rect)` para que el glow y la grilla lensada no
   invadan el letterbox.
6. Si `fit < 0.78`, no se reduce más el texto: se envuelve el canvas en
   `ScrollArea::both()` con un viewport mínimo de 1000 × 640. El footer sigue
   alcanzable.
7. HiDPI: no hay assets raster; egui re-tesela los vectores. Los snapshots de
   test se generan a 1.0, 1.25 y 2.0 `pixels_per_point`.
8. **Modo compacto** (viewport < 1000 × 640 o altura < 640): se apaga el campo
   decorativo, scanlines, grano, disco de acreción y lluvia de datos; se mantiene
   la disposición y se habilita scroll. La grilla lensada baja a muestreo de
   16 px. No se reflowan controles: un solo layout evita dos sistemas de
   coordenadas.
9. **Scale-to-fit no es zoom de texto.** El texto escala con la capa; el mínimo
   lógico sigue siendo 6.5 px para labels y 8.5 px para valores. No se compensa
   la escala reduciendo tipografía.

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
| Ancho de columna de knob | 88–100 px |
| Altura de slider | 20 px (track 5) |
| Altura de segmented | 26 px |
| Altura de botón | 26 px |
| Altura de chip | 22 px |
| Celda de rail | 100 × 88 px |

---

## 3. Páginas, secciones y navegación

### 3.1 Navegación principal

Ocho tabs en una barra horizontal debajo del título de página, alineadas a la
izquierda, con meta a la derecha. La tab activa lleva barra superior de 2 px y
relleno del acento; las inactivas son texto `MUTED`.

```text
MAIN · IDENTITY · FRACTURE · RESONANCE · ATMOSPHERE · TRANSIENT · TEMPORAL · OUTPUT
```

- **MAIN** — performance, gesto de stutter/fracture, Event Field, teclado.
- **IDENTITY** — mapa de las capas A–E, etapa, prioridad de eventos y lectura de
  los once controles; la rail es la versión interactiva.
- **FRACTURE** — Digital Fracture (`df_*`), fuente y rotura (capas A/B).
- **RESONANCE** — Cinematic Resonance (`cr_*` + `resonator_modes`), cuerpo y cola
  (capas B/D).
- **ATMOSPHERE** — Cosmic Atmosphere (`ca_*`), aire y desintegración (capa D).
- **TRANSIENT** — Procedural Transient (`pt_*`), ataque e impacto (capas A/E).
- **TEMPORAL** — Temporal Modulation (`tm_*`, `tm2_*`) y Temporal Collapse
  (`tc_*`) en sub-tabs `MOD` / `COLLAPSE` (capas A–E).
- **OUTPUT** — cadena (`chain_*`, `chorus_*`, `reverb_*`) + master y limiter
  (capa E).

La página es estado de UI (`UiPage`), no parámetro. Se recuerda durante la sesión
del editor; no se serializa en el estado VST3.

Atajos:

| Acción | Atajo |
| --- | --- |
| Página siguiente / anterior | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| Página 1..8 | `Ctrl+1`..`Ctrl+8` |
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
| Highlight de capa | `Ctrl+Shift+L` (alterna el resaltado A–E en la rail) |

No hay atajos de una sola tecla sin foco, salvo `Esc`.

### 3.2 Matriz páginas ↔ capas A–E ↔ controles

| Página | Capas | Motores | Controles de página | Controles de identidad que la afectan (rail) |
| --- | --- | --- | --- | --- |
| **MAIN** | A, E (todas en el gesto) | DF, CR, PT, TC, GLOBAL | `velocity_sens`, `key_track`, `aftertouch_*`, `modwheel_collapse`, `voice_*`, `glide_ms`, `pitch_bend_range`, `tuning_ref_hz` | `id_fracture`, `id_density`, `id_instability`, `id_void`, `id_collapse` |
| **IDENTITY** | A–E | Todos (mapa) | Ninguno interactivo; mapa y lectura | Los 11 `id_*` |
| **FRACTURE** | A, B | DF, PT | `df_on`, `df_level`, `df_pitch`, `df_wave`, `df_fracture`, `df_fold`, `df_pulse_width`, `df_fine`, `df_detune`, `df_phase`, `df_sub_*`, `df_noise_*`, `df_drive` | `id_fracture`, `id_shatter`, `id_metallic`, `id_tearing` |
| **RESONANCE** | B, D | CR | `cr_*` (14), `resonator_modes` | `id_metallic`, `id_tearing`, `id_resonance`, `id_collapse` |
| **ATMOSPHERE** | D | CA | `ca_*` (13) | `id_evolution`, `id_collapse`, `id_void` |
| **TRANSIENT** | A, E | PT | `pt_*` (9) | `id_shatter`, `id_fracture`, `id_void` |
| **TEMPORAL · MOD** | A–E | TM | `tm_*` (15), `tm2_*` (3) | `id_density`, `id_instability`, `id_collapse`, `id_evolution` |
| **TEMPORAL · COLLAPSE** | C, D, E | TC | `tc_*` (15) | `id_collapse`, `id_void`, `id_suction` |
| **OUTPUT** | E | CHAIN, GLOBAL | `master_*` (4), `chain_*` (3), EQ (3), chorus (4), reverb (8) | `id_void`, `id_suction`, `id_collapse` |
| **ADVANCED** | — | ADV, GLOBAL, DF | 10 IDs Advanced + 6 macros legacy | Ninguno; es configuración |

Regla de lectura: la columna “controles de identidad” indica qué knobs de la rail
modulan esa página; **no** significa que se dupliquen dentro de la página. La rail
es global y única.

### 3.3 MAIN — gesto y Event Field

**Objetivo:** tocar el gesto de stutter/fracture y entender qué está pasando en
el tiempo, la densidad y el silencio, en una sola pantalla.

La página no repite los once knobs de la rail. El gesto principal se compone de:

1. **Rail IDENTITY** con FRACTURE como knob héroe (76 px) y el resto de los
   controles.
2. **Event Field** (visualizador central) con agujero negro, relatividad,
   timelines y carriles de evento/densidad/silencio.
3. **Ribbon FRACTURE SCRUB**, un gesto momentáneo que escribe un delta sobre
   `id_fracture` mientras se arrastra y vuelve al valor base en 300 ms.
4. **STAGE** readout: etapa derivada, valor de FRACTURE, capas dominantes y
   estado de freeze/void.

Controles de página (no duplican IDs de la rail):

| Grupo | ID | Control |
| --- | --- | --- |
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

**Ribbon FRACTURE SCRUB:** no es pitch bend. Escribe un **delta** sobre
`id_fracture` mientras se arrastra y vuelve al valor base al soltar; no compite
con la automatización del host porque solo actúa durante el gesto (pointer down).
Etiqueta visible: `FRACTURE SCRUB`; lectura `+0.14`, `−0.08` o `CENTER`. Si
`id_fracture = 0`, el primer arrastre a la derecha inicia la etapa Instability.

**Stage readout:** `BYPASS · INSTABILITY · TEMPORAL DISTORTION · FRACTURE ·
COLLAPSE · VOID`, con el valor de `id_fracture`, una barra de histéresis y chips
de capa (`A 0.70`, `B 0.75`, …). No es un control: es lectura derivada.

Visualizador: **Event Field** (ver §6.1).

Extras: keyboard de audición C3–B4; LEDs de 16 voces; 16 barras de aftertouch;
meter L/R.

### 3.4 IDENTITY — mapa de identidad y capas A–E

**Objetivo:** explicar y leer la identidad sin duplicar controles. IDENTITY es la
página de mapa; la rail es la superficie interactiva.

Layout:

- **Relativity Field** (`252, 144, 1004 × 240`): horizonte, disco, grilla
  lensada, anillos de capa A–E, reloj de dilatación, etapa y flechas de
  control→capa.
- **Group cards read-only** (`252, 396`): cuatro cards de `240 × 168` con gap 8:
  GESTO, TIEMPO, MATERIA y GRAVEDAD. Cada card lista los controles de su grupo
  con valor actual, tipo (M/E/H), capas y un texto `EDIT IN RAIL`. No hay knobs
  interactivos en esta página.
- **Event priority** (`252, 572, 620 × 96`): pila `E > C > A > B > D`, reglas de
  override, freeze vs void.
- **Layer presence** (`888, 572, 368 × 96`): barras A–E con la presencia
  perceptual de la etapa actual (tabla §3.12) y la histéresis resumida.

Controles interactivos de página: **ninguno**. Los once `id_*` se editan en la
rail. Esto evita el doble control del mismo ID y mantiene una sola fuente de
verdad.

Interacciones de lectura:

- Click en un chip de capa (`A`..`E`) resalta en la rail los controles que la
  alimentan y atenúa el resto; no cambia valores.
- Click en una etapa del diagrama de histéresis muestra el umbral, el dwell y el
  crossfade; no fuerza la etapa.
- Hover en una flecha control→capa muestra el destino y el efecto audible en un
  tooltip; no abre un editor nuevo.

Visualizador: **Layer Map** (ver §6.2).

Meta de página: `A–E · 11 CONTROLS · STAGE <etapa>`.

### 3.5 FRACTURE — Digital Fracture (A/B)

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

La página muestra el vínculo con la identidad: `id_fracture` y `id_shatter` en la
rail; `df_fracture` es un parámetro de fuente, no el macro de etapa. El usuario
debe poder distinguir `FRACTURE` (rail, gesto temporal) de `DF FRACTURE`
(parámetro de waveform). El meta de página lo dice: `DF · SOURCE · A/B`.

Visualizador: **DF Scope** (2 ciclos, principal cian, copia fracturada magenta,
marcas de phase reset y de burst).

### 3.6 RESONANCE — Cinematic Resonance (B/D)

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

Meta: `CR · BODY · B/D`. La página explica que `id_metallic` decide **cuánto
metal** hay y `id_tearing` decide **cuánto se rompe**.

Visualizador: **Modal Bars** (8 o 16 barras de decay ordenadas por frecuencia; la
distribución cambia con el material y con `cr_inharmonic`).

### 3.7 ATMOSPHERE — Cosmic Atmosphere (D)

Controles (13 IDs):

| Fila | IDs |
| --- | --- |
| Capa | `ca_on`, `ca_level`, `ca_pitch` |
| Air voices | `ca_voices` (1..4), `ca_detune`, `ca_spread` |
| Timbre | `ca_formant`, `ca_air`, `ca_noise` |
| Movimiento | `ca_evolution`, `ca_choir`, `ca_octave_mix`, `ca_phase` |

Card `AIR` (esencial: on, level, voices, formant, air, evolution) y card
`VOICE` (detune, spread, noise, choir, octave, phase) en `ADV`.

Meta: `CA · AIR · D`. `id_evolution` y `id_collapse` mueven la desintegración;
`id_void` la corta.

Visualizador: **CA Spectrum** (espectro suave de air voices y formantes a 20 Hz,
con bandas congeladas cuando el freeze está activo).

### 3.8 TRANSIENT — Procedural Transient (A/E)

Controles (9 IDs):

| Fila | IDs |
| --- | --- |
| Ataque | `pt_on`, `pt_character` (Segmented 5: CLICK / STRIKE / BOW / BREATH / SHATTER) |
| Envolvente | `pt_level`, `pt_decay_ms`, `pt_tone` |
| Performance | `pt_velocity`, `pt_random` |
| Ruteo | `pt_resonator_send`, `pt_direct_send` |

Meta: `PT · ATTACK · A/E`. `id_shatter` convierte el ataque en bursts continuos;
`id_void` decide si el ataque desemboca en silencio.

Visualizador: **Transient Scope** (envolvente del carácter seleccionado, con
marcas de impacto y de gap).

### 3.9 TEMPORAL — modulación, scheduler y colapso (A–E)

Sub-tabs:

- **MOD** — 18 IDs: `tm_on`, `tm_rate_hz`, `tm_sync`, `tm_division`, `tm_shape`,
  `tm_phase`, `tm_pitch_depth`, `tm_cutoff_depth`, `tm_resonance_depth`,
  `tm_pan_depth`, `tm_collapse_depth`, `tm_chaos`, `tm_step_count`,
  `tm_step_smooth`, `tm_per_voice`, `tm2_rate_hz`, `tm2_shape`, `tm2_depth`.
- **COLLAPSE** — 15 IDs: `tc_on`, `tc_amount`, `tc_freeze`, `tc_freeze_amount`,
  `tc_time`, `tc_feedback`, `tc_diffusion`, `tc_damping`, `tc_pitch_drift`,
  `tc_pitch_quantize`, `tc_pulse_division`, `tc_pulse_depth`, `tc_blur`,
  `tc_mix`, `tc_routing`.

**MOD layout:** LFO1 card (`tm_rate_hz` / `tm_division` según `tm_sync`,
`tm_shape`, `tm_phase`, `tm_pitch_depth`, `tm_cutoff_depth`, `tm_resonance_depth`,
`tm_pan_depth`, `tm_collapse_depth`, `tm_chaos`); Sequencer card (16 celdas,
`tm_step_count`, `tm_step_smooth`, `tm_per_voice`); Drift card (`tm2_rate_hz`,
`tm2_shape`, `tm2_depth`); **Scheduler lanes** (read-only): densidad, gaps,
resets y silencios.

**COLLAPSE layout:** Collapse card (`tc_on`, `tc_amount`, `tc_mix`,
`tc_routing`); Freeze card (`tc_freeze`, `tc_freeze_amount`, `tc_time`,
`tc_feedback`, `tc_diffusion`, `tc_damping`); Warp card (`tc_pitch_drift`,
`tc_pitch_quantize`, `tc_pulse_division`, `tc_pulse_depth`, `tc_blur`); **Void
shape** (read-only): silencio, ducking y corte de reverb.

Visualizadores: **LFO / Step Clock + Scheduler Lanes** y **Collapse Field**
(anillo que se detiene con `tc_freeze`, bandas de freeze y forma de silencio).

**Nota de contrato — step editor:** los valores de los 16 pasos son
deterministas (`hash(seed + índice)`), **no** parámetros de §7. Por eso el step
editor es **de solo lectura**: muestra la forma generada y resalta el paso
actual. Arrastrar sobre las celdas mueve la fase de audición (estado de UI) y
`tm_step_count` se edita con drag en el borde derecho. Editar valores por paso
requeriría 16 IDs nuevos y un bump de schema; queda fuera de v1.

### 3.10 OUTPUT — cadena, master y limiter (E)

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

La página muestra la capa E: `id_void` corta o duckea la reverb, `id_suction`
alimenta el impacto y `id_collapse` decide si la cola se congela. El flow debe
reflejar esos tres estados: `REVERB CUT`, `DUCK −24 dB`, `FREEZE TAIL`.

Visualizador: **Output Meter** (L/R + correlación), el flow de cadena y una
**silence envelope** de la capa E.

### 3.11 Drawer ADVANCED y settings

El drawer se abre desde el icono de engranaje del header o `Ctrl+,` (no es una
página). Contiene los 10 IDs Advanced, los 6 macros legacy y el diagnóstico:

| Grupo | IDs |
| --- | --- |
| Calidad | `oversample` (1× / 2× / 4×), `quality` (DRAFT / NORMAL / HIGH) |
| Determinismo | `rng_seed`, `phase_random`, `osc_drift` |
| Suavizado | `smoothing_ms`, `dc_block_on` |
| Voces | `voice_steal_mode` (OLDEST / QUIETEST / LOWEST), `mono_retrigger` |
| MIDI | `midi_channel` (OMNI / 1..16) |
| **Legacy macros** | `macro_fracture`, `macro_resonance`, `macro_atmosphere`, `macro_collapse`, `macro_motion`, `macro_tone` (neutral 0.50) |
| Diagnóstico | `NaN`, `DROP`, CPU, `STAGE`, `EVENTS/s`, `SILENCE`, freeze/void |

`oversample`, `quality`, `rng_seed` y `resonator_modes` muestran un badge
`RESET` y un tooltip que advierte que cambiarlos durante una nota puede producir
un click/reset controlado (§11.5).

**LEGACY MACROS** es un disclosure cerrado por defecto, con el texto “v0.2.1
compatibility offsets; not part of the identity gesture”. Se muestran knobs
S/M de 38–52 px y un badge `COMPAT` si alguno está fuera de 0.50. No se
duplican en ninguna página.

Preferencias de UI (no parámetros): `reduced_motion`, `show_tooltips`,
`compact_backdrop`, `keyboard_octave` (C2–C4 de audición), `identity_highlight`
(resaltado A–E). Se guardan solo en la sesión del editor.

### 3.12 Etapa, histéresis y presencia de capas

La etapa es **derivada**, no un parámetro nuevo. Se calcula con `id_fracture` y
`id_evolution`:

```text
stage_target = clamp(id_fracture + 0.25 · (id_evolution − 0.5), 0, 1)
stage_smooth = one_pole(stage_target, T = 0.3..2.5 s)
```

| Etapa | `id_fracture` | Intención | Densidad | Gap | Sub | Metal | Void |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| **BYPASS** | 0.00 exacto | Sonido v0.2.1 | Base | — | — | — | — |
| **INSTABILITY** | 0.00–0.18 | Presión, algo no está bien | 1–3/s | 0–10 ms | 0.20 | 0.10 | 0.00 |
| **TEMPORAL DISTORTION** | 0.18–0.42 | El tiempo se estira y se adelanta | 3–8/s | 10–30 ms | 0.30 | 0.30 | 0.05 |
| **FRACTURE** | 0.42–0.68 | La estructura se rompe | 8–18/s | 15–50 ms | 0.50 | 0.80 | 0.10 |
| **COLLAPSE** | 0.68–0.88 | Todo cae hacia adentro | 12–30/s | 30–80 ms | 1.00 | 0.55 | 0.40 |
| **VOID** | 0.88–1.00 | Silencio que sigue sonando | 0–3/s | 120–600 ms | 0.30 | 0.10 | 1.00 |

Transiciones (histéresis y dwell; no se salta de Void a Instability):

| Transición | Subida | Bajada | Dwell mínimo | Crossfade | Evento |
| --- | ---: | ---: | ---: | ---: | --- |
| Instability → Temporal Distortion | 0.18 | 0.14 | 300 ms | 1.2 s | Primer gap audible |
| Temporal Distortion → Fracture | 0.42 | 0.36 | 250 ms | 0.8 s | Primer tearing |
| Fracture → Collapse | 0.68 | 0.60 | 200 ms | 0.6 s | Sub drop |
| Collapse → Void | 0.88 | 0.80 | 400 ms | 0.4 s | Corte de reverb |
| Void → Collapse | 0.72 | 0.80 | 800 ms | 2.5 s | Bloom inverso |
| Collapse → Fracture | 0.58 | 0.62 | 500 ms | 1.5 s | Reconstrucción |

Presencia perceptual por etapa (la UI la usa para las barras A–E):

| Etapa | A | B | C | D | E |
| --- | ---: | ---: | ---: | ---: | ---: |
| Instability | 0.15 | 0.10 | 0.05 | 0.05 | 0.00 |
| Temporal Distortion | 0.35 | 0.30 | 0.15 | 0.15 | 0.05 |
| Fracture | 0.55 | 0.75 | 0.45 | 0.25 | 0.30 |
| Collapse | 0.35 | 0.55 | 0.85 | 0.70 | 0.65 |
| Void | 0.05 | 0.10 | 0.20 | 0.45 | 1.00 |

La etapa es una **lectura**, no un sexto control. El usuario la mueve con
FRACTURE, EVOLUTION y los controles de capa; la UI solo la muestra.

---

## 4. Jerarquía de información

### 4.1 Regla de tres niveles

Cada página tiene como máximo:

1. **Esencial (siempre visible):** 5–7 controles que definen el carácter.
2. **Secundario (visible):** 3–5 controles de ajuste fino.
3. **Avanzado (disclosure `ADV`):** el resto, cerrado por defecto.

La rail IDENTITY es global y se cuenta aparte: sus once knobs están siempre
visibles y son la superficie de performance. El presupuesto de **12 knobs
simultáneos** aplica al **cuerpo de la página**, no a la rail.

Ninguna página muestra más de **3 cards abiertas** en el cuerpo. Si un motor
supera ese número, el excedente va a `ADV`.

### 4.2 Esencial vs avanzado por página

| Página | Esencial | Avanzado (`ADV`) |
| --- | --- | --- |
| MAIN | rail 11 + 6 perform + 5 voz/global + Event Field + ribbon | legacy macros en ADVANCED; settings de UI |
| IDENTITY | rail 11 + Layer Map + group cards read-only + etapa | sin `ADV` propio |
| FRACTURE | on, level, wave, fracture, fold, pitch | fine, pw, detune, phase, sub, noise, drive |
| RESONANCE | on, level, material, decay, damping, excitation | brightness, inharmonic, bow, stretch, spread, resonance, key_track, modes |
| ATMOSPHERE | on, level, voices, formant, air, evolution | pitch, detune, spread, noise, choir, octave, phase |
| TRANSIENT | on, character, level, decay, tone | velocity, random, sends |
| TEMPORAL MOD | on, rate/div, shape, cutoff depth, steps, chaos | pitch/reso/pan/collapse depths, smooth, per-voice, drift |
| TEMPORAL COLLAPSE | on, amount, freeze, time, mix, routing | freeze amount, feedback, diffusion, damping, drift, quantize, pulse, blur |
| OUTPUT | master, width, limiter, drive, tone, reverb mix | EQ, chorus, reverb size/decay/damp/predelay/width |
| ADVANCED | quality, determinism, voices, MIDI | legacy macros, diagnóstico |

### 4.3 Preset browser

- Se abre con click en el nombre del preset, `Ctrl+P`, o la categoría.
- Tamaño 720 × 520, centrado en el canvas, `GlowPanel` con acento magenta.
- Búsqueda por nombre, categoría, descripción y tags.
- Filtros por las 8 categorías del schema: `IMPACT`, `DRONE`, `PULSE`, `GLASS`,
  `NOIR`, `COSMIC`, `COLLAPSE`, `HYBRID`.
- Lista agrupada por categoría, filas de 24 px, selección con barra + relleno.
- Navegación: `↑`/`↓`, `Enter` aplica, `Esc` cierra, `Home`/`End` extremos.
- Estado vacío: “No presets match this search.” con acción `CLEAR FILTER`.
- Sin “Save” en v1: chip `READ-ONLY BANK` + texto “El host guarda la edición”.
- Aplicar un preset es una acción destructiva para el undo de UI: empuja el
  estado actual al stack de undo (1 nivel).
- Un preset v1 sin `id_*` se muestra con badge `v1 · COMPAT` y los `id_*` quedan
  en su default; un preset de identidad muestra badge `IDENTITY` y `stage_hint`.

### 4.4 A/B, Init y undo de UI

No hay parámetros nuevos. Todo se implementa en memoria de UI sobre los **144
IDs**.

- **A/B:** dos slots `[(String, f32); 144]` capturados con el adaptador de
  presets (normalizado). `Ctrl+B` conmuta aplicando el slot con
  `_internal_set_normalized_value`; `Ctrl+Shift+B` copia A→B. La UI muestra
  `A` o `B` en el header.
- **Init:** aplica `FractureParams::default()` mapeado por ID. Pide confirmación
  (`APPLY INIT?` / `CANCEL`) porque descarta la edición. Los `id_*` vuelven a
  `0.00` (o `0.50` para DENSITY) y los `macro_*` a `0.50`.
- **Undo de UI:** un solo nivel, solo para `preset apply`, `init` y `A/B switch`.
  No se implementa undo por knob. `Ctrl+Z` restaura el snapshot previo y muestra
  `UNDO: <acción>`. El stack se limpia al cambiar de página o al cerrar el
  editor.

### 4.5 Anti-sobrecarga

- No se muestran dos controles interactivos para el mismo ID en la misma página.
  IDENTITY muestra lecturas, no knobs; la rail es la única superficie de los
  `id_*`.
- Los controles deshabilitados por contexto (`df_pulse_width` fuera de PLS,
  `tm_rate_hz` con `tm_sync` activo, `tm_division` con `tm_sync` apagado) se
  **atenúan al 47 %** pero siguen siendo editables y accesibles; nunca se
  ocultan, para que el preset no cambie de layout.
- Los valores derivados (efectivos por macro o por etapa) se muestran como una
  **línea fantasma** en el knob base y como texto en el tooltip; no se crean
  knobs duplicados.
- Los hints de página son una sola línea de 7 px `MUTED` bajo el título; no hay
  párrafos de ayuda dentro del canvas.
- El Event Field no compite con los controles: los ticks y las bandas viven
  dentro de su pozo y no se dibujan sobre labels.

---

## 5. Componentes

Todos los componentes respetan la convención de `klyntone-plugin-common`:
getter `&dyn Fn() -> T` una vez por frame, setter `&mut dyn FnMut(T)` solo si el
valor cambió, IDs explícitos, sin estado de audio.

### 5.1 Identity knob (rail)

Los once controles de la rail, con su tipo, default, curva y capas:

| Control | ID | Tipo | Default | Curva | Capas |
| --- | --- | --- | ---: | --- | --- |
| FRACTURE | `id_fracture` | M | 0.00 | S con meseta 0.42–0.68 | A/B/C/E |
| SHATTER | `id_shatter` | E | 0.00 | Exponencial | A |
| DENSITY | `id_density` | E | 0.50 | Logarítmica | A/B |
| INSTABILITY | `id_instability` | E | 0.00 | Lineal con umbral | A / scheduler |
| METALLIC | `id_metallic` | E | 0.00 | Exponencial | B |
| SUCTION | `id_suction` | E | 0.00 | Cuadrática | C |
| TEARING | `id_tearing` | E | 0.00 | Exponencial | B |
| COLLAPSE | `id_collapse` | M | 0.00 | S con histéresis | C/D |
| EVOLUTION | `id_evolution` | M | 0.00 | Lineal lenta | D / etapa |
| VOID | `id_void` | M | 0.00 | Cuadrática | E |
| RESONANCE | `id_resonance` | H | 0.00 | Logarítmica | B/D |

`M` = macro de gesto; `E` = motor directo; `H` = híbrido. Los macros modulan,
no reemplazan, a los parámetros de motor. Un `id_*` en su default no produce el
efecto; en 1.0 llega al máximo musical usable, no al máximo absoluto del DSP.

- Tamaños: FRACTURE 76 px; macros/híbridos (COLLAPSE, EVOLUTION, VOID,
  RESONANCE) 64 px; motores (SHATTER, DENSITY, INSTABILITY, METALLIC, SUCTION,
  TEARING) 52–56 px.
- Rango 0..1; default por ID: `id_density = 0.50`, el resto `0.00`.
- Arco de 270°; marca de default (no siempre 0.5). DENSITY tiene detent central
  en 0.50; FRACTURE tiene una **meseta visual** entre 0.42 y 0.68 (etapa
  Fracture) y bandas de etapa en el arco.
- El arco de FRACTURE se divide en cinco segmentos de etapa (cian, magenta,
  ámbar, rosa, violeta), con una línea de etapa actual. El color no es el único
  indicador: el label `STAGE` y el texto de etapa también lo dicen.
- Valor grande 13.5–16 px debajo; label 7 px arriba; chip de capa (`A`, `B`,
  `A/B`, `C/D`, `E`) a la derecha del label.
- Tooltip: destinos de capa y de motor, p. ej. `FRACTURE → stage + A/B/C ·
  DENSITY → scheduler`, `METALLIC → B + CR`, `VOID → E + reverb`.
- Hover: halo + ticks brillantes. Drag vertical 1 px = 1/180 del rango; Shift
  10× fino; rueda 1 %; doble click = default del ID.
- Acceso: `WidgetInfo::slider` con valor, min, max, unidad `%` y nombre; el chip
  de capa va en la descripción accesible.

### 5.2 Knob estándar (M / S)

- M = 52 px (síntesis), S = 38 px (avanzados).
- Mismo comportamiento que el identity knob pero sin bandas de etapa salvo que
  el parámetro sea de etapa.
- Curva: **la misma que el parámetro**. Los parámetros logarítmicos (Hz, ms, s,
  decay) usan el helper `log_knob` con `log_norm`/`log_value`; los lineales usan
  `linear_knob`. No se inventa una curva distinta en UI.
- Bipolar: el arco se llena desde el centro hacia el lado del valor
  (`chain_tone`, `df_pitch`, `cr_pitch`, `ca_pitch`).
- Unidad y decimales por ID (ver §5.10).
- Los knobs de motor muestran un punto de enlace cuando el `id_*` correspondiente
  está por encima de su default, para que el usuario vea que el macro está
  moviendo ese parámetro.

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
  `tm_sync` está apagado, se resalta con un punto en vez de marco.
- Solo lectura de valores. Drag horizontal mueve el playhead de audición (estado
  de UI); drag en el borde derecho ajusta `tm_step_count` (1..16).
  `tm_step_smooth` es un slider aparte.
- Tooltip por celda: `STEP 07 · 0.62 · deterministic`.
- Acceso: `WidgetInfo::labeled(Role::Group, ...)` con `STEP 7, 0.62`; las celdas
  no son focos individuales para no inflar el orden de tabulación.

### 5.8 Collapse, freeze y void

- **Collapse curve:** gráfico de 356 × 120 en `WELL`. Eje X = `tc_time`
  (5..500 ms, log), eje Y = `tc_feedback` (0..0.95). La curva muestra el tiempo
  efectivo y una zona de inestabilidad (> 0.85) en ámbar. El punto actual es un
  círculo de 4 px con halo.
- **Freeze ring:** anillo de 96 px de diámetro. Gira lentamente cuando
  `tc_freeze = false` y `tc_amount > 0`; se **detiene** y pasa a ámbar cuando
  `tc_freeze = true`, con el texto `FROZEN` y `tc_freeze_amount` en el centro.
  Si el freeze es derivado de `id_collapse` (no del toggle), se rotula
  `AUTO-FREEZE` y se muestra el tiempo restante de recuperación; no se miente
  sobre `tc_freeze`.
- **Freeze cap:** 8 s; después, recuperación obligatoria. La UI muestra
  `FREEZE 6.4 s` y una barra de recuperación.
- **Void shape:** envolvente de 356 × 120 con cuatro partes: **corte** (0,5–20
  ms), **hold** (40–600 ms), **release** (0,3–3 s) y **bloom** (0,5–4 s). Se
  dibuja como un hueco con forma, no como un fader a cero. La etiqueta
  `SILENCE` y la duración acompañan al gráfico.
- **Ducking:** la UI muestra `DUCK −18 dB` / `−24 dB` / `−48 dB` según `id_void`
  y la etapa, con una barra de profundidad. No se inventa una sidechain: es la
  lectura del evento.
- **tc_pulse_depth** se dibuja como un tick que late al ritmo de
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
    porque MPE requiere omni.
- **Indicador de aftertouch global:** barra fina de 14 px con el promedio de
  presión, solo lectura.

### 5.10 Formato de valores por ID

| Tipo | Formato | Ejemplo |
| --- | --- | --- |
| dB | 1 decimal + `dB` | `−6.0 dB` |
| % | entero + `%` | `42%` |
| Hz | < 1000: 1 decimal; ≥ 1000: `k` | `0.50 Hz`, `1.2 kHz` |
| eventos/s | 1 decimal + `/s` | `12.4/s` |
| ms | entero + `ms`; ≥ 1000 → `s` | `180 ms`, `2.5 s` |
| s | 2 decimales + `s` | `3.00 s` |
| st | signo + 1 decimal + `st` | `+12.0 st` |
| ct | signo + entero + `ct` | `+7 ct` |
| ratio | 2 decimales + `×` | `1.00×` |
| CV | 2 decimales | `0.42` |
| enum | label exacto de §7 | `GLASS`, `1/8`, `SERIAL` |
| bool | `ON` / `OFF` | `ON` |
| voices / steps | entero | `04 / 16` |
| etapa | mayúsculas | `FRACTURE` |

Los enums usan los labels de §7.7–§7.10 de la arquitectura, no abreviaturas
inventadas. `tc_time` se muestra en ms aunque el parámetro sea 0..1 (mapeo log
5..500 ms).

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

### 5.12 Rail, STAGE y chips de capa

- La rail se divide en cuatro grupos con micro-headers: `GESTO` (FRACTURE,
  EVOLUTION, VOID), `TIEMPO` (DENSITY, INSTABILITY, COLLAPSE), `MATERIA`
  (SHATTER, METALLIC, TEARING) y `GRAVEDAD` (SUCTION, RESONANCE). Los
  micro-headers se dibujan en la columna izquierda; la columna derecha aloja
  GRAVEDAD y STAGE.
- Layout de 2 columnas × 6 filas:
  - fila 1: FRACTURE · EVOLUTION
  - fila 2: VOID · RESONANCE
  - fila 3: DENSITY · INSTABILITY
  - fila 4: COLLAPSE · SUCTION
  - fila 5: SHATTER · METALLIC
  - fila 6: TEARING · STAGE
- Cada knob lleva un chip de capa (`A`, `B`, `A/B`, `C`, `C/D`, `D`, `E`,
  `A–E`) y, si corresponde, un punto de enlace al motor.
- **Celda STAGE** (100 × 88): etapa actual, `id_fracture`, barras A–E compactas,
  `FREEZE`/`VOID` chips y `EVENTS/s`/`SILENCE` en mono 7 px. No es interactiva;
  es la lectura que evita abrir IDENTITY.
- La rail no muestra los seis `macro_*` legacy; solo los once `id_*` y STAGE.
  Si el usuario necesita compatibilidad v0.2.1, abre `ADVANCED → LEGACY MACROS`.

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
- Si no hay telemetría de eventos, el Event Field dibuja el **modelo** derivado
  de parámetros y lo rotula `MODEL`; nunca finge eventos reales.

### 6.1 Event Field (MAIN)

Combina el agujero negro y la línea de tiempo en un pozo de `1004 × 240` (pozo
interno `980 × 212`). Capas, de atrás hacia adelante:

1. **Lensed grid:** grilla espaciotemporal deformada por el horizonte; se
   muestrea cada 8 px y se recorta al pozo. Determinista y estática en reduced
   motion.
2. **Horizonte y disco:** disco `INK`, anillo de fotones, halos, disco de
   acreción inclinado, lados `BLUESHIFT`/`REDSHIFT`. El radio del horizonte
   crece con `id_void` y con la etapa Void; el disco se atenúa con `id_void` y se
   acelera con `id_collapse`.
3. **Timelines:** waveform de 2 ciclos derivada de `df_wave`,
   `df_pulse_width`, `df_fracture`, `df_fold`; copia fracturada desplazada por
   `df_phase`/`df_detune` en magenta. Se acercan al horizonte y se estiran con
   `id_suction`.
4. **Carriles A–E** (debajo o alrededor de la timeline):
   - **A · SHATTER:** ticks de burst y micro-pulsos; altura = duración;
     opacidad = nivel; separación = densidad.
   - **B · TEARING:** envolvente de parciales/pitch; dientes irregulares.
   - **C · SUCTION:** curva de sub drop y estrechamiento estéreo (`width`).
   - **D · FREEZE:** bandas congeladas, granos y bloom; si `tc_freeze`, las
     bandas se detienen.
   - **E · VOID:** bloques de silencio y ducking; duración 40–600 ms.
5. **Stage ruler:** cinco bandas (`INSTABILITY · DISTORTION · FRACTURE ·
   COLLAPSE · VOID`) con el marcador de etapa y las zonas de histéresis.
6. **Dilation clock:** anillos y manecillas; `CLOCK 0.37`/`1.42×` como lectura
   decorativa, no parámetro.
7. **Readouts:** `EVENTS 12.4/s`, `CV 0.42`, `GAPS 18%`, `SILENCE 12%`,
   `DENSITY 0.58`, `STAGE FRACTURE`, `FREEZE OFF`, `VOID 0.28`.

Interacción: hover sobre un tick muestra `BURST · 18 ms · A · −18 dB`; hover
sobre una banda de silencio muestra `SILENCE · 250 ms · E · DUCK −24 dB`. Click
no cambia audio; solo fija el tooltip. El field es read-only.

Accesibilidad: el field expone un resumen de texto (`Event field: 12.4 events
per second, CV 0.42, gaps 18%, silence 12%, stage Fracture, freeze off`) y el
agujero negro queda fuera del árbol de foco como decoración.

### 6.2 Layer Map (IDENTITY)

- Pozo de `1004 × 260`, con un horizonte más pequeño y cinco anillos/arcos A–E.
- Cada capa tiene un arco de presencia (0..1) y una etiqueta `A TEMPORAL
  SHATTER`, `B METALLIC TEARING`, `C SPATIAL SUCTION`, `D SPECTRAL
  DISINTEGRATION`, `E IMPACT / SILENCE`.
- Las flechas control→capa salen de los group cards y terminan en el arco
  correspondiente; al hacer hover se resalta el control en la rail.
- La etapa se dibuja como una banda curva con histéresis y un marcador; las
  transiciones permitidas se muestran como flechas, y la prohibida
  `VOID → INSTABILITY` como una línea punteada tachada.
- El panel de prioridad `E > C > A > B > D` se dibuja como una pila; si hay
  freeze y void a la vez, se muestra `VOID DUCKS FREEZE`.
- No hay controles interactivos: solo lectura y realce.

### 6.3 DF Scope (FRACTURE)

- 2 ciclos, 356 × 180.
- Principal en cian; copia fracturada en magenta; línea de cero en `LINE`.
- `df_fracture` controla la discontinuidad; `df_fold` el wavefold; `df_drive`
  la saturación visual (no altera el audio dibujado).
- Marcas verticales de **phase reset** y de **burst** cuando el scheduler está
  activo; la marca es lectura, no un control.
- No es un osciloscopio del host: es la fase actual del modelo.

### 6.4 Modal Bars (RESONANCE)

- 8 o 16 barras verticales ordenadas por frecuencia, según `resonator_modes`.
- Altura = decay efectivo; color = magenta con intensidad por `cr_brightness`.
- La distribución de ratios cambia con `cr_material` y `cr_inharmonic`
  (tablas de §6.3 de la arquitectura, replicadas como constantes de dibujo).
- `cr_spread` desplaza pares/nones a izquierda/derecha; se muestra como un
  leve offset horizontal por barra.
- Si `id_tearing` > 0, las barras muestran una deriva de pitch y una copia
  fantasma; si `id_metallic` > 0, la distribución se inclina a metal/glass.

### 6.5 CA Spectrum (ATMOSPHERE)

- Espectro suave de 64 bins, 356 × 160, actualizado a 20 Hz.
- Picos en las frecuencias de formantes (`ca_formant`, `ca_choir`) y una cola de
  aire (`ca_air`, `ca_noise`).
- Color violeta con núcleo pink; sin texto encima.
- En reduced motion, se dibuja como 3 curvas estáticas.
- Si `tc_freeze`, las bandas se congelan y se muestra `FROZEN BANDS`.

### 6.6 Transient Scope (TRANSIENT)

- Envolvente de 356 × 140: ataque, decay y cola según `pt_character`,
  `pt_decay_ms`, `pt_tone`.
- Click = impulso; Strike = bandpass con decay medio; Bow = ataque lento;
  Breath = ruido rosa con formante; Shatter = varios granos internos.
- Color ámbar; el cuerpo se rellena con un mesh de alpha decreciente.
- Si `id_void` > 0, se dibuja una banda de silencio posterior al ataque y una
  flecha `DUCK`.

### 6.7 LFO / Step Clock + Scheduler Lanes (TEMPORAL · MOD)

- Onda del LFO (356 × 120) según `tm_shape`, con la fase actual y el próximo
  paso resaltado.
- 16 celdas de step debajo (ver §5.7).
- `tm_sync` muestra el divisor (`1/8`) y un candado; sin sync muestra `FREE` y
  la tasa en Hz.
- `tm2_*` se dibuja como una segunda traza punteada más lenta.
- **Scheduler lanes** (read-only): densidad (`EVENTS/s`), gaps (`GAPS %`),
  resets y silencios. Son la representación visual de `id_density`,
  `id_instability` y `id_void`; no editan valores.

### 6.8 Collapse Field + Void Shape (TEMPORAL · COLLAPSE)

- 356 × 220: dos líneas de delay (L/R) con el tiempo actual, un anillo de
  freeze, la profundidad de pulso y la forma de silencio.
- `tc_routing` cambia el diagrama:
  - `SERIAL`: dry → TC → out, con crossfade;
  - `SEND`: dry → out y un send a TC;
  - `PARALLEL`: dos ramas equal-power.
- `tc_freeze` detiene el anillo y muestra `FROZEN`; `tc_freeze_amount` se lee en
  el centro.
- `id_collapse` mueve el anillo, el blur y el centro espectral; `id_void` dibuja
  el corte de reverb y la banda de silencio.
- El freeze derivado se rotula `AUTO-FREEZE` y muestra la recuperación.

### 6.9 Output Meter + Silence Envelope (OUTPUT)

- `StereoMeter` de 24 × 120 + lectura numérica de peak L/R.
- Correlación estéreo como una barra horizontal de −1..+1.
- `limiter_on` muestra una línea de ceiling (`limiter_ceiling_db`) en el meter;
  si el peak la supera, el borde parpadea en ámbar (una vez, no en loop).
- Flow de cadena de 6 etapas con bypass tachado.
- **Silence envelope** de 356 × 80: corte, hold, release y bloom; se corta o
  duckea con `id_void`, y muestra `REVERB CUT` si la reverb se corta.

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

- **Hover:** halo tenue + cursor `PointingHand` en clickables; en el Event Field
  el hover muestra tooltips de evento, no cambia el cursor a mano.
- **Active:** el control sigue al puntero; si el drag sale del rect, se mantiene
  capturado hasta soltar.
- **Focus:** anillo cian de 2 px, visible solo con navegación por teclado. En
  click no se dibuja anillo para no ensuciar.
- **Disabled:** 47 % de opacidad, sin hover, sin foco, `WidgetInfo` con
  `enabled = false`. Un control disabled no se usa para “no aplica”: para eso
  se usa el estado atenuado editable (p. ej. `df_pulse_width` fuera de PLS).

### 7.3 Drag

| Control | Gesto | Sensibilidad |
| --- | --- | --- |
| Identity knob | vertical | 1 px = 1/180 del rango; Shift 10× fino |
| Knob bipolar | vertical | igual, desde el centro |
| Slider | absoluto | x → valor |
| Ribbon FRACTURE SCRUB | absoluto con retorno | x → delta; doble click centra |
| Step editor | horizontal | mueve playhead; borde derecho = step count |
| Collapse curve | click | fija `tc_time`/`tc_feedback` en el punto |
| Keyboard | press + drag | nota por posición; velocity por Y |
| Stage diagram (IDENTITY) | click | solo lectura; muestra umbral |
| Event Field | hover | solo lectura; tooltip por evento |

Durante un drag no se abre ningún tooltip que tape el control. Al soltar, el
tooltip se rearma.

### 7.4 Teclado

- `Tab` / `Shift+Tab` recorren controles en orden de lectura (header → rail
  IDENTITY → página → footer).
- `←`/`→` ajustan 1 %; `Shift` 0.1 %; `PageUp/Down` coarse (10 %);
  `Home`/`End` mínimo/máximo.
- `Enter`/`Space` activan toggles y botones; `Enter` aplica preset en el
  browser.
- `Esc` cierra popover/browser y cancela un drag de ribbon.
- Las tabs de página usan `Role::Tab` y `←`/`→` cuando la barra tiene foco.
- El orden de tabulación **no** incluye las 16 celdas del step editor ni cada
  LED; esos son grupos con un solo foco y descripción agregada.
- La celda STAGE de la rail es un grupo de lectura (`Role::Group`), no un foco
  interactivo.

### 7.5 Tooltips

- `on_hover_text` con ID estable (`param:id_fracture`, `param:df_fracture`,
  `macro:macro_collapse`, `event:burst`).
- Contenido: nombre, valor nativo, unidad, rango, capa(s) y, para los macros de
  identidad, destinos y etapa.
- Para parámetros Advanced con reset: `Cambiar esto puede producir un click;
  el engine aplica crossfade/reset.`
- Delay de 500 ms; se ocultan durante drag.
- En `reduced_motion` no hay fade del tooltip.
- Los tooltips del Event Field no tapan la timeline: se dibujan en el gutter
  inferior o en un popover lateral.

### 7.6 Doble click

- Knob/slider: vuelve al `default_value` del parámetro.
- Identity knob: vuelve al default del ID (`id_density` 0.50; el resto 0.00).
- Legacy macro: vuelve a 0.50.
- Ribbon: centra en 0 (sin cambiar el valor base de FRACTURE).
- Peak del meter: resetea la línea de peak.
- Nombre de preset: abre el browser (no resetea).

### 7.7 Accesibilidad

- Cada control llama `response.widget_info(|| WidgetInfo::...)`:
  - `Slider` para knobs/sliders, con `value`, `min`, `max` y unidad en el label;
  - `Button` para toggles y chips;
  - `ComboBox` para enums/segmented;
  - `Tab` para páginas;
  - `CheckBox` para bools;
  - `Group` para cards, step editor, rail, STAGE y Layer Map.
- Los medidores anuncian `−12.3 dB` / `−18.0 dB`, no solo una barra.
- Los LEDs de voz anuncian `Voice 4, active, pressure 62%`.
- Los errores tienen icono + texto, no solo color.
- Contraste de texto ≥ 4.5:1; se valida con `theme::contrast_ratio` en tests.
- El canvas escala; el texto usa la escala de egui.
- Reduced motion accesible por teclado y persistido en la sesión.
- `accesskit` anuncia:
  - cambio de página (`Page FRACTURE`);
  - etapa (`Stage Fracture, 0.62`);
  - freeze (`Freeze active, 0.50, recovery 6.4 seconds`);
  - void (`Void 0.85, silence 18 percent, ducking minus 24 dB`);
  - resumen del Event Field (`12.4 events per second, CV 0.42, gaps 18
    percent, silence 12 percent`);
  - capas (`Layer A Temporal Shatter, active, 0.70`).
- El agujero negro, la grilla lensada, el disco y el reloj de dilatación son
  decoración: no son focos y no se anuncian. Su información está en el resumen de
  texto y en la celda STAGE.
- Los chips de capa de la rail llevan el nombre de la capa en la descripción
  accesible, no solo la letra.

### 7.8 Scale-to-fit, 1.25× / 2× e hit-testing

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
- **No se usa `set_zoom_factor` en ningún camino.** El scale-to-fit se aplica
  solo con la capa transformada y con `ScrollArea` cuando `fit < 0.78`.

### 7.9 Feedback y prevención de errores

- Los cambios de enum audible (waveform, material, routing) muestran un toast
  breve `WAVE → FRC` y el engine hace crossfade de 5 ms.
- `oversample`/`quality`/`rng_seed`/`resonator_modes` muestran el badge `RESET`
  antes de aplicarse.
- Init pide confirmación; A/B no (es reversible).
- Si el ring de comandos está lleno, el teclado muestra `DROP` en el footer por
  1 s y el comando se descarta (no se bloquea).
- Si `id_fracture` se mueve desde 0.00, el header muestra un toast
  `IDENTITY ON · <stage>` una sola vez; no en cada frame.
- Si el usuario activa `tc_freeze` con `id_void` alto, se muestra
  `VOID DUCKS FREEZE` y el anillo pasa a rosa/ámbar; no se oculta el conflicto.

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
- `.effective()` aplica `id_*`, macros legacy, `key_track`, aftertouch y modwheel
  una vez por bloque, no por sample.
- La UI lee valores **nativos** de los `Param` para dibujar; para A/B y presets
  usa el adaptador normalizado (`preview_normalized` /
  `_internal_set_normalized_value`) encapsulado en un solo lugar.
- La UI no llama `snapshot()` por frame: sería una copia de 144 campos y no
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
| `event_rate_hz` | `AtomicU32` (f32 bits, propuesto) | `EVENTS 12.4/s` |
| `ioi_cv` | `AtomicU32` (f32 bits, propuesto) | `CV 0.42` |
| `silence_ratio` | `AtomicU32` (f32 bits, propuesto) | `SILENCE 12%` |
| `stage_index` | `AtomicU32` (propuesto) | celda STAGE y header |
| `last_event_kind` | `AtomicU32` (propuesto) | tooltip de tick |

Los bits f32 se leen con `f32::from_bits`; no hay `Mutex` ni `RwLock`. Si un
atómico propuesto no existe en el engine, la UI cae al **modelo derivado** de
parámetros y rotula `MODEL` en el Event Field; no inventa telemetría.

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
- El Event Field y el Layer Map no leen el buffer de audio; solo parámetros y
  atomics.

### 8.6 Cómo se muestran voices / CPU / meters / stage

- **Voces:** `active_voices` y `voice_mask`. El header muestra `04 / 16`; el
  footer, 16 LEDs. Una voz robada pasa por `Stealing` y su LED parpadea en
  ámbar 80 ms; nunca se muestra como libre hasta que el fade termina.
- **CPU:** `cpu_percent` se mide por bloque, se suaviza con una media móvil de
  500 ms en UI y se muestra con 0 decimales. > 80 % → badge ámbar; > 95 % →
  `DANGER`. No cambia el audio.
- **Meters:** `peak_left/right` en dB; `StereoMeter` con caída de 20 px/s.
  Click resetea el peak. El limiter dibuja el ceiling.
- **Latencia:** chip en footer `LAT 0` o `LAT 50` (samples) según
  `oversample`; se actualiza si el engine reporta cambio.
- **Oversample:** chip `2×` junto a latencia; `4×` en ámbar.
- **Freeze:** `FROZEN` en el anillo, en la celda STAGE y en el header de
  TEMPORAL.
- **Tempo fallback:** si `position_valid = false`, `SYNC` en ámbar y
  `120 BPM (fallback)`.
- **Stage:** derivada de `id_fracture`/`id_evolution` o leída de `stage_index`
  si el engine la publica. La UI muestra el mismo valor en header, rail y
  Event Field; no hay dos verdades.
- **Events / silence:** `event_rate_hz`, `ioi_cv` y `silence_ratio` si existen;
  si no, modelo derivado y label `MODEL`.

### 8.7 Carga de presets y estado

- El banco se parsea una vez con `OnceLock`, en UI/hilo de carga.
- Aplicar un preset usa `ParamSetter` y el adaptador unsafe encapsulado; valida
  `is_finite` y clampa 0..1.
- Si un preset referencia un ID desconocido, se ignora con warning; no rompe.
- `preset_epoch` atómico: el engine resetea voces/efectos en el próximo bloque
  para evitar estados mezclados.
- El estado del host guarda los **144 parámetros**; la UI no guarda estado
  opaco.
- Un preset con `schema 2` puede traer `identity_version`, `stage_hint` y
  `layers` A–E; la UI los usa solo para mostrar badges y la etapa de arranque,
  no para inventar parámetros.

---

## 9. Estados

### 9.1 Sin preset / fábrica

- Al crear la instancia, el header muestra `Init` y `FACTORY DEFAULT` en
  `MUTED`; la categoría es `—`; la etapa es `BYPASS`.
- La rail y las páginas muestran los defaults de §7; `id_density = 0.50`, el
  resto de `id_* = 0.00`.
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

### 9.4 Etapa: BYPASS, Instability, Distortion, Fracture, Collapse, Void

- **BYPASS:** `id_fracture = 0.00` exacto y ningún otro `id_*` fuera de default
  (DENSITY 0.50 permitido). Header `STAGE BYPASS` en `MUTED`; el Event Field
  muestra el path de compatibilidad con label `v0.2.1 COMPAT`; el anillo de
  colapso está apagado.
- **INSTABILITY / TEMPORAL DISTORTION / FRACTURE:** la etapa sigue a
  `id_fracture` con histéresis (§3.12). El header y la celda STAGE muestran el
  nombre y el valor; las capas dominantes se encienden.
- **COLLAPSE:** etapa ≥ 0.68 o `id_collapse` alto. El anillo acelera, el centro
  espectral baja, el sub sube y el width se estrecha. Chip `COLLAPSE` en
  `PINK`; el Event Field muestra `sub drop` y `freeze`.
- **VOID:** etapa ≥ 0.88 o `id_void` alto. El horizonte crece, el disco se
  atenúa, la grilla se ralea y el Event Field muestra bandas de silencio.
  Chip `VOID` en `AMBER`; readout `SILENCE 18%`, `DUCK −24 dB`.
- **MANUAL:** `id_fracture = 0` pero algún `id_*` distinto de DENSITY está
  arriba. Se muestra `STAGE MANUAL` en `CYAN` y las capas activas; no se finge
  una etapa.
- **COMPAT:** algún `macro_*` legacy fuera de 0.50. Se muestra un badge
  `COMPAT` junto a la etapa; los macros no se ocultan.

La etapa nunca se edita directamente: se mueve con FRACTURE, EVOLUTION y los
controles de capa. La histéresis evita que un pequeño movimiento cruce dos
etapas.

### 9.5 Freeze

- `tc_freeze = true`: el anillo se detiene, pasa a ámbar, aparece `FROZEN` y
  `tc_freeze_amount`. El header de TEMPORAL muestra un chip `FREEZE`; la celda
  STAGE muestra `FROZEN` y el tiempo restante.
- `id_collapse` puede producir un freeze derivado; se muestra `AUTO-FREEZE` y
  la recuperación, sin cambiar el estado del toggle `tc_freeze`.
- Cap de freeze: 8 s; después, recuperación obligatoria de 0,5–4 s. La UI
  muestra `RECOVER 1.8 s` y no permite ocultar el estado.
- `tc_freeze = false` y `id_collapse` alto: el anillo gira más rápido y el campo
  se comprime visualmente; no hay parpadeo.
- `tc_on = false`: la card COLLAPSE muestra `BYPASS`, el anillo se apaga y el
  flow de OUTPUT salta TC.

### 9.6 Void / silencio

- `id_void = 0`: no hay banda de silencio; el Event Field muestra `SILENCE 0%`.
- `id_void > 0`: el Event Field dibuja bloques de silencio de 40–600 ms y una
  barra de ducking. La reverb se corta o se duckea según la etapa y `id_void`.
- `VOID` etapa: el horizonte crece, el disco se apaga, la grilla se ralea y el
  reloj se detiene; el texto `THE VOID KEEPS SOUNDING` aparece una vez en el
  gutter, no en loop.
- `VOID` no es “reverb”: si el único cambio visible es `reverb_mix`, la UI
  muestra `REVERB ONLY?` como advertencia de mapeo (solo lectura, no bloquea).
- `VOID` corta la cola de freeze si ambos están activos: chip
  `VOID DUCKS FREEZE`.
- El silencio máximo por evento es 600 ms; si el modelo lo supera, la UI lo
  clampa y muestra `CLAMP 600 ms`.

### 9.7 Collapse

- `id_collapse` mueve `tc_amount`, `tc_freeze`, `tc_time`, feedback, blur y la
  capa D; la UI muestra el valor del macro y el valor efectivo de TC como línea
  fantasma.
- `COLLAPSE` etapa: anillo más rápido, centro más bajo, sub más alto, width más
  estrecho; el Event Field muestra `CENTER ↓`, `SUB ↑` y `WIDTH ↓`.
- `tc_freeze` detiene el anillo; `tc_time`/`tc_feedback` posicionan el punto de
  la curva; `tc_mix`/`tc_routing` cambian el diagrama.
- `id_void` puede cortar la cola del collapse; la UI lo muestra como
  `VOID CUT`.
- El colapso no congela el scheduler: el Event Field sigue mostrando eventos
  internos aunque el anillo esté detenido. Se rotula `CLOCK RUNS`.

### 9.8 Bypass

- Cada motor tiene su `*_on`. Al apagarlo:
  - header de la card: `BYPASS` en `AMBER`;
  - controles al 60 % de opacidad, todavía editables;
  - el visualizador muestra la forma “apagada” (línea plana o gris) y el texto
    `BYPASS`;
  - el flow de señal tacha la etapa.
- `limiter_on = false`: el ceiling se dibuja punteado y el meter no parpadea.
- El bypass no borra el estado del motor ni los parámetros.
- `id_fracture = 0` no es bypass de motores: es bypass de la **identidad**
  nueva; los motores siguen sonando en el path v0.2.1. La UI lo distingue:
  `STAGE BYPASS` vs `DF BYPASS`.

### 9.9 Edición y automatización

- Si un parámetro está siendo automatizado por el host, el knob muestra un
  **anillo exterior punteado** y el valor sigue al host; el drag del usuario
  escribe igual (el host decide quién gana). No se bloquea el control.
- `EDITED` aparece cuando el estado difiere del preset cargado (comparación de
  los **144 valores** normalizados, con tolerancia 1e-4).
- A/B y undo muestran toast; no cambian el nombre del preset a menos que el
  snapshot coincida exactamente con uno del banco.
- La etapa derivada no se compara como parámetro: se recalcula de los 144
  valores y puede mostrar `EDITED` aunque la etapa no cambie.

---

## 10. Mockups y especificaciones de tamaño

Los mockups `plugins/klyntone-fracture/design/mockup-main.png` y
`mockup-advanced.png` son la **referencia visual v2** del agujero negro, la
relatividad, la paleta, el chrome y la rail IDENTITY de 11 controles. La
implementación en egui debe usar esa rail (§5.12) y el Event Field de §5;
cualquier divergencia entre mockup y spec se resuelve a favor de esta spec y se
corrige en el mockup. La captura `editor-real.png` sigue siendo baseline
v0.2.1.

Las coordenadas son lógicas en el canvas de 1280 × 800.

### 10.1 Header (0, 0, 1280 × 64)

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│  ◠ KLYNTONE //          ┌──────────────────────────────────────────────┐    │
│  FRACTURE      │ PRESET 01/10   Temporal Shatter      [IMPACT]│    │
│                         │ ◀                                              ▶│    │
│                         └──────────────────────────────────────────────┘    │
│  [A] [B]  STAGE FRACTURE  SYNC 120.0  CPU 12%  VOICES 04/16  MPE·3  LAT 50 2×  [⚙] [ADV] │
└──────────────────────────────────────────────────────────────────────────────┘
```

| Elemento | Rect | Tamaño |
| --- | --- | --- |
| Logo + wordmark | `16, 8, 220 × 48` | wordmark 18–22 |
| Preset well | `296, 12, 520 × 40` | radius CONTROL |
| Prev / next | `272, 20, 20 × 28` / `820, 20, 20 × 28` | glifo 1.5 px |
| Categoría | `832, 22, 72 × 20` | chip 7 px |
| STAGE | `912, 22, 96 × 20` | chip 7 px, color + texto |
| A/B | `1024, 20, 56 × 24` | segmented |
| SYNC/CPU/VOICES/MPE | `16..900, y=48` | mono 7 px |
| Gear / ADV | `1192, 16, 32 × 32` / `1232, 16, 32 × 32` | iconos vectoriales |

La franja inferior del header lleva un gradiente cian→magenta→pink de 1 px, como
NOCTYRA, pero más tenue (alpha 90) para no competir con el Event Field.

### 10.2 MAIN

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ HEADER                                                                       │
├──────────────────────┬───────────────────────────────────────────────────────┤
│ IDENTITY RAIL        │ MAIN                                    [ADV] [A/B]  │
│ [GESTO]              │ ┌───────────────────────────────────────────────────┐ │
│  FRACTURE  EVOLUTION │ │ EVENT FIELD                                       │ │
│  VOID      RESONANCE │ │  ◯ horizon · disk · lensed grid · clock            │ │
│ [TIEMPO]             │ │  A ▁▂▅▇▅▂  bursts  B ███▓▓▒  tearing              │ │
│  DENSITY   INSTABILITY│ │  C sub↓ width↓  D ░░ freeze  E █ impact ··· silence│ │
│  COLLAPSE  SUCTION   │ │  EVENTS 12.4/s  CV 0.42  GAPS 18%  SILENCE 12%     │ │
│ [MATERIA]            │ │  STAGE INSTABILITY ─ DISTORTION ─ FRACTURE ─ ...   │ │
│  SHATTER   METALLIC  │ └───────────────────────────────────────────────────┘ │
│  TEARING   STAGE     │ ┌──────────────────────┐ ┌─────────────────────────┐ │
│                      │ │ PERFORM              │ │ VOICE / GLOBAL          │ │
│  [A] [B] [C] [D] [E] │ │ VELOCITY     ◯ 0.65  │ │ MODE [POLY|MONO|LEG]    │ │
│                      │ │ KEY TRACK    ◯ 0.50  │ │ COUNT ◯ 16  GLIDE ◯ 0   │ │
│                      │ │ AT→VCA       ◯ 0.20  │ │ BEND  ◯ 2   TUNE ◯ 440  │ │
│                      │ │ AT→RESO      ◯ 0.35  │ └─────────────────────────┘ │
│                      │ │ AT→COLLAPSE  ◯ 0.00  │                             │
│                      │ │ MW→COLLAPSE  ◯ 0.00  │                             │
│                      │ └──────────────────────┘                             │
│                      │ ┌───────────────────────────────────────────────────┐ │
│                      │ │ FRACTURE SCRUB  ────────────●──────────────  +0.14 │ │
│                      │ └───────────────────────────────────────────────────┘ │
├──────────────────────┴───────────────────────────────────────────────────────┤
│ [ C3 .. B4 keyboard 776×72 ]      VOICES ●●●○  AT ▁▂▃  [meter] LAT 50 2×     │
└──────────────────────────────────────────────────────────────────────────────┘
```

Medidas:

- Rail: `16, 80, 224 × 600`; padding 8; celda 100 × 88; gap 8 × 8.
- FRACTURE 76; macros/híbridos 64; motores 52–56; STAGE 100 × 88.
- Event Field: `252, 144, 1004 × 240` (full width de página), pozo.
- Perform card: `252, 396, 488 × 200`.
- Voice card: `756, 396, 500 × 200`.
- Ribbon: `252, 604, 1004 × 32`.
- Hint de página: `252, 660`.
- Footer keyboard: `16, 716, 776 × 72`; voices/AT: `808, 700, 200 × 60`;
  meter: `1232, 696, 24 × 96`.

El Event Field se movió a `y=144` porque la barra de tabs ocupa `114..136`; el
resto de la retícula se conserva. Esto evita que el visualizador compita con la
navegación y mantiene el footer intacto.

### 10.3 IDENTITY

```text
│ IDENTITY                                     A–E · 11 CONTROLS · FRACTURE │
│ ┌──────────────────────────────────────────────────────────────────────────┐ │
│ │ RELATIVITY FIELD                                                         │ │
│ │   ◯ horizon · disk · lensed grid · dilation clock                        │ │
│ │   A 0.70   B 0.75   C 0.45   D 0.25   E 0.20                            │ │
│ │   stage: INSTABILITY ─ DISTORTION ─ FRACTURE ─ COLLAPSE ─ VOID          │ │
│ └──────────────────────────────────────────────────────────────────────────┘ │
│  GESTO             TIEMPO             MATERIA            GRAVEDAD        │
│  FRACTURE 0.62     DENSITY 0.58       SHATTER 0.72       SUCTION 0.35    │
│  EVOLUTION 0.50    INSTABILITY 0.46   METALLIC 0.62      RESONANCE 0.55  │
│  VOID 0.28         COLLAPSE 0.42      TEARING 0.58       EDIT IN RAIL    │
│  EDIT IN RAIL      EDIT IN RAIL       EDIT IN RAIL                       │
│                                                                          │
│  EVENT PRIORITY  E > C > A > B > D      LAYER PRESENCE A–E               │
│  freeze vs void · VOID DUCKS FREEZE     A ███ B ███ C ██ D █ E █         │
│  VOID → INSTABILITY: prohibited         stage hysteresis · arrows        │
```

- Relativity Field: `252, 144, 1004 × 240`.
- Group cards: `252, 396`, cuatro cards de `240 × 168` con gap 8; la cuarta
  termina en `x=1236`.
- Event priority: `252, 572, 620 × 96`.
- Layer presence: `888, 572, 368 × 96`.

### 10.4 FRACTURE

```text
│ FRACTURE                                             DF · SOURCE · A/B     │
│ ┌──────────────────────────────────────┐ ┌───────────────────────────────┐ │
│ │ SOURCE                       [ON]    │ │ DF SCOPE                      │ │
│ │  LEVEL ◯ 0.70    PITCH ◯ 0 st        │ │   ╱╲    main cyan             │ │
│ │  WAVE [SAW][SQR][PLS][TRI][SIN][FRC] │ │  ╱  ╲   fractured magenta     │ │
│ │  WIDTH ◯ 0.50    FRACTURE ◯ 0.15     │ │ ╱    ╲  reset · burst marks   │ │
│ │  FOLD  ◯ 0.00    DRIVE    ◯ 0.20     │ │ 2 cycles · 356×180            │ │
│ │                                      │ └───────────────────────────────┘ │
│ │  ▸ ADV: FINE · DETUNE · PHASE · SUB · NOISE                           │ │
│ └──────────────────────────────────────┘                                   │
```

- Card SOURCE: `252, 112, 620 × 360`.
- Scope: `888, 112, 368 × 240`.
- ADV disclosure: `252, 484, 620 × 120` (cerrado 32, abierto 120).
- Knobs: 52; fila de 4 columnas de 148; labels 7 px.

### 10.5 RESONANCE

```text
│ RESONANCE                                       CR · BODY · B/D          │
│ ┌──────────────────────────────────────┐ ┌───────────────────────────────┐ │
│ │ BODY                         [ON]    │ │ MODAL BARS                    │ │
│ │  LEVEL ◯ 0.50   PITCH ◯ 0 st         │ │  █ █▆ █▄ █▃ █▂ █▁             │ │
│ │  MATERIAL [STRING][GLASS][METAL]     │ │  8 / 16 modes                 │ │
│ │           [WOOD][STONE]              │ │  freq →  tearing drift        │ │
│ │  DECAY ◯ 3.00 s  DAMP ◯ 0.35         │ └───────────────────────────────┘ │
│ │  EXCITATION ◯ 0.60                   │                                   │
│ │  ▸ ADV: BRIGHT · INHARM · BOW · STRETCH · SPREAD · RESO · KEYTRK · MODES│
│ └──────────────────────────────────────┘                                   │
```

- Card BODY: `252, 112, 620 × 380`.
- Modal bars: `888, 112, 368 × 220`.
- Material: 5 celdas de 108 × 26 en dos filas (3 + 2).

### 10.6 ATMOSPHERE

```text
│ ATMOSPHERE                                      CA · AIR · D             │
│ ┌──────────────────────────────────────┐ ┌───────────────────────────────┐ │
│ │ AIR                          [ON]    │ │ CA SPECTRUM                   │ │
│ │  LEVEL ◯ 0.20   VOICES ◯ 2           │ │   ╱╲    ╱╲                    │ │
│ │  FORMANT ◯ 0.30  AIR ◯ 0.50          │ │  ╱  ╲  ╱  ╲   formants         │ │
│ │  EVOLUTION ◯ 0.30                    │ │ ╱    ╲╱    ╲  frozen bands?   │ │
│ │  ▸ ADV: PITCH · DETUNE · SPREAD · NOISE · CHOIR · OCTAVE · PHASE       │ │
│ └──────────────────────────────────────┘ └───────────────────────────────┘ │
```

- Card AIR: `252, 112, 620 × 300`.
- Spectrum: `888, 112, 368 × 260`.

### 10.7 TRANSIENT

```text
│ TRANSIENT                                      PT · ATTACK · A/E        │
│ ┌──────────────────────────────────────┐ ┌───────────────────────────────┐ │
│ │ ATTACK                       [ON]    │ │ TRANSIENT SCOPE               │ │
│ │  CHARACTER [CLICK][STRIKE][BOW]      │ │      ╱╲                       │ │
│ │            [BREATH][SHATTER]         │ │     ╱  ╲___   ··· silence     │ │
│ │  LEVEL ◯ 0.40   DECAY ◯ 180 ms       │ │    ╱       ╲___               │ │
│ │  TONE  ◯ 0.50                        │ │  356×140                      │ │
│ │  ▸ ADV: VELOCITY · RANDOM · PT→CR · PT DIRECT                        │ │
│ └──────────────────────────────────────┘ └───────────────────────────────┘ │
```

- Card ATTACK: `252, 112, 620 × 300`.
- Scope: `888, 112, 368 × 200`.

### 10.8 TEMPORAL · MOD

```text
│ TEMPORAL                                      TM · MOTION · A–E         │
│  [ MOD ] [ COLLAPSE ]                                                   │
│ ┌──────────────────────────────────────┐ ┌───────────────────────────────┐ │
│ │ LFO                                  │ │ LFO / STEP CLOCK              │ │
│ │  [ON]  SYNC  DIV [1/8]  SHAPE [SIN]  │ │   ╱╲╱╲╱╲   phase             │ │
│ │  RATE ◯ 0.50 Hz   PHASE ◯ 0.00       │ │  ▁▃▅▇▅▃▁▃▅▇▅▃▁▃▅▇              │ │
│ │  PITCH ◯  CUTOFF ◯  RESO ◯  PAN ◯    │ │  16 steps · current 07        │ │
│ │  COLLAPSE ◯  CHAOS ◯                 │ └───────────────────────────────┘ │
│ ├──────────────────────────────────────┤ ┌───────────────────────────────┐ │
│ │ SEQUENCER                            │ │ SCHEDULER LANES (read-only)   │ │
│ │  STEPS ◯ 8   SMOOTH ◯ 0.50  [PER VOICE]│ │ EVENTS ▁▂▅▇▅▂  GAPS ▁▂▃▅     │ │
│ │  ▁▃▅▇▅▃▁▃▅▇▅▃▁▃▅▇  (read-only, playhead)│ │ RESETS ▁▁▂▃  SILENCE ▁▁▂▃   │ │
│ ├──────────────────────────────────────┤ └───────────────────────────────┘ │
│ │ DRIFT                                │                                   │
│ │  RATE ◯ 0.08 Hz  SHAPE [TRI]  DEPTH ◯ 0.15                           │ │
│ └──────────────────────────────────────┘                                   │
```

- LFO card: `252, 148, 620 × 300`.
- Clock/lanes: `888, 148, 368 × 260`.
- Sequencer: `252, 456, 620 × 120`.
- Drift: `252, 584, 620 × 64`.

### 10.9 TEMPORAL · COLLAPSE

```text
│ TEMPORAL                                      TC · COLLAPSE · C/D/E     │
│  [ MOD ] [ COLLAPSE ]                                                   │
│ ┌──────────────────────────────────────┐ ┌───────────────────────────────┐ │
│ │ COLLAPSE                     [ON]    │ │ COLLAPSE FIELD                │ │
│ │  AMOUNT ◯ 0.25   MIX ◯ 0.30          │ │      ◯  FROZEN                │ │
│ │  ROUTING [SERIAL][SEND][PARALLEL]    │ │     ╱ ╲   delay L/R           │ │
│ ├──────────────────────────────────────┤ │    ╱   ╲  freeze bands        │ │
│ │ FREEZE          [FREEZE]  AMOUNT ◯   │ │   ╱     ╲  void shape         │ │
│ │  TIME ◯ 5..500 ms  FEEDBACK ◯ 0.35   │ │   356×220                     │ │
│ │  DIFFUSION ◯ 0.40  DAMPING ◯ 0.50    │ └───────────────────────────────┘ │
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

### 10.10 OUTPUT

```text
│ OUTPUT                                    CHAIN · MASTER · E          │
│ ┌──────────────────────────────────────────────────────────────────┐ │
│ │ FLOW  DRIVE ── EQ ── CHORUS ── REVERB ── WIDTH ── LIMIT          │ │
│ ├───────────────────────────────┬──────────────────────────────────┤ │
│ │ DRIVE / TONE / EQ             │ REVERB                           │ │
│ │  DRIVE ◯ 0.10  TONE ◯ 0.00    │  MODE [PLATE][HALL][GATED]       │ │
│ │  LOW ◯  MID ◯  HIGH ◯         │  SIZE ◯  DECAY ◯  DAMP ◯         │ │
│ │ CHORUS                        │  PRE ◯  MIX ◯  WIDTH ◯           │ │
│ │  [ON] RATE ◯ DEPTH ◯ MIX ◯    │  CUT / DUCK / FREEZE TAIL        │ │
│ ├───────────────────────────────┴──────────────────────────────────┤ │
│ │ MASTER  GAIN ◯ -6.0 dB  WIDTH ◯ 1.00  [LIMITER] CEIL ◯ -1.0 dB   │ │
│ └──────────────────────────────────────────────────────────────────┘ │
│ ┌───────────────────────────────┐ ┌────────────────────────────────┐ │
│ │ OUTPUT METER  L ████  R ███   │ │ SILENCE ENVELOPE               │ │
│ │ CORR  +0.12                   │ │ cut · hold · release · bloom   │ │
│ └───────────────────────────────┘ └────────────────────────────────┘ │
```

- Flow: `252, 112, 1004 × 40`.
- Left card: `252, 160, 620 × 300`.
- Reverb card: `888, 160, 368 × 300`.
- Master card: `252, 476, 1004 × 100`.
- Meter: `252, 592, 368 × 100`.
- Silence envelope: `636, 592, 620 × 100`.

### 10.11 Preset browser

```text
┌──────────────────────────────────────────────────────────────┐
│ PRESET BROWSER                                    10 PRESETS │
│ [ Search name, category, description or tag              ]   │
│ [ALL][IMPACT][DRONE][PULSE][GLASS][NOIR][COSMIC][COLLAPSE][HYBRID] │
│ ── IMPACT ─────────────────────────────────────────────────  │
│  01   Temporal Shatter                            ●  v2    │
│  02   Instability Drift                               v2    │
│ ── DRONE ──────────────────────────────────────────────────  │
│  05   Gravity Well                                    v2    │
│ …                                                             │
│ [READ-ONLY BANK]                                    [CLOSE]   │
└──────────────────────────────────────────────────────────────┘
```

- Panel 720 × 520, centrado (`x=280, y=140`).
- Search 24 px; filtros 20 px; filas 24 px; listado 320 px.
- `Ctrl+P` abre; `Esc` cierra; `Enter` aplica.
- Badge `v1` o `IDENT` según el schema; no se migra solo.

### 10.12 Drawer ADVANCED

```text
┌──────────────────────────────────────────────────────────────┐
│ ADVANCED                                            [CLOSE]  │
│ QUALITY   [1×][2×][4×]  [DRAFT][NORMAL][HIGH]                │
│ DETERM.   SEED ◯ 0     PHASE RAND ◯ 0.40                     │
│           OSC DRIFT ◯ 0.15                                   │
│ SMOOTH    SMOOTHING ◯ 12 ms  [DC BLOCK]                      │
│ VOICES    STEAL [OLDEST][QUIETEST][LOWEST]                   │
│           [MONO RETRIG]                                       │
│ MIDI      CHANNEL [OMNI][1..16]                              │
│ CR        MODES ◯ 8   (link to RESONANCE)                    │
│ ── LEGACY MACROS (v0.2.1 COMPAT) ──────────────────────────  │
│ FRACTURE ◯ 0.50  RESONANCE ◯ 0.50  ATMOSPHERE ◯ 0.50         │
│ COLLAPSE ◯ 0.50  MOTION ◯ 0.50     TONE ◯ 0.50               │
│ DIAG      NaN 0   DROPPED 0   CPU 12%   STAGE FRACTURE        │
└──────────────────────────────────────────────────────────────┘
```

- Panel 420 × 620, anclado a la derecha (`x=844, y=120`).
- Fondo `PANEL`, borde `LINE`, sin halo fuerte.
- LEGACY MACROS es un disclosure cerrado por defecto; no se duplica en la rail.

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
6. El glow no tapa texto: dos o tres trazos, sin blur detrás de labels.
7. Las ocho páginas comparten header, rail, título, tabs y footer en la misma
   posición; cambiar de página no desplaza el chrome.
8. El estado seleccionado se distingue sin color (barra superior + relleno).
9. Los 16 LEDs y las 16 barras de AT se dibujan en 2 filas de 8 y caben en el
   footer sin invadir el keyboard.
10. El Event Field muestra horizonte, disco, grilla, timelines, eventos,
    densidad y silencio; no es un scope genérico.
11. La rail muestra los once `id_*` y la celda STAGE; no muestra los seis
    macros legacy.
12. El wordmark y la marca no copian logos de terceros; todo es vectorial.

### 11.2 Usabilidad

1. Los **144 IDs** del contrato son alcanzables y están ligados a un control
   interactivo o a una lectura declarada (apéndice A).
2. Ninguna página muestra más de 12 knobs en el cuerpo ni más de 3 cards
   abiertas; la rail global se cuenta aparte.
3. Todo control tiene tooltip con ID y valor nativo; todo control tiene
   `WidgetInfo` con rol, nombre, valor y unidad.
4. `Tab` recorre todos los controles interactivos; `Esc` cierra popovers;
   `Ctrl+1..8` cambia de página; `Ctrl+P` abre el browser.
5. Doble click resetea knobs/sliders/identity knobs al default del ID; el ribbon
   centra.
6. El teclado de audición no duplica note-on mientras se mantiene la tecla y
   emite off al salir.
7. El preset browser filtra por texto y categoría, aplica con `Enter`, cierra
   con `Esc` y muestra estado vacío.
8. A/B conmuta en < 1 frame de UI; Init pide confirmación; `Ctrl+Z` restaura la
   última acción destructiva.
9. Un usuario nuevo puede identificar las capas A–E y la cadena sin abrir el
   manual: IDENTITY, los chips y los acentos lo dicen.
10. Reduced motion desactiva halos animados, scanlines, grano, pulso y
    crossfade; la UI sigue siendo operable.

### 11.3 Técnicos de UI

1. No se llama `set_zoom_factor` en ningún camino.
2. Dibujo y hit-testing usan la misma capa transformada; un click en un knob a
   2× ajusta el knob correcto.
3. Los visualizadores no leen buffers de audio, no toman locks y no alocan por
   frame (verificado con un contador de allocations en `cfg(test)`).
4. El frame de UI se mantiene ≤ 4 ms en la máquina de referencia con los 8
   visualizadores activos.
5. `request_repaint_after(33ms)` solo se pide con la ventana visible; al
   ocultarse, no hay repintado.
6. `ui_snapshot.rs` genera PNG a 1280 × 800 y 2× para las 8 páginas y falla si
   hay rects fuera del canvas, solapamiento de labels o hit targets < 24.
7. El árbol de accesibilidad expone páginas como `Tab`, knobs como `Slider`,
   toggles como `Button`, enums como `ComboBox` y medidores con dB.
8. El editor no modifica `klyntone-plugin-common`; los widgets de 16 voces/AT
   son locales.
9. Aplicar un preset no bloquea el hilo de audio y no produce allocations en
   `process`.
10. El estado `EDITED` se calcula con tolerancia 1e-4 sobre los 144 valores y no
    parpadea.
11. La etapa derivada es la misma en header, rail y Event Field; no hay dos
    fuentes de verdad.
12. Si faltan atomics de eventos, el Event Field rotula `MODEL` y no inventa
    telemetría.

### 11.4 Estados

1. Sin preset: `Init` + `FACTORY DEFAULT`, etapa `BYPASS`, sin error.
2. Banco vacío: `PRESET BANK EMPTY` + defaults, sin crash.
3. Error de preset: toast + `RETRY`, sin bloquear.
4. Freeze: anillo detenido + `FROZEN` + chip en header/STAGE + recuperación.
5. Void: bandas de silencio + `SILENCE` + `DUCK` + corte/ducking de reverb.
6. Collapse: anillo acelerado + `CENTER ↓` + `SUB ↑` + `WIDTH ↓`.
7. Bypass: `BYPASS` + atenuación 60 % + flow tachado; `STAGE BYPASS` es
   distinto de `DF BYPASS`.
8. CPU > 80 %: badge ámbar; > 95 %: `DANGER`.
9. NaN: contador visible en ADVANCED y LED de la voz en `DANGER`.
10. Tempo fallback: `SYNC` ámbar + `120 BPM (fallback)`.
11. `MANUAL`: `id_fracture = 0` con capas activas; no se finge una etapa.
12. `COMPAT`: macros legacy fuera de 0.50; badge visible.

### 11.5 Tests de cobertura

| Test | Qué verifica | Falla si |
| --- | --- | --- |
| `parameter_contract.rs` | 144 IDs, unicidad, rangos, defaults | El conteo ≠ 144; `id_density` ≠ 0.50; algún `id_*` ≠ 0.00; falta un `macro_*` legacy |
| `ui_id_coverage.rs` | Cada ID tiene exactamente un control interactivo alcanzable o una lectura declarada | Hay un ID huérfano; hay dos controles interactivos del mismo ID en la misma página; los `id_*` no están en la rail; los legacy no están en ADVANCED |
| `ui_identity_rail.rs` | La rail muestra 11 knobs + STAGE | Faltan knobs; aparece un `macro_*`; el orden o los chips de capa no coinciden |
| `ui_stage_state.rs` | Etapas, umbrales, histéresis, bypass, manual y compat | La etapa no coincide entre header/rail/Event Field; se salta Void→Instability; `id_fracture=0` no es bypass |
| `ui_freeze_void_collapse.rs` | Freeze, auto-freeze, cap 8 s, recuperación, void/ducking, collapse | Freeze total sin recuperación; void no corta/duckea; collapse no muestra sub/center/width |
| `ui_scale_hit.rs` | Scale-to-fit 1.0/1.25/2.0, 1000×640, 1920×1200 | Se llama `set_zoom_factor`; un hit target < 24; un rect sale del canvas; click a 2× cae en otro control |
| `ui_snapshot.rs` | 8 páginas a 1280×800 y 2× | Hay solapamiento de labels, clipping o footer cortado |
| `ui_accessibility.rs` | Árbol accesskit, roles, valores, resumen de Event Field, freeze/void/stage | Falta un nombre/valor; el agujero negro es focusable; no se anuncia la etapa |
| `ui_alloc_frame.rs` | Sin allocaciones por frame, ≤ 4 ms, sin locks, sin buffer de audio | Una allocation por frame; lectura de audio; lock; frame > 4 ms |
| `ui_preset_ab.rs` | A/B y presets sobre 144 valores; v1 con defaults; EDITED | El snapshot tiene 133; un preset v1 no carga; EDITED parpadea |
| `ui_event_field_model.rs` | Eventos/densidad/silencio derivados o telemetría; `MODEL` si falta | El field inventa eventos sin telemetría; usa RNG por frame; no coincide con la etapa |

El test de cobertura debe imprimir un resumen `144/144 IDs covered, 0 orphan,
0 duplicate` y fallar el build si el resumen no es exacto.

---

## 12. Riesgos de UI y qué se prototipa

### 12.1 Riesgos

| # | Riesgo | Impacto | Mitigación |
| --- | --- | --- | --- |
| R1 | Once knobs no entran en la rail de 224 px | Alto: se corta el gesto | 2 × 6 celdas de 100 × 88; FRACTURE 76, motores 52–56; STAGE en la celda 12; test de layout |
| R2 | La página IDENTITY duplica los `id_*` y viola el contrato de un control por ID | Alto: dos fuentes de verdad | IDENTITY es read-only; la rail es la única superficie interactiva; test `ui_id_coverage.rs` |
| R3 | Los seis macros legacy desaparecen y se rompe la cobertura 144 | Alto: presets v1 y contrato | Se conservan en `ADVANCED → LEGACY MACROS`; el apéndice los cuenta; test de contrato |
| R4 | La etapa derivada se confunde con un parámetro | Medio: automatización y presets | Etapa read-only; se recalcula de `id_fracture`/`id_evolution`; no se serializa; tooltip lo dice |
| R5 | El agujero negro es caro o parece leer audio | Medio: CPU de UI y expectativa falsa | Grilla determinista, 30 fps, buffers fijos, sin audio, reduced motion, ≤ 4 ms |
| R6 | Los ticks de evento son decorativos y no reflejan el scheduler | Alto: la UI miente | Telemetría `event_rate_hz`/`ioi_cv`/`silence_ratio` o modelo derivado con label `MODEL`; test |
| R7 | Freeze, void y collapse se pisan y confunden | Medio: estados contradictorios | Prioridad E > C > A > B > D; chips `FROZEN`, `AUTO-FREEZE`, `VOID DUCKS FREEZE`; test |
| R8 | Hit-testing desalineado por transformación | Alto: clicks en el control equivocado | Una sola capa transformada; test de click a 1.25×/2× |
| R9 | Glow/scanlines sobre texto o sobre el horizonte | Medio: contraste | Glow solo detrás de formas; scanlines solo en `WELL`; texto en gutter; clip por rect |
| R10 | El Event Field es demasiado denso | Medio: legibilidad | Carriles A–E, gutter de lecturas, tooltips, progressive disclosure; test de solapes |
| R11 | `tc_time` 0..1 log se muestra mal si se usa lineal | Medio: lectura incorrecta | Helper log compartido con el parámetro; test de valor |
| R12 | Aplicar 144 params por preset puede sentirse lento | Bajo: latencia percibida | Batch en un frame; medir; no aplicar por frame |
| R13 | Undo de UI compite con undo del host | Medio: comportamiento inesperado | Undo solo para preset/init/A-B; nunca por knob |
| R14 | Modo compacto con dos layouts | Alto: deuda y bugs | Un solo layout + scroll; solo se apagan capas decorativas |
| R15 | Presets v1 con `id_*` ausentes o desconocidos | Bajo: carga parcial | Parser tolerante + defaults + badge `v1 · COMPAT` |
| R16 | Los mockups v2 y esta spec divergen en la rail o el Event Field | Medio: se copia un layout inconsistente | Los mockups ya muestran la rail IDENTITY de 11 `id_*`; todo cambio de layout se aplica a ambos y se valida con snapshot 1280×800 |
| R17 | Colores de estado dependientes solo del color | Medio: accesibilidad | Texto `ON/OFF`, `BYPASS`, `FROZEN`, `VOID`, badges con icono; contraste test |
| R18 | El resumen accesible del Event Field no cubre toda la información visual | Medio: accesibilidad | Texto con events/s, CV, gaps, silence, stage, freeze, void; test de árbol |

### 12.2 Qué se prototipa (en orden)

1. **Snapshot estático headless** de las 8 páginas a 1280 × 800 y 2×. Es el
   primer entregable visual y la base de `ui_snapshot.rs`.
2. **Rail IDENTITY** con 11 knobs, FRACTURE héroe, chips de capa y celda STAGE;
   valida el reemplazo de los 6 macros.
3. **Event Field** con horizonte, disco, grilla, timelines, carriles A–E,
   densidad y silencio; valida el gesto de stutter/fracture.
4. **IDENTITY Layer Map** con capas A–E, prioridad de eventos e histéresis;
   valida que no duplique controles.
5. **Freeze / void / collapse**: anillo, auto-freeze, bandas de silencio,
   ducking y recuperación.
6. **Legacy macros en ADVANCED**: cobertura 144 y compatibilidad v0.2.1.
7. **Preset browser + A/B + Init + Undo** sobre 144 valores.
8. **Accesibilidad**: volcado del árbol accesskit, resumen del Event Field y
   navegación completa por teclado.
9. **Costo de UI**: harness de 8 visualizadores a 30 fps con contador de
   allocations y medición de frame.
10. **Reduced motion + 1.25×/2× + scale-to-fit**: snapshots comparativos y test
    de hit target.

Cada prototipo se valida contra los criterios de §11 antes de pasar a
implementación. Ninguno requiere modificar `klyntone-plugin-common`, el engine ni
los mockups.

---

## Apéndice A — Cobertura de los 144 IDs

La suma es 144 y no hay duplicados. Los once `id_*` viven en la rail IDENTITY.
Los seis `macro_*` legacy viven en `ADVANCED → LEGACY MACROS` y se cuentan una
vez. `resonator_modes` vive en RESONANCE (ADV) y se enlaza desde el drawer; se
cuenta una sola vez.

| Página / grupo | IDs | Cantidad |
| --- | --- | ---: |
| IDENTITY · Rail | `id_fracture`, `id_shatter`, `id_density`, `id_instability`, `id_metallic`, `id_suction`, `id_tearing`, `id_collapse`, `id_evolution`, `id_void`, `id_resonance` | 11 |
| ADVANCED · Legacy macros | `macro_fracture`, `macro_resonance`, `macro_atmosphere`, `macro_collapse`, `macro_motion`, `macro_tone` | 6 |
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
| **Total** | | **144** |

Comprobación aritmética: 11 + 6 + 6 + 5 + 15 + 15 + 13 + 9 + 18 + 15 + 4 + 17 + 10
= **144**.

Los 133 IDs de v0.2.1 siguen presentes: 6 + 6 + 5 + 15 + 15 + 13 + 9 + 18 + 15 +
4 + 17 + 10 = 133. Los once `id_*` se agregan al final; no se elimina ni se
renombra ninguno.

## Apéndice B — Correspondencia con §10.3 de la arquitectura

| §10.3 (arquitectura) | Este documento | Motivo |
| --- | --- | --- |
| PERFORM | MAIN | Nombre de página más claro para el usuario; conserva performance, keyboard, ribbon y medidores |
| — | IDENTITY | Nueva página de mapa A–E; la rail es su superficie interactiva |
| FRACTURE | FRACTURE | Se conserva el motor DF; se aclara `DF · SOURCE · A/B` |
| RESONANCE | RESONANCE | Sin cambios; meta `B/D` |
| ATMOSPHERE | ATMOSPHERE | Sin cambios; meta `D` |
| TRANSIENT | TRANSIENT | Sin cambios; meta `A/E` |
| TEMPORAL | TEMPORAL · MOD | Se separa la modulación |
| COLLAPSE | TEMPORAL · COLLAPSE | Sub-tab: comparte reloj, step editor y visualizador de tiempo |
| CHAIN | OUTPUT | Incluye master y limiter; meta `E` |

## Apéndice C — Controles que **no** se agregan

Para proteger el contrato de 144 IDs y evitar deuda:

- No hay `macro_1..macro_12`; los once controles de identidad son `id_*` y los
  seis `macro_*` legacy se conservan como offsets.
- No hay parámetros de UI (`ui_zoom`, `ui_theme`, `ui_reduced_motion`); son
  estado de sesión del editor.
- No hay parámetros por paso (`tm_step_1..16`); los pasos son deterministas.
- No hay `ab_slot`, `undo_depth` ni `preset_dirty`; son estado de UI.
- No hay `mpe_on`; MPE es always-on y el chip solo informa.
- No hay `keyboard_octave`; es estado de UI.
- No hay `viz_fps`; la tasa es una constante de UI con reduced motion.
- No hay `stage`, `density_events`, `silence_ratio` ni `ioi_cv` como
  parámetros; son lecturas derivadas o telemetría de `SharedState`.
- No hay `freeze_auto` ni `void_cut`; se derivan de `id_collapse`, `id_void` y
  `tc_freeze`.
- No hay una novena página de “Advanced”; el drawer no es página.

## Apéndice D — Etapas, freeze, void y collapse en una vista

```text
id_fracture 0.00 ── 0.18 ── 0.42 ── 0.68 ── 0.88 ── 1.00
ETAPA        BYPASS  INSTAB.  DISTORT.  FRACTURE  COLLAPSE  VOID
             │        │        │         │         │         │
DENSIDAD     ▁        ▁▂       ▂▃        ▃▅        ▅▇        ▁
GAP          —        ▁        ▂         ▃         ▅         ▇
SUB          —        ▂        ▃         ▄         ▇         ▂
METAL        —        ▁        ▂         ▇         ▅         ▁
VOID         —        ▁        ▁         ▂         ▅         ▇

Estados especiales:
  MANUAL      id_fracture = 0 + capas id_* activas
  COMPAT      algún macro_* legacy ≠ 0.50
  FROZEN      tc_freeze = true; anillo detenido; cap 8 s
  AUTO-FREEZE id_collapse deriva freeze; recuperación visible
  VOID DUCKS FREEZE  id_void alto + freeze; el silencio corta la cola
  CLOCK RUNS  el freeze no detiene el scheduler interno
```

## Apéndice E — Trazabilidad

| Fuente | Uso en este documento |
| --- | --- |
| `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §2 | Capas A–E, interacción, presencia por etapa |
| `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §3 | Densidad, gaps, silencio, distribución irregular |
| `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §5 | Etapas, umbrales, histéresis, dramaturgia |
| `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §6 | Stutter, scheduler, eventos, prioridad |
| `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §7 | Los 11 controles, curvas, defaults, IDs, 144 |
| `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md` §1–§6 | Capas, cadena, ducking, silencio, recetas |
| `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md` §7–§8 | Curvas por control, presets, gestos |
| `TEMPORAL_FRACTURE_ARCHITECTURE.md` §7 | Contrato 144, familias, macros legacy, Advanced |
| `TEMPORAL_FRACTURE_ARCHITECTURE.md` §10 | Estructura de UI, navegación, accesibilidad |
| `plugins/klyntone-fracture/design/README.md` | Lenguaje visual de agujero negro, tokens y contraste |
| `plugins/klyntone-fracture/design/mockup-{main,advanced}.png` | Referencia visual v2; se actualiza junto con esta spec |
