# Estado del proyecto

Actualizado: 2026-11-17

## Fase actual: F0 — Fundaciones

| Componente | Estado | Notas |
|---|---|---|
| Workspace/crates | ✅ Hecho | 8 crates, edition 2024 |
| `klyntone-core` | ✅ Hecho | Modelo, undo/redo, serialización, 12 tests |
| `klyntone-dsp` | ✅ Hecho | EQ, compresor, limiter, gate, procesos, 15 tests |
| `klyntone-audio` | 🚧 En curso | Subagente de audio |
| `klyntone-media` | 🚧 En curso | Subagente de media/FFmpeg |
| `klyntone-plugin` | 🚧 En curso | Subagente de scanner |
| `klyntone-plugin-vst2` | 🚧 En curso | Subagente de VST2 |
| `klyntone-ui` | 🚧 En curso | Timeline y monitor escritos; falta compilar contra media/audio |
| `klyntone-app` | ⏳ Pendiente | Se integra al recibir audio/media |

## Entorno

- CachyOS, kernel 7.3, Rust 1.100, FFmpeg 9.0.2.
- Wayland (Hyprland) + XWayland, NVIDIA GTX 1650.
- ALSA/JACK disponibles.
- yabridge 5.x con SPAN VST3 puenteado en `~/.vst3/yabridge`.
- Edirol Orchestra VST2 **no está instalado** actualmente en el prefix de Wine;
  el host VST2 se probará con un plugin mock y luego con Edirol cuando esté
  disponible.

## Bloqueos / decisiones pendientes

- Confirmar que Edirol Orchestra se pueda instalar y puentear con yabridge.
- Validar la API de `ffmpeg-next 9.1` contra FFmpeg 9 (el subagente de media lo
  está resolviendo).
- Decidir el crate de hosting VST3/CLAP definitivo tras el spike
  (`vst3-host`/`clack-host` vs `truce-rack`).
- Definir la lista final de efectos extra además de EQ/compresor/limiter/gate:
  reverb, delay, saturación, chorus, de-esser (el usuario pidió todos).

## Criterios de aceptación de F0

- [ ] La app abre en Hyprland/Wayland.
- [ ] Reproduce audio sin glitches.
- [ ] Muestra video 1080p en el panel embebido.
- [ ] Carga SPAN (VST3) y un VST2 mock.
- [ ] `cargo test --workspace` en verde.
- [ ] `cargo clippy` sin warnings.
- [ ] Medición de CPU/latencia documentada.
