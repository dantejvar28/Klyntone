# Fracture — documentación de planificación

Sintetizador cinematográfico autónomo para Klyntone. **Estado: implementado y
empaquetado como Fracture v0.2.1 para Linux x86_64; el estado de release y las
desviaciones están en [STATUS](TEMPORAL_FRACTURE_STATUS.md).**

## Documentos

| Documento | Contenido |
| --- | --- |
| [Estado de release v0.2.1](TEMPORAL_FRACTURE_STATUS.md) | Estado WP0–WP14, evidencia de tests/bundle/probe/CPU/renders/soak, gates ejecutados, desviaciones y blockers reales. |
| [Arquitectura](TEMPORAL_FRACTURE_ARCHITECTURE.md) | Producto, hallazgos del repo, integración VST3, módulos, flujo de señal, 6 motores, contrato de 133 parámetros, interfaces Rust, real-time, UI, presets, empaquetado, work packages y criterios de aceptación. |
| [DSP spec](TEMPORAL_FRACTURE_DSP_SPEC.md) | Algoritmos, ecuaciones, pseudocódigo, mapeo de parámetros, CPU, anti-aliasing, RNG, collapse, tests DSP e interfaces de audio. |
| [Plan de implementación](TEMPORAL_FRACTURE_IMPLEMENTATION_PLAN.md) | WP0–WP14, dependencias, paralelización, complejidad para agentes (Alta/Media/Baja), milestones, DoD y trazabilidad. |
| [UI spec](TEMPORAL_FRACTURE_UI_SPEC.md) | Concepto “tiempo fracturado”, layout 1280×800, 7 páginas, componentes, visualizadores, interacción, accesibilidad y contratos UI↔audio. |
| [Preset spec](TEMPORAL_FRACTURE_PRESET_SPEC.md) | 10 presets + Init, schema JSON, 133 valores por preset, reglas de macros, validación y criterios musicales. |
| [Test plan](TEMPORAL_FRACTURE_TEST_PLAN.md) | 8 niveles de tests, 186 casos, DSP/real-time/MIDI/audio quality, CI, gates y umbrales. |
| [Riesgos](TEMPORAL_FRACTURE_RISKS.md) | 64 riesgos, 10 decisiones abiertas, 11 spikes, top 10, plan de validación temprana y legal. |

## Mockups

![Fracture — MAIN](../../plugins/klyntone-fracture/design/mockup-main.png)

- [MAIN](../../plugins/klyntone-fracture/design/mockup-main.png): macros, campo temporal, voces/MPE, ribbon, teclado.
- [ADVANCED](../../plugins/klyntone-fracture/design/mockup-advanced.png): DF, CR, CA, PT, TM/TC, OUTPUT/chain.
- [Especificación de diseño](../../plugins/klyntone-fracture/design/README.md).

## Decisiones clave

- **Plugin nuevo:** `plugins/klyntone-fracture`, VST3 con `nice-plug` 0.4.2 +
  `nice-plug-egui` 0.6.0 + egui 0.37 y `klyntone-plugin-common`. CLAP opcional.
- **Core compartido:** `plugins/klyntone-synth-core` para DSP reutilizable, sin
  UI/audio del host; no duplicar NOCTYRA.
- **Sin samples ni audio input:** todo el sonido es DSP procedural.
- **16 voces, MPE, host tempo.**
- **133 parámetros estables** y 11 presets (Init + 10 originales).
- **UI 1280×800** con 8 páginas y scale-to-fit por `TSTransform`, sin
  `set_zoom_factor`.
- **Roadmap:** 15 work packages organizados por complejidad para agentes,
  dependencias y paralelización; sin cuantificar tiempo ni esfuerzo.
- **Ejecución con agentes:** cada WP declara complejidad Alta/Media/Baja, sus
  dependencias y qué WPs pueden ejecutarse en paralelo. El plan no usa
  duraciones: la unidad de avance es el gate y la evidencia.
- **Paralelización:** tras WP0–WP2, los motores DSP (WP3–WP9) corren en
  paralelo; UI, presets y packaging arrancan desde contratos congelados.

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

No se hizo commit de estos documentos.
