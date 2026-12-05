# Fracture — Arquitectura

**Producto:** Klyntone Fracture  
**Tipo:** sintetizador cinematográfico autónomo, 100 % DSP, sin samples  
**Formato primario:** VST3 (nice-plug 0.4.2)  
**UI:** nice-plug-egui 0.6.0 + egui 0.37 + `klyntone-plugin-common`  
**Workspace:** `plugins/klyntone-fracture`, workspace Cargo independiente  
**Estado del documento:** arquitectura implementation-ready, previa a código  
**Versión de parámetros:** 1 (133 IDs estables)  
**Schema de presets:** `klyntone.fracture.presets` v1  

---

## 0. Resumen ejecutivo

Fracture es un instrumento polifónico de 16 voces pensado para
impactos, drones, texturas, resonancias y colapsos temporales. No reproduce
material grabado: todos los sonidos nacen de osciladores, ruido determinista,
bancos de resonadores modales, formantes y redes de delay internas. La
"autonomía" del instrumento está en su capa de modulación y colapso temporal:
mientras una nota suena, el motor mueve el timbre, la resonancia, la atmósfera
y la percepción del tiempo sin necesidad de eventos MIDI adicionales.

La arquitectura se apoya en la infraestructura que ya existe en este repo:

- el patrón de plugin VST3 de `plugins/klyntone-noctyra`;
- el tema y los widgets de `plugins/klyntone-plugin-common`;
- el scanner y el probe VST3 de `crates/klyntone-plugin`;
- el modelo de automatización y estado de `crates/klyntone-core` y
  `crates/klyntone-app`;
- el flujo de bundle/instalación de `PKGBUILD`, `scripts/install-user.sh` y
  `packaging/build-appimage.sh`.

La decisión principal es **no tocar el engine de NOCTYRA**. Se crea un plugin
nuevo e independiente y, si el prototipo lo justifica, un crate pequeño
`plugins/klyntone-synth-core` con primitivas DSP estables (PolyBLEP, SVF, ADSR,
RNG, decimador, suavizado). El resto del motor —resonadores modales, atmósfera,
transientes, colapso temporal, cadena y presets— es específico de Temporal
Fracture.

---

## 1. Producto y límites

### 1.1 Propuesta

Fracture debe sonar a "material cinematográfico que se rompe y se
recompone": ataques metálicos, cuerpos resonantes, coros sintéticos, polvo
cósmico y una etapa final que estira, congela y difunde el tiempo. El gesto
central es un acorde sostenido que evoluciona solo y puede colapsarse con un
macro o con la rueda de modulación.

### 1.2 Límites duros

| Límite | Decisión |
| --- | --- |
| Samples | Ninguno. No hay reproducción de WAV, SFZ, SF2, grabaciones ni material de terceros. |
| Audio input | Cero entradas. `AudioIOLayout.main_input_channels = None`, una salida estéreo. |
| Slicing/granular de audio externo | Prohibido. No se corta, estira ni granula audio importado. |
| Memoria de delay/resonadores | Permitida como DSP interno; no es reproducción de samples ni granulación de material externo. |
| MIDI | Permitido: note on/off, velocity, pitch bend, CC, aftertouch, MPE, note ID. |
| Transport | Permitido: tempo, playing, posición en beats/samples, compás. Se usa para sincronizar LFOs, pasos y pulso de colapso. |
| MIDI out | No en v1. El plugin no genera notas ni secuencias para el host. |
| Multi-out | No en v1. Una salida estéreo principal. |
| Sidechain/aux | No en v1. Sin buses auxiliares. |
| Formatos | VST3 obligatorio; CLAP opcional. VST2/LV2 no se producen desde este plugin. |
| Dependencias de audio externas | Ninguna. No `sfizz`, no `hound`, no decodificadores en runtime. |
| Red/archivos en audio | Ninguno. El hilo de audio no hace I/O, locks ni allocations. |
| WAVs de QA | Los renders de test (como `renders/*.wav` de NOCTYRA) son artefactos de validación, no contenido del instrumento. |

### 1.3 "Autónomo" en este producto

Autónomo significa que **la síntesis y la modulación evolucionan por sí mismas
mientras hay una nota**. No significa:

- generar eventos MIDI para el host;
- arpegar notas;
- importar o analizar audio;
- usar un modelo de lenguaje o red neuronal en el render.

La autonomía se implementa con `TemporalModulation` (LFOs, step sequencer,
chaos determinista), `CosmicAtmosphere` (drift lento) y
`TemporalCollapse` (freeze, difusión, pulso y time-warp). Todos son DSP
determinista y acotado.

### 1.4 No objetivos de v1

- No habrá capas duales/split como en NOCTYRA. La riqueza viene de cuatro
  motores dentro de una misma voz, no de dos parches independientes.
- No habrá arpegiador. El pulso temporal es una modulación de amplitud, no un
  secuenciador de notas.
- No habrá edición de samples ni waveform editor.
- No habrá user preset bank editable en v1; el banco inicial es de solo lectura
  y el estado del host guarda la edición.

---

## 2. Hallazgos del repo

Esta sección cita la infraestructura concreta que se reutiliza y lo que falta.
No es un inventario genérico: cada punto tiene archivo/API y consecuencia para
Fracture.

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
  proyecto. La automatización del host llega por parámetros con ID estable,
  no por un bus propio del plugin.
- `crates/klyntone-audio` contiene el motor RT (`AudioEngine`, `EngineHandle`,
  `AudioCommand`, `MixSnapshot`) y el callback de cpal. El plugin no depende de
  este crate: es un instrumento que el host carga, no la app.
- `crates/klyntone-dsp` contiene utilidades reutilizables conceptualmente
  (`Biquad`, `FilterKind`, `Compressor`, `Limiter`, `ParametricEq`,
  `db_to_gain`, `remove_dc_offset`), pero su API está orientada a efectos de
  pista y no a un sintetizador polifónico. No se usa como dependencia dura del
  plugin; se toman ideas y se implementan primitivas propias en
  `klyntone-synth-core`.
- `crates/klyntone-plugin` es el host: `PluginScanner`, `PluginInfo`,
  `standard_paths()`, `PluginCache`, `render_plugin_offline` y los bins
  `klyntone-vst3-probe`, `klyntone-clap-probe`, `klyntone-scan`. Es la
  infraestructura de validación, no una dependencia del plugin.
- `crates/klyntone-ui` y `crates/klyntone-app` son la DAW. El editor del plugin
  no depende de `klyntone-ui`; comparte el lenguaje visual por
  `klyntone-plugin-common`.

### 2.2 Patrón de plugin VST3: NOCTYRA

`plugins/klyntone-noctyra/Cargo.toml` es la plantilla más cercana:

```toml
[workspace]                 # workspace independiente
[lib]
crate-type = ["cdylib", "lib"]
[features]
standalone = ["nice-plug/standalone"]
[dependencies]
nice-plug = "0.4.2"
nice-plug-egui = "0.6.0"
egui = "0.37"
klyntone-plugin-common = { path = "../klyntone-plugin-common" }
serde_json = "1"
```

NOCTYRA demuestra el patrón completo:

- `src/lib.rs`: parámetros con `#[derive(Params)]`, IDs `#[id = "..."]`,
  `Plugin` + `Vst3Plugin`, `nice_plug::nice_export_vst3!`, editor egui.
- `AudioIOLayout` con `main_input_channels: None` y
  `main_output_channels: NonZeroU32::new(2)`.
- `MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs` y `MIDI_OUTPUT: None`.
- `SAMPLE_ACCURATE_AUTOMATION: bool = false`; la automatización se lee por
  bloque con `self.params.snapshot()`.
- `process()` recolecta eventos en un array fijo (`[TimedEvent; 1024]`), avanza
  el render hasta el `timing` de cada evento y luego aplica el evento. Ese es
  exactamente el patrón que Fracture debe conservar.
- `activate()` llama `engine.prepare(sample_rate, max_buffer_size)` y
  `context.set_latency_samples(...)`.
- `Engine::render` es allocation-free; `SharedState` publica voces, presión,
  picos L/R y CPU con atómicos.
- `CommandRing` es un ring lock-free de comandos UI→audio para el teclado de
  audición. Fracture puede reutilizar el patrón, no el tipo.
- La asignación de voces es determinista: libre → liberada más antigua → más
  antigua. Hay tests de stealing y de release.
- `src/dsp/oscillator.rs` implementa PolyBLEP, `Drift`, `Noise` y
  `midi_to_hz`; `src/dsp/filter.rs` implementa SVF TPT 12/24 dB y one-pole;
  `src/dsp/envelope.rs` implementa ADSR; `src/dsp/oversample.rs` implementa un
  decimador FIR Kaiser 201/401 taps con 50 samples de latencia; `src/dsp/
  reverb.rs` implementa un FDN estéreo; `src/dsp/chain.rs` implementa
  saturación, distorsión, EQ y width.
- `src/presets.rs` y `presets/presets.json` demuestran el esquema de preset
  nativo con IDs estables, `include_str!`, parseo tolerante y `validate.py`.
- `tests/preset_render.rs` y `tests/render_presets.rs` demuestran QA offline:
  aplican presets por `ParamPtr::preview_normalized` +
  `_internal_set_normalized_value`, renderizan y miden peak/RMS/NaN.
- `src/editor.rs` demuestra el canvas escalable 1100×700, el uso de
  `klyntone-plugin-common` y el patrón de accesibilidad con `WidgetInfo` y
  `accesskit::Role`.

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

Fracture debe usarlo tal cual. No se agregan colores hardcodeados al
editor; si hace falta un acento nuevo, se define un `Accent` en el adaptador
`src/theme.rs` del plugin usando la paleta existente.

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
  `"fracture"`. Un bundle llamado `Klyntone Fracture` se clasificaría
  como efecto. Es un hallazgo accionable: agregar `"fracture"` a
  `INSTRUMENT_HINTS` o incluir `"Synth"` en el display name del bundle.
  Fracture propone agregar el hint `"fracture"` en el work package de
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
  preview; no hay clock/transporte MIDI (lo confirma `docs/status.md`).
- El plugin no depende de eso: recibe `ProcessContext::transport()` de
  nice-plug, con `tempo`, `playing`, `pos_beats`, `pos_samples`,
  `time_sig_numerator/denominator`.
- `nice-plug-core` expone `NoteEvent` con `NoteOn`, `NoteOff`, `Choke`,
  `PolyPressure`, `PolyTuning`, `PolyBrightness`, `MidiPitchBend`,
  `MidiChannelPressure`, `MidiCC`, etc. `MidiConfig::MidiCCs` habilita CC y
  pitch bend; `MidiConfig::Basic` alcanza para note/pressure/tuning.
- `SAMPLE_ACCURATE_AUTOMATION` está en `false` en NOCTYRA. Fracture mantiene
  `false` en v1: la automatización del host se aplica por bloque y se suaviza;
  el movimiento musical fino lo genera el motor temporal interno.

### 2.6 Empaquetado existente

- `PKGBUILD` compila el workspace raíz y, en `build()`, entra a
  `plugins/klyntone-orchestra` y `plugins/klyntone-noctyra`; en `package()`
  instala los bundles en `/usr/lib/vst3/`.
- `scripts/install-user.sh` tiene `install_vst3_bundle` y llama a Orchestra y
  NOCTYRA; copia a `~/.vst3`.
- `packaging/build-appimage.sh` construye el AppDir, empaqueta los bundles en
  `usr/lib/klyntone/plugins/` y genera `install-vst3.sh`, que copia todos los
  `.vst3` a `~/.vst3`.
- `plugins/klyntone-noctyra/scripts/bundle-linux.sh` arma el bundle sin
  `cargo-nice-plug` y verifica los símbolos `GetPluginFactory`, `ModuleEntry`,
  `ModuleExit` con `nm -D`.
- `.github/workflows/ci.yml` ejecuta `cargo fmt`, `cargo clippy` y
  `cargo test --workspace` **solo** en el workspace raíz. Los workspaces de
  plugins no se compilan en CI. Fracture necesita un job explícito
  `cd plugins/klyntone-fracture && cargo test --release` y, si se adopta,
  `cd plugins/klyntone-synth-core`.

### 2.7 Qué falta

| Falta | Consecuencia | Work package |
| --- | --- | --- |
| Crate compartido de primitivas synth | Duplicar PolyBLEP/SVF/ADSR/decimador | WP0 |
| Contrato de parámetros de Fracture | Sin presets, UI ni tests estables | WP1 |
| Motor de voces de 16 con MPE | NOCTYRA es 8 voces y 2 capas | WP2 |
| Resonadores modales | No existe en el repo | WP4 |
| Atmósfera/formantes | No existe en el repo | WP5 |
| Transientes procedurales | No existe en el repo | WP5 |
| Temporal Modulation y Collapse | No existe en el repo | WP6/WP7 |
| Cadena y reverb propias de Fracture | NOCTYRA tiene una cadena distinta | WP8 |
| Banco de 10 presets y validador | Solo existe el de NOCTYRA | WP10 |
| CI de plugins | El CI raíz no los ve | WP0 |
| Clasificación de instrumento en scanner | `fracture` no está en hints | WP11 |

### 2.8 Tests existentes y qué falta

Tests que sirven de referencia directa:

- `plugins/klyntone-noctyra/src/lib.rs`: IDs estables, defaults musicales,
  Snapshot de capas, preset cinematográfico, patch audible.
- `plugins/klyntone-noctyra/src/dsp/engine.rs`: asignación de 8 voces,
  stealing determinista, preferencia de voces liberadas, note-off, render no
  silencioso, CPU de 8 voces y unison 5.
- `plugins/klyntone-noctyra/tests/preset_render.rs`: los 50 presets se aplican
  por `ParamPtr` y renderizan 2 s sin NaN ni clipping.
- `plugins/klyntone-noctyra/tests/render_presets.rs`: WAVs de QA (ignorado por
  defecto), perfiles de CPU y tabla de métricas.
- `crates/klyntone-plugin/tests/discovery.rs` y `tests/cache.rs`: scanner,
  paths, cache y metadata.
- `crates/klyntone-plugin/src/bin/klyntone-vst3-probe.rs`: carga, parámetros,
  estado y render offline del bundle.

Lo que falta para Fracture:

| Test | Objetivo | WP |
| --- | --- | --- |
| `parameter_contract.rs` | 133 IDs únicos, rangos, defaults, enums | WP1 |
| `voice_allocation.rs` | 16 voces, stealing, MPE, sustain | WP2 |
| `dsp_units.rs` | pitch, PolyBLEP, SVF, ADSR, modal decay, LFO sync | WP3–WP7 |
| `preset_render.rs` | 10 presets, 4 s, peak, NaN | WP10 |
| `sample_rate_matrix.rs` | 44.1/48/96/192 kHz, blocks 1..2048 | WP12 |
| `realtime_safety.rs` | cero allocs/locks en process | WP12 |
| `ui_snapshot.rs` | canvas 1280×800, páginas, accesibilidad | WP9 |

El CI raíz no ejecuta los workspaces de plugins; Fracture debe agregar un job
explícito en `.github/workflows/ci.yml` para `plugins/klyntone-fracture` y
`plugins/klyntone-synth-core`.

---

## 3. Decisión de integración

### 3.1 Decisión

Se crea **`plugins/klyntone-fracture`** como workspace Cargo independiente, con
VST3 como formato primario y CLAP opcional. No se agrega como miembro del
workspace raíz. No se modifica `plugins/klyntone-noctyra` ni el engine de la
DAW.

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

`Cargo.toml` propuesto:

```toml
[package]
name = "klyntone-fracture"
version = "0.1.0"
edition = "2024"
license = "GPL-3.0-or-later"
description = "Klyntone Fracture - cinematic autonomous DSP synthesizer"

[workspace]

[lib]
crate-type = ["cdylib", "lib"]

[features]
default = []
clap = []                    # exporta nice_export_clap!, no cambia el render
standalone = ["nice-plug/standalone"]

[[bin]]
name = "standalone"
path = "src/bin/standalone.rs"
required-features = ["standalone"]

[dependencies]
nice-plug = "0.4.2"
nice-plug-egui = "0.6.0"
egui = "0.37"
klyntone-plugin-common = { path = "../klyntone-plugin-common" }
klyntone-synth-core = { path = "../klyntone-synth-core" }
serde = { version = "1", features = ["derive"] }
serde_json = "1"

[dev-dependencies]
png = "0.18"                # snapshot headless del editor, solo tests ignorados
```

Notas:

- `serde`/`serde_json` se usan para presets y para la UI; el hilo de audio no
  los toca.
- `png` solo se usa en tests de snapshot, igual que NOCTYRA; no entra al
  binario de release.
- `clap` es una feature de compilación, no una dependencia nueva: nice-plug ya
  trae el wrapper CLAP y `nice_export_clap!`. El bundle `.clap` es un artefacto
  opcional de packaging.
- No se agrega `klyntone-plugin` como dependencia. El probe se ejecuta desde el
  workspace raíz como herramienta de validación.

### 3.2 Por qué un plugin nuevo y no una extensión de NOCTYRA

- El modelo de voz es distinto: NOCTYRA es sustractivo de 2 VCO + filtros;
  Fracture es multi-motor con resonadores modales y una etapa de colapso.
- El estado global es distinto: Fracture tiene 4 motores por voz, 2 LFOs, step
  sequencer, colapso y cadena propia.
- Mezclar ambos en un solo plugin duplicaría parámetros y haría imposible
  mantener los IDs/presets de NOCTYRA estables.
- Un workspace independiente permite versionar, empaquetar y testear Fracture
  sin arrastrar la DAW ni el engine de NOCTYRA.

### 3.3 Por qué un crate `klyntone-synth-core`

**Sí conviene, pero acotado a primitivas.** El repo tiene algoritmos probados
en `plugins/klyntone-noctyra/src/dsp/` que hoy no son reutilizables porque
viven dentro de un plugin binario. Fracture necesita exactamente esas
primitivas, no el engine completo:

| Se comparte en `klyntone-synth-core` | Se implementa nuevo en Fracture |
| --- | --- |
| PolyBLEP / oscilador de fase | `DigitalFracture` (fracture, fold, sub, ruido) |
| SVF TPT / one-pole / DC blocker | `CinematicResonance` (banco modal) |
| ADSR / envelopes | `CosmicAtmosphere` (formantes, drift) |
| RNG xorshift determinista | `ProceduralTransient` (caracteres) |
| Decimador FIR Kaiser 2×/4× | `TemporalModulation` (step sequencer, chaos) |
| Suavizadores y flush de denormals | `TemporalCollapse` (difusión, freeze, pulso) |
| `midi_note_to_hz` con tuning ref | `Chain` (drive, EQ, chorus, reverb, limiter) |
| | `params`, `presets`, `editor` |

Justificación:

1. Evita reimplementar y testear PolyBLEP/SVF/ADSR/decimador cuatro veces.
2. Mantiene el costo de extracción bajo: son módulos sin estado de plugin ni
   dependencias de egui.
3. No obliga a refactorizar NOCTYRA en v1. NOCTYRA sigue compilando como está;
   más adelante puede adoptar el crate si sus tests lo permiten.
4. Deja fuera todo lo que hace distinto a Fracture. Compartir el engine sería
   un acoplamiento prematuro y peligroso.

`plugins/klyntone-synth-core/Cargo.toml`:

```toml
[package]
name = "klyntone-synth-core"
version = "0.1.0"
edition = "2024"
license = "GPL-3.0-or-later"

[workspace]

[dependencies]
# Ninguna dependencia de audio, UI o egui. Solo core/alloc/std.
```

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
  `PKGBUILD`/`install-user.sh` hasta que `klyntone-clap-probe` lo valide. El
  host ya tiene `clack-host` detrás de la feature `clap-host`, pero el README
  de la app reconoce que CLAP compila y no hay plugin instalado para probar.
- **VST2/LV2:** fuera de alcance. El host puede cargarlos, pero Fracture no
  produce esos binarios. No se agrega `vst2-sys` ni `lilv`.

### 3.5 Identidad del plugin

| Campo | Valor |
| --- | --- |
| `Plugin::NAME` | `Klyntone Fracture` |
| `VENDOR` | `Klyntone` |
| `URL` | `https://github.com/dantejvar28/Klyntone` |
| `VERSION` | `env!("CARGO_PKG_VERSION")` = `0.1.0` |
| `VST3_CLASS_ID` | `*b"KlyntoneFracture"` (16 bytes) |
| `VST3_SUBCATEGORIES` | `Instrument`, `Synth` |
| `MIDI_INPUT` | `MidiConfig::MidiCCs` |
| `MIDI_OUTPUT` | `MidiConfig::None` |
| `SAMPLE_ACCURATE_AUTOMATION` | `false` en v1 |
| `AudioIOLayout` | 0 in / 1 out estéreo |
| Editor | 1280×800 lógico, mínimo 1000×640, máximo 1920×1200 |
| Latencia | 0 samples a 1×; 50 samples a 2×/4× |

El nombre para mostrar incluye "Fracture"; para el scanner, agregar
`"fracture"` a `INSTRUMENT_HINTS` es la solución mínima y explícita. La
alternativa de llamarlo "Klyntone Fracture Synth" no se elige porque
el nombre de producto debe ser limpio.

---

## 4. Árbol de módulos propuesto

```text
plugins/klyntone-fracture/
├── Cargo.toml
├── Cargo.lock
├── bundler.toml                       # [klyntone-fracture] name = "Klyntone Fracture"
├── README.md
├── THIRD_PARTY_LICENSES.md
├── design/
│   ├── README.md                      # layout, tokens, estados
│   └── editor-real.png                # snapshot headless de referencia
├── presets/
│   ├── presets.json                   # 10 presets + metadata + schema
│   ├── validate.py                    # valida IDs, rangos, categorías, duplicados
│   └── README.md
├── scripts/
│   └── bundle-linux.sh                # bundle sin cargo-nice-plug
├── src/
│   ├── lib.rs                         # Plugin, VST3/CLAP, MIDI, process
│   ├── params.rs                      # 133 parámetros + ParamSnapshot + enums
│   ├── presets.rs                     # parseo/embebido/aplicación
│   ├── theme.rs                       # adaptador de klyntone-plugin-common
│   ├── bin/
│   │   └── standalone.rs              # QA visual/audio sin DAW
│   ├── editor/
│   │   ├── mod.rs                     # app, canvas, navegación
│   │   ├── header.rs                  # preset, transporte, CPU, voces
│   │   ├── macros.rs                  # 6 macros + ribbon de colapso
│   │   ├── preset_browser.rs          # búsqueda/filtro/categorías
│   │   ├── visualizers.rs             # scope DF, modos CR, espectro CA, collapse
│   │   └── pages/
│   │       ├── perform.rs
│   │       ├── fracture.rs
│   │       ├── resonance.rs
│   │       ├── atmosphere.rs
│   │       ├── transient.rs
│   │       ├── temporal.rs
│   │       ├── collapse.rs
│   │       └── chain.rs
│   └── dsp/
│       ├── mod.rs
│       ├── engine.rs                  # bloque, transporte, decimador, cadena, shared
│       ├── voice.rs                    # composición de una voz
│       ├── voice_manager.rs            # asignación/stealing/MPE
│       ├── engines/
│       │   ├── digital_fracture.rs
│       │   ├── cinematic_resonance.rs
│       │   ├── cosmic_atmosphere.rs
│       │   └── procedural_transient.rs
│       ├── temporal/
│       │   ├── modulation.rs
│       │   └── collapse.rs
│       ├── chain.rs                    # drive, EQ, chorus, reverb, width, limiter
│       ├── mod_matrix.rs               # macros y rutas fijas
│       └── shared.rs                   # SharedState, CommandRing, UI attrs
└── tests/
    ├── parameter_contract.rs
    ├── voice_allocation.rs
    ├── preset_render.rs
    ├── realtime_safety.rs
    ├── sample_rate_matrix.rs
    ├── dsp_units.rs
    └── ui_snapshot.rs
```

### 4.1 Responsabilidades

| Módulo | Responsabilidad | No debe hacer |
| --- | --- | --- |
| `lib.rs` | Implementar `Plugin`, `Vst3Plugin`, `process`, `activate`, editor; mapear `NoteEvent` a `SynthEvent`; exportar macros. | DSP, allocations por evento, lógica de UI. |
| `params.rs` | Derivar `Params`, definir IDs/rangos/defaults, enums, `snapshot()` plano y `Copy`. | Tocar audio, guardar estado en disco. |
| `presets.rs` | Parsear JSON embebido, validar, aplicar valores nativos por `ParamPtr`. | Renderizar audio, bloquear el hilo de audio. |
| `presets/validate.py` | Validar IDs contra `params.rs`, rangos, 10 presets, sin archivos de audio. | Ser dependencia de runtime. |
| `engine.rs` | Recibir bloque/eventos/transporte, dividir el bloque, actualizar params, renderizar voces, decimar, colapsar, cadena, publicar estado. | Conocer detalles internos de cada motor. |
| `voice_manager.rs` | Asignar/robar voces, mantener `seq`, note IDs, expresión MPE, sustain. | Sintetizar muestras. |
| `voice.rs` | Componer DF+CR+CA+PT, envelopes de voz, pan, gain, reset. | Modificar parámetros globales. |
| `engines/digital_fracture.rs` | Osciladores, sub, ruido, fold/fracture, drift. | Filtros globales, reverb. |
| `engines/cinematic_resonance.rs` | Banco modal, excitación, damping, material, stereo. | Generar la excitación inicial (la recibe). |
| `engines/cosmic_atmosphere.rs` | Formantes, aire, ruido, drift lento, coro. | Modificar el transporte. |
| `engines/procedural_transient.rs` | Excitar en note-on, click/strike/bow/breath/shatter, envíos. | Sostener la nota. |
| `temporal/modulation.rs` | LFOs, sync, step sequencer, chaos, `ModFrame`. | Producir audio. |
| `temporal/collapse.rs` | Difusión, delay time-warp, freeze, pulso, mix/routing. | Granular/slicear audio externo. |
| `chain.rs` | Drive, EQ, chorus, reverb, width, limiter, master. | Leer parámetros del host. |
| `shared.rs` | Atómicos UI→audio y audio→UI, ring de audición. | Locks, Vec, strings. |
| `editor/*` | Componer widgets, páginas, visualizadores, accesibilidad. | Escribir buffers de audio. |

---

## 5. Flujo de señal completo

### 5.1 Flujo por evento

```text
Host VST3
  │  NoteEvent / MidiCC / transport (nice-plug)
  ▼
lib.rs::collect_events()
  │  array fijo [SynthEvent; 2048], timing en samples
  ▼
Engine::process_block()
  │  set_params(snapshot)  set_transport(transport)
  │  split del bloque en cada timing de evento
  ▼
VoiceManager
  │  note_on / note_off / pressure / bend / tuning / timbre
  │  asignación determinista + stealing con fade
  ▼
Voice (16)
  ┌─────────────────────────────────────────────────────────────┐
  │  TemporalModulation (control-rate)                          │
  │    LFO1 + step + LFO2 + chaos → ModFrame                    │
  │                                                             │
  │  Digital Fracture ──┬──────────────► voice mix (dry)         │
  │                     └──► Cinematic Resonance ──► voice mix  │
  │  Procedural Transient ──┬───────────► voice mix (direct)     │
  │                         └──────────► Cinematic Resonance    │
  │  Cosmic Atmosphere ─────────────────► voice mix             │
  │                                                             │
  │  voice mix → Amp envelope → stereo pan → voice bus           │
  └─────────────────────────────────────────────────────────────┘
  ▼
Voice bus (estéreo, suma de 16)
  │
  ├─ si oversample > 1: decimador FIR estéreo (50 samples)
  ▼
Temporal Collapse (estéreo, global)
  │  diffusion → time-warp delay → freeze/blur → pulse → mix/routing
  ▼
Chain
  │  drive/ADAA → tone/EQ 3 bandas → chorus → reverb FDN → width
  ▼
Limiter (zero-lookahead) → master gain
  ▼
Stereo out
```

### 5.2 Serie y paralelo

| Etapa | Topología | Detalle |
| --- | --- | --- |
| DF → CR | Paralelo con dry | DF alimenta el banco modal y también el mix directo. `cr_excitation` controla cuánto entra a CR; `df_level` controla el dry. |
| PT → CR y direct | Paralelo | `pt_resonator_send` inyecta el transiente en CR; `pt_direct_send` lo suma al mix. |
| CA | Paralelo | No pasa por CR ni por DF. Se suma al mix con `ca_level`. |
| Voice mix | Suma | `df_direct + cr + ca + pt_direct`; luego amp envelope y pan. |
| Temporal Modulation | Control, no audio | Modula pitch/cutoff/resonancia/pan/collapse de los motores, no inserta audio. |
| Voice bus | Suma serie | 16 voces sumadas; no hay compresión por voz. |
| Decimador | Serie | Solo si `oversample` es 2×/4×; una instancia estéreo para todo el bus. |
| Temporal Collapse | Serie por defecto; send/parallel opcional | `tc_routing` 0 serial, 1 send, 2 parallel. |
| Chain | Serie | Drive → EQ → chorus → reverb → width → limiter. La reverb va después del chorus; el limiter al final. |
| Master | Serie | `master_gain` después del limiter, con suavizado. |

### 5.3 Dónde entra cada motor

- **Digital Fracture** es la fuente principal y la excitación de CR. Siempre
  está disponible; `df_on` lo silencia sin borrar su estado.
- **Cinematic Resonance** es un cuerpo resonante paralelo, no un filtro
  obligatorio. Puede sonar solo (si `df_level` bajo y `cr_excitation` alto).
- **Cosmic Atmosphere** es una capa independiente de aire/coro. No necesita
  excitación; se dispara con la nota y evoluciona con `ca_evolution`.
- **Procedural Transient** solo existe en el ataque. No tiene salida sostenida
  salvo la cola de su envelope.
- **Temporal Modulation** actualiza `ModFrame` cada 16 samples y se interpola
  linealmente; no es un efecto de audio.
- **Temporal Collapse** es el único motor que procesa el bus completo y puede
  congelar/estirar la señal ya sintetizada. No recibe audio externo.

### 5.4 Timing

- Los eventos MIDI se aplican en el sample exacto que reporta nice-plug
  (`event.timing()`), como en `KlyntoneNoctyra::process`.
- El transporte se lee una vez por bloque. Si el host no reporta tempo, se usa
  120 BPM; si no reporta posición, el motor temporal free-run acumula fase.
- `TemporalModulation` se evalúa cada `CONTROL_BLOCK = 16` frames. Los valores
  se interpolan entre puntos de control para evitar zipper.
- Los osciladores, resonadores, envelopes y filtros corren a audio rate
  (sample rate × oversample).
- El colapso y la cadena corren a sample rate base, después del decimador.

---

## 6. Arquitectura de voz, polifonía y motores

### 6.1 Voice manager y polifonía

| Aspecto | Decisión |
| --- | --- |
| Voces físicas | 16 (`MAX_VOICES = 16`) |
| Voces activas | `voice_count` 1..16; bajarlo roba voces con fade |
| Unison interno | No. DF tiene 2 osciladores + sub; CA tiene hasta 4 air voices; no se multiplican voces físicas |
| Asignación | libre → liberada más antigua → según `voice_steal_mode` |
| `voice_steal_mode` | 0 oldest, 1 quietest, 2 lowest note |
| Stealing | fade de 2 ms + reset de fase en cruce por cero; sin alloc |
| Note ID | `VoiceID::id()` si existe; fallback `note | channel << 16` |
| MPE | always-on: master 1/16, miembros 2..15; pressure, tuning, timbre por nota |
| Sustain | CC64 retiene notes; no es parámetro |
| All sound off | CC120/123 y `Plugin::reset` |
| Voice count visible | `SharedState.voice_notes` y `voice_engine_mask` |
| Legato | `voice_mode = 2`; mono retrigger configurable |

Reglas de asignación:

1. Si hay una voz libre (`!active`), se usa.
2. Si no, se elige una voz liberada según `voice_steal_mode`.
3. Si no hay liberadas, se elige una activa según `voice_steal_mode`.
4. La voz robada entra en `StealFade` durante 2 ms; al terminar se
   reinicializa con la nueva nota.
5. Si la nueva nota es la misma note ID de una voz activa, se trata como
   retrigger, no como robo (evita duplicados MPE).

La voz no tiene allocaciones. Todos los buffers de CR/CA/PT se reservan en
`prepare()` dentro de cada `Voice` o en el manager.

### 6.2 Digital Fracture

**Propósito.** Ser la fuente digital principal: sierras/cuadradas/pulsos/
triángulos con una copia "fracturada" (fase discontinua + wavefold) y un sub.
Es el material que excita la resonancia y el cuerpo directo del sonido.

**Interfaz pública (propuesta):**

```rust
pub struct DigitalFracture { /* estado fijo */ }

impl DigitalFracture {
    pub fn new(seed: u32) -> Self;
    pub fn prepare(&mut self, sample_rate: f32, oversample: usize);
    pub fn reset(&mut self);
    pub fn note_on(&mut self, ctx: &NoteContext, params: &DfParams);
    pub fn note_off(&mut self);
    pub fn set_params(&mut self, params: &DfParams);
    pub fn render_add(
        &mut self,
        out: &mut [f32],
        frames: usize,
        mods: &ModFrame,
        params: &DfParams,
    );
}
```

**Estado.**

- `phase_main: f32`, `phase_fracture: f32`, `phase_sub: f32`;
- `drift: Drift`, `rng: XorShift32`;
- `noise: Noise` (white/pink);
- `smooth_level`, `smooth_pitch`, `smooth_fold`, `smooth_fracture`;
- `dc: OnePole` (bloqueo DC local);
- `note`, `velocity`, `active`.

**Dependencias.** `klyntone-synth-core` (`PolyBlepOsc`, `Drift`, `Noise`,
`XorShift32`, `OnePole`, `midi_note_to_hz`), `ModFrame`, `DfParams`.

**Costo CPU.** Presupuesto 0,7 % de un núcleo por voz a 48 kHz/2×. A 4×
escala ~1,4 %. Con 16 voces: ~11 % del núcleo a 2× solo en DF.

**Parámetros.** `df_*` (15): nivel, pitch, fine, wave, pulse width, fracture,
fold, detune, phase, sub level/octave, noise level/color, drive.

**Detalle DSP.**

- Waveforms: saw, square, pulse, triangle, sine, fractured. PolyBLEP en los
  bordes; la copia fracturada usa `phase' = frac(phase * (1 + fracture) +
  hash(seed))` y un shaper con discontinuidad suave; `df_fold` aplica
  wavefolding (`sin`/`tanh` alrededor de 1.0).
- `df_detune` separa main y fracture en cents; `df_phase` desplaza la fase
  inicial de la copia; `phase_random` (Advanced) randomiza al note-on.
- Sub: square a 1 o 2 octavas; `df_sub_level`.
- Ruido: blanco o rosa; `df_noise_color`.
- Drive: `tanh` con makeup; siempre dentro del path oversampleado.
- El bloque es mono; el pan se aplica en `Voice`.

### 6.3 Cinematic Resonance

**Propósito.** Dar cuerpo físico y cinematográfico: cuerdas, vidrio, metal,
madera y piedra sintéticos. Es un banco de resonadores modales paralelos
excitado por DF y PT, con decay, damping, inharmonicidad y estereo.

**Interfaz pública:**

```rust
pub const MAX_RESONATOR_MODES: usize = 16;

pub struct CinematicResonance { /* 16 modos */ }

impl CinematicResonance {
    pub fn new(seed: u32) -> Self;
    pub fn prepare(&mut self, sample_rate: f32, max_oversample: usize);
    pub fn reset(&mut self);
    pub fn note_on(&mut self, ctx: &NoteContext, params: &CrParams);
    pub fn note_off(&mut self);
    pub fn set_params(&mut self, params: &CrParams);
    pub fn excite(&mut self, sample: f32, amount: f32);
    pub fn render_add_stereo(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        mods: &ModFrame,
        params: &CrParams,
    );
}
```

**Estado.**

- `modes: [ResonatorMode; 16]`, cada uno con `freq`, `q`, `gain_l`, `gain_r`,
  `svf_l`, `svf_r`, `phase`, `decay_coeff`;
- `material: Material`, `mode_count: usize`;
- `excitation_gain`, `bow_phase`, `bow_noise`, `damping`, `brightness`;
- `smooth_*` para coeficientes;
- `dc_l`, `dc_r`.

**Dependencias.** `klyntone-synth-core` (`TptSvf`, `OnePole`, `XorShift32`),
`ModFrame`, `CrParams`.

**Costo CPU.** Presupuesto 1,6 % por voz con 8 modos a 48 kHz/2×; 2,8 % con 16
modos. 16 voces con 8 modos: ~26 % del núcleo. El parámetro
`resonator_modes` permite bajar a 4 para draft.

**Parámetros.** `cr_*` (14): on, level, pitch, material, decay, damping,
brightness, inharmonic, excitation, bow, stretch, spread, resonance, key track.

**Detalle DSP.**

- Cada modo es un `TptSvf` en modo bandpass con `Q` derivado de
  `cr_decay_s` y `cr_damping`; la frecuencia se multiplica por la tabla de
  ratios del material y por `cr_stretch`.
- Tablas de ratios (constantes de diseño, no samples):
  - String: `[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, ...]`;
  - Glass: `[1.0, 2.76, 5.40, 8.93, 13.34, ...]`;
  - Metal: `[1.0, 2.32, 4.25, 6.63, 9.38, ...]`;
  - Wood: `[1.0, 3.90, 9.20, 15.10, ...]`;
  - Stone: `[1.0, 1.70, 3.10, 5.20, 7.80, ...]`.
- `cr_inharmonic` interpola entre la tabla armónica y la inarmónica.
- La excitación viene de `DigitalFracture::last_sample` y de
  `ProceduralTransient`; `cr_excitation` escala. `cr_bow` agrega una
  excitación continua de ruido filtrado para cuerdas frotadas.
- `cr_resonance` realimenta una fracción de la salida al banco, con límite
  duro para evitar inestabilidad.
- `cr_spread` reparte modos pares a izquierda y nones a derecha; `cr_key_track`
  sigue la nota.
- `cr_pitch` y `ModFrame.pitch` se aplican a todas las frecuencias.
- Al note-off, `cr_decay_s` controla la cola; la voz no se libera hasta que el
  amp envelope y el banco estén por debajo de `-90 dBFS`.

### 6.4 Cosmic Atmosphere

**Propósito.** Aportar aire, coro sintético, polvo cósmico y movimiento lento.
Es una capa paralela, no una fuente de excitación.

**Interfaz pública:**

```rust
pub const MAX_AIR_VOICES: usize = 4;

pub struct CosmicAtmosphere { /* 4 air voices + formants */ }

impl CosmicAtmosphere {
    pub fn new(seed: u32) -> Self;
    pub fn prepare(&mut self, sample_rate: f32, max_oversample: usize);
    pub fn reset(&mut self);
    pub fn note_on(&mut self, ctx: &NoteContext, params: &CaParams);
    pub fn note_off(&mut self);
    pub fn set_params(&mut self, params: &CaParams);
    pub fn render_add_stereo(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        mods: &ModFrame,
        params: &CaParams,
    );
}
```

**Estado.** 4 fases, 4 drift LFOs, 4 pan gains, 3 formant bandpass, ruido
blanco/rosa, envelope lento, filtro de aire, `smooth_*`.

**Dependencias.** `klyntone-synth-core` (`PolyBlepOsc` o seno, `TptSvf`,
`Noise`, `XorShift32`, `OnePole`), `ModFrame`, `CaParams`.

**Costo CPU.** Presupuesto 0,5 % por voz a 48 kHz/2× con 2 air voices; 0,9 %
con 4. 16 voces: ~8–14 %.

**Parámetros.** `ca_*` (13): on, level, pitch, detune, voices, formant, air,
noise, evolution, spread, choir, octave mix, phase.

**Detalle DSP.**

- Cada air voice es un oscilador cuasi-senoidal/triangular con detune y drift
  lento; `ca_voices` 1..4.
- `ca_formant` mueve tres formantes (tipo vocal) sobre el oscilador;
  `ca_choir` mezcla una versión formántica con coro.
- `ca_air` es ruido filtrado en alta frecuencia; `ca_noise` mezcla ruido
  blanco/rosa de banda completa.
- `ca_evolution` controla la profundidad de un random walk lento por voz;
  `tm2` y `ModFrame` pueden sumar deriva.
- `ca_octave_mix` agrega una octava arriba; `ca_phase` dispersa fases.
- Estéreo: cada air voice tiene pan fijo derivado de `ca_spread`; se suma al
  bus de voz sin pasar por CR.

### 6.5 Procedural Transient

**Propósito.** Generar el gesto de ataque: click, strike, bow, breath o
shatter. Es la única fuente que existe solo en el note-on; su cola alimenta CR
y el mix directo.

**Interfaz pública:**

```rust
pub enum TransientCharacter { Click, Strike, Bow, Breath, Shatter }

pub struct ProceduralTransient { /* estado */ }

impl ProceduralTransient {
    pub fn new(seed: u32) -> Self;
    pub fn prepare(&mut self, sample_rate: f32, max_oversample: usize);
    pub fn reset(&mut self);
    pub fn trigger(&mut self, ctx: &NoteContext, params: &PtParams);
    pub fn set_params(&mut self, params: &PtParams);
    pub fn render(&mut self, frames: usize, params: &PtParams) -> TransientFrame;
}
```

`TransientFrame` contiene `direct_l`, `direct_r`, `resonator_send` (mono) y
`active`; el `Voice` lo suma.

**Estado.** envelope de ataque, ruido, filtro, `character`, `random_seed`,
`tone`, `decay`, `active`.

**Dependencias.** `klyntone-synth-core` (`Noise`, `XorShift32`, `TptSvf`,
`OnePole`), `PtParams`.

**Costo CPU.** Despreciable en sostenido; en note-on, un burst de hasta 2 s con
un filtro. Presupuesto < 0,1 % por voz.

**Parámetros.** `pt_*` (9): on, level, character, decay, tone, velocity,
random, resonator send, direct send.

**Detalle DSP.**

- Click: impulso corto + high-pass.
- Strike: ruido con filtro bandpass y decay medio.
- Bow: ruido filtrado con ataque lento, para alimentar CR con `cr_bow`.
- Breath: ruido rosa con formante y modulación suave.
- Shatter: varios granos de ruido/impulsos internos (no samples) con
  dispersión temporal; prohibido leer audio externo.
- `pt_random` varía fase, tono y tiempo de decay de forma determinista por
  note-on.
- `pt_velocity` escala amplitud y brillo.

### 6.6 Temporal Modulation

**Propósito.** Mover el instrumento sin MIDI adicional: LFO principal,
step sequencer de 16 pasos, LFO lenta de deriva y chaos determinista. Es el
corazón de la sensación "autónoma".

**Interfaz pública:**

```rust
pub const MAX_STEPS: usize = 16;
pub const CONTROL_BLOCK: usize = 16;

pub struct TemporalModulation { /* LFO1, LFO2, secuenciador, chaos */ }

impl TemporalModulation {
    pub fn new(seed: u32) -> Self;
    pub fn prepare(&mut self, sample_rate: f32);
    pub fn reset(&mut self);
    pub fn note_on(&mut self, ctx: &NoteContext, params: &TmParams);
    pub fn set_params(&mut self, params: &TmParams);
    pub fn update(
        &mut self,
        transport: &TransportSnapshot,
        params: &TmParams,
        frames: usize,
    ) -> ModClock;

    /// Deriva el `ModFrame` de una voz a partir del reloj global. Aplica
    /// `tm_per_voice`, el phase offset y los depths. No aloca.
    pub fn frame_for_voice(&self, voice_seed: u32, params: &TmParams) -> ModFrame;

    /// Frame global para etapas que no son por voz (Temporal Collapse).
    /// `tm_per_voice` no afecta este frame.
    pub fn global_frame(&self, params: &TmParams) -> ModFrame;
}
```

**Estado.** fases de LFO1/LFO2, step index, step phase, chaos state, valores
suavizados por voz, `last_transport_pos`.

**Dependencias.** `TransportSnapshot`, `TmParams`, `XorShift32`.

**Costo CPU.** < 0,05 % por voz; se actualiza cada 16 frames, no por sample.

**Parámetros.** `tm_*` y `tm2_*` (18).

**Detalle DSP.**

- LFO1: sine, triangle, saw up/down, square, random sample-and-hold suavizado.
- Sync: si `tm_sync` y `position_valid`, la fase se deriva de `pos_beats` y
  `tm_division`; si no hay posición, hace free-run con el tempo válido (o 120
  BPM) y `tm_division`; si `tm_sync` está apagado, acumula a `tm_rate_hz`.
- Step sequencer: `tm_step_count` pasos, cada uno un valor determinista
  (hash de seed + índice); `tm_step_smooth` interpola entre pasos.
- `tm_chaos` es un random walk de baja frecuencia, no ruido audio-rate.
- `tm_per_voice` desplaza la fase por voz; si está apagado, todas las voces
  comparten fase.
- `ModClock` (global, por bloque de control) y `ModFrame` (por voz):
  ```rust
  #[derive(Clone, Copy, Default)]
  pub struct ModClock {
      pub lfo1: f32,
      pub lfo2: f32,
      pub step: f32,
      pub chaos: f32,
      pub phase: f32,
  }

  #[derive(Clone, Copy, Default)]
  pub struct ModFrame {
      pub pitch_semitones: f32,
      pub cutoff_octaves: f32,
      pub resonance: f32,
      pub pan: f32,
      pub collapse: f32,
  }
  ```
- `tm_pitch_depth` escala a ±2 semitonos; `tm_cutoff_depth` a ±4 octavas;
  `tm_collapse_depth` se suma a `tc_amount`; `tm_pan_depth` a ±1.
- `VoiceManager` parte el render en chunks de `CONTROL_BLOCK` (16 frames),
  llama `frame_for_voice` una vez por chunk y pasa ese `ModFrame` a
  `Voice::render_add`. Así la modulación es continua sin evaluar LFOs por
  sample.
- No hay modulación audio-rate en v1; el ancho de banda de modulación es
  ≤ 200 Hz. Esto es una decisión de costo y estabilidad.

### 6.7 Temporal Collapse Controller

**Propósito.** La firma del instrumento: una etapa global que estira, congela,
difunde y pulsa el tiempo percibido. Trabaja sobre la señal ya sintetizada,
nunca sobre audio externo.

**Interfaz pública:**

```rust
pub struct TemporalCollapse { /* delay/diffusion/feedback */ }

impl TemporalCollapse {
    pub fn new() -> Self;
    pub fn prepare(&mut self, sample_rate: f32, max_block: usize);
    pub fn reset(&mut self);
    pub fn set_params(&mut self, params: &TcParams);
    pub fn process(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        transport: &TransportSnapshot,
        mods: &ModFrame,
    );
    pub fn tail_active(&self) -> bool;
}
```

**Estado.** 4 allpass por canal, 2 delay lines por canal, read/write pointers,
feedback filters, pulse phase, freeze state, smoothers, DC blockers.

`TemporalCollapse` es global: recibe `TemporalModulation::global_frame()`, no
un `ModFrame` por voz. `tm_collapse_depth` se aplica una vez al bus, no por
voz; `tm_per_voice` solo afecta pitch/cutoff/pan de los motores de voz.

**Dependencias.** `TransportSnapshot`, `TcParams`, `ModFrame`, `klyntone-
synth-core` (`OnePole`, `XorShift32`).

**Costo CPU.** Presupuesto 1,5 % del núcleo total a 48 kHz, estéreo. No escala
con voces.

**Parámetros.** `tc_*` (15): on, amount, freeze, freeze amount, time, feedback,
diffusion, damping, pitch drift, pitch quantize, pulse division, pulse depth,
blur, mix, routing.

**Detalle DSP.**

1. **Diffusion:** 4 allpass por canal, delays primos cortos (7–47 ms),
   coeficientes suavizados; `tc_diffusion` controla el número/ganancia.
2. **Time-warp delay:** 2 líneas por canal con lectura modulada; `tc_time`
   mapea 5–500 ms; `tc_pitch_drift` modula la velocidad de lectura;
   `tc_pitch_quantize` cuantiza la deriva a semitono/quinta/octava.
3. **Freeze:** `tc_freeze` mutea la entrada al delay y sube la realimentación;
   `tc_freeze_amount` mezcla entre freeze total y parcial. No es un sampler:
   no hay slicing ni playback de material.
4. **Blur:** cadena de allpass con damping; `tc_blur` controla la difusión
   espectral.
5. **Pulse:** gate de amplitud sincronizado a `tc_pulse_division`; profundidad
   `tc_pulse_depth`. Es una modulación de amplitud, no un secuenciador de
   eventos. Sin posición de transporte, hace free-run con 120 BPM o el tempo
   disponible.
6. **Routing:** 0 serial (TC en serie; `tc_mix` crossfade dry/wet), 1 send
   (dry pasa; la salida wet se suma escalada por `tc_mix`), 2 parallel (dry y
   wet 100 % sumados con balance equal-power según `tc_mix`).
7. **Damping:** one-pole en el lazo de feedback; `tc_damping` evita
   acumulación de agudos.
8. **Estabilidad:** feedback máximo 0.95; límite de ganancia por etapa;
   flush de denormals; si `!is_finite`, reset del buffer y salida 0.

### 6.8 Chain

**Propósito.** Terminar el sonido: drive, tono, EQ, chorus, reverb, ancho
estéreo y limiter. No es un motor creativo principal; es la etapa de mezcla del
instrumento.

**Interfaz pública:**

```rust
pub struct Chain { /* etapas */ }

impl Chain {
    pub fn prepare(&mut self, sample_rate: f32, max_block: usize);
    pub fn reset(&mut self);
    pub fn set_params(&mut self, params: &ChainParams);
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], frames: usize);
    pub fn tail_active(&self) -> bool;
}
```

**Estado.** filtros de EQ, delay lines de chorus, FDN de reverb, estados de
width/limiter, smoothers.

**Dependencias.** `klyntone-synth-core` (`OnePole`, `TptSvf`, `XorShift32`),
`ChainParams`.

**Costo CPU.** 2–3 % del núcleo total; la reverb es la parte más cara.

**Parámetros.** 17 (`chain_*`, `chorus_*`, `reverb_*`).

**Detalle DSP.**

- Drive: `tanh`/ADAA suave, compensación de ganancia.
- Tone: tilt de una pole; EQ de 3 bandas (low shelf, mid peak, high shelf).
- Chorus: 2 delays modulados con LFO estéreo, mezcla.
- Reverb: FDN de 8 líneas, modos Plate/Hall/Gated, predelay, damping, width.
  Se adapta el diseño de NOCTYRA `dsp/reverb.rs`, pero se implementa en
  Fracture para no depender del crate del plugin.
- Width: M/S con `master_width`.
- Limiter: soft-knee, zero-lookahead, ceiling `limiter_ceiling_db`.
- Master gain suavizado.

---

## 7. Contrato de parámetros completo

### 7.1 Reglas

- **ID estable en snake_case.** Nunca se renombra ni se reutiliza. Un parámetro
  nuevo se agrega al final; uno obsoleto se mantiene como hidden/deprecated o
  se elimina solo con un bump de schema y migración.
- **Tipo:**
  - `F32` = `FloatParam`;
  - `I32` = `IntParam` (enum o entero);
  - `Bool` = `BoolParam`.
- **Unidad:** `%` = 0..1, `dB`, `ms`, `s`, `Hz`, `ct`, `st`, `ratio`, `enum`,
  `bool`.
- **Categoría:** Main, Temporal, Synthesis, Performance, Advanced.
- **Default:** valor nativo; los presets guardan valores nativos, no
  normalizados.
- **Motor:** qué bloque consume el parámetro.
- **Total:** 133 IDs. El test `parameter_contract.rs` debe fallar si el conteo,
  unicidad o rangos cambian.

Leyenda de motores:

| Código | Motor |
| --- | --- |
| `GLOBAL` | Voice manager / engine / master |
| `DF` | Digital Fracture |
| `CR` | Cinematic Resonance |
| `CA` | Cosmic Atmosphere |
| `PT` | Procedural Transient |
| `TM` | Temporal Modulation |
| `TC` | Temporal Collapse |
| `CHAIN` | Cadena post |
| `ADV` | Configuración avanzada |

### 7.2 Main y Performance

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

### 7.3 Digital Fracture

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

### 7.4 Cinematic Resonance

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

### 7.5 Cosmic Atmosphere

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

### 7.6 Procedural Transient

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

### 7.7 Temporal Modulation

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

### 7.8 Temporal Collapse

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
`tc_routing`: 0 Serial, 1 Send, 2 Parallel. En Serial, `tc_mix` es crossfade
dry/wet; en Send, `tc_mix` es la ganancia del envío; en Parallel, es un balance
equal-power.

### 7.9 Chain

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

### 7.10 Advanced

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

### 7.11 Macros: mapeo exacto

Los macros son **offsets de performance**, no reemplazos de los parámetros
base. `d = (macro - 0.5) * 2`, en `[-1, +1]`. Una macro en 0.5 es neutra.

| Macro | Primario | Secundarios |
| --- | --- | --- |
| `macro_fracture` | `df_level += 1.0 * d` | `df_fracture += 0.6 * d`; `df_fold += 0.5 * d` |
| `macro_resonance` | `cr_level += 1.0 * d` | `cr_excitation += 0.5 * d`; `cr_decay_s *= 2^(1.5 * d)` |
| `macro_atmosphere` | `ca_level += 1.0 * d` | `ca_air += 0.5 * d`; `ca_evolution += 0.4 * d` |
| `macro_collapse` | `tc_amount += 1.0 * d` | `tc_feedback += 0.35 * d`; `tc_blur += 0.5 * d` |
| `macro_motion` | `tm_cutoff_depth += 0.5 * d` | `tm_pitch_depth += 0.5 * d`; `tm_chaos += 0.35 * d`; `tm_rate_hz *= 2^(2.0 * d)` |
| `macro_tone` | `chain_tone += 1.0 * d` | `chain_eq_high_db += 6.0 * d`; `reverb_damping -= 0.4 * d`; `df_drive += 0.3 * d` |

Todos los resultados se limitan a los rangos de la tabla. El mapeo se calcula
en `mod_matrix.rs` una vez por bloque, no por sample.

Después de los macros se suman las contribuciones de performance y del
`ModFrame`:

```text
tc_amount_eff  = clamp(tc_amount + tm_collapse + at_collapse + mw_collapse)
cr_res_eff     = clamp(cr_resonance + tm_resonance + at_resonance)
df_fracture_eff= clamp(df_fracture + at_timbre + macro_fracture_offset)
```

`at_timbre` es la contribución de `PolyBrightness`/CC74 al `df_fracture` y al
cutoff, no un parámetro nuevo. Las fórmulas exactas se implementan en
`mod_matrix.rs` y se cubren con tests de contrato.

### 7.12 Curvas y suavizado

| Tipo | Curva | Suavizado |
| --- | --- | --- |
| Ganancias/niveles | lineal en dB o % | one-pole 10–20 ms |
| Tiempos de envelope/decay | logarítmica | one-pole 20–30 ms |
| Frecuencias/cutoff | logarítmica | un polo en log2, 15–25 ms |
| Ratios | logarítmica | one-pole 20 ms |
| Enums/bools | paso | snap en boundary de bloque, crossfade de 5 ms si afecta audio |
| Mezclas | lineal | 15 ms |

`SmoothingStyle` de nice-plug se usa para parámetros host; el engine tiene sus
propios `OnePole` para valores derivados (macros, MPE, modulación). Ambos se
inicializan en `prepare`/`reset` para evitar clicks al cargar un preset.

---

## 8. Contrato de interfaces Rust

Esta sección define las firmas objetivo. No es código final; es el contrato
que los work packages deben respetar.

### 8.1 Tipos base

```rust
pub const MAX_VOICES: usize = 16;
pub const MAX_RESONATOR_MODES: usize = 16;
pub const MAX_AIR_VOICES: usize = 4;
pub const MAX_BLOCK_FRAMES: usize = 2048;
pub const MAX_EVENTS: usize = 2048;
pub const CONTROL_BLOCK: usize = 16;
pub const MAX_OVERSAMPLE: usize = 4;

#[derive(Clone, Copy, Debug, Default)]
pub struct NoteContext {
    pub note: u8,
    pub velocity: f32,
    pub channel: u8,
    pub note_id: i32,
    pub tuning_semitones: f32,
    pub timbre: f32,
    pub pressure: f32,
    pub seed: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TransportSnapshot {
    pub playing: bool,
    pub tempo_bpm: f64,
    pub tempo_valid: bool,
    pub pos_beats: f64,
    pub pos_samples: i64,
    pub position_valid: bool,
    pub time_sig_num: i32,
    pub time_sig_den: i32,
    pub sample_rate: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ModClock {
    pub lfo1: f32,
    pub lfo2: f32,
    pub step: f32,
    pub chaos: f32,
    pub phase: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ModFrame {
    pub pitch_semitones: f32,
    pub cutoff_octaves: f32,
    pub resonance: f32,
    pub pan: f32,
    pub collapse: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StereoFrame {
    pub left: f32,
    pub right: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct PrepareContext {
    pub sample_rate: f32,
    pub max_block_frames: usize,
    pub max_oversample: usize,
}
```

### 8.1.1 Traits

Los motores se componen con dispatch estático. Los traits existen para
documentar el contrato y para tests de conformidad; **no** se usa `dyn` en el
camino de audio.

```rust
/// Etapa estéreo global (Collapse, Chain).
pub trait StereoStage<P: Copy> {
    fn prepare(&mut self, ctx: &PrepareContext);
    fn reset(&mut self);
    fn set_params(&mut self, params: &P);
    fn process(&mut self, left: &mut [f32], right: &mut [f32], frames: usize);
    fn tail_active(&self) -> bool;
}

/// Motor que aporta a una voz.
pub trait VoiceEngine<P: Copy> {
    fn prepare(&mut self, ctx: &PrepareContext);
    fn reset(&mut self);
    fn note_on(&mut self, ctx: &NoteContext, params: &P);
    fn note_off(&mut self);
    fn set_params(&mut self, params: &P);
    fn render_add(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        params: &P,
        mods: &ModFrame,
    );
}

/// Aplicación de un preset en UI; no se implementa en audio.
pub trait PresetSink {
    fn apply_native(&mut self, id: &str, value: f32) -> bool;
}
```

En la implementación, `P` se instancia con `TcParams` o `ChainParams`; no se
busca genericidad dinámica. Cada etapa también puede exponer métodos
inherentes para claridad.

### 8.2 Snapshot de parámetros

```rust
#[derive(Clone, Copy, Debug)]
pub struct FractureParams {
    pub main: MainParams,
    pub df: DfParams,
    pub cr: CrParams,
    pub ca: CaParams,
    pub pt: PtParams,
    pub tm: TmParams,
    pub tc: TcParams,
    pub chain: ChainParams,
    pub adv: AdvParams,
}

impl Default for FractureParams { /* defaults de §7 */ }

impl FractureParams {
    /// Effective values after macros and performance offsets.
    pub fn effective(&self) -> FractureParams;
}
```

Cada sub-struct es `Copy`, sin `Vec`, sin `String`. `.effective()` aplica
macros, `key_track`, `aftertouch`, `modwheel` y clamp; se llama una vez por
bloque. El engine no lee `nice-plug` directamente.

`FractureParams` no debe contener `Arc`, `Box`, `Vec` ni referencias. Esto
permite copiarlo al inicio del bloque sin allocations.

### 8.3 Eventos internos

```rust
#[derive(Clone, Copy, Debug)]
pub enum SynthEvent {
    NoteOn {
        timing: u32,
        note: u8,
        velocity: f32,
        channel: u8,
        note_id: i32,
    },
    NoteOff {
        timing: u32,
        note: u8,
        channel: u8,
        note_id: i32,
    },
    PolyPressure {
        timing: u32,
        note: u8,
        pressure: f32,
        channel: u8,
        note_id: i32,
    },
    ChannelPressure {
        timing: u32,
        pressure: f32,
        channel: u8,
    },
    PitchBend {
        timing: u32,
        value: f32,
        channel: u8,
    },
    Timbre {
        timing: u32,
        value: f32,
        channel: u8,
    },
    Tuning {
        timing: u32,
        semitones: f32,
        channel: u8,
        note_id: i32,
    },
    AllSoundOff,
    AllNotesOff,
}
```

`lib.rs` mapea `NoteEvent` a `SynthEvent` con un array fijo
`[SynthEvent; MAX_EVENTS]`. No se usa `Vec` ni `push`.

### 8.4 Voice

```rust
pub struct Voice {
    pub state: VoiceState,
    pub note: u8,
    pub channel: u8,
    pub note_id: i32,
    pub seq: u64,
    pub velocity: f32,
    pub aftertouch: f32,
    pub tuning: f32,
    pub timbre: f32,
    pub pan_l: f32,
    pub pan_r: f32,
    pub layer_gain: f32,
    df: DigitalFracture,
    cr: CinematicResonance,
    ca: CosmicAtmosphere,
    pt: ProceduralTransient,
    amp_env: Adsr,
    aux_env: Adsr,
    steal_fade: StealFade,
}

impl Voice {
    pub fn new(seed: u32) -> Self;
    pub fn prepare(&mut self, sample_rate: f32, oversample: usize);
    pub fn reset(&mut self);
    pub fn note_on(&mut self, ctx: &NoteContext, params: &FractureParams);
    pub fn note_off(&mut self);
    pub fn set_aftertouch(&mut self, value: f32);
    pub fn set_tuning(&mut self, semitones: f32);
    pub fn set_timbre(&mut self, value: f32);
    pub fn render_add(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        params: &FractureParams,
        mods: &ModFrame,
    );
    pub fn is_active(&self) -> bool;
    pub fn is_released(&self) -> bool;
    pub fn tail_active(&self) -> bool;
}
```

`render_add` suma al bus; no lo reemplaza. El voice manager llama a todas las
voces activas y luego aplica el envelope global de voz.

### 8.5 Voice manager

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceState {
    Free,
    Active,
    Released,
    Stealing,
}

pub struct VoiceManager {
    voices: [Voice; MAX_VOICES],
    next_seq: u64,
    expression: [NoteExpression; 64],
    sustain: bool,
}

impl VoiceManager {
    pub fn new() -> Self;
    pub fn prepare(&mut self, sample_rate: f32, oversample: usize);
    pub fn reset(&mut self);
    pub fn note_on(&mut self, ctx: NoteContext, params: &FractureParams) -> usize;
    pub fn note_off(&mut self, note: u8, channel: u8, note_id: i32);
    pub fn poly_pressure(&mut self, note: u8, channel: u8, note_id: i32, value: f32);
    pub fn channel_pressure(&mut self, channel: u8, value: f32);
    pub fn pitch_bend(&mut self, channel: u8, value: f32);
    pub fn tuning(&mut self, note: u8, channel: u8, note_id: i32, semitones: f32);
    pub fn timbre(&mut self, channel: u8, value: f32);
    pub fn sustain(&mut self, down: bool);
    pub fn all_sound_off(&mut self);
    pub fn render_add(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        params: &FractureParams,
        modulation: &TemporalModulation,
    );
    pub fn active_count(&self) -> usize;
}
```

### 8.6 Engine

```rust
pub struct Engine {
    voices: VoiceManager,
    modulation: TemporalModulation,
    collapse: TemporalCollapse,
    chain: Chain,
    decimator_l: Decimator,
    decimator_r: Decimator,
    params: FractureParams,
    transport: TransportSnapshot,
    sample_rate: f32,
    oversample: usize,
    shared: Arc<SharedState>,
}

impl Engine {
    pub fn new(shared: Arc<SharedState>) -> Self;
    pub fn prepare(&mut self, sample_rate: f32, max_block: usize);
    pub fn reset(&mut self);
    pub fn set_params(&mut self, params: FractureParams);
    pub fn set_transport(&mut self, transport: TransportSnapshot);
    pub fn process_block(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        events: &[SynthEvent],
    );
    pub fn latency_samples(&self) -> u32;
    pub fn tail_active(&self) -> bool;
}
```

`process_block`:

1. `let p = self.params.effective();`
2. procesa eventos en orden de `timing` y renderiza sub-bloques;
3. actualiza `modulation` cada `CONTROL_BLOCK` y obtiene `global_frame`;
4. renderiza voces a `left/right` con `frame_for_voice`;
5. decima si `oversample > 1`;
6. `collapse.process` con `global_frame`;
7. `chain.process`;
8. publica medidores/voces/CPU;
9. no aloca.

### 8.7 SharedState y UI↔audio

```rust
pub struct SharedState {
    pub active_voices: AtomicU32,
    pub voice_notes: [AtomicU32; MAX_VOICES],
    pub voice_pressure: [AtomicU32; MAX_VOICES],
    pub voice_mask: [AtomicU32; MAX_VOICES],
    pub peak_left: AtomicU32,
    pub peak_right: AtomicU32,
    pub cpu_percent: AtomicU32,
    pub freeze_active: AtomicBool,
    pub tempo_bpm: AtomicU32,
    ring: CommandRing,
}

pub enum UiCommand {
    NoteOn { note: u8, velocity: u8 },
    NoteOff { note: u8 },
    AllNotesOff,
    PitchBend { value: f32 },
    ModWheel { value: f32 },
    Panic,
}
```

Reglas:

- `SharedState` usa `AtomicU32`/`AtomicBool` con `Ordering::Relaxed` para
  telemetría y `Acquire/Release` para el ring.
- El editor nunca bloquea el audio. El audio nunca espera al editor.
- `CommandRing` replica el patrón de `plugins/klyntone-noctyra/src/dsp/
  engine.rs`: array fijo de `AtomicU64`, sin alloc, descarta comandos si está
  lleno.
- Los parámetros musicales no pasan por el ring: van por `ParamSetter` →
  `Params` → `snapshot()` al inicio del bloque. El ring es solo para audición
  y panic, igual que NOCTYRA.

### 8.8 Plugin wrapper

```rust
pub struct KlyntoneFracture {
    params: Arc<FractureParamsNicePlug>,
    shared: Arc<SharedState>,
    engine: Engine,
}

impl Plugin for KlyntoneFracture { /* NAME, VENDOR, AUDIO_IO_LAYOUTS, MIDI_INPUT, ... */ }
impl Vst3Plugin for KlyntoneFracture { /* CLASS_ID, SUBCATEGORIES */ }

nice_plug::nice_export_vst3!(KlyntoneFracture);

#[cfg(feature = "clap")]
impl ClapPlugin for KlyntoneFracture {
    const CLAP_ID: &'static str = "com.klyntone.temporal-fracture";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Cinematic autonomous DSP synthesizer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::Instrument, ClapFeature::Synthesizer, ClapFeature::Stereo];
}

#[cfg(feature = "clap")]
nice_plug::nice_export_clap!(KlyntoneFracture);
```

`FractureParamsNicePlug` es el `#[derive(Params)]` de `params.rs`; el nombre se
elige para no confundirlo con `FractureParams` (snapshot plano). La UI recibe
`Arc<FractureParamsNicePlug>` y `Arc<SharedState>`.

### 8.9 Presets

```rust
pub const PRESET_SCHEMA: &str = "klyntone.fracture.presets";
pub const PRESET_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub category: String,
    pub description: String,
    pub tags: Vec<String>,
    pub values: BTreeMap<String, f32>,
}

pub fn presets() -> &'static [Preset];
pub fn categories() -> &'static [String];
pub fn parse_bank(raw: &str) -> Result<PresetBank, String>;
pub fn apply_preset(
    preset: &Preset,
    map: &[(String, ParamPtr)],
    setter: &ParamSetter,
) -> usize;
```

`apply_preset` usa `preview_normalized` y `_internal_set_normalized_value`
como `plugins/klyntone-noctyra/src/editor.rs`; encapsula el `unsafe` en un
único lugar y valida `is_finite`. El parser de presets y la UI pueden usar
`Vec`/`BTreeMap`/`String`; esas rutas corren en UI o en el hilo de carga, nunca
desde `Engine::process_block`.

---

## 9. Real-time safety

### 9.1 Reglas absolutas del hilo de audio

| Regla | Implementación |
| --- | --- |
| Sin allocations | Todos los buffers en `prepare`; arrays fijos; sin `Vec`, `Box`, `String`, `format!` en `process`. |
| Sin locks | Atómicos y ring SPSC; nunca `Mutex`, `RwLock`, `parking_lot`. |
| Sin I/O | Sin archivos, red, logging con formato, `println!`. |
| Sin syscalls | Sin `Instant::now` dentro del loop de samples; la CPU se mide por bloque con un contador externo. |
| Sin pánico | Índices acotados; `get`/clamp; no `unwrap` en rutas de audio. |
| Sin NaN/Inf | Guardas por etapa; reset de voz/efecto; salida 0. |
| Sin denormals | Flush `< 1e-20` en estados y salidas; DC blocker. |

La medición de CPU de NOCTYRA usa `Instant::now()` en `process`, una vez por
bloque, no por sample. Fracture puede hacer lo mismo, pero el benchmark real
se hace con un contador de ciclos o con el test offline; no se permite
`Instant` dentro del loop de samples.

### 9.2 Preasignación

`prepare(sample_rate, max_block)` reserva:

| Recurso | Cota |
| --- | --- |
| 16 voces | `[Voice; 16]` |
| Modos de resonancia | `16 * MAX_RESONATOR_MODES` filtros |
| Air voices | `16 * 4` osciladores |
| Decimador | 2 × 401 taps + delay de 401 |
| Colapso | 2 × delay de 500 ms a 4× (96 k samples por canal, 192 k estéreo) + allpass |
| Reverb FDN | 8 líneas + predelay 200 ms a 4× |
| Eventos | `[SynthEvent; 2048]` |
| Step sequencer | `[f32; 16]` |
| Expresión MPE | `[NoteExpression; 64]` |

Memoria objetivo: menos de 24 MiB por instancia a 2×; menos de 40 MiB a 4×.
No se redimensiona ningún buffer durante el render. Cambiar `oversample`
resetea los buffers ya reservados al máximo; no realloca. Si el host entrega
un bloque mayor que `MAX_BLOCK_FRAMES`, `Engine::process_block` lo subdivide
en chunks de como máximo 2048 frames; no se reserva memoria en el camino.

### 9.3 Límites de voces y resonadores

- `MAX_VOICES = 16` es duro. `voice_count` solo puede bajar.
- `MAX_RESONATOR_MODES = 16` es duro. `quality` y `resonator_modes` solo
  bajan.
- `MAX_AIR_VOICES = 4` es duro.
- `MAX_EVENTOS = 2048` por bloque; si el host manda más, se descartan los
  sobrantes y se registra un contador atómico para la UI.
- El banco modal nunca supera 16 modos por voz; no hay voces dinámicas.

### 9.4 RNG determinista

- `XorShift32` con estado `u32`, sin dependencia de `rand`.
- Semilla por voz: `rng_seed ^ (note as u32) << 8 ^ (channel as u32) << 16 ^
  sequence`.
- La misma secuencia de eventos y la misma semilla producen el mismo render
  (bit-exact salvo diferencias de FMA del CPU).
- `phase_random`, `pt_random`, `tm_chaos` y `ca_evolution` usan el mismo RNG
  por voz, con streams separados (offsets) para no correlacionar.
- No se usa tiempo del sistema ni direcciones de memoria como semilla.

### 9.5 Smoothing

- Parámetros continuos: one-pole con tiempo `smoothing_ms` (12 ms default).
- Frecuencias de filtro: suavizado en `log2` para que el barrido sea musical.
- Ganancias: suavizado lineal en amplitud.
- Enums: se aplican en boundary de bloque; si cambian una etapa audible
  (waveform, material, routing), se hace crossfade de 5 ms o reset de fase
  controlado.
- Cambio de preset: `ParamSetter` actualiza params; el engine detecta un
  `preset_epoch` atómico y hace reset de voces/efectos en el próximo bloque
  para evitar estados mezclados. El reset es determinista y no aloca.

### 9.6 Oversampling selectivo

- El bus de voces se renderiza a `base * factor`, con un decimador FIR Kaiser
  por canal. Factores 1×, 2×, 4×.
- El colapso y la cadena corren a rate base. La saturación de la cadena usa
  ADAA/tanh; si el test de alias falla, se agrega un stage 2× local sin cambiar
  la latencia global (se compensa).
- El decimador es el mismo diseño de NOCTYRA: 201 taps a 2×, 401 a 4×, cutoff
  0.475 de la rate base, Kaiser beta 7.86, ~80 dB de stopband, 50 samples de
  latencia.
- `oversample = 0` (1×) no usa decimador y reporta latencia 0.
- Cambiar `oversample` en runtime resetea el decimador y las líneas de delay;
  puede producir un click; se permite solo en silencio o con crossfade de
  10 ms.

### 9.7 Denormals y estabilidad

- `flush_denormal(x)` devuelve 0 si `|x| < 1e-20`.
- DC blocker de un polo a 5 Hz después del bus de voces y después de CR/TC.
- Resonadores: `Q` máximo acotado (por ejemplo 80), feedback de CR ≤ 0.85,
  feedback de TC ≤ 0.95.
- Si una voz produce `!is_finite`, se llama `kill()` y se publica un contador
  `nan_events`; el audio de esa voz es 0.
- Si el colapso o la reverb producen `!is_finite`, se resetean sus buffers y
  se devuelve 0 por un bloque; el resto del instrumento sigue.
- Tests de 10 minutos con feedback máximo y 16 voces no deben producir NaN,
  Inf ni denormals.

### 9.8 Sample-rate independence

- Tiempos en ms/s, frecuencias en Hz, pitches en semitonos/cents.
- Coeficientes calculados desde `sample_rate` en `prepare`/`set_params`, no
  hardcodeados.
- `cutoff` clamp a `0.45 * sample_rate` para evitar inestabilidad.
- LFOs sync usan `beats_per_cycle * 60 / tempo`; free usan Hz.
- Reverb/delay usan tiempos en ms y se recalculan si cambia la rate.
- Tests a 44.1, 48, 96 y 192 kHz; el mismo preset debe dar el mismo pitch y
  una duración de envelope dentro del 2 %.

### 9.9 Voice stealing y clicks

- Fade de 2 ms al robar; el nuevo note-on espera al final del fade.
- Reset de fase del DF en el primer cruce por cero dentro de 1 ms si es
  posible; si no, phase = 0.
- CR se re-excita desde cero; CA arranca con fase nueva; PT se dispara.
- El envelope de amp de la voz robada baja a 0 antes de reutilizar el slot.
- Test: 32 note-ons con 16 voces, sin discontinuidad > 0.05 en la salida
  normalizada; medir con `max_abs_diff` por sample.

### 9.10 Latencia

| Modo | Latencia reportada |
| --- | --- |
| 1× | 0 samples |
| 2× | 50 samples |
| 4× | 50 samples |
| Limiter | 0 samples (zero-lookahead) |
| Resto | 0 samples |

`context.set_latency_samples(self.engine.latency_samples())` se llama en
`activate` y en `process` solo si cambió. A 48 kHz, 50 samples = 1.04 ms.

---

## 10. UI

### 10.1 Principios

- La UI es una consola cinematográfica, no un panel de laboratorio. Páginas
  claras, macros siempre visibles y visualizadores que explican el sonido.
- Reutiliza `klyntone-plugin-common` sin duplicar tokens. El tema se aplica con
  `crate::theme::apply_theme(ctx)`.
- El canvas de referencia es 1280×800; se escala uniformemente al viewport y
  se letterboxea, como el canvas 1100×700 de NOCTYRA. Si el alto es menor que
  640, se envuelve en un scroll area.
- Ningún control crítico depende solo del color. Los estados tienen texto,
  forma y posición además de color.

### 10.2 Estructura

```text
┌──────────────────────────────────────────────────────────────────────┐
│ HEADER: logo | preset browser | prev/next | BPM/Sync | CPU | voices  │
├──────────────┬───────────────────────────────────────────────────────┤
│ MACRO RAIL   │ PAGE                                                  │
│ Fracture     │  PERFORM / FRACTURE / RESONANCE / ATMOSPHERE /        │
│ Resonance    │  TRANSIENT / TEMPORAL / COLLAPSE / CHAIN              │
│ Atmosphere   │                                                       │
│ Collapse     │  controls + visualizer + help text                    │
│ Motion       │                                                       │
│ Tone         │                                                       │
│              │                                                       │
│ COLLAPSE     │                                                       │
│ RIBBON       │                                                       │
├──────────────┴───────────────────────────────────────────────────────┤
│ FOOTER: keyboard 2 octavas | voice LEDs | aftertouch bars | meter     │
└──────────────────────────────────────────────────────────────────────┘
```

### 10.3 Páginas y secciones

| Página | Contenido | Widgets principales |
| --- | --- | --- |
| **PERFORM** | 6 macros, voice LEDs, keyboard, ribbon de colapso, preset, CPU | `Knob`, `VoiceLeds`, `PianoKeyboard`, `Ribbon`, `StereoMeter` |
| **FRACTURE** | `df_*`, scope de waveform, fracture/fold, sub/noise | `Knob`, `NeonSlider`, `Segmented`, scope custom |
| **RESONANCE** | material, decay, damping, inharmonic, excitation, bow, spread, modos | `Knob`, `Segmented`, visualizador de decay/modos |
| **ATMOSPHERE** | air voices, formant, air, noise, evolution, choir, octave, spread | `Knob`, `NeonSlider`, espectro |
| **TRANSIENT** | character, decay, tone, velocity, random, sends | `Segmented`, `Knob`, scope de transient |
| **TEMPORAL** | LFO1, sync/division/shape, depth, steps 1..16, chaos, LFO2 | `Knob`, `Segmented`, step editor custom |
| **COLLAPSE** | freeze, amount, time, feedback, diffusion, damping, pitch drift, quantize, pulse, blur, mix, routing | `NeonButton`, `Knob`, `Segmented`, visualizador de delay |
| **CHAIN** | drive, tone, EQ 3 bandas, chorus, reverb, width, limiter, master | `Knob`, `NeonSlider`, `StereoMeter` |

### 10.4 Header y macros

- Header: nombre del preset, categoría, flechas prev/next, botón de browser,
  indicador `SYNC` con BPM, CPU %, voces activas, icono MIDI/MPE.
- El preset browser se abre con click o `Ctrl+P`; búsqueda por texto, filtro
  por categoría, lista con teclado, `Enter` aplica, `Esc` cierra. No hay
  "Save" en v1; se muestra "Read-only bank" y se guarda desde el host.
- Macros: 6 knobs grandes en la rail izquierda; cada uno muestra su valor
  0..1, su nombre y un tooltip con los parámetros que mueve. `macro_collapse`
  se puede manejar también con el ribbon horizontal (performance).
- El ribbon no es un pitch bend; es un control de gesto para
  `macro_collapse` y `tm_chaos`, con retorno suave al centro. Se etiqueta
  "TEMPORAL SCRUB" para no confundirlo con el ribbon de NOCTYRA.

### 10.5 Visualizadores

- **DF scope:** forma de onda de 2 ciclos, con la copia fracturada en magenta y
  la principal en cian. No es un osciloscopio de audio del host; es una
  visualización de la fase actual.
- **CR modes:** barras de decay por modo, ordenadas por frecuencia; el material
  cambia la distribución. Muestra los primeros 8/16 modos.
- **CA spectrum:** espectro suave de las air voices y formantes; se actualiza a
  20 Hz, no por frame de audio.
- **Transient scope:** envelope del transient con el carácter seleccionado.
- **Collapse field:** diagrama de delay/freeze con el tiempo actual y la
  realimentación; el freeze se muestra como un anillo detenido.
- **Step editor:** 16 celdas con valor 0..1; click/drag; teclado; el paso actual
  se resalta si `tm_sync`.

Los visualizadores leen snapshots atómicos o copias de estado de UI; nunca
bloquean el audio. Se actualizan a 30–60 fps y se desactivan si la ventana no
está visible.

### 10.6 Navegación y teclado

| Acción | Atajo |
| --- | --- |
| Página siguiente/anterior | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| Página 1..8 | `Ctrl+1`..`Ctrl+8` |
| Preset browser | `Ctrl+P` |
| Preset anterior/siguiente | `[` / `]` o flechas del header |
| Cerrar popover/browser | `Esc` |
| Ajuste fino | `Shift` + drag |
| Reset de control | doble click |
| Foco siguiente/anterior | `Tab` / `Shift+Tab` |
| Ajustar con teclado | flechas; `PageUp/Down` coarse; `Home/End` min/max |
| Panic | `Ctrl+.` |

No hay atajos que dependan de una sola tecla sin foco, salvo `Esc` para cerrar.

### 10.7 Accesibilidad

- Cada control usa `response.widget_info(|| WidgetInfo::labeled(Role::...,
  enabled, text))`, como el editor de NOCTYRA.
- Roles: `Slider` para knobs/sliders, `Button` para toggles, `ComboBox` para
  enums, `Tab` para páginas, `CheckBox` para bools, `Group` para paneles.
- `accesskit` debe anunciar nombre, valor, unidad y estado; los medidores
  anuncian "-12.3 dB" no solo una barra.
- Focus ring visible con `paint::focus_ring`; contraste de texto ≥ 4.5:1
  (usar `theme::contrast_ratio` en tests de tema).
- No usar color como único indicador: los LEDs de voz tienen número; los
  estados on/off tienen texto; los errores tienen icono y texto.
- Soporte de zoom/HiDPI: el canvas se escala; el texto usa la escala de egui.
- reduced motion: toggle de UI (no parámetro de audio) que desactiva halos y
  animaciones decorativas; los visualizadores siguen funcionando a baja tasa.
- Tooltips con ID estable y valor nativo, útiles para soporte y automatización.

### 10.8 Integración con `klyntone-plugin-common`

| Necesidad | Widget/API |
| --- | --- |
| Fondo synthwave | `SynthwaveBackdrop::new().intensity(...).paint(...)` |
| Paneles | `GlowPanel::new(accent).title(...).meta(...).show(ui, ...)` |
| Títulos | `SectionHeader::new(...).index(...).meta(...)` |
| Knobs | `Knob::new(id, &get, &mut set).range(...).unit(...).bipolar(...)` |
| Sliders | `NeonSlider` |
| Botones/toggles | `NeonButton`, `NeonTag` |
| Segmentados | `Segmented` |
| Voces | `VoiceLeds` |
| Aftertouch | `AftertouchBars` |
| Medidores | `StereoMeter` |
| Teclado | `PianoKeyboard`, `NoteTracker` |
| Ribbon | `Ribbon` |
| Preset box | `preset_box` o browser propio con los mismos tokens |

El adaptador `src/theme.rs` solo reexporta y aplica; no redefine la paleta. Si
se necesita un acento "fracture", se construye con `Accent::new` usando
`palette::VIOLET`, `palette::MAGENTA_DARK`, `palette::PINK_LIGHT` y se documenta
en `design/README.md`.

### 10.9 Estados y errores

- Si el bundle no puede cargar un preset, la UI muestra "Preset bank empty" y
  el engine usa defaults; no bloquea.
- Si el host no reporta tempo, el header muestra `120 BPM (fallback)` y el LED
  `SYNC` queda ámbar.
- Si el CPU supera 80 %, el header muestra un badge ámbar; no cambia el audio
  automáticamente.
- Si hay NaN, se muestra un contador en Advanced y se resetea la voz; no se
  oculta.
- Si el editor se abre en un viewport menor a 1000×640, se escala y se permite
  scroll; no se recorta el footer.

---

## 11. Presets y estado

### 11.1 Esquema JSON

`presets/presets.json` (ejemplo abreviado; el banco real tiene 10 presets):

```json
{
  "schema": "klyntone.fracture.presets",
  "version": 1,
  "engine": "Klyntone Fracture 0.1.0",
  "value_format": "native",
  "categories": [
    "Impact", "Drone", "Pulse", "Glass",
    "Noir", "Cosmic", "Collapse", "Hybrid"
  ],
  "presets": [
    {
      "name": "First Fracture",
      "category": "Impact",
      "description": "Golpe metálico con cuerpo resonante y cola corta.",
      "tags": ["impact", "metal", "cinematic"],
      "values": {
        "master_gain": -6.0,
        "df_level": 0.82,
        "df_wave": 0,
        "df_fracture": 0.55,
        "df_fold": 0.35,
        "cr_level": 0.7,
        "cr_material": 2,
        "cr_decay_s": 2.5,
        "pt_character": 1,
        "pt_level": 0.8,
        "tc_amount": 0.15,
        "reverb_mode": 1,
        "reverb_mix": 0.28
      }
    }
  ]
}
```

Reglas del schema:

- `schema` y `version` obligatorios.
- `values` usa IDs nativos de §7; no valores normalizados.
- Un preset puede omitir IDs: los faltantes quedan en el default del parámetro.
- IDs desconocidos se ignoran con warning, no rompen la carga.
- `true`/`false` se aceptan para bools; números para ints/floats.
- El banco embebido es de solo lectura. El estado del host guarda los valores
  efectivos.
- `validate.py` debe verificar: 10 presets, IDs conocidos, rangos, tipos,
  categorías válidas, nombres únicos, sin archivos `.wav/.sfz/.mid` en
  `presets/`, y que cada preset renderice sin NaN.

### 11.2 Factory/default

`FractureParams::default()` es el estado de fábrica y no es un preset del
banco. Se usa cuando el host crea una instancia nueva. El preset `Init` no se
lista en los 10; si se agrega, no cuenta para el banco inicial.

Defaults clave del estado de fábrica: `df_level = 0.70`, `cr_level = 0.50`,
`ca_level = 0.20`, `pt_level = 0.40`, `tc_amount = 0.25`, `reverb_mix = 0.30`,
`master_gain = -6 dB`, `oversample = 2×`, `quality = Normal`.

### 11.3 10 presets iniciales

| # | Nombre | Categoría | Intención | Ajustes clave |
| --- | --- | --- | --- | --- |
| 1 | **First Fracture** | Impact | Golpe metálico, cuerpo corto, cola de sala | `df_fracture=0.55`, `df_fold=0.35`, `cr_material=2`, `cr_decay=2.5`, `pt_character=1`, `reverb=Hall` |
| 2 | **Obsidian Choir** | Drone | Coro oscuro, cuerda frotada, movimiento lento | `ca_choir=0.8`, `ca_formant=0.2`, `cr_bow=0.35`, `cr_decay=8`, `reverb_decay=8` |
| 3 | **Chronos Bloom** | Pulse | Floración rítmica sincronizada | `tm_sync=true`, `tm_division=3`, `tm_cutoff_depth=0.5`, `tc_pulse_division=4`, `tc_pulse_depth=0.35` |
| 4 | **Glass Cathedral** | Glass | Vidrio inarmónico, espacio amplio | `cr_material=1`, `cr_inharmonic=0.7`, `cr_brightness=0.8`, `cr_spread=0.8`, `reverb=Plate` |
| 5 | **Signal Requiem** | Noir | Oscuro, colapsado, intimista | `df_wave=3`, `df_fracture=0.35`, `tc_amount=0.55`, `tc_damping=0.7`, `master_gain=-8` |
| 6 | **Orbital Dust** | Cosmic | Polvo cósmico, deriva muy lenta | `ca_level=0.7`, `ca_evolution=0.15`, `ca_noise=0.5`, `tm2_depth=0.4`, `reverb_decay=10` |
| 7 | **Temporal Rip** | Collapse | Colapso extremo, smear y freeze | `tc_amount=0.85`, `tc_feedback=0.7`, `tc_diffusion=0.8`, `tc_blur=0.8`, `tc_mix=0.7` |
| 8 | **Carbon Aria** | Hybrid | Voz sintética sobre madera | `ca_choir=0.9`, `ca_formant=0.65`, `cr_material=3`, `cr_bow=0.5`, `chorus_mix=0.4` |
| 9 | **Event Horizon** | Drone | Sub enorme, freeze, gravedad | `df_sub_level=0.9`, `df_sub_octave=2`, `tc_freeze=true`, `tc_freeze_amount=0.7`, `cr_decay=8` |
| 10 | **Last Light** | Noir | Textura escasa, final de película | `df_level=0.5`, `ca_level=0.35`, `pt_level=0.2`, `cr_decay=6`, `reverb_mix=0.45`, `master_gain=-7` |

Ninguno usa nombres de películas, marcas, compositores ni material de
terceros. Son nombres originales.

### 11.4 Persistencia

- **Estado del host:** nice-plug guarda todos los parámetros con `#[id]` en el
  estado VST3. No hay estado opaco custom en v1.
- **Preset embebido:** `include_str!("../presets/presets.json")`, parseado una
  vez con `OnceLock`, como NOCTYRA.
- **Preset de usuario:** fuera de v1. Si se agrega, ruta propuesta:
  `$XDG_DATA_HOME/klyntone/temporal-fracture/presets/*.json` o
  `~/.local/share/klyntone/temporal-fracture/presets/`, con el mismo schema y
  validación. La carga sería en UI/background, nunca en audio.
- **Migración:** si un ID desaparece, el preset lo ignora; si cambia de
  semántica, se bumpa `version` y se escribe un migrador en `presets.rs`.
  Nunca se reutiliza un ID para otro parámetro.

### 11.5 Automatización

- El host ve los 133 parámetros con IDs estables y rangos nativos.
- La automatización se aplica por bloque (`SAMPLE_ACCURATE_AUTOMATION =
  false`); el smoothing del engine evita zipper.
- Los parámetros de tempo (`tm_sync`, `tm_division`, `tc_pulse_division`) leen
  el transporte, no automation de tempo.
- `macro_*` son automatizables; mueven varios parámetros de forma
  determinista.
- No se automatizan `rng_seed`, `oversample`, `quality` ni `resonator_modes`
  durante una nota si eso causa reset/click; la UI lo advierte. El host puede
  hacerlo, pero el engine aplica crossfade/reset controlado.

---

## 12. Empaquetado e instalación

### 12.1 Bundle VST3

`bundler.toml`:

```toml
[klyntone-fracture]
name = "Klyntone Fracture"
```

`scripts/bundle-linux.sh` se adapta de NOCTYRA:

```bash
BUNDLE_NAME="Klyntone Fracture"
BUNDLE="target/bundles/${BUNDLE_NAME}.vst3"
LIB="target/release/libklyntone_fracture.so"
SO="${BUNDLE}/Contents/x86_64-linux/${BUNDLE_NAME}.so"
cargo build --release --locked
# copiar lib, verificar GetPluginFactory / ModuleEntry / ModuleExit con nm -D
```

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
`ffmpeg` ni `alsa`. Solo Rust y las dependencias gráficas de egui que ya usa
NOCTYRA.

### 12.3 `install-user.sh`

Agregar una tercera llamada:

```bash
install_vst3_bundle klyntone-fracture "Klyntone Fracture"
```

El helper ya compila con `scripts/bundle-linux.sh`, copia a `~/.vst3`, borra el
bundle anterior y refresca caches. No hay que cambiar la lógica.

### 12.4 AppImage

En `packaging/build-appimage.sh`, después de NOCTYRA:

```bash
FRACTURE_DIR="$ROOT/plugins/klyntone-fracture"
FRACTURE_BUNDLE="Klyntone Fracture.vst3"
if [ -f "$FRACTURE_DIR/Cargo.toml" ]; then
  "$FRACTURE_DIR/scripts/bundle-linux.sh"
  cp -a "$FRACTURE_DIR/target/bundles/${FRACTURE_BUNDLE}" "$plugin_dest/"
  installed_plugins+=("$FRACTURE_BUNDLE")
fi
```

El `install-vst3.sh` generado ya itera `"$here"/*.vst3`, así que no necesita
cambios. El AppDir incluye el bundle en
`usr/lib/klyntone/plugins/Klyntone Fracture.vst3`.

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
version     : 0.1.0
category    : Instrument|Synth
buses       : 0 audio in / 1 audio out, midi in: true, midi out: false, gui: true
latency     : 0 samples (1x) / 50 samples (2x/4x, una vez procesando)
editor size : 1280x800
parameters  : 133
state save  : ok
```

El scanner debe reportar `is_instrument = true`. Si no, aplicar el hallazgo de
§2.4: agregar `"fracture"` a `INSTRUMENT_HINTS` en
`crates/klyntone-plugin/src/scanner.rs`.

### 12.6 CLAP opcional

Si se habilita:

```bash
cargo build --release --features clap
# bundle .clap con el mismo .so y un descriptor CLAP
cargo run -p klyntone-plugin --features clap-host --bin klyntone-clap-probe -- ...
```

No se incluye en `PKGBUILD` ni en `install-user.sh` hasta que el probe CLAP
pase en un host real. El bundle VST3 es el entregable obligatorio.

### 12.7 Versión y compatibilidad

| Artefacto | Versión |
| --- | --- |
| Plugin | `0.1.0` |
| Schema de presets | `1` |
| Contrato de parámetros | `1` (133 IDs) |
| `klyntone-synth-core` | `0.1.0` |
| Bundle | `Klyntone Fracture.vst3` |

El estado VST3 guarda los parámetros por ID. Un cambio de versión que agregue
parámetros es compatible; uno que los renombre requiere migración y bump de
schema. Los presets viejos deben seguir cargando con defaults para IDs
faltantes.

---

## 13. Objetivos medibles

Las cifras son presupuestos de arquitectura, no mediciones. Se validan en la
máquina de referencia (x86_64, 8 núcleos, 3.5 GHz, Rust release, 48 kHz) y se
registran en `tests/` y en el README. El CI puede correr los tests funcionales;
los benchmarks de CPU se corren localmente y se comparan contra el baseline.

### 13.1 CPU

| Escenario | Objetivo | Límite de fallo |
| --- | --- | --- |
| 1 voz, 2×, todos los motores | ≤ 3.0 % de un núcleo | 5.0 % |
| 16 voces, 2×, 8 modos, 2 air voices | ≤ 55 % | 70 % |
| 16 voces, 2×, 16 modos, 4 air voices | ≤ 75 % | 90 % |
| 8 voces, 4×, 8 modos | ≤ 55 % | 70 % |
| Idle (sin notas, reverb tail) | ≤ 2 % | 4 % |
| 1 voz, 1× | ≤ 2.0 % | 3.5 % |

El test `cpu_profile_16_voices` mide 10 s de audio con un acorde de 16 notas y
falla si supera el límite de fallo. El resultado se imprime como tabla.

### 13.2 Latencia

| Medida | Objetivo |
| --- | --- |
| 1× | 0 samples |
| 2×/4× | 50 samples |
| A 48 kHz | ≤ 1.1 ms |
| Limiter | 0 samples de lookahead |
| Cambio de oversample | reportado en el próximo bloque, sin crash |

### 13.3 Memoria

| Medida | Objetivo |
| --- | --- |
| Instancia a 2× | ≤ 24 MiB |
| Instancia a 4× | ≤ 40 MiB |
| Allocations en `process` | 0 |
| Crecimiento por bloque | 0 |

Test `realtime_safety.rs` usa un allocator contador en `cfg(test)` o la feature
`nice-plug/assert_process_allocs` para verificar cero allocations.

### 13.4 Aliasing

| Señal | 2× | 4× |
| --- | --- | --- |
| Saw DF a 1 kHz | ≤ -60 dB | ≤ -75 dB |
| Fractured/wavefold | ≤ -55 dB | ≤ -70 dB |
| Transient con ruido | ≤ -60 dB | ≤ -75 dB |

El método es renderizar, quitar la fundamental y los armónicos conocidos, y
medir la energía residual en bins no armónicos. NOCTYRA reporta 0.00381 a 1× y
0.00010 a 4× para una saw de 8.37 kHz; Fracture usa esa referencia como
baseline, no como objetivo copiado.

### 13.5 Clicks y discontinuidades

- Cambio de preset, macro, cutoff y freeze: `max_abs_diff` entre samples
  consecutivos ≤ 0.05 en la salida normalizada, medido en 1 ms alrededor del
  cambio.
- Voice stealing: 32 note-ons con 16 voces; sin picos > 0.1 fuera de la
  envolvente esperada.
- Inicio/stop del transporte: el LFO sync no salta más de 0.02 en un sample.

### 13.6 DC y clipping

| Métrica | Objetivo |
| --- | --- |
| DC después de 10 s de release | ≤ -80 dBFS |
| Peak con limiter, acorde 16 voces | ≤ -1 dBFS |
| Muestras fuera de [-1, 1] con limiter | 0 |
| NaN/Inf en 10 min | 0 |
| Denormals | flush; sin picos de CPU |

### 13.7 Estabilidad

- 10 minutos de render continuo con `tc_feedback = 0.95`, `cr_resonance =
  0.85`, 16 voces y freeze: sin NaN, sin Inf, sin denormals, sin crecimiento
  de memoria.
- 4 sample rates × 5 block sizes (1, 32, 64, 512, 2048): sin crash, pitch
  correcto, envelopes dentro del 2 %.
- 100 ciclos de preset load/reset: sin clicks ni estados residuales.

### 13.8 Presets

- 10 presets: todos renderizan 4 s, `peak ≤ -0.5 dBFS` con limiter, sin NaN.
- Cada preset puede omitir IDs; el validador confirma que los presentes son
  conocidos y que los faltantes usan el default del parámetro.
- `validate.py` pasa sin warnings.
- El banco no contiene archivos de audio.

---

## 14. Work packages y paralelización

### 14.1 Tabla

| WP | Entrega | Complejidad | Depende de | Paralelizable con |
| --- | --- | --- | --- | --- |
| **WP0** | Scaffolding `plugins/klyntone-fracture`, `klyntone-synth-core`, CI de plugins, `theme.rs`, `bundler.toml` | Media | — | — |
| **WP1** | `params.rs` con 133 IDs, enums, defaults, `snapshot()`, test de contrato; `presets.rs` esqueleto y schema | Media | WP0 | WP2 |
| **WP2** | `voice_manager.rs`, `voice.rs`, `engine.rs` mínimo, eventos, shared state, tests de asignación | Alta | WP0, WP1 | WP3, WP4, WP5, WP8 |
| **WP3** | `DigitalFracture` completo, tests de pitch/alias/wavefold | Media | WP2 | WP4, WP5, WP8 |
| **WP4** | `CinematicResonance`, materiales, modos, tests de decay/estabilidad | Alta | WP2 | WP3, WP5, WP8 |
| **WP5** | `CosmicAtmosphere` + `ProceduralTransient`, tests de forma/envolvente | Media | WP2 | WP3, WP4, WP8 |
| **WP6** | `TemporalModulation`, sync, step editor data, chaos, tests de tempo | Media | WP2, WP1 | WP7 |
| **WP7** | `TemporalCollapse`, freeze, difusión, pulso, tests de estabilidad | Alta | WP2, WP6 | WP3, WP4, WP5 |
| **WP8** | `Chain` (drive/EQ/chorus/reverb/width/limiter), tests de DC/clip | Media | WP2 | WP3, WP4, WP5 |
| **WP9** | Editor: header, macros, 8 páginas, browser, visualizadores, accesibilidad | Alta | WP1 | WP10, WP11 |
| **WP10** | 10 presets, `validate.py`, QA de render, ajuste de loudness | Media | WP3–WP8 | WP9 |
| **WP11** | Bundle, PKGBUILD, install-user, AppImage, scanner hint, probe, README | Media | WP9, WP10 | — |
| **WP12** | Benchmarks CPU/memoria/alias, tests de sample rate, 10 min soak | Alta | WP7, WP8, WP10 | WP11 |

### 14.2 Camino crítico

```text
WP0 → WP1 → WP2 → WP4 → WP7 → WP10 → WP11
                 ↘ WP3 ↗
                 ↘ WP5 ↗
                 ↘ WP8 ↗
```

- WP3, WP4, WP5 y WP8 pueden ir en paralelo después de WP2.
- WP6 puede empezar con WP1 y el contrato de transporte, pero necesita WP2
  para integrarse.
- WP7 necesita WP6 para el pulso sync, pero su delay/difusión puede
  prototiparse antes.
- WP9 puede empezar cuando WP1 define parámetros; las páginas se paralelizan
  por motor.
- WP10 necesita que los motores suenen; se puede escribir el JSON y el
  validador antes.
- WP11 necesita el nombre final y el bundle; se puede preparar el script
  antes.

### 14.3 Regla de integración

Cada WP debe:

1. compilar `cargo build --release --locked` en su workspace;
2. pasar `cargo test --release`;
3. no agregar allocations en `process`;
4. no cambiar IDs existentes;
5. agregar un test o actualizar uno existente;
6. documentar parámetros nuevos en §7 y en el README.

---

## 15. Riesgos y decisiones abiertas

### 15.1 Riesgos

| Riesgo | Impacto | Mitigación |
| --- | --- | --- |
| El banco modal de 16 modos es caro | CPU > objetivo | Prototipo 4/8/16 modos; `quality` y `resonator_modes`; medir antes de UI final |
| El colapso suena a "reverb rara" y no a colapso | Producto sin identidad | Prototipo A/B de freeze, difusión y pitch drift; presets extremos; test de escucha |
| 16 voces a 2× no entran en CPU | No se puede usar en sesión | Bajar a 12 voces o 8 modos por defecto; `voice_count` y `quality` |
| El wavefold/fracture aliasa | Sonido sucio | 2×/4×, ADAA, límite de fold; test de alias |
| La extracción a `klyntone-synth-core` rompe NOCTYRA | Regresión | No tocar NOCTYRA; el crate es nuevo y solo Fracture lo usa en v1 |
| Los presets no tienen loudness consistente | Salto al cambiar preset | Medir peak/RMS/LUFS; normalizar ganancia por preset; limiter |
| La UI de 8 páginas es demasiado densa | Mala usabilidad | Macros siempre visibles, páginas por motor, advanced drawer, test de snapshot |
| El scanner clasifica Fracture como efecto | No aparece como instrumento | Agregar `"fracture"` a `INSTRUMENT_HINTS` o `"Synth"` al display name |
| CLAP no se puede probar | Formato opcional roto | No incluir en packaging hasta que el probe pase; VST3 primero |
| El host no manda transporte | LFOs sync no funcionan | Fallback 120 BPM y free-run; UI lo indica |
| La automatización por bloque produce zipper | Parámetros ásperos | Smoothing 12–30 ms; test de macro/cutoff |
| El freeze deja el instrumento "trabado" | Mala experiencia | `tc_freeze` es un toggle; `tc_freeze_amount`; panic; reset al cambiar preset |

### 15.2 Decisiones abiertas que requieren prototipo

1. **Freeze:** ¿mutea la entrada al delay, congela el buffer o congela los
   coeficientes? La propuesta es mutear la entrada y subir feedback; el
   prototipo debe decidir si suena a "tiempo detenido" o a "loop".
2. **CR per-voice vs bus:** la arquitectura elige per-voice para polifonía
   real. Si el CPU no alcanza, un banco compartido por bus pierde identidad
   por nota; se prototipa antes de cambiar.
3. **16 vs 12 voces:** se decide con el benchmark de WP12. La UI y el contrato
   ya soportan 16; bajar el máximo es un cambio de constante, no de schema.
4. **Oversample por defecto:** 2× es el default; si el CPU de 16 voces no
   entra, 1× con ADAA o 2× con 8 modos. Se decide con medición.
5. **Macro depths:** la tabla de §7.11 es una hipótesis musical; se ajusta con
   A/B de presets, sin cambiar IDs.
6. **User presets:** v1 solo banco embebido. Si se agrega, decidir carpeta
   XDG y formato de export; no cambia el schema.
7. **Nombre del bundle:** `Klyntone Fracture` vs incluir "Synth" para
   el scanner. La decisión preferida es mantener el nombre y arreglar el
   scanner.
8. **CLAP:** decidir si se entrega en v0.2 o se deja como feature de
   desarrollo.
9. **Visualizadores:** decidir si el DF scope es fase o audio; la propuesta es
   fase para no mentir sobre el buffer del host.
10. **Reverb:** adaptar el FDN de NOCTYRA o diseñar uno nuevo para Fracture. La
    propuesta es adaptar el algoritmo, no la dependencia.

---

## 16. Criterios de aceptación de la arquitectura

La arquitectura se considera aceptada cuando:

1. El documento define el producto y sus límites sin ambigüedad: 100 % DSP,
   sin samples, sin audio input, sin slicing/granular externo; MIDI y
   transporte permitidos.
2. Cita la infraestructura real del repo y distingue lo que se reutiliza de lo
   que falta.
3. La decisión de integración es explícita: plugin nuevo, workspace
   independiente, VST3 primario, CLAP opcional, `klyntone-synth-core` acotado.
4. El árbol de módulos asigna responsabilidades y límites a voice, engines,
   temporal, collapse, chain, params, presets, editor y tests.
5. El flujo de señal indica serie/paralelo y el punto de entrada de cada motor.
6. Cada motor tiene propósito, interfaz, estado, dependencias, costo CPU y
   parámetros.
7. El contrato de parámetros tiene 133 IDs únicos, rangos, defaults, unidades,
   categorías y motor afectado; alcanza para escribir presets, UI y tests.
8. Los contratos Rust cubren snapshot, eventos, voz, manager, engine, shared
   state, plugin y presets; no hay locks ni allocations en audio.
9. Las reglas RT cubren preasignación, límites, RNG, smoothing, oversampling,
   denormals, sample-rate independence, stealing y latencia.
10. La UI define páginas, macros, navegación, accesibilidad e integración con
    `klyntone-plugin-common`.
11. Los presets definen schema, factory, 10 iniciales, persistencia y
    automatización.
12. El empaquetado cubre bundle, PKGBUILD, install-user, AppImage, probe y
    versión.
13. Los objetivos medibles son verificables: CPU, latencia, memoria, alias,
    clicks, DC, clipping.
14. Los work packages tienen dependencias y paralelización; el camino crítico
    es claro.
15. Los riesgos y decisiones abiertas están listados con mitigación o
    prototipo.
16. No se modificó código existente; el entregable es solo este documento.

---

## Apéndice A — Enums y tablas de sincronización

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
`Instrument|Synth`, 0 in/1 out, MIDI in true, editor 1280×800, 133 parámetros,
estado guardado/restaurado y render offline no silencioso.

---

## Apéndice C — Matriz de trazabilidad

| Requisito | Sección | Evidencia/archivo |
| --- | --- | --- |
| 100 % DSP, sin samples | §1.2 | `AudioIOLayout` sin input; sin deps de muestras |
| Sin audio input | §1.2, §8.8 | `main_input_channels: None` |
| MIDI/transport | §2.5, §5.4, §8.3 | `MidiConfig::MidiCCs`, `TransportSnapshot` |
| Plugin VST3 nuevo | §3.1 | `plugins/klyntone-fracture/Cargo.toml` |
| Reutilizar common | §2.3, §10.8 | `klyntone-plugin-common` |
| Shared synth core | §3.3 | `plugins/klyntone-synth-core` |
| 16 voces/MPE | §6.1 | `MAX_VOICES`, `VoiceManager` |
| 4 motores | §6.2–6.5 | `engines/*` |
| Temporal modulation | §6.6 | `temporal/modulation.rs` |
| Temporal collapse | §6.7 | `temporal/collapse.rs` |
| Cadena/master | §6.8, §5.1 | `chain.rs` |
| 133 parámetros | §7 | tablas §7.2–7.10 |
| Presets 10 | §11.3 | `presets/presets.json` |
| Empaquetado | §12 | `PKGBUILD`, scripts |
| RT safety | §9 | reglas y tests |
| CPU/latencia/memoria | §13 | objetivos y tests |
| Work packages | §14 | tabla y camino crítico |
| Riesgos | §15 | tabla y prototipos |
| Aceptación | §16 | checklist |
