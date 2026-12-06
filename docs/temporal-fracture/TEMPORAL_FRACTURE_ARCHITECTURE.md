# Fracture — Arquitectura (v2 target)

**Producto:** Klyntone Fracture  
**Tipo:** sintetizador cinematográfico autónomo, 100 % DSP, sin samples  
**Formato primario:** VST3 (nice-plug 0.4.2)  
**UI:** nice-plug-egui 0.6.0 + egui 0.37 + `klyntone-plugin-common`  
**Workspace:** `plugins/klyntone-fracture`, workspace Cargo independiente  
**Estado del documento:** arquitectura objetivo v2 (Cinematic Temporal Distortion); v0.2.1 implementada como baseline  
**Contrato de parámetros:** v2, 144 IDs estables (baseline v0.2.1: 133)  
**Schema de presets:** v2 (`klyntone.fracture.presets`, `version: 2`)  
**Identidad de producto:** Cinematic Temporal Distortion  

**Documentos autoritativos de identidad:**

- [TEMPORAL_FRACTURE_SONIC_IDENTITY.md](./TEMPORAL_FRACTURE_SONIC_IDENTITY.md)
- [TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md](./TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md)

---

## v2 Sonic Identity Redesign

Este bloque define el estado del documento y separa con claridad **objetivo** de
**baseline**. Todo lo que sigue, salvo las secciones marcadas como
“baseline v0.2.1”, describe la arquitectura objetivo v2.

### Estado

| Campo | Valor |
| --- | --- |
| Identidad objetivo | Cinematic Temporal Distortion |
| Estado de la arquitectura | Objetivo v2, previa a implementación |
| Implementación de referencia | v0.2.1, commit `814f645` |
| Rol de v0.2.1 | Baseline de comparación y compatibilidad, **no** el target |
| Contrato de parámetros target | 144 IDs = 133 actuales + 11 `id_*` nuevos |
| Controles de identidad target | 11 (4 macros, 6 motores, 1 híbrido) |
| Capas perceptuales target | A Temporal Shatter, B Metallic Tearing, C Spatial Suction, D Spectral Disintegration, E Cinematic Impact / Silence |
| Etapas target | Instability, Temporal Distortion, Fracture, Collapse, Void |
| Alcance de este documento | Arquitectura, contrato de parámetros, interfaces, RT, UI, presets, empaquetado, métricas, WPs, riesgos y aceptación |
| Fuera de alcance | Código, cambios de implementación, audio de terceros, samples |

### Qué significa “v2” y qué no

**v2 es un rediseño de identidad sonora y de contrato de control, no una
reescritura del motor existente.** La fuente, el banco modal, el aire, el
transiente, el colapso y la cadena de v0.2.1 se conservan como material. Lo que
cambia es la organización perceptual:

1. se agrega un **plano de control temporal** (scheduler C0–C4) que dispara
   eventos sobre la síntesis viva;
2. se agregan **cinco capas perceptuales A–E** con responsabilidades y bandas
   separadas;
3. se agrega una **máquina de etapas** con histéresis y dwell;
4. se agregan **11 controles de identidad** `id_*` al final del contrato;
5. se agrega una **página IDENTITY** y una rail IDENTITY global;
6. se agregan **presets v2** y un protocolo de validación A/B.

v2 **no** autoriza a copiar audio de referencia, no introduce samples, no
convierte el instrumento en un efecto de buffer slicing y no reemplaza los IDs
existentes.

### Baseline vs target

| Área | Baseline v0.2.1 | Target v2 |
| --- | --- | --- |
| Identidad | “Sintetizador cinematográfico con colapso temporal” | “Objeto que pierde y recupera el tiempo” |
| Movimiento | LFOs, step de 16, chaos lento | Scheduler multi-reloj C0–C4 + etapas |
| Ataque | Transiente solo en note-on | Capa A continua con bursts y gaps |
| Material | Banco modal estático por note-on | Capa B con tearing inarmónico dinámico |
| Gravedad | Sub estático y delay | Capa C con sub drop, succión e implosión |
| Memoria | Freeze/delay de bus | Capa D con freeze espectral y grano |
| Contraste | Reverb y limiter | Capa E con impacto, silencio y ducking |
| Controles | 6 macros lineales | 11 controles de identidad + 6 macros legacy |
| Contrato | 133 IDs | 144 IDs |
| Presets | 10 + Init, schema 1 | Init + 10 de identidad, schema 2; archivos v1 cargan en compatibilidad |
| UI | 8 páginas por motor | IDENTITY + capas + scheduler + colapso + cadena |

### Cómo leer este documento

- Las secciones **§0–§1, §3–§16** describen el target v2.
- **§2** se mantiene como **baseline v0.2.1**: los hallazgos del repo siguen
  siendo válidos salvo los conteos de parámetros y presets, que se actualizan
  en las secciones v2.
- Los pasajes que describen el comportamiento implementado se marcan
  explícitamente **“baseline v0.2.1”**. No son el objetivo; son la referencia
  de compatibilidad.
- Las cifras de CPU, memoria y latencia son presupuestos de arquitectura, no
  mediciones.
- Los work packages se ordenan por dependencia y riesgo, no por esfuerzo.

### Definición de éxito de la arquitectura

La arquitectura v2 se considera correcta si permite implementar la identidad
descrita en `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` sin romper la compatibilidad
v0.2.1:

1. con `id_fracture = 0` y el resto de `id_*` en default, el sonido y los
   presets v1 siguen siendo reconocibles;
2. con `id_fracture > 0`, el oyente percibe tiempo roto, no un LFO ni un
   efecto de reverb;
3. las cinco capas pueden identificarse por función, no por nombre de motor;
4. el contrato tiene 144 IDs únicos, 11 `id_*` y migración explícita;
5. la UI expone 11 controles sin convertir el instrumento en un panel de
   laboratorio;
6. los presets v2 usan solo material sintetizado y nombres originales.

---

## 0. Resumen ejecutivo

Fracture v2 es un instrumento polifónico de 16 voces diseñado para que el
tiempo sea el material principal: primero una presión grave que se resiste,
después una discontinuidad temporal, luego un desgarro metálico, una implosión
y, finalmente, un vacío que sigue sonando. No reproduce material grabado: todos
los sonidos nacen de osciladores, ruido determinista, bancos de resonadores
modales, formantes y redes de delay internas.

La diferencia con v0.2.1 no es “más modulación”: es un **plano de control de
eventos temporales**. Un scheduler determinista (C0–C4) decide cuándo hay un
burst, un gap, un phase reset, una succión, un tearing, un freeze o un silencio.
Ese plano no reproduce audio: modifica fases, ganancias, frecuencias, filtros,
envíos y ducking de la síntesis que ya está corriendo.

La arquitectura se apoya en la infraestructura que ya existe en este repo:

- el patrón de plugin VST3 de `plugins/klyntone-noctyra`;
- el tema y los widgets de `plugins/klyntone-plugin-common`;
- el scanner y el probe VST3 de `crates/klyntone-plugin`;
- el modelo de automatización y estado de `crates/klyntone-core` y
  `crates/klyntone-app`;
- el flujo de bundle/instalación de `PKGBUILD`, `scripts/install-user.sh` y
  `packaging/build-appimage.sh`.

La decisión principal se mantiene: **no tocar el engine de NOCTYRA**. Fracture
es un plugin nuevo e independiente. El crate `plugins/klyntone-synth-core`
contiene solo primitivas DSP estables; el scheduler, las capas A–E, la máquina
de etapas y el contrato de identidad viven en `plugins/klyntone-fracture`.

### 0.1 Qué se conserva de v0.2.1

- El motor de voz de 16 voces, MPE y stealing determinista.
- `DigitalFracture` como fuente y excitación.
- `CinematicResonance` como cuerpo modal.
- `CosmicAtmosphere` como aire y drone.
- `ProceduralTransient` como ataque.
- `TemporalCollapse` como etapa de tiempo del bus.
- `Chain` como mezcla, espacio y limiter.
- Los 133 IDs existentes y los 10 presets del banco v1.
- La regla de 100 % DSP, sin samples, sin audio input, sin slicing externo.

### 0.2 Qué agrega v2

- Un scheduler de eventos con cinco relojes y cola determinista.
- Las capas A–E con contratos, bandas y prioridades.
- Un `texture_core` compartido por las capas (ruido, modal, grano, fase).
- Una máquina de etapas con histéresis, dwell y crossfade.
- Los 11 controles `id_*` y su página IDENTITY.
- Presets v2 y validación A/B contra v0.2.1.

### 0.3 Qué no cambia

- El formato VST3 como entregable principal.
- La latencia (0 samples a 1×, 50 a 2×/4×).
- La regla de cero allocations y cero locks en el hilo de audio.
- La prohibición de samples, audio input y granulación de material externo.

---

## 1. Producto y límites

### 1.1 Propuesta v2

Fracture debe sonar a “un objeto masivo que dobla el tiempo”: se reconoce una
presión física antes de reconocer una nota; hay una discontinuidad temporal, no
solo un timbre raro; hay un desgarro metálico con altura inestable; hay una
implosión y un silencio con forma; la cola es memoria del evento, no reverb.

El gesto central sigue siendo un acorde sostenido que evoluciona solo, pero
ahora la evolución es **dramatúrgica** (etapas) y **temporal** (eventos), no una
suma de LFOs. El usuario puede sostener el momento de Fracture, empujarlo a
Collapse o retirarlo a Void sin cambiar de preset.

### 1.2 Identidad y anti-targets

La identidad se define por cinco invariantes perceptuales:

| # | Invariante | Qué se escucha | Prueba |
| --- | --- | --- | --- |
| I1 | Gravedad | Sub 20–60 Hz que baja de pitch y se siente antes de oírse | Centro baja ≥ 20 % durante el gesto |
| I2 | Cizalladura temporal | El pulso se estira, se adelanta o se pierde; no es un LFO | IOI CV ≥ 0,25 en Fracture |
| I3 | Desgarro metálico | Altura inestable con parciales inarmónicos | Inharmonicidad > 0,35; centro 2–8 kHz |
| I4 | Implosión | La energía converge y cae; no es un riser | Centro espectral baja mientras la amplitud sube y luego cae |
| I5 | Espacio negativo | El silencio tiene duración y forma; la reverb se corta | Silencio 5–30 % del gesto; ducking ≥ 12 dB |

Anti-targets explícitos: arpegiador, gate cuadrado, machine-gun, bitcrusher,
wobble de dubstep, glitch genérico, braam de trailer y reverb wash. Cualquier
render que se describa mejor como “glitch” que como “tiempo” está fuera de
identidad.

La prueba central es **“tiempo, no textura”**: bajar reverb y chorus a cero; si
el gesto sigue contando una historia temporal, la identidad funciona. Si queda
un pad con LFOs, no.

### 1.3 Límites duros

| Límite | Decisión |
| --- | --- |
| Samples | Ninguno. No hay reproducción de WAV, SFZ, SF2, grabaciones ni material de terceros. |
| Audio input | Cero entradas. `AudioIOLayout.main_input_channels = None`, una salida estéreo. |
| Slicing/granular de audio externo | Prohibido. No se corta, estira ni granula audio importado. |
| Memoria de delay/resonadores | Permitida como DSP interno; no es reproducción de samples ni granulación de material externo. |
| Scheduler de eventos | Permitido: dispara eventos sobre osciladores y resonadores vivos; no lee un buffer de salida. |
| MIDI | Permitido: note on/off, velocity, pitch bend, CC, aftertouch, MPE, note ID. |
| Transport | Permitido: tempo, playing, posición en beats/samples, compás. Se usa para C0 y para el sync de relojes. |
| MIDI out | No. El plugin no genera notas ni secuencias para el host. |
| Multi-out | No. Una salida estéreo principal. |
| Sidechain/aux | No. Sin buses auxiliares. |
| Formatos | VST3 obligatorio; CLAP opcional. VST2/LV2 no se producen desde este plugin. |
| Dependencias de audio externas | Ninguna. No `sfizz`, no `hound`, no decodificadores en runtime. |
| Red/archivos en audio | Ninguno. El hilo de audio no hace I/O, locks ni allocations. |
| WAVs de QA | Los renders de test son artefactos de validación, no contenido del instrumento. |

### 1.4 “Autónomo” en v2

Autónomo significa que **la síntesis y la dramaturgia evolucionan por sí mismas
mientras hay una nota**. La autonomía se implementa con:

- un scheduler determinista de eventos temporales;
- una máquina de etapas con histéresis;
- capas A–E que responden a eventos y a controles;
- un `texture_core` que provee grano, modal, ruido y phase reset.

No significa:

- generar eventos MIDI para el host;
- arpegar notas;
- importar o analizar audio;
- usar un modelo de lenguaje o red neuronal en el render;
- reproducir una referencia.

### 1.5 No objetivos v2

- No habrá capas duales/split como en NOCTYRA.
- No habrá arpegiador ni secuenciador de notas.
- No habrá edición de samples ni waveform editor.
- No habrá user preset bank editable; el banco v2 es de solo lectura y el
  estado del host guarda la edición.
- No se promete compatibilidad bit-exacta entre CPUs; sí determinismo
  funcional con la misma semilla, parámetros y MIDI.
- No se copian nombres, melodías ni material de la referencia creativa.

---

## 2. Hallazgos del repo — baseline v0.2.1

> **Estado:** baseline v0.2.1. Esta sección describe la infraestructura
> existente y sigue siendo válida. Los conteos de parámetros y presets se
> actualizan en §7 y §11; el resto se usa como base de integración.

### 2.1 Workspace raíz y crates existentes

`Cargo.toml` (raíz) declara un workspace con:

```text
crates/klyntone-core
crates/klyntone-audio
crates/klyntone-dsp
crates/klyntone-media
crates/klyntone-plugin
crates/klyntone-plugin-lv2
crates/klyntone-plugin-vst2
crates/klyntone-ui
crates/klyntone-app
```

Hallazgos relevantes:

- `crates/klyntone-core` contiene `AutomationLane`,
  `AutomationTarget::Effect { track, slot, param: u32 }` y el modelo de
  proyecto. La automatización del host llega por parámetros con ID estable.
- `crates/klyntone-audio` contiene el motor RT (`AudioEngine`, `EngineHandle`,
  `AudioCommand`, `MixSnapshot`) y el callback de cpal. El plugin no depende de
  este crate.
- `crates/klyntone-dsp` contiene utilidades reutilizables conceptualmente
  (`Biquad`, `FilterKind`, `Compressor`, `Limiter`, `ParametricEq`,
  `db_to_gain`, `remove_dc_offset`), pero su API está orientada a efectos de
  pista. No se usa como dependencia dura del plugin.
- `crates/klyntone-plugin` es el host: `PluginScanner`, `PluginInfo`,
  `standard_paths()`, `PluginCache`, `render_plugin_offline` y los bins
  `klyntone-vst3-probe`, `klyntone-clap-probe`, `klyntone-scan`.
- `crates/klyntone-ui` y `crates/klyntone-app` son la DAW. El editor del plugin
  no depende de `klyntone-ui`; comparte el lenguaje visual por
  `klyntone-plugin-common`.

### 2.2 Patrón de plugin VST3: NOCTYRA

`plugins/klyntone-noctyra` es la plantilla más cercana:

- `src/lib.rs`: parámetros con `#[derive(Params)]`, IDs `#[id = "..."]`,
  `Plugin` + `Vst3Plugin`, `nice_export_vst3!`, editor egui.
- `AudioIOLayout` con `main_input_channels: None` y una salida estéreo.
- `MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs` y `MIDI_OUTPUT: None`.
- `SAMPLE_ACCURATE_AUTOMATION: bool = false`; la automatización se lee por
  bloque con `self.params.snapshot()`.
- `process()` recolecta eventos en un array fijo, avanza el render hasta el
  `timing` de cada evento y luego aplica el evento.
- `activate()` llama `engine.prepare(...)` y `context.set_latency_samples(...)`.
- `Engine::render` es allocation-free; `SharedState` publica voces, presión,
  picos L/R y CPU con atómicos.
- `CommandRing` es un ring lock-free de comandos UI→audio para el teclado de
  audición.
- La asignación de voces es determinista: libre → liberada más antigua → más
  antigua.
- `src/dsp/` implementa PolyBLEP, SVF TPT, ADSR, decimador FIR Kaiser, FDN
  estéreo y cadena de saturación/EQ/width.
- `src/presets.rs` y `presets/presets.json` demuestran el esquema de preset
  nativo con IDs estables, `include_str!`, parseo tolerante y `validate.py`.
- `tests/preset_render.rs` y `tests/render_presets.rs` demuestran QA offline.
- `src/editor.rs` demuestra el canvas escalable, `klyntone-plugin-common` y el
  patrón de accesibilidad con `WidgetInfo` y `accesskit::Role`.

### 2.3 `klyntone-plugin-common`

`plugins/klyntone-plugin-common/src/lib.rs`:

- `#![forbid(unsafe_code)]`;
- única dependencia `egui = "0.37"`;
- expone `theme`, `paint`, `widgets` y `CANVAS`;
- widgets: `SynthwaveBackdrop`, `GlowPanel`, `SectionHeader`, `Knob`,
  `NeonSlider`, `NeonButton`, `NeonTag`, `Segmented`, `VoiceLeds`,
  `AftertouchBars`, `StereoMeter`, `PianoKeyboard`, `NoteTracker`, `Ribbon`;
- `theme` tiene `palette`, `accent`, `radius`, `spacing`, `sizes`,
  `value_text`, `contrast_ratio`, `font_*`, y aplica el estilo egui.

Fracture lo usa tal cual. No se agregan colores hardcodeados al editor; si hace
falta un acento nuevo, se define un `Accent` en el adaptador `src/theme.rs` del
plugin usando la paleta existente.

### 2.4 Host, scanner, probe y estados

`crates/klyntone-plugin/src/paths.rs`:

- `standard_paths()` busca `~/.vst3`, `~/.vst3/yabridge`, `/usr/lib/vst3`,
  `/usr/local/lib/vst3`, y equivalentes VST2/CLAP/LV2.
- La instalación en `~/.vst3` o `/usr/lib/vst3` es suficiente para que
  Klyntone descubra el bundle.

`crates/klyntone-plugin/src/scanner.rs`:

- `PluginScanner::scan()` es pasivo: inspecciona bundles sin cargarlos.
- `scan_one()` acepta un `.vst3` que sea directorio y tenga
  `Contents/x86_64-linux/*.so`.
- La detección de instrumento es por nombre (`INSTRUMENT_HINTS`). La lista
  incluye `"synth"`, `"instrument"`, `"sampler"`, `"orchestra"`, pero **no**
  `"fracture"`. Un bundle llamado `Klyntone Fracture` se clasificaría como
  efecto. Fracture agrega el hint `"fracture"` en el work package de
  packaging/integración del host.

`crates/klyntone-plugin/src/bin/klyntone-vst3-probe.rs`:

- carga el bundle con `Vst3Host::builder()`, imprime name/vendor/version/
  category/buses/latency/editor, enumera parámetros, hace round-trip de estado
  y un render offline;
- es el criterio de aceptación de bundle.

`crates/klyntone-app/src/plugin_state.rs`:

- sidecar con magic `KLYNSTAT`, versión, checksum FNV-1a y escritura atómica;
- se usa para plugins externos. Un plugin interno como Fracture no necesita
  sidecar: el estado de parámetros viaja en el estado VST3 del proyecto.

`crates/klyntone-app/src/plugin_instances.rs`:

- los plugins externos VST2/VST3 comparten instancia con el editor a través de
  `Arc<Mutex<...>>`; el audio usa `try_lock` y fallback;
- esto **no** aplica al editor interno de Fracture: nice-plug-egui corre en el
  hilo de UI y los parámetros se comunican por `ParamSetter` y atómicos, sin
  mutex en el render.

### 2.5 MIDI, transporte y automatización del host

- `crates/klyntone-app/src/midi_input.rs` tiene parser ALSA, `MidiEvent` y
  preview; no hay clock/transporte MIDI.
- El plugin recibe `ProcessContext::transport()` de nice-plug, con `tempo`,
  `playing`, `pos_beats`, `pos_samples`, `time_sig_numerator/denominator`.
- `nice-plug-core` expone `NoteEvent` con `NoteOn`, `NoteOff`, `Choke`,
  `PolyPressure`, `PolyTuning`, `PolyBrightness`, `MidiPitchBend`,
  `MidiChannelPressure`, `MidiCC`, etc.
- `SAMPLE_ACCURATE_AUTOMATION` está en `false` en NOCTYRA. Fracture mantiene
  `false` en v2: la automatización del host se aplica por bloque y se suaviza;
  el movimiento fino lo genera el scheduler interno.

### 2.6 Empaquetado existente — baseline v0.2.1

- `PKGBUILD` compila el workspace raíz y, en `build()`, entra a
  `plugins/klyntone-orchestra` y `plugins/klyntone-noctyra`; en `package()`
  instala los bundles en `/usr/lib/vst3/`.
- `scripts/install-user.sh` tiene `install_vst3_bundle` y llama a Orchestra y
  NOCTYRA; copia a `~/.vst3`.
- `packaging/build-appimage.sh` construye el AppDir, empaqueta los bundles en
  `usr/lib/klyntone/plugins/` y genera `install-vst3.sh`.
- `plugins/klyntone-noctyra/scripts/bundle-linux.sh` arma el bundle sin
  `cargo-nice-plug` y verifica los símbolos `GetPluginFactory`, `ModuleEntry`,
  `ModuleExit` con `nm -D`.
- `.github/workflows/ci.yml` ejecuta `cargo fmt`, `cargo clippy` y
  `cargo test --workspace` **solo** en el workspace raíz. Los workspaces de
  plugins no se compilan en CI. Fracture necesita un job explícito
  `cd plugins/klyntone-fracture && cargo test --release` y, si se adopta,
  `cd plugins/klyntone-synth-core`.

### 2.7 Qué falta — baseline v0.2.1

| Falta | Consecuencia | Ola v2 |
| --- | --- | --- |
| Crate compartido de primitivas synth | Duplicar PolyBLEP/SVF/ADSR/decimador | R2 |
| Contrato de 144 IDs | Sin presets, UI ni tests estables | R1 |
| Motor de voces de 16 con MPE | NOCTYRA es 8 voces y 2 capas | R8 |
| `texture_core` | Sin banco de grano/fase compartido | R2 |
| Capa A y burst generator | Shatter solo en note-on | R2 |
| Capa B dinámica | Material estático | R3 |
| Capa C | Sin sub drop ni implosión | R4 |
| Capa D | Freeze no granular | R5 |
| Capa E | Sin silencio compuesto | R6 |
| Scheduler C0–C4 | LFO/step periódicos | R7 |
| Máquina de etapas | Sin dramaturgia | R7 |
| Collapse v2 | Pulse es un gate regular | R7 |
| Cadena v2 | Reverb constante, sin ducking | R7 |
| UI de identidad | 6 macros lineales | R9 |
| Banco v2 y validador | Solo existe el de NOCTYRA | R9 |
| CI de plugins | El CI raíz no los ve | WP0 |
| Clasificación de instrumento | `fracture` no está en hints | R8 |

### 2.8 Tests existentes y qué falta

Tests que sirven de referencia directa:

- `plugins/klyntone-noctyra/src/lib.rs`: IDs estables, defaults musicales,
  snapshot de capas, preset cinematográfico, patch audible.
- `plugins/klyntone-noctyra/src/dsp/engine.rs`: asignación de 8 voces,
  stealing determinista, preferencia de voces liberadas, note-off, render no
  silencioso, CPU de 8 voces y unison 5.
- `plugins/klyntone-noctyra/tests/preset_render.rs`: los 50 presets se aplican
  por `ParamPtr` y renderizan 2 s sin NaN ni clipping.
- `plugins/klyntone-noctyra/tests/render_presets.rs`: WAVs de QA, perfiles de
  CPU y tabla de métricas.
- `crates/klyntone-plugin/tests/discovery.rs` y `tests/cache.rs`: scanner,
  paths, cache y metadata.
- `crates/klyntone-plugin/src/bin/klyntone-vst3-probe.rs`: carga, parámetros,
  estado y render offline del bundle.

Lo que falta para Fracture v2:

| Test | Objetivo | WP |
| --- | --- | --- |
| `parameter_contract.rs` | 144 IDs únicos, 11 `id_*`, rangos, defaults, enums | WP1 |
| `voice_allocation.rs` | 16 voces, stealing, MPE, sustain | WP2 |
| `texture_core.rs` | grano, modal, ruido, phase reset determinista | R2 |
| `layer_shatter.rs` | bursts, IOI CV, refractory | R2 |
| `layer_tearing.rs` | inarmonicidad, pitch bend, estabilidad | R3 |
| `layer_suction.rs` | sub drop, width, implosión | R4 |
| `layer_disintegration.rs` | freeze, grano, recuperación | R5 |
| `layer_impact.rs` | silencio, ducking, bloom | R6 |
| `scheduler.rs` | C0–C4, prioridad, determinismo, block-size independence | R7 |
| `stage_machine.rs` | histéresis, dwell, transiciones | R7 |
| `collapse_v2.rs` | freeze con recuperación, pulse deprecado | R7 |
| `chain_v2.rs` | ducking, corte de reverb, mono sub | R7 |
| `preset_render.rs` | 10 presets, 4 s, peak, NaN | R9 |
| `sample_rate_matrix.rs` | 44.1/48/96/192 kHz, blocks 1..2048 | R10 |
| `realtime_safety.rs` | cero allocs/locks en process | R10 |
| `ui_snapshot.rs` | canvas 1280×800, IDENTITY, accesibilidad | R9 |

El CI raíz no ejecuta los workspaces de plugins; Fracture agrega un job
explícito en `.github/workflows/ci.yml` para `plugins/klyntone-fracture` y
`plugins/klyntone-synth-core`.

---

## 3. Decisión de integración

### 3.1 Decisión

Se mantiene **`plugins/klyntone-fracture`** como workspace Cargo independiente,
con VST3 como formato primario y CLAP opcional. No se agrega como miembro del
workspace raíz. No se modifica `plugins/klyntone-noctyra` ni el engine de la DAW.

```text
plugins/klyntone-fracture/
├── Cargo.toml            # [workspace] propio
├── bundler.toml
├── README.md
├── THIRD_PARTY_LICENSES.md
├── src/
├── presets/
├── tests/
├── scripts/bundle-linux.sh
└── design/
```

Reglas de integración v2:

- El scheduler, las capas A–E, la máquina de etapas y `texture_core` viven en
  el plugin, no en `klyntone-synth-core`.
- `klyntone-synth-core` sigue siendo un crate de primitivas sin estado de
  plugin, sin egui y sin dependencias de audio.
- El plugin no depende de `klyntone-plugin` ni de `klyntone-ui`; el probe se
  ejecuta desde el workspace raíz como herramienta de validación.
- `serde`/`serde_json` se usan para presets y UI; el hilo de audio no los toca.
- `png` solo se usa en tests de snapshot; no entra al binario de release.
- `clap` es una feature de compilación, no una dependencia nueva.

### 3.2 Por qué un plugin nuevo y no una extensión de NOCTYRA

- El modelo de voz es distinto: NOCTYRA es sustractivo de 2 VCO + filtros;
  Fracture es multi-motor con capas perceptuales, scheduler y colapso.
- El estado global es distinto: Fracture tiene scheduler, etapas, capas A–E,
  colapso y cadena propia.
- Mezclar ambos duplicaría parámetros y haría imposible mantener los IDs y
  presets de NOCTYRA estables.
- Un workspace independiente permite versionar, empaquetar y testear Fracture
  sin arrastrar la DAW ni el engine de NOCTYRA.

### 3.3 Por qué un crate `klyntone-synth-core`

**Sí conviene, acotado a primitivas.** El repo tiene algoritmos probados en
`plugins/klyntone-noctyra/src/dsp/` que hoy no son reutilizables porque viven
dentro de un plugin binario:

| Se comparte en `klyntone-synth-core` | Se implementa nuevo en Fracture |
| --- | --- |
| PolyBLEP / oscilador de fase | `DigitalFracture` (fuente y excitación) |
| SVF TPT / one-pole / DC blocker | `CinematicResonance` (banco modal) |
| ADSR / envelopes | `CosmicAtmosphere` (formantes, drift) |
| RNG xorshift determinista | `ProceduralTransient` (ataque) |
| Decimador FIR Kaiser 2×/4× | `texture_core` (grano, fase, ruido) |
| Suavizadores y flush de denormals | Capas A–E y scheduler |
| `midi_note_to_hz` con tuning ref | `Chain` (drive, EQ, chorus, reverb, limiter) |
| | `StageEngine`, `params`, `presets`, `editor` |

Justificación:

1. Evita reimplementar y testear PolyBLEP/SVF/ADSR/decimador en cada motor.
2. Mantiene el costo de extracción bajo: son módulos sin estado de plugin ni
   dependencias de egui.
3. No obliga a refactorizar NOCTYRA. NOCTYRA sigue compilando como está.
4. Deja fuera todo lo que hace distinto a Fracture. Compartir el engine sería
   un acoplamiento prematuro y peligroso.

Reglas del crate:

- sin `unsafe`;
- sin `std::sync` ni locks;
- sin allocations en `process` (solo en `prepare`);
- tests unitarios de alias, estabilidad y sample-rate independence;
- versión 0.1.0 y sin promesas de API estable hasta que NOCTYRA lo adopte.

### 3.4 VST3, CLAP y otros formatos

- **VST3:** camino principal, `nice_export_vst3!`, bundle
  `Klyntone Fracture.vst3`.
- **CLAP:** opcional. `nice-plug` expone `nice_export_clap!`; se agrega bajo
  `#[cfg(feature = "clap")]` y un bundle `.clap` separado. No se incluye en
  `PKGBUILD`/`install-user.sh` hasta que `klyntone-clap-probe` lo valide.
- **VST2/LV2:** fuera de alcance. Fracture no produce esos binarios.

### 3.5 Identidad del plugin

| Campo | Valor |
| --- | --- |
| `Plugin::NAME` | `Klyntone Fracture` |
| `VENDOR` | `Klyntone` |
| `URL` | `https://github.com/dantejvar28/Klyntone` |
| `VERSION` | baseline `0.2.1`; target v2 `2.0.0` |
| `VST3_CLASS_ID` | `*b"KlyntoneFracture"` (16 bytes) |
| `VST3_SUBCATEGORIES` | `Instrument`, `Synth` |
| `MIDI_INPUT` | `MidiConfig::MidiCCs` |
| `MIDI_OUTPUT` | `MidiConfig::None` |
| `SAMPLE_ACCURATE_AUTOMATION` | `false` |
| `AudioIOLayout` | 0 in / 1 out estéreo |
| Editor | 1280×800 lógico, mínimo 1000×640, máximo 1920×1200 |
| Latencia | 0 samples a 1×; 50 samples a 2×/4× |

El nombre para mostrar incluye "Fracture"; para el scanner, agregar
`"fracture"` a `INSTRUMENT_HINTS` es la solución mínima y explícita.

### 3.6 Frontera v2: control vs audio

| Plano | Qué contiene | Dónde corre | Puede tocar audio externo |
| --- | --- | --- | --- |
| Control | Scheduler C0–C4, etapas, macros, `id_*` | Hilo de audio, bloques de control | No |
| Audio de voz | DF, CR, CA, PT, capas A–D | Sample rate × oversample | No |
| Audio de bus | Suma, E, TC, Chain, limiter | Sample rate base | No |
| UI | Controles, medidores, visualizadores | Hilo de UI | No |

El scheduler nunca reproduce un buffer. Sus eventos escriben fase, ganancia,
frecuencia, filtro, envío o ducking; la señal sigue siendo sintetizada en el
momento.

---

## 4. Árbol de módulos v2

```text
plugins/klyntone-fracture/
├── Cargo.toml
├── Cargo.lock
├── bundler.toml
├── README.md
├── THIRD_PARTY_LICENSES.md
├── design/
│   ├── README.md
│   └── editor-real.png
├── presets/
│   ├── presets.json                   # Init + 10 identity, schema 2
│   ├── validate.py                    # IDs, rangos, categorías, duplicados
│   └── README.md
├── scripts/
│   └── bundle-linux.sh
├── src/
│   ├── lib.rs                         # Plugin, VST3/CLAP, MIDI, process
│   ├── params.rs                      # 144 parámetros + snapshots + enums
│   ├── presets.rs                     # parseo, migración, aplicación
│   ├── theme.rs                       # adaptador de klyntone-plugin-common
│   ├── bin/
│   │   └── standalone.rs
│   ├── editor/
│   │   ├── mod.rs
│   │   ├── header.rs                  # preset, transporte, CPU, voces
│   │   ├── rail.rs                    # 11 knobs IDENTITY + STAGE
│   │   ├── preset_browser.rs
│   │   ├── visualizers.rs             # IOI, capas, etapa, freeze, espectro
│   │   └── pages/
│   │       ├── identity.rs            # 11 controles agrupados
│   │       ├── perform.rs
│   │       ├── layers.rs              # A/B/C/D/E
│   │       ├── timeline.rs            # scheduler y etapa
│   │       ├── collapse.rs
│   │       ├── chain.rs
│   │       └── advanced.rs            # 6 macros legacy + tuning/QA
│   └── dsp/
│       ├── mod.rs
│       ├── engine.rs                  # bloque, transporte, bus, shared
│       ├── voice.rs                   # composición de una voz + capas
│       ├── voice_manager.rs           # asignación/stealing/MPE
│       ├── texture_core.rs            # ruido, modal, grano, fase, shaper
│       ├── layers/
│       │   ├── mod.rs                 # LayerFrame, LayerId, mezcla
│       │   ├── shatter.rs             # A Temporal Shatter
│       │   ├── tearing.rs             # B Metallic Tearing
│       │   ├── suction.rs             # C Spatial Suction
│       │   ├── disintegration.rs      # D Spectral Disintegration
│       │   └── impact_void.rs         # E Impact / Silence (void)
│       ├── engines/
│       │   ├── digital_fracture.rs    # fuente legacy
│       │   ├── cinematic_resonance.rs # cuerpo legacy
│       │   ├── cosmic_atmosphere.rs   # aire legacy
│       │   └── procedural_transient.rs# ataque legacy
│       ├── temporal/
│       │   ├── mod.rs
│       │   ├── clocks.rs              # C0–C4
│       │   ├── scheduler.rs           # cola, prioridad, eventos
│       │   ├── stage.rs               # 5 etapas, histéresis, dwell
│       │   └── collapse.rs            # freeze/tiempo del bus
│       ├── chain.rs                   # drive, EQ, chorus, reverb, limiter
│       ├── mod_matrix.rs              # id_*, macros, rutas fijas
│       └── shared.rs                  # SharedState, CommandRing, UI attrs
└── tests/
    ├── parameter_contract.rs
    ├── voice_allocation.rs
    ├── texture_core.rs
    ├── layer_shatter.rs
    ├── layer_tearing.rs
    ├── layer_suction.rs
    ├── layer_disintegration.rs
    ├── layer_impact.rs
    ├── scheduler.rs
    ├── stage_machine.rs
    ├── collapse_v2.rs
    ├── chain_v2.rs
    ├── preset_render.rs
    ├── realtime_safety.rs
    ├── sample_rate_matrix.rs
    └── ui_snapshot.rs
```

### 4.1 Responsabilidades

| Módulo | Responsabilidad | No debe hacer |
| --- | --- | --- |
| `lib.rs` | `Plugin`, `Vst3Plugin`, `process`, `activate`, editor; mapear `NoteEvent` a `SynthEvent`. | DSP, allocations por evento, lógica de UI. |
| `params.rs` | 144 IDs, rangos, defaults, enums, `snapshot()` plano y `Copy`. | Tocar audio, guardar estado en disco. |
| `presets.rs` | Parsear JSON embebido, migrar schema 1→2, validar, aplicar por `ParamPtr`. | Renderizar audio, bloquear el hilo de audio. |
| `presets/validate.py` | Validar IDs contra `params.rs`, rangos, 10 presets, sin archivos de audio. | Ser dependencia de runtime. |
| `engine.rs` | Recibir bloque/eventos/transporte, dividir el bloque, actualizar params, renderizar voces, decimar, colapsar, cadena, publicar estado. | Conocer detalles internos de cada capa. |
| `voice_manager.rs` | Asignar/robar voces, mantener `seq`, note IDs, expresión MPE, sustain. | Sintetizar muestras. |
| `voice.rs` | Componer DF+CR+CA+PT+capas, envelopes de voz, pan, gain, reset. | Modificar parámetros globales. |
| `texture_core.rs` | Banco modal compartido, ruido, grano, phase reset, shaper, envelopes de evento. | Decidir la dramaturgia. |
| `layers/shatter.rs` | Capa A: micro-pulsos, bursts, pan por evento. | Ser un secuenciador de notas. |
| `layers/tearing.rs` | Capa B: inarmonicidad dinámica, PM, pitch bend. | Ser un bitcrusher. |
| `layers/suction.rs` | Capa C: sub drop, reverse swell, width, implosión. | Ser un riser de EDM. |
| `layers/disintegration.rs` | Capa D: freeze, grano, polvo, phase randomization. | Ser una reverb larga. |
| `layers/impact_void.rs` | Capa E: impacto, silencio, ducking, bloom. | Ser un gate rítmico. |
| `temporal/clocks.rs` | C0–C4, fases, jitter, drift, lock. | Producir audio. |
| `temporal/scheduler.rs` | Cola determinista, prioridad, refractory, eventos sample-exact. | Alocar en render. |
| `temporal/stage.rs` | Etapas, umbrales, histéresis, dwell, crossfade. | Cambiar el preset. |
| `temporal/collapse.rs` | Difusión, delay time-warp, freeze, mezcla/routing. | Granular/slicear audio externo. |
| `chain.rs` | Drive, EQ, chorus, reverb, width, limiter, ducking de bus. | Leer parámetros del host. |
| `mod_matrix.rs` | `id_*`, macros legacy, performance y clamp. | Alocar por sample. |
| `shared.rs` | Atómicos UI→audio y audio→UI, ring de audición. | Locks, Vec, strings. |
| `editor/*` | Widgets, IDENTITY, rail, capas, timeline, accesibilidad. | Escribir buffers de audio. |

### 4.2 Mapa de módulos v0.2.1 → v2

| Baseline v0.2.1 | En v2 | Cambio |
| --- | --- | --- |
| `engines/digital_fracture.rs` | Igual + `texture_core` | Se conserva como fuente; se le agrega control por evento. |
| `engines/cinematic_resonance.rs` | Igual + capa B | Material dinámico, tearing y freeze. |
| `engines/cosmic_atmosphere.rs` | Igual + capa D | Aire y drone; se agrega grano. |
| `engines/procedural_transient.rs` | Igual + capa A | El ataque sigue; se agrega burst continuo. |
| `temporal/modulation.rs` | Reemplazado por `clocks.rs` + `stage.rs` | LFO/step deja de ser el movimiento principal; se conserva como modulación secundaria. |
| `temporal/collapse.rs` | `temporal/collapse.rs` v2 | Freeze híbrido, ducking y recuperación. |
| `chain.rs` | `chain.rs` v2 | Ducking, corte de reverb, mono sub, damping dinámico. |
| `mod_matrix.rs` | `mod_matrix.rs` v2 | 11 `id_*` + 6 macros legacy. |
| `editor/` | `editor/` v2 | IDENTITY, rail, capas, timeline. |

---

## 5. Flujo de señal v2

### 5.1 Diagrama de flujo

```text
Host VST3
  │  NoteEvent / MidiCC / transport (nice-plug)
  ▼
lib.rs
  │  array fijo [SynthEvent; 2048], timing en samples
  ▼
Engine
  │  snapshot(144)  ·  transport  ·  stage  ·  scheduler
  ▼
Event Scheduler (C0–C4)  ── control ──┐
  │  burst · gap · reset · tear        │
  │  suction · freeze · silence        │
  ▼                                    ▼
VoiceManager (16)                  Global E / TC
  │                                    │
  ▼                                    │
Voice                                  │
  ┌────────────────────────────────┐   │
  │ DF source → CR body            │   │
  │ CA air ────────────────┐       │   │
  │ PT attack ─────────────┤       │   │
  │                        ▼       │   │
  │ A Shatter   B Tearing  C Suction│  │
  │      │          │          │    │  │
  │      └──────────┴──────────┘    │  │
  │                 │               │  │
  │          D Disintegration       │  │
  │                 │               │  │
  │          voice mix → amp → pan  │  │
  └─────────────────┬───────────────┘  │
                    ▼                  │
              Voice bus (estéreo)      │
                    │                  │
                    ▼                  ▼
              E Impact / Silence (global, ducking)
                    │
                    ▼
              TC Time Stage (delay/freeze/blur)
                    │
                    ▼
              Chain (drive/EQ/chorus/reverb/width)
                    │
                    ▼
              Limiter → master → out
```

### 5.2 Serie y paralelo

| Etapa | Topología | Detalle |
| --- | --- | --- |
| DF → CR | Paralelo con dry | DF alimenta el banco modal y el mix directo. `cr_excitation` controla cuánto entra a CR; `df_level` controla el dry. |
| PT → CR y direct | Paralelo | `pt_resonator_send` inyecta el transiente en CR; `pt_direct_send` lo suma al mix. |
| CA | Paralelo | No pasa por CR ni por DF. Se suma al mix con `ca_level`. |
| A / B / C | Paralelo por voz | Cada capa aporta a su bus; comparten `texture_core` y excitación. |
| D | Paralelo con envío de B/CA | Conserva pitch y pierde ritmo; se duckea con E. |
| Voice mix | Suma | `df_direct + cr + ca + pt_direct + A + B + C + D`; luego amp y pan. |
| Scheduler | Control, no audio | Modifica fases, ganancias, frecuencias, filtros, envíos y ducking. |
| Voice bus | Suma serie | 16 voces sumadas; no hay compresión por voz. |
| Decimador | Serie | Solo si `oversample` es 2×/4×; una instancia estéreo para todo el bus. |
| E | Serie/global | Impacto, silencio y ducking sobre A/B/C/D y envíos. |
| TC | Serie por defecto; send/parallel opcional | `tc_routing` 0 serial, 1 send, 2 parallel. |
| Chain | Serie | Drive → EQ → chorus → reverb → width → limiter. |
| Master | Serie | `master_gain` después del limiter, con suavizado. |

### 5.3 Punto de entrada de cada capa

| Capa | Entra después de | Sale hacia | Control principal |
| --- | --- | --- | --- |
| A Temporal Shatter | DF/PT (fuente viva) | Bus A + excitación de B | `id_shatter` |
| B Metallic Tearing | CR + DF fold | Bus B + envío a D | `id_metallic`, `id_tearing` |
| C Spatial Suction | Sub de DF + ruido | Bus C + ducking de E | `id_suction` |
| D Spectral Disintegration | B + CA | Bus D + TC | `id_collapse`, `id_evolution` |
| E Impact/Silence | Bus A/B/C/D | Bus master + TC | `id_void` |

### 5.4 Timing

- Los eventos MIDI se aplican en el sample exacto que reporta nice-plug.
- El transporte se lee una vez por bloque. Si el host no reporta tempo, se usa
  120 BPM; si no reporta posición, C0 hace free-run y los relojes conservan
  fase.
- El scheduler se evalúa cada `CONTROL_BLOCK = 16` frames, pero los eventos
  caen en el sample exacto calculado; no se cuantizan al bloque.
- Los osciladores, resonadores, envelopes y filtros corren a audio rate
  (sample rate × oversample).
- E, el colapso y la cadena corren a sample rate base, después del decimador.
- La fase de C0–C4 y el estado de etapa se actualizan una vez por bloque de
  control; no se leen relojes del sistema.

### 5.5 Compatibilidad con el path baseline

El path v0.2.1 se conserva como rama de compatibilidad:

- si `id_fracture = 0` y los demás `id_*` están en default, el scheduler no
  emite eventos de identidad y las capas A–E quedan en bypass;
- los motores DF/CR/CA/PT/TC/Chain siguen renderizando como en v0.2.1;
- los 6 macros legacy siguen siendo offsets de performance;
- los presets v1 cargan con los defaults de compatibilidad y suenan igual.

Esto permite comparar A/B sin mantener dos binarios y evita una migración
forzada de presets.

---

## 6. Motores y capas A–E

### 6.1 Voice manager y polifonía

| Aspecto | Decisión |
| --- | --- |
| Voces físicas | 16 (`MAX_VOICES = 16`) |
| Voces activas | `voice_count` 1..16; bajarlo roba voces con fade |
| Unison interno | No. DF tiene 2 osciladores + sub; CA tiene hasta 4 air voices. |
| Asignación | libre → liberada más antigua → según `voice_steal_mode` |
| `voice_steal_mode` | 0 oldest, 1 quietest, 2 lowest note |
| Stealing | fade de 2 ms + reset de fase en cruce por cero; sin alloc |
| Note ID | `VoiceID::id()` si existe; fallback por `note` y `channel << 16` |
| MPE | always-on: master 1/16, miembros 2..15; pressure, tuning, timbre por nota |
| Sustain | CC64 retiene notes; no es parámetro |
| All sound off | CC120/123 y `Plugin::reset` |
| Legato | `voice_mode = 2`; mono retrigger configurable |
| Scheduler | instancia por voz para A/B; instancia global para C/E |

Reglas de asignación:

1. Si hay una voz libre, se usa.
2. Si no, se elige una voz liberada según `voice_steal_mode`.
3. Si no hay liberadas, se elige una activa según `voice_steal_mode`.
4. La voz robada entra en `StealFade` durante 2 ms; al terminar se reinicializa.
5. Si la nueva nota es la misma note ID de una voz activa, se trata como
   retrigger, no como robo.
6. Al robar una voz, se resetean el scheduler de voz, las fases de capa y el
   estado de etapa local; el estado global de etapa no se resetea.

La voz no tiene allocaciones. Todos los buffers de CR/CA/PT/capas se reservan
en `prepare()`.

### 6.2 Capa A — Temporal Shatter

**Rol.** Hacer que el tiempo “salte” en el borde de lo audible. Es el ataque que
no llega a ser nota: micro-pulsos, bursts y gaps con altura, no clicks sin
cuerpo.

| Atributo | Especificación |
| --- | --- |
| Rango espectral | Núcleo 300 Hz–9 kHz; transitorio 60 Hz–16 kHz; centro 1,5–6 kHz |
| Comportamiento temporal | Micro-pulsos 2–30 ms; clusters 40–200 ms; IOI 8–120 ms; probabilidad, no grilla |
| Textura | Hielo, descarga, vidrio roto, “tic” con altura; seco |
| Dinámica | Crest 8–18 dB; variación por evento ±6 dB; no comprimir a pared |
| Estéreo | Pan por evento ±0,7; ancho 0,2–0,6; reverb corta o nula |
| Ancla actual | `pt_character = Shatter` solo note-on; `df_fracture`; `tm` |
| Fallo típico | Machine-gun si todos los eventos son iguales o la densidad es constante |

Diseño:

- Fuentes: FM/PM con ratios no enteros, additive inarmónico, modal corto, ruido
  filtrado y subarmónicos.
- Recetas de referencia: A1 Ice splinter, A2 Static discharge, A3 Glass rain.
- Procesamiento común: HP 120–300 Hz, LP 12–16 kHz, transient shaper +3 a
  +6 dB, saturación 6–12 dB, pan por evento, reverb 0,3–1,2 s con mix 5–15 %.
- `id_shatter` controla cantidad y contraste; `id_density` decide cuántos
  bursts; `id_instability` cambia la distribución; `id_void` reduce el pan y
  agrega gaps.
- A duckea D −3 dB cuando D está activo.

La capa A es la más expuesta al ridículo: si suena a metralleta, toda la
identidad cae. Por eso se diseña con dosis, jitter y variación por evento, no
subiendo la densidad.

### 6.3 Capa B — Metallic Tearing

**Rol.** Estrés estructural: metal que se estira y se rompe. Da la sensación de
materia. B tiene pitch, pero no estabilidad.

| Atributo | Especificación |
| --- | --- |
| Rango espectral | Fundamental 120–800 Hz; parciales 800 Hz–14 kHz; centro 2–8 kHz |
| Comportamiento temporal | Eventos 40–400 ms; decay 0,2–3 s; modulación de desgarro 8–60 Hz irregular |
| Textura | Metal raspado, cuerda tensa, vidrio bajo presión |
| Dinámica | Crest 8–14 dB; la distorsión aumenta con el nivel, no con el tiempo |
| Estéreo | Pares/impares repartidos; ancho 0,6–1,0; comprobar mono |
| Ancla actual | `cr_material = Metal/Glass`, `cr_inharmonic`, `df_fold`, `df_drive`, `chain_drive` |
| Fallo típico | Bitcrusher o wobble de dubstep si la modulación es periódica |

Diseño:

- Fuentes: FM/PM metal, additive inarmónico, modal de 8–16 modos, comb noise y
  subarmónicos.
- Recetas: B1 Torn steel, B2 Strained glass, B3 Iron scream.
- Procesamiento común: HP 120–200 Hz, LP dinámico 10–14 kHz, −3 dB en 4 kHz si
  A está activo, wavefold + tanh 8–16 dB, width 0,6–1,0, reverb 1,5–2,5 s.
- `id_metallic` decide cuánto metal hay; `id_tearing` decide cuánto se rompe.
  No son lo mismo: METALLIC elige el material, TEARING mueve los parciales.
- B duckea A −3 dB cuando domina.
- La inarmonicidad se mide con derivada de pitch y energía de parciales no
  enteros, no con THD.

### 6.4 Capa C — Spatial Suction

**Rol.** Gravedad e implosión. Prepara el impacto y hace que el oyente “caiga”
con el sonido.

| Atributo | Especificación |
| --- | --- |
| Rango espectral | Sub 20–60 Hz; cuerpo 60–250 Hz; aire 1–8 kHz; el centro baja durante la caída |
| Comportamiento temporal | Rise 0,3–3 s; sub drop 0,4–2,5 s; silencio posterior 80–600 ms |
| Textura | Inhala, presión, vacío; no es un riser de EDM |
| Dinámica | 10–20 dB; termina en un hueco, no en un pico sostenido |
| Estéreo | Se estrecha a mono en el pico (width 0–0,1) y se abre después (0,8–1,2) |
| Ancla actual | `df_sub_level`, `tc_time`, `tc_pitch_drift`, `reverb_predelay`, `tc_freeze` |
| Fallo típico | White-noise riser con fade-in |

Diseño:

- Componentes: sub 28–55 Hz, pitch envelope 60→28 Hz en 0,4–2,5 s, reverse
  swell 0,3–3 s, noise suction, comb 3–20 ms, width 1,0→0,05→0,8–1,2, reverb
  Hall 4–8 s con predelay 40–120 ms.
- Recetas: C1 Gravity well, C2 Reverse inhale.
- `id_suction` controla nivel de C, duración del rise, profundidad del sub drop,
  width target y ducking previo al impacto.
- Regla dura: **primero baja el pitch, después sube el nivel**; nunca al revés.
- Sin E, SUCTION suena a riser; siempre debe tener un destino.

### 6.5 Capa D — Spectral Disintegration

**Rol.** Memoria del evento: el tiempo deja de ser lineal y la materia se
convierte en polvo. D conserva pitch pero pierde ritmo.

| Atributo | Especificación |
| --- | --- |
| Rango espectral | 250 Hz–16 kHz; bandas congeladas; centro 1–5 kHz; entropía alta |
| Comportamiento temporal | Freeze/blur 0,5–8 s; granos 20–120 ms; evolución 2–20 s |
| Textura | Polvo, coro de parciales, vidrio congelado, aire granulado; no reverb |
| Dinámica | Crest 3–8 dB; swell lento; no golpea |
| Estéreo | Muy ancho 0,8–1,2; decorrelación L/R; comprobar que el centro no se hunda |
| Ancla actual | `ca_air`, `ca_evolution`, `tc_blur`, `tc_freeze`, `reverb_mode = Hall`, `cr_decay_s` |
| Fallo típico | Reverb larga o “spectral blur” que solo embarra |

Diseño:

- Componentes: freeze espectral 0,5–8 s, grain 20–120 ms con overlap 2–8,
  cluster aditivo 24–48 parciales, noise wash, phase randomization 20–60 ms,
  width 0,8–1,2, reverb Hall 6–12 s con mix 30–45 %.
- Recetas: D1 Ash cloud, D2 Frozen choir, D3 Dust field.
- `id_collapse` controla freeze/blur/decay; `id_evolution` controla la deriva
  de centro y la evolución del grano; `id_resonance` aporta cuerpo modal.
- D aparece **después** de un evento, no durante el ataque. E lo duckea
  −18 a −30 dB.

### 6.6 Capa E — Cinematic Impact / Silence

**Rol.** Puntuación. Hace legibles las otras capas y convierte el caos en
dramaturgia. Es la capa que hoy no existe como función.

| Atributo | Especificación |
| --- | --- |
| Rango espectral | Impacto 20–60 Hz; click 1–8 kHz; silencio de banda completa |
| Comportamiento temporal | Impacto 0,15–1,2 s; silencio 40–600 ms; recuperación 0,3–3 s |
| Textura | Golpe físico + vacío; la reverb se corta o se duckea |
| Dinámica | 18–30 dB; el punto más fuerte y el más silencioso del gesto |
| Estéreo | Sub mono; impacto centrado; cola ancha |
| Ancla actual | `limiter`, `master_gain`, `tc_freeze`, `reverb_mix`, `pt` |
| Fallo típico | Reverb constante que llena el silencio |

Diseño:

- Componentes: click 1–3 ms, body 80–300 ms, sub 30–55 Hz con pitch drop,
  silence 40–600 ms, bloom 0,5–4 s, ducking −18 a −60 dB.
- Recetas: E1 Event horizon hit, E2 Cut to void.
- Un silencio tiene cuatro partes: corte 0,5–20 ms, hold 40–600 ms, release
  0,3–3 s y bloom 0,5–4 s. Si es solo un fader a cero, suena a mute.
- `id_void` controla `p_silence`, duración, ducking, reverb mix y corte de
  high-mid. VOID no es “más reverb”.
- E siempre gana la prioridad de bus; no se puede saltear con densidad.

### 6.7 `texture_core` y motores legacy

`texture_core` es el sustrato compartido por las capas. No decide la
dramaturgia; provee material y operaciones deterministas.

| Componente | Función | Usado por |
| --- | --- | --- |
| Banco modal | Parciales inarmónicos, Q, decay, damping | B, D, CR |
| Ruido determinista | Blanco/rosa, filtros, texturas | A, C, E |
| Grain engine | Granos 20–120 ms, overlap, pitch scatter | A, D |
| Phase reset | Reinicio de fase con crossfade 0,5–4 ms | A, B, D |
| Event envelope | Ataque/decay local por evento | A, B, C, E |
| Shaper | tanh, wavefold, saturación suave | B, E |
| Random streams | Semillas por voz y por stream | Todas |

Contrato conceptual:

- `prepare(sample_rate, max_oversample)` reserva todo.
- `reset()` deja el estado determinista.
- `set_params(...)` recibe un snapshot plano.
- `render_add(...)` suma al buffer; no lo reemplaza.
- No aloca, no bloquea, no lee el sistema.

Motores legacy y su rol en v2:

| Motor baseline | Rol v2 | Qué conserva | Qué agrega |
| --- | --- | --- | --- |
| DF | Fuente y excitación | PolyBLEP, fold, drive, sub, ruido | Control por evento y fase |
| CR | Cuerpo y material | 16 modos, materiales, Q | Inarmonicidad dinámica y freeze |
| CA | Aire y drone | 4 air voices, formantes | Grano y desintegración |
| PT | Ataque | Click/strike/bow/breath/shatter | Burst continuo vía A |
| TM | Modulación secundaria | LFO/step/chaos | Ya no es el movimiento principal |
| TC | Tiempo del bus | Delay, difusión, freeze | Freeze híbrido, ducking, recuperación |
| Chain | Mezcla y espacio | Drive, EQ, chorus, reverb, limiter | Ducking, corte, mono sub |

### 6.8 Event scheduler C0–C4

El scheduler es determinista y sin allocaciones. Mantiene una lista fija de
próximos eventos por reloj, elige el más cercano y aplica prioridad en caso de
empate.

**Relojes:**

| Reloj | Función | Rango | Jitter | Uso |
| --- | --- | --- | --- | --- |
| C0 Grid | Memoria del tempo | 1/4–1/32 | 0–5 ms | Referencia de recuperación |
| C1 Jitter | Desvío del grid | ±5–60 ms | σ 0,1–0,9 | A, B |
| C2 Fracture | Reloj libre de eventos | 0,3–7 Hz | σ 0,2–0,7 | A, C |
| C3 Suction | Swell lento | 0,05–0,8 Hz | σ 0,05 | C |
| C4 Drift | Deriva de etapa | 0,01–0,2 Hz | σ 0,02 | D, EVOLUTION |

C0 existe para que el oyente tenga algo que perder. C1–C4 existen para que lo
pierda de formas distintas. Si todos comparten fase, el resultado es un LFO; si
ninguno tiene referencia, es ruido.

**Eventos y prioridad:**

| Tipo | Duración | Capa | Prioridad | Efecto |
| --- | --- | --- | ---: | --- |
| Impact | 0,15–1,2 s | E | 0 | Sub + click; puede disparar silencio |
| Silence | 40–600 ms | E | 1 | Ducking de todas las capas |
| Suction | 0,3–3 s | C | 2 | Reverse swell + sub drop |
| Tear | 40–400 ms | B | 3 | Inarmónico + pitch bend |
| Burst | 2–30 ms × K | A | 4 | Micro-pulsos |
| Gap | 5–80 ms | A/E | 5 | Corte de salida |
| Reset | 0,5–4 ms | A/B | 6 | Reinicio de fase |
| Bloom | 0,5–4 s | D | 7 | Apertura espectral |

Prioridad 0 es la más alta. Si dos eventos coinciden, el de prioridad más alta
gana el bus; el otro se retrasa un refractory, no se descarta.

**Distribución de intervalos.** El scheduler no usa grilla fija ni random
uniforme por sample. Usa una log-normal truncada:

```text
Δ_n = Δ_ref · exp(σ · z_n − σ²/2)
Δ_ref = 1000 / λ
z_n ~ N(0,1) determinista
σ = 0,18 + 0,65 · INSTABILITY
CV = sqrt(exp(σ²) − 1)
```

Refractory de 6–12 ms para que dos eventos no se solapen sin intención.

**Densidad:**

```text
λ = λ_stage · 2^(2 · (DENSITY − 0,5))
λ_stage = base de la etapa (8–18/s en Fracture)
λ = clamp(λ, 0,5, 32)                // eventos/s
Δ_ref = 1000 / λ                     // ms
```

**Burst generator:**

```text
K = 1 + floor(6 · SHATTER · u)          // 1–7
d_k = 2 + 28 · u_k^1,7                  // ms
a_k = 0,2 + 1,8 · u_k                   // ms
r_k = 0,5 + 3,0 · u_k                   // ms
g_k = 0,2 + 0,8 · u_k                   // ganancia relativa
```

Cada pulso tiene centro espectral, pan y longitud propios. El burst no es un
“roll” de una misma muestra: cada pulso re-evalúa el oscilador y el resonador.

**Phase resets:**

```text
p_reset = 0,03 + 0,55 · INSTABILITY
Δφ = 0,5 + 0,5 · u                    // media vuelta a vuelta completa
φ_new = frac(φ_old + Δφ)
```

Se resetean fase del oscilador principal, fase de la copia fracturada, fase de
excitación del banco modal y fase de grano. **No** se resetean la envolvente de
amplitud, el estado del filtro ni el buffer de reverb. El reset se aplica con
crossfade de 0,5–4 ms.

**Gaps y silencio:**

```text
g_n = g_min + (g_max − g_min) · u^γ
u ∈ [0,1], γ = 1,5–3,0 (sesgo a gaps cortos)
g_min = 5 ms, g_max = 80 ms
p_gap = 0,05 + 0,55 · VOID + 0,20 · INSTABILITY

p_silence = 0,02 + 0,40 · VOID
silence_ms = 40 + 560 · VOID · u
```

Un gap ocurre dentro de un evento (5–80 ms); un silencio ocurre entre eventos
(40–600 ms) con ducking de todas las capas. Durante el gap, los osciladores y
relojes siguen corriendo; solo se muta la salida.

**Pérdida y recuperación:**

```text
lock(t) = 1 − exp(−t / T_lock)       // T_lock = 0,2–2 s
φ_eff = φ_free · (1 − lock) + φ_master · lock
```

Sin recuperación, el resultado es caos. Sin pérdida, el resultado es un LFO. La
identidad vive en la alternancia entre ambos.

**Determinismo:** semilla por voz y por stream; nada depende de `Instant::now`,
del block size ni del orden de la UI; dos renders con la misma semilla,
parámetros y MIDI son idénticos.

### 6.9 Máquina de etapas

Cinco etapas con histéresis, dwell y crossfade. La etapa no cambia el preset:
cambia la mezcla de capas, la densidad y el objetivo espectral.

| Etapa | FRACTURE | Intención | Densidad | Gap | Burst | Sub | Metal | Void |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 Instability | 0,00–0,18 | Presión, algo no está bien | 1–3/s | 0–10 ms | 0,1 | 0,20 | 0,10 | 0,00 |
| 2 Temporal Distortion | 0,18–0,42 | El tiempo se estira y se adelanta | 3–8/s | 10–30 ms | 0,3 | 0,30 | 0,30 | 0,05 |
| 3 Fracture | 0,42–0,68 | La estructura se rompe | 8–18/s | 15–50 ms | 0,7 | 0,50 | 0,80 | 0,10 |
| 4 Collapse | 0,68–0,88 | Todo cae hacia adentro | 12–30/s | 30–80 ms | 0,5 | 1,00 | 0,55 | 0,40 |
| 5 Void | 0,88–1,00 | Silencio que sigue sonando | 0–3/s | 120–600 ms | 0,05 | 0,30 | 0,10 | 1,00 |

`FRACTURE = 0,00` exacto es bypass de compatibilidad con v0.2.1; cualquier valor
entre 0,01 y 0,18 ya pertenece a Instability.

**Transiciones:**

| Transición | Umbral subida | Umbral bajada | Dwell mínimo | Crossfade | Evento |
| --- | ---: | ---: | ---: | ---: | --- |
| Instability → Temporal Distortion | 0,18 | 0,14 | 300 ms | 1,2 s | Primer gap audible |
| Temporal Distortion → Fracture | 0,42 | 0,36 | 250 ms | 0,8 s | Primer tearing |
| Fracture → Collapse | 0,68 | 0,60 | 200 ms | 0,6 s | Sub drop |
| Collapse → Void | 0,88 | 0,80 | 400 ms | 0,4 s | Corte de reverb |
| Void → Collapse | 0,72 | 0,80 | 800 ms | 2,5 s | Bloom inverso |
| Collapse → Fracture | 0,58 | 0,62 | 500 ms | 1,5 s | Reconstrucción |

Reglas:

- No se salta de Void a Instability: siempre se vuelve por Collapse.
- La subida puede ser rápida; la bajada siempre es más lenta.
- Un cambio de etapa no cambia el preset: cambia la mezcla y la densidad.
- `EVOLUTION` puede recorrer las etapas automáticamente, pero solo si el
  usuario lo pide; no es un random walk por defecto.

**Automatización de etapa:**

```text
stage_target = clamp(FRACTURE + 0,25 · (EVOLUTION − 0,5), 0, 1)
stage_smooth = one_pole(stage_target, T = 0,3–2,5 s)
```

`EVOLUTION` no es un LFO de caos: es la velocidad y la profundidad de una
trayectoria. A 0,5 es neutro; por debajo, la etapa se queda; por encima, deriva.
La dirección de la deriva la decide la última transición, no un número
aleatorio.

### 6.10 Temporal Collapse v2

**Propósito.** Etapa global que estira, congela, difunde y pulsa el tiempo
percibido. Trabaja sobre la señal ya sintetizada, nunca sobre audio externo.

Se conserva la topología de v0.2.1:

1. **Diffusion:** 4 allpass por canal, delays primos cortos (7–47 ms).
2. **Time-warp delay:** 2 líneas por canal; `tc_time` 5–500 ms;
   `tc_pitch_drift` modula la velocidad de lectura.
3. **Freeze:** `tc_freeze` mutea la entrada al delay y sube la realimentación;
   `tc_freeze_amount` mezcla freeze total/parcial.
4. **Blur:** cadena de allpass con damping; `tc_blur` controla la difusión
   espectral.
5. **Pulse:** gate de amplitud sincronizado a `tc_pulse_division`.
6. **Routing:** 0 serial, 1 send, 2 parallel.
7. **Damping:** one-pole en el lazo de feedback.
8. **Estabilidad:** feedback máximo 0.95; reset ante `!is_finite`.

Cambios v2:

- El freeze pasa a ser **híbrido**: freeze de magnitud + grano, no solo
  realimentación. La recuperación es obligatoria después de 8 s.
- El pulse de `tc_pulse_depth` se conserva por compatibilidad, pero la
  identidad usa los **gaps del scheduler**; el pulse regular suena a gate.
- `id_collapse` y `id_void` pueden cortar la cola; E duckea el freeze.
- El estado de freeze es global; el scheduler no se congela.

### 6.11 Chain v2

**Propósito.** Terminar el sonido: drive, tono, EQ, chorus, reverb, ancho y
limiter. No es un motor creativo principal.

| Etapa | Baseline v0.2.1 | Agregado v2 |
| --- | --- | --- |
| Drive | tanh/ADAA suave | Ducking por evento |
| Tone/EQ | tilt + 3 bandas | Damping dinámico de high-mid |
| Chorus | 2 delays modulados | Sin cambio |
| Reverb | FDN 8 líneas, Plate/Hall/Gated | Corte/ducking en silencio; predelay para C |
| Width | M/S con `master_width` | Estrechamiento por C; mono sub < 120 Hz |
| Limiter | soft-knee, zero-lookahead | Sin cambio |

Matriz de ducking:

| Fuente | Destino | Profundidad | Ataque | Release | Condición |
| --- | --- | ---: | ---: | ---: | --- |
| E impacto | A/B/C/D | −18 a −30 dB | 0,5–2 ms | 80–400 ms | Siempre |
| E silencio | A/B/C/D | −30 a −60 dB | 5–40 ms | 0,3–3 s | VOID > 0,4 |
| C succión | B/D | −6 dB | 50–200 ms | 0,5–2 s | Antes del pico |
| A burst | D | −3 dB | 1–5 ms | 40–150 ms | D activo |
| B tearing | A | −3 dB | 5–20 ms | 30–120 ms | B domina |
| TC freeze | Chain reverb | −6 a −12 dB | 20–100 ms | 0,5–2 s | Freeze activo |

El ducking no es una sidechain genérica: es una escritura de ganancia por
evento, con forma y duración.

### 6.12 Presupuesto de CPU y latencia

| Bloque | Presupuesto | Nota |
| --- | --- | --- |
| DF | 0,7 % por voz a 2× | Baseline |
| CR | 1,6 % por voz con 8 modos | Baseline |
| CA | 0,5 % por voz con 2 air voices | Baseline |
| PT | < 0,1 % por voz | Solo ataque |
| `texture_core` | ≤ 0,1 % por voz | Compartido |
| Capas A–D | ≤ 0,3 % por voz (suma) | Modulan motores existentes |
| Scheduler | < 0,1 % global | Control-rate |
| Etapa | < 0,05 % global | Control-rate |
| E | < 0,2 % global | Ducking + impacto |
| TC | 1,5 % global | Baseline |
| Chain | 2–3 % global | Baseline |

Objetivo: 16 voces a 2× con 8 modos y capas activas ≤ 60 % de un núcleo;
límite de fallo 75 %. El path baseline sin `id_fracture` no paga el costo de
las capas.

---

## 7. Contrato de parámetros v2

### 7.1 Reglas

- **ID estable en snake_case.** Nunca se renombra ni se reutiliza. Un parámetro
  nuevo se agrega al final; uno obsoleto se mantiene como hidden/deprecated o
  se elimina solo con un bump de schema y migración.
- **Tipo:** `F32` = `FloatParam`; `I32` = `IntParam` (enum o entero);
  `Bool` = `BoolParam`.
- **Unidad:** `%` = 0..1, `dB`, `ms`, `s`, `Hz`, `ct`, `st`, `ratio`, `enum`,
  `bool`.
- **Categoría:** Main, Temporal, Synthesis, Performance, Identity, Advanced.
- **Default:** valor nativo; los presets guardan valores nativos, no
  normalizados.
- **Motor:** qué bloque consume el parámetro.
- **Total v2:** **144 IDs** = 133 baseline + 11 `id_*`.
- **Compatibilidad:** los 11 nuevos se agregan al final; ningún ID existente
  cambia de nombre, rango ni semántica.
- El test `parameter_contract.rs` falla si el conteo, la unicidad, los rangos,
  los defaults o los prefijos `id_*` cambian.

Leyenda de motores:

| Código | Motor |
| --- | --- |
| `GLOBAL` | Voice manager / engine / master |
| `DF` | Digital Fracture |
| `CR` | Cinematic Resonance |
| `CA` | Cosmic Atmosphere |
| `PT` | Procedural Transient |
| `TM` | Temporal Modulation (secundaria) |
| `TC` | Temporal Collapse |
| `CHAIN` | Cadena post |
| `ADV` | Configuración avanzada |
| `TEXTURE` | `texture_core` |
| `LAYER_A` | Temporal Shatter |
| `LAYER_B` | Metallic Tearing |
| `LAYER_C` | Spatial Suction |
| `LAYER_D` | Spectral Disintegration |
| `LAYER_E` | Impact / Silence |
| `SCHED` | Scheduler C0–C4 |
| `STAGE` | Máquina de etapas |

### 7.2 Main y Performance — 21 IDs

| ID | Nombre UI | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `master_gain` | Master | F32 | -60..12 | -6 | dB | Main | CHAIN |
| `master_width` | Width | F32 | 0..2 | 1.0 | ratio | Main | CHAIN |
| `limiter_on` | Limiter | Bool | false/true | true | bool | Main | CHAIN |
| `limiter_ceiling_db` | Ceiling | F32 | -12..0 | -1.0 | dB | Main | CHAIN |
| `voice_mode` | Voice Mode | I32 | 0..2 | 0 | enum | Main | GLOBAL |
| `voice_count` | Voices | I32 | 1..16 | 16 | voices | Main | GLOBAL |
| `glide_ms` | Glide | F32 | 0..2000 | 0 | ms | Main | GLOBAL |
| `pitch_bend_range` | Bend Range | F32 | 0..24 | 2 | st | Main | GLOBAL |
| `tuning_ref_hz` | Tuning | F32 | 415..465 | 440 | Hz | Main | GLOBAL |
| `key_track` | Key Track | F32 | 0..1 | 0.5 | % | Performance | GLOBAL |
| `velocity_sens` | Velocity | F32 | 0..1 | 0.65 | % | Performance | GLOBAL |
| `aftertouch_vca` | AT → VCA | F32 | 0..1 | 0.20 | % | Performance | GLOBAL |
| `aftertouch_resonance` | AT → Reso | F32 | 0..1 | 0.35 | % | Performance | CR |
| `aftertouch_collapse` | AT → Collapse | F32 | 0..1 | 0.0 | % | Performance | TC |
| `modwheel_collapse` | MW → Collapse | F32 | 0..1 | 0.0 | % | Performance | TC |
| `macro_fracture` | Macro Fracture | F32 | 0..1 | 0.5 | % | Main | DF |
| `macro_resonance` | Macro Resonance | F32 | 0..1 | 0.5 | % | Main | CR |
| `macro_atmosphere` | Macro Atmosphere | F32 | 0..1 | 0.5 | % | Main | CA |
| `macro_collapse` | Macro Collapse | F32 | 0..1 | 0.5 | % | Main | TC |
| `macro_motion` | Macro Motion | F32 | 0..1 | 0.5 | % | Main | TM |
| `macro_tone` | Macro Tone | F32 | 0..1 | 0.5 | % | Main | CHAIN |

`voice_mode`: 0 Poly, 1 Mono, 2 Legato.  
`key_track` se suma a `cr_key_track` y al tracking de DF; no lo reemplaza.  
Los 6 `macro_*` son **legacy de performance** y se conservan con su semántica
de offset; no son los 11 controles de identidad.

### 7.3 Digital Fracture — 15 IDs

| ID | Nombre UI | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `df_on` | DF On | Bool | false/true | true | bool | Synthesis | DF |
| `df_level` | DF Level | F32 | 0..1 | 0.70 | % | Synthesis | DF |
| `df_pitch` | DF Pitch | F32 | -24..24 | 0 | st | Synthesis | DF |
| `df_fine` | DF Fine | F32 | -100..100 | 0 | ct | Synthesis | DF |
| `df_wave` | DF Wave | I32 | 0..5 | 0 | enum | Synthesis | DF |
| `df_pulse_width` | DF Width | F32 | 0.05..0.95 | 0.50 | % | Synthesis | DF |
| `df_fracture` | Fracture | F32 | 0..1 | 0.15 | % | Synthesis | DF |
| `df_fold` | Fold | F32 | 0..1 | 0.0 | % | Synthesis | DF |
| `df_detune` | DF Detune | F32 | 0..50 | 7 | ct | Synthesis | DF |
| `df_phase` | DF Phase | F32 | 0..1 | 0.0 | % | Synthesis | DF |
| `df_sub_level` | Sub | F32 | 0..1 | 0.0 | % | Synthesis | DF |
| `df_sub_octave` | Sub Oct | I32 | 1..2 | 1 | oct | Synthesis | DF |
| `df_noise_level` | DF Noise | F32 | 0..1 | 0.0 | % | Synthesis | DF |
| `df_noise_color` | Noise Color | I32 | 0..1 | 0 | enum | Synthesis | DF |
| `df_drive` | DF Drive | F32 | 0..1 | 0.20 | % | Synthesis | DF |

`df_wave`: 0 Saw, 1 Square, 2 Pulse, 3 Triangle, 4 Sine, 5 Fractured.  
`df_noise_color`: 0 White, 1 Pink.  
`df_sub_octave`: 1 = una octava abajo, 2 = dos octavas abajo.

### 7.4 Cinematic Resonance — 14 IDs

| ID | Nombre UI | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `cr_on` | CR On | Bool | false/true | true | bool | Synthesis | CR |
| `cr_level` | CR Level | F32 | 0..1 | 0.50 | % | Synthesis | CR |
| `cr_pitch` | CR Pitch | F32 | -24..24 | 0 | st | Synthesis | CR |
| `cr_material` | Material | I32 | 0..4 | 0 | enum | Synthesis | CR |
| `cr_decay_s` | Decay | F32 | 0.05..20 | 3.0 | s | Synthesis | CR |
| `cr_damping` | Damping | F32 | 0..1 | 0.35 | % | Synthesis | CR |
| `cr_brightness` | Brightness | F32 | 0..1 | 0.50 | % | Synthesis | CR |
| `cr_inharmonic` | Inharmonic | F32 | 0..1 | 0.25 | % | Synthesis | CR |
| `cr_excitation` | Excitation | F32 | 0..1 | 0.60 | % | Synthesis | CR |
| `cr_bow` | Bow | F32 | 0..1 | 0.0 | % | Synthesis | CR |
| `cr_stretch` | Stretch | F32 | 0.5..2.0 | 1.0 | ratio | Synthesis | CR |
| `cr_spread` | Spread | F32 | 0..1 | 0.50 | % | Synthesis | CR |
| `cr_resonance` | Resonance | F32 | 0..1 | 0.50 | % | Synthesis | CR |
| `cr_key_track` | CR Key Track | F32 | 0..1 | 0.70 | % | Synthesis | CR |

`cr_material`: 0 String, 1 Glass, 2 Metal, 3 Wood, 4 Stone.

### 7.5 Cosmic Atmosphere — 13 IDs

| ID | Nombre UI | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `ca_on` | CA On | Bool | false/true | true | bool | Synthesis | CA |
| `ca_level` | CA Level | F32 | 0..1 | 0.20 | % | Synthesis | CA |
| `ca_pitch` | CA Pitch | F32 | -24..24 | 0 | st | Synthesis | CA |
| `ca_detune` | CA Detune | F32 | 0..50 | 12 | ct | Synthesis | CA |
| `ca_voices` | Air Voices | I32 | 1..4 | 2 | voices | Synthesis | CA |
| `ca_formant` | Formant | F32 | 0..1 | 0.30 | % | Synthesis | CA |
| `ca_air` | Air | F32 | 0..1 | 0.50 | % | Synthesis | CA |
| `ca_noise` | CA Noise | F32 | 0..1 | 0.20 | % | Synthesis | CA |
| `ca_evolution` | Evolution | F32 | 0..1 | 0.30 | % | Synthesis | CA |
| `ca_spread` | CA Spread | F32 | 0..1 | 0.60 | % | Synthesis | CA |
| `ca_choir` | Choir | F32 | 0..1 | 0.0 | % | Synthesis | CA |
| `ca_octave_mix` | Octave | F32 | 0..1 | 0.0 | % | Synthesis | CA |
| `ca_phase` | CA Phase | F32 | 0..1 | 0.0 | % | Synthesis | CA |

### 7.6 Procedural Transient — 9 IDs

| ID | Nombre UI | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `pt_on` | PT On | Bool | false/true | true | bool | Synthesis | PT |
| `pt_level` | PT Level | F32 | 0..1 | 0.40 | % | Synthesis | PT |
| `pt_character` | Character | I32 | 0..4 | 0 | enum | Synthesis | PT |
| `pt_decay_ms` | PT Decay | F32 | 1..2000 | 180 | ms | Synthesis | PT |
| `pt_tone` | PT Tone | F32 | 0..1 | 0.50 | % | Synthesis | PT |
| `pt_velocity` | PT Velocity | F32 | 0..1 | 0.60 | % | Synthesis | PT |
| `pt_random` | PT Random | F32 | 0..1 | 0.10 | % | Synthesis | PT |
| `pt_resonator_send` | PT → CR | F32 | 0..1 | 0.70 | % | Synthesis | PT |
| `pt_direct_send` | PT Direct | F32 | 0..1 | 0.30 | % | Synthesis | PT |

`pt_character`: 0 Click, 1 Strike, 2 Bow, 3 Breath, 4 Shatter.

### 7.7 Temporal Modulation — 18 IDs

| ID | Nombre UI | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `tm_on` | TM On | Bool | false/true | true | bool | Temporal | TM |
| `tm_rate_hz` | Rate | F32 | 0.01..20 | 0.50 | Hz | Temporal | TM |
| `tm_sync` | Sync | Bool | false/true | true | bool | Temporal | TM |
| `tm_division` | Division | I32 | 0..8 | 3 | enum | Temporal | TM |
| `tm_shape` | Shape | I32 | 0..5 | 0 | enum | Temporal | TM |
| `tm_phase` | Phase | F32 | 0..1 | 0.0 | % | Temporal | TM |
| `tm_pitch_depth` | Pitch Depth | F32 | 0..1 | 0.08 | % | Temporal | TM |
| `tm_cutoff_depth` | Cutoff Depth | F32 | 0..1 | 0.15 | % | Temporal | TM |
| `tm_resonance_depth` | Reso Depth | F32 | 0..1 | 0.10 | % | Temporal | TM |
| `tm_pan_depth` | Pan Depth | F32 | 0..1 | 0.20 | % | Temporal | TM |
| `tm_collapse_depth` | Collapse Depth | F32 | 0..1 | 0.15 | % | Temporal | TM |
| `tm_chaos` | Chaos | F32 | 0..1 | 0.10 | % | Temporal | TM |
| `tm_step_count` | Steps | I32 | 1..16 | 8 | steps | Temporal | TM |
| `tm_step_smooth` | Step Smooth | F32 | 0..1 | 0.50 | % | Temporal | TM |
| `tm_per_voice` | Per Voice | Bool | false/true | true | bool | Temporal | TM |
| `tm2_rate_hz` | Drift Rate | F32 | 0.01..2 | 0.08 | Hz | Temporal | TM |
| `tm2_shape` | Drift Shape | I32 | 0..5 | 1 | enum | Temporal | TM |
| `tm2_depth` | Drift Depth | F32 | 0..1 | 0.15 | % | Temporal | TM |

`tm_shape` / `tm2_shape`: 0 Sine, 1 Triangle, 2 Saw Up, 3 Saw Down, 4 Square,
5 Random.  
`tm_division`: 0 1/1, 1 1/2, 2 1/4, 3 1/8, 4 1/16, 5 1/4T, 6 1/8T, 7 1/16T,
8 1/32.  
En v2, TM es modulación **secundaria**; el movimiento principal lo produce el
scheduler C0–C4 y la máquina de etapas.

### 7.8 Temporal Collapse — 15 IDs

| ID | Nombre UI | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `tc_on` | TC On | Bool | false/true | true | bool | Temporal | TC |
| `tc_amount` | Collapse | F32 | 0..1 | 0.25 | % | Temporal | TC |
| `tc_freeze` | Freeze | Bool | false/true | false | bool | Temporal | TC |
| `tc_freeze_amount` | Freeze Amount | F32 | 0..1 | 0.50 | % | Temporal | TC |
| `tc_time` | Time | F32 | 0..1 | 0.35 | % | Temporal | TC |
| `tc_feedback` | Feedback | F32 | 0..0.95 | 0.35 | % | Temporal | TC |
| `tc_diffusion` | Diffusion | F32 | 0..1 | 0.40 | % | Temporal | TC |
| `tc_damping` | Damping | F32 | 0..1 | 0.50 | % | Temporal | TC |
| `tc_pitch_drift` | Pitch Drift | F32 | 0..1 | 0.15 | % | Temporal | TC |
| `tc_pitch_quantize` | Quantize | I32 | 0..3 | 0 | enum | Temporal | TC |
| `tc_pulse_division` | Pulse Div | I32 | 0..8 | 4 | enum | Temporal | TC |
| `tc_pulse_depth` | Pulse Depth | F32 | 0..1 | 0.0 | % | Temporal | TC |
| `tc_blur` | Blur | F32 | 0..1 | 0.30 | % | Temporal | TC |
| `tc_mix` | Mix | F32 | 0..1 | 0.30 | % | Temporal | TC |
| `tc_routing` | Routing | I32 | 0..2 | 0 | enum | Temporal | TC |

`tc_time`: 0 = 5 ms, 1 = 500 ms, curva logarítmica.  
`tc_pitch_quantize`: 0 Off, 1 Semitone, 2 Fifth, 3 Octave.  
`tc_pulse_division`: misma tabla que `tm_division`.  
`tc_routing`: 0 Serial, 1 Send, 2 Parallel.  
`tc_pulse_depth` queda como **compatibilidad**: la identidad usa gaps del
scheduler, no un gate regular.

### 7.9 Chain — 17 IDs

| ID | Nombre UI | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `chain_drive` | Drive | F32 | 0..1 | 0.10 | % | Synthesis | CHAIN |
| `chain_tone` | Tone | F32 | -1..1 | 0.0 | bipolar | Synthesis | CHAIN |
| `chain_eq_low_db` | EQ Low | F32 | -12..12 | 0.0 | dB | Synthesis | CHAIN |
| `chain_eq_mid_db` | EQ Mid | F32 | -12..12 | 0.0 | dB | Synthesis | CHAIN |
| `chain_eq_high_db` | EQ High | F32 | -12..12 | 0.0 | dB | Synthesis | CHAIN |
| `chorus_on` | Chorus | Bool | false/true | true | bool | Synthesis | CHAIN |
| `chorus_rate` | Chorus Rate | F32 | 0.05..8 | 0.40 | Hz | Synthesis | CHAIN |
| `chorus_depth` | Chorus Depth | F32 | 0..1 | 0.30 | % | Synthesis | CHAIN |
| `chorus_mix` | Chorus Mix | F32 | 0..1 | 0.20 | % | Synthesis | CHAIN |
| `reverb_on` | Reverb | Bool | false/true | true | bool | Synthesis | CHAIN |
| `reverb_mode` | Reverb Mode | I32 | 0..2 | 0 | enum | Synthesis | CHAIN |
| `reverb_size` | Reverb Size | F32 | 0..1 | 0.60 | % | Synthesis | CHAIN |
| `reverb_decay_s` | Reverb Decay | F32 | 0.2..20 | 4.0 | s | Synthesis | CHAIN |
| `reverb_damping` | Reverb Damp | F32 | 0..1 | 0.50 | % | Synthesis | CHAIN |
| `reverb_predelay_ms` | Pre-Delay | F32 | 0..200 | 20 | ms | Synthesis | CHAIN |
| `reverb_mix` | Reverb Mix | F32 | 0..1 | 0.30 | % | Synthesis | CHAIN |
| `reverb_width` | Reverb Width | F32 | 0..1 | 0.90 | % | Synthesis | CHAIN |

`reverb_mode`: 0 Plate, 1 Hall, 2 Gated.

### 7.10 Advanced — 11 IDs

| ID | Nombre UI | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `oversample` | Oversample | I32 | 0..2 | 1 | enum | Advanced | ADV |
| `quality` | Quality | I32 | 0..2 | 1 | enum | Advanced | ADV |
| `rng_seed` | RNG Seed | I32 | 0..65535 | 0 | int | Advanced | ADV |
| `resonator_modes` | Modes | I32 | 4..16 | 8 | modes | Advanced | CR |
| `smoothing_ms` | Smoothing | F32 | 1..100 | 12 | ms | Advanced | ADV |
| `dc_block_on` | DC Block | Bool | false/true | true | bool | Advanced | ADV |
| `phase_random` | Phase Random | F32 | 0..1 | 0.40 | % | Advanced | DF |
| `voice_steal_mode` | Steal Mode | I32 | 0..2 | 0 | enum | Advanced | GLOBAL |
| `mono_retrigger` | Mono Retrig | Bool | false/true | true | bool | Performance | GLOBAL |
| `midi_channel` | MIDI Channel | I32 | 0..16 | 0 | ch | Advanced | GLOBAL |
| `osc_drift` | Osc Drift | F32 | 0..1 | 0.15 | % | Advanced | DF |

`oversample`: 0 = 1×, 1 = 2×, 2 = 4×.  
`quality`: 0 Draft, 1 Normal, 2 High.  
`voice_steal_mode`: 0 Oldest, 1 Quietest, 2 Lowest.  
`midi_channel`: 0 = Omni, 1..16 = filtro; MPE requiere 0.  
`resonator_modes` es un límite duro; `quality` puede reducirlo aún más
(Draft = 4, Normal = 8, High = 16) sin cambiar el valor guardado.

### 7.11 Controles de identidad — 11 IDs nuevos

Estos son los **11 controles** de la identidad v2. Se agregan al final del
contrato. Defaults de compatibilidad: `id_density = 0,50`; el resto `0,00`.
Con todos en default y `id_fracture = 0`, el motor nuevo está en bypass.

| Control | Tipo | ID | Rango | Default | Unidad | Categoría | Motor | Destino principal | Curva |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FRACTURE | M | `id_fracture` | 0–1 | 0.00 | % | Identity | STAGE | Etapa + capas A/B/C | S, meseta 0,42–0,68 |
| SHATTER | E | `id_shatter` | 0–1 | 0.00 | % | Identity | LAYER_A | Burst generator A | Exponencial |
| DENSITY | E | `id_density` | 0–1 | 0.50 | % | Identity | SCHED | Eventos/s | Logarítmica |
| INSTABILITY | E | `id_instability` | 0–1 | 0.00 | % | Identity | SCHED | Clocks + resets | Lineal con umbral |
| METALLIC | E | `id_metallic` | 0–1 | 0.00 | % | Identity | LAYER_B | Material B + CR | Exponencial |
| SUCTION | E | `id_suction` | 0–1 | 0.00 | % | Identity | LAYER_C | Sub drop + implosión | Cuadrática |
| TEARING | E | `id_tearing` | 0–1 | 0.00 | % | Identity | LAYER_B | PM + fase + 2–8 kHz | Exponencial |
| COLLAPSE | M | `id_collapse` | 0–1 | 0.00 | % | Identity | TC | TC + capas C/D | S, con histéresis |
| EVOLUTION | M | `id_evolution` | 0–1 | 0.00 | % | Identity | STAGE | Etapa + drift | Lineal lenta |
| VOID | M | `id_void` | 0–1 | 0.00 | % | Identity | LAYER_E | Silencio + reverb | Cuadrática |
| RESONANCE | H | `id_resonance` | 0–1 | 0.00 | % | Identity | CR | CR + capas B/D | Logarítmica |

Tipos: **M** macro, **E** motor, **H** híbrido. Los macros no reemplazan a los
parámetros de motor: los modulan. Un macro en 0,5 no debe sonar igual que un
motor en 0,5 si el motor tiene otra curva.

**Lectura musical de cada control:**

- `id_fracture`: a 0,10 el sonido “respira mal”; a 0,30 el pulso se adelanta; a
  0,55 se rompe; a 0,75 cae; a 0,95 queda el vacío. No es un drive ni un mix.
- `id_shatter`: de “chispa” a “vidrio roto”; 0,5 ya es audible; 1,0 exige cupo
  de high-mid.
- `id_density`: cambia la frecuencia de eventos, no el timbre; 0,5 es neutro
  respecto de la etapa.
- `id_instability`: el pulso se cae y vuelve; punto musical 0,35–0,55.
- `id_metallic`: de material orgánico a metal tenso; siempre con damping.
- `id_suction`: a 0,2 es una sombra; a 0,8 es una caída; siempre con destino.
- `id_tearing`: a 0,3 ya se oye; a 0,8 es extremo; METALLIC da el material,
  TEARING lo rompe.
- `id_collapse`: estira, congela, difumina y cae; no es lineal.
- `id_evolution`: el gesto cambia solo en 2–20 s; 0,5 neutro.
- `id_void`: más silencio, más ducking, más espacio negativo; no es “más
  reverb”.
- `id_resonance`: de seco a catedral; compite con VOID por el espacio.

### 7.12 Mapeo de los 11 controles a motores

| Control | Parámetros/motores que modula | Efecto audible |
| --- | --- | --- |
| FRACTURE | `stage_target`, presencia A/B/C, densidad base, tilt, `p_reset` | Lleva el gesto de estable a roto |
| SHATTER | `K` del burst, ganancia A, `p_burst`, variación de duración | Más micro-pulsos y bursts |
| DENSITY | `λ` del scheduler, `Δ_ref`, refractory | Más o menos eventos por segundo |
| INSTABILITY | `σ`, `p_reset`, drift C1–C4, `phase_random` | Más jitter y pérdida de fase |
| METALLIC | `cr_material`, `cr_inharmonic`, `df_fold`, `chain_eq_high_db` | Más metal inarmónico |
| SUCTION | `df_sub_level`, `tc_time`, `tc_pitch_drift`, `reverb_predelay_ms` | Sub drop, reverse, implosión |
| TEARING | `df_fracture`, `df_fold`, `cr_resonance`, `df_drive` | Desgarro espectral |
| COLLAPSE | `tc_amount`, `tc_freeze`, `tc_blur`, `tc_feedback` | Freeze, smear y caída |
| EVOLUTION | `ca_evolution`, `tm2_rate_hz`, `tm2_depth`, etapa | Deriva lenta del gesto |
| VOID | `reverb_mix`, `tc_freeze`, `master_gain`, `pt_level` | Silencio y espacio negativo |
| RESONANCE | `cr_level`, `cr_decay_s`, `cr_brightness`, `cr_excitation` | Más cuerpo y cola modal |

Los destinos son **modulaciones**, no reemplazos. El valor efectivo se calcula
en `mod_matrix.rs` una vez por bloque y se limita al rango del parámetro base.

### 7.13 Macros legacy: convivencia y migración

Los 6 macros actuales se conservan como offsets de performance y
compatibilidad. No se renombran, no se reutilizan y no cambian su fórmula
`d = (macro - 0.5) * 2`.

| Macro legacy | Default | Rol en v2 | Relación con `id_*` | Acción |
| --- | --- | --- | --- | --- |
| `macro_fracture` | 0.5 | Offset de DF | No es `id_fracture`; no controla etapa | Se mantiene; los presets v2 lo dejan en 0.5 |
| `macro_resonance` | 0.5 | Offset de CR | Complementa `id_resonance` | Se mantiene; puede sumar cuerpo |
| `macro_atmosphere` | 0.5 | Offset de CA | Complementa `id_evolution`/D | Se mantiene |
| `macro_collapse` | 0.5 | Offset de TC | Complementa `id_collapse` | Se mantiene; el ribbon puede moverlo |
| `macro_motion` | 0.5 | Offset de TM | No reemplaza `id_instability` | Se mantiene como modulación secundaria |
| `macro_tone` | 0.5 | Offset de Chain | Complementa `id_metallic`/EQ | Se mantiene |

Reglas de migración:

1. **Congelar v0.2.1** como baseline de comparación (`814f645`).
2. **Agregar los 11 IDs al final** del contrato (144); no renumerar.
3. **Defaults de compatibilidad:** `id_density = 0,50`; los otros 10 en `0,00`.
4. **Bypass:** con `id_fracture = 0` y los demás en default, el scheduler no
   emite eventos de identidad y las capas A–E quedan en bypass.
5. **Presets v1:** cargan con los `id_*` en default y suenan igual que v0.2.1.
   Los 6 `macro_*` conservan sus valores guardados.
6. **Migración explícita:** un preset v1 puede “migrar a identidad” con una
   herramienta que proponga valores; no es automática y no cambia el original.
7. **Sin reutilización:** no se reutilizan `macro_fracture`, `macro_resonance`
   ni `macro_collapse` como `id_*`; eso cambiaría el significado de presets v1.
8. **Alternativa 141 rechazada:** reutilizar 3 macros ahorra IDs pero rompe la
   semántica de los presets y obliga a remapear cada banco. No se recomienda
   para release.

Ejemplo de convivencia:

```text
valor_efectivo = clamp(base + macro_offset + id_offset + performance)
```

Con `macro_* = 0.5`, `macro_offset = 0`. Con `id_fracture = 0` y el resto en
default, `id_offset = 0` para los motores nuevos.

### 7.14 Curvas y suavizado

| Tipo | Curva | Suavizado |
| --- | --- | --- |
| Ganancias/niveles | lineal en dB o % | one-pole 10–20 ms |
| Tiempos de envelope/decay | logarítmica | one-pole 20–30 ms |
| Frecuencias/cutoff | logarítmica | un polo en log2, 15–25 ms |
| Ratios | logarítmica | one-pole 20 ms |
| Enums/bools | paso | snap en boundary de bloque, crossfade de 5 ms si afecta audio |
| Mezclas | lineal | 15 ms |
| `id_fracture` | S por tramos con meseta | one-pole 0,3–2,5 s |
| `id_density` | logarítmica 0,5×–2× | one-pole 50–200 ms |
| `id_instability` | lineal con umbral 0,15 | one-pole 20–80 ms |
| `id_suction` | cuadrática | one-pole 20–100 ms |
| `id_void` | cuadrática | one-pole 20–100 ms |

`SmoothingStyle` de nice-plug se usa para parámetros host; el engine tiene sus
propios `OnePole` para valores derivados (macros, MPE, modulación, scheduler).

### 7.15 Conteo y validación del contrato

| Grupo | IDs | Subtotal |
| --- | ---: | ---: |
| Main y Performance | 21 | 21 |
| Digital Fracture | 15 | 36 |
| Cinematic Resonance | 14 | 50 |
| Cosmic Atmosphere | 13 | 63 |
| Procedural Transient | 9 | 72 |
| Temporal Modulation | 18 | 90 |
| Temporal Collapse | 15 | 105 |
| Chain | 17 | 122 |
| Advanced | 11 | 133 |
| Controles de identidad | 11 | **144** |

Validaciones obligatorias:

- 144 IDs únicos, sin duplicados ni renombres.
- Exactamente 11 IDs con prefijo `id_`: `id_fracture`, `id_shatter`,
  `id_density`, `id_instability`, `id_metallic`, `id_suction`, `id_tearing`,
  `id_collapse`, `id_evolution`, `id_void`, `id_resonance`.
- Los 11 `id_*` tienen rango 0–1, categoría `Identity` y default de
  compatibilidad.
- Los 6 `macro_*` siguen presentes, con default 0.5 y semántica de offset.
- Ningún ID baseline cambia de rango, default o motor.
- El test falla si el total no es 144 o si un `id_*` falta.

---

## 8. Contratos de interfaces v2

Esta sección describe los contratos objetivo. No es código final. Las firmas
concretas de v0.2.1 se conservan en la implementación baseline; v2 agrega tipos
y campos, no reemplaza los existentes.

### 8.1 Principios

- Dispatch estático; no `dyn` en el camino de audio.
- Snapshots `Copy`, sin `Vec`, `String`, `Arc` ni referencias.
- Buffers reservados en `prepare()`; render sin allocations.
- El scheduler produce eventos; las capas consumen eventos y estado.
- El engine no lee nice-plug directamente: recibe snapshots.

### 8.2 Tipos base

| Tipo | Campos/rol | Invariante |
| --- | --- | --- |
| `NoteContext` | note, velocity, channel, note_id, tuning, timbre, pressure, seed | `Copy`, sin alloc |
| `TransportSnapshot` | playing, tempo, pos_beats, pos_samples, time_sig, sample_rate | Válido o fallback 120 BPM |
| `ModClock` | lfo1, lfo2, step, chaos, phase | Control-rate, `Copy` |
| `ModFrame` | pitch, cutoff, resonance, pan, collapse | Por voz, `Copy` |
| `LayerFrame` | shatter, tearing, suction, disintegration, impact, duck | Por voz/bloque |
| `SchedulerEvent` | tipo, sample, duración, capa, prioridad, seed | Sample-exact, `Copy` |
| `StageState` | etapa, etapa_objetivo, dwell, crossfade, dirección | Global, atómico para UI |
| `PrepareContext` | sample_rate, max_block, max_oversample | Inmutable en render |
| `StereoFrame` | left, right | `Copy` |

### 8.3 Snapshot de parámetros

`FractureParams` contiene sub-structs `Copy`:

| Sub-struct | Contenido | Origen |
| --- | --- | --- |
| `MainParams` | main, performance, macros legacy | §7.2 |
| `DfParams` | 15 parámetros DF | §7.3 |
| `CrParams` | 14 parámetros CR | §7.4 |
| `CaParams` | 13 parámetros CA | §7.5 |
| `PtParams` | 9 parámetros PT | §7.6 |
| `TmParams` | 18 parámetros TM | §7.7 |
| `TcParams` | 15 parámetros TC | §7.8 |
| `ChainParams` | 17 parámetros Chain | §7.9 |
| `AdvParams` | 11 parámetros Advanced | §7.10 |
| `IdentityParams` | 11 `id_*` + estado de etapa | §7.11 |

`FractureParams::effective()` aplica macros legacy, `id_*`, `key_track`,
aftertouch, modwheel y clamp; se llama una vez por bloque. No aloca.

### 8.4 Eventos internos

| Variante | Campos | Uso |
| --- | --- | --- |
| `NoteOn` | timing, note, velocity, channel, note_id | Voice manager |
| `NoteOff` | timing, note, channel, note_id | Voice manager |
| `PolyPressure` | timing, note, pressure, channel, note_id | MPE |
| `ChannelPressure` | timing, pressure, channel | MPE |
| `PitchBend` | timing, value, channel | MPE |
| `Timbre` | timing, value, channel | CC74 |
| `Tuning` | timing, semitones, channel, note_id | MPE |
| `AllSoundOff` | — | Panic |
| `AllNotesOff` | — | Panic |

El array es fijo (`[SynthEvent; MAX_EVENTS]`); no se usa `Vec` ni `push`.

### 8.5 Voice y capas

| Elemento | Contrato |
| --- | --- |
| `Voice` | Estado de nota, pan, gain, DF, CR, CA, PT, `layers`, `scheduler`, envelopes |
| `layers` | `LayerA`, `LayerB`, `LayerC`, `LayerD` por voz; E es global |
| `scheduler` | Instancia por voz para A/B; recibe `voice_seed` |
| `note_on` | Reinicia capas, agenda primer evento, dispara PT |
| `note_off` | Libera la voz cuando amp, CR y capas están bajo −90 dBFS |
| `render_add` | Suma al bus; no reemplaza |
| `tail_active` | Verdadero si queda cola de CR, D o TC |

### 8.6 Engine

| Componente | Rol |
| --- | --- |
| `VoiceManager` | 16 voces, stealing, MPE, sustain |
| `Scheduler` | Relojes C0–C4, cola de eventos, prioridad |
| `StageEngine` | 5 etapas, histéresis, dwell, crossfade |
| `ImpactSilence` | Capa E global, ducking, bloom |
| `TemporalCollapse` | Delay/freeze/blur del bus |
| `Chain` | Drive/EQ/chorus/reverb/width/limiter |
| `Decimator` | 2×/4×, latencia 50 samples |
| `SharedState` | Telemetría atómica |

Orden de `process_block`:

1. `let p = params.effective();`
2. actualizar `StageEngine` y `Scheduler` con transporte y `p.identity`;
3. procesar eventos MIDI en orden de `timing` y renderizar sub-bloques;
4. renderizar voces con `LayerFrame` y eventos sample-exact;
5. decimar si `oversample > 1`;
6. `ImpactSilence` global (ducking, silencio, bloom);
7. `TemporalCollapse` con frame global;
8. `Chain` y limiter;
9. publicar medidores, etapa, densidad, IOI y CPU;
10. no alocar.

### 8.7 SharedState y UI↔audio

| Campo | Tipo | Uso |
| --- | --- | --- |
| `active_voices` | AtomicU32 | Header |
| `voice_notes` | [AtomicU32; 16] | LEDs |
| `voice_pressure` | [AtomicU32; 16] | MPE |
| `voice_mask` | [AtomicU32; 16] | Capas activas |
| `peak_left/right` | AtomicU32 | Meter |
| `cpu_percent` | AtomicU32 | Header |
| `freeze_active` | AtomicBool | UI |
| `stage` | AtomicU32 | Timeline |
| `density_events_s` | AtomicU32 | Timeline |
| `ioi_cv` | AtomicU32 | Timeline |
| `silence_active` | AtomicBool | UI |
| `tempo_bpm` | AtomicU32 | Header |
| `ring` | CommandRing | Audición/panic |

Reglas:

- `SharedState` usa `AtomicU32`/`AtomicBool` con `Relaxed` para telemetría y
  `Acquire/Release` para el ring.
- El editor nunca bloquea el audio. El audio nunca espera al editor.
- Los parámetros musicales no pasan por el ring: van por `ParamSetter` →
  `Params` → `snapshot()`.
- El ring es solo para audición y panic, igual que NOCTYRA.

### 8.8 Plugin wrapper

| Elemento | Contrato |
| --- | --- |
| `KlyntoneFracture` | `params`, `shared`, `engine` |
| `Plugin` | NAME, VENDOR, AUDIO_IO_LAYOUTS, MIDI_INPUT, MIDI_OUTPUT, process |
| `Vst3Plugin` | CLASS_ID, SUBCATEGORIES |
| `ClapPlugin` | feature opcional; mismo `.so` |
| Editor | canvas 1280×800, IDENTITY como página inicial |

### 8.9 Presets

| Elemento | Contrato |
| --- | --- |
| `Preset` | name, category, description, tags, values, schema |
| `values` | `BTreeMap<String, f32>` con IDs nativos |
| `parse_bank` | tolerante; IDs desconocidos se ignoran con warning |
| `apply_preset` | `preview_normalized` + `_internal_set_normalized_value` |
| `migrate_v1_to_v2` | agrega defaults de `id_*`; no remapea |
| `schema` | `klyntone.fracture.presets`, `version: 2` |

El parser y la UI pueden usar `Vec`/`BTreeMap`/`String`; esas rutas corren en UI
o en el hilo de carga, nunca desde `Engine::process_block`.

---

## 9. Real-time safety v2

### 9.1 Reglas absolutas del hilo de audio

| Regla | Implementación |
| --- | --- |
| Sin allocations | Todos los buffers en `prepare`; arrays fijos; sin `Vec`, `Box`, `String`, `format!` en `process`. |
| Sin locks | Atómicos y ring SPSC; nunca `Mutex`, `RwLock`, `parking_lot`. |
| Sin I/O | Sin archivos, red, logging con formato, `println!`. |
| Sin syscalls | Sin `Instant::now` dentro del loop de samples; CPU medida por bloque con contador externo. |
| Sin pánico | Índices acotados; `get`/clamp; no `unwrap` en rutas de audio. |
| Sin NaN/Inf | Guardas por etapa; reset de voz/efecto; salida 0. |
| Sin denormals | Flush `< 1e-20` en estados y salidas; DC blocker. |
| Sin dependencia del block size | Scheduler y eventos son sample-exact; dos renders con distinto bloque son equivalentes. |

### 9.2 Preasignación

`prepare(sample_rate, max_block)` reserva:

| Recurso | Cota |
| --- | --- |
| 16 voces | `[Voice; 16]` |
| Modos de resonancia | `16 * MAX_RESONATOR_MODES` filtros |
| Air voices | `16 * 4` osciladores |
| Decimador | 2 × 401 taps + delay de 401 |
| Colapso | 2 × delay de 500 ms a 4× + allpass |
| Reverb FDN | 8 líneas + predelay 200 ms a 4× |
| Eventos MIDI | `[SynthEvent; 2048]` |
| Scheduler | 5 relojes × cola fija de 16 eventos por reloj |
| Capas | Buffers de voz A–D; E global |
| Step sequencer | `[f32; 16]` |
| Expresión MPE | `[NoteExpression; 64]` |

Memoria objetivo: menos de 24 MiB por instancia a 2×; menos de 40 MiB a 4×. No
se redimensiona ningún buffer durante el render.

### 9.3 Límites

- `MAX_VOICES = 16` es duro. `voice_count` solo puede bajar.
- `MAX_RESONATOR_MODES = 16` es duro. `quality` y `resonator_modes` solo bajan.
- `MAX_AIR_VOICES = 4` es duro.
- `MAX_EVENTS = 2048` por bloque; si el host manda más, se descartan los
  sobrantes y se registra un contador atómico.
- Cola del scheduler: 16 eventos por reloj; si se llena, gana prioridad y se
  descarta el evento de menor prioridad, nunca se aloca.
- El banco modal nunca supera 16 modos por voz; no hay voces dinámicas.

### 9.4 RNG determinista y streams

- `XorShift32` con estado `u32`, sin dependencia de `rand`.
- Semilla por voz: `rng_seed ^ (note as u32) << 8 ^ (channel as u32) << 16 ^
  sequence`.
- Streams separados por capa y por función: A burst, A pan, B pitch, C noise,
  D grain, E impact, scheduler jitter.
- `phase_random`, `pt_random`, `tm_chaos`, `ca_evolution` y el scheduler usan
  el mismo RNG por voz con offsets distintos para no correlacionar.
- No se usa tiempo del sistema, direcciones de memoria ni orden de UI como
  semilla.
- Dos renders con la misma semilla, parámetros y MIDI son idénticos.

### 9.5 Smoothing

- Parámetros continuos: one-pole con `smoothing_ms` (12 ms default).
- Frecuencias de filtro: suavizado en `log2`.
- Ganancias: suavizado lineal en amplitud.
- Eventos de scheduler: crossfade local de 0,5–4 ms; nunca un salto de un
  sample.
- Enums: se aplican en boundary de bloque; si cambian una etapa audible, se
  hace crossfade de 5 ms o reset de fase controlado.
- Cambio de preset: `ParamSetter` actualiza params; el engine detecta un
  `preset_epoch` atómico y hace reset de voces/efectos en el próximo bloque.
- Cambio de etapa: crossfade de 0,4–2,5 s según la transición; nunca corta la
  cola.

### 9.6 Oversampling selectivo

- El bus de voces se renderiza a `base * factor`, con decimador FIR Kaiser por
  canal. Factores 1×, 2×, 4×.
- El colapso y la cadena corren a rate base. La saturación de la cadena usa
  ADAA/tanh; si el test de alias falla, se agrega un stage 2× local sin cambiar
  la latencia global.
- El decimador es el mismo diseño de NOCTYRA: 201 taps a 2×, 401 a 4×, cutoff
  0.475 de la rate base, Kaiser beta 7.86, ~80 dB de stopband, 50 samples de
  latencia.
- `oversample = 0` (1×) no usa decimador y reporta latencia 0.

### 9.7 Denormals y estabilidad

- `flush_denormal(x)` devuelve 0 si `|x| < 1e-20`.
- DC blocker de un polo a 5 Hz después del bus de voces y después de CR/TC.
- Resonadores: `Q` máximo acotado (por ejemplo 80), feedback de CR ≤ 0.85,
  feedback de TC ≤ 0.95.
- Si una voz produce `!is_finite`, se llama `kill()` y se publica `nan_events`.
- Si el colapso, la reverb o una capa producen `!is_finite`, se resetean sus
  buffers y se devuelve 0 por un bloque.
- Tests de 10 minutos con feedback máximo, 16 voces y scheduler activo no deben
  producir NaN, Inf ni denormals.

### 9.8 Sample-rate independence

- Tiempos en ms/s, frecuencias en Hz, pitches en semitonos/cents.
- Coeficientes calculados desde `sample_rate` en `prepare`/`set_params`.
- `cutoff` clamp a `0.45 * sample_rate`.
- Relojes sync usan `beats_per_cycle * 60 / tempo`; free usan Hz.
- Reverb/delay usan tiempos en ms y se recalculan si cambia la rate.
- El scheduler produce los mismos eventos musicales a 44.1, 48, 96 y 192 kHz;
  los samples exactos se recalculan, la semilla no cambia.

### 9.9 Voice stealing y clicks

- Fade de 2 ms al robar; el nuevo note-on espera al final del fade.
- Reset de fase del DF en el primer cruce por cero dentro de 1 ms si es
  posible; si no, phase = 0.
- CR se re-excita desde cero; CA arranca con fase nueva; PT se dispara; las
  capas resetean su scheduler local.
- El envelope de amp de la voz robada baja a 0 antes de reutilizar el slot.
- Test: 32 note-ons con 16 voces, sin discontinuidad > 0.05 en la salida
  normalizada.

### 9.10 Latencia

| Modo | Latencia reportada |
| --- | --- |
| 1× | 0 samples |
| 2× | 50 samples |
| 4× | 50 samples |
| Limiter | 0 samples (zero-lookahead) |
| Scheduler/E | 0 samples |
| Resto | 0 samples |

A 48 kHz, 50 samples = 1.04 ms.

---

## 10. UI v2

### 10.1 Principios

- La UI es una consola cinematográfica, no un panel de laboratorio.
- La página inicial es **MAIN**, con el Event Field; **IDENTITY** es la página
  de mapa de capas y controles.
- La rail IDENTITY es global y muestra los 11 controles de identidad.
- Los 6 macros legacy viven en ADVANCED, no en la rail principal.
- Reutiliza `klyntone-plugin-common` sin duplicar tokens.
- Canvas de referencia 1280×800; se escala uniformemente y se letterboxea.
- Ningún control crítico depende solo del color.

### 10.2 Estructura

```text
┌──────────────────────────────────────────────────────────────────────┐
│ HEADER: logo | preset browser | prev/next | BPM/Sync | CPU | voices  │
├──────────────┬───────────────────────────────────────────────────────┤
│ IDENTITY RAIL│ PAGE                                                  │
│ FRACTURE     │  MAIN / IDENTITY / FRACTURE / RESONANCE /             │
│ 11 knobs     │  ATMOSPHERE / TRANSIENT / TEMPORAL / OUTPUT           │
│ 2×6 + STAGE  │                                                       │
│              │  controls + visualizer + help text                    │
│              │                                                       │
│ [ADVANCED]   │                                                       │
├──────────────┴───────────────────────────────────────────────────────┤
│ FOOTER: keyboard 2 octavas | voice LEDs | aftertouch bars | meter     │
└──────────────────────────────────────────────────────────────────────┘
```

### 10.3 Página IDENTITY y los 11 controles

IDENTITY organiza los 11 controles en cuatro grupos, no en una fila de knobs
indistintos:

| Grupo | Controles | Función |
| --- | --- | --- |
| GESTO | FRACTURE, EVOLUTION, VOID | Dramaturgia |
| TIEMPO | DENSITY, INSTABILITY, COLLAPSE | Scheduler y relojes |
| MATERIA | SHATTER, METALLIC, TEARING | Textura y rotura |
| GRAVEDAD | SUCTION, RESONANCE | Sub, cuerpo, implosión |

Cada control muestra valor 0–1, nombre, tipo (M/E/H) y un tooltip con sus
destinos. Los macros tienen una marca de meseta cuando corresponde
(`id_fracture` 0,42–0,68; `id_collapse` con histéresis).

La página incluye:

- un indicador de etapa actual y objetivo;
- un medidor de densidad (eventos/s);
- un indicador de silencio/void;
- un acceso a TIMELINE para ver los relojes y la cola de eventos.

### 10.4 Rail y macros legacy

- La rail IDENTITY muestra **11 knobs** en 2 columnas × 6 filas, con FRACTURE
  como knob héroe y una celda STAGE derivada. Es global: no se duplica por
  página y no hay toggle 4/11.
- Los controles se agrupan en GESTO, TIEMPO, MATERIA y GRAVEDAD; la capa y el
  tipo (M/E/H) se muestran en el chip de cada knob.
- Los 6 macros legacy (`macro_fracture`, `macro_resonance`, `macro_atmosphere`,
  `macro_collapse`, `macro_motion`, `macro_tone`) viven en ADVANCED con una
  etiqueta “v0.2.1 compatibility”.
- El ribbon horizontal se mantiene como “TEMPORAL SCRUB” para
  `macro_collapse` y `tm_chaos`; no es un pitch bend.

### 10.5 Páginas

La UI v2 tiene **8 páginas**. El detalle de layout, controles y estados está en
[`TEMPORAL_FRACTURE_UI_SPEC.md`](TEMPORAL_FRACTURE_UI_SPEC.md) §3–§6.

| Página | Contenido | Widgets principales |
| --- | --- | --- |
| **MAIN** | Event Field, agujero negro, carriles A–E, etapas, freeze/collapse, teclado | `EventScope`, `StageRuler`, `Knob`, `PianoKeyboard` |
| **IDENTITY** | Mapa A–E, 11 controles, etapa, densidad, silencio | `Knob`, `StageBadge`, `LayerMeter` |
| **FRACTURE** | DF, shatter, scheduler, IOI, gaps y phase resets | `Knob`, `EventScope`, `IoiHistogram` |
| **RESONANCE** | CR, material, parciales, decay, resonance, tearing | `Knob`, `NeonSlider`, espectro |
| **ATMOSPHERE** | CA, aire, ruido, formantes, coro y evolución | `Knob`, `Segmented`, `LayerMeter` |
| **TRANSIENT** | PT, ataque, caracteres, velocity, routing | `Knob`, `TransientScope` |
| **TEMPORAL** | modulación, C0–C4, freeze, collapse y void shape | `ClockStrip`, `FreezeField`, `NeonButton` |
| **OUTPUT** | drive, EQ, chorus, reverb, width, limiter y master | `NeonSlider`, `StereoMeter`, `FlowChain` |

ADVANCED es un drawer, no una página: contiene los 10 IDs Advanced, los 6
macros legacy y el diagnóstico.

### 10.6 Visualizadores

- **Stage badge:** etapa actual, objetivo, dwell y dirección; no es solo color.
- **Density meter:** eventos/s y objetivo de la etapa.
- **IOI histogram:** distribución de intervalos; un pico estrecho indica grilla.
- **Event scope:** cola de eventos con prioridad y capa.
- **Layer meter:** nivel y banda de A–E; muestra qué capa domina.
- **Freeze field:** diagrama de delay/freeze con el tiempo actual.
- **DF scope:** fase de la copia fracturada y principal.
- **CR modes:** barras de decay por modo.
- **Transient scope:** envelope del ataque.

Los visualizadores leen snapshots atómicos o copias de UI; nunca bloquean el
audio. Se actualizan a 30–60 fps y se desactivan si la ventana no está visible.

### 10.7 Navegación y teclado

| Acción | Atajo |
| --- | --- |
| Página siguiente/anterior | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| Página 1..8 | `Ctrl+1`..`Ctrl+8` |
| MAIN | `Ctrl+1` |
| IDENTITY | `Ctrl+2` |
| Preset browser | `Ctrl+P` |
| Preset anterior/siguiente | `[` / `]` o flechas del header |
| Cerrar popover/browser | `Esc` |
| Ajuste fino | `Shift` + drag |
| Reset de control | doble click |
| Foco siguiente/anterior | `Tab` / `Shift+Tab` |
| Ajustar con teclado | flechas; `PageUp/Down` coarse; `Home/End` min/max |
| Panic | `Ctrl+.` |

No hay atajos que dependan de una sola tecla sin foco, salvo `Esc` para cerrar.

### 10.8 Accesibilidad

- Cada control usa `response.widget_info(...)`, como el editor de NOCTYRA.
- Roles: `Slider` para knobs/sliders, `Button` para toggles, `ComboBox` para
  enums, `Tab` para páginas, `CheckBox` para bools, `Group` para paneles.
- `accesskit` anuncia nombre, valor, unidad y estado; los medidores anuncian
  “−12.3 dB” no solo una barra.
- Focus ring visible; contraste de texto ≥ 4.5:1.
- No usar color como único indicador: etapa, silencio y densidad tienen texto.
- Soporte de zoom/HiDPI.
- `reduced motion` desactiva halos y animaciones decorativas.
- Tooltips con ID estable y valor nativo.

### 10.9 Integración con `klyntone-plugin-common`

| Necesidad | Widget/API |
| --- | --- |
| Fondo synthwave | `SynthwaveBackdrop` |
| Paneles | `GlowPanel` |
| Títulos | `SectionHeader` |
| Knobs | `Knob` |
| Sliders | `NeonSlider` |
| Botones/toggles | `NeonButton`, `NeonTag` |
| Segmentados | `Segmented` |
| Voces | `VoiceLeds` |
| Aftertouch | `AftertouchBars` |
| Medidores | `StereoMeter` |
| Teclado | `PianoKeyboard`, `NoteTracker` |
| Ribbon | `Ribbon` |
| Preset box | `preset_box` o browser propio |

El adaptador `src/theme.rs` solo reexporta y aplica; no redefine la paleta. Si
se necesita un acento “fracture”, se construye con `Accent::new` usando la
paleta existente y se documenta en `design/README.md`.

### 10.10 Estados y errores

- Si el bundle no puede cargar un preset, la UI muestra “Preset bank empty” y
  el engine usa defaults; no bloquea.
- Si el host no reporta tempo, el header muestra `120 BPM (fallback)` y el LED
  `SYNC` queda ámbar.
- Si el CPU supera 80 %, el header muestra un badge ámbar; no cambia el audio.
- Si hay NaN, se muestra un contador en ADVANCED y se resetea la voz.
- Si el editor se abre en un viewport menor a 1000×640, se escala y se permite
  scroll; no se recorta el footer.
- Si el scheduler satura su cola, la UI muestra “event drop” en TIMELINE; el
  audio sigue.

---

## 11. Presets y estado v2

### 11.1 Esquema

`presets/presets.json` usa schema 2. Campos:

| Campo | Tipo | Obligatorio | Regla |
| --- | --- | --- | --- |
| `schema` | string | Sí | `klyntone.fracture.presets` |
| `version` | int | Sí | 2 |
| `engine` | string | Sí | `Klyntone Fracture 2.0.0` |
| `value_format` | string | Sí | `native` |
| `categories` | array | Sí | Categorías válidas |
| `presets` | array | Sí | 10 presets de contenido; `Init` opcional no cuenta |
| `name` | string | Sí | Único, original |
| `category` | string | Sí | De `categories` |
| `description` | string | Sí | Texto breve |
| `tags` | array | No | Búsqueda |
| `values` | object | Sí | IDs nativos de §7 |
| `layers` | object | No | Niveles A–E de referencia |
| `spectral_target` | object | No | Objetivo de bandas |

Reglas:

- `values` usa IDs nativos; no valores normalizados.
- Un preset puede omitir IDs: los faltantes quedan en el default.
- IDs desconocidos se ignoran con warning.
- `true`/`false` se aceptan para bools; números para ints/floats.
- El banco embebido es de solo lectura. El estado del host guarda los valores
  efectivos.
- `validate.py` verifica: 10 presets de contenido, IDs conocidos, rangos, tipos, categorías,
  nombres únicos, sin archivos `.wav/.sfz/.mid`, y render sin NaN.

### 11.2 Factory/default

`FractureParams::default()` es el estado de fábrica. Defaults clave:

| Parámetro | Default |
| --- | --- |
| `df_level` | 0.70 |
| `cr_level` | 0.50 |
| `ca_level` | 0.20 |
| `pt_level` | 0.40 |
| `tc_amount` | 0.25 |
| `reverb_mix` | 0.30 |
| `master_gain` | −6 dB |
| `oversample` | 2× |
| `quality` | Normal |
| `id_fracture` | 0.00 |
| `id_density` | 0.50 |
| otros `id_*` | 0.00 |

Con estos defaults, el instrumento suena como v0.2.1 hasta que el usuario sube
`id_fracture`.

### 11.3 Presets de identidad v2 — Init + 10

El banco embebido v2 es **Init + 10 presets originales**. Ninguno reutiliza
nombres, valores ni gestos del banco v1. Los archivos v1 siguen cargando con los
`id_*` en su default de compatibilidad y suenan como v0.2.1; no forman parte del
banco embebido v2.

| # | Preset | Categoría | Etapa | Intención | Capas dominantes |
| ---: | --- | --- | --- | --- | --- |
| 1 | **Temporal Shatter** | Impact | Fracture | Firma: rotura, metal, caída, hueco | A/B/C |
| 2 | **Instability Drift** | Noir | Instability | Presión y hesitación; algo falla | A/C |
| 3 | **Shear Line** | Pulse | Temporal Distortion | El pulso se estira y se adelanta | A/B |
| 4 | **Torn Steel** | Glass | Fracture | Metal que se dobla y se rompe | B |
| 5 | **Gravity Well** | Drone | Collapse | Caída lenta, sub drop, implosión | C/D |
| 6 | **Ash Bloom** | Cosmic | Void | Polvo, freeze y memoria | D/E |
| 7 | **Signal Void** | Collapse | Void | Silencio con forma y cola cortada | D/E |
| 8 | **Iron Choir** | Hybrid | Collapse | Metal + coro congelado | B/D |
| 9 | **Collapse Cascade** | Drone | Collapse | Pérdida de tiempo por acumulación | C/D/E |
| 10 | **Black Horizon** | Impact | Collapse → Void | Sub, metal, coro congelado y silencio | C/D/E |

`Temporal Shatter` es el preset de firma y se muestra en la UI como
**Fracture / Temporal Shatter**. Los valores canónicos de los 144 IDs, los
deltas respecto de `Init`, las capas A–E, los objetivos espectrales y los
criterios de escucha están en
[`TEMPORAL_FRACTURE_PRESET_SPEC.md`](TEMPORAL_FRACTURE_PRESET_SPEC.md) §3 y §6.
Este documento no duplica esos valores para evitar divergencias.

`Init` no cuenta para el banco. El banco es de solo lectura; el estado del host
guarda la edición.

### 11.4 Persistencia

- **Estado del host:** nice-plug guarda todos los parámetros con `#[id]` en el
  estado VST3. No hay estado opaco custom.
- **Preset embebido:** `include_str!("../presets/presets.json")`, parseado una
  vez con `OnceLock`, como NOCTYRA.
- **Preset de usuario:** fuera de v2. Si se agrega, ruta propuesta:
  `$XDG_DATA_HOME/klyntone/temporal-fracture/presets/*.json` o
  `~/.local/share/klyntone/temporal-fracture/presets/`, con el mismo schema y
  validación.
- **Migración:** si un ID desaparece, el preset lo ignora; si cambia de
  semántica, se bumpa `version` y se escribe un migrador. Nunca se reutiliza un
  ID.

### 11.5 Automatización

- El host ve los **144** parámetros con IDs estables y rangos nativos.
- La automatización se aplica por bloque (`SAMPLE_ACCURATE_AUTOMATION =
  false`); el smoothing del engine evita zipper.
- Los parámetros de tempo (`tm_sync`, `tm_division`, `tc_pulse_division`) leen
  el transporte, no automation de tempo.
- Los 11 `id_*` son automatizables; mueven destinos de forma determinista.
- Los 6 `macro_*` legacy siguen siendo automatizables.
- No se automatizan `rng_seed`, `oversample`, `quality` ni `resonator_modes`
  durante una nota si eso causa reset/click; la UI lo advierte.

### 11.6 Migración v1 → v2

1. Un preset v1 tiene `version: 1` y solo IDs baseline.
2. Al cargarlo, el parser agrega los 11 `id_*` con sus defaults.
3. El preset suena igual porque `id_fracture = 0` y las capas están en bypass.
4. Los 6 `macro_*` conservan sus valores y su semántica de offset.
5. La migración a identidad es explícita: una herramienta propone valores para
   `id_*` a partir de los macros y del nombre del preset; el usuario acepta.
6. El preset migrado se guarda como `version: 2`; el original no se modifica.
7. Nunca se reutiliza un ID ni se cambia el significado de un preset v1.

---

## 12. Empaquetado e instalación

### 12.1 Bundle VST3

`bundler.toml` declara `name = "Klyntone Fracture"`. `scripts/bundle-linux.sh`
se adapta de NOCTYRA:

- compila `cargo build --release --locked`;
- copia `libklyntone_fracture.so` a
  `Klyntone Fracture.vst3/Contents/x86_64-linux/`;
- verifica `GetPluginFactory`, `ModuleEntry` y `ModuleExit` con `nm -D`.

No se requiere `cargo-nice-plug`. El bundle solo necesita el `.so` en
`Contents/x86_64-linux/`.

### 12.2 PKGBUILD

En `build()`:

```bash
( cd plugins/klyntone-fracture && cargo build --release --locked )
```

En `package()`:

```bash
local fracture_bundle="$pkgdir/usr/lib/vst3/Klyntone Fracture.vst3"
install -d "$fracture_bundle/Contents/x86_64-linux"
install -Dm755 plugins/klyntone-fracture/target/release/libklyntone_fracture.so \
  "$fracture_bundle/Contents/x86_64-linux/Klyntone Fracture.so"
install -Dm644 plugins/klyntone-fracture/THIRD_PARTY_LICENSES.md \
  "$pkgdir/usr/share/licenses/$pkgname/Klyntone-Temporal-Fracture-THIRD_PARTY_LICENSES.md"
```

No se agregan dependencias de sistema: Fracture no enlaza `sfizz`, `pugixml`,
`ffmpeg` ni `alsa`.

### 12.3 `install-user.sh`

Agregar una tercera llamada:

```bash
install_vst3_bundle klyntone-fracture "Klyntone Fracture"
```

El helper compila, copia a `~/.vst3`, borra el bundle anterior y refresca
caches. No hay que cambiar la lógica.

### 12.4 AppImage

En `packaging/build-appimage.sh`, después de NOCTYRA, se ejecuta
`scripts/bundle-linux.sh`, se copia `Klyntone Fracture.vst3` a
`usr/lib/klyntone/plugins/` y se agrega a `installed_plugins`. El
`install-vst3.sh` generado ya itera `"$here"/*.vst3`.

### 12.5 Scanner y probe

Instalación:

```bash
mkdir -p ~/.vst3
cp -a "plugins/klyntone-fracture/target/bundles/Klyntone Fracture.vst3" ~/.vst3/
```

Probe:

```bash
cargo run -p klyntone-plugin --bin klyntone-vst3-probe -- \
  "plugins/klyntone-fracture/target/bundles/Klyntone Fracture.vst3"
```

Salida esperada:

```text
name        : Klyntone Fracture
vendor      : Klyntone
version     : 2.0.0
category    : Instrument|Synth
buses       : 0 audio in / 1 audio out, midi in: true, midi out: false, gui: true
latency     : 0 samples (1x) / 50 samples (2x/4x, una vez procesando)
editor size : 1280x800
parameters  : 144
state save  : ok
```

El scanner debe reportar `is_instrument = true`. Si no, agregar `"fracture"` a
`INSTRUMENT_HINTS` en `crates/klyntone-plugin/src/scanner.rs`.

### 12.6 CLAP opcional

Si se habilita:

```bash
cargo build --release --features clap
cargo run -p klyntone-plugin --features clap-host --bin klyntone-clap-probe -- ...
```

No se incluye en `PKGBUILD` ni en `install-user.sh` hasta que el probe CLAP
pase en un host real. El bundle VST3 es el entregable obligatorio.

### 12.7 Versión y compatibilidad

| Artefacto | Baseline v0.2.1 | Target v2 |
| --- | --- | --- |
| Plugin | 0.2.1 | 2.0.0 |
| Schema de presets | 1 | 2 |
| Contrato de parámetros | 1 (133 IDs) | 2 (144 IDs) |
| `klyntone-synth-core` | 0.1.0 | 0.1.0 |
| Bundle | `Klyntone Fracture.vst3` | Igual |

El estado VST3 guarda los parámetros por ID. Agregar parámetros es compatible;
renombrarlos requiere migración y bump de schema. Los presets v1 deben seguir
cargando con defaults para IDs faltantes.

---

## 13. Objetivos medibles v2

Las cifras son presupuestos de arquitectura, no mediciones. Se validan en la
máquina de referencia (x86_64, 8 núcleos, 3.5 GHz, Rust release, 48 kHz) y se
registran en `tests/` y en el README.

### 13.1 CPU

| Escenario | Objetivo | Límite de fallo |
| --- | --- | --- |
| 1 voz, 2×, todos los motores | ≤ 3.3 % de un núcleo | 5.5 % |
| 16 voces, 2×, 8 modos, 2 air voices, capas off | ≤ 55 % | 70 % |
| 16 voces, 2×, 8 modos, capas A–E + scheduler | ≤ 60 % | 75 % |
| 16 voces, 2×, 16 modos, 4 air voices, capas off | ≤ 78 % | 90 % |
| 8 voces, 4×, 8 modos | ≤ 55 % | 70 % |
| Idle (sin notas, reverb tail) | ≤ 2 % | 4 % |
| 1 voz, 1× | ≤ 2.0 % | 3.5 % |
| Path v1 con `id_fracture = 0` | ≤ baseline + 1 % | baseline + 3 % |

El peor caso de 16 modos y 4 air voices se mide **sin capas**; la identidad usa
8 modos por defecto y el usuario puede bajar `quality`. El test
`cpu_profile_16_voices` mide 10 s de audio con un acorde de 16 notas y falla si
supera el límite de fallo.

### 13.2 Latencia

| Medida | Objetivo |
| --- | --- |
| 1× | 0 samples |
| 2×/4× | 50 samples |
| A 48 kHz | ≤ 1.1 ms |
| Limiter | 0 samples de lookahead |
| Scheduler/E | 0 samples |
| Cambio de oversample | reportado en el próximo bloque, sin crash |

### 13.3 Memoria

| Medida | Objetivo |
| --- | --- |
| Instancia a 2× | ≤ 24 MiB |
| Instancia a 4× | ≤ 40 MiB |
| Allocations en `process` | 0 |
| Crecimiento por bloque | 0 |

Test `realtime_safety.rs` usa un allocator contador en `cfg(test)` o la feature
`nice-plug/assert_process_allocs`.

### 13.4 Aliasing

| Señal | 2× | 4× |
| --- | --- | --- |
| Saw DF a 1 kHz | ≤ −60 dB | ≤ −75 dB |
| Fractured/wavefold | ≤ −55 dB | ≤ −70 dB |
| Transient con ruido | ≤ −60 dB | ≤ −75 dB |
| Phase reset con crossfade | ≤ −60 dB | ≤ −75 dB |

El método es renderizar, quitar la fundamental y los armónicos conocidos, y
medir la energía residual en bins no armónicos.

### 13.5 Clicks y discontinuidades

- Cambio de preset, macro, cutoff, freeze y etapa: `max_abs_diff` entre samples
  consecutivos ≤ 0.05 en la salida normalizada, medido en 1 ms alrededor del
  cambio.
- Eventos de scheduler: sin picos > 0.05 fuera de la envolvente del evento.
- Voice stealing: 32 note-ons con 16 voces; sin picos > 0.1 fuera de la
  envolvente esperada.
- Inicio/stop del transporte: C0 no salta más de 0.02 en un sample.

### 13.6 DC y clipping

| Métrica | Objetivo |
| --- | --- |
| DC después de 10 s de release | ≤ −80 dBFS |
| Peak con limiter, acorde 16 voces | ≤ −1 dBFS |
| Muestras fuera de [−1, 1] con limiter | 0 |
| NaN/Inf en 10 min | 0 |
| Denormals | flush; sin picos de CPU |
| Correlación mono < 120 Hz | > 0.8 |

### 13.7 Estabilidad

- 10 minutos de render continuo con `tc_feedback = 0.95`, `cr_resonance =
  0.85`, 16 voces, scheduler activo y freeze: sin NaN, sin Inf, sin denormals,
  sin crecimiento de memoria.
- 4 sample rates × 5 block sizes (1, 32, 64, 512, 2048): sin crash, pitch
  correcto, envelopes dentro del 2 %, eventos musicalmente equivalentes.
- 100 ciclos de preset load/reset: sin clicks ni estados residuales.
- Dos renders con la misma semilla, parámetros y MIDI: idénticos.

### 13.8 Presets

- Los 10 presets de identidad + `Init` renderizan 4 s, `peak ≤ −0.5 dBFS` con
  limiter, sin NaN.
- Los 10 presets pasan las métricas de etapa y capa de §13.9; `Temporal Shatter`
  pasa además el protocolo perceptual completo.
- Un archivo de preset v1 cargado en el host sigue renderizando como v0.2.1
  (compatibilidad, fuera del banco embebido).
- Cada preset puede omitir IDs; el validador confirma que los presentes son
  conocidos y que los faltantes usan el default.
- `validate.py` pasa sin warnings.
- El banco no contiene archivos de audio.

### 13.9 Métricas de identidad

| Métrica | Herramienta | Objetivo | Rechazo |
| --- | --- | --- | --- |
| IOI CV | Análisis de eventos | 0,25–0,70 en Fracture | < 0,15 (grilla) o > 0,95 (caos) |
| Densidad | Eventos/s | 6–18/s en Fracture | > 32/s sostenido |
| Gap ratio | % del gesto | 8–35 % en Fracture/Collapse | < 3 % |
| Silencio | % del gesto | 5–30 % en Void | < 2 % |
| Sub 20–60 Hz | FFT | −6 a −18 dB rel. | > −3 dB o < −24 dB |
| Inharmonicidad | Parciales | > 0,35 en B | < 0,15 |
| Crest | Waveform | 6–14 dB en B | < 4 dB |
| Centro espectral | FFT | 2–8 kHz en Fracture | > 10 kHz sostenido |
| Correlación mono | Medidor | > −0,2; sub > 0,8 | < −0,5 |
| LUFS | Medidor | −20 a −14 | > −10 |
| True peak | Medidor | ≤ −1 dBFS | > 0 dBFS |
| Fatiga 4–8 kHz | Espectro | −6 a −12 dB rel. | > −3 dB constante |

### 13.10 Protocolo A/B

| Estímulo | Duración | Qué evalúa |
| --- | --- | --- |
| S1 Impacto C2 | 8 s | Ataque, sub, silencio, cola |
| S2 Acorde C2+G2+C3, FRACTURE 0→1→0 | 24 s | Etapas, transiciones, fatiga |
| S3 Pulso C2 a 120 BPM | 16 s | Stutter, grid, musicalidad |
| S4 Freeze/colapso sobre acorde | 12 s | Congelamiento, recuperación |
| S5 Solo silencio/void tras impacto | 6 s | Espacio negativo, reverb |
| S6 Acorde de 16 voces | 8 s | Máscara, estéreo, mono |
| S7 Versión mono de S2 | 24 s | Compatibilidad mono |
| S8 Sesión de fatiga de 30 min | 30 min | Dureza, 4–8 kHz, repetitividad |

Cada estímulo se renderiza con la misma semilla, MIDI y ganancia para v0.2.1 y
v2. El orden A/B se aleatoriza por oyente; mínimo 6 oyentes, ideal 10, al menos
2 sin contexto de diseño de sonido. No se distribuye material de la referencia.

Gates:

| Gate | Condición | Acción |
| --- | --- | --- |
| G-SI-1 | S1 y S2 pasan identidad y tiempo | Continuar |
| G-SI-2 | S3 pasa no-genérico y musicalidad | Ajustar scheduler |
| G-SI-3 | S4 y S5 pasan freeze/silencio | Ajustar TC/VOID |
| G-SI-4 | S6 y S7 pasan estéreo/mono | Ajustar width/ducking |
| G-SI-5 | S8 pasa fatiga | Ajustar high-mid/damping |
| G-SI-6 | A/B global ≥ 60 % preferencia | Release de identidad |

Criterios perceptuales: identidad ≥ 70 %, tiempo ≥ 70 %, capas ≥ 60 %, no
genérico ≤ 30 %, preferencia ≥ 60 %, musicalidad ≥ 50 %, fatiga ≥ 70 %,
contraste ≥ 70 %.

---

## 14. Ola de implementación v2 (R0–R10)

### 14.1 Tabla

La ejecución v2 se organiza en la ola **R0–R10** del plan de implementación
§12. WP0–WP14 quedan como baseline v0.2.1 completado; no se crean work packages
nuevos.

| R | Entrega | Complejidad | Depende de | Gate |
| --- | --- | --- | --- | --- |
| **R0** | Research, baseline A/B y protocolo perceptual | Media | Fase A cerrada | `V-G0` |
| **R1** | Contrato 144, bypass `id_fracture=0` y migración v1→v2 | Alta | R0 | `V-G1` |
| **R2** | `texture_core` + capa A (Shatter) | Alta | R1 | `V-G2` |
| **R3** | Capa B (Metallic Tearing) | Alta | R2 | `V-G3` |
| **R4** | Capa C (Spatial Suction) | Alta | R2 | `V-G3` |
| **R5** | Capa D (Spectral Disintegration) | Alta | R2 | `V-G3` |
| **R6** | Capa E (Impact / Void) | Alta | R2, R4 | `V-G3` |
| **R7** | Collapse choreography + 11 controles | Alta | R2–R6 | `V-G4` |
| **R8** | Integración/plugin y bypass runtime | Alta | R7 | `V-G5` |
| **R9** | UI/presets de identidad | Alta | R7, R8 | `V-G5` |
| **R10** | QA perceptual, renders y métricas | Alta | R8, R9 | `V-G6` |

Los objetivos, alcance, archivos, interfaces, aceptación, tests, riesgos y
agente sugerido de cada R están en
[`TEMPORAL_FRACTURE_IMPLEMENTATION_PLAN.md`](TEMPORAL_FRACTURE_IMPLEMENTATION_PLAN.md)
§12.

### 14.2 Camino crítico

```text
R0 → R1 → R2 → R3..R6 → R7 → R8 → R9 → R10
```

- R0 y R1 serializan: sin protocolo perceptual ni contrato 144 congelado no se
  escribe DSP de identidad.
- R2 funda `texture_core`; R3–R6 corren en paralelo después de R2.
- R7 integra scheduler, etapas, collapse y los 11 controles.
- R8 conecta el motor al plugin y valida el bypass de compatibilidad.
- R9 puede prototipar la UI desde R1, pero el banco de presets se promueve
  después de R7/R8.
- R10 cierra con renders aislados, waveform/spectrograma, A/B ciego y soak.

### 14.3 Regla de integración

Cada R debe:

1. compilar `cargo build --release --locked` en su workspace;
2. pasar `cargo test --release`;
3. no agregar allocations en `process`;
4. no cambiar IDs existentes ni la semántica de los 6 macros legacy;
5. agregar un test o actualizar uno existente;
6. documentar parámetros nuevos en §7 y en el README;
7. si toca una capa, actualizar su tabla de §6 y su métrica de §13.9.

---

## 15. Riesgos y decisiones abiertas

### 15.1 Riesgos de identidad

| Riesgo | Síntoma | Causa | Mitigación | Test |
| --- | --- | --- | --- | --- |
| IDR1 Grilla disfrazada | Stutter predecible | C0 domina, C1–C4 en fase | Jitter por stream, densidad log-normal | IOI CV |
| IDR2 Metralleta | Clicks idénticos | Sin variación por evento | Variación de duración, pitch, pan | Histograma |
| IDR3 Gate cuadrado | On/off a tempo | `tc_pulse` regular | Gaps asimétricos + rampas | Envolvente |
| IDR4 Bitcrush | Aliasing 8-bit | Drive/fold estático | Phase reset + spectral tear | Espectro |
| IDR5 Dubstep | Wobble 1/8 | LFO sobre cutoff | Pitch dive no lineal | Centro vs tiempo |
| IDR6 Reverb wash | Cola constante | Reverb mix alto | Ducking + corte + VOID | Energía 2–8 kHz |
| IDR7 Pared espectral | Fatiga | A/B/D al mismo nivel | Separación por bandas | Espectro |
| IDR8 Caos sin memoria | Ruido | Sin C0 | Grid audible + lock | Descripción |
| IDR9 Impacto genérico | Braam | Acorde estático | Sub drop + tearing + silence | A/B |
| IDR10 Loop de buffer | Repetición reconocible | Buffer slicing | Síntesis viva, no buffer | Escucha |

Guardrails: densidad ≤ 32 eventos/s (18/s en Fracture); high-mid ≤ −6 dB
relativo; reverb ≤ 35 % en Collapse y 45 % en Void; sub −6 a −18 dB; silencio
5–30 % del gesto; freeze ≤ 8 s; reset ≤ 58 % de probabilidad; máximo 3 capas
dominantes.

### 15.2 Riesgos técnicos

| Riesgo | Impacto | Mitigación |
| --- | --- | --- |
| El banco modal de 16 modos es caro | CPU > objetivo | Prototipo 4/8/16 modos; `quality` y `resonator_modes`; medir antes de UI final |
| El scheduler compite con el render | Clicks o CPU | Cola fija, control-rate, eventos sample-exact, perfil de 16 voces |
| Las capas se enmascaran | Suena a pared | Separación de bandas, ducking, cupo de capas |
| El colapso suena a “reverb rara” | Producto sin identidad | Freeze híbrido, A/B, presets extremos |
| 16 voces a 2× no entran en CPU | No se puede usar en sesión | Bajar a 12 voces u 8 modos; `voice_count`/`quality` |
| El wavefold/fracture aliasa | Sonido sucio | 2×/4×, ADAA, límite de fold |
| La extracción a `klyntone-synth-core` rompe NOCTYRA | Regresión | No tocar NOCTYRA; el crate es nuevo |
| Los presets no tienen loudness consistente | Salto al cambiar preset | Medir peak/RMS/LUFS; limiter |
| La UI de 8 páginas es densa | Mala usabilidad | IDENTITY primero, rail, advanced drawer |
| El scanner clasifica Fracture como efecto | No aparece como instrumento | Agregar `"fracture"` a `INSTRUMENT_HINTS` |
| CLAP no se puede probar | Formato opcional roto | No incluir en packaging hasta que el probe pase |
| El host no manda transporte | C0 no sincroniza | Fallback 120 BPM y free-run; UI lo indica |
| La automatización por bloque produce zipper | Parámetros ásperos | Smoothing 12–30 ms |
| El freeze deja el instrumento trabado | Mala experiencia | `tc_freeze` toggle, recuperación, panic, reset |
| El scheduler no es determinista entre bloques | Resultados distintos | Semilla por voz/stream; test block-size independence |
| Los presets v1 cambian de sonido | Ruptura de compatibilidad | `id_fracture = 0`, defaults, A/B |

### 15.3 Decisiones abiertas

| # | Decisión | Opciones | Recomendación |
| --- | --- | --- | --- |
| D1 | ¿11 IDs nuevos o 3 reutilizados? | 144 vs 141 | 144, por compatibilidad |
| D2 | ¿La etapa se controla solo por FRACTURE o también por EVOLUTION? | Manual vs automática | FRACTURE manda; EVOLUTION modula |
| D3 | ¿El freeze es granular o espectral? | Grano vs fase | Híbrido: freeze de magnitud + grano |
| D4 | ¿El silencio corta la reverb o la deja? | Corte vs cola | VOID decide; por defecto corte parcial |
| D5 | ¿El sub drop es parte de C o de E? | C vs E | C lo genera; E lo punctuá |
| D6 | ¿El pitch de A se cuantiza? | Libre vs escala | Libre por defecto |
| D7 | ¿La UI muestra 11 knobs o 4 macros + 7 avanzados? | Ambos | Rail IDENTITY de 11 knobs (FRACTURE héroe); 6 macros legacy en ADVANCED |
| D8 | ¿El scheduler corre por voz o global? | Voz vs bus | Por voz para A/B; global para C/E |

Decisiones técnicas heredadas que requieren prototipo:

1. **Freeze:** mutea la entrada, congela el buffer o congela los coeficientes.
   La propuesta v2 es híbrido magnitud + grano.
2. **CR per-voice vs bus:** se mantiene per-voice para polifonía real; si el
   CPU no alcanza, se prototipa un banco compartido.
3. **16 vs 12 voces:** se decide con el benchmark de R10.
4. **Oversample por defecto:** 2× es el default; si no entra, 1× con ADAA o 2×
   con 8 modos.
5. **Macro depths legacy:** la tabla de §7.13/§7.11 se ajusta con A/B, sin
   cambiar IDs.
6. **User presets:** fuera de v2; si se agrega, decidir carpeta XDG.
7. **Nombre del bundle:** `Klyntone Fracture`; arreglar el scanner.
8. **CLAP:** decidir si se entrega en v2 o queda como feature de desarrollo.
9. **Visualizadores:** el DF scope es fase, no audio del host.
10. **Reverb:** adaptar el FDN de NOCTYRA o diseñar uno nuevo; la propuesta es
    adaptar el algoritmo, no la dependencia.

---

## 16. Criterios de aceptación de la arquitectura v2

La arquitectura se considera aceptada cuando:

1. El documento define el producto y sus límites sin ambigüedad: 100 % DSP,
   sin samples, sin audio input, sin slicing/granular externo; MIDI y
   transporte permitidos; scheduler de eventos permitido.
2. Distingue baseline v0.2.1 de target v2 y no presenta la implementación actual
   como el objetivo.
3. Cita la infraestructura real del repo y distingue lo que se reutiliza de lo
   que falta.
4. La decisión de integración es explícita: plugin nuevo, workspace
   independiente, VST3 primario, CLAP opcional, `klyntone-synth-core` acotado.
5. El árbol de módulos incluye `texture_core`, `layers/shatter`,
   `layers/tearing`, `layers/suction`, `layers/disintegration`,
   `layers/impact_void`, `temporal/clocks`, `temporal/scheduler`, `temporal/stage`,
   `temporal/collapse` y `chain`, con responsabilidades y límites.
6. Las capas A–E tienen propósito, banda, comportamiento temporal, textura,
   dinámica, estéreo, ancla actual y fallo típico.
7. El flujo de señal indica el plano de control, la serie/paralelo y el punto
   de entrada de cada capa y motor.
8. El contrato de parámetros tiene **144 IDs únicos**, **11 `id_*`**, rangos,
   defaults, unidades, categorías y motor afectado; incluye la tabla completa,
   los mapeos y la migración de los 6 `macro_*` legacy.
9. Los contratos de interfaces cubren snapshot, eventos, scheduler, voz,
   manager, engine, shared state, plugin y presets; no hay locks ni allocations
   en audio.
10. Las reglas RT cubren preasignación, límites, RNG determinista, streams,
    smoothing, oversampling, denormals, sample-rate independence, stealing y
    latencia; el scheduler es block-size independent.
11. La UI define IDENTITY, los 11 controles agrupados, la rail IDENTITY, las
    páginas, la navegación, la accesibilidad e integración con
    `klyntone-plugin-common`.
12. Los presets definen schema 2, factory, `Init + 10` presets de identidad,
    persistencia, automatización y migración v1→v2.
13. El empaquetado cubre bundle, PKGBUILD, install-user, AppImage, probe con
    144 parámetros y versión.
14. Los objetivos medibles son verificables: CPU, latencia, memoria, alias,
    clicks, DC, clipping, estabilidad, presets y métricas de identidad.
15. Los work packages tienen dependencias y paralelización; el camino crítico
    es claro y no incluye estimaciones de esfuerzo.
16. Los riesgos de identidad y técnicos están listados con mitigación o
    prototipo, y las decisiones abiertas tienen recomendación.
17. Los enlaces a `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` y
    `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md` son parte del documento.
18. No se modificó código existente; el entregable es solo este documento.

---

## Apéndice A — Enums y tablas

### A.1 Divisiones

| Índice | Etiqueta | Beats por ciclo |
| --- | --- | --- |
| 0 | 1/1 | 4.0 |
| 1 | 1/2 | 2.0 |
| 2 | 1/4 | 1.0 |
| 3 | 1/8 | 0.5 |
| 4 | 1/16 | 0.25 |
| 5 | 1/4T | 2/3 |
| 6 | 1/8T | 1/3 |
| 7 | 1/16T | 1/6 |
| 8 | 1/32 | 0.125 |

`beats_per_cycle` se convierte a samples con
`beats * 60 / tempo * sample_rate`. Si `tempo` es `None` o ≤ 0, se usa 120.

### A.2 Materiales de resonancia

| Índice | Material | Carácter |
| --- | --- | --- |
| 0 | String | armónico, cuerda frotada/punteada |
| 1 | Glass | inarmónico brillante, campana/vidrio |
| 2 | Metal | inarmónico denso, placa/campana |
| 3 | Wood | modo bajo, madera/golpe |
| 4 | Stone | modos dispersos, piedra/impacto |

### A.3 Caracteres de transient

| Índice | Carácter | Gesto |
| --- | --- | --- |
| 0 | Click | impulso corto, high-pass |
| 1 | Strike | golpe con cuerpo |
| 2 | Bow | ataque lento, ruido friccionado |
| 3 | Breath | aire/ruido rosa |
| 4 | Shatter | multi-impacto disperso |

### A.4 Waveforms DF

| Índice | Wave |
| --- | --- |
| 0 | Saw |
| 1 | Square |
| 2 | Pulse |
| 3 | Triangle |
| 4 | Sine |
| 5 | Fractured |

### A.5 Reverb

| Índice | Modo |
| --- | --- |
| 0 | Plate |
| 1 | Hall |
| 2 | Gated |

### A.6 Etapas

| Índice | Etapa | Rango FRACTURE | Capas dominantes |
| --- | --- | --- | --- |
| 0 | Instability | 0,00–0,18 | C tenue |
| 1 | Temporal Distortion | 0,18–0,42 | A/B |
| 2 | Fracture | 0,42–0,68 | A/B/C |
| 3 | Collapse | 0,68–0,88 | B/C/D |
| 4 | Void | 0,88–1,00 | D/E |

### A.7 Prioridad de eventos

| Prioridad | Evento | Capa |
| ---: | --- | --- |
| 0 | Impact | E |
| 1 | Silence | E |
| 2 | Suction | C |
| 3 | Tear | B |
| 4 | Burst | A |
| 5 | Gap | A/E |
| 6 | Reset | A/B |
| 7 | Bloom | D |

---

## Apéndice B — Comandos de validación

```bash
# Plugin y tests
cd plugins/klyntone-fracture
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --release
cargo build --release --locked

# Bundle e instalación local
./scripts/bundle-linux.sh
mkdir -p ~/.vst3
cp -a "target/bundles/Klyntone Fracture.vst3" ~/.vst3/

# Probe desde el workspace raíz
cd ../..
cargo run -p klyntone-plugin --bin klyntone-vst3-probe -- \
  "plugins/klyntone-fracture/target/bundles/Klyntone Fracture.vst3"

# Presets
python3 plugins/klyntone-fracture/presets/validate.py

# Empaquetado
./scripts/install-user.sh
./packaging/build-appimage.sh
```

Criterio de éxito del probe: nombre, vendor, versión, categoría
`Instrument|Synth`, 0 in/1 out, MIDI in true, editor 1280×800, **144
parámetros**, estado guardado/restaurado y render offline no silencioso.

---

## Apéndice C — Matriz de trazabilidad

| Requisito | Sección | Evidencia/archivo |
| --- | --- | --- |
| 100 % DSP, sin samples | §1.3 | `AudioIOLayout` sin input; sin deps de muestras |
| Sin audio input | §1.3, §8.8 | `main_input_channels: None` |
| MIDI/transport | §2.5, §5.4, §8.4 | `MidiConfig::MidiCCs`, `TransportSnapshot` |
| Plugin VST3 nuevo | §3.1 | `plugins/klyntone-fracture/Cargo.toml` |
| Reutilizar common | §2.3, §10.9 | `klyntone-plugin-common` |
| Shared synth core | §3.3 | `plugins/klyntone-synth-core` |
| 16 voces/MPE | §6.1 | `MAX_VOICES`, `VoiceManager` |
| Capas A–E | §6.2–6.6 | `layers/*` |
| `texture_core` | §6.7 | `dsp/texture_core.rs` |
| Scheduler | §6.8 | `temporal/clocks.rs`, `temporal/scheduler.rs` |
| Etapas | §6.9 | `temporal/stage.rs` |
| Temporal collapse | §6.10 | `temporal/collapse.rs` |
| Cadena/master | §6.11, §5.1 | `chain.rs` |
| 144 parámetros | §7, §7.15 | tablas §7.2–§7.11 |
| 11 `id_*` | §7.11 | tabla de identidad |
| Macros legacy | §7.13 | 6 `macro_*` conservados |
| Presets 16 | §11.3 | `presets/presets.json` |
| Empaquetado | §12 | `PKGBUILD`, scripts |
| RT safety | §9 | reglas y tests |
| CPU/latencia/memoria | §13 | objetivos y tests |
| Identidad perceptual | §13.9–13.10 | métricas y A/B |
| Work packages | §14 | tabla y camino crítico |
| Riesgos | §15 | tabla y prototipos |
| Aceptación | §16 | checklist |
| Identidad autoritativa | Todo el documento | `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` |
| Diseño de sonido | §6, §11 | `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md` |

---

## Apéndice D — Glosario

| Término | Definición |
| --- | --- |
| Capa | Función perceptual, no un motor único |
| Evento | Acción temporal del scheduler (burst, gap, reset, etc.) |
| IOI | Intervalo entre onsets |
| CV | Coeficiente de variación (σ/μ) |
| Etapa | Estado de dramaturgia (Instability…Void) |
| Macro | Control de performance que modula varios destinos |
| Motor | Bloque DSP que genera o procesa audio |
| Phase reset | Reinicio de fase con crossfade para “perder tiempo” |
| Lock | Recuperación gradual de fase hacia el reloj maestro |
| Void | Silencio compuesto, no reverb |
| `id_*` | Control de identidad v2; 11 IDs nuevos |
| Baseline | v0.2.1, referencia de compatibilidad, no target |
