# Presets — Klyntone NOCTYRA

Banco de **40 presets originales** para Klyntone NOCTYRA, inspirados en el
carácter del Yamaha CS-80 y en las texturas analógicas cinematográficas de
finales de los 70 y principios de los 80. No contiene audio, samples, melodías
ni presets de terceros.

- Esquema: `klyntone.noctyra.presets` **v3**
- Formato de valores: unidades nativas del motor (`value_format: "native"`)
- Parámetros: los **108 IDs estables** de `src/lib.rs` (54 globales/capa I + 38
  de capa II + 7 de arpegiador + 9 de reverb), completos en cada preset
- Categorías: `Pad`, `Brass`, `Strings`, `Keys`, `Lead`, `Arp`, `FX`
- Capas: 36 single, 3 dual y 1 split reales
- Arpegiador: 6 presets; reverb activa en 10 (6 con foco 80s + 4 arps con cola sutil)

| Categoría | Presets |
| --- | ---: |
| Pad | 9 |
| Brass | 6 |
| Strings | 6 |
| Keys | 5 |
| Lead | 4 |
| Arp | 6 |
| FX | 4 |
| **Total** | **40** |

---

## 1. Schema

```text
presets.json
├── schema        "klyntone.noctyra.presets"
├── version       3
├── engine        versión de referencia del motor
├── value_format  "native"
├── units         documentación de unidades y enums
├── categories    orden canónico de categorías
└── presets[]     lista de presets
    ├── name          nombre original y único
    ├── category      Pad | Brass | Strings | Keys | Lead | Arp | FX
    ├── description   intención sonora y sugerencia de interpretación
    ├── tags[]        2–8 etiquetas en minúsculas
    └── values{}      los 108 IDs estables → valor
```

**Cambio v2 → v3:** la v3 del esquema (motor 0.4.0) añade los 7 IDs `arp_*` y
los 9 IDs `reverb_*`. Un banco v2 de 92 IDs no valida contra este esquema.

Fragmento ilustrativo (un preset real lleva **los 108 IDs**, sin omitir ninguno):

```json
{
  "name": "Neon Delta",
  "category": "Pad",
  "description": "Pad ancho de sierras detunadas con apertura lenta del filtro y coro profundo.",
  "tags": ["pad", "detuned-saws", "wide", "aftertouch", "cinematic"],
  "values": {
    "master_gain": -7.5,
    "layer_mode": 0,
    "layer1_transpose": 0.0,
    "arp_on": false,
    "arp_mode": 0,
    "arp_rate": 1,
    "arp_octaves": 1,
    "arp_gate": 0.5,
    "arp_swing": 0.0,
    "vco_a_wave": 0,
    "vco_a_level": 0.8,
    "vco_b_fine": 9.0,
    "lpf_cutoff": 3200.0,
    "fenv_a": 2200.0,
    "aenv_r": 2600.0,
    "chorus_mix": 0.45,
    "reverb_on": false,
    "reverb_mode": 0,
    "reverb_mix": 0.0,
    "l2_vco_a_on": false,
    "l2_vco_a_level": 0.0,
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
| `oversample` | entero 1/2/4 | 1×, 2× o 4×; activo en 0.4.0. |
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

Los 38 IDs `l2_*` replican el patch completo de la capa II. Los presets single
los dejan en modo silencioso (osciladores off y mixer a 0), de modo que cambiar
`layer_mode` no dispara una capa II no intencionada. Los dual/split usan valores
musicales reales.

Los 28 presets previos quedan **secos y sin arp** (`arp_on=false`,
`reverb_on=false`, `reverb_mix=0`). Los 6 presets de arp activan el arpegiador; 4
de ellos añaden una cola sutil de plate/hall. Los 6 presets de reverb usan Plate,
Hall o Gated con mezclas y decays marcados.

Los valores son **planos/nativos**, no normalizados a 0…1, salvo los parámetros
que por diseño ya son porcentajes 0…1. Esto hace el JSON legible y verificable
contra los rangos de `src/lib.rs`.

---

## 2. Cómo se aplican

En v0.4.0 **todavía no hay navegador de presets ni loader** en el plugin: el
estado se guarda como parámetros del host. Este banco es la fuente de datos para
la fase 4 y para cualquier herramienta de importación.

Un loader debe:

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
  por debajo y capa II por encima. En los otros 36 presets `layer_mode` es 0 y
  la capa II está apagada y silenciosa.
- **Arpegiador:** los 6 presets `Arp` activan `arp_on`; el resto lo deja en
  false. El arp sigue el tempo del host (120 BPM si no hay transporte), y el
  rate se elige entre 1/8, 1/8T, 1/16 y 1/16T en este banco. `arp_latch` solo
  está activo cuando `arp_on` es true.
- **Reverb:** los 28 presets previos quedan secos (`reverb_on=false`,
  `reverb_mix=0`). Los 6 presets de reverb usan Plate/Hall/Gated con mezclas
  marcadas; 4 arps añaden una cola sutil. Si `reverb_on` es false, la mezcla es
  0.
- **`oversample`** está activo en 0.4.0 (1×, 2× o 4×). El banco usa 1× en los
  pads densos y 2× en varios brass, leads y FX para controlar CPU y calidad.
- **MPE:** no agrega IDs propios al preset; se apoya en `pitch_range`, el
  aftertouch por nota, velocity y el ribbon. El banco es compatible con MPE sin
  valores adicionales.
- **`ribbon`** queda en 0 en todos los presets; es un control de performance, no
  parte del timbre.
- **`master_gain`** es negativo en todo el banco (−6.5 a −8.5 dB) para dejar
  headroom a 8 voces, sub, ring y reverb.

---

## 3. Índice de presets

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

Las descripciones completas y los valores están en `presets.json`. Los presets
**4, 12, 18 y 28** son los únicos con capas reales (tres duales y un split); los
otros 36 son single con capa II silenciosa. Los presets **31–36** activan el
arpegiador. La reverb está activa en **8, 9, 14, 15, 20 y 21** (foco 80s) y, de
forma sutil, en los arps **31, 33, 34 y 36**.

---

## 4. Criterios de diseño sonoro

- **Sierras detunadas:** VCO A/B en saw con `vco_b_fine` entre 4 y 14 cents.
  El drift por voz (±4 cents) añade movimiento sin desafinar el acorde.
- **Filtro:** en este motor `lpf_cutoff` es el cutoff de referencia del envelope:
  con `fenv_al` = 1 coincide con el pico, no con el cutoff de reposo. El cutoff
  efectivo es `lpf_cutoff × 2^(filter_env_amt × 5 × (fenv − 1))`; por eso los
  pads usan cutoffs de pico altos y sustains medios. `fenv_il`/`fenv_al` permiten
  que el filtro empiece entreabierto y ataque por encima del sustain.
- **Aftertouch:** `at_cutoff` abre el filtro hasta 3 octavas, `at_vca` añade
  nivel y `at_vibrato` añade vibrato por nota. Los pads usan 0.45–0.7 de cutoff;
  los leads suben el vibrato a 0.3–0.5.
- **Cuerdas y coros:** chorus lento (0.2–0.45 Hz), depth 0.45–0.75 y mix
  0.35–0.55. El tremolo se reserva para texturas (0.08–0.3).
- **Latón:** ataque de filtro corto (80–450 ms), `fenv_s` 0.5–0.62 y vibrato por
  presión. El “bloom” viene del ataque del filtro por encima del sustain.
- **Keys:** envelopes de filtro y amplitud cortas, con `fenv_il` alto para que
  la púa empiece abierta. Velocity alta (0.7–0.8).
- **Leads:** portamento de 60–220 ms, pitch bend de 12 semitonos y vibrato por
  aftertouch. El lead dual (`Ember Lead`) usa capa II a +12; el split
  (`Nocturne Split`) reparte graves y agudos en C4.
- **Capas:** los 36 presets single dejan `layer_mode` = 0, ambos VCO de capa II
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
  sutil (mix 0.12–0.18); los 28 presets previos quedan secos.
- **FX:** ruido, ring modulation, resonancia alta y releases de 4–5 s. El master
  baja a −8/−8.5 dB por la densidad espectral.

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
  schema     : klyntone.noctyra.presets v3
  presets    : 40 (38-42 allowed)
  parameters : 108 stable IDs, complete in every preset
  layers     : 36 single, 3 dual, 1 split
  arp on     : 6 presets
  reverb on  : 10 presets
  Pad        : 9
  Brass      : 6
  Strings    : 6
  Keys       : 5
  Lead       : 4
  Arp        : 6
  FX         : 4
  assets     : no audio/sample files
```

El script `validate.py` (solo stdlib) **parsea `src/lib.rs`** y comprueba:

- IDs existentes: cada clave de `values` debe ser un `#[id = "..."]` real.
- Cobertura completa: los **108 IDs** presentes en cada preset, sin desconocidos.
- Tipos: enteros para enums/waveforms, booleanos para `*_on`, `*_latch` y
  `noise_pink`, números finitos para el resto.
- Rangos: cada valor dentro del mínimo/máximo declarado en
  `NoctyraParams::default()`, incluidos los rangos skew de los filtros.
- Estructura: schema/version, categorías canónicas, descripción, 2–8 tags.
- Capas: single exige capa II silenciosa; dual/split exigen una fuente audible
  en capa II y, en dual, `layer_balance` entre 0 y 1.
- Arp/reverb: `arp_latch` exige `arp_on`; `reverb_on=false` exige
  `reverb_mix=0`, y `reverb_on=true` exige mezcla mayor que 0.
- Banco: 38–42 presets, nombres únicos, sin valores duplicados entre presets.
- Equilibrio: ≥6 Pad, ≥4 Brass, ≥4 Strings, ≥4 Keys, ≥4 Lead, ≥6 Arp, ≥4 FX.
- Originalidad: los nombres no contienen referencias a marcas o a la película.
- Assets: ningún `.wav`, `.aif`, `.flac`, `.mid`, `.sf2`, etc. en `presets/`.

También se puede validar el JSON por separado:

```sh
python3 -m json.tool presets/presets.json > /dev/null && echo "JSON OK"
```

Para añadir un preset: copiar un bloque completo, cambiar nombre/categoría/
descripción/tags y ajustar valores, manteniendo **los 108 IDs**. Después ejecutar
el validador. Para cambios incompatibles del esquema, subir `version`; los IDs de
parámetro no se renombran.

---

## 6. Atribución y originalidad

- Inspiración: la arquitectura y la expresividad del **Yamaha CS-80** (dos VCO,
  sub, ring, HPF/LPF, dos envelopes, aftertouch polifónico, ribbon, chorus) y la
  paleta analógica atmosférica del cine de ciencia ficción de 1982.
- **Sin samples, sin audio, sin melodías y sin presets de terceros.** Todos los
  valores son diseño original para el DSP propio de NOCTYRA.
- **Sin afiliación** con Yamaha, Arturia ni con los titulares de *Blade Runner*.
  Los nombres de los presets son originales y no usan marcas, títulos de temas ni
  nombres de personajes.
- El motor y los presets se distribuyen como parte de Klyntone NOCTYRA. Si se
  reutilizan en otro producto, conservar esta atribución y verificar que el
  destino tenga los mismos 108 IDs estables.
