# Presets — Klyntone NOCTYRA

Banco de **50 presets originales** para Klyntone NOCTYRA v0.5.0:

- **40 presets heredados** de la etapa 0.4.0, actualizados al esquema v4. Sus
  108 valores originales quedan **exactamente iguales**; los 24 IDs nuevos se
  cargan con valores neutros para conservar el sonido.
- **10 presets cinematográficos nuevos**, con **Atomic Brass** como preset
  estrella y nueve variaciones originales de brass, pad y FX.

No contiene audio, samples, melodías ni presets de terceros.

- Esquema: `klyntone.noctyra.presets` **v4**
- Formato de valores: unidades nativas del motor (`value_format: "native"`)
- Parámetros: los **132 IDs estables** de `src/lib.rs`, completos en cada preset
- Categorías: `Pad`, `Brass`, `Strings`, `Keys`, `Lead`, `Arp`, `FX`
- Capas: 46 single, 3 dual y 1 split
- Arpegiador: 6 presets; reverb activa en 20
- Unison: 10 presets con 2–5 voces; los 40 heredados usan 1 voz
- LPF 24 dB: 9 presets; el resto usa 12 dB
- Saturación: 10 presets; distorsión: 6; EQ activo: 10; width > 1.25: 8

| Categoría | Heredados | Cinematográficos | Total |
| --- | ---: | ---: | ---: |
| Pad | 9 | 4 | 13 |
| Brass | 6 | 4 | 10 |
| Strings | 6 | 0 | 6 |
| Keys | 5 | 0 | 5 |
| Lead | 4 | 0 | 4 |
| Arp | 6 | 0 | 6 |
| FX | 4 | 2 | 6 |
| **Total** | **40** | **10** | **50** |

---

## 1. Schema

```text
presets.json
├── schema        "klyntone.noctyra.presets"
├── version       4
├── engine        "Klyntone NOCTYRA 0.5.0 (132 stable parameters)"
├── value_format  "native"
├── units         documentación de unidades y enums
├── categories    orden canónico de categorías
└── presets[]     lista de presets
    ├── name          nombre original y único
    ├── category      Pad | Brass | Strings | Keys | Lead | Arp | FX
    ├── description   intención sonora y sugerencia de interpretación
    ├── tags[]        2–8 etiquetas en minúsculas
    └── values{}      los 132 IDs estables → valor
```

**Cambio v3 → v4:** la v4 del esquema (motor 0.5.0) añade 24 IDs nuevos:
unison (4), pendiente del LPF (1), LFO y modulación (9), variación orgánica
(4), cadena de tono (6). El banco pasa de 40 a 50 presets. Un banco v3 de
108 IDs no valida contra este esquema.

Fragmento ilustrativo (un preset real lleva **los 132 IDs**, sin omitir
ninguno):

```json
{
  "name": "Atomic Brass",
  "category": "Brass",
  "description": "Latón cinematográfico de gran formato...",
  "tags": ["brass", "cinematic", "unison-5", "slow-bloom", "hall"],
  "values": {
    "master_gain": -11.0,
    "layer_mode": 0,
    "unison_voices": 5,
    "unison_detune": 15.0,
    "unison_spread": 0.95,
    "unison_phase": 1.0,
    "lpf_slope": 24,
    "lpf_cutoff": 3000.0,
    "filter_env_amt": 0.55,
    "fenv_a": 1200.0,
    "aenv_a": 1100.0,
    "aenv_r": 4500.0,
    "vco_a_wave": 0,
    "vco_b_wave": 3,
    "sat_amount": 0.36,
    "dist_amount": 0.12,
    "eq_low_db": 2.5,
    "eq_mid_db": -1.0,
    "eq_high_db": 1.5,
    "stereo_width": 1.4,
    "chorus_mix": 0.3,
    "reverb_on": true,
    "reverb_mode": 1,
    "reverb_mix": 0.42,
    "l2_vco_a_on": false,
    "l2_sub_level": 0.0
  }
}
```

### Unidades

| Grupo | Unidad / rango | Notas |
| --- | --- | --- |
| `master_gain` | dB, −60…+12 | Ganancia final; los presets dejan headroom para acordes de 8 voces. |
| `pitch_range` | semitonos, 0…24 | Rango de pitch bend. |
| `portamento` | ms, 0…2000 | 0 = sin glide. |
| `ribbon` | semitonos, −12…+12 | Estado del ribbon; los presets lo dejan en 0 (es performance). |
| `layer_mode` | entero 0/1/2 | 0 single, 1 dual, 2 split. |
| `layer_balance` | 0…1 | Balance capa I/II en dual; en split no se usa. |
| `layer1_transpose` | semitonos, −24…+24 | Transposición de la capa I. |
| `layer2_transpose` | semitonos, −24…+24 | Transposición de la capa II. |
| `split_point` | nota MIDI, 0…127 | Punto de split. |
| `arp_on` | booleano | Arpegiador activo; los presets sin arp lo dejan en false. |
| `arp_mode` | enum 0…5 | 0 Up, 1 Down, 2 UpDown, 3 DownUp, 4 Random, 5 AsPlayed. |
| `arp_rate` | enum 0…5 | 0 1/4, 1 1/8, 2 1/8T, 3 1/16, 4 1/16T, 5 1/32. |
| `arp_octaves` | entero 1…4 | Octavas del patrón; el banco usa 1–3. |
| `arp_gate` | 0.05…1 | Longitud de nota como fracción del paso. |
| `arp_latch` | booleano | Mantiene el acorde tras soltar; solo en presets con arp. |
| `arp_swing` | 0…0.75 | Retraso del segundo paso. |
| `unison_voices` | entero 1…5 | Copias de oscilador por nota. 1 = sin unison. |
| `unison_detune` | cents, 0…50 | Separación entre copias; 0 con 1 voz. |
| `unison_spread` | 0…1 | Anchura estéreo del unison. |
| `unison_phase` | 0…1 | Dispersión de fase entre copias; 1 = máxima. |
| `lpf_slope` | entero 12/24 | 12 dB/oct (comportamiento 0.4.0) o 24 dB/oct. |
| `lfo_pitch_rate` | Hz, 0.01…20 | Velocidad del LFO de pitch. |
| `lfo_pitch_depth` | 0…1 | Hasta ±2 semitonos. |
| `lfo_filter_rate` | Hz, 0.01…20 | Velocidad del LFO de filtro. |
| `lfo_filter_depth` | 0…1 | Hasta ±4 octavas. |
| `lfo_shape` | enum 0/1/2 | 0 Sine, 1 Triangle, 2 Random. |
| `random_pitch` | 0…1 | Desafinación aleatoria por nota, hasta ±20 cents. |
| `random_filter` | 0…1 | Desvío aleatorio de cutoff por nota, hasta ±1.5 octavas. |
| `slow_mod_rate` | Hz, 0.01…2 | Modulación lenta compartida de pitch/filtro. |
| `slow_mod_depth` | 0…1 | ±0.35 st en pitch y ±1.5 octavas en filtro. |
| `note_phase_random` | 0…1 | Fase inicial aleatoria por nota. |
| `attack_variation` | 0…1 | Variación por nota de los tiempos de envelope. |
| `pitch_drift` | 0…1 | Deriva analógica lenta; 0.2 = ±4 cents (valor 0.4.0). |
| `velocity_brightness` | 0…1 | Velocidad → cutoff. |
| `sat_amount` | 0…1 | Saturación suave post-filtro; 0 = bypass exacto. |
| `dist_amount` | 0…1 | Distorsión post-filtro; 0 = bypass exacto. |
| `eq_low_db` | dB, −12…+12 | Low shelf a 180 Hz. |
| `eq_mid_db` | dB, −12…+12 | Campana a 1.2 kHz, Q 0.9. |
| `eq_high_db` | dB, −12…+12 | High shelf a 5.5 kHz. |
| `stereo_width` | 0…2 | 0 mono, 1 normal, 2 lado ampliado. |
| `reverb_on` | booleano | Reverb activa; si es false, `reverb_mix` debe ser 0. |
| `reverb_mode` | enum 0/1/2 | 0 Plate, 1 Hall, 2 Gated. |
| `reverb_mix` | 0…1 | Mezcla dry/wet. |
| `reverb_size` | 0…1 | Tamaño de sala/plate. |
| `reverb_decay` | segundos, 0.2…20 | RT60 en Plate/Hall; hold en Gated. |
| `reverb_damp` | 0…1 | Damping de agudos; 0 = brillante. |
| `reverb_predelay` | ms, 0…200 | Pre-delay estéreo. |
| `reverb_width` | 0…1 | Anchura estéreo. |
| `reverb_mod` | 0…1 | Modulación lenta de las líneas. |
| `at_cutoff`, `at_vca`, `at_vibrato` | 0…1 | Profundidad de aftertouch polifónico. |
| `velocity_sens` | 0…1 | Sensibilidad de amplitud a velocity. |
| `brilliance` | −1…+1 | Tilt de agudos; negativo oscurece. |
| `chorus_*`, `tremolo_*` | Hz y 0…1 | Rate, depth y mix. |
| `oversample` | entero 1/2/4 | 1×, 2× o 4×; los presets con distorsión usan 2× o 4×. |
| `vco_*_wave` | entero 0…3 | 0 saw, 1 square, 2 pulse, 3 triangle. |
| `vco_*_tune` | semitonos, −24…+24 | Transposición por oscilador. |
| `vco_*_fine` | cents, −100…+100 | Detune fino. |
| `vco_*_pw` | 0.05…0.95 | Ancho de pulso. |
| `vco_*_level`, `sub_level`, `noise_level`, `ring_level` | 0…1 | Niveles del mixer. |
| `sub_octave` | entero 1/2 | Una o dos octavas abajo. |
| `noise_pink` | booleano | Ruido rosa (true) o blanco (false). |
| `hpf_cutoff` | Hz, 20…2000 | Filtro paso alto. |
| `lpf_cutoff` | Hz, 40…18000 | Cutoff de referencia del envelope; con `fenv_al` = 1 es el pico (ver §4). |
| `*_res` | 0…1 | Resonancia; el motor la limita internamente a 0.98. |
| `filter_drive` | 0…1 | Saturación suave previa al LPF. |
| `filter_env_amt` | 0…1 | Profundidad del envelope de filtro (hasta 5 octavas). |
| `filter_kbd` | 0…1 | Key tracking del filtro. |
| `fenv_il`, `fenv_al`, `fenv_s` | 0…1 | Initial level, attack level y sustain del filtro. |
| `fenv_a/d/r`, `aenv_a/d/r` | ms | Ataque, decay y release de cada envelope. |
| `aenv_s` | 0…1 | Sustain de amplitud. |
| `l2_vco_*` | mismos rangos que `vco_*` | VCO A/B de la capa II, con `l2_vco_*_on`, tune, fine, PW y level. |
| `l2_sub_*`, `l2_noise_*`, `l2_ring_level` | 0…1 / enum | Mixer independiente de la capa II. |
| `l2_hpf_*`, `l2_lpf_*`, `l2_filter_*` | Hz / 0…1 | Filtros, drive, env amount y key track de la capa II. |
| `l2_fenv_*`, `l2_aenv_*` | 0…1 / ms | Envelopes de filtro y amplitud de la capa II. |
| `l2_at_*`, `l2_velocity_sens` | 0…1 | Aftertouch y velocity independientes de la capa II. |

### Los 24 IDs nuevos y los valores neutros de los 40 heredados

Los 40 presets anteriores a v0.5.0 conservan sus 108 valores originales. Para
que el sonido no cambie, los 24 IDs nuevos toman estos valores:

| ID nuevo | Valor neutro heredado | Por qué no altera el sonido |
| --- | ---: | --- |
| `unison_voices` | 1 | Una sola copia de oscilador, como en 0.4.0. |
| `unison_detune` | 0.0 | Sin dispersión al haber una voz. |
| `unison_spread` | 0.0 | Sin paneo adicional. |
| `unison_phase` | 0.0 | Sin fase extra entre copias. |
| `lpf_slope` | 12 | El filtro de 0.4.0 era de 12 dB/oct. |
| `lfo_pitch_rate` | 5.2 | Rate del LFO, irrelevante con depth 0. |
| `lfo_pitch_depth` | 0.0 | Sin vibrato LFO. |
| `lfo_filter_rate` | 0.6 | Rate del LFO, irrelevante con depth 0. |
| `lfo_filter_depth` | 0.0 | Sin barrido LFO. |
| `lfo_shape` | 0 | Sine, sin efecto con depths a 0. |
| `random_pitch` | 0.0 | Sin desafinación aleatoria. |
| `random_filter` | 0.0 | Sin desvío aleatorio de filtro. |
| `slow_mod_rate` | 0.12 | Rate lenta, irrelevante con depth 0. |
| `slow_mod_depth` | 0.0 | Sin modulación lenta. |
| `note_phase_random` | 1.0 | Conserva la dispersión de fase por nota de 0.4.0. |
| `attack_variation` | 0.0 | Sin variación de tiempos de envelope. |
| `pitch_drift` | 0.2 | Equivale a los ±4 cents de deriva de 0.4.0. |
| `velocity_brightness` | 0.0 | Sin velocidad → cutoff. |
| `sat_amount` | 0.0 | Bypass exacto de saturación. |
| `dist_amount` | 0.0 | Bypass exacto de distorsión. |
| `eq_low_db` | 0.0 | Low shelf en identidad. |
| `eq_mid_db` | 0.0 | Campana en identidad. |
| `eq_high_db` | 0.0 | High shelf en identidad. |
| `stereo_width` | 1.0 | Anchura estéreo original. |

Los 38 IDs `l2_*` siguen replicando el patch completo de la capa II. Los
presets single dejan la capa II en modo silencioso (osciladores off y mixer a
0), de modo que cambiar `layer_mode` no dispara una capa II no intencionada.
Los dual/split usan valores musicales reales.

Los valores son **planos/nativos**, no normalizados a 0…1, salvo los parámetros
que por diseño ya son porcentajes 0…1. Esto hace el JSON legible y verificable
contra los rangos de `src/lib.rs`.

---

## 2. Cómo se aplican

El banco está embebido en el plugin (`src/presets.rs`) y el navegador de presets
lo lee de `presets/presets.json`. Un loader externo debe:

1. Leer `presets.json` y comprobar `schema`/`version`.
2. Resolver cada clave de `values` contra el ID estable del parámetro
   (`#[id = "..."]` en `src/lib.rs`). Nunca mapear por posición ni por nombre de
   display.
3. Asignar el valor plano al `FloatParam` / `IntParam` / `BoolParam`
   correspondiente usando la API de parámetros del host (o
   `set_value`/automation según el wrapper), sin disparar notas.
4. Aplicar primero los parámetros de sonido y al final `master_gain`, para
   evitar picos transitorios durante la carga.
5. Rechazar IDs desconocidos, valores fuera de rango o presets incompletos. El
   validador de §5 hace exactamente esas comprobaciones.

Notas de aplicación:

- **Dual/split usan capas independientes.** `Chromatic Fog`, `Twin Blade` y
  `Ember Lead` son duales: dos voces por nota (4 notas de polifonía) y capa II
  con su propio patch. `Nocturne Split` es split en C4: una voz por nota, capa I
  por debajo y capa II por encima. En los otros 46 presets `layer_mode` es 0 y
  la capa II está apagada y silenciosa.
- **Arpegiador:** los 6 presets `Arp` activan `arp_on`; el resto lo deja en
  false. El arp sigue el tempo del host (120 BPM si no hay transporte), y el
  rate se elige entre 1/8, 1/8T, 1/16 y 1/16T en este banco. `arp_latch` solo
  está activo cuando `arp_on` es true.
- **Reverb:** 20 presets la activan. Los 10 cinematográficos usan Hall amplio;
  los 6 presets 80s cubren Plate, Hall y Gated; 4 arps añaden una cola sutil.
  Si `reverb_on` es false, la mezcla es 0.
- **Unison:** los 10 presets cinematográficos usan 2–5 voces. El motor mantiene
  8 notas de polifonía, pero cada nota consume varias copias de oscilador; el
  coste de CPU sube con `unison_voices`. Los 40 heredados quedan en 1 voz.
- **`oversample`** está activo en 0.5.0 (1×, 2× o 4×). Los presets con
  `dist_amount > 0` usan 2× o 4× para evitar aliasing; los pads limpios usan
  1× o 2×.
- **MPE:** no agrega IDs propios al preset; se apoya en `pitch_range`, el
  aftertouch por nota, velocity y el ribbon. El banco es compatible con MPE sin
  valores adicionales.
- **`ribbon`** queda en 0 en todos los presets; es un control de performance, no
  parte del timbre.
- **`master_gain`** es negativo en todo el banco (−6.5 a −12 dB) para dejar
  headroom a 8 voces, sub, ring, distorsión y reverb.

---

## 3. Índice de presets

### 3.1 Heredados (1–40)

| # | Nombre | Categoría | Carácter / tags |
| ---: | --- | --- | --- |
| 1 | Neon Delta | Pad | sierras detunadas, apertura lenta, coro amplio |
| 2 | Velvet Skyline | Pad | oscuro, triángulo, ataque muy lento |
| 3 | Rain Circuit | Pad | ruido rosa, textura de lluvia, aftertouch |
| 4 | Chromatic Fog | Pad | dual real: capa I pad, capa II triángulo a +12 |
| 5 | Midnight Aurora | Pad | brillante, octava superior, cola larga |
| 6 | Static Tides | Pad | pulso, ruido, tremolo lento, resonancia |
| 7 | Polar Hymn | Pad | cristalino, HPF alto, himno nocturno |
| 8 | Eighty Plate | Pad | plate 80s, mezcla amplia, coro |
| 9 | Cathedral Hall | Pad | hall profundo, predelay largo, cola extensa |
| 10 | Amber Brass | Brass | latón poly clásico, bloom, vibrato por presión |
| 11 | Bronze Herald | Brass | brillante, rápido, fanfarria |
| 12 | Twin Blade | Brass | dual real: capa I grave, capa II brillante a +12 |
| 13 | Copper Bloom | Brass | suave, swell, IL/AL marcados |
| 14 | Gated Horizon | Brass | gated 80s, hold corto, stab percusivo |
| 15 | Brass Chamber | Brass | plate de cámara, predelay medio, cola cálida |
| 16 | Silk Ensemble | Strings | cuerdas anchas, coro, poly AT |
| 17 | Glass Strings | Strings | brillantes, pulso, aire |
| 18 | Nocturne Split | Strings | split real en C4: graves oscuros / agudos de cristal |
| 19 | Chamber Haze | Strings | íntimas, poco detune, dinámicas |
| 20 | Silk Cathedral | Strings | hall enorme, coro y tremolo lento |
| 21 | Gated Ensemble | Strings | gated corto, cuerdas brillantes, chorus |
| 22 | Prism Keys | Keys | púa polifónica, cola corta |
| 23 | Ivory Circuit | Keys | e-piano, ring suave, campana |
| 24 | Glass Harp | Keys | arpa de cristal, púa muy corta |
| 25 | Analog Clav | Keys | clav de pulso, resonante, percusivo |
| 26 | Lumen Bells | Keys | campanas, ring, release largo |
| 27 | Ribbon Arc | Lead | portamento, ribbon, vibrato fuerte |
| 28 | Ember Lead | Lead | dual real: capa I gruesa, capa II brillante a +12 |
| 29 | Signal Flare | Lead | cuadrada, ring, corte brillante |
| 30 | Night Corridor | Lead | flauta suave, portamento largo |
| 31 | Circuit Ladder | Arp | Up 1/16, 2 octavas, gate corto, plate sutil |
| 32 | Cascade Pulse | Arp | Down 1/16T, 3 octavas, pulso, latch |
| 33 | Oscillating Glass | Arp | UpDown 1/8, 2 octavas, campanas, hall |
| 34 | Clockwork Reed | Arp | AsPlayed 1/8T, swing, caña, latch |
| 35 | Random Relay | Arp | Random 1/16, 2 octavas, ring metálico |
| 36 | Neon Staircase | Arp | Up 1/8, 3 octavas, sierra, latch, plate |
| 37 | Solar Wind | FX | ruido, barrido, cola cinematográfica |
| 38 | Broken Broadcast | FX | ring metálico, radio, tremolo rápido |
| 39 | Deep Signal | FX | dron, sub a 2 octavas, oscuro |
| 40 | Afterimage | FX | shimmer, coro/tremolo, cola suspendida |

### 3.2 Pack cinematográfico (41–50)

| # | Nombre | Categoría | Unison | LPF | Ataque / release | Espacio |
| ---: | --- | --- | ---: | ---: | --- | --- |
| 41 | **Atomic Brass** | Brass | 5 | 24 dB | 1.1 s / 4.5 s | Hall 7.5 s, chorus |
| 42 | Basalt Brass | Brass | 4 | 24 dB | 0.9 s / 5.2 s | Hall 8.5 s |
| 43 | Carbon Fanfare | Brass | 3 | 24 dB | 0.18 s / 2.4 s | Hall 3.5 s |
| 44 | Iron Crown | Brass | 5 | 24 dB | 0.85 s / 5.2 s | Hall 9.0 s |
| 45 | Aether Bloom | Pad | 4 | 24 dB | 2.2 s / 6.0 s | Hall 9.5 s, chorus |
| 46 | Obsidian Choir | Pad | 3 | 24 dB | 1.6 s / 7.0 s | Hall 8.0 s, coro |
| 47 | Meridian Dust | Pad | 4 | 24 dB | 3.0 s / 7.5 s | Hall 10 s, textura |
| 48 | Slow Orbit | Pad | 5 | 24 dB | 3.8 s / 8.0 s | Hall 11 s, LFO lento |
| 49 | Signal Ash | FX | 2 | 12 dB | 1.2 s / 6.5 s | Hall 9.0 s, distorsión |
| 50 | Terminal Glow | FX | 3 | 24 dB | 2.5 s / 8.0 s | Hall 12 s, dron |

**Atomic Brass** combina 5 voces con 15 cents de detune, spread 0.95 y fase
totalmente dispersa. La sierra y el triángulo pasan por un LPF de 24 dB con
cutoff de 3 kHz y envelope lento de 1.2 s; la saturación (0.36) y la distorsión
suave (0.12) añaden cuerpo, y el Hall de 7.5 s con chorus completa el espacio.
Es el preset de referencia para acordes amplios, swells y clímax orquestales.

Las descripciones completas y los valores están en `presets.json`. Los presets
**4, 12, 18 y 28** son los únicos con capas reales (tres duales y un split).
Los presets **31–36** activan el arpegiador. La reverb está activa en **8, 9,
14, 15, 20, 21**, en los arps **31, 33, 34, 36** y en los 10 cinematográficos
**41–50**.

---

## 4. Criterios de diseño sonoro

### 4.1 Herencia 0.4.0

- Los 108 valores originales de cada preset no cambian. El validador comprueba
  que el banco tiene 132 IDs, pero la actualización se hizo por inserción de los
  24 nuevos con los neutros de §1.
- `lpf_slope = 12` reproduce el filtro de 0.4.0. Los presets cinematográficos
  nuevos usan 24 dB salvo `Signal Ash`, que mantiene 12 dB para conservar su
  aspereza.
- `pitch_drift = 0.2` equivale a los ±4 cents históricos: la fórmula del motor
  es `2 + 10 × pitch_drift` cents.
- `note_phase_random = 1.0` conserva la dispersión de fase por nota que ya
  existía en 0.4.0.
- `sat_amount`, `dist_amount`, los tres EQ y `stereo_width = 1` dejan la cadena
  de tono en bypass o identidad.

### 4.2 Recetas del pack cinematográfico

- **Unison:** 2–5 voces, detune 11–24 cents, spread 0.62–1.0. A partir de 4
  voces el `master_gain` baja a −10 dB o menos para evitar sumas de nivel.
- **Osciladores:** sierra + triángulo en Atomic Brass, Aether Bloom y Meridian
  Dust; sierra + sierra en Basalt Brass y Slow Orbit; sierra + pulso en Carbon
  Fanfare; sierra + cuadrada en Iron Crown; triángulo + sierra en Terminal Glow.
- **Filtro:** 24 dB en 9 de los 10 presets. `filter_env_amt` 0.45–0.78, con
  ataques de filtro de 0.25–4 s y sustains 0.35–0.60. El cutoff de referencia
  es el pico del envelope cuando `fenv_al` ≈ 1; el cutoff efectivo de sustain
  baja según `fenv_s`.
- **Envelopes:** ataques de amplitud de 0.18–3.8 s y releases de 2.4–8 s. Los
  pads priorizan ataques de 1.6–3.8 s y releases de 6–8 s; las fanfarrias usan
  ataques cortos y releases medios.
- **Saturación y distorsión:** saturación 0.12–0.42 y distorsión 0–0.28. Atomic
  Brass, Basalt Brass, Carbon Fanfare, Iron Crown y Terminal Glow usan
  oversampling 2×; Signal Ash usa 4× por su distorsión más agresiva. La suma
  `sat + dist` se mantiene ≤ 0.63.
- **EQ:** low shelf +1 a +3 dB para peso, mid −2 a +2 dB para cuerpo o
  formante, high −3 a +2.5 dB para aire o oscuridad. Todos los presets del pack
  tienen al menos una banda activa.
- **Anchura:** `stereo_width` 1.2–1.7, complementado por `unison_spread` y
  `reverb_width = 1.0`. El motor mantiene la compatibilidad mono al sumar.
- **Modulación lenta:** `slow_mod_depth` 0.12–0.35 con rates de 0.06–0.15 Hz;
  `random_filter` 0.04–0.35 y `random_pitch` 0.02–0.10 añaden variación por
  nota sin desafinar el acorde.
- **Reverb:** los 10 presets usan Hall (`reverb_mode = 1`) con mezclas
  0.26–0.55, tamaños 0.62–1.0, decays 3.5–12 s, predelay 18–80 ms y width 1.0.

### 4.3 Criterios por familia

- **Sierras detunadas:** VCO A/B en saw con `vco_b_fine` entre 4 y 14 cents.
  El drift por voz añade movimiento sin desafinar el acorde.
- **Filtro:** en este motor `lpf_cutoff` es el cutoff de referencia del
  envelope: con `fenv_al` = 1 coincide con el pico, no con el cutoff de reposo.
  El cutoff efectivo es `lpf_cutoff × 2^(filter_env_amt × 5 × (fenv − 1))`; por
  eso los pads usan cutoffs de pico altos y sustains medios. `fenv_il`/`fenv_al`
  permiten que el filtro empiece entreabierto y ataque por encima del sustain.
- **Aftertouch:** `at_cutoff` abre el filtro hasta 3 octavas, `at_vca` añade
  nivel y `at_vibrato` añade vibrato por nota. Los pads usan 0.45–0.7 de cutoff;
  los leads suben el vibrato a 0.3–0.5.
- **Cuerdas y coros:** chorus lento (0.2–0.45 Hz), depth 0.45–0.75 y mix
  0.35–0.55. El tremolo se reserva para texturas (0.08–0.3).
- **Latón:** ataque de filtro corto (80–450 ms) en los presets clásicos,
  `fenv_s` 0.5–0.62 y vibrato por presión. El “bloom” viene del ataque del
  filtro por encima del sustain. El pack cinematográfico invierte la escala:
  ataques de 0.85–1.4 s y filtros que abren durante varios segundos.
- **Keys:** envelopes de filtro y amplitud cortas, con `fenv_il` alto para que
  la púa empiece abierta. Velocity alta (0.7–0.8).
- **Leads:** portamento de 60–220 ms, pitch bend de 12 semitonos y vibrato por
  aftertouch. El lead dual (`Ember Lead`) usa capa II a +12; el split
  (`Nocturne Split`) reparte graves y agudos en C4.
- **Capas:** los 46 presets single dejan `layer_mode` = 0, ambos VCO de capa II
  apagados y todo el mixer `l2_*` a 0. Los duales (`Chromatic Fog`, `Twin Blade`,
  `Ember Lead`) tienen capa II independiente con su propio filtro, envelopes y
  aftertouch, y la transponen +12. El split (`Nocturne Split`) usa una voz por
  nota y capa II por encima de `split_point` = 60.
- **Arp:** los 6 presets `Arp` combinan modos Up/Down/UpDown/Random/AsPlayed con
  rates 1/8, 1/8T, 1/16 y 1/16T, 1–3 octavas, gate 0.30–0.70 y swing 0–0.25.
  El latch se usa en `Cascade Pulse`, `Clockwork Reed` y `Neon Staircase`; el
  resto responde al soltar. Los timbres son púas, campanas, caña o ring para que
  cada paso tenga contorno propio.
- **Reverb:** los 6 presets con foco 80s cubren Plate (`Eighty Plate`,
  `Brass Chamber`), Hall (`Cathedral Hall`, `Silk Cathedral`) y Gated
  (`Gated Horizon`, `Gated Ensemble`). Mezclas 0.30–0.50, decays 1.8–7.0 s,
  predelay 6–55 ms y damping/width variables. Cuatro arps añaden plate/hall
  sutil (mix 0.12–0.18); los 30 heredados restantes quedan secos.
- **FX:** ruido, ring modulation, resonancia alta y releases de 4–8 s. El master
  baja a −8/−12 dB por la densidad espectral.

---

## 5. Validación

Desde `plugins/klyntone-noctyra/`:

```sh
python3 presets/validate.py
```

Salida esperada:

```text
OK: Klyntone NOCTYRA presets are valid
  file       : .../plugins/klyntone-noctyra/presets/presets.json
  schema     : klyntone.noctyra.presets v4
  presets    : 50 (exactly 50 required)
  parameters : 132 stable IDs, complete in every preset
  layers     : 46 single, 3 dual, 1 split
  arp on     : 6 presets
  reverb on  : 20 presets
  unison     : 10 multi-voice presets
  LPF 24 dB  : 9 presets
  drive      : 10 saturated, 6 distorted
  tone       : 10 EQ-shaped, 8 wide
  Pad        : 13
  Brass      : 10
  Strings    : 6
  Keys       : 5
  Lead       : 4
  Arp        : 6
  FX         : 6
  cinematic  : 10 presets, Atomic Brass contract satisfied
  assets     : no audio/sample files
```

El script `validate.py` (solo stdlib) **parsea `src/lib.rs`** y comprueba:

- IDs existentes: cada clave de `values` debe ser un `#[id = "..."]` real.
- Cobertura completa: los **132 IDs** presentes en cada preset, sin desconocidos.
- Tipos: enteros para enums/waveforms, booleanos para `*_on`, `*_latch` y
  `noise_pink`, números finitos para el resto.
- Rangos: cada valor dentro del mínimo/máximo declarado en
  `NoctyraParams::default()`, incluidos los rangos skew de los filtros y los
  nuevos `eq_db_param` (−12…+12).
- Estructura: schema/version 4, engine 0.5.0/132, categorías canónicas,
  descripción, 2–8 tags.
- Capas: single exige capa II silenciosa; dual/split exigen una fuente audible
  en capa II y, en dual, `layer_balance` entre 0 y 1.
- Arp/reverb: `arp_latch` exige `arp_on`; `reverb_on = false` exige
  `reverb_mix = 0`; `reverb_on = true` exige mezcla 0 < mix ≤ 0.7, width > 0 y,
  en Hall, decay ≥ 1 s.
- Unison: 1 voz exige detune/spread a 0; 2–5 voces exigen detune y spread > 0;
  a partir de 4 voces, `master_gain ≤ −8 dB`.
- LPF: `lpf_slope` solo puede ser 12 o 24 dB/oct.
- LFO/modulación: depths activos exigen rates musicales (≤ 12 Hz en pitch y
  filtro; ≤ 1 Hz en slow mod).
- Saturación/distorsión: `dist_amount > 0` exige `oversample ≥ 2`; la suma
  `sat_amount + dist_amount` no puede superar 0.9.
- EQ/width: se contabilizan presets con EQ activo y width > 1.25; los valores
  deben estar en rango.
- Pack cinematográfico: los 10 nombres existen con su categoría declarada.
- **Atomic Brass:** 5 voces, 12–18 cents, spread/fase ≥ 0.8, LPF 24 dB a
  1.5–4.5 kHz, saw + triangle, ataque 0.8–1.5 s, release 3–6 s, filtro lento,
  saturación 0.2–0.6, distorsión 0.05–0.25, Hall amplio y audible, chorus, EQ y
  modulación lenta/aleatoria.
- Banco: exactamente 50 presets, nombres únicos, sin valores duplicados.
- Equilibrio: ≥10 Pad, ≥8 Brass, ≥5 Strings, ≥4 Keys, ≥4 Lead, ≥6 Arp, ≥6 FX.
- Originalidad: los nombres no contienen referencias a marcas, películas ni
  títulos.
- Assets: ningún `.wav`, `.aif`, `.flac`, `.mid`, `.sf2`, etc. en `presets/`.

También se puede validar el JSON por separado:

```sh
python3 -m json.tool presets/presets.json > /dev/null && echo "JSON OK"
```

Para añadir un preset: copiar un bloque completo, cambiar nombre/categoría/
descripción/tags y ajustar valores, manteniendo **los 132 IDs**. Después
ejecutar el validador. Para cambios incompatibles del esquema, subir `version`;
los IDs de parámetro no se renombran.

---

## 6. Atribución y originalidad

- Inspiración: la arquitectura y la expresividad del **Yamaha CS-80** (dos VCO,
  sub, ring, HPF/LPF, dos envelopes, aftertouch polifónico, ribbon, chorus) y la
  paleta analógica atmosférica del cine de ciencia ficción de finales de los 70
  y principios de los 80.
- **Sin samples, sin audio, sin melodías y sin presets de terceros.** Todos los
  valores son diseño original para el DSP propio de NOCTYRA.
- **Sin afiliación** con Yamaha, Arturia ni con los titulares de *Blade Runner*.
  Los 50 nombres son originales y no usan marcas, títulos de películas ni
  nombres de personajes. `Atomic Brass` es un nombre descriptivo original, no
  un preset de fábrica de ningún sintetizador.
- El motor y los presets se distribuyen como parte de Klyntone NOCTYRA. Si se
  reutilizan en otro producto, conservar esta atribución y verificar que el
  destino tenga los mismos 132 IDs estables.
