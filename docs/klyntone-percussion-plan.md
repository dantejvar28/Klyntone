# Plan — Klyntone Percussion (VST3 de percusión cinematográfica)

**Estado:** implementación en curso en la rama `feat/klyntone-percussion` (F0–F4 en progreso/integración; F5 pendiente de validación en host).  
**Nombre del producto:** `Klyntone Percussion` (`klyntone-percussion`, bundle `Klyntone Percussion.vst3`).  
**Licencia:** `GPL-3.0-or-later`.  
**Targets:** Linux (`x86_64-unknown-linux-gnu`) y Windows (`x86_64-pc-windows-msvc`).

---

## 1. Objetivo y arquitectura general

Construir un instrumento VST3 propio con sonido de percusión cinematográfica de trailer (*sub booms, taikos, gran cassa, war toms, anvils, steel slams, cymbal swells, risers*), **100% autocontenido y empaquetado** tanto en Linux (AppImage / bundle) como en Windows (MSI + zip portable).

En lugar de depender solo de samples crudos o solo de síntesis, el motor usa una **arquitectura híbrida en dos capas**:

1. **Capa A — Cuerpo acústico (SFZ vía `sfizz-sys`)**: samples CC0 multi-dinámica y con *round-robins*, cargados en RAM (`hint_ram_based=1`) para disparo inmediato sin latencia de streaming.
2. **Capa B — Sub-drop & DSP (`klyntone-synth-core` + cadena propia)**: oscilador sub con envolvente de pitch, generador de aire/risers, *transient shaper*, saturación/compresión paralela (*smash*), control de ancho estéreo y reverb algorítmica larga (*Trailer Space*).

---

## 2. Política de samples y licencias (CC0)

### 2.1. Regla estricta de licencias
Para redistribuir los samples empaquetados dentro de un producto `GPL-3.0-or-later` sin conflictos legales:
- **Permitido:** `CC0 1.0` (Dominio Público) y grabaciones propias originales.
- **Fuentes curadas recomendadas:**
  - **Versilian Community Sample Library (VCSL)** (`CC0 1.0`) — percusión orquestal, étnica, metálica e impactos.
  - **VSCO 2 Community Edition** (`CC0 1.0`) — timpani, bombo sinfónico, redoblante, gongs y platillos.
  - **Freesound.org (estrictamente filtro `CC0`)** — impactos metálicos, *anvils*, *scrapes* y *booms* puntuales.
- **Prohibido:** `CC-BY-NC`, `CC-BY-ND`, Philharmonia Orchestra (prohíbe redistribución en VST), y packs comerciales "royalty-free" que prohíben empaquetado en software.

### 2.2. Distribución sin inflar Git
- No se versionan decenas/cientos de MB de `.wav` en el historial de Git.
- El set curado (WAV/FLAC normalizados + archivos `.sfz` + `SAMPLES_LICENSES.md`) se empaqueta como un archivo versionado con **SHA256 fijado** (mismo patrón que `packaging/windows/prepare-sfizz.ps1` y `build-installer.ps1`).
- En build/CI se descarga/verifica en `.cache/` y se copia dentro del bundle en:
  `Contents/Resources/samples/`
- En tiempo de ejecución, el plugin resuelve los `.sfz` relativos al propio binario `.vst3` (`<module_dir>/../Resources/samples/`), con override opcional por variable de entorno `KLYNTONE_PERCUSSION_SAMPLES` para desarrollo local y tests.
- Si por alguna razón faltan los samples externos, el motor **no crashea**: la Capa B (DSP) y los pads puramente sintéticos (`SUB BOOM`, `RISER HIT`) siguen funcionando y el editor muestra el aviso de estado.

---

## 3. Diseño sonoro y DSP (`plugins/klyntone-percussion`)

### 3.1. Kit de 8 pads (`C1` – `C2`)

| Nota MIDI | Pad | Capa A (SFZ CC0) | Capa B (DSP `klyntone-synth-core`) |
|---|---|---|---|
| `C1` (36) | **SUB BOOM** | Opcional (aire/textura) | Sine/Tri con pitch-drop (95 Hz → 36–52 Hz) + ruido filtrado |
| `D1` (37) | **TAIKO ENS** | Taiko / conjunto grave (4 RR × 4 vel) | Sub-fundamental reforzada + *punch* |
| `E1` (38) | **GRAN CASSA** | Bombo sinfónico (4 RR × 4 vel) | Sub-peso 40–55 Hz |
| `F1` (39) | **WAR TOMS** | Toms graves / surdos (4 RR × 4 vel) | Refuerzo de cuerpo |
| `G1` (40) | **ANVIL HIT** | Yunque / metal pesado (4 RR × 4 vel) | Banco modal inarmónico + *smash* |
| `A1` (41) | **STEEL SLAM** | Impacto industrial / chapa (4 RR × 4 vel) | Ruido band-pass + cuerpo grave |
| `B1` (42) | **CYM SWELL** | Platillo / gong suspendido + reverse | Modulación de cola |
| `C2` (43) | **RISER HIT** | Impacto final opcional | Barrido ascendente de ruido/pitch + golpe |

### 3.2. Cadena DSP por pad y bus maestro
- **Mezcla por pad:** `BODY` (nivel Capa A SFZ), `SUB` (nivel Capa B sintética + frecuencia objetivo), `SMASH` (cantidad de compresión/saturación paralela).
- **Moldeado por pad:**
  - `PUNCH`: realce/recorte de transiente (detector de envolvente rápido vs lento).
  - `DRIVE`: saturador `tanh` asimétrico + filtro de tono para agresividad cinematográfica.
  - `DECAY`: envolvente de caída sobre la voz híbrida.
  - `WIDTH`: matriz Mid/Side sobre la salida estéreo del pad.
- **Bus maestro (`Trailer Space`):**
  - Reverb algorítmica estéreo de cola larga (*Hall / Canyon*) con `SIZE`, `PRE` (pre-delay), `HALL` (wet mix) y `LOW CUT` (para no embarrar los sub-graves).
  - Limitador/soft-clipper de salida + `sanitize` (protección contra NaN/Inf) + medidores de pico L/R.

### 3.3. Threading y tiempo real
- Carga de los `.sfz` en un hilo dedicado fuera del hilo de audio (mismo patrón probado en `plugins/klyntone-orchestra/src/engine.rs`), con intercambio atómico/canal sin bloqueos en `process()`.
- En tests y render offline (`freewheeling`), `enable_freewheeling()` antes de `load_sfz()` y `hint_ram_based=1` en los `.sfz`.
- En Windows, reutiliza `sfizz-sys` con carga dinámica en runtime de `sfizz.dll` desde `Contents/x86_64-win/`.

---

## 4. Interfaz gráfica y parámetros

### 4.1. Línea visual (familia Klyntone)
- Tokens de color compartidos desde `plugins/klyntone-plugin-common/src/theme.rs` (superficies oscuras `#0B0714` / `#0E131D` / `#121A26`, acentos cian `#22D3EE`, violeta `#7C4DFF` y ámbar `#DC9E4C`, tipografías embebidas `Inter` y `JetBrains Mono`) y layout de paneles con barra de acento lateral `2px` estilo `klyntone-orchestra` / `klyntone-noctyra`.

### 4.2. Distribución del editor (`egui`)
- **Barra superior:** wordmark `KLYNTONE // PERCUSSION [CINEMATIC]`, selector de presets `< ... >`, contador de voces activas, nivel de salida y medidor estéreo L/R.
- **Panel izquierdo (`TRAILER KIT`):** grilla 4×2 de pads sensibles a clic (audición con velocity según posición/modificador) mostrando nota MIDI, nombre, tipo de capas y barra de actividad reciente.
- **Panel derecho (`PAD INSPECTOR`):**
  - Osciloscopio/visor de transiente (`BODY` cian + `SUB` violeta).
  - Barras de mezcla `BODY`, `SUB`, `SMASH`.
  - 4 perillas rotatorias: `PUNCH`, `DRIVE`, `DECAY`, `WIDTH`.
- **Panel inferior izquierdo (`TRAILER SPACE`):** `SIZE`, `PRE`, `HALL`, `LOW CUT`.
- **Panel inferior derecho (`MIDI TRIGGER STRIP`):** tira interactiva `C1`–`C2` sincronizada con el pad seleccionado.

### 4.3. Parámetros `#[derive(Params)]`
- IDs estables para automatización y guardado de sesión DAW:
  - Globales: `output_gain`, `preset_sel`, `space_size`, `space_predelay`, `space_mix`, `space_lowcut`.
  - Por pad (`p0_*` .. `p7_*`): `body`, `sub`, `smash`, `punch`, `drive`, `decay`, `width`.

---

## 5. Integración en el repositorio

### 5.1. Workspace independiente del plugin
```text
plugins/klyntone-percussion/
  Cargo.toml              # [workspace], crate-type = ["cdylib", "lib"]
  Cargo.lock
  THIRD_PARTY_LICENSES.md # GPL-3.0-or-later + sfizz BSD-2-Clause + CC0 sample credits
  README.md
  scripts/
    bundle-linux.sh
  src/
    lib.rs                # nice_export_vst3! + Params
    engine/               # mod.rs, dsp.rs, sfz.rs, reverb.rs
    presets.rs            # Presets embebidos de fábrica
    editor.rs             # UI egui + tests headless
    theme.rs              # Adaptador a klyntone-plugin-common
    bin/standalone.rs     # Target standalone para QA visual/audio
  tests/
    fixtures/             # Micro-fixture CC0 para tests en CI
```

### 5.2. Touchpoint en el DAW (`klyntone-plugin`)
- `crates/klyntone-plugin/src/scanner.rs`: agregar `"percussion"` a `INSTRUMENT_HINTS` (actualmente no está listado, por lo que `Klyntone Percussion.vst3` se detectaría como efecto en lugar de instrumento) y sumar un caso en `instrument_hints_are_conservative`.

### 5.3. Empaquetado y CI
- **Windows:**
  - Agregar bloque `[[plugin]]` en `packaging/windows/plugins.toml` con `windows = true`, `runtime_dll = "sfizz.dll"`, `license_file = "plugins/klyntone-percussion/THIRD_PARTY_LICENSES.md"` y campo opcional `resources_dir` / `samples_manifest` para copiar `Contents/Resources/samples/`.
  - Extender `packaging/windows/build-plugins.ps1` y `packaging/windows/installer/verify-msi.ps1` para empaquetar y verificar `Contents/Resources/samples/` (el MSI y el zip portable en `build-installer.ps1` ya copian recursivamente todo el contenido de cada bundle).
  - Actualizar `.github/workflows/plugins.yml` y `.github/workflows/windows-installer.yml` (caché del target + caché de samples + `cargo test` en Windows + smoke test `LoadLibraryW`).
- **Linux:**
  - `plugins/klyntone-percussion/scripts/bundle-linux.sh` copiando `.so`, `Contents/Resources/samples/` y verificando `GetPluginFactory`, `ModuleEntry`, `ModuleExit`.
  - Integrar en `packaging/build-appimage.sh` y agregar job en `.github/workflows/plugins.yml`.

---

## 6. Fases de ejecución y criterios de aceptación

### Fase F0 — Curaduría y empaquetado de samples CC0
- **Entregables:** selección de samples CC0 (VCSL + VSCO 2 CE + CC0 verificados), 8 instrumentos/kits normalizados en `.sfz` (4 RR × 4 vel, `hint_ram_based=1`), archivo empaquetado con SHA256 fijado, script `prepare-percussion-samples` (bash + ps1) y `THIRD_PARTY_LICENSES.md`.
- **Aceptación:** el script descarga/extrae y valida el SHA256; todos los `.sfz` cargan sin errores con `sfizz` y pasan comprobación de pico/silencio.

### Fase F1 — Esqueleto del workspace y clasificación en el scanner
- **Entregables:** `plugins/klyntone-percussion/` compilable como `lib` y `cdylib`, dependencias alineadas con `klyntone-orchestra` / `klyntone-fracture`, y `"percussion"` agregado en `crates/klyntone-plugin/src/scanner.rs`.
- **Aceptación:** `cargo test --workspace --locked` en el repo raíz pasa (incluido el test del scanner), y `cargo check --locked` del nuevo plugin compila en Linux y `x86_64-pc-windows-msvc` (metadata).

### Fase F2 — Motor híbrido DSP + SFZ y presets
- **Entregables:** motor completo (`engine/`), presets de fábrica (`Epic Trailer — Dark Anvil`, `Sub & Taiko`, `Industrial Metal`, `Cinematic Tension`, etc.) y suite de tests unitarios.
- **Aceptación:** `cargo fmt`, `cargo clippy --all-targets -- -D warnings` y `cargo test --locked` pasan verificando: disparo de los 8 pads, mezcla `BODY`/`SUB`/`SMASH`, escalado de `PUNCH`/`DRIVE`/`DECAY`/`WIDTH`, cola de reverb `Trailer Space`, ausencia de NaN/Inf y operación sin samples externos (fallback DSP).

### Fase F3 — Editor `egui` y QA visual
- **Entregables:** `editor.rs`, `theme.rs`, `bin/standalone.rs`, y test headless de captura `design/editor-real.png` (siguiendo el mockup y los tokens de `klyntone-plugin-common`).
- **Aceptación:** test de snapshot renderiza sin panics ni desbordes de layout; interacción clic en pads, perillas, presets y faders actualiza parámetros y audio.

### Fase F4 — Empaquetado Linux, Windows y CI
- **Entregables:** `scripts/bundle-linux.sh`, `packaging/build-appimage.sh`, `packaging/windows/plugins.toml`, actualizaciones de `build-plugins.ps1` / `verify-msi.ps1`, `.github/workflows/plugins.yml` y `windows-installer.yml`.
- **Aceptación:**
  - Linux: `bundle-linux.sh` genera `Klyntone Percussion.vst3` con `Contents/Resources/samples/` y símbolos VST3 válidos.
  - Windows CI: `windows-plugins` compila, pasa `cargo test`, pasa `LoadLibraryW` smoke test sin `SFIZZ_PREFIX`; `MSI + portable` genera el instalador y pasa `verify-msi.ps1`.

### Fase F5 — Validación en host / DAW real
- **Entregables:** verificación manual con `klyntone-vst3-probe` y dentro de Klyntone (Linux y Windows).
- **Aceptación:** el escáner lo clasifica como **Instrumento**, abre su editor nativo sin congelamientos, responde a MIDI en vivo, procesa audio sin *dropouts* y exporta audio correctamente.

---

## 7. Riesgos y mitigaciones

| Riesgo | Mitigación |
|---|---|
| Peso excesivo del instalador MSI / AppImage por los WAVs | Convertir los samples curados a **FLAC 24-bit** (libsfizz con `dr_flac` los lee nativamente sin `libsndfile`, reduciendo el tamaño ~45–60% respecto a WAV). |
| Sonido poco "cinematográfico" con samples secos | Capa B (`SUB` + `SMASH` + `PUNCH`) y reverb larga integradas en el motor desde F2, más validación auditiva de renders `.wav` de prueba por el usuario antes de cerrar F2. |
| Licencias ambiguas en samples descargados | Lista blanca estricta `CC0 1.0` documentada archivo por archivo en `THIRD_PARTY_LICENSES.md` antes de empaquetar. |
| Latencia de carga al abrir el plugin | `hint_ram_based=1` + carga en hilo worker dedicado fuera del callback de audio. |
