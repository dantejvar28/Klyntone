# Klyntone Orchestra — mockup y especificación visual

Mockup de alta fidelidad del VSTi de orquesta de Klyntone, 1100 × 700 px.

- `mockup.svg` — fuente vectorial editable (todos los textos son texto real, no trazados).
- `mockup.png` — export 1× a 1100 × 700, RGBA.

El lenguaje visual toma la *densidad y la calma* de un player orquestal profesional
(preset al centro, árbol de orquesta a la izquierda, mezcla a la derecha, keyswitches
abajo), pero **todo el arte es original**: el escenario son arcos concéntricos, haces de
luz y marcadores de sección dibujados con vectores. No hay fotografía, ni logos, ni
artwork de BBC / Spitfire, ni su distribución exacta de paneles.

---

## 1. Lienzo y retícula

| Zona | x | y | Ancho | Alto |
| --- | --- | --- | --- | --- |
| Ventana | 0 | 0 | 1100 | 700 |
| Header | 0 | 0 | 1100 | 66 |
| Cuerpo | 0 | 66 | 1100 | 546 |
| Panel izquierdo (orquesta) | 0 | 66 | 258 | 546 |
| Escenario + macros | 258 | 66 | 596 | 546 |
| Panel derecho (mezcla) | 854 | 66 | 246 | 546 |
| Tira de keyswitches | 0 | 612 | 1100 | 56 |
| Footer / estado | 0 | 668 | 1100 | 32 |

Retícula base de **4 px**. Todos los valores del mockup son múltiplos de 2 y caen en
4 px salvo los ajustes ópticos de texto (±0.5 px de baseline).

Ventana mínima recomendada: **1000 × 640**. Por debajo de 1000 px se ocultan las
etiquetas de sección del escenario y se colapsa el panel derecho a 210 px.

---

## 2. Color

Solo se usan tokens de `theme::palette`. No hay ningún color nuevo en el mockup.

### Neutros

| Token | Hex | Uso en este mockup |
| --- | --- | --- |
| `N0` | `#10161C` | Fondo de ventana, footer, pozos de preset y de fader |
| `N1` | `#161F27` | Header, paneles laterales, tira de keyswitches |
| `N2` | `#1D2934` | Pastillas de keyswitch, caja de nota, fondo de diálogos |
| `N3` | `#253341` | Chips de keyswitch en reposo, track de knobs, fondo de medidores |
| `N4` | `#2E4052` | Hairlines, arco de fondo del knob, hover de pastilla |
| `N5` | `#374D62` | Bordes de control, divisores de panel |
| `N6` | `#46627C` | Solo hairlines decorativas (nunca texto) |
| `N7` | `#7A9AB8` | Todo el texto secundario, etiquetas, unidades |
| `N8` | `#D1DCE6` | Nombres de instrumento, valores de fader |
| `N9` | `#EEF2F6` | Texto principal, wordmark, valores numéricos |

### Acento

| Token | Hex | Uso |
| --- | --- | --- |
| `A300` | `#90CBDF` | Etiqueta de sección seleccionada (`CELLI`), keyswitch activo |
| `A400` | `#69B9D3` | Anillo de foco, hover del acento |
| `A500` | `#4CAACA` | Barra de selección, arcos de valor, relleno de fader, dot de estado |
| `A700` | `#2E677A` | Fondo de chip activo, borde de la pastilla `Legato` |
| `A900` | `#1B3037` | Tinte de fila seleccionada |

### Semánticos

| Token | Hex | Uso |
| --- | --- | --- |
| `SUCCESS` | `#78C896` | Punto de `MOTOR LISTO` |
| `WARNING` | `#DC9E4C` | Marcas de pico del medidor master |

### Contraste medido (WCAG 2.1)

| Par | Ratio | Nivel |
| --- | --- | --- |
| `N9` sobre `N0` | 16.2:1 | AAA |
| `N9` sobre `N1` | 14.8:1 | AAA |
| `N7` sobre `N1` (etiquetas de panel) | 5.7:1 | AA |
| `N7` sobre `N0` (footer, stage) | 6.2:1 | AA |
| `N7` sobre `N2` (pastillas) | 5.0:1 | AA |
| `A500` sobre `N0` | 6.9:1 | AA |
| `A300` sobre `N0` | 10.2:1 | AAA |
| `WARNING` sobre `N1` | 7.2:1 | AAA |

Regla: **`N6` nunca se usa como color de texto ni de icono** (2.6:1 sobre `N1`).
En el SVG se usa únicamente en hairlines y en el borde del escenario.

---

## 3. Tipografía

| Rol | Fuente | Tamaño / peso | Dónde |
| --- | --- | --- | --- |
| Wordmark | **Cinzel** (display serif, OFL) | 16 px / 400, tracking +3 px | `KLYNTONE` |
| Subtítulo de marca | Inter | 8 px / 600, tracking +5.4 px | `ORCHESTRA` |
| Título de preset | Inter | 12 px / 500 | `Celli · Legato Espressivo` |
| Cabecera de sección | Inter | 9 px / 600, tracking +1.7 px, mayúsculas | `ORQUESTA`, `MEZCLA`, `MACROS`, `SALIDA` |
| Familia de orquesta | Inter | 9.5 px / 600, tracking +1.2 px | `STRINGS`, `BRASS` |
| Instrumento | Inter | 11 px / 400 (500 si está seleccionado) | `Violonchelos` |
| Articulación | Inter | 11 px / 400 | `Legato` |
| Etiqueta de macro | Inter | 8.5 px / 600, tracking +1.6 px | `DINÁMICA` |
| Etiqueta de mic | Inter | 8.5 px / 600, tracking +1.5 px | `CLOSE`, `ROOM`, `HALL` |
| Nombre de keyswitch | Inter | 10 px / 400 (500 si está activo) | `Sustained` |
| Metadato / micro-label | Inter | 7–7.5 px / 600, tracking +1.2–2 px | `PRESET 04 / 24`, `3 MICS` |
| Valor numérico | JetBrains Mono | 10.5–13 px / 400, cifras tabulares | `24`, `12%`, `-2.4 dB` |
| Valor de macro | JetBrains Mono | 12 px / 500 | `72%` |
| Valor master | JetBrains Mono | 22 px / 500 | `-6.0` |
| Key label | JetBrains Mono | 8 px / 400 | `C#0` |
| Escala de medidor | JetBrains Mono | 7 px / 400 | `-60 … 0` |

**Notas de implementación**

- Cinzel es solo para el wordmark. No se usa en ningún otro sitio: es una serif
  inscriptional y pierde legibilidad por debajo de 14 px.
- Inter y JetBrains Mono ya están embebidas (`assets/fonts/`). Falta una instancia
  estática de Cinzel en `assets/fonts/Cinzel-Regular.ttf` (OFL) registrada como
  familia `Cinzel` en `FontDefinitions`.
- Todas las cifras que cambian (CPU, dB, pico, CC) van en JetBrains Mono con
  `FontFamily::Monospace` para que no bailen.
- Las micro-labels de 6.8 px del escenario (`VIOLINES I`, `CELLI`, …) son fieles al
  render pero en egui conviene subirlas a **9 px** y ocultarlas por debajo de
  1000 px de ancho.

---

## 4. Header (0–66)

| Elemento | Geometría |
| --- | --- |
| Fondo | Degradado vertical `#18222B → #141C24`, hairline inferior `#2D3D49` 85 % |
| Marca | Arco original 24 × 28 en (20, 17): arco `A500` 1.6 px + arco interno `A300` 1 px al 50 % + base `N6` |
| Wordmark | `KLYNTONE` Cinzel 16 en (56, 33) |
| Subtítulo | `ORCHESTRA` Inter 8/600 tracking 5.4 en (57, 47) |
| Selector de preset | Caja (340, 14, 420 × 38) r4, relleno `N0` 65 %, borde `N5` 85 % |
| Chevrons | 12 × 10 en x = 352 y 748, trazo `N7` 1.3 |
| Label preset | `PRESET 04 / 24` 7/600 tracking 2.2, centrado en 550, baseline 27 |
| Nombre preset | 12/500, centrado en 550, baseline 44 |
| Voces | Label en (872, 27), valor mono 13 en (872, 46) |
| CPU | Label en (944, 27), valor mono 13 en (944, 46) |
| Medidor CPU | 6 barras de 5 × variable en x 1020…1065, `A500` encendidas, `N5` apagadas |
| Divisores | Líneas verticales `N5` 55 % de 26 px de alto en x 922 y 1002 |

---

## 5. Panel izquierdo (0–258)

- Fondo `N1`; divisor derecho `N5` al 50 %.
- **Cabecera**: `ORQUESTA` 9/600 tracking 1.7 en (16, 86); contador mono 8 a la
  derecha (242); hairline `N4` 70 % en y 96 de x 16 a 242.
- **Árbol**: filas de **24 px** desde y 98.
  - Familia: chevron de 8 px en x 18 (abajo si está expandida, derecha si no),
    nombre en x 32, contador a la derecha. Color `N8` expandida, `N7` colapsada.
  - Instrumento: sangría a x 42, Inter 11 `N8`.
  - **Seleccionado**: rect (8, y, 242 × 24) r4 `A900`, barra izquierda de 2 px
    `A500`, texto `N9` 500, punto `A500` de 2.2 px a la derecha.
- **Articulaciones**: cabecera en y 356 (`ARTICULACIONES` + `KEYSWITCH` a la
  derecha), hairline en 366.
  - Filas de **28 px** desde y 372.
  - Nombre a x 18, chip de keyswitch (198, y+6, 38 × 16) r3.
  - Chip en reposo: `N3` + borde `N5` 80 %, mono 8 `N7`.
  - Fila activa: rect (8, y, 242 × 28) r4 `A900`, barra `A500` 2 px, nombre `N9`
    500, chip `A700` + borde `A500` + texto `A200`.

---

## 6. Escenario (258–854, 66–430)

Todo el arte va dentro de un `clipPath` del rectángulo del escenario.

| Capa | Especificación |
| --- | --- |
| Fondo | Degradado vertical `#0B1116 → #101820 → #0D141A` |
| Glow | Radial en (556, 306) r 66 %: `A500` 15 % → `A700` 10 % → 0 |
| Cáscara | 5 semicírculos concéntricos centrados en (556, 416), radios **176 / 208 / 240 / 272 / 304**, trazo `N5` con opacidad 0.50 / 0.34 / 0.23 / 0.14 / 0.08 |
| Haces | 2 polígonos desde el borde superior que convergen en el centro, relleno `A300` 20 % → 0, `feGaussianBlur` 7 |
| Piso | Elipse (556, 416) 250 × 24, relleno `#16212B` 92 %, borde `N6` 30 % |
| Footlights | Elipse (556, 427) 232 × 12 `A500` 12 % con blur 7 |
| Foco de selección | Elipse (622, 398) 52 × 11 `A500` 18 % con blur 7 |
| Viñeta superior | Rect 596 × 110, negro 45 % → 0 |

**Marcadores de sección** (punto r 2.6 `N7` + etiqueta Inter 6.8 tracking 0.9 `N7`
a 15 px debajo):

| Sección | x, y |
| --- | --- |
| Maderas | 462, 292 |
| Metales | 556, 282 |
| Percusión | 650, 292 |
| Violines I | 426, 350 |
| Violines II | 490, 362 |
| Violas | 556, 368 |
| Celli (seleccionado) | 622, 362 |
| Contrabajos | 686, 350 |

El seleccionado usa punto `A500` r 3.4, anillo `A500` 30 % r 9 y etiqueta `A300`
600. Los demás, `N7`.

Micro-labels de esquina: `ESCENARIO` en (274, 88) y `SALA A` a la derecha (838, 88),
7–7.5 px/600 tracking 1.6–2 `N7`.

---

## 7. Macros (258–854, 430–612)

- Fondo `#0E151B`; hairline superior `N5` 35 % en y 430.5.
- Cabecera `MACROS` en (274, 452); `MIDI CC` a la derecha (838, 452).

**Knobs** — centros en x **348 / 486 / 624**, cy **522**:

| Elemento | Valor |
| --- | --- |
| Disco | r 23, relleno `#0B1116`, borde `N3` 1 px |
| Arco de fondo | r 26, 270° (de −135° a +135°), trazo `N4` 3.5 px, `linecap: round` |
| Arco de valor | mismo radio, de −135° a −135° + 270°·v, trazo `A500` 3.5 px |
| Puntero | de r 13 a r 24, `N9` 2 px, `linecap: round` |
| Etiqueta | y 480, Inter 8.5/600 tracking 1.6 `N7` |
| Valor | y 566, mono 12/500 `N9` |
| CC | y 580, mono 7 `N7` |

Valores del mockup: Dinámica 72 % (CC 1), Expresión 58 % (CC 11), Vibrato 24 % (CC 21).

Fórmula del arco, con `a = -135° + 270°·v`:
`P = (cx + r·sin a, cy − r·cos a)`; `large-arc = 1` si `270°·v > 180°`, si no `0`;
`sweep = 1` en ambos casos.

**Rueda de modulación** — x 752, y 490, 44 × 88:

- Track r6 `#0B1116` con borde `N4`.
- Relleno desde abajo, `A600 → A500` vertical, 40 px de ancho, r4.
- Manija (750, 509, 48 × 12) r4 `N9` con borde `N0` y una línea `N7` al 60 %.
- Etiqueta `MODULACIÓN` en y 480; valor mono 11 en y 594.

> La rueda **refleja Dinámica (CC 1)**: es el mismo parámetro que el knob, como en un
> teclado real. No es un cuarto macro independiente.

---

## 8. Panel derecho (854–1100)

- Fondo `N1`; divisor izquierdo `N5` 50 %.
- Cabecera `MEZCLA` en (870, 88); `3 MICS` a la derecha (1084, 88); hairline en 98.

**Columnas de mic** — x **870 / 945 / 1020**, ancho 64 (centros 902 / 977 / 1052):

| Elemento | Geometría |
| --- | --- |
| Etiqueta | y 116, Inter 8.5/600 tracking 1.5, `N8` |
| Valor | y 134, mono 10.5, `N7` |
| Track | x centro ±3, y 150–374, r3, `#0B1116` + borde `N5` 50 % |
| Relleno | desde abajo, degradado `A700 → A400` |
| Manija | 20 × 10 r3 `N9` + borde `N0` 1 px |
| Toggle | (centro −24, 389, 48 × 18) r4, `A900` + borde `A700`, texto `ON` mono 7.5 `A200` |

Niveles del mockup: Close −2.4 dB, Room −8.0 dB, Hall −14.5 dB.

**Salida** — hairline en 424, cabecera `SALIDA` / `STEREO` en 444:

| Elemento | Geometría |
| --- | --- |
| Medidor L / R | (870, 456) y (870, 467), 214 × 7, r3.5, fondo `N3`, relleno `A600 → A300` |
| Pico | Marca vertical `WARNING` 1.5 px en el 78 % / 70 % |
| Escala | y 492, mono 7 `N7`: −60 −48 −36 −24 −12 −6 0 |
| Valor master | y 528, mono 22 `N9` + `dB` mono 9 `N7` |
| Pico numérico | y 524 a la derecha, mono 7.5 `N7` |
| Slider master | (870, 544, 170 × 4) r2, relleno `A500` 78 %, manija r5 `N9` |
| Etiquetas | y 566: `MASTER` 7.5/600 y `0.0 dB` mono 8 |
| Nota | (870, 576, 214 × 30) r4 `N2` + borde `N5` 60 % |

### Nota obligatoria sobre Sonatina

**Sonatina tiene una sola perspectiva de micrófono grabada.** En este mockup el mixer
muestra `Close / Room / Hall` como *señales derivadas*, no como micrófonos reales:

- **Close** = señal seca tal como viene de la librería.
- **Room** = envío sintético a primeras reflexiones (early reflections) generado por el
  motor; no existe en la grabación.
- **Hall** = cola de convolución con un IR de sala.

La caja `PERSPECTIVA ÚNICA` del panel lo declara en la UI y no debe ocultarse. Reglas:

1. Si la librería cargada tiene **una sola** perspectiva, los faders Room/Hall se
   dibujan igual pero con un badge `SYNTH` de 6 px sobre su etiqueta y el texto de la
   nota permanece visible.
2. Si la librería trae **mics reales** (p. ej. VSCO 2 CE con secciones separadas), el
   panel cambia los nombres por los reales y oculta la nota.
3. Nunca se muestran más de tres columnas de mic a la vez; el resto va en un desplegable.

---

## 9. Tira de keyswitches (612–668)

- Fondo `N1`, hairline superior `#2D3D49`.
- Etiqueta `KEYSWITCHES` en (20, 636) 8/600 tracking 2 `N7`; rango `C0 — G0` mono 7
  en (20, 650).
- **8 pastillas** de **96 × 38** r4, desde x **132** con paso **104**, y 621.
  - Reposo: `N2` + borde `N5` 85 %.
  - Key label: x+10, y 635, mono 8 `N7`.
  - Nombre: x+10, y 650, Inter 10 `N8`.
  - **Activa**: `A900` + borde `A500` + velo `A500` 6 %, key `A300`, nombre `A200`
    500, punto `A500` r 2.2 en x+80.
- **Canal MIDI**: caja (968, 621, 116 × 38) r4 `N2` + borde `N5`.
  - `CANAL MIDI` 7/600 tracking 1.3 `N7` en (980, 635).
  - `01 · OMNI` mono 10 `N8` en (980, 650).
  - Chevron `N7` en x 1066.

Las keyswitches se derivan de la articulación, no al revés: al cambiar de articulación
en el árbol, la pastilla correspondiente se activa y la nota MIDI se muestra en el
footer durante 1.5 s.

---

## 10. Footer (668–700)

- Fondo `N0`, hairline superior `N4` 70 %.
- Punto `SUCCESS` r 3 en (20, 684) + `MOTOR LISTO` 7.5/600 tracking 1.2 `N7`.
- Metadatos mono 8 `N7` separados por puntos `N5`: `48 kHz`, `128 samples`, `5.3 ms`.
- Derecha: `SFIZZ · SONATINA` mono 8 `N7`.

---

## 11. Estados (obligatorio en egui)

Todos los controles usan los mismos seis estados. Transición **120 ms**.

| Estado | Fondo | Borde | Texto / icono |
| --- | --- | --- | --- |
| Reposo | `N3` | `N5` | `N8` |
| Hover | `N4` | `N6` | `N9` |
| Activo (pressed) | `A700` | `A500` | `A200` |
| Foco (teclado) | igual al estado | anillo 2 px `A400`, 1 px de separación | igual |
| Seleccionado | `A900` | barra 2 px `A500` | `N9` / `A300` |
| Deshabilitado | `N2` | `N4` 50 % | `N7` 50 % |

Específicos de este plugin:

- **Fila de instrumento**: hover `N4` 45 %; seleccionada `A900` + barra `A500`.
- **Articulación**: hover `N4` 40 %; activa `A900` + barra `A500` + chip `A700`.
- **Pastilla de keyswitch**: hover `N3` → `N4`, borde `N6`; activa `A900` + `A500`.
- **Fader de mic**: hover sube la manija a `N9` con halo `A400` 25 %; arrastre con
  el valor en un chip `N2` sobre el fader.
- **Knob**: hover aclara el arco de fondo a `N5`; doble clic restablece al valor por
  defecto (Dinámica 100 %, Expresión 100 %, Vibrato 0 %).
- **Rueda**: hover `A400` en la manija; rueda del mouse = ±1 CC, Shift = ±8.
- **Ningún estado se comunica solo por color**: la selección siempre lleva barra
  lateral + texto más claro, y las pastillas activas llevan además el punto `A500`.

---

## 12. Notas para la implementación en egui

1. **Ventana**: `ViewportBuilder::with_inner_size([1100.0, 700.0])`,
   `with_resizable(true)`, mínimo 1000 × 640. Todo el layout en px lógicos.
2. **Fuentes**: registrar `Cinzel` como familia propia. Usar
   `theme::font_ui`, `font_ui_medium`, `font_ui_semibold`, `font_data` y
   `font_timecode`; agregar `font_display(size)` para Cinzel.
3. **Escenario**: no dibujar los arcos con `Painter` en cada frame. Renderizar
   `design/mockup.svg` (o solo el grupo `#stage`) a un PNG de 1192 × 728 (2×) y
   cargarlo como `TextureHandle`; encima se pintan los marcadores y el foco, que sí
   cambian. Alternativa sin textura: `egui::Mesh` con degradados.
4. **Knobs y rueda**: widget propio en `ui_kit` con `Shape::Path` para los arcos
   (usar `PathShape::arc` o aproximar con 48 segmentos). El puntero es una
   `Shape::line_segment` con `Stroke::new(2.0, N9)`.
5. **Faders**: `Slider` vertical custom de 6 px de track + manija de 20 × 10. El
   relleno es un rect redondeado recortado por la posición.
6. **Medidores**: pintar el fondo `N3` y el relleno con un `Mesh` de 3 stops
   (`A600`, `A500`, `A300`). La marca de pico es una línea `WARNING` de 1.5 px que
   decae a 20 px/s.
7. **Árbol**: `CollapsingHeader` propio, filas de 24 px, sin animación de altura
   (instantáneo) para que la lista no salte al cambiar de instrumento.
8. **Tooltips**: fondo `N2`, borde `N5`, radio 8, sombra `0 12 32 rgba(0,0,0,0.45)`,
   texto 11.5 `N8`, atajo en mono `N7`.
9. **Accesibilidad**: foco por teclado visible en todos los controles; `Tab` recorre
   árbol → articulaciones → macros → rueda → mics → master → keyswitches → canal.
10. **Escalado**: el mockup es 1×. Para HiDPI usar `pixels_per_point` y texturas 2×;
    no reflow de texto por debajo de 1000 px.

---

## 13. Archivos

| Archivo | Descripción |
| --- | --- |
| `design/mockup.svg` | Fuente vectorial 1100 × 700, grupos `#header`, `#left-panel`, `#stage`, `#macros`, `#right-panel`, `#keyswitch-strip`, `#footer` |
| `design/mockup.png` | Export 1× 1100 × 700 RGBA |
| `design/editor-real.png` | Captura real del editor (binario `standalone`) a 1100 × 700, con Sonatina instalada |
| `design/README.md` | Este documento |

`editor-real.png` es la implementación real del editor abierta con el binario
`standalone` (sin DAW) contra la librería Sonatina local, no un mockup. Se capturó
solo la ventana y se recortó al área cliente para compararla 1:1 con `mockup.png`.

Regenerar el PNG:

```sh
cd plugins/klyntone-orchestra/design
inkscape mockup.svg --export-type=png --export-filename=mockup.png -w 1100 -h 700
```

El SVG usa las familias `Cinzel`, `Inter` y `JetBrains Mono` instaladas en el sistema.
Si no están, Inkscape cae a `serif` / `sans-serif` / `monospace` y las métricas cambian.
