# Klyntone Fracture — mockups de alta fidelidad

Solo diseño. Esta carpeta no contiene DSP, ni código de plugin, ni cambios al
workspace. Los dos SVG son originales, vectoriales y se renderizan a PNG
1280 × 800.

| Archivo | Vista | Canvas |
| --- | --- | --- |
| `mockup-main.svg` · `mockup-main.png` | MAIN: performance, campo temporal y teclado | 1280 × 800 |
| `mockup-advanced.svg` · `mockup-advanced.png` | MATRIX: los seis motores + cadena de salida | 1280 × 800 |

**Concepto rector (revisión 2):** *el tiempo no se decora: cae en un agujero
negro*. La metáfora visual es la relatividad alrededor de un horizonte de
sucesos: un disco de acreción inclinado, un anillo de fotones, una grilla
espaciotemporal curvada por lente gravitacional, relojes que se dilatan,
corrimiento al rojo/azul y líneas de tiempo que se estiran hasta congelarse.
No es un synthwave de sol y palmeras ni un panel de laboratorio: es una consola
cinematográfica oscura, quieta en reposo, con el movimiento concentrado en el
campo gravitacional.

La UI conserva el lenguaje de Klyntone: misma retícula de 4 px, mismos tokens
de `klyntone-plugin-common::theme::palette`, misma disciplina de foco cian y
misma tipografía técnica. El agujero negro es arte propio, no una imagen.

---

## 1. Lienzo y zonas

Canvas lógico **1280 × 800**, relación 16:10, múltiplo de 4. Header de 64,
footer de 112 y cuerpo de 624. El mínimo de implementación sigue siendo
1000 × 640; por debajo se habilita scroll, no se reflota el layout.

### 1.1 Estructura común

| Zona | Rect (x, y, w × h) | Contenido |
| --- | --- | --- |
| Ventana | `0, 0, 1280 × 800` | Fondo, letterbox, campo de fondo |
| Header | `0, 0, 1280 × 64` | Marca, preset, categoría, A/B, SYNC/CPU/VOICES/MPE/LAT/OS, gear/ADV |
| Rail | `16, 80, 224 × 600` | 6 MACRO + 6 PERFORM, y un pozo gravitacional decorativo |
| Página | `252, 80, 1024 × 600` | Título, tabs, contenido, hints |
| Footer | `0, 688, 1280 × 112` | Teclado, voces, aftertouch, medidores, estado |

El header y el footer son idénticos en las dos vistas. El rail no se mueve
entre MAIN y MATRIX. Cambiar de vista no desplaza el chrome.

### 1.2 MAIN

| Elemento | Rect | Notas |
| --- | --- | --- |
| Título + hint | `252, 88` | `MAIN` 12 px; hint 6.2 px |
| Tabs de 7 páginas | `252, 114, 642 × 22` | MAIN activa con barra superior + relleno |
| Temporal Field | `252, 144, 1004 × 212` | Panel; pozo `264, 170, 980 × 174` |
| Horizonte (MAIN) | centro `980, 252`, r 34 | Anillo de fotones r 38; disco rx 168 / ry 40, tilt −15° |
| Reloj de dilatación | `1160, 300`, r 22 | Anillos r 58 / 78 / 102 alrededor del horizonte |
| PERFORM | `252, 368, 488 × 224` | 6 knobs de 52, dos filas de 3 |
| VOICE / GLOBAL | `756, 368, 500 × 224` | Segmented POLY/MONO/LEGATO, 4 knobs, chips MPE |
| Ribbon TEMPORAL SCRUB | `252, 608, 1004 × 32` | Handle en +0.14, retorno al centro |
| Hint de página | `252, 660` | Una línea, nunca párrafo |
| Teclado | `16, 716, 776 × 72` | 2 octavas C3–B4, 14 teclas blancas |
| Voces / AT | `808, 696, 200 × 60` | 16 LEDs y 16 barras en 2 filas de 8 |
| Meter L/R | `1224, 696, 40 × 96` | Escala 0/−6/−12/−30/−60 dB |

El field se movió de `y=112` (spec original) a `y=144` porque la barra de tabs
ocupa `114..136`; el resto de la retícula se conserva. Esto evita que el
visualizador compita con la navegación y mantiene el footer intacto.

### 1.3 MATRIX (vista avanzada)

No es una octava página serializada: es una vista de inspección que se abre
desde `ADV`. El chip `ADV · MATRIX` de la barra de tabs queda activo; las siete
páginas siguen visibles para volver.

| Elemento | Rect | Contenido |
| --- | --- | --- |
| Título | `252, 88` | `ADVANCED`; meta de los seis motores |
| Spacetime Field | `252, 144, 1024 × 240` | Pozo `264, 168, 1000 × 200` |
| Horizonte (MATRIX) | centro `760, 262`, r 38 | Disco rx 222 / ry 56, tilt −13° |
| Reloj principal | `1128, 246`, r 34 | Lectura `CLOCK 1.42×` |
| Engine cards | `252, 396`, 6 × `164 × 156`, gap 8 | DF, CR, CA, PT, TM, TC |
| OUTPUT / CHAIN | `252, 564, 1024 × 112` | 6 etapas, 3 sliders, meter, correlación |
| Footer | `0, 688` | Igual que MAIN |

Las cards muestran dos knobs de 38, un slider y un mini-visualizador cada una.
TM usa un step editor de 16 celdas de solo lectura; TC usa una curva de
colapso y un anillo de freeze. La card no duplica IDs: solo expone una muestra
compacta de la familia que ya vive en su página.

---

## 2. Lenguaje visual: agujero negro y relatividad

### 2.1 Capas del campo

1. **Grilla espaciotemporal deformada.** Líneas verticales y horizontales se
   muestrean cada 8 px y se desplazan con una función determinista de lente:
   `s = 1 + k / (r² + 900)`, con tope 2,6 y un giro tangencial de hasta 0,38 rad.
   No hay RNG por frame. En egui se dibuja con `Shape::line` sobre `Vec<Pos2>`
   preasignado.
2. **Horizonte de sucesos.** Disco negro `INK` con borde negro y un anillo de
   fotones ámbar de 1,6 px, con dos halos translúcidos (4,8 px al 16 % y 2,6 px
   al 18 %). Nunca hay blur.
3. **Disco de acreción.** Elipse inclinada −13°/−15°, con capas magenta, ámbar
   y marfil. La mitad frontal (inferior) es más brillante; el punto caliente
   está en el lado que se acerca. La mitad trasera es más fría y tenue.
4. **Redshift / blueshift.** El lado izquierdo del disco usa cian/azul de lente;
   el derecho, ámbar/naranja y magenta. Se rotula `BLUESHIFT` y `REDSHIFT`
   (más `z 0.37` en MATRIX). El color no es el único indicador: el texto y la
   posición también lo dicen.
5. **Relojes y anillos de dilatación.** Anillos concéntricos con ticks y
   dash arrays distintos (ámbar, cian, magenta) y una esfera de reloj con
   manecillas. En MATRIX, `CLOCK 1.42×`; en MAIN, `CLOCK 0.37`.
6. **Líneas de tiempo.** En MAIN, la forma de onda de 2 ciclos se acerca al
   horizonte y se copia fracturada en magenta. En MATRIX, tres timelines se
   estiran y terminan en el anillo; una copia punteada representa la fractura.
7. **Lluvia de datos y grietas.** Segmentos verticales de 3–12 px con alpha
   0,03–0,16 y polilíneas de fractura de 1 px. Son decorativas, estáticas y
   deterministas.

### 2.2 Lo que no se hace

- No se usan imágenes, capturas, posters, logos de películas ni marcas.
- No se usa blur para el glow: son dos o tres trazos translúcidos.
- No se usan `VIOLET` ni `DIM` como texto normal.
- No se usan halos detrás de etiquetas; el texto siempre va sobre superficie
  limpia o sobre un pozo con contraste suficiente.
- No se anima el chrome. El movimiento vive en el campo y en los medidores.

---

## 3. Paleta y contraste

Base Klyntone (`klyntone-plugin-common::theme::palette`) + semántica de
relatividad. No hay colores nuevos hardcodeados en el editor: el mockup usa los
tokens y, si se implementa, el acento de Fracture se declara con `Accent::new`
en `src/theme.rs` (nunca dentro de un widget).

| Rol | Token | Hex | Uso en el mockup |
| --- | --- | --- | --- |
| Fondo / espacio profundo | `BG` | `#0B0714` | Canvas, letterbox, base del campo |
| Centro de fondo | `BG_CENTER` | `#120A24` | Degradado de página |
| Panel | `PANEL_TOP` → `PANEL_BOTTOM` | `#1E1134` → `#150A24` | Cards, header, footer |
| Pozo | `WELL` | `#0B0616` | Fields, mini-visualizadores, preset well |
| Línea | `LINE` | `#3A2352` | Bordes en reposo, tracks |
| Línea brillante | `LINE_BRIGHT` | `#6B4A8A` | Ticks, divisores decorativos |
| Texto principal | `TEXT` | `#E8F7FA` | Valores, nombres, títulos |
| Texto brillante | `TEXT_BRIGHT` | `#F5EEFF` | Wordmark, títulos de card activos |
| Texto secundario | `MUTED` | `#7FA3B8` | Labels, unidades, hints |
| Lente / cian | `CYAN` · `CYAN_LIGHT` | `#22D3EE` · `#8CF4FF` | Grilla lensada, waveform, foco, LEDs |
| Disco / ámbar | `AMBER` · `AMBER_LIGHT` | `#DC9E4C` · `#FFD08A` | Acreción, aftertouch, advertencia |
| Secundario / magenta | `MAGENTA` · `MAGENTA_LIGHT` | `#C04CF0` · `#E3B4F7` | Copia fracturada, cuerpo resonante |
| Frío profundo | `VIOLET` | `#7C4DFF` | Espectro, grilla secundaria, relleno |
| Colapso / rosa | `PINK` · `PINK_LIGHT` | `#FF5CA8` · `#FFD1F2` | Anillo de freeze, pulso, TC |
| Éxito | `SUCCESS` | `#78C896` | SYNC, estado sano |
| Error | `DANGER` | `#E06262` | NaN / voz en danger |
| Marfil | `MIST` | `#F3F8FB` | Núcleo de photon ring, picos de meter |
| Tinta | `INK` | `#05020A` | Horizonte, teclas negras, labels sobre teclas |

### 3.1 Contraste medido (WCAG 2.1, sRGB)

| Par | Ratio | Nivel / uso |
| --- | --- | --- |
| `TEXT` sobre `PANEL_TOP` | **16.13:1** | AAA — texto principal |
| `TEXT` sobre `PANEL_BOTTOM` | **17.37:1** | AAA — texto principal |
| `MUTED` sobre `PANEL_TOP` | **6.61:1** | AA — labels y unidades |
| `MUTED` sobre `PANEL_BOTTOM` | **7.12:1** | AAA — labels |
| `MUTED` sobre `WELL` | **7.45:1** | AAA — labels dentro del field |
| `CYAN` sobre `PANEL_TOP` | **9.81:1** | AAA — acentos y valores |
| `CYAN_LIGHT` sobre `WELL` | **15.69:1** | AAA — waveform |
| `MAGENTA_LIGHT` sobre `PANEL_TOP` | **10.24:1** | AAA — copia fracturada |
| `AMBER` sobre `PANEL_TOP` | **7.63:1** | AAA — disco, avisos |
| `PINK_LIGHT` sobre `PANEL_TOP` | **13.21:1** | AAA — freeze/pulso |
| `PINK` sobre `WELL` | **6.99:1** | AA — solo acento gráfico, no texto pequeño |
| `VIOLET` sobre `PANEL_TOP` | 3.68:1 | **Prohibido como texto**; solo relleno |

Reglas duras del mockup:

- Texto principal siempre ≥ 7:1; secundario ≥ 4.5:1.
- `VIOLET` y `DIM` nunca se usan como texto normal.
- El foco es siempre cian, con anillo de 2 px y 1 px de separación.
- La selección agrega barra superior de 2 px + relleno, no solo color.
- El glow va detrás de formas, nunca detrás de texto.

---

## 4. Tipografía

Familias embebidas por el tema común. El mockup usa DejaVu Sans / DejaVu Sans
Mono (fallback de `font_ui`, `font_data`), con las mismas relaciones de tamaño.

| Rol | Tamaño en el mockup | Peso / familia | Ejemplo |
| --- | --- | --- | --- |
| Wordmark | 18 px | bold, sans | `FRACTURE` |
| Título de página | 12 px | bold, sans | `MAIN` / `ADVANCED` |
| Título de card | 10.5 px / 8.4 px MATRIX | semibold, sans | `TEMPORAL FIELD`, `SOURCE` |
| Etiqueta de control | 6.0–6.3 px | mono, uppercase | `FRACTURE`, `DILATION` |
| Valor | 7.2–8.5 px | mono | `0.62`, `−6.0 dB` |
| Valor grande | 13.5 px | mono | `0.62` en el macro |
| HUD / meta | 6.0–6.3 px | mono | `DF · SOURCE` |
| Key label | 6.0 px | mono | `C3`, `C4`, `B4` |
| Micro-lectura | 4.0–5.0 px | mono | `FROZEN`, `T5`, números de voz |

El wordmark baja a 18 px para dejar 19 px libres antes del preset well en
1280; a 22 px se solapaba con el well. Es la única concesión tipográfica del
header y está documentada para que la implementación no la “corrija” contra el
layout.

---

## 5. Componentes y estados

### 5.1 Rail

- 2 columnas × 3 filas de macros + 2 columnas × 3 filas de performance.
- Macro: knob de 76 px, arco de 270°, marca de detent en 0.5, valor 13.5 px.
- PERFORM: knob de 50 px, valor 8 px.
- Estados muestreados: `FRACTURE 0.62`, `RESONANCE 0.50 NEUTRAL`,
  `ATMOSPHERE 0.30`, `COLLAPSE 0.25`, `MOTION 0.40`, `TONE 0.55`;
  `AT→COLLAPSE 0%` y `MW→COLLAPSE 0%` en reposo.
- El rail no inventa 12 `macro_*`: son 6 macros reales + 6 parámetros de
  performance de §7.

### 5.2 Field y visualizadores

- **MAIN · Temporal Field:** waveform de 2 ciclos + copia fracturada magenta +
  ticks de evento + anillo de colapso + reloj de dilatación + horizonte.
- **MATRIX · Spacetime Field:** grilla lensada, disco, horizonte, anillos de
  dilatación, tres timelines, reloj, redshift/blueshift y lecturas de estado.
- Sin buffers de audio: solo params y `SharedState` (voice mask, presión,
  peaks, CPU, freeze). 30 fps; 10 fps en reduced motion.
- El field se apaga si el rect no es visible. No aloca por frame.

### 5.3 Cards de engine (MATRIX)

| Card | Mini-visual | Knobs | Slider |
| --- | --- | --- | --- |
| DF · SOURCE | 2 ciclos saw + copia fracturada | FRACTURE, FOLD | DETUNE |
| CR · BODY | 8 barras modales tipo GLASS | DECAY, DAMP | SPREAD |
| CA · AIR | espectro de formantes de 2 air voices | LEVEL, AIR | EVOLUTION |
| PT · ATTACK | envolvente STRIKE 180 ms | LEVEL, DECAY | RANDOM |
| TM · MOTION | step editor de 16 celdas, playhead | RATE, CHAOS | SMOOTH |
| TC · COLLAPSE | curva tiempo × feedback + freeze ring | AMOUNT, TIME | FEEDBACK |

La card no abre un disclosure ni duplica la página: es un resumen. El detalle
completo sigue en FRACTURE, RESONANCE, ATMOSPHERE, TRANSIENT y TEMPORAL.

### 5.4 Estados visibles

| Estado | Dónde | Cómo se ve |
| --- | --- | --- |
| Rest | toda la UI | panel gradiente, borde `LINE`, texto `TEXT` |
| Selected / on | MAIN, tabs, chips | relleno del acento + barra superior de 2 px + texto brillante |
| Neutral | macro RESONANCE | arco sin relleno, `NEUTRAL` en `MUTED`, detent visible |
| Bypass | OUTPUT · CHORUS | etapa atenuada, nombre tachado, `BYPASS` ámbar |
| Freeze | MATRIX · TC | anillo detenido, `0.5` y `FROZEN`; lectura `ON · 0.50` |
| Edited | MATRIX header | punto ámbar + `EDITED` |
| MPE | header y footer | chip ámbar `MPE · 3`; 3 LEDs/presiones activos |
| CPU | header | `CPU 12%` cian; >80 % sería ámbar y >95 % `DANGER` |
| NaN / drop | footer | `NaN 0`, `DROP 0`; el error nunca es solo color |
| Disabled | spec | 47 % de opacidad, sin hover/foco, pero no se usa para “no aplica” |

El mockup muestra el estado normal, no hover/focus, porque un snapshot estático
no debe fingir interacción. Los estados quedan especificados para egui.

---

## 6. Notas de implementación en egui

1. **No usar `set_zoom_factor`.** El canvas se dibuja en una capa transformada:
   `LayerId::new(Order::Middle, Id::unique("fracture-canvas"))` +
   `TSTransform::new(origin, scale)` + `ctx.set_transform_layer(...)`.
2. **Una sola matriz para pintar y hacer hit-testing.** Los rects de knobs,
   tabs, cards y teclado viven en puntos lógicos 1280 × 800. El click se
   transforma con la misma matriz.
3. **Escalado:** `scale = min(vw/1280, vh/800).clamp(0.05, 4.0)`; si baja de
   0.78, se fija en 0.78 y se envuelve en `ScrollArea::both()`. El mínimo real
   es 1000 × 640. El letterbox no tiene zonas muertas.
4. **Recorte:** `ui.set_clip_rect(canvas_rect)`; el field y el glow se recortan
   al pozo. El glow no invade el letterbox.
5. **Visualizadores:** `Painter` + `Shape::line`/`Mesh`, buffers
   `Vec<Pos2>` con capacidad fija, `clear()` + `push`, sin locks y sin leer el
   buffer de audio. 30 fps; 20 fps para espectros; 10 fps en reduced motion.
6. **Grilla lensada:** función determinista (sin RNG por frame), muestreo cada
   8 px y clip al pozo. En reduced motion se puede bajar a 16 px de muestreo y
   desactivar scanlines/grano.
7. **Glow:** dos o tres trazos concéntricos translúcidos; nunca `blur` ni
   `Shadow` detrás de texto.
8. **Scanlines:** solo dentro de `WELL`, 1 px cada 4 px, alpha 0.03; estáticas.
9. **Contraste:** validar con `theme::contrast_ratio` en tests; el mockup usa
   los pares de §3.1. `VIOLET`/`DIM` no son texto.
10. **Accesibilidad:** knobs/sliders como `WidgetInfo::slider`; toggles como
    `Button`; segmented como `ComboBox`/`Tab`; cards como `Group`; medidores
    anuncian dB; LEDs anuncian voz/presión; el cambio de página se anuncia.
11. **IDs:** no se agrega ninguno. El mockup referencia las familias existentes
    (`df_*`, `cr_*`, `ca_*`, `pt_*`, `tm_*`, `tc_*`, `chain_*`, `macro_*`).
    El horizonte, el disco y los relojes son decoración derivada de
    `tc_amount`, `tc_freeze`, `tc_time`, `tc_feedback`, `tc_pitch_drift` y del
    transporte; no son parámetros nuevos.
12. **Macros:** la rail muestra 6 `macro_*` + 6 controles de performance. No
    existen `macro_1..12`; si se quisieran 12 macros reales hace falta un bump
    de schema.
13. **Step editor:** solo lectura + playhead, como fija la spec. Los valores son
    deterministas; no hay 16 IDs por paso. El borde derecho ajusta
    `tm_step_count`.
14. **TC:** `tc_freeze` detiene el anillo y muestra `FROZEN`; `tc_time` y
    `tc_feedback` posicionan el punto de la curva; la zona >0.85 es ámbar. La
    lectura de MAIN es `FREEZE OFF`; la de MATRIX muestra el estado congelado
    para documentar el caso.
15. **Preset browser:** el header muestra el well, `03 / 10`, categoría,
    flechas y A/B. El browser completo (720 × 520) se abre como overlay con
    `Ctrl+P`; no se dibuja abierto para no tapar el campo temporal. En
    implementación, el well es el affordance y el overlay usa `GlowPanel` con
    acento magenta.

---

## 7. Validación

Hecha sobre los archivos finales:

- `xmllint --noout` en ambos SVG: XML válido.
- `rsvg-convert -w 1280 -h 800`: PNG exactos de **1280 × 800**, RGB.
- `PIL.Image.verify()`: ambos PNG íntegros, sin corrupción.
- Revisión 2× por regiones: header, rail, field, PERFORM/VOICE, footer,
  Spacetime Field, cards y OUTPUT.
- Sin solapes de texto en header, rail, cards, footer ni readouts.
- Comprobación geométrica de cajas de texto: 188 en MAIN y 234 en MATRIX,
  **0 solapes texto-texto** y **0 cajas fuera del canvas**.
- Sin controles fuera de la grilla de 4 px.
- Sin imágenes externas, sin fuentes externas, sin assets de terceros.
- Contraste comprobado con los pares de §3.1; texto principal ≥ 7:1 y
  secundario ≥ 4.5:1.

Comandos de reproducción:

```bash
rsvg-convert -w 1280 -h 800 mockup-main.svg -o mockup-main.png
rsvg-convert -w 1280 -h 800 mockup-advanced.svg -o mockup-advanced.png
python3 - <<'PY'
from PIL import Image
for f in ("mockup-main.png", "mockup-advanced.png"):
    im = Image.open(f); im.verify()
    print(f, Image.open(f).size)
PY
```

---

## 8. Originalidad y alcance

- Todo el arte es vectorial y original: horizonte, disco, anillos, grilla,
  relojes, grietas, lluvia de datos y teclado se dibujan con formas.
- No hay fotogramas, posters, logos, tipografías de películas ni marcas.
- No se modificó ningún archivo fuera de `plugins/klyntone-fracture/design/`.
- No se implementó código, DSP, parámetros ni presets.
- No hay commit.
