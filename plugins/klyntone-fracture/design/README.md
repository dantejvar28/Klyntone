# Klyntone Fracture — mockups v2 “Cinematic Temporal Distortion”

Solo diseño. Esta carpeta no contiene DSP, ni código de plugin, ni cambios al
workspace. Los dos SVG son originales, vectoriales y se renderizan a PNG
1280 × 800.

| Archivo | Vista | Canvas |
| --- | --- | --- |
| `mockup-main.svg` · `mockup-main.png` | MAIN: rail IDENTITY, Event Field, gesto y teclado | 1280 × 800 |
| `mockup-advanced.svg` · `mockup-advanced.png` | ADVANCED: matrix A–E, scheduler, tearing, sub, collapse/void y cadena | 1280 × 800 |

**Concepto rector:** *el tiempo no se decora: cae en un agujero negro*. La UI es
una consola cinematográfica quieta en reposo; el movimiento vive en el Event
Field, los relojes de dilatación y los medidores. La identidad v2 se organiza
alrededor de **once controles `id_*`** y **cinco capas A–E**, no alrededor de
los seis macros legacy.

La rail ya **no** muestra el esquema 6 + 6. Los macros legacy siguen existiendo
en el contrato, pero su lugar es `ADVANCED → LEGACY MACROS`; no son la
superficie principal.

---

## 1. Los once controles de identidad

La rail es global y única. Se dibuja una vez y se repite en MAIN y ADVANCED;
ninguna página duplica estos controles.

| Control | ID | Tipo / Ø | Capas | Valor muestra | Default |
| --- | --- | --- | --- | ---: | ---: |
| FRACTURE | `id_fracture` | M · 76 | A/B/C/E | 0.58 | 0.00 |
| SHATTER | `id_shatter` | E · 52 | A | 0.42 | 0.00 |
| DENSITY | `id_density` | E · 52 | A/B | 0.58 | 0.50 |
| INSTABILITY | `id_instability` | E · 52 | A/SCH | 0.24 | 0.00 |
| METALLIC | `id_metallic` | E · 52 | B | 0.61 | 0.00 |
| SUCTION | `id_suction` | E · 52 | C | 0.38 | 0.00 |
| TEARING | `id_tearing` | E · 52 | B | 0.47 | 0.00 |
| COLLAPSE | `id_collapse` | M · 52 | C/D | 0.31 | 0.00 |
| EVOLUTION | `id_evolution` | M · 52 | D | 0.46 | 0.00 |
| VOID | `id_void` | M · 52 | E | 0.28 | 0.00 |
| RESONANCE | `id_resonance` | H · 52 | B/D | 0.52 | 0.00 |

`M` = macro de gesto, `E` = motor directo, `H` = híbrido. Todos son 0..1;
`id_density` tiene detent en 0.50. El arco de FRACTURE se divide en las cinco
etapas (cian, magenta, ámbar, rosa, violeta), con meseta visual entre 0.42 y
0.68 y una línea de etapa actual.

Cada knob lleva:

- label de 6 px arriba y chip de capa (`A`, `B`, `A/B`, `C`, `C/D`, `E`,
  `A–E`) a la derecha del label;
- valor monoespaciado debajo (10.8 px; FRACTURE 15 px);
- grupo de rail arriba (`GESTO`, `TIEMPO`, `MATERIA`, `GRAVEDAD`, `STAGE`).

La celda **STAGE** (100 × 82) muestra etapa, `id_fracture`, barras A–E,
`EVENTS/s`, `GAP`, `FREEZE` y `VOID`. No es interactiva: es la lectura derivada
que evita abrir IDENTITY.

### 1.1 Orden de la rail

```text
GESTO      FRACTURE   EVOLUTION
GESTO      VOID       RESONANCE   (RESONANCE es GRAVEDAD)
TIEMPO     DENSITY    INSTABILITY
TIEMPO     COLLAPSE   SUCTION     (SUCTION es GRAVEDAD)
MATERIA    SHATTER    METALLIC
MATERIA    TEARING    STAGE
```

Al pie: chips de presencia `A 55 · B 75 · C 45 · D 25 · E 30` y la nota
`LAYER PRESENCE · MODEL`.

---

## 2. Capas A–E

| Capa | Nombre | Rol | Acento | IDs que la mueven |
| --- | --- | --- | --- | --- |
| A | **Temporal Shatter** | bursts, micro-pulsos, phase resets | cian | `id_shatter`, `id_fracture`, `id_density`, `id_instability` |
| B | **Metallic Tearing** | parciales inarmónicos, pitch drift, cuerpo metálico | magenta | `id_metallic`, `id_tearing`, `id_resonance` |
| C | **Spatial Suction** | sub drop, estrechamiento estéreo, gravedad | ámbar | `id_suction`, `id_collapse`, `id_resonance` |
| D | **Spectral Disintegration** | freeze, grano, bloom y polvo | rosa | `id_evolution`, `id_collapse`, `id_resonance` |
| E | **Impact / Silence** | cut, hold, duck y silencio | ámbar claro | `id_void`, `id_collapse`, `id_fracture` |

El color no es el único indicador: cada capa lleva letra, nombre, chip y una
posición fija en la rail. C y E comparten la familia ámbar; se distinguen por
posición, label y comportamiento (succión vs. silencio).

### 2.1 Etapa derivada

La etapa no es un parámetro nuevo. Se calcula con `id_fracture` y
`id_evolution`:

```text
stage_target = clamp(id_fracture + 0.25 · (id_evolution − 0.5), 0, 1)
```

| Etapa | `id_fracture` | A | B | C | D | E |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| BYPASS | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| INSTABILITY | 0.00–0.18 | 0.15 | 0.10 | 0.05 | 0.05 | 0.00 |
| TEMPORAL DISTORTION | 0.18–0.42 | 0.35 | 0.30 | 0.15 | 0.15 | 0.05 |
| FRACTURE | 0.42–0.68 | 0.55 | 0.75 | 0.45 | 0.25 | 0.30 |
| COLLAPSE | 0.68–0.88 | 0.35 | 0.55 | 0.85 | 0.70 | 0.65 |
| VOID | 0.88–1.00 | 0.05 | 0.10 | 0.20 | 0.45 | 1.00 |

El mockup muestra **FRACTURE · 0.58**, con presencia `A 55 / B 75 / C 45 /
D 25 / E 30` y etapa ámbar en header, rail, readout y stage ruler.

---

## 3. Lienzo y zonas

Canvas lógico **1280 × 800**: header 64 + cuerpo 624 + footer 112. Mínimo
1000 × 640; por debajo se habilita scroll, no se reflota el layout.

| Zona | Rect (x, y, w × h) | Contenido |
| --- | --- | --- |
| Header | `0, 0, 1280 × 64` | marca, preset, stage, freeze/TC, A/B, SYNC/CPU/VOICES/MPE/LAT/OS |
| Rail | `16, 80, 224 × 600` | 11 knobs IDENTITY + celda STAGE + presencia A–E |
| Página | `252, 80, 1024 × 600` | título, tabs, Event Field, cards, ribbon |
| Footer | `0, 688, 1280 × 112` | teclado, 16 LEDs, 16 AT, meter, latencia |

### 3.1 MAIN

| Elemento | Rect | Notas |
| --- | --- | --- |
| Título + hint | `252, 88` | `MAIN` 12 px; meta de etapa a la derecha |
| Tabs de 8 páginas | `252, 114, 624 × 22` | `MAIN · IDENTITY · FRACTURE · RESONANCE · ATMOSPHERE · TRANSIENT · TEMPORAL · OUTPUT` |
| Event Field | `252, 144, 1004 × 240` | panel; pozo `264, 168, 980 × 200` |
| Readout strip | `264, 168, 980 × 22` | 8 lecturas: events, CV, gaps, silence, density, stage, freeze, void |
| Horizonte | centro `1010, 248`, r 30 | disco rx 162 / ry 36, tilt −14°; anillo de fotones |
| Reloj de dilatación | `1150, 312`, r 20 | lectura decorativa `CLOCK 0.37` |
| Carriles A–E | `276, 302…350` | A shatter, B tearing, C suction, D freeze, E void |
| Stage ruler | `276, 352, 544 × 10` | 5 bandas + marcador en 0.58 |
| PERFORM | `252, 396, 488 × 200` | 6 knobs de 52, dos filas de 3 |
| VOICE / GLOBAL | `756, 396, 500 × 200` | POLY/MONO/LEGATO, 4 knobs, MPE |
| FRACTURE SCRUB | `252, 604, 1004 × 32` | delta momentáneo, retorno al base |
| Hint | `252, 660` | etapa derivada, field read-only, freeze/void |
| Teclado | `16, 716, 776 × 72` | 2 octavas C3–B4 |
| Voces / AT | `808, 696, 200 × 60` | 2 × 8 LEDs y 2 × 8 barras |
| Meter L/R | `1224, 696, 40 × 96` | 0/−6/−12/−30/−60 dB |

El Event Field no es un osciloscopio: la timeline de fuente es una capa, pero el
centro es el agujero negro y los carriles de eventos. El readout strip es la
lectura de performance; el detalle se lee en la stage ruler.

### 3.2 ADVANCED

Vista de inspección, no una novena página serializada. Se abre desde `ADV` y el
chip `ADV · MATRIX` queda activo; las ocho tabs siguen visibles.

| Elemento | Rect | Contenido |
| --- | --- | --- |
| Título | `252, 88` | `ADVANCED`; meta `A–E · 11 IDENTITY` |
| Layer cards | `252, 144`, 5 × `196 × 160`, gap 8 | A Shatter, B Tearing, C Suction, D Disintegration, E Impact/Silence |
| Scheduler / Stutter | `252, 316, 247 × 196` | 3 clock lanes, resets, gaps, density/instability |
| Spectral Tearing | `507, 316, 247 × 196` | 14 parciales, ghost copy, metallic/tearing |
| Sub Suction | `762, 316, 247 × 196` | sub drop, width narrowing, suction/resonance |
| Collapse / Void | `1017, 316, 247 × 196` | collapse curve, auto-freeze ring, void shape |
| OUTPUT / CHAIN | `252, 524, 1004 × 96` | 6 etapas, sliders, meter, correlación, reverb cut |
| Hint | `252, 660` | prioridad `E > C > A > B > D` y nota de rail |

Las layer cards son read-only: presencia, mini-visual, descripción, ID y una
lectura. La superficie interactiva de identidad sigue siendo la rail. Los
paneles centrales muestran los motores derivados, no duplican los once `id_*`.

---

## 4. Event Field: capas y lectura

De atrás hacia adelante:

1. **Lensed grid** espaciotemporal curvada por el horizonte, determinista.
2. **Horizonte y disco de acreción**: disco `INK`, anillo de fotones, halos,
   lado `BLUESHIFT` cian y `REDSHIFT` ámbar.
3. **Timeline de fuente**: 2 ciclos, copia fracturada magenta, ticks de evento.
4. **Carriles A–E**:
   - A · SHATTER: ticks de burst y micro-pulsos; altura = duración.
   - B · TEARING: parciales y pitch drift en dientes irregulares.
   - C · SUCTION: caída de sub y estrechamiento estéreo (`W .42`).
   - D · FREEZE: bandas congeladas y grano.
   - E · VOID: bloques de silencio y ducking.
5. **Stage ruler** con `INSTABILITY · DISTORTION · FRACTURE · COLLAPSE · VOID`
   y marcador de histéresis.
6. **Dilation clock** `CLOCK 0.37`.
7. **Readout strip**: `EVENTS/s 12.4`, `CV 0.42`, `GAPS 18%`, `SILENCE 12%`,
   `DENSITY 0.58`, `STAGE FRACTURE`, `FREEZE OFF`, `VOID 0.28`.

Los gaps de muestra están en `x=488…512` y `x=664…694`; la lane E los repite
como bloques de silencio. El field es read-only y, sin telemetría, se rotula
`MODEL`: nunca finge eventos reales.

---

## 5. ADVANCED: qué muestra cada bloque

- **A · TEMPORAL SHATTER:** 18 ticks de burst, micro-pulsos, presencia 55 %.
  Lectura `8.2 BURSTS/s`.
- **B · METALLIC TEARING:** 14 parciales con ghost copy y pitch drift,
  presencia 75 %. Lectura `12 PARTIALS`.
- **C · SPATIAL SUCTION:** curva de sub drop y width narrowing, presencia 45 %.
  Lectura `SUB −18 dB`.
- **D · SPECTRAL DISINTEGRATION:** bandas freeze, grano, bloom, presencia 25 %.
  Lectura `FREEZE 25%`.
- **E · IMPACT / SILENCE:** cut/hold/release/bloom, presencia 30 %.
  Lectura `SILENCE 12%`.

Los paneles centrales:

- **Scheduler / Stutter:** tres relojes `1/4`, `1/8`, `1/16`, phase resets y
  gaps; `DENSITY 0.58`, `INSTABILITY 0.24`, `GAP 18%`; lectura
  `EVENTS 12.4/s · CV 0.42`.
- **Spectral Tearing:** parciales y copia fantasma; `METALLIC 0.61`,
  `TEARING 0.47`, `DRIFT 7 ct`; lectura `PARTIALS 12 · ±7 ct · GHOST COPY`.
- **Sub Suction:** sub drop y width; `SUCTION 0.38`, `RESONANCE 0.52`,
  `WIDTH 0.42`; lectura `GRAVITY WELL · CENTER FALL`.
- **Collapse / Void:** curva de colapso, anillo `AUTO`, forma de silencio;
  `COLLAPSE 0.31`, `VOID 0.28`, `FREEZE 0.50`; lectura
  `AUTO-FREEZE 0.31 · DUCK −24 dB`.

**Output / Chain:** `DRIVE → EQ → CHORUS → REVERB → WIDTH → LIMIT`, con
`REVERB CUT` por void, master gain, width, ceiling, correlación, meter L/R y
chips `VOID DUCK`, `AUTO-FREEZE`, `OS 2×`.

---

## 6. Paleta y contraste

Base Klyntone (`klyntone-plugin-common::theme::palette`) + semántica de
relatividad. No hay colores nuevos hardcodeados.

| Rol | Token | Hex | Uso |
| --- | --- | --- | --- |
| Fondo | `BG` | `#0B0714` | canvas, letterbox, espacio profundo |
| Centro | `BG_CENTER` | `#120A24` | degradado de página |
| Panel | `PANEL_TOP` → `PANEL_BOTTOM` | `#1E1134` → `#150A24` | cards, header, footer |
| Pozo | `WELL` | `#0B0616` | Event Field, scopes, cards |
| Texto | `TEXT` / `TEXT_BRIGHT` | `#E8F7FA` / `#F5EEFF` | valores, títulos |
| Secundario | `MUTED` | `#7FA3B8` | labels, unidades, meta |
| Lente / capa A | `CYAN` / `CYAN_LIGHT` | `#22D3EE` / `#8CF4FF` | grilla, timeline, foco |
| Capa B | `MAGENTA` / `MAGENTA_LIGHT` | `#C04CF0` / `#E3B4F7` | tearing, parciales |
| Capa C/E | `AMBER` / `AMBER_LIGHT` | `#DC9E4C` / `#FFD08A` | succión, disco, silencio |
| Capa D | `PINK` / `PINK_LIGHT` | `#FF5CA8` / `#FFD1F2` | freeze, colapso, pulso |
| Frío | `VIOLET` | `#7C4DFF` | relleno de espectro, grilla; nunca texto |
| Núcleo | `MIST` | `#F3F8FB` | anillo de fotones, picos |
| Horizonte | `INK` | `#05020A` | disco negro, teclas negras |

### 6.1 Contraste medido

| Par | Ratio | Nivel |
| --- | --- | --- |
| `TEXT` sobre `PANEL_TOP` | **16.13:1** | AAA |
| `TEXT` sobre `PANEL_BOTTOM` | **17.37:1** | AAA |
| `MUTED` sobre `PANEL_TOP` | **6.61:1** | AA |
| `MUTED` sobre `PANEL_BOTTOM` | **7.12:1** | AAA |
| `MUTED` sobre `WELL` | **7.45:1** | AAA |
| `CYAN` sobre `PANEL_TOP` | **9.81:1** | AAA |
| `CYAN_LIGHT` sobre `WELL` | **15.69:1** | AAA |
| `MAGENTA_LIGHT` sobre `PANEL_TOP` | **10.24:1** | AAA |
| `AMBER` sobre `PANEL_TOP` | **7.63:1** | AAA |
| `PINK_LIGHT` sobre `PANEL_TOP` | **13.21:1** | AAA |
| `VIOLET` sobre `PANEL_TOP` | 3.68:1 | **solo relleno/trazo; nunca texto** |

Reglas: texto principal ≥ 7:1; secundario ≥ 4.5:1; foco siempre cian; el glow
son dos o tres trazos translúcidos, nunca blur; el texto nunca se dibuja sobre
el horizonte o el disco.

---

## 7. Tipografía

| Rol | Tamaño | Familia | Ejemplo |
| --- | --- | --- | --- |
| Wordmark | 22 px | sans bold | `FRACTURE` |
| Tagline | 5.0 px | mono | `CINEMATIC TEMPORAL DISTORTION` |
| Título de página | 12 px | sans bold | `MAIN` / `ADVANCED` |
| Título de card | 10.5 px | sans bold | `EVENT FIELD` |
| Título de layer card | 7.0 px | mono bold | `TEMPORAL SHATTER` |
| Label de identidad | 6.0 px | mono | `FRACTURE` |
| Valor de identidad | 10.8–15 px | mono | `0.58` |
| HUD / meta | 4.7–6.3 px | mono | `A/B/C/E`, `STAGE` |
| Lane / stage ruler | 4.8–5.0 px | mono | `A · SHATTER` |
| Key label | 6.0 px | mono | `C3` |

El tagline del header vive en la línea de marca (`x=126, y=27`) para no tocar el wordmark. La rail usa
micro-labels de 4.8 px solo para grupo y chip; los labels funcionales quedan en
6 px y los valores en 10.8 px.

---

## 8. Estados y lectura

| Estado | Dónde | Cómo se ve |
| --- | --- | --- |
| Stage FRACTURE | header, rail, readout, ruler | ámbar + texto; chip `STAGE FRACTURE` |
| Selected / on | tabs, chips, rail | relleno + barra superior de 2 px |
| Freeze OFF | header/rail | chip y celda `FREEZE OFF` |
| Collapse 0.31 | header/rail | chip `TC 0.31` ámbar |
| Void 0.28 | rail/readout/lane E | bloques de silencio y `VOID 0.28` |
| MPE · 3 | header/footer | chip ámbar y 3 LEDs activos |
| Edited | ADVANCED header | punto ámbar + `EDITED` |
| Reverb cut | ADVANCED output | etapa `REVERB` tachada, `CUT` ámbar |
| Layer presence | rail/layer cards | barra + porcentaje `A 55…E 30` |
| Model | Event Field | `MODEL` en rail; read-only, sin telemetría |
| NaN / drop | footer | `DROP 0 · NaN 0`; nunca solo color |

La stage ruler y los chips usan el mismo mapa de color que el arco de FRACTURE:
cian → magenta → ámbar → rosa → violeta para las cinco etapas.

---

## 9. Notas de implementación en egui

1. **Contrato:** 144 IDs (133 + 11 `id_*`). No se renombra, elimina ni reutiliza
   ningún ID; los macros legacy siguen existiendo como offsets.
2. **Rail global:** los once `id_*` se dibujan una vez. Las páginas muestran
   puntos de enlace o lecturas, nunca knobs duplicados. El presupuesto de 12
   knobs aplica al cuerpo de página, no a la rail.
3. **Ocho páginas:** MAIN, IDENTITY, FRACTURE, RESONANCE, ATMOSPHERE,
   TRANSIENT, TEMPORAL (MOD/COLLAPSE), OUTPUT. ADVANCED es configuración, no
   página serializada.
4. **Etapa derivada:** `stage_target = clamp(id_fracture + 0.25 · (id_evolution
   − 0.5), 0, 1)`, con histéresis y dwell. No es un parámetro nuevo.
5. **Event Field:** lee snapshots de UI y `SharedState`; no lee el buffer de
   audio, no toma locks y no aloca por frame. Si no hay telemetría, se rotula
   `MODEL`. 30 fps; 10 fps en reduced motion.
6. **Carriles:** son representaciones de `id_density`, `id_instability`,
   `id_void`, `id_suction`, `id_tearing`; no editan valores.
7. **Scale-to-fit:** `fit = min(vw/1280, vh/800)`; si `fit < 0.78`, se fija en
   0.78 y se envuelve en `ScrollArea::both()`. **Nunca** `set_zoom_factor`.
8. **Una capa transformada** (`TSTransform` + `set_transform_layer`) para
   pintura y hit-testing; `ui.set_clip_rect(canvas_rect)`.
9. **Glow:** dos o tres trazos translúcidos; sin blur. Scanlines solo en
   `WELL`; grilla lensada determinista; sin RNG por frame.
10. **Accesibilidad:** knobs como `WidgetInfo::slider`; stage/chips como
    `Button`/`Group`; páginas como `Tab`; el Event Field expone un resumen de
    eventos, gaps, silence y stage; los LEDs anuncian voz/presión.
11. **Reduced motion:** desactiva halos animados, scanlines, grano y pulso de
    eventos; grilla estática; visualizadores a 10 fps.
12. **Responsive:** 1000 × 640 mínimo; el modo compacto apaga disco de
    acreción, lluvia de datos y decoración; no reflota controles.

---

## 10. Validación

- `xmllint --noout` en ambos SVG: XML válido.
- `rsvg-convert -w 1280 -h 800`: PNG exactos **1280 × 800**, RGB.
- `PIL.Image.verify()`: ambos PNG íntegros.
- Revisión 2× por regiones: header, rail, Event Field, lanes/stage, PERFORM,
  VOICE, layer cards, scheduler, spectral, sub, collapse/void y output.
- Comprobación geométrica de cajas de texto: **226 textos en MAIN, 284 en
  ADVANCED, 0 solapes texto-texto y 0 cajas fuera del canvas**.
- No queda la rail 6 + 6: la rail es 11 `id_*` + STAGE; los macros legacy no
  aparecen.
- Sin imágenes, logos, fuentes externas ni assets de terceros.
- No se modificó código, docs ni otros plugins. Sin commit.

---

## 11. Originalidad y alcance

Todo el arte es vectorial y original: horizonte, disco, anillos, grilla
lensada, relojes, carriles de evento, grietas, lluvia de datos y teclado. No
hay fotogramas, posters, logos, tipografías de películas ni marcas.

Esta carpeta es solo diseño: no implementa DSP, parámetros, presets ni editor.
No hay commit.
