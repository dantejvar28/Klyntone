# Fracture — Plan de pruebas: Cinematic Temporal Distortion

| Campo | Valor |
| --- | --- |
| Documento | Plan de pruebas de Fracture |
| Versión | 2.0 |
| Fecha | 2026-12-06 |
| Estado | Implementado en el árbol hasta R9; suite release y renders aislados ejecutados; R10 perceptual y empaquetado pendientes |
| Alcance | `plugins/klyntone-synth-core`, `plugins/klyntone-fracture`, scheduler y capas A–E, host/probe, presets, UI |
| Fuente primaria | `docs/temporal-fracture/TEMPORAL_FRACTURE_SONIC_IDENTITY.md`, `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md`, `TEMPORAL_FRACTURE_ARCHITECTURE.md` §2.8, §7, §8, §9, §13, §14 y Apéndice B |
| Contrato | Exactamente **144 IDs** = 133 existentes + 11 `id_*`; schema de presets v2 |
| Referencias de infraestructura | `plugins/klyntone-noctyra/tests/preset_render.rs`, `plugins/klyntone-noctyra/tests/render_presets.rs`, `crates/klyntone-plugin/tests/`, `crates/klyntone-plugin/src/bin/klyntone-vst3-probe.rs` |

Este documento define **qué se prueba, con qué estímulo, con qué umbral y en qué
gate**. No contiene implementación de tests ni modifica código existente. Los
umbrales marcados **[ARQ]** provienen de la arquitectura; los marcados
**[PROP]** son propuestas a calibrar en WP10/WP12/WP13 y deben registrarse en el
README del plugin cuando se fijen. Los umbrales marcados **[ID]** provienen de
la identidad y del sound design reference.

## Estado de ejecución

La identidad Cinematic Temporal Distortion está **implementada en el árbol de
trabajo**. La suite release y los renders aislados R1–R6 ya se ejecutaron; los
gates perceptuales y el empaquetado siguen abiertos. La evidencia de v0.2.1
sigue en `docs/temporal-fracture/TEMPORAL_FRACTURE_STATUS.md` y se usa como
baseline de comparación.

Evidencia ejecutada en esta pasada:

- suite release: **229 tests pasan, 0 fallan, 8 QA ignorados**;
- `identity_contract`: 7/7; `preset_schema`: 13/13; `preset_render`: 3/3;
  `ui_parameter_coverage`: 3/3; `preset_cycles`: 1/1;
- renders aislados R1–R6: 6 WAV de 6 s, waveform y espectrogramas revisados;
- loudness de los 10 presets: **0,8 LU** de spread, −18,0..−17,2 LUFS;
- CPU de identidad: **63,6 %** de un núcleo (16 voces, 2×, 8 modos), vs. 58,3 %
  en bypass;
- `cargo fmt --check` y `clippy --all-targets -D warnings`: limpios.

La validación A/B real, la fatiga, la escucha en monitores/auriculares y el
host/DAW siguen pendientes y no se reclaman como aprobados.

| Baseline v0.2.1 | Casos | Resultado |
| --- | --- | --- |
| `parameter_contract` | 20 | 133 IDs, grupos, tipos, rangos, defaults y golden |
| `voice_allocation`, `engine_smoke`, `block_split`, `latency`, `event_mapping` | 37 | Voces/MPE, bloques 1..2048, latencia 0/50, eventos y telemetría |
| `preset_schema`, `preset_render` | 16 | 11 presets, 133 IDs, render 4 s con headroom |
| `sample_rate_matrix` | 16 combinaciones | 44.1/48/96/192 kHz × 1/64/512/2048, finito y no silencioso |
| `preset_cycles` | 100 ciclos | Sin NaN, sin voz colgada, 0 allocaciones |
| `loudness_mono` | 10 WAV | LUFS/true peak/correlación/fold mono |
| `long_run` | 30 s y 600 s | Soak de 10 minutos ejecutado sin NaN/clipping |
| `performance` | 12 escenarios | CPU por escenario en APU de 4 núcleos |
| `render_presets` | 10 WAV | Renders QA 48 kHz/16-bit |
| `ui_*` | 26 | Cobertura 133, layout, interacción, tema y snapshots |

Gates v0.2.1: G0 cumplido; G1 validado localmente; G2 cubierto salvo
fuzz/property; G3 parcial. La identidad v2 agrega los gates **G-ID-1..6** de
§6.5 y **G-I1..G-I4** de §9.3; ninguno se considera cumplido hasta ejecutar la
suite nueva.

---

## 0. Convenciones

### 0.1 Identificadores

Cada caso recibe un ID estable con el formato `NIVEL-MOTOR-NN`:

| Prefijo | Nivel |
| --- | --- |
| `U` | Unitario, dentro del crate que posee el módulo |
| `I` | Integración entre módulos del engine |
| `R` | Render offline / regresión de audio |
| `H` | Host, bundle y probe |
| `UI` | UI headless |
| `P` | Performance |
| `L` | Long-run / soak |
| `F` | Fuzz / property |

El nombre Rust del test debe describir la propiedad, no el número: por ejemplo
`U-DF-03_polyblep_saw_alias_2x_4x`. El ID va en el nombre o en un comentario
`// case: U-DF-03` para que el reporte de CI sea trazable.

### 0.2 Regla de determinismo

Todo test de audio debe fijar:

- `rng_seed` explícito;
- `voice_seed`/`stream_seed` explícitos para el scheduler C1–C4;
- `TransportSnapshot` explícito (tempo, posición, playing);
- `sample_rate`, `max_block_frames` y `oversample`;
- secuencia de eventos con `timing` en samples;
- etapa inicial (`stage_hint`), `id_*` y `layers` A–E explícitos;
- `FractureParams` construido desde defaults + overrides, nunca desde estado
  global.

La comparación bit-exacta solo es válida en la misma máquina y build. Entre
máquinas se usan tolerancias (cents, dB, %, samples) descritas abajo. El
scheduler debe producir los mismos onsets con bloques de 1, 32, 512 y 2048
frames; si cambia con el block size, el test falla.

### 0.3 Niveles de bloqueo

| Nivel | Significado |
| --- | --- |
| **B0** | Bloquea PR; se corre en cada push |
| **B1** | Bloquea merge/nightly; puede ser lento |
| **B2** | Bloquea release; requiere hardware, host real o escucha |
| **B3** | Informativo; tendencia, no bloquea |

---

## 1. Estrategia por niveles

| Nivel | Objetivo | Dónde vive | Cuándo corre | Herramienta | Gate |
| --- | --- | --- | --- | --- | --- |
| **Unit** | Primitivas DSP aisladas: pitch, PolyBLEP, SVF, ADSR, RNG, noise, one-pole, decimador. | `klyntone-synth-core/src/*` con `#[cfg(test)]`; `tests/dsp_primitives.rs`. | Cada push. | `cargo test --release` | B0 |
| **Integration** | Motores conectados: voice, manager, modulation, collapse, chain, params snapshot, eventos. | `plugins/klyntone-fracture/tests/*.rs`. | Cada push. | `cargo test --release` | B0 |
| **Offline render** | Audio real durante 2–15 s: NaN, clipping, silencio, DC, clicks, presets, WAV de escucha. | `tests/preset_render.rs`, `tests/render_presets.rs`, `tests/audio_quality.rs`. | PR (corto) y nightly/manual (WAV). | Render del `Engine` + WAV 16-bit. | B0/B1 |
| **Identity** | Scheduler irregular, capas A–E, tearing, succión, desintegración, void, collapse, waveform/espectrograma. | `tests/identity_*.rs`, `tests/visual_analysis.rs`. | PR (smoke) y nightly (completo). | Render del `Engine` + análisis FFT/onset/descriptor. | B0/B1 |
| **Perceptual A/B** | Identidad, tiempo, capas, no-genérico, preferencia, fatiga. | Protocolo manual §5.4 + `tests/perceptual_ab.rs` (asistido). | Release y hitos de identidad. | Escucha ciega + rúbrica. | B2/B3 |
| **Host/plugin** | Bundle VST3: metadata, 144 params, estado, latencia, render a través del host, scanner. | `crates/klyntone-plugin` + probe + `tests/host_smoke.rs`. | Nightly y release. | `klyntone-vst3-probe`, `vst3-host`, `PluginScanner`. | B1/B2 |
| **UI headless** | Canvas 1280×800, 8 páginas, accesibilidad, navegación, snapshots. | `tests/ui_snapshot.rs`, `theme::contrast_ratio`. | PR (smoke) y nightly (snapshot). | `egui` headless + Xvfb/software renderer. | B0/B1 |
| **Performance** | CPU por voz, 16 voces, oversampling, memoria, latencia. | `tests/performance.rs` (`#[ignore]`). | Nightly en máquina de referencia. | `Instant` por bloque, 3 pasadas, mediana. | B1/B2 |
| **Long-run** | 10 min de estabilidad, 100 ciclos de preset, memoria acotada. | `tests/long_run.rs` (`#[ignore]`). | Nightly programado / release. | Render continuo + RSS/allocation counter. | B2 |
| **Fuzz/property** | Entradas arbitrarias: params, eventos, JSON de presets, estados extremos. | `tests/fuzz_properties.rs`, `fuzz/fuzz_targets/*`. | Nightly y antes de release. | `proptest`, `cargo-fuzz`. | B1/B2 |

### 1.1 Pirámide y costo

- La base son tests unitarios rápidos (< 30 s en total) que no renderizan audio
  largo.
- La integración renderiza bloques de 1–5 s y valida invariantes de estado.
- El render offline de 4 s por preset y los WAV de 15 s quedan fuera del PR
  normal: se marcan `#[ignore]` y se ejecutan con `--ignored`.
- Performance y soak nunca bloquean un PR en runners compartidos; corren en
  self-hosted o en la máquina de referencia.

### 1.2 Qué no se prueba en CI

- Latencia real de ida y vuelta con interfaz de audio.
- Interacción con DAWs reales (Reaper, Ardour, Bitwig, Cubase).
- Editor nativo dentro de un host con ventana X11/Wayland.
- Controladores MPE físicos.
- Percepción de "cinematográfico", "colapso" o "material" (requiere escucha).

Estos casos se cubren en la matriz manual de release (§9.4) y se listan como
riesgos en §10.

---

## 2. Estructura de archivos y comandos

### 2.1 Árbol propuesto

```text
plugins/klyntone-synth-core/
├── src/
│   ├── oscillator.rs        # #[cfg(test)] pitch, PolyBLEP, waveform bounds
│   ├── filter.rs            # #[cfg(test)] TptSvf, Q max, cutoff clamp
│   ├── envelope.rs          # #[cfg(test)] ADSR timing
│   ├── rng.rs               # #[cfg(test)] XorShift32 vectors
│   ├── noise.rs             # #[cfg(test)] white/pink spectrum
│   ├── onepole.rs
│   └── decimator.rs
└── tests/
    ├── dsp_primitives.rs    # conformidad de primitivas
    └── golden_vectors.rs    # vectores congelados de RNG/decimador

plugins/klyntone-fracture/
├── src/
│   ├── params.rs            # #[cfg(test)] defaults, enums, snapshot
│   ├── presets.rs           # #[cfg(test)] schema, parse_bank
│   ├── voice.rs
│   ├── voice_manager.rs
│   ├── engine.rs
│   ├── mod_matrix.rs
│   └── dsp/
│       ├── digital_fracture.rs
│       ├── cinematic_resonance.rs
│       ├── cosmic_atmosphere.rs
│       ├── procedural_transient.rs
│       ├── temporal_modulation.rs
│       ├── temporal_collapse.rs
│       └── chain.rs
├── tests/
│   ├── parameter_contract.rs
│   ├── voice_allocation.rs
│   ├── dsp_units.rs
│   ├── musical_midi.rs
│   ├── temporal_sync.rs
│   ├── audio_quality.rs
│   ├── sample_rate_matrix.rs
│   ├── realtime_safety.rs
│   ├── state_roundtrip.rs
│   ├── preset_render.rs
│   ├── identity_scheduler.rs    # IOI, gaps, silencio, phase reset/lock
│   ├── identity_layers.rs       # A–E, ducking, suma, máscara
│   ├── spectral_tearing.rs      # inarmonicidad, pitch, anti-bitcrush
│   ├── suction_sub.rs           # sub drop, width, mono
│   ├── disintegration.rs        # freeze/grano/flux/entropía
│   ├── void_silence.rs          # ratio, hold, ducking, bloom
│   ├── collapse_identity.rs     # freeze, centro, recuperación
│   ├── visual_analysis.rs       # waveform/spectrograma
│   ├── perceptual_ab.rs         # asistencia al protocolo ciego
│   ├── loudness_mono.rs
│   ├── render_presets.rs        # #[ignore] WAV de escucha
│   ├── render_identity.rs       # #[ignore] renders R1–R6
│   ├── performance.rs           # #[ignore]
│   ├── long_run.rs              # #[ignore]
│   ├── ui_snapshot.rs           # #[ignore]
│   └── fuzz_properties.rs
├── tests/data/
│   ├── params_v2.txt            # golden: 144 IDs, tipo, rango, default
│   ├── presets_golden_v2.json   # golden: 10 presets resueltos
│   ├── identity_golden.json     # golden: onsets/IOI por seed
│   └── metrics_baseline.json
├── presets/
│   ├── presets.json
│   └── validate.py
├── renders/
│   └── README.md            # tabla de WAV, gesto y métricas
└── fuzz/
    ├── Cargo.toml
    └── fuzz_targets/
        ├── fuzz_preset_parse.rs
        ├── fuzz_params_effective.rs
        └── fuzz_event_stream.rs
```

### 2.2 Comandos canónicos

Cada plugin es un workspace independiente (`[workspace]` en su `Cargo.toml`),
igual que NOCTYRA. Por eso los comandos se ejecutan desde el directorio del
plugin, no con `cargo test -p` desde la raíz.

```bash
# Core DSP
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

# Un archivo de test concreto
cargo test --release --test parameter_contract
cargo test --release --test dsp_units -- --nocapture
cargo test --release --test sample_rate_matrix -- --nocapture
cargo test --release --test realtime_safety -- --test-threads=1
cargo test --release --test musical_midi

# Identidad Cinematic Temporal Distortion
cargo test --release --test identity_scheduler -- --nocapture
cargo test --release --test identity_layers -- --nocapture
cargo test --release --test spectral_tearing -- --nocapture
cargo test --release --test suction_sub -- --nocapture
cargo test --release --test disintegration -- --nocapture
cargo test --release --test void_silence -- --nocapture
cargo test --release --test collapse_identity -- --nocapture

# Tests lentos, explícitamente ignorados por defecto
cargo test --release --test preset_render
cargo test --release --test render_presets -- --ignored --nocapture
cargo test --release --test render_identity -- --ignored --nocapture
cargo test --release --test visual_analysis -- --ignored --nocapture
cargo test --release --test perceptual_ab -- --ignored --nocapture
cargo test --release --test performance -- --ignored --nocapture --test-threads=1
cargo test --release --test long_run -- --ignored --nocapture --test-threads=1
cargo test --release --test ui_snapshot -- --ignored --nocapture

# UI headless en CI sin display
xvfb-run -a cargo test --release --test ui_snapshot -- --ignored --nocapture

# Bundle e instalación local
./scripts/bundle-linux.sh
mkdir -p ~/.vst3
cp -a "target/bundles/Klyntone Fracture.vst3" ~/.vst3/

# Probe desde el workspace raíz
cd ../..
cargo run -p klyntone-plugin --bin klyntone-vst3-probe -- \
  "plugins/klyntone-fracture/target/bundles/Klyntone Fracture.vst3"

# Scanner/cache del host (infraestructura existente)
cargo test -p klyntone-plugin --test discovery --test cache

# Presets
python3 plugins/klyntone-fracture/presets/validate.py

# Empaquetado
./scripts/install-user.sh
./packaging/build-appimage.sh
```

### 2.3 Variables de entorno de test

| Variable | Uso | Default |
| --- | --- | --- |
| `FRACTURE_SR` | Filtra `sample_rate_matrix.rs` a 44100/48000/96000/192000. | Matriz completa |
| `FRACTURE_BLOCK` | Filtra tamaño de bloque 1/32/64/512/2048. | Matriz completa |
| `FRACTURE_RENDER_DIR` | Directorio de WAV de QA. | `renders/` |
| `FRACTURE_METRICS_OUT` | Ruta del JSON/CSV de métricas. | `target/test-artifacts/metrics.json` |
| `FRACTURE_UPDATE_GOLDEN` | Regenera golden files; prohibido en CI. | `0` |
| `RUST_BACKTRACE` | Diagnóstico de fallos. | `1` en CI |

El test de sample rate (`I-SR-01`) debe aceptar filtros sin recompilar: lee
`FRACTURE_SR` y `FRACTURE_BLOCK`, y conserva solo las combinaciones solicitadas
antes de renderizar.

---

## 3. Tests DSP detallados

### 3.1 Osciladores, frecuencia y tuning

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| U-OSC-01 | `a4_is_440_hz` | `df_wave=Sine`, note 69, `tuning_ref_hz=440`, 1×, 1 s. | FFT/zero-cross: 440 Hz ±0.1 Hz (±0.4 cent) **[ARQ §9.8]**. |
| U-OSC-02 | `midi_mapping_all_128_notes` | Notas 0..127, sine, 2 s c/u. | Error vs `ref * 2^((n-69)/12)` ≤ 1 cent en todo el rango. |
| U-OSC-03 | `tuning_and_transpose` | `tuning_ref_hz` 415/440/465; `df_pitch` −24..+24; `df_fine` −100..+100. | Frecuencia esperada ±0.5 cent; sin saltos al cambiar. |
| U-OSC-04 | `sub_octave_and_level` | `df_sub_octave=1/2`, `df_sub_level=0/0.5/1`. | Pico FFT en −1/−2 octavas; nivel 0 → silencio del sub. |
| U-OSC-05 | `waveform_bounds` | Saw/square/pulse/triangle/sine, 20 Hz–20 kHz. | Salida finita; sin alias fuera de banda; duty 0.05..0.95 sin DC runaway. |
| U-OSC-06 | `phase_random_deterministic` | `phase_random=0/0.4/1`, seed fijo. | Misma seed → misma fase inicial; `phase_random=0` no randomiza. |
| U-OSC-07 | `osc_drift_bounded` | `osc_drift=0..1`, 60 s. | Deriva ≤ ±50 cents y determinista por seed **[PROP]**. |

### 3.2 PolyBLEP y aliasing

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| U-DF-01 | `polyblep_saw_1k_alias` | Saw 1 kHz, 48 kHz, 2× y 4×, 4 s, Hann, FFT 2^16. | Residual no armónico ≤ −60 dB @2× y ≤ −75 dB @4× **[ARQ §13.4]**. |
| U-DF-02 | `polyblep_square_pulse_alias` | Square y pulse duty 0.05/0.50/0.95, 1 kHz. | Mismos umbrales que U-DF-01; sin componente DC > −60 dBFS. |
| U-DF-03 | `triangle_sine_alias_floor` | Triangle y sine 1 kHz. | Residual ≤ −80 dB @2× (baseline) **[PROP]**. |
| U-DF-04 | `fractured_wavefold_alias` | `df_fracture=0.15/0.6/1`, `df_fold=0/0.5/1`, saw 1 kHz. | ≤ −55 dB @2× y ≤ −70 dB @4× **[ARQ §13.4]**. |
| U-DF-05 | `transient_noise_alias` | PT con ruido y shatter, 2×/4×. | ≤ −60 dB @2× y ≤ −75 dB @4× **[ARQ §13.4]**. |
| U-DF-06 | `polyblep_edge_at_nyquist` | Saw 0.45·sr, 0.49·sr. | Sin NaN, salida acotada; alias reportado, no bloqueante **[PROP]**. |
| U-DF-07 | `oversample_switch_no_click` | 1×→2×→4× en silencio y con nota. | Sin crash/NaN; latencia reportada en el bloque siguiente; click ≤ 0.05 si hay crossfade de 10 ms **[ARQ §9.6]**. |

Método de aliasing (igual que NOCTYRA): renderizar, quitar fundamental y
armónicos conocidos, medir energía residual en bins no armónicos con ventana
Hann. Reportar el valor en dB respecto de la fundamental. El baseline de
NOCTYRA (0.00381 @1×, 0.00010 @4× para saw de 8.37 kHz) es referencia, no
objetivo copiado.

### 3.3 FM/PM, phase distortion y wavefold

Nota de alcance: la v1 **no** define una matriz de operadores FM. La modulación
de fase existe en `df_phase`, en el warp de fase de `df_fracture`, en
`tm_pitch_depth` y en el `ModFrame.pitch_semitones`. Estos tests cubren esos
caminos y dejan un arnés `fm_pm_*` listo para una futura matriz, sin declararla
implementada.

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| U-PM-01 | `phase_offset_bounded` | `df_phase=0..1`, sine/saw. | Fase inicial desplazada, sin discontinuidad > 0.05; salida finita. |
| U-PM-02 | `pm_sidebands_controlled` | Modulación 5 Hz y 200 Hz con `tm_pitch_depth=1`. | Sidebands predecibles; energía > 0.45·sr ≤ −60 dB @2× **[ARQ §6.6]**. |
| U-PM-03 | `pm_index_sweep_no_runaway` | Índice 0..1 en 100 pasos, 10 s. | Fase acumulada acotada; sin NaN; sin crecimiento de amplitud. |
| I-DF-01 | `fracture_increases_centroid` | Saw, `df_fracture` 0→1 en 11 pasos. | Centroide espectral no decreciente (tolerancia 3 %) **[PROP]**. |
| I-DF-02 | `fold_adds_odd_harmonics` | `df_fold` 0→1, sine 220 Hz. | Aumenta H3/H5; salida post-tanh acotada; sin NaN en 1.0. |
| I-DF-03 | `fold_symmetry_and_dc` | Sine ±, fold 1.0. | Simetría par/impar esperada; DC ≤ −60 dBFS. |
| I-DF-04 | `fracture_seed_decorrelation` | 16 seeds, mismo note-on. | Correlación entre pares < 0.9; misma seed → bit-exact. |

### 3.4 Envelopes

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| U-ENV-01 | `adsr_timing` | A/D/R 1/10/100/1000 ms, S 0/0.5/1. | Tiempo medido al 90 %/63 %/silencio dentro de ±2 % **[ARQ §9.8]**. |
| U-ENV-02 | `release_to_minus_90_db` | Note-off con `cr_decay_s` y reverb apagados. | Voz inactiva cuando amp y banco < −90 dBFS **[ARQ §6.3]**. |
| U-ENV-03 | `retrigger_no_click` | Note-off/on en 1 ms, 100 repeticiones. | `max_abs_diff` ≤ 0.05 en 1 ms alrededor **[ARQ §13.5]**. |
| U-ENV-04 | `sustain_and_zero_times` | S=0, A=0, D=0, R=0. | Sin división por cero; salida finita; release inmediato. |
| U-ENV-05 | `velocity_scales_envelope` | Velocity 1/32/64/100/127, `velocity_sens=0/0.65/1`. | Amplitud monótona; sens=0 → sin cambio de nivel **[ARQ §7.2]**. |
| U-ENV-06 | `aux_envelope_independent` | Cambios de amp env sin tocar aux. | Aux mantiene su timing; sin acoplamiento. |

### 3.5 Filtros y resonadores modales

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| U-FLT-01 | `svf_stability_sweep` | Cutoff 20 Hz..0.45·sr, Q 0.5..80, 10 s por punto. | Salida acotada, sin NaN; impulso decae **[ARQ §9.7]**. |
| U-FLT-02 | `cutoff_clamp` | Cutoff solicitado > 0.45·sr. | Coeficientes estables; frecuencia efectiva clampada **[ARQ §9.8]**. |
| U-FLT-03 | `resonator_decay_matches_param` | `cr_decay_s` 0.05/0.5/3/20 s, impulso. | T60 medido dentro de ±15 % y monótono **[PROP]**. |
| U-FLT-04 | `material_ratio_tables` | 5 materiales, 16 modos, sine excite. | Picos FFT coinciden con la tabla de §6.3 dentro de 1 %. |
| U-FLT-05 | `inharmonic_interpolation` | `cr_inharmonic` 0→1 en 11 pasos. | Frecuencias continuas, sin saltos > 2 %; sin NaN. |
| U-FLT-06 | `resonator_feedback_max` | `cr_resonance=1`, 16 modos, 10 min. | Feedback ≤ 0.85; sin crecimiento; cola < −90 dBFS al final **[ARQ §9.7]**. |
| U-FLT-07 | `key_track_octave` | Note 60 vs 72, `cr_key_track=0/0.7/1`. | Con tracking 1, frecuencias ×2 ±1 %; con 0, iguales. |
| U-FLT-08 | `mode_count_and_quality` | `resonator_modes=4/8/16`, `quality=0/1/2`. | Conteo efectivo = min(param, quality); el valor guardado no cambia **[ARQ §7.10]**. |
| U-FLT-09 | `resonator_extreme_input` | Impulso ±10, DC, ruido full-scale, 60 s. | Sin NaN/Inf; reset seguro; salida ≤ 1.5 pre-limiter **[PROP]**. |

### 3.6 Ruido

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| U-NOI-01 | `white_noise_flat` | `df_noise_color=0`, 10 s, FFT promedio. | 20 Hz–20 kHz: ±3 dB **[PROP]**. |
| U-NOI-02 | `pink_noise_slope` | `df_noise_color=1`, 10 s. | Pendiente −3 dB/oct ±3 dB (20 Hz–20 kHz) **[PROP]**. |
| U-NOI-03 | `noise_seed_determinism` | 16 seeds, 1 s c/u. | Misma seed → bit-exact; seeds distintas → correlación < 0.1. |
| U-NOI-04 | `noise_level_zero_is_silent` | `df_noise_level=0`, `ca_noise=0`. | Salida del bloque de ruido exactamente 0. |
| U-NOI-05 | `noise_color_switch_click` | Conmutar color en note-on y en sostenido. | Click ≤ 0.05 con crossfade de 5 ms **[ARQ §7.12]**. |

### 3.7 Transients

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| U-PT-01 | `five_characters_distinct` | Click/Strike/Bow/Breath/Shatter, velocity 0.85. | Ataque, centroide y decay medibles y distintos entre sí **[PROP]**. |
| U-PT-02 | `pt_decay_timing` | `pt_decay_ms` 1/180/2000. | Decay medido dentro de ±2 % **[ARQ §9.8]**. |
| U-PT-03 | `pt_random_deterministic` | `pt_random=0/0.1/1`, seed fijo. | Misma seed → bit-exact; random=0 → idéntico entre note-ons. |
| U-PT-04 | `pt_velocity_scales_brightness` | Velocity 1/64/127, `pt_velocity=0/1`. | Amplitud y centroide monótonos; sin cambios con sens=0. |
| U-PT-05 | `pt_sends_sum` | `pt_resonator_send` + `pt_direct_send` 0/0.5/1. | Energía total conservada ±1 dB; sin duplicar señal **[PROP]**. |
| U-PT-06 | `pt_has_no_file_io` | Revisión estática del módulo DSP. | Sin `std::fs`, `include_bytes!` de audio ni lecturas externas **[ARQ §1.2]**. |

### 3.8 Temporal clock y patrón

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| U-TM-01 | `division_table` | 9 divisiones, tempo 120, 4/4. | Samples/ciclo = `beats * 60 / tempo * sr`; coincide con Apéndice A.1. |
| U-TM-02 | `sync_vs_free` | `tm_sync` on/off, 60/120/174 BPM. | Sync usa posición; free acumula `tm_rate_hz`; sin saltos. |
| U-TM-03 | `tempo_fallback_120` | `tempo_valid=false`, `tempo_bpm=0/NaN`. | Usa 120 BPM; sin NaN; header puede mostrar fallback **[ARQ §10.9]**. |
| U-TM-04 | `transport_jump_no_click` | Posición salta 0→4 beats y playing on/off. | Cambio de LFO ≤ 0.02 por sample **[ARQ §13.5]**. |
| U-TM-05 | `step_pattern_deterministic` | 16 pasos, seeds 0..15. | Hash seed+índice estable; misma seed → misma secuencia. |
| U-TM-06 | `step_smoothing` | `tm_step_smooth=0/0.5/1`. | 0 → escalón; 1 → rampa; sin overshoot > 5 % **[PROP]**. |
| U-TM-07 | `per_voice_phase_offset` | `tm_per_voice` on/off, 16 voces. | On → fases distintas; off → fase compartida **[ARQ §6.6]**. |
| U-TM-08 | `chaos_bounded_bandwidth` | `tm_chaos=0..1`, 60 s. | Random walk acotado; energía de modulación ≤ 200 Hz **[ARQ §6.6]**. |
| U-TM-09 | `lfo_shapes` | 6 formas, 1 Hz, 10 s. | RMS/pico dentro de ±2 % de la forma ideal; random S&H suavizado. |
| U-TM-10 | `pulse_division` | `tc_pulse_division` 0..8. | Periodo de gate coincide con A.1 ±1 sample. |

### 3.9 Temporal Collapse

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| U-TC-01 | `routing_gain_laws` | Serial/Send/Parallel, `tc_mix=0/0.5/1`. | Serial crossfade dry/wet; Send escala wet; Parallel equal-power **[ARQ §6.7]**. |
| U-TC-02 | `time_mapping_log` | `tc_time=0/0.5/1`. | Retardo 5/≈50/500 ms, curva logarítmica ±5 % **[ARQ §7.8]**. |
| U-TC-03 | `freeze_mutes_input` | Freeze on con nota nueva. | Entrada al delay muteada; cola sostenida; `freeze_active` atómico. |
| U-TC-04 | `feedback_max_stable` | `tc_feedback=0.95`, 10 min, 16 voces. | Sin NaN/Inf/denormals; sin crecimiento; salida 0 si inestable **[ARQ §9.7]**. |
| U-TC-05 | `pitch_drift_quantize` | `tc_pitch_quantize=0/1/2/3`. | Off continuo; 1 semitono, 2 quinta, 3 octava, con tolerancia 1 cent. |
| U-TC-06 | `pulse_depth` | `tc_pulse_depth=0/0.5/1`. | 0 → sin AM; 1 → gate profundo; periodo correcto. |
| U-TC-07 | `blur_diffusion` | `tc_blur=0..1`. | Aumenta difusión/tiempo de cola; sin runaway. |
| U-TC-08 | `tail_active` | Freeze/feedback alto, silencio de entrada. | `tail_active()` true hasta caer < −90 dBFS; luego false. |
| U-TC-09 | `nan_injection_resets` | Inyectar NaN en delay (hook `cfg(test)`). | Reset de buffers y salida 0 por un bloque; resto sigue **[ARQ §9.7]**. |

### 3.10 RNG determinista

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| U-RNG-01 | `xorshift32_known_vectors` | Seeds 0, 1, 0xDEAD_BEEF. | Secuencia congelada en `golden_vectors.rs`. |
| U-RNG-02 | `no_zero_lock` | 1M iteraciones desde seed 0. | No cae en 0 permanente; periodo > 2^31 **[PROP]**. |
| U-RNG-03 | `per_voice_seed_formula` | note/channel/sequence variados. | `rng_seed ^ note<<8 ^ channel<<16 ^ seq` exacto **[ARQ §9.4]**. |
| U-RNG-04 | `streams_are_independent` | 4 streams con offsets, 10 s. | Correlación cruzada < 0.1; sin patrones repetidos. |
| U-RNG-05 | `render_bit_exact_same_seed` | Misma secuencia de eventos, 2 s. | Bit-exact en la misma máquina/build **[ARQ §9.4]**. |
| U-RNG-06 | `no_system_entropy` | Revisión estática + test con reloj congelado. | Sin `SystemTime`, `Instant`, direcciones de memoria ni `rand`. |

### 3.11 Chain: saturación, EQ, chorus, reverb, limiter

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| U-CH-01 | `drive_harmonics` | `chain_drive=0/0.5/1`, sine 220 Hz, −12 dBFS. | THD aumenta monótono; alias ≤ umbral §13.4; sin NaN. |
| U-CH-02 | `drive_makeup_gain` | Drive 0 vs 1, RMS de entrada fijo. | RMS de salida dentro de ±3 dB **[PROP]**. |
| U-CH-03 | `eq_bands` | Low/mid/high ±12 dB, sine 100/1k/10k. | Ganancia medida ±0.5 dB; 0 dB → bypass exacto. |
| U-CH-04 | `tone_tilt` | `chain_tone` −1..+1. | Centroide monótono; sin clipping. |
| U-CH-05 | `chorus_rate_depth` | `chorus_rate` 0.05/0.4/8 Hz. | Rate medido ±5 %; depth estéreo; mix 0 → seco. |
| U-CH-06 | `reverb_decay_modes` | Plate/Hall/Gated, `reverb_decay_s` 0.2/4/20. | RT60 dentro de ±20 %; Gated < Hall/Plate; sin NaN **[PROP]**. |
| U-CH-07 | `reverb_predelay` | 0/20/200 ms, impulso. | Primer reflejo en el tiempo configurado ±1 ms. |
| U-CH-08 | `reverb_damping_width` | Damping 0/1, width 0/0.9/1. | Damping reduce HF; width 0 → mono; sin clipping. |
| U-CH-09 | `limiter_ceiling` | Ceiling −12/−6/−1 dB, acorde 16 voces. | Peak ≤ ceiling + 0.1 dB; 0 samples > ceiling **[ARQ §13.6]**. |
| U-CH-10 | `limiter_zero_lookahead` | Impulso > ceiling. | Latencia reportada 0; ataque sin pre-lookahead **[ARQ §9.10]**. |
| U-CH-11 | `master_gain_width` | −60/0/+12 dB; width 0/1/2. | Ganancia ±0.1 dB; width 0 mono; width 2 sin NaN. |
| U-CH-12 | `chain_tail_and_reset` | Reverb 20 s, reset. | `tail_active` correcto; reset deja buffers en 0. |

### 3.12 Voice allocation, MPE y polifonía

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-VM-01 | `sixteen_voices` | 16 note-ons distintos. | `active_count()==16`; 0 voces extra **[ARQ §6.1]**. |
| I-VM-02 | `steal_modes` | 17º note-on con mode 0/1/2. | Oldest/Quietest/Lowest correctos y deterministas. |
| I-VM-03 | `prefer_free_then_released` | Mezcla de voces libres/liberadas/activas. | Orden libre → liberada → activa **[ARQ §6.1]**. |
| I-VM-04 | `steal_fade_two_ms` | Robo con nota sostenida. | Fade 2 ms ±0.2 ms; nuevo note-on al final; sin click > 0.05. |
| I-VM-05 | `same_note_id_retrigger` | Misma note ID dos veces. | Retrigger, no duplicado **[ARQ §6.1]**. |
| I-VM-06 | `sustain_pedal` | CC64 down/up con note-offs. | Notas retenidas hasta pedal up; sin colgadas. |
| I-VM-07 | `all_sound_off` | CC120/123 y `reset`. | Todas las voces a Free; salida 0; sin colas. |
| I-VM-08 | `mono_legato` | `voice_mode=1/2`, `mono_retrigger` on/off. | Mono 1 voz; legato no retrigger; retrigger sí. |
| I-VM-09 | `mpe_master_member` | Master ch1, miembros 2..15, 15 notas. | 15 voces MPE simultáneas; pitch/timbre/pressure por nota. |
| I-VM-10 | `mpe_note_id_overlap` | Dos notas mismo canal con note IDs distintos. | No se roban; release correcto por ID. |
| I-VM-11 | `voice_count_reduction` | Bajar `voice_count` 16→4 con 16 activas. | Roba con fade hasta 4; sin crash. |
| I-VM-12 | `note_id_fallback` | Host sin VoiceID. | `note + (channel << 16)` estable **[ARQ §6.1]**. |

### 3.13 Parameter smoothing

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-SM-01 | `onepole_time_constant` | Escalón de gain/cutoff. | 63 % en `smoothing_ms` ±10 % **[ARQ §7.12]**. |
| I-SM-02 | `log2_frequency_smoothing` | Cutoff 100 Hz→10 kHz. | Barrido musical, sin saltos > 1 octava por bloque **[PROP]**. |
| I-SM-03 | `gain_linear_smoothing` | Master −60→0 dB. | Sin overshoot; monotónico. |
| I-SM-04 | `enum_crossfade` | Cambiar wave/material/routing audible. | Crossfade 5 ms; click ≤ 0.05 **[ARQ §9.5]**. |
| I-SM-05 | `preset_epoch_reset` | Cargar preset con `preset_epoch++`. | Reset determinista en el próximo bloque; sin estado mezclado. |
| I-SM-06 | `no_zipper` | Rampa de 100 pasos en 1 s. | Sin discontinuidades > 0.02 entre samples **[PROP]**. |

---

### 3.14 Scheduler y stutter irregular

El scheduler es un plano de control, no un buffer slicer. Los tests verifican
distribución, gaps, silencio, fase y determinismo. Estímulo base: `Temporal
Shatter` (R5) salvo indicación; 48 kHz, 2×, seed fija.

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-SCH-01 | `ioi_cv_in_fracture` | `id_fracture=0.62`, `id_shatter=0.72`, `id_density=0.58`, `id_instability=0.46`, 16 s. | IOI CV 0.25–0.70; fuera de rango es fallo **[ID]**. |
| I-SCH-02 | `ioi_log_normal_not_grid` | Mismo estímulo, 32 s, 10 seeds. | Histograma compatible con log-normal; sin pico estrecho en 125/250 ms; lag-1 autocorrelación −0.2..0.3 **[ID]**. |
| I-SCH-03 | `refractory_min_ioi` | Densidad máxima, 32 s. | IOI mínimo ≥ 6 ms y ≤ 12 ms; sin solapamiento no intencional **[ID]**. |
| I-SCH-04 | `density_mapping` | `id_density=0/0.25/0.5/0.75/1`, base 12/s. | Factor 0.50/0.71/1.00/1.41/2.00; λ efectiva 0.5–32 ev/s; error ≤ 5 % **[ID]**. |
| I-SCH-05 | `no_machine_gun` | 60 s a `id_density=0.9`, `id_instability=0.3`. | Ninguna racha de ≥ 4 eventos con misma duración, pitch y pan; entropía de evento > 2 bits; falla si hay metralleta **[ID]**. |
| I-SCH-06 | `gap_shape_and_ramps` | `id_void=0.4`, 16 s. | Gaps 5–80 ms; ataque 0.3–2 ms; release 0.5–3 ms; sin envolvente rectangular **[ID]**. |
| I-SCH-07 | `gap_probability_monotonic` | `id_void` 0→1 e `id_instability` 0→1. | `p_gap` crece con ambos; fórmula 0.05+0.55·void+0.20·instability ±10 % **[ID]**. |
| I-SCH-08 | `silence_between_events` | `id_void=0.7`, 12 s. | Silencios 40–600 ms, distintos de gaps; todas las capas duckeadas; sin gate periódico **[ID]**. |
| I-SCH-09 | `phase_reset_and_lock` | `id_instability=0.5/1.0`, 16 s. | Reset con crossfade 0.5–4 ms; lock 0.2–2 s; sin click > 0.05; la fase vuelve al reloj maestro **[ID]**. |
| I-SCH-10 | `acceleration_deceleration` | `id_collapse=0.8`, `id_evolution=0.5`, 20 s. | Curva exponencial y asíntota con transición smoothstep; sin salto de densidad tipo “cambio de preset” **[ID]**. |
| I-SCH-11 | `scheduler_seed_determinism` | 16 seeds, misma semilla repetida. | Misma seed → onsets bit-exact; seeds distintas → correlación de IOI < 0.5 **[ARQ §9.4]**. |
| I-SCH-12 | `scheduler_block_independence` | Bloques 1/32/512/2048, misma semilla. | Mismos onsets ±1 sample; sin dependencia de block size **[ARQ §9.2]**. |
| I-SCH-13 | `scheduler_no_wall_clock` | Reloj congelado, revisión estática. | Sin `Instant::now`, `SystemTime`, `rand` ni orden de UI **[ARQ §9.1]**. |
| I-SCH-14 | `scheduler_cpu_budget` | 16 voces, 32 ev/s, 10 s. | Scheduler ≤ 3 % de un núcleo a 48 kHz/2× **[PROP]**. |

### 3.15 Capas A–E

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-LAY-01 | `layer_presence_by_stage` | Cinco etapas, 8 s cada una. | Presencia A–E dentro de ±0.10 de la tabla de §2.8 de la identidad **[ID]**. |
| I-LAY-02 | `max_three_dominant` | Todos los presets, G2. | Máximo 3 capas ≥ 0.50; al menos una ≤ 0.20; si no, falla **[ID]**. |
| I-LAY-03 | `layer_sum_headroom` | 16 voces, todas las capas. | Suma de voz ≤ −9 dBFS antes de TC; sin clip pre-limiter **[ID]**. |
| I-LAY-04 | `ducking_matrix` | Impacto E, silencio E, C succión, A burst, B tearing, freeze. | Profundidades y tiempos de §1.6 del reference dentro de ±20 % **[ID]**. |
| I-LAY-05 | `a_transient_b_sustained` | R1 vs R2, FFT 1 s. | A tiene crest 8–18 dB y centro 1.5–6 kHz; B tiene crest 6–14 dB y centro 2–8 kHz; no idénticos **[ID]**. |
| I-LAY-06 | `c_mono_sub` | R3, 20–120 Hz. | Correlación L/R > 0.8; energía de C por debajo de 250 Hz; A/B/D con HP ≥ 60 Hz **[ID]**. |
| I-LAY-07 | `d_after_attack` | R4, ventanas 0–100 ms y 1–8 s. | D no domina el ataque; aparece después del evento; freeze conserva magnitud y cambia fase **[ID]**. |
| I-LAY-08 | `e_silence_and_impact` | R6, 12 s. | E produce el pico y el silencio; ducking ≥ 12 dB (hasta 30 dB); reverb cortada o duckeada **[ID]**. |
| I-LAY-09 | `layer_disable_delta` | Apagar A/B/C/D/E de a una. | Delta espectral y temporal medible; ninguna capa es inaudible por diseño **[PROP]**. |
| I-LAY-10 | `send_topology` | A→B, B→D, C→B/D, E→todas. | Envíos estables; sin duplicar señal; sin realimentación > 1 **[ARQ §6.8]**. |
| I-LAY-11 | `mono_layer_sum` | Fold L+R de R5. | Pérdida ≤ 3 dB; correlación > −0.2; sub > 0.8 **[ID]**. |
| I-LAY-12 | `layer_priority` | Impacto + burst + tearing simultáneos. | Prioridad E > C > A > B > D; el evento perdedor se retrasa un refractory, no se descarta **[ID]**. |

### 3.16 Tearing espectral

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-TEAR-01 | `inharmonicity_min` | R2, 4 s. | Inharmonicidad > 0.35; con `id_metallic=0.85` > 0.55 **[ID]**. |
| I-TEAR-02 | `partials_move` | R2, espectrograma 10 s. | Parciales con derivada de frecuencia ≠ 0; sin líneas rectas estáticas **[ID]**. |
| I-TEAR-03 | `no_bitcrush_mirrors` | R2, FFT 2^16, 2×/4×. | Sin espejos estables de alias; residual no armónico ≤ −55 dB @2× y ≤ −70 dB @4× **[ARQ §13.4]**. |
| I-TEAR-04 | `crest_and_centroid` | R2, 1 s. | Crest 6–14 dB; centro 2–8 kHz; sin pared 4–8 kHz constante **[ID]**. |
| I-TEAR-05 | `decay_slope` | R2, 1–8 kHz. | Pendiente −20..−80 dB/s; no plano **[ID]**. |
| I-TEAR-06 | `odd_even_and_hnr` | R2, 2 s. | Odd/even 1.0–2.0; HNR 0–10 dB **[ID]**. |
| I-TEAR-07 | `tearing_monotonic` | `id_tearing=0..1` en 11 pasos. | Inharmonicidad y movimiento de parciales monótonos; sin saltos > 5 % **[PROP]**. |
| I-TEAR-08 | `metallic_material_mix` | `id_metallic=0/0.5/1`. | Material y `cr_inharmonic` cambian; no se queda en un solo material **[ID]**. |
| I-TEAR-09 | `high_mid_budget` | R2 y R5, 30 s. | 4–8 kHz entre −6 y −12 dB relativo; no constante > −3 dB **[ID]**. |

### 3.17 Succión y sub

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-SUC-01 | `sub_energy_band` | R3, 8 s. | Energía 20–60 Hz −6..−18 dB rel.; fundamental 28–55 Hz **[ID]**. |
| I-SUC-02 | `pitch_drop` | R3, ventanas 0.2 s. | Centro de sub baja ≥ 20 % durante el gesto; no plano **[ID]**. |
| I-SUC-03 | `sub_thd` | R3, 1 s. | THD 5–20 % (armónicos 2–5); audible en sistemas pequeños **[ID]**. |
| I-SUC-04 | `sub_mono_correlation` | R3, < 120 Hz. | Correlación L/R > 0.8; sub mono **[ID]**. |
| I-SUC-05 | `width_closes_then_opens` | R3, 10 s. | Width 1.0→< 0.1 en el pico y 0.8–1.2 después; sin colapso permanente **[ID]**. |
| I-SUC-06 | `not_a_riser` | R3, 10 s. | El centro baja mientras la amplitud sube; sin white-noise sweep lineal **[ID]**. |
| I-SUC-07 | `suction_has_destination` | R3 y R6. | Todo `id_suction ≥ 0.5` tiene impacto o silencio E; sin succión huérfana **[ID]**. |
| I-SUC-08 | `suction_monotonic` | `id_suction=0..1` en 11 pasos. | Rise, sub drop y width target monótonos; sin NaN **[PROP]**. |

### 3.18 Desintegración

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-DIS-01 | `freeze_length` | R4, 16 s. | Freeze 0.5–8 s; recuperación obligatoria; no freeze infinito **[ID]**. |
| I-DIS-02 | `freeze_magnitude_phase_change` | R4, espectrograma. | Magnitud estable, fase cambia 20–60 ms por frame; no es una cola de reverb **[ID]**. |
| I-DIS-03 | `grain_rate` | R4, 8 s. | Granos 12–50/s; overlap 2–8 **[ID]**. |
| I-DIS-04 | `spectral_flux` | R4, 8 s. | Flux 0.1–0.6; no estático **[ID]**. |
| I-DIS-05 | `spectral_entropy` | R4, 8 s. | Entropía normalizada 0.5–0.8 **[ID]**. |
| I-DIS-06 | `width_diffuse` | R4, 8 s. | Correlación L/R 0.1–0.5; centro no se hunde **[ID]**. |
| I-DIS-07 | `not_reverb_only` | R4 con reverb mix 0. | El freeze/grano sigue audible; si desaparece, es reverb **[ID]**. |
| I-DIS-08 | `disintegration_monotonic` | `id_collapse=0..1`. | Freeze, blur y grano crecen; recuperación estable **[PROP]**. |

### 3.19 Void y silencio

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-VOID-01 | `silence_ratio` | R5/R6, gesto completo. | 5–30 % del gesto bajo −60 dBFS; no < 2 % **[ID]**. |
| I-VOID-02 | `silence_hold` | R6, 12 s. | Hold 40–600 ms; no más de 600 ms sin eventos **[ID]**. |
| I-VOID-03 | `ducking_depth` | R6, impacto + silencio. | Ducking 12–30 dB en impacto; 30–60 dB en silencio; release 0.3–3 s **[ID]**. |
| I-VOID-04 | `reverb_cut` | R6, `id_void=0.9`. | Reverb cortada o −12 dB durante el hold; no llena el vacío **[ID]**. |
| I-VOID-05 | `silence_shape` | R6, waveform. | Corte 0.5–20 ms, hold, release, bloom 0.5–4 s; no mute cuadrado **[ID]**. |
| I-VOID-06 | `silence_not_periodic` | R6, 30 s. | Sin periodicidad de gate; histograma de gaps no concentrado **[ID]**. |
| I-VOID-07 | `void_monotonic` | `id_void=0..1`. | `p_silence`, hold y ducking crecen; reverb no sube sola **[ID]**. |
| I-VOID-08 | `no_click_at_cut` | R6, 100 repeticiones. | `max_abs_diff` ≤ 0.05 alrededor del corte **[ARQ §13.5]**. |

### 3.20 Collapse

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-COL-01 | `collapse_freeze_recovery` | R6, 16 s. | Freeze entra sin click y se recupera; sin DC ni crecimiento **[ID]**. |
| I-COL-02 | `centroid_drops_while_sub_rises` | R6, ventanas 0.5 s. | Centro baja y sub sube durante la caída; no riser **[ID]**. |
| I-COL-03 | `feedback_stability` | `tc_feedback=0.95`, 10 min. | Sin NaN/Inf/denormals; salida acotada **[ARQ §9.7]**. |
| I-COL-04 | `blur_and_smear` | `id_collapse=0..1`. | Blur y difusión crecen; cola no infinita **[PROP]**. |
| I-COL-05 | `no_new_bright_attacks` | Etapa Collapse, 8 s. | Sin ataques nuevos > −6 dB en 4–8 kHz; la energía se retira **[ID]**. |
| I-COL-06 | `stage_hysteresis` | FRACTURE 0→1→0, 24 s. | Umbrales y dwell de §5.4; sin saltos bruscos; vuelta por Collapse **[ID]**. |
| I-COL-07 | `collapse_monotonic` | `id_collapse=0..1`. | Freeze/centro/ducking monótonos; sin NaN **[PROP]**. |
| I-COL-08 | `collapse_cpu` | 16 voces, 4×, freeze. | ≤ 75 % de un núcleo; sin xrun simulado **[ARQ §13.1]**. |

### 3.21 A/B perceptual

Estos casos son B2/B3: requieren escucha. El test asistido prepara carpetas
ciegas y valida que existan los renders; la decisión es humana.

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| H-PER-01 | `ab_identity` | S1 y S2 (identidad §9.1). | ≥ 70 % reconoce Fracture sin ver la UI. |
| H-PER-02 | `ab_time_not_texture` | S2 y S3. | ≥ 70 % describe tiempo, no textura. |
| H-PER-03 | `ab_layers_named` | S2. | ≥ 60 % nombra al menos 3 de 5 capas. |
| H-PER-04 | `ab_not_generic` | S3. | ≤ 30 % lo describe como “glitch genérico”. |
| H-PER-05 | `ab_preference` | A/B contra v0.2.1. | ≥ 60 % prefiere la identidad nueva. |
| H-PER-06 | `ab_fatigue` | S8, 30 min. | ≥ 70 % escucha sin dureza; fatiga después de 10 min es fallo. |
| H-PER-07 | `ab_blind_protocol` | 6–10 oyentes, orden aleatorio. | Protocolo de §9.2 cumplido; sin referencias de terceros distribuidas. |

### 3.22 Waveform y espectrograma

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| R-VIS-01 | `waveform_has_story` | R1–R6, WAV. | Ataque, cuerpo, gap, impacto y cola visibles; no pared constante **[ID]**. |
| R-VIS-02 | `envelope_variance` | R5, 8 s. | Varianza de envolvente > umbral; crest 8–20 dB; silence ratio 5–30 % **[ID]**. |
| R-VIS-03 | `spectrogram_moving_partials` | R2, 10 s. | Parciales con pendiente; sin líneas rectas; sin pared high-mid **[ID]**. |
| R-VIS-04 | `spectrogram_band_separation` | R5, 8 s. | Sub, mid, high-mid y high con dueños distintos; no todo en 2–8 kHz **[ID]**. |
| R-VIS-05 | `spectrogram_void` | R6, 12 s. | Hueco visible de banda completa; reverb no lo llena **[ID]**. |
| R-VIS-06 | `image_matches_metrics` | R1–R6. | El PNG generado coincide con el reporte JSON de métricas; sin desincronización **[PROP]**. |

### 3.23 Loudness y mono

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| R-LM-01 | `lufs_integrated` | R1–R6, 8–16 s. | −20..−14 LUFS; spread entre presets ≤ 3 LU **[PROP]**. |
| R-LM-02 | `true_peak` | R1–R6, 4×. | ≤ −1 dBFS; 0 muestras fuera de [−1, 1] **[ARQ §13.6]**. |
| R-LM-03 | `lra_and_short_term` | R5/R6. | LRA 6–18 LU; rango short-term 6–20 LU; no pared **[ID]**. |
| R-LM-04 | `crest` | R1–R6. | 8–20 dB; B 6–14 dB **[ID]**. |
| R-LM-05 | `stereo_correlation` | R1–R6, 10 s. | > −0.2; sub > 0.8; width 0 → 1.0 **[ID]**. |
| R-LM-06 | `mono_fold_loss` | R5/R6, fold L+R. | Pérdida ≤ 3 dB; mono peak ≤ 0 dBFS **[ID]**. |
| R-LM-07 | `mono_no_phase_cancel` | R3/R5, sub y mid. | Sin cancelación > 6 dB; sin hueco central **[ID]**. |
| R-LM-08 | `load_and_switch_no_click` | 10 presets, cambio cada 2 s, 100 ciclos. | `max_abs_diff` ≤ 0.05 en 1 ms; sin cola mezclada **[ARQ §13.5]**. |



## 4. Tests de tiempo real

### 4.1 Allocation safety

| ID | Test | Método | Aceptación |
| --- | --- | --- | --- |
| I-RT-01 | `zero_allocations_in_process` | Allocator contador global en `cfg(test)` o feature `nice-plug/assert_process_allocs`. | 0 allocations después de `prepare`, en 10 000 bloques con eventos y params cambiantes **[ARQ §13.3]**. |
| I-RT-02 | `no_growth_per_block` | Snapshot del contador cada 1 000 bloques. | Delta 0; sin `Vec::push`, `String`, `format!` en audio. |
| I-RT-03 | `event_overflow` | > 2048 eventos en un bloque. | Descarta sobrantes, incrementa contador atómico, no paniquea **[ARQ §9.3]**. |
| I-RT-04 | `block_above_max` | Bloque 4096/8192 frames. | Subdivide en chunks ≤ 2048; sin alloc; salida correcta **[ARQ §9.2]**. |
| I-RT-05 | `prepare_reallocates_safely` | Cambiar `oversample` en runtime. | No realloca; resetea buffers reservados al máximo **[ARQ §9.2]**. |

### 4.2 No locks, no I/O, no pánico

| ID | Test | Método | Aceptación |
| --- | --- | --- | --- |
| I-RT-06 | `no_lock_types_in_audio` | `clippy.toml` con `disallowed-types` para `Mutex`, `RwLock`, `parking_lot::*`; revisión de imports. | 0 usos en `dsp/`, `voice*`, `engine`, `mod_matrix`. |
| I-RT-07 | `no_io_in_audio` | Búsqueda estática de `std::fs`, `println!`, `eprintln!`, `tracing`, `Instant::now` por sample. | 0 coincidencias en rutas de audio **[ARQ §9.1]**. |
| I-RT-08 | `no_panic_paths` | `proptest` de eventos/params extremos + `catch_unwind` en test. | Nunca panic; índices acotados; sin `unwrap`. |
| I-RT-09 | `shared_state_atomics` | Carrera UI↔audio con hilos de test. | Sin locks; ring descarta si lleno; `Relaxed` solo telemetría **[ARQ §8.7]**. |

### 4.3 Tamaños de bloque variables

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-BLK-01 | `block_sizes_matrix` | 1, 2, 3, 7, 16, 31, 64, 127, 256, 512, 1024, 2048. | Misma secuencia de eventos sample-accurate; diferencia ≤ 1e-6 o bit-exact **[PROP]**. |
| I-BLK-02 | `events_at_every_offset` | Note-on/off en cada offset del bloque. | Timing correcto ±1 sample; sin notas colgadas. |
| I-BLK-03 | `zero_length_block` | `frames=0`. | No-op seguro; sin panics ni cambios de estado. |
| I-BLK-04 | `control_block_boundary` | Bloques no múltiplos de 16. | La modulación se actualiza cada 16 frames; sin saltos > 0.02 **[ARQ §6.6]**. |
| I-BLK-05 | `transport_at_block_boundary` | Cambio de tempo/posición entre bloques. | Sync consistente; sin doble conteo. |

### 4.4 Sample rates

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-SR-01 | `sample_rate_matrix` | 44 100 / 48 000 / 96 000 / 192 000 × bloques 1/32/64/512/2048. | Sin crash/NaN; pitch ±1 cent; envelope ±2 % **[ARQ §13.7]**. |
| I-SR-02 | `cutoff_clamp_all_rates` | Cutoff máximo en cada rate. | Clamp a 0.45·sr; estable **[ARQ §9.8]**. |
| I-SR-03 | `delay_reverb_times_all_rates` | Predelay, TC time, reverb decay. | Tiempos en ms independientes del rate ±2 % **[ARQ §9.8]**. |
| I-SR-04 | `oversample_latency_all_rates` | 1×/2×/4×. | Latencia 0/50/50 samples; a 48 kHz ≤ 1.1 ms **[ARQ §9.10]**. |
| I-SR-05 | `nyquist_alias_all_rates` | Saw 1 kHz y 0.4·sr. | Umbrales §13.4 se mantienen en los 4 rates. |

### 4.5 Duración larga

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| L-01 | `ten_minute_soak` | 10 min, 16 voces, `tc_feedback=0.95`, `cr_resonance=0.85`, freeze. | 0 NaN/Inf/denormals; memoria estable; sin crecimiento **[ARQ §13.7]**. |
| L-02 | `hundred_preset_cycles` | 100 load/reset de los 10 presets. | Sin clicks > 0.05; sin estado residual; CPU estable **[ARQ §13.7]**. |
| L-03 | `sustained_max_cpu` | 16 voces, 16 modos, 4 air, 4×, 10 min. | Sin xruns simulados; CPU bajo el límite de fallo; memoria ≤ 40 MiB. |
| L-04 | `tail_decay_to_silence` | Reverb/TC decay máximo, 60 s. | Sale a silencio digital (< −120 dBFS) sin denormals. |

### 4.6 CPU

Método: `Instant::now()` una vez por bloque, fuera del loop de samples; 3
pasadas de 5–10 s; se reporta mediana y peor; máquina de referencia x86_64,
8 núcleos, 3.5 GHz, Rust release, 48 kHz. En CI compartido es B3; en la máquina
de referencia es B1/B2.

| ID | Escenario | Objetivo | Límite de fallo |
| --- | --- | --- | --- |
| P-01 | 1 voz, 2×, todos los motores | ≤ 3.0 % de un núcleo | 5.0 % **[ARQ §13.1]** |
| P-02 | 16 voces, 2×, 8 modos, 2 air | ≤ 55 % | 70 % |
| P-03 | 16 voces, 2×, 16 modos, 4 air | ≤ 75 % | 90 % |
| P-04 | 8 voces, 4×, 8 modos | ≤ 55 % | 70 % |
| P-05 | Idle (sin notas, tail) | ≤ 2 % | 4 % |
| P-06 | 1 voz, 1× | ≤ 2.0 % | 3.5 % |
| P-07 | 16 voces, 1×, 8 modos | ≤ 35 % **[PROP]** | 50 % |
| P-08 | Cambio 1×/2×/4× | Sin pico > 2× el steady **[PROP]** | Sin xrun |

El test `cpu_profile_16_voices` imprime una tabla Markdown con escenario,
mediana, peor pasada, voces, oversampling y resultado. El baseline se guarda en
`tests/data/metrics_baseline.json`; una regresión > 15 % es B1, > 30 % es B2.

### 4.7 Memoria

| ID | Test | Método | Aceptación |
| --- | --- | --- | --- |
| P-09 | `memory_2x` | RSS después de `prepare` + 100 bloques. | ≤ 24 MiB por instancia **[ARQ §13.3]**. |
| P-10 | `memory_4x` | Ídem con 4×. | ≤ 40 MiB **[ARQ §13.3]**. |
| P-11 | `no_allocation_growth` | Contador de allocs + RSS cada 10 s. | Crecimiento 0 después del warmup; ±1 MiB de ruido permitido. |
| P-12 | `buffer_bounds` | 16 voces × 16 modos, 16 × 4 air, 2×401 taps, TC 96 k samples/canal. | Todos los buffers reservados en `prepare`; sin resize **[ARQ §9.2]**. |

### 4.8 Denormals, NaN y estabilidad

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-ST-01 | `denormal_flush` | Decaimiento largo con señal < 1e-20. | `flush_denormal` → 0; sin estados denormales; sin picos de CPU **[ARQ §9.7]**. |
| I-ST-02 | `nan_kills_voice` | Inyectar NaN en una voz (hook `cfg(test)`). | `kill()`, audio de la voz 0, `nan_events++`; resto continúa **[ARQ §9.7]**. |
| I-ST-03 | `nan_resets_effects` | NaN en TC/reverb. | Reset de buffers y salida 0 por un bloque; sin propagación. |
| I-ST-04 | `extreme_params_no_runaway` | Todos los params a min/max, 60 s, 16 voces. | Sin NaN/Inf; salida acotada; sin crecimiento. |
| I-ST-05 | `silence_flush` | Entrada 0, reverb/TC apagados. | Salida exactamente 0; sin denormals. |
| I-ST-06 | `dc_blocker` | Señal con offset DC. | DC ≤ −80 dBFS después de 10 s de release **[ARQ §13.6]**. |

### 4.9 Estado: guardar/restaurar

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-STATE-01 | `params_roundtrip` | `save_state` → `load_state` de los 144 params. | Todos los valores nativos idénticos; enums exactos. |
| I-STATE-02 | `render_after_restore` | Render 2 s, guardar, restaurar, render 2 s. | Diferencia ≤ −120 dBFS o bit-exact **[PROP]**. |
| I-STATE-03 | `preset_epoch_reset` | Cargar estado con epoch distinto. | Reset determinista; sin colas mezcladas. |
| I-STATE-04 | `unknown_fields` | Estado con campos extra/faltantes. | Ignora extra, usa default para faltantes; sin panic. |
| I-STATE-05 | `version_migration` | Estado v0 → v1 (si existe). | Migración documentada; valores válidos; test de rechazo de versión futura. |

---

### 4.10 Identidad en tiempo real

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-RTI-01 | `scheduler_zero_alloc` | 10 000 bloques con scheduler e `id_*` cambiantes. | 0 allocaciones después de `prepare` **[ARQ §13.3]**. |
| I-RTI-02 | `scheduler_event_overflow` | > 2048 eventos de scheduler en un bloque. | Descarta sobrantes, incrementa contador atómico, no paniquea **[ARQ §9.3]**. |
| I-RTI-03 | `layer_control_rate` | Bloque no múltiplo de 16. | Capas y etapa se actualizan cada 16 frames; sin salto > 0.02 **[ARQ §6.6]**. |
| I-RTI-04 | `phase_reset_no_alloc` | 1 000 resets/s, 10 s. | Sin alloc, sin lock, sin I/O; crossfade estable **[ARQ §9.1]**. |
| I-RTI-05 | `identity_state_roundtrip` | `save_state`/`load_state` con 144 IDs. | Los 11 `id_*`, `stage_hint` y `layers` se restauran; sin campos huérfanos. |
| I-RTI-06 | `identity_preset_epoch` | Cambio de preset con scheduler activo. | Reset determinista; sin eventos residuales; sin click **[ARQ §13.5]**. |
| I-RTI-07 | `freeze_does_not_stop_scheduler` | Freeze de TC con scheduler activo. | El tiempo interno sigue; el freeze solo afecta audio de D/TC **[ID]**. |
| I-RTI-08 | `identity_silence_no_denormals` | `id_void=1`, 10 min. | Silencio exacto o < −120 dBFS; sin denormals **[ARQ §9.7]**. |

## 5. Tests musicales y MIDI

### 5.1 Expresión MIDI

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-MIDI-01 | `velocity_response` | Velocity 1/32/64/100/127, `velocity_sens=0/0.65/1`. | Amplitud y brillo monótonos; sens=0 plano; sin pasos > 0.05. |
| I-MIDI-02 | `pitch_bend_range` | Bend −1/0/+1, `pitch_bend_range=0/2/12/24`. | Desviación exacta en cents ±1; retorno a centro sin histéresis. |
| I-MIDI-03 | `pitch_bend_per_channel` | Bend en ch1 y ch2 simultáneo. | Cada canal afecta solo sus notas; MPE correcto. |
| I-MIDI-04 | `modwheel_collapse` | CC1 0/64/127. | `modwheel_collapse` escala `tc_amount_eff`; sin zipper. |
| I-MIDI-05 | `channel_aftertouch` | Channel pressure 0/0.5/1. | `aftertouch_vca`, `aftertouch_resonance`, `aftertouch_collapse` proporcionales **[ARQ §7.2]**. |
| I-MIDI-06 | `poly_aftertouch` | Poly pressure por note ID. | Solo la nota afectada; sin fuga a otras voces. |
| I-MIDI-07 | `mpe_per_note_expression` | 15 notas, bend/pressure/timbre por nota. | Cada nota independiente; note IDs estables; sin robo cruzado. |
| I-MIDI-08 | `cc74_timbre` | CC74 0/127. | Afecta `df_fracture`/cutoff según `at_timbre` **[ARQ §7.11]**. |
| I-MIDI-09 | `midi_channel_filter` | `midi_channel=0/1/16`. | Omni vs filtro exacto; MPE requiere 0 **[ARQ §7.10]**. |
| I-MIDI-10 | `all_notes_off_and_panic` | CC123, CC120, panic UI. | Sin notas colgadas; colas cortadas; estado consistente. |

### 5.2 Transporte y sincronización

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-TR-01 | `tempo_60_120_174` | Transport playing, 4/4. | LFO sync y pulse con periodo correcto ±1 sample. |
| I-TR-02 | `transport_start_stop` | Play/stop repetido 100 veces. | Sin salto de fase > 0.02/sample; sin clicks **[ARQ §13.5]**. |
| I-TR-03 | `position_jump` | Posición 0→8 beats, loop, seek. | Fase re-derivada de `pos_beats`; sin doble conteo. |
| I-TR-04 | `time_signature` | 3/4, 6/8, 4/4. | Divisiones y compases coherentes con `beats_per_cycle` **[PROP]**. |
| I-TR-05 | `tempo_invalid_fallback` | `tempo_valid=false`, tempo 0/negativo. | Fallback 120 BPM; LED ámbar en UI **[ARQ §10.9]**. |
| I-TR-06 | `sync_off_free_run` | `tm_sync=false` con transporte. | Free-run a `tm_rate_hz`; cambio de tempo no altera fase. |

### 5.3 Presets, automatización y mono

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-PRE-01 | `preset_switch_no_click` | 10 presets, cambio cada 2 s, 100 ciclos. | `max_abs_diff` ≤ 0.05 en 1 ms alrededor **[ARQ §13.5]**. |
| I-PRE-02 | `preset_switch_tail` | Cambio con reverb/TC activos. | Reset determinista; sin cola mezclada; sin NaN. |
| I-AUT-01 | `automation_ramp` | Rampa de 100 pasos en cutoff/gain. | Sin zipper; suavizado; valores finales exactos. |
| I-AUT-02 | `automation_block_boundary` | Cambios en cada bloque y a mitad de bloque. | Se aplican en boundary; sin glitch; sin alloc. |
| I-AUT-03 | `ui_command_ring` | Note-on/off, bend, panic desde UI. | Ring SPSC no bloquea; comandos descartados si lleno; audio sigue. |
| I-MONO-01 | `mono_compatibility` | 10 presets, fold L+R. | Sin cancelación > 6 dB; correlación > −0.2 **[PROP]**. |
| I-MONO-02 | `mono_peak` | Fold a mono con −3 dB. | Peak ≤ 0 dBFS; sin samples fuera de [−1,1]. |
| I-MONO-03 | `stereo_width_zero` | `master_width=0`. | L==R; correlación 1.0; sin clicks. |

---

### 5.4 Identidad, macros y expresión

| ID | Test | Estímulo | Aceptación |
| --- | --- | --- | --- |
| I-ID-01 | `id_defaults_compat` | `id_*` en default, 8 s. | Render idéntico a v0.2.1 con diferencia ≤ −60 dBFS **[ID]**. |
| I-ID-02 | `id_fracture_sweep` | `id_fracture` 0→1→0, 24 s. | Etapas y transiciones con histéresis; sin saltos; sin “cambio de preset” **[ID]**. |
| I-ID-03 | `id_density_jitter_guard` | `id_density` 1.0, `id_instability` 0.2. | El sistema sube jitter o limita densidad para evitar machine-gun; sin ráfagas idénticas **[ID]**. |
| I-ID-04 | `id_void_separate_from_reverb` | `id_void` 0→1 con reverb fija. | El silencio y el ducking cambian; la reverb no es el único efecto **[ID]**. |
| I-ID-05 | `legacy_macros_offsets` | 6 macros en 0/0.5/1. | Fórmulas de §4.3 exactas; 0.5 neutro; sin NaN **[ARQ §7.11]**. |
| I-ID-06 | `id_and_macro_sum` | Macro + `id_*` en el mismo destino. | Orden determinista y clamp; sin doble aplicación **[ID]**. |
| I-ID-07 | `mpe_still_works` | 15 notas, bend/pressure/timbre. | La identidad no rompe MPE; `id_*` son globales, la expresión es por nota **[ARQ §6.1]**. |
| I-ID-08 | `modwheel_aftertouch_collapse` | CC1 y pressure 0/64/127. | Afectan colapso/identidad de forma monótona; sin zipper **[ID]**. |

## 6. Métricas de calidad de audio y umbrales

Todas las métricas se calculan sobre float antes de cuantizar. El reporte se
escribe en `FRACTURE_METRICS_OUT` como JSON y se imprime como tabla Markdown.

| ID | Métrica | Método | Umbral | Gate |
| --- | --- | --- | --- | --- |
| AQ-01 | Clicks / discontinuidad | `max_abs_diff` entre samples consecutivos en 1 ms alrededor del evento. | ≤ 0.05 en salida normalizada **[ARQ §13.5]**. | B0 |
| AQ-02 | Voice stealing | 32 note-ons con 16 voces; picos fuera de la envolvente esperada. | Sin picos > 0.1; fade 2 ms **[ARQ §13.5]**. | B0 |
| AQ-03 | DC offset | Media de los últimos 1 s tras 10 s de release. | ≤ −80 dBFS **[ARQ §13.6]**. | B0 |
| AQ-04 | Clipping | Samples fuera de [−1,1] con limiter. | 0 **[ARQ §13.6]**. | B0 |
| AQ-05 | Peak con limiter | Acorde 16 voces, ceiling −1 dB. | ≤ −1 dBFS + 0.1 dB **[ARQ §13.6]**. | B0 |
| AQ-06 | Peak por preset | 10 presets, 4 s, limiter. | ≤ −0.5 dBFS **[ARQ §13.8]**. | B1 |
| AQ-07 | RMS | 10 presets, 4 s. | Reportar; rango esperado −30..−12 dBFS **[PROP]**; nunca silencio. | B1 |
| AQ-08 | Loudness consistency | LUFS-S/LUFS-I por preset (ffmpeg `ebur128` o crate `ebur128`). | Spread ≤ 3 LU entre presets; variación short-term ≤ 2 LU **[PROP]**. | B1 |
| AQ-09 | Spectral centroid | FFT promedio, 1 s. | Monótono para `chain_tone`, `df_fracture`, `df_fold`; tolerancia 3 % **[PROP]**. | B1 |
| AQ-10 | Aliasing | Residual no armónico (§3.2). | 2×/4× según tabla §13.4 **[ARQ]**. | B0 |
| AQ-11 | Stereo correlation | Pearson L/R, 10 presets. | −1..1; core presets > −0.2; width 0 → 1.0 **[PROP]**. | B1 |
| AQ-12 | Noise floor | Idle con motores apagados, 10 s. | ≤ −100 dBFS **[PROP]**. | B2 |
| AQ-13 | THD / drive | Sine 220 Hz, drive 0/0.5/1. | THD monótono; sin alias sobre umbral. | B1 |
| AQ-14 | Reverb RT60 | Impulso, 3 modos. | ±20 % del `reverb_decay_s` **[PROP]**. | B1 |
| AQ-15 | Modal T60 | Impulso, 5 materiales. | ±15 % de `cr_decay_s`; monótono **[PROP]**. | B1 |
| AQ-16 | Envelope timing | A/D/R medidos. | ±2 % **[ARQ]**. | B0 |
| AQ-17 | Latencia | `latency_samples()`. | 0/50/50; 48 kHz ≤ 1.1 ms **[ARQ]**. | B0 |
| AQ-18 | NaN/Inf | 10 min soak. | 0 **[ARQ]**. | B2 |
| AQ-19 | IOI CV | Onsets por envolvente −30 dBFS, 8–16 s. | 0.25–0.70 en Fracture; < 0.15 grilla, > 0.95 caos **[ID]**. | B1 |
| AQ-20 | Densidad | Eventos/s en ventanas de 1 s. | 6–18/s en Fracture; ≤ 32/s absoluto **[ID]**. | B1 |
| AQ-21 | Gap ratio | `sum(gaps)/duración`. | 8–35 % en Fracture/Collapse **[ID]**. | B1 |
| AQ-22 | Silence ratio | Muestras < −60 dBFS. | 5–30 % en Void; < 2 % sin espacio negativo **[ID]**. | B1 |
| AQ-23 | Inharmonicidad | Energía no entera / total. | > 0.35 en B; > 0.55 con `id_metallic=0.85` **[ID]**. | B1 |
| AQ-24 | Crest factor | Pico/RMS en dB. | 6–14 dB en B; 8–20 dB global **[ID]**. | B1 |
| AQ-25 | Centro espectral | FFT promedio. | 2–8 kHz en Fracture; no > 10 kHz sostenido **[ID]**. | B1 |
| AQ-26 | Sub 20–60 Hz | FFT relativo al pico. | −6..−18 dB; no > −3 ni < −24 **[ID]**. | B1 |
| AQ-27 | Sub pitch drop | Centro en ventanas de 0.2 s. | ≥ 20 % durante la caída **[ID]**. | B1 |
| AQ-28 | Sub mono | Correlación L/R < 120 Hz. | > 0.8 **[ID]**. | B1 |
| AQ-29 | Spectral flux | `sqrt(Σ(\lvert X_n \rvert−\lvert X_{n−1} \rvert)²)`. | 0.1–0.6 en D **[ID]**. | B1 |
| AQ-30 | Spectral entropy | Entropía normalizada. | 0.5–0.8 en D **[ID]**. | B1 |
| AQ-31 | Freeze/grain | Longitud de freeze y granos/s. | Freeze 0.5–8 s; granos 12–50/s **[ID]**. | B1 |
| AQ-32 | Stereo width | Correlación L/R. | 0.1–0.5 en D; 0.8–1.2 perceptual **[ID]**. | B1 |
| AQ-33 | Loudness range | LRA y short-term. | LRA 6–18 LU; short-term 6–20 LU **[ID]**. | B2 |
| AQ-34 | Fatiga high-mid | Energía 4–8 kHz en 30 s. | −6..−12 dB rel.; no constante > −3 dB **[ID]**. | B2 |

Notas de método:

- **Onsets:** envolvente de energía, umbral −30 dBFS, refractory 6 ms; exportar
  tiempos y calcular IOI, CV, histograma, lag-1 y allan deviation.
- **Inharmonicidad:** `I = 1 − ΣE_parciales_enteros/ΣE_total`; comparar contra
  material de control y contra un render con `id_metallic=0`.
- **Freeze:** detectar magnitud estable con fase que cambia; no confundir con
  una cola de reverb que solo decae.

- **Clicks:** normalizar la salida del preset a peak 0.5 antes de medir para que
  el umbral 0.05 sea comparable entre presets. Medir también sin normalizar
  como diagnóstico.
- **Aliasing:** FFT 2^16 con Hann, promediado de 4 ventanas; quitar bins de
  fundamental y armónicos; reportar energía residual relativa a la fundamental.
- **Loudness:** si no se agrega dependencia Rust, usar
  `ffmpeg -i render.wav -filter_complex ebur128=peak=true -f null -` y parsear
  el resumen; el test lo marca como `#[ignore]` si `ffmpeg` no está.
- **Correlación estéreo:** `cov(L,R)/(σL·σR)` sobre 10 s; para width 0 exigir
  1.0 exacto (L==R bit-exact).
- **Peak/RMS:** reportar en dBFS con `20*log10`; el RMS no bloquea salvo
  silencio o clipping.

### 6.5 Renders R1–R6: estímulos, métricas y gates

Los seis renders del brief usan el mismo motor, semilla fija y ganancia de
comparación. No son presets: son fixtures de validación. Cada uno tiene un gate
propio.

| Render | Estímulo | Duración | Base | Métricas principales | Gate |
| --- | --- | ---: | --- | --- | --- |
| **R1 Shatter** | Micro-stutter A: C2, vel 110, 1/16; `id_fracture=0.50`, `id_shatter=0.85`, `id_density=0.65`, `id_instability=0.55`, A=0.90 | 8 s | §6.2 de preset spec | IOI CV 0.35–0.70; densidad 8–18/s; gap 8–35 %; refractory 6–12 ms; sin rachas idénticas | G-ID-1 |
| **R2 Tearing** | Metal B: acorde C2+G2; `id_metallic=0.85`, `id_tearing=0.85`, `cr_inharmonic=0.72`, `df_fold=0.45` | 10 s | §6.3 | Inharmonicidad > 0.35; crest 6–14 dB; centro 2–8 kHz; parciales en movimiento; sin espejos de bitcrush | G-ID-2 |
| **R3 Suction** | Sub C: C2 sostenido; `id_suction=0.90`, `id_collapse=0.55`, `df_sub_level=0.88`, `tc_time=0.58` | 10 s | §6.4 | Sub −6..−18 dB; pitch drop ≥ 20 %; width < 0.1 en el pico; sub mono > 0.8; no riser | G-ID-3 |
| **R4 Disintegration** | Freeze D: acorde; `id_collapse=0.72`, `id_evolution=0.65`, `tc_freeze=true`, `tc_blur=0.70` | 12 s | §6.5 | Freeze 0.5–8 s; flux 0.1–0.6; entropía 0.5–0.8; granos 12–50/s; fase cambia | G-ID-4 |
| **R5 Full Fracture** | Gesto completo A+B+C+D+E: `Temporal Shatter` | 16 s | §6.6 | IOI CV 0.25–0.70; inharmonicidad > 0.35; sub drop; silence 5–30 %; freeze; centro 2–8 kHz | G-ID-5 |
| **R6 Collapse** | C+D+E: `id_fracture=0.88`, `id_collapse=0.90`, `id_void=0.65`, `id_suction=0.70` | 12 s | §6.7 | Centro baja; freeze con recuperación; silencio 40–600 ms; ducking ≥ 12 dB; feedback estable | G-ID-6 |

Procedimiento común:

1. Render offline 48 kHz, float, 2×; repetir 44.1/96 kHz para independencia.
2. Guardar WAV, waveform PNG, espectrograma PNG y lista de eventos/onsets.
3. Calcular AQ-01..AQ-34 sobre float, antes de cuantizar.
4. Comparar contra v0.2.1 y contra un preset de control genérico.
5. Escribir `renders/identity/README.md` con la tabla de métricas.

Gates:

| Gate | Condición | Acción |
| --- | --- | --- |
| **G-ID-1** | R1 pasa IOI CV, densidad, gaps y no machine-gun. | Ajustar scheduler/jitter. |
| **G-ID-2** | R2 pasa inarmonicidad, crest y anti-bitcrush. | Ajustar CR/DF TEARING. |
| **G-ID-3** | R3 pasa sub, pitch drop, width y mono. | Ajustar C/TC/reverb. |
| **G-ID-4** | R4 pasa freeze, flux, entropía y recuperación. | Ajustar TC/CA/D. |
| **G-ID-5** | R5 pasa todos los criterios de §6.6. | Ajustar mezcla de capas. |
| **G-ID-6** | R6 pasa collapse, silencio y estabilidad. | Ajustar E/TC/VOID. |

---

## 7. Contrato de 144 parámetros y de presets

### 7.1 Contrato de parámetros

El test `parameter_contract.rs` es la fuente de verdad del contrato de §7 y de
los 11 `id_*` de la identidad.

| ID | Test | Aceptación |
| --- | --- | --- |
| I-PAR-01 | `count_is_144` | Exactamente 144 IDs en `param_map()`: 133 + 11 **[ARQ §7.1]**. |
| I-PAR-02 | `ids_unique_and_snake_case` | 144 únicos; regex `^[a-z][a-z0-9_]*$`; sin renombres. |
| I-PAR-03 | `per_engine_counts` | Main/Performance 21, DF 15, CR 14, CA 13, PT 9, TM 18, TC 15, Chain 17, Advanced 11, Identity 11. |
| I-PAR-04 | `types_match` | F32/I32/Bool según §7; enums con variantes exactas. |
| I-PAR-05 | `ranges_and_defaults` | Cada rango y default nativo coincide con §7 y §2.4; `default()` idempotente. |
| I-PAR-06 | `units_and_categories` | Unidad y categoría correctas (Main, Temporal, Synthesis, Performance, Advanced, Identity). |
| I-PAR-07 | `golden_id_list` | `tests/data/params_v2.txt` coincide byte a byte; los 11 `id_*` van al final; renombrar/eliminar falla. |
| I-PAR-08 | `snapshot_is_copy_no_alloc` | `FractureParams` es `Copy`, sin `Vec`/`Box`/`Arc`/`String`; `size_of` estable. |
| I-PAR-09 | `effective_is_finite_clamped` | `effective()` con params extremos/NaN → finito y dentro de rango. |
| I-PAR-10 | `macro_mapping_exact` | Para cada macro legacy, `d=-1/0/+1`, verificar §4.3 y clamp. |
| I-PAR-11 | `performance_offsets` | `tc_amount_eff`, `cr_res_eff`, `df_fracture_eff`; suma y clamp. |
| I-PAR-12 | `niceplug_map_matches` | `FractureParamsNicePlug::param_map()` = 144; `preview_normalized` finito y round-trip. |
| I-PAR-13 | `state_contains_all_params` | Estado guardado incluye los 144; sin campos huérfanos. |
| I-PAR-14 | `no_stale_ids_in_presets` | Todo ID de preset existe en el mapa; unknown ID falla el test. |
| I-PAR-15 | `identity_ids_at_end` | Los 11 `id_*` ocupan las últimas 11 posiciones del contrato, en el orden de §2.4. |
| I-PAR-16 | `identity_defaults` | `id_density=0.50`; el resto `0.00`; rangos 0..1; tipo F32. |
| I-PAR-17 | `identity_effective_mapping` | Las fórmulas de §4.2 producen valores finitos y clampeados. |
| I-PAR-18 | `legacy_v1_compat` | Un preset v1 sin `id_*` carga con defaults y renderiza v0.2.1. |

Conteo por motor (suma 144):

| Bloque | IDs | Conteo |
| --- | --- | ---: |
| Main + Performance | `master_*`, `limiter_*`, `voice_*`, `glide_ms`, `pitch_bend_range`, `tuning_ref_hz`, `key_track`, `velocity_sens`, `aftertouch_*`, `modwheel_collapse`, `macro_*` | 21 |
| Digital Fracture | `df_*` | 15 |
| Cinematic Resonance | `cr_*` | 14 |
| Cosmic Atmosphere | `ca_*` | 13 |
| Procedural Transient | `pt_*` | 9 |
| Temporal Modulation | `tm_*`, `tm2_*` | 18 |
| Temporal Collapse | `tc_*` | 15 |
| Chain | `chain_*`, `chorus_*`, `reverb_*` | 17 |
| Advanced | `oversample`, `quality`, `rng_seed`, `resonator_modes`, `smoothing_ms`, `dc_block_on`, `phase_random`, `voice_steal_mode`, `mono_retrigger`, `midi_channel`, `osc_drift` | 11 |
| Identity | `id_fracture` … `id_resonance` | 11 |

### 7.2 Contrato de presets

| ID | Test | Aceptación |
| --- | --- | --- |
| I-PRS-01 | `schema_v2` | `klyntone.fracture.presets` v2, `identity_version: 1`; parse_bank acepta el banco. |
| I-PRS-02 | `ten_presets` | Exactamente 10 presets iniciales + Init **[ARQ §11.3]**. |
| I-PRS-03 | `every_preset_known_ids` | Cada ID presente existe; 0 stale. |
| I-PRS-04 | `omitted_ids_use_default` | IDs omitidos resuelven al default del parámetro, no a 0 **[ARQ §13.8]**. |
| I-PRS-05 | `native_values_finite` | Todos los valores nativos finitos; bools 0/1; enums en rango. |
| I-PRS-06 | `render_identity` | 10 presets, 8 s, acorde, limiter: peak ≤ −0.5 dBFS, sin NaN, no silencio, IOI/silencio dentro de rango **[ARQ §13.8]**. |
| I-PRS-07 | `preset_audible` | Cada preset tiene al menos una fuente audible (DF/CR/CA/PT/scheduler). |
| I-PRS-08 | `apply_preset_counts` | `apply_preset` aplica todos los valores presentes; unknown se ignora; `is_finite`. |
| I-PRS-09 | `no_audio_files_in_bank` | Sin `.wav`, `.flac`, `.mp3`, samples ni `include_bytes!` de audio **[ARQ §13.8]**. |
| I-PRS-10 | `validate_py_clean` | `python3 presets/validate.py` exit 0, sin warnings. |
| I-PRS-11 | `duplicate_names_categories` | Nombres únicos; categorías declaradas; tags válidos. |
| I-PRS-12 | `preset_golden` | `presets_golden_v2.json` coincide con el banco resuelto (salvo `FRACTURE_UPDATE_GOLDEN=1`). |
| I-PRS-17 | `coverage_144` | Cada preset de fábrica tiene exactamente 144 IDs, sin extra ni faltantes. |
| I-PRS-18 | `identity_block_matches` | `identity` coincide con `values` en los 11 `id_*`. |
| I-PRS-19 | `layers_match_identity` | `layers` está dentro de ±0.10 de §4.4; máximo 3 dominantes. |
| I-PRS-20 | `silence_coherence` | `id_void ≥ 0.60` exige E ≥ 0.50 y `reverb_mix ≤ 0.45`; silence ratio esperado 5–30 %. |
| I-PRS-21 | `stage_hint_valid` | `stage_hint` en el enum y coherente con `id_fracture`. |
| I-PRS-22 | `v1_migration` | Un preset v1 carga con `id_*` defaults; no se migra automáticamente. |
| I-PRS-23 | `no_reused_v1_bank` | El banco v2 no reutiliza nombres, descripciones ni valores del banco v1. |
| I-PRS-24 | `six_stimuli_cover` | R1–R6 están cubiertos por al menos un preset y un test. |

### 7.3 Aplicación de preset y reset

| ID | Test | Aceptación |
| --- | --- | --- |
| I-PRS-13 | `apply_then_render` | Aplicar por `ParamPtr` como el editor y renderizar 2 s. |
| I-PRS-14 | `preset_epoch` | Cambio de preset incrementa epoch y resetea en el próximo bloque. |
| I-PRS-15 | `preset_idempotent` | Aplicar dos veces el mismo preset → mismo estado. |
| I-PRS-16 | `preset_switch_under_load` | Cambiar preset con 16 voces y TC/reverb activos. |

---

## 8. CI, matriz y artefactos

### 8.1 Situación actual

`.github/workflows/ci.yml` corre `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings` y
`cargo test --workspace` sobre el workspace raíz. Los plugins son workspaces
independientes y **no** forman parte de ese `--workspace`. Por lo tanto Fracture
necesita jobs explícitos, tal como advierte §2.8.

### 8.2 Matriz de jobs

| Job | Runner | Comando | Disparador | Timeout | Artefactos |
| --- | --- | --- | --- | ---: | --- |
| `fracture-fmt-clippy` | ubuntu-latest (archlinux) | `cargo fmt --check`; `cargo clippy --all-targets -- -D warnings` en ambos plugins. | push/PR | 15 min | log |
| `fracture-core-unit` | ubuntu-latest | `cargo test --release` en `klyntone-synth-core`. | push/PR | 15 min | junit |
| `fracture-unit` | ubuntu-latest | `cargo test --release --test parameter_contract --test voice_allocation --test dsp_units --test musical_midi --test temporal_sync --test state_roundtrip`. | push/PR | 25 min | junit |
| `fracture-realtime` | ubuntu-latest | `cargo test --release --test realtime_safety --test sample_rate_matrix`. | push/PR | 25 min | junit |
| `fracture-preset-contract` | ubuntu-latest | `cargo test --release --test preset_render`; `python3 presets/validate.py`. | push/PR | 15 min | junit + validate.log |
| `fracture-identity-smoke` | ubuntu-latest | `cargo test --release --test identity_scheduler --test identity_layers`. | push/PR | 20 min | junit + ioi.json |
| `fracture-identity-audio` | ubuntu-latest | `cargo test --release --test spectral_tearing --test suction_sub --test disintegration --test void_silence --test collapse_identity`. | nightly | 40 min | metrics.json, spectrograms |
| `fracture-identity-render` | ubuntu-latest | `cargo test --release --test render_identity -- --ignored --nocapture`. | nightly/manual | 45 min | `renders/identity/*.wav`, PNG, metrics.md |
| `fracture-perceptual` | self-hosted | `cargo test --release --test perceptual_ab -- --ignored --nocapture`; sesión de escucha. | release/hito | 90 min | `blind_test.md`, `ab/*` |
| `fracture-visual` | ubuntu-latest | `cargo test --release --test visual_analysis -- --ignored --nocapture`. | nightly | 30 min | `visual/*.png`, `visual.json` |
| `fracture-sample-rate` | ubuntu-latest | Matriz 4 rates × 5 blocks con `FRACTURE_SR`/`FRACTURE_BLOCK`. | nightly | 30 min | metrics.json |
| `fracture-render` | ubuntu-latest | `cargo test --release --test render_presets -- --ignored --nocapture`. | nightly/manual | 45 min | `renders/*.wav`, metrics.md |
| `fracture-audio-quality` | ubuntu-latest | `cargo test --release --test audio_quality -- --ignored --nocapture`. | nightly | 30 min | metrics.json, spectrum.png |
| `fracture-ui` | ubuntu-latest | `xvfb-run -a cargo test --release --test ui_snapshot -- --ignored --nocapture`. | PR smoke/nightly | 20 min | `ui/*.png`, diff |
| `fracture-performance` | self-hosted x86_64 | `cargo test --release --test performance -- --ignored --nocapture --test-threads=1`. | nightly | 60 min | `performance.csv`, baseline diff |
| `fracture-soak` | self-hosted | `cargo test --release --test long_run -- --ignored --nocapture --test-threads=1`. | nightly run | 120 min | `soak.log`, RSS.csv |
| `fracture-host-probe` | ubuntu-latest | bundle + `klyntone-vst3-probe` + `cargo test -p klyntone-plugin`. | nightly/release | 30 min | `probe.log`, bundle |
| `fracture-fuzz` | ubuntu-latest | `cargo +nightly fuzz run fuzz_preset_parse -- -max_total_time=300` (3 targets). | nightly | 30 min | corpus, crashes |

La matriz de sample rates se puede expresar como:

```yaml
strategy:
  matrix:
    sample_rate: [44100, 48000, 96000, 192000]
    block: [1, 32, 64, 512, 2048]
```

Para no correr 20 jobs en cada push, se corre completa en nightly y una
selección `(48000, 512)`, `(44100, 64)`, `(96000, 1)`, `(192000, 2048)` en PR.

### 8.3 Artefactos

| Artefacto | Contenido | Retención | Job |
| --- | --- | ---: | --- |
| `fracture-renders` | WAV 16-bit 48 kHz de los 10 presets + tabla peak/RMS. | 30 días | `fracture-render` |
| `fracture-identity` | WAV/PNG de R1–R6 + `ioi.json`, `spectral.json`, `silence.json`, `visual.json`. | 90 días | `fracture-identity-render` |
| `fracture-metrics` | `metrics.json` + `metrics.md` + `performance.csv`. | 90 días | render/quality/perf |
| `fracture-ui` | PNG 1280×800 por página, diff contra golden. | 30 días | `fracture-ui` |
| `fracture-probe` | `probe.log`, metadata, lista de 144 params, estado round-trip. | 90 días | `fracture-host-probe` |
| `fracture-soak` | Log de 10 min, RSS cada 10 s, contadores NaN/denormal. | 90 días | `fracture-soak` |
| `fracture-perceptual` | `blind_test.md`, rúbricas, orden aleatorio, WAV A/B. | 180 días | `fracture-perceptual` |
| `fracture-fuzz` | Corpus y crashes minimizados. | 90 días | `fracture-fuzz` |
| `fracture-bundle` | `.vst3` + `.clap` opcional + checksums. | 30 días | `fracture-host-probe` |

### 8.4 Reglas de CI

- `cargo test` siempre en `--release` para DSP y performance; en debug solo
  tests rápidos de contrato, si se necesita velocidad.
- `--test-threads=1` obligatorio en performance, soak, UI y cualquier test que
  mida tiempo o memoria.
- Los tests `#[ignore]` solo corren en jobs explícitos; nunca se "pasan" por
  ausencia.
- Un test que requiere `ffmpeg`, `xvfb`, host o hardware debe fallar con un
  mensaje claro si falta la dependencia, salvo que esté marcado B2/B3.
- El job de probe debe verificar: nombre, vendor, versión, categoría
  `Instrument|Synth`, 0 entradas de audio / 1 bus de salida estéreo, MIDI in
  true, editor 1280×800, **144 parámetros**, estado guardado/restaurado y
  render offline no silencioso (Apéndice B).
- El bundle se genera con `./scripts/bundle-linux.sh`; se valida con `nm -D`
  para `GetPluginFactory`/`ModuleEntry`/`ModuleExit` si aplica.

---

## 9. Criterios de aceptación y gates de release

### 9.1 Definición de "test aceptado"

Un test se considera aceptado cuando:

1. tiene ID y nombre descriptivo;
2. falla por la razón correcta (no por ausencia de fixture);
3. imprime métricas útiles con `--nocapture`;
4. no depende de orden de ejecución ni de estado global;
5. tiene umbral explícito y proveniencia ([ARQ], [PROP] o [ID]);
6. en caso de ser lento, está `#[ignore]` con comando documentado;
7. actualiza el README del plugin si cambia un umbral.

### 9.2 Criterios por área

| Área | Criterio de aceptación | Gate |
| --- | --- | --- |
| Contrato de params | 144 IDs, tipos, rangos, defaults, enums, golden estable. | G1 |
| Presets | 10 presets, 144 IDs, schema v2, 8 s, peak ≤ −0.5 dBFS, sin NaN, `validate.py` limpio. | G1/G3 |
| DSP unitario | Pitch ±1 cent, envelopes ±2 %, filtros estables, RNG bit-exact. | G1 |
| Aliasing | 2×/4× según §13.4 en saw, fold, transient. | G1/G2 |
| Voces/MPE | 16 voces, stealing determinista, 15 notas MPE, sustain, note IDs. | G1 |
| Tiempo real | 0 allocs, 0 locks, 0 I/O, sin pánico en process; bloques 1..2048 y >2048. | G1 |
| Sample rates | 4 rates × 5 blocks sin crash; pitch ±1 cent; envelope ±2 %. | G2 |
| Audio quality | Clicks ≤ 0.05, DC ≤ −80 dBFS, 0 clipping, peak ≤ −1 dBFS, loudness ≤ 3 LU. | G2 |
| Identidad | IOI CV, densidad, gaps, silencio, capas, tearing, succión, desintegración, collapse. | G-ID-1..6 |
| Perceptual | Identidad, tiempo, capas, no-genérico, preferencia, fatiga. | G-I1..G-I4 |
| Waveform/spectrograma | Historia visible, parciales móviles, bandas separadas, void visible. | G-ID-5/G-ID-6 |
| Performance | Todos los escenarios bajo el límite de fallo; sin regresión > 15 %. | G2/G3 |
| Memoria | ≤ 24 MiB @2×, ≤ 40 MiB @4×, 0 growth. | G3 |
| Soak | 10 min sin NaN/Inf/denormals; 100 ciclos de preset. | G3 |
| Host/probe | Bundle carga, 144 params, estado, render no silencioso. | G3 |
| UI | 1280×800, 8 páginas, foco/teclado, contraste ≥ 4.5:1, sin recortes. | G2/G3 |
| Fuzz | Sin crashes en 3 targets; corpus estable. | G3 |

### 9.3 Gates

| Gate | Cuándo | Obligatorio | Criterio |
| --- | --- | --- | --- |
| **G0 — WP local** | Al cerrar cada WP | Sí | `fmt`, `clippy -D warnings`, `cargo test --release`, `build --release --locked`; test nuevo o actualizado **[ARQ §14.3]**. |
| **G1 — PR** | Cada push/PR | Sí | Jobs `fracture-fmt-clippy`, `fracture-core-unit`, `fracture-unit`, `fracture-realtime`, `fracture-preset-contract`, `fracture-identity-smoke`; 0 allocs; contrato 144; preset contract. |
| **G2 — Nightly** | Cada noche | Sí para merge | Sample-rate matrix completa, render offline, audio quality, identity audio, visual, UI snapshot, performance en referencia, fuzz. |
| **G3 — Release** | Antes de tag | Sí | Soak 10 min, 100 ciclos, bundle+probe+validate, memoria, loudness, R1–R6, matriz manual de host/DAW, escucha. |
| **G4 — Post-release** | Después de publicar | No bloquea | Telemetría local de `nan_events`, crashes, reportes de usuarios; se convierte en test de regresión. |
| **G-ID-1..6** | Nightly/release | Sí para identidad | R1–R6 pasan sus métricas de §6.5. |
| **G-I1** | Hito de identidad | Sí | S1/S2 pasan identidad y tiempo. |
| **G-I2** | Hito de identidad | Sí | S3 pasa no-genérico y musicalidad. |
| **G-I3** | Hito de identidad | Sí | S4/S5 pasan freeze y silencio. |
| **G-I4** | Release de identidad | Sí | A/B global ≥ 60 % de preferencia y fatiga ≥ 30 min. |

### 9.4 Matriz manual de release (B2)

| Caso | Herramienta | Criterio |
| --- | --- | --- |
| VST3 en Reaper/Ardour/Bitwig | Host real, 48 kHz, buffer 128/512 | Carga, 144 params, editor, MIDI, transporte, estado. |
| CLAP opcional | Host con CLAP | Misma identidad y render. |
| MPE físico | Controlador MPE | 15 notas, bend/pressure/timbre por nota. |
| Sample rates reales | Interfaz 44.1/48/96/192 | Sin drift, pitch correcto, latencia reportada. |
| Editor X11/Wayland | `--open-editor` con `KLYNTONE_EDITOR_PARENT` | 1280×800, sin recortes, foco, HiDPI. |
| Escucha A/B | Monitores/auriculares | 10 presets, R1–R6, colapso, freeze, materiales, loudness. |
| Escucha de fatiga | Sesión de 30 min | Sin dureza en 4–8 kHz antes de 10 min. |
| Estrés de sesión | 8 instancias, 16 voces c/u | Sin xruns; CPU/memoria dentro de presupuesto. |

### 9.5 Criterio de "release candidate"

Un RC se acepta solo si:

1. G1 y G2 están verdes;
2. G3 completo, incluida la matriz manual;
3. G-ID-1..6 y G-I1..G-I4 verdes;
4. no hay regresiones de performance > 15 % contra el baseline;
5. el bundle pasa el probe con 144 params y render no silencioso;
6. `validate.py` no emite warnings;
7. los 10 WAV de QA y los 6 renders de identidad existen y su tabla de
   métricas está en `renders/README.md` y `renders/identity/README.md`;
8. los riesgos abiertos de §10 tienen responsable y mitigación.

---

## 10. Riesgos de testing y qué requiere hardware/host real

| Riesgo | Impacto | Mitigación | ¿Hardware/host? |
| --- | --- | --- | --- |
| Diferencias de FMA/CPU impiden bit-exact entre máquinas | Tests de determinismo falsos negativos | Bit-exact solo misma máquina; entre máquinas usar cents/dB/% y `total_cmp`. | No |
| CI compartido con CPU variable | Performance ruidosa, falsos fallos | Performance en self-hosted; 3 pasadas, mediana; B3 en shared. | No |
| Contenedor sin dispositivo de audio | No se prueba latencia real ni xruns | Offline + host real en release; marcar B2. | Sí |
| Probe actual usa 2 in/2 out y el render VST3 de instrumentos no está completo | No valida audio del bundle | Extender probe o usar render del `Engine` como fuente de verdad; host test valida metadata/params/estado. | Sí (host) |
| Editor nativo bloquea o requiere X11/Wayland | UI headless no cubre integración | `xvfb-run` para snapshot; prueba manual con `--open-editor`. | Sí |
| egui/wgpu/fonts producen snapshots distintos | UI test flaky | Fuente fija, renderer software, tolerancia perceptual, golden por versión. | No |
| Umbrales de loudness/LUFS requieren implementación | Test no ejecutable sin dependencia | `ffmpeg ebur128` o crate; marcar `#[ignore]` si falta. | No |
| Materiales/colapso son subjetivos | Tests verdes pero producto sin identidad | Escucha A/B obligatoria en G3; presets extremos; panel de escucha. | Sí (escucha) |
| Stutter cae en grilla 1/16 | Identidad genérica | IOI CV, histograma log-normal y lag-1 en I-SCH-01/02. | No |
| Machine-gun por densidad alta | Fatiga y rechazo | I-SCH-05, cupo de 18/s en Fracture, compensación de jitter. | No |
| Tearing deriva a bitcrush | Textura digital | I-TEAR-03, residual de alias y espejos estables. | No |
| Succión deriva a riser | Efecto de festival | I-SUC-06, pitch antes que nivel, destino E obligatorio. | No |
| Freeze deriva a reverb | No hay tiempo | I-DIS-02/07, magnitud congelada con fase que cambia. | No |
| Silencio deriva a mute | No hay vacío | I-VOID-05, corte/hold/release/bloom, ducking medido. | No |
| Capas compiten en 2–8 kHz | Fatiga | I-LAY-02/04, I-TEAR-09, separación y damping. | No |
| R1–R6 no cubren la identidad | Falsa confianza | I-PRS-24, matriz de gates G-ID-1..6. | No |
| MPE real varía por controlador/DAW | Cobertura incompleta | Matriz manual con al menos un controlador; tests sintéticos por note ID. | Sí |
| Soak de 10 min en CI es lento/caro | Se saltea | Job nightly dedicado; cache; timeout 120 min. | No |
| Medición de memoria RSS ruidosa | Falsos negativos | Medir tras warmup; permitir ±1 MiB; reportar además allocation count. | No |
| Golden files se actualizan por accidente | Contrato deriva | `FRACTURE_UPDATE_GOLDEN` prohibido en CI; revisión de diff obligatoria. | No |
| v1 solo Linux x86_64 | Sin cobertura macOS/Windows/ARM | Declarar límite; no prometer tests multiplataforma. | No |
| Plugin scanner/cache del host | Falsos fallos por cache vieja | Tests de `discovery`/`cache` existentes; limpiar cache en job. | No |
| Denormals en ARM | CPU distinta | v1 x86_64; si se porta, repetir soak y flush. | No |

### 10.1 Lo que no se puede validar sin host real

- Carga del bundle en un DAW y ciclo de vida del editor.
- Automatización del host con IDs reales y curvas del DAW.
- Transporte del host con posición exacta, loop y time signature.
- Latencia reportada y compensación en el host.
- Estado guardado/restaurado por el proyecto del DAW.
- Comportamiento de MPE del DAW (canales miembro, note IDs).
- Xruns y carga de CPU con buffer pequeño en una interfaz real.
- Percepción de loudness y carácter en monitores.

---

## Apéndice A — Trazabilidad WP → tests

### A.1 Baseline v0.2.1 — WP0–WP14

| WP | Entrega | Tests mínimos |
| --- | --- | --- |
| WP0 | Scaffolding, CI, theme, bundler | build, fmt/clippy, `validate.py` esqueleto, 12 tests de `klyntone-synth-core`. |
| WP1 | Contrato baseline de 133 IDs | `parameter_contract`, golden de IDs/defaults, grupos 21/15/14/13/9/18/15/17/11. |
| WP2 | Voice manager, MPE, state | `voice_allocation`, `engine_smoke`, `block_split`, `latency`, `event_mapping`. |
| WP3 | Digital Fracture | U-OSC-01..07, U-DF-01..07, U-PM-01..03, I-DF-01..04. |
| WP4 | Cinematic Resonance | U-FLT-01..09, decay/modes/inharmonicidad, AQ-15. |
| WP5 | Cosmic Atmosphere | U-NOI-01..05, formantes, air voices, choir/octave. |
| WP6 | Procedural Transient | U-PT-01..06, caracteres, velocity, routing. |
| WP7 | Temporal Modulation | U-TM-01..10, sync/fallback, chaos, fase por voz. |
| WP8 | Temporal Collapse | U-TC-01..09, freeze, feedback, time mapping, L-01/L-04. |
| WP9 | Chain y limiter | U-CH-01..12, DC, width, limiter, AQ-01..08/AQ-10..14. |
| WP10 | Wrapper VST3, estado, latencia | probe, `plugin_state`, latencia 0/50/50, 133 params host. |
| WP11 | Editor de 8 páginas | UI-01..12, cobertura 133, snapshots, accesibilidad. |
| WP12 | Presets y validador | `preset_schema`, `preset_render`, `validate.py`, 11 presets × 133 IDs. |
| WP13 | Packaging, scanner, instalación | bundle, `nm -D`, PKGBUILD, install-user, scanner/discovery. |
| WP14 | QA, performance, soak y renders | P-01..12, sample_rate_matrix, preset_cycles, loudness_mono, soak 600 s. |

### A.2 Ola v2 — R0–R10

| R | Entrega | Tests mínimos |
| --- | --- | --- |
| R0 | Research, baseline A/B y protocolo perceptual | renders v0.2.1, protocolo ciego, rúbrica, `V-G0`. |
| R1 | Contrato 144, bypass y migración | I-PAR-01..18, I-PRS-01..12, null test `id_fracture=0`, `V-G1`. |
| R2 | `texture_core` + Shatter (A) | I-SCH-01..14, I-LAY-01..04, I-RTI-01..08, `V-G2`. |
| R3 | Tearing (B) | I-TEAR-01..09, I-LAY-05, inarmonicidad y pitch drift. |
| R4 | Suction (C) | I-SUC-01..08, I-LAY-06, sub drop, width, mono sub. |
| R5 | Disintegration (D) | I-DIS-01..08, I-LAY-07, freeze, grano, recuperación. |
| R6 | Impact / Void (E) | I-VOID-01..08, I-LAY-08, silencio, ducking, bloom. |
| R7 | Collapse choreography + 11 controles | I-COL-01..08, etapas, histéresis, mapeo de los 11 `id_*`. |
| R8 | Integración/plugin y bypass runtime | I-RTI, I-STATE, probe 144, null test, `V-G5`. |
| R9 | UI/presets de identidad | UI-01..12, I-PRS-13..24, schema v2, `validate.py`. |
| R10 | QA perceptual, renders y métricas | R-VIS-01..06, R-LM-01..08, H-PER-01..07, AQ-19..34, `V-G6`. |

## Apéndice B — Trazabilidad arquitectura → tests

| Sección | Qué define | Tests |
| --- | --- | --- |
| §2.8 | Tests existentes y faltantes | Estructura §2, todos los niveles. |
| §6.1 | Voice manager, stealing, MPE | I-VM-01..12. |
| §6.2 | Digital Fracture, PolyBLEP, fold | U-OSC, U-DF, U-PM, I-DF. |
| §6.3 | Resonadores modales | U-FLT-01..09. |
| §6.4 | Cosmic Atmosphere | U-NOI, AQ-09, U-OSC. |
| §6.5 | Procedural Transient | U-PT-01..06. |
| §6.6 | Temporal Modulation | U-TM-01..10. |
| §6.7 | Temporal Collapse | U-TC-01..09. |
| §6.8 | Chain | U-CH-01..12. |
| §7 | 144 parámetros, macros, curvas | I-PAR-01..18, I-SM-01..06. |
| §8 | Contratos Rust | I-PAR-08, I-STATE-01..05, I-RT-01..09. |
| §9 | Real-time safety | I-RT, I-BLK, I-SR, I-ST, L, P. |
| §13 | Objetivos medibles | AQ-01..34, P-01..12. |
| §14 | R0–R10 y regla de integración | Apéndice A.2, `V-G0`..`V-G6`. |
| Apéndice B | Comandos de validación | §2.2, §8.2. |
| Identidad §2 | Capas A–E | I-LAY-01..12. |
| Identidad §3–§6 | Scheduler, gaps, silencio, reset/lock | I-SCH-01..14. |
| Identidad §7 | Los 11 controles | I-PAR-15..18, I-ID-01..08. |
| Identidad §9 | A/B y métricas | H-PER-01..07, AQ-19..34. |
| Identidad §10 | Riesgos de glitch genérico | I-SCH-05, I-TEAR-03, I-SUC-06, I-VOID-06. |
| Sound design §2–§6 | Recetas A–E | I-TEAR, I-SUC, I-DIS, I-VOID, I-COL. |
| Sound design §8 | Presets R1–R6 | I-PRS-17..24, §6.5. |

## Apéndice C — Checklist de revisión de un test nuevo

- [ ] ¿Tiene ID y nombre que describe la propiedad?
- [ ] ¿Fija seed, transporte, sample rate, bloque y oversampling?
- [ ] ¿El umbral tiene proveniencia [ARQ], [PROP] o [ID]?
- [ ] ¿Falla si se rompe la propiedad, no solo si falta un archivo?
- [ ] ¿Corre en < 30 s o está `#[ignore]` con comando?
- [ ] ¿No usa red, reloj del sistema ni estado global?
- [ ] ¿No aloca dentro de `process`?
- [ ] ¿Reporta métricas con `--nocapture`?
- [ ] ¿Actualiza README/`renders/README.md` si cambia un umbral?
- [ ] ¿Está mapeado a un WP y a un gate?
