# Fracture — Especificación de presets

| Campo | Valor |
| --- | --- |
| Documento | Especificación de presets de fábrica |
| Versión | 1.0 |
| Fecha | 2026-12-04 |
| Fuente normativa | `docs/temporal-fracture/TEMPORAL_FRACTURE_ARCHITECTURE.md` §6, §7, §8.9 y §11 |
| Estado | Especificación de diseño; no implementa código |
| Alcance | 10 presets iniciales, preset `Init`, schema JSON, validación, packs y criterios musicales |
| Contrato | Exactamente 133 IDs, rangos y defaults de §7; sin parámetros nuevos |

> **Regla de lectura.** §7 y `parameter_contract.rs` son la fuente de verdad de IDs,
> tipos, rangos y defaults. Este documento fija los valores de sonido, el schema
> de presets, la validación y los criterios de aceptación. Si hay divergencia,
> gana §7 y el test de contrato; el conflicto debe corregirse en este documento,
> nunca relajando el contrato.

---

## 0. Resumen ejecutivo

Fracture tendrá un banco inicial de **10 presets originales**, repartidos
en las **8 categorías** de §11.1. Cada preset es una configuración de parámetros
—no un contenido— y se renderiza **100 % con DSP propio**: Digital Fracture (DF),
Cinematic Resonance (CR), Cosmic Atmosphere (CA), Procedural Transient (PT),
Temporal Modulation (TM), Temporal Collapse (TC) y Chain.

Decisiones cerradas:

1. **Cero samples, cero melodías, cero material externo.** No hay `.wav`,
   `.sfz`, `.mid`, IRs, wavetables grabadas ni base64 de audio en `presets/`.
2. **Los 10 presets escriben los 133 IDs** en el banco de fábrica. El parser
   permite omitir IDs, pero la política de fábrica exige serialización completa
   para que un cambio de default no altere un preset histórico.
3. **Los seis macros quedan en `0.5` (neutro) en el banco inicial.** Así los
   valores de las tablas son el sonido efectivo al cargar. Los macros son
   performance en vivo, no una corrección encubierta del preset.
4. **Cada preset tiene un gesto claro y 2–3 motores protagonistas.** No se
   aceptan presets que sean “todo un poco”.
5. **La validación es automática y bloqueante.** Sin banco válido, sin render
   finito, sin headroom y sin contraste, no hay release.

---

## 1. Filosofía de presets

### 1.1 Un preset es una configuración, no un contenido

Un preset de Fracture es un mapa de **133 valores nativos** aplicado a
un motor determinista. No contiene audio, no contiene eventos MIDI, no contiene
scripts y no selecciona samples. El sonido nace de:

- osciladores y ruido de DF;
- banco modal de CR;
- air voices y formantes de CA;
- burst de PT;
- LFOs, step sequencer, chaos y drift de TM;
- delay/diffusion/freeze de TC;
- drive, EQ, chorus, reverb y limiter de Chain.

Un preset debe poder renderizarse offline, sin host, sin UI y sin red, con una
semilla fija, y producir el mismo resultado. Si un preset necesita un archivo
externo para sonar, está mal diseñado.

### 1.2 Principios de diseño

| # | Principio | Implicación práctica |
| --- | --- | --- |
| P1 | **100 % DSP** | Todo se sintetiza en los motores de §6. Prohibido samplear, resamplear material de terceros o cargar IRs. |
| P2 | **Originalidad** | Nombres, descripciones y sonidos propios. Sin nombres de películas, artistas, marcas, compositores, canciones ni melodías reconocibles. |
| P3 | **Un gesto por preset** | Impacto, drone, pulso, vidrio, noir, cosmic, collapse o híbrido. El oyente debe identificar la intención en menos de 10 s. |
| P4 | **2–3 motores protagonistas** | Un motor principal y uno o dos de apoyo. Los demás existen para contexto, no para diluir. |
| P5 | **Contraste antes que cantidad** | Es mejor 10 presets muy distintos que 30 variaciones del mismo pad. |
| P6 | **Espacio negativo** | No llenar todo el espectro. Dejar aire, dinámica y silencio. El reverb no es una excusa para tapar diseño. |
| P7 | **Headroom primero** | `limiter_on=true`, `limiter_ceiling_db=-1.0`, `master_gain` conservador. El clip no es un efecto de diseño. |
| P8 | **Reproducibilidad** | `rng_seed` fijo, sin aleatoriedad de pared, sin `Instant::now`, sin decisiones dependientes de la UI. |
| P9 | **Macros neutros en fábrica** | `macro_* = 0.5`. El preset suena como dice la tabla; el macro es una variación expresiva. |
| P10 | **Categoría como promesa** | Si dice `Glass`, debe sonar a vidrio inarmónico; si dice `Noir`, debe ser oscuro y escaso. |

### 1.3 Categorías

Las 8 categorías son exactamente las de §11.1. No se agregan categorías en v1.

| Categoría | Promesa sonora | Motores típicos | Gestos que la muestran | Evitar |
| --- | --- | --- | --- | --- |
| **Impact** | Ataque definido, cuerpo corto, cola controlada | PT + CR + DF | G1, G10 | Pads largos sin ataque |
| **Drone** | Sostenido, denso, movimiento lento, gravedad | CA + CR + DF | G3, G7 | Ritmo explícito, ataques duros |
| **Pulse** | Pulso sincronizado, filtro rítmico, rebote | TM + TC + CR | G5, G6 | Drone estático |
| **Glass** | Inarmónico, brillante pero controlado, ancho | CR + CA | G2, G8 | Agudos ásperos o aliasing |
| **Noir** | Oscuro, íntimo, escaso, textura de madera/aire | DF + CR + TC | G4, G10 | Lead brillante, exceso de reverb |
| **Cosmic** | Aire, ruido, deriva muy lenta, enorme espacio | CA + TM2 + Chain | G3, G7 | Ataques claros, ritmo |
| **Collapse** | Smear, freeze, repetición difusa, inestabilidad controlada | TC + TM | G9, G6 | Caos sin límite, NaN, clip |
| **Hybrid** | Voz sintética sobre cuerpo acústico | CA + CR + Chain | G4, G10 | Pad genérico sin identidad |

### 1.4 Cómo suenan los presets

El banco inicial no es una demo de features: es un recorrido por el instrumento.
Los presets de `Impact`, `Pulse` y `Glass` muestran ataque, ritmo y brillo. Los
de `Drone`, `Cosmic` y `Noir` muestran sostenido, aire y silencio. `Collapse`
muestra la firma del instrumento. `Hybrid` muestra que CA y CR pueden convivir
sin sonar a dos capas pegadas.

La estética global es **cinematográfica, orgánica y oscura**, con contraste:
- Impact y Pulse tienen transientes claros y poca reverb comparativa.
- Drone y Cosmic tienen colas largas y movimiento lento.
- Glass y Hybrid tienen material inarmónico/formántico, pero con damping.
- Noir y Collapse tienen menos eventos y más textura.

### 1.5 Prohibiciones duras

- Sin samples, sin IRs, sin wavetables grabadas, sin audio embebido.
- Sin archivos `.wav`, `.aif`, `.flac`, `.sfz`, `.sf2`, `.mid` en `presets/`.
- Sin melodías, riffs, leitmotifs ni citas musicales.
- Sin nombres de películas, series, artistas, compositores, marcas o plugins.
- Sin parámetros fuera de los 133 IDs de §7.
- Sin valores normalizados: el schema usa valores nativos.
- Sin código, expresiones, scripts ni rutas externas dentro del preset.
- Sin “modos ocultos” de DSP que no estén descritos en §6/§7.

---

## 2. Schema JSON

### 2.1 Envelope del banco

`presets/presets.json` es el banco embebido de solo lectura. El envelope tiene:

| Campo | Tipo | Obligatorio | Regla |
| --- | --- | --- | --- |
| `schema` | string | Sí | Constante `"klyntone.fracture.presets"`. |
| `version` | int | Sí | `1` para este contrato. Un cambio incompatible sube a `2` con migrador. |
| `engine` | string | Sí | `"Klyntone Fracture 0.1.0"` o el build exacto que generó el banco. |
| `value_format` | string | Sí | Constante `"native"`. `"normalized"` se rechaza. |
| `author` | string | No | Autor del banco; default `"Klyntone"`. No afecta audio. |
| `categories` | string[] | Sí | Exactamente las 8 categorías de §1.3, en ese orden. |
| `pack` | string | No | Nombre del pack de expansión. Ausente en el banco core. |
| `pack_version` | int | No | Versión del pack; requerido si existe `pack`. |
| `license` | string | No | Licencia del pack; default `"CC0-1.0"` para packs internos. |
| `presets` | object[] | Sí | 10 objetos en el banco core; 8–12 por pack de expansión. |

### 2.2 Objeto preset

| Campo | Tipo | Obligatorio | Regla |
| --- | --- | --- | --- |
| `name` | string | Sí | Único en el banco. 1–48 caracteres, sin espacios al inicio/fin. |
| `category` | string | Sí | Una de las 8 categorías. |
| `author` | string | No | Override del autor del banco. 1–64 caracteres. |
| `description` | string | Sí | 1–160 caracteres. Describe sonido, no artistas ni películas. |
| `tags` | string[] | Sí | 1–8 slugs `[a-z0-9-]`, sin duplicados. |
| `values` | object | Sí | IDs nativos de §7. En fábrica, los 133 IDs. |
| `macros` | object | No | Proyección de los 6 `macro_*`; si existe, debe coincidir con `values`. |
| `pack` | string | No | Pack al que pertenece; ausente en core. |
| `engine_min_version` | string | No | Semver mínimo del engine que reproduce el preset. |

### 2.3 Valores nativos y tipos

- `F32`: número JSON finito. Se acepta entero con valor entero, pero se
  canoniza a decimal.
- `I32`: entero JSON. `1.0` se acepta solo con warning y se canoniza a `1`.
- `Bool`: `true` o `false`, nunca `0`/`1` ni `"true"`.
- `null`, strings, arrays y objetos dentro de `values` se rechazan.
- `NaN`, `Infinity` y `-Infinity` no son JSON válido y se rechazan.
- Los valores son **nativos** (dB, ms, Hz, %, segundos, cents, semitonos), no
  normalizados 0..1 salvo los parámetros cuyo rango nativo ya es 0..1.

Dominios de enums:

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

### 2.4 Ejemplo válido

Ejemplo didáctico abreviado. El banco de fábrica serializa los 133 IDs; aquí se
omiten IDs para mostrar que el parser los resuelve a su default.

```json
{
  "schema": "klyntone.fracture.presets",
  "version": 1,
  "engine": "Klyntone Fracture 0.1.0",
  "value_format": "native",
  "author": "Klyntone",
  "categories": ["Impact", "Drone", "Pulse", "Glass", "Noir", "Cosmic", "Collapse", "Hybrid"],
  "presets": [
    {
      "name": "First Fracture",
      "category": "Impact",
      "author": "Klyntone",
      "description": "Golpe metálico con cuerpo resonante y cola de sala.",
      "tags": ["impact", "metal", "cinematic"],
      "values": {
        "master_gain": -6.0,
        "df_level": 0.82,
        "df_wave": 0,
        "df_fracture": 0.55,
        "df_fold": 0.35,
        "cr_level": 0.70,
        "cr_material": 2,
        "cr_decay_s": 2.5,
        "pt_character": 1,
        "pt_level": 0.80,
        "tc_amount": 0.15,
        "tc_freeze": false,
        "tc_routing": 0,
        "reverb_mode": 1,
        "reverb_mix": 0.28,
        "macro_fracture": 0.5,
        "macro_resonance": 0.5,
        "macro_atmosphere": 0.5,
        "macro_collapse": 0.5,
        "macro_motion": 0.5,
        "macro_tone": 0.5
      },
      "macros": {
        "macro_fracture": 0.5,
        "macro_resonance": 0.5,
        "macro_atmosphere": 0.5,
        "macro_collapse": 0.5,
        "macro_motion": 0.5,
        "macro_tone": 0.5
      }
    }
  ]
}
```

### 2.5 Reglas de parseo

1. `schema`, `version`, `engine`, `value_format`, `categories` y `presets` son
   obligatorios.
2. `values` usa IDs de §7. Un ID desconocido se ignora con warning y **no**
   rompe la carga. En modo fábrica, un ID desconocido es error.
3. Un ID omitido se resuelve al default de §7. En modo fábrica, omitir un ID es
   error de cobertura.
4. Claves JSON duplicadas son error. El parser debe detectarlas con
   `object_pairs_hook` o equivalente; no debe quedarse con la última.
5. Nombres de preset duplicados son error.
6. `macros` es opcional. Si existe, debe contener exactamente los 6 IDs
   `macro_*`, sin claves extra, y cada valor debe coincidir con `values`.
7. Campos de metadata desconocidos se ignoran con warning; no se interpretan
   como parámetros.
8. `true`/`false` solo para bools; números para ints/floats; strings solo en
   metadata.
9. El banco embebido es de solo lectura. El estado del host guarda los valores
   efectivos; no se reescribe el JSON embebido.
10. `apply_preset` valida `is_finite` y aplica smoothing al cargar; un preset no
    puede producir clicks por salto de parámetro.

### 2.6 Autor, tags, descripción y macros

- **`author`**: metadata, no parámetro. Default `"Klyntone"`. Un preset puede
  sobreescribirlo. No se usa para decisiones de audio.
- **`tags`**: búsqueda y curación. Slugs en inglés, minúsculas, sin marcas. Ej.:
  `["impact","metal","cinematic"]`.
- **`description`**: una frase concreta. Ej.: “Golpe metálico con cuerpo corto y
  cola de sala.” No “como Hans Zimmer” ni “tipo Blade Runner”.
- **`macros`**: proyección de los seis `macro_*`. La fuente canónica es
  `values`; `macros` existe para que la UI y el validador lean el bloque sin
  recorrer 133 IDs. Si hay discrepancia, error.

### 2.7 Compatibilidad y versionado

- `version: 1` acepta los campos de metadata de §2.1/§2.2 como aditivos. No
  agregan parámetros ni cambian el contrato de 133 IDs.
- Un parámetro nuevo exige `version: 2`, migrador en `presets.rs` y actualización
  de `parameter_contract.rs`. Nunca se reutiliza un ID.
- Un ID obsoleto se mantiene hidden/deprecated o se elimina solo con bump de
  schema y migración.
- `engine_min_version` permite que un pack nuevo no cargue en un engine viejo.
- El banco core no depende de packs; si un pack falta, la UI muestra “Preset
  bank empty” y el engine usa defaults, sin bloquear audio.

---

## 3. Los 10 presets iniciales

### 3.1 Tabla resumen

| # | Nombre | Categoría | Intención sonora | Motores protagonistas | Demos |
| --- | --- | --- | --- | --- | --- |
| 1 | **First Fracture** | Impact | Golpe metálico, cuerpo corto, cola de sala | PT + CR + DF | G1, G10 |
| 2 | **Obsidian Choir** | Drone | Coro oscuro y cuerda frotada, movimiento lento | CA + CR | G3, G10 |
| 3 | **Chronos Bloom** | Pulse | Floración rítmica sincronizada, filtro que respira | TM + TC + CR | G5, G6 |
| 4 | **Glass Cathedral** | Glass | Vidrio inarmónico, espacio amplio, brillo controlado | CR + CA | G2, G8 |
| 5 | **Signal Requiem** | Noir | Textura íntima, colapsada, madera y aire | DF + TC + CR | G4, G10 |
| 6 | **Orbital Dust** | Cosmic | Polvo cósmico, deriva muy lenta, ruido y aire | CA + TM2 + Chain | G3, G7 |
| 7 | **Temporal Rip** | Collapse | Colapso extremo, smear, repetición difusa | TC + TM | G9, G6 |
| 8 | **Carbon Aria** | Hybrid | Voz sintética sobre madera, formantes y coro | CA + CR + Chain | G4, G10 |
| 9 | **Event Horizon** | Drone | Sub enorme, freeze, gravedad, presión física | DF sub + TC + CR | G3, G9 |
| 10 | **Last Light** | Noir | Textura escasa, final de película, silencio activo | CA + CR + Chain | G4, G6 |

Ninguno usa nombres de películas, marcas, compositores ni material de terceros.
Son nombres originales.

### 3.2 Gestos de demo

Los gestos son fixtures de prueba, no contenido del preset. No son melodías
reconocibles; son notas aisladas, acordes y controles.

| ID | Gesto | MIDI / control | Qué evalúa |
| --- | --- | --- | --- |
| **G1** | Impacto | C2, vel 110, gate 1/16, 6 s de cola | Ataque, cuerpo, cola, peak |
| **G2** | Acorde | C2 + G2 + C3 + E3, vel 90, 1.5 s, release 3 s | Densidad, estéreo, resonancia |
| **G3** | Pad | C2 + G2 + C3, vel 70, 12 s, CC1 0→127→0 | Evolución, aire, cola larga |
| **G4** | Notas aisladas | C2, F#2, C3, F#3; 1 s cada una, 1 s de silencio | Key tracking, timbre por nota |
| **G5** | Pulso | 120 BPM, C2 en 1/8 durante 8 compases, acentos | Sync, pulso, filtro, groove |
| **G6** | Macro sweep | Sostener G3; barrer cada macro 0→1→0 en 8 s | Rango, clamp, musicalidad |
| **G7** | Sin transporte | G3 con transporte detenido | Free-run, fallback 120 BPM |
| **G8** | Mono/width | G2; sumar a mono; automatizar `master_width` 0→2 | Compatibilidad mono, fase |
| **G9** | Freeze | G2; `tc_freeze` off→on 4 s→off; release | Freeze, click, cola |
| **G10** | Velocity/AT | C2 a vel 30/90/127; pressure 0→127→0 | Velocity, aftertouch, dinámica |

### 3.3 Matriz obligatoria por preset

Esta matriz garantiza que cada preset especifique los campos de sonido
obligatorios. Las tablas de §3.4 añaden los valores clave de todos los grupos.

#### 3.3.1 Síntesis y cuerpo

| ID | 1 First Fracture | 2 Obsidian Choir | 3 Chronos Bloom | 4 Glass Cathedral | 5 Signal Requiem | 6 Orbital Dust | 7 Temporal Rip | 8 Carbon Aria | 9 Event Horizon | 10 Last Light |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `df_wave` | 0 Saw | 3 Triangle | 2 Pulse | 3 Triangle | 3 Triangle | 4 Sine | 5 Fractured | 0 Saw | 4 Sine | 3 Triangle |
| `df_fracture` | 0.55 | 0.12 | 0.25 | 0.18 | 0.35 | 0.10 | 0.70 | 0.20 | 0.20 | 0.10 |
| `cr_material` | 2 Metal | 0 String | 0 String | 1 Glass | 3 Wood | 4 Stone | 2 Metal | 3 Wood | 4 Stone | 3 Wood |
| `cr_inharmonic` | 0.45 | 0.15 | 0.20 | 0.70 | 0.35 | 0.50 | 0.60 | 0.30 | 0.40 | 0.25 |
| `cr_decay_s` | 2.5 | 8.0 | 1.8 | 6.0 | 4.0 | 5.0 | 5.0 | 5.0 | 8.0 | 6.0 |
| `ca_level` | 0.00 | 0.45 | 0.18 | 0.35 | 0.15 | 0.70 | 0.30 | 0.55 | 0.30 | 0.35 |
| `ca_evolution` | 0.00 | 0.22 | 0.40 | 0.35 | 0.15 | 0.15 | 0.50 | 0.25 | 0.10 | 0.12 |
| `pt_character` | 1 Strike | 2 Bow | 0 Click | 1 Strike | 1 Strike | 3 Breath | 4 Shatter | 3 Breath | 1 Strike | 3 Breath |
| `pt_decay_ms` | 120 | 800 | 90 | 220 | 140 | 600 | 350 | 400 | 300 | 500 |

#### 3.3.2 Tiempo, colapso y espacio

| ID | 1 First Fracture | 2 Obsidian Choir | 3 Chronos Bloom | 4 Glass Cathedral | 5 Signal Requiem | 6 Orbital Dust | 7 Temporal Rip | 8 Carbon Aria | 9 Event Horizon | 10 Last Light |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `tm_division` | 4 1/16 | 1 1/2 | 3 1/8 | 2 1/4 | 3 1/8 | 0 1/1 | 4 1/16 | 2 1/4 | 0 1/1 | 0 1/1 |
| `tm_step_count` | 8 | 8 | 8 | 8 | 8 | 8 | 16 | 8 | 8 | 8 |
| `tm_chaos` | 0.04 | 0.08 | 0.12 | 0.06 | 0.18 | 0.05 | 0.35 | 0.06 | 0.04 | 0.03 |
| `tc_amount` | 0.15 | 0.22 | 0.30 | 0.20 | 0.55 | 0.25 | 0.85 | 0.20 | 0.40 | 0.22 |
| `tc_freeze` | false | false | false | false | false | false | false | false | true | false |
| `tc_routing` | 0 Serial | 1 Send | 2 Parallel | 1 Send | 0 Serial | 1 Send | 0 Serial | 1 Send | 0 Serial | 1 Send |
| `reverb_mode` | 1 Hall | 1 Hall | 0 Plate | 0 Plate | 1 Hall | 1 Hall | 1 Hall | 1 Hall | 1 Hall | 1 Hall |
| `reverb_mix` | 0.28 | 0.38 | 0.30 | 0.42 | 0.25 | 0.45 | 0.35 | 0.32 | 0.30 | 0.45 |
| `macro_fracture` | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 |
| `macro_resonance` | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 |
| `macro_atmosphere` | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 |
| `macro_collapse` | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 |
| `macro_motion` | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 |
| `macro_tone` | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 | 0.5 |

### 3.4 Especificación por preset

Convenciones:
- Valores nativos de §7. Un ID no listado conserva el default de §7.
- El banco de fábrica serializa igualmente los 133 IDs; “no listado” solo
  significa “igual al default” en esta tabla.
- Los seis macros están en `0.5` en todos los presets iniciales.
- `reverb_mode` se escribe como nombre y número para evitar ambigüedad.

#### 3.4.1 First Fracture — Impact

**Intención.** Golpe metálico con ataque de Strike, cuerpo de metal y cola de
hall corta. Debe leerse como un impacto, no como un pad con reverb.

**Motores.** PT dispara el gesto; CR aporta el cuerpo metálico; DF da el filo
digital. CA está apagado para no ensuciar el ataque. TC solo difumina la cola.

**Demos.** G1 (impacto único) y G10 (velocity/AT). En G1 debe oírse el ataque,
el cuerpo y la cola en ese orden.

| Grupo | ID | Valor | Comentario |
| --- | --- | --- | --- |
| Main | `master_gain` | -6.0 | Headroom para el pico de PT. |
| Main | `master_width` | 1.0 | Ancho neutro; el metal ya tiene spread. |
| Main | `voice_mode` | 0 Poly | Acordes de impacto posibles. |
| Main | `voice_count` | 16 | Polifonía completa. |
| Main | `glide_ms` | 0 | Sin glide. |
| Main | `key_track` | 0.6 | El metal sigue la nota. |
| Main | `velocity_sens` | 0.8 | Ataque muy sensible. |
| Main | `aftertouch_collapse` | 0.0 | Sin colapso por presión. |
| Main | `modwheel_collapse` | 0.0 | Sin colapso por modwheel. |
| DF | `df_level` | 0.82 | Fuente principal. |
| DF | `df_wave` | 0 Saw | Filo armónico. |
| DF | `df_fracture` | 0.55 | Discontinuidad audible. |
| DF | `df_fold` | 0.35 | Wavefold moderado. |
| DF | `df_detune` | 9 ct | Ancho digital. |
| DF | `df_sub_level` | 0.15 | Peso, no sub dominante. |
| DF | `df_sub_octave` | 1 | Una octava. |
| DF | `df_noise_level` | 0.05 | Aire de ataque. |
| DF | `df_drive` | 0.25 | Saturación controlada. |
| CR | `cr_level` | 0.70 | Cuerpo metálico. |
| CR | `cr_material` | 2 Metal | Material principal. |
| CR | `cr_decay_s` | 2.5 | Cola corta. |
| CR | `cr_damping` | 0.30 | Metal brillante pero domado. |
| CR | `cr_brightness` | 0.65 | Dientes sin aspereza. |
| CR | `cr_inharmonic` | 0.45 | Metal, no cuerda. |
| CR | `cr_bow` | 0.0 | Sin excitación continua. |
| CR | `cr_spread` | 0.55 | Estéreo moderado. |
| CA | `ca_on` | false | Apagado para el impacto. |
| CA | `ca_level` | 0.00 | Sin capa de aire. |
| CA | `ca_evolution` | 0.00 | Sin deriva. |
| CA | `ca_choir` | 0.00 | Sin coro. |
| CA | `ca_formant` | 0.20 | Irrelevante con CA off. |
| PT | `pt_level` | 0.80 | Ataque protagonista. |
| PT | `pt_character` | 1 Strike | Golpe, no click. |
| PT | `pt_decay_ms` | 120 | Burst corto. |
| PT | `pt_random` | 0.08 | Variación sutil. |
| PT | `pt_resonator_send` | 0.85 | Alimenta CR. |
| TM | `tm_division` | 4 1/16 | Movimiento rápido y sutil. |
| TM | `tm_step_count` | 8 | Ocho pasos. |
| TM | `tm_chaos` | 0.04 | Casi estático. |
| TM | `tm_cutoff_depth` | 0.10 | Apertura leve. |
| TM | `tm_collapse_depth` | 0.05 | Sin colapso audible. |
| TM | `tm2_depth` | 0.05 | Deriva mínima. |
| TC | `tc_amount` | 0.15 | Solo cola. |
| TC | `tc_freeze` | false | Sin freeze. |
| TC | `tc_routing` | 0 Serial | Crossfade dry/wet. |
| TC | `tc_feedback` | 0.25 | Cola corta. |
| TC | `tc_diffusion` | 0.35 | Difusión baja. |
| TC | `tc_blur` | 0.20 | Poco smear. |
| TC | `tc_mix` | 0.18 | Wet discreto. |
| Chain | `reverb_mode` | 1 Hall | Sala corta. |
| Chain | `reverb_mix` | 0.28 | Cola de sala. |
| Chain | `reverb_decay_s` | 2.2 | No tapa el cuerpo. |
| Chain | `chorus_mix` | 0.0 | Sin chorus. |
| Chain | `chain_tone` | 0.05 | Neutro. |
| Chain | `chain_drive` | 0.12 | Color leve. |
| Advanced | `oversample` | 1 2× | Calidad normal. |
| Advanced | `quality` | 1 Normal | Perfil normal. |
| Advanced | `rng_seed` | 1101 | Reproducible. |
| Advanced | `resonator_modes` | 8 | Ocho modos. |
| Macros | `macro_fracture` | 0.5 | Neutro. |
| Macros | `macro_resonance` | 0.5 | Neutro. |
| Macros | `macro_atmosphere` | 0.5 | Neutro. |
| Macros | `macro_collapse` | 0.5 | Neutro. |
| Macros | `macro_motion` | 0.5 | Neutro. |
| Macros | `macro_tone` | 0.5 | Neutro. |

#### 3.4.2 Obsidian Choir — Drone

**Intención.** Coro oscuro y cuerda frotada que se mueve lento, sin melodía.
La densidad viene de CA y CR; DF solo sostiene el fondo.

**Motores.** CA (choir/formant) y CR (bow/string). TM2 da deriva; TC y reverb
construyen la cola. PT Bow alimenta el cuerpo al inicio.

**Demos.** G3 (pad largo) y G10 (velocity/AT). En G3 debe crecer y respirar sin
que el tempo se imponga.

| Grupo | ID | Valor | Comentario |
| --- | --- | --- | --- |
| Main | `master_gain` | -7.0 | Capas densas. |
| Main | `master_width` | 1.15 | Coro ancho. |
| Main | `voice_mode` | 0 Poly | Acordes sostenidos. |
| Main | `voice_count` | 16 | Densidad polifónica. |
| Main | `glide_ms` | 25 | Entradas suaves. |
| Main | `key_track` | 0.55 | Cuerpo estable. |
| Main | `velocity_sens` | 0.45 | Dinámica suave. |
| Main | `aftertouch_collapse` | 0.05 | Leve. |
| Main | `modwheel_collapse` | 0.10 | Leve. |
| DF | `df_level` | 0.45 | Fondo, no protagonista. |
| DF | `df_wave` | 3 Triangle | Suave. |
| DF | `df_fracture` | 0.12 | Casi limpio. |
| DF | `df_fold` | 0.0 | Sin fold. |
| DF | `df_detune` | 5 ct | Unísono ancho. |
| DF | `df_sub_level` | 0.10 | Peso discreto. |
| DF | `df_sub_octave` | 1 | Una octava. |
| DF | `df_noise_level` | 0.02 | Aire mínimo. |
| DF | `df_noise_color` | 1 Pink | Ruido suave. |
| DF | `df_drive` | 0.12 | Limpio. |
| CR | `cr_level` | 0.55 | Cuerpo de cuerda. |
| CR | `cr_material` | 0 String | Material base. |
| CR | `cr_decay_s` | 8.0 | Cola larga. |
| CR | `cr_damping` | 0.55 | Oscuro. |
| CR | `cr_brightness` | 0.30 | Sin brillo. |
| CR | `cr_inharmonic` | 0.15 | Casi armónico. |
| CR | `cr_bow` | 0.35 | Excitación frotada. |
| CR | `cr_spread` | 0.65 | Ancho. |
| CA | `ca_on` | true | Capa principal. |
| CA | `ca_level` | 0.45 | Presente. |
| CA | `ca_evolution` | 0.22 | Deriva lenta. |
| CA | `ca_choir` | 0.80 | Coro. |
| CA | `ca_formant` | 0.20 | Voz oscura. |
| CA | `ca_voices` | 3 | Tres air voices. |
| CA | `ca_detune` | 14 ct | Coro ancho. |
| PT | `pt_level` | 0.25 | Ataque suave. |
| PT | `pt_character` | 2 Bow | Arco. |
| PT | `pt_decay_ms` | 800 | Entrada lenta. |
| PT | `pt_random` | 0.12 | Variación. |
| PT | `pt_resonator_send` | 0.80 | Alimenta CR. |
| TM | `tm_division` | 1 1/2 | Muy lento. |
| TM | `tm_step_count` | 8 | Ocho pasos. |
| TM | `tm_chaos` | 0.08 | Deriva baja. |
| TM | `tm_cutoff_depth` | 0.22 | Respiración. |
| TM | `tm_collapse_depth` | 0.18 | Colapso leve. |
| TM | `tm2_depth` | 0.22 | Deriva. |
| TC | `tc_amount` | 0.22 | Difusión. |
| TC | `tc_freeze` | false | Sin freeze. |
| TC | `tc_routing` | 1 Send | Wet paralelo. |
| TC | `tc_feedback` | 0.42 | Cola media. |
| TC | `tc_diffusion` | 0.50 | Difusión media. |
| TC | `tc_blur` | 0.35 | Smear leve. |
| TC | `tc_mix` | 0.25 | Wet bajo. |
| Chain | `reverb_mode` | 1 Hall | Sala grande. |
| Chain | `reverb_mix` | 0.38 | Espacio. |
| Chain | `reverb_decay_s` | 8.0 | Cola larga. |
| Chain | `chorus_mix` | 0.25 | Coro. |
| Chain | `chorus_depth` | 0.45 | Movimiento. |
| Chain | `chain_tone` | -0.15 | Oscuro. |
| Chain | `chain_drive` | 0.08 | Limpio. |
| Advanced | `oversample` | 1 2× | Normal. |
| Advanced | `quality` | 1 Normal | Normal. |
| Advanced | `rng_seed` | 1202 | Reproducible. |
| Advanced | `resonator_modes` | 8 | Ocho modos. |
| Macros | `macro_fracture` | 0.5 | Neutro. |
| Macros | `macro_resonance` | 0.5 | Neutro. |
| Macros | `macro_atmosphere` | 0.5 | Neutro. |
| Macros | `macro_collapse` | 0.5 | Neutro. |
| Macros | `macro_motion` | 0.5 | Neutro. |
| Macros | `macro_tone` | 0.5 | Neutro. |

#### 3.4.3 Chronos Bloom — Pulse

**Intención.** Floración rítmica sincronizada: el filtro se abre en 1/8, el
pulso de TC acentúa 1/16 y la resonancia responde. Debe sentirse vivo sin ser
un arpegio melódico.

**Motores.** TM (LFO/step) lidera; TC (pulse) da el rebote; CR da cuerpo. PT
Click marca el inicio de cada gesto.

**Demos.** G5 (pulso a 120 BPM) y G6 (macro sweep). En G5 la división 1/8 debe
coincidir con el host; sin host, fallback 120 BPM.

| Grupo | ID | Valor | Comentario |
| --- | --- | --- | --- |
| Main | `master_gain` | -6.5 | Pico rítmico. |
| Main | `master_width` | 1.0 | Centrado. |
| Main | `voice_mode` | 0 Poly | Acordes rítmicos. |
| Main | `voice_count` | 16 | Polifonía. |
| Main | `glide_ms` | 0 | Sin glide. |
| Main | `key_track` | 0.5 | Neutro. |
| Main | `velocity_sens` | 0.70 | Acentos. |
| Main | `aftertouch_collapse` | 0.10 | Leve. |
| Main | `modwheel_collapse` | 0.15 | Leve. |
| DF | `df_level` | 0.62 | Fuente. |
| DF | `df_wave` | 2 Pulse | Filo rítmico. |
| DF | `df_fracture` | 0.25 | Textura. |
| DF | `df_fold` | 0.08 | Casi limpio. |
| DF | `df_detune` | 6 ct | Ancho. |
| DF | `df_sub_level` | 0.10 | Peso. |
| DF | `df_sub_octave` | 1 | Una octava. |
| DF | `df_noise_level` | 0.02 | Aire. |
| DF | `df_drive` | 0.18 | Color. |
| CR | `cr_level` | 0.58 | Cuerpo. |
| CR | `cr_material` | 0 String | Cuerda. |
| CR | `cr_decay_s` | 1.8 | Cuerpo corto. |
| CR | `cr_damping` | 0.40 | Medio. |
| CR | `cr_brightness` | 0.60 | Abierto. |
| CR | `cr_inharmonic` | 0.20 | Casi armónico. |
| CR | `cr_bow` | 0.0 | Sin arco. |
| CR | `cr_spread` | 0.60 | Ancho. |
| CA | `ca_on` | true | Aire. |
| CA | `ca_level` | 0.18 | Bajo. |
| CA | `ca_evolution` | 0.40 | Evolución. |
| CA | `ca_choir` | 0.10 | Apenas coro. |
| CA | `ca_formant` | 0.35 | Voz media. |
| CA | `ca_voices` | 2 | Dos air voices. |
| PT | `pt_level` | 0.55 | Ataque. |
| PT | `pt_character` | 0 Click | Click. |
| PT | `pt_decay_ms` | 90 | Muy corto. |
| PT | `pt_random` | 0.15 | Variación. |
| PT | `pt_resonator_send` | 0.75 | Alimenta CR. |
| TM | `tm_sync` | true | Sincronizado al host. |
| TM | `tm_division` | 3 1/8 | Pulso principal. |
| TM | `tm_step_count` | 8 | Ocho pasos. |
| TM | `tm_chaos` | 0.12 | Bajo. |
| TM | `tm_cutoff_depth` | 0.50 | Filtro que respira. |
| TM | `tm_collapse_depth` | 0.25 | Colapso rítmico. |
| TM | `tm2_depth` | 0.10 | Deriva. |
| TC | `tc_amount` | 0.30 | Rebote. |
| TC | `tc_freeze` | false | Sin freeze. |
| TC | `tc_routing` | 2 Parallel | Dry/wet paralelo. |
| TC | `tc_feedback` | 0.40 | Repetición. |
| TC | `tc_diffusion` | 0.55 | Difusión. |
| TC | `tc_blur` | 0.30 | Smear. |
| TC | `tc_mix` | 0.28 | Balance. |
| TC | `tc_pulse_division` | 4 1/16 | Pulso. |
| TC | `tc_pulse_depth` | 0.35 | Profundidad. |
| Chain | `reverb_mode` | 0 Plate | Plate corto. |
| Chain | `reverb_mix` | 0.30 | Espacio. |
| Chain | `reverb_decay_s` | 3.5 | Cola media. |
| Chain | `chorus_mix` | 0.20 | Movimiento. |
| Chain | `chain_tone` | 0.10 | Abierto. |
| Chain | `chain_drive` | 0.10 | Color. |
| Advanced | `oversample` | 1 2× | Normal. |
| Advanced | `quality` | 1 Normal | Normal. |
| Advanced | `rng_seed` | 1303 | Reproducible. |
| Advanced | `resonator_modes` | 8 | Ocho modos. |
| Macros | `macro_fracture` | 0.5 | Neutro. |
| Macros | `macro_resonance` | 0.5 | Neutro. |
| Macros | `macro_atmosphere` | 0.5 | Neutro. |
| Macros | `macro_collapse` | 0.5 | Neutro. |
| Macros | `macro_motion` | 0.5 | Neutro. |
| Macros | `macro_tone` | 0.5 | Neutro. |

#### 3.4.4 Glass Cathedral — Glass

**Intención.** Vidrio inarmónico, brillante pero controlado, con espacio amplio.
El ataque es de Strike; la cola es de CR Glass y reverb Plate.

**Motores.** CR (Glass, inharmonic, spread) y CA (air/octave). DF y PT solo
excitan. El chorus y el Plate abren el estéreo.

**Demos.** G2 (acorde) y G8 (mono/width). En G2 debe haber dispersión sin
cancelación; en G8 el mono no debe colapsar.

| Grupo | ID | Valor | Comentario |
| --- | --- | --- | --- |
| Main | `master_gain` | -7.5 | Brillo con headroom. |
| Main | `master_width` | 1.20 | Muy ancho. |
| Main | `voice_mode` | 0 Poly | Acordes de vidrio. |
| Main | `voice_count` | 16 | Polifonía. |
| Main | `glide_ms` | 0 | Sin glide. |
| Main | `key_track` | 0.55 | Estable. |
| Main | `velocity_sens` | 0.55 | Dinámica media. |
| Main | `aftertouch_collapse` | 0.10 | Leve. |
| Main | `modwheel_collapse` | 0.10 | Leve. |
| DF | `df_level` | 0.48 | Excitación. |
| DF | `df_wave` | 3 Triangle | Suave. |
| DF | `df_fracture` | 0.18 | Textura. |
| DF | `df_fold` | 0.05 | Casi limpio. |
| DF | `df_detune` | 8 ct | Ancho. |
| DF | `df_sub_level` | 0.0 | Sin sub. |
| DF | `df_noise_level` | 0.03 | Aire. |
| DF | `df_drive` | 0.10 | Limpio. |
| CR | `cr_level` | 0.75 | Protagonista. |
| CR | `cr_material` | 1 Glass | Vidrio. |
| CR | `cr_decay_s` | 6.0 | Cola larga. |
| CR | `cr_damping` | 0.25 | Brillante. |
| CR | `cr_brightness` | 0.80 | Alto. |
| CR | `cr_inharmonic` | 0.70 | Muy inarmónico. |
| CR | `cr_bow` | 0.10 | Casi sin arco. |
| CR | `cr_spread` | 0.80 | Muy ancho. |
| CA | `ca_on` | true | Aire. |
| CA | `ca_level` | 0.35 | Presente. |
| CA | `ca_evolution` | 0.35 | Deriva. |
| CA | `ca_choir` | 0.20 | Poco coro. |
| CA | `ca_formant` | 0.40 | Voz media. |
| CA | `ca_voices` | 4 | Cuatro air voices. |
| CA | `ca_octave_mix` | 0.25 | Octava arriba. |
| PT | `pt_level` | 0.50 | Ataque. |
| PT | `pt_character` | 1 Strike | Golpe. |
| PT | `pt_decay_ms` | 220 | Corto. |
| PT | `pt_random` | 0.10 | Variación. |
| PT | `pt_resonator_send` | 0.90 | Mucha excitación. |
| TM | `tm_division` | 2 1/4 | Lento. |
| TM | `tm_step_count` | 8 | Ocho pasos. |
| TM | `tm_chaos` | 0.06 | Bajo. |
| TM | `tm_cutoff_depth` | 0.20 | Apertura. |
| TM | `tm_collapse_depth` | 0.12 | Leve. |
| TM | `tm2_depth` | 0.20 | Deriva. |
| TC | `tc_amount` | 0.20 | Difusión. |
| TC | `tc_freeze` | false | Sin freeze. |
| TC | `tc_routing` | 1 Send | Wet paralelo. |
| TC | `tc_feedback` | 0.38 | Cola. |
| TC | `tc_diffusion` | 0.60 | Difusión. |
| TC | `tc_blur` | 0.40 | Smear. |
| TC | `tc_mix` | 0.22 | Wet bajo. |
| Chain | `reverb_mode` | 0 Plate | Plate. |
| Chain | `reverb_mix` | 0.42 | Espacio. |
| Chain | `reverb_decay_s` | 7.0 | Largo. |
| Chain | `chorus_mix` | 0.30 | Movimiento. |
| Chain | `chorus_depth` | 0.50 | Ancho. |
| Chain | `chain_tone` | 0.25 | Brillante. |
| Chain | `chain_drive` | 0.06 | Limpio. |
| Advanced | `oversample` | 1 2× | Normal. |
| Advanced | `quality` | 2 High | Modos altos. |
| Advanced | `rng_seed` | 1404 | Reproducible. |
| Advanced | `resonator_modes` | 12 | Doce modos. |
| Macros | `macro_fracture` | 0.5 | Neutro. |
| Macros | `macro_resonance` | 0.5 | Neutro. |
| Macros | `macro_atmosphere` | 0.5 | Neutro. |
| Macros | `macro_collapse` | 0.5 | Neutro. |
| Macros | `macro_motion` | 0.5 | Neutro. |
| Macros | `macro_tone` | 0.5 | Neutro. |

#### 3.4.5 Signal Requiem — Noir

**Intención.** Textura íntima y colapsada, con madera, aire y una cola que se
deshace. Debe sonar cerca, no épico.

**Motores.** DF triangle, CR Wood y TC Serial. CA aporta apenas aire; PT Strike
marca el inicio. La voz es mono legato para forzar interpretación.

**Demos.** G4 (notas aisladas) y G10 (velocity/AT). En G4 el key tracking y el
legato deben sostener el timbre sin pelear.

| Grupo | ID | Valor | Comentario |
| --- | --- | --- | --- |
| Main | `master_gain` | -8.0 | Íntimo. |
| Main | `master_width` | 0.85 | Estrecho. |
| Main | `voice_mode` | 2 Legato | Monofónico expresivo. |
| Main | `voice_count` | 1 | Una voz. |
| Main | `glide_ms` | 80 | Legato. |
| Main | `key_track` | 0.60 | Cuerpo. |
| Main | `velocity_sens` | 0.70 | Expresión. |
| Main | `aftertouch_collapse` | 0.25 | Presión. |
| Main | `modwheel_collapse` | 0.35 | Modwheel. |
| DF | `df_level` | 0.65 | Fuente. |
| DF | `df_wave` | 3 Triangle | Madera. |
| DF | `df_fracture` | 0.35 | Textura. |
| DF | `df_fold` | 0.12 | Leve. |
| DF | `df_detune` | 4 ct | Estrecho. |
| DF | `df_sub_level` | 0.25 | Peso. |
| DF | `df_sub_octave` | 1 | Una octava. |
| DF | `df_noise_level` | 0.04 | Aire. |
| DF | `df_noise_color` | 1 Pink | Suave. |
| DF | `df_drive` | 0.28 | Saturación. |
| CR | `cr_level` | 0.55 | Cuerpo. |
| CR | `cr_material` | 3 Wood | Madera. |
| CR | `cr_decay_s` | 4.0 | Cola media. |
| CR | `cr_damping` | 0.45 | Oscuro. |
| CR | `cr_brightness` | 0.30 | Sin brillo. |
| CR | `cr_inharmonic` | 0.35 | Madera. |
| CR | `cr_bow` | 0.15 | Poco arco. |
| CR | `cr_spread` | 0.45 | Estrecho. |
| CA | `ca_on` | true | Aire. |
| CA | `ca_level` | 0.15 | Muy bajo. |
| CA | `ca_evolution` | 0.15 | Deriva. |
| CA | `ca_choir` | 0.30 | Sombra vocal. |
| CA | `ca_formant` | 0.25 | Oscuro. |
| CA | `ca_voices` | 2 | Dos voces. |
| PT | `pt_level` | 0.35 | Ataque. |
| PT | `pt_character` | 1 Strike | Golpe. |
| PT | `pt_decay_ms` | 140 | Corto. |
| PT | `pt_random` | 0.20 | Variación. |
| PT | `pt_resonator_send` | 0.80 | Alimenta CR. |
| TM | `tm_division` | 3 1/8 | Movimiento. |
| TM | `tm_step_count` | 8 | Ocho pasos. |
| TM | `tm_chaos` | 0.18 | Moderado. |
| TM | `tm_cutoff_depth` | 0.18 | Leve. |
| TM | `tm_collapse_depth` | 0.30 | Colapso. |
| TM | `tm2_depth` | 0.12 | Deriva. |
| TC | `tc_amount` | 0.55 | Colapso. |
| TC | `tc_freeze` | false | Sin freeze. |
| TC | `tc_routing` | 0 Serial | Crossfade. |
| TC | `tc_feedback` | 0.50 | Repetición. |
| TC | `tc_diffusion` | 0.55 | Difusión. |
| TC | `tc_damping` | 0.70 | Oscuro. |
| TC | `tc_blur` | 0.50 | Smear. |
| TC | `tc_mix` | 0.40 | Wet. |
| Chain | `reverb_mode` | 1 Hall | Sala. |
| Chain | `reverb_mix` | 0.25 | Poca. |
| Chain | `reverb_decay_s` | 3.0 | Corta. |
| Chain | `chorus_mix` | 0.0 | Sin chorus. |
| Chain | `chain_tone` | -0.30 | Oscuro. |
| Chain | `chain_drive` | 0.18 | Saturación. |
| Advanced | `oversample` | 1 2× | Normal. |
| Advanced | `quality` | 1 Normal | Normal. |
| Advanced | `rng_seed` | 1505 | Reproducible. |
| Advanced | `resonator_modes` | 8 | Ocho modos. |
| Macros | `macro_fracture` | 0.5 | Neutro. |
| Macros | `macro_resonance` | 0.5 | Neutro. |
| Macros | `macro_atmosphere` | 0.5 | Neutro. |
| Macros | `macro_collapse` | 0.5 | Neutro. |
| Macros | `macro_motion` | 0.5 | Neutro. |
| Macros | `macro_tone` | 0.5 | Neutro. |

#### 3.4.6 Orbital Dust — Cosmic

**Intención.** Polvo cósmico: aire, ruido y deriva muy lenta, con un espacio
enorme. No hay ataque claro; el sonido aparece y se va.

**Motores.** CA (air/noise/voices) y TM2 (drift). Chain reverb Hall es parte del
motor, no un adorno. DF y CR son apenas una sombra tonal.

**Demos.** G3 (pad largo) y G7 (sin transporte). En G7 la deriva debe seguir sin
transporte y sin saltos.

| Grupo | ID | Valor | Comentario |
| --- | --- | --- | --- |
| Main | `master_gain` | -8.0 | Capa amplia. |
| Main | `master_width` | 1.30 | Muy ancho. |
| Main | `voice_mode` | 0 Poly | Acordes. |
| Main | `voice_count` | 16 | Densidad. |
| Main | `glide_ms` | 40 | Entradas suaves. |
| Main | `key_track` | 0.50 | Neutro. |
| Main | `velocity_sens` | 0.35 | Poca dinámica. |
| Main | `aftertouch_collapse` | 0.10 | Leve. |
| Main | `modwheel_collapse` | 0.20 | Leve. |
| DF | `df_level` | 0.35 | Sombra tonal. |
| DF | `df_wave` | 4 Sine | Suave. |
| DF | `df_fracture` | 0.10 | Casi limpio. |
| DF | `df_fold` | 0.0 | Sin fold. |
| DF | `df_detune` | 6 ct | Ancho. |
| DF | `df_sub_level` | 0.05 | Casi nada. |
| DF | `df_noise_level` | 0.08 | Aire. |
| DF | `df_noise_color` | 1 Pink | Suave. |
| DF | `df_drive` | 0.08 | Limpio. |
| CR | `cr_level` | 0.35 | Sombra. |
| CR | `cr_material` | 4 Stone | Piedra. |
| CR | `cr_decay_s` | 5.0 | Cola. |
| CR | `cr_damping` | 0.60 | Oscuro. |
| CR | `cr_brightness` | 0.35 | Bajo. |
| CR | `cr_inharmonic` | 0.50 | Inarmónico. |
| CR | `cr_bow` | 0.20 | Poco arco. |
| CR | `cr_spread` | 0.70 | Ancho. |
| CA | `ca_on` | true | Protagonista. |
| CA | `ca_level` | 0.70 | Alto. |
| CA | `ca_evolution` | 0.15 | Deriva lenta. |
| CA | `ca_choir` | 0.35 | Coro. |
| CA | `ca_formant` | 0.45 | Voz. |
| CA | `ca_noise` | 0.50 | Ruido. |
| CA | `ca_voices` | 4 | Cuatro voces. |
| CA | `ca_detune` | 22 ct | Muy ancho. |
| PT | `pt_level` | 0.20 | Casi sin ataque. |
| PT | `pt_character` | 3 Breath | Aire. |
| PT | `pt_decay_ms` | 600 | Largo. |
| PT | `pt_random` | 0.25 | Variación. |
| PT | `pt_resonator_send` | 0.60 | Alimenta CR. |
| TM | `tm_division` | 0 1/1 | Muy lento. |
| TM | `tm_step_count` | 8 | Ocho pasos. |
| TM | `tm_chaos` | 0.05 | Bajo. |
| TM | `tm_cutoff_depth` | 0.12 | Leve. |
| TM | `tm_collapse_depth` | 0.10 | Leve. |
| TM | `tm2_depth` | 0.40 | Drift principal. |
| TC | `tc_amount` | 0.25 | Difusión. |
| TC | `tc_freeze` | false | Sin freeze. |
| TC | `tc_routing` | 1 Send | Wet paralelo. |
| TC | `tc_feedback` | 0.45 | Cola. |
| TC | `tc_diffusion` | 0.65 | Difusión. |
| TC | `tc_blur` | 0.45 | Smear. |
| TC | `tc_mix` | 0.30 | Wet. |
| Chain | `reverb_mode` | 1 Hall | Hall enorme. |
| Chain | `reverb_mix` | 0.45 | Mucho espacio. |
| Chain | `reverb_decay_s` | 10.0 | Muy largo. |
| Chain | `chorus_mix` | 0.35 | Movimiento. |
| Chain | `chorus_depth` | 0.55 | Ancho. |
| Chain | `chain_tone` | 0.05 | Neutro. |
| Chain | `chain_drive` | 0.05 | Limpio. |
| Advanced | `oversample` | 1 2× | Normal. |
| Advanced | `quality` | 2 High | Calidad alta. |
| Advanced | `rng_seed` | 1606 | Reproducible. |
| Advanced | `resonator_modes` | 8 | Ocho modos. |
| Macros | `macro_fracture` | 0.5 | Neutro. |
| Macros | `macro_resonance` | 0.5 | Neutro. |
| Macros | `macro_atmosphere` | 0.5 | Neutro. |
| Macros | `macro_collapse` | 0.5 | Neutro. |
| Macros | `macro_motion` | 0.5 | Neutro. |
| Macros | `macro_tone` | 0.5 | Neutro. |

#### 3.4.7 Temporal Rip — Collapse

**Intención.** Colapso extremo con smear, feedback y repetición difusa. Es la
firma del instrumento: el tiempo se estira, pero no se rompe.

**Motores.** TC lidera (amount alto, diffusion/blur altos); TM Random alimenta
el caos; DF Fractured y PT Shatter dan material. CR y CA son el barniz.

**Demos.** G9 (freeze) y G6 (macro sweep). En G9 el freeze debe entrar sin click;
en G6 el macro_collapse puede tocar el techo y debe seguir estable.

| Grupo | ID | Valor | Comentario |
| --- | --- | --- | --- |
| Main | `master_gain` | -9.0 | Mucho wet. |
| Main | `master_width` | 1.10 | Ancho. |
| Main | `voice_mode` | 0 Poly | Acordes. |
| Main | `voice_count` | 16 | Polifonía. |
| Main | `glide_ms` | 0 | Sin glide. |
| Main | `key_track` | 0.50 | Neutro. |
| Main | `velocity_sens` | 0.60 | Media. |
| Main | `aftertouch_collapse` | 0.60 | Muy expresivo. |
| Main | `modwheel_collapse` | 0.70 | Muy expresivo. |
| DF | `df_level` | 0.55 | Fuente. |
| DF | `df_wave` | 5 Fractured | Roto. |
| DF | `df_fracture` | 0.70 | Muy fracturado. |
| DF | `df_fold` | 0.40 | Fold. |
| DF | `df_detune` | 12 ct | Ancho. |
| DF | `df_sub_level` | 0.10 | Peso. |
| DF | `df_noise_level` | 0.10 | Aire. |
| DF | `df_drive` | 0.30 | Saturación. |
| CR | `cr_level` | 0.50 | Cuerpo. |
| CR | `cr_material` | 2 Metal | Metal. |
| CR | `cr_decay_s` | 5.0 | Cola. |
| CR | `cr_damping` | 0.50 | Media. |
| CR | `cr_brightness` | 0.45 | Media. |
| CR | `cr_inharmonic` | 0.60 | Inarmónico. |
| CR | `cr_bow` | 0.10 | Poco. |
| CR | `cr_spread` | 0.70 | Ancho. |
| CA | `ca_on` | true | Textura. |
| CA | `ca_level` | 0.30 | Media. |
| CA | `ca_evolution` | 0.50 | Evolución alta. |
| CA | `ca_choir` | 0.20 | Poco coro. |
| CA | `ca_formant` | 0.50 | Voz. |
| CA | `ca_noise` | 0.30 | Ruido. |
| PT | `pt_level` | 0.60 | Ataque. |
| PT | `pt_character` | 4 Shatter | Fragmentos. |
| PT | `pt_decay_ms` | 350 | Medio. |
| PT | `pt_random` | 0.30 | Variación. |
| PT | `pt_resonator_send` | 0.80 | Alimenta CR. |
| TM | `tm_division` | 4 1/16 | Rápido. |
| TM | `tm_step_count` | 16 | 16 pasos. |
| TM | `tm_chaos` | 0.35 | Alto. |
| TM | `tm_cutoff_depth` | 0.35 | Filtro. |
| TM | `tm_collapse_depth` | 0.50 | Colapso. |
| TM | `tm2_depth` | 0.25 | Deriva. |
| TC | `tc_amount` | 0.85 | Muy alto. |
| TC | `tc_freeze` | false | Sin freeze. |
| TC | `tc_routing` | 0 Serial | Crossfade. |
| TC | `tc_feedback` | 0.70 | Alta. |
| TC | `tc_diffusion` | 0.80 | Alta. |
| TC | `tc_damping` | 0.40 | Evita agudos. |
| TC | `tc_blur` | 0.80 | Mucho smear. |
| TC | `tc_mix` | 0.70 | Muy wet. |
| TC | `tc_pulse_division` | 4 1/16 | Pulso. |
| TC | `tc_pulse_depth` | 0.20 | Leve. |
| Chain | `reverb_mode` | 1 Hall | Hall. |
| Chain | `reverb_mix` | 0.35 | Espacio. |
| Chain | `reverb_decay_s` | 9.0 | Largo. |
| Chain | `chorus_mix` | 0.20 | Poco. |
| Chain | `chain_tone` | 0.0 | Neutro. |
| Chain | `chain_drive` | 0.20 | Saturación. |
| Advanced | `oversample` | 1 2× | Normal. |
| Advanced | `quality` | 1 Normal | Normal. |
| Advanced | `rng_seed` | 1707 | Reproducible. |
| Advanced | `resonator_modes` | 8 | Ocho modos. |
| Macros | `macro_fracture` | 0.5 | Neutro. |
| Macros | `macro_resonance` | 0.5 | Neutro. |
| Macros | `macro_atmosphere` | 0.5 | Neutro. |
| Macros | `macro_collapse` | 0.5 | Neutro. |
| Macros | `macro_motion` | 0.5 | Neutro. |
| Macros | `macro_tone` | 0.5 | Neutro. |

#### 3.4.8 Carbon Aria — Hybrid

**Intención.** Voz sintética sobre madera: formantes de CA, coro y cuerpo de CR
Wood. Debe sonar orgánico y cercano, no como un pad de coro genérico.

**Motores.** CA (choir/formant) y CR (Wood/bow) son el híbrido. Chain chorus
pega las capas; PT Breath da entrada. DF es el soporte.

**Demos.** G4 (notas aisladas) y G10 (velocity/AT). En G4 la formante debe
seguir la nota sin volverse un órgano.

| Grupo | ID | Valor | Comentario |
| --- | --- | --- | --- |
| Main | `master_gain` | -7.0 | Capas. |
| Main | `master_width` | 1.05 | Ancho. |
| Main | `voice_mode` | 0 Poly | Acordes. |
| Main | `voice_count` | 16 | Polifonía. |
| Main | `glide_ms` | 30 | Suave. |
| Main | `key_track` | 0.55 | Estable. |
| Main | `velocity_sens` | 0.60 | Media. |
| Main | `aftertouch_collapse` | 0.05 | Leve. |
| Main | `modwheel_collapse` | 0.10 | Leve. |
| DF | `df_level` | 0.50 | Soporte. |
| DF | `df_wave` | 0 Saw | Base. |
| DF | `df_fracture` | 0.20 | Textura. |
| DF | `df_fold` | 0.05 | Leve. |
| DF | `df_detune` | 5 ct | Ancho. |
| DF | `df_sub_level` | 0.10 | Peso. |
| DF | `df_noise_level` | 0.03 | Aire. |
| DF | `df_noise_color` | 1 Pink | Suave. |
| DF | `df_drive` | 0.15 | Color. |
| CR | `cr_level` | 0.60 | Cuerpo. |
| CR | `cr_material` | 3 Wood | Madera. |
| CR | `cr_decay_s` | 5.0 | Cola. |
| CR | `cr_damping` | 0.40 | Media. |
| CR | `cr_brightness` | 0.40 | Media. |
| CR | `cr_inharmonic` | 0.30 | Madera. |
| CR | `cr_bow` | 0.50 | Arco. |
| CR | `cr_spread` | 0.60 | Ancho. |
| CA | `ca_on` | true | Voz. |
| CA | `ca_level` | 0.55 | Presente. |
| CA | `ca_evolution` | 0.25 | Deriva. |
| CA | `ca_choir` | 0.90 | Coro. |
| CA | `ca_formant` | 0.65 | Formante. |
| CA | `ca_voices` | 3 | Tres voces. |
| PT | `pt_level` | 0.30 | Entrada. |
| PT | `pt_character` | 3 Breath | Aire. |
| PT | `pt_decay_ms` | 400 | Medio. |
| PT | `pt_random` | 0.12 | Variación. |
| PT | `pt_resonator_send` | 0.70 | Alimenta CR. |
| TM | `tm_division` | 2 1/4 | Lento. |
| TM | `tm_step_count` | 8 | Ocho pasos. |
| TM | `tm_chaos` | 0.06 | Bajo. |
| TM | `tm_cutoff_depth` | 0.20 | Leve. |
| TM | `tm_collapse_depth` | 0.08 | Leve. |
| TM | `tm2_depth` | 0.15 | Deriva. |
| TC | `tc_amount` | 0.20 | Difusión. |
| TC | `tc_freeze` | false | Sin freeze. |
| TC | `tc_routing` | 1 Send | Wet paralelo. |
| TC | `tc_feedback` | 0.35 | Cola. |
| TC | `tc_diffusion` | 0.45 | Media. |
| TC | `tc_blur` | 0.25 | Poco. |
| TC | `tc_mix` | 0.20 | Wet bajo. |
| Chain | `reverb_mode` | 1 Hall | Hall. |
| Chain | `reverb_mix` | 0.32 | Espacio. |
| Chain | `reverb_decay_s` | 5.0 | Medio. |
| Chain | `chorus_mix` | 0.40 | Coro. |
| Chain | `chorus_depth` | 0.45 | Movimiento. |
| Chain | `chain_tone` | -0.05 | Cálido. |
| Chain | `chain_drive` | 0.10 | Color. |
| Advanced | `oversample` | 1 2× | Normal. |
| Advanced | `quality` | 1 Normal | Normal. |
| Advanced | `rng_seed` | 1808 | Reproducible. |
| Advanced | `resonator_modes` | 8 | Ocho modos. |
| Macros | `macro_fracture` | 0.5 | Neutro. |
| Macros | `macro_resonance` | 0.5 | Neutro. |
| Macros | `macro_atmosphere` | 0.5 | Neutro. |
| Macros | `macro_collapse` | 0.5 | Neutro. |
| Macros | `macro_motion` | 0.5 | Neutro. |
| Macros | `macro_tone` | 0.5 | Neutro. |

#### 3.4.9 Event Horizon — Drone

**Intención.** Sub enorme, freeze y gravedad. El aire se vuelve presión física;
el sonido no avanza, pesa.

**Motores.** DF sub (dos octavas) y TC freeze. CR Stone da cuerpo; CA y reverb
construyen el espacio. PT Strike es el único evento.

**Demos.** G3 (pad) y G9 (freeze). En G9 el freeze debe congelar sin llenar de
DC ni disparar el limiter.

| Grupo | ID | Valor | Comentario |
| --- | --- | --- | --- |
| Main | `master_gain` | -9.0 | Sub con headroom. |
| Main | `master_width` | 1.0 | Centrado. |
| Main | `voice_mode` | 0 Poly | Acordes. |
| Main | `voice_count` | 16 | Polifonía. |
| Main | `glide_ms` | 60 | Lento. |
| Main | `key_track` | 0.50 | Neutro. |
| Main | `velocity_sens` | 0.40 | Poca dinámica. |
| Main | `aftertouch_collapse` | 0.30 | Presión. |
| Main | `modwheel_collapse` | 0.40 | Modwheel. |
| DF | `df_level` | 0.70 | Fuente. |
| DF | `df_wave` | 4 Sine | Sub limpio. |
| DF | `df_fracture` | 0.20 | Textura. |
| DF | `df_fold` | 0.10 | Leve. |
| DF | `df_detune` | 3 ct | Estrecho. |
| DF | `df_sub_level` | 0.90 | Sub enorme. |
| DF | `df_sub_octave` | 2 | Dos octavas. |
| DF | `df_noise_level` | 0.02 | Aire. |
| DF | `df_drive` | 0.20 | Saturación. |
| CR | `cr_level` | 0.45 | Cuerpo. |
| CR | `cr_material` | 4 Stone | Piedra. |
| CR | `cr_decay_s` | 8.0 | Cola. |
| CR | `cr_damping` | 0.60 | Oscuro. |
| CR | `cr_brightness` | 0.25 | Bajo. |
| CR | `cr_inharmonic` | 0.40 | Inarmónico. |
| CR | `cr_bow` | 0.20 | Poco. |
| CR | `cr_spread` | 0.55 | Medio. |
| CA | `ca_on` | true | Aire. |
| CA | `ca_level` | 0.30 | Media. |
| CA | `ca_evolution` | 0.10 | Casi estático. |
| CA | `ca_choir` | 0.30 | Sombra. |
| CA | `ca_formant` | 0.25 | Oscuro. |
| CA | `ca_noise` | 0.25 | Ruido. |
| PT | `pt_level` | 0.50 | Ataque. |
| PT | `pt_character` | 1 Strike | Golpe. |
| PT | `pt_decay_ms` | 300 | Medio. |
| PT | `pt_random` | 0.10 | Variación. |
| PT | `pt_resonator_send` | 0.85 | Alimenta CR. |
| TM | `tm_division` | 0 1/1 | Muy lento. |
| TM | `tm_step_count` | 8 | Ocho pasos. |
| TM | `tm_chaos` | 0.04 | Bajo. |
| TM | `tm_cutoff_depth` | 0.10 | Leve. |
| TM | `tm_collapse_depth` | 0.20 | Colapso. |
| TM | `tm2_depth` | 0.20 | Deriva. |
| TC | `tc_amount` | 0.40 | Colapso. |
| TC | `tc_freeze` | true | Freeze. |
| TC | `tc_freeze_amount` | 0.70 | Freeze alto. |
| TC | `tc_routing` | 0 Serial | Crossfade. |
| TC | `tc_feedback` | 0.65 | Alta. |
| TC | `tc_diffusion` | 0.70 | Alta. |
| TC | `tc_damping` | 0.65 | Oscuro. |
| TC | `tc_blur` | 0.50 | Smear. |
| TC | `tc_mix` | 0.40 | Wet. |
| Chain | `reverb_mode` | 1 Hall | Hall. |
| Chain | `reverb_mix` | 0.30 | Espacio. |
| Chain | `reverb_decay_s` | 12.0 | Muy largo. |
| Chain | `chorus_mix` | 0.0 | Sin chorus. |
| Chain | `chain_tone` | -0.20 | Oscuro. |
| Chain | `chain_drive` | 0.08 | Limpio. |
| Advanced | `oversample` | 1 2× | Normal. |
| Advanced | `quality` | 1 Normal | Normal. |
| Advanced | `rng_seed` | 1909 | Reproducible. |
| Advanced | `resonator_modes` | 8 | Ocho modos. |
| Macros | `macro_fracture` | 0.5 | Neutro. |
| Macros | `macro_resonance` | 0.5 | Neutro. |
| Macros | `macro_atmosphere` | 0.5 | Neutro. |
| Macros | `macro_collapse` | 0.5 | Neutro. |
| Macros | `macro_motion` | 0.5 | Neutro. |
| Macros | `macro_tone` | 0.5 | Neutro. |

#### 3.4.10 Last Light — Noir

**Intención.** Textura escasa, final de película: madera, aire y silencio
activo. Debe dejar espacio; el oyente completa lo que falta.

**Motores.** CA y CR son el centro; Chain reverb Hall y PT Breath dan la
sensación de sala. DF apenas sostiene.

**Demos.** G4 (notas aisladas) y G6 (macro sweep). En G6 el macro_atmosphere
debe abrir sin tapar el silencio.

| Grupo | ID | Valor | Comentario |
| --- | --- | --- | --- |
| Main | `master_gain` | -7.0 | Headroom. |
| Main | `master_width` | 0.95 | Casi mono. |
| Main | `voice_mode` | 0 Poly | Acordes. |
| Main | `voice_count` | 16 | Polifonía. |
| Main | `glide_ms` | 0 | Sin glide. |
| Main | `key_track` | 0.50 | Neutro. |
| Main | `velocity_sens` | 0.45 | Suave. |
| Main | `aftertouch_collapse` | 0.10 | Leve. |
| Main | `modwheel_collapse` | 0.10 | Leve. |
| DF | `df_level` | 0.50 | Sombra. |
| DF | `df_wave` | 3 Triangle | Suave. |
| DF | `df_fracture` | 0.10 | Casi limpio. |
| DF | `df_fold` | 0.0 | Sin fold. |
| DF | `df_detune` | 6 ct | Ancho. |
| DF | `df_sub_level` | 0.05 | Casi nada. |
| DF | `df_noise_level` | 0.04 | Aire. |
| DF | `df_noise_color` | 1 Pink | Suave. |
| DF | `df_drive` | 0.10 | Limpio. |
| CR | `cr_level` | 0.40 | Cuerpo. |
| CR | `cr_material` | 3 Wood | Madera. |
| CR | `cr_decay_s` | 6.0 | Cola. |
| CR | `cr_damping` | 0.55 | Oscuro. |
| CR | `cr_brightness` | 0.30 | Bajo. |
| CR | `cr_inharmonic` | 0.25 | Madera. |
| CR | `cr_bow` | 0.25 | Poco arco. |
| CR | `cr_spread` | 0.50 | Estrecho. |
| CA | `ca_on` | true | Aire. |
| CA | `ca_level` | 0.35 | Presente. |
| CA | `ca_evolution` | 0.12 | Casi estático. |
| CA | `ca_choir` | 0.40 | Coro. |
| CA | `ca_formant` | 0.30 | Oscuro. |
| CA | `ca_voices` | 2 | Dos voces. |
| PT | `pt_level` | 0.20 | Casi nada. |
| PT | `pt_character` | 3 Breath | Aire. |
| PT | `pt_decay_ms` | 500 | Largo. |
| PT | `pt_random` | 0.15 | Variación. |
| PT | `pt_resonator_send` | 0.60 | Alimenta CR. |
| TM | `tm_division` | 0 1/1 | Muy lento. |
| TM | `tm_step_count` | 8 | Ocho pasos. |
| TM | `tm_chaos` | 0.03 | Casi estático. |
| TM | `tm_cutoff_depth` | 0.10 | Leve. |
| TM | `tm_collapse_depth` | 0.08 | Leve. |
| TM | `tm2_depth` | 0.10 | Deriva. |
| TC | `tc_amount` | 0.22 | Difusión. |
| TC | `tc_freeze` | false | Sin freeze. |
| TC | `tc_routing` | 1 Send | Wet paralelo. |
| TC | `tc_feedback` | 0.40 | Cola. |
| TC | `tc_diffusion` | 0.60 | Difusión. |
| TC | `tc_blur` | 0.40 | Smear. |
| TC | `tc_mix` | 0.25 | Wet bajo. |
| Chain | `reverb_mode` | 1 Hall | Hall. |
| Chain | `reverb_mix` | 0.45 | Mucho espacio. |
| Chain | `reverb_decay_s` | 6.0 | Largo. |
| Chain | `chorus_mix` | 0.15 | Poco. |
| Chain | `chain_tone` | -0.10 | Cálido. |
| Chain | `chain_drive` | 0.06 | Limpio. |
| Advanced | `oversample` | 1 2× | Normal. |
| Advanced | `quality` | 1 Normal | Normal. |
| Advanced | `rng_seed` | 2010 | Reproducible. |
| Advanced | `resonator_modes` | 8 | Ocho modos. |
| Macros | `macro_fracture` | 0.5 | Neutro. |
| Macros | `macro_resonance` | 0.5 | Neutro. |
| Macros | `macro_atmosphere` | 0.5 | Neutro. |
| Macros | `macro_collapse` | 0.5 | Neutro. |
| Macros | `macro_motion` | 0.5 | Neutro. |
| Macros | `macro_tone` | 0.5 | Neutro. |

---

## 4. Init, defaults y convivencia con los macros

### 4.1 Preset `Init`

`Init` es el estado de fábrica `FractureParams::default()`. **No** forma parte
de los 10 presets del banco y no cuenta para el conteo inicial.

- Se usa al crear una instancia nueva.
- Se ofrece en la UI como “Init” / “Reset to factory”.
- Todos los parámetros toman el default de §7.
- Los seis macros quedan en `0.5`.
- No tiene categoría propia; si el usuario lo guarda como preset, se usa
  `category: "Hybrid"` y `tags: ["init","factory"]`.
- El banco de fábrica no lo lista; si se agrega, el validador lo excluye del
  conteo de 10.

Valores neutros clave de `Init`:

| ID | Valor | Por qué es neutro |
| --- | --- | --- |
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
| `macro_*` | 0.5 | Neutros. |

### 4.2 Macros: offsets, no reemplazos

Los macros son **offsets de performance**. No reemplazan el valor base del
preset. La fórmula es:

```text
d = (macro - 0.5) * 2        // [-1, +1]
macro en 0.5 => d = 0        // neutro
```

Mapeo exacto de §7.11:

| Macro | Primario | Secundarios |
| --- | --- | --- |
| `macro_fracture` | `df_level += 1.0 * d` | `df_fracture += 0.6 * d`; `df_fold += 0.5 * d` |
| `macro_resonance` | `cr_level += 1.0 * d` | `cr_excitation += 0.5 * d`; `cr_decay_s *= 2^(1.5 * d)` |
| `macro_atmosphere` | `ca_level += 1.0 * d` | `ca_air += 0.5 * d`; `ca_evolution += 0.4 * d` |
| `macro_collapse` | `tc_amount += 1.0 * d` | `tc_feedback += 0.35 * d`; `tc_blur += 0.5 * d` |
| `macro_motion` | `tm_cutoff_depth += 0.5 * d` | `tm_pitch_depth += 0.5 * d`; `tm_chaos += 0.35 * d`; `tm_rate_hz *= 2^(2.0 * d)` |
| `macro_tone` | `chain_tone += 1.0 * d` | `chain_eq_high_db += 6.0 * d`; `reverb_damping -= 0.4 * d`; `df_drive += 0.3 * d` |

Después de los macros se suman performance y `ModFrame`:

```text
tc_amount_eff   = clamp(tc_amount + tm_collapse + at_collapse + mw_collapse)
cr_res_eff      = clamp(cr_resonance + tm_resonance + at_resonance)
df_fracture_eff = clamp(df_fracture + at_timbre + macro_fracture_offset)
```

Todos los resultados se limitan a los rangos de §7. El cálculo se hace una vez
por bloque en `mod_matrix.rs`, no por sample.

### 4.3 Reglas de convivencia

1. **Macro 0.5 = neutro.** No cambia el sonido. En el banco inicial todos los
   presets están en 0.5; por eso las tablas de §3.4 son el sonido efectivo al
   cargar.
2. **El preset guarda la posición del macro.** Si un usuario guarda un preset
   con `macro_collapse = 0.7`, al recargar se aplica el offset correspondiente.
   El validador calcula los valores efectivos.
3. **El macro no reescribe el parámetro base.** Si el usuario mueve
   `macro_fracture`, `df_level` base sigue siendo el del preset; la UI muestra
   base y efectivo.
4. **Suma determinista.** Si varios moduladores tocan el mismo destino, se
   aplican en orden fijo: macros (fracture, resonance, atmosphere, collapse,
   motion, tone), luego TM, luego AT/MW. No hay orden dependiente de la UI.
5. **Clamp permitido, NaN prohibido.** Un macro puede llevar un parámetro al
   límite; el clamp es legal. Un macro no puede producir NaN, Inf, inestabilidad
   del feedback ni un salto audible mayor a 3 dB en un bloque.
6. **Automatización por bloque.** Los macros son automatizables; se aplican por
   bloque y el smoothing evita zipper. No se recalcula el preset por sample.
7. **Carga sin click.** Al cargar un preset se reinitializan smoothers y se
   aplican los valores con el smoothing de §7.12. No se permite un click de
   carga.
8. **Init resetea macros.** “Init” vuelve a 0.5. “Save as” guarda la posición
   actual; el usuario decide si el macro forma parte del sonido.
9. **Sin macros “correctivos”.** Si un preset necesita `macro_tone = 0.8` para
   sonar bien, el diseño debe mover `chain_tone`/EQ base, no el macro.
10. **Macros y freeze.** `macro_collapse` puede subir `tc_feedback`; si el
    preset tiene `tc_freeze=true`, el peor caso (macro=1) debe renderizarse y
    pasar validación de estabilidad.

### 4.4 Valores neutros y presets

- `Init`: 133 defaults, macros 0.5.
- 10 presets: 133 valores explícitos, macros 0.5.
- Un preset de usuario puede usar macros no neutros; se valida igual.
- Un pack de fábrica debe declarar si algún macro no está en 0.5; por defecto,
  la política es 0.5.

---

## 5. Validación

### 5.1 Objetivo y herramientas

La validación tiene dos capas:

1. **Contrato Rust**: `parameter_contract.rs` falla si el conteo, la unicidad,
   los tipos, los rangos o los defaults cambian.
2. **Validador de presets**: `presets/validate.py` lee el banco, el manifiesto
   exportado por el contrato y los renders offline.

Comando objetivo (no implementado en este documento):

```bash
python3 presets/validate.py \
  --bank presets/presets.json \
  --manifest target/parameter_manifest.json \
  --render-dir /tmp/fracture-preset-renders \
  --report /tmp/fracture-preset-report.json
```

Salidas:
- `0`: todo válido.
- `1`: error de schema/contrato/rango/coherencia/audio.
- `2`: error de infraestructura (no se pudo renderizar, falta el manifiesto).

El reporte JSON debe incluir: `status`, `bank_hash`, `manifest_hash`, `presets`,
`errors`, `warnings`, `coverage`, `renders`, `macro_clamps`, `contrast`.

### 5.2 Validación de schema

| Código | Regla | Severidad |
| --- | --- | --- |
| `SCH-001` | `schema` exacto `klyntone.fracture.presets`. | Error |
| `SCH-002` | `version` entero `1`. | Error |
| `SCH-003` | `engine` string no vacío y compatible. | Error |
| `SCH-004` | `value_format` exacto `native`. | Error |
| `SCH-005` | `categories` exactamente las 8, sin duplicados. | Error |
| `SCH-006` | `presets` es array; core exactamente 10. | Error |
| `SCH-007` | `name` único, 1–48 chars, sin espacios extremos. | Error |
| `SCH-008` | `description` 1–160 chars. | Error |
| `SCH-009` | `tags` 1–8 slugs, sin duplicados. | Error |
| `SCH-010` | `category` en la lista. | Error |
| `SCH-011` | `author` opcional, 1–64 chars. | Error si presente inválido |
| `SCH-012` | `macros` solo si existe; 6 claves exactas. | Error |
| `SCH-013` | Sin claves duplicadas en JSON. | Error |
| `SCH-014` | Sin archivos de audio/samples en `presets/`. | Error |

### 5.3 Cobertura de los 133 IDs

El manifiesto se agrupa exactamente así:

| Grupo | IDs | Conteo |
| --- | --- | --- |
| Main + Performance | `master_gain` … `macro_tone` | 21 |
| Digital Fracture | `df_on` … `df_drive` | 15 |
| Cinematic Resonance | `cr_on` … `cr_key_track` | 14 |
| Cosmic Atmosphere | `ca_on` … `ca_phase` | 13 |
| Procedural Transient | `pt_on` … `pt_direct_send` | 9 |
| Temporal Modulation | `tm_on` … `tm2_depth` | 18 |
| Temporal Collapse | `tc_on` … `tc_routing` | 15 |
| Chain | `chain_drive` … `reverb_width` | 17 |
| Advanced | `oversample` … `osc_drift` | 11 |
| **Total** |  | **133** |

Reglas:

- `set(values) == set(manifest)` para cada preset de fábrica.
- La unión de IDs explícitos del banco es exactamente 133.
- No hay IDs extra, alias, IDs normalizados ni IDs nuevos.
- Cada ID aparece una sola vez por preset (claves duplicadas = error).
- `Init` resuelve los 133 defaults; no se cuenta como preset del banco.
- El conteo por grupo debe coincidir con §7.2–§7.10.

### 5.4 Tipos, rangos y defaults

| Código | Regla | Severidad |
| --- | --- | --- |
| `PAR-001` | `F32` es número finito. | Error |
| `PAR-002` | `I32` es entero; enums en dominio. | Error |
| `PAR-003` | `Bool` es booleano. | Error |
| `PAR-004` | Valor dentro de `[min, max]` inclusivo. | Error |
| `PAR-005` | Default de `Init` coincide con §7. | Error |
| `PAR-006` | `tc_feedback <= 0.95`. | Error |
| `PAR-007` | `df_pulse_width` en 0.05..0.95. | Error |
| `PAR-008` | `cr_stretch` en 0.5..2.0. | Error |
| `PAR-009` | `resonator_modes` en 4..16. | Error |
| `PAR-010` | `midi_channel` en 0..16. | Error |
| `PAR-011` | `NaN`/`Inf`/`null`/string en `values` rechazados. | Error |
| `PAR-012` | Precisión estable: máximo 6 decimales al serializar. | Warning |

Los rangos exactos están en el Apéndice A. No se aceptan “rangos de UI”
distintos de los rangos nativos.

### 5.5 Duplicados y ambigüedad

| Código | Regla | Severidad |
| --- | --- | --- |
| `DUP-001` | Dos presets con el mismo `name`. | Error |
| `DUP-002` | Dos presets con valores resueltos idénticos. | Error |
| `DUP-003` | Dos presets con > 95 % de valores no-default iguales y mismo engine mask. | Warning |
| `DUP-004` | `tags` duplicados dentro de un preset. | Error |
| `DUP-005` | `macros` no coincide con `values`. | Error |
| `DUP-006` | Clave de `values` repetida. | Error |
| `DUP-007` | Descripciones idénticas o casi idénticas. | Warning |

### 5.6 Coherencia sonora

Estas reglas no sustituyen la escucha, pero atrapan combinaciones peligrosas.

| Código | Regla | Severidad |
| --- | --- | --- |
| `COH-001` | `tc_amount >= 0.8` exige `tc_damping >= 0.4` y `tc_feedback <= 0.8`. | Error |
| `COH-002` | `tc_freeze == true` exige `tc_freeze_amount >= 0.5` y `tc_mix >= 0.3`. | Error |
| `COH-003` | `tc_freeze == true` y `tc_amount >= 0.8` es error salvo freeze parcial (`tc_freeze_amount <= 0.5`). | Error |
| `COH-004` | `cr_inharmonic >= 0.6` exige material Glass/Metal/Stone y `cr_damping >= 0.25`. | Error |
| `COH-005` | `df_fold >= 0.5` exige `df_drive <= 0.6` y `master_gain <= -6`. | Error |
| `COH-006` | `df_sub_level >= 0.7` exige `df_sub_octave` explícito y `master_gain <= -7`. | Error |
| `COH-007` | `reverb_mix >= 0.45` exige `reverb_damping >= 0.5` y `reverb_decay_s <= 12`. | Error |
| `COH-008` | `tm_chaos >= 0.3` exige `tm_step_smooth >= 0.2` y `tm_per_voice == true`. | Error |
| `COH-009` | `pt_character == 4 Shatter` exige `pt_random <= 0.35` y `pt_level <= 0.65`. | Error |
| `COH-010` | `ca_choir >= 0.8` exige `ca_formant >= 0.2` y `ca_voices >= 2`. | Error |
| `COH-011` | `voice_mode == 2 Legato` exige `glide_ms > 0` y `voice_count == 1`. | Error |
| `COH-012` | `tc_pulse_depth > 0` exige `tc_pulse_division` explícito. | Error |
| `COH-013` | `reverb_mode == 2 Gated` exige `reverb_decay_s <= 4` y `tc_freeze == false`. | Error |
| `COH-014` | `master_gain > -3` exige `limiter_on == true`. | Error |
| `COH-015` | `tm_sync == true` exige `tm_division` explícito. | Error |
| `COH-016` | Macro fuera de 0.5 en fábrica exige justificación y render de extremos. | Warning |

Chequeo de consistencia de los 10 presets actuales:

- `Temporal Rip`: `tc_amount=0.85`, `tc_damping=0.40`, `tc_feedback=0.70` →
  cumple `COH-001`; no tiene freeze → `COH-003` no aplica.
- `Event Horizon`: `tc_freeze=true`, `tc_freeze_amount=0.70`, `tc_mix=0.40` →
  cumple `COH-002`; `tc_amount=0.40` → `COH-003` no aplica.
- `Glass Cathedral`: `cr_inharmonic=0.70`, material 1, `cr_damping=0.25` →
  cumple `COH-004`.
- `Obsidian Choir` y `Carbon Aria`: `ca_choir` 0.8/0.9, formant 0.20/0.65,
  voices 3 → cumplen `COH-010`.
- `Signal Requiem`: `voice_mode=2`, `glide_ms=80`, `voice_count=1` → cumple
  `COH-011`.
- `Chronos Bloom`, `Signal Requiem`, `Temporal Rip`: `tc_pulse_depth > 0` con
  división explícita → cumplen `COH-012`.

### 5.7 Validación de macros

Para cada preset, el validador evalúa los macros en `0, 0.25, 0.5, 0.75, 1` y
calcula los valores efectivos con las fórmulas de §4.2.

| Código | Regla | Severidad |
| --- | --- | --- |
| `MAC-001` | Los 6 macros están en 0..1. | Error |
| `MAC-002` | `macros` coincide con `values` si existe. | Error |
| `MAC-003` | Valores efectivos post-clamp finitos y dentro de rango. | Error |
| `MAC-004` | `tc_feedback_eff <= 0.95`. | Error |
| `MAC-005` | Sin NaN/Inf en ningún punto del barrido. | Error |
| `MAC-006` | Clamps registrados; más de 3 clamps simultáneos en un preset es warning. | Warning |
| `MAC-007` | Salto audible > 3 dB entre bloques durante un barrido. | Error |
| `MAC-008` | `macro_collapse` con freeze no desestabiliza el feedback. | Error |

Notas esperadas:
- `Temporal Rip` llega a `tc_feedback` 0.95 con `macro_collapse=1`; es un clamp
  permitido, pero debe renderizar sin NaN.
- `Obsidian Choir` y `Event Horizon` llegan a `cr_decay_s` 20 s con
  `macro_resonance=1`; el clamp es legal.
- `Orbital Dust` llega a `ca_level=1.0` con `macro_atmosphere=1`; el limiter y
  el master -8 deben mantener el peak.

### 5.8 Validación de audio

Cada preset se renderiza offline con G1–G10 a 48 kHz, 2×, 16 voces, semilla
fija. Se repite a 44.1 y 96 kHz para sample-rate independence.

| Código | Regla | Severidad |
| --- | --- | --- |
| `AUD-001` | Sin NaN/Inf en ninguna muestra. | Error |
| `AUD-002` | True peak ≤ -0.8 dBTP (ceiling -1.0 + tolerancia). | Error |
| `AUD-003` | Sin DC > 0.001 tras 1 s. | Error |
| `AUD-004` | Sin denormals en el estado (flush). | Error |
| `AUD-005` | Cola cae a -90 dBFS dentro de `max(reverb_decay, cr_decay) + 2 s`. | Error |
| `AUD-006` | Sin click de carga/cambio > -30 dBFS sobre el steady state. | Error |
| `AUD-007` | CPU del preset peor caso ≤ 60 % de un núcleo a 48 kHz/2×, 16 voces. | Error |
| `AUD-008` | TC ≤ 1.5 % y Chain ≤ 3 % del núcleo. | Warning |
| `AUD-009` | Freeze sin acumulación de DC ni crecimiento indefinido. | Error |
| `AUD-010` | G7 sin transporte usa 120 BPM o tempo válido, sin crash. | Error |

### 5.9 Determinismo y reproducibilidad

| Código | Regla | Severidad |
| --- | --- | --- |
| `DET-001` | Dos renders con mismo seed/estado/MIDI son bit-identical. | Error |
| `DET-002` | Sin `rand()` de pared, `Instant::now`, orden de hash no determinista. | Error |
| `DET-003` | A 44.1/48/96 kHz, pitch ±1 cent y decay ±2 %. | Error |
| `DET-004` | Descriptores espectrales entre sample rates ±5 %. | Warning |
| `DET-005` | Cambiar `quality` no cambia el preset guardado; solo el render. | Error |

### 5.10 CI y bloqueo de release

Pipeline mínimo:

1. `cargo test --test parameter_contract` → 133 IDs, rangos, defaults.
2. `python3 presets/validate.py --bank presets/presets.json --manifest ...` →
   schema, cobertura, duplicados, coherencia, macros.
3. Render offline G1–G10 → audio, peak, NaN, tail, CPU.
4. Contraste perceptual → matriz de distancia.
5. Reporte firmado con `bank_hash` y `manifest_hash`.

Sin los cinco pasos en verde, el banco no se empaqueta.

---

## 6. Estrategia de expansión y packs

### 6.1 Modelo de packs

- **Core Pack**: los 10 presets de este documento, embebidos y de solo lectura.
- **Expansion Pack**: 8–12 presets, mismo schema, `pack` y `pack_version`
  obligatorios, `engine_min_version` recomendado.
- **User Presets**: fuera de v1; mismo schema, ruta
  `$XDG_DATA_HOME/klyntone/temporal-fracture/presets/` o
  `~/.local/share/klyntone/temporal-fracture/presets/`.
- Un pack no puede redefinir IDs, defaults ni categorías.
- Un pack no puede introducir samples, IRs, scripts ni parámetros nuevos.

### 6.2 Versionado

| Cambio | Acción |
| --- | --- |
| Nuevo preset en un pack | `pack_version += 1`; no cambia `version` del schema. |
| Nuevo campo de metadata opcional | Compatible; documentar y validar. |
| Nuevo parámetro | `version: 2`, migrador, contrato nuevo; nunca reutilizar ID. |
| Cambio de rango/default | `version: 2` y migración; no silencioso. |
| ID obsoleto | Hidden/deprecated o eliminar con migración. |
| Cambio de nombre de preset | Permitido solo si se conserva un alias de búsqueda. |

### 6.3 Curación y quality gate

Cada pack pasa por:

1. **Brief**: 2–3 motores protagonistas, 1 gesto, 1 categoría dominante.
2. **Contraste**: no más de 2 presets de la misma categoría si son similares;
   distancia perceptual mínima.
3. **Validación**: schema, 133 IDs, rangos, coherencia, audio, determinismo.
4. **Escucha ciega**: 5 oyentes, categoría identificable, utilidad ≥ 3/5.
5. **Legal**: nombres originales, sin marcas, sin material de terceros.
6. **CPU**: peor caso dentro del presupuesto.

### 6.4 Roadmap de packs

| Pack | Tema | Presets | Categorías | Estado |
| --- | --- | --- | --- | --- |
| Core | Banco inicial | 10 | Todas | Este documento |
| Pack 1 | Impact & Glass | 8 | Impact, Glass, Hybrid | Futuro |
| Pack 2 | Noir & Drone | 8 | Noir, Drone | Futuro |
| Pack 3 | Collapse & Pulse | 8 | Collapse, Pulse | Futuro |
| Pack 4 | Cosmic & Hybrid | 8 | Cosmic, Hybrid | Futuro |

Cada pack debe incluir al menos un preset que no sea variación de otro del core
y un gesto de demo propio.

### 6.5 Presets de usuario

- Mismo schema y validación; no pueden usar samples.
- Se cargan en UI/background, nunca en el hilo de audio.
- Si un preset de usuario tiene un ID desconocido, se ignora con warning.
- Si tiene valores fuera de rango, se rechaza con mensaje claro.
- El usuario puede guardar macros no neutros; el validador lo advierte.
- No se permite ejecutar código ni rutas externas desde un preset.

---

## 7. Criterios de aceptación musical

### 7.1 Contraste

- Cada preset tiene un **engine mask** distinto: no hay dos con los mismos 2–3
  motores protagonistas y la misma categoría.
- Distancia perceptual entre pares ≥ 0.15 en el vector normalizado:
  `attack_ms`, `decay_s`, `spectral_centroid`, `inharmonicity`, `noise`,
  `stereo_width`, `mod_rate`, `collapse_amount`.
- Dentro de una categoría, distancia ≥ 0.08; si no, se diferencia el gesto o se
  mueve a otra categoría.
- No más de 2 presets pueden compartir > 80 % de valores no-default.

### 7.2 Sin clipping

- True peak ≤ -0.8 dBTP en todos los gestos, a 4× de oversampling.
- `limiter_on=true` y `limiter_ceiling_db=-1.0` en todos los presets de fábrica.
- Sin muestras |x| > 1.0, sin DC audible, sin denormals.
- El limiter no debe bombear más de 1.5 dB en G3/G5.
- El sub de Event Horizon no debe enmascarar el ataque de PT.

### 7.3 Evolución

- En G3 (12 s), al menos 3 de 6 descriptores cambian ≥ 5 %.
- La evolución es audible sin ser un LFO obvio: `ca_evolution`, `tm2_depth`,
  `tm_chaos` y `tc_blur` deben aportar, no solo el reverb.
- Un preset estático solo se acepta en `Impact` (G1), y aun así debe tener
  cola/microvariación.
- Sin zipper, sin saltos de fase, sin “steps” no intencionales.

### 7.4 Reproducibilidad

- Mismo seed, mismo estado, mismo MIDI → bit-identical.
- A 44.1/48/96 kHz: pitch ±1 cent, decay ±2 %, descriptores ±5 %.
- `quality` y `oversample` pueden cambiar el render, pero no el preset guardado.
- Sin dependencia de wall-clock, orden de UI, memoria o hash aleatorio.
- El reporte de validación incluye `bank_hash` y `manifest_hash`.

### 7.5 Escucha y utilidad

- 5 oyentes, prueba ciega, 4/5 identifican la categoría correcta.
- 4/5 puntúan la utilidad musical ≥ 3/5.
- Ningún preset por debajo de 2/5; si ocurre, se rediseña o se retira.
- En una comparación A/B contra `Init`, el preset debe ser claramente más
  útil para su categoría, no solo “más fuerte”.

### 7.6 Matriz de aceptación

| Criterio | Método | Umbral | Evidencia |
| --- | --- | --- | --- |
| Contraste | Distancia de descriptores | ≥ 0.15 entre pares | `contrast.json` |
| No clipping | True peak 4× | ≤ -0.8 dBTP | `renders/*.wav` + análisis |
| Evolución | Delta de descriptores en G3 | ≥ 3 de 6 con ≥ 5 % | `evolution.json` |
| Reproducibilidad | Dos renders idénticos | Bit-identical | `hash` |
| Categoría | Escucha ciega | 4/5 | `blind_test.md` |
| CPU | Peor caso 16 voces | ≤ 60 % núcleo | `cpu.json` |
| Estéreo | Mono fold | Sin cancelación > 6 dB | `stereo.json` |
| Cola | -90 dBFS | ≤ max decay + 2 s | `tail.json` |
| Carga | Cambio de preset | Sin click > -30 dBFS | `load_test.json` |
| Legal | Auditoría de nombres | 0 marcas | `legal.md` |

---

## 8. Riesgos de diseño sonoro y prototipos

### 8.1 Riesgos

| # | Riesgo | Impacto | Mitigación | Prototipo |
| --- | --- | --- | --- | --- |
| R1 | Todos los presets suenan al mismo pad | Banco sin contraste | Engine masks, gestos, matriz de distancia | P8 |
| R2 | Macros saturan y clipean | Pérdida de headroom | Macros neutros, limiter, render de extremos | P7 |
| R3 | Freeze + reverb se convierte en lodo | Pérdida de definición | `tc_damping`, EQ low, predelay, freeze parcial | P6 |
| R4 | CR modal suena metálico o aliasea | Fatiga auditiva | `resonator_modes`, oversampling, damping, material | P2 |
| R5 | CA coro/formant suena barato | Identidad débil | Formantes calibrados, detune, noise, chorus | P3 |
| R6 | PT Shatter/Click produce clicks o clip | Ataque sucio | Envelope, random, level, limiter | P4 |
| R7 | Sub + drive + limiter bombea | Inestabilidad de nivel | Gain staging, DC block, sub octave, master bajo | P1/P7 |
| R8 | Reproducibilidad entre sample rates | Preset no confiable | Tests 44.1/48/96, seed fijo | P8 |
| R9 | Sync sin transporte se rompe | Pulse inconsistente | Fallback 120 BPM, free-run, badge UI | P5 |
| R10 | Estéreo se cancela en mono | Mezcla impredecible | Spread/width, mono fold test | P8 |
| R11 | Nombres o material no original | Riesgo legal | Auditoría, nombres propios, sin samples; revisar colisiones de título y uso descriptivo (p. ej. “Event Horizon” es un término astrofísico) | P8 |
| R12 | CPU alta en 16 voces | Dropouts | Draft/Normal/High, modes, voice count | P8 |

### 8.2 Prototipos necesarios

| ID | Prototipo | Objetivo | Método | Criterio de salida |
| --- | --- | --- | --- | --- |
| P1 | DF fracture/wavefold | Fracture y fold musicales, sin aliasing | Barrido de `df_fracture`, `df_fold`, `df_drive`; análisis espectral | Sin alias > -60 dBFS; fold audible sin clip |
| P2 | CR materials/inharmonic | Cinco materiales distinguibles | Render de 5 materiales con misma excitación | Identificables 4/5; decay estable |
| P3 | CA choir/formant | Coro sintético no genérico | Barrido de formant/choir/voices | Diferencia clara vs pad; sin fase rara |
| P4 | PT characters | 5 ataques distinguibles | Render de Click/Strike/Bow/Breath/Shatter | 5/5 identificables; sin clicks |
| P5 | TM sync/step/chaos | Sync musical y free-run estable | G5 con/sin transporte; step 1..16 | Sync exacto; sin crash sin host |
| P6 | TC freeze/diffusion/routing | Freeze controlado y 3 routings | G9 en Serial/Send/Parallel | Sin DC; tail finito; sin clip |
| P7 | Macro matrix/clamp | Macros musicales y seguros | Barrido 0..1 de los 6 macros | Sin NaN; clamp documentado; ≤3 dB salto |
| P8 | Preset render/validator | Validación automática | 10 presets × G1–G10 | Reporte verde; contraste y headroom |

### 8.3 Go/No-Go

- **Go** solo si: contrato 133 verde, P1–P8 pasan, los 10 presets pasan
  validación, escucha ciega ≥ 4/5, CPU ≤ 60 %, legal OK.
- **No-Go** si: hay NaN, clip, preset duplicado, categoría no identificable,
  freeze inestable, o cualquier sample/IR en `presets/`.

---

## Apéndice A — Manifiesto de los 133 IDs

Copia normativa de §7. Si hay divergencia, §7 y `parameter_contract.rs` ganan.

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

---

## Apéndice B — Resolución de valores

Para cada preset:

```text
valores_efectivos = default(§7)
                    + values(preset)          // sobrescribe
                    + macro_offsets(0.5)      // neutro en fábrica
                    + tm/at/mw_offsets        // en performance
```

Reglas:

1. Un ID ausente en `values` usa el default de §7.
2. `values` nunca se normaliza; se usa el valor nativo.
3. Los macros se aplican después de los valores base.
4. Los offsets de performance se aplican después de los macros.
5. Todo resultado se clampa al rango de §7.
6. El banco de fábrica serializa los 133 IDs; la resolución anterior es la
   misma, pero sin dependencia del default histórico.

---

## Apéndice C — Reporte de validación (forma)

```json
{
  "status": "ok",
  "bank_hash": "sha256:...",
  "manifest_hash": "sha256:...",
  "coverage": {
    "ids": 133,
    "groups": {
      "main_performance": 21,
      "df": 15,
      "cr": 14,
      "ca": 13,
      "pt": 9,
      "tm": 18,
      "tc": 15,
      "chain": 17,
      "advanced": 11
    }
  },
  "presets": [
    {
      "name": "First Fracture",
      "category": "Impact",
      "peak_dbtp": -1.2,
      "nan": false,
      "cpu_percent": 12.4,
      "macro_clamps": [],
      "contrast_min": 0.21
    }
  ],
  "errors": [],
  "warnings": []
}
```

---

## Apéndice D — Checklist de release

- [ ] `parameter_contract.rs` verde con 133 IDs.
- [ ] `presets/presets.json` con 10 presets y 133 valores por preset.
- [ ] `validate.py` sin errores.
- [ ] G1–G10 renderizados a 44.1/48/96 kHz.
- [ ] True peak ≤ -0.8 dBTP en todos.
- [ ] Sin NaN/Inf/DC/denormals.
- [ ] Contraste ≥ 0.15 entre pares.
- [ ] Escucha ciega ≥ 4/5 por categoría.
- [ ] CPU ≤ 60 % peor caso 16 voces.
- [ ] Sin samples/IRs/melodías/marcas.
- [ ] Nombres y descripciones originales.
- [ ] Reporte firmado con hashes.
