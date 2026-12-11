# Plugins propios en Windows (P9)

Build y empaquetado de los VST3 de Klyntone para
`x86_64-pc-windows-msvc`, según `docs/platform-targets.md` §10. El MSI de P7 y
el zip portable consumen el mismo manifiesto: **ningún plugin Klyntone queda
fuera del instalador**.

## Requisitos

- Windows 10 22H2 / Windows 11 x64.
- Rust estable con rustup y el target MSVC:
  `rustup target add x86_64-pc-windows-msvc`.
- Visual Studio Build Tools 2022 con la carga **Desktop development with C++**
  (linker `link.exe` y Windows SDK).
- PowerShell 7 (`pwsh`); Windows PowerShell 5.1 también funciona.

Los plugins `klyntone-noctyra` y `klyntone-fracture` son Rust puro y no
necesitan dependencias del sistema. `klyntone-orchestra` y `klyntone-percussion`
usan el binario oficial de `libsfizz` 1.2.3 para Windows x64 (`sfizz.dll` +
`sfizz.lib`), descargado y verificado automáticamente por
`packaging/windows/prepare-sfizz.ps1`; además, `klyntone-percussion` empaqueta
su kit CC0 mediante `packaging/percussion/prepare-samples.ps1`. Ver
[Orchestra y Percussion](#orchestra-y-percussion).

## Uso

Desde la raíz del repo:

```powershell
# Compila, arma los bundles y verifica
pwsh -File packaging/windows/build-plugins.ps1

# Solo verifica bundles ya construidos (gate de CI)
pwsh -File packaging/windows/build-plugins.ps1 -VerifyOnly
```

Opciones:

| Parámetro | Default | Descripción |
|---|---|---|
| `-Manifest` | `packaging/windows/plugins.toml` | Manifiesto alternativo |
| `-Target` | `target` del manifiesto | Target de Rust |
| `-SfizzPrefix` | `$env:SFIZZ_PREFIX` o `.cache/sfizz/prefix` | Prefijo con `lib/sfizz.lib` y `bin/sfizz.dll` |
| `-VerifyOnly` | — | No compila ni invoca cargo; solo valida bundles |

Salida esperada:

```
packaging/windows/bundles/
  Klyntone Noctyra.vst3/
    Contents/x86_64-win/Klyntone Noctyra.vst3
  Klyntone Fracture.vst3/
    Contents/x86_64-win/Klyntone Fracture.vst3
  Klyntone Orchestra.vst3/
    Contents/x86_64-win/Klyntone Orchestra.vst3
    Contents/x86_64-win/sfizz.dll
    Contents/Resources/THIRD_PARTY_LICENSES.md
  Klyntone Percussion.vst3/
    Contents/x86_64-win/Klyntone Percussion.vst3
    Contents/x86_64-win/sfizz.dll
    Contents/Resources/THIRD_PARTY_LICENSES.md
    Contents/Resources/samples/
      kit.sfz
      SAMPLES_LICENSES.md
      samples/.../*.wav
```

El script:

1. Lee y valida `plugins.toml`.
2. Exige `cargo`, `rustup` y el target MSVC instalado; si falta algo, falla con
   el comando exacto para corregirlo.
3. Si el plugin declara `runtime_dll`, resuelve `SFIZZ_PREFIX` (`-SfizzPrefix`,
   `$env:SFIZZ_PREFIX` o invocando `prepare-sfizz.ps1`) y fija `SFIZZ_VERSION`.
4. Por cada `windows = true`, ejecuta
   `cargo build --release --locked --target <target> --lib` en el workspace
   independiente del plugin y resuelve el nombre del cdylib con
   `cargo metadata`.
5. Copia el `.dll` como `<bundle>/Contents/x86_64-win/<name>.vst3` y, si está
   declarado, copia `runtime_dll` a `Contents/x86_64-win/`, `license_file` a
   `Contents/Resources/` y ejecuta `samples_script` hacia
   `Contents/Resources/samples/`.
6. Verifica que el `.vst3` y la `runtime_dll` existan, sean PE con machine
   `0x8664`, y que el bundle contenga `Contents/x86_64-win` (más `Contents/Resources/`
   si declara `license_file` y `kit.sfz`, `SAMPLES_LICENSES.md` y al menos un `.wav`
   en `Contents/Resources/samples/samples/` si declara `samples_script`).
7. Para `windows = false`, no compila y elimina cualquier bundle obsoleto del
   directorio de salida.

Si un plugin falla, el script termina con código distinto de cero y el nombre
del plugin; no se genera un release parcial (§10.3).

## Manifiesto `plugins.toml`

Es la fuente única. Campos globales:

| Clave | Valor |
|---|---|
| `schema` | Versión del formato (1) |
| `target` | `x86_64-pc-windows-msvc` |
| `vst3_arch_dir` | `x86_64-win` (se usa dentro de `Contents/`) |

Campos por `[[plugin]]`:

| Campo | Obligatorio | Descripción |
|---|---|---|
| `name` | sí | Nombre visible y nombre del `.vst3` |
| `crate` | sí | Paquete Cargo |
| `manifest` | sí | `Cargo.toml` del workspace independiente |
| `bundle` | sí | Ruta del bundle, relativa al repo |
| `external_dependency` | sí | Dependencia nativa; `"none"` si es Rust puro |
| `windows` | sí | `true` compila y empaqueta; `false` excepción §10.3 |
| `reason` | sí | Justificación de la decisión |
| `runtime_dll` | no | DLL de runtime a copiar en `Contents/x86_64-win/` |
| `license_file` | no | Archivo de licencias de terceros (relativo al repo) para `Contents/Resources/` |
| `samples_script` | no | Script PowerShell (relativo al repo) invocado con `-OutDir <bundle>/Contents/Resources/samples` |

Las rutas son relativas a la raíz del repositorio. No se duplica la versión: se
lee del `Cargo.toml` del crate, igual que hace el PKGBUILD en Linux.

Formato plano a propósito: el script implementa un lector TOML mínimo
(`[[plugin]]` + strings/booleanos/enteros en una línea). No usar tablas
anidadas, arrays ni comentarios al final de un valor.

## Agregar un plugin futuro

1. Crear `plugins/<nombre>` como workspace independiente con
   `crate-type = ["cdylib", "lib"]`, `nice-plug` y `nice_export_vst3!`.
2. Agregar el bloque `[[plugin]]` a `packaging/windows/plugins.toml` con
   `windows = true` y `external_dependency`.
3. Ejecutar `build-plugins.ps1` y verificar que exista
   `Contents/x86_64-win/<nombre>.vst3`.
4. Pasar `klyntone-vst3-probe` contra el bundle en Windows y probar la
   instalación del MSI (escaneo + procesamiento).

Si el plugin no compila en Windows, el release Windows falla; la única salida es
la excepción documentada de §10.3 (`windows = false` + `reason`).

## Orchestra y Percussion

`Klyntone Orchestra` y `Klyntone Percussion` están habilitados en Windows
(`windows = true`):

- `packaging/windows/prepare-sfizz.ps1` descarga el release oficial de
  `sfztools/sfizz` 1.2.3 para Windows x64:
  - URL: `https://github.com/sfztools/sfizz/releases/download/1.2.3/sfizz-1.2.3-win64.zip`
  - SHA256: `7431cbe9b7f2e71a9ff4b12fbbe82c766dbf75b1eedecca627e7506cb06a9fcc`
- Extrae `bin/Release/sfizz.dll` -> `<Prefix>/bin/sfizz.dll` y
  `lib/Release/sfizz.lib` -> `<Prefix>/lib/sfizz.lib`, valida que `sfizz.dll`
  sea un PE x86_64 y guarda `1.2.3` en `<Prefix>/VERSION`.
- Por defecto usa la cache `packaging/windows/.cache/sfizz/` y el prefijo
  `packaging/windows/.cache/sfizz/prefix/` (ya ignorado por `.gitignore`), con
  fast-path cuando el prefijo ya contiene `bin/sfizz.dll`, `lib/sfizz.lib` y
  `VERSION`.
- La DLL oficial `sfizz.dll` 1.2.3 x64 es autocontenida (solo depende de
  `KERNEL32.dll`) y se carga dinámicamente en runtime desde
  `Contents/x86_64-win/sfizz.dll`, por lo que `Klyntone Orchestra.vst3` carga
  con `LoadLibraryW` sin requerir `SFIZZ_PREFIX` ni DLLs en `PATH`.
- `plugins/klyntone-orchestra/THIRD_PARTY_LICENSES.md` y
  `plugins/klyntone-percussion/THIRD_PARTY_LICENSES.md` se copian a
  `Contents/Resources/THIRD_PARTY_LICENSES.md` dentro de cada bundle.
- Para `Klyntone Percussion`, `packaging/percussion/prepare-samples.ps1` descarga,
  verifica por SHA256 (usando la caché `packaging/windows/.cache/percussion-samples`)
  y genera `kit.sfz`, `SAMPLES_LICENSES.md` y los `.wav` CC0 1.0 en
  `Contents/Resources/samples/` (ver `packaging/percussion/README.md`).

Linux sigue instalando Orchestra y Percussion con `sfizz-lib` del sistema
mediante los scripts `bundle-linux.sh` de cada plugin.

## CI

`.github/workflows/plugins.yml` corre el job `windows-plugins`
(`windows-latest`):

1. instala Rust estable + target MSVC y cachea cargo, `packaging/windows/.cache/sfizz` y `packaging/windows/.cache/percussion-samples`;
2. ejecuta `prepare-sfizz.ps1` y exporta `SFIZZ_PREFIX` / `SFIZZ_VERSION=1.2.3`;
3. ejecuta `cargo test --release --locked` para `klyntone-orchestra` y `klyntone-percussion`;
4. ejecuta `build-plugins.ps1` y `build-plugins.ps1 -VerifyOnly` como gate independiente;
5. limpia `SFIZZ_PREFIX` y corre un smoke test `LoadLibraryW` + `GetProcAddress("GetPluginFactory")` + `FreeLibrary` sobre cada `*.vst3` bajo `packaging/windows/bundles/`;
6. publica `packaging/windows/bundles/` completo (incluidos `sfizz.dll`, `Contents/Resources/THIRD_PARTY_LICENSES.md` y `Contents/Resources/samples/` de Percussion) como artefacto `klyntone-windows-vst3`.

El job falla si un plugin `windows = true` no compila, si un bundle declarado
no contiene `Contents/x86_64-win/*.vst3` (o su `runtime_dll` / `license_file` /
`samples_script`), o si el smoke test `LoadLibraryW` falla.

## Integración con el MSI (P7)

P7 debe iterar `packaging/windows/plugins.toml` y, por cada plugin con
`windows = true`:

- instalar `<bundle>` en `C:\Program Files\Common Files\VST3\`;
- tomar la versión del `Cargo.toml` del crate (debe coincidir con el PKGBUILD);
- incluir los mismos bundles en el zip portable;
- fallar el build si el bundle no existe.

Linux no cambia: los plugins se siguen instalando en `/usr/lib/vst3/` desde el
PKGBUILD con los scripts `bundle-linux.sh` de cada plugin.

Implementado en [Instalador MSI y zip portable](#instalador-msi-y-zip-portable-p7).

## Instalador MSI y zip portable (P7)

`packaging/windows/installer/` contiene el paquete WiX v4 y
`packaging/windows/build-installer.ps1` orquesta el empaquetado completo.

### Contenido del MSI

| Destino | Origen |
|---|---|
| `%ProgramFiles%\Klyntone\klyntone.exe` | `cargo build --release --locked --target x86_64-pc-windows-msvc --bin klyntone` |
| `%ProgramFiles%\Klyntone\*.dll` | `installed\x64-windows\bin\*.dll` de vcpkg (FFmpeg) |
| `%ProgramFiles%\Klyntone\klyntone.ico` | `packaging/icons/klyntone.ico` |
| `%ProgramFiles%\Klyntone\tools\ffmpeg.exe` | descarga fijada (ver abajo) |
| `%ProgramFiles%\Klyntone\tools\rubberband.exe` + `sndfile.dll` | descarga fijada (el CLI oficial enlaza `sndfile.dll`) |
| `%ProgramFiles%\Klyntone\tools\*=LICENSE/COPYING` | textos de licencia de los binarios GPL |
| `%CommonProgramFiles%\VST3\<plugin>.vst3\Contents\x86_64-win\<plugin>.vst3` | bundles de `build-plugins.ps1` (incluye `Contents\x86_64-win\sfizz.dll`, `Contents\Resources\THIRD_PARTY_LICENSES.md` para Orchestra/Percussion y `Contents\Resources\samples\` para Percussion) |
| Menú Inicio > Klyntone | acceso directo con el icono del MSI |

Es un paquete `perMachine` (`Scope="perMachine"`), de modo que la carpeta común
de VST3 y `Program Files` funcionan para todos los usuarios. Windows 10 22H2 /
Windows 11 x64 (decisión 1). La versión sale de `[workspace.package]` en
`Cargo.toml`, igual que en el PKGBUILD.

La parte estable (app, icono, herramientas, acceso directo) vive en
`installer/klyntone.wxs`. `build-installer.ps1` genera
`installer/generated/payload.wxs` con las DLLs y los bundles del manifiesto;
los GUID de esos componentes son deterministas (MD5 de la ruta relativa), así
que reinstalar/actualizar no duplica componentes. El manifiesto `plugins.toml`
**no se modifica**: se sigue leyendo tal cual.

### Uso

Desde la raíz del repo, en Windows con vcpkg, WiX v4 y el target MSVC:

```powershell
# Instala WiX v4 una sola vez
dotnet tool install --global wix --version 4.*

# Build completo: app + DLLs + herramientas + plugins + MSI + zip
pwsh -NoProfile -File packaging/windows/build-installer.ps1

# Validación del MSI con instalación administrativa
pwsh -NoProfile -File packaging/windows/installer/verify-msi.ps1
```

Salida:

```
packaging/windows/out/klyntone-<version>-win64.msi
packaging/windows/out/klyntone-<version>-win64-portable.zip
```

Opciones:

| Parámetro | Descripción |
|---|---|
| `-VcpkgRoot` | Raíz de vcpkg; default `VCPKG_INSTALLATION_ROOT` o `C:\vcpkg` |
| `-Triplet` | Default `x64-windows` |
| `-StageDir` / `-OutDir` | Staging y salida; default `stage/` y `out/` |
| `-ToolCache` | Cache de descargas; default `.cache/tools` |
| `-SkipApp` | No recompila la app; exige el exe ya en staging |
| `-SkipPlugins` | Solo desarrollo: MSI sin plugins (viola §10.3) |
| `-NoZip` | Solo el MSI |
| `-Sign` | Invoca `sign.ps1` (firma diferida, ver abajo) |

El script exporta `FFMPEG_DIR`, `PKG_CONFIG_PATH` y `tools\pkgconf` desde vcpkg
antes de invocar `cargo`, igual que el job Windows de `ci.yml`.

### Descargas fijadas (URL + SHA256)

Los binarios de línea de comandos no vienen de vcpkg: vcpkg compila las DLLs
que enlaza la app, mientras que las herramientas que Klyntone invoca como
proceso (`<exe_dir>\tools\`, decisión 3) se toman de builds inmutable
publicados. `ffmpeg.exe` es un build **estático** a propósito: así no comparte
DLLs con las de vcpkg (que pueden ser de otra versión) y no hay riesgo de
mezclar runtimes.

| Herramienta | URL fija | SHA256 |
|---|---|---|
| FFmpeg 9.0.2 essentials (estático) | `https://www.gyan.dev/ffmpeg/builds/packages/ffmpeg-9.0.2-essentials_build.zip` | `60f467265b1e312373dbcd92200c2618a74850f98d3d078e94296bb3fa2047ba` |
| Rubber Band 4.0.0 CLI (GPL, Windows) | `https://breakfastquay.com/files/releases/rubberband-4.0.0-gpl-executable-windows.zip` | `f2d47fc64dbb42f6cc62edf7933ac4fa89d8f0ef8b9cf97b6afc263a7fe05644` |

Del ZIP de FFmpeg se copia solo `bin/ffmpeg.exe` y `LICENSE`. Del de Rubber
Band, `rubberband.exe`, `sndfile.dll` (dependencia dinámica del CLI oficial) y
`COPYING.txt`. Ambos SHA256 se verificaron contra el archivo descargado y, en
FFmpeg, contra el `.sha256` publicado por gyan.dev; si el hash no coincide el
script descarta el archivo y falla sin generar nada. La cache
`packaging/windows/.cache/tools/` evita repetir la descarga (~50 MB).

Para actualizar una herramienta: descargar la nueva URL inmutable, recalcular
`Get-FileHash -Algorithm SHA256`, actualizar la tabla `$ToolDownloads` de
`build-installer.ps1` y esta tabla del README. No se usan URLs "latest".

### Firma (diferida)

Según §9.1, el MSI y el portable se publican **sin firmar** durante el
desarrollo; UAC los instala con el prompt normal. El hook ya existe:
`packaging/windows/sign.ps1` firma con `signtool` usando
`KLYNTONE_SIGN_CERT` (thumbprint o `.pfx`) y `KLYNTONE_SIGN_PASSWORD`. Sin esas
variables falla con un mensaje explícito, y `build-installer.ps1 -Sign` solo se
invoca cuando la firma esté configurada. No hay certificado ni secretos en el
repo; activar la firma es exponer los secretos en CI y pasar `-Sign`.

### Verificación

`installer/verify-msi.ps1` ejecuta `msiexec /a <msi> TARGETDIR=<dir> /qn` y
comprueba sobre la imagen administrativa que existen `klyntone.exe`,
`klyntone.ico`, las DLLs `avcodec/avformat/avutil/swresample/swscale`, las tres
herramientas de `tools\` y cada `.vst3` declarado con `windows = true` bajo una
ruta `VST3` (junto con su `runtime_dll` en el mismo directorio que `<name>.vst3`
y su `license_file` en `Contents/Resources/` cuando se declaran en
`plugins.toml`). No deja la app instalada y no requiere UAC en el runner (corre
como administrador).

`.github/workflows/windows-installer.yml` corre en `windows-latest`: instala
WiX v4 y vcpkg FFmpeg, cachea cargo, `.cache/tools`, `.cache/sfizz` y
`.cache/percussion-samples`, ejecuta
`build-plugins.ps1` dentro de `build-installer.ps1`, valida con `verify-msi.ps1`
y publica `klyntone-windows-msi` y `klyntone-windows-portable`. Los pasos
PowerShell se invocan con `pwsh -NoProfile -File ...`.

### Orchestra, Percussion y §10.3

Los cuatro plugins propios (`Klyntone Noctyra`, `Klyntone Fracture`, `Klyntone
Orchestra` y `Klyntone Percussion`) tienen `windows = true` en `plugins.toml`, por lo que `New-PayloadWxs`
y el zip portable incluyen automáticamente los cuatro bundles completos (incluido
`Contents/x86_64-win/sfizz.dll`, `Contents/Resources/THIRD_PARTY_LICENSES.md`
y `Contents/Resources/samples/` cuando corresponde). Que ningún plugin `windows = true` o archivo declarado falte es
un fallo duro del script, no un warning.

