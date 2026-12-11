#!/usr/bin/env pwsh
#Requires -Version 5.1
<#
.SYNOPSIS
    Compila y empaqueta los plugins VST3 propios para Windows x64.

.DESCRIPTION
    Lee packaging/windows/plugins.toml (manifiesto único) y, para cada plugin
    con windows = true:
      1. cargo build --release --locked --target x86_64-pc-windows-msvc
      2. copia el cdylib a <bundle>/Contents/x86_64-win/<name>.vst3
      3. valida que el archivo sea un PE x86_64

    Los plugins con windows = false no se compilan; su bundle se elimina del
    directorio de salida para que el MSI (P7) nunca empaquete un artefacto
    obsoleto. La excepción debe estar documentada en el manifiesto (§10.3).

    -VerifyOnly comprueba los bundles ya construidos sin invocar a cargo. Es el
    gate que corre el job `windows` de .github/workflows/plugins.yml.

.PARAMETER Manifest
    Ruta al manifiesto. Por defecto packaging/windows/plugins.toml.

.PARAMETER Target
    Target de Rust. Por defecto el `target` del manifiesto.

.PARAMETER SfizzPrefix
    Prefijo alternativo con lib/sfizz.lib y bin/sfizz.dll para plugins con
    `runtime_dll`. Si se omite, usa $env:SFIZZ_PREFIX o invoca prepare-sfizz.ps1.

.PARAMETER VerifyOnly
    No compila: solo verifica los bundles declarados con windows = true.

.EXAMPLE
    pwsh -File packaging/windows/build-plugins.ps1

.EXAMPLE
    pwsh -File packaging/windows/build-plugins.ps1 -VerifyOnly
#>
[CmdletBinding()]
param(
    [string]$Manifest,
    [string]$Target,
    [string]$SfizzPrefix,
    [switch]$VerifyOnly
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot = (Resolve-Path (Join-Path (Join-Path $PSScriptRoot '..') '..')).Path
if (-not $Manifest) {
    $Manifest = Join-Path $PSScriptRoot 'plugins.toml'
}
if (-not (Test-Path -LiteralPath $Manifest -PathType Leaf)) {
    throw "No existe el manifiesto de plugins: $Manifest"
}
$Manifest = (Resolve-Path -LiteralPath $Manifest).Path

$RequiredPluginFields = @(
    'name', 'crate', 'manifest', 'bundle',
    'external_dependency', 'windows', 'reason'
)

function Read-PluginsManifest {
    param([string]$Path)

    $meta = [ordered]@{}
    $plugins = [System.Collections.Generic.List[object]]::new()
    $current = $null
    $lineNumber = 0

    foreach ($raw in (Get-Content -LiteralPath $Path -Encoding UTF8)) {
        $lineNumber++
        $line = $raw.Trim()

        if ($line -eq '' -or $line.StartsWith('#')) { continue }

        if ($line -eq '[[plugin]]') {
            if ($null -ne $current) { $plugins.Add([pscustomobject]$current) }
            $current = [ordered]@{}
            continue
        }

        if ($line.StartsWith('[')) {
            throw "Manifiesto $Path línea ${lineNumber}: sección no soportada '$line'. Solo [[plugin]]."
        }

        $match = [regex]::Match($line, '^(?<key>[A-Za-z_][A-Za-z0-9_]*)\s*=\s*(?<value>.+)$')
        if (-not $match.Success) {
            throw "Manifiesto $Path línea ${lineNumber}: se esperaba 'clave = valor', se leyó '$line'."
        }

        $key = $match.Groups['key'].Value
        $valueText = $match.Groups['value'].Value.Trim()

        $stringMatch = [regex]::Match($valueText, '^"(?<text>(?:[^"\\]|\\.)*)"$')
        if ($stringMatch.Success) {
            $text = $stringMatch.Groups['text'].Value
            $text = $text.Replace('\"', '"').Replace('\\', '\')
            $value = $text
        }
        elseif ($valueText -eq 'true') { $value = $true }
        elseif ($valueText -eq 'false') { $value = $false }
        elseif ($valueText -match '^-?[0-9]+$') { $value = [int]$valueText }
        else {
            throw "Manifiesto $Path línea ${lineNumber}: valor no soportado '$valueText' (usar string entre comillas, booleano o entero)."
        }

        if ($null -eq $current) { $meta[$key] = $value }
        else { $current[$key] = $value }
    }

    if ($null -ne $current) { $plugins.Add([pscustomobject]$current) }

    if ($plugins.Count -eq 0) {
        throw "Manifiesto ${Path}: no contiene ningún bloque [[plugin]]."
    }

    foreach ($plugin in $plugins) {
        foreach ($field in $RequiredPluginFields) {
            if (-not $plugin.PSObject.Properties[$field]) {
                $name = if ($plugin.PSObject.Properties['name']) { $plugin.name } else { '(sin nombre)' }
                throw "Manifiesto ${Path}: al plugin '$name' le falta el campo obligatorio '$field'."
            }
        }
        if ($plugin.windows -isnot [bool]) {
            throw "Manifiesto ${Path}: '$($plugin.name)'.windows debe ser true o false."
        }
        if ([IO.Path]::IsPathRooted($plugin.manifest)) {
            throw "Manifiesto ${Path}: '$($plugin.name)'.manifest debe ser relativo al repo."
        }
        if ([IO.Path]::IsPathRooted($plugin.bundle)) {
            throw "Manifiesto ${Path}: '$($plugin.name)'.bundle debe ser relativo al repo."
        }
        $runtimeDllProp = $plugin.PSObject.Properties['runtime_dll']
        if ($runtimeDllProp) {
            if ($runtimeDllProp.Value -isnot [string] -or [string]::IsNullOrWhiteSpace($runtimeDllProp.Value)) {
                throw "Manifiesto ${Path}: '$($plugin.name)'.runtime_dll debe ser un nombre de archivo no vacío."
            }
            if ([IO.Path]::GetFileName($runtimeDllProp.Value) -ne $runtimeDllProp.Value) {
                throw "Manifiesto ${Path}: '$($plugin.name)'.runtime_dll debe ser solo el nombre de archivo."
            }
        }
        $licenseFileProp = $plugin.PSObject.Properties['license_file']
        if ($licenseFileProp) {
            if ($licenseFileProp.Value -isnot [string] -or [string]::IsNullOrWhiteSpace($licenseFileProp.Value)) {
                throw "Manifiesto ${Path}: '$($plugin.name)'.license_file debe ser una ruta relativa no vacía."
            }
            if ([IO.Path]::IsPathRooted($licenseFileProp.Value)) {
                throw "Manifiesto ${Path}: '$($plugin.name)'.license_file debe ser relativo al repo."
            }
        }
        $samplesScriptProp = $plugin.PSObject.Properties['samples_script']
        if ($samplesScriptProp) {
            if ($samplesScriptProp.Value -isnot [string] -or [string]::IsNullOrWhiteSpace($samplesScriptProp.Value)) {
                throw "Manifiesto ${Path}: '$($plugin.name)'.samples_script debe ser una ruta relativa no vacía."
            }
            if ([IO.Path]::IsPathRooted($samplesScriptProp.Value)) {
                throw "Manifiesto ${Path}: '$($plugin.name)'.samples_script debe ser relativo al repo."
            }
        }
    }

    return [pscustomobject]@{ Meta = [pscustomobject]$meta; Plugins = $plugins.ToArray() }
}

function Get-OptionalProperty {
    param(
        [pscustomobject]$Object,
        [string]$Name
    )

    $prop = $Object.PSObject.Properties[$Name]
    if ($null -eq $prop) { return $null }
    return $prop.Value
}

function Resolve-SfizzPrefix {
    param(
        [string]$RuntimeDll,
        [string]$ExplicitPrefix
    )

    $defaultPrefix = Join-Path (Join-Path $PSScriptRoot '.cache/sfizz') 'prefix'

    if ($ExplicitPrefix) {
        $resolved = if ([IO.Path]::IsPathRooted($ExplicitPrefix)) { $ExplicitPrefix } else { Join-Path $RepoRoot $ExplicitPrefix }
        $dllPath = Join-Path (Join-Path $resolved 'bin') $RuntimeDll
        if (-not (Test-Path -LiteralPath $dllPath -PathType Leaf)) {
            throw "El prefijo -SfizzPrefix '$resolved' no contiene bin/$RuntimeDll."
        }
        $resolved = (Resolve-Path -LiteralPath $resolved).Path
        $env:SFIZZ_PREFIX = $resolved
        if (-not $env:SFIZZ_VERSION) {
            $verPath = Join-Path $resolved 'VERSION'
            if (Test-Path -LiteralPath $verPath -PathType Leaf) {
                $env:SFIZZ_VERSION = (Get-Content -LiteralPath $verPath -Raw -Encoding UTF8).Trim()
            }
            else {
                $env:SFIZZ_VERSION = '1.2.3'
            }
        }
        return $resolved
    }

    if ($env:SFIZZ_PREFIX) {
        $envPrefix = $env:SFIZZ_PREFIX
        $dllPath = Join-Path (Join-Path $envPrefix 'bin') $RuntimeDll
        if (Test-Path -LiteralPath $dllPath -PathType Leaf) {
            $resolved = (Resolve-Path -LiteralPath $envPrefix).Path
            $env:SFIZZ_PREFIX = $resolved
            if (-not $env:SFIZZ_VERSION) {
                $verPath = Join-Path $resolved 'VERSION'
                if (Test-Path -LiteralPath $verPath -PathType Leaf) {
                    $env:SFIZZ_VERSION = (Get-Content -LiteralPath $verPath -Raw -Encoding UTF8).Trim()
                }
                else {
                    $env:SFIZZ_VERSION = '1.2.3'
                }
            }
            return $resolved
        }
    }

    $prepareScript = Join-Path $PSScriptRoot 'prepare-sfizz.ps1'
    if (-not (Test-Path -LiteralPath $prepareScript -PathType Leaf)) {
        throw "No existe $prepareScript para preparar $RuntimeDll."
    }
    & $prepareScript -Prefix $defaultPrefix
    $resolvedDefault = (Resolve-Path -LiteralPath $defaultPrefix).Path
    if (-not (Test-Path -LiteralPath (Join-Path (Join-Path $resolvedDefault 'bin') $RuntimeDll) -PathType Leaf)) {
        throw "prepare-sfizz.ps1 no generó bin/$RuntimeDll en $resolvedDefault."
    }
    $env:SFIZZ_PREFIX = $resolvedDefault
    $env:SFIZZ_VERSION = '1.2.3'
    return $resolvedDefault
}

function Assert-Toolchain {
    param([string]$RustTarget)

    if ([System.Environment]::OSVersion.Platform -ne [System.PlatformID]::Win32NT) {
        throw "build-plugins.ps1 debe ejecutarse en Windows. En Linux usá los scripts bundle-linux.sh de cada plugin."
    }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'No se encontró `cargo`. Instalá Rust con rustup: https://rustup.rs'
    }
    if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) {
        throw 'No se encontró `rustup`; no se puede verificar ni instalar el target MSVC. Instalá Rust con rustup.'
    }

    $installed = @(& rustup target list --installed)
    if ($LASTEXITCODE -ne 0) {
        throw '`rustup target list --installed` falló; revisá la instalación de Rust.'
    }
    if ($installed -notcontains $RustTarget) {
        throw "Falta el target $RustTarget. Ejecutá: rustup target add $RustTarget (requiere Visual Studio Build Tools con la carga C++)."
    }
}

function Get-CdylibFileName {
    param([string]$ManifestPath)

    $json = (& cargo metadata --no-deps --format-version 1 --manifest-path $ManifestPath) -join "`n"
    if ($LASTEXITCODE -ne 0) {
        throw "cargo metadata falló para $ManifestPath."
    }

    $metadata = $json | ConvertFrom-Json
    foreach ($package in $metadata.packages) {
        foreach ($crateTarget in $package.targets) {
            if ($crateTarget.kind -contains 'cdylib') {
                return "$($crateTarget.name).dll"
            }
        }
    }

    throw "$ManifestPath no declara un target crate-type cdylib."
}

function Assert-PeX64 {
    param([string]$Path)

    $bytes = [IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 0x40 -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) {
        throw "$Path no es un binario PE (falta la firma MZ)."
    }

    $peOffset = [BitConverter]::ToInt32($bytes, 0x3C)
    if ($peOffset -lt 0 -or ($peOffset + 6) -ge $bytes.Length) {
        throw "$Path tiene un encabezado PE inválido."
    }
    if ($bytes[$peOffset] -ne 0x50 -or $bytes[$peOffset + 1] -ne 0x45) {
        throw "$Path no es un binario PE (falta la firma PE)."
    }

    $machine = [BitConverter]::ToUInt16($bytes, $peOffset + 4)
    if ($machine -ne 0x8664) {
        throw ("$Path no es x86_64: machine 0x{0:X4}, se esperaba 0x8664." -f $machine)
    }
}

function Test-PluginBundle {
    param(
        [pscustomobject]$Plugin,
        [string]$ArchDir
    )

    $bundlePath = Join-Path $RepoRoot $Plugin.bundle
    if (-not (Test-Path -LiteralPath $bundlePath -PathType Container)) {
        throw "Falta el bundle de '$($Plugin.name)': $bundlePath"
    }

    $archPath = Join-Path (Join-Path $bundlePath 'Contents') $ArchDir
    if (-not (Test-Path -LiteralPath $archPath -PathType Container)) {
        throw "El bundle de '$($Plugin.name)' no contiene Contents/$ArchDir ($archPath)."
    }

    $expected = Join-Path $archPath ($Plugin.name + '.vst3')
    if (-not (Test-Path -LiteralPath $expected -PathType Leaf)) {
        throw "El bundle de '$($Plugin.name)' no contiene $ArchDir/$($Plugin.name).vst3."
    }

    $found = @(Get-ChildItem -LiteralPath $archPath -Filter '*.vst3' -File)
    if ($found.Count -eq 0) {
        throw "El bundle de '$($Plugin.name)' no contiene ningún .vst3 en $archPath."
    }

    Assert-PeX64 -Path $expected

    $runtimeDll = Get-OptionalProperty -Object $Plugin -Name 'runtime_dll'
    if ($runtimeDll) {
        $runtimeDllPath = Join-Path $archPath $runtimeDll
        if (-not (Test-Path -LiteralPath $runtimeDllPath -PathType Leaf)) {
            throw "El bundle de '$($Plugin.name)' no contiene $ArchDir/$runtimeDll."
        }
        Assert-PeX64 -Path $runtimeDllPath
    }

    $licenseFile = Get-OptionalProperty -Object $Plugin -Name 'license_file'
    if ($licenseFile) {
        $licenseLeaf = Split-Path -Leaf $licenseFile
        $licensePath = Join-Path (Join-Path (Join-Path $bundlePath 'Contents') 'Resources') $licenseLeaf
        if (-not (Test-Path -LiteralPath $licensePath -PathType Leaf)) {
            throw "El bundle de '$($Plugin.name)' no contiene Contents/Resources/$licenseLeaf."
        }
    }

    $samplesScript = Get-OptionalProperty -Object $Plugin -Name 'samples_script'
    if ($samplesScript) {
        $samplesRoot = Join-Path (Join-Path (Join-Path $bundlePath 'Contents') 'Resources') 'samples'
        $kitSfzPath = Join-Path $samplesRoot 'kit.sfz'
        if (-not (Test-Path -LiteralPath $kitSfzPath -PathType Leaf)) {
            throw "El bundle de '$($Plugin.name)' no contiene Contents/Resources/samples/kit.sfz."
        }
        $samplesLicensesPath = Join-Path $samplesRoot 'SAMPLES_LICENSES.md'
        if (-not (Test-Path -LiteralPath $samplesLicensesPath -PathType Leaf)) {
            throw "El bundle de '$($Plugin.name)' no contiene Contents/Resources/samples/SAMPLES_LICENSES.md."
        }
        $samplesWavRoot = Join-Path $samplesRoot 'samples'
        if (-not (Test-Path -LiteralPath $samplesWavRoot -PathType Container)) {
            throw "El bundle de '$($Plugin.name)' no contiene Contents/Resources/samples/samples."
        }
        $wavFiles = @(Get-ChildItem -LiteralPath $samplesWavRoot -Recurse -File -Filter '*.wav' -ErrorAction SilentlyContinue)
        if ($wavFiles.Count -eq 0) {
            throw "El bundle de '$($Plugin.name)' no contiene archivos .wav en Contents/Resources/samples/samples."
        }
    }

    Write-Host "OK  $($Plugin.name) -> $expected"
}

$manifestData = Read-PluginsManifest -Path $Manifest

$archDirProperty = $manifestData.Meta.PSObject.Properties['vst3_arch_dir']
if (-not $archDirProperty -or -not $archDirProperty.Value) {
    throw "Manifiesto ${Manifest}: falta la clave global 'vst3_arch_dir'."
}
$archDir = $archDirProperty.Value

if (-not $Target) {
    $targetProperty = $manifestData.Meta.PSObject.Properties['target']
    if (-not $targetProperty -or -not $targetProperty.Value) {
        throw "Manifiesto ${Manifest}: falta la clave global 'target' y no se pasó -Target."
    }
    $Target = $targetProperty.Value
}

if (-not $VerifyOnly) {
    Assert-Toolchain -RustTarget $Target
    Write-Host "Compilando plugins Windows ($Target) desde $Manifest"
}

$built = 0
$skipped = 0

foreach ($plugin in $manifestData.Plugins) {
    if (-not $plugin.windows) {
        $bundlePath = Join-Path $RepoRoot $plugin.bundle
        if (-not $VerifyOnly -and (Test-Path -LiteralPath $bundlePath)) {
            Remove-Item -LiteralPath $bundlePath -Recurse -Force
        }
        Write-Host "SKIP $($plugin.name): windows = false ($($plugin.reason))"
        $skipped++
        continue
    }

    if (-not $VerifyOnly) {
        $crateManifest = Join-Path $RepoRoot $plugin.manifest
        if (-not (Test-Path -LiteralPath $crateManifest -PathType Leaf)) {
            throw "No existe el Cargo.toml de '$($plugin.name)': $crateManifest"
        }

        $runtimeDll = Get-OptionalProperty -Object $plugin -Name 'runtime_dll'
        $licenseFile = Get-OptionalProperty -Object $plugin -Name 'license_file'
        $samplesScript = Get-OptionalProperty -Object $plugin -Name 'samples_script'

        $resolvedSfizzPrefix = $null
        if ($runtimeDll) {
            $resolvedSfizzPrefix = Resolve-SfizzPrefix -RuntimeDll $runtimeDll -ExplicitPrefix $SfizzPrefix
        }

        $licenseSource = $null
        if ($licenseFile) {
            $licenseSource = Join-Path $RepoRoot $licenseFile
            if (-not (Test-Path -LiteralPath $licenseSource -PathType Leaf)) {
                throw "Falta el archivo de licencias de '$($plugin.name)': $licenseSource"
            }
        }

        $samplesScriptPath = $null
        if ($samplesScript) {
            $samplesScriptPath = Join-Path $RepoRoot $samplesScript
            if (-not (Test-Path -LiteralPath $samplesScriptPath -PathType Leaf)) {
                throw "Falta el script de samples de '$($plugin.name)': $samplesScriptPath"
            }
        }

        $crateDir = Split-Path -Parent $crateManifest
        $targetDir = Join-Path $crateDir 'target'

        Write-Host "BUILD $($plugin.name) ($($plugin.crate))"
        & cargo build --release --locked --target $Target --target-dir $targetDir --manifest-path $crateManifest --lib
        if ($LASTEXITCODE -ne 0) {
            throw "La compilación de '$($plugin.name)' falló (cargo exit $LASTEXITCODE). Corregí el crate antes de empaquetar."
        }

        $dllName = Get-CdylibFileName -ManifestPath $crateManifest
        $dllPath = Join-Path (Join-Path $targetDir $Target) (Join-Path 'release' $dllName)
        if (-not (Test-Path -LiteralPath $dllPath -PathType Leaf)) {
            throw "Cargo no generó el cdylib esperado para '$($plugin.name)': $dllPath"
        }

        $bundlePath = Join-Path $RepoRoot $plugin.bundle
        if (Test-Path -LiteralPath $bundlePath) {
            Remove-Item -LiteralPath $bundlePath -Recurse -Force
        }
        $archPath = Join-Path (Join-Path $bundlePath 'Contents') $archDir
        New-Item -ItemType Directory -Force -Path $archPath | Out-Null

        $destination = Join-Path $archPath ($plugin.name + '.vst3')
        Copy-Item -LiteralPath $dllPath -Destination $destination

        Assert-PeX64 -Path $destination
        Write-Host "  copiado $dllName -> $destination"

        if ($runtimeDll) {
            $runtimeDllSource = Join-Path (Join-Path $resolvedSfizzPrefix 'bin') $runtimeDll
            $runtimeDllDest = Join-Path $archPath $runtimeDll
            Copy-Item -LiteralPath $runtimeDllSource -Destination $runtimeDllDest -Force
            Assert-PeX64 -Path $runtimeDllDest
            Write-Host "  copiado $runtimeDll -> $runtimeDllDest"
        }

        if ($licenseSource) {
            $resourcesDir = Join-Path (Join-Path $bundlePath 'Contents') 'Resources'
            New-Item -ItemType Directory -Force -Path $resourcesDir | Out-Null
            $licenseLeaf = Split-Path -Leaf $licenseSource
            $licenseDest = Join-Path $resourcesDir $licenseLeaf
            Copy-Item -LiteralPath $licenseSource -Destination $licenseDest -Force
            Write-Host "  copiado $licenseLeaf -> $licenseDest"
        }

        if ($samplesScriptPath) {
            $samplesOutDir = Join-Path (Join-Path $bundlePath 'Contents') (Join-Path 'Resources' 'samples')
            Write-Host "  preparando samples -> $samplesOutDir"
            $global:LASTEXITCODE = 0
            & $samplesScriptPath -OutDir $samplesOutDir
            if ($null -ne $LASTEXITCODE -and $LASTEXITCODE -ne 0) {
                throw "El script de samples '$samplesScript' falló para '$($plugin.name)' (exit $LASTEXITCODE)."
            }
        }
    }

    Test-PluginBundle -Plugin $plugin -ArchDir $archDir
    $built++
}

if ($built -eq 0) {
    throw "Ningún plugin tiene windows = true en $Manifest; no hay bundles para entregar."
}

Write-Host "Listo: $built plugin(s) empaquetado(s), $skipped omitido(s) por windows = false."
