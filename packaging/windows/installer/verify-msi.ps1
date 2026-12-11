#!/usr/bin/env pwsh
#Requires -Version 5.1
<#
.SYNOPSIS
    Valida el MSI de Klyntone con una instalación administrativa.

.DESCRIPTION
    Ejecuta `msiexec /a <msi> TARGETDIR=<dir> /qn`, espera el resultado y
    comprueba que la imagen extraída contiene lo que el paquete promete:

      - klyntone.exe y klyntone.ico;
      - las DLLs de FFmpeg (avcodec, avformat, avutil, swresample, swscale);
      - tools\ffmpeg.exe, tools\rubberband.exe y tools\sndfile.dll;
      - cada bundle declarado con windows = true en packaging/windows/plugins.toml,
        dentro de una ruta VST3.

    Es el gate real de P7 en CI: no requiere UAC en el runner (administrador)
    y no deja la app instalada en el sistema.

.PARAMETER Msi
    MSI a validar. Default: el más reciente en packaging/windows/out.

.PARAMETER TargetDir
    Carpeta donde msiexec /a extrae la imagen. Default: packaging/windows/out/msi-admin.

.PARAMETER Manifest
    Manifiesto de plugins. Default: packaging/windows/plugins.toml.

.EXAMPLE
    pwsh -NoProfile -File packaging/windows/installer/verify-msi.ps1
#>
[CmdletBinding()]
param(
    [string]$Msi,
    [string]$TargetDir,
    [string]$Manifest
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$WindowsPackagingDir = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$RepoRoot = (Resolve-Path (Join-Path (Join-Path $WindowsPackagingDir '..') '..')).Path
$OutDir = Join-Path $WindowsPackagingDir 'out'

if (-not $Msi) {
    $candidates = @(Get-ChildItem -LiteralPath $OutDir -Filter '*.msi' -File -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending)
    if ($candidates.Count -eq 0) {
        throw "No hay ningún MSI en $OutDir. Ejecutá build-installer.ps1 primero."
    }
    $Msi = $candidates[0].FullName
}
if (-not (Test-Path -LiteralPath $Msi -PathType Leaf)) {
    throw "No existe el MSI: $Msi"
}
$Msi = (Resolve-Path -LiteralPath $Msi).Path
if ((Get-Item -LiteralPath $Msi).Length -lt 1MB) {
    throw "El MSI parece incompleto (menos de 1 MB): $Msi"
}

if (-not $TargetDir) { $TargetDir = Join-Path $OutDir 'msi-admin' }
if (Test-Path -LiteralPath $TargetDir) { Remove-Item -LiteralPath $TargetDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $TargetDir | Out-Null
$TargetDir = (Resolve-Path -LiteralPath $TargetDir).Path
$logPath = Join-Path $OutDir 'msi-admin.log'

Write-Host "MSI   $Msi"
Write-Host "ADMIN $TargetDir"

$argumentLine = '/a "{0}" /qn /l*v "{1}" TARGETDIR="{2}"' -f $Msi, $logPath, $TargetDir
$process = Start-Process -FilePath 'msiexec.exe' -ArgumentList $argumentLine -Wait -PassThru
if ($process.ExitCode -ne 0 -and $process.ExitCode -ne 3010) {
    throw "msiexec /a falló con exit $($process.ExitCode). Revisá el log: $logPath"
}

function Find-RequiredFile {
    param(
        [string]$Root,
        [string]$Leaf,
        [string]$Description
    )

    $found = @(Get-ChildItem -LiteralPath $Root -Recurse -File -Filter $Leaf -ErrorAction SilentlyContinue)
    if ($found.Count -eq 0) {
        throw "El MSI no instaló $Description ('$Leaf') en la imagen administrativa."
    }
    return $found
}

$null = Find-RequiredFile -Root $TargetDir -Leaf 'klyntone.exe' -Description 'el ejecutable de la app'
$null = Find-RequiredFile -Root $TargetDir -Leaf 'klyntone.ico' -Description 'el icono Windows'

foreach ($pattern in @('avcodec-*.dll', 'avformat-*.dll', 'avutil-*.dll', 'swresample-*.dll', 'swscale-*.dll')) {
    $null = Find-RequiredFile -Root $TargetDir -Leaf $pattern -Description "la DLL de FFmpeg $pattern"
}

foreach ($tool in @('ffmpeg.exe', 'rubberband.exe', 'sndfile.dll')) {
    $toolFiles = @(Get-ChildItem -LiteralPath $TargetDir -Recurse -File -Filter $tool -ErrorAction SilentlyContinue)
    if ($toolFiles.Count -eq 0) {
        throw "El MSI no instaló tools\$tool."
    }
}

function Read-WindowsPlugins {
    param([string]$ManifestPath)

    if (-not (Test-Path -LiteralPath $ManifestPath -PathType Leaf)) {
        throw "No existe el manifiesto de plugins: $ManifestPath"
    }

    $plugins = New-Object System.Collections.Generic.List[object]
    $current = $null

    foreach ($raw in (Get-Content -LiteralPath $ManifestPath -Encoding UTF8)) {
        $line = $raw.Trim()
        if ($line -eq '' -or $line.StartsWith('#')) { continue }
        if ($line -eq '[[plugin]]') {
            if ($null -ne $current -and $current.Windows) { $plugins.Add([pscustomobject]$current) }
            $current = @{ Windows = $false; Name = ''; RuntimeDll = ''; LicenseFile = ''; SamplesScript = '' }
            continue
        }
        if ($null -eq $current -or $line.StartsWith('[')) { continue }

        $match = [regex]::Match($line, '^(?<key>[A-Za-z_][A-Za-z0-9_]*)\s*=\s*(?<value>.+)$')
        if (-not $match.Success) { continue }
        $key = $match.Groups['key'].Value
        $valueText = $match.Groups['value'].Value.Trim()

        $stringMatch = [regex]::Match($valueText, '^"(?<text>(?:[^"\\]|\\.)*)"$')
        $parsedText = if ($stringMatch.Success) {
            $stringMatch.Groups['text'].Value.Replace('\"', '"').Replace('\\', '\')
        }
        else {
            $valueText.Trim('"')
        }

        if ($key -eq 'windows') { $current.Windows = ($valueText -eq 'true') }
        elseif ($key -eq 'name') { $current.Name = $parsedText }
        elseif ($key -eq 'runtime_dll') { $current.RuntimeDll = $parsedText }
        elseif ($key -eq 'license_file') { $current.LicenseFile = $parsedText }
        elseif ($key -eq 'samples_script') { $current.SamplesScript = $parsedText }
    }
    if ($null -ne $current -and $current.Windows) { $plugins.Add([pscustomobject]$current) }

    if ($plugins.Count -eq 0) {
        throw "El manifiesto $ManifestPath no declara ningún plugin con windows = true."
    }
    return $plugins.ToArray()
}

if (-not $Manifest) { $Manifest = Join-Path $WindowsPackagingDir 'plugins.toml' }
$windowsPlugins = Read-WindowsPlugins -ManifestPath $Manifest
foreach ($plugin in $windowsPlugins) {
    $bundleFiles = @(Get-ChildItem -LiteralPath $TargetDir -Recurse -File -Filter ($plugin.Name + '.vst3') -ErrorAction SilentlyContinue)
    $vst3Files = @($bundleFiles | Where-Object { $_.FullName.Contains('VST3') })
    if ($vst3Files.Count -eq 0) {
        throw "El MSI no instaló el bundle VST3 '$($plugin.Name)' bajo una ruta VST3."
    }

    foreach ($vst3File in $vst3Files) {
        if ($plugin.RuntimeDll) {
            $expectedDll = Join-Path $vst3File.DirectoryName $plugin.RuntimeDll
            if (-not (Test-Path -LiteralPath $expectedDll -PathType Leaf)) {
                throw "El MSI no instaló '$($plugin.RuntimeDll)' junto a '$($plugin.Name).vst3' en '$($vst3File.DirectoryName)'."
            }
        }

        if ($plugin.LicenseFile) {
            $contentsDir = Split-Path -Parent $vst3File.DirectoryName
            $bundleDir = Split-Path -Parent $contentsDir
            $licenseLeaf = Split-Path -Leaf $plugin.LicenseFile
            $expectedLicense = Join-Path (Join-Path $bundleDir 'Contents') (Join-Path 'Resources' $licenseLeaf)
            if (-not (Test-Path -LiteralPath $expectedLicense -PathType Leaf)) {
                throw "El MSI no instaló '$licenseLeaf' bajo '$bundleDir' (esperado en Contents/Resources/$licenseLeaf)."
            }
        }

        if ($plugin.SamplesScript) {
            $contentsDir = Split-Path -Parent $vst3File.DirectoryName
            $bundleDir = Split-Path -Parent $contentsDir
            $expectedKitSfz = Join-Path (Join-Path (Join-Path $bundleDir 'Contents') 'Resources') (Join-Path 'samples' 'kit.sfz')
            if (-not (Test-Path -LiteralPath $expectedKitSfz -PathType Leaf)) {
                throw "El MSI no instaló 'Contents/Resources/samples/kit.sfz' bajo '$bundleDir'."
            }
        }
    }

    Write-Host "OK    VST3 $($plugin.Name)"
}

Write-Host "OK    MSI válido: app, DLLs, herramientas y $($windowsPlugins.Count) bundle(s) VST3"
