# Klyntone NOCTYRA — v0.2

Sintetizador polifónico de 8 voces inspirado en el carácter del Yamaha CS-80.
DSP propio en Rust, sin samples y sin dependencias de audio externas. Este
milestone implementa el núcleo DSP de la fase 1 del plan, oversampling real
2×/4×, MPE completo, capas dual/split independientes, un banco de 28 presets
originales con navegador y una UI shell sobre el mockup synthwave aprobado.

> **Originalidad.** NOCTYRA no es una copia de Arturia CS-80 V ni usa logos,
> samples, presets ni artwork de Yamaha/Arturia/*Blade Runner*. La arquitectura
> de dos VCO, mixer, HPF/LPF, dos envelopes, aftertouch y ribbon es el idioma
> clásico del sintetizador analógico; el sonido y el arte son propios.

---

## Build

Requisitos: Rust estable (edición 2024), Linux x86_64 y las dependencias
gráficas habituales de egui/baseview (las mismas del resto de plugins Klyntone).

```sh
cd plugins/klyntone-noctyra

# Tests del motor y del editor headless
cargo test --release

# Plugin VST3
cargo build --release

# Bundle Linux: target/bundles/Klyntone Noctyra.vst3
./scripts/bundle-linux.sh

# Instalación manual en el perfil del usuario
mkdir -p ~/.vst3
cp -a "target/bundles/Klyntone Noctyra.vst3" ~/.vst3/
```

El workspace es independiente (`[workspace]` en `Cargo.toml`) y no depende de
los crates de la aplicación principal. Usa el crate local
`plugins/klyntone-plugin-common` para el tema y los widgets compartidos.
`assets/fonts/` se incluye en tiempo de compilación.

### Instalación junto a Orchestra

Desde la raíz del repositorio, el instalador de usuario compila y copia ambos
plugins (Orchestra y NOCTYRA) a `~/.vst3`:

```sh
./scripts/install-user.sh
```

En Arch/Manjaro/CachyOS, el paquete `klyntone-git` instala ambos bundles en
`/usr/lib/vst3/`. El AppImage incluye los dos y los instala con
`usr/lib/klyntone/plugins/install-vst3.sh`.

### Standalone para QA

```sh
cargo run --release --features standalone --bin standalone
```

---

## Uso

- Insertá **Klyntone NOCTYRA** como instrumento VST3 en Klyntone, Reaper o
  Ardour (Linux x86_64, 0 entradas / 1 salida estéreo, MIDI in).
- Enviá MIDI por el canal 1. Pitch bend, mod wheel, poly aftertouch y channel
  pressure se mapean al motor; el ribbon y el teclado de audición están en la UI.
- El estado se guarda con el proyecto del host: todos los parámetros tienen IDs
  estables.
- El header abre el **navegador de presets**: 28 presets originales agrupados en
  Pad, Brass, Strings, Keys, Lead y FX, con búsqueda y filtro por categoría. Las
  flechas recorren el banco y el preset activo se aplica a los parámetros.
- El banco es de solo lectura en v0.2; para conservar una variante, guardá el
  preset desde el DAW.

## Empaquetado

| Destino | Ruta |
| --- | --- |
| Bundle local | `target/bundles/Klyntone Noctyra.vst3` |
| Usuario | `~/.vst3/Klyntone Noctyra.vst3` |
| Sistema (PKGBUILD) | `/usr/lib/vst3/Klyntone Noctyra.vst3` |
| AppImage (sin instalar) | `usr/lib/klyntone/plugins/Klyntone Noctyra.vst3` |

El script `scripts/bundle-linux.sh` solo necesita `cargo build --release`; no
requiere `cargo-nice-plug`. Verificá el bundle con el probe del host:

```sh
cd ../..
cargo run -p klyntone-plugin --bin klyntone-vst3-probe -- \
  "plugins/klyntone-noctyra/target/bundles/Klyntone Noctyra.vst3"
```

---

## Validación

```sh
cd plugins/klyntone-noctyra
cargo fmt --check
cargo test --release
cargo build --release --locked
./scripts/bundle-linux.sh
cargo run -p klyntone-plugin --bin klyntone-vst3-probe -- \
  "plugins/klyntone-noctyra/target/bundles/Klyntone Noctyra.vst3"
```

El probe debe reportar:

```text
name        : Klyntone Noctyra
vendor      : Klyntone
version     : 0.2.0
category    : Instrument|Synth
buses       : 0 audio in / 1 audio out, midi in: true, midi out: false, gui: true
latency     : 0 samples (probe reads before activation; 50 once processing starts at 2×/4×)
editor size : 1100x700
```

La salida del probe es silencio porque no envía notas MIDI; el motor se valida
con los tests offline (`default_patch_is_audible_when_played`,
`rendered_output_is_not_silent`, `eight_voice_chord_does_not_clip`).

---

## Arquitectura

```text
src/
├── lib.rs              Parámetros estables + Plugin/VST3 + eventos MIDI
├── presets.rs          Banco embebido de 28 presets (presets/presets.json)
├── theme.rs            Adaptador de tema/fuentes (crate plugin-common)
├── editor.rs           UI shell 1100×700 escalable + teclado de audición
├── bin/standalone.rs   QA visual/audio sin DAW
└── dsp/
    ├── oscillator.rs   VCO PolyBLEP, drift, ruido, sub
    ├── filter.rs       SVF TPT 12 dB/octava + saturación + OnePole
    ├── envelope.rs     ADSR con IL/AL para el filtro
    ├── oversample.rs   Decimador FIR Kaiser 2×/4× sin allocs en audio
    ├── voice.rs        Voz completa (2 VCO, sub, ruido, ring, HPF/LPF, VCA, MPE)
    ├── engine.rs       Asignación de 8 voces, MPE, capas, oversampling, FX, SharedState
    └── modfx.rs        Chorus estéreo, tremolo y brilliance
```

### Flujo de señal por voz

```text
VCO A ─┐
VCO B ─┼─► Mixer (A, B, SUB, NOISE, RING A×B) ─► HPF 12 dB ─► saturación
SUB   ─┤
NOISE ─┤
RING  ─┘
        └─► LPF 12 dB ◄─ Filter Env (IL/AL + ADSR) + AT + Key Track
                         └─► VCA ◄─ Amp ADSR × Velocity × AT
```

- **VCO A/B:** sierra, cuadrada, pulso con PWM y triángulo; tune/fine, nivel y
  on/off. Sierras, cuadradas y pulsos usan PolyBLEP. Drift determinista por voz
  (random walk lento, ±4 cents).
- **Sub:** una o dos octavas abajo, con nivel.
- **Ruido:** blanco o rosa (aproximación de un polo), con nivel.
- **Ring:** producto VCO A × VCO B, con nivel.
- **HPF y LPF:** SVF TPT estable para cualquier cutoff/resonancia. El LPF aplica
  saturación `tanh` suave antes del integrador. Ambos filtros están en serie.
- **Oversampling:** todas las etapas no lineales de la voz (osciladores,
  PolyBLEP, ring, saturación y filtros) se renderizan a 1×, 2× o 4×. Un
  decimador FIR pasa-bajo Kaiser (~80 dB de stopband, 201/401 taps) vuelve a la
  frecuencia del host. No hay allocaciones en audio: coeficientes y delay line
  se reservan en `prepare()` y el cambio de factor solo intercambia slices.
- **Filter Env:** ADSR con `IL` (initial level) y `AL` (attack level). Modula el
  cutoff en octavas; el aftertouch y el key tracking se suman.
- **VCA Env:** ADSR propio, sensibilidad a velocity y aftertouch.
- **Expresión:** poly aftertouch por nota, channel pressure como fallback, pitch
  bend global, mod wheel (vibrato), ribbon y portamento. MPE: note-on/off por
  canal, pitch bend por nota (canal miembro), pressure por nota, timbre/CC74 por
  nota y poly tuning; el canal maestro (0/15) actúa como fallback global. El
  último bend/pressure/timbre por canal se recuerda y se aplica a las notas
  nuevas, aunque el host los envíe antes del note-on.
- **Capas:** Single, Dual (dos voces por nota) y Split (la capa II toma las
  notas sobre el split point). Cada capa tiene su propio patch completo: VCOs,
  sub, ruido, ring, HPF/LPF, envelopes, aftertouch y velocity. Comparten los 8
  voices físicos (Dual usa 2 por nota; Split usa 1).
- **Global:** chorus estéreo (delay modulado), tremolo, brilliance (tilt de
  agudos), master gain y medidores L/R.

### Asignación de voces

- 8 voces fijas, índice estable 0–7 para los LEDs.
- Primero se usa una voz libre; después la voz liberada más antigua; después la
  voz activa más antigua. El criterio es determinista (`seq` monotónico).
- La identidad de una nota es `(note_id, channel, layer)`. Si el host provee
  note ID (CLAP/VST3), dos notas iguales y superpuestas en el mismo canal se
  asignan a voces distintas y se liberan por ID. Si no hay ID, se usa
  `(note, channel)` como fallback.
- Nota repetida sobre la misma tecla/canal/layer reutiliza su voz en lugar de
  apilar otra.
- `all sound off` / CC 120 / CC 123 matan todas las voces.

### Tiempo real

- Sin allocaciones en `process()`: eventos en un array fijo, snapshot de
  parámetros es `Copy`, chorus y decimador se reservan en `prepare()`.
- MIDI sample-accurate: el bloque se renderiza en segmentos entre eventos.
- NaN/Inf y denormales se limpian en filtros, voz, decimador y mezcla final.
- `SharedState` publica voces, presiones, picos L/R y CPU con atómicos; el
  teclado de audición entra por un ring SPSC sin locks.
- **Latencia de oversampling:** 1× = 0 samples; 2× y 4× = **50 samples** a
  cualquier sample rate (grupo del FIR, ~1.04 ms a 48 kHz). El host recibe la
  latencia en `activate()` y se actualiza si el usuario cambia el factor.
- Cambiar 1×/2×/4× en caliente reinicia el decimador y puede producir un click;
  el parámetro es ideal para ajustar antes de tocar o para render offline.

### Rendimiento medido

Perfilado con 8 voces simultáneas (acorde de 8 notas), parche sostenido,
`cargo test --release`, 48 kHz, una sesión de 1 segundo de audio por factor en
un núcleo moderno de referencia:

| Factor | CPU de un núcleo | Alias residual (saw 8.37 kHz) |
| --- | --- | --- |
| 1× | 6.5 % | 0.00381 |
| 2× | 11.7 % | — |
| 4× | 23.3 % | 0.00010 |

El alias residual es la energía espectral fuera de los armónicos de la nota,
medida con ventana Hann; 4× la reduce ~37× respecto de 1×. Son cifras de
referencia, no un límite contractual; el test `cpu_profile_eight_voices_at_48k`
falla si un factor deja de ser realtime (< 100 % de un núcleo).

### Parámetros

Todos los parámetros tienen IDs estables y se guardan/restauran con el estado
del host. Nombres y rangos principales:

| Grupo | IDs |
| --- | --- |
| Global | `master_gain`, `pitch_range`, `portamento`, `ribbon`, `velocity_sens`, `oversample` |
| Capas | `layer_mode`, `layer_balance`, `layer1_transpose`, `layer2_transpose`, `split_point` |
| Aftertouch | `at_cutoff`, `at_vca`, `at_vibrato` |
| VCO A/B | `vco_a_wave/on/tune/fine/pw/level`, `vco_b_*` |
| Mixer | `sub_level`, `sub_octave`, `noise_level`, `noise_pink`, `ring_level` |
| Filtros | `hpf_cutoff`, `hpf_res`, `lpf_cutoff`, `lpf_res`, `filter_drive`, `filter_env_amt`, `filter_kbd` |
| Filter Env | `fenv_il`, `fenv_al`, `fenv_a`, `fenv_d`, `fenv_s`, `fenv_r` |
| VCA Env | `aenv_a`, `aenv_d`, `aenv_s`, `aenv_r` |
| Capa II | `l2_*` (mismo conjunto completo que la capa I: VCOs, mixer, filtros, envelopes, AT y velocity) |
| FX | `chorus_rate/depth/mix`, `tremolo_rate/depth`, `brilliance` |

Los waveforms usan enteros estables: `0 = saw`, `1 = square`, `2 = pulse`,
`3 = triangle`. `layer_mode`: `0 = single`, `1 = dual`, `2 = split`.
`oversample`: `1`, `2` (default) o `4`; el valor `3` se normaliza a `4×`.

---

## UI shell

- Ventana inicial **1100 × 700**, redimensionable de **700 × 500** a
  **1920 × 1200** (`ResizeHint`).
- Header con wordmark NOCTYRA, navegador de presets (nombre, flechas, chip de
  categoría), LEDs de 8 voces, CPU, pill `AT · MPE` y switch de capa I/II/Split.
- Tarjetas VCO A/B (waveforms + TUNE/FINE/PWM), mixer, HPF/LPF con curva,
  Filter Env, VCA Env, Mod FX, Brilliance y Master con medidores L/R.
- Ribbon horizontal (−12…+12 st), tira de aftertouch por voz y teclado de
  audición de 2 octavas (C3–B4) con ruedas de pitch/mod.
- La UI escribe parámetros reales y lee medidores, LEDs y presiones del motor.
  El navegador de presets muestra el banco embebido con búsqueda, filtros y
  agrupación por categoría; el estado del host sigue guardando los parámetros.
- Todos los controles se dibujan en un canvas de diseño 1100×700 y se escalan
  al viewport; los tests headless cubren 1100×700 y 700×500.

Paleta: tokens synthwave de `design/README.md` §16.2 (cian, magenta, rosa,
violeta, ámbar) sobre fondo `#0B0714`.

---

## Tests

`cargo test --release` cubre:

- **Osciladores:** frecuencia correcta en 8 octavas, formas y límites, duty
  cycle del pulso, drift determinista, ruido acotado.
- **Filtros:** atenuación LP/HP, estabilidad con resonancia alta, entrada
  extrema sin NaN, smoother de un polo.
- **Envelopes:** tiempo de ataque, decay/sustain, release a cero, IL/AL y tiempos
  cero.
- **Voces:** 8 voces, robo determinista (primero liberadas, luego la más
  antigua), release, glide, aftertouch que cambia la salida, layer II con patch
  independiente.
- **MPE:** pitch bend por canal/nota, pressure por canal con fallback maestro,
  timbre/CC74 por canal, note IDs con notas superpuestas en el mismo canal,
  poly pressure por note ID y poly tuning por nota.
- **Oversampling:** ganancia DC unitaria, passband plana, stopband > 60 dB,
  latencia reportada (0/50/50), render audible y finito en 1×/2×/4×.
- **Aliasing:** medición espectral con ventana Hann; 4× debe reducir la energía
  fuera de armónicos respecto de 1×.
- **Estabilidad:** parámetros extremos (resonancia, drive, ribbon, ruido, ring)
  sin NaN/Inf ni runaway; silencio flush a cero sin denormales.
- **CPU:** 8 voces a 48 kHz para 1×/2×/4× con umbral de tiempo real.
- **Regresión de audio:** peak, RMS y zero-crossings del parche por defecto
  dentro de rangos esperados.
- **Render:** parche por defecto audible, acorde de 8 voces sin clipping, estado
  compartido con la UI, comandos del teclado de audición.
- **Parámetros:** IDs estables y mapeo de snapshot, incluida la capa II.
- **UI:** render headless a tamaño de diseño y mínimo, hit-test del teclado y
  mapeo de valores lineales/logarítmicos.

---

## Limitaciones v0.2

1. **La capa II no se dibuja en la UI shell.** Sus parámetros `l2_*` son reales,
   automatizables y se guardan con el estado del host, pero el panel de la v0.2
   solo edita la capa I. El DSP dual/split ya es independiente.
2. **8 voces físicas compartidas.** Dual usa dos voces por nota (4 notas de
   polifonía) y Split una; no hay 8 voces independientes por capa.
3. **Cambiar el oversampling en caliente reinicia el decimador** y puede
   producir un click; la latencia del host se actualiza automáticamente.
4. **Presets de solo lectura.** El banco de 28 presets originales vive en
   `presets/presets.json` y se embebe en el binario; la v0.2 no guarda presets
   de usuario desde la UI. Usá el guardado del host para conservar variantes.
5. **Sin sustain pedal ni MIDI learn.**
6. **El robo de voz puede producir un click** porque la nueva nota reinicia la
   fase y los filtros de la voz robada. La asignación en sí es determinista.
7. **UI shell, no UI final.** El agente de UI sigue puliendo skyline, teclado
   degradado y animaciones.
8. **Medición de CPU de referencia.** Las cifras de la tabla son de una máquina
   de desarrollo; el test solo garantiza que cada factor es realtime.
9. **Solo VST3 Linux** en este milestone. El bundle se empaqueta con el mismo
   flujo que Klyntone Orchestra (PKGBUILD, `install-user.sh` y AppDir/AppImage).
10. **Estados v0.1 y capa II.** Un estado guardado con v0.1 no contiene los
    parámetros `l2_*`; al cargarlo, la capa II arranca con los defaults del
    patch, no con una copia de la capa I. No hay migración automática de estado
    todavía.

---

## Estado del milestone

| Requisito | Estado |
| --- | --- |
| 8 voces + stealing determinista | ✅ |
| VCO A/B (saw/square/pulse/triangle, PWM, tune/fine, PolyBLEP, drift) | ✅ |
| Sub, ruido, ring, mixer | ✅ |
| HPF/LPF 12 dB TPT + resonancia + saturación | ✅ |
| Filter Env ADSR + IL/AL; VCA ADSR + velocity | ✅ |
| Poly aftertouch, pitch bend, mod wheel, portamento | ✅ |
| MPE completo (canal, note-id, bend/pressure/timbre/tuning por nota) | ✅ |
| Oversampling real 1×/2×/4× + decimador Kaiser + latencia | ✅ |
| Sin allocs en audio, NaN/denormales, buffers en prepare | ✅ |
| Parámetros estables + persistencia | ✅ |
| Medidores L/R + actividad/presión por voz | ✅ |
| Chorus, tremolo, brilliance | ✅ básico |
| Dual/split con patches independientes | ✅ DSP (UI de capa II pendiente) |
| UI shell 1100×700 resizable | ✅ |
| Tests + bundle + probe | ✅ |
| Presets | ✅ 28 originales × 92 IDs + navegador |

## Licencia

GPL-3.0-or-later. Ver el [`LICENSE`](../../LICENSE) de la raíz y
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md) para las dependencias
(nice-plug ISC, egui MIT/Apache-2.0, fuentes OFL, sin samples).
