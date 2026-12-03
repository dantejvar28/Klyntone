# Klyntone NOCTYRA — mockup y especificación visual

Mockup de alta fidelidad del VSTi **NOCTYRA**, un sintetizador polifónico de 8 voces
inspirado en el carácter del Yamaha CS-80 (pads de sierras, aftertouch expresivo,
ribbon). Solo diseño: no hay DSP ni código en esta carpeta.

Tres variantes comparten **exactamente** el mismo layout, los mismos controles y las
mismas coordenadas:

| Variante | SVG | PNG | Estado |
| --- | --- | --- | --- |
| Vintage (aprobada) | `mockup.svg` · `mockup-vintage.svg` | `mockup.png` · `mockup-vintage.png` | base aprobada |
| Cyberpunk HUD | `mockup-cyberpunk.svg` | `mockup-cyberpunk.png` | iteración 2 |
| Synthwave / outrun | `mockup-neon.svg` | `mockup-neon.png` | iteración 3 |

El cuerpo de este documento (§1–§13) describe la variante **vintage**. La **cyberpunk**
se especifica en §14 y la **synthwave** en §16. Ambas reutilizan todas las coordenadas
de §1.

**Originalidad.** El layout sigue el flujo de señal clásico de un analógico de dos
osciladores (VCO A/B → mixer → HPF/LPF → VCA) porque es el idioma del CS-80, pero el
arte es propio: horizonte de neón, skyline abstracto, lluvia y haces de luz dibujados
con vectores. No hay fotografía, ni logos, ni UI, ni artwork de Yamaha, Arturia ni
*Blade Runner*. El nombre del plan era «Aurora»; este mockup usa **NOCTYRA** por pedido
del brief.

La familia visual es la misma que Klyntone Orchestra: misma paleta, mismas hairlines,
mismo header con marca a la izquierda y preset al centro, misma tipografía y misma
retícula de 4 px.

---

## 1. Lienzo y zonas

| Zona | x | y | Ancho | Alto |
| --- | --- | --- | --- | --- |
| Ventana | 0 | 0 | 1100 | 700 |
| Header | 0 | 0 | 1100 | 72 |
| Cuerpo | 0 | 72 | 1100 | 476 |
| Panel izquierdo (VCO + mixer) | 0 | 72 | 336 | 476 |
| Centro (filtros + envelopes + horizonte) | 336 | 72 | 484 | 476 |
| Panel derecho (FX + master) | 820 | 72 | 280 | 476 |
| Ribbon | 0 | 548 | 1100 | 36 |
| Aftertouch por voz | 0 | 584 | 1100 | 26 |
| Teclado + wheels | 0 | 610 | 1100 | 90 |

Retícula de **4 px**. Ventana mínima recomendada **1000 × 640**; por debajo de 1000 px se
oculta el skyline y el panel derecho baja a 240 px.

### Tarjetas

| Tarjeta | x | y | w × h |
| --- | --- | --- | --- |
| VCO A | 16 | 84 | 304 × 160 |
| VCO B | 16 | 252 | 304 × 160 |
| Mixer | 16 | 420 | 304 × 120 |
| HPF | 344 | 80 | 224 × 178 |
| LPF | 588 | 80 | 224 × 178 |
| Filter Env | 344 | 312 | 224 × 228 |
| VCA Env | 588 | 312 | 224 × 228 |
| Chorus / Tremolo | 836 | 80 | 248 × 142 |
| Brilliance | 836 | 230 | 248 × 70 |
| Master | 836 | 308 | 248 × 232 |

Radio de tarjeta **6 px**. Fondo `N2` con un *sheen* `N4` al 60 % que se desvanece en
el primer 13 % de la altura, y borde `N5` al 55 %. Las cuatro tarjetas del centro van al
93 % de opacidad para que el horizonte sangre por detrás.

---

## 2. Color

Solo tokens de `theme::palette`. Única derivación documentada: `IVORY`. La variante
cyberpunk añade tokens propios (fondo casi negro, magenta, glow, scanline); están en
§14.2.

| Token | Hex | Uso |
| --- | --- | --- |
| `N0` | `#10161C` | Fondo de ventana, ribbon/teclado, pozos de scope |
| `N1` | `#161F27` | Header, paneles laterales, tira de ribbon |
| `N2` | `#1D2934` | Tarjetas, teclas negras base, pastillas |
| `N3` | `#253341` | Controles en reposo, track de sliders |
| `N4` | `#2E4052` | Sheen, grid de displays, hover |
| `N5` | `#374D62` | Bordes, divisores |
| `N6` | `#46627C` | Solo hairlines y tornillos (nunca texto) |
| `N7` | `#7A9AB8` | Etiquetas, unidades, texto secundario |
| `N8` | `#D1DCE6` | Valores y nombres |
| `N9` | `#EEF2F6` | Texto principal |
| `A300` | `#90CBDF` | Curvas, waveforms, acento de selección |
| `A400` | `#69B9D3` | Hover del acento / anillo de foco |
| `A500` | `#4CAACA` | Relleno de controles activos, LEDs de voz, ribbon |
| `A600` | `#398FAC` | Base de medidores |
| `A700` | `#2E677A` | Borde de chips activos |
| `A900` | `#1B3037` | Fondo de botón/waveform activo |
| `WARNING` | `#DC9E4C` | Aftertouch, velocity, picos de medidor, luces del skyline |
| `MIST` | `#F3F8FB` | Núcleo del ribbon, marcas de pico |
| **`IVORY`** | **`#F0EBE1`** | Etiquetas grabadas y títulos de sección |

`IVORY` = 85 % `MIST` + 15 % `WARNING`. Se define para lograr el aire «crema» de consola
vintage sin salir de la familia cromática. Si se prefiere rigor absoluto, reemplazar por
`MIST` (el resultado pierde calidez).

### Contraste medido (WCAG 2.1)

| Par | Ratio | Nivel |
| --- | --- | --- |
| `IVORY` sobre `N2` (títulos) | 12.5:1 | AAA |
| `N9` sobre `N2` (valores) | 13.2:1 | AAA |
| `N7` sobre `N2` (etiquetas) | 5.0:1 | AA |
| `N7` sobre `N1` (header) | 5.7:1 | AA |
| `A300` sobre `N2` | 8.3:1 | AAA |
| `WARNING` sobre `N2` (aftertouch) | 6.4:1 | AA |
| `N0` sobre `IVORY` (teclas) | 15.3:1 | AAA |
| `N5` sobre `IVORY` (octavas del teclado) | 7.4:1 | AAA |

`N6` da 2.6:1 sobre `N1`: **no se usa como texto ni como icono**. El sheen `N4` es
decorativo y nunca cae debajo de una etiqueta.

---

## 3. Tipografía

| Rol | Fuente | Tamaño / peso | Dónde |
| --- | --- | --- | --- |
| Wordmark | **Cinzel** | 20 px / 400, tracking +3.6 px | `NOCTYRA` |
| Marca superior | Inter | 8 px / 600, tracking +4 px | `KLYNTONE` |
| Título de preset | Inter | 14 px / 500 | `Blade Pad` |
| Título de tarjeta | Inter | 9.5 px / 600, tracking +1.6 px, mayúsculas | `HPF`, `FILTER ENV`, `MASTER` |
| Título de VCO | Inter | 10 px / 600, tracking +1.8 px | `VCO A` |
| Etiqueta de parámetro | Inter | 7 px / 600, tracking +1.3 px | `CUTOFF`, `RATE`, `DEPTH` |
| Etiqueta de grupo | Inter | 7 px / 600, tracking +1.4 px, `A300` | `CHORUS`, `TREMOLO` |
| Etiqueta de mixer | Inter | 7.5 px / 600, tracking +0.9 px | `VCO A`, `SUB -1` |
| Metadato | Inter | 6.5 px / 600, tracking +1.2 px | `12 dB / OCT`, `STEREO OUT` |
| Nombre de waveform | Inter | 7 px / 600, tracking +0.8 px | `SAW`, `PULS` |
| Valor numérico | JetBrains Mono | 8–9 px / 400 | `48 Hz`, `42 %` |
| Valor destacado | JetBrains Mono | 16 px / 500 | `-4.5` |
| Chips | JetBrains Mono | 10 px | `I` / `II` |
| Teclas / escala | JetBrains Mono | 6 px | `C3`, `0 … -60` |

Cinzel se usa **solo** para `NOCTYRA`. Inter y JetBrains Mono ya están embebidas en
`assets/fonts/`; falta `Cinzel-Regular.ttf` (OFL) registrada como familia `Cinzel`.

Los valores que cambian en tiempo real (dB, CPU, aftertouch, ribbon) van en mono con
cifras tabulares.

---

## 4. Header (0–72)

| Elemento | Especificación |
| --- | --- |
| Fondo | Degradado `#18222B → #141C24`, hairline inferior `#2D3D49` |
| Marca | Arco 26 × 28 en (20, 18) + estrella ámbar r 1.8 en (33, 23.5) |
| `KLYNTONE` | (54, 34), Inter 8/600 tracking 4, `N7` |
| `NOCTYRA` | (54, 57), Cinzel 20 tracking 3.6, `N9` |
| Preset | Caja (296, 14, 394 × 44) r5, `N0` 70 %, borde `N5`; chevrons en x 310 y x 668 |
| Label preset | `PRESET 03 / 32` (330, 29) 7/600 tracking 2.2 `N7` |
| Nombre preset | (330, 49) 14/500 `N9` |
| Chip categoría | (586, 27, 58 × 19) píldora `A800` + borde `A700`, texto `PAD` `A300` |
| Voces | `VOICES` (718, 29); 8 LEDs r 3.2 en y 46, paso 14, desde x 722 |
| CPU | `CPU` (852, 29); `9%` mono 12 (852, 50); 4 barras de 3 × 4–10 |
| AT / MPE | Píldora (904, 25, 82 × 22) `A900` + `A700`, punto ámbar, `AT · MPE` |
| LAYER | Label a 6.5 px centrado en 1042; switch (1002, 30, 80 × 24) con celdas `I` (activa) y `II` |

Estado de LEDs de voz: `A500` = voz sonando, `WARNING` = voz con aftertouch por encima
del 60 %, `N5` = voz libre. Las 8 voces son fijas; nunca se dibujan más de 8.

**Layer I / II.** El switch del header elige la capa activa (el plan v1 incluye
dual/split). El mockup solo muestra el selector; balance, transpose y rango de teclado
de cada capa van en un popover que se abre al hacer clic en `LAYER` o en la celda `II`,
con el mismo lenguaje de tarjetas. La celda activa se marca con `A900` + borde `A500`
+ texto `A300`; nunca solo por color.

**Categorías de preset.** El chip del navegador cicla Pad · Brass · Strings · Keys ·
Lead · FX. El mockup muestra `PAD`. Cambiar de categoría filtra la lista del preset
browser; el nombre y el número (`03 / 32`) se actualizan juntos.

---

## 5. Panel izquierdo (0–336)

### 5.1 VCO A / VCO B

Cada tarjeta repite la misma anatomía (VCO B desplaza +168 px en y):

| Elemento | Geometría |
| --- | --- |
| Título | (32, 106) |
| LED + `ON` | círculo r 2.4 en (284, 102), texto (292, 105) 6.5 px |
| Scope | (204, 90, 70 × 22) r3, `#0B1116`, trazo `A300` 1.2 + glow `A500` 25 % |
| Waveforms | 4 botones de 62 × 24 en x 32 / 102 / 172 / 242, y 124 |
| Glifo | 18 px de ancho (x+12 … x+30), trazo 1.2 |
| Texto | x+35, 7/600 |
| Labels | y 170, centrados en 88 / 168 / 248 |
| Knobs | cy 198, r 20 (arco a r 20, disco r 16) |
| Valores | y 234, mono 9 |

Botón de waveform: reposo `N3` + borde `N5`, glifo `N7`, texto `N8`.
Activo: `A900` + borde `A500`, glifo `A300`, texto `A200`.

Knob: arco de fondo 270° `N4` 3 px con `linecap: round`; arco de valor `A500` 3 px;
disco `#0B1116` borde `N3`; puntero `N9` 2 px de r 10 a r 18. Los parámetros bipolares
(TUNE, FINE) llevan una marca de detente de 2 px en las 12 en punto, fuera del arco.

### 5.2 Mixer

| Elemento | Geometría |
| --- | --- |
| Título | `MIXER` (32, 441); `RING A×B` a la derecha (304, 441) |
| Filas | baseline 461 / 479 / 497 / 515 / 533, paso 18 |
| Etiqueta | x 32, 7.5/600 |
| Track | x 92 → 238, 4 px de alto, r2 `N3` |
| Relleno | `A500` hasta el valor |
| Handle | círculo r 4.5 `N9` con borde `N0` 1 px |
| Valor | x 304, mono 8, alineado a la derecha |

Niveles del mockup: `VCO A 92`, `VCO B 78`, `SUB -1 34`, `NOISE 12`, `RING 0`.
La fila `RING` a 0 se dibuja atenuada (etiqueta `N6`, valor `N6`) sin desaparecer.
`SUB -1` es un botón que alterna −1 / −2 octavas; `NOISE` alterna blanco/rosa con clic
derecho (documentado en tooltip, no dibujado en el mockup).

---

## 6. Centro (336–820)

### 6.1 Horizonte de neón (258–312)

Es el «fondo» del centro y solo se ve en la franja entre la fila de filtros y la de
envelopes, más un sangrado bajo las tarjetas.

| Capa | Especificación |
| --- | --- |
| Glow principal | Elipse (578, 306) 262 × 46, `A500` 30 % → 0, blur 12 |
| Glow cálido | Elipse (712, 308) 120 × 26, `WARNING` 14 %, blur 12 |
| Skyline | 22 rectángulos `#05090C` con borde superior `A300` 22 %, alturas 12–44 |
| Luces de aviso | 4 puntos `WARNING` r 1.4 con mástil de 10 px |
| Ventanas | 18 rectángulos de 2 × 2, `WARNING` 70 % y `A300` 55 % |
| Línea de horizonte | `A300` 85 % 1 px en y 304 + halo `A500` 55 % de 5 px con blur 6 |
| Lluvia | 22 líneas `A300` de 14–18 px, opacidad 5–12 %, inclinación ≈ 14° |

Todo el bloque está recortado al rectángulo del centro (336, 72, 484 × 476).

### 6.2 HPF / LPF

| Elemento | Geometría |
| --- | --- |
| Título | (360, 102) / (604, 102) |
| Subtítulo | `12 dB / OCT` a la derecha (552 / 796, 102) |
| Display | (360, 110, 192 × 66) r3 `#0B1116` + grid `N4` 50 % |
| Curva | `A300` 1.4 px + halo `A500` 35 % 2.6 px con blur 2 |
| Relleno | `A500` 22 % → 0 debajo de la curva |
| Labels | y 192, centrados en 412 / 500 y 656 / 744 |
| Knobs | cy 216, r 17 (disco r 13) |
| Valores | y 248 |

Curvas: HPF arranca en el piso y sube con una S suave hasta la meseta; LPF sale plano,
hace un pico de resonancia y cae. Ambas usan el mismo display para que se comparen de
un vistazo.

### 6.3 Envelopes

| Elemento | Filter Env | VCA Env |
| --- | --- | --- |
| Título | (360, 332) `FILTER ENV` | (604, 332) `VCA ENV` |
| Subtítulo | `IL / AL` | `AMP` |
| Grafo | (360, 340, 192 × 80) | (604, 340, 192 × 100) |
| Filas | 6: IL, AL, A, D, S, R, tracks desde y 429, paso 18 | 5: A, D, S, R, VEL, tracks desde y 451, paso 18 |
| Track | x 394 → 518 / x 638 → 762 | ídem |
| Valor | x 552 / 796, mono 7.5 |

El grafo dibuja la polilínea ADSR con puntos `A500` r 2.2 en cada quiebre. En el filtro,
la vertical del ataque lleva una guía `A700` punteada. `VEL` usa `WARNING` como color de
relleno: es la única fila cálida del centro y señala que la velocidad es una fuente de
expresión, no un nivel más.

---

## 7. Panel derecho (820–1100)

### 7.1 Chorus / Tremolo

- Título (852, 100); grupos `CHORUS` (852, 121) y `TREMOLO` (970, 121) con punto `A500`.
- 4 knobs r 17 en cy 172, x 878 / 934 / 996 / 1052.
- Labels de parámetro y 145; valores y 205.

### 7.2 Brilliance

- Título (852, 252); valor `6.2` a la derecha (1068, 252).
- Slider (852, 270, 216 × 4), relleno `A500`, handle r 5 `N9`.
- `DARK` / `BRIGHT` en y 290 con dos marcas de 4 px.

`Brilliance` es el tilt de agudos. Si en la v1 se suma `Presence` (el plan la menciona),
va como segunda fila de slider dentro de esta misma tarjeta; la tarjeta crece a 96 px y
la de Master baja 26 px. No está dibujado en el mockup para no mostrar un control sin
DSP confirmado.

### 7.3 Master

| Elemento | Geometría |
| --- | --- |
| Título | `MASTER` (852, 328); `STEREO OUT` a la derecha |
| Label `GAIN` | y 372, centrado en 900 |
| Knob | cy 412, r 34 (disco r 29), trazo 4 px |
| Valor | y 472, mono 16; `dB` y 486 |
| Medidores | 2 barras de 10 × 130 en x 995 y 1019, y 356 |
| Escala | ticks en x 1034 y labels en 1043: 0, −6, −12, −30, −60 |
| Pico | línea `MIST` 1 px sobre cada barra |
| `PEAK HOLD` | (1020, 500) + valor (1020, 512) |
| Pie | `POLY 8` (950, 522) y `2x OVS` (950, 532) |

El relleno del medidor es un degradado vertical `A700 → A500 → A300 → WARNING`; el
ámbar solo aparece en el 10 % superior, así el pico cálido coincide con el clip.

---

## 8. Ribbon (548–584)

| Elemento | Geometría |
| --- | --- |
| Etiqueta | `RIBBON` (20, 566) 8/600 tracking 2 `IVORY`; `PITCH + GLIDE` (20, 577) 6.5 |
| Track | (140, 561, 944 × 8) r4 `#0B1116` borde `N5` |
| Ticks | cada 68 px, `N5` 45 %, de y 557 a 573 |
| Estela | rect 140 → handle, degradado `A500` 0 % → `MIST` 95 % |
| Handle | (714, 551, 12 × 28) r3 `MIST` + halo `A500` 22 % |
| Readout | `+2.0 st` mono 7 `A300` en (738, 557) |

La estela debe ser **un degradado continuo**, no un rastro de partículas: crece con la
velocidad de arrastre y se apaga en 300 ms al soltar.

> **Ribbon y aftertouch son el feel CS-80.** En el instrumento original el ribbon es una
> banda de pitch continua bajo la mano izquierda y el aftertouch polifónico es el gesto
> expresivo principal (abre filtro, sube VCA y añade vibrato por nota). La UI debe
> tratarlos como controles de primera clase, no como extras: el ribbon ocupa todo el
> ancho y el aftertouch tiene su propia tira de 8 segmentos, uno por voz.

---

## 9. Aftertouch por voz (584–610)

- Etiqueta `AFTERTOUCH / VOZ` (20, 601) 7/600 tracking 1.6 `IVORY`.
- 8 barras de **14 × 14** r2 en x 156 + i·22, y 590; fondo `N3`, relleno `WARNING`
  desde abajo con degradado `WARNING` 55 % → 100 %.
- Routing: `AT → CUTOFF 38 · VCA 22 · VIB 12` mono 7 `N7` en (360, 601).
- Voz activa: `VOICE 3 · 0.92` mono 7.5 `WARNING` alineado a la derecha (1084, 601).

Cada barra es una voz fija (1–8) en orden de asignación, no ordenada por presión: así el
usuario ve qué voz responde y no un ranking que salta. El valor 0.92 es la presión
normalizada de la voz con más aftertouch.

---

## 10. Teclado (610–700)

| Elemento | Geometría |
| --- | --- |
| Wheels | pitch (24, 616, 44 × 66) y mod (84, 616, 44 × 66), r6, `#0B1116` borde `N5` |
| Handle wheel | 44 × 12 r4 `N8` con borde `N0` y línea central `N7` |
| Labels | `PITCH` / `MOD` en y 694, 6/600 tracking 1.2 |
| Teclas | 14 blancas de 67.43 px desde x 148, y 612 → 700 |
| Negras | 38 × 54, centradas en los bordes C-D, D-E, F-G, G-A, A-B de cada octava |
| Teclas blancas | degradado `#F4EFE3 → #E6E0D1 → #D8D2C2`, separador `#0B1116` 1 px |
| Teclas negras | degradado `#28323D → #0E141A`, borde `#05090C` |
| Tecla activa | relleno `#CFE9F1` + barra superior `A500` de 4 px |
| Octavas | `C3` / `C4` mono 6 `N5` en (160 / 632, 694) |

Rango mostrado: **C3–B4** (2 octavas). En el mockup suenan C3, G3 y D4. La tecla activa
nunca cambia de forma, solo de color + barra: el estado se lee sin depender del matiz.

---

## 11. Estados

Transición **120 ms** en todos los controles.

| Estado | Fondo | Borde | Texto / glifo |
| --- | --- | --- | --- |
| Reposo | `N3` | `N5` | `N8` |
| Hover | `N4` | `N6` | `N9` |
| Activo (pressed) | `A700` | `A500` | `A200` |
| Foco teclado | igual al estado | anillo 2 px `A400` + 1 px de separación | igual |
| Seleccionado / on | `A900` | `A500` | `A300` |
| Deshabilitado | `N2` | `N4` 50 % | `N7` 50 % |

Específicos:

- **Botón de waveform**: hover sube el fondo a `N4` y el glifo a `N9`; activo `A900` +
  `A500`; foco anillo `A400`.
- **Knob**: hover aclara el arco de fondo a `N5`; arrastre vertical 1 px = 0.5 %; doble
  clic restablece el default; Shift = ajuste fino.
- **Slider**: hover engrandece el handle a r 5.5 y lo tiñe `N9` con halo `A400` 25 %.
- **Ribbon**: hover muestra el readout; arrastre mueve el handle con la estela; doble
  clic vuelve al centro (0 st).
- **Teclas**: hover `#EAF2F4`; activa `#CFE9F1` + barra `A500`.
- **Ningún estado solo por color**: la selección añade barra superior o lateral, y las
  voces con aftertouch llevan además el valor numérico.

---

## 12. Notas para egui

1. **Ventana**: `with_inner_size([1100.0, 700.0])`, mínimo 1000 × 640, todo en px lógicos.
2. **Fuentes**: registrar `Cinzel` (`font_display`) junto a las familias existentes.
3. **Horizonte**: renderizar el skyline + lluvia a una textura 2× (968 × 952) y
   dibujarla con `TextureHandle`; encima van las tarjetas. Evita repintar 60 líneas por
   frame y permite animar la lluvia desplazando la textura.
4. **Knobs**: `Shape::Path` con 48 segmentos para el arco de 270°. El arco de valor se
   puede resolver con `PathShape` recortado por ángulo; el puntero es un `line_segment`
   de 2 px.
5. **Curvas de filtro**: polilínea precalculada cada vez que cambia cutoff/res (no cada
   frame). El halo se logra con un segundo trazo más ancho y baja opacidad, sin blur real.
6. **Sliders**: track de 4 px + handle circular; el relleno es un rect redondeado
   recortado por la posición.
7. **Medidores**: `Mesh` de 4 stops; la marca de pico decae 20 px/s y se resetea al
   hacer clic.
8. **Ribbon**: área de arrastre de 944 × 28 con `Sense::drag()`; mapear x → −12…+12 st;
   la estela es un `Mesh` con degradado desde el origen del gesto.
9. **Aftertouch**: leer poly AT / MPE; con fallback a channel AT, las 8 barras muestran
   el mismo valor. Suavizar con one-pole de 15 ms para evitar zipper.
10. **Teclado**: dibujar 14 blancas + 10 negras por frame es barato; no usar texturas.
    El hit-test de las negras va primero.
11. **Accesibilidad**: `Tab` recorre VCO A → VCO B → Mixer → HPF → LPF → Filter Env →
    VCA Env → FX → Master → Ribbon → Teclado. Foco visible en todos.

12. **Dual / split**: el estado del switch `LAYER I/II` debe ser por preset, no global.
    Al cambiar de capa, los knobs, el mixer y los envelopes muestran los valores de esa
    capa; el ribbon, el master y los medidores son globales. Los 8 LEDs de voz suman
    ambas capas (son 8 voces físicas, no 8 por capa).

---

## 13. Textos acortados en el mockup

Por ancho disponible se abreviaron estas etiquetas; conviene mantener la abreviatura en
la UI y dejar el nombre completo en el tooltip:

| Mockup | Nombre completo |
| --- | --- |
| `SUB -1` | Sub-oscilador, −1 octava |
| `RING A×B` | Ring modulator (VCO A × VCO B) |
| `VEL` | Velocity |
| `2x OVS` | Oversampling 2× |
| `AT → CUTOFF 38 · VCA 22 · VIB 12` | Aftertouch → cutoff 38 %, VCA 22 %, vibrato 12 % |
| `IL / AL` | Initial level / attack level |
| `12 dB / OCT` | Pendiente de 12 dB por octava |

---

## 14. Variante cyberpunk

Archivos: `design/mockup-cyberpunk.svg` y `design/mockup-cyberpunk.png`.

### 14.1 Intención

Mismo instrumento, misma disposición, misma lógica de señal; cambia la **piel**. El
objetivo es un HUD de consola nocturna: negro casi puro, cian de neón, magenta como
secundario, esquinas cortadas a 45°, marcos técnicos y scanlines apenas visibles. La
legibilidad manda: el glow nunca toca el texto y ninguna etiqueta baja de 4.5:1.

Lo que **no** cambia: §1 (zonas y tarjetas), §5–§10 (posición de cada control), §11
(comportamiento) y §12 (notas de egui). Solo se re-estilizan formas, color y tipografía.

### 14.2 Tokens extra

| Token | Hex | Uso |
| --- | --- | --- |
| `CY_BG` | `#05070C` | Fondo de ventana, ribbon, teclado |
| `CY_PANEL` | `#0A1018` | Paneles laterales y tarjetas |
| `CY_WELL` | `#030509` | Displays, pozos de knob, caja de preset |
| `CY_LINE` | `#153744` | Borde base de tarjeta y control |
| `CY_LINE2` | `#1F5666` | Borde fuerte, track de knob, divisores |
| `CY_TEXT` | `#E8F7FA` | Texto principal |
| `CY_MUTED` | `#7FA3B8` | Etiquetas, unidades, texto secundario |
| `CY_DIM` | `#4E7484` | Solo ticks y estados deshabilitados (3.8:1, nunca texto normal) |
| `CY_NEON` | `#22D3EE` | Acento primario: bordes, arcos, curvas, LEDs |
| `CY_NEON_D` | `#0E7490` | Relleno profundo y glow de fondo |
| `CY_NEON_L` | `#67E8F9` | Núcleo de curvas y glifos activos |
| `CY_MAG` | `#C04CF0` | Acento secundario: VCA, tremolo, ring, layer II, categoría |
| `CY_MAG_D` | `#7A2E9E` | Borde/relleno magenta |
| `CY_MAG_L` | `#E3B4F7` | Núcleo de la curva VCA y puntos |
| `CY_WARN` | `#DC9E4C` | Aftertouch, velocity, picos de medidor, balizas |

El ámbar queda reservado a **señal de advertencia o expresión**: barras de aftertouch,
fila `VEL`, zona alta de los medidores, luces de aviso del skyline y el punto de
`AT·MPE`. No se usa como decoración.

### 14.3 Qué cambió respecto de la vintage

| Zona | Vintage | Cyberpunk |
| --- | --- | --- |
| Fondo | `#10161C` / `#161F27` | `#05070C` / `#0A1018` |
| Tarjetas | radio 6, borde `N5` | chaflán 4 px en TL+BR, borde `CY_LINE` + marco interior al 8 % |
| Acento | cian `#4CAACA` | `#22D3EE` + magenta `#C04CF0` |
| Títulos | Inter 9.5–10 | **Cinzel** 9–12, mayúsculas, tracking 1.3–1.8 |
| Etiquetas | Inter 7 | **JetBrains Mono** 5.4–6.4, mayúsculas, tracking 0.9–1.3 |
| Knobs | disco `N2`, arco `A500` | pozo `CY_WELL`, arco `CY_NEON` con halo, detente magenta en TUNE/FINE |
| Sliders | handle circular `N9` | handle rectangular 2.4 × 10 `CY_TEXT` + halo de 6 × 12 |
| Envelopes | ambos cian | filtro cian, **VCA magenta** (código de color de la ruta de amplitud) |
| Teclado | teclas marfil | teclas slate `#3D5468 → #121C26`, negras casi puras, tips cian |
| Ribbon | cian → `MIST` | cian → `MIST` → magenta en la manija |
| Scanlines | no | patrón 4 × 3 al 3.5 % sobre todo el lienzo |
| HUD | no | `SYS // NOCTYRA`, coordenadas, `ENV.01`, `AXIS-X`, esquinas de pantalla |

### 14.4 Chaflán y marcos

- **Tarjetas**: corte de 4 px en la esquina superior izquierda y en la inferior derecha,
  a 45°. El resto de las esquinas queda a 0.
- **Botones de waveform**: 2 px. **Caja de preset**: 4 px. **Tags** (`PAD`, `AT·MPE`):
  6 px.
- **Marco interior**: el mismo path encogido 3 px, trazo 1 px del acento al 8 %.
- **Acento superior**: segmento de 2 px de alto × 30 px de ancho a 10 px del borde, más
  un segmento de 16 px al 35 % en el extremo opuesto. Es la firma HUD de cada tarjeta.
- **Esquinas de pantalla**: cuatro brackets en L de 16 px, `CY_NEON` al 35 %, en las
  cuatro esquinas del lienzo.

Helper de path (idéntico al del SVG):

```
cham(x, y, w, h, c):
  M x+c,y  H x+w  V y+h-c  L x+w-c,y+h  H x  V y+c  Z
```

### 14.5 Tipografía

| Rol | Fuente | Tamaño / tracking |
| --- | --- | --- |
| Wordmark | Cinzel | 21 px / +3.4, `CY_TEXT` con halo cian |
| Marca | JetBrains Mono | 7 px / +3.4, `CY_MUTED` |
| Título de VCO | Cinzel | 12 px / +1.8 |
| Título de tarjeta | Cinzel | 9–11 px / +1.3–1.6 |
| Etiqueta HUD | JetBrains Mono | 5.4–6.4 px / +0.9–1.3, mayúsculas |
| Dato | JetBrains Mono | 7.2–9 px / +0.2–0.3 |
| Valor grande | JetBrains Mono | 15 px | `-4.5` |
| Nombre de preset | JetBrains Mono | 13 px / +1.6, mayúsculas |

Todas las etiquetas nuevas van en mayúsculas; los nombres de preset también
(`BLADE PAD`). Los títulos en Cinzel mantienen el aire de marca de Klyntone y evitan que
la pantalla se lea como un terminal genérico.

### 14.6 Glow

Regla: **dos capas, nunca blur sobre texto**.

- Arco de knob: copia del arco con `stroke-width` 3.8 y opacidad 0.26 + `feGaussianBlur`
  de 2 px; encima el arco nítido de 2.4 px.
- Curva de filtro / envelope: copia de 3.0 px al 26–28 % con blur 2 px + línea nítida de
  1.3 px.
- Borde activo de waveform: halo de 3 px al 25 % con blur 2 px detrás del borde de 1 px.
- Wordmark: halo de 6 px al 55 % detrás del texto nítido (único texto con glow).
- No hay sombras paralelas en paneles; la profundidad viene del tono.

Si el glow se ve sucio a 1×, bajar la opacidad antes que el radio: el radio grande es lo
que emborrona.

### 14.7 Scanlines

```
pattern 4 × 3 px, rect 4 × 1 px, fill #8FF0FF, opacity 0.035
```

Se dibuja una sola vez sobre todo el lienzo, al final del árbol, con
`pointer-events: none`. A 1× es una textura; a 2× se nota el patrón y funciona como
detalle. En egui: **no** dibujar 233 líneas por frame; usar una textura 4 × 3 repetida o
un shader de pantalla completa. A `pixels_per_point` distinto de 1, escalar el patrón en
px lógicos para evitar moiré.

### 14.8 Inventario HUD

Se usa con moderación; no hay más de ocho detalles:

1. `SYS // NOCTYRA` + coordenadas `34.0522N 118.2437W` + barras de enlace (header).
2. `PRESET 03 / 32` en mono sobre el nombre.
3. `OSC` LED `ON` en cada VCO.
4. `ENV.01 // IL·AL` y `ENV.02 // AMP` en las cabeceras de envelopes.
5. `OUT // L·R` y `PEAK` en el master.
6. `AXIS-X // PITCH+GLIDE` en el ribbon.
7. `AFTERTOUCH // VOICE` + ruteo `AT>CUT 38 · VCA 22 · VIB 12`.
8. Brackets de esquina de pantalla.

### 14.9 Estados (override cyberpunk)

| Estado | Fondo | Borde | Texto |
| --- | --- | --- | --- |
| Reposo | `CY_PANEL` | `CY_LINE` | `CY_MUTED` |
| Hover | `#0E1A24` | `CY_NEON` 60 % | `CY_TEXT` |
| Activo | `#07242C` | `CY_NEON` | `CY_NEON_L` |
| Foco teclado | igual al estado | anillo 2 px `CY_NEON` + 1 px de separación | igual |
| Seleccionado | `#07242C` | `CY_NEON` + barra superior 2 px | `CY_TEXT` |
| Deshabilitado | `CY_PANEL` | `CY_LINE` 50 % | `CY_DIM` |

El foco es siempre cian; el magenta nunca indica foco. Transición 150 ms (el rango
150–250 ms del lenguaje HUD), con opacidad baja.

### 14.10 Contraste medido

| Par | Ratio | Nivel |
| --- | --- | --- |
| `CY_TEXT` sobre `CY_PANEL` | 17.4:1 | AAA |
| `CY_TEXT` sobre `CY_BG` | 18.3:1 | AAA |
| `CY_MUTED` sobre `CY_PANEL` | 7.1:1 | AAA |
| `CY_MUTED` sobre `CY_BG` | 7.5:1 | AAA |
| `CY_NEON` sobre `CY_PANEL` | 10.6:1 | AAA |
| `CY_NEON` sobre `CY_BG` | 11.2:1 | AAA |
| `CY_MAG` sobre `CY_PANEL` | 5.0:1 | AA |
| `CY_WARN` sobre `CY_PANEL` | 8.2:1 | AAA |

Primario ≥ 7:1 y secundario ≥ 4.5:1: se cumple en todos los pares que llevan texto.
`CY_DIM` (3.8:1) queda solo para ticks y deshabilitados.

### 14.11 Notas de implementación en egui

1. **Chaflán**: construir un `PathShape` de seis puntos y reutilizarlo para el relleno y
   el borde. No usar `rounding`; el corte es geométrico.
2. **Scanlines**: textura 4 × 3 tileada con `TextureHandle` y `Mesh` de un solo quad.
   Debe quedar debajo de tooltips y popups, y desactivarse si el usuario pide menos
   movimiento o contraste.
3. **Glow**: pre-renderizar las copias difuminadas a textura (o resolverlas como dos
   trazos concéntricos sin blur). Nunca `feGaussianBlur` por frame.
4. **Bordes neón**: 1 px `CY_NEON` al 55 % + 1 px `CY_LINE`; el halo es opcional y de 3 px.
   En egui conviene dibujar el halo solo en hover/activo para no encarecer el reposo.
5. **Brackets de esquina**: cuatro paths estáticos en el fondo; no interactúan.
6. **Texto**: sigue siendo texto. El único glow de texto es el wordmark y se dibuja como
   una copia detrás, no como sombra de cada glifo.
7. **Teclado**: teclas slate con tips cian; la tecla activa usa `#0C3E4C` + barra
   superior `CY_NEON` de 3 px. El resto del comportamiento es el de §10.
8. **Accesibilidad**: el scanline no debe superar el 4 % de opacidad; el foco usa
   `CY_NEON` con anillo de 2 px y 1 px de separación. El magenta no reemplaza al cian en
   ningún estado funcional.

### 14.12 Textos acortados en esta variante

Además de los de §13:

| Mockup | Nombre completo |
| --- | --- |
| `12DB/OCT` | 12 dB por octava |
| `AT>CUT 38 · VCA 22 · VIB 12` | Aftertouch → cutoff 38 %, VCA 22 %, vibrato 12 % |
| `OVS 2X · 48K` | Oversampling 2× · 48 kHz |
| `MOD FX` | Chorus / Tremolo |
| `OUT // L·R` | Salida estéreo izquierda/derecha |
| `ENV.01 // IL·AL` | Envelope de filtro, initial level / attack level |

---

## 15. Comparativa de las tres variantes

| Criterio | Vintage (§1–§13) | Cyberpunk (§14) | Synthwave (§16) |
| --- | --- | --- | --- |
| Fondo | grafito `#10161C` | casi negro `#05070C` | violeta `#0B0714` / `#120A24` |
| Esquinas | radio 6 | chaflán 4 px | radio 8 px |
| Acento | cian + ivory | cian + magenta | cian + magenta + rosa |
| Títulos | Cinzel | Cinzel | Inter SemiBold |
| Teclado | marfil | slate con tips cian | cian → rosa |
| Detalle de fondo | tornillos de chapa | scanlines + brackets | sol + ciudad + horizonte |
| AT por voz | ámbar | ámbar | cian / magenta / ámbar |
| Cuándo usarla | default sobrio | HUD sci-fi / demo | performance / marketing |

Las tres comparten §1 (zonas), §5–§10 (posición de controles) y §11 (estados).

---

## 16. Variante synthwave / outrun

Archivos: `design/mockup-neon.svg` y `design/mockup-neon.png`.

### 16.1 Intención

La tercera pasada abandona el HUD de chaflán y va hacia el **atardecer synthwave**:
fondo azul-violeta profundo, sol magenta detrás de una ciudad abstracta, paneles
redondeados de vidrio oscuro con bordes de neón y un teclado degradado de cian a rosa.
Se inspira en la atmósfera de la referencia adjunta (composición, luz y color), pero no
copia logos, textos ni assets: la marca, el layout y los controles son los de NOCTYRA.

Mismo layout, mismas coordenadas, mismos controles que §1–§10. Cambian forma, color,
tipografía y el tratamiento de la luz.

### 16.2 Tokens synthwave

| Token | Hex | Uso |
| --- | --- | --- |
| `SW_BG` | `#0B0714` | Fondo de ventana, ribbon, teclado |
| `SW_BG2` | `#120A24` | Fondo del panel central |
| `SW_PANEL` | `#1E1134 → #150A24` | Degradado de tarjeta |
| `SW_WELL` | `#0B0616` | Displays, pozos de knob, caja de preset |
| `SW_LINE` | `#3A2352` | Borde base, track de knob |
| `SW_MUTED` | `#B49ACB` | Etiquetas y texto secundario |
| `SW_TEXT` | `#F5EEFF` | Texto principal |
| `SW_CYAN` | `#22D3EE` | Acento primario |
| `SW_CYAN_L` | `#8CF4FF` | Núcleo de curvas y glifos |
| `SW_MAG` | `#E040FB` | Acento secundario |
| `SW_PINK` | `#FF4FD8` | Sol, horizonte, teclas derechas, AT |
| `SW_VIOLET` | `#7C4DFF` | Glow de fondo y tramo medio de gradientes |
| `SW_AMBER` | `#FFB84D` | Aftertouch, velocity, picos, ventanas |

El magenta y el rosa son dos pasos del mismo acento: `SW_MAG` para bordes y curvas,
`SW_PINK` para el sol, el horizonte y las teclas del registro agudo.

### 16.3 Diferencias con cyberpunk

| Aspecto | Cyberpunk (§14) | Synthwave |
| --- | --- | --- |
| Fondo | `#05070C` casi negro | `#0B0714` / `#120A24` violeta profundo |
| Esquinas | chaflán 4 px a 45° | **radio 8 px** |
| Acento | cian + magenta | cian + magenta + rosa + violeta |
| Bordes | 1 px nítidos + marco interior | 1 px + **halo difuminado** de 8 px al 28 % |
| Títulos | Cinzel (serif) | **Inter SemiBold** (como la referencia); Cinzel solo en el wordmark |
| Fondo del centro | skyline oscuro, casi sin color | sol degradado + ciudad + horizonte rosa |
| Knobs | arco cian plano | arco **cian→violeta→magenta** + 11 marcas de escala |
| Sliders | handle rectangular | relleno degradado + handle circular |
| Teclado | teclas slate | teclas **cian→rosa** con tecla activa en glow |
| Scanlines | overlay 4 × 3 | no se usan; el aire lo da el glow |
| AT | ámbar | ciclo cian / magenta / ámbar |

### 16.4 Paneles y glow

- Tarjeta: `<rect rx="8">` con degradado `#1E1134 → #150A24` al **94 % de opacidad**
  (deja pasar el glow de fondo), borde del acento al 55 % y un highlight blanco de 1 px
  al 6 % en el borde superior.
- Halo: el mismo rect 1.5 px más grande, trazo de 2 px al 28 % con `feGaussianBlur` 8.
  Es tenue a propósito: ilumina el margen sin tocar el texto.
- Asignación de acento: **cian** en VCO A, HPF, LPF, Filter Env, FX y Brilliance;
  **magenta** en VCO B, Mixer, VCA Env y Master. La división sigue la ruta de señal
  (oscilador A / filtro vs. oscilador B / amplitud).

### 16.5 Escena del centro

Todo el skyline vive en la franja 258–312 y está recortado con `bandClip` para que el
sol no se filtre entre las tarjetas de envelopes.

| Capa | Especificación |
| --- | --- |
| Glow violeta | Elipse (578, 300) 240 × 150, `SW_VIOLET` 26 %, blur 12 |
| Glow rosa | Elipse (578, 316) 180 × 100, `SW_PINK` 26 %, blur 12 |
| Sol | Elipse (578, 330) **88 × 60**, gradiente `#FFD9F5 → #FF7AE2 → #FF4FD8 → #B44CF0` |
| Bandas del sol | 3 rectángulos oscuros (`#120A24` 92 %) recortados al óvalo, en y 280 / 289 / 298 |
| Ciudad | 22 edificios de 10–32 px + 7 siluetas de fondo de 34–44 px, `#08040F` |
| Ventanas | 8 puntos de 2 px en cian, rosa y ámbar |
| Horizonte | Línea `SW_PINK` de 6 px al 55 % con blur 6 + núcleo `#FFD1F2` de 1 px |
| Suelo | Rect 336–820 × 300–312 en `#08040F` para tapar el sol bajo el horizonte |
| Laterales | Dos washes violeta al 12 % detrás de los paneles izquierdo y derecho |

El sol es un óvalo ancho para que se lea en una franja de solo 54 px: su parte superior
queda redondeada y las bandas oscuras dan el gesto outrun sin cortar el horizonte.

### 16.6 Knobs y sliders

**Knob** (r 17 / 20 / 34):

- 11 marcas de escala a r + 4.2, puntos de 0.9 px en `#6B4A8A`.
- Track de 270° en `#3A2352` de 3 px.
- Arco de valor con gradiente **cian → violeta → magenta** (`ag17`, `ag20`, `ag34` en
  `userSpaceOnUse`), 3 px + copia de 5.4 px al 30 % con blur 2.4.
- Disco `#120A20`, borde `SW_LINE`, puntero blanco de 1.9 px.

**Slider**:

- Track de 5 px en `#2A1840` al 75 %, radio completo.
- Relleno `url(#slideGrad)` (cian → magenta → rosa) **recortado por un `clipPath`** del
  ancho del valor: así un valor bajo sigue viéndose cian y no magenta.
- Handle circular blanco r 5 con halo degradado r 6.5 al 25 %.

### 16.7 Teclado

- 14 teclas blancas de 67.43 px con un único gradiente horizontal `userSpaceOnUse`
  de x 148 a 1092: `#7DF9FF → #A7B8FF → #E3A6FF → #FF4FD8`.
- Velo vertical encima (`keyShade`): blanco 18 % arriba, negro 28 % abajo.
- Negras: 38 × 54, degradado `#1B0F2B → #05020A`, filo superior violeta al 45 %.
- Tecla activa (C3, G3, D4): glow del color local al 45 % con blur 6, velo blanco 24 %,
  barra superior de 5 px y una línea blanca de 1.5 px.
- Etiquetas `C3` / `C4` en `#1A0B2E` sobre la tecla clara (14.9:1 y 6.5:1).

### 16.8 Tipografía

| Rol | Fuente | Tamaño / tracking |
| --- | --- | --- |
| Wordmark | Cinzel | 22 px / +4.2, gradiente blanco-lavanda |
| Marca | JetBrains Mono | 7 px / +3.4 |
| Título de tarjeta | **Inter SemiBold** | 10.5–12 px / +0.2 |
| Nombre de preset | Inter Medium | 14 px / +0.2, title case |
| Etiqueta | JetBrains Mono | 5.8–6.8 px / +0.4–1.2, mayúsculas |
| Valor | JetBrains Mono | 7.2–9 px |
| Valor grande | JetBrains Mono | 16 px |

En esta variante los títulos de panel van en Inter SemiBold para parecerse a la
referencia; Cinzel queda como display exclusivo del wordmark. Si se prefiere la marca
serif en los títulos, cambiar `title()` por `font-family="Cinzel"` y subir 1 px.

### 16.9 Contraste medido

| Par | Ratio | Nivel |
| --- | --- | --- |
| `SW_TEXT` sobre `SW_PANEL` | 16.2:1 | AAA |
| `SW_TEXT` sobre `SW_BG` | 17.6:1 | AAA |
| `SW_MUTED` sobre `SW_PANEL` | 7.4:1 | AAA |
| `SW_MUTED` sobre `SW_BG` | 8.0:1 | AAA |
| `SW_CYAN` sobre `SW_PANEL` | 10.2:1 | AAA |
| `SW_MAG` sobre `SW_PANEL` | 5.5:1 | AA |
| `SW_PINK` sobre `SW_PANEL` | 6.4:1 | AA |
| `SW_AMBER` sobre `SW_PANEL` | 10.7:1 | AAA |
| Etiqueta de tecla sobre cian | 14.9:1 | AAA |
| Etiqueta de tecla sobre rosa | 6.5:1 | AA |

Primario ≥ 7:1 y secundario ≥ 4.5:1 en todos los pares con texto. El glow no se aplica
nunca detrás de una etiqueta; solo a formas y al wordmark.

### 16.10 Notas de implementación en egui

1. **Radios**: `CornerRadius::same(8)` en tarjetas y `same(6)` en botones. El halo es un
   rect expandido 1.5 px con `Shadow` suave, no un borde difuminado por frame.
2. **Bordes degradados**: egui no dibuja strokes con gradiente. Usar un `Mesh` en anillo
   de 4 vértices por lado con color por vértice, o pre-renderizar el marco como textura
   9-slice. La caja de preset y los medidores lo necesitan.
3. **Sliders**: textura de gradiente 1 × 64 estirada sobre el track y recortada por el
   ancho del valor (`Mesh` con UV ajustado). Evita que un valor bajo se vea magenta.
4. **Arcos de knob**: `PathShape` de 48 segmentos; el gradiente se resuelve con un mesh
   de franjas y color por vértice. El halo es el mismo arco con más grosor y alfa.
5. **Escena**: pre-renderizar sol + ciudad + horizonte a una textura 2× de 968 × 108 y
   dibujarla en la franja; el glow puede animarse con una opacidad lenta (4 s) sin
   repintar la ciudad.
6. **Teclado**: una textura de gradiente horizontal de 952 × 1 estirada sobre las teclas
   blancas; cada tecla es un quad con UV según su x. La tecla activa añade un quad de
   glow y la barra superior.
7. **Texto**: sin glow. El único halo es el del wordmark, dibujado como copia detrás.
8. **DPI**: el halo de 8 px y las líneas de 1 px se ven bien a 1×; a 2× conviene bajar el
   blur a 6 px lógicos para que no crezca de más.

### 16.11 Textos acortados en esta variante

| Mockup | Nombre completo |
| --- | --- |
| `12 dB / OCT` | 12 dB por octava |
| `AT + CUTOFF 32 · VCA 22 · VIB 12` | Aftertouch → cutoff 32 %, VCA 22 %, vibrato 12 % |
| `2x OSC` | Oversampling 2× |
| `RING A×B` | Ring modulator (VCO A × VCO B) |
| `IL / AL` | Initial level / attack level |

---

## 17. Archivos

| Archivo | Descripción |
| --- | --- |
| `design/mockup.svg` / `.png` | Variante vintage aprobada, 1100 × 700 |
| `design/mockup-vintage.svg` / `.png` | Copia de archivo de la variante vintage |
| `design/mockup-cyberpunk.svg` / `.png` | Variante cyberpunk HUD, 1100 × 700 |
| `design/mockup-neon.svg` / `.png` | Variante synthwave / outrun, 1100 × 700 |
| `design/README.md` | Este documento |

Los tres SVG comparten los grupos `#header`, `#left`, `#center`, `#right`, `#ribbon`,
`#aftertouch`, `#keyboard` (y `#hud` en la variante cyberpunk).

Regenerar los PNG:

```sh
cd plugins/klyntone-noctyra/design
inkscape mockup.svg --export-type=png --export-filename=mockup.png -w 1100 -h 700
inkscape mockup-cyberpunk.svg --export-type=png --export-filename=mockup-cyberpunk.png -w 1100 -h 700
inkscape mockup-neon.svg --export-type=png --export-filename=mockup-neon.png -w 1100 -h 700
```

Los SVG usan `Cinzel`, `Inter` y `JetBrains Mono` del sistema. Sin esas familias,
Inkscape cae a `serif` / `sans-serif` / `monospace` y las métricas cambian.
