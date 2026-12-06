# Fracture — Especificación de presets: Cinematic Temporal Distortion

| Campo | Valor |
| --- | --- |
| Documento | Especificación de presets de fábrica |
| Versión | 2.0 |
| Fecha | 2026-12-05 |
| Identidad | Cinematic Temporal Distortion (capa A–E, cinco etapas) |
| Fuentes normativas | `TEMPORAL_FRACTURE_SONIC_IDENTITY.md`, `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md`, `TEMPORAL_FRACTURE_ARCHITECTURE.md` §6–§7, `TEMPORAL_FRACTURE_DSP_SPEC.md` §2–§8 |
| Estado | Especificación de diseño; no implementa código ni audio |
| Alcance | Banco `Init + 10`, schema v2, 144 IDs, recetas de los 6 estímulos, capas A–E, validación y criterios musicales |
| Contrato | Exactamente **144 IDs** = 133 existentes + 11 `id_*`; valores nativos; sin parámetros nuevos fuera de ese contrato |

> **Regla de lectura.** §7 de la arquitectura y `parameter_contract.rs` son la
> fuente de verdad de IDs, tipos, rangos y defaults. Este documento fija los
> valores de sonido, el schema de presets, la coherencia de capas y silencio, las
> recetas de estímulos y la validación. Si hay divergencia, gana §7 y el test de
> contrato; el conflicto se corrige aquí, nunca relajando el contrato.

---

## 0. Resumen ejecutivo

Fracture deja de ser “un sintetizador con efectos” y pasa a ser **un objeto que
pierde y recupera el tiempo**. El banco de fábrica se rediseña por completo para
esa identidad: **Init + 10 presets originales**, todos escritos con **144 valores
nativos** y schema **v2**.

Decisiones cerradas:

1. **El banco se rediseña, no se remezcla.** Ningún preset del banco anterior se
   copia, transporta ni reutiliza con otro nombre. Nombres, gestos, valores y
   descripciones son nuevos.
2. **144 IDs por preset.** 133 IDs existentes + 11 controles de identidad
   (`id_fracture`, `id_shatter`, `id_density`, `id_instability`, `id_metallic`,
   `id_suction`, `id_tearing`, `id_collapse`, `id_evolution`, `id_void`,
   `id_resonance`). El parser acepta presets parciales, pero la política de
   fábrica exige serialización completa para que un cambio de default no altere
   un preset histórico.
3. **Schema v2.** `version: 2`, `identity_version: 1`, bloque `identity` con los
   11 controles y bloque `layers` con la presencia A–E. Un preset v1 carga con
   los `id_*` en su default de compatibilidad y suena como v0.2.1.
4. **Cero samples, cero melodías, cero material externo.** No hay `.wav`,
   `.aif`, `.flac`, `.sfz`, `.sf2`, `.mid`, IRs, wavetables grabadas ni base64
   de audio en `presets/`.
5. **Cada preset cuenta una etapa.** Un gesto dominante, 2–3 capas
   protagonistas y una etapa declarada. No se aceptan presets “todo un poco”.
6. **La irregularidad es una distribución, no un valor aleatorio por sample.**
   Los presets fijan semilla, densidad y jitter; el scheduler produce intervalos
   log-normales con refractory, gaps y silencios.
7. **La validación es automática y bloqueante.** Sin 144 IDs, schema v2,
   coherencia de capas/silencio, renders finitos y contraste, no hay release.

El preset de firma es **`Fracture / Temporal Shatter`**: micro-stutter irregular,
tearing metálico, succión, fragmentación, silencios, desintegración y collapse en
un solo gesto de 8 s. §6.5 fija sus criterios de aceptación.

---

## 1. Filosofía de presets

### 1.1 Un preset es una configuración, no un contenido

Un preset de Fracture es un mapa de **144 valores nativos** aplicado a un motor
determinista. No contiene audio, eventos MIDI, scripts, rutas ni samples. El
sonido nace de:

- osciladores, sub y ruido de DF;
- banco modal de CR;
- air voices, formantes y coro de CA;
- ataques y micro-eventos de PT;
- LFOs, step, chaos y drift de TM;
- delay, difusión, freeze y blur de TC;
- drive, EQ, chorus, reverb y limiter de Chain;
- scheduler C0–C4 y capas A–E de la identidad.

Un preset debe renderizar offline, sin host, sin UI y sin red, con semilla fija.
Si necesita un archivo externo para sonar, está mal diseñado.

### 1.2 Principios de diseño

| # | Principio | Implicación práctica |
| --- | --- | --- |
| P1 | **Tiempo, no textura** | El evento temporal debe oírse sin reverb ni saturación. Si al quitarlas queda un pad, el preset falla. |
| P2 | **Irregularidad controlada** | IOI log-normal, refractory, gaps asimétricos y variación por evento. Prohibida la grilla exacta y el machine-gun. |
| P3 | **Contraste** | Cada gesto tiene impacto, densidad y silencio. Prohibida la pared constante. |
| P4 | **Capas con función** | A shatter, B tearing, C succión, D desintegración, E impacto/silencio. Máximo 3 capas dominantes. |
| P5 | **Separación espectral** | Cada capa tiene banda y centro; A y B no compiten de forma estática en 4–6 kHz. |
| P6 | **Mono seguro** | Sub e impacto en mono; el ancho no destruye la suma. |
| P7 | **Reproducibilidad** | `rng_seed` fijo, `voice_seed`/`stream_seed`, sin tiempo de pared ni orden de UI. |
| P8 | **Headroom primero** | `limiter_on=true`, `limiter_ceiling_db=-1.0`, `master_gain` conservador. El clip no es diseño. |
| P9 | **Originalidad** | Nombres, descripciones y gestos propios; sin marcas, películas, artistas ni melodías. |
| P10 | **Categoría como promesa** | Si dice `Glass`, suena inarmónico; si dice `Noir`, es oscuro y escaso. |

### 1.3 Etapas de identidad

| Etapa | `stage_hint` | FRACTURE | Intención | Densidad | Silencio |
| --- | --- | ---: | --- | ---: | --- |
| 1 Instability | `instability` | 0.00–0.18 | Presión; algo no está bien | 1–3/s | 0–10 ms |
| 2 Temporal Distortion | `temporal_distortion` | 0.18–0.42 | El tiempo se estira y se adelanta | 3–8/s | 10–30 ms |
| 3 Fracture | `fracture` | 0.42–0.68 | La estructura se rompe | 8–18/s | 15–50 ms |
| 4 Collapse | `collapse` | 0.68–0.88 | Todo cae hacia adentro | 12–30/s | 30–80 ms |
| 5 Void | `void` | 0.88–1.00 | Silencio que sigue sonando | 0–3/s | 120–600 ms |

La etapa se expresa con `stage_hint` y con la mezcla de capas, no con un
parámetro nuevo. `stage_hint` es metadata de curación y validación; no reemplaza
a `id_fracture`.

### 1.4 Capas A–E

| Capa | Nombre | Función | Banda / centro | Controles principales |
| --- | --- | --- | --- | --- |
| **A** | Temporal Shatter | Micro-eventos y bursts; el ataque que no llega a ser nota | 300 Hz–9 kHz; centro 1.5–6 kHz | `id_shatter`, `id_density`, `id_instability`, PT |
| **B** | Metallic Tearing | Metal que se estira y se rompe; pitch inestable | 120 Hz–14 kHz; centro 2–8 kHz | `id_metallic`, `id_tearing`, CR, DF fold |
| **C** | Spatial Suction | Gravedad, sub drop, implosión y estrechamiento | 20–250 Hz + aire 1–8 kHz | `id_suction`, DF sub, TC, reverb predelay |
| **D** | Spectral Disintegration | Memoria: freeze, grano, polvo, fase que no avanza | 250 Hz–16 kHz; centro 1–5 kHz | `id_collapse`, `id_evolution`, TC, CA |
| **E** | Cinematic Impact / Silence | Puntuación, ducking y silencio compuesto | 20–60 Hz + click 1–8 kHz | `id_void`, limiter, reverb ducking |

Regla de mezcla: **una capa domina, una contrapunta, una desaparece**. Si A, B,
C y D están al mismo nivel, el oyente no distingue ninguna.

### 1.5 Categorías

Las 8 categorías de host de §11.1 se conservan como contrato de UI/búsqueda. La
identidad se expresa con `stage_hint`, tags y capas; no se inventan categorías
nuevas en v2.

| Categoría | Promesa sonora en la nueva identidad | Presets del banco |
| --- | --- | --- |
| **Impact** | Ataque físico, sub, silencio y cola | 1 Temporal Shatter |
| **Drone** | Presión sostenida, gravedad, freeze | 5 Gravity Well, 9 Collapse Cascade |
| **Pulse** | Micro-pulsos irregulares, no arpegio | 3 Shear Line |
| **Glass** | Inarmónico, tearing, brillo controlado | 4 Torn Steel |
| **Noir** | Oscuro, escaso, íntimo, aire | 2 Instability Drift, 10 Last Transmission |
| **Cosmic** | Aire, polvo, deriva y desintegración | 6 Ash Bloom |
| **Collapse** | Freeze, blur, caída y silencio | 7 Signal Void |
| **Hybrid** | Material + voz/aire + cuerpo modal | 8 Iron Choir |

### 1.6 Prohibiciones duras

- Sin samples, IRs, wavetables grabadas ni audio embebido.
- Sin archivos de audio o MIDI en `presets/`.
- Sin melodías, riffs, leitmotifs, citas ni progresiones reconocibles.
- Sin nombres de películas, series, artistas, compositores, marcas o plugins.
- Sin parámetros fuera de los 144 IDs del contrato.
- Sin valores normalizados: el schema usa valores nativos.
- Sin código, expresiones, scripts ni rutas externas dentro del preset.
- Sin “modos ocultos” de DSP que no estén en §6/§7.
- Sin presets que sean variaciones de otro con otro nombre.

---

## 2. Schema JSON v2

### 2.1 Envelope del banco

`presets/presets.json` es el banco embebido de solo lectura. El envelope tiene:

| Campo | Tipo | Obligatorio | Regla |
| --- | --- | --- | --- |
| `schema` | string | Sí | Constante `"klyntone.fracture.presets"`. |
| `version` | int | Sí | `2` para este contrato. |
| `identity_version` | int | Sí | `1` para Cinematic Temporal Distortion. |
| `engine` | string | Sí | Build exacto que generó el banco. |
| `value_format` | string | Sí | Constante `"native"`. `"normalized"` se rechaza. |
| `author` | string | No | Default `"Klyntone"`. No afecta audio. |
| `categories` | string[] | Sí | Exactamente las 8 categorías de §1.5, en ese orden. |
| `pack` | string | No | Pack de expansión; ausente en el core. |
| `pack_version` | int | No | Requerido si existe `pack`. |
| `license` | string | No | Default `"CC0-1.0"` para packs internos. |
| `presets` | object[] | Sí | 10 objetos en el core; 8–12 por pack. |
| `init` | object | No | Estado `Init`; si existe, no cuenta como preset del banco. |

### 2.2 Objeto preset

| Campo | Tipo | Obligatorio | Regla |
| --- | --- | --- | --- |
| `name` | string | Sí | Único. 1–48 chars, sin espacios extremos. |
| `category` | string | Sí | Una de las 8 categorías. |
| `stage_hint` | string | Sí | `instability`, `temporal_distortion`, `fracture`, `collapse` o `void`. |
| `description` | string | Sí | 1–160 chars. Describe sonido, no artistas ni películas. |
| `tags` | string[] | Sí | 1–8 slugs `[a-z0-9-]`, sin duplicados. |
| `values` | object | Sí | 144 IDs nativos de §2.4. En fábrica, los 144. |
| `identity` | object | Sí | Proyección de los 11 `id_*`; debe coincidir con `values`. |
| `layers` | object | Sí | Presencia A–E, 5 claves 0..1; debe ser coherente con `values`. |
| `macros` | object | No | Los 6 `macro_*` legacy; si existe, coincide con `values`. |
| `spectral_target` | object | No | Objetivo de 5 bandas; metadata de validación. |
| `author` | string | No | Override 1–64 chars. |
| `engine_min_version` | string | No | Semver mínimo del engine. |

### 2.3 Valores nativos y tipos

- `F32`: número JSON finito; se canoniza a decimal.
- `I32`: entero JSON; `1.0` solo con warning y se canoniza a `1`.
- `Bool`: `true`/`false`, nunca `0`/`1` ni `"true"`.
- `null`, arrays, strings y objetos dentro de `values` se rechazan.
- `NaN`, `Infinity` y `-Infinity` no son JSON válido y se rechazan.
- Los valores son nativos (dB, ms, Hz, %, s, cents, st), no 0..1 salvo los
  parámetros cuyo rango nativo ya es 0..1.

Dominios de enums (sin cambios respecto de §7):

| ID | Valores |
| --- | --- |
| `voice_mode` | 0 Poly, 1 Mono, 2 Legato |
| `df_wave` | 0 Saw, 1 Square, 2 Pulse, 3 Triangle, 4 Sine, 5 Fractured |
| `df_noise_color` | 0 White, 1 Pink |
| `df_sub_octave` | 1 una octava, 2 dos octavas |
| `cr_material` | 0 String, 1 Glass, 2 Metal, 3 Wood, 4 Stone |
| `pt_character` | 0 Click, 1 Strike, 2 Bow, 3 Breath, 4 Shatter |
| `tm_division` / `tc_pulse_division` | 0 1/1, 1 1/2, 2 1/4, 3 1/8, 4 1/16, 5 1/4T, 6 1/8T, 7 1/16T, 8 1/32 |
| `tm_shape` / `tm2_shape` | 0 Sine, 1 Triangle, 2 Saw Up, 3 Saw Down, 4 Square, 5 Random |
| `tc_pitch_quantize` | 0 Off, 1 Semitone, 2 Fifth, 3 Octave |
| `tc_routing` | 0 Serial, 1 Send, 2 Parallel |
| `reverb_mode` | 0 Plate, 1 Hall, 2 Gated |
| `oversample` | 0 1×, 1 2×, 2 4× |
| `quality` | 0 Draft, 1 Normal, 2 High |
| `voice_steal_mode` | 0 Oldest, 1 Quietest, 2 Lowest |
| `midi_channel` | 0 Omni, 1..16 filtro; MPE requiere 0 |

### 2.4 Los 11 controles de identidad

Todos son `F32` en 0..1. Se agregan **al final** del contrato, después de los 133
existentes. No se renombra ni se reutiliza ningún ID.

| ID | Default | Tipo | Destino principal | Efecto audible | Curva |
| --- | ---: | --- | --- | --- | --- |
| `id_fracture` | 0.00 | M | Etapa + capas A/B/C | De estable a roto | S, meseta 0.42–0.68 |
| `id_shatter` | 0.00 | E | Capa A / burst generator | Más micro-pulsos y bursts | Exponencial |
| `id_density` | 0.50 | E | Scheduler | Más eventos por segundo | Logarítmica |
| `id_instability` | 0.00 | E | Clocks + resets | Más jitter y pérdida de fase | Lineal con umbral |
| `id_metallic` | 0.00 | E | Capa B + CR | Más metal inarmónico | Exponencial |
| `id_suction` | 0.00 | E | Capa C | Más reverse/implosión | Cuadrática |
| `id_tearing` | 0.00 | E | Capa B / PM + fase | Más desgarro espectral | Exponencial |
| `id_collapse` | 0.00 | M | TC + capas C/D | Más freeze, smear y caída | S, con histéresis |
| `id_evolution` | 0.00 | M | Etapa / drift | El gesto deriva solo | Lineal lenta |
| `id_void` | 0.00 | M | Capa E + reverb | Más silencio y espacio negativo | Cuadrática |
| `id_resonance` | 0.00 | H | CR + capas B/D | Más cuerpo y cola modal | Logarítmica |

`id_density = 0.50` es neutro porque el scheduler existe solo cuando
`id_fracture > 0`. El resto en 0.00 conserva el sonido v0.2.1.

### 2.5 Ejemplo válido abreviado

```json
{
  "schema": "klyntone.fracture.presets",
  "version": 2,
  "identity_version": 1,
  "engine": "Klyntone Fracture 0.3.0",
  "value_format": "native",
  "author": "Klyntone",
  "categories": ["Impact", "Drone", "Pulse", "Glass", "Noir", "Cosmic", "Collapse", "Hybrid"],
  "presets": [
    {
      "name": "Temporal Shatter",
      "category": "Impact",
      "stage_hint": "fracture",
      "description": "Rotura temporal: micro-stutter irregular, metal, succión y un hueco con forma.",
      "tags": ["temporal", "fracture", "metal", "silence"],
      "values": {
        "master_gain": -7.0,
        "id_fracture": 0.62,
        "id_shatter": 0.72,
        "id_density": 0.58,
        "id_instability": 0.46,
        "id_metallic": 0.62,
        "id_suction": 0.35,
        "id_tearing": 0.58,
        "id_collapse": 0.42,
        "id_evolution": 0.50,
        "id_void": 0.28,
        "id_resonance": 0.55
      },
      "identity": {
        "id_fracture": 0.62, "id_shatter": 0.72, "id_density": 0.58,
        "id_instability": 0.46, "id_metallic": 0.62, "id_suction": 0.35,
        "id_tearing": 0.58, "id_collapse": 0.42, "id_evolution": 0.50,
        "id_void": 0.28, "id_resonance": 0.55
      },
      "layers": {
        "a_shatter": 0.70, "b_tearing": 0.75, "c_suction": 0.45,
        "d_disintegration": 0.25, "e_impact_silence": 0.20
      },
      "macros": {
        "macro_fracture": 0.5, "macro_resonance": 0.5, "macro_atmosphere": 0.5,
        "macro_collapse": 0.5, "macro_motion": 0.5, "macro_tone": 0.5
      }
    }
  ]
}
```

El ejemplo omite IDs para mostrar el parser; el banco de fábrica serializa los
144. `identity` y `layers` son proyecciones de `values`; no son la fuente.

### 2.6 Reglas de parseo

1. `schema`, `version`, `identity_version`, `engine`, `value_format`,
   `categories` y `presets` son obligatorios.
2. `values` usa IDs del contrato de 144. Un ID desconocido se ignora con warning
   fuera de fábrica; en fábrica es error.
3. Un ID omitido se resuelve al default. En fábrica, omitir un ID es error de
   cobertura.
4. Claves JSON duplicadas son error, detectadas con `object_pairs_hook`.
5. Nombres de preset duplicados son error.
6. `identity` debe contener exactamente los 11 `id_*` y coincidir con `values`.
7. `layers` debe contener exactamente las 5 claves A–E en 0..1 y ser coherente
   con §4.4.
8. `macros` es opcional; si existe, contiene exactamente los 6 `macro_*` y
   coincide con `values`.
9. Metadata desconocida se ignora con warning; no se interpreta como parámetro.
10. El banco embebido es de solo lectura; el estado del host guarda lo efectivo.
11. `apply_preset` valida `is_finite` y aplica smoothing; sin clicks de carga.

### 2.7 Compatibilidad y migración v1 → v2

- `version: 1` (133 IDs) sigue siendo legible. Al cargar, los 11 `id_*` toman su
  default de compatibilidad (`id_density = 0.50`; el resto 0.00) y suena igual
  que v0.2.1.
- `version: 2` agrega `identity_version`, `stage_hint`, `identity` y `layers`.
  No agrega parámetros fuera de los 144.
- Un preset v1 **no se migra automáticamente** a identidad. Una herramienta
  explícita puede proponer valores, pero el usuario decide.
- Un ID nuevo exige bump de contrato y migrador; nunca se reutiliza un ID.
- Un ID obsoleto se mantiene hidden/deprecated o se elimina con migración.
- `engine_min_version` evita que un pack nuevo cargue en un engine viejo.

---

## 3. Banco: Init + 10 presets

### 3.1 Política de serialización

Cada preset de fábrica serializa **144 valores**:

1. los 133 IDs existentes en el orden actual del contrato;
2. los 11 `id_*` al final, en el orden de §2.4;
3. `identity` repite los 11 para lectura rápida y validación;
4. `layers` repite la presencia A–E para lectura rápida y validación.

Las tablas de §3.4 listan **deltas respecto de `Init`**. Un ID no listado
conserva el default de §7. El banco resuelto es `Init + delta`; el validador
comprueba que el resultado tiene exactamente 144 IDs.

### 3.2 Tabla resumen

| # | Nombre | Categoría | Etapa | Intención | Capas dominantes | Estímulo |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | **Temporal Shatter** | Impact | Fracture | Firma: rotura, metal, caída, hueco | A/B/C | R5 |
| 2 | **Instability Drift** | Noir | Instability | Presión y hesitación; algo falla | A/C | R1 |
| 3 | **Shear Line** | Pulse | Temporal Distortion | El pulso se estira y se adelanta | A/B | R1 |
| 4 | **Torn Steel** | Glass | Fracture | Metal que se dobla y se rompe | B | R2 |
| 5 | **Gravity Well** | Drone | Collapse | Caída lenta, sub drop, implosión | C/D | R3 |
| 6 | **Ash Bloom** | Cosmic | Void | Polvo, freeze y memoria | D/E | R4 |
| 7 | **Signal Void** | Collapse | Void | Silencio con forma y cola cortada | D/E | R6 |
| 8 | **Iron Choir** | Hybrid | Collapse | Metal + coro congelado | B/D | R4 |
| 9 | **Collapse Cascade** | Drone | Collapse | Pérdida de tiempo por acumulación | C/D/E | R6 |
| 10 | **Last Transmission** | Noir | Void | Textura escasa, final, aire | D/E | R6 |

Ninguno reutiliza nombres, valores ni gestos del banco v1. No hay melodías: los
estímulos son notas aisladas, acordes y controles.

> **Preset de firma.** El preset 1 se muestra en la UI como **Fracture /
> Temporal Shatter**; su campo `name` es `Temporal Shatter` para cumplir el
> límite de 48 caracteres y la unicidad del banco. Es el preset de referencia
> de los siete criterios de §6.6.

### 3.3 Gestos de demo

Los gestos son fixtures de prueba, no contenido. No son melodías.

| ID | Gesto | MIDI / control | Qué evalúa |
| --- | --- | --- | --- |
| G1 | Impacto | C2, vel 110, 1/16, 8 s de cola | Ataque, sub, silencio, peak |
| G2 | Acorde | C2 + G2 + C3 + E3, vel 90, 1.5 s, release 3 s | Capas, estéreo, máscara |
| G3 | Pad | C2 + G2 + C3, vel 70, 12 s, CC1 0→127→0 | Evolución, freeze, cola |
| G4 | Notas aisladas | C2, F#2, C3, F#3; 1 s cada una, 1 s de silencio | Key tracking, timbre |
| G5 | Pulso | 120 BPM, C2 en 1/8, 8 compases | Stutter, grid, musicalidad |
| G6 | Macro sweep | Sostener G3; barrer cada `id_*` 0→1→0 en 8 s | Rango, clamp, musicalidad |
| G7 | Sin transporte | G3 con transporte detenido | Free-run, fallback 120 BPM |
| G8 | Mono/width | G2; sumar a mono; `master_width` 0→2 | Compatibilidad mono, fase |
| G9 | Freeze | G2; `tc_freeze` off→on 4 s→off | Freeze, click, recuperación |
| G10 | Velocity/AT | C2 vel 30/90/127; pressure 0→127→0 | Dinámica, aftertouch |

### 3.4 Deltas por preset

Convenciones:

- Valores nativos. Un ID no listado = default de §7.
- `identity` y `layers` se listan completos en cada preset.
- Los 6 macros legacy quedan en `0.5` en todo el banco.
- `reverb_mode` se escribe con nombre y número.

#### 3.4.1 Temporal Shatter — Impact — Fracture

**Intención.** El gesto de firma: micro-stutter irregular, tearing metálico,
succión, fragmentación, silencio, desintegración y collapse. Debe describirse
como “se rompió, cayó y quedó un hueco”, no como “glitch”.

**Identidad y capas.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `id_fracture` | 0.62 | Etapa Fracture con meseta. |
| `id_shatter` | 0.72 | Bursts de 3–6 pulsos. |
| `id_density` | 0.58 | Base 12/s con factor 1.12. |
| `id_instability` | 0.46 | σ ≈ 0.48; reset audible. |
| `id_metallic` | 0.62 | Metal/Glass. |
| `id_suction` | 0.35 | Sub drop de 12 Hz. |
| `id_tearing` | 0.58 | PM y fase moderados. |
| `id_collapse` | 0.42 | Smear y freeze parcial. |
| `id_evolution` | 0.50 | Deriva neutra. |
| `id_void` | 0.28 | Huecos y ducking. |
| `id_resonance` | 0.55 | Cuerpo modal. |
| `layers.a_shatter` | 0.70 | A protagonista. |
| `layers.b_tearing` | 0.75 | B protagonista. |
| `layers.c_suction` | 0.45 | C apoyo. |
| `layers.d_disintegration` | 0.25 | D después del ataque. |
| `layers.e_impact_silence` | 0.20 | E puntúa. |

**Motores y valores.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `master_gain` | -7.2 | Ganancia calibrada R10. |
| `master_width` | 1.05 | Ancho sin perder centro. |
| `voice_mode` | 0 Poly | Acordes posibles. |
| `voice_count` | 16 | Polifonía. |
| `glide_ms` | 0 | Sin glide. |
| `key_track` | 0.55 | Material estable. |
| `velocity_sens` | 0.80 | Ataque expresivo. |
| `aftertouch_collapse` | 0.35 | Presión añade colapso. |
| `modwheel_collapse` | 0.40 | Modwheel añade caída. |
| `df_level` | 0.72 | Fuente viva. |
| `df_wave` | 5 Fractured | Material roto. |
| `df_fracture` | 0.55 | Discontinuidad. |
| `df_fold` | 0.35 | Diente. |
| `df_detune` | 9 ct | Ancho digital. |
| `df_sub_level` | 0.55 | Sub audible, no dominante. |
| `df_sub_octave` | 1 | Una octava. |
| `df_noise_level` | 0.10 | Aire de succión. |
| `df_noise_color` | 0 White | Chispa. |
| `df_drive` | 0.30 | Saturación controlada. |
| `cr_level` | 0.62 | Cuerpo metálico. |
| `cr_material` | 2 Metal | Material. |
| `cr_decay_s` | 2.4 | Cola media. |
| `cr_damping` | 0.42 | Metal domado. |
| `cr_brightness` | 0.62 | Dientes. |
| `cr_inharmonic` | 0.48 | Inarmónico. |
| `cr_excitation` | 0.70 | Excitación. |
| `cr_bow` | 0.05 | Casi sin arco. |
| `cr_stretch` | 1.12 | Parciales estirados. |
| `cr_spread` | 0.72 | Ancho. |
| `cr_resonance` | 0.55 | Q medio. |
| `cr_key_track` | 0.65 | Sigue la nota. |
| `ca_on` | true | Aire y polvo. |
| `ca_level` | 0.20 | Bajo. |
| `ca_detune` | 18 ct | Ancho. |
| `ca_voices` | 3 | Tres air voices. |
| `ca_formant` | 0.45 | Voz media. |
| `ca_air` | 0.55 | Aire. |
| `ca_noise` | 0.30 | Succión. |
| `ca_evolution` | 0.25 | Deriva. |
| `ca_spread` | 0.80 | Ancho. |
| `ca_choir` | 0.15 | Poco coro. |
| `ca_octave_mix` | 0.10 | Octava. |
| `ca_phase` | 0.15 | Fase. |
| `pt_on` | true | Ataque. |
| `pt_level` | 0.62 | Presente. |
| `pt_character` | 4 Shatter | Micro-fragmentos. |
| `pt_decay_ms` | 90 | Corto. |
| `pt_tone` | 0.55 | Medio. |
| `pt_velocity` | 0.70 | Expresivo. |
| `pt_random` | 0.25 | Variación por evento. |
| `pt_resonator_send` | 0.80 | Alimenta CR. |
| `pt_direct_send` | 0.45 | Directo. |
| `tm_on` | true | Movimiento. |
| `tm_rate_hz` | 0.70 | Base libre. |
| `tm_sync` | true | Sincronizado. |
| `tm_division` | 4 1/16 | Referencia, no grilla de eventos. |
| `tm_shape` | 5 Random | Sin LFO reconocible. |
| `tm_phase` | 0.10 | Desfase. |
| `tm_pitch_depth` | 0.12 | Leve. |
| `tm_cutoff_depth` | 0.18 | Leve. |
| `tm_resonance_depth` | 0.10 | Leve. |
| `tm_pan_depth` | 0.25 | Pan por evento. |
| `tm_collapse_depth` | 0.30 | Colapso. |
| `tm_chaos` | 0.22 | Moderado. |
| `tm_step_count` | 16 | 16 pasos. |
| `tm_step_smooth` | 0.35 | Suavizado. |
| `tm_per_voice` | true | Fase por voz. |
| `tm2_rate_hz` | 0.07 | Deriva lenta. |
| `tm2_shape` | 1 Triangle | Suave. |
| `tm2_depth` | 0.20 | Deriva. |
| `tc_on` | true | Tiempo. |
| `tc_amount` | 0.42 | Colapso medio. |
| `tc_freeze` | false | Sin freeze fijo. |
| `tc_freeze_amount` | 0.45 | Freeze parcial si se activa. |
| `tc_time` | 0.30 | Delay corto. |
| `tc_feedback` | 0.48 | Cola controlada. |
| `tc_diffusion` | 0.55 | Difusión. |
| `tc_damping` | 0.55 | Sin fatiga. |
| `tc_pitch_drift` | 0.25 | Deriva. |
| `tc_pitch_quantize` | 0 Off | Sin escala. |
| `tc_pulse_division` | 4 1/16 | Referencia. |
| `tc_pulse_depth` | 0.0 | Sin gate regular. |
| `tc_blur` | 0.35 | Smear. |
| `tc_mix` | 0.28 | Wet discreto. |
| `tc_routing` | 1 Send | Wet paralelo. |
| `chain_drive` | 0.18 | Color. |
| `chain_tone` | 0.05 | Neutro. |
| `chain_eq_low_db` | 1.0 | Peso. |
| `chain_eq_mid_db` | -1.0 | Espacio. |
| `chain_eq_high_db` | -1.5 | Damping. |
| `chorus_on` | true | Ancho. |
| `chorus_rate` | 0.35 | Lento. |
| `chorus_depth` | 0.20 | Bajo. |
| `chorus_mix` | 0.10 | Poco. |
| `reverb_on` | true | Espacio. |
| `reverb_mode` | 1 Hall | Sala. |
| `reverb_size` | 0.55 | Media. |
| `reverb_decay_s` | 3.8 | No tapa el hueco. |
| `reverb_damping` | 0.60 | Oscuro. |
| `reverb_predelay_ms` | 55 | Separación. |
| `reverb_mix` | 0.26 | Bajo. |
| `reverb_width` | 0.85 | Ancho. |
| `limiter_on` | true | Protección. |
| `limiter_ceiling_db` | -1.0 | Techo. |
| `oversample` | 1 2× | Calidad. |
| `quality` | 1 Normal | Perfil. |
| `rng_seed` | 3101 | Reproducible. |
| `resonator_modes` | 12 | Doce modos. |
| `smoothing_ms` | 8 | Sin zipper. |
| `dc_block_on` | true | Seguridad. |
| `phase_random` | 0.35 | Variación. |
| `voice_steal_mode` | 0 Oldest | Determinista. |
| `mono_retrigger` | true | Consistente. |
| `midi_channel` | 0 Omni | Base. |
| `osc_drift` | 0.12 | Deriva. |
| `macro_fracture` | 0.5 | Neutro. |
| `macro_resonance` | 0.5 | Neutro. |
| `macro_atmosphere` | 0.5 | Neutro. |
| `macro_collapse` | 0.5 | Neutro. |
| `macro_motion` | 0.5 | Neutro. |
| `macro_tone` | 0.5 | Neutro. |

#### 3.4.2 Instability Drift — Noir — Instability

**Intención.** Presión y hesitación: el pulso todavía no se rompe, pero algo
falla. Debe ser íntimo, oscuro y escaso; sin impacto.

**Identidad y capas.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `id_fracture` | 0.12 | Instability. |
| `id_shatter` | 0.18 | Chispa ocasional. |
| `id_density` | 0.28 | Frases lentas. |
| `id_instability` | 0.30 | σ ≈ 0.38. |
| `id_metallic` | 0.20 | Casi orgánico. |
| `id_suction` | 0.10 | Sombra. |
| `id_tearing` | 0.12 | Leve. |
| `id_collapse` | 0.08 | Casi nada. |
| `id_evolution` | 0.35 | Deriva lenta. |
| `id_void` | 0.10 | Poco silencio. |
| `id_resonance` | 0.35 | Cuerpo seco. |
| `layers.a_shatter` | 0.15 | A tenue. |
| `layers.b_tearing` | 0.12 | B tenue. |
| `layers.c_suction` | 0.08 | C sombra. |
| `layers.d_disintegration` | 0.06 | D casi nulo. |
| `layers.e_impact_silence` | 0.00 | Sin E. |

**Motores y valores.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `master_gain` | -1.6 | Ganancia calibrada R10. |
| `master_width` | 0.95 | Casi mono. |
| `voice_mode` | 0 Poly | Acordes. |
| `voice_count` | 16 | Polifonía. |
| `glide_ms` | 30 | Entradas suaves. |
| `key_track` | 0.55 | Estable. |
| `velocity_sens` | 0.55 | Suave. |
| `aftertouch_collapse` | 0.10 | Leve. |
| `modwheel_collapse` | 0.10 | Leve. |
| `df_level` | 0.55 | Fuente. |
| `df_wave` | 3 Triangle | Suave. |
| `df_fracture` | 0.18 | Casi limpio. |
| `df_fold` | 0.05 | Leve. |
| `df_detune` | 5 ct | Estrecho. |
| `df_sub_level` | 0.25 | Peso. |
| `df_noise_level` | 0.04 | Aire. |
| `df_noise_color` | 1 Pink | Suave. |
| `df_drive` | 0.12 | Limpio. |
| `cr_level` | 0.45 | Cuerpo. |
| `cr_material` | 3 Wood | Madera. |
| `cr_decay_s` | 4.5 | Cola media. |
| `cr_damping` | 0.55 | Oscuro. |
| `cr_brightness` | 0.32 | Bajo. |
| `cr_inharmonic` | 0.28 | Madera. |
| `cr_bow` | 0.20 | Poco arco. |
| `cr_spread` | 0.50 | Estrecho. |
| `cr_resonance` | 0.45 | Q medio. |
| `ca_on` | true | Aire. |
| `ca_level` | 0.30 | Bajo. |
| `ca_detune` | 12 ct | Suave. |
| `ca_voices` | 2 | Dos voces. |
| `ca_formant` | 0.28 | Oscuro. |
| `ca_air` | 0.45 | Aire. |
| `ca_noise` | 0.15 | Poco. |
| `ca_evolution` | 0.15 | Deriva. |
| `ca_spread` | 0.60 | Medio. |
| `ca_choir` | 0.20 | Sombra. |
| `pt_level` | 0.30 | Ataque suave. |
| `pt_character` | 3 Breath | Aire. |
| `pt_decay_ms` | 420 | Medio. |
| `pt_random` | 0.18 | Variación. |
| `pt_resonator_send` | 0.65 | Alimenta CR. |
| `tm_rate_hz` | 0.30 | Lento. |
| `tm_sync` | true | Sincronizado. |
| `tm_division` | 0 1/1 | Muy lento. |
| `tm_shape` | 1 Triangle | Suave. |
| `tm_pitch_depth` | 0.05 | Leve. |
| `tm_cutoff_depth` | 0.12 | Leve. |
| `tm_chaos` | 0.10 | Bajo. |
| `tm_step_count` | 8 | Ocho pasos. |
| `tm_step_smooth` | 0.55 | Suave. |
| `tm2_rate_hz` | 0.06 | Deriva. |
| `tm2_depth` | 0.25 | Deriva. |
| `tc_amount` | 0.18 | Difusión. |
| `tc_freeze` | false | Sin freeze. |
| `tc_time` | 0.35 | Delay. |
| `tc_feedback` | 0.35 | Cola. |
| `tc_diffusion` | 0.50 | Media. |
| `tc_blur` | 0.25 | Poco. |
| `tc_mix` | 0.20 | Wet bajo. |
| `tc_routing` | 1 Send | Paralelo. |
| `chain_drive` | 0.08 | Limpio. |
| `chain_tone` | -0.10 | Oscuro. |
| `chain_eq_high_db` | -1.0 | Damping. |
| `chorus_mix` | 0.15 | Poco. |
| `reverb_mode` | 1 Hall | Sala. |
| `reverb_size` | 0.55 | Media. |
| `reverb_decay_s` | 4.5 | Media. |
| `reverb_damping` | 0.62 | Oscuro. |
| `reverb_predelay_ms` | 60 | Separación. |
| `reverb_mix` | 0.30 | Espacio. |
| `reverb_width` | 0.80 | Ancho. |
| `limiter_on` | true | Protección. |
| `limiter_ceiling_db` | -1.0 | Techo. |
| `oversample` | 1 2× | Calidad. |
| `quality` | 1 Normal | Perfil. |
| `rng_seed` | 3102 | Reproducible. |
| `resonator_modes` | 8 | Ocho modos. |
| `smoothing_ms` | 12 | Suave. |
| `phase_random` | 0.25 | Variación. |
| `osc_drift` | 0.10 | Deriva. |
| `macro_*` (6) | 0.5 | Neutros. |

#### 3.4.3 Shear Line — Pulse — Temporal Distortion

**Intención.** El tiempo se estira y se adelanta: pulsos irregulares, filtro que
respira, sin arpegio ni 1/16 exacto.

**Identidad y capas.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `id_fracture` | 0.30 | Temporal Distortion. |
| `id_shatter` | 0.40 | Pulsos. |
| `id_density` | 0.62 | Denso. |
| `id_instability` | 0.34 | Jitter. |
| `id_metallic` | 0.30 | Cuerda/glass. |
| `id_suction` | 0.12 | Leve. |
| `id_tearing` | 0.28 | Leve. |
| `id_collapse` | 0.18 | Poco. |
| `id_evolution` | 0.45 | Deriva. |
| `id_void` | 0.12 | Poco. |
| `id_resonance` | 0.30 | Seco. |
| `layers.a_shatter` | 0.35 | A. |
| `layers.b_tearing` | 0.30 | B. |
| `layers.c_suction` | 0.15 | C. |
| `layers.d_disintegration` | 0.15 | D. |
| `layers.e_impact_silence` | 0.05 | E. |

**Motores y valores.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `master_gain` | -1.3 | Ganancia calibrada R10. |
| `master_width` | 1.0 | Centrado. |
| `voice_mode` | 0 Poly | Acordes. |
| `voice_count` | 16 | Polifonía. |
| `glide_ms` | 0 | Sin glide. |
| `key_track` | 0.50 | Neutro. |
| `velocity_sens` | 0.65 | Acentos. |
| `aftertouch_collapse` | 0.15 | Leve. |
| `modwheel_collapse` | 0.20 | Leve. |
| `df_level` | 0.60 | Fuente. |
| `df_wave` | 2 Pulse | Filo. |
| `df_fracture` | 0.30 | Textura. |
| `df_fold` | 0.10 | Leve. |
| `df_detune` | 7 ct | Ancho. |
| `df_sub_level` | 0.20 | Peso. |
| `df_noise_level` | 0.05 | Aire. |
| `df_drive` | 0.18 | Color. |
| `cr_level` | 0.50 | Cuerpo. |
| `cr_material` | 0 String | Cuerda. |
| `cr_decay_s` | 1.8 | Corto. |
| `cr_damping` | 0.40 | Medio. |
| `cr_brightness` | 0.55 | Abierto. |
| `cr_inharmonic` | 0.25 | Casi armónico. |
| `cr_spread` | 0.55 | Medio. |
| `ca_on` | true | Aire. |
| `ca_level` | 0.15 | Bajo. |
| `ca_evolution` | 0.30 | Deriva. |
| `ca_formant` | 0.35 | Media. |
| `ca_air` | 0.40 | Aire. |
| `ca_noise` | 0.20 | Poco. |
| `ca_voices` | 2 | Dos. |
| `pt_level` | 0.45 | Ataque. |
| `pt_character` | 0 Click | Click. |
| `pt_decay_ms` | 70 | Muy corto. |
| `pt_random` | 0.20 | Variación. |
| `pt_resonator_send` | 0.70 | Alimenta CR. |
| `tm_rate_hz` | 0.55 | Base. |
| `tm_sync` | true | Sincronizado. |
| `tm_division` | 4 1/16 | Referencia. |
| `tm_shape` | 2 Saw Up | Movimiento. |
| `tm_pitch_depth` | 0.10 | Leve. |
| `tm_cutoff_depth` | 0.35 | Filtro. |
| `tm_resonance_depth` | 0.15 | Leve. |
| `tm_pan_depth` | 0.20 | Pan. |
| `tm_collapse_depth` | 0.20 | Colapso. |
| `tm_chaos` | 0.15 | Bajo. |
| `tm_step_count` | 12 | Doce pasos. |
| `tm_step_smooth` | 0.30 | Suavizado. |
| `tm2_rate_hz` | 0.05 | Deriva. |
| `tm2_depth` | 0.15 | Deriva. |
| `tc_amount` | 0.28 | Rebote. |
| `tc_freeze` | false | Sin freeze. |
| `tc_time` | 0.28 | Delay. |
| `tc_feedback` | 0.40 | Repetición. |
| `tc_diffusion` | 0.50 | Media. |
| `tc_blur` | 0.25 | Poco. |
| `tc_mix` | 0.25 | Wet. |
| `tc_pulse_division` | 4 1/16 | Referencia. |
| `tc_pulse_depth` | 0.0 | Sin gate. |
| `chain_drive` | 0.12 | Color. |
| `chain_tone` | 0.10 | Abierto. |
| `chain_eq_high_db` | -0.5 | Damping. |
| `chorus_mix` | 0.15 | Poco. |
| `reverb_mode` | 0 Plate | Plate. |
| `reverb_size` | 0.50 | Media. |
| `reverb_decay_s` | 2.8 | Media. |
| `reverb_damping` | 0.50 | Medio. |
| `reverb_predelay_ms` | 30 | Corto. |
| `reverb_mix` | 0.24 | Bajo. |
| `limiter_on` | true | Protección. |
| `limiter_ceiling_db` | -1.0 | Techo. |
| `oversample` | 1 2× | Calidad. |
| `quality` | 1 Normal | Perfil. |
| `rng_seed` | 3103 | Reproducible. |
| `resonator_modes` | 8 | Ocho. |
| `smoothing_ms` | 10 | Suave. |
| `phase_random` | 0.30 | Variación. |
| `osc_drift` | 0.10 | Deriva. |
| `macro_*` (6) | 0.5 | Neutros. |

#### 3.4.4 Torn Steel — Glass — Fracture

**Intención.** Metal bajo tensión: pitch que se dobla y se recupera, parciales
inarmónicos, sin bitcrush ni guitarra distorsionada.

**Identidad y capas.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `id_fracture` | 0.55 | Fracture. |
| `id_shatter` | 0.35 | Ataque. |
| `id_density` | 0.50 | Base. |
| `id_instability` | 0.42 | Jitter. |
| `id_metallic` | 0.82 | Metal. |
| `id_suction` | 0.18 | Leve. |
| `id_tearing` | 0.78 | Desgarro. |
| `id_collapse` | 0.25 | Poco. |
| `id_evolution` | 0.40 | Deriva. |
| `id_void` | 0.10 | Poco. |
| `id_resonance` | 0.62 | Cuerpo. |
| `layers.a_shatter` | 0.30 | A. |
| `layers.b_tearing` | 0.85 | B protagonista. |
| `layers.c_suction` | 0.20 | C. |
| `layers.d_disintegration` | 0.20 | D. |
| `layers.e_impact_silence` | 0.10 | E. |

**Motores y valores.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `master_gain` | -9.6 | Ganancia calibrada R10. |
| `master_width` | 1.0 | Ancho. |
| `voice_mode` | 0 Poly | Acordes. |
| `voice_count` | 16 | Polifonía. |
| `key_track` | 0.60 | Material. |
| `velocity_sens` | 0.75 | Expresivo. |
| `aftertouch_collapse` | 0.30 | Presión. |
| `modwheel_collapse` | 0.30 | Modwheel. |
| `df_level` | 0.65 | Fuente. |
| `df_wave` | 0 Saw | Filo. |
| `df_fracture` | 0.45 | Discontinuidad. |
| `df_fold` | 0.40 | Fold. |
| `df_detune` | 11 ct | Ancho. |
| `df_sub_level` | 0.25 | Peso. |
| `df_noise_level` | 0.06 | Aire. |
| `df_drive` | 0.32 | Saturación. |
| `cr_level` | 0.78 | Protagonista. |
| `cr_material` | 2 Metal | Metal. |
| `cr_decay_s` | 3.2 | Cuerpo. |
| `cr_damping` | 0.35 | Brillante. |
| `cr_brightness` | 0.70 | Dientes. |
| `cr_inharmonic` | 0.68 | Muy inarmónico. |
| `cr_excitation` | 0.80 | Excitación. |
| `cr_bow` | 0.10 | Poco. |
| `cr_stretch` | 1.20 | Parciales estirados. |
| `cr_spread` | 0.85 | Ancho. |
| `cr_resonance` | 0.70 | Q alto. |
| `cr_key_track` | 0.70 | Sigue. |
| `ca_on` | true | Aire. |
| `ca_level` | 0.18 | Bajo. |
| `ca_formant` | 0.40 | Media. |
| `ca_air` | 0.50 | Aire. |
| `ca_noise` | 0.25 | Poco. |
| `ca_evolution` | 0.20 | Deriva. |
| `ca_spread` | 0.75 | Ancho. |
| `ca_voices` | 2 | Dos. |
| `pt_level` | 0.55 | Ataque. |
| `pt_character` | 1 Strike | Golpe. |
| `pt_decay_ms` | 160 | Corto. |
| `pt_random` | 0.22 | Variación. |
| `pt_resonator_send` | 0.90 | Mucha excitación. |
| `tm_rate_hz` | 0.60 | Base. |
| `tm_sync` | true | Sync. |
| `tm_division` | 3 1/8 | Movimiento. |
| `tm_shape` | 5 Random | Sin LFO. |
| `tm_pitch_depth` | 0.15 | Leve. |
| `tm_cutoff_depth` | 0.25 | Filtro. |
| `tm_chaos` | 0.25 | Moderado. |
| `tm_step_count` | 12 | Doce. |
| `tm_step_smooth` | 0.25 | Poco. |
| `tm2_rate_hz` | 0.08 | Deriva. |
| `tm2_depth` | 0.20 | Deriva. |
| `tc_amount` | 0.30 | Difusión. |
| `tc_freeze` | false | Sin freeze. |
| `tc_time` | 0.32 | Delay. |
| `tc_feedback` | 0.45 | Cola. |
| `tc_diffusion` | 0.55 | Media. |
| `tc_damping` | 0.45 | Medio. |
| `tc_blur` | 0.35 | Smear. |
| `tc_mix` | 0.25 | Wet. |
| `tc_routing` | 1 Send | Paralelo. |
| `chain_drive` | 0.22 | Saturación. |
| `chain_tone` | 0.15 | Brillante. |
| `chain_eq_high_db` | -1.0 | Damping. |
| `chorus_mix` | 0.15 | Poco. |
| `reverb_mode` | 0 Plate | Plate. |
| `reverb_size` | 0.55 | Media. |
| `reverb_decay_s` | 3.2 | Media. |
| `reverb_damping` | 0.45 | Medio. |
| `reverb_predelay_ms` | 40 | Corto. |
| `reverb_mix` | 0.28 | Espacio. |
| `limiter_on` | true | Protección. |
| `limiter_ceiling_db` | -1.0 | Techo. |
| `oversample` | 1 2× | Calidad. |
| `quality` | 1 Normal | Perfil. |
| `rng_seed` | 3104 | Reproducible. |
| `resonator_modes` | 12 | Doce. |
| `smoothing_ms` | 8 | Sin zipper. |
| `phase_random` | 0.40 | Variación. |
| `osc_drift` | 0.12 | Deriva. |
| `macro_*` (6) | 0.5 | Neutros. |

#### 3.4.5 Gravity Well — Drone — Collapse

**Intención.** Caída lenta hacia adentro: sub drop, width que se cierra,
implosión y un hueco con destino. No es un riser de festival.

**Identidad y capas.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `id_fracture` | 0.74 | Collapse. |
| `id_shatter` | 0.20 | Poco. |
| `id_density` | 0.38 | Moderado. |
| `id_instability` | 0.50 | Inestable. |
| `id_metallic` | 0.45 | Cuerpo. |
| `id_suction` | 0.85 | Implosión. |
| `id_tearing` | 0.30 | Leve. |
| `id_collapse` | 0.68 | Colapso. |
| `id_evolution` | 0.55 | Deriva. |
| `id_void` | 0.40 | Huecos. |
| `id_resonance` | 0.68 | Cuerpo. |
| `layers.a_shatter` | 0.18 | A. |
| `layers.b_tearing` | 0.38 | B. |
| `layers.c_suction` | 0.90 | C protagonista. |
| `layers.d_disintegration` | 0.65 | D. |
| `layers.e_impact_silence` | 0.55 | E. |

**Motores y valores.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `master_gain` | -7.0 | Ganancia calibrada R10. |
| `master_width` | 1.0 | Centrado. |
| `voice_mode` | 0 Poly | Acordes. |
| `voice_count` | 16 | Polifonía. |
| `glide_ms` | 60 | Lento. |
| `key_track` | 0.50 | Neutro. |
| `velocity_sens` | 0.45 | Suave. |
| `aftertouch_collapse` | 0.35 | Presión. |
| `modwheel_collapse` | 0.45 | Modwheel. |
| `df_level` | 0.62 | Fuente. |
| `df_wave` | 4 Sine | Sub limpio. |
| `df_fracture` | 0.25 | Leve. |
| `df_fold` | 0.12 | Leve. |
| `df_detune` | 4 ct | Estrecho. |
| `df_sub_level` | 0.92 | Sub enorme. |
| `df_sub_octave` | 2 | Dos octavas. |
| `df_noise_level` | 0.08 | Aire. |
| `df_drive` | 0.20 | Saturación. |
| `cr_level` | 0.50 | Cuerpo. |
| `cr_material` | 4 Stone | Piedra. |
| `cr_decay_s` | 6.0 | Cola. |
| `cr_damping` | 0.62 | Oscuro. |
| `cr_brightness` | 0.28 | Bajo. |
| `cr_inharmonic` | 0.45 | Inarmónico. |
| `cr_bow` | 0.18 | Poco. |
| `cr_spread` | 0.55 | Medio. |
| `cr_resonance` | 0.60 | Q. |
| `ca_on` | true | Aire. |
| `ca_level` | 0.38 | Media. |
| `ca_detune` | 20 ct | Ancho. |
| `ca_voices` | 4 | Cuatro. |
| `ca_formant` | 0.30 | Oscuro. |
| `ca_air` | 0.55 | Aire. |
| `ca_noise` | 0.35 | Succión. |
| `ca_evolution` | 0.25 | Deriva. |
| `ca_spread` | 0.75 | Ancho. |
| `ca_choir` | 0.25 | Sombra. |
| `pt_level` | 0.42 | Ataque. |
| `pt_character` | 1 Strike | Golpe. |
| `pt_decay_ms` | 280 | Medio. |
| `pt_random` | 0.15 | Variación. |
| `pt_resonator_send` | 0.85 | Alimenta CR. |
| `tm_rate_hz` | 0.25 | Lento. |
| `tm_sync` | false | Free-run. |
| `tm_shape` | 1 Triangle | Suave. |
| `tm_pitch_depth` | 0.06 | Leve. |
| `tm_cutoff_depth` | 0.12 | Leve. |
| `tm_collapse_depth` | 0.35 | Colapso. |
| `tm_chaos` | 0.08 | Bajo. |
| `tm_step_count` | 8 | Ocho. |
| `tm_step_smooth` | 0.60 | Suave. |
| `tm2_rate_hz` | 0.05 | Deriva. |
| `tm2_depth` | 0.22 | Deriva. |
| `tc_amount` | 0.68 | Colapso. |
| `tc_freeze` | false | Sin freeze fijo. |
| `tc_freeze_amount` | 0.55 | Parcial. |
| `tc_time` | 0.55 | Delay largo. |
| `tc_feedback` | 0.58 | Cola. |
| `tc_diffusion` | 0.70 | Difusión. |
| `tc_damping` | 0.60 | Oscuro. |
| `tc_pitch_drift` | 0.45 | Caída. |
| `tc_blur` | 0.55 | Smear. |
| `tc_mix` | 0.42 | Wet. |
| `tc_routing` | 0 Serial | Crossfade. |
| `chain_drive` | 0.10 | Limpio. |
| `chain_tone` | -0.15 | Oscuro. |
| `chain_eq_low_db` | 2.0 | Peso. |
| `chain_eq_high_db` | -2.0 | Damping. |
| `chorus_mix` | 0.05 | Casi nada. |
| `reverb_mode` | 1 Hall | Hall. |
| `reverb_size` | 0.75 | Grande. |
| `reverb_decay_s` | 8.0 | Largo. |
| `reverb_damping` | 0.65 | Oscuro. |
| `reverb_predelay_ms` | 90 | Separación. |
| `reverb_mix` | 0.34 | Espacio. |
| `reverb_width` | 0.90 | Ancho. |
| `limiter_on` | true | Protección. |
| `limiter_ceiling_db` | -1.0 | Techo. |
| `oversample` | 1 2× | Calidad. |
| `quality` | 1 Normal | Perfil. |
| `rng_seed` | 3105 | Reproducible. |
| `resonator_modes` | 8 | Ocho. |
| `smoothing_ms` | 12 | Suave. |
| `phase_random` | 0.30 | Variación. |
| `osc_drift` | 0.10 | Deriva. |
| `macro_*` (6) | 0.5 | Neutros. |

#### 3.4.6 Ash Bloom — Cosmic — Void

**Intención.** Lo que queda después del evento: polvo, freeze y memoria. No es
una reverb larga; es materia que recuerda.

**Identidad y capas.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `id_fracture` | 0.90 | Void. |
| `id_shatter` | 0.12 | Casi nada. |
| `id_density` | 0.18 | Escaso. |
| `id_instability` | 0.38 | Deriva. |
| `id_metallic` | 0.25 | Suave. |
| `id_suction` | 0.20 | Leve. |
| `id_tearing` | 0.15 | Leve. |
| `id_collapse` | 0.55 | Freeze. |
| `id_evolution` | 0.62 | Evolución. |
| `id_void` | 0.78 | Vacío. |
| `id_resonance` | 0.55 | Cuerpo. |
| `layers.a_shatter` | 0.08 | A. |
| `layers.b_tearing` | 0.18 | B. |
| `layers.c_suction` | 0.15 | C. |
| `layers.d_disintegration` | 0.85 | D protagonista. |
| `layers.e_impact_silence` | 0.70 | E. |

**Motores y valores.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `master_gain` | -3.9 | Ganancia calibrada R10. |
| `master_width` | 1.10 | Ancho. |
| `voice_mode` | 0 Poly | Acordes. |
| `voice_count` | 16 | Polifonía. |
| `glide_ms` | 50 | Suave. |
| `key_track` | 0.45 | Neutro. |
| `velocity_sens` | 0.35 | Poca. |
| `aftertouch_collapse` | 0.10 | Leve. |
| `modwheel_collapse` | 0.15 | Leve. |
| `df_level` | 0.42 | Sombra. |
| `df_wave` | 4 Sine | Suave. |
| `df_fracture` | 0.15 | Casi limpio. |
| `df_fold` | 0.05 | Leve. |
| `df_detune` | 6 ct | Ancho. |
| `df_sub_level` | 0.18 | Poco. |
| `df_noise_level` | 0.10 | Aire. |
| `df_noise_color` | 1 Pink | Suave. |
| `df_drive` | 0.08 | Limpio. |
| `cr_level` | 0.45 | Cuerpo. |
| `cr_material` | 1 Glass | Vidrio. |
| `cr_decay_s` | 7.0 | Largo. |
| `cr_damping` | 0.55 | Medio. |
| `cr_brightness` | 0.40 | Bajo. |
| `cr_inharmonic` | 0.55 | Inarmónico. |
| `cr_bow` | 0.15 | Poco. |
| `cr_spread` | 0.80 | Ancho. |
| `cr_resonance` | 0.50 | Q. |
| `ca_on` | true | Aire. |
| `ca_level` | 0.55 | Presente. |
| `ca_detune` | 24 ct | Muy ancho. |
| `ca_voices` | 4 | Cuatro. |
| `ca_formant` | 0.45 | Media. |
| `ca_air` | 0.70 | Aire. |
| `ca_noise` | 0.40 | Polvo. |
| `ca_evolution` | 0.25 | Deriva. |
| `ca_spread` | 0.95 | Muy ancho. |
| `ca_choir` | 0.30 | Coro. |
| `ca_octave_mix` | 0.15 | Octava. |
| `pt_level` | 0.22 | Casi nada. |
| `pt_character` | 3 Breath | Aire. |
| `pt_decay_ms` | 650 | Largo. |
| `pt_random` | 0.25 | Variación. |
| `pt_resonator_send` | 0.65 | Alimenta CR. |
| `tm_rate_hz` | 0.18 | Muy lento. |
| `tm_sync` | false | Free-run. |
| `tm_shape` | 1 Triangle | Suave. |
| `tm_pitch_depth` | 0.04 | Leve. |
| `tm_cutoff_depth` | 0.10 | Leve. |
| `tm_chaos` | 0.06 | Bajo. |
| `tm_step_count` | 8 | Ocho. |
| `tm_step_smooth` | 0.65 | Suave. |
| `tm2_rate_hz` | 0.04 | Deriva. |
| `tm2_depth` | 0.35 | Deriva. |
| `tc_amount` | 0.55 | Colapso. |
| `tc_freeze` | true | Freeze. |
| `tc_freeze_amount` | 0.65 | Alto. |
| `tc_time` | 0.60 | Largo. |
| `tc_feedback` | 0.55 | Cola. |
| `tc_diffusion` | 0.75 | Difusión. |
| `tc_damping` | 0.55 | Medio. |
| `tc_pitch_drift` | 0.35 | Deriva. |
| `tc_blur` | 0.60 | Smear. |
| `tc_mix` | 0.45 | Wet. |
| `tc_routing` | 1 Send | Paralelo. |
| `chain_drive` | 0.06 | Limpio. |
| `chain_tone` | 0.0 | Neutro. |
| `chain_eq_low_db` | 1.0 | Peso. |
| `chain_eq_high_db` | -1.5 | Damping. |
| `chorus_mix` | 0.20 | Coro. |
| `reverb_mode` | 1 Hall | Hall. |
| `reverb_size` | 0.85 | Enorme. |
| `reverb_decay_s` | 10.0 | Muy largo. |
| `reverb_damping` | 0.55 | Medio. |
| `reverb_predelay_ms` | 110 | Separación. |
| `reverb_mix` | 0.40 | Mucho. |
| `reverb_width` | 1.0 | Muy ancho. |
| `limiter_on` | true | Protección. |
| `limiter_ceiling_db` | -1.0 | Techo. |
| `oversample` | 1 2× | Calidad. |
| `quality` | 2 High | Calidad. |
| `rng_seed` | 3106 | Reproducible. |
| `resonator_modes` | 12 | Doce. |
| `smoothing_ms` | 15 | Suave. |
| `phase_random` | 0.45 | Variación. |
| `osc_drift` | 0.15 | Deriva. |
| `macro_*` (6) | 0.5 | Neutros. |

#### 3.4.7 Signal Void — Collapse — Void

**Intención.** El silencio como instrumento: cola cortada, ducking, bloom y un
vacío que sigue sonando. No es un mute ni una reverb que llena.

**Identidad y capas.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `id_fracture` | 0.90 | Void. |
| `id_shatter` | 0.08 | Casi nada. |
| `id_density` | 0.12 | Muy escaso. |
| `id_instability` | 0.30 | Bajo. |
| `id_metallic` | 0.15 | Casi nada. |
| `id_suction` | 0.25 | Leve. |
| `id_tearing` | 0.10 | Leve. |
| `id_collapse` | 0.60 | Freeze. |
| `id_evolution` | 0.40 | Deriva. |
| `id_void` | 0.92 | Silencio. |
| `id_resonance` | 0.42 | Seco. |
| `layers.a_shatter` | 0.05 | A. |
| `layers.b_tearing` | 0.10 | B. |
| `layers.c_suction` | 0.20 | C. |
| `layers.d_disintegration` | 0.45 | D. |
| `layers.e_impact_silence` | 1.00 | E protagonista. |

**Motores y valores.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `master_gain` | 0.6 | Ganancia calibrada R10. |
| `master_width` | 0.90 | Estrecho. |
| `voice_mode` | 0 Poly | Acordes. |
| `voice_count` | 16 | Polifonía. |
| `glide_ms` | 80 | Lento. |
| `key_track` | 0.45 | Neutro. |
| `velocity_sens` | 0.35 | Poca. |
| `aftertouch_collapse` | 0.10 | Leve. |
| `modwheel_collapse` | 0.10 | Leve. |
| `df_level` | 0.35 | Sombra. |
| `df_wave` | 4 Sine | Suave. |
| `df_fracture` | 0.10 | Casi limpio. |
| `df_fold` | 0.0 | Sin fold. |
| `df_detune` | 3 ct | Estrecho. |
| `df_sub_level` | 0.30 | Peso. |
| `df_noise_level` | 0.06 | Aire. |
| `df_noise_color` | 1 Pink | Suave. |
| `df_drive` | 0.05 | Limpio. |
| `cr_level` | 0.30 | Poco cuerpo. |
| `cr_material` | 4 Stone | Piedra. |
| `cr_decay_s` | 8.0 | Largo. |
| `cr_damping` | 0.70 | Oscuro. |
| `cr_brightness` | 0.22 | Muy bajo. |
| `cr_inharmonic` | 0.35 | Leve. |
| `cr_bow` | 0.10 | Poco. |
| `cr_spread` | 0.45 | Estrecho. |
| `ca_on` | true | Aire. |
| `ca_level` | 0.28 | Bajo. |
| `ca_detune` | 10 ct | Suave. |
| `ca_voices` | 2 | Dos. |
| `ca_formant` | 0.25 | Oscuro. |
| `ca_air` | 0.35 | Poco. |
| `ca_noise` | 0.20 | Poco. |
| `ca_evolution` | 0.10 | Casi estático. |
| `ca_spread` | 0.50 | Estrecho. |
| `pt_level` | 0.18 | Casi nada. |
| `pt_character` | 3 Breath | Aire. |
| `pt_decay_ms` | 700 | Largo. |
| `pt_random` | 0.15 | Variación. |
| `pt_resonator_send` | 0.60 | Alimenta CR. |
| `tm_rate_hz` | 0.10 | Muy lento. |
| `tm_sync` | false | Free-run. |
| `tm_shape` | 1 Triangle | Suave. |
| `tm_pitch_depth` | 0.03 | Leve. |
| `tm_cutoff_depth` | 0.06 | Leve. |
| `tm_chaos` | 0.04 | Bajo. |
| `tm_step_count` | 8 | Ocho. |
| `tm_step_smooth` | 0.70 | Suave. |
| `tm2_rate_hz` | 0.03 | Deriva. |
| `tm2_depth` | 0.20 | Deriva. |
| `tc_amount` | 0.60 | Colapso. |
| `tc_freeze` | true | Freeze. |
| `tc_freeze_amount` | 0.72 | Alto. |
| `tc_time` | 0.70 | Muy largo. |
| `tc_feedback` | 0.60 | Cola. |
| `tc_diffusion` | 0.80 | Difusión. |
| `tc_damping` | 0.60 | Oscuro. |
| `tc_pitch_drift` | 0.25 | Deriva. |
| `tc_blur` | 0.65 | Smear. |
| `tc_mix` | 0.40 | Wet. |
| `tc_routing` | 0 Serial | Crossfade. |
| `chain_drive` | 0.04 | Limpio. |
| `chain_tone` | -0.20 | Oscuro. |
| `chain_eq_low_db` | 1.0 | Peso. |
| `chain_eq_high_db` | -3.0 | Damping. |
| `chorus_mix` | 0.0 | Sin chorus. |
| `reverb_mode` | 1 Hall | Hall. |
| `reverb_size` | 0.90 | Enorme. |
| `reverb_decay_s` | 12.0 | Muy largo. |
| `reverb_damping` | 0.70 | Muy oscuro. |
| `reverb_predelay_ms` | 120 | Separación. |
| `reverb_mix` | 0.38 | Espacio. |
| `reverb_width` | 0.85 | Ancho. |
| `limiter_on` | true | Protección. |
| `limiter_ceiling_db` | -1.0 | Techo. |
| `oversample` | 1 2× | Calidad. |
| `quality` | 1 Normal | Perfil. |
| `rng_seed` | 3107 | Reproducible. |
| `resonator_modes` | 8 | Ocho. |
| `smoothing_ms` | 15 | Suave. |
| `phase_random` | 0.35 | Variación. |
| `osc_drift` | 0.08 | Deriva. |
| `macro_*` (6) | 0.5 | Neutros. |

#### 3.4.8 Iron Choir — Hybrid — Collapse

**Intención.** Metal y coro congelado: material inarmónico con formantes y una
cola que no avanza. No es un órgano ni un pad genérico.

**Identidad y capas.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `id_fracture` | 0.70 | Collapse. |
| `id_shatter` | 0.15 | Poco. |
| `id_density` | 0.30 | Moderado. |
| `id_instability` | 0.45 | Jitter. |
| `id_metallic` | 0.70 | Metal. |
| `id_suction` | 0.30 | Leve. |
| `id_tearing` | 0.55 | Desgarro. |
| `id_collapse` | 0.58 | Freeze. |
| `id_evolution` | 0.50 | Neutro. |
| `id_void` | 0.30 | Huecos. |
| `id_resonance` | 0.75 | Cuerpo. |
| `layers.a_shatter` | 0.12 | A. |
| `layers.b_tearing` | 0.65 | B. |
| `layers.c_suction` | 0.30 | C. |
| `layers.d_disintegration` | 0.70 | D. |
| `layers.e_impact_silence` | 0.35 | E. |

**Motores y valores.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `master_gain` | -8.9 | Ganancia calibrada R10. |
| `master_width` | 1.05 | Ancho. |
| `voice_mode` | 0 Poly | Acordes. |
| `voice_count` | 16 | Polifonía. |
| `glide_ms` | 25 | Suave. |
| `key_track` | 0.55 | Estable. |
| `velocity_sens` | 0.55 | Media. |
| `aftertouch_collapse` | 0.20 | Leve. |
| `modwheel_collapse` | 0.25 | Leve. |
| `df_level` | 0.55 | Soporte. |
| `df_wave` | 0 Saw | Base. |
| `df_fracture` | 0.35 | Textura. |
| `df_fold` | 0.30 | Fold. |
| `df_detune` | 9 ct | Ancho. |
| `df_sub_level` | 0.20 | Peso. |
| `df_noise_level` | 0.05 | Aire. |
| `df_drive` | 0.25 | Saturación. |
| `cr_level` | 0.70 | Cuerpo. |
| `cr_material` | 2 Metal | Metal. |
| `cr_decay_s` | 5.5 | Largo. |
| `cr_damping` | 0.45 | Medio. |
| `cr_brightness` | 0.55 | Medio. |
| `cr_inharmonic` | 0.60 | Inarmónico. |
| `cr_excitation` | 0.75 | Excitación. |
| `cr_bow` | 0.40 | Arco. |
| `cr_stretch` | 1.15 | Estirado. |
| `cr_spread` | 0.80 | Ancho. |
| `cr_resonance` | 0.75 | Q alto. |
| `ca_on` | true | Voz. |
| `ca_level` | 0.48 | Presente. |
| `ca_detune` | 16 ct | Coro. |
| `ca_voices` | 3 | Tres. |
| `ca_formant` | 0.60 | Formante. |
| `ca_air` | 0.50 | Aire. |
| `ca_noise` | 0.18 | Poco. |
| `ca_evolution` | 0.25 | Deriva. |
| `ca_spread` | 0.80 | Ancho. |
| `ca_choir` | 0.75 | Coro. |
| `ca_octave_mix` | 0.10 | Octava. |
| `pt_level` | 0.40 | Ataque. |
| `pt_character` | 2 Bow | Arco. |
| `pt_decay_ms` | 600 | Largo. |
| `pt_random` | 0.18 | Variación. |
| `pt_resonator_send` | 0.80 | Alimenta CR. |
| `tm_rate_hz` | 0.35 | Lento. |
| `tm_sync` | true | Sync. |
| `tm_division` | 2 1/4 | Lento. |
| `tm_shape` | 1 Triangle | Suave. |
| `tm_pitch_depth` | 0.08 | Leve. |
| `tm_cutoff_depth` | 0.18 | Leve. |
| `tm_chaos` | 0.12 | Bajo. |
| `tm_step_count` | 16 | Dieciséis. |
| `tm_step_smooth` | 0.45 | Suave. |
| `tm2_rate_hz` | 0.06 | Deriva. |
| `tm2_depth` | 0.25 | Deriva. |
| `tc_amount` | 0.58 | Colapso. |
| `tc_freeze` | true | Freeze. |
| `tc_freeze_amount` | 0.55 | Medio. |
| `tc_time` | 0.50 | Delay. |
| `tc_feedback` | 0.55 | Cola. |
| `tc_diffusion` | 0.65 | Difusión. |
| `tc_damping` | 0.50 | Medio. |
| `tc_pitch_drift` | 0.30 | Deriva. |
| `tc_blur` | 0.50 | Smear. |
| `tc_mix` | 0.38 | Wet. |
| `tc_routing` | 1 Send | Paralelo. |
| `chain_drive` | 0.14 | Color. |
| `chain_tone` | -0.05 | Cálido. |
| `chain_eq_mid_db` | 1.0 | Cuerpo. |
| `chain_eq_high_db` | -1.0 | Damping. |
| `chorus_mix` | 0.25 | Coro. |
| `reverb_mode` | 1 Hall | Hall. |
| `reverb_size` | 0.70 | Grande. |
| `reverb_decay_s` | 6.5 | Largo. |
| `reverb_damping` | 0.50 | Medio. |
| `reverb_predelay_ms` | 70 | Separación. |
| `reverb_mix` | 0.32 | Espacio. |
| `reverb_width` | 0.95 | Ancho. |
| `limiter_on` | true | Protección. |
| `limiter_ceiling_db` | -1.0 | Techo. |
| `oversample` | 1 2× | Calidad. |
| `quality` | 1 Normal | Perfil. |
| `rng_seed` | 3108 | Reproducible. |
| `resonator_modes` | 12 | Doce. |
| `smoothing_ms` | 10 | Suave. |
| `phase_random` | 0.35 | Variación. |
| `osc_drift` | 0.12 | Deriva. |
| `macro_*` (6) | 0.5 | Neutros. |

#### 3.4.9 Collapse Cascade — Drone — Collapse

**Intención.** Pérdida de tiempo por acumulación: densidad que acelera, freeze,
caída de centro y recuperación. No es un loop ni una pared.

**Identidad y capas.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `id_fracture` | 0.80 | Collapse. |
| `id_shatter` | 0.45 | Pulsos. |
| `id_density` | 0.78 | Denso. |
| `id_instability` | 0.62 | Muy inestable. |
| `id_metallic` | 0.55 | Metal. |
| `id_suction` | 0.60 | Succión. |
| `id_tearing` | 0.50 | Desgarro. |
| `id_collapse` | 0.82 | Freeze. |
| `id_evolution` | 0.70 | Deriva. |
| `id_void` | 0.35 | Huecos. |
| `id_resonance` | 0.60 | Cuerpo. |
| `layers.a_shatter` | 0.18 | A mínimo; el colapso viene de C/D/E. |
| `layers.b_tearing` | 0.55 | B. |
| `layers.c_suction` | 0.65 | C. |
| `layers.d_disintegration` | 0.60 | D. |
| `layers.e_impact_silence` | 0.45 | E. |

**Motores y valores.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `master_gain` | -3.4 | Ganancia calibrada R10. |
| `master_width` | 1.0 | Centrado. |
| `voice_mode` | 0 Poly | Acordes. |
| `voice_count` | 16 | Polifonía. |
| `glide_ms` | 10 | Corto. |
| `key_track` | 0.50 | Neutro. |
| `velocity_sens` | 0.65 | Expresivo. |
| `aftertouch_collapse` | 0.50 | Muy expresivo. |
| `modwheel_collapse` | 0.55 | Muy expresivo. |
| `df_level` | 0.60 | Fuente. |
| `df_wave` | 5 Fractured | Roto. |
| `df_fracture` | 0.55 | Discontinuidad. |
| `df_fold` | 0.35 | Fold. |
| `df_detune` | 12 ct | Ancho. |
| `df_sub_level` | 0.40 | Peso. |
| `df_noise_level` | 0.12 | Aire. |
| `df_drive` | 0.30 | Saturación. |
| `cr_level` | 0.58 | Cuerpo. |
| `cr_material` | 2 Metal | Metal. |
| `cr_decay_s` | 3.5 | Medio. |
| `cr_damping` | 0.45 | Medio. |
| `cr_brightness` | 0.50 | Medio. |
| `cr_inharmonic` | 0.55 | Inarmónico. |
| `cr_spread` | 0.75 | Ancho. |
| `cr_resonance` | 0.60 | Q. |
| `ca_on` | true | Textura. |
| `ca_level` | 0.30 | Media. |
| `ca_detune` | 20 ct | Ancho. |
| `ca_voices` | 3 | Tres. |
| `ca_formant` | 0.45 | Media. |
| `ca_air` | 0.55 | Aire. |
| `ca_noise` | 0.30 | Ruido. |
| `ca_evolution` | 0.35 | Deriva. |
| `ca_spread` | 0.85 | Ancho. |
| `pt_level` | 0.52 | Ataque. |
| `pt_character` | 4 Shatter | Fragmentos. |
| `pt_decay_ms` | 220 | Medio. |
| `pt_random` | 0.30 | Variación. |
| `pt_resonator_send` | 0.85 | Alimenta CR. |
| `tm_rate_hz` | 0.80 | Rápido. |
| `tm_sync` | true | Sync. |
| `tm_division` | 4 1/16 | Referencia. |
| `tm_shape` | 5 Random | Sin grilla. |
| `tm_pitch_depth` | 0.15 | Leve. |
| `tm_cutoff_depth` | 0.25 | Filtro. |
| `tm_chaos` | 0.35 | Alto. |
| `tm_step_count` | 16 | Dieciséis. |
| `tm_step_smooth` | 0.25 | Poco. |
| `tm2_rate_hz` | 0.08 | Deriva. |
| `tm2_depth` | 0.30 | Deriva. |
| `tc_amount` | 0.82 | Muy alto. |
| `tc_freeze` | false | Sin freeze fijo. |
| `tc_freeze_amount` | 0.60 | Parcial. |
| `tc_time` | 0.65 | Largo. |
| `tc_feedback` | 0.62 | Alta. |
| `tc_diffusion` | 0.78 | Alta. |
| `tc_damping` | 0.50 | Medio. |
| `tc_pitch_drift` | 0.55 | Caída. |
| `tc_blur` | 0.70 | Smear. |
| `tc_mix` | 0.45 | Wet. |
| `tc_routing` | 0 Serial | Crossfade. |
| `chain_drive` | 0.18 | Color. |
| `chain_tone` | 0.0 | Neutro. |
| `chain_eq_high_db` | -1.5 | Damping. |
| `chorus_mix` | 0.10 | Poco. |
| `reverb_mode` | 1 Hall | Hall. |
| `reverb_size` | 0.80 | Grande. |
| `reverb_decay_s` | 7.0 | Largo. |
| `reverb_damping` | 0.55 | Medio. |
| `reverb_predelay_ms` | 70 | Separación. |
| `reverb_mix` | 0.32 | Espacio. |
| `limiter_on` | true | Protección. |
| `limiter_ceiling_db` | -1.0 | Techo. |
| `oversample` | 1 2× | Calidad. |
| `quality` | 1 Normal | Perfil. |
| `rng_seed` | 3109 | Reproducible. |
| `resonator_modes` | 12 | Doce. |
| `smoothing_ms` | 10 | Suave. |
| `phase_random` | 0.40 | Variación. |
| `osc_drift` | 0.12 | Deriva. |
| `macro_*` (6) | 0.5 | Neutros. |

#### 3.4.10 Last Transmission — Noir — Void

**Intención.** Textura escasa y final: madera, aire y silencio activo. El oyente
completa lo que falta; no hay épica.

**Identidad y capas.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `id_fracture` | 0.90 | Void. |
| `id_shatter` | 0.10 | Casi nada. |
| `id_density` | 0.16 | Muy escaso. |
| `id_instability` | 0.35 | Bajo. |
| `id_metallic` | 0.30 | Poco. |
| `id_suction` | 0.20 | Leve. |
| `id_tearing` | 0.18 | Leve. |
| `id_collapse` | 0.40 | Freeze parcial. |
| `id_evolution` | 0.30 | Deriva. |
| `id_void` | 0.70 | Vacío. |
| `id_resonance` | 0.40 | Seco. |
| `layers.a_shatter` | 0.05 | A. |
| `layers.b_tearing` | 0.15 | B. |
| `layers.c_suction` | 0.12 | C. |
| `layers.d_disintegration` | 0.55 | D. |
| `layers.e_impact_silence` | 0.75 | E. |

**Motores y valores.**

| ID | Valor | Comentario |
| --- | ---: | --- |
| `master_gain` | 4.1 | Ganancia calibrada R10. |
| `master_width` | 0.92 | Casi mono. |
| `voice_mode` | 0 Poly | Acordes. |
| `voice_count` | 16 | Polifonía. |
| `glide_ms` | 40 | Suave. |
| `key_track` | 0.50 | Neutro. |
| `velocity_sens` | 0.40 | Suave. |
| `aftertouch_collapse` | 0.08 | Leve. |
| `modwheel_collapse` | 0.08 | Leve. |
| `df_level` | 0.38 | Sombra. |
| `df_wave` | 3 Triangle | Suave. |
| `df_fracture` | 0.12 | Casi limpio. |
| `df_fold` | 0.0 | Sin fold. |
| `df_detune` | 4 ct | Estrecho. |
| `df_sub_level` | 0.12 | Poco. |
| `df_noise_level` | 0.05 | Aire. |
| `df_noise_color` | 1 Pink | Suave. |
| `df_drive` | 0.08 | Limpio. |
| `cr_level` | 0.38 | Cuerpo. |
| `cr_material` | 3 Wood | Madera. |
| `cr_decay_s` | 5.0 | Cola. |
| `cr_damping` | 0.58 | Oscuro. |
| `cr_brightness` | 0.28 | Bajo. |
| `cr_inharmonic` | 0.30 | Madera. |
| `cr_bow` | 0.25 | Poco arco. |
| `cr_spread` | 0.50 | Estrecho. |
| `cr_resonance` | 0.45 | Q. |
| `ca_on` | true | Aire. |
| `ca_level` | 0.40 | Presente. |
| `ca_detune` | 14 ct | Suave. |
| `ca_voices` | 2 | Dos. |
| `ca_formant` | 0.30 | Oscuro. |
| `ca_air` | 0.45 | Aire. |
| `ca_noise` | 0.22 | Poco. |
| `ca_evolution` | 0.15 | Deriva. |
| `ca_spread` | 0.60 | Medio. |
| `ca_choir` | 0.35 | Coro. |
| `pt_level` | 0.20 | Casi nada. |
| `pt_character` | 3 Breath | Aire. |
| `pt_decay_ms` | 550 | Largo. |
| `pt_random` | 0.15 | Variación. |
| `pt_resonator_send` | 0.60 | Alimenta CR. |
| `tm_rate_hz` | 0.15 | Muy lento. |
| `tm_sync` | false | Free-run. |
| `tm_shape` | 1 Triangle | Suave. |
| `tm_pitch_depth` | 0.03 | Leve. |
| `tm_cutoff_depth` | 0.08 | Leve. |
| `tm_chaos` | 0.05 | Bajo. |
| `tm_step_count` | 8 | Ocho. |
| `tm_step_smooth` | 0.60 | Suave. |
| `tm2_rate_hz` | 0.04 | Deriva. |
| `tm2_depth` | 0.18 | Deriva. |
| `tc_amount` | 0.40 | Colapso. |
| `tc_freeze` | false | Sin freeze. |
| `tc_time` | 0.45 | Delay. |
| `tc_feedback` | 0.45 | Cola. |
| `tc_diffusion` | 0.65 | Difusión. |
| `tc_damping` | 0.60 | Oscuro. |
| `tc_blur` | 0.45 | Smear. |
| `tc_mix` | 0.30 | Wet. |
| `tc_routing` | 1 Send | Paralelo. |
| `chain_drive` | 0.05 | Limpio. |
| `chain_tone` | -0.12 | Oscuro. |
| `chain_eq_high_db` | -2.0 | Damping. |
| `chorus_mix` | 0.05 | Casi nada. |
| `reverb_mode` | 1 Hall | Hall. |
| `reverb_size` | 0.80 | Grande. |
| `reverb_decay_s` | 8.0 | Largo. |
| `reverb_damping` | 0.65 | Oscuro. |
| `reverb_predelay_ms` | 100 | Separación. |
| `reverb_mix` | 0.36 | Espacio. |
| `reverb_width` | 0.85 | Ancho. |
| `limiter_on` | true | Protección. |
| `limiter_ceiling_db` | -1.0 | Techo. |
| `oversample` | 1 2× | Calidad. |
| `quality` | 1 Normal | Perfil. |
| `rng_seed` | 3110 | Reproducible. |
| `resonator_modes` | 8 | Ocho. |
| `smoothing_ms` | 15 | Suave. |
| `phase_random` | 0.30 | Variación. |
| `osc_drift` | 0.08 | Deriva. |
| `macro_*` (6) | 0.5 | Neutros. |

---

## 4. Init, identidad y mapeos

### 4.1 Preset `Init`

`Init` es el estado de fábrica `FractureParams::default()`:

- 133 defaults de §7;
- `id_density = 0.50`; el resto de `id_* = 0.00`;
- los seis macros legacy en `0.5`;
- `layers` A–E en 0.00;
- `stage_hint = "instability"` como metadata, sin activar el scheduler.

`Init` no cuenta como uno de los 10 presets del core. Se ofrece como “Init” /
“Reset to factory”. Si el usuario lo guarda, usa `category: "Hybrid"` y
`tags: ["init","factory"]`.

Valores neutros clave de `Init`:

| ID | Valor | Por qué es neutro |
| --- | ---: | --- |
| `master_gain` | -6.0 dB | Headroom estándar. |
| `master_width` | 1.0 | Sin ensanche artificial. |
| `limiter_on` | true | Protección. |
| `limiter_ceiling_db` | -1.0 dB | Techo. |
| `voice_mode` | 0 Poly | Comportamiento base. |
| `voice_count` | 16 | Polifonía completa. |
| `glide_ms` | 0 | Sin glide. |
| `df_pitch`, `df_fine` | 0, 0 | Sin desafinación. |
| `cr_pitch`, `ca_pitch` | 0, 0 | Sin transposición. |
| `df_sub_level` | 0.0 | Sin sub. |
| `df_noise_level` | 0.0 | Sin ruido. |
| `ca_choir` | 0.0 | Sin coro. |
| `cr_bow` | 0.0 | Sin arco. |
| `tc_freeze` | false | Sin freeze. |
| `tc_amount` | 0.25 | Colapso suave. |
| `reverb_mix` | 0.30 | Espacio moderado. |
| `id_fracture` … `id_resonance` | 0 excepto `id_density` | Bypass de identidad. |
| `macro_*` | 0.5 | Neutros. |

### 4.2 Mapeo de los 11 controles

Fórmulas conceptuales; el DSP las implementa con clamp y smoothing.

| Control | Mapeo | Rango efectivo |
| --- | --- | --- |
| `id_fracture` | `stage_target = clamp(x, 0, 1)`; presencia A/B/C; `λ_stage`; tilt; `p_reset` | 0..1 |
| `id_shatter` | `K = 1 + floor(6·x·u)`; ganancia A; `p_burst`; varianza de duración | 1–7 pulsos |
| `id_density` | `λ = λ_stage · 2^(2·(x−0.5))`; `λ = clamp(λ, 0.5, 32)` | 0.5–32 ev/s |
| `id_instability` | `σ = 0.18 + 0.65·x`; `p_reset = 0.03 + 0.55·x`; drift C1–C4 | σ 0.18–0.83 |
| `id_metallic` | mezcla de material; `cr_inharmonic`; ganancia B; índice PM; tilt 2–8 kHz | 0..1 |
| `id_suction` | nivel C; rise; profundidad de sub drop; width target; ducking previo | 0..1 |
| `id_tearing` | índice PM; profundidad de reset; ganancia 2–8 kHz; pitch no lineal | 0..1 |
| `id_collapse` | `tc_amount`; `tc_freeze`; `tc_time`; feedback; blur; capa D; centro | 0..1 |
| `id_evolution` | velocidad de etapa; drift D; movimiento de centro; `p_transition` | 0..1 |
| `id_void` | `p_silence`; duración de silencio; ducking A/B/C; reverb mix; corte high-mid | 0..1 |
| `id_resonance` | `cr_level`; `cr_decay_s`; `cr_brightness`; `cr_excitation`; B/D | 0..1 |

Curvas de referencia:

```text
σ            = 0.18 + 0.65 · id_instability
p_reset      = 0.03 + 0.55 · id_instability
λ            = λ_stage · 2^(2 · (id_density − 0.5))
p_gap        = 0.05 + 0.55 · id_void + 0.20 · id_instability
p_silence    = 0.02 + 0.40 · id_void
silence_ms   = 40 + 560 · id_void · u
pitch_drop   = 0.2 + 0.8 · id_suction
width_peak   = 1.0 − 0.95 · id_suction
```

### 4.3 Macros legacy: offsets, no reemplazos

Los seis macros existentes se conservan como offsets de performance y
compatibilidad. No reemplazan los `id_*` ni el valor base.

```text
d = (macro − 0.5) · 2          // [-1, +1]
macro en 0.5 => d = 0          // neutro
```

| Macro | Primario | Secundarios |
| --- | --- | --- |
| `macro_fracture` | `df_level += 1.0·d` | `df_fracture += 0.6·d`; `df_fold += 0.5·d` |
| `macro_resonance` | `cr_level += 1.0·d` | `cr_excitation += 0.5·d`; `cr_decay_s *= 2^(1.5·d)` |
| `macro_atmosphere` | `ca_level += 1.0·d` | `ca_air += 0.5·d`; `ca_evolution += 0.4·d` |
| `macro_collapse` | `tc_amount += 1.0·d` | `tc_feedback += 0.35·d`; `tc_blur += 0.5·d` |
| `macro_motion` | `tm_cutoff_depth += 0.5·d` | `tm_pitch_depth += 0.5·d`; `tm_chaos += 0.35·d`; `tm_rate_hz *= 2^(2·d)` |
| `macro_tone` | `chain_tone += 1.0·d` | `chain_eq_high_db += 6.0·d`; `reverb_damping −= 0.4·d`; `df_drive += 0.3·d` |

Orden determinista: valores base → macros legacy → `id_*` → TM → AT/MW. Todo se
clampea al rango del contrato; NaN/Inf prohibidos.

### 4.4 Coherencia de capas y silencio

`layers` es una proyección de `id_*`, `stage_hint` y los motores. El validador
recalcula la presencia esperada y rechaza desviaciones mayores a 0.10.

| Etapa | A | B | C | D | E |
| --- | ---: | ---: | ---: | ---: | ---: |
| Instability | 0.15 | 0.10 | 0.05 | 0.05 | 0.00 |
| Temporal Distortion | 0.35 | 0.30 | 0.15 | 0.15 | 0.05 |
| Fracture | 0.55 | 0.75 | 0.45 | 0.25 | 0.30 |
| Collapse | 0.35 | 0.55 | 0.85 | 0.70 | 0.65 |
| Void | 0.05 | 0.10 | 0.20 | 0.45 | 1.00 |

Reglas:

1. Máximo 3 capas con presencia ≥ 0.50; al menos una ≤ 0.20.
2. Si `id_void ≥ 0.60`, E ≥ 0.50 y la reverb debe duckearse o cortarse.
3. Si `id_suction ≥ 0.50`, C ≥ 0.50 y debe existir destino E (impacto o
   silencio) con E ≥ 0.20.
4. Si `id_collapse ≥ 0.60`, D ≥ 0.40 y `tc_freeze`/`tc_blur` deben tener
   recuperación.
5. Si `id_metallic ≥ 0.60`, B ≥ 0.55 y `cr_material` debe ser Glass, Metal o
   Stone.
6. Si `id_shatter ≥ 0.60`, A ≥ 0.55 y `id_density` no puede ser < 0.20.
7. Si `id_fracture = 0`, todas las capas A–E deben ser 0.00 y los `id_*` (salvo
   `id_density`) deben ser 0.00; es el path de compatibilidad v0.2.1.

---

## 5. Validación

### 5.1 Objetivo y herramientas

Dos capas:

1. **Contrato Rust**: `parameter_contract.rs` falla si el conteo, la unicidad,
   tipos, rangos, defaults o el orden cambian.
2. **Validador de presets**: `presets/validate.py` lee el banco, el manifiesto y
   los renders offline.

Comando objetivo (no implementado aquí):

```bash
python3 presets/validate.py \
  --bank presets/presets.json \
  --manifest target/parameter_manifest.json \
  --render-dir /tmp/fracture-identity-renders \
  --report /tmp/fracture-preset-report.json
```

Salidas: `0` válido; `1` error de schema/contrato/rango/coherencia/audio; `2`
error de infraestructura. El reporte incluye `status`, `bank_hash`,
`manifest_hash`, `presets`, `errors`, `warnings`, `coverage`, `layers`,
`silence`, `renders`, `macro_clamps`, `contrast`.

### 5.2 Validación de schema v2

| Código | Regla | Severidad |
| --- | --- | --- |
| `SCH-001` | `schema` exacto `klyntone.fracture.presets`. | Error |
| `SCH-002` | `version` entero `2`. | Error |
| `SCH-003` | `identity_version` entero `1`. | Error |
| `SCH-004` | `engine` string no vacío y compatible. | Error |
| `SCH-005` | `value_format` exacto `native`. | Error |
| `SCH-006` | `categories` exactamente las 8, sin duplicados. | Error |
| `SCH-007` | `presets` es array; core exactamente 10. | Error |
| `SCH-008` | `name` único, 1–48 chars, sin espacios extremos. | Error |
| `SCH-009` | `description` 1–160 chars. | Error |
| `SCH-010` | `tags` 1–8 slugs, sin duplicados. | Error |
| `SCH-011` | `category` en la lista. | Error |
| `SCH-012` | `stage_hint` en el enum de §1.3. | Error |
| `SCH-013` | `author` opcional, 1–64 chars. | Error si presente inválido |
| `SCH-014` | `macros` solo si existe; 6 claves exactas. | Error |
| `SCH-015` | `identity` exactamente 11 claves `id_*`. | Error |
| `SCH-016` | `layers` exactamente 5 claves A–E. | Error |
| `SCH-017` | Sin claves duplicadas en JSON. | Error |
| `SCH-018` | Sin archivos de audio/samples en `presets/`. | Error |
| `SCH-019` | Sin `include_bytes!` de audio ni rutas externas. | Error |

### 5.3 Cobertura de los 144 IDs

El manifiesto se agrupa exactamente así:

| Grupo | IDs | Conteo |
| --- | --- | ---: |
| Main + Performance | `master_gain` … `macro_tone` | 21 |
| Digital Fracture | `df_on` … `df_drive` | 15 |
| Cinematic Resonance | `cr_on` … `cr_key_track` | 14 |
| Cosmic Atmosphere | `ca_on` … `ca_phase` | 13 |
| Procedural Transient | `pt_on` … `pt_direct_send` | 9 |
| Temporal Modulation | `tm_on` … `tm2_depth` | 18 |
| Temporal Collapse | `tc_on` … `tc_routing` | 15 |
| Chain | `chain_drive` … `reverb_width` | 17 |
| Advanced | `oversample` … `osc_drift` | 11 |
| Identity | `id_fracture` … `id_resonance` | 11 |
| **Total** |  | **144** |

Reglas:

- `set(values) == set(manifest)` para cada preset de fábrica.
- La unión de IDs explícitos del banco es exactamente 144.
- No hay IDs extra, alias, IDs normalizados ni IDs nuevos.
- Cada ID aparece una sola vez por preset.
- `Init` resuelve los 144 defaults; no se cuenta como preset del core.
- El orden del contrato es: 133 existentes + 11 `id_*` al final.

### 5.4 Tipos, rangos y defaults

| Código | Regla | Severidad |
| --- | --- | --- |
| `PAR-001` | `F32` es número finito. | Error |
| `PAR-002` | `I32` es entero; enums en dominio. | Error |
| `PAR-003` | `Bool` es booleano. | Error |
| `PAR-004` | Valor dentro de `[min, max]` inclusivo. | Error |
| `PAR-005` | Default de `Init` coincide con §7 y §2.4. | Error |
| `PAR-006` | `tc_feedback <= 0.95`. | Error |
| `PAR-007` | `df_pulse_width` en 0.05..0.95. | Error |
| `PAR-008` | `cr_stretch` en 0.5..2.0. | Error |
| `PAR-009` | `resonator_modes` en 4..16. | Error |
| `PAR-010` | `midi_channel` en 0..16. | Error |
| `PAR-011` | `NaN`/`Inf`/`null`/string en `values` rechazados. | Error |
| `PAR-012` | Precisión estable: máximo 6 decimales al serializar. | Warning |
| `PAR-013` | Los 11 `id_*` son F32 0..1; `id_density` default 0.50. | Error |

### 5.5 Duplicados y ambigüedad

| Código | Regla | Severidad |
| --- | --- | --- |
| `DUP-001` | Dos presets con el mismo `name`. | Error |
| `DUP-002` | Dos presets con valores resueltos idénticos. | Error |
| `DUP-003` | Dos presets con > 95 % de valores no-default iguales y mismo engine mask. | Warning |
| `DUP-004` | `tags` duplicados dentro de un preset. | Error |
| `DUP-005` | `macros` no coincide con `values`. | Error |
| `DUP-006` | Clave de `values` repetida. | Error |
| `DUP-007` | `identity` no coincide con `values`. | Error |
| `DUP-008` | `layers` fuera de tolerancia de §4.4. | Error |
| `DUP-009` | Descripciones idénticas o casi idénticas. | Warning |

### 5.6 Coherencia de identidad, capas y silencio

| Código | Regla | Severidad |
| --- | --- | --- |
| `COH-001` | `id_fracture = 0` exige `id_shatter = id_metallic = id_suction = id_tearing = id_collapse = id_evolution = id_void = id_resonance = 0` y capas A–E en 0. | Error |
| `COH-002` | `id_fracture > 0` exige al menos una capa ≥ 0.15. | Error |
| `COH-003` | `id_void ≥ 0.60` exige E ≥ 0.50 y `reverb_mix ≤ 0.45`. | Error |
| `COH-004` | `id_suction ≥ 0.50` exige C ≥ 0.50 y E ≥ 0.20. | Error |
| `COH-005` | `id_collapse ≥ 0.60` exige D ≥ 0.40 y recuperación (`tc_freeze = false` o `tc_freeze_amount ≤ 0.75`). | Error |
| `COH-006` | `id_metallic ≥ 0.60` exige material Glass/Metal/Stone y `cr_inharmonic ≥ 0.45`. | Error |
| `COH-007` | `id_tearing ≥ 0.70` exige `chain_eq_high_db ≤ -1.0` y `cr_damping ≥ 0.35`. | Error |
| `COH-008` | `id_shatter ≥ 0.60` exige `id_density ≥ 0.20` e `id_instability ≥ 0.25`. | Error |
| `COH-009` | `id_density ≥ 0.85` exige `id_instability ≥ 0.45` para evitar machine-gun. | Warning |
| `COH-010` | `df_sub_level ≥ 0.70` exige `df_sub_octave` explícito y `master_gain ≤ -7`. | Error |
| `COH-011` | `tc_amount ≥ 0.80` exige `tc_damping ≥ 0.40` y `tc_feedback ≤ 0.80`. | Error |
| `COH-012` | `tc_freeze = true` exige `tc_freeze_amount ≥ 0.50` y `tc_mix ≥ 0.30`. | Error |
| `COH-013` | `tc_freeze = true` y `tc_amount ≥ 0.80` es error salvo freeze parcial (`tc_freeze_amount ≤ 0.50`). | Error |
| `COH-014` | `cr_inharmonic ≥ 0.60` exige material Glass/Metal/Stone y `cr_damping ≥ 0.25`. | Error |
| `COH-015` | `df_fold ≥ 0.5` exige `df_drive ≤ 0.6` y `master_gain ≤ -6`. | Error |
| `COH-016` | `reverb_mix ≥ 0.45` exige `reverb_damping ≥ 0.50` y `reverb_decay_s ≤ 12`. | Error |
| `COH-017` | `tm_chaos ≥ 0.30` exige `tm_step_smooth ≥ 0.20` y `tm_per_voice = true`. | Error |
| `COH-018` | `pt_character = 4 Shatter` exige `pt_random ≤ 0.35` y `pt_level ≤ 0.65`. | Error |
| `COH-019` | `ca_choir ≥ 0.80` exige `ca_formant ≥ 0.20` y `ca_voices ≥ 2`. | Error |
| `COH-020` | `voice_mode = 2 Legato` exige `glide_ms > 0` y `voice_count = 1`. | Error |
| `COH-021` | `tc_pulse_depth > 0` exige `tc_pulse_division` explícito; en identidad se prefiere 0. | Error/Warning |
| `COH-022` | `reverb_mode = 2 Gated` exige `reverb_decay_s ≤ 4` y `tc_freeze = false`. | Error |
| `COH-023` | `master_gain > -3` exige `limiter_on = true`. | Error |
| `COH-024` | `id_*` fuera de 0.5 en fábrica exige justificación y render de extremos. | Warning |
| `COH-025` | Un preset con `id_void ≥ 0.40` debe declarar silencio esperado 5–30 % del gesto. | Warning |

### 5.7 Validación de macros y extremos

Para cada preset, el validador evalúa los macros legacy y cada `id_*` en
`0, 0.25, 0.5, 0.75, 1` y calcula los valores efectivos.

| Código | Regla | Severidad |
| --- | --- | --- |
| `MAC-001` | Los 6 macros y los 11 `id_*` están en 0..1. | Error |
| `MAC-002` | `macros` coincide con `values` si existe. | Error |
| `MAC-003` | Valores efectivos post-clamp finitos y dentro de rango. | Error |
| `MAC-004` | `tc_feedback_eff <= 0.95`. | Error |
| `MAC-005` | Sin NaN/Inf en ningún punto del barrido. | Error |
| `MAC-006` | Clamps registrados; más de 3 clamps simultáneos es warning. | Warning |
| `MAC-007` | Salto audible > 3 dB entre bloques durante un barrido. | Error |
| `MAC-008` | `id_fracture = 0` con cualquier `id_*` no default es error. | Error |
| `MAC-009` | `id_collapse` con freeze no desestabiliza el feedback. | Error |

### 5.8 Validación de audio (sin audio embebido)

Cada preset se renderiza offline con R1–R6 a 48 kHz, 2×, 16 voces, semilla fija.
Se repite a 44.1 y 96 kHz para sample-rate independence.

| Código | Regla | Severidad |
| --- | --- | --- |
| `AUD-001` | Sin NaN/Inf en ninguna muestra. | Error |
| `AUD-002` | True peak ≤ -0.8 dBTP. | Error |
| `AUD-003` | Sin DC > 0.001 tras 1 s. | Error |
| `AUD-004` | Sin denormals en el estado. | Error |
| `AUD-005` | Cola cae a -90 dBFS dentro de `max(reverb_decay, cr_decay) + 2 s`. | Error |
| `AUD-006` | Sin click de carga/cambio > -30 dBFS. | Error |
| `AUD-007` | CPU peor caso ≤ 60 % de un núcleo a 48 kHz/2×, 16 voces. | Error |
| `AUD-008` | `id_fracture = 0` reproduce v0.2.1 con diferencia ≤ -60 dBFS. | Error |
| `AUD-009` | Freeze sin DC ni crecimiento indefinido. | Error |
| `AUD-010` | Sin transporte usa 120 BPM, sin crash. | Error |
| `AUD-011` | Un preset no puede depender de archivos de audio externos. | Error |

### 5.9 Determinismo

| Código | Regla | Severidad |
| --- | --- | --- |
| `DET-001` | Dos renders con mismo seed/estado/MIDI son bit-identical. | Error |
| `DET-002` | Sin `rand()` de pared, `Instant::now`, orden de hash no determinista. | Error |
| `DET-003` | A 44.1/48/96 kHz, pitch ±1 cent y decay ±2 %. | Error |
| `DET-004` | Descriptores espectrales entre sample rates ±5 %. | Warning |
| `DET-005` | Cambiar `quality` no cambia el preset guardado; solo el render. | Error |

### 5.10 CI y bloqueo de release

1. `cargo test --test parameter_contract` → 144 IDs, grupos, rangos, defaults.
2. `python3 presets/validate.py` → schema v2, cobertura 144, duplicados,
   coherencia de capas/silencio, macros.
3. Render offline R1–R6 → audio, peak, NaN, tail, CPU.
4. Contraste perceptual → matriz de distancia.
5. Reporte firmado con `bank_hash` y `manifest_hash`.

Sin los cinco pasos en verde, el banco no se empaqueta.

---

## 6. Recetas de los 6 estímulos de render

Estas recetas traducen la identidad a **qué parámetros producen qué**. No son
presets adicionales: son los estímulos R1–R6 del plan de pruebas y la base del
preset de firma.

### 6.1 Mapa general

| Estímulo | Objetivo perceptual | Capas | Receta fuente (sound design reference) | Parámetros que lo hacen |
| --- | --- | --- | --- | --- |
| **R1 Shatter** | Micro-stutter irregular, vidrio/hielo, sin machine-gun | A | A1 Ice splinter, A2 Static discharge | `id_shatter`, `id_density`, `id_instability`, `pt_character=4`, `pt_random`, `df_fracture` |
| **R2 Tearing** | Metal que se dobla y se rompe; pitch inestable | B | B1 Torn steel, B2 Strained glass | `id_metallic`, `id_tearing`, `cr_material`, `cr_inharmonic`, `df_fold`, `chain_drive` |
| **R3 Suction** | El aire se va, el suelo se abre; sub drop | C | C1 Gravity well, C2 Reverse inhale | `id_suction`, `id_collapse`, `df_sub_level`, `df_sub_octave`, `tc_time`, `tc_pitch_drift`, `reverb_predelay_ms`, `master_width` |
| **R4 Disintegration** | Polvo, freeze, memoria; no reverb | D | D1 Ash cloud, D3 Dust field | `id_collapse`, `id_evolution`, `tc_freeze`, `tc_blur`, `ca_air`, `ca_evolution`, `reverb_decay_s` |
| **R5 Full Fracture** | Rotura completa: A+B+C+D+E en 8 s | A–E | A1 + B1 + C1 + E1 | El preset `Temporal Shatter` completo |
| **R6 Collapse** | Todo cae, se congela y queda el vacío | C/D/E | E1 Event horizon hit, E2 Cut to void | `id_collapse`, `id_void`, `tc_freeze`, `tc_feedback`, `tc_blur`, `reverb_mix` |

Los seis gestos de preset del sound design reference (§8.1–§8.6) se usan como
referencia de **proceso**, no como valores a copiar:

| Gesto de referencia | Qué aporta a R1–R6 | Render que lo cubre |
| --- | --- | --- |
| §8.1 Fractura / rotura temporal | Arco completo A+B+C+D+E | R5 |
| §8.2 Caída lenta hacia un vacío | Sub drop, width, bloom | R3/R4 |
| §8.3 Gravedad invertida | Reverse swell y succión | R3 |
| §8.4 Ceniza después del silencio | Freeze, polvo, silencio | R4/R6 |
| §8.5 Reloj de agujas | Micro-pulsos irregulares | R1 |
| §8.6 Coro en el vacío | Freeze espectral y formantes | R4 |

Ningún nombre, valor ni gesto de esos seis se copia al banco. El banco de §3 es
nuevo; la tabla solo documenta la relación perceptual.

### 6.2 R1 — Shatter

**Intención.** Varias roturas, no un loop. IOI CV 0.35–0.70, densidad 8–18/s,
gaps 8–35 %.

| ID | Valor | Por qué |
| --- | ---: | --- |
| `id_fracture` | 0.50 | Etapa Fracture. |
| `id_shatter` | 0.85 | 4–7 pulsos por burst. |
| `id_density` | 0.65 | ~14 ev/s. |
| `id_instability` | 0.55 | σ ≈ 0.54; CV ≈ 0.58. |
| `id_metallic` | 0.35 | Vidrio, no metal pesado. |
| `id_tearing` | 0.30 | Poco desgarro. |
| `id_collapse` | 0.15 | Sin freeze. |
| `id_void` | 0.18 | Gaps. |
| `pt_character` | 4 Shatter | Micro-fragmentos. |
| `pt_decay_ms` | 60 | Muy corto. |
| `pt_random` | 0.30 | Variación por evento. |
| `df_fracture` | 0.50 | Discontinuidad. |
| `df_fold` | 0.15 | Diente leve. |
| `cr_material` | 1 Glass | Vidrio. |
| `cr_inharmonic` | 0.55 | Inarmónico. |
| `tm_chaos` | 0.25 | Sin periodicidad. |
| `chain_eq_high_db` | -1.0 | Cupo high-mid. |
| `layers.a_shatter` | 0.90 | A domina. |
| `layers.b_tearing` | 0.25 | B apoyo. |
| `layers.c_suction` | 0.05 | C mínimo. |
| `layers.d_disintegration` | 0.10 | D mínimo. |
| `layers.e_impact_silence` | 0.10 | E mínimo. |

**Evitar:** `id_density > 0.85` con `id_instability < 0.40` (machine-gun), eventos
idénticos, 1/16 exacto, high-mid constante.

### 6.3 R2 — Tearing

**Intención.** “Una viga que se dobla y vuelve”. Inharmonicidad > 0.35, crest
6–14 dB, centro 2–8 kHz, sin espejos de bitcrush.

| ID | Valor | Por qué |
| --- | ---: | --- |
| `id_fracture` | 0.55 | Fracture. |
| `id_metallic` | 0.85 | Metal tenso. |
| `id_tearing` | 0.85 | PM y fase altos. |
| `id_shatter` | 0.20 | Poco A. |
| `id_density` | 0.42 | Menos eventos. |
| `id_instability` | 0.45 | Pitch inestable. |
| `id_suction` | 0.15 | Poca C. |
| `id_collapse` | 0.20 | Poco D. |
| `id_void` | 0.08 | Sin huecos grandes. |
| `cr_material` | 2 Metal | Material. |
| `cr_inharmonic` | 0.72 | Muy inarmónico. |
| `cr_decay_s` | 3.0 | Cuerpo. |
| `cr_damping` | 0.35 | Brillante controlado. |
| `cr_stretch` | 1.20 | Parciales estirados. |
| `df_fold` | 0.45 | Fold. |
| `df_drive` | 0.32 | Saturación. |
| `chain_drive` | 0.22 | Color. |
| `chain_eq_high_db` | -1.0 | Cupo. |
| `layers.a_shatter` | 0.20 | A apoyo. |
| `layers.b_tearing` | 0.90 | B domina. |
| `layers.c_suction` | 0.15 | C bajo. |
| `layers.d_disintegration` | 0.20 | D bajo. |
| `layers.e_impact_silence` | 0.10 | E bajo. |

**Evitar:** `df_drive` alto con `df_fold` alto (bitcrush), LFO periódico de
cutoff (wobble), `cr_decay_s` largo con `cr_damping` bajo (fatiga).

### 6.4 R3 — Suction

**Intención.** El pitch baja antes de que suba el nivel; el estéreo se cierra y
el gesto termina en un hueco.

| ID | Valor | Por qué |
| --- | ---: | --- |
| `id_fracture` | 0.62 | Fracture/Collapse. |
| `id_suction` | 0.90 | Implosión. |
| `id_collapse` | 0.55 | Caída. |
| `id_metallic` | 0.35 | Poco metal. |
| `id_tearing` | 0.25 | Leve. |
| `id_void` | 0.40 | Hueco. |
| `df_level` | 0.62 | Sub. |
| `df_sub_level` | 0.88 | Presión. |
| `df_sub_octave` | 1 | Una octava; 55→28 Hz posibles. |
| `df_noise_level` | 0.12 | Aire de succión. |
| `tc_time` | 0.58 | Delay largo. |
| `tc_pitch_drift` | 0.50 | Caída. |
| `tc_diffusion` | 0.70 | Vórtice. |
| `reverb_predelay_ms` | 90 | Separación. |
| `reverb_decay_s` | 7.0 | Espacio. |
| `reverb_mix` | 0.34 | Cola. |
| `master_width` | 0.80 | Se cierra. |
| `layers.a_shatter` | 0.15 | A bajo. |
| `layers.b_tearing` | 0.30 | B bajo. |
| `layers.c_suction` | 0.95 | C domina. |
| `layers.d_disintegration` | 0.35 | D apoyo. |
| `layers.e_impact_silence` | 0.45 | E destino. |

**Evitar:** `id_suction` alto sin E (riser), ruido blanco con fade-in, width que
no se cierra, sub sin armónicos 60–120 Hz.

### 6.5 R4 — Disintegration

**Intención.** Conserva pitch pero pierde ritmo; el freeze no avanza. No es una
reverb larga.

| ID | Valor | Por qué |
| --- | ---: | --- |
| `id_fracture` | 0.78 | Collapse/Void. |
| `id_collapse` | 0.72 | Freeze. |
| `id_evolution` | 0.65 | Evolución. |
| `id_shatter` | 0.10 | Casi nada. |
| `id_density` | 0.22 | Escaso. |
| `id_instability` | 0.40 | Deriva. |
| `id_void` | 0.55 | Espacio. |
| `tc_freeze` | true | Congelar. |
| `tc_freeze_amount` | 0.70 | Alto. |
| `tc_blur` | 0.70 | Smear. |
| `tc_feedback` | 0.55 | Cola. |
| `tc_diffusion` | 0.75 | Difusión. |
| `ca_air` | 0.65 | Aire. |
| `ca_evolution` | 0.30 | Deriva. |
| `ca_noise` | 0.35 | Polvo. |
| `reverb_mode` | 1 Hall | Hall. |
| `reverb_decay_s` | 9.0 | Largo. |
| `reverb_mix` | 0.40 | Espacio. |
| `layers.a_shatter` | 0.08 | A mínimo. |
| `layers.b_tearing` | 0.20 | B bajo. |
| `layers.c_suction` | 0.15 | C bajo. |
| `layers.d_disintegration` | 0.90 | D domina. |
| `layers.e_impact_silence` | 0.65 | E. |

**Evitar:** reverb sin freeze (solo cola), `tc_freeze` sin recuperación, freeze
total sin `tc_freeze_amount` limitado, ruido sin pitch.

### 6.6 R5 — Full Fracture (preset de firma)

**Intención.** Un solo gesto de 8 s que cumple los siete criterios:

1. micro-stutter irregular: IOI CV 0.35–0.70, densidad 8–18/s;
2. tearing metálico: inarmonicidad > 0.35, centro 2–8 kHz;
3. suction: sub 20–60 Hz con caída ≥ 20 %;
4. fragmentación: A+B activos y eventos variables;
5. silencios: 5–30 % del gesto, hold 40–600 ms;
6. desintegración: freeze/grano con fase que cambia;
7. collapse: centro baja mientras el sub sube, con recuperación.

Parámetros: el preset `Temporal Shatter` de §3.4.1. Línea de tiempo:

| Tramo | Comportamiento | Parámetros |
| --- | --- | --- |
| 0–80 ms | Shatter de hielo, 3–4 pulsos | `id_shatter=0.72`, `pt_character=4`, `pt_random=0.25` |
| 80–600 ms | Metal que se tensa; pitch ±3 st | `id_metallic=0.62`, `id_tearing=0.58`, `cr_inharmonic=0.48` |
| 0.6–1.6 s | Sub drop 55→35 Hz; succión | `id_suction=0.35`, `df_sub_level=0.55`, `tc_pitch_drift=0.25` |
| 1.6–2.4 s | Gap 25–40 ms; phase reset | `id_void=0.28`, `id_instability=0.46`, `p_gap` |
| 2.4–3.2 s | Silencio 180 ms; reverb duckeada | `id_void`, E layer, `reverb_mix=0.26` |
| 3.2–6 s | Bloom de polvo; D aparece | `id_collapse=0.42`, `tc_blur=0.35`, `ca_air=0.55` |
| 6–8 s | Cola; el gesto se apaga | `tc_mix=0.28`, `reverb_decay_s=3.8` |

**Escuchar:** “se rompió, cayó y quedó un hueco”. **Evitar:** exceso de clicks,
sub ausente, reverb que llena el silencio, densidad constante.

### 6.7 R6 — Collapse

**Intención.** Todo cae hacia adentro, se congela y deja un vacío con bloom. No
es un riser ni un braam.

| ID | Valor | Por qué |
| --- | ---: | --- |
| `id_fracture` | 0.88 | Collapse/Void. |
| `id_collapse` | 0.90 | Freeze/caída. |
| `id_suction` | 0.70 | Implosión. |
| `id_void` | 0.65 | Silencio. |
| `id_metallic` | 0.50 | Metal. |
| `id_tearing` | 0.45 | Desgarro. |
| `id_density` | 0.55 | Activo antes del corte. |
| `id_instability` | 0.60 | Inestable. |
| `tc_amount` | 0.85 | Colapso. |
| `tc_freeze` | true | Congelar. |
| `tc_freeze_amount` | 0.65 | Parcial. |
| `tc_feedback` | 0.65 | Cola. |
| `tc_blur` | 0.80 | Smear. |
| `tc_pitch_drift` | 0.55 | Caída. |
| `reverb_mix` | 0.35 | Duckeada. |
| `master_width` | 0.95 | Se cierra. |
| `layers.a_shatter` | 0.25 | A. |
| `layers.b_tearing` | 0.50 | B. |
| `layers.c_suction` | 0.85 | C domina. |
| `layers.d_disintegration` | 0.75 | D. |
| `layers.e_impact_silence` | 0.80 | E domina. |

**Evitar:** freeze sin recuperación, reverb constante durante el hold, nuevos
ataques brillantes en Collapse, sub que no baja de pitch.

---

## 7. Criterios de aceptación musical

### 7.1 Contraste

- Cada preset tiene un engine mask distinto: no hay dos con los mismos 2–3
  motores protagonistas y la misma etapa.
- Distancia perceptual entre pares ≥ 0.15 en el vector normalizado:
  `attack_ms`, `decay_s`, `spectral_centroid`, `inharmonicity`, `noise`,
  `stereo_width`, `mod_rate`, `collapse_amount`, `ioi_cv`, `silence_ratio`.
- Dentro de una categoría, distancia ≥ 0.08; si no, se diferencia el gesto o se
  mueve a otra categoría.
- No más de 2 presets pueden compartir > 80 % de valores no-default.

### 7.2 Sin clipping

- True peak ≤ -0.8 dBTP en todos los estímulos, a 4× de oversampling.
- `limiter_on = true` y `limiter_ceiling_db = -1.0` en todo el banco.
- Sin muestras |x| > 1.0, sin DC audible, sin denormals.
- El limiter no debe bombear más de 1.5 dB en G3/G5.
- El sub de Gravity Well no debe enmascarar el ataque de PT.

### 7.3 Evolución y contraste temporal

- En G3 (12 s), al menos 3 de 6 descriptores cambian ≥ 5 %.
- La evolución es audible sin LFO obvio: `ca_evolution`, `tm2_depth`,
  `tm_chaos`, `id_evolution` y `tc_blur` deben aportar.
- Un preset estático solo se acepta en Impact (G1), y aun así con
  microvariación y cola.
- Sin zipper, sin saltos de fase no intencionales, sin “steps”.

### 7.4 Reproducibilidad

- Mismo seed, estado y MIDI → bit-identical.
- A 44.1/48/96 kHz: pitch ±1 cent, decay ±2 %, descriptores ±5 %.
- `quality` y `oversample` pueden cambiar el render, no el preset guardado.
- Sin dependencia de wall-clock, orden de UI, memoria o hash aleatorio.
- El reporte incluye `bank_hash` y `manifest_hash`.

### 7.5 Escucha y utilidad

- 5 oyentes, prueba ciega, 4/5 identifican la etapa/categoría correcta.
- 4/5 puntúan la utilidad musical ≥ 3/5.
- Ningún preset por debajo de 2/5; si ocurre, se rediseña o se retira.
- En A/B contra `Init`, el preset debe ser claramente más útil para su etapa, no
  solo “más fuerte”.
- El oyente debe poder describir el gesto sin decir “glitch” o “ruido”.

### 7.6 Matriz de aceptación

| Criterio | Método | Umbral | Evidencia |
| --- | --- | --- | --- |
| Contraste | Distancia de descriptores | ≥ 0.15 entre pares | `contrast.json` |
| No clipping | True peak 4× | ≤ -0.8 dBTP | `renders/*.wav` + análisis |
| Evolución | Delta de descriptores en G3 | ≥ 3 de 6 con ≥ 5 % | `evolution.json` |
| Stutter | IOI CV en R1/R5 | 0.25–0.70 | `ioi.json` |
| Silencio | Silence ratio en R5/R6 | 5–30 % | `silence.json` |
| Reproducibilidad | Dos renders idénticos | Bit-identical | `hash` |
| Categoría | Escucha ciega | 4/5 | `blind_test.md` |
| CPU | Peor caso 16 voces | ≤ 60 % núcleo | `cpu.json` |
| Estéreo | Mono fold | Pérdida ≤ 3 dB; correlación > -0.2 | `stereo.json` |
| Cola | -90 dBFS | ≤ max decay + 2 s | `tail.json` |
| Carga | Cambio de preset | Sin click > -30 dBFS | `load_test.json` |
| Legal | Auditoría de nombres | 0 marcas | `legal.md` |

---

## 8. Riesgos y prototipos

### 8.1 Riesgos de la nueva identidad

| # | Riesgo | Impacto | Mitigación | Prototipo |
| --- | --- | --- | --- | --- |
| R1 | Stutter suena a grilla 1/16 | Identidad genérica | Log-normal, jitter por stream, refractory | P1 |
| R2 | Machine-gun | Fatiga | Variación de duración/pitch/pan; cupo de densidad | P1 |
| R3 | Metal suena a bitcrush | Textura digital | Phase reset + tear; sin bajar sample rate | P2 |
| R4 | Succión suena a riser | Efecto de festival | Pitch antes que nivel; sub drop; silencio | P3 |
| R5 | Freeze suena a reverb | No hay tiempo | Freeze de magnitud + grano; recuperación | P4 |
| R6 | Silencio suena a mute | No hay vacío | Corte/hold/release/bloom; reverb duckeada | P5 |
| R7 | Capas compiten en 2–8 kHz | Fatiga | Separación por bandas; máximo 3 dominantes | P6 |
| R8 | Macros saturan y clipean | Pérdida de headroom | Macros neutros; limiter; render de extremos | P7 |
| R9 | Presets se parecen | Banco sin contraste | Engine masks, gestos, matriz de distancia | P8 |
| R10 | Mono se hunde | Mezcla impredecible | Sub mono; width; fold test | P8 |
| R11 | Nombres o material no original | Riesgo legal | Auditoría; nombres propios; sin samples | P8 |
| R12 | CPU alta en 16 voces | Dropouts | Draft/Normal/High; modes; voice count | P8 |

### 8.2 Prototipos necesarios

| ID | Prototipo | Objetivo | Criterio de salida |
| --- | --- | --- | --- |
| P1 | Scheduler irregular | IOI log-normal, gaps, refractory | CV 0.25–0.70; sin picos de grilla |
| P2 | Tearing espectral | Inarmónico dinámico, sin bitcrush | Inharmonicidad > 0.35; sin espejos estables |
| P3 | Succión y sub | Pitch drop, width, destino | Sub −6..−18 dB; caída ≥ 20 %; mono |
| P4 | Freeze/grano | Memoria con fase que cambia | Freeze 0.5–8 s; recuperación |
| P5 | Void/silencio | Silencio con forma | Silence ratio 5–30 %; ducking ≥ 12 dB |
| P6 | Mezcla de capas | Una domina, una cede | Máximo 3 dominantes; bandas separadas |
| P7 | Macros e identidad | Barrido seguro | Sin NaN; clamps documentados |
| P8 | Render/validator | Validación automática | Reporte verde; contraste y headroom |

### 8.3 Go/No-Go

- **Go** solo si: contrato 144 verde, P1–P8 pasan, los 10 presets pasan
  validación, escucha ciega ≥ 4/5, CPU ≤ 60 %, legal OK.
- **No-Go** si: hay NaN, clip, preset duplicado, etapa no identificable, freeze
  inestable, stutter con grilla, o cualquier sample/IR en `presets/`.

---

## Apéndice A — Manifiesto de los 144 IDs

Copia normativa de §7 más los 11 `id_*`. Si hay divergencia, §7 y
`parameter_contract.rs` ganan. El orden del contrato es el de A.1–A.9 (133) y
luego A.10 (11 nuevos).

### A.1 Main y Performance (21)

| ID | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- |
| `master_gain` | F32 | -60..12 | -6 | dB | Main | CHAIN |
| `master_width` | F32 | 0..2 | 1.0 | ratio | Main | CHAIN |
| `limiter_on` | Bool | false/true | true | bool | Main | CHAIN |
| `limiter_ceiling_db` | F32 | -12..0 | -1.0 | dB | Main | CHAIN |
| `voice_mode` | I32 | 0..2 | 0 | enum | Main | GLOBAL |
| `voice_count` | I32 | 1..16 | 16 | voices | Main | GLOBAL |
| `glide_ms` | F32 | 0..2000 | 0 | ms | Main | GLOBAL |
| `pitch_bend_range` | F32 | 0..24 | 2 | st | Main | GLOBAL |
| `tuning_ref_hz` | F32 | 415..465 | 440 | Hz | Main | GLOBAL |
| `key_track` | F32 | 0..1 | 0.5 | % | Performance | GLOBAL |
| `velocity_sens` | F32 | 0..1 | 0.65 | % | Performance | GLOBAL |
| `aftertouch_vca` | F32 | 0..1 | 0.20 | % | Performance | GLOBAL |
| `aftertouch_resonance` | F32 | 0..1 | 0.35 | % | Performance | CR |
| `aftertouch_collapse` | F32 | 0..1 | 0.0 | % | Performance | TC |
| `modwheel_collapse` | F32 | 0..1 | 0.0 | % | Performance | TC |
| `macro_fracture` | F32 | 0..1 | 0.5 | % | Main | DF |
| `macro_resonance` | F32 | 0..1 | 0.5 | % | Main | CR |
| `macro_atmosphere` | F32 | 0..1 | 0.5 | % | Main | CA |
| `macro_collapse` | F32 | 0..1 | 0.5 | % | Main | TC |
| `macro_motion` | F32 | 0..1 | 0.5 | % | Main | TM |
| `macro_tone` | F32 | 0..1 | 0.5 | % | Main | CHAIN |

### A.2 Digital Fracture (15)

| ID | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- |
| `df_on` | Bool | false/true | true | bool | Synthesis | DF |
| `df_level` | F32 | 0..1 | 0.70 | % | Synthesis | DF |
| `df_pitch` | F32 | -24..24 | 0 | st | Synthesis | DF |
| `df_fine` | F32 | -100..100 | 0 | ct | Synthesis | DF |
| `df_wave` | I32 | 0..5 | 0 | enum | Synthesis | DF |
| `df_pulse_width` | F32 | 0.05..0.95 | 0.50 | % | Synthesis | DF |
| `df_fracture` | F32 | 0..1 | 0.15 | % | Synthesis | DF |
| `df_fold` | F32 | 0..1 | 0.0 | % | Synthesis | DF |
| `df_detune` | F32 | 0..50 | 7 | ct | Synthesis | DF |
| `df_phase` | F32 | 0..1 | 0.0 | % | Synthesis | DF |
| `df_sub_level` | F32 | 0..1 | 0.0 | % | Synthesis | DF |
| `df_sub_octave` | I32 | 1..2 | 1 | oct | Synthesis | DF |
| `df_noise_level` | F32 | 0..1 | 0.0 | % | Synthesis | DF |
| `df_noise_color` | I32 | 0..1 | 0 | enum | Synthesis | DF |
| `df_drive` | F32 | 0..1 | 0.20 | % | Synthesis | DF |

### A.3 Cinematic Resonance (14)

| ID | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- |
| `cr_on` | Bool | false/true | true | bool | Synthesis | CR |
| `cr_level` | F32 | 0..1 | 0.50 | % | Synthesis | CR |
| `cr_pitch` | F32 | -24..24 | 0 | st | Synthesis | CR |
| `cr_material` | I32 | 0..4 | 0 | enum | Synthesis | CR |
| `cr_decay_s` | F32 | 0.05..20 | 3.0 | s | Synthesis | CR |
| `cr_damping` | F32 | 0..1 | 0.35 | % | Synthesis | CR |
| `cr_brightness` | F32 | 0..1 | 0.50 | % | Synthesis | CR |
| `cr_inharmonic` | F32 | 0..1 | 0.25 | % | Synthesis | CR |
| `cr_excitation` | F32 | 0..1 | 0.60 | % | Synthesis | CR |
| `cr_bow` | F32 | 0..1 | 0.0 | % | Synthesis | CR |
| `cr_stretch` | F32 | 0.5..2.0 | 1.0 | ratio | Synthesis | CR |
| `cr_spread` | F32 | 0..1 | 0.50 | % | Synthesis | CR |
| `cr_resonance` | F32 | 0..1 | 0.50 | % | Synthesis | CR |
| `cr_key_track` | F32 | 0..1 | 0.70 | % | Synthesis | CR |

### A.4 Cosmic Atmosphere (13)

| ID | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- |
| `ca_on` | Bool | false/true | true | bool | Synthesis | CA |
| `ca_level` | F32 | 0..1 | 0.20 | % | Synthesis | CA |
| `ca_pitch` | F32 | -24..24 | 0 | st | Synthesis | CA |
| `ca_detune` | F32 | 0..50 | 12 | ct | Synthesis | CA |
| `ca_voices` | I32 | 1..4 | 2 | voices | Synthesis | CA |
| `ca_formant` | F32 | 0..1 | 0.30 | % | Synthesis | CA |
| `ca_air` | F32 | 0..1 | 0.50 | % | Synthesis | CA |
| `ca_noise` | F32 | 0..1 | 0.20 | % | Synthesis | CA |
| `ca_evolution` | F32 | 0..1 | 0.30 | % | Synthesis | CA |
| `ca_spread` | F32 | 0..1 | 0.60 | % | Synthesis | CA |
| `ca_choir` | F32 | 0..1 | 0.0 | % | Synthesis | CA |
| `ca_octave_mix` | F32 | 0..1 | 0.0 | % | Synthesis | CA |
| `ca_phase` | F32 | 0..1 | 0.0 | % | Synthesis | CA |

### A.5 Procedural Transient (9)

| ID | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- |
| `pt_on` | Bool | false/true | true | bool | Synthesis | PT |
| `pt_level` | F32 | 0..1 | 0.40 | % | Synthesis | PT |
| `pt_character` | I32 | 0..4 | 0 | enum | Synthesis | PT |
| `pt_decay_ms` | F32 | 1..2000 | 180 | ms | Synthesis | PT |
| `pt_tone` | F32 | 0..1 | 0.50 | % | Synthesis | PT |
| `pt_velocity` | F32 | 0..1 | 0.60 | % | Synthesis | PT |
| `pt_random` | F32 | 0..1 | 0.10 | % | Synthesis | PT |
| `pt_resonator_send` | F32 | 0..1 | 0.70 | % | Synthesis | PT |
| `pt_direct_send` | F32 | 0..1 | 0.30 | % | Synthesis | PT |

### A.6 Temporal Modulation (18)

| ID | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- |
| `tm_on` | Bool | false/true | true | bool | Temporal | TM |
| `tm_rate_hz` | F32 | 0.01..20 | 0.50 | Hz | Temporal | TM |
| `tm_sync` | Bool | false/true | true | bool | Temporal | TM |
| `tm_division` | I32 | 0..8 | 3 | enum | Temporal | TM |
| `tm_shape` | I32 | 0..5 | 0 | enum | Temporal | TM |
| `tm_phase` | F32 | 0..1 | 0.0 | % | Temporal | TM |
| `tm_pitch_depth` | F32 | 0..1 | 0.08 | % | Temporal | TM |
| `tm_cutoff_depth` | F32 | 0..1 | 0.15 | % | Temporal | TM |
| `tm_resonance_depth` | F32 | 0..1 | 0.10 | % | Temporal | TM |
| `tm_pan_depth` | F32 | 0..1 | 0.20 | % | Temporal | TM |
| `tm_collapse_depth` | F32 | 0..1 | 0.15 | % | Temporal | TM |
| `tm_chaos` | F32 | 0..1 | 0.10 | % | Temporal | TM |
| `tm_step_count` | I32 | 1..16 | 8 | steps | Temporal | TM |
| `tm_step_smooth` | F32 | 0..1 | 0.50 | % | Temporal | TM |
| `tm_per_voice` | Bool | false/true | true | bool | Temporal | TM |
| `tm2_rate_hz` | F32 | 0.01..2 | 0.08 | Hz | Temporal | TM |
| `tm2_shape` | I32 | 0..5 | 1 | enum | Temporal | TM |
| `tm2_depth` | F32 | 0..1 | 0.15 | % | Temporal | TM |

### A.7 Temporal Collapse (15)

| ID | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- |
| `tc_on` | Bool | false/true | true | bool | Temporal | TC |
| `tc_amount` | F32 | 0..1 | 0.25 | % | Temporal | TC |
| `tc_freeze` | Bool | false/true | false | bool | Temporal | TC |
| `tc_freeze_amount` | F32 | 0..1 | 0.50 | % | Temporal | TC |
| `tc_time` | F32 | 0..1 | 0.35 | % | Temporal | TC |
| `tc_feedback` | F32 | 0..0.95 | 0.35 | % | Temporal | TC |
| `tc_diffusion` | F32 | 0..1 | 0.40 | % | Temporal | TC |
| `tc_damping` | F32 | 0..1 | 0.50 | % | Temporal | TC |
| `tc_pitch_drift` | F32 | 0..1 | 0.15 | % | Temporal | TC |
| `tc_pitch_quantize` | I32 | 0..3 | 0 | enum | Temporal | TC |
| `tc_pulse_division` | I32 | 0..8 | 4 | enum | Temporal | TC |
| `tc_pulse_depth` | F32 | 0..1 | 0.0 | % | Temporal | TC |
| `tc_blur` | F32 | 0..1 | 0.30 | % | Temporal | TC |
| `tc_mix` | F32 | 0..1 | 0.30 | % | Temporal | TC |
| `tc_routing` | I32 | 0..2 | 0 | enum | Temporal | TC |

### A.8 Chain (17)

| ID | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- |
| `chain_drive` | F32 | 0..1 | 0.10 | % | Synthesis | CHAIN |
| `chain_tone` | F32 | -1..1 | 0.0 | bipolar | Synthesis | CHAIN |
| `chain_eq_low_db` | F32 | -12..12 | 0.0 | dB | Synthesis | CHAIN |
| `chain_eq_mid_db` | F32 | -12..12 | 0.0 | dB | Synthesis | CHAIN |
| `chain_eq_high_db` | F32 | -12..12 | 0.0 | dB | Synthesis | CHAIN |
| `chorus_on` | Bool | false/true | true | bool | Synthesis | CHAIN |
| `chorus_rate` | F32 | 0.05..8 | 0.40 | Hz | Synthesis | CHAIN |
| `chorus_depth` | F32 | 0..1 | 0.30 | % | Synthesis | CHAIN |
| `chorus_mix` | F32 | 0..1 | 0.20 | % | Synthesis | CHAIN |
| `reverb_on` | Bool | false/true | true | bool | Synthesis | CHAIN |
| `reverb_mode` | I32 | 0..2 | 0 | enum | Synthesis | CHAIN |
| `reverb_size` | F32 | 0..1 | 0.60 | % | Synthesis | CHAIN |
| `reverb_decay_s` | F32 | 0.2..20 | 4.0 | s | Synthesis | CHAIN |
| `reverb_damping` | F32 | 0..1 | 0.50 | % | Synthesis | CHAIN |
| `reverb_predelay_ms` | F32 | 0..200 | 20 | ms | Synthesis | CHAIN |
| `reverb_mix` | F32 | 0..1 | 0.30 | % | Synthesis | CHAIN |
| `reverb_width` | F32 | 0..1 | 0.90 | % | Synthesis | CHAIN |

### A.9 Advanced (11)

| ID | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- |
| `oversample` | I32 | 0..2 | 1 | enum | Advanced | ADV |
| `quality` | I32 | 0..2 | 1 | enum | Advanced | ADV |
| `rng_seed` | I32 | 0..65535 | 0 | int | Advanced | ADV |
| `resonator_modes` | I32 | 4..16 | 8 | modes | Advanced | CR |
| `smoothing_ms` | F32 | 1..100 | 12 | ms | Advanced | ADV |
| `dc_block_on` | Bool | false/true | true | bool | Advanced | ADV |
| `phase_random` | F32 | 0..1 | 0.40 | % | Advanced | DF |
| `voice_steal_mode` | I32 | 0..2 | 0 | enum | Advanced | GLOBAL |
| `mono_retrigger` | Bool | false/true | true | bool | Performance | GLOBAL |
| `midi_channel` | I32 | 0..16 | 0 | ch | Advanced | GLOBAL |
| `osc_drift` | F32 | 0..1 | 0.15 | % | Advanced | DF |

### A.10 Identity (11, al final del contrato)

| ID | Tipo | Rango | Default | Unidad | Categoría | Motor |
| --- | --- | --- | --- | --- | --- | --- |
| `id_fracture` | F32 | 0..1 | 0.00 | % | Identity | SCHED |
| `id_shatter` | F32 | 0..1 | 0.00 | % | Identity | A |
| `id_density` | F32 | 0..1 | 0.50 | % | Identity | SCHED |
| `id_instability` | F32 | 0..1 | 0.00 | % | Identity | SCHED |
| `id_metallic` | F32 | 0..1 | 0.00 | % | Identity | B |
| `id_suction` | F32 | 0..1 | 0.00 | % | Identity | C |
| `id_tearing` | F32 | 0..1 | 0.00 | % | Identity | B |
| `id_collapse` | F32 | 0..1 | 0.00 | % | Identity | TC/D |
| `id_evolution` | F32 | 0..1 | 0.00 | % | Identity | STAGE |
| `id_void` | F32 | 0..1 | 0.00 | % | Identity | E |
| `id_resonance` | F32 | 0..1 | 0.00 | % | Identity | CR/B/D |

---

## Apéndice B — Resolución de valores

Para cada preset:

```text
valores_efectivos = default(§7 y §2.4)
                    + values(preset)          // sobrescribe
                    + macro_offsets(0.5)      // neutro en fábrica
                    + id_offsets              // identidad
                    + tm/at/mw_offsets        // performance
```

Reglas:

1. Un ID ausente en `values` usa el default del contrato.
2. `values` nunca se normaliza; se usa el valor nativo.
3. Los macros se aplican después de los valores base.
4. Los `id_*` se aplican después de los macros legacy.
5. Los offsets de performance se aplican al final.
6. Todo resultado se clampa al rango del contrato.
7. El banco de fábrica serializa los 144; la resolución es la misma, sin
   dependencia del default histórico.
8. `identity` y `layers` se recalculan y validan; no son fuente de audio.

---

## Apéndice C — Reporte de validación (forma)

```json
{
  "status": "ok",
  "bank_hash": "sha256:...",
  "manifest_hash": "sha256:...",
  "coverage": {
    "ids": 144,
    "groups": {
      "main_performance": 21,
      "df": 15,
      "cr": 14,
      "ca": 13,
      "pt": 9,
      "tm": 18,
      "tc": 15,
      "chain": 17,
      "advanced": 11,
      "identity": 11
    }
  },
  "presets": [
    {
      "name": "Temporal Shatter",
      "category": "Impact",
      "stage": "fracture",
      "peak_dbtp": -1.2,
      "nan": false,
      "cpu_percent": 18.4,
      "macro_clamps": [],
      "contrast_min": 0.21,
      "layers": {"a": 0.70, "b": 0.75, "c": 0.45, "d": 0.25, "e": 0.20},
      "silence_ratio": 0.18,
      "ioi_cv": 0.52
    }
  ],
  "errors": [],
  "warnings": []
}
```

---

## Apéndice D — Checklist de release

- [ ] `parameter_contract.rs` verde con 144 IDs; orden 133 + 11.
- [ ] `presets/presets.json` con schema v2, `identity_version: 1`, 10 presets y
      144 valores por preset.
- [ ] `validate.py` sin errores: schema, cobertura, duplicados, capas, silencio.
- [ ] R1–R6 renderizados a 44.1/48/96 kHz.
- [ ] True peak ≤ -0.8 dBTP en todos.
- [ ] Sin NaN/Inf/DC/denormals.
- [ ] IOI CV 0.25–0.70 y sin machine-gun en R1/R5.
- [ ] Inharmonicidad > 0.35 en R2.
- [ ] Sub −6..−18 dB y pitch drop ≥ 20 % en R3.
- [ ] Freeze 0.5–8 s con recuperación en R4.
- [ ] Silence ratio 5–30 % en R5/R6.
- [ ] Contraste ≥ 0.15 entre pares.
- [ ] Escucha ciega ≥ 4/5 por etapa/categoría.
- [ ] CPU ≤ 60 % peor caso 16 voces.
- [ ] Sin samples/IRs/melodías/marcas.
- [ ] Nombres y descripciones originales.
- [ ] Reporte firmado con hashes.
