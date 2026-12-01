# Plan de rediseño visual de Klyntone

**Estado:** aprobado con decisiones. Pendiente de ejecución; no se modificó código.

## 0. Decisiones aprobadas

| # | Pregunta | Decisión |
| --- | --- | --- |
| 1 | ¿Ctrl+K reemplaza o convive con los menús? | **Convive.** Los menús se mantienen; Ctrl+K agrega búsqueda de todas las acciones. |
| 2 | ¿Paleta de pistas de 6 tonos de igual luminancia? | **Sí**, con texto oscuro (ver §3.3). |
| 3 | ¿Inter y JetBrains Mono embebidas? | **Sí**, con instancias estáticas (ver §4). |

**Añadido tras la aprobación:** iconografía completa (§11): cuándo usar icono,
estilo de trazo, keylines y alineación óptica, tamaños de exportación, inventario de
acciones y flujo de generación con el MCP de Inkscape. Pendiente: confirmar la función
de los botones `A` de `app.rs` antes de dibujar sus iconos (§11.5).

Objetivo: que la interfaz deje de verse como un panel genérico de egui y tenga la
calidad visual de una aplicación web moderna de producción: jerarquía clara,
superficies con intención, estados completos y una identidad propia tomada del logo.

Referencias de la skill instalada
[`desktop-ui-design-skills`](https://github.com/umutc6230/ui-design-skills-pack):

| Skill | Qué aporta a Klyntone |
| --- | --- |
| 02 Dark Developer UI | Base oscura, jerarquía de superficies, densidad alta, monospace para datos. |
| 12 Workspace UI | Anatomía de paneles, tabs, inspector y barra de estado de un entorno de trabajo. |
| 04 Command Palette UI | Patrón Ctrl+K para todas las acciones, con atajos visibles. |
| 13 Settings-first UI | Ajustes con navegación lateral y formularios por secciones. |
| 14 Data Table Admin UI | Listas del catálogo de plugins y del explorador de archivos. |

Skills descartadas a propósito: 01 glassmorphism, 06 neumorphism, 16 Windows clásico,
17 cyberpunk, 18 neo-brutalism y 19 claymorphism. Todas rompen la densidad o la
sobriedad que necesita un editor de audio.

---

## 1. Diagnóstico: por qué se ve genérico

Revisado sobre [`docs/screenshots/ui-modern.png`](screenshots/ui-modern.png) y el código de
[`theme.rs`](../crates/klyntone-ui/src/theme.rs):

1. **Un solo nivel de superficie.** Casi todo usa `BG_PANEL` o `BG_RAISED` con bordes
   de 1px del mismo gris. No hay profundidad ni orden entre fondo, panel y control.
2. **Widgets por defecto de egui.** Botones, sliders, combos y ventanas conservan
   radios, paddings y estados de la librería sin ajustar.
3. **Menú en texto plano.** `Archivo Editar Pista Ver Ayuda` van sobre una franja sin
   tratamiento, sin hover claro y sin separación con la barra de comandos.
4. **Pestañas sin peso.** El panel derecho (`Inspector / Mezclador / Plugins`) usa
   una pastilla apenas distinta del resto; la pestaña activa casi no se distingue.
5. **Tipografía plana.** Casi todo es 9–11px gris con el mismo peso. El timecode es
   el único elemento con jerarquía real.
6. **Estados incompletos.** Hover, focus y disabled son poco visibles; no hay
   estados de carga, vacío o error con diseño propio.
7. **Iconos mezclados.** Los iconos PNG de 15–16px tienen trazos y tamaños
   distintos según el origen, lo que se nota al lado uno del otro.
8. **Clips y pistas con colores sueltos.** Los colores de pista no siguen una escala
   común, y el clip seleccionado no se separa bien del resto.

---

## 2. Dirección visual

**Carácter:** estudio nocturno. Superficies azul-grafito tomadas del logo, un único
acento cian y ámbar usado como señal, y tipografía técnica para tiempos y valores.

**Principios**

- **Capas, no bordes.** Separar zonas por cambio de tono de fondo (n0 → n3). El borde
  se usa solo en la división principal y en controles.
- **Un acento por pantalla.** El cian marca selección, foco y acción principal. El
  ámbar marca aviso y estado de grabación/solo. Nada más usa color saturado.
- **Números como protagonistas.** Timecode, BPM, dB y px/s van en monospace con cifras
  tabulares, dentro de un "pozo" hundido.
- **Densidad de app de escritorio.** Filas de 28–32px en listas, 40–42px en barras,
  y espacio generoso solo en diálogos y formularios.
- **Un solo lenguaje de forma.** Radios 4 / 6 / 8 (ver §5). Nada de radios mezclados.
- **Movimiento discreto.** Hover y foco en 120 ms; las ventanas aparecen en 160 ms.
  Nunca animar el playhead ni el espectro.

---

## 3. Paleta

Todos los colores salen de dos fuentes:

- **Logo** (`assets/icons/logo.svg` y `branding/klyntone-icon.svg`): `#1B232D`,
  `#394659`, `#405461`, `#7FA6BB`, `#D3E6EF`, `#F3F8FB`.
- **Barra de comandos** (`paint_control_bar_background`): degradado
  `#1E2A35 → #17202A → #1C2B37 → #223643 → #131A1E`, con borde `#2D3D49`.
- **Acento actual** de la timeline: `#4CAACA` (ya usado en `theme::ACCENT`).

La barra de comandos y el logo comparten tono de azul-grafito (matiz ~205–213°). Los
neutros se derivan de ese mismo matiz; el acento se mantiene en el matiz cian (195°)
para que se lea como la misma familia que el wordmark `#7FA6BB`.

![Paleta propuesta](ui-redesign/palette.png)

### 3.1 Neutros (superficies y texto)

| Token | Hex | Uso |
| --- | --- | --- |
| `n0` | `#10161C` | Fondo de la app, pozos (timecode, monitor), áreas de la timeline. |
| `n1` | `#161F27` | Barra de comandos y barra de menú (base del degradado). |
| `n2` | `#1D2934` | Paneles laterales y fondo de diálogos. |
| `n3` | `#253341` | Superficie elevada: tarjetas, cabeceras de ventana, controles en reposo. |
| `n4` | `#2E4052` | Hover de filas y botones secundarios. |
| `n5` | `#374D62` | Borde de controles, activo sutil, división fuerte. |
| `n6` | `#46627C` | Borde de foco no activo, guías de la rejilla visibles. |
| `n7` | `#7A9AB8` | Texto secundario, etiquetas, unidades. |
| `n8` | `#D1DCE6` | Texto de cuerpo. |
| `n9` | `#EEF2F6` | Texto principal y títulos. |

Borde de la barra de comandos: `#2D3D49` (variación de `n4`). Separadores finos entre
grupos de la barra: `#2D3D49` a 60 % de opacidad.

### 3.2 Acento (cian, derivado de `#4CAACA`)

| Token | Hex | Uso |
| --- | --- | --- |
| `a-100` | `#E1EFF4` | Texto destacado sobre fondos claros (rara vez). |
| `a-200` | `#BADDE8` | Texto de valor activo sobre `a-900`. |
| `a-300` | `#90CBDF` | Texto de pestaña activa, iconos seleccionados. |
| `a-400` | `#69B9D3` | Hover del acento, bordes de foco. |
| `a-500` | `#4CAACA` | **Acento base**: selección, foco, botón primario, playhead de cabecera. |
| `a-600` | `#398FAC` | Pressed del botón primario. |
| `a-700` | `#2E677A` | Fondo de elemento seleccionado (fila, pista). |
| `a-800` | `#254956` | Fondo sutil de selección y chips activos. |
| `a-900` | `#1B3037` | Tinte de fondo para estados activos (ej. grabación armada en tono frío). |

### 3.3 Semánticos y de pista

| Token | Hex | Uso |
| --- | --- | --- |
| `success` | `#78C896` | Estado OK, dependencia instalada, render completo. |
| `warning` | `#DC9E4C` | Aviso, pista/clip con advertencia, acento cálido secundario. |
| `danger` | `#E06262` | Error, acción destructiva. |
| `rec` | `#E05656` | Grabación y playhead (diferenciado de `danger` por el uso). |
| `solo` | `#E2C15C` | Botón S (solo) activo. |
| `mute` | `#8C6BD1` | Botón M (mute) activo. |

Pistas (aprobada): 6 tonos con luminancia relativa similar (0.32–0.42) para que
ninguna pista domine: `#4CAACA` (cian), `#6BBF8A` (verde), `#DC9E4C` (ámbar),
`#A58BD9` (violeta), `#E07A8C` (rosa), `#8FA3B8` (acero).

Texto sobre color de pista: **siempre `n0`** (oscuro). Contraste medido: 6.3:1 a
8.2:1 en los seis tonos. Con `n9` (claro) daría solo 2.0:1 a 2.6:1, por eso no se usa.
Cada clip usa su tono como borde superior de 2px y como degradado de 15 % a 30 %
sobre `n3`.

### 3.4 Contraste verificado (WCAG 2.1)

| Par | Ratio | Nivel |
| --- | --- | --- |
| `n9` sobre `n0` (texto principal) | 15.7:1 | AAA |
| `n9` sobre `n1` (barra de comandos) | 13.0:1 | AAA |
| `n7` sobre `n2` (texto secundario en panel) | 5.0:1 | AA |
| `n7` sobre `n0` | 6.0:1 | AA |
| `a-500` sobre `n0` (acento como texto/icono) | 6.6:1 | AA |
| `n0` sobre `a-500` (texto sobre botón primario) | 6.6:1 | AA |
| `a-300` sobre `n0` | 9.9:1 | AAA |

Regla: texto nunca por debajo de 4.5:1; iconos de estado nunca por debajo de 3:1.

---

## 4. Tipografía

| Rol | Fuente | Tamaño / peso | Uso |
| --- | --- | --- | --- |
| Interfaz | **Inter** (embebida) | 13px / 500 | Botones, etiquetas, nombres de pista, menús. |
| Interfaz, énfasis | Inter | 13px / 600 | Títulos de sección, nombre de pista seleccionada. |
| Cabecera de panel | Inter | 10.5px / 600, mayúsculas, tracking +0.08em | `INSPECTOR`, `EFECTOS`, `PLUGINS`. |
| Datos | **JetBrains Mono** (embebida) | 12px / 500, cifras tabulares | Valores, dB, px/s, rutas. |
| Timecode | JetBrains Mono | 20px / 600 | Timecode principal de la barra de comandos. |
| Escala de regla | JetBrains Mono | 10px / 400 | Números de la regla de tiempo. |
| Diálogos, títulos | Inter | 16px / 600 | Título de ventana. |
| Ayuda y pies | Inter | 11.5px / 400, `n7` | Descripciones, ayudas, estado. |

**Archivos a embeber** (aprobado):

| Archivo final | Origen | Uso |
| --- | --- | --- |
| `assets/fonts/Inter-Regular.ttf` | instancia 400 de `Inter-Variable.ttf` | cuerpo, etiquetas |
| `assets/fonts/Inter-Medium.ttf` | instancia 500 | botones, nombres de pista |
| `assets/fonts/Inter-SemiBold.ttf` | instancia 600 | títulos, cabeceras de sección |
| `assets/fonts/JetBrainsMono-Regular.ttf` | instancia 400 de `JetBrainsMono-Variable.ttf` | valores, rutas, regla |
| `assets/fonts/JetBrainsMono-Medium.ttf` | instancia 500 | timecode |
| `assets/fonts/Inter-OFL.txt`, `JetBrainsMono-OFL.txt` | licencias SIL OFL 1.1 | obligatorias junto a las fuentes |

Motivo de las instancias estáticas: los archivos del sistema son variables
(`Inter-Variable.ttf` pesa 876 KB). egui no aplica de forma confiable los ejes de peso
de una fuente variable, así que se generan instancias fijas. El tamaño final de cada
instancia se mide en fase 0; no se asume.

Notas de implementación:

- Se registran en `FontDefinitions` de `theme.rs` como familias `Inter` (con los tres
  pesos) y `JetBrains Mono`. Egui por defecto usa Ubuntu/Hack, que se reemplazan.
- Los números que cambian durante la reproducción (timecode, dB, medidores) usan
  cifras tabulares para que no "bailen".
- La generación de instancias se documenta en `packaging/generate-fonts.sh` (fontTools,
  `instancer`), igual que los iconos.

---

## 5. Espaciado, forma y elevación

**Grid:** 4px base. Valores permitidos: 4, 6, 8, 12, 16, 20, 24, 32.

**Radios**

| Elemento | Radio |
| --- | --- |
| Chips, badges, pastillas de estado | 999 (píldora) |
| Botones, campos, toggles, filas de lista | 4 |
| Clips, pistas, miniaturas | 4 |
| Paneles, tarjetas, popups, ventanas | 8 |

**Alturas**

| Zona | Alto |
| --- | --- |
| Barra de menú | 28px |
| Barra de comandos | 42px |
| Cabecera de panel/pestañas | 32px |
| Fila de lista / catálogo | 28–32px |
| Cabecera de pista | 88px (sin cambios) |
| Barra de estado | 24px |
| Botón estándar | 26px (compacto) / 30px (normal) |

**Elevación:** sin sombras en paneles. La jerarquía viene del tono de fondo.
Sombra solo en popups, ventanas flotantes y menús: `0 12px 32px rgba(0,0,0,0.45)`,
con borde de 1px `n5`.

---

## 6. Estados de componentes

Todos los controles interactivos definen estos seis estados:

| Estado | Fondo | Borde | Texto / icono |
| --- | --- | --- | --- |
| Reposo | `n3` | `n5` | `n8` |
| Hover | `n4` | `n6` | `n9` |
| Activo (pressed) | `a-700` | `a-500` | `a-200` |
| Foco (teclado) | igual al estado | anillo 2px `a-400` con 1px de separación | igual |
| Seleccionado / encendido | `a-700` | `a-500` | `a-200` |
| Deshabilitado | `n2` | `n4` a 50 % | `n7` a 50 % |

Estados extra donde aplica: **cargando** (spinner de 14px junto al texto), **error**
(borde `danger` y mensaje debajo), **vacío** (ilustración simple + título + acción).

---

## 7. Componentes

Para cada componente: anatomía, aspecto, estados y reglas. Los números son píxeles
lógicos.

### 7.1 Barra de menú
- **Anatomía:** `Archivo  Editar  Pista  Ver  Ayuda` a la izquierda; a la derecha,
  indicador de proyecto (nombre, asterisco si hay cambios) y el estado del motor de audio.
- **Aspecto:** fondo `n0`, alto 28px, texto Inter 12.5px `n8`. Cada item es un
  botón fantasma con radio 4 y padding horizontal 10px.
- **Estados:** hover `n4`; abierto `a-800` con texto `a-200`.
- **Menús desplegables:** ventana de 8px de radio, fondo `n2`, borde `n5`, filas de
  28px, atajo a la derecha en mono `n7`, separadores de 1px `n4`, submenús con chevron.
- **Regla:** el atajo visible en todas las acciones que lo tienen.

### 7.2 Barra de comandos (transporte)
Conserva el degradado de la barra actual (es parte de la identidad) pero se
reorganiza en grupos:

1. **Marca**: logo a 18px de alto, separador vertical de 22px.
2. **Pozo de tiempo**: timecode en JetBrains Mono 20px `n9` dentro de un rectángulo
   `n0` a 85 % de opacidad, radio 4, padding 6×10, borde `n5`. Debajo, la etiqueta
   `HH:MM:SS.mmm` en 9px `n7`.
3. **Tempo**: `BPM 120.0` como chip editable (fondo `n0`, radio 4); compás `4/4` en
   `n7`. Al hacer clic se convierte en campo con foco `a-400`.
4. **Herramientas**: snap como toggle (encendido `a-700` + icono `a-300`); zoom como
   slider corto de 120px con el valor en mono.
5. **Transporte**: reproducir/pausa, detener, ir al inicio, grabar en un grupo de
   botones de 30px contiguos.
   - Reproducir activo: fondo `a-500` con icono `n0` (botón primario).
   - Grabar activo: fondo `rec` con icono `n9`, y un punto que pulsa a 1 Hz.
6. **Salida**: medidor master horizontal (verde → ámbar → rojo) de 96px, valor en dB
   mono a la derecha.

Separadores: líneas verticales de 1px `#2D3D49` a 60 %, de 20px de alto.

### 7.3 Búsqueda de comandos (Ctrl+K)
Nuevo componente (skill 04). Convive con la barra de menú: los menús no cambian de
lugar ni de contenido; Ctrl+K es un acceso rápido a todas las acciones.

- **Fuente de datos:** las mismas acciones que ya dispara la barra de menú
  (`MenuAction` en `app.rs`). Cada acción se declara una sola vez, con nombre,
  categoría, atajo y, si aplica, condición de disponibilidad. Así menú y Ctrl+K no se
  desfasan.
- **Aspecto:** ventana centrada de 560px de ancho, radio 8, fondo `n2`, borde `n5`,
  sombra de §5. Campo de búsqueda de 40px con icono de lupa `n7`.
- **Resultados:** filas de 36px con icono, nombre en `n9` (la coincidencia en `a-300`),
  categoría en `n7` a la derecha y atajo como chip (`n3`, mono 11px).
- **Agrupación:** Proyecto, Pista, Edición, Ver, Plugins, Ayuda. Sin búsqueda se
  muestran las 8 acciones usadas más recientemente.
- **Teclado:** Ctrl+K abre, flechas navegan, Enter ejecuta, Esc cierra. El foco vuelve
  al elemento que estaba activo antes de abrir.
- **Acciones no disponibles:** aparecen atenuadas con el motivo (ej. "Requiere una
  pista seleccionada"), no se ocultan.

### 7.4 Regla de tiempo
- Fondo `n0`, alto 26px, borde inferior 1px `n4`.
- Marcas mayores cada compás con etiqueta mono 10px `n7`; marcas menores `n5`.
- Playhead: línea de 1.5px `rec` con un triángulo de 8px en la regla. Es el único
  elemento rojo de la vista.
- Rango de selección de compases: fondo `a-800` a 60 %.

### 7.5 Cabecera de pista
Anatomía, de arriba a abajo y de izquierda a derecha:

- **Barra de color**: 3px a la izquierda con el color de la pista.
- **Nombre** Inter 13px 600 `n9`; **meta** `Audio · 0.0 dB` en 11px `n7`.
- **Botones M / S / R / Monitor**: chips de 22px, radio 4, reposo `n3` con icono `n7`.
  Encendidos: M `mute`, S `solo` (texto `n0`), R `rec`, con icono `n0` sobre color lleno.
- **Fader**: slider horizontal de 80px en la parte inferior, relleno `a-500`,
  manija circular de 8px `n9`.
- **Pista seleccionada**: fondo `a-900` a 60 % sobre la cabecera y el borde derecho
  de 2px `a-500`.

### 7.6 Clips
- Radio 4; cabecera de 16px con el nombre en 11px 500, fondo del tono de la pista a
  90 %, texto `n0` (ver contraste en §3.3).
- Cuerpo: degradado vertical del tono de la pista (15 % arriba → 30 % abajo) sobre
  `n3`. Forma de onda en el tono de la pista a 90 %, con línea central `n4`.
- **Seleccionado:** borde 1.5px `a-400` y sombra de 8px `a-500` a 25 %.
- **Silenciado:** opacidad 45 %.
- **Muteado en fundido:** diagonal de 1px `n6` a 40 %.
- **Arrastre:** fantasma a 70 % con borde de guía punteado `a-400`.

### 7.7 Pestañas (panel derecho y otros)
- **Pestañas segmentadas (píldora)**: contenedor `n1` con radio 999 y padding 3px.
  Pestaña activa `n4` con texto `n9` y un indicador de 2px `a-500` abajo.
  Inactiva: texto `n7`, hover `n8`.
- Los contadores o indicadores de estado van como badge de 16px `a-700`.

### 7.8 Inspector y formularios
- **Sección**: cabecera de 28px con el título en mayúsculas 10.5px `n7`, línea de 1px
  `n4` a la derecha. Padding interno de 12px. Separación entre secciones de 16px.
- **Fila**: etiqueta a la izquierda (ancho fijo 112px, `n8` 12px), control a la derecha.
  Alto de 28px.
- **Campos**: fondo `n0`, borde `n5`, radio 4, texto mono 12px para valores numéricos.
- **Slider**: pista de 4px `n4`, relleno `a-500`, manija 12px `n9` con borde `n0`.
  Al arrastrar, muestra el valor en un tooltip `n2`.
- **Toggle**: 32×18px, encendido `a-500`, apagado `n4`, con transición de 120 ms.

### 7.9 Perillas (knobs)
- Arco de 270° en `n4` de fondo, arco de valor en `a-500`, puntero `n9` de 2px.
- Valor centrado debajo en mono 11px. Doble clic restablece al valor por defecto.
- Tamaños: 28px (en listas de efectos), 40px (en el panel de efectos).

### 7.10 Mezclador
- Tiras verticales de 84px de ancho, radio 8 en la cabecera, fondo `n2`.
- Medidor vertical de 6px por canal con gradiente verde → ámbar → rojo. Cada canal
  tiene marca de pico en blanco que decae.
- Fader vertical con el valor en mono encima del medidor.
- La tira seleccionada muestra borde superior de 2px `a-500`.

### 7.11 Monitor de video
- Pozo `n0` con radio 8; en el centro, texto `n7` y un icono de ilustración de 48px
  con trazo `n6` y acento `a-500` en un solo punto.
- Rótulo `MONITOR DE VIDEO` en 10px uppercase `n7` debajo del pozo.
- Timecode de 12px mono dentro de un chip `n1` en la esquina inferior izquierda.
- Sin marcos de color; el video es el único contenido de color.

### 7.12 Barra de estado
- Alto 24px, fondo `n1`, borde superior 1px `n4`.
- **Izquierda:** estado del proyecto con punto de 6px (`success`, `warning` o `n7`).
- **Derecha:** chips de 11px `n7` separados por puntos: dispositivo de audio,
  frecuencia, canales, ruta del proyecto (truncada con elipsis al centro).
- Los mensajes temporales aparecen como texto `n8` con fade de 200 ms.

### 7.13 Botones
| Variante | Reposo | Uso |
| --- | --- | --- |
| Primario | `a-500` con texto `n0` | Una sola acción principal por pantalla (Exportar, Instalar todo). |
| Secundario | `n3` con borde `n5` y texto `n8` | Acciones normales (Cancelar, Agregar carpeta). |
| Fantasma | transparente, texto `n8` | Barras, menús y acciones de baja jerarquía. |
| Peligro | `danger` a 15 % con borde `danger` y texto `danger` | Eliminar, descartar cambios. |
| Icono | cuadrado de 26–30px, fantasma | Transporte, herramientas, cierre. |

Radio 4, padding 12×6px para normal, 8×4px para compacto. Deshabilitado según §6.

### 7.14 Ventanas y diálogos
- Radio 8, fondo `n2`, borde `n5`, sombra de §5.
- **Cabecera**: 36px, título Inter 14px 600, botón de cierre fantasma a la derecha.
  Sin barra de color de fondo.
- **Cuerpo**: padding 16px, secciones con separación de 12px.
- **Pie**: 48px, botones alineados a la derecha; el primario va a la derecha del
  secundario. Línea de 1px `n4` encima del pie.
- Ventanas nativas de plugins: sin cambios (son ventanas del plugin).

### 7.15 Listas, catálogo y explorador
- Filas de 32px, icono de 16px a la izquierda, nombre en 13px y metadato en 11px `n7`
  a la derecha.
- Hover `n4`; seleccionada `a-700` con texto `a-200`.
- Encabezados de columna de 28px en mayúsculas 10.5px `n7`, ordenables con flecha.
- Estados de instalación en chip: `OK` (success), `Falta` (warning), `Error` (danger),
  siempre con texto además de color.

### 7.16 Notificaciones y mensajes
- Reemplazan el texto suelto de estado. Tarjeta de 320px, radio 8, fondo `n3`, borde
  `n5`, barra lateral de 3px con el color semántico.
- Título 12.5px 600, texto 11.5px `n7`, acción opcional como botón fantasma.
- Se cierran solas en 6 s (las de error no) y se apilan en la esquina inferior derecha.

### 7.17 Estados vacíos
Todo panel vacío tiene: icono de 40px en trazo `n6`, título corto (`Sin pistas`),
una línea de ayuda `n7` y un botón primario o secundario con la siguiente acción.
Ejemplo del panel de inspector actual: "Seleccioná una pista en la timeline" pasa a
tarjeta con icono y atajo de teclado.

### 7.18 Piano roll y editor de muestras
- Rejilla: `n4` para compases, `n5` a 40 % para subdivisiones, `n3` de fondo alternado
  en las filas de teclado negras.
- Notas: radio 3, borde superior 1px más claro, color `a-500` a 80 %; la velocidad se
  muestra como barra en la base.
- Forma de onda del editor de muestras: relleno `a-500` a 70 %, línea de centro `n5`,
  selección `a-800` a 60 %.

### 7.19 Configuración inicial y ajustes
- **Configuración inicial**: una tarjeta por dependencia (radio 8, `n3`), con nombre
  en 13px 600, descripción en `n7` y chip de estado a la derecha.
- **Ajustes** (skill 13): navegación lateral de 200px con secciones (Audio, Video,
  Plugins, Apariencia, Atajos). Formularios con las reglas de §7.8.

### 7.20 Iconos
Reglas completas de construcción, alineación y generación en §11. Resumen de uso:

- Un solo estilo de trazo en toda la app (§11.2).
- Color: `n8` en reposo, `n9` en hover, `a-300` en seleccionado, `n0` sobre fondo lleno,
  `n7` al 50 % deshabilitado.

---

## 8. Tokens para el código

Propuesta de estructura en `crates/klyntone-ui/src/theme.rs` (reemplaza las constantes
sueltas; se conservan los nombres actuales como alias para no tocar todo de golpe):

```rust
pub mod palette {
    pub const N0: Color32 = Color32::from_rgb(0x10, 0x16, 0x1C);
    pub const N1: Color32 = Color32::from_rgb(0x16, 0x1F, 0x27);
    pub const N2: Color32 = Color32::from_rgb(0x1D, 0x29, 0x34);
    pub const N3: Color32 = Color32::from_rgb(0x25, 0x33, 0x41);
    pub const N4: Color32 = Color32::from_rgb(0x2E, 0x40, 0x52);
    pub const N5: Color32 = Color32::from_rgb(0x37, 0x4D, 0x62);
    pub const N6: Color32 = Color32::from_rgb(0x46, 0x62, 0x7C);
    pub const N7: Color32 = Color32::from_rgb(0x7A, 0x9A, 0xB8);
    pub const N8: Color32 = Color32::from_rgb(0xD1, 0xDC, 0xE6);
    pub const N9: Color32 = Color32::from_rgb(0xEE, 0xF2, 0xF6);

    pub const A300: Color32 = Color32::from_rgb(0x90, 0xCB, 0xDF);
    pub const A400: Color32 = Color32::from_rgb(0x69, 0xB9, 0xD3);
    pub const A500: Color32 = Color32::from_rgb(0x4C, 0xAA, 0xCA);
    pub const A600: Color32 = Color32::from_rgb(0x39, 0x8F, 0xAC);
    pub const A700: Color32 = Color32::from_rgb(0x2E, 0x67, 0x7A);
    pub const A800: Color32 = Color32::from_rgb(0x25, 0x49, 0x56);
    pub const A900: Color32 = Color32::from_rgb(0x1B, 0x30, 0x37);

    pub const SUCCESS: Color32 = Color32::from_rgb(0x78, 0xC8, 0x96);
    pub const WARNING: Color32 = Color32::from_rgb(0xDC, 0x9E, 0x4C);
    pub const DANGER: Color32 = Color32::from_rgb(0xE0, 0x62, 0x62);
    pub const REC: Color32 = Color32::from_rgb(0xE0, 0x56, 0x56);
    pub const SOLO: Color32 = Color32::from_rgb(0xE2, 0xC1, 0x5C);
    pub const MUTE: Color32 = Color32::from_rgb(0x8C, 0x6B, 0xD1);
}
```

Los mapeos a `Visuals` (`widgets.*`, `selection`, `window_corner_radius`) salen de la
tabla de estados de §6. `apply_theme` se reescribe para leer solo de `palette`.

---

## 9. Hoja de ruta

Cada fase termina con capturas antes/después en `docs/screenshots/ui-redesign/` y
con `cargo test --workspace`, `cargo clippy --workspace -- -D warnings` y
`cargo fmt --check`.

Punto de partida medido en el código: hay unos 150 colores escritos a mano fuera de
`theme.rs`. `app.rs` tiene 53, `timeline.rs` 31, `gradient.rs` 12, `video_monitor.rs` 10,
`piano_roll.rs` 7, `screen_keyboard.rs` 6, `eq_editor.rs` 5, `knob.rs` 4, `icons.rs` 2,
`zoom.rs` 1 y `sample_editor.rs` 1. Las constantes de `theme` más usadas son
`TEXT_DIM` (85 usos), `ACCENT_WARM` (19) y `BG_DARKEST` (11).

Para migrar sin romper nada, las constantes actuales de `theme.rs` se mantienen como
alias de `palette` durante toda la migración. Se eliminan al final.

| Fase | Alcance | Archivos principales | Criterio de salida |
| --- | --- | --- | --- |
| **0. Base** | Módulo `palette`, `Visuals` y `Style` nuevos, fuentes embebidas (§4), juego de iconos nuevo (§11, incluido el reemplazo de los 19 actuales), helpers `ui_kit` (botón, chip, cabecera de sección, marco de panel), prueba de contraste (§13). | `theme.rs`, `icons.rs`, `assets/fonts/`, `assets/icons/src/`, `packaging/generate-fonts.sh`, `packaging/generate-ui-icons.sh`, nuevo `ui_kit.rs` en `klyntone-ui` | La app compila y funciona igual; ningún color nuevo fuera de `palette`; tests de contraste en verde; los 19 iconos viejos reemplazados. |
| **1. Chrome** | Barra de menú (§7.1), barra de comandos (§7.2), barra de estado (§7.12). | `app.rs` (`show_menu_bar`, `show_control_bar`, `show_status_bar`, `paint_control_bar_background`) | Captura de la barra de comandos con los grupos y tokens definidos, timecode en mono tabular. |
| **2. Timeline** | Regla (§7.4), cabecera de pista (§7.5), clips (§7.6). | `timeline.rs` (31 colores a migrar), `gradient.rs` | Pista y clip seleccionados se distinguen sin depender del color. |
| **3. Paneles** | Pestañas (§7.7), inspector (§7.8), knobs (§7.9), mezclador (§7.10), estados vacíos (§7.17). | `app.rs` (panel derecho), `knob.rs`, `zoom.rs` | Inspector con secciones, pestañas segmentadas y estado vacío con acción. |
| **4. Overlays** | Ctrl+K (§7.3), ventanas y diálogos (§7.14), notificaciones (§7.16), listas (§7.15). | `app.rs` (`MenuAction`, diálogos existentes), nuevo módulo de paleta de comandos | Ctrl+K abre con búsqueda, navegación por teclado y atajos visibles; menús sin cambios. |
| **5. Editores y ajustes** | Monitor (§7.11), piano roll y editor de muestras (§7.18), configuración inicial y ajustes (§7.19). | `video_monitor.rs`, `piano_roll.rs`, `sample_editor.rs`, `eq_editor.rs`, `screen_keyboard.rs` | Revisión visual completa en 1366×768 y 1920×1080. |

Orden: fase 0 primero (cambia todo el aspecto y es la base del resto). Luego 1 y 2,
que son las zonas más visibles. Las fases 3 a 5 son independientes entre sí y se
pueden hacer en cualquier orden después de la 2.

**Cómo se revisa cada fase**

1. Captura "antes" con el estado actual de la app y un proyecto de ejemplo fijo con
   pistas de audio y clips, como el de `docs/screenshots/ui-modern.png`. Ese proyecto
   estaba en `/tmp`, que ya no existe; en fase 0 se crea uno versionado en
   `docs/ui-redesign/demo.klyntone` para que las capturas sean reproducibles.
2. Implementación de la fase.
3. Captura "después" en la misma escala y en `docs/screenshots/ui-redesign/`.
4. `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`
   y `cargo fmt --all -- --check`, como indica el README.
5. Revisión manual de la lista de §10 para esa fase.

Para capturas automáticas, eframe trae la feature `__screenshot` con la variable
`EFRAME_SCREENSHOT_TO`. Se evalúa su uso en fase 0; si no encaja, las capturas se
toman a mano en la sesión KDE/Wayland.

---

## 10. Criterios de aceptación globales

- Ninguna pantalla usa un color que no esté en `palette`.
- Texto con contraste ≥ 4.5:1; iconos de estado ≥ 3:1.
- Todo control interactivo tiene los seis estados de §6, y el foco por teclado se ve.
- Un solo botón primario por pantalla.
- Ningún estado se comunica solo por color: siempre hay icono o texto.
- Las cifras que cambian durante la reproducción no se mueven de ancho.
- En 1366×768 la barra de comandos entra completa sin recortes.
- Toda acción con icono reconocible (§11.5) lo muestra; ningún botón de barra queda
  solo con texto sin motivo.
- Todos los iconos de una misma barra tienen el mismo tamaño y estilo de trazo (§11.2).
- Ningún icono usa glifo relleno, salvo el punto de grabación (§11.2).
- Cada icono pasa los gates del MCP de Inkscape (§11.6) antes de exportarse.
- Los iconos de 16 px son versiones redibujadas, no reducciones (§11.4).

---

## 11. Iconografía

Estado actual: hay 19 iconos en `assets/icons/*.svg` con estilos mezclados. Algunos son
glifos rellenos (`play`), otros mezclan relleno y trazo (`snap`), y los PNG se usan a
15–16px sin control de alineación. Además, 83 botones de `app.rs` son solo texto, y
muchos de ellos tienen un icono claro en el lenguaje de un editor de audio.

### 11.1 Cuándo usar icono
Regla: si una acción tiene un icono reconocible, se muestra con icono.

- **Barras, toolbars y cabeceras de pista:** icono siempre. Si la acción no es evidente,
  icono más texto corto (`Importar audio`). Icono solo solo si tiene tooltip con nombre
  y atajo, y entrada en Ctrl+K.
- **Diálogos y formularios:** texto siempre. El icono puede acompañar, pero no reemplaza
  el texto de `Guardar`, `Cancelar`, `Instalar todo lo que falta`.
- **Menús desplegables:** icono a la izquierda en cada item, con columna fija de 20px
  aunque no todos los items tengan icono, para que los textos queden alineados.
- **Estados binarios** (mute, solo, snap, armado): el icono no cambia de dibujo; cambia
  de color y de fondo (§11.2).

### 11.2 Estilo
- **Trazo único:** 1.5px a 24 px de grid, extremos y uniones redondeados.
- **Sin glifos rellenos** en la barra de herramientas. Excepción aprobada: el punto
  de grabación es un círculo relleno, porque es la convención universal.
- **Radios:** 2px en esquinas internas, 1px en pequeños detalles.
- **Sin degradados** dentro de los iconos. El degradado queda solo en el logo.
- **Estado activo:** fondo `a-700` a 60 % detrás del icono, icono en `a-300`.

### 11.3 Grid, keylines y alineación óptica
- **Lienzo:** 24 × 24. **Área útil:** 20 × 20 con margen de 2px.
- **Keylines** (guías de referencia): círculo de 20px, cuadrado de 18px, rectángulo
  vertical de 16 × 20, rectángulo horizontal de 20 × 16.
- **Compensación óptica:** los triángulos (play, desplegables) se desplazan 1px hacia la
  derecha o la dirección que apuntan para que su peso visual sea igual al de un
  cuadrado. Los círculos sobrepasan 0.5px el keyline. Las flechas tienen la punta
  dentro de la guía, no el cuerpo.
- **Versiones de 16px:** no se escalan desde la de 24. Se redibujan con trazo de 1.25px
  y área útil de 14 × 14, para que el trazo no quede borroso.
- **Píxel:** en 16 y 20px, las líneas de 1px caen en x.5 o y.5 para que no se difuminen.
  Las de 2px caen en enteros.
- **Dentro del botón:** el icono se centra por su área útil, no por su bounding box.
  Un icono de 20px dentro de un botón de 26px deja 3px a cada lado.
- **Con texto:** el icono se alinea al centro vertical de la altura de x del texto, con
  6px de separación.
- **Filas y barras:** todos los iconos de una misma barra usan el mismo tamaño (16 o 20).
  No se mezclan.

### 11.4 Tamaños de exportación

| Uso | Tamaño | Fuente |
| --- | --- | --- |
| Menús, listas, filas de pista | 16 px | versión de 16 px |
| Barra de comandos, toolbars, cabeceras | 20 px | versión de 24 px |
| Diálogos, tarjetas, estados vacíos | 24 px y 32 px | versión de 24 px |
| Pantallas Retina / HiDPI | 2× de cada anterior | misma fuente |

Los PNG se generan en `assets/icons/png/<tamaño>/`. Los SVG maestros viven en
`assets/icons/src/`.

### 11.5 Inventario propuesto de acciones con icono

Esta lista sale de los botones de texto de `app.rs`. Algunos ítems dependen de decisiones
de diseño y se marcan.

| Acción (texto actual) | Icono propuesto | Dónde aparece hoy |
| --- | --- | --- |
| Nuevo proyecto | file-plus | Archivo |
| Abrir… | folder-open | Archivo |
| Guardar | save | Archivo |
| Guardar como… | save-as | Archivo |
| Recuperar autosave | history-restore | Archivo |
| Importar audio… | audio-import | Archivo |
| Importar video… | film-import | Archivo |
| Exportar audio… | audio-export | Archivo |
| Exportar video… | film-export | Archivo |
| Salir | log-out | Archivo |
| Deshacer / Rehacer | undo / redo | Editar |
| Dividir en el playhead | scissors | Editar, clip |
| Eliminar clip / Eliminar / Eliminar clip MIDI / Quitar | trash | clip, pista |
| Añadir pista (audio, instrumento, video, bus) | track-add con variante | Pista |
| Añadir clip MIDI | midi-clip | Pista |
| Editor de muestra… / Abrir piano roll / Editor | waveform-edit, piano | clip |
| Ajustar zoom a la ventana | fit-width | Ver |
| Mostrar teclado en pantalla | keyboard | Ver |
| Ajustes… | settings | Ayuda, menú |
| Comprobar dependencias… | shield-check | Ayuda |
| Plugins recomendados… | puzzle | Ayuda |
| Puente Windows VST… | plug-bridge | Ayuda |
| Acerca de Klyntone | info | Ayuda |
| Renderizar VSTi a audio | waveform-down | pista instrumento |
| Subir / Bajar (↑ ↓) | chevron-up / chevron-down | orden de plugins |
| Reset | rotate-ccw | parámetros |
| Abrir / Crear automatización | curve | parámetros |
| Guardar preset / Cargar preset | preset-save / preset-load | presets |
| Instalar / Descargar / Instalar todo | download | catálogo |
| Abrir carpeta | folder | catálogo |
| Página | external-link | catálogo |
| Copiar comando | copy | dependencias |
| Volver a comprobar | refresh | dependencias |
| − / + (botones pequeños) | minus / plus | zoom, pistas |

Decisiones pendientes de confirmar antes de dibujar:

- Los botones `A` (en `app.rs`, líneas 4644 y 4664) no dicen qué hacen. No tienen
  icono hasta que se confirme su función.
- Los botones que dicen "Más tarde", "No volver a mostrar" o "Cancelar" quedan con texto.

### 11.6 Generación con el MCP de Inkscape

El MCP de Inkscape transforma archivos existentes; no dibuja desde cero (así lo indica
su documentación). El flujo se divide así:

1. **Geometría base:** se escribe el SVG de 24 × 24 en `assets/icons/src/<nombre>.svg`
   siguiendo §11.2 y §11.3. Es el único paso manual.
2. **Procesado con el MCP** (`inkscape`):
   - `object_arrange` para centrar el dibujo en el lienzo.
   - `path_convert` con `kind=stroke-to-path` para que el trazo no dependa del renderizador.
   - `object_style` para fijar el color base a blanco, de modo que el color final lo
     aplique la app.
   - `svg_optimize` para limpiar el archivo.
3. **Gates de calidad** (todos deben pasar antes de exportar):
   - `svg_validate` con `operation=validate` y `operation=viewbox` sin errores.
   - `object_query` para confirmar que el bounding box está dentro del área útil de
     20 × 20 (márgenes de 2px).
   - `svg_analyze` con `operation=quality` ≥ 95.
4. **Revisión visual:** `export_preview` devuelve la imagen para revisar el resultado.
5. **Exportación:** `export_file` para cada tamaño de §11.4. Los 16 px salen de la versión
   redibujada, no de una reducción.
6. **Script reproducible:** los pasos 2 a 5 se documentan en
   `packaging/generate-ui-icons.sh`, como `generate-icons.sh`, para que los PNG se
   regeneren desde las fuentes.

### 11.7 Criterios por icono
- Alineado al keyline correcto (círculo, cuadrado, rectángulo vertical u horizontal).
- Mismo peso visual que sus vecinos en la misma barra (revisión con `export_preview`).
- Sin píxeles borrosos en 16 px (revisión en captura a 100 %).
- Presente en los seis estados de §6 con los colores de §11.2.

### 11.8 Migración de los iconos actuales
Los 19 iconos actuales se reemplazan por el juego nuevo en la fase 0, junto con las
fuentes. Así, las fases 1 a 5 ya usan el juego final. La migración incluye eliminar los
PNG viejos en `assets/icons/png/` y ajustar `icons.rs` para cargar la nueva ruta.

## 12. Riesgos

| Riesgo | Mitigación |
| --- | --- |
| Peso de las fuentes en el binario | Se mide el tamaño de las instancias en fase 0. Si el total es alto, se descarta el peso 500 de Inter (queda 400 y 600). |
| egui no aplica bien los ejes de fuentes variables | Se usan instancias estáticas (§4); no se depende de ejes variables. |
| Sombras de popups sin soporte nativo por widget | Se dibujan con `Painter` solo en popups y ventanas flotantes; se revisa el costo con varias ventanas abiertas. |
| Ventanas de plugins nativas | No se rediseñan; solo se controla el marco de Klyntone alrededor. |
| Cambios de color que afecten la lectura de la timeline | Las fases 1 y 2 se revisan con el proyecto de ejemplo antes de seguir. |
| Migración larga con dos sistemas de color | Alias temporales de `theme.rs` hasta la fase 5 (§9). |
| Comportamiento distinto en Wayland y X11 | Se prueba en la sesión KDE/Wayland actual y, si es posible, en X11. |

## 13. Verificación automática

Se agregan pruebas en `theme.rs` que fallan si cambia la paleta de forma que rompa
los contrastes aprobados:

- `n9` sobre `n0`, `n9` sobre `n1`, `n7` sobre `n2` y `n7` sobre `n0` ≥ 4.5:1.
- `a-500` sobre `n0` y `n0` sobre `a-500` ≥ 4.5:1.
- `n0` sobre cada uno de los seis colores de pista ≥ 4.5:1 (el mínimo medido es 6.3:1).
- Estados de §6: el color de foco (`a-400`) sobre `n2` ≥ 3:1 (medido: 6.7:1).

Esto deja documentado en código los valores de §3.4 y evita que una regla visual se
rompa sin querer.

## 14. Estado de ejecución

**Fecha de cierre:** 2026-12-01. Plan implementado sin rediseñar fases; esta sección
solo registra el estado y la evidencia.

### Fases completadas

| Fase | Estado | Alcance cerrado |
| --- | --- | --- |
| 0A | Completada | `palette`, `Visuals`/`Style`, fuentes Inter y JetBrains Mono embebidas, `ui_kit` y tests de contraste (§13). |
| 0B | Completada | Juego de iconos nuevo: 59 pares `assets/icons/src/{24,16}`, export a `png/{16,20,24,32}`, `icons.rs` migrado. Los 19 SVG/PNG viejos se eliminaron. |
| 1 | Completada | Barra de menú, barra de comandos y barra de estado con tokens de §7.1, §7.2 y §7.12. |
| 2 | Completada | Regla, cabeceras de pista y clips de §7.4–§7.6 en `timeline.rs` y `gradient.rs`. |
| 3 | Completada | Pestañas, inspector, knobs, mezclador y estados vacíos de §7.7–§7.10 y §7.17. |
| 4 | Completada | Ctrl+K, ventanas/diálogos, notificaciones y listas de §7.3 y §7.14–§7.16. |
| 5A | Completada | Monitor de vídeo, piano roll y editor de muestras de §7.11 y §7.18. |
| 5B | Completada | Configuración inicial, ajustes, EQ y teclado en pantalla de §7.19. |

### Evidencia automática

- `cargo fmt --all -- --check`: OK, sin diffs.
- `cargo test --workspace`: OK. 503 pruebas de unidad/integración pasaron, 0 fallos
  (7 ignoradas por requerir plugins o entorno externo).
- `cargo clippy --workspace --all-targets -- -D warnings`: OK, sin warnings.
- `bash -n` sobre `packaging/generate-ui-icons.sh`, `packaging/generate-fonts.sh`,
  `packaging/generate-icons.sh`, `scripts/install-user.sh`,
  `packaging/build-appimage.sh`: OK.
- Iconos: las 59 entradas de `IconSet` resuelven a rutas existentes en
  `assets/icons/png/32/` y tienen maestro en `src/24` y `src/16`.
  `packaging/generate-ui-icons.sh` no genera ni sobrescribe el logo; solo escribe
  `png/{16,20,24,32}/`. `assets/icons/png/logo.png` y `assets/icons/logo.svg`
  quedan intactos.
- `scripts/build-icons.sh` quedó como redirección a `packaging/generate-ui-icons.sh`
  para no volver a crear PNG planos que rompan `icons.rs`.

### Auditoría de color

- Todo color de UI vive en `theme::palette`. Los alias legacy de `theme.rs`
  (`BG_PANEL`, `TEXT_DIM`, `ACCENT`, …) se conservan y compilan.
- Se migraron a tokens los estados de dependencias (éxito/peligro/aviso), el hover
  de iconos, la sombra de ventanas y el degradado de la barra de comandos.
- Quedan únicamente derivaciones de alfa sobre colores ya existentes
  (`Color32::from_rgba_unmultiplied(color.r(), …)`) en helpers de `timeline`,
  `gradient`, `piano_roll`, `sample_editor`, `eq_editor`, `ui_kit` y `app.rs`.
  No son colores nuevos y cambiarlas alteraría el comportamiento de mezcla.
- No se tocaron colores dinámicos de proyectos, pistas, clips ni plugins.

### Revisión visual

Se capturó la app real en KDE/Wayland con un config temporal, sin tocar
`~/.config/klyntone`. Capturas 1363×873:

- [`main-before.png`](screenshots/ui-redesign/main-before.png) y
  [`main-after.png`](screenshots/ui-redesign/main-after.png).
- [`sample-editor-before.png`](screenshots/ui-redesign/sample-editor-before.png) y
  [`sample-editor-after.png`](screenshots/ui-redesign/sample-editor-after.png).

Defectos encontrados y corregidos:

- El footer "Añadir pista" se pintaba sobre el timeline y recortaba la primera pista.
- Con el dock abierto, el viewport de pistas no dejaba una pista completa visible.
- El piano roll del demo abría en C2 con las notas C4–C5 fuera de vista.
- El hint del timecode se recortaba y pisaba la regla.
- Las etiquetas C4/C6 del teclado virtual se cortaban en el borde inferior.
- La segunda fila del toolbar del piano roll mezclaba alturas de botón.

### Pendientes

- Opcional cosmético: al pie del timeline se asoma la punta de la segunda pista
  (~10 px) como affordance de scroll. Es intencional en una lista desplazable; se
  puede recortar si se prefiere una captura más limpia.
- La fila "Pan" del Inspector queda al borde del `ScrollArea`; se desplaza, no es
  un recorte de layout.

No se hizo commit de estos cambios.
