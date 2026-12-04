# Licencias de terceros — Klyntone NOCTYRA

Klyntone NOCTYRA se distribuye bajo **GPL-3.0-or-later** (ver el `LICENSE` de la
raíz del repositorio). Este archivo resume las dependencias de terceros que se
enlazan o se embeben en el plugin. Los textos completos de cada licencia están
en sus proyectos de origen; el plugin no las redistribuye en este repositorio
salvo las fuentes indicadas.

## Framework de plugins

- **nice-plug 0.4.2 / nice-plug-core / nice-plug-egui 0.6.0 / nice-plug-derive**
  — **ISC**. Base del plugin VST3 y del host de la UI.
- **vst3** (bindings Rust del VST3 SDK de Steinberg) — el SDK de VST3 se
  distribuye bajo **GPL-3.0** (licencia dual con la licencia propietaria de
  Steinberg). Klyntone NOCTYRA usa la opción GPL-3.0, compatible con la licencia
  del plugin.
  VST es una marca registrada de Steinberg Media Technologies GmbH; Klyntone no
  está afiliado a Steinberg.

## Interfaz

- **egui / eframe / egui-wgpu** — **MIT OR Apache-2.0**.
- **raw-window-handle / winit** (a través de `nice-plug-egui`) — **MIT OR
  Apache-2.0**.

## Datos y presets

- **serde / serde_json** — **MIT OR Apache-2.0**. Parseo del banco de presets
  embebido (`presets/presets.json`).
- **Presets:** los 50 presets del banco —incluido el pack cinematográfico 41–50
  con **Atomic Brass**— son originales de Klyntone, con 132 valores nativos sobre
  IDs estables. No se incluyen presets de terceros.

## Tipografías

- **Inter** — **SIL Open Font License 1.1 (OFL-1.1)**.
- **JetBrains Mono** — **SIL Open Font License 1.1 (OFL-1.1)**.

Se embeben como subconjuntos estáticos en el binario desde
`assets/fonts/`; las licencias OFL permiten el empaquetado junto al software.
Los textos de licencia están en `assets/fonts/Inter-OFL.txt` y
`assets/fonts/JetBrainsMono-OFL.txt`.

## Audio y samples

- **Sin samples.** El motor es DSP propio en Rust: osciladores, ruido, filtros,
  envelopes y efectos se generan en tiempo real. El plugin no redistribuye audio
  ni librerías de samples; el banco de presets embebido es original.
- **Sin dependencias de audio externas** para el motor.

## Marcas

VST es una marca registrada de Steinberg Media Technologies GmbH. “Yamaha”,
“CS-80” y los nombres de productos de terceros pertenecen a sus respectivos
titulares. Klyntone NOCTYRA es un instrumento original inspirado en el carácter
del CS-80; no está afiliado ni avalado por Yamaha ni por Arturia.
