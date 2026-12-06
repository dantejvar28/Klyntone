# Fracture — Plan de implementación

| Campo | Valor |
| --- | --- |
| Producto | Klyntone Fracture |
| Documento fuente (Fase A) | `docs/temporal-fracture/TEMPORAL_FRACTURE_ARCHITECTURE.md` |
| Documentos fuente (Fase B) | `TEMPORAL_FRACTURE_SONIC_IDENTITY.md`, `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md`, arquitectura y DSP spec (baseline v0.2.1 + extensiones v2) |
| Estado | Fase A (baseline v0.2.1) completada; Fase B (identidad “Cinematic Temporal Distortion”, R0–R10) implementada hasta R9, con bundle/probe local; R10 perceptual y host/DAW pendientes |
| Versión de parámetros | 1 = 133 IDs (baseline) → 2 = 144 IDs (identidad) |
| Schema de presets | `klyntone.fracture.presets` v1 (baseline) → v2 (identidad, aditivo) |
| Baseline del repo | `main` @ `814f645` + release v0.2.1 |
| Fecha | 2026-12-05 |

---

> **Estado de ejecución (árbol de trabajo, 2026-12-05).** R1–R9 están
> implementados: contrato 144, bypass bit-exacto, motor `dsp/identity`, capas
> A–E, scheduler C0–C4, presets v2, página IDENTITY, tests, renders, bundle y
> probe local. R0 tiene el baseline documental y los estímulos, pero la escucha
> A/B real sigue pendiente. R10 (escucha perceptual, host/DAW, fatiga y
> AppImage final) es el gate abierto.

## 0. Control del documento

### 0.1 Propósito

Este plan convierte la arquitectura de Fracture en trabajo ejecutable:
work packages, dependencias, interfaces que deben congelarse, milestones,
complejidad para agentes, estrategia de ramas y criterios de aceptación. No
implementa código ni modifica archivos existentes. El único entregable de esta
fase es este documento.

El plan tiene dos fases explícitas:

- **Fase A — baseline v0.2.1:** WP0–WP14, ya ejecutados y cerrados. Se conserva
  como referencia de contrato (133 IDs), comportamiento y evidencia.
- **Fase B — ola v2 “Cinematic Temporal Distortion”:** R0–R10, rediseño del
  motor alrededor de cinco capas perceptuales (A–E), cinco etapas, scheduler
  multi-reloj, 11 controles de identidad y contrato de 144 IDs. Se ejecuta de
  forma aditiva y detrás de un bypass exacto; no reescribe la Fase A.

La arquitectura y el DSP spec siguen siendo la fuente de verdad funcional del
baseline. La identidad v2 se define en `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` y se
traduce a sonido en `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md`. Este plan no
reinterpreta el producto: lo secuencia para que un conjunto de agentes no se
bloquee, no duplique trabajo y no rompa el contrato de parámetros.

### 0.2 Restricciones no negociables

Estas restricciones aplican a todos los WPs y a todas las revisiones:

| Restricción | Consecuencia ejecutable |
| --- | --- |
| **133 IDs en Fase A / 144 IDs en Fase B** | La Fase A no se renombra: su contrato es 21 + 15 + 14 + 13 + 9 + 18 + 15 + 17 + 11 = 133. La Fase B **solo agrega** 11 IDs al final (`id_*`), sin quitar, renombrar ni reutilizar. El test `parameter_contract.rs` es bloqueante en ambas fases. |
| **Sin samples** | No hay WAV/SFZ/SF2/grabaciones en runtime ni en presets. `presets/validate.py` falla si aparece un archivo de audio. Los renders de QA no son contenido del instrumento. |
| **Sin audio input** | `main_input_channels = None`; una salida estéreo. No hay sidechain, aux, multi-out ni entrada de audio. |
| **Sin slicing/granular externo** | El freeze y los delays son DSP interno sobre la señal sintetizada. La capa D v2 puede granular la señal sintetizada en curso, nunca un buffer grabado o audio importado. |
| **Bypass exacto** | Con `id_fracture = 0` y el resto de `id_*` en sus defaults de compatibilidad, la ruta de audio debe ser la de v0.2.1. El null test es bloqueante antes de cualquier promoción de presets. |
| **Sin red/I/O/locks/allocs en audio** | Todo buffer se reserva en `prepare()`. `process_block` no aloca, no bloquea, no imprime, no hace syscalls por sample. |
| **NOCTYRA no se toca** | `plugins/klyntone-noctyra/**` queda intacto. Se copian patrones y primitivas, no se modifica su engine ni sus IDs. |
| **VST3 primero** | El bundle VST3 es el entregable obligatorio. CLAP es opcional y no bloquea M5. |
| **Linux x86_64 primero** | El packaging de v1 es Linux. macOS/Windows no están en el alcance de este plan. |
| **Banco de presets de solo lectura** | v1 no tiene presets de usuario ni editor de samples. El estado del host guarda la edición. |

### 0.3 Reconciliación de numeración WP

La sección §14 de la arquitectura usa una numeración WP0..WP12. Este plan usa
la numeración solicitada WP0..WP14, que separa el wrapper VST3 y divide
Atmósfera/Transiente. **La numeración de este documento es la autoritativa para
la ejecución.** La tabla de equivalencia evita ambigüedad:

| Plan | Nombre en este plan | Equivalente en arquitectura §14 |
| --- | --- | --- |
| WP0 | Scaffolding, `klyntone-synth-core`, CI | WP0 |
| WP1 | Contrato de 133 parámetros | WP1 |
| WP2 | Voice/engine skeleton | WP2 |
| WP3 | Digital Fracture | WP3 |
| WP4 | Cinematic Resonance | WP4 |
| WP5 | Cosmic Atmosphere | WP5 (parte) |
| WP6 | Procedural Transient | WP5 (parte) |
| WP7 | Temporal Modulation | WP6 |
| WP8 | Temporal Collapse | WP7 |
| WP9 | Chain/limiter | WP8 |
| WP10 | Plugin VST3/estado | Split implícito de WP2 + §8.8/§12.5 |
| WP11 | UI | WP9 |
| WP12 | Presets | WP10 |
| WP13 | Packaging/instalación | WP11 |
| WP14 | QA/perf/renders | WP12 |

Las referencias de §2.7 de la arquitectura ("Work package") usan la numeración
vieja; se traducen con esta tabla. No es un blocker documental, pero todo PR
debe citar el WP de este plan, no el de §14.

**Fase B — ola v2.** La identidad “Cinematic Temporal Distortion” no reutiliza
números WP: usa **R0–R10** para que un PR, un test o un riesgo no confundan una
corrección del baseline con un rediseño del motor. Reglas:

| Prefijo | Uso | Fuente autoritativa |
| --- | --- | --- |
| `WP0`–`WP14` | Baseline v0.2.1, cerrado | §2 y §0.6 de este plan |
| `R0`–`R10` | Ola v2 de identidad, aditiva | §12 de este plan |
| `V-G0`–`V-G6` | Gates de la ola v2 | §12.15 |
| `S11`–`S18` | Spikes de la ola v2 | `TEMPORAL_FRACTURE_RISKS.md` §7.2 |
| `D-11`–`D-18` | Decisiones abiertas v2 | `TEMPORAL_FRACTURE_RISKS.md` §5 |

Un PR de Fase B cita `Rn` y el WP baseline que toca; nunca un WP fuera de
`WP0`–`WP14`.

### 0.4 Convenciones de complejidad

- Cada WP y cada R declara **complejidad para agentes**: **Alta**, **Media** o
  **Baja**. Mide cuánta incertidumbre, superficie de contrato y verificación
  requiere, no cuánto tarda.
- La complejidad no se traduce en duración: este plan no cuantifica tiempo ni
  esfuerzo.
- Cada WP/R declara **dependencias** y **paralelización**: qué debe estar
  congelado antes de empezar y con qué otros puede correr a la vez.
- El avance se mide por **gates y evidencia** (§1.6, §4, §7), no por antigüedad
  del trabajo.
- Un WP no se considera terminado por "compila": se considera terminado por su
  checklist de §7.
- La máquina de referencia para CPU es x86_64, 8 núcleos, 3.5 GHz, Rust
  release, 48 kHz, como §13 de la arquitectura.

### 0.5 Estado de ejecución de v0.2.1

La ejecución real se registra en
`docs/temporal-fracture/TEMPORAL_FRACTURE_STATUS.md`. La Fase A está cerrada y
se trata como **baseline congelado** para la ola v2:

- WP0–WP13 cerrados; WP14 cerrado con desviaciones documentadas.
- Gate G0 cumplido en `klyntone-synth-core` y `klyntone-fracture`:
  `fmt`, `clippy -D warnings`, `cargo test --release` y
  `build --release --locked`.
- G1 validado localmente (el workflow de plugins existe; no se ejecutó en
  remoto porque esta pasada no hace push/commit).
- G2 cubierto en lo automatizable: matriz 44.1/48/96/192 kHz × bloques
  1/64/512/2048, renders, UI headless, performance y loudness/mono. La suite
  fuzz/property del test plan no está implementada en este repo.
- G3 parcial: bundle/probe/`validate.py`, 100 ciclos de preset, soak real de
  600 s y packaging pasan; quedan la matriz manual de host/DAW/MPE/escucha,
  la memoria RSS por instancia y la generación del AppImage (falta
  `appimagetool`).
- Loudness cerrado: spread LUFS 2.0 LU dentro del objetivo [PROP] de
  3 LU, CPU de 1 voz a 2×/1× por encima de su línea de fallo en el APU de
  4 núcleos usado, y 4× con 16 voces como ajuste offline en ese host.

La Fase A no se reabre para la identidad v2. Cualquier cambio de comportamiento
del baseline se considera regresión y bloquea la promoción de la ola v2.

### 0.6 Baseline v0.2.1 — WP0–WP14 completado

| WP | Entrega baseline | Estado | Evidencia de cierre |
| --- | --- | --- | --- |
| WP0 | Scaffolding, `klyntone-synth-core`, CI | **Completado** | Dos workspaces; 12 tests de primitivas; workflow de plugins |
| WP1 | Contrato de 133 parámetros | **Completado** | `parameter_contract.rs`; conteo 21/15/14/13/9/18/15/17/11; golden de IDs/defaults |
| WP2 | Voice/engine skeleton, MPE, shared state | **Completado** | `voice_allocation`, `engine_smoke`, `block_split`, `latency`, `event_mapping` |
| WP3 | Digital Fracture | **Completado** | Pitch A4, alias 2×/4×, fold, sub, ruido, fase y determinismo; renders |
| WP4 | Cinematic Resonance | **Completado** | Ratios, T60, inarmonicidad, stretch, spread, key track, modos/quality, NaN, soak |
| WP5 | Cosmic Atmosphere | **Completado** | Air voices, formantes, choir/octava, evolución, spread, denormals, CPU |
| WP6 | Procedural Transient | **Completado** | Cinco caracteres, decay, velocity, routing, random determinista, CPU |
| WP7 | Temporal Modulation | **Completado** | Divisiones, free-run/fallback 120, sync, fase por voz, chaos, smoothing, depths |
| WP8 | Temporal Collapse | **Completado** | Routing, time mapping, freeze, feedback máximo, pulso, quantize, tail; soak 600 s |
| WP9 | Chain y limiter | **Completado** | Drive, EQ, chorus, reverb, width, limiter, DC, reset; ceiling −1 dBFS |
| WP10 | Wrapper VST3, estado y latencia | **Completado** | Probe VST3; latencia 0/50/50; estado 3548 bytes; 133 parámetros host |
| WP11 | Editor de 8 páginas | **Completado** | 26 tests UI headless; cobertura 133; layout 1280×800; snapshots |
| WP12 | Presets y validador | **Completado** | 11 presets × 133 IDs; `validate.py` limpio; 10 WAV de QA |
| WP13 | Packaging, scanner e instalación | **Completado** | `PKGBUILD`, `install-user.sh`, AppDir, scanner con hint `fracture` |
| WP14 | QA, performance, soak y renders | **Completado con desviaciones** | `performance`, `long_run`, `sample_rate_matrix`, `preset_cycles`, `loudness_mono`; soak 600 s |

Desviaciones vigentes del baseline que la ola v2 hereda como restricciones:
CPU medida en APU de 4 núcleos (no en la máquina de referencia de 8), 4× con 16
voces como ajuste offline, matriz manual de host/DAW/MPE/escucha pendiente,
`appimagetool` ausente, fuzz/property y RSS por instancia no medidos. Ninguna de
estas desviaciones se corrige dentro de R0–R10; se registran como riesgos
residuales.

---

## 1. Estrategia de ejecución y estado actual

### 1.1 Principios de ejecución

1. **Contrato antes que sonido, sonido antes que UI, UI antes que packaging.**
   El orden evita rehacer parámetros, páginas y presets. En Fase B, el contrato
   de 144 IDs y el bypass exacto preceden a cualquier capa.
2. **Un dueño por archivo compartido.** Los módulos de motor tienen dueño
   único; los `mod.rs` y los archivos raíz se tocan en PRs pequeños y
   coordinados.
3. **Interfaces congeladas por milestone.** Lo que se congela en M1 no se
   renombra; solo se agrega de forma aditiva y con test.
4. **Audio thread primero.** Cada motor nace con su test de estabilidad y su
   presupuesto de CPU; la optimización no se deja para el final.
5. **Prototipo acotado por evidencia para lo incierto.** Freeze, banco modal y
   reverb tienen prototipos con criterio de continuar/matar; si no convencen, se
   decide en el gate y no se agregan capas indefinidamente.
6. **Integración continua por WP.** Las ramas se integran en cuanto el WP está
   completo y verde; si un WP no puede integrarse sin romper interfaces, se
   parte o se reduce el alcance.
7. **Nada de scope creep.** CLAP, presets de usuario, formatos extra y
   visualizadores sofisticados quedan fuera del camino crítico. La ola v2 no
   agrega motores fuera de A–E ni páginas fuera de IDENTITY/ADVANCED.

### 1.2 Supuestos

| Supuesto | Impacto si falla |
| --- | --- |
| Rust stable con edition 2024 y las versiones de `nice-plug 0.4.2`, `nice-plug-egui 0.6.0`, `egui 0.37` compilan en el entorno actual | WP0 se bloquea; habría que fijar versiones o parchear el wrapper |
| El repo parte de `main` limpio salvo `docs/temporal-fracture/` sin trackear | Ruido en PRs y merges |
| Hay agentes suficientes para paralelizar motores DSP y UI/infra | Los WPs se serializan; ver §5.3 |
| El host de validación es el probe VST3 del repo, no una matriz de DAWs | Un bug específico de DAW puede aparecer post-M5 |
| El transporte del host puede faltar; el engine usa fallback 120 BPM | Los tests de sync deben cubrir ausencia de transporte |
| La máquina de referencia está disponible para benchmarks locales | Los objetivos de CPU no se pueden certificar en CI |
| Hay capacidad de revisión para aprobar PRs sin bloquear merges | La integración se serializa |
| No se agregan dependencias de audio externas | Cualquier tentación de sampler/decoder se rechaza |
| El banco de 10 presets es suficiente para v1 | No se agrega user bank en este plan |

### 1.3 Estado actual del repo (verificado)

| Área | Estado real | Consecuencia |
| --- | --- | --- |
| Workspace raíz | `Cargo.toml` con 9 crates (`klyntone-core`, `-audio`, `-dsp`, `-media`, `-plugin`, `-plugin-lv2`, `-plugin-vst2`, `-ui`, `-app`), resolver 3, edition 2024 | No se agrega Fracture como miembro del workspace raíz; es workspace independiente |
| Plugins existentes | `klyntone-noctyra`, `klyntone-orchestra`, `klyntone-plugin-common`, `sfizz-*` | NOCTYRA y common son la referencia directa; Orchestra no se toca |
| NOCTYRA | v0.5.2, 8 voces, 2 capas, 132 parámetros, 50 presets, VST3, editor 1100×700 | Se reutilizan patrones, no el engine; Fracture necesita 16 voces y 4 motores |
| `klyntone-plugin-common` | `#![forbid(unsafe_code)]`, única dependencia `egui 0.37`, widgets y tema | Se usa tal cual; no se duplican tokens ni se hardcodean colores |
| `crates/klyntone-plugin` | Scanner pasivo, `standard_paths()`, probe VST3, cache | Es la herramienta de validación; no es dependencia del plugin |
| Scanner | `INSTRUMENT_HINTS` incluye `"synth"`, `"instrument"`, `"sampler"`, pero no `"fracture"` | WP13 debe agregar el hint o el bundle se clasifica como efecto |
| CI | `.github/workflows/ci.yml` solo corre fmt/clippy/test del workspace raíz | WP0 debe agregar jobs para los dos workspaces de plugin |
| Empaquetado | `PKGBUILD`, `scripts/install-user.sh` y `packaging/build-appimage.sh` solo conocen Orchestra y NOCTYRA | WP13 agrega Fracture; no se toca la lógica de AppImage salvo el bloque nuevo |
| Tests de referencia | `preset_render.rs`, `render_presets.rs`, tests de engine de NOCTYRA, `discovery.rs`, `cache.rs`, probe | Se copian patrones de test, no código de producción |
| Estado de la app | `docs/status.md`: F5/F6/F7 en progreso; no hay clock/transporte MIDI | El plugin usa `ProcessContext::transport()` de nice-plug, no el clock de la app |
| `klyntone-synth-core` | No existe | WP0 lo crea |
| `klyntone-fracture` | No existe | WP0 lo crea |
| Git | `main` @ `814f645`; solo hay un worktree; `docs/temporal-fracture/` está sin trackear | El plan de ramas parte de este estado |

### 1.4 NOCTYRA: qué se reutiliza y qué no

| Componente | Fuente | Modo de reutilización | Riesgo |
| --- | --- | --- | --- |
| Wrapper VST3, `Plugin`/`Vst3Plugin`, `process` con eventos | `plugins/klyntone-noctyra/src/lib.rs` | Copiar el patrón y adaptar a `SynthEvent`; no depender del crate | Bajo |
| PolyBLEP, SVF TPT, ADSR, `Noise`, `Drift`, `XorShift32`, decimador | `plugins/klyntone-noctyra/src/dsp/` | Extraer/adaptar a `klyntone-synth-core` con tests propios | Medio: drift numérico |
| Asignación de voces y stealing | `plugins/klyntone-noctyra/src/dsp/engine.rs` | Copiar reglas y tests; Fracture añade MPE, 16 voces, mono/legato | Medio |
| `CommandRing` UI→audio | `plugins/klyntone-noctyra/src/dsp/engine.rs` | Replicar patrón de array fijo de atómicos | Bajo |
| Params/preset/validate | `plugins/klyntone-noctyra/src/lib.rs`, `presets.rs`, `presets/validate.py` | Copiar estructura y filosofía; IDs y banco nuevos | Medio: 133 entradas manuales |
| Editor y tema | `plugins/klyntone-noctyra/src/editor.rs`, `theme.rs` | Usar `klyntone-plugin-common`; adaptar layout a 8 páginas | Medio |
| Bundle script | `plugins/klyntone-noctyra/scripts/bundle-linux.sh` | Copiar/adaptar nombre y `.so`; verificar símbolos | Bajo |
| Probe/scan | `crates/klyntone-plugin` | Usar como validación externa; agregar hint en WP13 | Bajo |
| Engine de la DAW | `crates/klyntone-audio`, `crates/klyntone-app` | **No se usa**. El plugin es un instrumento que el host carga | N/A |
| Dependencias de samples (`sfizz`, `hound`) | Orchestra / media | **Prohibidas** en Fracture | N/A |

### 1.5 Brechas actuales y WP responsable

| Brecha | WP |
| --- | --- |
| Crate de primitivas synth | WP0 |
| Contrato de 133 parámetros | WP1 |
| Voice manager de 16 voces con MPE | WP2 |
| Digital Fracture | WP3 |
| Banco modal | WP4 |
| Atmósfera/formantes | WP5 |
| Transientes procedurales | WP6 |
| Modulación temporal y step sequencer | WP7 |
| Colapso temporal | WP8 |
| Cadena, reverb y limiter | WP9 |
| Wrapper VST3, estado y latencia | WP10 |
| Editor de 8 páginas | WP11 |
| Banco de 10 presets y validador | WP12 |
| Bundle, PKGBUILD, install, AppImage, scanner hint | WP13 |
| Benchmarks, soak, renders y matriz de sample rates | WP14 |

### 1.6 Estrategia de calidad y gates

- **Gate de contrato (M1):** ningún motor ni página de UI avanza si el
  manifiesto de 133 IDs no está congelado. En Fase B, el gate equivalente
  `V-G1` exige 144 IDs, bypass exacto y migración.
- **Gate de audio (M2):** cada motor debe producir audio no silencioso, sin
  NaN, con test unitario y un render de referencia.
- **Gate de identidad (M3):** el colapso debe sonar a colapso, no a reverb
  genérica; se decide con A/B y presets extremos. En Fase B, `V-G4` exige
  etapas, 11 controles y A/B contra v0.2.1.
- **Gate de producto (M4):** probe, estado, UI y 10 presets funcionando juntos.
- **Gate de release (M5):** métricas de §13, soak de 10 minutos, packaging y
  CI verde.
- **Gates de identidad v2 (`V-G0`–`V-G6`):** se definen en §12.15. El protocolo
  perceptual de `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §9 es la única vía para
  promover presets de identidad.

---

## 2. Grafo de work packages

> **Estado:** WP0–WP14 son la **Fase A (baseline v0.2.1)** y están completados.
> Esta sección se conserva como registro de alcance, interfaces y criterios de
> aceptación ejecutados. La ola v2 no agrega WPs: usa R0–R10 en §12.

### 2.0 Grafo y olas de ejecución

```text
WP0 ──► WP1 ──► WP2 ──┬──► WP3 ──┐
                      ├──► WP4 ──┤
                      ├──► WP5 ──┤
                      ├──► WP6 ──┤
                      ├──► WP7 ──► WP8 ──┤
                      └──► WP9 ──┘        │
WP1 ─────────────────────► WP11 ──────────┤
WP2 ─────────────────────► WP10 ──────────┤
WP1 ─────────────────────► WP12 (schema) ─┤
WP3..WP9 ────────────────► WP12 (banco) ──┤
WP10 + WP12 ─────────────► WP13 ──────────┤
WP3..WP13 ───────────────► WP14 ──────────┘
```

Olas recomendadas:

| Ola | Trabajo | Nota |
| --- | --- | --- |
| W0 | WP0 | Infraestructura y crate compartido |
| W1 | WP1; WP10a (stub de wrapper); WP11a (shell de UI); WP13a (scripts en dry-run) | El contrato es el cuello de botella |
| W2 | WP2a (interfaces/skeleton) y luego WP2b; WP3/WP4/WP5/WP6/WP9 pueden empezar cuando WP2a congela `Voice`/`Engine` | WP2a se limita a interfaces y no absorbe lógica de motores |
| W3 | WP7; WP8 (prototipo de delay en paralelo); WP10b; WP11b | WP8 espera el frame global de WP7 |
| W4 | WP12; integración de WP10/WP11; WP13 | Los motores ya suenan |
| W5 | WP14; hardening; release candidate | Soak y métricas |

**Sub-olas internas (para paralelizar sin reabrir interfaces):**

- **WP2a:** tipos base, traits, `Engine` skeleton, `SharedState`, stubs de
  motores. **WP2b:** `VoiceManager` completo (MPE, stealing, sustain,
  mono/legato) y tests de audio.
- **WP10a:** wrapper mínimo con buses/MIDI y export VST3. **WP10b:** estado,
  latencia, `preset_epoch`, standalone y CLAP opcional.
- **WP11a:** tema, shell, header, layout y navegación. **WP11b:** páginas,
  visualizadores, browser y accesibilidad completa.
- **WP12a:** schema, JSON y validador. **WP12b:** banco afinado, loudness y
  render de los 10 presets.
- **WP13a:** scripts, README y bundler en dry-run. **WP13b:** probe final,
  instalación y paquete.

### 2.1 WP0 — Scaffolding, `klyntone-synth-core` y CI

**Objetivo.** Crear los dos workspaces independientes, el crate de primitivas
DSP y los jobs de CI que harán visible el plugin en cada PR.

**Alcance.**
- Crear `plugins/klyntone-synth-core` con `PolyBlepOsc`, `TptSvf`, `OnePole`,
  `Adsr`, `XorShift32`, `Noise`, `Drift`, `Decimator`, `flush_denormal`,
  `midi_note_to_hz`.
- Crear `plugins/klyntone-fracture` con el árbol de §4 de la arquitectura,
  módulos vacíos compilables, `bundler.toml`, `README.md`,
  `THIRD_PARTY_LICENSES.md`, `design/README.md`, `presets/README.md` y
  `scripts/bundle-linux.sh`.
- Agregar jobs de CI para `klyntone-synth-core` y `klyntone-fracture`.
- No crear todavía el export VST3 ni los 133 parámetros; eso es WP1/WP10.

**Dependencias.** Ninguna. Es el primer WP.

**Archivos/módulos esperados.**
- `plugins/klyntone-synth-core/Cargo.toml`, `src/lib.rs`, `src/osc.rs`,
  `src/filter.rs`, `src/env.rs`, `src/rng.rs`, `src/noise.rs`,
  `src/decimator.rs`, `src/util.rs`, `tests/primitives.rs`.
- `plugins/klyntone-fracture/Cargo.toml`, `src/lib.rs`, `src/params.rs`,
  `src/presets.rs`, `src/theme.rs`, `src/dsp/mod.rs`, `src/dsp/engines/mod.rs`,
  `src/dsp/temporal/mod.rs`, `src/editor/mod.rs`, `src/bin/standalone.rs`,
  `tests/`, `presets/`, `scripts/bundle-linux.sh`, `bundler.toml`.
- `.github/workflows/ci.yml`.

**Interfaces públicas.** Las primitivas de `klyntone-synth-core` deben
exponerse con nombres estables y sin dependencias de egui/audio:

```rust
pub struct PolyBlepOsc { /* ... */ }
pub struct TptSvf { /* ... */ }
pub struct OnePole { /* ... */ }
pub struct Adsr { /* ... */ }
pub struct XorShift32 { /* ... */ }
pub struct Noise { /* ... */ }
pub struct Drift { /* ... */ }
pub struct Decimator { /* ... */ }

pub fn midi_note_to_hz(note: f32, tuning_ref_hz: f32) -> f32;
pub fn flush_denormal(x: f32) -> f32;
```

**Contrato I/O.**
- Entrada: `sample_rate`, `oversample`, parámetros de cada primitiva.
- Salida: muestras `f32` mono/estéreo; el decimador entrega latencia conocida.
- RT: sin `unsafe`, sin `std::sync`, sin locks, sin allocations en `process`;
  allocations solo en `prepare`.
- Determinismo: `XorShift32` con estado `u32`; misma semilla, misma secuencia.

**Entregables.**
- Dos workspaces que compilan con `cargo build --release --locked`.
- `cargo test --release` verde en ambos.
- Jobs de CI que corren fmt, clippy y tests en cada workspace.
- Bundle script que falla de forma explícita si faltan símbolos VST3 (se
  completa en WP10).
- Documento de handoff de primitivas en `plugins/klyntone-synth-core/README.md`.

**Criterios de aceptación.**
1. `plugins/klyntone-synth-core` no tiene dependencias externas.
2. `#![forbid(unsafe_code)]` y ausencia de `std::sync` verificables por grep.
3. `plugins/klyntone-fracture` compila como `cdylib` y `lib`, aunque todavía no
   exporte VST3.
4. El CI raíz sigue verde y se agregan dos jobs nuevos sin romper el cache.
5. `cargo fmt --check` y `cargo clippy --all-targets -- -D warnings` pasan en
   ambos workspaces.
6. No se modificó `plugins/klyntone-noctyra/**` ni el `Cargo.toml` raíz.

**Tests.**
- `klyntone-synth-core/tests/primitives.rs`: PolyBLEP genera una onda acotada;
  SVF es estable a Q alto; ADSR llega a 0; decimador reporta latencia 50;
  RNG es determinista; `flush_denormal` devuelve 0 bajo 1e-20.
- `klyntone-fracture/tests/` con un smoke test de compilación de módulos.
- CI: `cargo test --release` en cada workspace.

**Requisitos de integración.**
- WP3–WP9 consumen solo las primitivas congeladas de este WP.
- WP2 define los `MAX_*` y los tipos base; WP0 solo deja el esqueleto.
- WP10 agrega el export VST3; WP0 no adelanta el wrapper.

**Riesgos.**
- Extracción de primitivas con drift numérico respecto de NOCTYRA: mitigar con
  tests de estabilidad y comparación de métricas, no de muestras exactas.
- CI lento por compilar release en dos workspaces: cachear `target` y usar
  `cargo test --release` solo en el job del plugin.
- Edición 2024 no soportada por alguna dependencia: fijar toolchain y versiones.

**Complejidad para agentes.** Media. Es el primer WP y bloquea a todos los
demás; sus dos workspaces y sus jobs de CI pueden construirse en ramas separadas
antes de integrarse.

**Agente sugerido.** Infra/Core Agent (Rust, CI, sin trabajo de UI).

---

### 2.2 WP1 — Contrato de 133 parámetros

**Objetivo.** Implementar el contrato estable de parámetros, el snapshot plano
`Copy`, los enums y la matemática pura de macros/performance, con un test que
falle ante cualquier cambio de conteo, unicidad, rango o default.

**Alcance.**
- `params.rs`: `FractureParamsNicePlug` con `#[derive(Params)]`, 133 `#[id]`,
  helpers de percent/time/unit/int/bool, smoothing por tipo.
- `FractureParams` plano y `Copy` con 9 sub-structs; `Default` exacto de §7.
- `FractureParams::effective()` con macros §7.11, key track, aftertouch,
  modwheel y clamp; sin allocations.
- Enums y tablas de §Apéndice A.
- `presets.rs` esqueleto: schema, parser tolerante, `PresetBank`, `Preset`,
  `apply_preset` (el banco real es WP12).
- `tests/parameter_contract.rs`.

**Dependencias.** WP0.

**Archivos/módulos esperados.**
- `plugins/klyntone-fracture/src/params.rs`
- `plugins/klyntone-fracture/src/presets.rs`
- `plugins/klyntone-fracture/src/dsp/mod_matrix.rs`
- `plugins/klyntone-fracture/tests/parameter_contract.rs`
- `plugins/klyntone-fracture/presets/README.md`

**Interfaces públicas.**

```rust
#[derive(Params)]
pub struct FractureParamsNicePlug { /* 133 campos con #[id] */ }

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
    pub fn effective(&self) -> FractureParams;
}
```

**Contrato I/O.**
- Entrada: valores nativos del host/UI, no normalizados.
- Salida: `FractureParams` `Copy`, sin `Vec`, `String`, `Box`, `Arc`.
- `effective()` es puro y determinista; se llama una vez por bloque.
- RT: sin audio, sin I/O, sin locks; el snapshot se copia al inicio del bloque.

**Entregables.**
- Manifiesto de 133 IDs con tipo, rango, default, unidad, categoría y motor.
- Test de contrato con el conteo por grupo: 21/15/14/13/9/18/15/17/11.
- Test de `effective()`: macro 0.5 neutra, extremos clampeados, `cr_decay_s`
  multiplicativo, `tm_rate_hz` exponencial, `df_level` aditivo.
- Parser de presets que ignora IDs desconocidos, respeta defaults faltantes y
  acepta bools/números.
- Documentación de los IDs en el README del plugin.

**Criterios de aceptación.**
1. `param_map()` devuelve exactamente 133 IDs únicos.
2. Cada ID coincide con §7.2–§7.10 en tipo, rango, default, unidad y motor.
3. Los enums coinciden con §Apéndice A.
4. `FractureParams` es `Copy`; un test de compilación lo verifica.
5. `effective()` no aloca y clampa todos los resultados.
6. No se renombra ningún ID después del gate M1.
7. `presets.rs` parsea un JSON vacío y uno con IDs desconocidos sin romper.

**Tests.**
- `tests/parameter_contract.rs`: conteo total y por grupo, unicidad, rangos,
  defaults, tipos, categorías, motores.
- `tests/parameter_contract.rs::effective_macros_neutrales`.
- `tests/parameter_contract.rs::effective_clamps_extremos`.
- `tests/parameter_contract.rs::enums_appendices`.
- `tests/parameter_contract.rs::snapshot_is_copy`.
- `tests/preset_schema.rs`: schema/version, unknown ID warning, missing default,
  bool/number coercion.

**Requisitos de integración.**
- WP2 consume `FractureParams::effective()` y los sub-structs.
- WP11 usa `param_map()` para cobertura de UI.
- WP12 usa los IDs y rangos para el validador.
- WP14 usa el manifiesto para la matriz de trazabilidad.

**Riesgos.**
- 133 entradas manuales con errores de tipeo: mitigar con una tabla golden y
  revisión cruzada; el test debe fallar ruidosamente.
- Cambios de default después de M1: prohibidos salvo bug documentado; un default
  distinto cambia el estado de fábrica.
- `effective()` con fórmulas ambiguas: usar exactamente §7.11 y tests de valores
  límite.

**Complejidad para agentes.** Media. Depende de WP0 y es el cuello de botella del
plan: WP2, WP10 y WP11 no avanzan sin el contrato congelado. El manifiesto y el
test se pueden preparar en paralelo con WP0, pero no se congelan antes.

**Agente sugerido.** Contract/Params Agent con revisión de DSP y UI.

---

### 2.3 WP2 — Voice/engine skeleton

**Objetivo.** Tener un motor de 16 voces, eventos sample-accurate, transporte,
shared state y un `process_block` completo que renderice silencio o un motor de
prueba, con las interfaces que todos los motores usarán.

**Alcance.**
- `voice_manager.rs`: asignación libre → liberada más antigua → stealing según
  `voice_steal_mode`; fade de 2 ms; note ID; sustain; MPE; mono/legato; glide.
- `voice.rs`: composición DF+CR+CA+PT, envelopes de voz, pan, gain, reset,
  `StealFade`, `is_active`/`is_released`/`tail_active`.
- `engine.rs`: `process_block`, división por `timing`, `CONTROL_BLOCK=16`,
  decimador, collapse/chain como stages enchufables, telemetría.
- `shared.rs`: `SharedState`, `UiCommand`, `CommandRing` de arrays fijos.
- `dsp/mod.rs`: exports y constantes `MAX_VOICES=16`, `MAX_RESONATOR_MODES=16`,
  `MAX_AIR_VOICES=4`, `MAX_BLOCK_FRAMES=2048`, `MAX_EVENTS=2048`,
  `CONTROL_BLOCK=16`, `MAX_OVERSAMPLE=4`.
- Stubs no-op de los cuatro motores para que WP3–WP9 los reemplacen sin tocar
  `voice.rs`.

**Dependencias.** WP0, WP1.

**Archivos/módulos esperados.**
- `src/dsp/engine.rs`, `voice.rs`, `voice_manager.rs`, `shared.rs`, `mod.rs`
- `src/dsp/engines/*.rs` (stubs iniciales)
- `src/dsp/temporal/mod.rs` (stub)
- `tests/voice_allocation.rs`, `tests/engine_smoke.rs`

**Interfaces públicas.** §8.3–§8.7 de la arquitectura:

```rust
pub struct VoiceManager { /* [Voice; 16] */ }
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
    pub fn render_add(&mut self, left: &mut [f32], right: &mut [f32],
                      frames: usize, params: &FractureParams,
                      modulation: &TemporalModulation);
    pub fn active_count(&self) -> usize;
}

pub struct Engine { /* ... */ }
impl Engine {
    pub fn new(shared: Arc<SharedState>) -> Self;
    pub fn prepare(&mut self, sample_rate: f32, max_block: usize);
    pub fn reset(&mut self);
    pub fn set_params(&mut self, params: FractureParams);
    pub fn set_transport(&mut self, transport: TransportSnapshot);
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32],
                         frames: usize, events: &[SynthEvent]);
    pub fn latency_samples(&self) -> u32;
    pub fn tail_active(&self) -> bool;
}
```

**Contrato I/O.**
- Entrada: `left/right` con capacidad ≥ `frames`; eventos ordenados por
  `timing`; `FractureParams` ya efectivo; `TransportSnapshot` una vez por bloque.
- Salida: buffers de audio escritos (no sumados) por `Engine`; `Voice` suma.
- RT: sin alloc/lock/IO; buffers reservados en `prepare`; bloques >2048 se
  subdividen; eventos >2048 se descartan y se cuenta.
- Determinismo: semilla por voz `rng_seed ^ note<<8 ^ channel<<16 ^ sequence`.
- Fallback: sin tempo → 120 BPM; sin posición → free-run.
- NaN: voz `kill()`, salida 0, contador atómico.

**Entregables.**
- Asignación de 16 voces con stealing determinista y fade de 2 ms.
- `process_block` que renderiza silencio con stubs, y señal con un motor de
  prueba.
- `SharedState` con voces, presión, picos, CPU, freeze y ring de audición.
- Tests de asignación, MPE, sustain, mono/legato, bloque y telemetría.
- Documento de handoff de interfaces para WP3–WP9.

**Criterios de aceptación.**
1. 16 voces máximo; `voice_count` solo baja.
2. Libre → liberada más antigua → stealing según modo; mismo note ID es
   retrigger, no robo.
3. 32 note-ons con 16 voces no producen duplicados ni discontinuidades >0.05.
4. Sustain CC64, all sound off y reset funcionan.
5. MPE: master 1/16, miembros 2..15, pressure/tuning/timbre por nota.
6. `process_block` con bloques 1..2048 no panic y no aloca.
7. `latency_samples()` devuelve 0 a 1× y 50 a 2×/4× (con el decimador de WP0).
8. `SharedState` publica voces/picos/CPU sin locks.

**Tests.**
- `tests/voice_allocation.rs`: 16 voces, stealing oldest/quietest/lowest,
  preferencia de liberadas, retrigger por note ID, sustain, MPE, mono/legato,
  all sound off.
- `tests/engine_smoke.rs`: silencio con stubs, división por eventos, fallback de
  transporte, subdivisión de bloques, `tail_active`.
- `tests/realtime_safety.rs` (versión temprana): contador de allocations en
  `process_block` con un motor de prueba.
- `tests/shared_state.rs`: ring lleno/vacío, descarte, atomicidad básica.

**Requisitos de integración.**
- WP3–WP9 implementan los stubs sin editar `voice.rs`/`engine.rs`; si necesitan
  un cambio de interfaz, lo pide al dueño de WP2.
- WP10 envuelve `Engine` y mapea `NoteEvent` a `SynthEvent`.
- WP11 lee `SharedState` y nunca llama al engine.

**Riesgos.**
- Subestimar el voice manager: es la base de todo; no se debe apurar.
- Clicks de stealing: el fade y el reset de fase deben testearse con audio.
- Cambios de interfaz tardíos: congelar en M2a y tratar todo cambio como PR
  pequeño con revisión.
- CPU de 16 voces: el skeleton no debe agregar trabajo por sample innecesario.

**Complejidad para agentes.** Alta. Depende de WP0 y WP1. La parte WP2a
(interfaces) debe cerrarse antes de paralelizar; WP2b puede convivir con el
arranque de WP3–WP6 y WP9.

**Agente sugerido.** Engine Agent con revisión de DSP.

---

### 2.4 WP3 — Digital Fracture

**Objetivo.** Implementar la fuente digital principal: osciladores PolyBLEP,
copia fracturada, wavefold, sub, ruido, drift y drive, con salida mono y
`last_sample` para excitar la resonancia.

**Alcance.**
- 15 parámetros `df_*` de §7.3.
- Waveforms Saw/Square/Pulse/Triangle/Sine/Fractured.
- Fractured: fase discontinua + shaper suave; `df_fold` con `sin`/`tanh`.
- Detune, phase random determinista, sub a 1/2 octavas, ruido blanco/rosa,
  drive `tanh` con makeup.
- `render_add` mono; el pan se aplica en `Voice`.

**Dependencias.** WP2.

**Archivos/módulos esperados.**
- `src/dsp/engines/digital_fracture.rs`
- `tests/dsp_units.rs` (sección DF)
- `tests/df_alias.rs` (si se separa del anterior)

**Interfaces públicas.** §6.2:

```rust
pub struct DigitalFracture { /* estado fijo */ }
impl DigitalFracture {
    pub fn new(seed: u32) -> Self;
    pub fn prepare(&mut self, sample_rate: f32, oversample: usize);
    pub fn reset(&mut self);
    pub fn note_on(&mut self, ctx: &NoteContext, params: &DfParams);
    pub fn note_off(&mut self);
    pub fn set_params(&mut self, params: &DfParams);
    pub fn render_add(&mut self, out: &mut [f32], frames: usize,
                      mods: &ModFrame, params: &DfParams);
    pub fn last_sample(&self) -> f32;
}
```

**Contrato I/O.**
- Entrada: buffer mono a sumar, `ModFrame.pitch_semitones`, `DfParams`, nota.
- Salida: suma mono; `last_sample` para `CinematicResonance::excite`.
- Sample rate: base × oversample; sin alloc; flush de denormals; reset ante
  `!is_finite`.
- Pitch: nota + `df_pitch` + fine/100 + tuning + mods, clampeado.
- Amplitud: limitada antes del bus; `df_level` suavizado.

**Entregables.**
- DF audible en las 6 formas de onda.
- Fracture/fold con límites estables y sin alias fuera de presupuesto.
- Sub y ruido con color.
- Tests de pitch, alias, fold, sub, ruido, fase y DC.
- Render de referencia `renders/m2/df_saw_1k.wav`.

**Criterios de aceptación.**
1. A4 = 440 Hz ±0.1 % con `tuning_ref_hz=440`.
2. Saw 1 kHz: alias ≤ −60 dB a 2× y ≤ −75 dB a 4×.
3. Fractured/wavefold: alias ≤ −55 dB a 2× y ≤ −70 dB a 4×.
4. Fold nunca produce NaN/Inf y la salida queda acotada.
5. Sub a 1 y 2 octavas correcto; ruido blanco/rosa con tilt esperado.
6. `df_phase`/`phase_random` son deterministas por semilla.
7. CPU ≤ 0.7 % por voz a 48 kHz/2× (presupuesto; se mide en WP14).

**Tests.**
- `dsp_units::df_pitch_a4`.
- `dsp_units::df_polyblep_bounded`.
- `df_alias::saw_1k_2x_4x`.
- `df_alias::fractured_alias`.
- `dsp_units::df_fold_stability`.
- `dsp_units::df_sub_octaves`.
- `dsp_units::df_noise_color`.
- `dsp_units::df_phase_random_deterministic`.
- `dsp_units::df_dc_block`.

**Requisitos de integración.**
- `Voice` mezcla DF dry con `df_level`.
- `Voice` envía `last_sample * cr_excitation` a CR y `pt_resonator_send` a CR.
- `mod_matrix` aplica macros de fracture/fold y `at_timbre` antes del render.

**Riesgos.**
- Alias del wavefold: mitigar con 2×/4×, ADAA y límite de fold.
- Fracture que suena a distorsión genérica: A/B con presets y control de fold.
- CPU por voz: evitar cálculos por sample innecesarios; el mod es por bloque de
  16 frames.

**Complejidad para agentes.** Media. Depende de WP2. Se paraleliza con WP4, WP5,
WP6, WP9 y con el prototipo de WP8.

**Agente sugerido.** DSP Agent A (osciladores/alias).

---

### 2.5 WP4 — Cinematic Resonance

**Objetivo.** Implementar el banco modal de 16 modos con materiales, decay,
damping, inharmonicidad, stretch, spread, bow, resonancia y key tracking, en
estéreo y estable.

**Alcance.**
- 14 parámetros `cr_*` de §7.4.
- `MAX_RESONATOR_MODES=16`; `quality` y `resonator_modes` solo bajan el número
  efectivo.
- Tablas de ratios String/Glass/Metal/Wood/Stone; interpolación por
  `cr_inharmonic`.
- `TptSvf` bandpass por modo; Q desde decay/damping; feedback ≤0.85.
- Excitación desde DF/PT; `cr_bow` con ruido filtrado; stereo spread.
- Cola al note-off hasta −90 dBFS.

**Dependencias.** WP2, WP0 (primitivas), WP3 para excitación real (puede
prototiparse con impulso sintético).

**Archivos/módulos esperados.**
- `src/dsp/engines/cinematic_resonance.rs`
- `tests/dsp_units.rs` (sección CR)
- `tests/modal_stability.rs`

**Interfaces públicas.** §6.3:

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
    pub fn render_add_stereo(&mut self, left: &mut [f32], right: &mut [f32],
                             frames: usize, mods: &ModFrame, params: &CrParams);
    pub fn tail_active(&self) -> bool;
}
```

**Contrato I/O.**
- Entrada: excitación por muestra (DF/PT), `ModFrame.pitch/resonance`,
  `CrParams`, nota.
- Salida: suma estéreo; cola independiente del envelope de amp.
- RT: 16 modos preasignados; sin alloc; Q acotado; flush de denormals.
- Estabilidad: feedback ≤0.85; si `!is_finite`, reset del modo/banco.
- Determinismo: seeds por modo y por voz; sin tiempo del sistema.

**Entregables.**
- Banco modal con 5 materiales y 4/8/16 modos.
- Excitación DF/PT y bow.
- Tests de decay, ratios, estabilidad y spread.
- Render `renders/m2/cr_glass_chord.wav`.

**Criterios de aceptación.**
1. Los ratios de cada material coinciden con §6.3/§A.2.
2. `cr_decay_s` produce un T60 dentro del 10 % del valor pedido en el rango
   medio (0.5–8 s).
3. 16 modos a Q máximo y feedback 0.85 son estables 10 minutos.
4. `cr_inharmonic` interpola sin saltos; `cr_stretch` escala todas las
   frecuencias.
5. `cr_spread` produce diferencia L/R medible; `cr_key_track` sigue la nota.
6. `resonator_modes=4` y `quality=Draft` reducen el costo sin cambiar el pitch.
7. CPU ≤1.6 % por voz con 8 modos a 48 kHz/2× (objetivo; se mide en WP14).

**Tests.**
- `dsp_units::cr_material_ratios`.
- `dsp_units::cr_decay_t60`.
- `dsp_units::cr_inharmonic_interpolation`.
- `dsp_units::cr_stretch`.
- `modal_stability::max_q_and_feedback_10min` (o 60 s en CI, 10 min en WP14).
- `dsp_units::cr_stereo_spread`.
- `dsp_units::cr_mode_count_quality`.
- `dsp_units::cr_excitation_routing`.
- `dsp_units::cr_note_off_tail`.

**Requisitos de integración.**
- `Voice` llama `excite` con DF y PT; suma `render_add_stereo` con `cr_level`.
- `aftertouch_resonance` y `tm_resonance` se aplican al banco.
- WP9 no debe procesar CR por separado; CR ya es parte del bus de voz.

**Riesgos.**
- CPU del banco modal: es el riesgo #1 de CPU; prototipo 4→8→16 y decisión con
  benchmark.
- Inestabilidad con feedback alto: límite duro y soak.
- Suena a reverb en vez de cuerpo: A/B con materiales y presets; el decay debe
  ser modal, no difuso.

**Complejidad para agentes.** Alta. Depende de WP2 y de las primitivas de WP0;
la excitación real puede esperar a WP3. Se paraleliza con WP3, WP5, WP6 y WP9.

**Agente sugerido.** DSP Agent B (modal/resonadores) con revisión de estabilidad.

---

### 2.6 WP5 — Cosmic Atmosphere

**Objetivo.** Implementar la capa paralela de aire/coro: 4 air voices,
formantes, ruido, evolución lenta, choir, octava y spread estéreo.

**Alcance.**
- 13 parámetros `ca_*` de §7.5.
- 1..4 air voices cuasi-senoidales/triangulares con detune y drift.
- 3 formantes tipo vocal; `ca_choir` mezcla coro; `ca_air` ruido filtrado;
  `ca_noise` ruido de banda completa.
- `ca_evolution` random walk lento; `tm2`/`ModFrame` suman deriva.
- `ca_octave_mix`, `ca_phase`, `ca_spread`; salida estéreo directa al mix.

**Dependencias.** WP2, WP0.

**Archivos/módulos esperados.**
- `src/dsp/engines/cosmic_atmosphere.rs`
- `tests/dsp_units.rs` (sección CA)

**Interfaces públicas.** §6.4:

```rust
pub const MAX_AIR_VOICES: usize = 4;

pub struct CosmicAtmosphere { /* 4 air voices + formantes */ }
impl CosmicAtmosphere {
    pub fn new(seed: u32) -> Self;
    pub fn prepare(&mut self, sample_rate: f32, max_oversample: usize);
    pub fn reset(&mut self);
    pub fn note_on(&mut self, ctx: &NoteContext, params: &CaParams);
    pub fn note_off(&mut self);
    pub fn set_params(&mut self, params: &CaParams);
    pub fn render_add_stereo(&mut self, left: &mut [f32], right: &mut [f32],
                             frames: usize, mods: &ModFrame, params: &CaParams);
    pub fn tail_active(&self) -> bool;
}
```

**Contrato I/O.**
- Entrada: nota, `CaParams`, `ModFrame.pitch`, transporte opcional para drift.
- Salida: suma estéreo; no pasa por CR.
- RT: 4 osciladores + 3 formantes preasignados; sin alloc; denormals.
- Estéreo: pan fijo por air voice derivado de `ca_spread`.
- Determinismo: drift y evolución con RNG por voz.

**Entregables.**
- Capa CA audible con 1..4 voces y formantes.
- Choir/octave/air/noise con mezclas musicales.
- Tests de conteo, formantes, evolución, spread y denormals.
- Render `renders/m2/ca_choir.wav`.

**Criterios de aceptación.**
1. `ca_voices` 1..4 cambia el número de osciladores sin realloc.
2. Los formantes producen picos medibles y estables.
3. `ca_choir` y `ca_octave_mix` no clipean y se mezclan con nivel.
4. `ca_evolution` es un random walk lento, determinista y acotado.
5. `ca_spread` produce ancho estéreo sin cancelación mono total.
6. CPU ≤0.9 % por voz con 4 air voices a 48 kHz/2× (objetivo).
7. No hay zipper al mover `ca_formant`/`ca_air` (smoothing).

**Tests.**
- `dsp_units::ca_voice_count`.
- `dsp_units::ca_formant_response`.
- `dsp_units::ca_choir_mix`.
- `dsp_units::ca_evolution_deterministic`.
- `dsp_units::ca_stereo_spread`.
- `dsp_units::ca_octave_mix`.
- `dsp_units::ca_denormals`.

**Requisitos de integración.**
- `Voice` suma CA con `ca_level`; no envía a CR.
- `macro_atmosphere` y `tm2` se aplican antes del render.
- La UI de Atmosphere consume solo `ca_*`.

**Riesgos.**
- CPU con 4 voces × 16 voces físicas: quality y `ca_voices` deben bajar el
  costo.
- Formantes ásperos: diseño con bandpass suaves y tests de espectro.
- Deriva correlacionada entre voces: seeds/offsets separados.

**Complejidad para agentes.** Media. Depende de WP2 y WP0. Se paraleliza con WP3,
WP4, WP6, WP9 y el prototipo de WP8.

**Agente sugerido.** DSP Agent C (formantes/ruido).

---

### 2.7 WP6 — Procedural Transient

**Objetivo.** Generar el ataque: Click, Strike, Bow, Breath y Shatter, con
envío directo y a CR, sin samples ni granulación externa.

**Alcance.**
- 9 parámetros `pt_*` de §7.6.
- 5 caracteres; envelope de ataque; ruido/filtro; random determinista.
- `TransientFrame` con `direct_l`, `direct_r`, `resonator_send`, `active`.
- Solo existe en note-on; la cola alimenta CR y el mix directo.

**Dependencias.** WP2, WP0.

**Archivos/módulos esperados.**
- `src/dsp/engines/procedural_transient.rs`
- `tests/dsp_units.rs` (sección PT)

**Interfaces públicas.** §6.5:

```rust
pub enum TransientCharacter { Click, Strike, Bow, Breath, Shatter }

pub struct TransientFrame {
    pub direct_l: f32,
    pub direct_r: f32,
    pub resonator_send: f32,
    pub active: bool,
}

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

**Contrato I/O.**
- Entrada: note-on, `PtParams`, velocity, random.
- Salida: frame por muestra/bloque sumable; `resonator_send` mono.
- RT: sin alloc; buffers preasignados; denormals; `active` baja a false al
  terminar.
- Prohibido: leer archivos, decodificar audio, granular material externo.

**Entregables.**
- 5 caracteres con perfiles temporales/espectrales distintos.
- Envío a CR y directo con niveles.
- Tests de carácter, decay, velocity, random y ausencia de dependencias de audio.
- Render `renders/m2/pt_characters.wav`.

**Criterios de aceptación.**
1. Cada carácter tiene un perfil distinto (duración, centro espectral, envelope).
2. `pt_decay_ms` 1..2000 funciona y se acota.
3. `pt_velocity` escala amplitud y brillo.
4. `pt_random` varía fase/tono/decay de forma determinista por note-on.
5. Shatter usa granos internos sintetizados; no hay samples ni lectura externa.
6. CPU <0.1 % por voz en sostenido; burst acotado.
7. No hay click fuera del envelope del transient.

**Tests.**
- `dsp_units::pt_character_profiles`.
- `dsp_units::pt_decay_range`.
- `dsp_units::pt_velocity_scaling`.
- `dsp_units::pt_random_deterministic`.
- `dsp_units::pt_send_routing`.
- `dsp_units::pt_no_external_audio` (grep de dependencias y assets).
- `dsp_units::pt_active_lifecycle`.

**Requisitos de integración.**
- `Voice::note_on` dispara PT además de DF/CR/CA.
- `Voice` suma `direct_l/r` y envía `resonator_send` a CR.
- `pt_character`, `pt_level`, `pt_*_send` se aplican antes del render.

**Riesgos.**
- Shatter que suene a granular externo: mantenerlo como suma de impulsos/ruido
  internos y documentarlo.
- Transiente demasiado fuerte: limiter de cadena y niveles por defecto.
- Bow/breath que se confundan con CA: diferenciar por envelope y filtro.

**Complejidad para agentes.** Baja. Depende de WP2 y WP0. Se paraleliza con WP3,
WP4, WP5, WP9 y el prototipo de WP8.

**Agente sugerido.** DSP Agent A.

---

### 2.8 WP7 — Temporal Modulation

**Objetivo.** Implementar el corazón autónomo: LFO1, LFO2 de deriva, step
sequencer de 16 pasos y chaos determinista, con sync al transporte y frames por
voz/globales.

**Alcance.**
- 18 parámetros `tm_*`/`tm2_*` de §7.7.
- LFO shapes Sine/Triangle/Saw Up/Saw Down/Square/Random.
- Sync por `tm_division` (§A.1), free-run con tempo válido o 120 BPM, y rate Hz
  cuando `tm_sync=false`.
- Step sequencer 1..16 con smoothing; chaos low-frequency.
- `ModClock`, `ModFrame`, `frame_for_voice`, `global_frame`; `CONTROL_BLOCK=16`.
- `tm_per_voice` solo afecta pitch/cutoff/pan de motores de voz; el frame global
  no se desplaza por voz.

**Dependencias.** WP1 (transporte/params), WP2 (integración).

**Archivos/módulos esperados.**
- `src/dsp/temporal/modulation.rs`
- `tests/modulation.rs`

**Interfaces públicas.** §6.6:

```rust
pub const MAX_STEPS: usize = 16;
pub const CONTROL_BLOCK: usize = 16;

pub struct TemporalModulation { /* LFO1, LFO2, seq, chaos */ }
impl TemporalModulation {
    pub fn new(seed: u32) -> Self;
    pub fn prepare(&mut self, sample_rate: f32);
    pub fn reset(&mut self);
    pub fn note_on(&mut self, ctx: &NoteContext, params: &TmParams);
    pub fn set_params(&mut self, params: &TmParams);
    pub fn update(&mut self, transport: &TransportSnapshot,
                  params: &TmParams, frames: usize) -> ModClock;
    pub fn frame_for_voice(&self, voice_seed: u32, params: &TmParams) -> ModFrame;
    pub fn global_frame(&self, params: &TmParams) -> ModFrame;
}
```

**Contrato I/O.**
- Entrada: `TransportSnapshot`, `TmParams`, frames del bloque, seed de voz.
- Salida: `ModClock` global por bloque de control y `ModFrame` por voz.
- RT: sin audio, sin alloc; actualización cada 16 frames; interpolación lineal.
- Sync: `beats_per_cycle * 60 / tempo`; si tempo inválido, 120.
- Determinismo: chaos y random S&H con RNG; sin tiempo del sistema.

**Entregables.**
- LFOs y secuenciador con sync/fallback.
- Frames por voz y global coherentes.
- Tests de divisiones, free-run, fase, per-voice, chaos y depths.
- Datos para el step editor de UI (16 valores deterministas).

**Criterios de aceptación.**
1. Cada división de §A.1 produce el ciclo correcto en beats.
2. Sin transporte, el motor hace free-run con 120 BPM sin saltos.
3. `tm_per_voice=true` desplaza fase por voz; `false` comparte fase.
4. `tm_pitch_depth` escala a ±2 st; `tm_cutoff_depth` a ±4 octavas;
   `tm_collapse_depth` se suma una vez al bus.
5. `tm_chaos` es low-frequency y determinista.
6. El step sequencer produce 1..16 valores estables y suavizados.
7. CPU <0.05 % por voz; no se evalúa por sample.
8. Stop/start del transporte no produce saltos >0.02.

**Tests.**
- `modulation::sync_divisions`.
- `modulation::free_run_fallback_120`.
- `modulation::phase_continuity_on_start_stop`.
- `modulation::per_voice_phase_offset`.
- `modulation::global_frame_ignores_per_voice`.
- `modulation::chaos_deterministic`.
- `modulation::step_sequence_smooth`.
- `modulation::depth_mapping`.
- `modulation::control_block_interpolation`.

**Requisitos de integración.**
- `VoiceManager::render_add` parte el render en chunks de 16 y llama
  `frame_for_voice` una vez por chunk.
- `Engine` llama `global_frame` para `TemporalCollapse`.
- `mod_matrix` consume `ModFrame` para pitch/cutoff/resonance/pan/collapse.

**Riesgos.**
- Transporte ausente o inválido: el fallback debe estar testeado, no asumido.
- Saltos al cambiar división/shape: crossfade o reset controlado.
- `tm_per_voice` mal aplicado al colapso: test explícito de que el frame global
  no se desplaza.

**Complejidad para agentes.** Media. Depende de WP1 (transporte/params) y WP2
(integración). Se paraleliza con WP3–WP6 y WP9; WP8 espera su frame global.

**Agente sugerido.** DSP Agent B.

---

### 2.9 WP8 — Temporal Collapse

**Objetivo.** Implementar la firma del instrumento: difusión, delay time-warp,
freeze, blur, pulso, pitch drift/quantize y routing sobre el bus estéreo, con
estabilidad extrema.

**Alcance.**
- 15 parámetros `tc_*` de §7.8.
- 4 allpass por canal; 2 delay lines por canal; feedback; damping; DC.
- Freeze: mutea entrada, sube feedback, `tc_freeze_amount` mezcla.
- Pulse sync a `tc_pulse_division`; pitch drift y quantize.
- Routing 0 serial / 1 send / 2 parallel con ganancias correctas.
- Feedback máximo 0.95; reset ante NaN; `tail_active`.

**Dependencias.** WP2, WP7 (para pulso sync y frame global).

**Archivos/módulos esperados.**
- `src/dsp/temporal/collapse.rs`
- `tests/collapse.rs`

**Interfaces públicas.** §6.7:

```rust
pub struct TemporalCollapse { /* delay/diffusion/feedback */ }
impl TemporalCollapse {
    pub fn new() -> Self;
    pub fn prepare(&mut self, sample_rate: f32, max_block: usize);
    pub fn reset(&mut self);
    pub fn set_params(&mut self, params: &TcParams);
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32],
                   frames: usize, transport: &TransportSnapshot,
                   mods: &ModFrame);
    pub fn tail_active(&self) -> bool;
}
```

**Contrato I/O.**
- Entrada: bus estéreo ya decimado, transporte, `global_frame`, `TcParams`.
- Salida: bus estéreo in-place; wet/dry según routing.
- RT: buffers de hasta 500 ms a 4× preasignados; sin alloc; denormals; NaN
  reset y salida 0 por bloque.
- No es sampler: no hay slicing, playback de material ni lectura externa.

**Entregables.**
- Difusión + delay + freeze + blur + pulso + routing.
- Tests de estabilidad, freeze, pulso, routing, cuantización y NaN.
- Render `renders/m3/collapse_freeze.wav` y `temporal_pulse.wav`.

**Criterios de aceptación.**
1. Freeze total/parcial no produce runaway ni silencio permanente.
2. Feedback 0.95 + 16 voces + 10 minutos no produce NaN/Inf/denormals.
3. Pulse sincroniza a la división elegida; sin transporte usa 120 BPM.
4. Routing serial/send/parallel tiene las ganancias descritas en §7.8.
5. `tc_pitch_quantize` cuantiza la deriva a semitono/quinta/octava.
6. `tc_mix` no produce clipping; `tail_active` refleja la cola.
7. CPU ≤1.5 % total a 48 kHz; no escala con voces.
8. `!is_finite` resetea buffers y devuelve 0 sin tumbar el resto.

**Tests.**
- `collapse::feedback_max_stable`.
- `collapse::freeze_behavior`.
- `collapse::pulse_sync`.
- `collapse::routing_gains`.
- `collapse::pitch_quantize`.
- `collapse::nan_reset`.
- `collapse::tail_active`.
- `collapse::diffusion_energy`.
- `collapse::no_external_audio` (grep/assets).

**Requisitos de integración.**
- `Engine` llama `collapse.process` después del decimador y antes de `Chain`.
- `Engine` pasa `global_frame`, no un frame por voz.
- `macro_collapse`, `aftertouch_collapse` y `modwheel_collapse` se suman a
  `tc_amount` en `effective()`.
- `SharedState.freeze_active` refleja el estado para la UI.

**Riesgos.**
- Identidad: puede sonar a reverb rara. Prototipo acotado A/B y presets
  extremos; decidir en M3.
- Inestabilidad con feedback máximo: límites duros y soak.
- Freeze "trabado": toggle, amount, panic y reset de preset.

**Complejidad para agentes.** Alta. Depende de WP2 y WP7 para el pulso sync; el
delay y la difusión pueden prototiparse en paralelo con WP3, WP4, WP5 y WP6.

**Agente sugerido.** DSP Agent B/C con revisión de estabilidad y escucha.

---

### 2.10 WP9 — Chain y limiter

**Objetivo.** Cerrar el sonido con drive, tone, EQ de 3 bandas, chorus, reverb
FDN, width, limiter zero-lookahead y master gain.

**Alcance.**
- 17 parámetros `chain_*`, `chorus_*`, `reverb_*` de §7.9.
- Drive `tanh`/ADAA con compensación; tone tilt; EQ low/mid/high.
- Chorus de 2 delays modulados; reverb FDN de 8 líneas Plate/Hall/Gated con
  predelay, damping y width.
- Width M/S; limiter soft-knee cero lookahead; master gain suavizado.
- `tail_active` para reverb/chorus.

**Dependencias.** WP2; puede prototiparse con un bus sintético antes de WP3–WP8.

**Archivos/módulos esperados.**
- `src/dsp/chain.rs`
- `tests/chain.rs`

**Interfaces públicas.** §6.8:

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

**Contrato I/O.**
- Entrada: bus estéreo post-colapso, `ChainParams`.
- Salida: bus estéreo in-place, limitado y con master gain.
- RT: FDN/delays preasignados; sin alloc; denormals; latencia 0.
- Limiter: ceiling `limiter_ceiling_db`; sin lookahead.

**Entregables.**
- Cadena completa audible y estable.
- Reverb Plate/Hall/Gated con cola.
- Limiter que garantiza ceiling y master suavizado.
- Tests de DC, clip, limiter, reverb, chorus y width.
- Render `renders/m3/chain_reverb.wav`.

**Criterios de aceptación.**
1. Acorde de 16 voces con limiter: peak ≤ −1 dBFS; 0 muestras fuera de [−1,1].
2. DC tras 10 s de release ≤ −80 dBFS.
3. Plate/Hall/Gated suenan distintos y `reverb_mix` responde.
4. Chorus y width producen estéreo sin cancelación total en mono.
5. Limiter no produce pumping audible en el caso de prueba.
6. `tail_active` mantiene el proceso vivo mientras hay reverb.
7. CPU 2–3 % total; la reverb es la etapa más cara.
8. No hay dependencia de `reverb.rs` de NOCTYRA; el algoritmo se adapta, no se
   importa el crate.

**Tests.**
- `chain::limiter_ceiling`.
- `chain::no_clip_16_voices`.
- `chain::dc_block`.
- `chain::reverb_modes`.
- `chain::chorus_stereo`.
- `chain::width_midside`.
- `chain::tail_active`.
- `chain::master_gain_smoothing`.

**Requisitos de integración.**
- `Engine` llama `chain.process` al final, después de collapse.
- `macro_tone` ajusta tone/EQ/high/damping/df_drive en `effective()`.
- UI Chain page consume solo `chain_*`, `chorus_*`, `reverb_*`.

**Riesgos.**
- Reverb CPU/calidad: prototipo y fallback a una FDN más simple si no entra.
- Limiter con pumping: test de señal sostenida y ajuste de release.
- Adaptar NOCTYRA sin copiar dependencias: mantener el algoritmo propio.

**Complejidad para agentes.** Media. Depende de WP2; puede prototiparse con un bus
sintético antes de WP3–WP8 y luego integrarse en paralelo con WP10.

**Agente sugerido.** DSP Agent C.

---

### 2.11 WP10 — Plugin VST3 y estado

**Objetivo.** Convertir el engine en un plugin VST3 cargable: wrapper nice-plug,
mapeo MIDI, estado, latencia, buses, editor hook y CLAP opcional.

**Alcance.**
- `lib.rs`: `KlyntoneFracture`, `Plugin`, `Vst3Plugin`,
  `nice_export_vst3!`.
- `AudioIOLayout`: 0 in / 1 out estéreo; `MIDI_INPUT=MidiCCs`;
  `MIDI_OUTPUT=None`; `SAMPLE_ACCURATE_AUTOMATION=false`.
- `process`: array fijo `[SynthEvent; 2048]`, split por `event.timing()`,
  llamada a `Engine::process_block`, CPU una vez por bloque, keepalive por cola.
- `activate`: `engine.prepare`, `set_latency_samples`.
- Estado: params con `#[id]` vía nice-plug; sin estado opaco custom.
- `preset_epoch` atómico para reset determinista al cargar preset.
- `bin/standalone.rs` para QA visual/audio.
- CLAP detrás de `#[cfg(feature="clap")]`, no incluido en packaging.
- `bundler.toml` con el nombre final.

**Dependencias.** WP1, WP2; WP11 para el editor; WP13 para el bundle.

**Archivos/módulos esperados.**
- `src/lib.rs`, `src/bin/standalone.rs`, `Cargo.toml`, `bundler.toml`
- `tests/plugin_state.rs`, `tests/event_mapping.rs`

**Interfaces públicas.** §8.8:

```rust
pub struct KlyntoneFracture {
    params: Arc<FractureParamsNicePlug>,
    shared: Arc<SharedState>,
    engine: Engine,
}

impl Plugin for KlyntoneFracture { /* ... */ }
impl Vst3Plugin for KlyntoneFracture { /* ... */ }
nice_plug::nice_export_vst3!(KlyntoneFracture);

#[cfg(feature = "clap")]
impl ClapPlugin for KlyntoneFracture { /* ... */ }
#[cfg(feature = "clap")]
nice_plug::nice_export_clap!(KlyntoneFracture);
```

**Contrato I/O.**
- Entrada host: MIDI (note on/off, CC, pitch bend, pressure, tuning, timbre),
  transporte, parámetros por bloque.
- Salida host: 1 bus estéreo; sin MIDI out; sin multi-out.
- Estado: 133 parámetros por ID; round-trip VST3; sin sidecar.
- Latencia: 0 a 1×; 50 a 2×/4×; se reporta en `activate` y si cambia.
- RT: sin alloc/lock/IO en `process`; eventos sobrantes se descartan y cuentan.

**Entregables.**
- Plugin VST3 que carga en el probe con nombre/vendor/versión/categoría
  correctos.
- 133 parámetros visibles; estado guardado/restaurado.
- Render offline no silencioso con un preset.
- Standalone para QA.
- CLAP compila detrás de feature, sin bloquear el release.

**Criterios de aceptación.**
1. Probe: `name=Klyntone Fracture`, `vendor=Klyntone`, `version=0.1.0`,
   `category=Instrument|Synth`, `0 in / 1 out`, MIDI in true, MIDI out false,
   GUI true, 133 parámetros, state save ok.
2. `latency=0` a 1× y `50` a 2×/4× una vez procesando.
3. Editor 1280×800.
4. `process` no aloca y respeta bloques >2048.
5. Estado round-trip conserva todos los IDs y valores.
6. `note_on/off`, CC64, pitch bend, pressure y MPE llegan al engine.
7. `reset`/all sound off no dejan voces colgadas.
8. CLAP compila con `--features clap` sin cambiar el render VST3.

**Tests.**
- `tests/plugin_state.rs`: state round-trip, 133 IDs, defaults.
- `tests/event_mapping.rs`: NoteOn/Off, CC64, pitch bend, pressure, MPE,
  all sound off.
- `tests/latency.rs`: 0/50 por oversample.
- `tests/block_split.rs`: bloques 1..2048 y >2048.
- `tests/standalone_smoke.rs` (ignorado si no hay display).
- `scripts/bundle-linux.sh` + probe como test de integración de WP13.

**Requisitos de integración.**
- WP2 provee `Engine`; WP1 provee `FractureParamsNicePlug`; WP11 provee el
  editor; WP13 provee bundle/probe.
- `lib.rs` es el único archivo que WP10 edita; los motores no lo tocan.
- El editor se conecta por `nice-plug-egui` y `Arc<SharedState>`; nunca bloquea
  audio.

**Riesgos.**
- Fricción con la API de nice-plug 0.4.2: usar NOCTYRA como referencia y probar
  temprano.
- Estado que no round-tripea por un ID mal tipado: test de contrato + probe.
- Editor que retiene el engine: separar `Arc` de params/shared; no mover el
  engine al hilo de UI.
- CLAP que distrae: feature opcional, no gate.

**Complejidad para agentes.** Media. Depende de WP1 y WP2; WP11 consume el hook
del editor y WP13 el bundle. Se paraleliza con WP3–WP9 y con WP12a.

**Agente sugerido.** Plugin Agent (nice-plug/VST3).

---

### 2.12 WP11 — UI

**Objetivo.** Construir el editor de 8 páginas con header, macros, browser,
visualizadores, teclado y accesibilidad, usando `klyntone-plugin-common` sin
duplicar el tema.

**Alcance.**
- `theme.rs` adaptador; `editor/mod.rs`; `header.rs`; `macros.rs`;
  `preset_browser.rs`; `visualizers.rs`; `pages/perform.rs`, `fracture.rs`,
  `resonance.rs`, `atmosphere.rs`, `transient.rs`, `temporal.rs`, `collapse.rs`,
  `chain.rs`.
- Canvas 1280×800; mínimo 1000×640; máximo 1920×1200; letterbox/scroll.
- 6 macros + ribbon "TEMPORAL SCRUB"; header con preset/BPM/CPU/voces.
- Visualizadores: DF scope, CR modes, CA spectrum, PT scope, collapse field,
  step editor.
- Footer: teclado 2 octavas, voice LEDs, aftertouch bars, meter.
- Shortcuts §10.6; accesibilidad §10.7; estados/errores §10.9.
- Cobertura de los 133 parámetros: directos o en drawer Advanced.

**Dependencias.** WP1; WP10 para el hook final; WP12 para el browser.

**Archivos/módulos esperados.**
- Todo `src/editor/**`, `src/theme.rs`, `tests/ui_snapshot.rs`,
  `tests/ui_parameter_coverage.rs`, `design/README.md`,
  `design/editor-real.png`.

**Interfaces públicas.**

```rust
pub struct FractureApp { /* params, shared, page, browser state */ }
impl FractureApp {
    pub fn new(params: Arc<FractureParamsNicePlug>,
               shared: Arc<SharedState>) -> Self;
    pub fn ui(&mut self, ui: &mut egui::Ui);
}
```

La implementación concreta sigue el trait de editor de `nice-plug-egui` que usa
NOCTYRA; el contrato es que la UI recibe params/shared y no el `Engine`.

**Contrato I/O.**
- Entrada: `Arc<FractureParamsNicePlug>`, `Arc<SharedState>`, `ParamSetter`.
- Salida: cambios de parámetros normalizados, comandos de audición por ring,
  ningún buffer de audio.
- RT: hilo de UI; nunca locks del audio; lee atómicos; visualizadores a 30–60
  fps y se apagan si la ventana no está visible.
- Accesibilidad: `WidgetInfo` con rol, nombre, valor, unidad y estado.

**Entregables.**
- 8 páginas navegables y consistentes con el tema.
- Header/macros/footer completos.
- Browser de presets de solo lectura con búsqueda/filtro/teclado.
- Visualizadores y step editor.
- Snapshot 1280×800 en `design/editor-real.png`.
- Tests de cobertura de parámetros, contraste y snapshot.

**Criterios de aceptación.**
1. Canvas 1280×800 escala sin recortar footer; <1000×640 permite scroll.
2. Las 8 páginas existen y son navegables con `Ctrl+1..8`/`Ctrl+Tab`.
3. Los 133 parámetros son alcanzables por UI (directos o Advanced); test
   estático contra `param_map()`.
4. Macros 0..1 y ribbon funcionan; cada macro muestra tooltip con parámetros.
5. Browser: `Ctrl+P`, búsqueda, filtro, Enter aplica, Esc cierra.
6. Accesibilidad: roles correctos, foco visible, contraste ≥4.5:1, medidores
   anuncian dB.
7. No hay color como único indicador; estados on/off tienen texto.
8. `ui_snapshot` produce PNG sin panics; `ui_parameter_coverage` pasa.
9. La UI no llama al engine ni aloca buffers de audio.

**Tests.**
- `tests/ui_snapshot.rs` (ignorado por defecto; render headless con `png`).
- `tests/ui_parameter_coverage.rs`: unión de IDs de páginas = 133.
- `tests/ui_theme.rs`: contraste y tokens.
- `tests/ui_accessibility.rs`: `WidgetInfo` smoke por página.
- `tests/ui_layout.rs`: 1000×640, 1280×800, 1920×1200.

**Requisitos de integración.**
- WP10 monta `FractureApp` en el editor de nice-plug-egui.
- WP12 provee el banco y `apply_preset`; la UI no parsea JSON en audio.
- WP1 provee `param_map()` y valores por defecto.
- WP14 usa el snapshot para QA visual.

**Riesgos.**
- Densidad de 8 páginas: macros siempre visibles y Advanced colapsado; si el
  el alcance aprieta, se recortan visualizadores, no páginas.
- Conflictos en `editor/mod.rs`: un solo dueño; páginas en archivos separados.
- Accesibilidad dejada para el final: tests desde la primera página.
- egui 0.37 con cambios de API: encapsular en widgets comunes.

**Complejidad para agentes.** Alta. Depende de WP1; el shell arranca con el
contrato y las páginas esperan los motores (WP3–WP9) y el estado (WP10). Se
paraleliza por página y con WP12a/WP13a.

**Agente sugerido.** UI Agent (egui) con apoyo opcional de un page agent.

---

### 2.13 WP12 — Presets

**Objetivo.** Entregar los 10 presets originales, el validador y la QA de
loudness/render, con schema v1 y banco embebido de solo lectura.

**Alcance.**
- `presets/presets.json` con 10 presets de §11.3, categorías válidas y valores
  nativos.
- `presets/validate.py`: parsea `params.rs`, verifica 133 IDs, rangos, tipos,
  categorías, nombres únicos, sin audio, 10 presets.
- `src/presets.rs`: parser/`OnceLock`/`apply_preset` (extiende WP1), aplica por
  `ParamPtr::preview_normalized` + `_internal_set_normalized_value`.
- QA de loudness: peak/RMS por preset, ajuste de `master_gain`, limiter.
- `tests/preset_render.rs`: 10 presets, 4 s, peak ≤ −0.5 dBFS, sin NaN.
- Browser metadata para WP11.
- Sin presets de usuario en v1.

**Dependencias.** WP1 (schema/parser), WP3–WP9 (sonido), WP10 (estado),
WP11 (browser). El JSON y el validador se pueden escribir antes de que suenen.

**Archivos/módulos esperados.**
- `presets/presets.json`, `presets/validate.py`, `presets/README.md`
- `src/presets.rs`
- `tests/preset_render.rs`, `tests/preset_schema.rs`

**Interfaces públicas.** §8.9:

```rust
pub const PRESET_SCHEMA: &str = "klyntone.fracture.presets";
pub const PRESET_VERSION: u32 = 1;

pub struct Preset { /* name, category, description, tags, values */ }
pub struct PresetBank { /* schema, version, categories, presets */ }

pub fn presets() -> &'static [Preset];
pub fn categories() -> &'static [String];
pub fn parse_bank(raw: &str) -> Result<PresetBank, String>;
pub fn apply_preset(preset: &Preset, map: &[(String, ParamPtr)],
                    setter: &ParamSetter) -> usize;
```

**Contrato I/O.**
- Entrada: JSON embebido, mapa de `ParamPtr`, `ParamSetter`.
- Salida: valores nativos aplicados; conteo de aplicados; errores tolerantes.
- RT: solo UI/hilo de carga; nunca desde `Engine::process_block`.
- Validación: IDs desconocidos se ignoran con warning; faltantes usan default;
  bools/números aceptados.

**Entregables.**
- 10 presets originales: First Fracture, Obsidian Choir, Chronos Bloom,
  Glass Cathedral, Signal Requiem, Orbital Dust, Temporal Rip, Carbon Aria,
  Event Horizon, Last Light.
- Validador sin warnings.
- Render de 4 s por preset con métricas.
- Ajuste de loudness y niveles de macro.
- Documentación del schema y del banco read-only.

**Criterios de aceptación.**
1. Exactamente 10 presets, nombres únicos y categorías de §11.1.
2. Todos los IDs presentes son conocidos y están en rango; los faltantes usan
   default.
3. `validate.py` pasa sin warnings y falla si aparece un archivo de audio.
4. Cada preset renderiza 4 s sin NaN/Inf.
5. Peak con limiter ≤ −0.5 dBFS; sin muestras fuera de [−1,1].
6. Loudness consistente entre presets (sin saltos >3 dB RMS en el mismo gesto).
7. El banco no contiene samples ni material de terceros.
8. El browser de WP11 muestra nombre/categoría/descripción/tags.

**Tests.**
- `tests/preset_render.rs`: 10 presets, 4 s, peak/NaN/RMS.
- `tests/preset_schema.rs`: unknown ID, missing ID, bool/number, duplicate name.
- `presets/validate.py` en CI.
- `tests/preset_loudness.rs`: tabla de peak/RMS y tolerancia.
- `tests/preset_apply.rs`: `apply_preset` devuelve el conteo correcto.

**Requisitos de integración.**
- WP1 deja el parser; WP12 lo completa sin cambiar IDs.
- WP10 guarda el estado resultante; WP11 aplica desde el browser.
- WP14 usa `preset_render` en el release gate.

**Riesgos.**
- Loudness inconsistente: medir y normalizar por preset; no confiar en el oído.
- Presets que exponen debilidades de un motor: ajustar el motor en su WP, no
  esconderlo con reverb.
- Nombres/IP: mantener nombres originales y evitar referencias a películas,
  marcas o compositores.

**Complejidad para agentes.** Media. Depende de WP1 para schema/parser, de
WP3–WP9 para el sonido, de WP10 para el estado y de WP11 para el browser. El JSON
y el validador se escriben y prueban antes de que los motores estén afinados.

**Agente sugerido.** Sound Design/Preset Agent con QA.

---

### 2.14 WP13 — Packaging e instalación

**Objetivo.** Producir un bundle VST3 instalable, integrarlo en PKGBUILD,
install-user y AppImage, y hacer que el scanner lo detecte como instrumento.

**Alcance.**
- `plugins/klyntone-fracture/scripts/bundle-linux.sh` y `bundler.toml`.
- `PKGBUILD`: build/package del plugin y licencias.
- `scripts/install-user.sh`: tercera llamada `install_vst3_bundle`.
- `packaging/build-appimage.sh`: bloque de Fracture y `install-vst3.sh`.
- `crates/klyntone-plugin/src/scanner.rs`: agregar `"fracture"` a
  `INSTRUMENT_HINTS` + test.
- `README.md` del plugin, `THIRD_PARTY_LICENSES.md`, `design/README.md`.
- Probe runbook y salida esperada.
- CLAP no se incluye en packaging v1.

**Dependencias.** WP10 (bundle), WP12 (presets), WP0 (script base).

**Archivos/módulos esperados.**
- `plugins/klyntone-fracture/scripts/bundle-linux.sh`, `bundler.toml`,
  `README.md`, `THIRD_PARTY_LICENSES.md`
- `PKGBUILD`, `scripts/install-user.sh`, `packaging/build-appimage.sh`
- `crates/klyntone-plugin/src/scanner.rs`

**Interfaces públicas.**
- Bundle: `Klyntone Fracture.vst3/Contents/x86_64-linux/Klyntone
  Fracture.so`.
- Símbolos: `GetPluginFactory`, `ModuleEntry`, `ModuleExit`.
- Scanner: `is_instrument = true` para el nombre del bundle.
- Instalación: `~/.vst3` y `/usr/lib/vst3`.

**Contrato I/O.**
- Entrada: binario release, nombre final, licencias.
- Salida: bundle, paquete, AppDir/AppImage, archivos instalados.
- Sin dependencias de audio externas; solo Rust y egui.
- Sin sidecar de estado: el estado viaja en VST3.

**Entregables.**
- Bundle reproducible con verificación `nm -D`.
- `PKGBUILD` que compila e instala Fracture.
- `install-user.sh` que copia el bundle a `~/.vst3`.
- AppImage/AppDir con el bundle o fallback documentado.
- Scanner con hint y test.
- Probe con la salida esperada de §12.5.

**Criterios de aceptación.**
1. `./scripts/bundle-linux.sh` produce el bundle y verifica los 3 símbolos.
2. Probe reporta nombre/vendor/versión/categoría/buses/MIDI/GUI/latencia/133
   parámetros/estado ok/render no silencioso.
3. Scanner reporta `is_instrument=true`.
4. `~/.vst3` contiene el bundle y Klyntone lo descubre.
5. `PKGBUILD` compila en un entorno limpio y empaqueta el `.so` correcto.
6. AppImage incluye el bundle y `install-vst3.sh` lo copia; si el entorno no
   tiene `appimagetool`, el AppDir queda documentado.
7. No se agregan dependencias de sistema (`sfizz`, `ffmpeg`, `alsa`, etc.).
8. No se modifica `plugins/klyntone-noctyra/**`.

**Tests.**
- `scripts/bundle-linux.sh` + `nm -D`.
- `cargo run -p klyntone-plugin --bin klyntone-vst3-probe -- <bundle>`.
- `cargo test -p klyntone-plugin scanner` (hint).
- `scripts/install-user.sh` con `HOME` temporal.
- `PKGBUILD` build en CI o script de validación.
- `packaging/build-appimage.sh` dry-run.

**Requisitos de integración.**
- WP10 provee el `.so`; WP12 el banco; WP0 el script base.
- Los archivos raíz (`PKGBUILD`, install, appimage, scanner, README) tienen
  dueño único WP13 para evitar conflictos.
- El probe se ejecuta desde el workspace raíz, no desde el plugin.

**Riesgos.**
- AppImage no disponible en el entorno: VST3 bundle y PKGBUILD son el gate; el
  AppImage puede slip sin bloquear M5.
- Cambio en `scanner.rs` afecta el workspace raíz: PR aislado y test.
- Nombres con espacios en scripts: citar siempre; test con `HOME` temporal.
- Bundle que no pasa el probe por el editor: coordinar con WP10/WP11.

**Complejidad para agentes.** Media. Depende de WP10 (bundle), WP12 (presets) y
WP0 (script base). Los scripts pueden prepararse en dry-run desde el inicio y
cerrarse en paralelo con WP14.

**Agente sugerido.** Release/Infra Agent.

---

### 2.15 WP14 — QA, performance y renders

**Objetivo.** Demostrar con tests y renders que Fracture cumple los
objetivos medibles, y dejar un release candidate reproducible.

**Alcance.**
- `tests/realtime_safety.rs`: cero allocs/locks en `process`.
- `tests/sample_rate_matrix.rs`: 44.1/48/96/192 kHz × bloques 1/32/64/512/2048.
- `tests/preset_render.rs`: 10 presets, 4 s.
- `tests/cpu_profile.rs`: 1/8/16 voces, 1×/2×/4×, 4/8/16 modos.
- `tests/alias.rs`, `tests/clicks.rs`, `tests/soak.rs`.
- `tests/memory.rs` o medición en `realtime_safety`.
- `renders/` con stems y presets; README y CSV de métricas.
- CI fast job; nightly/release job para soak y benchmarks.
- Documentar desviaciones aprobadas (p. ej. 12 voces si el CPU no entra).

**Dependencias.** WP3–WP13 (para el release candidate); los tests se pueden
escribir antes.

**Archivos/módulos esperados.**
- `tests/realtime_safety.rs`, `sample_rate_matrix.rs`, `cpu_profile.rs`,
  `alias.rs`, `clicks.rs`, `soak.rs`, `memory.rs`
- `renders/README.md`, `renders/m5/*.wav`, `renders/metrics.csv`
- `.github/workflows/ci.yml` (job de QA)

**Interfaces públicas.** No agrega API de producción; usa `Engine`,
`FractureParams`, presets y el probe.

**Contrato I/O.**
- Entrada: render offline, presets, eventos y sample rates.
- Salida: WAVs de QA, métricas, logs, resultados de test.
- RT: el allocator contador solo en `cfg(test)`; no entra al binario.
- Los WAVs de QA no son contenido del instrumento ni se empaquetan.

**Entregables.**
- Suite de tests de §13 con umbrales.
- Tabla de CPU/memoria/latencia/alias/DC/clip.
- Soak de 10 minutos con feedback máximo y 16 voces.
- 10 renders de presets + stems de motores + demos temporales.
- Release candidate: bundle, probe, presets, UI snapshot.
- Informe de desviaciones si algún objetivo no se cumple.

**Criterios de aceptación.**
1. 1 voz/2× ≤3 % (fallo 5 %); 16 voces/2×/8 modos ≤55 % (fallo 70 %);
   16 voces/2×/16 modos/4 air ≤75 % (fallo 90 %); 8 voces/4×/8 modos ≤55 %
   (fallo 70 %); idle ≤2 % (fallo 4 %).
2. Latencia 0/50 samples; ≤1.1 ms a 48 kHz.
3. Memoria ≤24 MiB a 2× y ≤40 MiB a 4×; 0 allocs/bloque.
4. Alias: saw ≤−60/−75 dB; fractured ≤−55/−70 dB; transient ≤−60/−75 dB.
5. Clicks: `max_abs_diff` ≤0.05 en cambios; stealing sin picos >0.1.
6. DC ≤−80 dBFS; peak ≤−1 dBFS; 0 muestras fuera de [−1,1].
7. 10 min sin NaN/Inf/denormals/crecimiento de memoria.
8. 4 sample rates × 5 blocks sin crash; pitch y envelopes dentro del 2 %.
9. 10 presets renderizan 4 s; `validate.py` sin warnings.
10. Probe y bundle pasan; CI verde.

**Tests.**
- `realtime_safety::zero_allocations`.
- `realtime_safety::no_locks`.
- `sample_rate_matrix::rates_and_blocks`.
- `cpu_profile::cpu_16_voices`.
- `alias::saw_and_fractured`.
- `clicks::preset_macro_cutoff_freeze`.
- `clicks::voice_stealing_32_ons`.
- `soak::ten_minutes_max_feedback`.
- `memory::instance_budget`.
- `preset_render::all_10`.
- `plugin_probe` (script).

**Requisitos de integración.**
- Todos los WPs deben dejar sus tests y su render base.
- WP13 provee bundle; WP10 provee probe; WP12 provee presets.
- Las desviaciones se documentan en `renders/README.md` y se aprueban en M5.

**Riesgos.**
- Benchmarks sensibles a la máquina/CI: correr local en la referencia y usar CI
  solo para regresión funcional.
- Soak de 10 min lento: job nightly, no en cada PR.
- Tests de alias frágiles: usar tolerancias y método documentado.
- WAVs grandes: no commitear todos; usar `renders/` ignorado o artefactos CI.

**Complejidad para agentes.** Alta. Depende de WP3–WP13 para el release
candidate; los tests, umbrales y harness se pueden escribir antes. Es el WP más
sensible a bugs y a varianza de medición; no se paraleliza con el cierre de los
motores que todavía cambian.

**Agente sugerido.** QA/Perf Agent con revisión de DSP.

---

## 3. Dependencias, paralelización e interfaces congeladas

### 3.1 Matriz de dependencias

| WP | Depende de | Puede empezar cuando | Paraleliza con |
| --- | --- | --- | --- |
| WP0 | — | Ya | — |
| WP1 | WP0 | WP0 mergeado | WP10a, WP11a, WP13a (pre-work) |
| WP2 | WP0, WP1 | WP1 congelado | WP3–WP9 después de WP2a |
| WP3 | WP2 | WP2a (Voice/Engine API) | WP4, WP5, WP6, WP9 |
| WP4 | WP2 | WP2a | WP3, WP5, WP6, WP9 |
| WP5 | WP2 | WP2a | WP3, WP4, WP6, WP9 |
| WP6 | WP2 | WP2a | WP3, WP4, WP5, WP9 |
| WP7 | WP1, WP2 | WP2a + contrato de transporte | WP8 prototipo, WP9 |
| WP8 | WP2, WP7 | WP7 `global_frame` estable | WP3–WP6, WP9 |
| WP9 | WP2 | WP2a (bus estéreo) | WP3–WP8 |
| WP10 | WP1, WP2 | WP2a; final con WP11 | WP11, WP12 |
| WP11 | WP1 | WP1 `param_map()` congelado | WP10, WP12 |
| WP12 | WP1, WP3–WP9 | JSON/validador desde WP1; banco cuando suenan | WP10, WP11 |
| WP13 | WP10, WP12 | Bundle disponible | WP14 temprano |
| WP14 | WP3–WP13 | Tests se escriben antes; gate al final | WP13 |

### 3.2 Qué va en paralelo y qué es secuencial

**Secuencial obligatorio:**

1. WP0 → WP1: no se puede escribir el contrato sin el crate/workspace.
2. WP1 → WP2: el engine necesita el snapshot y los defaults.
3. WP2a → WP3–WP9: los motores necesitan `Voice`/`Engine`/`ModFrame` estables.
4. WP7 → WP8: el pulso y el frame global del colapso dependen de la modulación.
5. WP10 + WP12 → WP13: no se empaqueta un plugin sin wrapper ni presets.
6. WP13 → cierre de WP14: el release gate necesita bundle y probe.

**Paralelo permitido:**

- WP3, WP4, WP5, WP6 y WP9 después de WP2a. Son archivos distintos y comparten
  solo `Voice`/`Engine`.
- WP11a (shell de UI, tema, header, layout) desde WP1; las páginas se pueden
  repartir cuando el contrato está congelado.
- WP12a (JSON/schema/validador) desde WP1; el ajuste de sonido espera a los
  motores.
- WP13a (script base, README, bundler) desde WP0; el probe final espera WP10.
- WP14a (tests de sample rate, realtime safety) desde WP2; el soak espera el
  release candidate.

**No paralelizar:**

- Dos agentes editando `src/lib.rs`, `src/params.rs`, `src/dsp/voice.rs`,
  `src/dsp/engine.rs` o `editor/mod.rs` a la vez.
- Dos agentes cambiando el mismo `Cargo.lock` de un workspace.
- Cambios de interfaz y cambios de implementación en el mismo PR grande.

### 3.3 Interfaces que deben congelarse antes de la ola 2

| Interfaz | Archivo | Dueño | Gate | Regla |
| --- | --- | --- | --- | --- |
| Constantes `MAX_*`, `CONTROL_BLOCK` | `src/dsp/mod.rs` | WP2 | M1 | No cambian sin bump de arquitectura |
| `NoteContext`, `TransportSnapshot`, `ModClock`, `ModFrame`, `StereoFrame`, `PrepareContext` | `src/dsp/types.rs` o `mod.rs` | WP2 | M1 | Solo aditivo |
| `FractureParams` + 9 sub-structs + `effective()` | `src/params.rs` | WP1 | M1 | IDs y rangos inmutables |
| `SynthEvent` | `src/dsp/mod.rs` o `lib.rs` | WP2 | M1 | Array fijo de 2048 |
| Traits `VoiceEngine`/`StereoStage` | `src/dsp/mod.rs` | WP2 | M1 | Sin `dyn` en audio |
| `Voice`/`VoiceManager` API | `voice.rs`, `voice_manager.rs` | WP2 | M2a | Los motores no editan estos archivos |
| `Engine::process_block` | `engine.rs` | WP2 | M2a | Firma y orden de etapas |
| `SharedState`/`UiCommand`/`CommandRing` | `shared.rs` | WP2 | M1 | Atómicos y ring fijos |
| Schema de presets y `apply_preset` | `presets.rs` | WP1→WP12 | M1 | v1 inmutable |
| `param_map()` y cobertura UI | `params.rs`/`editor` | WP1/WP11 | M2 | Lista estática de 133 |
| Nombre de bundle, class ID, latencia | `lib.rs`/`bundler.toml` | WP10/WP13 | M3 | No cambia después de M3 |
| Umbrales de §13 | `tests/` | WP14 | M4 | Aprobados o desviación documentada |

Si un WP necesita cambiar una interfaz congelada, el dueño del archivo hace el
cambio en un PR separado, con test y nota en el PR. No se permite "arreglarlo
mientras implemento mi motor".

### 3.4 Orden de integración

1. WP0 + WP1 + WP2a.
2. WP2b + primeros motores (WP3, WP6).
3. WP4 y WP5.
4. WP7 + WP8.
5. WP9.
6. WP10 + WP11.
7. WP12.
8. WP13 + WP14.

La integración se hace contra `tf/integration`, no contra `main`, hasta M5.

---

## 4. Milestones y criterios de salida

### 4.1 Tabla de milestones

| Milestone | Alcance | Criterio de salida | Demo/render | Paralelización |
| --- | --- | --- | --- | --- |
| **M0 — Repo listo** | WP0 | Dos workspaces compilan; CI verde; `klyntone-synth-core` sin deps/unsafe; NOCTYRA intacto | Logs de CI; `cargo build --release`; `nm` del stub si aplica | Base: nada corre antes |
| **M1 — Contrato y skeleton** | WP1 + WP2a | 133 IDs únicos; `effective()` testeado; engine renderiza silencio/prueba; voice allocation tests; probe reporta 133 params y estado | `parameter_contract` log; probe temprano; `voice_allocation` | WP1 y WP2a en paralelo; stubs WP10a/WP11a admitidos |
| **M2 — Núcleo sonoro** | WP2b + WP3 + WP4 + WP5 + WP6 | Cuatro motores audibles; stems sin NaN; mezcla de acorde; CPU preliminar dentro de 70 % | `renders/m2/df_saw_1k.wav`, `cr_glass_chord.wav`, `ca_choir.wav`, `pt_characters.wav`, `m2_mix.wav` | WP3–WP6 en paralelo tras WP2a |
| **M3 — Identidad temporal** | WP7 + WP8 + WP9 | Modulación sync, colapso estable, cadena/limiter; freeze/pulse demo; soak corto 1 min | `renders/m3/temporal_pulse.wav`, `collapse_freeze.wav`, `chain_reverb.wav` | WP7 y prototipo de WP8 en paralelo; WP9 por página |
| **M4 — Producto** | WP10 + WP11 + WP12 | Plugin carga, estado, UI 8 páginas, 10 presets; probe completo; snapshot UI | `renders/m4/preset_01..10.wav`, `ui_snapshot_1280x800.png`, probe.txt | Integración de tres frentes; WP12a desde WP1 |
| **M5 — Release candidate** | WP13 + WP14 | Packaging, 10 min soak, matriz de sample rates, métricas §13, bundle instalable | `renders/m5/release_suite/`, `cpu_profile.csv`, `soak_10min.log`, bundle hash | WP13 y WP14 en paralelo al cierre |

Los hitos M0–M5 pertenecen a la Fase A y están cerrados. La Fase B no los
reabre: usa hitos propios `V-M0`–`V-M6` y gates `V-G0`–`V-G6` en §12.15. Un
release de identidad solo puede declararse después de `V-G6`.

### 4.2 Detalle de M0 — Repo listo

- **Demo:** CI con jobs nuevos; `cargo test --release` en
  `klyntone-synth-core` y `klyntone-fracture`; `cargo build --release --locked`.
- **Evidencia:** logs de CI, `nm -D` del `.so` si ya existe (puede ser un stub
  sin factory), `git diff --stat` sin cambios en NOCTYRA.
- **No exigido todavía:** 133 parámetros, VST3 export, audio.

### 4.3 Detalle de M1 — Contrato y skeleton

- **Demo:** `parameter_contract` imprime 133 IDs y conteos por grupo; el probe
  temprano enumera 133 parámetros y hace state round-trip; `voice_allocation`
  muestra 16 voces/stealing.
- **Evidencia:** salida del probe, logs de tests, `snapshot_is_copy`.
- **Riesgo de gate:** si el contrato cambia después de M1, se reabre el gate y
  se bloquea UI/presets hasta la nueva congelación.

### 4.4 Detalle de M2 — Núcleo sonoro

- **Demo:** cuatro stems aislados + un acorde que suma DF+CR+CA+PT.
- **Renders:** 48 kHz, 24-bit o float WAV, 4–8 s; medir peak/RMS/NaN.
- **Criterio de escucha:** DF debe sonar digital/cinematográfico; CR debe dar
  cuerpo modal; CA debe dar aire; PT debe dar ataque. Si CR suena a reverb, se
  corrige antes de M3.
- **CPU preliminar:** 1 voz y 8 voces; no es el gate final.

### 4.5 Detalle de M3 — Identidad temporal

- **Demo:** un acorde sostenido con LFO sync, pulso y freeze; A/B de colapso
  contra una reverb genérica.
- **Renders:** `temporal_pulse.wav` (8 s), `collapse_freeze.wav` (8 s),
  `chain_reverb.wav` (8 s).
- **Criterio de escucha:** el freeze debe sentirse como tiempo detenido, no como
  loop; el pulso debe ser musical; la cadena no debe tapar la identidad.
- **Soak corto:** 1 minuto con feedback alto y 16 voces, sin NaN.

### 4.6 Detalle de M4 — Producto

- **Demo:** bundle instalado en `~/.vst3`, probe completo, editor abierto,
  10 presets navegables.
- **Renders:** 10 WAVs de 4 s, uno por preset, con peak/RMS.
- **UI:** snapshot 1280×800; navegación por 8 páginas; accesibilidad smoke.
- **Estado:** guardar/restaurar en el probe y en un proyecto de prueba.

### 4.7 Detalle de M5 — Release candidate

- **Demo:** instalación desde bundle/PKGBUILD/AppDir; probe; soak de 10 min;
  matriz de sample rates; tabla de CPU/memoria/latencia.
- **Renders:** suite final con los 10 presets + stems + demos temporales.
- **Criterio de salida:** todos los gates de §7.3; desviaciones documentadas y
  aprobadas; CI verde; no hay samples/audio input.
- **No es v1.0:** es un release candidate; el feedback de host real puede abrir
  un M6 de hardening.

---

## 5. Complejidad, dependencias y paralelización

### 5.1 Complejidad por WP

La complejidad es una propiedad del trabajo para agentes: incertidumbre,
superficie de contrato, cantidad de verificación y riesgo de identidad sonora.
No representa duración ni esfuerzo.

| WP | Nombre | Complejidad | Puntos de atención | Paralelizable con |
| --- | --- | --- | --- | --- |
| WP0 | Scaffolding/core/CI | Media | Dos workspaces + primitivas; primer bloqueo del plan | — |
| WP1 | Contrato 133 params | Media | Precisión, no I+D; cuello de botella de WP2/WP10/WP11 | WP0 (preparación), WP12a |
| WP2 | Voice/engine skeleton | Alta | MPE y stealing delicados; WP2a congela interfaces | WP2a → WP3–WP6, WP9 |
| WP3 | Digital Fracture | Media | Osciladores conocidos; alias | WP4, WP5, WP6, WP9 |
| WP4 | Cinematic Resonance | Alta | Banco modal es I+D; CPU | WP3, WP5, WP6, WP9 |
| WP5 | Cosmic Atmosphere | Media | Formantes/ruido | WP3, WP4, WP6, WP9 |
| WP6 | Procedural Transient | Baja | Burst corto; superficie chica | WP3, WP4, WP5, WP9 |
| WP7 | Temporal Modulation | Media | Control-rate; frame global | WP3–WP6, WP9 |
| WP8 | Temporal Collapse | Alta | Identidad + estabilidad; riesgo de producto | Prototipo junto a WP7 |
| WP9 | Chain/limiter | Media | Reverb FDN | WP3–WP8 |
| WP10 | Plugin VST3/estado | Media | Patrón NOCTYRA; integración de estado | WP9, WP11a |
| WP11 | UI | Alta | 8 páginas + accesibilidad; se puede dividir por página | WP12a, WP13a |
| WP12 | Presets | Media | Depende del sonido final; schema/validador antes | WP11, WP13 |
| WP13 | Packaging/instalación | Media | Scripts existentes; bundle final | WP14 |
| WP14 | QA/perf/renders | Alta | Depende de bugs y de varianza de medición | WP13 |

Los quince WPs se agrupan en cuatro frentes que pueden avanzar con agentes
distintos:

| Frente | WPs | Regla de paralelización |
| --- | --- | --- |
| **Contrato e infraestructura** | WP0, WP1, WP10, WP13 | WP0–WP1 serializan; WP10a/WP13a pueden prepararse con stubs |
| **Motores DSP** | WP2–WP9 | Tras WP2a, WP3–WP6 y WP9 corren en paralelo; WP7–WP8 comparten frame |
| **Producto/UI** | WP11, WP12 | El shell de UI y el schema de presets arrancan desde WP1; las páginas por motor |
| **Calidad** | WP14 | Tests y umbrales se escriben antes; la certificación espera a los motores |

La Fase B reemplaza este mapa por el de §12.14: R0 y R1 serializan; R2 congela
`texture_core`; R3–R6 corren en paralelo; R7–R10 serializan la integración, la
UI y la validación perceptual. La complejidad de R0–R10 se detalla en §12.1.

### 5.2 Ruta de dependencias y frentes paralelos

La ruta de dependencias dura es:

```text
WP0 → WP1 → WP2a → ┬→ WP3 →
                    ├→ WP4 →
                    ├→ WP5 → WP7 → WP8
                    ├→ WP6 →
                    └→ WP9 → WP10 → WP11 → WP12 → WP13 → WP14

WP1 ─────────────────────────→ WP11 (shell y páginas desde el contrato)
WP1 ─────────────────────────→ WP12a (schema y validador)
WP0 ─────────────────────────→ WP13a (scripts en dry-run)
```

- **Lo que no se paraleliza:** el contrato de 133 IDs, la interfaz `Voice`/
  `Engine`, el frame global de WP7 y los gates de escucha. Agregar agentes no
  comprime esos puntos.
- **Lo que sí se paraleliza:** los motores WP3–WP6 y WP9; las páginas de UI por
  motor; el validador de presets; los scripts de packaging; los tests de WP14.
- **Regla de arranque:** un WP puede empezar cuando su dependencia está congelada
  por gate, no cuando "casi está".
- **Regla de integración:** un WP que toca un archivo compartido se serializa con
  el resto (§6.4–6.6).

### 5.3 Puntos de contención

Estos no son riesgos de duración: son puntos donde la complejidad sube y el
plan debe responder con alcance, no con más agentes.

| Punto de contención | Efecto si se materializa | Complejidad resultante | Respuesta |
| --- | --- | --- | --- |
| WP4 (modal) no entra en CPU | Se difiere la identidad modal completa | Alta | Prototipo 4 modos primero; decidir 8/16 con benchmark |
| WP8 (colapso) no convence | Se debilita la firma del producto | Alta | A/B acotado; presets extremos; decisión en M3 |
| WP11 (UI) crece | Se satura el frente de producto | Alta | Recortar visualizadores, no páginas; page owners |
| CPU no entra a 16 voces/2× | Baja el techo polifónico | Alta | `quality`, 8 modos, 12 voces; decisión en M3/M4 |
| Conflictos de merge | Se serializa la integración | Media | Worktrees, dueño de archivo, PRs pequeños |
| Review bottleneck | Se frena el merge de varios WPs | Media | Un reviewer por ola; checklist |
| Fricción con nice-plug | Se bloquea WP10 | Media | Prototipo WP10a temprano |
| AppImage/entorno | Se degrada el packaging | Baja-media | VST3/PKGBUILD son el gate; AppImage opcional |
| Soak/benchmarks flaky | La evidencia no es concluyente | Media | Local baseline; nightly; tolerancias |
| CLAP scope creep | Se agrega superficie no crítica | Baja | Feature opcional, no gate |

**Contingencia:** si dos puntos de complejidad Alta se materializan, se recorta
alcance (voces, modos, visualizadores o formatos), nunca el contrato de 133
parámetros ni los gates de identidad sonora.

---

## 6. Estrategia de ramas, worktrees y multiagente

### 6.1 Modelo de ramas

```text
main
 └── tf/integration                 (rama de integración, viva hasta M5)
      ├── tf/wp00-scaffolding
      ├── tf/wp01-params
      ├── tf/wp02-engine
      ├── tf/wp03-digital-fracture
      ├── tf/wp04-cinematic-resonance
      ├── tf/wp05-cosmic-atmosphere
      ├── tf/wp06-procedural-transient
      ├── tf/wp07-temporal-modulation
      ├── tf/wp08-temporal-collapse
      ├── tf/wp09-chain
      ├── tf/wp10-plugin
      ├── tf/wp11-ui
      ├── tf/wp12-presets
      ├── tf/wp13-packaging
      └── tf/wp14-qa
```

Reglas:

- `main` no recibe pushes directos durante la ejecución.
- `tf/integration` se actualiza desde `main` al inicio y en cada milestone.
- Cada WP vive en su rama y se integra con squash o merge `--no-ff`; el mensaje
  cita `WPn`.
- Una rama no acumula más de un WP ni mezcla cambios de interfaz con cambios de
  implementación; si crece, se parte.
- No se mezclan cambios de interfaz con cambios de implementación.
- No se hace `cargo fmt` sobre archivos ajenos; solo sobre los tocados.

### 6.2 Worktrees

Para cada WP activo:

```bash
git worktree add ../Klyntone-wt/wp03 -b tf/wp03-digital-fracture tf/integration
cd ../Klyntone-wt/wp03
export CARGO_TARGET_DIR="$PWD/target"
```

Recomendaciones:

- Máximo 4 worktrees activos (4 agentes). Más worktrees aumentan merges y
  consumo de disco/CPU.
- `CARGO_TARGET_DIR` separado por worktree para evitar contención del lock de
  `target`; si el disco es limitado, compartir target y serializar builds.
- No compartir el mismo worktree entre dos agentes.
- El agente que termina un WP elimina su worktree después del merge.
- `docs/temporal-fracture/` puede compartirse por ser documentación; no se edita
  desde varios WPs a la vez.

### 6.3 Propiedad de archivos

| Archivo/zona | Dueño | Otros |
| --- | --- | --- |
| `plugins/klyntone-synth-core/**` | WP0 | Solo lectura para WP3–WP9 |
| `plugins/klyntone-fracture/Cargo.toml` | WP0 | WP10 solo features/bin; coordinar |
| `src/params.rs`, `src/dsp/mod_matrix.rs` | WP1 | WP2 consume; nadie más edita |
| `src/lib.rs`, `src/bin/standalone.rs` | WP10 | WP2 no edita; WP11 no edita |
| `src/dsp/voice.rs`, `voice_manager.rs`, `engine.rs`, `shared.rs`, `dsp/mod.rs` | WP2 | Los motores no editan; piden cambio |
| `src/dsp/engines/digital_fracture.rs` | WP3 | WP2 solo stub inicial |
| `src/dsp/engines/cinematic_resonance.rs` | WP4 | WP2 solo stub inicial |
| `src/dsp/engines/cosmic_atmosphere.rs` | WP5 | WP2 solo stub inicial |
| `src/dsp/engines/procedural_transient.rs` | WP6 | WP2 solo stub inicial |
| `src/dsp/temporal/modulation.rs` | WP7 | WP8 consume |
| `src/dsp/temporal/collapse.rs` | WP8 | WP9 no edita |
| `src/dsp/chain.rs` | WP9 | WP10 no edita |
| `src/editor/**`, `src/theme.rs` | WP11 | WP10 solo monta el editor |
| `presets/**`, `src/presets.rs` | WP12 después de M1 | WP1 deja el esqueleto |
| `scripts/bundle-linux.sh`, `bundler.toml`, `PKGBUILD`, `scripts/install-user.sh`, `packaging/build-appimage.sh`, `crates/klyntone-plugin/src/scanner.rs`, `README.md` raíz | WP13 | Nadie más toca archivos raíz |
| `tests/realtime_safety.rs`, `sample_rate_matrix.rs`, `cpu_profile.rs`, `soak.rs`, `renders/**` | WP14 | Los WPs dejan sus tests unitarios |
| `plugins/klyntone-plugin-common/**` | Nadie | Solo lectura; si falta un widget, se pide a WP11/WP0 |
| `plugins/klyntone-noctyra/**` | Nadie | Prohibido editar |

### 6.4 Protocolo de merge

1. El agente abre PR contra `tf/integration` con:
   - WP y objetivo;
   - archivos tocados;
   - tests ejecutados;
   - riesgos/decisiones;
   - captura o render si es audio/UI.
2. Review obligatorio del dueño de la interfaz adyacente:
   - DSP → DSP reviewer;
   - UI → UI lead;
   - packaging → infra;
   - contrato → WP1 owner.
3. CI debe pasar antes del merge.
4. Si el PR toca una interfaz congelada, se marca `interface-change` y se
   actualiza la tabla de §3.3.
5. Después del merge, el agente actualiza su worktree con rebase y elimina la
   rama.

### 6.5 Prevención de conflictos

- **Archivos pequeños y dueño único.** Los motores no editan `voice.rs`; si
  necesitan un hook, el dueño de WP2 lo agrega.
- **`mod.rs` con un solo agente.** WP2 controla `dsp/mod.rs`; las altas de
  módulos se hacen en un PR coordinado.
- **Sin cambios de formato masivos.** `cargo fmt` solo en archivos tocados.
- **Sin renombres.** Los nombres de módulos y parámetros se congelan en M1.
- **PRs de menos de 400 líneas** salvo scaffolding inicial.
- **Rebase frecuente** sobre `tf/integration`; no merges de `main` a ramas de WP.
- **Bloqueo de archivos compartidos:** si dos WPs necesitan `src/lib.rs`, uno
  espera; no se edita en paralelo.
- **Documentación de interfaces:** cada WP deja un README corto en su módulo
  con la firma y el contrato I/O.

### 6.6 Límites de concurrencia

- 4 agentes simultáneos máximo.
- 2 agentes DSP como máximo si comparten `target` y reviewer.
- 1 agente UI (los page agents escriben archivos de página, no `mod.rs`).
- 1 agente infra/QA.
- El agente de integración (líder) no implementa un WP completo; revisa,
  mergea y desbloquea.

---

## 7. Definition of done

### 7.1 Checklist genérico por WP

Todo WP debe cumplir:

- [ ] `cargo build --release --locked` en su workspace.
- [ ] `cargo fmt --check` y `cargo clippy --all-targets -- -D warnings`.
- [ ] `cargo test --release` verde, incluidos los tests nuevos.
- [ ] No agrega allocations, locks, I/O ni `println!` en `process`.
- [ ] No cambia IDs, rangos ni defaults existentes.
- [ ] No toca `plugins/klyntone-noctyra/**` ni el `Cargo.toml` raíz.
- [ ] No agrega samples, audio input ni dependencias de audio externas.
- [ ] Deja un test o actualiza uno existente.
- [ ] Documenta la interfaz pública y el contrato I/O en el README del módulo.
- [ ] Incluye un render o evidencia si produce audio/UI.
- [ ] El PR cita el WP y los archivos compartidos que toca.
- [ ] La revisión del dueño de la interfaz adyacente está aprobada.

### 7.2 Checklist específico por WP

| WP | DoD específico |
| --- | --- |
| WP0 | Dos workspaces compilan; CI con jobs nuevos; `synth-core` sin deps/unsafe; bundle script base; NOCTYRA intacto |
| WP1 | 133 IDs únicos; conteos 21/15/14/13/9/18/15/17/11; `effective()` testeado; parser tolerante; `Copy` |
| WP2 | 16 voces/stealing/MPE/sustain; engine silencio y motor de prueba; bloques 1..2048; shared state sin locks; latency 0/50 |
| WP3 | 6 waveforms; pitch A4; alias 2×/4×; fold estable; sub; ruido; `last_sample`; render DF |
| WP4 | 5 materiales; 4/8/16 modos; decay T60; feedback 0.85 estable; spread; bow; render CR |
| WP5 | 1..4 air voices; 3 formantes; choir/octave/air/noise; evolución determinista; spread; render CA |
| WP6 | 5 caracteres; decay 1..2000 ms; velocity; random determinista; sends; sin audio externo; render PT |
| WP7 | Sync §A.1; fallback 120; per-voice/global; chaos; steps; depths; no zipper |
| WP8 | Freeze; feedback 0.95; pulse sync; routing; quantize; NaN reset; tail; soak corto; renders |
| WP9 | Drive/EQ/chorus/reverb/width; limiter ceiling; DC; no clip; tail; render chain |
| WP10 | Probe completo; 133 params; estado; latencia; buses; MIDI; CLAP opcional; standalone |
| WP11 | 8 páginas; cobertura 133; macros/ribbon; browser; shortcuts; accesibilidad; snapshot; contraste |
| WP12 | 10 presets; validate sin warnings; 4 s sin NaN; peak ≤ −0.5 dBFS; loudness; sin audio |
| WP13 | Bundle/símbolos; probe; scanner true; install ~/.vst3; PKGBUILD; AppDir; licencias |
| WP14 | CPU/memoria/latencia/alias/clicks/DC/clip; soak 10 min; 4 rates; 10 renders; informe |

### 7.3 Definition of done global (release candidate)

- [ ] 133 parámetros estables, con test de contrato y `param_map()` visible.
- [ ] 16 voces, MPE, sustain, mono/legato y stealing determinista.
- [ ] Cuatro motores + modulación + colapso + cadena integrados.
- [ ] Sin samples, sin audio input, sin slicing/granular externo.
- [ ] `process` sin allocations/locks/I/O; memoria ≤24 MiB a 2× y ≤40 MiB a 4×.
- [ ] CPU dentro de §13 o desviación aprobada y documentada.
- [ ] Latencia 0/50; limiter 0 lookahead.
- [ ] 10 presets renderizan 4 s; `validate.py` sin warnings.
- [ ] UI de 8 páginas, cobertura de 133 parámetros, accesibilidad y snapshot.
- [ ] Bundle VST3 instalable; probe con la salida esperada.
- [ ] Scanner clasifica `is_instrument=true`.
- [ ] PKGBUILD/install-user/AppDir funcionan o tienen fallback documentado.
- [ ] Soak de 10 minutos sin NaN/Inf/denormals/crecimiento.
- [ ] Matriz 44.1/48/96/192 kHz × bloques 1/32/64/512/2048.
- [ ] 10 renders de presets + stems + demos temporales en `renders/`.
- [ ] CI verde en raíz, `klyntone-synth-core` y `klyntone-fracture`.
- [ ] `plugins/klyntone-noctyra/**` sin cambios.
- [ ] Documentación de instalación, presets, parámetros y limitaciones.

El DoD de la Fase B es adicional y no sustituye este: ver §12.18. Un R no se
cierra por compilar ni por pasar tests unitarios; necesita su gate y su
evidencia perceptual cuando corresponda.

---

## 8. Orden recomendado y qué NO hacer antes del core

### 8.1 Orden recomendado de implementación

1. **WP0** — scaffolding, `klyntone-synth-core`, CI.
2. **WP1** — contrato de 133 parámetros y `effective()`.
3. **WP2a** — tipos, traits, `Voice`/`Engine` skeleton, `SharedState`.
4. **WP2b** — voice manager completo (MPE, stealing, sustain, mono/legato).
5. **WP3** — Digital Fracture: el primer sonido audible.
6. **WP6** — Procedural Transient: ataque barato y visible.
7. **WP4** — Cinematic Resonance: cuerpo modal.
8. **WP5** — Cosmic Atmosphere: aire/coro.
9. **WP9** — Chain/limiter: monitorización y mezcla.
10. **WP7** — Temporal Modulation: movimiento autónomo.
11. **WP8** — Temporal Collapse: identidad temporal.
12. **WP10** — Plugin VST3/estado: producto cargable.
13. **WP11** — UI: 8 páginas y accesibilidad.
14. **WP12** — Presets: banco, validador y loudness.
15. **WP13** — Packaging/instalación.
16. **WP14** — QA, perf, soak y renders.

Justificación del orden: DF+PT+CR dan sonido rápido; CA y chain permiten
escuchar; TM+TC dan identidad; recién entonces UI/presets, para no diseñar
páginas sobre parámetros que todavía cambian.

### 8.2 Qué NO hacer antes del core

- **No** construir las 8 páginas de UI antes de congelar el contrato de 133
  parámetros.
- **No** escribir los 10 presets antes de que los motores suenen y tengan
  niveles estables.
- **No** ajustar macros/curvas antes de `effective()` y sus tests.
- **No** agregar CLAP, VST2/LV2, user presets, multi-out o sidechain.
- **No** tocar NOCTYRA, el workspace raíz ni `klyntone-plugin-common`.
- **No** agregar samples, audio input, decodificadores o dependencias de audio.
- **No** optimizar CPU antes del baseline de 1/8/16 voces.
- **No** hacer visualizadores antes de que la página funcione sin ellos.
- **No** renombrar parámetros, módulos o el bundle después de M1/M3.
- **No** prometer 16 voces/2×/16 modos si el benchmark no lo sostiene; la
  decisión se toma con datos en M3/M4.
- **No** empaquetar un bundle sin probe y sin estado round-trip.
- **No** commitear WAVs dentro de `presets/` ni dentro del bundle.

### 8.3 Gates de decisión

| Gate | Decisión | Precondición | Dueño |
| --- | --- | --- | --- |
| G1 (M1) | Contrato de 133 IDs congelado | WP1 completo | WP1 + líder |
| G2 (M2) | Los 4 motores tienen identidad y no hay NaN | WP2b + WP3–WP6 | DSP reviewer |
| G3 (M3) | Freeze/colapso convence; 16 voces/2× es viable | WP7–WP9 | Líder + DSP |
| G4 (M4) | Plugin/UI/presets integrados; probe completo | WP10–WP12 | Líder + QA |
| G5 (M5) | Métricas §13, soak y packaging | WP13 + WP14 | Líder + release |

En Fase B, `G1`–`G5` no se reabren. Las decisiones de identidad se toman en
`V-G0`–`V-G6` (§12.15), y ningún preset nuevo se promueve antes de `V-G6`.

---

## 9. Matriz de trazabilidad spec → WP → tests

| Requisito de la arquitectura | Sección | WP | Test/evidencia |
| --- | --- | --- | --- |
| 100 % DSP, sin samples | §1.2 | WP0, WP10, WP12, WP14 | `preset_render` sin assets; `validate.py` sin audio; grep de deps |
| Sin audio input | §1.2, §8.8 | WP10 | Probe: 0 in / 1 out; `AudioIOLayout.main_input_channels=None` |
| MIDI/transporte | §2.5, §5.4, §8.3 | WP2, WP10 | `event_mapping`, `voice_allocation`, `modulation` |
| Plugin VST3 nuevo | §3.1 | WP0, WP10 | `Cargo.toml` workspace; probe |
| Reutilizar common | §2.3, §10.8 | WP11 | `theme.rs`; `ui_snapshot` |
| `klyntone-synth-core` acotado | §3.3 | WP0 | `primitives.rs`; sin deps/unsafe |
| 16 voces/MPE | §6.1 | WP2 | `voice_allocation` |
| Digital Fracture | §6.2 | WP3 | `dsp_units` + `df_alias` |
| Cinematic Resonance | §6.3 | WP4 | `dsp_units` + `modal_stability` |
| Cosmic Atmosphere | §6.4 | WP5 | `dsp_units` CA |
| Procedural Transient | §6.5 | WP6 | `dsp_units` PT |
| Temporal Modulation | §6.6 | WP7 | `modulation` |
| Temporal Collapse | §6.7 | WP8 | `collapse` |
| Cadena/limiter | §6.8, §5.1 | WP9 | `chain` |
| 133 parámetros | §7 | WP1 | `parameter_contract` |
| Snapshot/eventos/voz/manager/engine | §8 | WP1, WP2, WP10 | Tests de contrato + `engine_smoke` |
| RT safety | §9 | WP2, WP14 | `realtime_safety` |
| Preasignación/memoria | §9.2 | WP2, WP14 | `memory`, `realtime_safety` |
| RNG determinista | §9.4 | WP0, WP7, WP8 | Tests de determinismo |
| Smoothing/oversampling | §9.5–9.6 | WP2, WP3, WP9, WP14 | `sample_rate_matrix`, `alias` |
| Denormals/estabilidad | §9.7 | WP4, WP8, WP14 | `modal_stability`, `soak` |
| Sample-rate independence | §9.8 | WP14 | `sample_rate_matrix` |
| Voice stealing/clicks | §9.9 | WP2, WP14 | `voice_allocation`, `clicks` |
| Latencia | §9.10 | WP10 | `latency` + probe |
| UI 8 páginas/macros/accesibilidad | §10 | WP11 | `ui_snapshot`, `ui_parameter_coverage` |
| Presets 10/schema/validación | §11 | WP12 | `preset_render`, `validate.py` |
| Persistencia/estado | §11.4 | WP10 | `plugin_state` + probe |
| Automatización por bloque | §11.5 | WP1, WP10 | `effective`, `event_mapping` |
| Bundle/PKGBUILD/install/AppImage | §12 | WP13 | `bundle-linux.sh`, probe, PKGBUILD |
| Scanner instrument | §2.4, §12.5 | WP13 | `scanner` test + probe |
| CPU/latencia/memoria | §13.1–13.3 | WP14 | `cpu_profile`, `memory` |
| Alias | §13.4 | WP3, WP14 | `alias` |
| Clicks/DC/clip | §13.5–13.6 | WP9, WP14 | `clicks`, `chain`, `soak` |
| Estabilidad 10 min | §13.7 | WP8, WP14 | `soak` |
| Presets 4 s | §13.8 | WP12, WP14 | `preset_render` |
| Identidad v2: 5 capas A–E | Sonic identity §2 | R2–R6 | `identity_shatter`, `identity_tearing`, `identity_suction`, `identity_disintegration`, `identity_impact_void` |
| Identidad v2: 5 etapas e histéresis | Sonic identity §5 | R7 | `identity_stage` |
| Identidad v2: scheduler C0–C4 | Sonic identity §6 | R2, R7 | `identity_scheduler`, `ioi_distribution` |
| Identidad v2: 11 controles | Sonic identity §7 | R1, R7, R9 | `parameter_contract_v2`, `identity_controls`, `ui_identity_coverage` |
| Identidad v2: contrato 144 | Sonic identity §7.15 | R1 | `parameter_contract_v2`, probe 144 |
| Identidad v2: bypass `id_fracture=0` | Sonic identity §8.4 | R1, R8 | `identity_bypass_null` |
| Identidad v2: protocolo perceptual | Sonic identity §9 | R0, R10 | `identity_perceptual`, informe A/B |
| Identidad v2: promoción de presets | Sonic identity §9.5 | R9, R10 | `preset_promotion_gate` |
| Work packages/critical path | §14 | Este plan | §2, §3, §4, §12 |
| Riesgos/decisiones abiertas | §15 | Este plan | §10 |
| Enums/divisiones/materiales | Apéndices A | WP1, WP7, WP8, WP12 | `parameter_contract`, `modulation`, `collapse` |
| Comandos de validación | Apéndice B | WP13, WP14 | §11 de este plan |

---

## 10. Riesgos de ejecución y mitigaciones

### 10.1 Registro de riesgos

Los riesgos de ejecución de la Fase A usan el prefijo **`XR`** para no colisionar
con los IDs de la ola v2 (`R0`–`R10`). El registro de producto/técnico sigue en
`TEMPORAL_FRACTURE_RISKS.md`.

| # | Riesgo | P | Impacto | Señal temprana | Mitigación | Dueño |
| --- | --- | --- | --- | --- | --- | --- |
| XR1 | El banco modal de 16 modos no entra en CPU | M | Alto | 16 voces/2× >70 % en M2 | Prototipo 4/8/16; `quality`; `resonator_modes`; decidir 8 por defecto | WP4/WP14 |
| XR2 | El colapso suena a reverb rara | M | Alto | A/B de M3 no convence | Prototipo acotado de freeze/difusión/pitch drift; presets extremos; decisión en G3 | WP8 |
| XR3 | 16 voces/2× no son viables | M | Alto | Benchmark M3/M4 | Bajar a 12 voces u 8 modos; `voice_count`/`quality`; documentar | Líder |
| XR4 | Wavefold/fracture aliasa | M | Medio | `alias` > umbral | 2×/4×, ADAA, límite de fold | WP3 |
| XR5 | `klyntone-synth-core` diverge de NOCTYRA | B | Medio | Tests de primitivas distintos | Copia con tests; no tocar NOCTYRA; comparar métricas | WP0 |
| XR6 | Presets con loudness inconsistente | M | Medio | Saltos al cambiar preset en M4 | Peak/RMS/LUFS; normalizar `master_gain`; limiter | WP12 |
| XR7 | UI de 8 páginas demasiado densa | A | Medio | Snapshot/feedback de M4 | Macros fijos; Advanced colapsado; recortar visualizadores | WP11 |
| XR8 | Scanner clasifica como efecto | B | Bajo | Probe `is_instrument=false` | Agregar `"fracture"` a `INSTRUMENT_HINTS` + test | WP13 |
| XR9 | CLAP no se puede probar | M | Bajo | Probe CLAP falla | No incluir en packaging; feature opcional | WP10/WP13 |
| XR10 | Host no manda transporte | M | Medio | Sync no avanza en probe | Fallback 120 BPM; free-run; UI ámbar | WP7 |
| XR11 | Zipper por automatización por bloque | M | Medio | `clicks` >0.05 | Smoothing 12–30 ms; tests de macro/cutoff | WP2/WP14 |
| XR12 | Freeze deja el instrumento trabado | B | Medio | Usuario no puede salir | Toggle, amount, panic, reset de preset | WP8 |
| XR13 | Conflictos de merge entre agentes | A | Medio | PRs tocando los mismos archivos | Worktrees; dueño único; PRs pequeños | Líder |
| XR14 | CI lento o flaky | A | Bajo | Jobs >30 min | Cache; tests release solo en plugin; nightly soak | WP0/WP14 |
| XR15 | AppImage no disponible | M | Bajo | `appimagetool` ausente | VST3/PKGBUILD son gate; AppDir fallback | WP13 |
| XR16 | Tests de alias/perf frágiles | M | Medio | Resultados distintos por máquina | Local baseline; tolerancias; método documentado | WP14 |
| XR17 | Scope creep (user presets, CLAP, VST2) | M | Medio | PRs fuera de alcance | Rechazar en review; v1 congelado | Líder |
| XR18 | Dependencia de samples por accidente | B | Alto | `hound`/`sfizz` en Cargo | Regla de review; `cargo tree`; `validate.py` | WP0/WP12 |

### 10.2 Decisiones abiertas y gate de decisión

| Decisión | Opciones | Gate | Dueño | Criterio |
| --- | --- | --- | --- | --- |
| Freeze | Mutear entrada + feedback / congelar buffer / congelar coeficientes | G3 (M3) | WP8 | A/B de escucha y estabilidad |
| CR per-voice vs bus | Per-voice / banco compartido | G3 | WP4/WP14 | CPU vs identidad por nota |
| 16 vs 12 voces | 16 / 12 | G3 | Líder | Benchmark 16 voces/2× |
| Oversample default | 1× / 2× / 4× | G3 | Líder | CPU y alias |
| Macro depths | Tabla §7.11 / ajustes A/B | G4 | WP12 | Musicalidad de presets |
| User presets | No / sí | Post-M5 | Líder | Fuera de v1; no bloquea |
| Nombre del bundle | "Klyntone Fracture" / con "Synth" | G4 | WP13 | Scanner; preferir nombre limpio + hint |
| CLAP | v0.2 / feature de desarrollo | Post-M5 | WP10 | Probe CLAP real |
| Visualizadores | Fase / audio | G4 | WP11 | No mentir sobre el buffer del host |
| Reverb | Adaptar FDN de NOCTYRA / nuevo | G3 | WP9 | Calidad/CPU, sin dependencia |

### 10.3 Riesgos de complejidad y respuesta

- Si **XR1/XR3** se materializan, se reduce `voice_count`/`resonator_modes` antes
  de tocar la UI; el contrato de 133 IDs no cambia.
- Si **XR2** se materializa, se congela el alcance del colapso en una versión
  "freeze + difusión + pulso" y se posponen pitch quantize/blur avanzados a
  v0.2, sin romper IDs.
- Si **XR7** se materializa, se recortan visualizadores decorativos; las 8
  páginas y la cobertura de parámetros quedan.
- Si **XR13** se materializa, se serializan los WPs que comparten archivo y sube
  la complejidad del frente de integración; no se agregan agentes sobre el mismo
  archivo.
- Si **XR14/XR16** se materializan, los benchmarks pasan a nightly y el gate de
  release usa la máquina de referencia local.
- Si **XR15** se materializa, el AppImage se entrega como script documentado y
  el gate queda en bundle VST3 + PKGBUILD.

---

## 11. Apéndices operativos

### 11.1 Comandos de validación

```bash
# Primitivas compartidas
cd plugins/klyntone-synth-core
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --release
cargo build --release --locked

# Plugin
cd ../klyntone-fracture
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

### 11.2 Salida esperada del probe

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

Criterio de éxito: render offline no silencioso, sin NaN, y `is_instrument=true`
en el scanner.

En Fase B el probe debe reportar **144 parámetros host** (133 baseline + 11
`id_*`), además de los MIDI CC que agrega nice-plug. El render de bypass debe
compararse contra el bundle v0.2.1, no contra el propio bundle nuevo.

### 11.3 Plantilla de handoff por WP

```text
WP:
Objetivo:
Archivos tocados:
Interfaces públicas:
Contrato I/O:
Tests ejecutados:
Renders/evidencia:
Riesgos abiertos:
Dependencias desbloqueadas:
Reviewer:
```

### 11.4 Conteo de parámetros por grupo (bloqueante)

| Grupo | IDs | Fuente |
| --- | ---: | --- |
| Main/Performance/Macros | 21 | §7.2 |
| Digital Fracture | 15 | §7.3 |
| Cinematic Resonance | 14 | §7.4 |
| Cosmic Atmosphere | 13 | §7.5 |
| Procedural Transient | 9 | §7.6 |
| Temporal Modulation | 18 | §7.7 |
| Temporal Collapse | 15 | §7.8 |
| Chain | 17 | §7.9 |
| Advanced | 11 | §7.10 |
| **Total Fase A** | **133** | §7 |

Cualquier PR que cambie esta tabla requiere aprobación explícita del líder y un
bump de schema; no se acepta como parte de un WP normal.

**Contrato Fase B — 144 IDs (aditivo, sin renombrar):**

| Grupo | IDs | Default de compatibilidad | Fuente |
| --- | ---: | --- | --- |
| Baseline Fase A | 133 | Los de §7 | Arquitectura §7 |
| `id_fracture` | 1 | 0,00 | Sonic identity §7.2 |
| `id_shatter` | 1 | 0,00 | Sonic identity §7.2 |
| `id_density` | 1 | 0,50 | Sonic identity §7.2 |
| `id_instability` | 1 | 0,00 | Sonic identity §7.2 |
| `id_metallic` | 1 | 0,00 | Sonic identity §7.2 |
| `id_suction` | 1 | 0,00 | Sonic identity §7.2 |
| `id_tearing` | 1 | 0,00 | Sonic identity §7.2 |
| `id_collapse` | 1 | 0,00 | Sonic identity §7.2 |
| `id_evolution` | 1 | 0,00 | Sonic identity §7.2 |
| `id_void` | 1 | 0,00 | Sonic identity §7.2 |
| `id_resonance` | 1 | 0,00 | Sonic identity §7.2 |
| **Total Fase B** | **144** | 133 + 11 | Sonic identity §7.15 |

Reglas del contrato v2: los 11 IDs se agregan al final, en el orden de la tabla;
no se renombra ningún ID baseline; no se reutilizan `macro_fracture`,
`macro_resonance` ni `macro_collapse`; los 6 macros legacy siguen existiendo como
offsets de performance. `id_density = 0,50` es el único default no cero porque el
scheduler solo existe cuando la identidad está activa; con todos los `id_*` en
default no hay scheduler ni stutter.

---

## 12. Fase B — Ola v2: identidad “Cinematic Temporal Distortion” (R0–R10)

### 12.0 Propósito, fuentes y reglas duras

La Fase A entregó un sintetizador cinematográfico completo y estable. La Fase B
no agrega “más synth”: cambia la organización perceptual para que Fracture suene
a **un objeto que pierde y recupera el tiempo**, no a “un sintetizador con
efectos”. El objetivo se mide con el protocolo de escucha de
`TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §9, no con preferencia interna.

Fuentes normativas de la ola:

| Fuente | Uso |
| --- | --- |
| `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` | Capas A–E, etapas, scheduler C0–C4, 11 controles, contrato 144, bypass, protocolo A/B, criterios de rechazo |
| `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md` | Recetas por capa, cadena, gain staging, ducking, curvas de los 11 controles, presets de referencia |
| `TEMPORAL_FRACTURE_ARCHITECTURE.md` | Baseline WP0–WP14, Voice/Engine, contrato 133, RT safety, CPU, UI, presets, packaging |
| `TEMPORAL_FRACTURE_DSP_SPEC.md` | DF/CR/CA/PT/TM/TC/Chain reales; fórmulas que la ola v2 reutiliza |
| `TEMPORAL_FRACTURE_STATUS.md` | Evidencia de cierre v0.2.1 y desviaciones que se heredan |

Reglas duras que aplican a todo R:

1. **Aditivo y reversible.** Nada de la Fase A se renombra ni se elimina. La ola
   v2 vive detrás del gate de identidad: cualquier `id_*` no-default la activa;
   con todos los `id_*` en default, el audio es el de v0.2.1.
2. **Tiempo, no textura.** El gesto debe ser audible sin reverb, sin saturación
   y sin chorus. La prueba seca de la identidad es un criterio de gate.
3. **Irregularidad determinista.** Toda variación usa semillas por voz/stream;
   nada depende de `Instant::now`, del block size, del orden de la UI ni de
   números aleatorios no reproducibles.
4. **Contraste.** Debe haber impacto, silencio y densidad; no una pared
   constante. Una capa domina, una contrapunta, una desaparece.
5. **Separación espectral y mono seguro.** Cada capa tiene banda y función; el
   sub y el impacto son mono; el ancho no destruye la suma.
6. **Originalidad.** Sin samples, sin IRs, sin melodías, sin citas, sin nombres
   de terceros. La referencia es una descripción pública, no audio.
7. **Sin promoción anticipada.** Ningún preset v2 entra al bundle ni se presenta
   como “identidad Fracture” antes de pasar `V-G6`.

### 12.1 Mapa R0–R10

| R | Objetivo | Capas/etapas | Depende de | Paraleliza con | Gate | Complejidad | Agente sugerido |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **R0** | Research, baseline A/B y protocolo perceptual | Todas (escucha) | Fase A cerrada | — | `V-G0` | Media | Research/QA + PROD |
| **R1** | Contrato 144, bypass y migración | Contrato | R0 | R0 (cierre documental) | `V-G1` | Alta | Contract/Params |
| **R2** | `texture_core` + Shatter (A) | A | R1 | — (funda R3–R6) | `V-G2` | Alta | DSP A |
| **R3** | Tearing (B) | B | R2 | R4, R5, R6 | `V-G3` | Alta | DSP B |
| **R4** | Suction (C) | C | R2 | R3, R5, R6 | `V-G3` | Alta | DSP C |
| **R5** | Disintegration (D) | D | R2 | R3, R4, R6 | `V-G3` | Alta | DSP D |
| **R6** | Impact / Void (E) | E | R2, R4 | R3, R5 | `V-G3` | Alta | DSP E |
| **R7** | Collapse choreography + 11 controles | Etapas + scheduler + mix | R2–R6 | R8a (stub de integración) | `V-G4` | Alta | Identity/DSP lead |
| **R8** | Integración/plugin y bypass runtime | Todas | R7 | R9a (UI shell) | `V-G5` | Alta | Engine/Plugin |
| **R9** | UI/presets de identidad | Todas | R7, R8 | R10a (harness) | `V-G5` | Alta | UI + Presets |
| **R10** | QA perceptual y renders | Todas | R8, R9 | — | `V-G6` | Alta | QA/PROD + DSP |

**Relación con el baseline.** R2–R6 no reescriben DF/CR/CA/PT/TM/TC/Chain: los
usan como fuentes, cuerpos y etapas. R7 reemplaza la lógica de “macro offset”
por una máquina de etapas, pero conserva los 6 macros legacy. R8 envuelve el
`Engine` existente; no cambia la firma de `process_block` ni la latencia. R9
agrega una página IDENTITY; no borra las 8 páginas existentes.

### 12.2 Contrato 144, bypass `id_fracture=0` y migración

#### 12.2.1 Los 11 controles (fuente de verdad)

| Control | Tipo | ID | Rango | Default | Capa/etapa | Curva |
| --- | --- | --- | --- | ---: | --- | --- |
| **FRACTURE** | M | `id_fracture` | 0–1 | 0,00 | Etapa + A/B/C | S con meseta 0,42–0,68 |
| **SHATTER** | E | `id_shatter` | 0–1 | 0,00 | A | Exponencial |
| **DENSITY** | E | `id_density` | 0–1 | 0,50 | Scheduler | Logarítmica |
| **INSTABILITY** | E | `id_instability` | 0–1 | 0,00 | Clocks C1–C4 + resets | Lineal con umbral 0,15 |
| **METALLIC** | E | `id_metallic` | 0–1 | 0,00 | B + CR | Exponencial |
| **SUCTION** | E | `id_suction` | 0–1 | 0,00 | C | Cuadrática |
| **TEARING** | E | `id_tearing` | 0–1 | 0,00 | B + PM/fase | Exponencial |
| **COLLAPSE** | M | `id_collapse` | 0–1 | 0,00 | TC + C/D | S con histéresis |
| **EVOLUTION** | M | `id_evolution` | 0–1 | 0,00 | Etapa/drift | Lineal lenta |
| **VOID** | M | `id_void` | 0–1 | 0,00 | E + reverb | Cuadrática |
| **RESONANCE** | H | `id_resonance` | 0–1 | 0,00 | CR + B/D | Logarítmica |

Conteo de tipos: 4 macros (FRACTURE, COLLAPSE, EVOLUTION, VOID), 1 híbrido
(RESONANCE) y 6 motores (SHATTER, DENSITY, INSTABILITY, METALLIC, SUCTION,
TEARING). Total: 11. La agrupación UI es GESTO (FRACTURE, EVOLUTION, VOID),
TIEMPO (DENSITY, INSTABILITY, COLLAPSE), MATERIA (SHATTER, METALLIC, TEARING),
GRAVEDAD (SUCTION, RESONANCE).

#### 12.2.2 Bypass exacto

Condición de bypass:

```text
bypass = (id_fracture == 0.0)
         && (id_shatter, id_instability, id_metallic, id_suction,
             id_tearing, id_collapse, id_evolution, id_void,
             id_resonance == 0.0)
         && (id_density == 0.50)
```

Reglas:

- **Estático por preset.** El bypass se evalúa al cargar el preset y al cambiar
  un `id_*`; no se automatiza sample a sample.
- **Ruta baseline separada.** Si `bypass` es verdadero, el engine no ejecuta
  scheduler, capas, ducking ni gates de identidad; renderiza exactamente la
  ruta v0.2.1.
- **Null test bloqueante.** Misma semilla, mismo MIDI, misma ganancia y mismo
  sample rate: la diferencia con el bundle v0.2.1 debe ser ≤ −120 dBFS en el
  estado estacionario, o bit-exacta si la ruta es idéntica. Un click al
  conmutar se mide con `max_abs_diff ≤ 0,05`.
- **Conmutación.** Si el usuario pasa de bypass a activo (o al revés), el cambio
  se aplica en frontera de bloque con crossfade de 10–30 ms. El crossfade no
  cuenta como “audio de bypass”: el null test se hace en estado estable.
- **CPU.** En bypass, el costo de identidad debe ser 0; el contador de CPU no
  puede subir más de 1 % sobre v0.2.1.
- **Activación por cualquier control.** Si un `id_*` distinto de FRACTURE deja su
  default, la identidad se activa aunque `id_fracture = 0`; la etapa base es
  Instability y `stage_target` se calcula con FRACTURE/EVOLUTION. Esto permite
  probar Tearing o Suction aislados sin mover el macro de etapa.

#### 12.2.3 Migración de presets y estado

- **v1 intacto.** Los 11 presets baseline conservan sus 133 valores y su
  `schema` v1. Cargan con `identity_version = 0`; los 11 `id_*` toman sus
  defaults y suenan igual.
- **Schema v2 aditivo.** Un preset v2 agrega `identity_version: 1`, `stage_hint`
  y el bloque `controls.id_*`; los campos desconocidos se ignoran y los
  faltantes usan default. El parser sigue siendo tolerante.
- **Migración explícita, no automática.** `presets/migrate_identity.py` propone
  valores a partir de la etapa y del preset v1, pero no escribe el banco de
  fábrica. El usuario/host decide. La migración nunca reutiliza IDs ni cambia
  el significado de `macro_*`.
- **Estado del host.** `PluginState` guarda los 144 valores y
  `identity_version`. Un estado v1 se restaura con defaults v2; un estado v2 en
  un build sin identidad se rechaza con error explícito, no se corrompe.
- **Probe.** Debe reportar 144 parámetros host (más los MIDI CC de nice-plug) y
  hacer state round-trip de los 11 nuevos.

### 12.3 R0 — Research, baseline A/B y protocolo perceptual

**Objetivo.** Congelar v0.2.1 como baseline perceptual y técnico, construir el
harness A/B y definir los estímulos, la rúbrica y los criterios de rechazo antes
de escribir una sola línea de DSP v2.

**Alcance.**
- Analizar la **descripción pública** de la referencia y traducirla a relaciones
  perceptuales (masa, estiramiento, desgarro, implosión, vacío, memoria); no se
  analiza ni se usa su audio, melodía, armonía ni ritmo.
- Renderizar los 8 estímulos S1–S8 y los 11 presets baseline con semilla, MIDI y
  ganancia fijos.
- Implementar un harness offline de A/B (test-only o `tools/`) que aleatorice
  etiquetas, ciegue versiones y exporte WAV/CSV/JSON.
- Definir extracción de métricas: IOI CV, densidad, gap ratio, silence ratio,
  sub 20–60 Hz, inarmonicidad, crest, centro espectral, correlación mono, LUFS,
  true peak y fatiga 4–8 kHz.
- Documentar el protocolo ciego: 6–10 oyentes, al menos 2 sin contexto de sound
  design, tres sistemas (monitoreo cercano, campo lejano, auriculares), orden
  aleatorio y descripción libre antes de la rúbrica.
- Revisar anti-targets y criterios de rechazo de la identidad; no se investiga
  “qué preset suena mejor”, se investiga si el target es reconocible.

**Dependencias.** Fase A cerrada (`WP14`). No depende de R1.

**Archivos/módulos.**
- `tests/identity_ab.rs` o `tools/identity_ab/` (harness, fuera de producción).
- `renders/v2/baseline/` (WAV de S1–S8 y presets).
- `docs/temporal-fracture/evidence/r0/README.md`, `manifest.json`,
  `metrics.csv`, `rubric.md`.

**Interfaces.** Solo de test/herramienta:

```rust
pub struct AbCase { pub id: String, pub midi: Vec<u8>, pub seed: u32, pub gain_db: f32 }
pub struct AbRender { pub case: String, pub version: String, pub path: PathBuf }
pub struct AbMetricSet { pub ioi_cv: f32, pub density: f32, pub gap_ratio: f32,
                         pub silence_ratio: f32, pub sub_db: f32, pub inharmonicity: f32,
                         pub crest_db: f32, pub centroid_hz: f32, pub mono_corr: f32,
                         pub lufs: f32, pub true_peak_db: f32 }
pub struct AbReport { pub cases: Vec<AbCase>, pub metrics: Vec<AbMetricSet> }
```

**Contrato I/O.**
- Entrada: presets baseline, MIDI, semilla, sample rate, ganancia de comparación.
- Salida: WAV, CSV, JSON y manifiesto con hash/commit/máquina.
- No entra al binario; no se empaqueta; no usa audio de terceros.

**Criterios de aceptación.**
1. S1–S8 y los 11 presets baseline renderizados y repetibles con la misma
   semilla.
2. El harness reproduce el mismo resultado en dos pasadas y documenta la
   varianza.
3. Rúbrica, orden ciego y criterios de rechazo aprobados por PROD/QA.
4. Cero archivos de audio de referencia en el repo; si se usa una referencia,
   es propia o licenciada y no se distribuye.
5. El manifiesto permite reconstruir cada render con comando, commit y máquina.

**Tests.**
- `identity_ab::manifest_complete`.
- `identity_ab::same_seed_same_render`.
- `identity_ab::metrics_finite`.
- `identity_ab::no_external_audio_assets`.

**Integración.** R10 consume el harness y la rúbrica; R2–R7 usan los estímulos
para escuchar cada capa antes de integrarla.

**Riesgos.** `VAL-01` (protocolo no concluyente), `REF-01` (referencia se cuela).
Mitigación: protocolo ciego, baseline v0.2.1, sin audio de terceros.

**Complejidad.** Media. Es investigación y harness, no DSP; bloquea la
credibilidad de todo lo demás.

**Agente sugerido.** Research/QA Agent con PROD como reviewer.

### 12.4 R1 — Contrato 144, bypass y migración

**Objetivo.** Extender el contrato de parámetros a 144 IDs, implementar el
bypass exacto de `id_fracture = 0`, el schema v2 y la migración explícita, sin
cambiar el comportamiento del baseline.

**Alcance.**
- Agregar `IdentityParams` con los 11 campos y `FractureParams::effective_identity()`.
- Agregar `IdentityGate` que decide bypass/ruta activa y expone telemetría.
- Extender `parameter_contract.rs` a 144 IDs, con golden de orden, tipo, rango y
  default; conservar los 133 IDs existentes.
- Extender `presets.rs` a schema v2, `identity_version`, `stage_hint` y bloque
  `controls`.
- Escribir `presets/migrate_identity.py` (propuesta, no escritura automática).
- Actualizar `validate.py` para aceptar v1/v2 y rechazar IDs/duplicados.
- Actualizar el probe para reportar 144.

**Dependencias.** R0 (protocolo y decisión de IDs), WP1 baseline.

**Archivos/módulos.**
- `plugins/klyntone-fracture/src/params.rs`
- `plugins/klyntone-fracture/src/presets.rs`
- `plugins/klyntone-fracture/tests/parameter_contract.rs`
- `plugins/klyntone-fracture/tests/identity_bypass.rs`
- `plugins/klyntone-fracture/tests/preset_schema.rs`
- `plugins/klyntone-fracture/presets/migrate_identity.py`
- `plugins/klyntone-fracture/presets/validate.py`
- `plugins/klyntone-fracture/presets/README.md`

**Interfaces.**

```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IdentityParams {
    pub fracture: f32, pub shatter: f32, pub density: f32,
    pub instability: f32, pub metallic: f32, pub suction: f32,
    pub tearing: f32, pub collapse: f32, pub evolution: f32,
    pub void: f32, pub resonance: f32,
}

impl Default for IdentityParams { /* defaults de §12.2.1 */ }

impl FractureParams {
    pub fn identity_active(&self) -> bool;
    pub fn effective_identity(&self) -> IdentityParams;
}

pub struct IdentityGate { /* latch por bloque, crossfade, telemetría */ }
impl IdentityGate {
    pub fn update(&mut self, params: &FractureParams, frames: usize);
    pub fn is_bypassed(&self) -> bool;
    pub fn transition_gain(&self) -> f32;
}
```

**Contrato I/O.**
- Entrada: valores nativos del host/UI; snapshot `Copy`; sin allocations.
- Salida: `IdentityParams` efectivo, flag de bypass y ganancia de transición.
- `identity_active()` es puro y determinista; no consulta tiempo ni estado de UI.
- `effective_identity()` clampa 0–1 y aplica la curva de cada control una vez por
  bloque.

**Criterios de aceptación.**
1. `param_map()` devuelve exactamente 144 IDs únicos; los 133 baseline
   conservan orden, tipo, rango y default.
2. Los 11 nuevos están al final, con los defaults de §12.2.1.
3. Con `id_fracture = 0` y defaults, el render es idéntico a v0.2.1 (null test
   ≤ −120 dBFS o bit-exacto) y el CPU no sube más de 1 %.
4. Un preset v1 carga sin warnings, con `identity_version = 0`, y suena igual.
5. Un preset v2 con IDs desconocidos o faltantes carga de forma tolerante.
6. State round-trip guarda/restaura los 144 valores y `identity_version`.
7. `migrate_identity.py` solo propone; no modifica el banco de fábrica.
8. El probe reporta 144 parámetros host.

**Tests.**
- `parameter_contract_v2::count_144`.
- `parameter_contract_v2::baseline_133_unchanged`.
- `parameter_contract_v2::identity_defaults`.
- `identity_bypass::null_against_v021` (fixture WAV baseline).
- `identity_bypass::toggle_no_click`.
- `preset_schema::v1_loads_with_defaults`.
- `preset_schema::v2_tolerant_unknown_ids`.
- `plugin_state::identity_roundtrip`.
- `probe::reports_144`.

**Integración.** R2–R9 consumen `IdentityParams` y `IdentityGate`; R8 usa el gate
en `Engine::process_block`; R9 usa los IDs para la página y el validador. Nadie
más edita `params.rs` sin pasar por R1.

**Riesgos.** `MIG-01` (144/migración), `MIG-02` (bypass no exacto), `PAR-01`,
`PAR-02`. Mitigación: append-only, golden, null test, parser tolerante.

**Complejidad.** Alta. Es el cuello de botella de toda la ola: sin contrato y
bypass exactos, R2–R10 no pueden empezar.

**Agente sugerido.** Contract/Params Agent con revisión de DSP y QA.

### 12.5 R2 — `texture_core` + Shatter (capa A)

**Objetivo.** Crear la infraestructura común de capas y la capa A: micro-eventos
y bursts deterministas que suenan a tiempo que salta, no a metralleta ni a loop
de buffer.

**Alcance.**
- `texture_core`: envelope por evento, RNG determinista por voz/stream, pan,
  duración, pitch, refractory, presupuesto de eventos, bus estéreo y hooks de
  ducking.
- `shatter`: burst generator con `K = 1..7`, micro-pulsos de 2–30 ms, clusters
  de 40–200 ms, IOI 8–120 ms, distribución log-normal, phase reset request,
  damping de high-mid.
- Variación por evento de centro, pan, duración y ganancia; sin samples, sin
  slicing y sin repetición idéntica.
- Integración con DF/PT/CR como fuentes vivas; el evento re-evalúa el estado del
  oscilador/resonador, no reproduce una región.

**Dependencias.** R1; baseline WP3 (DF), WP6 (PT), WP4 (CR) como fuentes.

**Archivos/módulos.**
- `src/dsp/identity/mod.rs`, `types.rs`, `texture_core.rs`, `shatter.rs`,
  `events.rs`.
- `tests/identity_shatter.rs`.
- `renders/v2/r2/shatter_*.wav`.

**Interfaces.**

```rust
pub struct EventSpec {
    pub at_sample: u64, pub duration_samples: u32,
    pub pitch_semitones: f32, pub pan: f32, pub gain: f32,
    pub seed: u32, pub kind: EventKind,
}
pub enum EventKind { Burst, Tear, Suction, Grain, Impact, Silence, Gap, Reset, Bloom }

pub struct LayerFrame { pub a: StereoFrame, pub b: StereoFrame, pub c: StereoFrame,
                        pub d: StereoFrame, pub e: StereoFrame }

pub trait IdentityLayer {
    fn prepare(&mut self, sample_rate: f32, oversample: usize);
    fn reset(&mut self);
    fn render_add(&mut self, out: &mut LayerFrame, frames: usize,
                  events: &[EventSpec], params: &IdentityParams);
}

pub struct TextureCore { /* ring fijo, RNG, refractory, budget */ }
pub struct ShatterLayer { /* estado fijo */ }
```

**Contrato I/O.**
- Entrada: eventos sample-accurate, `IdentityParams`, estado de voz.
- Salida: suma estéreo en el bus A; solicitud de reset de fase y de excitación
  de B.
- RT: sin alloc/lock/IO; arrays fijos; eventos > presupuesto se descartan y se
  cuentan; refractory 6–12 ms.
- Determinismo: `stream_seed` por capa, `voice_seed` por voz; misma semilla,
  misma secuencia.

**Criterios de aceptación.**
1. IOI CV 0,25–0,70 en etapa Fracture; histograma sin pico estrecho en 1/16.
2. Densidad 6–18 eventos/s en Fracture, con techo absoluto 32/s.
3. Cada evento varía duración, pitch, pan y centro; no hay dos eventos
   idénticos consecutivos.
4. Crest 8–18 dB; high-mid ≤ −6 dB relativo al pico; sin fatiga constante.
5. Cero clicks > 0,05 al disparar, resetear o cambiar densidad.
6. CPU de A dentro del presupuesto de R2; sin allocs en `process`.
7. Bypass intacto: con `id_fracture = 0`, A no se ejecuta.

**Tests.**
- `identity_shatter::ioi_log_normal`.
- `identity_shatter::density_mapping`.
- `identity_shatter::event_variation`.
- `identity_shatter::refractory`.
- `identity_shatter::deterministic_seed`.
- `identity_shatter::high_mid_cupo`.
- `identity_shatter::no_click`.
- `identity_shatter::bypass_zero_cost`.

**Integración.** R3–R6 usan `TextureCore` y `EventSpec`; R7 es el único que
decide cuándo se disparan. Si un layer necesita un hook nuevo, lo pide a R2; no
edita `texture_core.rs`.

**Riesgos.** `IDN-01`, `IDN-02`, `IDN-03`, `CPU-06`, `ALIAS-01`. Mitigación:
log-normal, jitter, variación por evento, cupo de high-mid, presupuesto.

**Complejidad.** Alta. Es la base de las cinco capas y el punto donde se decide
si la identidad suena a tiempo o a glitch.

**Agente sugerido.** DSP Agent A (eventos/scheduler/anti-machine-gun).

### 12.6 R3 — Tearing (capa B)

**Objetivo.** Implementar el desgarro metálico: un material con pitch que se
dobla, pierde la relación armónica y se recupera, sin sonar a distorsión estática
ni a bitcrusher.

**Alcance.**
- Excitar el banco modal de CR con PM inarmónico y ratios de Metal/Glass.
- Modulación de desgarro 8–60 Hz irregular; pitch bend no lineal; phase reset
  con crossfade.
- Pares/impares repartidos en estéreo; width 0,6–1,0; comprobación mono.
- Damping dinámico y LP en Collapse; no es un wavefold estático.
- `METALLIC` elige material; `TEARING` mueve parciales y fase.

**Dependencias.** R2; baseline WP4 (CR) y WP3 (DF fold/drive).

**Archivos/módulos.**
- `src/dsp/identity/tearing.rs`.
- `src/dsp/engines/cinematic_resonance.rs` (solo hook aditivo de excitación
  identity, coordinado con el dueño baseline).
- `tests/identity_tearing.rs`.
- `renders/v2/r3/tearing_*.wav`.

**Interfaces.**

```rust
pub struct TearingLayer { /* estado fijo */ }
pub struct TearEvent { pub at_sample: u64, pub duration_samples: u32,
                       pub pitch_semitones: f32, pub inharmonicity: f32,
                       pub pan: f32, pub gain: f32, pub seed: u32 }
impl IdentityLayer for TearingLayer { /* ... */ }
```

**Contrato I/O.**
- Entrada: `TearEvent`, estado de CR, `id_metallic`/`id_tearing`.
- Salida: bus B estéreo y envío a D; solicitud de ducking a A.
- Sin allocs; modos apagados por material; clamps a 0,45 × sample rate.

**Criterios de aceptación.**
1. Inharmonicidad > 0,35 en B; parciales no enteros audibles.
2. Crest 6–14 dB; sin meseta; pitch se mueve y se recupera.
3. Sin espejos espectrales estables de bitcrush; sin aliasing fuera de
   presupuesto.
4. Width 0,6–1,0; mono correlación > −0,2; sub < 120 Hz ausente en B.
5. CPU de B dentro del presupuesto; CR estable con feedback máximo.
6. `METALLIC` y `TEARING` producen cambios audibles, no solo ganancia.

**Tests.**
- `identity_tearing::inharmonicity`.
- `identity_tearing::crest_and_decay`.
- `identity_tearing::pitch_motion`.
- `identity_tearing::no_bitcrush_mirrors`.
- `identity_tearing::mono_safe`.
- `identity_tearing::modal_stability`.

**Integración.** R2 bus; R4 duckea B antes del pico; R5 recibe el envío de B; R7
decide eventos y etapa.

**Riesgos.** `IDN-01`, `IDN-03`, `DSP-01`, `DSP-04`, `ALIAS-01`.

**Complejidad.** Alta. El banco modal dinámico es la parte más sensible a CPU e
inestabilidad.

**Agente sugerido.** DSP Agent B (modal/PM/inarmonicidad).

### 12.7 R4 — Suction (capa C)

**Objetivo.** Implementar gravedad e implosión: el pitch baja, el estéreo se
cierra, el aire se convierte en succión y el gesto termina en un destino
(impacto o silencio), no en un riser.

**Alcance.**
- Sub 20–60 Hz con saturación armónica y pitch drop 55→28 Hz en 0,4–2,5 s.
- Reverse swell 0,3–3 s, ruido rosa/BP descendente, formantes y comb.
- Width 1,0→0,05 en el pico y apertura posterior; ducking de B/D.
- Evento de destino a E; sin destino, SUCTION no se considera completo.
- Sub mono < 120 Hz; DC block; limiter de seguridad.

**Dependencias.** R2; baseline WP3 (sub/DF) y WP9 (reverb/predelay).

**Archivos/módulos.**
- `src/dsp/identity/suction.rs`.
- `tests/identity_suction.rs`.
- `renders/v2/r4/suction_*.wav`.

**Interfaces.**

```rust
pub struct SuctionLayer { /* estado fijo */ }
pub struct SuctionEvent { pub at_sample: u64, pub rise_samples: u32,
                          pub f_start_hz: f32, pub f_end_hz: f32,
                          pub width_target: f32, pub gain: f32, pub seed: u32 }
impl IdentityLayer for SuctionLayer { /* ... */ }
```

**Contrato I/O.**
- Entrada: evento C, `id_suction`, estado de sub y reverb.
- Salida: bus C, ducking de B/D, solicitud de Impact/Silence a E.
- Sub mono; sin allocs; pitch y width suavizados.

**Criterios de aceptación.**
1. Centro de sub baja ≥ 20 % durante el gesto; energía 20–60 Hz −6 a −18 dB.
2. Width 0,9→0,05→0,9 en el pico; sin colapso permanente.
3. No suena a white-noise riser: hay formantes/comb y pitch descendente.
4. Ducking de B/D −6 dB antes del pico; release 0,5–2 s.
5. Sub mono, correlación > 0,8 bajo 120 Hz; true peak ≤ −1 dBFS.
6. Siempre hay destino E; el evento no queda colgado.

**Tests.**
- `identity_suction::sub_pitch_drop`.
- `identity_suction::width_implosion`.
- `identity_suction::not_noise_riser`.
- `identity_suction::ducking`.
- `identity_suction::mono_sub`.
- `identity_suction::destination_required`.

**Integración.** R6 consume el evento de destino; R7 lo agenda; R5 puede congelar
la cola.

**Riesgos.** `IDN-01`, `IDN-03`, `CPU-06`, `PROD-05` (mono).

**Complejidad.** Alta. La diferencia entre “gravedad” y “riser” es perceptual y
requiere A/B.

**Agente sugerido.** DSP Agent C (sub/implosión/estéreo).

### 12.8 R5 — Disintegration (capa D)

**Objetivo.** Convertir el evento en memoria: freeze/grano/blur que conserva
materia y pierde ritmo, sin sonar a reverb larga ni a pad genérico.

**Alcance.**
- Freeze de magnitud 0,5–8 s con fase que cambia; grain 20–120 ms, overlap 2–8.
- Additive cluster, noise wash, phase randomization por frame.
- Width 0,8–1,2; HP 250–300 Hz; LP 8–14 kHz.
- D aparece después del ataque de A/B, no durante; E lo duckea.
- Recuperación obligatoria después del freeze máximo.

**Dependencias.** R2; baseline WP8 (TC freeze/blur) y WP5 (CA aire).

**Archivos/módulos.**
- `src/dsp/identity/disintegration.rs`.
- `tests/identity_disintegration.rs`.
- `renders/v2/r5/disintegration_*.wav`.

**Interfaces.**

```rust
pub struct DisintegrationLayer { /* estado fijo */ }
pub struct GrainSpec { pub at_sample: u64, pub duration_samples: u32,
                       pub pitch_semitones: f32, pub pan: f32, pub gain: f32 }
pub struct FreezeState { pub active: bool, pub elapsed_samples: u64,
                         pub max_samples: u32, pub release_gain: f32 }
impl IdentityLayer for DisintegrationLayer { /* ... */ }
```

**Contrato I/O.**
- Entrada: envío de B/CA, `id_collapse`/`id_evolution`/`id_resonance`, eventos
  de freeze/grano.
- Salida: bus D y envío a TC/Chain; telemetría de freeze.
- Sin allocs; buffers reservados; fase determinista; sin audio importado.

**Criterios de aceptación.**
1. Freeze 0,5–8 s con cambio de fase; no es una cola de reverb.
2. Spectral flux 0,1–0,6; entropy 0,5–0,8; grain rate 12–50/s.
3. Width 0,8–1,2; centro no se hunde en mono.
4. D no tapa A/B durante el ataque; ducking de E −18 a −30 dB.
5. Recuperación audible después del freeze máximo; no queda trabado.
6. CPU de D dentro del presupuesto; sin NaN/denormals en cola larga.

**Tests.**
- `identity_disintegration::freeze_vs_reverb`.
- `identity_disintegration::grain_rate`.
- `identity_disintegration::spectral_flux_entropy`.
- `identity_disintegration::recovery_after_max`.
- `identity_disintegration::mono_center`.
- `identity_disintegration::no_alloc`.

**Integración.** R6 duckea D; R7 decide freeze/collapse; R9 usa D en presets de
Void.

**Riesgos.** `IDN-01`, `IDN-03`, `DSP-03`, `CPU-06`, `FRZ-01`.

**Complejidad.** Alta. Freeze/grano es I+D y el riesgo de “reverb disfrazada” es
alto.

**Agente sugerido.** DSP Agent D (freeze/grano/espectral).

### 12.9 R6 — Impact / Void (capa E)

**Objetivo.** Implementar la puntuación y el silencio compuesto: impacto físico,
ducking y un vacío con corte, hold, release y bloom que hace legibles las otras
capas.

**Alcance.**
- Impacto: click 1–3 ms, body 80–300 ms, sub 30–55 Hz, pitch drop, saturación.
- Silencio: corte 0,5–20 ms, hold 40–600 ms, release 0,3–3 s, bloom 0,5–4 s.
- Matriz de ducking: impacto −18 a −30 dB; silencio −30 a −60 dB; C −6 dB a
  B/D; A/B ducking mutuo; TC freeze −6 a −12 dB a reverb.
- Prioridad E > C > A > B > D; el silencio de E siempre gana.
- Reverb duckeada o cortada según `id_void`; no reverb wash.

**Dependencias.** R2, R4; R5 para el bloom (puede prototiparse con CA/ruido).

**Archivos/módulos.**
- `src/dsp/identity/impact_void.rs`, `ducking.rs`.
- `tests/identity_impact_void.rs`.
- `renders/v2/r6/impact_*.wav`, `void_*.wav`.

**Interfaces.**

```rust
pub struct ImpactVoidLayer { /* estado fijo */ }
pub struct SilenceEvent { pub at_sample: u64, pub hold_samples: u32,
                          pub release_samples: u32, pub cut_ms: f32,
                          pub bloom_samples: u32, pub void: f32 }
pub struct DuckBus { /* ganancias por capa, ataque/release por evento */ }
impl IdentityLayer for ImpactVoidLayer { /* ... */ }
```

**Contrato I/O.**
- Entrada: eventos de impacto/silencio, `id_void`, buses A–D, estado de reverb.
- Salida: bus E, ganancias de ducking, control de reverb/limiter.
- Sin allocs; rampas por evento; prioridad determinista.

**Criterios de aceptación.**
1. Silencio 5–30 % del gesto; hold máximo 600 ms; no más de 600 ms sin eventos.
2. Ducking ≥ 12 dB en impacto y ≥ 30 dB en silencio; release audible.
3. Impacto con sub mono, click y body; peak ≤ −1 dBFS con limiter.
4. El silencio no es un mute: tiene corte, hold, release y bloom.
5. La reverb se corta o se duckea; no llena el vacío.
6. E siempre tiene prioridad; un silencio no se saltea con densidad.

**Tests.**
- `identity_impact_void::silence_shape`.
- `identity_impact_void::ducking_depth`.
- `identity_impact_void::impact_mono_peak`.
- `identity_impact_void::reverb_ducked`.
- `identity_impact_void::priority`.
- `identity_impact_void::no_click`.

**Integración.** R7 agenda; R4 dispara; R5 provee bloom; R8 conecta al bus
master y al limiter.

**Riesgos.** `IDN-03`, `MUS-01`, `FRZ-01`, `LAT-02`, `CPU-06`.

**Complejidad.** Alta. Es la capa que hace que las otras cuatro se lean; sin E,
todo suena a pared.

**Agente sugerido.** DSP Agent E (impacto/ducking/silencio).

### 12.10 R7 — Collapse choreography + 11 controles

**Objetivo.** Implementar el cerebro de la identidad: máquina de cinco etapas con
histéresis/dwell/crossfade, scheduler C0–C4, prioridad de eventos, mapeo de los
11 controles y recuperación del colapso.

**Alcance.**
- Etapas: Instability 0,00–0,18; Temporal Distortion 0,18–0,42; Fracture
  0,42–0,68; Collapse 0,68–0,88; Void 0,88–1,00.
- Histéresis: bajada 0,14 / 0,36 / 0,60 / 0,80; dwell 300 / 250 / 200 / 400 ms;
  crossfade 1,2 / 0,8 / 0,6 / 0,4 s. Void→Collapse 0,72/0,80, dwell 800 ms,
  crossfade 2,5 s; Collapse→Fracture 0,58/0,62, dwell 500 ms, crossfade 1,5 s.
- No se salta de Void a Instability; siempre se vuelve por Collapse.
- `stage_target = clamp(FRACTURE + 0,25 · (EVOLUTION − 0,5), 0, 1)`, suavizado
  0,3–2,5 s; la dirección la decide la última transición, no un random walk.
- Scheduler C0 Grid, C1 Jitter, C2 Fracture, C3 Suction, C4 Drift; cola fija,
  prioridad Impact > Silence > Suction > Tear > Burst > Gap > Reset > Bloom.
- Curvas de los 11 controles y `effective_identity()`; `id_fracture=0` bypass.
- Colapso: freeze/smear/pitch drift con recuperación; no congela el scheduler.
- Presencia de capas por etapa (matriz de §2.8 de la identidad), no ganancia
  lineal.

**Dependencias.** R2–R6 (capas), R1 (contrato).

**Archivos/módulos.**
- `src/dsp/identity/stage.rs`, `choreography.rs`, `scheduler.rs`, `controls.rs`,
  `mix.rs`.
- `src/dsp/mod_matrix.rs` (solo la parte identity, coordinada con el dueño).
- `tests/identity_stage.rs`, `identity_scheduler.rs`, `identity_controls.rs`.
- `renders/v2/r7/stage_walk_*.wav`.

**Interfaces.**

```rust
pub struct StageMachine { /* etapa actual, dwell, crossfade, histéresis */ }
pub struct IdentityScheduler { /* C0–C4, cola fija, presupuesto, prioridad */ }
pub struct IdentityControls { /* 11 valores efectivos y curvas */ }
pub struct StageMix { pub a: f32, pub b: f32, pub c: f32, pub d: f32, pub e: f32 }

impl StageMachine {
    pub fn update(&mut self, controls: &IdentityParams, dt_samples: u32,
                  last_transition: &mut Transition);
    pub fn stage(&self) -> Stage;
    pub fn crossfade(&self) -> f32;
    pub fn mix(&self) -> StageMix;
}
impl IdentityScheduler {
    pub fn prepare(&mut self, sample_rate: f32, seed: u32);
    pub fn reset(&mut self);
    pub fn next_events(&mut self, frames: usize, stage: Stage,
                       controls: &IdentityParams, out: &mut EventBuffer);
}
```

**Contrato I/O.**
- Entrada: `IdentityParams`, etapa actual, transporte, seed, presupuesto de
  eventos.
- Salida: `EventSpec` sample-accurate, `StageMix`, telemetría de etapa.
- Control-rate en bloques de 16 frames, eventos al sample exacto; sin allocs.
- Determinismo: C1–C4 desfasados por stream; C0 es referencia; misma semilla,
  misma secuencia.

**Criterios de aceptación.**
1. Las cinco etapas se recorren sin saltos; las transiciones respetan umbral,
   dwell y crossfade.
2. No se salta Void→Instability; la vuelta es por Collapse.
3. Los 11 controles producen el efecto audible de §7 y §12.2.1; ninguno es
   “decorativo”.
4. `id_fracture=0` y defaults dejan el motor en bypass; no hay stutter.
5. Densidad, IOI CV, gap, sub, metal y void siguen la tabla por etapa.
6. No hay zipper > −60 dB en barridos de FRACTURE/COLLAPSE/VOID.
7. El freeze se recupera; el scheduler sigue corriendo durante el freeze.
8. `EVOLUTION` modula la etapa sin random walk y sin perder la etapa pedida.

**Tests.**
- `identity_stage::thresholds_and_hysteresis`.
- `identity_stage::no_void_to_instability`.
- `identity_stage::dwell_and_crossfade`.
- `identity_stage::layer_presence`.
- `identity_scheduler::priority`.
- `identity_scheduler::clock_offsets`.
- `identity_scheduler::event_budget`.
- `identity_controls::eleven_controls_audible`.
- `identity_controls::bypass_at_zero`.
- `identity_controls::no_zipper`.
- `identity_controls::freeze_recovery`.

**Integración.** R8 conecta `StageMachine`/`Scheduler` al `Engine`; R9 muestra
etapa y controles en la UI; R10 mide etapas en los estímulos S2/S4.

**Riesgos.** `IDN-01`, `IDN-02`, `IDN-03`, `MUS-01`, `FRZ-01`, `CPU-06`.

**Complejidad.** Alta. Es el punto donde la identidad se vuelve dramaturgia; un
error aquí convierte cinco capas en un demo de features.

**Agente sugerido.** Identity/DSP Lead con revisión de PROD.

### 12.11 R8 — Integración/plugin y bypass runtime

**Objetivo.** Integrar la ola v2 en `Voice`/`Engine`/wrapper VST3 sin romper el
baseline: scheduler por voz/global, mezcla de capas, orden TC/Chain, estado,
telemetría y bypass exacto.

**Alcance.**
- `Voice` compone DF/CR/CA/PT + capas A–E; el scheduler de A/B es por voz; C/E
  son globales de bus.
- `Engine::process_block` ejecuta el gate, el scheduler, las capas, el ducking,
  TC y Chain en orden; no cambia la firma ni la latencia.
- `IdentityTelemetry` publica etapa, densidad, freeze, capas y CPU.
- `PluginState` guarda 144 valores + `identity_version`; `preset_epoch` resetea
  scheduler/capas.
- A/B de debug: render baseline vs identidad con la misma semilla/MIDI/ganancia.
- Sin allocs/locks/IO; bloques 1..2048; eventos > 2048 se descartan y se
  cuentan.

**Dependencias.** R7; baseline WP2/WP10.

**Archivos/módulos.**
- `src/dsp/engine.rs`, `voice.rs`, `shared.rs`, `src/lib.rs`.
- `tests/identity_engine.rs`, `identity_bypass.rs`, `realtime_safety.rs`
  (extensión).
- `renders/v2/r8/ab_*.wav`.

**Interfaces.**

```rust
impl Engine {
    pub fn set_identity_enabled(&mut self, enabled: bool);
    pub fn identity_telemetry(&self) -> IdentityTelemetry;
}
pub struct IdentityTelemetry {
    pub stage: Stage, pub density: f32, pub freeze: bool,
    pub bypassed: bool, pub event_count: u32,
}
```

**Contrato I/O.**
- Entrada: bloques de audio, eventos MIDI, `FractureParams`, transporte.
- Salida: audio estéreo, telemetría, estado.
- RT: sin alloc/lock/IO; buffers reservados; gate en frontera de bloque;
  crossfade 10–30 ms.
- Bypass: ruta baseline exacta; CPU de identidad 0.

**Criterios de aceptación.**
1. Bypass exacto contra v0.2.1 (null test) y sin click al conmutar.
2. Con identidad activa, 16 voces, bloques 1..2048, sin NaN/Inf ni allocs.
3. Latencia 0/50 sin cambios; el scheduler no altera el PDC.
4. State round-trip de 144 valores; `preset_epoch` deja scheduler y capas
   limpias.
5. CPU de identidad dentro del presupuesto de `CPU-06`; sin picos de bloque.
6. Probe reporta 144 params y `is_instrument=true`.
7. A/B de debug reproducible con la misma semilla/MIDI/ganancia.

**Tests.**
- `identity_engine::bypass_exact`.
- `identity_engine::active_path_finite`.
- `identity_engine::block_sizes`.
- `identity_engine::preset_epoch_reset`.
- `identity_engine::state_roundtrip`.
- `identity_engine::telemetry`.
- `identity_engine::ab_reproducible`.
- `realtime_safety::identity_active_zero_alloc`.

**Integración.** R9 consume telemetría para la UI; R10 usa el A/B; WP13 no
cambia el bundle salvo versión.

**Riesgos.** `MIG-02`, `CPU-06`, `RT-01`, `RT-02`, `LAT-01`.

**Complejidad.** Alta. La integración es donde aparecen los bugs de estado,
latencia y CPU que los unit tests no ven.

**Agente sugerido.** Engine/Plugin Agent con revisión de RT.

### 12.12 R9 — UI y presets de identidad

**Objetivo.** Exponer los 11 controles sin sobrecargar la UI, validar el schema
v2 y preparar presets de identidad **sin promoverlos** hasta pasar R10.

**Alcance.**
- Página IDENTITY con cuatro grupos: GESTO (FRACTURE, EVOLUTION, VOID), TIEMPO
  (DENSITY, INSTABILITY, COLLAPSE), MATERIA (SHATTER, METALLIC, TEARING),
  GRAVEDAD (SUCTION, RESONANCE).
- Rail IDENTITY de 11 controles: FRACTURE héroe, 4 de gesto
  (FRACTURE, COLLAPSE, EVOLUTION, VOID) y 7 directos; sin duplicar. Los 6
  macros legacy quedan en ADVANCED.
- Indicador de etapa, densidad, freeze y bypass; sin visualizadores que mientan
  sobre el buffer del host.
- Schema v2, validador y presets nuevos con nombres originales; los 11 baseline
  no se editan.
- Estado `experimental` para los presets v2 hasta `V-G6`; no entran al bundle de
  fábrica antes.

**Dependencias.** R7, R8.

**Archivos/módulos.**
- `src/editor/pages.rs`, `state.rs`, `kit.rs`, `theme.rs` (solo lo necesario).
- `presets/presets_v2.json`, `presets/validate.py`, `presets/README.md`.
- `tests/ui_identity_coverage.rs`, `ui_snapshot_identity.rs`,
  `preset_schema_v2.rs`, `preset_render_v2.rs`.

**Interfaces.**
- Consume `param_map()` de 144, `IdentityTelemetry` y `IdentityParams`.
- No llama al engine; no escribe parámetros por sample.
- `IdentityPage` lee etapa/telemetría y muestra 11 controles con tooltip y
  unidad.

**Contrato I/O.**
- Entrada: snapshot de parámetros, telemetría, preset bank.
- Salida: comandos UI→audio por `CommandRing`; snapshot PNG para QA.
- Sin allocs en audio; la UI puede asignar en su hilo.

**Criterios de aceptación.**
1. Cobertura de los 144 IDs; los 11 `id_*` visibles y editables.
2. La página no supera 1280×800; no hay controles clippeados a 1000×640.
3. Un usuario encuentra FRACTURE, VOID y COLLAPSE en < 2 min (test de tareas).
4. Presets v1 intactos; presets v2 validan con `validate.py`, sin audio.
5. Los presets v2 quedan `experimental` y no se promueven antes de `V-G6`.
6. Snapshot de UI y navegación por teclado pasan.

**Tests.**
- `ui_identity_coverage::all_144`.
- `ui_identity_coverage::eleven_visible`.
- `ui_snapshot_identity::layout_1280x800`.
- `ui_identity::task_find_controls`.
- `preset_schema_v2::valid_and_tolerant`.
- `preset_render_v2::experimental_only`.
- `preset_promotion_gate::blocked_before_vg6`.

**Integración.** R10 usa los presets experimentales para el A/B; WP13 no los
empaqueta hasta la promoción.

**Riesgos.** `UI-03`, `UI-01`, `PAR-01`, `PRES-01`, `VAL-01`.

**Complejidad.** Alta. Once controles en una página es el punto más fácil de
sobrecargar.

**Agente sugerido.** UI Agent + Presets Agent con revisión de PROD.

### 12.13 R10 — QA perceptual, métricas y renders

**Objetivo.** Demostrar con el protocolo de la identidad que la ola v2 suena a
Fracture y no a glitch genérico, y producir la evidencia que autoriza (o bloquea)
la promoción de presets.

**Alcance.**
- Estímulos S1–S8: impacto C2; acorde con barrido FRACTURE 0→1→0; pulso 120 BPM;
  freeze/colapso; solo void; acorde 16 voces; mono de S2; fatiga de 30 min.
- A/B ciego contra v0.2.1 y contra un preset genérico de control; 6–10 oyentes,
  al menos 2 sin contexto; tres sistemas.
- Métricas objetivas de §9.3 de la identidad: IOI CV, densidad, gap, silencio,
  sub, inarmonicidad, crest, centro, mono, LUFS, true peak, fatiga 4–8 kHz.
- Renders v2, CSV, informe y veredicto por gate `G-SI-1`–`G-SI-6`.
- Soak de identidad y matriz de sample rates con la ruta activa.

**Dependencias.** R8, R9; harness de R0.

**Archivos/módulos.**
- `tests/identity_perceptual.rs` (harness/umbrales).
- `renders/v2/r10/` (S1–S8, presets, stems).
- `docs/temporal-fracture/evidence/r10/README.md`, `metrics.csv`,
  `ab_report.md`, `verdict.md`.
- `tests/identity_soak.rs` o extensión de `long_run.rs`.

**Interfaces.** No agrega API de producción; usa `Engine`, `IdentityTelemetry`,
presets y el harness de R0.

**Contrato I/O.**
- Entrada: renders propios, presets, MIDI, semilla, ganancia.
- Salida: WAV/CSV/JSON, informe, veredicto.
- Los WAV son artefactos QA; no se empaquetan ni se usan como samples.

**Criterios de aceptación.**
1. `G-SI-1`: S1/S2 pasan identidad ≥ 70 % y tiempo ≥ 70 %.
2. `G-SI-2`: S3 pasa no-genérico ≤ 30 % y musicalidad ≥ 50 %.
3. `G-SI-3`: S4/S5 pasan freeze y silencio ≥ 70 %.
4. `G-SI-4`: S6/S7 pasan estéreo/mono; pérdida mono ≤ 3 dB.
5. `G-SI-5`: S8 pasa fatiga ≥ 70 %; 4–8 kHz descansa.
6. `G-SI-6`: A/B global ≥ 60 % prefiere la identidad nueva.
7. Métricas objetivas dentro de §9.3; cero rechazos de §9.6.
8. Soak activo sin NaN/Inf/denormals; sample rates 44,1/48/96/192 sin crash.

**Tests.**
- `identity_perceptual::g_si_1_identity_time`.
- `identity_perceptual::g_si_2_nongeneric_musicality`.
- `identity_perceptual::g_si_3_freeze_silence`.
- `identity_perceptual::g_si_4_stereo_mono`.
- `identity_perceptual::g_si_5_fatigue`.
- `identity_perceptual::g_si_6_preference`.
- `identity_perceptual::objective_thresholds`.
- `identity_soak::ten_minutes_active`.

**Integración.** R10 es el único gate que autoriza a R9 a promover presets y a
WP13 a empaquetar la identidad. Sin `V-G6`, la ola v2 queda como feature
experimental.

**Riesgos.** `VAL-01`, `IDN-01`, `IDN-02`, `IDN-03`, `PROD-04`, `PROD-05`.

**Complejidad.** Alta. Depende de oyentes, de la varianza de medición y de la
fatiga; no se reemplaza con tests numéricos.

**Agente sugerido.** QA/Perceptual Agent con PROD y DSP como reviewers.

### 12.14 Matriz de paralelización

#### 12.14.1 Olas de ejecución

| Ola | Trabajo | Regla |
| --- | --- | --- |
| **V0** | R0 | Serial. Sin baseline y protocolo no se toca DSP. |
| **V1** | R1 | Serial. Sin 144 IDs y bypass exacto no se agregan capas. |
| **V2** | R2 | Serial. `texture_core` congela `EventSpec`/`LayerFrame`. |
| **V3** | R3, R4, R5, R6 | Paralelo de 3 DSP máximo; R6 espera el contrato de destino de R4. |
| **V4** | R7 | Serial. Consume las cinco capas y el contrato. |
| **V5** | R8 | Serial. Integración y bypass runtime. |
| **V6** | R9 | Paralelo con R10a (harness), pero no promueve presets. |
| **V7** | R10 | Serial. Cierra `V-G6`. |

#### 12.14.2 Matriz de dependencias

| R | Depende de | Puede empezar cuando | Paraleliza con | Archivos compartidos |
| --- | --- | --- | --- | --- |
| R0 | Fase A | Ya | — | `renders/`, `evidence/` |
| R1 | R0 | Protocolo aprobado | R0 (cierre) | `params.rs`, `presets.rs` |
| R2 | R1 | 144/bypass congelados | — | `dsp/identity/mod.rs`, `texture_core.rs` |
| R3 | R2 | `texture_core` congelado | R4, R5, R6 | `tearing.rs` |
| R4 | R2 | `texture_core` congelado | R3, R5, R6 | `suction.rs` |
| R5 | R2 | `texture_core` congelado | R3, R4, R6 | `disintegration.rs` |
| R6 | R2, R4 | Contrato de destino C→E | R3, R5 | `impact_void.rs`, `ducking.rs` |
| R7 | R2–R6 | Las cinco capas pasan su gate | R8a (stub) | `stage.rs`, `scheduler.rs`, `controls.rs` |
| R8 | R7 | Etapas/controles congelados | R9a (shell) | `engine.rs`, `voice.rs`, `lib.rs` |
| R9 | R7, R8 | Telemetría estable | R10a (harness) | `editor/`, `presets/` |
| R10 | R8, R9 | Ruta activa y presets experimentales | — | `tests/`, `renders/v2/` |

#### 12.14.3 Reglas de concurrencia

- Máximo 4 agentes simultáneos: 3 DSP + 1 UI/QA, o 2 DSP + 1 UI + 1 QA.
- `texture_core.rs`, `stage.rs`, `scheduler.rs`, `params.rs`, `engine.rs` y
  `voice.rs` tienen dueño único; los demás piden cambio, no editan.
- R3–R6 no comparten archivo; comparten `texture_core` y `EventSpec`.
- R8 y R9 pueden solaparse solo en la shell de UI; R9 no promueve presets hasta
  R10.
- Un R no empieza “casi listo”: espera el gate de su dependencia.
- La integración se hace contra `tf/v2-integration`, no contra `main`.

#### 12.14.4 Ramas y worktrees

```text
main
 └── tf/v2-integration
      ├── tf/r00-research-ab
      ├── tf/r01-contract-144
      ├── tf/r02-texture-shatter
      ├── tf/r03-tearing
      ├── tf/r04-suction
      ├── tf/r05-disintegration
      ├── tf/r06-impact-void
      ├── tf/r07-choreography
      ├── tf/r08-integration
      ├── tf/r09-ui-presets
      └── tf/r10-perceptual-qa
```

Cada rama cita `Rn` y el WP baseline que toca. `tf/v2-integration` se actualiza
desde `main` al inicio de cada gate; no se mergea `main` dentro de una rama de R.
Los WAV/CSV de evidencia van en `renders/v2/` o `evidence/rN/`, no en el bundle.

#### 12.14.5 Propiedad de archivos v2

| Archivo/zona | Dueño | Otros |
| --- | --- | --- |
| `src/dsp/identity/mod.rs`, `types.rs`, `texture_core.rs`, `events.rs` | R2 | R3–R7 piden hooks; no editan |
| `src/dsp/identity/shatter.rs` | R2 | — |
| `src/dsp/identity/tearing.rs` | R3 | R2 solo stub |
| `src/dsp/identity/suction.rs` | R4 | R2 solo stub |
| `src/dsp/identity/disintegration.rs` | R5 | R2 solo stub |
| `src/dsp/identity/impact_void.rs`, `ducking.rs` | R6 | R2 solo stub |
| `src/dsp/identity/stage.rs`, `scheduler.rs`, `controls.rs`, `choreography.rs` | R7 | R2–R6 no editan |
| `src/dsp/engine.rs`, `voice.rs`, `shared.rs`, `src/lib.rs` | R8 | R2–R7 piden hooks |
| `src/params.rs`, `src/presets.rs` | R1 | R7/R9 consumen; no editan sin PR |
| `src/editor/**`, `src/theme.rs` | R9 | R8 solo monta el editor |
| `presets/presets_v2.json`, `presets/validate.py` | R9 | R1 deja schema/validador |
| `tests/identity_*.rs`, `renders/v2/**` | R de la capa | R10 consolida |
| `docs/temporal-fracture/evidence/rN/**` | R de la capa | R10 revisa |
| `plugins/klyntone-noctyra/**` | Nadie | Prohibido editar |
| `plugins/klyntone-plugin-common/**` | Nadie | Solo lectura |

### 12.15 Gates e hitos de la ola v2

| Gate | Hito | Entrada | Criterio de salida | Si falla |
| --- | --- | --- | --- | --- |
| `V-G0` | `V-M0` Research/baseline | R0 | S1–S8 + 11 presets baseline reproducibles; protocolo ciego y rúbrica aprobados; sin audio de terceros | No empezar R1; arreglar harness/protocolo |
| `V-G1` | `V-M1` Contrato/bypass | R1 | 144 IDs; defaults; null test ≤ −120 dBFS; v1 intacto; state round-trip; probe 144 | No empezar capas; corregir contrato/bypass |
| `V-G2` | `V-M2` Textura/Shatter | R2 | IOI CV 0,25–0,70; densidad 6–18; variación por evento; high-mid; CPU; bypass 0 | No empezar R3–R6; corregir A |
| `V-G3` | `V-M3` Cuatro capas | R3–R6 | Inharmonicidad > 0,35; sub drop ≥ 20 %; freeze ≠ reverb; silencio 5–30 %; ducking; mono | Replanificar la capa que falla; no pasar a R7 |
| `V-G4` | `V-M4` Choreography/11 | R7 | 5 etapas/histéresis; 11 controles audibles; no Void→Instability; freeze recovery; bypass | No integrar; simplificar etapas/controles |
| `V-G5` | `V-M5` Integración/UI | R8, R9 | Bypass exacto; 16 voces; state; probe; UI 144; presets experimentales; sin promoción | No promover; recortar UI o integración |
| `V-G6` | `V-M6` Perceptual | R10 | `G-SI-1`–`G-SI-6`; fatiga 30 min; mono; soak; sample rates | No promover presets ni release de identidad; repetir protocolo |

**Regla de promoción.** Un preset v2 solo deja `experimental` si `V-G6` pasa
completo. La promoción exige: identidad ≥ 70 %, tiempo ≥ 70 %, no-genérico
≤ 30 %, preferencia ≥ 60 %, fatiga ≥ 70 %, métricas objetivas dentro de §9.3,
mono ≤ 3 dB de pérdida y aprobación de PROD/QA. Si falla un solo criterio, el
preset queda experimental o se descarta; no se “compensa” con loudness.

### 12.16 Protocolo perceptual y A/B contra v0.2.1

- **Estímulos:** S1–S8 de `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §9.1.
- **Baseline:** bundle v0.2.1, mismos presets, misma semilla, mismo MIDI y misma
  ganancia de comparación; no se normaliza a mano entre versiones.
- **Ciego:** carpetas A/B aleatorizadas por oyente; el oyente no sabe qué
  versión ni qué capa se cambió; descripción libre antes de la rúbrica.
- **Oyentes:** mínimo 6, ideal 10; al menos 2 sin contexto de sound design.
- **Sistemas:** monitoreo cercano, campo lejano y auriculares.
- **Métricas:** las de §9.3; se miden por etapa, no solo el todo.
- **Rechazo:** cualquiera de §9.6 (solo “ruido/glitch”, grilla 1/16, sin sub,
  sin silencio, bitcrusher, densidad constante, gesto inmóvil, mono hundido,
  fatiga antes de 10 min).
- **Evidencia:** comando, commit, máquina, semilla, WAV/CSV y veredicto por gate.

### 12.17 Trazabilidad Fase B

| Requisito | Fuente | R | Test/evidencia |
| --- | --- | --- | --- |
| 5 capas A–E | Sonic identity §2 | R2–R6 | `identity_shatter`, `identity_tearing`, `identity_suction`, `identity_disintegration`, `identity_impact_void` |
| 5 etapas e histéresis | Sonic identity §5 | R7 | `identity_stage` |
| Scheduler C0–C4 | Sonic identity §6 | R2, R7 | `identity_scheduler`, `ioi_distribution` |
| 11 controles | Sonic identity §7 | R1, R7, R9 | `parameter_contract_v2`, `identity_controls`, `ui_identity_coverage` |
| 144 IDs | Sonic identity §7.15 | R1 | `parameter_contract_v2`, probe |
| Bypass `id_fracture=0` | Sonic identity §8.4 | R1, R8 | `identity_bypass_null` |
| Protocolo A/B | Sonic identity §9 | R0, R10 | `identity_perceptual`, `ab_report.md` |
| Promoción de presets | Sonic identity §9.5 | R9, R10 | `preset_promotion_gate` |
| Recetas de capas | Sound design reference §2–§6 | R2–R6 | renders por capa + escucha |
| Curvas de controles | Sound design reference §7 | R7 | `identity_controls` |
| Presets de identidad | Sound design reference §8 | R9 | `preset_render_v2` |

### 12.18 Definition of done de la ola v2

- [ ] 144 IDs únicos, append-only; 133 baseline sin cambios.
- [ ] `id_fracture = 0` y defaults = ruta v0.2.1 (null test ≤ −120 dBFS).
- [ ] v1 presets cargan sin cambios; schema v2 tolerante; migración explícita.
- [ ] `texture_core` sin allocs, determinista, con presupuesto de eventos.
- [ ] Shatter con IOI CV 0,25–0,70, densidad 6–18, sin machine-gun.
- [ ] Tearing inarmónico > 0,35, sin bitcrush, mono seguro.
- [ ] Suction con sub drop ≥ 20 %, width 1→0,05, destino E.
- [ ] Disintegration freeze ≠ reverb, con recuperación y grain rate.
- [ ] Impact/Void con silencio 5–30 %, ducking ≥ 12 dB, reverb duckeada.
- [ ] 5 etapas con histéresis/dwell/crossfade; no Void→Instability.
- [ ] 11 controles audibles y mapeados; sin zipper.
- [ ] Integración con 16 voces, bloques 1..2048, sin NaN/allocs.
- [ ] UI IDENTITY sin sobrecarga; cobertura 144; snapshot.
- [ ] Presets v2 experimentales; ninguno promovido antes de `V-G6`.
- [ ] `G-SI-1`–`G-SI-6` aprobados; fatiga/mono/soak/sample rates.
- [ ] CI verde; documentación de R0–R10 actualizada.

### 12.19 Orden recomendado y qué no hacer

**Orden:** R0 → R1 → R2 → (R3, R4, R5, R6) → R7 → R8 → R9 → R10.

Justificación: sin baseline perceptual no se puede juzgar; sin contrato/bypass no
se puede integrar; sin `texture_core` las capas divergen; sin las cinco capas la
choreography no tiene material; sin integración la UI miente; sin protocolo
perceptual no hay promoción.

**No hacer en la ola v2:**

- No reutilizar `macro_fracture`, `macro_resonance` ni `macro_collapse` para los
  `id_*`; no renombrar IDs baseline.
- No promover presets antes de `V-G6`; no editar los 11 presets v1.
- No construir la página IDENTITY antes de que R7 congele los 11 controles.
- No agregar una sexta capa, un segundo scheduler ni páginas nuevas.
- No usar samples, IRs, audio de la referencia ni “inspired by” en metadata.
- No compensar un fallo perceptual con más reverb, más densidad o más loudness.
- No aceptar “después lo vemos” en CPU, bypass, IOI o fatiga.

### 12.20 Riesgos de ejecución de la ola v2

| ID | Riesgo | R | Owner | Respuesta |
| --- | --- | --- | --- | --- |
| `IDN-01` | Suena a glitch genérico | R2–R7, R10 | PROD/DSP | A/B ciego; variación; una capa domina; recortar capas |
| `IDN-02` | Stutter predecible | R2, R7 | DSP | C1–C4 desfasados; log-normal; refractory; densidad no constante |
| `IDN-03` | Capas desbalanceadas | R2–R7 | DSP/PROD | Matriz de presencia; ducking; high-mid con descanso |
| `CPU-06` | CPU de la ola v2 | R2–R8, R10 | RT | Presupuesto de eventos; capas apagables; quality; 12 voces |
| `MIG-01` | 144 IDs/migración | R1, R8 | ARQ | Append-only; golden; schema v2; migrador explícito |
| `MIG-02` | Bypass no exacto | R1, R8 | DSP/ARQ | Ruta baseline; null test; crossfade; bypass estático |
| `REF-01` | Referencia creativa se cuela | R0, R9 | LEGAL/PROD | Sin samples; nombres originales; revisión legal |
| `VAL-01` | Validación perceptual no concluyente | R0, R10 | PROD | Protocolo ciego; 6–10 oyentes; baseline; métricas |
| `UI-03` | UI sobrecargada | R9 | UI | Rail 11; 4 grupos; legacy drawer; test de tareas |

El registro completo, triggers, contingencias y top 10 viven en
`TEMPORAL_FRACTURE_RISKS.md` §1.5, §6 y §7.

---

**Fin de la Fase B.** La ola v2 no se declara terminada por compilar ni por
pasar tests unitarios: se declara terminada cuando `V-G6` pasa y el informe
perceptual autoriza la promoción. Hasta entonces, la identidad es experimental y
el baseline v0.2.1 sigue siendo el comportamiento de referencia.
