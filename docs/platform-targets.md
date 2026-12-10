# Targets Linux + Windows

Plan técnico para mantener **un solo código** que compile para Linux y Windows,
seleccionando el target en tiempo de compilación. No es un fork ni dos copias.

- **Linux**: comportamiento actual sin cambios. Conserva yabridge/Wine para
  plugins de Windows y LV2.
- **Windows**: los plugins de Windows se cargan nativos (`LoadLibrary`); no hay
  yabridge, Wine ni LV2.
- **Proyectos**: el formato `.klyntone` sigue siendo JSON portable. Un proyecto
  creado en cualquiera de los dos targets debe abrir idéntico en el otro.

Estado: **decisiones cerradas el 2026-12-09**. PR #1 mergeado en `main` (`08ef652`); soporte Windows de Orchestra en curso en la rama `feat/orchestra-windows` (ver §0).

---

## 0. Estado de ejecución (2026-12-10)

Rama `feat/windows-dual-target` mergeada en `main` (PR #1, commit `08ef652`). Todos los checks verdes en `39a7b8b` (Linux, tests y build Windows, plugins Windows e instalador MSI). En `feat/orchestra-windows` se habilita P9 para `Klyntone Orchestra` con `libsfizz` 1.2.3 prebuilt.

| Fase | Estado | Evidencia |
|---|---|---|
| P0 Toolchain y CI | ✅ | Job `windows` con vcpkg FFmpeg y cache |
| P1 Fachadas | ✅ | `cargo check --workspace --all-targets` en MSVC |
| P2 Descubrimiento | ✅ | Paths/scanner por OS; tests nuevos |
| P3 Editor Win32 | ✅ compila | Host Win32; falta abrir un editor real |
| P4 MIDI WinMM | ✅ compila | Backend WinMM; falta probar hardware |
| P5 Audio WASAPI | ⏳ | Sin cambios de código: `cpal` ya cubre WASAPI; falta medir latencia/buffer en hardware |
| P6 Setup/catálogo | ✅ | Fachada por OS; puente yabridge oculto en Windows |
| P7 Empaquetado | ✅ | MSI (WiX v4) + zip, verificado con `msiexec /a` en CI |
| P8 Tests en Windows | ✅ | `cargo test --workspace` bloqueante en el job Windows |
| P9 Plugins propios | ✅ | NOCTYRA, Fracture y Orchestra habilitados en `plugins.toml` / MSI (`prepare-sfizz.ps1` + `sfizz.dll` en `Contents/x86_64-win/`) |

Correcciones surgidas durante la ejecución:

- El host LV2 se aisló en Linux con un stub Windows (`lilv` no compila con MSVC).
- `klyntone-media` resuelve `ffmpeg`/`rubberband` en `<exe_dir>/tools` en Windows
  (`crates/klyntone-media/src/tools.rs`); el MSI los instala ahí.

Pendiente para cerrar H1 (§4.1):

1. Smoke test manual en Windows: abrir editor VST3 y VST2, grabar MIDI, exportar.
2. ~~Orchestra en Windows~~: ✅ habilitado en `feat/orchestra-windows` (`prepare-sfizz.ps1` descarga `sfizz-1.2.3-win64.zip` verificado por SHA256 y empaqueta `sfizz.dll` junto al VST3).
3. Firma Authenticode (diferida, §9.1).

---

## 1. Fuera de alcance

- macOS.
- ARM64 en Windows (decisión 1).
- Selección de plataforma en runtime. El target se elige con
  `cargo build --target x86_64-unknown-linux-gnu` o
  `cargo build --target x86_64-pc-windows-msvc`.
- Reescritura de la lógica de audio, DSP, timeline, proyecto o UI.
- LV2 en Windows (decisión 4): prácticamente no existe; el catálogo sugiere
  alternativas VST3/CLAP.
- Cambiar el comportamiento de Linux por comodidad del port.

---

## 2. Baseline (lo que ya es portable)

| Área | Crate | Por qué no necesita cambios |
|---|---|---|
| Proyecto, modelo, historia, automatización | `klyntone-core` | Sin APIs de OS |
| 26 efectos built-in | `klyntone-dsp` | Matemática pura |
| Motor de audio y grabación | `klyntone-audio` | `cpal`: ALSA en Linux, WASAPI en Windows |
| Timeline, mixer, piano roll, sample editor | `klyntone-ui` | `egui` puro + fuentes embebidas |
| Decode, peaks, export | `klyntone-media` | `ffmpeg-next` + CLI de `ffmpeg` (portable) |
| Iconos de app | `packaging/icons` | Ya existe `klyntone.ico` |

El código no tiene `cfg` de plataforma salvo tests y un `cfg(unix)` en el loader
VST2 (`crates/klyntone-plugin-vst2/src/lib.rs:969`). Esto significa que el
trabajo es **aditivo**: introducir costuras, no reescribir.

### 2.1. Superficie Linux-only a abstraer

| Archivo | Líneas | Qué hace atado a Linux |
|---|---:|---|
| `crates/klyntone-app/src/windows_bridge.rs` | 2.127 | Wine, yabridge, winetricks, `pkexec`, `kill` |
| `crates/klyntone-app/src/native_editor.rs` | 1.760 | X11, EWMH, `_MOTIF_WM_HINTS`, `hyprctl` |
| `crates/klyntone-app/src/midi_input.rs` | 1.376 | Secuenciador ALSA |
| `crates/klyntone-app/src/setup_check.rs` | 710 | `pacman`, `pkexec`, `winetricks` |
| `crates/klyntone-app/src/catalog.rs` | 619 | `pacman` y rutas `/usr/lib` |
| `crates/klyntone-plugin/src/paths.rs` | 100 | `~/.vst3`, `/usr/lib/vst3` |
| `crates/klyntone-plugin/src/scanner.rs` | 337 | `Contents/x86_64-linux`, `.so` |
| **Total** | **≈6.700** | |

### 2.2. Puntos de contacto en `app.rs` (15.544 líneas)

| Módulo | Referencias | Consecuencia |
|---|---:|---|
| `windows_bridge` | 142 | Necesita fachada, no `cfg` inline |
| `catalog` | 90 | Fachada de instalación por OS |
| `native_editor` | 81 | Trait de host de editores |
| `midi_input` | 41 | Trait de backend MIDI |
| `setup_check` | 25 | Fachada de setup |

Regla derivada: **ningún `#[cfg]` en `app.rs`**. Toda variación de plataforma
vive detrás de un trait en `platform/`.

### 2.3. Baseline de validación

- 533 tests en `crates/` (6 ignorados por requerir hardware/plugins externos).
- `cargo clippy --workspace --all-targets -- -D warnings` limpio.
- CI actual: container Arch (`ubuntu-latest` + `archlinux:latest`).
- Plugins: 3 workspaces independientes (`plugins/*`), no incluidos en el
  workspace raíz.

---

## 3. Arquitectura de plataforma

Se agrega un módulo `platform` en `klyntone-app`. La lógica existente se mueve
detrás de traits; el nombre público se conserva con `pub use` para no tocar
`app.rs`.

```
crates/klyntone-app/src/
  platform/
    mod.rs
    bridge.rs        // trait Bridge  + linux::YabridgeBridge | windows::NativeBridge
    editor.rs        // trait EditorHost + linux::X11Host | windows::Win32Host
    midi.rs          // trait MidiBackend + linux::Alsa | windows::WinMm
    setup.rs         // trait PackageInstaller + linux::Pacman | windows::Winget
    media_tools.rs   // resolución de ffmpeg/rubberband
  windows_bridge.rs  // se conserva como alias/re-export (compatibilidad)
  native_editor.rs   // se parte en controller compartido + linux.rs
  midi_input.rs      // API pública intacta; ALSA pasa a platform/midi/linux.rs
```

En `klyntone-plugin` la variación es de constantes, no de traits:

```rust
#[cfg(target_os = "linux")]
pub const VST3_ARCH_DIR: &str = "x86_64-linux";
#[cfg(target_os = "windows")]
pub const VST3_ARCH_DIR: &str = "x86_64-win";

#[cfg(target_os = "linux")]
pub const VST2_EXT: &str = "so";
#[cfg(target_os = "windows")]
pub const VST2_EXT: &str = "dll";
```

### 3.1. Firmas de las fachadas

```rust
// platform/bridge.rs
pub struct BridgeStatus { /* idéntico al actual */ }

pub trait Bridge: Send {
    fn status(&self) -> BridgeStatus;
    fn install(&mut self) -> Result<(), String>;
    fn add_folder(&mut self, folder: &Path);
    fn sync(&mut self) -> Result<usize, String>;
    fn scan(&mut self) -> Result<usize, String>;
    fn run_windows_installer(&mut self, installer: &Path) -> Result<(), String>;
    fn install_fonts(&mut self) -> Result<(), String>;
}
```

- `linux::YabridgeBridge` = implementación actual movida sin cambios.
- `windows::NativeBridge` = no-op con `status` indicando "los plugins de
  Windows se cargan nativos"; la UI oculta el panel.

```rust
// platform/editor.rs
pub enum EditorEvent { Close(u64), Minimize(u64), Resized { slot: u64, w: i32, h: i32 } }

pub trait EditorHost {
    fn open_vst2(&mut self, slot: u64, plugin: SharedVst2, title: &str) -> Result<(), String>;
    fn open_vst3(&mut self, slot: u64, plugin: SharedVst3, title: &str) -> Result<(), String>;
    fn poll(&mut self) -> Vec<EditorEvent>;
    fn close(&mut self, slot: u64);
    fn is_open(&self, slot: u64) -> bool;
}
```

Se extrae de `native_editor.rs` el controlador compartido: cadencia de
`EDIT_IDLE` (30 ms), `PLUGIN_RESIZE_SETTLE` (750 ms), apertura asíncrona de VST2,
estrategia de locks. El código X11 permanece como `platform/editor/linux.rs`;
el nuevo `platform/editor/windows.rs` usa `HWND` hijo.

```rust
// platform/midi.rs
pub struct PortInfo { pub name: String, pub id: String }

pub trait MidiBackend: Send {
    fn list_ports(&self) -> Vec<PortInfo>;
    fn start(&self, config: MidiInputConfig) -> Result<MidiSession, String>;
}
```

`midi_input::start` conserva su firma y tipos (`MidiMessage`, `MidiEvent`), por
lo que `app.rs` no cambia. ALSA se mueve sin editar su lógica; el backend WinMM
se implementa contra el mismo contrato (timestamps en µs, eventos normalizados).

```rust
// platform/media_tools.rs
pub fn ffmpeg() -> PathBuf;      // Linux: PATH. Windows: <exe_dir>/tools/ffmpeg.exe
pub fn rubberband() -> PathBuf;  // Linux: PATH. Windows: <exe_dir>/tools/rubberband.exe
```

`klyntone-media` deja de invocar `Command::new("ffmpeg")` con literal y recibe la
ruta; se mantiene un `Default` que resuelve por OS.

### 3.2. Dependencias por target

```toml
# crates/klyntone-app/Cargo.toml
[target.'cfg(target_os = "linux")'.dependencies]
alsa = { workspace = true }
x11rb = { workspace = true }

[target.'cfg(windows)'.dependencies]
windows = { version = "0.58", features = ["Win32_Foundation", "Win32_UI_WindowsAndMessaging"] }
```

`eframe` conserva `wgpu`; `wayland`/`x11` se mueven a un bloque Linux. No se
usan features de Cargo para distinguir OS: `cargo build` debe funcionar sin
flags en cada máquina. Las features quedan reservadas para componentes
opcionales (patrón actual de `clap-host`).

---

## 4. Fases, criterios de aceptación y estimación

| # | Fase | Alcance | Aceptación | Días |
|---|---|---|---|---:|
| P0 | Toolchain y CI | Matriz Arch + `windows-latest` (x64), FFmpeg dev (vcpkg/prebuilt + cache), `cargo test` en ambos | Windows compila el workspace; Linux sigue verde | 4–6 |
| P1 | Fachadas sin cambio de comportamiento | `platform/{bridge,editor,midi,setup,media_tools}` + re-exports | 533 tests verdes; diff funcional nulo en Linux | 8–12 |
| P2 | Descubrimiento y paths | Constantes por OS, `%COMMONPROGRAMFILES%\VST3`, `.dll`, sin LV2 en Win | Scanner encuentra VST3/VST2 en Windows; tests de paths por OS | 3–4 |
| P3 | Editor Win32 | `HWND` hijo, DPI, resize, título propio, `EDIT_IDLE` por timer | SPAN VST3 y un VST2 abren y procesan en Windows | 12–18 |
| P4 | MIDI WinMM | Enumeración, hotplug, timestamps, UI de puertos | Grabar y monitorear desde un teclado USB en Windows | 5–8 |
| P5 | Audio WASAPI | Enumeración, buffer, sample rate, modo exclusivo | Latencia estable; sin underruns en 48 kHz/256 | 3–6 |
| P6 | Setup/catálogo por OS | `winget` o links manuales; ocultar Wine/yabridge | Wizard corre en ambos sin errores | 4–6 |
| P7 | Empaquetado dual | PKGBUILD intacto + **MSI (WiX)** + zip portable + DLLs | MSI instala app, todos los plugins y herramientas; paso de firma parametrizado | 5–9 |
| P8 | QA en ambos | Gateo de tests Unix-only, fixtures portables, job Windows | Ambos CI verdes; round-trip de proyecto | 5–8 |
| P9 | Plugins propios | Todos, presentes y futuros (§10) | NOCTYRA, Fracture y Orchestra cargan desde el MSI | 5–9 |

**Total: 54–86 días** de trabajo enfocado.
Full-time: 3–4 meses. Part-time: 6–8 meses.

### 4.1. Hitos de entrega

Los editores nativos son obligatorios desde el día uno (decisión 5), así que no
existe un recorte "sin editores".

| Hito | Fases | Aceptación | Días |
|---|---|---|---:|
| **H1 Primera entrega Windows** | P0–P3, P5, P7, P9 | MSI que importa, edita, mezcla, abre VST2/VST3 nativos, exporta y trae los plugins propios | 40–60 |
| **H2 Paridad dual** | + P4, P6, P8 | MIDI de entrada, catálogo por OS, CI verde en ambos targets | 54–86 |

Reservas dentro de H1: sin MIDI de entrada −5 a −8; sin catálogo −4 a −6.
Ninguna de las dos aplica a H2.

---

## 5. Grafo de ejecución

```
G1: P0
     │
G2: P1
     │
     ├──────────┬──────────┐
G3: P2       P5        P6
     │          │          │
     ├──────────┴──────────┤
G4: P3       P4        P9
     │          │          │
     └──────────┴──────────┘
                │
G5: P7
                │
G6: P8
```

- **G1 y G2 son secuenciales**: nadie más puede tocar `platform/` hasta que las
  fachadas existan.
- **G3 en paralelo** (P2, P5, P6): no comparten archivos.
- **G4 en paralelo** (P3, P4, P9): P3 y P4 tocan `platform/` en archivos
  distintos; P9 vive en workspaces separados.
- **P7 y P8 al final**: requieren los artefactos de G4.

### 5.1. Asignación de agentes

| Fase | Agente | Prerrequisito | Entrega |
|---|---|---|---|
| P0 | Architect | — | Matriz CI, deps por target |
| P1 | Architect + Backend | P0 | `platform/` con traits y re-exports |
| P2 | Backend | P1 | Paths/scanner por OS |
| P5 | Backend | P1 | Ajustes WASAPI |
| P6 | Backend | P1 | Setup/catálogo por OS |
| P3 | Frontend/Integration | P1, P2 | Editor Win32 |
| P4 | Backend | P1 | Backend MIDI |
| P9 | Backend | P1 | Plugins VST3 para Windows |
| P7 | Integration | G4 | MSI + zip |
| P8 | Testing | G4 | CI verde en ambos |

---

## 6. Guardrails de contribución

1. **Un solo código.** Prohibido duplicar `app.rs`, `project_processor.rs` o
   cualquier archivo de lógica.
2. **`cfg` solo en `platform/` y en constantes de descubrimiento.** Si aparece un
   `#[cfg(target_os)]` en `app.rs`, es un error de diseño.
3. **Sin features de Cargo para el OS.** El target se infiere.
4. **Linux es el target de referencia.** Todo PR debe mantener
   `cargo test --workspace` verde en Linux; el job de Windows arranca como
   informativo (`continue-on-error`) hasta P3 y pasa a bloqueante en P7.
5. **Proyectos portables.** Cualquier cambio al modelo debe pasar un test de
   round-trip con un fixture abierto en ambos targets.
6. **Nombres públicos estables.** `windows_bridge`, `native_editor` y
   `midi_input` siguen existiendo como re-exports para no romper `app.rs`.
7. **Sin dependencias nuevas de runtime en Linux.** El PKGBUILD no cambia de
   contrato.
8. **Todo VST propio se distribuye en Windows.** Ningún plugin Klyntone puede
   quedar fuera del MSI; el procedimiento está en §10.

---

## 7. Riesgos y mitigación

| Riesgo | Impacto | Mitigación |
|---|---|---|
| FFmpeg dev en Windows (vcpkg/prebuilt) | Alto (bloquea build) | Fijar prefix y cachear en CI desde P0; validar antes de P1 |
| Editores de plugins: DPI y resize | Alto (P3) | Empezar por VST3; usar `vst3-host` que ya soporta Win32; panel genérico como fallback |
| Deriva de comportamiento WASAPI/ALSA | Medio | Tests de latencia y PDC por OS; medir, no asumir |
| `app.rs` recibe `cfg` inline por presión de tiempo | Alto (deuda) | Fachadas desde P1; gate en revisión |
| Tests Unix-only | Medio | Gateo explícito en P8, no disperso |
| `libsfizz` en Windows | Medio (P9) | Orchestra es requisito (decisión 7); presupuestar build de sfizz o DLL prebuilt |
| Divergencia de features | Medio | Matriz de features en este doc; el catálogo LV2 se oculta en Win |
| MSI/WiX: carpeta común de VST3 y permisos | Medio | Probar instalación por usuario y por máquina |
| Firma ausente → SmartScreen | Bajo en desarrollo | Diferida a pre-release (§9.1); el paso ya queda parametrizado |
| Costo de CI | Bajo | Job Windows nightly + bloqueante solo en release |

---

## 8. Criterios de aceptación globales

**Linux**
- Comportamiento 1:1 con el actual, incluido yabridge.
- 533 tests verdes, clippy y fmt limpios.
- PKGBUILD y AppImage sin cambios de contrato.

**Windows**
- `cargo build --release --target x86_64-pc-windows-msvc` reproducible.
- Importar video/audio, editar, mezclar, exportar WAV y MP4.
- VST3 y VST2 nativos con editor abierto y procesando la misma instancia.
- Sin yabridge/Wine/LV2; el panel de puente no aparece.
- MSI instala app, icono, DLLs de FFmpeg, herramientas y **todos** los plugins
  Klyntone (§10).

**Ambos**
- Un `.klyntone` con plugins, automatización y video abre igual en los dos
  targets (con aviso si falta un plugin).
- CI verde en los dos.

---

## 9. Decisiones (cerradas el 2026-12-09)

| # | Decisión | Resolución | Consecuencia |
|---|---|---|---|
| 1 | Arquitecturas | **x64 solo** (Win10 22H2 / Win11) | Único target `x86_64-pc-windows-msvc`; sin trabajo ARM |
| 2 | Firma de código | **Diferida** a pre-release (§9.1) | MSI sin firmar en desarrollo; hook listo en P7 |
| 3 | `ffmpeg` / `rubberband` | **Empaquetados** | `<exe_dir>/tools/`; las DLLs de libav son obligatorias igual |
| 4 | LV2 en Windows | **Oculto** | Escaneo y filtro apagados; el crate sigue compilando |
| 5 | Editores nativos | **Desde el día 1** | P3 bloquea H1; no hay recorte por panel genérico |
| 6 | Distribución | **MSI** (WiX) | VST3 en `C:\Program Files\Common Files\VST3` |
| 7 | Plugins propios | **Todos, presentes y futuros** | P9 bloquea el release Windows; ver §10 |

### 9.1. Firma de código: diferida

No aporta durante el desarrollo. Authenticode afecta la reputación de SmartScreen
y la confianza del instalador, no la ejecución local: un MSI sin firmar se
instala con el prompt normal de UAC. La reputación solo se construye con
certificado y volumen de descargas (OV tarda semanas en calentar; EV no).

Se pospone a pre-release. Para que agregarla después sea barato, P7 deja:

- `packaging/windows/sign.ps1` invocando `signtool` sobre el MSI y el exe.
- Un input opcional en CI (`WINDOWS_CERT` + password) que, si está, firma; si
  no, publica sin firmar.
- Sin cambios de código Rust. Costo de activarla: ~2–3 días.

---

## 10. Distribución de plugins propios

Política (decisión 7): **el MSI de Windows incluye todos los plugins VST3 de
Klyntone, actuales y futuros.** No se publica un release de Windows sin ellos.

### 10.1. Plugins actuales

| Plugin | Crate | Dependencia externa | Destino en Windows |
|---|---|---|---|
| Klyntone Orchestra | `plugins/klyntone-orchestra` | `libsfizz` (build/DLL Windows) | `Common Files\VST3\Klyntone Orchestra.vst3` |
| Klyntone NOCTYRA | `plugins/klyntone-noctyra` | Ninguna | `Common Files\VST3\Klyntone Noctyra.vst3` |
| Klyntone Fracture | `plugins/klyntone-fracture` | Ninguna | `Common Files\VST3\Klyntone Fracture.vst3` |

Cada uno tiene su propio workspace independiente y usa `nice-plug`, que soporta
Windows. El bundle VST3 debe contener `Contents/x86_64-win/<nombre>.vst3`.

### 10.2. Procedimiento para un plugin futuro

1. Crear `plugins/<nombre>` como workspace independiente con
   `crate-type = ["cdylib", "lib"]` y `nice-plug`.
2. Verificar el build en el target Windows:
   `cargo build --release --target x86_64-pc-windows-msvc`.
3. Generar el bundle VST3 con la carpeta `Contents/x86_64-win`.
4. Registrarlo en el manifiesto único del instalador
   (`packaging/windows/plugins.toml`, propuesto): nombre, crate, ruta del
   bundle y dependencias externas.
5. Agregar el bundle al MSI y al zip portable desde ese manifiesto.
6. Pasar el probe (`klyntone-vst3-probe`) contra el bundle en Windows.
7. Test de instalación: el MSI instala, Klyntone escanea y el plugin aparece y
   procesa.

### 10.3. Reglas

- **Sin plugins fuera del MSI.** Si un plugin no compila en Windows, falla el
  release Windows completo; no se publica parcial.
- Excepción única y documentada: un plugin que dependa de una librería sin build
  para Windows. Se registra en el manifiesto con `windows = false` y su motivo.
- La versión del MSI y la de cada plugin deben coincidir con las del PKGBUILD
  correspondiente.
- Linux no cambia: los mismos plugins se siguen instalando en
  `/usr/lib/vst3/` desde el PKGBUILD.
