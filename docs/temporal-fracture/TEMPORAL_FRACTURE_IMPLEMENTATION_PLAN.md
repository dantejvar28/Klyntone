# Fracture — Plan de implementación

**Producto:** Klyntone Fracture  
**Documento fuente:** `docs/temporal-fracture/TEMPORAL_FRACTURE_ARCHITECTURE.md`  
**Estado:** plan de ejecución multiagente, previo a código  
**Versión de parámetros:** 1 (133 IDs estables)  
**Schema de presets:** `klyntone.fracture.presets` v1  
**Baseline del repo:** `main` @ `814f645`  
**Fecha:** 2026-12-04

---

## 0. Control del documento

### 0.1 Propósito

Este plan convierte la arquitectura de Fracture en trabajo ejecutable:
work packages, dependencias, interfaces que deben congelarse, milestones,
complejidad para agentes, estrategia de ramas y criterios de aceptación. No
implementa código ni modifica archivos existentes. El único entregable de esta
fase es este documento.

La arquitectura sigue siendo la fuente de verdad funcional. Este plan no
reinterpreta el producto: lo secuencia para que un conjunto de agentes no se
bloquee, no duplique trabajo y no rompa el contrato de parámetros.

### 0.2 Restricciones no negociables

Estas restricciones aplican a todos los WPs y a todas las revisiones:

| Restricción | Consecuencia ejecutable |
| --- | --- |
| **133 parámetros exactos** | Ningún WP puede agregar, quitar o renombrar IDs. El conteo por grupo es 21 + 15 + 14 + 13 + 9 + 18 + 15 + 17 + 11 = 133. El test `parameter_contract.rs` es bloqueante. |
| **Sin samples** | No hay WAV/SFZ/SF2/grabaciones en runtime ni en presets. `presets/validate.py` falla si aparece un archivo de audio. |
| **Sin audio input** | `main_input_channels = None`; una salida estéreo. No hay sidechain, aux, multi-out ni entrada de audio. |
| **Sin slicing/granular externo** | El freeze y los delays son DSP interno sobre la señal sintetizada. No se granula ni se estira audio importado. |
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

### 0.4 Convenciones de complejidad

- Cada WP declara **complejidad para agentes**: **Alta**, **Media** o **Baja**.
  Mide cuánta incertidumbre, superficie de contrato y verificación requiere, no
  cuánto tarda.
- La complejidad no se traduce en duración: este plan no cuantifica tiempo ni
  esfuerzo.
- Cada WP declara **dependencias** y **paralelización**: qué debe estar congelado
  antes de empezar y con qué otros WPs puede correr a la vez.
- El avance se mide por **gates y evidencia** (§1.6, §4, §7), no por antigüedad
  del trabajo.
- Un WP no se considera terminado por "compila": se considera terminado por su
  checklist de §7.
- La máquina de referencia para CPU es x86_64, 8 núcleos, 3.5 GHz, Rust
  release, 48 kHz, como §13 de la arquitectura.

### 0.5 Estado de ejecución de v0.2.1

La ejecución real se registra en
`docs/temporal-fracture/TEMPORAL_FRACTURE_STATUS.md`. Resumen:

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

---

## 1. Estrategia de ejecución y estado actual

### 1.1 Principios de ejecución

1. **Contrato antes que sonido, sonido antes que UI, UI antes que packaging.**
   El orden evita rehacer 133 parámetros, páginas y presets.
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
   visualizadores sofisticados quedan fuera del camino crítico.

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
  manifiesto de 133 IDs no está congelado.
- **Gate de audio (M2):** cada motor debe producir audio no silencioso, sin
  NaN, con test unitario y un render de referencia.
- **Gate de identidad (M3):** el colapso debe sonar a colapso, no a reverb
  genérica; se decide con A/B y presets extremos.
- **Gate de producto (M4):** probe, estado, UI y 10 presets funcionando juntos.
- **Gate de release (M5):** métricas de §13, soak de 10 minutos, packaging y
  CI verde.

---

## 2. Grafo de work packages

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
| Work packages/critical path | §14 | Este plan | §2, §3, §4 |
| Riesgos/decisiones abiertas | §15 | Este plan | §10 |
| Enums/divisiones/materiales | Apéndices A | WP1, WP7, WP8, WP12 | `parameter_contract`, `modulation`, `collapse` |
| Comandos de validación | Apéndice B | WP13, WP14 | §11 de este plan |

---

## 10. Riesgos de ejecución y mitigaciones

### 10.1 Registro de riesgos

| # | Riesgo | P | Impacto | Señal temprana | Mitigación | Dueño |
| --- | --- | --- | --- | --- | --- | --- |
| R1 | El banco modal de 16 modos no entra en CPU | M | Alto | 16 voces/2× >70 % en M2 | Prototipo 4/8/16; `quality`; `resonator_modes`; decidir 8 por defecto | WP4/WP14 |
| R2 | El colapso suena a reverb rara | M | Alto | A/B de M3 no convence | Prototipo acotado de freeze/difusión/pitch drift; presets extremos; decisión en G3 | WP8 |
| R3 | 16 voces/2× no son viables | M | Alto | Benchmark M3/M4 | Bajar a 12 voces u 8 modos; `voice_count`/`quality`; documentar | Líder |
| R4 | Wavefold/fracture aliasa | M | Medio | `alias` > umbral | 2×/4×, ADAA, límite de fold | WP3 |
| R5 | `klyntone-synth-core` diverge de NOCTYRA | B | Medio | Tests de primitivas distintos | Copia con tests; no tocar NOCTYRA; comparar métricas | WP0 |
| R6 | Presets con loudness inconsistente | M | Medio | Saltos al cambiar preset en M4 | Peak/RMS/LUFS; normalizar `master_gain`; limiter | WP12 |
| R7 | UI de 8 páginas demasiado densa | A | Medio | Snapshot/feedback de M4 | Macros fijos; Advanced colapsado; recortar visualizadores | WP11 |
| R8 | Scanner clasifica como efecto | B | Bajo | Probe `is_instrument=false` | Agregar `"fracture"` a `INSTRUMENT_HINTS` + test | WP13 |
| R9 | CLAP no se puede probar | M | Bajo | Probe CLAP falla | No incluir en packaging; feature opcional | WP10/WP13 |
| R10 | Host no manda transporte | M | Medio | Sync no avanza en probe | Fallback 120 BPM; free-run; UI ámbar | WP7 |
| R11 | Zipper por automatización por bloque | M | Medio | `clicks` >0.05 | Smoothing 12–30 ms; tests de macro/cutoff | WP2/WP14 |
| R12 | Freeze deja el instrumento trabado | B | Medio | Usuario no puede salir | Toggle, amount, panic, reset de preset | WP8 |
| R13 | Conflictos de merge entre agentes | A | Medio | PRs tocando los mismos archivos | Worktrees; dueño único; PRs pequeños | Líder |
| R14 | CI lento o flaky | A | Bajo | Jobs >30 min | Cache; tests release solo en plugin; nightly soak | WP0/WP14 |
| R15 | AppImage no disponible | M | Bajo | `appimagetool` ausente | VST3/PKGBUILD son gate; AppDir fallback | WP13 |
| R16 | Tests de alias/perf frágiles | M | Medio | Resultados distintos por máquina | Local baseline; tolerancias; método documentado | WP14 |
| R17 | Scope creep (user presets, CLAP, VST2) | M | Medio | PRs fuera de alcance | Rechazar en review; v1 congelado | Líder |
| R18 | Dependencia de samples por accidente | B | Alto | `hound`/`sfizz` en Cargo | Regla de review; `cargo tree`; `validate.py` | WP0/WP12 |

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

- Si **R1/R3** se materializan, se reduce `voice_count`/`resonator_modes` antes
  de tocar la UI; el contrato de 133 IDs no cambia.
- Si **R2** se materializa, se congela el alcance del colapso en una versión
  "freeze + difusión + pulso" y se posponen pitch quantize/blur avanzados a
  v0.2, sin romper IDs.
- Si **R7** se materializa, se recortan visualizadores decorativos; las 8
  páginas y la cobertura de parámetros quedan.
- Si **R13** se materializa, se serializan los WPs que comparten archivo y sube
  la complejidad del frente de integración; no se agregan agentes sobre el mismo
  archivo.
- Si **R14/R16** se materializan, los benchmarks pasan a nightly y el gate de
  release usa la máquina de referencia local.
- Si **R15** se materializa, el AppImage se entrega como script documentado y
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
| **Total** | **133** | §7 |

Cualquier PR que cambie esta tabla requiere aprobación explícita del líder y un
bump de schema; no se acepta como parte de un WP normal.
