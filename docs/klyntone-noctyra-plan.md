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
- **Reverb 80s**: Plate, Hall y Gated con pre-delay, decay, damping, width y
  mezcla. Debe sonar a Lexicon/AMS de la época, no a un reverb genérico.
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
- Chorus/tremolo, reverb 80s, brilliance y master a la derecha.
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
| 2. Carácter CS-80 | Aftertouch polifónico, ribbon, ring mod, drift, chorus/tremolo, reverb 80s, saturación, oversampling. | 2 semanas |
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

**Versión validada:** `klyntone-noctyra` **0.5.0** (workspace independiente en
`plugins/klyntone-noctyra/`). Fecha de la corrida: 2026-12-04.

### 11.1 Evidencia automatizada

| Comando | Resultado |
| --- | --- |
| `cargo fmt --all -- --check` | ✅ sin diferencias |
| `cargo test --release` | ✅ **137 tests unitarios + 3 de integración**, 0 fallos; 3 QA ignorados por defecto (`render_design_snapshot`, `render_audition_wavs`, `cpu_profile_atomic_brass_eight_notes`) |
| `cargo build --release --locked` | ✅ `libklyntone_noctyra.so` |
| `./scripts/bundle-linux.sh` | ✅ `Klyntone Noctyra.vst3` (bundle v0.5.0) |
| `klyntone-vst3-probe` | ✅ `0.5.0`, `Instrument|Synth`, 0 in / 2 out, MIDI, editor 1100×700 |

Los tests de CPU son sensibles a la carga de la máquina; las cifras de §11.4 se
midieron en una corrida aislada.

### 11.2 Render por preset y audiciones

`tests/preset_render.rs` carga el banco real, aplica los **132 valores nativos**
por el mismo camino que el editor (`preview_normalized` +
`_internal_set_normalized_value`), toca C3/E3/G3/C4 y renderiza 2 s estéreo a
48 kHz por preset.

- **50/50 presets** con **132/132 IDs** cada uno, todos mapeados a
  `NoctyraParams::param_map()`.
- **50/50** renderizan audio finito, audible y sin clipping (peak ≤ 1.0).
- **6 presets de arpegio** (`arp_on=true`) y **20 con reverb 80s**
  (`reverb_on=true`).
- Capas: 46 single, 3 dual, 1 split.
- Categorías: 13 Pad · 10 Brass · 6 Strings · 5 Keys · 4 Lead · 6 Arp · 6 FX.

`tests/render_presets.rs` genera además **seis audiciones de 15 s** en
`renders/` (WAV PCM 16-bit, 48 kHz, estéreo, sin samples):

| Render | Preset | Peak | RMS |
| --- | --- | ---: | ---: |
| `41_atomic_brass.wav` | Atomic Brass | −6.96 dBFS (0.449) | −20.30 dBFS |
| `42_basalt_brass.wav` | Basalt Brass | −8.45 dBFS (0.378) | −20.86 dBFS |
| `43_carbon_fanfare.wav` | Carbon Fanfare | −8.36 dBFS (0.382) | −19.14 dBFS |
| `45_aether_bloom.wav` | Aether Bloom | −11.74 dBFS (0.259) | −26.15 dBFS |
| `49_signal_ash.wav` | Signal Ash | −8.89 dBFS (0.359) | −22.85 dBFS |
| `31_circuit_ladder_arp.wav` | Circuit Ladder (arp) | −14.34 dBFS (0.192) | −25.72 dBFS |

Los seis tienen peak ≤ 1.0 y cero samples no finitos. El detalle, la tabla
completa y las instrucciones de escucha están en
`plugins/klyntone-noctyra/renders/README.md`.

### 11.3 Arpegiador y reverb

- Arpegiador sample-accurate: Up/Down/UpDown/DownUp/Random/AsPlayed, rates
  1/4–1/32, octavas 1–4, gate, swing, latch, tempo del host y MPE.
- Reverb 80s: FDN estéreo de 8 líneas con Plate, Hall y Gated, pre-delay,
  decay, damping, width y modulación; sin allocs en audio.
- UI: chip/popover `ARP` y `REVERB 80s`, panel responsive y captura en
  `plugins/klyntone-noctyra/design/editor-real.png`.

### 11.4 CPU (Atomic Brass, 8 notas × 5 unison, 2×, LPF24)

Medición aislada a 48 kHz, bloque 512, una sesión de 5 s por pasada, tres
pasadas, contando un núcleo como 100 %:

| Métrica | CPU |
| --- | ---: |
| Mejor pasada | **47.38 %** |
| Mediana | **47.76 %** |
| Peor pasada | **49.37 %** |

Queda por debajo del umbral de riesgo del 90 %. El caso sigue siendo realtime
(< 100 %). La cifra anterior de ≈84 % correspondía a un parche de estrés con
más modulación y no al preset Atomic Brass real.

### 11.5 Empaquetado

- `scripts/bundle-linux.sh` genera el VST3 v0.5.0 y valida los símbolos.
- `PKGBUILD` instala Orchestra y NOCTYRA en `/usr/lib/vst3/`.
- `packaging/build-appimage.sh` incluye ambos bundles y `install-vst3.sh`.
- `scripts/install-user.sh` instala ambos en `~/.vst3`.
- `makepkg --printsrcinfo` y las simulaciones de `package()`/AppDir pasan.

### 11.6 Pendientes reales

1. **AppImage completo:** `appimagetool` no está instalado; el AppDir sí está
   validado.
2. **`makepkg` completo:** falta generar el `.pkg.tar.zst` final en un entorno
   con dependencias/red.
3. **QA manual en DAW:** cargar NOCTYRA en Klyntone, Reaper y Ardour; revisar
   MPE/aftertouch real, guardado de estado y los 50 presets a oído.
4. **Escucha de los renders:** los seis WAV de `renders/` están listos; falta
   la confirmación auditiva humana del pack cinematográfico y del arp.
5. **Commit:** los cambios siguen sin commit.

No se hizo commit de estos cambios.
