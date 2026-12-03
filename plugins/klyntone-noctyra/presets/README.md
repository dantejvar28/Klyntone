# Presets — Klyntone NOCTYRA

Banco de **28 presets originales** para Klyntone NOCTYRA, inspirados en el
carácter del Yamaha CS-80 y en las texturas analógicas cinematográficas de
finales de los 70 y principios de los 80. No contiene audio, samples, melodías
ni presets de terceros.

- Esquema: `klyntone.noctyra.presets` **v2**
- Formato de valores: unidades nativas del motor (`value_format: "native"`)
- Parámetros: los **92 IDs estables** de `src/lib.rs` (54 globales/capa I + 38
  de capa II), completos en cada preset
- Categorías: `Pad`, `Brass`, `Strings`, `Keys`, `Lead`, `FX`
- Capas: 24 single, 3 dual y 1 split reales

| Categoría | Presets |
| --- | ---: |
| Pad | 7 |
| Brass | 4 |
| Strings | 4 |
| Keys | 5 |
| Lead | 4 |
| FX | 4 |
| **Total** | **28** |

---

## 1. Schema

```text
presets.json
├── schema        "klyntone.noctyra.presets"
├── version       2
├── engine        versión de referencia del motor
├── value_format  "native"
├── units         documentación de unidades y enums
├── categories    orden canónico de categorías
└── presets[]     lista de presets
    ├── name          nombre original y único
    ├── category      Pad | Brass | Strings | Keys | Lead | FX
    ├── description   intención sonora y sugerencia de interpretación
    ├── tags[]        2–8 etiquetas en minúsculas
    └── values{}      los 92 IDs estables → valor
```

**Cambio v1 → v2:** la v2 del esquema (motor 0.2.0) añade `layer1_transpose` y
los 38 IDs `l2_*`. Un banco v1 de 53 IDs no valida contra este esquema; no hay
migración automática de la capa II.

Fragmento ilustrativo (un preset real lleva **los 92 IDs**, sin omitir ninguno):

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
    "vco_a_wave": 0,
    "vco_a_level": 0.8,
    "vco_b_fine": 9.0,
    "lpf_cutoff": 3200.0,
    "fenv_a": 2200.0,
    "aenv_r": 2600.0,
    "chorus_mix": 0.45,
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
| `at_cutoff`, `at_vca`, `at_vibrato` | 0…1 | Profundidad de aftertouch polifónico. |
| `velocity_sens` | 0…1 | Sensibilidad de amplitud a velocity. |
| `brilliance` | −1…+1 | Tilt de agudos; negativo oscurece. |
| `chorus_*`, `tremolo_*` | Hz y 0…1 | Rate, depth y mix. |
| `oversample` | entero 1/2/4 | 1×, 2× o 4×; activo en 0.2.0. |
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

Los valores son **planos/nativos**, no normalizados a 0…1, salvo los parámetros
que por diseño ya son porcentajes 0…1. Esto hace el JSON legible y verificable
contra los rangos de `src/lib.rs`.

---

## 2. Cómo se aplican

En v0.2.0 **todavía no hay navegador de presets ni loader** en el plugin: el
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
  por debajo y capa II por encima. En los otros 24 presets `layer_mode` es 0 y
  la capa II está apagada y silenciosa.
- **`oversample`** está activo en 0.2.0 (1×, 2× o 4×). El banco usa 1× en los
  pads densos y 2× en varios brass, leads y FX para controlar CPU y calidad.
- **MPE:** no agrega IDs propios al preset; se apoya en `pitch_range`, el
  aftertouch por nota, velocity y el ribbon. El banco es compatible con MPE sin
  valores adicionales.
- **`ribbon`** queda en 0 en todos los presets; es un control de performance, no
  parte del timbre.
- **`master_gain`** es negativo en todo el banco (−6.5 a −8.5 dB) para dejar
  headroom a 8 voces, sub y ring.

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
| 8 | Amber Brass | Brass | latón poly clásico, bloom, vibrato por presión |
| 9 | Bronze Herald | Brass | brillante, rápido, fanfarria |
| 10 | Twin Blade | Brass | dual real: capa I grave, capa II brillante a +12 |
| 11 | Copper Bloom | Brass | suave, swell, IL/AL marcados |
| 12 | Silk Ensemble | Strings | cuerdas anchas, coro, poly AT |
| 13 | Glass Strings | Strings | brillantes, pulso, aire |
| 14 | Nocturne Split | Strings | split real en C4: graves oscuros / agudos de cristal |
| 15 | Chamber Haze | Strings | íntimas, poco detune, dinámicas |
| 16 | Prism Keys | Keys | púa polifónica, cola corta |
| 17 | Ivory Circuit | Keys | e-piano, ring suave, campana |
| 18 | Glass Harp | Keys | arpa de cristal, púa muy corta |
| 19 | Analog Clav | Keys | clav de pulso, resonante, percusivo |
| 20 | Lumen Bells | Keys | campanas, ring, release largo |
| 21 | Ribbon Arc | Lead | portamento, ribbon, vibrato fuerte |
| 22 | Ember Lead | Lead | dual real: capa I gruesa, capa II brillante a +12 |
| 23 | Signal Flare | Lead | cuadrada, ring, corte brillante |
| 24 | Night Corridor | Lead | flauta suave, portamento largo |
| 25 | Solar Wind | FX | ruido, barrido, cola cinematográfica |
| 26 | Broken Broadcast | FX | ring metálico, radio, tremolo rápido |
| 27 | Deep Signal | FX | dron, sub a 2 octavas, oscuro |
| 28 | Afterimage | FX | shimmer, coro/tremolo, cola suspendida |

Las descripciones completas y los valores están en `presets.json`. Los presets
**4, 10, 14 y 22** son los únicos con capas reales (tres duales y un split); el
resto es single con capa II silenciosa.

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
- **Capas:** los 24 presets single dejan `layer_mode` = 0, ambos VCO de capa II
  apagados y todo el mixer `l2_*` a 0. Los duales (`Chromatic Fog`, `Twin Blade`,
  `Ember Lead`) tienen capa II independiente con su propio filtro, envelopes y
  aftertouch, y la transponen +12. El split (`Nocturne Split`) usa una voz por
  nota y capa II por encima de `split_point` = 60.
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
  schema     : klyntone.noctyra.presets v2
  presets    : 28 (20-30 allowed)
  parameters : 92 stable IDs, complete in every preset
  layers     : 24 single, 3 dual, 1 split
  Pad        : 7
  Brass      : 4
  Strings    : 4
  Keys       : 5
  Lead       : 4
  FX         : 4
  assets     : no audio/sample files
```

El script `validate.py` (solo stdlib) **parsea `src/lib.rs`** y comprueba:

- IDs existentes: cada clave de `values` debe ser un `#[id = "..."]` real.
- Cobertura completa: los **92 IDs** presentes en cada preset, sin desconocidos.
- Tipos: enteros para enums/waveforms, booleanos para `vco_*_on`,
  `l2_vco_*_on`, `noise_pink` y `l2_noise_pink`, números finitos para el resto.
- Rangos: cada valor dentro del mínimo/máximo declarado en
  `NoctyraParams::default()`, incluidos los rangos skew de los filtros.
- Estructura: schema/version, categorías canónicas, descripción, 2–8 tags.
- Capas: single exige capa II silenciosa; dual/split exigen una fuente audible
  en capa II y, en dual, `layer_balance` entre 0 y 1.
- Banco: 20–30 presets, nombres únicos, sin valores duplicados entre presets.
- Equilibrio: ≥6 Pad, ≥4 Brass, ≥4 Strings, ≥4 Keys, ≥4 Lead, ≥4 FX.
- Originalidad: los nombres no contienen referencias a marcas o a la película.
- Assets: ningún `.wav`, `.aif`, `.flac`, `.mid`, `.sf2`, etc. en `presets/`.

También se puede validar el JSON por separado:

```sh
python3 -m json.tool presets/presets.json > /dev/null && echo "JSON OK"
```

Para añadir un preset: copiar un bloque completo, cambiar nombre/categoría/
descripción/tags y ajustar valores, manteniendo **los 92 IDs**. Después ejecutar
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
  destino tenga los mismos 92 IDs estables.
