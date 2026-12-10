# Licencias de terceros — Klyntone Orchestra

Klyntone Orchestra se distribuye bajo **GPL-3.0-or-later** (ver el `LICENSE` de
la raíz del repositorio). Este archivo resume las dependencias de terceros que
se enlazan o se embeben en el plugin. Los textos completos de cada licencia
están en sus proyectos de origen; el plugin no las redistribuye en este
repositorio salvo los binarios indicados.

## Motor de samples

- **sfizz / libsfizz 1.2.3** — **BSD-2-Clause**.
  - En Linux se enlaza dinámicamente (`libsfizz.so.1`) a través de `sfizz-sys`
    (`pkg-config sfizz`, paquete Arch `sfizz-lib`). El plugin no incluye el
    código fuente de sfizz.
  - En Windows se empaqueta `sfizz.dll` (1.2.3) junto al plugin en
    `Contents/x86_64-win/sfizz.dll` dentro del bundle `.vst3` y se carga
    dinámicamente en tiempo de ejecución desde `sfizz-sys`.
  <https://github.com/sfztools/sfizz>

```text
BSD 2-Clause License

Copyright (c) 2021-2023, sfizz contributors (detailed in AUTHORS.md)
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

- **pugixml** — **MIT**. Dependencia de libsfizz (en Linux se resuelve con el
  paquete del sistema `pugixml`; en Windows se compila dentro de `sfizz.dll`);
  no se enlaza desde el código Rust del plugin.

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
  # Linux
  ${XDG_DATA_HOME:-$HOME/.local/share}/klyntone/orchestra/sonatina

  # Windows
  %APPDATA%\klyntone\orchestra\sonatina
  ```

  o apunta `KLYNTONE_ORCHESTRA_ROOT` a un checkout de SSO. El manifiesto
  `presets/sonatina.json` describe la librería, pero no contiene audio.
  <https://github.com/peastman/sso>

## Marcas

VST es una marca registrada de Steinberg Media Technologies GmbH. Los nombres de
plugins, librerías y fabricantes pertenecen a sus respectivos titulares.
