# Licencias de terceros — Klyntone Percussion

Klyntone Percussion se distribuye bajo **GPL-3.0-or-later** (ver el `LICENSE` de
la raíz del repositorio). Este archivo resume las dependencias de terceros que
se enlazan, se embeben o se empaquetan en el plugin. Los textos completos de cada
licencia están en sus proyectos de origen.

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

## Framework de plugins y crates internos

- **nice-plug 0.4.2 / nice-plug-core / nice-plug-egui 0.6.0 / nice-plug-derive**
  — **ISC**.
- **vst3** (bindings Rust del VST3 SDK de Steinberg) — el SDK de VST3 se
  distribuye bajo **GPL-3.0** (licencia dual con la licencia propietaria de
  Steinberg). Klyntone Percussion usa la opción GPL-3.0, compatible con la
  licencia del plugin.
  VST es una marca registrada de Steinberg Media Technologies GmbH; Klyntone no
  está afiliado a Steinberg.
- **klyntone-plugin-common** / **klyntone-synth-core** — **GPL-3.0-or-later**
  (crates propios de Klyntone para tema compartido y síntesis DSP).

## Interfaz y utilidades

- **egui / eframe / egui-wgpu** — **MIT OR Apache-2.0**.
- **raw-window-handle / winit** (a través de `nice-plug-egui`) — **MIT OR
  Apache-2.0**.
- **serde / serde_json** — **MIT OR Apache-2.0**.

## Tipografías

- **Inter** — **SIL Open Font License 1.1 (OFL-1.1)**.
- **JetBrains Mono** — **SIL Open Font License 1.1 (OFL-1.1)**.
  Se embeben como subconjuntos estáticos en el binario desde `assets/fonts/`;
  las licencias OFL permiten el empaquetado junto al software. Los textos de
  licencia están en `assets/fonts/Inter-OFL.txt` y
  `assets/fonts/JetBrainsMono-OFL.txt`.

## Samples empaquetados (CC0 1.0 Universal — Dominio Público)

Klyntone Percussion empaqueta en `Contents/Resources/samples/` un set curado de
samples acústicos de percusión bajo **CC0 1.0 Universal** (dedicación al dominio
público, sin restricciones de redistribución ni incompatibilidades con
`GPL-3.0-or-later`), fijado por hash SHA256 en
`packaging/percussion/manifest.json`:

1. **Versilian Community Sample Library (VCSL)** — **CC0 1.0 Universal**
   - Repositorio: <https://github.com/sgossner/VCSL>
   - Commit fijado: `c1ea7bcc3c7309650ab0da9d15c9cd1fbc4a4c7e`
   - Licencia: <https://raw.githubusercontent.com/sgossner/VCSL/c1ea7bcc3c7309650ab0da9d15c9cd1fbc4a4c7e/LICENSE>
   - Autores / créditos: Versilian Studios LLC / Sam Gossner y colaboradores.
   - Instrumentos usados (45 archivos):
     - `Bass Drum 3 - Legacy` (`bdrum_muted_*`) → Pad `C1` (`SUB BOOM`)
     - `Bass Drum 1` (`BDrumNew_hit_*`) → Pad `E1` (`GRAN CASSA`)
     - `Tom 2` (`TomL_HitM_*`, `TomL_HitS_*`) → Pad `F1` (`WAR TOMS`)
     - `Anvil` (`Anvil_Hit1..3_*`) → Pad `G1` (`ANVIL HIT`)
     - `Brake Drum` (`BrakeDrum1_Hammer_*`, `BrakeDrum2_Hammer3_*`) → Pad `A1` (`STEEL SLAM`)
     - `Suspended Cymbal 1` (`susCymb1_cresc_*`, `susCymb1_hit_f1.wav`) → Pad `B1` (`CYM SWELL`)
     - `Clash Cymbals 1` (`cymbal_crash1_*`) → Pad `C2` (`RISER HIT`)

2. **VSCO 2: Community Edition** — **CC0 1.0 Universal**
   - Repositorio: <https://github.com/sgossner/VSCO-2-CE>
   - Commit fijado: `440300901dfe9275fd84e0b7763af1f8443ae62e`
   - Licencia: <https://raw.githubusercontent.com/sgossner/VSCO-2-CE/440300901dfe9275fd84e0b7763af1f8443ae62e/LICENSE>
   - Autores / créditos: Versilian Studios LLC (Sam Gossner), Ivy Audio (Simon Dalzell) y Elan Hickler / Soundemote.
   - Instrumentos usados (10 archivos):
     - `VSCO 1 Percussion/drums/other/ethnic/giant` (`EthnicLargeMallet_*`, `EthnicLargeSticks_*`) → Pad `D1` (`TAIKO ENS`)
     - `Miscellania Raw/Misc 1` (`metal_hit1.wav`, `metal_hit2.wav`) → Pad `A1` (`STEEL SLAM`)

El inventario completo archivo por archivo (ruta de origen y SHA256) se incluye
junto al bundle en `Contents/Resources/samples/SAMPLES_LICENSES.md`.

3. **Fixtures de prueba offline (`plugins/klyntone-percussion/tests/fixtures/`)** — **CC0 1.0 Universal**
   - Sintetizados de forma determinística por Klyntone exclusivamente para
     pruebas unitarias y de CI sin acceso a red.

## Marcas

VST es una marca registrada de Steinberg Media Technologies GmbH. Los nombres de
plugins, librerías y fabricantes pertenecen a sus respectivos titulares.
