# Fracture — documentación de planificación

Sintetizador cinematográfico autónomo para Klyntone. **Baseline implementado y
empaquetado: Fracture v0.2.1 para Linux x86_64** (contrato de 133 IDs, 6 macros
legacy y 11 presets). **Target v2 “Cinematic Temporal Distortion”: implementado y empaquetado
localmente, pendiente de validación perceptual y host/DAW** (144 IDs,
11 controles de identidad, 14 presets, capas A–E y ola R0–R10). La evidencia de release está en
[STATUS](TEMPORAL_FRACTURE_STATUS.md).

## Baseline v0.2.1 vs target v2

| Dimensión | Baseline v0.2.1 (implementado) | Target v2 (en árbol de trabajo) |
| --- | --- | --- |
| Estado | Release candidate Linux x86_64; WP0–WP14 cerrados (WP14 con desviaciones documentadas) | Implementado y empaquetado local: 144 IDs, motor de identidad, presets v2, página IDENTITY, bundle y probe; pendiente R10 perceptual y host/DAW |
| Contrato | 133 IDs host y schema v1; 11 presets (Init + 10) | 144 IDs = 133 heredados + 11 `id_*`; schema de presets v2 (Init + 13, 14 presets) |
| Superficie de control | 6 macros de performance: `macro_fracture`, `macro_resonance`, `macro_atmosphere`, `macro_collapse`, `macro_motion`, `macro_tone` | 11 controles de identidad (4 macros, 6 motores, 1 híbrido): FRACTURE, SHATTER, DENSITY, INSTABILITY, METALLIC, SUCTION, TEARING, COLLAPSE, EVOLUTION, VOID, RESONANCE |
| Organización perceptual | 6 motores DSP; los macros actúan como offsets lineales | Capas A–E (Temporal Shatter, Metallic Tearing, Spatial Suction, Spectral Disintegration, Cinematic Impact / Silence) y 5 etapas (Instability, Temporal Distortion, Fracture, Collapse, Void) |
| Ejecución | Work packages WP0–WP14; gates G0–G3 | Ola R0–R10; gates V-G0..V-G6; R1–R9 implementados, R10 y empaquetado pendientes |
| Criterio de aceptación | Suite release, renders, soak, bundle/probe y packaging | Protocolo de escucha A/B ciego de `SONIC_IDENTITY` §9; ningún preset v2 se promueve antes de R10 |

La compatibilidad es explícita: con los 11 `id_*` en su default (`id_density`
0,50; el resto 0,00), el motor v2 debe reproducir el audio de v0.2.1. Los 133 IDs
heredados conservan ID, rango, default y significado; los 11 controles nuevos se
agregan al final del contrato. Los 6 macros del baseline se conservan como offsets de
performance.

## Documentos

| Documento | Contenido |
| --- | --- |
| [Estado: baseline v0.2.1 y rediseño v2](TEMPORAL_FRACTURE_STATUS.md) | Evidencia de release v0.2.1 (WP0–WP14, tests, bundle, probe, CPU, renders, soak, gates, desviaciones y blockers) y estado de la implementación v2 en el árbol. |
| [Identidad sonora v2](TEMPORAL_FRACTURE_SONIC_IDENTITY.md) | Target “Cinematic Temporal Distortion”: invariantes perceptuales y anti-targets, capas A–E, 5 etapas, scheduler C0–C4, los 11 controles, migración a 144 IDs y protocolo de escucha A/B. Diseño, no implementación. |
| [Sound design reference v2](TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md) | Recetas por capa A–E, cadena de señal, gain staging, ducking, curvas de los 11 controles, presets de referencia y detección de “modo genérico”. Diseño, no implementación. |
| [Arquitectura](TEMPORAL_FRACTURE_ARCHITECTURE.md) | Arquitectura objetivo v2: producto, integración VST3, módulos, flujo de señal, 6 motores heredados, contrato 144 (baseline 133), interfaces Rust, real-time, UI, presets, empaquetado, work packages y criterios de aceptación. |
| [DSP spec](TEMPORAL_FRACTURE_DSP_SPEC.md) | Algoritmos, ecuaciones, pseudocódigo, mapeo de parámetros, CPU, anti-aliasing, RNG, collapse, tests DSP e interfaces de audio; camino heredado DF/CR/CA/PT/TM/TC/Chain y extensión v2 para las capas A–E. |
| [Plan de implementación](TEMPORAL_FRACTURE_IMPLEMENTATION_PLAN.md) | Fase A implementada (WP0–WP14, baseline v0.2.1) y Fase B (ola R0–R10) implementada hasta R9; R10 perceptual y host/DAW pendientes. |
| [UI spec](TEMPORAL_FRACTURE_UI_SPEC.md) | UI objetivo v2: concepto “tiempo fracturado”, layout 1280×800, 8 páginas con rail IDENTITY de 11 controles, componentes, visualizadores, interacción, accesibilidad y contratos UI↔audio. |
| [Preset spec](TEMPORAL_FRACTURE_PRESET_SPEC.md) | Banco v2 `Init + 13` (14 presets), schema JSON v2, 144 valores por preset, reglas de capas y controles, validación y criterios musicales (baseline v0.2.1: 11 presets × 133 IDs). |
| [Test plan](TEMPORAL_FRACTURE_TEST_PLAN.md) | Plan de pruebas v2: 10 niveles (unit, integration, render, identity, perceptual, host, UI, performance, long-run y fuzz/property), umbrales, gates y criterios de aceptación; no reclama resultados v2. |
| [Riesgos](TEMPORAL_FRACTURE_RISKS.md) | 64 riesgos del baseline + 9 riesgos nuevos de la ola v2, decisiones abiertas, spikes, top 10, plan de validación temprana y legal. |

## Mockups

![Fracture — MAIN](../../plugins/klyntone-fracture/design/mockup-main.png)

Los mockups corresponden al **target v2 “Cinematic Temporal Distortion”**:
rail IDENTITY con los 11 controles `id_*`, Event Field de agujero negro y
matriz A–E. Son la referencia visual del target. En egui ya existe la
**página IDENTITY** con los 11 controles, la navegación de 8 páginas y el editor
1280×800; el Event Field completo del mockup y la rail global siguen como
referencia de diseño. La captura `editor-real.png` corresponde al editor actual.

- [MAIN](../../plugins/klyntone-fracture/design/mockup-main.png): rail IDENTITY, Event Field, carriles A–E, etapas, freeze/collapse, voces/MPE y teclado.
- [ADVANCED](../../plugins/klyntone-fracture/design/mockup-advanced.png): matriz A–E, scheduler, tearing espectral, sub suction, collapse/void y OUTPUT/chain.
- [Especificación de diseño](../../plugins/klyntone-fracture/design/README.md).

## Saw Tear (T1–T6)

El gesto Saw Tear está implementado por voz con bypass exacto en
`id_tearing = 0` y un tope de 8 voces con tear simultáneo. El banco de 14
presets incluye las tres variantes experimentales:

- **Saw Tear** (Glass): 19 → 4,1 Hz en 2,7 s, duty 0,64, depth 0,82.
- **Razor Shard** (Glass): 26 → 3,1 Hz en 3,0 s, duty 0,52, depth 0,96.
- **Saw Tear Hybrid** (Hybrid): 22 → 3,7 Hz en 2,8 s, duty 0,59, depth 0,88.

La página IDENTITY muestra los readouts `TEAR start->end Hz · duración · D
profundidad` y `TEAR VOICES n/8`. La evidencia automatizada está cerrada
(`tear_integration`, `tear_performance`, suite release); la A/B humana sigue
pendiente antes de promover o retirar variantes. Ver
[STATUS](TEMPORAL_FRACTURE_STATUS.md) §2.7 y el
[plan de Saw Tear](TEMPORAL_FRACTURE_SAW_TEAR_PLAN.md).

## Decisiones clave

- **Plugin nuevo:** `plugins/klyntone-fracture`, VST3 con `nice-plug` 0.4.2 +
  `nice-plug-egui` 0.6.0 + egui 0.37 y `klyntone-plugin-common`. CLAP opcional.
- **Core compartido:** `plugins/klyntone-synth-core` para DSP reutilizable, sin
  UI/audio del host; no duplicar NOCTYRA.
- **Sin samples ni audio input:** todo el sonido es DSP procedural.
- **16 voces, MPE, host tempo.**
- **Baseline v0.2.1:** contrato de 133 IDs estables, 6 macros legacy y 11 presets
  (Init + 10 originales). Es el baseline de comparación, no el target v2.
- **Target v2:** contrato de 144 IDs (133 + 11 `id_*`), 11 controles de identidad,
  capas A–E, 5 etapas y ola R0–R10. Implementado, empaquetado e instalado localmente;
  falta la validación perceptual/host de R10.
- **Bypass de compatibilidad:** con todos los `id_*` en default, el audio debe ser
  el de v0.2.1; los presets v1 conservan su significado.
- **UI 1280×800** con 8 páginas y scale-to-fit por `TSTransform`, sin
  `set_zoom_factor`.
- **Roadmap:** Fase A con 15 work packages (implementada); Fase B con R0–R10
  (implementada en el árbol hasta R9), dependencias, paralelización y gates. Sin
  cuantificar tiempo ni esfuerzo.
- **Ejecución con agentes:** cada WP/R declara complejidad Alta/Media/Baja, sus
  dependencias y qué trabajo puede ejecutarse en paralelo. La unidad de avance es
  el gate y la evidencia.
- **Paralelización:** tras WP0–WP2, los motores DSP (WP3–WP9) corren en
  paralelo; UI, presets y packaging arrancan desde contratos congelados. En v2,
  R0 y R1 serializan; R2 congela `texture_core`; R3–R6 corren en paralelo y
  R7–R10 serializan la integración y la validación perceptual.

## Cierre de release v0.2.1

- WP0–WP13 cerrados; WP14 cerrado con desviaciones documentadas.
- Gates G0 y G1 local cumplidos; G2 cubierto salvo fuzz/property; G3 parcial.
- Evidencia ejecutada: suite release, matriz de sample rates, 100 ciclos de
  preset, renders QA, LUFS/true peak/mono, soak real de 600 s, CPU, bundle,
  probe, `validate.py`, `makepkg --printsrcinfo`, AppDir y helpers con `HOME`
  temporal.
- Pendientes reales: `appimagetool` para el AppImage, hardware de referencia de
  8 núcleos, matriz manual host/DAW/MPE/escucha, memoria RSS, fuzz/property y
  el loudness quedó en 2.0 LU de spread (objetivo ≤ 3 LU).

Esta evidencia valida **solo el baseline v0.2.1**; no valida la identidad v2, que
no está implementada. No se hizo commit de estos documentos.
