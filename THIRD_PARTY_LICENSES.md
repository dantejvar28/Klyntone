# Licencias de terceros

Klyntone se distribuye bajo GPL-3.0-or-later. Este archivo resume las
dependencias relevantes; los textos completos están en sus propios proyectos.

## Plugins y audio

- **VST3**: el crate `vst3` (bindings del SDK de Steinberg) se distribuye bajo
  GPL-3.0. `vst3-host` es MIT y se combina con `vst3` bajo GPL-3.0.
- **VST2**: `vst2-sys` es MIT/Apache-2.0. La implementación del host sigue el
  ABI descrito por el header VeSTige (GPL-2.0-or-later, incluido históricamente
  en Ardour/LMMS). Klyntone no usa el SDK de VST2 de Steinberg.
- **CLAP**: `clack-host`/`clack-extensions` son MIT/Apache-2.0.
- **Rubber Band**: GPL-2.0-or-later. Se invoca como programa externo para
  time-stretch y pitch-shift.
- **yabridge**: GPL-3.0. Es un programa externo que puentea plugins de Windows;
  Klyntone no lo enlaza.

## Media y sistema

- **FFmpeg**: la build de Arch/CachyOS usa GPL-3.0 (`--enable-gpl
  --enable-version3`). Klyntone se enlaza dinámicamente con libav*.
- **cpal**, **egui/eframe**, **wgpu**, **rfd**, **hound**, **rustfft**: MIT o
  Apache-2.0 según el crate.
- **PipeWire/ALSA/JACK**: licencias del sistema.

## Marcas

VST es una marca registrada de Steinberg Media Technologies GmbH. Klyntone no
está afiliado a Steinberg. Los nombres de plugins y fabricantes pertenecen a sus
respectivos titulares.
