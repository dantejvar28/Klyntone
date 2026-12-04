# Klyntone NOCTYRA — v0.5.0

Sintetizador polifónico de 8 voces inspirado en el carácter del Yamaha CS-80.
DSP propio en Rust, sin samples y sin dependencias de audio externas. Este
milestone implementa el núcleo DSP de la fase 1 del plan, oversampling real
2×/4×, MPE completo, capas dual/split independientes, arpegiador global
sample-accurate, un reverb estéreo de carácter Lexicon/AMS de los 80, un banco
de 50 presets originales con navegador (incluye el pack cinematográfico de 10)
y una UI shell sobre el mockup synthwave aprobado.

La v0.5.0 suma el pack cinematográfico —con **Atomic Brass** como preset
estrella— y el motor que lo sostiene: unison por nota de hasta 5 copias, LPF
conmutable 12/24 dB, LFOs de pitch/filtro con formas sine/tri/random, variación
orgánica por nota (fase, ataque, drift, brillo por velocity), y una cadena de
saturación, distorsión, EQ de 3 bandas y ancho estéreo entre la voz y el
chorus/reverb. Sigue siendo un instrumento original: no copia samples, melodías
ni presets de *Oppenheimer* ni de terceros.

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
- El arpegiador global se habilita con `arp_on` y sigue el tempo del host. Sus
  pasos son sample-accurate y conservan canal, note ID, bend y aftertouch MPE.
- El estado se guarda con el proyecto del host: todos los parámetros tienen IDs
  estables.
- El header abre el **navegador de presets**: 50 presets originales agrupados en
  Pad, Brass, Strings, Keys, Lead, Arp y FX, con búsqueda y filtro por categoría.
  Las flechas recorren el banco y el preset activo se aplica a los parámetros.
  El pack cinematográfico ocupa los presets 41–50 e incluye **Atomic Brass**.
- El banco es de solo lectura en v0.5.0; para conservar una variante, guardá el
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
version     : 0.5.0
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
├── presets.rs          Banco embebido de 50 presets (presets/presets.json)
├── theme.rs            Adaptador de tema/fuentes (crate plugin-common)
├── editor.rs           UI shell 1100×700 escalable + teclado de audición
├── bin/standalone.rs   QA visual/audio sin DAW
└── dsp/
    ├── arp.rs          Arpegiador global sample-accurate (modos, octavas, gate, swing, latch)
    ├── oscillator.rs   VCO PolyBLEP, drift, ruido, sub
    ├── lfo.rs          LFOs por voz (sine/tri/random con sample-and-hold suavizado)
    ├── filter.rs       SVF TPT 12 dB y cascada 24 dB + saturación + OnePole
    ├── chain.rs        Saturación, distorsión, EQ 3 bandas y width estéreo
    ├── envelope.rs     ADSR con IL/AL para el filtro
    ├── oversample.rs   Decimador FIR Kaiser 2×/4× sin allocs en audio
    ├── voice.rs        Voz completa (unison, 2 VCO, sub, ruido, ring, HPF/LPF, VCA, MPE)
    ├── engine.rs       Asignación de 8 voces, MPE, capas, oversampling, FX, SharedState
    ├── reverb.rs       Reverb estéreo 80s: FDN de 8 líneas, Plate/Hall/Gated
    └── modfx.rs        Chorus estéreo, tremolo y brilliance
```

### Flujo de señal por voz

```text
Unison 1..5 copias (detune/phase/pan) ─► suma estéreo
        │
VCO A ─┐
VCO B ─┼─► Mixer (A, B, SUB, NOISE, RING A×B) ─► HPF 12 dB ─► saturación
SUB   ─┤
NOISE ─┤
RING  ─┘
        └─► LPF 12/24 dB ◄─ Filter Env (IL/AL + ADSR) + AT + Key Track + LFO
                         └─► VCA ◄─ Amp ADSR × Velocity × AT
                         └─► suma de voces ─► saturación ─► distorsión
                                           ─► EQ 3 bandas ─► width
                                           ─► chorus ─► tremolo ─► reverb ─► master
```

- **VCO A/B:** sierra, cuadrada, pulso con PWM y triángulo; tune/fine, nivel y
  on/off. Sierras, cuadradas y pulsos usan PolyBLEP. Drift determinista por voz
  y por copia de unison (random walk lento, escalado por `pitch_drift`).
- **Sub:** una o dos octavas abajo, con nivel.
- **Ruido:** blanco o rosa (aproximación de un polo), con nivel.
- **Ring:** producto VCO A × VCO B, con nivel.
- **HPF y LPF:** HPF SVF TPT 12 dB y LPF conmutable 12/24 dB (dos etapas TPT
  en cascada). Ambos son estables para cualquier cutoff/resonancia; cutoff y
  resonancia se suavizan con one-poles para evitar zipper. El LPF aplica
  saturación `tanh` suave antes de los integradores.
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

### Unison (Atomic Brass)

- `unison_voices` 1–5. Cada nota suma copias del stack VCO A/B + sub con
  detune simétrico (`unison_detune`, 0–50 cents), fase inicial independiente
  (`unison_phase`) y pan constante-potencia (`unison_spread`).
- Las copias se suman **antes** del filtro: la nota usa un par de filtros L/R,
  no un filtro por copia. Esto mantiene el coste de 8 notas predecible.
- El reparto de voces no cambia: siguen siendo 8 notas físicas y el stealing
  sigue prefiriendo voces liberadas y luego la más antigua. `unison_voices=1`
  conserva el comportamiento mono anterior (pan dual-mono exacto).

### Modulación y variación orgánica

- LFOs independientes por voz con fase propia para pitch y filtro
  (`lfo_pitch_rate/depth`, `lfo_filter_rate/depth`) y una modulación lenta
  compartida por ambos (`slow_mod_rate/depth`). Formas `sine`, `tri` y `random`
  (`lfo_shape`); el random es un sample-and-hold suavizado, sin zipper.
- `random_pitch` y `random_filter` agregan un offset determinista por nota
  (±20 cents y ±1.5 octavas a fondo). `pitch_drift` escala el drift por copia.
- `note_phase_random` reparte las fases iniciales; `attack_variation` varía el
  ataque del VCA y del filtro por nota; `velocity_brightness` abre el cutoff con
  la velocity.
- Todos los offsets son deterministas por voz/nota: la misma secuencia produce
  el mismo resultado, lo que mantiene los tests y el render reproducibles.

### Cadena de tono

- Después de sumar las voces y antes del chorus/reverb: `sat_amount` (tanh
  suave), `dist_amount` (tanh + hard clip configurable), EQ de 3 bandas
  (`eq_low_db`, `eq_mid_db`, `eq_high_db`, −12…+12 dB) y `stereo_width`
  (0…2, mid/side).
- Los coeficientes del EQ se recalculan solo cuando cambia una ganancia; el
  proceso es allocation-free y limpia NaN/denormales. `sat_amount=0`,
  `dist_amount=0`, EQ a 0 y `stereo_width=1` son bypass exacto.

### Reverb 80s

- Red de 8 líneas de delay con matriz Hadamard ortonormal, retardos primos y
  modulación lenta de dos LFO. Cuatro all-passes de entrada aportan la densidad
  de placa; el damping es un pasa-bajo más un pasa-alto que oscurece y adelgaza
  la cola a la vez.
- **Plate** (default): decay medio, densidad alta y cola brillante.
- **Hall**: retardos y decay más largos, construcción más difusa y oscura.
- **Gated**: hold y release cortos disparados por la entrada, con la cola
  truncada al estilo AMS/Lexicon.
- Pre-delay 0–200 ms, tamaño, decay 0.2–20 s, damping, width estéreo y mezcla
  dry/wet. Todos los buffers se reservan en `prepare()`; `process()` no asigna,
  limpia NaN/Inf y denormales y limita la salida.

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

### Arpegiador

- Global y previo al routing de capas: las notas mantenidas (note-on/off,
  velocity, canal y note ID) alimentan una tabla fija de hasta 32 teclas.
- Reloj derivado del tempo del host (`ProcessContext::transport()`), con
  fallback de 120 BPM. Los pasos se generan uno por muestra de salida, así que
  no dependen de la granularidad de los eventos MIDI.
- Modos Up, Down, UpDown, DownUp, Random y AsPlayed; 1–4 octavas; gate
  0.05–1.0; swing 0–0.75; latch con reemplazo de acorde al presionar de nuevo.
- Cada paso conserva velocity, canal, note ID y la expresión MPE por canal
  (bend, pressure, timbre) de la nota original.
- Cambiar modo/rate/octavas, soltar la última tecla, desactivar el arp o recibir
  all-sound-off libera el paso en curso: no quedan notas colgadas.
- Sin allocaciones: tabla de notas y patrón viven en arrays fijos.

### Tiempo real

- Sin allocaciones en `process()`: eventos en un array fijo, snapshot de
  parámetros es `Copy`, chorus y los dos decimadores (L/R) se reservan en
  `prepare()`.
- MIDI sample-accurate: el bloque se renderiza en segmentos entre eventos.
- NaN/Inf y denormales se limpian en filtros, voz, cadena, decimadores y mezcla
  final.
- `SharedState` publica voces, presiones, picos L/R y CPU con atómicos; el
  teclado de audición entra por un ring SPSC sin locks.
- **Latencia de oversampling:** 1× = 0 samples; 2× y 4× = **50 samples** a
  cualquier sample rate (grupo del FIR, ~1.04 ms a 48 kHz). El host recibe la
  latencia en `activate()` y se actualiza si el usuario cambia el factor.
- Cambiar 1×/2×/4× en caliente reinicia los decimadores y puede producir un
  click; el parámetro es ideal para ajustar antes de tocar o para render
  offline.

### Rendimiento medido

Perfilado con 8 voces simultáneas (acorde de 8 notas), parche sostenido,
`cargo test --release`, 48 kHz, una sesión de 1 segundo de audio por factor en
un núcleo moderno de referencia (corrida 2026-12-04, v0.5.0):

| Factor | CPU de un núcleo | Alias residual (saw 8.37 kHz) |
| --- | --- | --- |
| 1× | 21.5 % | 0.00381 |
| 2× | 44.7 % | — |
| 4× | 89.8 % | 0.00010 |
| 2× + Atomic Brass (8 notas × 5 unison, LPF 24 dB) | 84.3 % | — |

El alias residual es la energía espectral fuera de los armónicos de la nota,
medida con ventana Hann; 4× la reduce ~37× respecto de 1×. Son cifras de
referencia de una máquina de desarrollo, no un límite contractual; el test
`cpu_profile_eight_voices_at_48k` y
`cpu_profile_atomic_brass_unison_five_at_2x` fallan si el motor deja de ser
realtime (< 100 % de un núcleo). El unison multiplica el coste de osciladores
por copia, pero no el de filtros ni el de asignación de voces.

### Parámetros

Todos los parámetros tienen IDs estables y se guardan/restauran con el estado
del host. El mapa actual tiene **132 IDs**; los principales:

| Grupo | IDs |
| --- | --- |
| Global | `master_gain`, `pitch_range`, `portamento`, `ribbon`, `velocity_sens`, `oversample` |
| Capas | `layer_mode`, `layer_balance`, `layer1_transpose`, `layer2_transpose`, `split_point` |
| Aftertouch | `at_cutoff`, `at_vca`, `at_vibrato` |
| VCO A/B | `vco_a_wave/on/tune/fine/pw/level`, `vco_b_*` |
| Mixer | `sub_level`, `sub_octave`, `noise_level`, `noise_pink`, `ring_level` |
| Filtros | `hpf_cutoff`, `hpf_res`, `lpf_cutoff`, `lpf_res`, `lpf_slope`, `filter_drive`, `filter_env_amt`, `filter_kbd` |
| Filter Env | `fenv_il`, `fenv_al`, `fenv_a`, `fenv_d`, `fenv_s`, `fenv_r` |
| VCA Env | `aenv_a`, `aenv_d`, `aenv_s`, `aenv_r` |
| Capa II | `l2_*` (mismo conjunto completo que la capa I: VCOs, mixer, filtros, envelopes, AT y velocity) |
| Unison | `unison_voices`, `unison_detune`, `unison_spread`, `unison_phase` |
| Modulación | `lfo_pitch_rate/depth`, `lfo_filter_rate/depth`, `lfo_shape`, `random_pitch`, `random_filter`, `slow_mod_rate/depth` |
| Orgánico | `note_phase_random`, `attack_variation`, `pitch_drift`, `velocity_brightness` |
| Cadena | `sat_amount`, `dist_amount`, `eq_low_db`, `eq_mid_db`, `eq_high_db`, `stereo_width` |
| FX | `chorus_rate/depth/mix`, `tremolo_rate/depth`, `brilliance` |
| Reverb | `reverb_on`, `reverb_mode`, `reverb_mix`, `reverb_size`, `reverb_decay`, `reverb_damp`, `reverb_predelay`, `reverb_width`, `reverb_mod` |
| Arp | `arp_on`, `arp_mode`, `arp_rate`, `arp_octaves`, `arp_gate`, `arp_latch`, `arp_swing` |

Los waveforms usan enteros estables: `0 = saw`, `1 = square`, `2 = pulse`,
`3 = triangle`. `layer_mode`: `0 = single`, `1 = dual`, `2 = split`.
`oversample`: `1`, `2` (default) o `4`; el valor `3` se normaliza a `4×`.
`reverb_mode`: `0 = Plate` (default), `1 = Hall`, `2 = Gated`; el reverb arranca
encendido con mezcla 0.25, tamaño 0.55, decay 2.5 s, damping 0.45, pre-delay
20 ms, width 0.9 y modulación 0.35.

`lpf_slope`: `12` (default) o `24`; los valores intermedios se interpretan como
12 dB por debajo de 18 y 24 dB desde 18. `lfo_shape`: `0 = sine`, `1 = tri`,
`2 = random`. `unison_voices`: `1..5`. `stereo_width`: `0..2` (`0` mono, `1`
sin cambio, `2` lado ampliado). `eq_*_db`: `−12..+12 dB`; `sat_amount` y
`dist_amount`: `0..1`.

El banco v0.5.0 tiene 50 presets de 132 IDs. Los 40 heredados conservan sus 108
valores originales y dejan los 24 IDs nuevos en defaults neutros (unison 1, LPF
12 dB, cadena en bypass); los 10 cinematográficos (41–50) usan el set completo.
**Atomic Brass** (41) combina 5 voces de unison, LPF 24 dB, saturación y
distorsión suave con un Hall amplio.

Arpegiador: `arp_mode` `0 = Up`, `1 = Down`, `2 = UpDown`, `3 = DownUp`,
`4 = Random`, `5 = AsPlayed`; `arp_rate` `0 = 1/4`, `1 = 1/8` (default),
`2 = 1/8T`, `3 = 1/16`, `4 = 1/16T`, `5 = 1/32`; `arp_octaves` `1..4`;
`arp_gate` `0.05..1.0`; `arp_swing` `0.0..0.75`. Con `arp_on = false` el motor
se comporta exactamente como antes.

---

## UI shell

- Ventana inicial **1100 × 700**, redimensionable de **700 × 500** a
  **1920 × 1200** (`ResizeHint`).
- Header con wordmark NOCTYRA, navegador de presets (nombre, flechas, chip de
  categoría), LEDs de 8 voces, CPU, pill `AT · MPE`, switch de capa I/II/Split y
  chips de estado `ARP` y `REVERB 80s`.
- El switch de capa edita el patch completo de la capa seleccionada (VCOs, mixer,
  filtros y envelopes); ribbon, master, FX y medidores son globales.
- Los chips `ARP` y `REVERB 80s` abren popovers con todos sus controles: el arp
  (power, latch, modo, rate, octavas, gate, swing) y el reverb (power, modo,
  mix, size, decay, damping, pre-delay, width, modulación).
- El LPF tiene un selector `12 dB` / `24 dB` en la tarjeta de filtro.
- La tarjeta Mod FX añade los chips `UNI`, `MOD` y `DRIVE/EQ`: unison (voices,
  detune, spread, phase), modulación/orgánico (LFO shape, pitch/filter LFO,
  random, slow mod, note phase, attack variation, pitch drift, velocity
  brightness) y cadena (saturación, distorsión, EQ low/mid/high, width).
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
  extrema sin NaN, smoother de un polo, pendiente 12 vs 24 dB y snap del
  parámetro `lpf_slope`.
- **Unison:** conteo, reparto simétrico de detune, pan por spread, decorrelación
  estéreo por detune, y 8 notas físicas aunque cada nota use 5 copias.
- **Modulación:** LFO sine/tri/random acotado y sin zipper, efecto audible de
  pitch/filter LFO, offsets random por nota y drift/attack acotados.
- **Cadena:** armónicos de saturación y distorsión, EQ low/mid/high, width
  mid/side, bypass exacto y estabilidad.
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
- **Estabilidad:** parámetros extremos (resonancia, drive, ribbon, ruido, ring,
  unison 5, 24 dB, saturación, distorsión, EQ y width) sin NaN/Inf ni runaway;
  silencio flush a cero sin denormales.
- **Reverb:** respuesta al impulso con pre-delay y decay, gated más corto que
  hall, estabilidad con decay máximo en los tres modos, mix 0 bit-exacto seco,
  width 0 mono, bypass seco y regeneración segura a 44.1/48/96/192 kHz.
- **CPU:** 8 voces a 48 kHz para 1×/2×/4× y 8 notas × 5 unison a 2× con LPF
  24 dB y cadena activa, con umbral de tiempo real.
- **Regresión de audio:** peak, RMS y zero-crossings del parche por defecto
  dentro de rangos esperados.
- **Render:** parche por defecto audible, acorde de 8 voces sin clipping, estado
  compartido con la UI, comandos del teclado de audición.
- **Arpegiador:** conteo de pasos a 120 BPM, inmediato al primer note-on,
  modos/octavas, gate, swing, latch, tempo y fallback, note-off sin notas
  colgadas, cambios de modo/rate, desactivación, all-sound-off y preservación
  de canal/note ID/bend/pressure MPE en pasos transposados.
- **Presets:** 50 presets con 132 valores nativos cada uno, todos mapeados a
  `NoctyraParams`; cada preset renderiza 2 s de audio finito sin clipping y los
  presets dual/split audicionan la capa II. El pack cinematográfico 41–50 usa
  unison, LPF 24 dB, LFOs, orgánico y cadena; **Atomic Brass** se valida en el
  banco.
- **Parámetros:** IDs estables y mapeo de snapshot, incluida la capa II, el arp
  y todos los controles Atomic Brass.
- **UI:** render headless a tamaño de diseño y mínimo, hit-test del teclado y
  mapeo de valores lineales/logarítmicos.

---

## Limitaciones v0.5.0

1. **Presets de solo lectura.** El banco de 50 presets originales vive en
   `presets/presets.json` y se embebe en el binario; la v0.5.0 no guarda presets
   de usuario desde la UI. Usá el guardado del host para conservar variantes.
2. **8 voces físicas compartidas.** Dual usa dos voces por nota (4 notas de
   polifonía) y Split una; no hay 8 voces independientes por capa. El unison es
   interno a cada nota, así que `unison_voices=5` no consume voces adicionales.
3. **Cambiar el oversampling en caliente reinicia los decimadores** y puede
   producir un click; la latencia del host se actualiza automáticamente.
4. **El robo de voz puede producir un click** porque la nueva nota reinicia la
   fase y los filtros de la voz robada. La asignación en sí es determinista.
5. **Sin sustain pedal ni MIDI learn.**
6. **Estados de versiones anteriores.** Un estado guardado antes de v0.2 no
   contiene los parámetros `l2_*`, uno anterior a v0.4 no contiene `arp_*` ni
   `reverb_*`, y uno anterior a v0.5 no contiene los 24 IDs de unison, LFO,
   orgánico y cadena; al cargarlo, esos parámetros quedan en sus defaults. No hay
   migración automática de estado.
7. **QA de audio pendiente.** El test offline renderiza 2 s por preset; falta la
   escucha manual de los 50 presets en Klyntone, Reaper y Ardour y el estrés de
   30 s por preset. **Atomic Brass** está en el banco y se valida por tests.
8. **UI shell, no UI final.** Los controles nuevos están en los popovers `UNI`,
   `MOD` y `DRIVE/EQ`, pero el agente de UI sigue puliendo skyline, teclado
   degradado y animaciones.
9. **Medición de CPU de referencia.** Las cifras son de una máquina de
   desarrollo; el test solo garantiza que cada factor es realtime. El peor caso
   medido (8 notas × 5 unison a 2×) llega a **84.3 %** de un núcleo, y 4× a
   **89.8 %**, cerca del límite de una sesión en tiempo real.
10. **Solo VST3 Linux** en este milestone. El bundle se empaqueta con el mismo
    flujo que Klyntone Orchestra (PKGBUILD, `install-user.sh` y AppDir/AppImage).

---

## Estado del milestone

| Requisito | Estado |
| --- | --- |
| 8 voces + stealing determinista | ✅ |
| VCO A/B (saw/square/pulse/triangle, PWM, tune/fine, PolyBLEP, drift) | ✅ |
| Sub, ruido, ring, mixer | ✅ |
| HPF 12 dB + LPF 12/24 dB TPT + resonancia + saturación + smoothing | ✅ |
| Unison 1–5 por nota (detune/fase/pan; un par de filtros L/R por nota, no por copia) | ✅ |
| Filter Env ADSR + IL/AL; VCA ADSR + velocity | ✅ |
| LFOs pitch/filtro + random + slow mod + variación orgánica | ✅ |
| Cadena saturación, distorsión, EQ 3 bandas y width | ✅ |
| Poly aftertouch, pitch bend, mod wheel, portamento | ✅ |
| MPE completo (canal, note-id, bend/pressure/timbre/tuning por nota) | ✅ |
| Oversampling real 1×/2×/4× + decimador Kaiser + latencia | ✅ |
| Sin allocs en audio, NaN/denormales, buffers en prepare | ✅ |
| Parámetros estables + persistencia | ✅ |
| Medidores L/R + actividad/presión por voz | ✅ |
| Chorus, tremolo, brilliance | ✅ básico |
| Reverb 80s Plate/Hall/Gated (FDN 8 líneas, predelay, damping, width, mod) | ✅ DSP + UI (chip/popover) |
| Dual/split con patches independientes | ✅ DSP + UI (switch de capa) |
| Arpegiador global sample-accurate (modos, octavas, gate, swing, latch, MPE) | ✅ DSP + UI (chip/popover) |
| UI shell 1100×700 resizable | ✅ |
| Tests + bundle + probe | ✅ |
| Presets | ✅ 50 originales × 132 IDs + navegador (pack cinematográfico 41–50) |
| Pack cinematográfico | ✅ 10 presets; **Atomic Brass** como preset estrella |

## Licencia

GPL-3.0-or-later. Ver el [`LICENSE`](../../LICENSE) de la raíz y
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md) para las dependencias
(nice-plug ISC, egui MIT/Apache-2.0, fuentes OFL, sin samples).
