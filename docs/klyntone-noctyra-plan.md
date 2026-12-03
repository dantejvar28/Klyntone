# Plan — Klyntone NOCTYRA (sintetizador inspirado en el Yamaha CS-80)

**Estado:** implementado hasta v0.2.0 (DSP, editor shell, 28 presets y
empaquetado). Ver §11 para la evidencia de QA.

**Nombre:** Klyntone NOCTYRA. No usar “CS-80 V” ni logos de Yamaha/Arturia:
“CS-80 V” es el nombre comercial de Arturia. El plugin se describe como
“inspirado en el Yamaha CS-80”; el sonido se modela con DSP propio, sin samples
de la película ni presets de terceros.

---

## 1. ¿Es posible?

Sí. El CS-80 es un sintetizador analógico con una arquitectura bien documentada:
8 voces, dos VCO por voz, ruido, sub-oscilador, ring modulator, HPF y LPF de
12 dB/octava, dos ADSR, aftertouch polifónico, ribbon controller, chorus y
tremolo. Todo eso se puede modelar en Rust con `nice-plug`, el mismo stack del
plugin de orquesta.

Lo que no es realista es prometer una copia 1:1 del Arturia CS-80 V. Ese producto
tiene años de modelado, presets y una UI propietaria. Nuestro objetivo es un
**instrumento propio con el carácter del CS-80** y presets originales inspirados
en el sonido Blade Runner.

---

## 2. Objetivo sonoro

Conseguir que estos gestos suenen a CS-80:

- Pad de sierras detunadas, ataque lento, filtro que abre con aftertouch.
- Brass poly con “bloom” y vibrato por presión.
- Cuerdas y coros con chorus/tremolo amplios.
- Leads con ribbon, portamento y vibrato.
- Campanas, arpas y texturas cinematográficas.
- Presets originales tipo “Blade Pad”, “Rain Brass”, “Memory Strings”,
  “Tears in Rain” (nombre a revisar por trademark), “Spinner Lead”, etc.

No se incluyen samples de la película ni melodías con copyright.

---

## 3. Arquitectura DSP

### 3.1 Voz (8 voces)

Cada voz:

- **VCO A y VCO B**: sierra, cuadrada, pulso con PWM y triángulo. Osciladores
  con PolyBLEP/anti-aliasing, drift analógico lento y desafinación por voz.
- **Sub-oscilador**: una octava abajo, nivel independiente.
- **Ruido**: blanco/rosa con nivel.
- **Ring modulator**: VCO A × VCO B, nivel independiente.
- **Mezclador**: niveles A, B, sub, ruido, ring.
- **HPF**: 12 dB/octava, cutoff y resonancia.
- **LPF**: 12 dB/octava, cutoff y resonancia; saturación no lineal suave para
  acercarse al diodo del CS-80.
- **VCA**: ADSR propio.
- **Envelope de filtro**: ADSR + `IL` (initial level) y `AL` (attack level), como
  el panel original.
- **Aftertouch polifónico**: presión por voz → cutoff, VCA, vibrato y brillo.
- **Velocity**: sensibilidad inicial por voz.

### 3.2 Global

- **Ribbon controller**: pitch continuo asignable (pitch, cutoff, vibrato).
- **Portamento/glide**: tiempo o rate, con modo poly/legato.
- **Pitch bend** y **mod wheel**.
- **Chorus/tremolo** estéreo.
- **Brilliance** (ajuste de agudos) y **presence**.
- **Master gain** y medidores L/R.
- **Voice LEDs** de 8 voces y voice stealing visual.
- **Modo dual/split** (canal I/II) en la v1: dos capas o split con balance,
  transposición y rango de teclado.

### 3.3 Calidad y CPU

- Oversampling 2× por defecto en filtros no lineales; 4× opcional para render
  offline.
- 8 voces × 2 VCO + sub + ruido + 2 filtros: objetivo < 8–10 % de un núcleo
  moderno a 48 kHz.
- Sin allocaciones en el hilo de audio. Buffers preparados en `prepare()`.
- Denormals y NaN sanitizados.

---

## 4. UI

**Concepto:** consola synthwave/outrun con luces Blade Runner y paleta de
Klyntone. No es una copia del panel de Arturia.

- Fondo azul-violeta profundo, paneles oscuros translúcidos con bordes neón
  cian/magenta y glow suave.
- Acentos cian `#22D3EE`/`A500`, magenta `#C04CF0`, rosa `#FF5CA8` y ámbar
  `#DC9E4C` para aftertouch/velocity/warning.
- Escena de sol magenta y ciudad abstracta detrás del panel central, a baja
  opacidad.
- Panel de dos VCO a la izquierda, filtros HPF/LPF al centro, envelopes y VCA a
  la derecha.
- Ribbon horizontal debajo, con estela luminosa.
- 8 LEDs de voces y barras de aftertouch por voz.
- Chorus/tremolo, brilliance y master a la derecha.
- Navegador de presets en el header, con categorías (Pad, Brass, Strings, Keys,
  Lead, FX).
- Teclado de audición de 2 octavas con degradado cian→rosa, igual que en
  Klyntone Orchestra.
- Layout responsive con los mismos breakpoints del plugin de orquesta.
- Tipografía: Inter para UI, JetBrains Mono para datos y una serif de display
  para el wordmark.

---

## 5. Stack técnico

- **Formato:** VST3 con `nice-plug` 0.4.2.
- **UI:** `nice-plug-egui` 0.6.0 + egui 0.37.
- **DSP:** Rust puro. Sin dependencias de audio externas para el motor.
- **Persistencia:** parámetros estables y estado del preset.
- **Empaquetado:** reutilizar el flujo de Klyntone Orchestra (`bundle-linux.sh`,
  `install-user.sh`, PKGBUILD, AppImage).
- **Código compartido:** extraer de Klyntone Orchestra un pequeño crate
  `plugins/common` con tema, widgets y helpers de ventana. No duplicar la paleta.

---

## 6. Fases

| Fase | Entrega | Tiempo |
| --- | --- | --- |
| 0. Investigación | Confirmar arquitectura CS-80, mapa de parámetros, elección de filtro y lista de presets. | 3–5 días |
| 1. Núcleo DSP | 8 voces, VCO A/B, sub, ruido, mezclador, HPF/LPF, ADSR, voice allocation. Tests offline. | 2–3 semanas |
| 2. Carácter CS-80 | Aftertouch polifónico, ribbon, ring mod, drift, chorus/tremolo, saturación, oversampling. | 2 semanas |
| 3. UI | Panel, ribbon, LEDs, presets, teclado de audición, responsive. | 2 semanas |
| 4. Presets y sonido | 20–30 presets originales inspirados en Blade Runner, ajuste A/B con referencias. | 1–2 semanas |
| 5. Empaquetado y QA | VST3, instalador, PKGBUILD/AppImage, CPU, tests de regresión. | 1 semana |

Total realista: **8–10 semanas**. La fase 1 es la más importante; si el filtro y
los oscilladores no convencen, no tiene sentido pulir la UI.

---

## 7. Pruebas y criterios de aceptación

- **Osciladores:** frecuencia correcta en 8 octavas, formas de onda sin aliasing
  audible, drift dentro de rango.
- **Filtros:** respuesta HPF/LPF, resonancia estable, auto-oscilación controlada,
  saturación sin NaN.
- **Envelopes:** tiempos medidos contra los valores del panel (ataque, decay,
  sustain, release).
- **Voces:** 8 voces, robo de voz determinista, liberación correcta.
- **Aftertouch/ribbon:** respuesta por voz y suavizado sin zipper noise.
- **Presets:** cada preset carga y renderiza sin clipping; 30 s de audio sin
  glitches.
- **CPU:** 8 voces a 48 kHz por debajo del objetivo.
- **UI:** usable a 1100×700 y en modo compacto; medidores y LEDs en tiempo real.
- **Formato:** carga en Klyntone, Reaper y Ardour; estado guardado/restaurado.

---

## 8. Riesgos

| Riesgo | Mitigación |
| --- | --- |
| El filtro CS-80 es difícil de clonar | Modelo SVF 12 dB con saturación y comparación auditiva; no prometer 1:1. |
| CPU alta con 8 voces y oversampling | Perfilado desde fase 1; modo eco y 2× por defecto. |
| Aftertouch polifónico en DAWs | Soporte MIDI poly AT + MPE; fallback a channel AT. |
| Nombres/marcas | “Klyntone NOCTYRA”, inspirado en CS-80; sin logos ni presets de Arturia/Yamaha. |
| Referencias de audio | Usar grabaciones propias o material con permiso; analizar, no samplear. |
| UI copiada | Diseño original; el panel CS-80 solo inspira la distribución. |

---

## 9. Decisiones aprobadas

1. **Nombre:** Klyntone NOCTYRA.
2. **Fidelidad:** la mayor cercanía posible al CS-80; el modelado es el objetivo
   principal, no el costo de CPU.
3. **Oversampling:** 2× por defecto y 4× opcional.
4. **UI:** consola vintage oscura con luces Blade Runner, integrada a la estética
   de Klyntone.
5. **Presets:** 20–30 originales en la v1.
6. **Aftertouch/MPE:** requisito de la v1.
7. **Dual/split:** incluido en la v1.
8. **Mockup obligatorio:** el desarrollo del DSP no arranca hasta aprobar el
   mockup de `plugins/klyntone-noctyra/design/`.

---

## 10. Mockup

Mockup de alta fidelidad para aprobar antes de implementar el DSP. Está en
[`plugins/klyntone-noctyra/design/`](../plugins/klyntone-noctyra/design/):

![Mockup Klyntone NOCTYRA synthwave](../plugins/klyntone-noctyra/design/mockup-neon.png)

La especificación de zonas, colores, tipografía y estados está en
[`design/README.md`](../plugins/klyntone-noctyra/design/README.md). Quedan como
alternativas [`mockup-cyberpunk.png`](../plugins/klyntone-noctyra/design/mockup-cyberpunk.png)
y [`mockup-vintage.png`](../plugins/klyntone-noctyra/design/mockup-vintage.png).

Puntos a revisar antes de aprobar:

- Distribución de VCO A/B, mixer, HPF/LPF, Filter Env y VCA Env.
- Ribbon y las 8 barras de aftertouch por voz.
- Header con `LAYER I/II`, `AT · MPE`, voces y CPU.
- Estética cyberpunk/Blade Runner integrada a la paleta de Klyntone.
- Teclado de audición de 2 octavas y wheels.
- Nombres de presets y categorías.

Mockup aprobado; el núcleo DSP se implementó y validó en v0.2.0 (ver §11).

---

## 11. Estado de ejecución

**Versión validada:** `klyntone-noctyra` **0.2.0** (workspace independiente en
`plugins/klyntone-noctyra/`). Fecha de la corrida: 2026-12-03.

### 11.1 Evidencia automatizada

Comandos ejecutados desde `plugins/klyntone-noctyra/` (workspace propio):

| Comando | Resultado |
| --- | --- |
| `cargo fmt --all -- --check` | ✅ sin diferencias (plugin y workspace raíz) |
| `cargo test --release` | ✅ **73 tests unitarios + 3 de integración**, 0 fallos, 1 ignorado (`render_design_snapshot`) |
| `cargo test --release` (workspace raíz) | ✅ suite del host completa, 0 fallos (1 ignorado) |
| `cargo build --release --locked` | ✅ `target/release/libklyntone_noctyra.so` |
| `./scripts/bundle-linux.sh` | ✅ `target/bundles/Klyntone Noctyra.vst3` (9.2 MiB) |
| `cargo run -p klyntone-plugin --bin klyntone-vst3-probe -- …` | ✅ `OK` |

El probe reporta `name = Klyntone Noctyra`, `vendor = Klyntone`,
`version = 0.2.0`, categoría `Instrument|Synth`, 0 entradas / 1 salida estéreo,
MIDI in, editor `1100x700`, latencia 0 antes de activar y estado guardado
(2459 bytes). El probe no envía notas MIDI, por eso su `output peak` es 0.0; la
evidencia de audio es el render offline de §11.2.

### 11.2 Render por preset

Nuevo test de integración `tests/preset_render.rs`. Carga el
`presets/presets.json` real, aplica los **92 valores nativos** de cada preset a
`NoctyraParams` por el mismo camino que el editor
(`preview_normalized` → `_internal_set_normalized_value`), dispara el acorde
**C3/E3/G3/C4 (48/52/55/60)** y renderiza **2 s estéreo a 48 kHz** por preset
(bloques de 512 frames, 2× oversampling por defecto).

Resultado de los 28 presets:

- **28/28 audibles**: peak entre **0.164** y **0.349**, RMS entre **0.032** y
  **0.113**.
- **0 muestras NaN/Inf**; **0 clipping** (todos por debajo de 1.0; margen
  mínimo ≈ 9.1 dB, peak máximo 0.349).
- **92/92 IDs** de cada preset existen en `NoctyraParams::param_map()`; ningún
  ID huérfano.
- 28 presets completos, categorías Pad/Brass/Strings/Keys/Lead/FX.

### 11.3 Dual/split y Layer II

El banco tiene **4 presets multicapa**:

| Preset | Modo | Aislamiento probado | Peak Layer II |
| --- | --- | --- | --- |
| Chromatic Fog | Dual (1) | balance = 1.0, acorde C3–C4 | 0.1117 |
| Twin Blade | Dual (1) | balance = 1.0, acorde C3–C4 | 0.2461 |
| Ember Lead | Dual (1) | balance = 1.0, acorde C3–C4 | 0.3359 |
| Nocturne Split | Split (2) | nota 67 (> split point 60) | 0.0828 |

En los tres duales se asignan 4 voces de Layer II para el acorde; en el split,
la nota alta se enruta exclusivamente a Layer II. Todos producen audio finito y
sin clipping. El test también verifica que Layer I sigue sonando (balance 0.0)
y que el patch de Layer II es independiente.

### 11.4 CPU (8 voces, 48 kHz, un núcleo)

Medición actual del test `cpu_profile_eight_voices_at_48k` (parche sostenido,
1 s de audio por factor), coherente con la tabla de referencia del README:

| Oversampling | CPU medida | Objetivo del plan |
| --- | --- | --- |
| 1× | **6.18 %** | < 8–10 % |
| 2× (default) | **11.68 %** | — |
| 4× | **23.19 %** | realtime (< 100 %) |

### 11.5 Empaquetado

- `scripts/bundle-linux.sh` arma el bundle VST3 sin `cargo-nice-plug` y valida
  los símbolos `GetPluginFactory` / `ModuleEntry` / `ModuleExit`.
- `PKGBUILD` instala Orchestra y NOCTYRA en `/usr/lib/vst3/`.
- `packaging/build-appimage.sh` incluye ambos bundles y el helper
  `install-vst3.sh`; `bash -n` pasa.
- No se instaló nada en `~/.vst3` ni se tocó `~/.config`.

### 11.6 Pendientes reales

1. **AppImage completo:** `appimagetool` no está instalado en la máquina; el
   script genera el AppDir pero no el `.AppImage`.
2. **`makepkg` completo:** `makepkg` existe, pero no se ejecutó el build del
   paquete Arch (requiere dependencias/red y valida el PKGBUILD de punta a punta).
3. **QA visual manual:** falta abrir el editor y revisar skyline, glow, teclado,
   ribbon y estados hover/active a 1100×700 y 700×500 en un host real.
4. **Carga en DAW:** validar el bundle en Klyntone, Reaper y Ardour (carga,
   guardado/restauración de estado, aftertouch/MPE real).
5. **Escucha crítica A/B:** el render automático prueba estabilidad y niveles,
   no el carácter CS-80; falta la evaluación auditiva de los 28 presets.
6. **Estrés de 30 s por preset** (§7): el test actual cubre 2 s; ampliar a 30 s
   queda como regresión opcional más lenta.
7. **Capa II en la UI:** el DSP y el banco la usan, pero el panel v0.2 solo
   dibuja Layer I (limitación documentada en el README).
