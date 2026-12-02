# Licencias de terceros — Klyntone Orchestra

Klyntone Orchestra se distribuye bajo **GPL-3.0-or-later** (ver el `LICENSE` de
la raíz del repositorio). Este archivo resume las dependencias de terceros que
se enlazan o se embeben en el plugin. Los textos completos de cada licencia
están en sus proyectos de origen; el plugin no las redistribuye en este
repositorio salvo los binarios indicados.

## Motor de samples

- **sfizz / libsfizz 1.2.x** — **BSD-2-Clause**.
  Se enlaza dinámicamente (`libsfizz.so.1`) a través de `sfizz-sys`
  (`pkg-config sfizz`, paquete Arch `sfizz-lib`). El plugin no incluye el código
  fuente de sfizz.
  <https://github.com/sfztools/sfizz>
- **pugixml** — **MIT**. Dependencia de libsfizz (se resuelve con el paquete del
  sistema `pugixml`); no se enlaza desde el código Rust del plugin.

## Framework de plugins

- **nice-plug 0.4.2 / nice-plug-core / nice-plug-egui 0.6.0 / nice-plug-derive**
  — **ISC**.
- **vst3** (bindings Rust del VST3 SDK de Steinberg) — el SDK de VST3 se
  distribuye bajo **GPL-3.0** (licencia dual con la licencia propietaria de
  Steinberg). Klyntone Orchestra usa la opción GPL-3.0, compatible con la
  licencia del plugin.
  VST es una marca registrada de Steinberg Media Technologies GmbH; Klyntone no
  está afiliado a Steinberg.

## Interfaz

- **egui / eframe / egui-wgpu** — **MIT OR Apache-2.0**.
- **serde / serde_json** — **MIT OR Apache-2.0** (parseo del manifiesto de
  Sonatina embebido).

## Tipografías

- **Inter** — **SIL Open Font License 1.1 (OFL-1.1)**.
- **JetBrains Mono** — **SIL Open Font License 1.1 (OFL-1.1)**.
  Se embeben como subconjuntos estáticos en el binario; las licencias OFL
  permiten el empaquetado junto al software.

## Librería de samples (no empaquetada)

- **Sonatina Symphonic Orchestra (SSO)** — **CC Sampling Plus 1.0**. Los samples
  y los `.sfz` **no** se incluyen ni se redistribuyen con el plugin. El usuario
  los instala por separado en:

  ```text
  ${XDG_DATA_HOME:-$HOME/.local/share}/klyntone/orchestra/sonatina
  ```

  o apunta `KLYNTONE_ORCHESTRA_ROOT` a un checkout de SSO. El manifiesto
  `presets/sonatina.json` describe la librería, pero no contiene audio.
  <https://github.com/peastman/sso>

## Marcas

VST es una marca registrada de Steinberg Media Technologies GmbH. Los nombres de
plugins, librerías y fabricantes pertenecen a sus respectivos titulares.
