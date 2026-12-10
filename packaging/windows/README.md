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
necesitan dependencias del sistema. `klyntone-orchestra` depende de `libsfizz` y
hoy no tiene build Windows; ver [Orchestra](#orchestra).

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
| `-VerifyOnly` | — | No compila ni invoca cargo; solo valida bundles |

Salida esperada:

```
packaging/windows/bundles/
  Klyntone Noctyra.vst3/
    Contents/x86_64-win/Klyntone Noctyra.vst3
  Klyntone Fracture.vst3/
    Contents/x86_64-win/Klyntone Fracture.vst3
```

El script:

1. Lee y valida `plugins.toml`.
2. Exige `cargo`, `rustup` y el target MSVC instalado; si falta algo, falla con
   el comando exacto para corregirlo.
3. Por cada `windows = true`, ejecuta
   `cargo build --release --locked --target <target> --lib` en el workspace
   independiente del plugin y resuelve el nombre del cdylib con
   `cargo metadata`.
4. Copia el `.dll` como `<bundle>/Contents/x86_64-win/<name>.vst3`.
5. Verifica que el archivo exista, sea un PE con machine `0x8664` y que el
   bundle contenga exactamente la carpeta `Contents/x86_64-win`.
6. Para `windows = false`, no compila y elimina cualquier bundle obsoleto del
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

## Orchestra

`klyntone-orchestra` está declarado con `windows = false`:

- `plugins/sfizz-sys/build.rs` resuelve `libsfizz` solo como `.so` por
  `pkg-config` o `SFIZZ_PREFIX`; no busca `.lib`/`.dll`.
- No existe un puerto vcpkg `sfizz` (verificado: 404) ni un artefacto Windows
  versionado en el repo.
- Habilitarlo requiere un camino real: construir libsfizz para Windows
  (CMake/upstream o vcpkg si aparece el puerto), extender `build.rs` para
  encontrar el import lib y el encabezado, y copiar `sfizz.dll` junto al bundle
  (o linkear estático). Recién entonces cambiar `windows = true` y validar con
  el probe y el MSI.

Mientras tanto, el MSI no debe incluir Orchestra y Linux sigue instalándolo
desde el PKGBUILD sin cambios.

## CI

`.github/workflows/plugins.yml` agrega el job `windows-plugins`
(`windows-latest`):

1. instala Rust estable + target MSVC;
2. ejecuta `build-plugins.ps1`;
3. ejecuta `build-plugins.ps1 -VerifyOnly` como gate independiente;
4. publica los bundles como artefacto `klyntone-windows-vst3`.

El job falla si un plugin `windows = true` no compila o si un bundle declarado
no contiene `Contents/x86_64-win/*.vst3`.

## Integración con el MSI (P7)

P7 debe iterar `packaging/windows/plugins.toml` y, por cada plugin con
`windows = true`:

- instalar `<bundle>` en `C:\Program Files\Common Files\VST3\`;
- tomar la versión del `Cargo.toml` del crate (debe coincidir con el PKGBUILD);
- incluir los mismos bundles en el zip portable;
- fallar el build si el bundle no existe.

Linux no cambia: los plugins se siguen instalando en `/usr/lib/vst3/` desde el
PKGBUILD con los scripts `bundle-linux.sh` de cada plugin.
