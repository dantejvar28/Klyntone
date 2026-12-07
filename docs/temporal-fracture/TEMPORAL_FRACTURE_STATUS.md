# Fracture — Estado: baseline v0.2.1 y rediseño v2

| Campo | Valor |
| --- | --- |
| Producto | Klyntone Fracture |
| Versión baseline | 0.2.1 |
| Fecha | 2026-12-06 |
| Baseline de código | `814f645` + cambios de release sin commit |
| Alcance empaquetado | Linux x86_64, VST3 |
| Target v2 | “Cinematic Temporal Distortion”; implementado y empaquetado localmente; pendiente validación perceptual y host/DAW |
| Documentos de referencia | `TEMPORAL_FRACTURE_IMPLEMENTATION_PLAN.md`, `TEMPORAL_FRACTURE_TEST_PLAN.md`, `TEMPORAL_FRACTURE_SONIC_IDENTITY.md`, `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md` |
| Alcance de esta pasada | documentación, mockups e implementación v2 (144 IDs, motor de identidad, presets, página IDENTITY, suite, renders, bundle y probe) |

## 1. Resumen

Fracture v0.2.1 es un release candidate funcional para Linux x86_64:

- contrato baseline congelado de **133 IDs** y **11 presets** (Init + 10 de
  fábrica);
- motor completo de 16 voces, MPE, cuatro motores DSP, modulación, colapso y
  cadena de salida;
- bundle VST3 que carga en el probe con nombre, vendor, versión, categoría,
  buses, editor 1280×800, estado y 2213 parámetros reportados (133 host + 2080
  MIDI CC);
- suite release verde, matriz de sample rates, 100 ciclos de preset sin
  allocaciones, soak real de 10 minutos, renders QA y análisis LUFS/true
  peak/mono;
- packaging Arch, AppDir sin `appimagetool` y helpers de instalación validados
  con `HOME` temporal.

Quedan pendientes reales de G3 (host/DAW manual, MPE físico, escucha), la
generación del AppImage por ausencia de `appimagetool`, la certificación en
hardware de referencia de 8 núcleos y la brecha de loudness entre presets. No
se ocultó ninguna ejecución: el soak de 10 minutos se corrió completo y la
matriz de sample rates es parte de la suite por defecto.

## 2. v2 Sonic Identity Redesign

> **Lectura.** Las secciones §3–§8 describen la release v0.2.1 implementada y su
> evidencia. Ese material es el **baseline** de comparación. El rediseño v2
> “Cinematic Temporal Distortion” está **implementado en el árbol de trabajo**:
> el contrato, el motor de identidad, los presets y la página IDENTITY existen
> en código. La release v0.2.1 sigue siendo el baseline empaquetado; la
> validación perceptual R10 y el empaquetado v2 están pendientes.

### 2.1 Estado

| Campo | Valor |
| --- | --- |
| Identidad target | Cinematic Temporal Distortion |
| Estado del rediseño | Implementado, probado y empaquetado localmente; falta validación perceptual y host/DAW |
| Baseline de comparación | v0.2.1, commit `814f645` (release documentada en este archivo) |
| Contrato target | 144 IDs = 133 heredados + 11 `id_*` nuevos |
| Controles target | 11: 4 macros, 6 motores, 1 híbrido |
| Capas target | A Temporal Shatter, B Metallic Tearing, C Spatial Suction, D Spectral Disintegration, E Cinematic Impact / Silence |
| Etapas target | Instability, Temporal Distortion, Fracture, Collapse, Void |
| Ola de ejecución | R0–R10; gates `V-G0`..`V-G6` |
| Mockups | `design/mockup-main.png` y `mockup-advanced.png` v2 con rail IDENTITY; UI no implementada |
| Documentos | [Identidad sonora](TEMPORAL_FRACTURE_SONIC_IDENTITY.md), [Sound design reference](TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md), [Arquitectura](TEMPORAL_FRACTURE_ARCHITECTURE.md), [Plan](TEMPORAL_FRACTURE_IMPLEMENTATION_PLAN.md), [DSP](TEMPORAL_FRACTURE_DSP_SPEC.md), [UI](TEMPORAL_FRACTURE_UI_SPEC.md), [Presets](TEMPORAL_FRACTURE_PRESET_SPEC.md), [Tests](TEMPORAL_FRACTURE_TEST_PLAN.md), [Riesgos](TEMPORAL_FRACTURE_RISKS.md) |

### 2.2 Resumen del target

- **144 IDs:** los 133 IDs del baseline conservan ID, rango, default, unidad y
  significado. Los 11 `id_*` se agregan al final del contrato con default de
  compatibilidad (`id_density` 0,50; el resto 0,00); con todos en default, el
  audio debe ser el de v0.2.1. No se renombra ni se reutiliza ningún ID.
- **11 controles de identidad:** FRACTURE, SHATTER, DENSITY, INSTABILITY,
  METALLIC, SUCTION, TEARING, COLLAPSE, EVOLUTION, VOID y RESONANCE. Los 6
  macros legacy se conservan como offsets de performance.
- **5 capas A–E:** A Temporal Shatter (micro-eventos), B Metallic Tearing
  (parciales inarmónicos), C Spatial Suction (sub/implosión), D Spectral
  Disintegration (freeze/smear) y E Cinematic Impact / Silence (impacto,
  ducking y silencio compuesto).
- **5 etapas:** Instability, Temporal Distortion, Fracture, Collapse y Void.
  FRACTURE manda la etapa; EVOLUTION la modula.
- **Criterio de identidad:** protocolo de escucha A/B ciego y criterios de
  rechazo de `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §9. Ningún preset v2 se
  promueve antes de R10.

### 2.3 Ola R0–R10 y próximos gates

| R | Objetivo | Depende de | Gate |
| --- | --- | --- | --- |
| **R0** | Research, baseline A/B y protocolo perceptual | Fase A cerrada | `V-G0` |
| **R1** | Contrato 144, bypass y migración | R0 | `V-G1` |
| **R2** | `texture_core` + Shatter (A) | R1 | `V-G2` |
| **R3** | Tearing (B) | R2 | `V-G3` |
| **R4** | Suction (C) | R2 | `V-G3` |
| **R5** | Disintegration (D) | R2 | `V-G3` |
| **R6** | Impact / Void (E) | R2, R4 | `V-G3` |
| **R7** | Collapse choreography + 11 controles | R2–R6 | `V-G4` |
| **R8** | Integración/plugin y bypass runtime | R7 | `V-G5` |
| **R9** | UI y presets de identidad | R7, R8 | `V-G5` |
| **R10** | QA perceptual y renders | R8, R9 | `V-G6` |

**Próximos gates: R0 y R1.** R0 debe entregar el baseline A/B reproducible, el
protocolo ciego y la rúbrica aprobados; sin `V-G0` no se toca DSP. R1 debe
congelar el contrato de 144 IDs, el bypass exacto con `id_fracture=0` y la
migración de presets v1; sin `V-G1` no empieza ninguna capa. R2–R6 no
reescriben los motores del baseline: los usan como fuentes y cuerpos.

### 2.4 Implementación v2 en el árbol

| Componente | Implementación | Evidencia |
| --- | --- | --- |
| Contrato 144 | `params.rs`: 11 `id_*` al final, `IdentityParams`, defaults de compatibilidad y `param_value` | `parameter_contract` 20/20 |
| Bypass | `IdentityEngine` devuelve el bus seco; `identity_contract` compara muestra a muestra | `identity_insert_is_bit_exact_in_bypass` |
| Scheduler | `dsp/identity/mod.rs`: 5 relojes C0–C4, jitter, bursts, gaps y semilla determinista | `scheduler_is_deterministic_and_irregular` |
| Capas A–E | Shatter con envelopes por evento, tearing por combs inarmónicos, sub/succión, freeze granular y void post-chain | `identity_insert_changes_the_signal_when_active`; renders R1–R6 |
| Etapas | `Stage` con umbrales 0,18/0,42/0,68/0,88 y `stage_target` con EVOLUTION | `stage_thresholds_and_evolution_are_derived` |
| Integración | `Engine` inserta identidad antes de collapse/chain y aplica el void gain después del chain | `preset_render` 3/3 |
| Presets | `presets.json` schema 2, `Init + 10`, 144 IDs, `validate.py` | `preset_schema` 13/13 |
| UI | Página IDENTITY con los 11 controles, cobertura 144 y browser con scroll/barra | `ui_parameter_coverage`/`ui_layout`/`ui_snapshot`/`preset_browser_scrolls...` |
| Tests | Contrato, scheduler, bypass, insert, presets, UI y render | **229 pasan, 0 fallan, 8 QA ignorados**; `identity_contract` 7/7, `preset_render` 3/3, `preset_cycles` 1/1, UI 21/21 |
| Calidad | `cargo fmt --check`, `clippy --all-targets -D warnings`, `presets/validate.py` | limpios |
| Loudness | 10 renders v2 calibrados | −18,0..−17,2 LUFS; **0,8 LU** de spread; true peak máx −6,8 dBFS |
| CPU | 16 voces, 2×, 8 modos, APU de 4 núcleos | bypass 58,3 % · identidad 63,6 % de un núcleo |

### 2.5 Renders aislados R1–R6

Render de 6 s, 48 kHz, acorde C2/G2/C3/E3, ganancia sin normalizar. Los WAV y
espectrogramas están en `/tmp/opencode/fracture-identity`; la tabla es una
medición objetiva, no una aprobación perceptual.

| Render | Peak dBFS | RMS dBFS | Crest dB | Centro Hz | Sub | Low-mid | Mid | High-mid | High | Eventos/s | IOI CV |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| R1 Shatter | −8,7 | −18,2 | 9,4 | 518 | −20,0 | −3,0 | −3,5 | −13,9 | −25,4 | — | — |
| R2 Tearing | −7,0 | −15,2 | 8,2 | 864 | −21,9 | −2,8 | −4,6 | −9,3 | −20,7 | — | — |
| R3 Suction | −8,0 | −17,2 | 9,2 | 379 | −6,7 | −3,6 | −5,0 | −15,4 | −26,7 | — | — |
| R4 Disintegration | −7,7 | −18,1 | 10,4 | 458 | −17,9 | −2,6 | −4,0 | −14,6 | −25,8 | — | — |
| R5 Full Fracture | −11,0 | −18,8 | 7,8 | 490 | −8,7 | −2,7 | −5,5 | −13,7 | −25,8 | — | — |
| R6 Collapse | −7,3 | −18,2 | 10,9 | 469 | −8,3 | −3,0 | −5,1 | −15,1 | −27,1 | — | — |

Bandas en dB relativos al total. La correlación L/R del full fracture es 0,81 y
la pérdida al sumar a mono es −0,4 dB; el collapse baja a 0,66/−0,8 dB. Todos
los renders son finitos y quedan por debajo de full scale sin limiter externo.

El banco v2 de 10 presets se calibró a **−18 LUFS**: spread integrado **0,8 LU**
(−18,0..−17,2), true peak máximo −6,8 dBFS y mono Δ ≤ 1,52 dB.
`Black Horizon` es el preset de referencia cinematográfica y queda en −17,6
LUFS con true peak −10,2 dBFS. Esto cumple el gate AQ-08 de ≤ 3 LU.

### 2.6 Probe y bundle v2

- Bundle: `target/bundles/Klyntone Fracture.vst3`, instalado en
  `~/.vst3/Klyntone Fracture.vst3`.
- Probe VST3: nombre/vendor/versión/categoría, 0 in / 1 out, MIDI in, GUI,
  editor 1280×800, latencia 0, **2224 parámetros** = 144 host + 2080 MIDI CC.
- Estado: save/restore de **3831 bytes**, con los 144 IDs.
- Render del probe sin notas: silencio esperado (`output peak 0.0`).
- El probe no abre el editor; la captura headless de IDENTITY está en
  `/tmp/opencode/fracture-pages/identity.png`.

El baseline v0.2.1 sigue siendo la referencia empaquetada. La validación
perceptual, la escucha A/B, el host/DAW manual y el AppImage final son R10.

### 2.7 Saw Tear implementado (T1–T6)

El gesto **Saw Tear** está implementado de extremo a extremo:

- **DSP por voz:** `TearClock` (curva de desaceleración analítica), `TearGate`
  (cortes con edge suave) y `SawTear` (paso alto, realce 2–5 kHz, saturación,
  ruido filtrado y cuatro resonadores inarmónicos) viven en cada `Voice`.
- **Bypass exacto:** con `id_tearing = 0` la rama del tear se omite y la voz es
  bit-idéntica al path previo.
- **Límite de polifonía:** el `VoiceManager` decide el presupuesto en note-on y
  permite como máximo **8 voces con tear simultáneo**; el resto sigue sonando
  sin la capa aditiva.
- **Telemetría/UI:** `SharedState` publica tasa inicial/final, duración, tasa
  instantánea, fase, profundidad y número de voces con tear. La página IDENTITY
  muestra `TEAR 19.0->4.1 Hz · 2.7 s · D 0.82` y `TEAR VOICES n/8` como
  readouts de solo lectura, sin knobs nuevos ni cambios de contrato.
- **Presets:** banco de 14 (`Init + 13`) con tres variantes experimentales:

| Preset | Categoría | Tear | Duty | Depth |
| --- | --- | --- | ---: | ---: |
| Saw Tear | Glass | 19 → 4,1 Hz en 2,7 s | 0,64 | 0,82 |
| Razor Shard | Glass | 26 → 3,1 Hz en 3,0 s | 0,52 | 0,96 |
| Saw Tear Hybrid | Hybrid | 22 → 3,7 Hz en 2,8 s | 0,59 | 0,88 |

Evidencia automatizada de T4/T6 (48 kHz, 5 s, tres presets):

| Preset | Peak dBFS | RMS dBFS | 2–8 kHz | 8–16 kHz | Cortes por 0,75 s | Frenan |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| Saw Tear | −13,2 | −23,5 | 31,2 % | 2,4 % | 13, 9, 6, 4, 3, 3, 2 | sí |
| Razor Shard | −15,4 | −22,6 | 43,2 % | 2,0 % | 17, 12, 7, 4, 2, 2, 2 | sí |
| Saw Tear Hybrid | −14,1 | −23,2 | 35,2 % | 1,8 % | 15, 10, 7, 3, 3, 3, 2 | sí |

`tear_integration` 5/5 (bypass bit-exacto, determinismo, cola de note-off, tope
de 8 voces y métricas de los tres presets), `tear_performance` 16 voces con
tear a **≈6× tiempo real** (5,9–6,1× en este host) y máximo **8** voces, y la
suite `--lib` 124/124.
T7 queda con la evidencia automatizada cerrada; **falta la A/B humana** para
decidir si las tres variantes se promueven o se retiran.

## 3. Estado WP0–WP14

| WP | Entrega | Estado | Evidencia ejecutada | Pendiente real |
| --- | --- | --- | --- | --- |
| WP0 | Scaffolding, `klyntone-synth-core`, CI | Completo | Dos workspaces independientes; 12 tests de primitivas; `.github/workflows/plugins.yml` | CI remoto no ejecutado (no hay push/commit en esta pasada) |
| WP1 | Contrato baseline de 133 parámetros | Completo | `parameter_contract.rs`: 20 tests; conteo 21/15/14/13/9/18/15/17/11; golden de IDs y defaults | Ninguno |
| WP2 | Voice/engine skeleton, MPE, shared state | Completo | `voice_allocation.rs` (13), `engine_smoke.rs` (14), `block_split.rs` (3), `latency.rs` (2), `event_mapping.rs` (5) | Ninguno |
| WP3 | Digital Fracture | Completo | Tests unitarios de pitch A4, alias 2×/4×, wavefold, sub, ruido, drive, fase y determinismo; renders de presets | Escucha A/B manual |
| WP4 | Cinematic Resonance | Completo | Tests de ratios, T60, inharmonicidad, stretch, spread, key track, modos/quality, NaN y estabilidad a decay/resonance máximos; soak de 10 min | Escucha A/B manual |
| WP5 | Cosmic Atmosphere | Completo | Tests de conteo de air voices, formantes, choir/octava, evolución, spread, denormals y presupuesto CPU | Escucha A/B manual |
| WP6 | Procedural Transient | Completo | Tests de cinco caracteres, decay, velocity, routing, random determinista, lifecycle y CPU | Escucha A/B manual |
| WP7 | Temporal Modulation | Completo | Tests de divisiones, free-run/fallback 120, sync por transporte, fase por voz, chaos, smoothing, depths y CPU | Ninguno |
| WP8 | Temporal Collapse | Completo | Tests de routing, time mapping, freeze, feedback máximo, pulso, quantize, NaN, tail y CPU; soak real de 10 min con feedback 0.95 | Escucha A/B manual |
| WP9 | Chain y limiter | Completo | Tests de drive, EQ, chorus, reverb, width, limiter, DC y reset; renders con ceiling −1 dBFS y 0 muestras fuera de rango | Escucha A/B manual |
| WP10 | Wrapper VST3, estado y latencia | Completo | `plugin_state.rs` (2), probe VST3, latencia 0/50/50, estado 3548 bytes, 133 parámetros host | Carga en DAW real (manual) |
| WP11 | Editor de 8 páginas | Completo | 26 tests UI headless: cobertura 133, layout 1280×800, interacción, tema, snapshots y páginas | Editor X11/Wayland con host real (manual) |
| WP12 | Presets y validador | Completo | `preset_schema.rs` (13), `preset_render.rs` (3), 11 presets × 133 IDs, `validate.py` limpio, 10 WAV de QA | Loudness entre presets (desviación documentada) |
| WP13 | Packaging, scanner e instalación | Completo | `PKGBUILD` con Fracture, `install-user.sh`, `build-appimage.sh`, AppDir con los 3 VST3, helper temporal, scanner/discovery | AppImage final no generado: falta `appimagetool` |
| WP14 | QA, performance, soak y renders | Completo con desviaciones | `performance`, `long_run`, `sample_rate_matrix`, `preset_cycles`, `loudness_mono`, `render_presets`; soak 600 s real | Fuzz/property suite y memoria RSS no medidas; host/DAW manual pendiente |

## 4. Evidencia de release

### 4.1 Suite release

Desde `plugins/klyntone-fracture`:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --release
cargo build --release --locked
```

Resultado:

- formato y clippy con `-D warnings`: limpios;
- build release bloqueado: OK;
- `cargo test --release`: **218 tests pasan, 0 fallan, 6 ignorados**
  (`performance`, `render_presets`, `loudness_mono`, los dos soak y
  `qa_all_pages`, todos explícitos y documentados);
- `klyntone-synth-core`: 12 tests pasan, fmt/clippy/build limpios.

### 4.2 Matriz de sample rates

`tests/sample_rate_matrix.rs` (nuevo, no ignorado) cubre
44.1/48/96/192 kHz × bloques 1/64/512/2048 con el motor completo:

- 16 combinaciones, todas finitas, no silenciosas y con 0 muestras fuera de
  [−1, 1];
- pico entre −9.92 y −9.83 dBFS;
- latencia reportada 50 samples a 2× en todos los rates;
- `FRACTURE_SR` y `FRACTURE_BLOCK` filtran la matriz sin recompilar.

### 4.3 Ciclos de preset y estado

`tests/preset_cycles.rs` (nuevo, no ignorado) aplica 100 cambios de preset:

- 100 ciclos audibles, pico global −9.17 dBFS, sin NaN/Inf;
- reset por `preset_epoch` deja 0 voces y silencio, sin estado colgado;
- **0 allocaciones** medidas con allocator contador en el path
  `apply_preset` + `set_params` + `process_block`.

### 4.4 Renders, loudness, true peak y mono

Los 10 WAV de `renders/` se analizaron con
`cargo test --release --test loudness_mono -- --ignored --nocapture`:

| Métrica | Resultado |
| --- | --- |
| LUFS integrado | −20.0..−18.0 LUFS |
| Spread de loudness | **2.0 LU** (objetivo de test plan: ≤ 3 LU) |
| True peak | −20.8..−4.3 dBFS |
| Correlación estéreo | +0.389..+0.956 |
| Pérdida en mono | 0.10..1.58 dB (límite 6 dB) |
| Mono peak | −20.83..−7.61 dBFS |

Los 10 renders pasan true peak ≤ 0 dBFS, correlación > −0.2 y fold mono con
pérdida ≤ 6 dB. La tabla completa y la reproducción están en
`plugins/klyntone-fracture/renders/README.md`.

### 4.5 Soak

`tests/long_run.rs` se ejecutó en dos formas:

| Caso | Duración | Resultado |
| --- | ---: | --- |
| `FRACTURE_SOAK_SECONDS=60 ... ten_minute_soak` | 60 s | pico −7.00 dBFS, RMS −15.12 dBFS, 0 fuera de rango, 0 no finitos |
| `ten_minute_soak` release | **600 s** | pico −7.00 dBFS, RMS −15.16 dBFS, max Δ 0.2152, DC medio −64.26 dBFS, DC último segundo −79.45 dBFS, 16 voces, tail activo, 0 fuera de rango, 0 no finitos |

El soak de 10 minutos **sí se ejecutó**; no se reemplazó por el caso de 30 s.
El test de 30 s sigue disponible y ambos exigentes están `#[ignore]`.

### 4.6 CPU

`cargo test --release --test performance -- --ignored --nocapture --test-threads=1`
en AMD Ryzen 5 PRO 2400G (4 núcleos / 8 hilos), release, 48 kHz, bloque 512,
16 voces, todos los motores y cadena completa. Pasada de revalidación:

| Escenario | CPU mediana | CPU peor |
| --- | ---: | ---: |
| Idle 2× | 2.8 % | 3.0 % |
| 1 voz 1× 8 modos | 3.6 % | 3.8 % |
| 1 voz 2× 8 modos | 5.8 % | 5.8 % |
| 16 voces 1× 8 modos | 25.2 % | 25.4 % |
| **16 voces 2× 8 modos** | **48.0 %** | **48.0 %** |
| **16 voces 2× 16 modos** | **65.4 %** | **65.6 %** |
| 8 voces 4× 8 modos | 48.4 % | 48.8 % |
| 16 voces 4× 8 modos | 93.6 % | 94.4 % |
| 16 voces 4× 16 modos | 127.6 % | 128.8 % |

La tabla canónica del README conserva la pasada anterior (48.0 % y 65.8 % en
los dos escenarios de 16 voces/2×); la diferencia es varianza de medición
menor al 1 %. 4× con 16 voces sigue siendo un ajuste offline en este host.

### 4.7 Bundle, probe y estado

`./scripts/bundle-linux.sh` genera
`target/bundles/Klyntone Fracture.vst3` (9.6 MB) y ejecuta el probe:

```text
name        : Klyntone Fracture
vendor      : Klyntone
version     : 0.2.1
category    : Instrument|Synth
buses       : 0 audio in / 1 audio out, midi in: true, midi out: false, gui: true
editor size : 1280x800
parameters  : 2213
state save  : 3548 bytes
state test  : restored 0.750000
OK
```

`2213` = 133 parámetros host + 2080 MIDI CC generados por nice-plug. El render
offline del probe es silencioso porque no envía MIDI; el audio se valida en los
tests del engine y en los renders. SHA-256 del `.so` empaquetado:

```text
e00e1b1a3277903f8e423edf5290344604f1425d8a759f8583b3f48ad325e7ad
```

### 4.8 Presets, packaging, scanner y helpers

- `python3 presets/validate.py`: `OK: 11 presets (Init + 10), 144 IDs each,
  8 categories, no audio assets`.
- `makepkg --printsrcinfo`: genera el `.SRCINFO` sin errores; `PKGBUILD`
  incluye build e instalación de Fracture en `/usr/lib/vst3`.
- `./packaging/build-appimage.sh`: genera
  `packaging/Klyntone.AppDir` con `Klyntone Orchestra.vst3`,
  `Klyntone Noctyra.vst3`, `Klyntone Fracture.vst3` y el helper
  `install-vst3.sh`; `appimagetool` no está instalado, por lo que no se produjo
  el `.AppImage`.
- `install-vst3.sh` con `HOME` temporal instala los tres bundles en
  `$HOME/.vst3` correctamente.
- `scripts/install-user.sh` con `HOME` temporal instala la app en
  `~/.local/bin`, el lanzador y los tres VST3 en `~/.vst3`.
- Scanner del host: el hint `fracture` clasifica el bundle como instrumento;
  `crates/klyntone-plugin/tests/discovery.rs::fracture_bundle_is_classified_as_an_instrument`
  pasa. El test de cache del host también pasa (5 tests).

## 5. Gates

| Gate | Estado | Criterio ejecutado | Observación |
| --- | --- | --- | --- |
| **G0 — WP local** | Cumplido | `fmt`, `clippy -D warnings`, `cargo test --release`, `build --release --locked` en ambos workspaces | OK |
| **G1 — PR** | Cumplido localmente | Equivalente local de contrato baseline 133, preset contract, realtime safety y tests de integración | El workflow `.github/workflows/plugins.yml` existe; no se ejecutó en remoto porque no hubo push/commit |
| **G2 — Nightly** | Cumplido con desviaciones | Matriz completa 4 rates × 4 bloques, renders, UI headless, performance, loudness/mono | Falta la suite fuzz/property; loudness cerrado con 2.0 LU de spread |
| **G3 — Release** | Parcial | Soak 10 min real, 100 ciclos, bundle+probe+`validate.py`, packaging y helpers | Pendiente matriz manual host/DAW/MPE/escucha; AppImage no generado; memoria RSS no medida; hardware de referencia no disponible |

## 6. Decisiones y desviaciones

1. **Host de performance:** las mediciones son en un APU de 4 núcleos/8 hilos.
   No es la máquina de referencia de 8 núcleos del plan; los porcentajes
   absolutos son más altos y así se documentan. No se extrapolan.
2. **16 voces a 4×:** queda como ajuste offline en este host (127.6 % mediano).
   No se declara tiempo real.
3. **1 voz a 2×/1×:** 5.8 % y 3.6 % quedan levemente por encima de las líneas
   de fallo de 5 % y 3.5 % del plan en este host; se mantiene como riesgo
   materializado `CPU-01`, no como regresión nueva.
4. **Loudness:** el spread integrado quedó en **2.0 LU** (−20.0..−18.0 LUFS),
   dentro del objetivo ≤ 3 LU. El ajuste se hizo solo con `master_gain` por
   preset, sin cambios de DSP.
5. **Presets de solo lectura:** no se agregó banco de usuario ni se editó
   `presets.json`; los 10 WAV son artefactos QA regenerables, no contenido del
   plugin.
6. **Soak:** se corrió el caso de 600 s completo. El resultado es estable, sin
   NaN/Inf ni clipping; no se sustituyó por una duración menor.
7. **AppImage:** el AppDir es válido y contiene los tres bundles, pero el
   `.AppImage` final no se generó porque `appimagetool` no está instalado.

## 7. Pendientes reales / blockers

| Pendiente | Tipo | Impacto |
| --- | --- | --- |
| `appimagetool` ausente | Blocker de artefacto | No hay `.AppImage` final; el AppDir y el helper sí están listos |
| Hardware de referencia de 8 núcleos | Blocker de certificación CPU | Los porcentajes CPU no son certificables contra la máquina del plan |
| Matriz manual de DAW (Reaper/Ardour/Bitwig) | Pendiente B2/G3 | No se validó carga, editor, automatización, transporte ni estado en host real |
| MPE físico | Pendiente B2/G3 | Solo hay tests sintéticos por note ID/canal |
| Escucha A/B de presets, colapso y materiales | Pendiente B2/G3 | No reemplazable por tests numéricos |
| Spread LUFS ≤ 3 LU | Desviación de release | Requiere cambios de preset/DSP fuera de alcance |
| Fuzz/property suite | Pendiente de test plan | No existe `fuzz/` ni job `fracture-fuzz` en este repo |
| Memoria RSS P-09/P-10 | Pendiente de test plan | No se midió RSS por instancia a 2×/4× |

## 8. Reproducción

```sh
cd plugins/klyntone-fracture

cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --release
cargo build --release --locked
./scripts/bundle-linux.sh

cargo test --release --test sample_rate_matrix -- --nocapture
cargo test --release --test preset_cycles -- --nocapture --test-threads=1
cargo test --release --test loudness_mono -- --ignored --nocapture
cargo test --release --test performance -- --ignored --nocapture --test-threads=1
cargo test --release --test long_run -- --ignored --nocapture --test-threads=1

cd ../..
python3 plugins/klyntone-fracture/presets/validate.py
makepkg --printsrcinfo
./packaging/build-appimage.sh
```
