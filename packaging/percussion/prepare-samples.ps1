#!/usr/bin/env pwsh
#Requires -Version 5.1
<#
.SYNOPSIS
    Descarga, verifica (SHA256) y genera el kit SFZ CC0 1.0 de Klyntone Percussion.

.DESCRIPTION
    Consume packaging/percussion/manifest.json para descargar los samples CC0
    fijados por commit SHA, validar su SHA256 y tamaño exacto, cachearlos en
    -CacheDir y materializar en -OutDir:

        <OutDir>/
          kit.sfz                 Kit unificado C1 (36) - C2 (43) con hint_ram_based=1
          pads/<pad>.sfz          SFZ individuales por pad
          samples/<pad>/*.wav     Archivos WAV verificados
          SAMPLES_LICENSES.md     Atribución y trazabilidad CC0 1.0
          VERSION                 Versión del pack (ej. 1.0.0)
          MANIFEST_SHA256         Hash del manifiesto usado (fast-path de caché)

.PARAMETER OutDir
    Directorio de salida del kit. Default: packaging/windows/.cache/percussion-samples/samples.

.PARAMETER CacheDir
    Directorio de caché de descargas. Default: packaging/windows/.cache/percussion-samples.

.PARAMETER ManifestPath
    Ruta al manifiesto JSON fijado. Default: packaging/percussion/manifest.json.

.PARAMETER Force
    Fuerza la regeneración de salidas aunque coincida el fast-path de caché.

.EXAMPLE
    pwsh -NoProfile -File packaging/percussion/prepare-samples.ps1
#>
[CmdletBinding()]
param(
    [string]$OutDir,
    [string]$CacheDir,
    [string]$ManifestPath,
    [switch]$Force
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot = (Resolve-Path (Join-Path (Join-Path $PSScriptRoot '..') '..')).Path
$Utf8NoBom = [System.Text.UTF8Encoding]::new($false)

function Resolve-CallerPath {
    param([string]$Path)
    if ([IO.Path]::IsPathRooted($Path)) { return $Path }
    return [IO.Path]::GetFullPath([IO.Path]::Combine((Get-Location).Path, $Path))
}

function Get-Sha256 {
    param([string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-StringSha256 {
    param([string]$Value)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $bytes = $Utf8NoBom.GetBytes($Value)
        $hash = $sha.ComputeHash($bytes)
        return ([System.BitConverter]::ToString($hash) -replace '-', '').ToLowerInvariant()
    }
    finally {
        $sha.Dispose()
    }
}

function Write-Utf8Lf {
    param(
        [string]$Path,
        [string]$Content
    )
    $parent = Split-Path -Parent $Path
    if ($parent -and -not (Test-Path -LiteralPath $parent -PathType Container)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    $normalized = $Content -replace "`r`n", "`n"
    [IO.File]::WriteAllText($Path, $normalized, $Utf8NoBom)
}

function To-NativeRelative {
    param([string]$RelPosix)
    return ($RelPosix -replace '/', [IO.Path]::DirectorySeparatorChar)
}

if (-not $ManifestPath) {
    $ManifestPath = Join-Path $PSScriptRoot 'manifest.json'
}
else {
    $ManifestPath = Resolve-CallerPath -Path $ManifestPath
}

if (-not (Test-Path -LiteralPath $ManifestPath -PathType Leaf)) {
    throw "No se encontró el manifiesto: $ManifestPath"
}

if (-not $CacheDir) {
    $CacheDir = Join-Path $RepoRoot (To-NativeRelative 'packaging/windows/.cache/percussion-samples')
}
else {
    $CacheDir = Resolve-CallerPath -Path $CacheDir
}

if (-not $OutDir) {
    $OutDir = Join-Path $CacheDir 'samples'
}
else {
    $OutDir = Resolve-CallerPath -Path $OutDir
}

$rawManifestSha = Get-Sha256 -Path $ManifestPath
$scriptSha256 = Get-Sha256 -Path $PSCommandPath
$manifestSha256 = Get-StringSha256 -Value "${rawManifestSha}:${scriptSha256}"
$manifestRaw = [IO.File]::ReadAllText($ManifestPath, [System.Text.Encoding]::UTF8)
$manifest = $manifestRaw | ConvertFrom-Json

$kitSfzPath = Join-Path $OutDir 'kit.sfz'
$manifestMarkerPath = Join-Path $OutDir 'MANIFEST_SHA256'
$versionPath = Join-Path $OutDir 'VERSION'
$licensesPath = Join-Path $OutDir 'SAMPLES_LICENSES.md'
$outSamplesDir = Join-Path $OutDir 'samples'
$outPadsDir = Join-Path $OutDir 'pads'

# Fast-path: si kit.sfz, marcadores y todos los samples existen para este mismo
# MANIFEST_SHA256, evita red y re-hashing.
if (-not $Force -and
    (Test-Path -LiteralPath $kitSfzPath -PathType Leaf) -and
    (Test-Path -LiteralPath $manifestMarkerPath -PathType Leaf) -and
    (Test-Path -LiteralPath $versionPath -PathType Leaf) -and
    (Test-Path -LiteralPath $licensesPath -PathType Leaf)) {
    $cachedManifestSha = ([IO.File]::ReadAllText($manifestMarkerPath, [System.Text.Encoding]::UTF8)).Trim()
    if ($cachedManifestSha -eq $manifestSha256) {
        $allPresent = $true
        foreach ($pad in @($manifest.pads)) {
            foreach ($reg in @($pad.regions)) {
                $samplePath = Join-Path $outSamplesDir (To-NativeRelative $reg.sample)
                if (-not (Test-Path -LiteralPath $samplePath -PathType Leaf)) {
                    $allPresent = $false
                    break
                }
                if ((Get-Item -LiteralPath $samplePath).Length -ne [int64]$reg.bytes) {
                    $allPresent = $false
                    break
                }
            }
            if (-not $allPresent) { break }
        }
        if ($allPresent) {
            $packVer = ([IO.File]::ReadAllText($versionPath, [System.Text.Encoding]::UTF8)).Trim()
            Write-Host "CACHE klyntone-percussion samples ($packVer) listo en $OutDir"
            return
        }
    }
}

$dlCacheDir = Join-Path $CacheDir 'downloads'
New-Item -ItemType Directory -Force -Path $dlCacheDir, $outSamplesDir, $outPadsDir | Out-Null

try {
    $tls12 = [System.Enum]::Parse([System.Net.SecurityProtocolType], 'Tls12')
    [System.Net.ServicePointManager]::SecurityProtocol = [System.Net.ServicePointManager]::SecurityProtocol -bor $tls12
}
catch {
    # Ignorar si la plataforma no expone Tls12 en SecurityProtocolType.
}

$downloadedCount = 0
$cachedCount = 0
$prevProgress = $ProgressPreference
$ProgressPreference = 'SilentlyContinue'

try {
    foreach ($pad in @($manifest.pads)) {
        foreach ($reg in @($pad.regions)) {
            $relNative = To-NativeRelative $reg.sample
            $cachedFile = Join-Path $dlCacheDir $relNative
            $cachedParent = Split-Path -Parent $cachedFile
            if (-not (Test-Path -LiteralPath $cachedParent -PathType Container)) {
                New-Item -ItemType Directory -Force -Path $cachedParent | Out-Null
            }

            if (Test-Path -LiteralPath $cachedFile -PathType Leaf) {
                $existingSha = Get-Sha256 -Path $cachedFile
                if ($existingSha -eq $reg.sha256) {
                    $cachedCount++
                }
                else {
                    Write-Warning "SHA256 distinto en caché para $($reg.sample); se vuelve a descargar."
                    Remove-Item -LiteralPath $cachedFile -Force
                }
            }

            if (-not (Test-Path -LiteralPath $cachedFile -PathType Leaf)) {
                $tmpFile = "${cachedFile}.part.${PID}"
                if (Test-Path -LiteralPath $tmpFile) {
                    Remove-Item -LiteralPath $tmpFile -Force
                }

                Write-Host ("GET   {0}" -f $reg.sample)
                try {
                    Invoke-WebRequest -Uri $reg.url -OutFile $tmpFile -UseBasicParsing
                }
                catch {
                    if (Test-Path -LiteralPath $tmpFile) { Remove-Item -LiteralPath $tmpFile -Force }
                    throw "No se pudo descargar $($reg.sample) desde $($reg.url): $($_.Exception.Message)"
                }

                $actualSha = Get-Sha256 -Path $tmpFile
                if ($actualSha -ne $reg.sha256) {
                    Remove-Item -LiteralPath $tmpFile -Force
                    if (Test-Path -LiteralPath $cachedFile) { Remove-Item -LiteralPath $cachedFile -Force }
                    throw ("SHA256 no coincide para {0}. Esperado: {1}; obtenido: {2}. El archivo fue eliminado." -f $reg.sample, $reg.sha256, $actualSha)
                }

                $actualBytes = (Get-Item -LiteralPath $tmpFile).Length
                if ($actualBytes -ne [int64]$reg.bytes) {
                    Remove-Item -LiteralPath $tmpFile -Force
                    if (Test-Path -LiteralPath $cachedFile) { Remove-Item -LiteralPath $cachedFile -Force }
                    throw ("Tamaño inesperado para {0}. Esperado: {1}; obtenido: {2}." -f $reg.sample, $reg.bytes, $actualBytes)
                }

                Move-Item -LiteralPath $tmpFile -Destination $cachedFile -Force
                $downloadedCount++
            }

            $destFile = Join-Path $outSamplesDir $relNative
            $destParent = Split-Path -Parent $destFile
            if (-not (Test-Path -LiteralPath $destParent -PathType Container)) {
                New-Item -ItemType Directory -Force -Path $destParent | Out-Null
            }

            $needsCopy = $true
            if (Test-Path -LiteralPath $destFile -PathType Leaf) {
                if ((Get-Item -LiteralPath $destFile).Length -eq [int64]$reg.bytes) {
                    if ((Get-Sha256 -Path $destFile) -eq $reg.sha256) {
                        $needsCopy = $false
                    }
                }
            }
            if ($needsCopy) {
                Copy-Item -LiteralPath $cachedFile -Destination $destFile -Force
            }
        }
    }
}
finally {
    $ProgressPreference = $prevProgress
}

$invCulture = [System.Globalization.CultureInfo]::InvariantCulture

# 1. Generar kit.sfz unificado
$kitLines = [System.Collections.Generic.List[string]]::new()
$kitLines.Add('// Klyntone Percussion CC0 Sample Kit')
$kitLines.Add(('// Pack: {0} v{1} ({2})' -f $manifest.name, $manifest.version, $manifest.license))
$kitLines.Add('// Notes: C1 (36) through C2 (43)')
$kitLines.Add('')
$kitLines.Add('<control>')
$kitLines.Add('default_path=samples/')
$kitLines.Add('hint_ram_based=1')
$kitLines.Add('set_cc20=64')
$kitLines.Add('set_cc74=127')
$kitLines.Add('')
$kitLines.Add('<global>')
$kitLines.Add('ampeg_attack=0.001')
$kitLines.Add('ampeg_release=0.800')
$kitLines.Add('volume=0')
$kitLines.Add('transpose=-12')
$kitLines.Add('pitch_oncc20=2381')
$kitLines.Add('fil_type=lpf_2p')
$kitLines.Add('cutoff=400')
$kitLines.Add('cutoff_oncc74=17600')

foreach ($pad in @($manifest.pads)) {
    $attackStr = ([double]$pad.ampeg_attack).ToString('0.000', $invCulture)
    $releaseStr = ([double]$pad.ampeg_release).ToString('0.000', $invCulture)

    $kitLines.Add('')
    $kitLines.Add(('// Pad {0}: {1} ({2}) - {3}' -f $pad.index, $pad.note_name, $pad.midi_note, $pad.label))
    $kitLines.Add('<group>')
    $kitLines.Add(('lokey={0}' -f $pad.midi_note))
    $kitLines.Add(('hikey={0}' -f $pad.midi_note))
    $kitLines.Add(('pitch_keycenter={0}' -f $pad.midi_note))
    $kitLines.Add(('ampeg_attack={0}' -f $attackStr))
    $kitLines.Add(('ampeg_release={0}' -f $releaseStr))

    foreach ($reg in @($pad.regions)) {
        $kitLines.Add('')
        $kitLines.Add('<region>')
        $kitLines.Add(('sample={0}' -f $reg.sample))
        if ([int]$reg.offset -gt 0) {
            $kitLines.Add(('offset={0}' -f $reg.offset))
        }
        $kitLines.Add(('lovel={0}' -f $reg.lovel))
        $kitLines.Add(('hivel={0}' -f $reg.hivel))
        $kitLines.Add(('seq_length={0}' -f $reg.seq_length))
        $kitLines.Add(('seq_position={0}' -f $reg.seq_position))
    }
}

Write-Utf8Lf -Path $kitSfzPath -Content (($kitLines -join "`n") + "`n")

# 2. Generar SFZ por pad en pads/
foreach ($pad in @($manifest.pads)) {
    $attackStr = ([double]$pad.ampeg_attack).ToString('0.000', $invCulture)
    $releaseStr = ([double]$pad.ampeg_release).ToString('0.000', $invCulture)

    $padLines = [System.Collections.Generic.List[string]]::new()
    $padLines.Add(('// Klyntone Percussion Pad {0}: {1} ({2}) - {3}' -f $pad.index, $pad.note_name, $pad.midi_note, $pad.label))
    $padLines.Add(('// Pack: {0} v{1} ({2})' -f $manifest.name, $manifest.version, $manifest.license))
    $padLines.Add('')
    $padLines.Add('<control>')
    $padLines.Add('default_path=../samples/')
    $padLines.Add('hint_ram_based=1')
    $padLines.Add('set_cc20=64')
    $padLines.Add('set_cc74=127')
    $padLines.Add('')
    $padLines.Add('<global>')
    $padLines.Add('transpose=-12')
    $padLines.Add('pitch_oncc20=2381')
    $padLines.Add('fil_type=lpf_2p')
    $padLines.Add('cutoff=400')
    $padLines.Add('cutoff_oncc74=17600')
    $padLines.Add('')
    $padLines.Add('<group>')
    $padLines.Add(('lokey={0}' -f $pad.midi_note))
    $padLines.Add(('hikey={0}' -f $pad.midi_note))
    $padLines.Add(('pitch_keycenter={0}' -f $pad.midi_note))
    $padLines.Add(('ampeg_attack={0}' -f $attackStr))
    $padLines.Add(('ampeg_release={0}' -f $releaseStr))

    foreach ($reg in @($pad.regions)) {
        $padLines.Add('')
        $padLines.Add('<region>')
        $padLines.Add(('sample={0}' -f $reg.sample))
        if ([int]$reg.offset -gt 0) {
            $padLines.Add(('offset={0}' -f $reg.offset))
        }
        $padLines.Add(('lovel={0}' -f $reg.lovel))
        $padLines.Add(('hivel={0}' -f $reg.hivel))
        $padLines.Add(('seq_length={0}' -f $reg.seq_length))
        $padLines.Add(('seq_position={0}' -f $reg.seq_position))
    }

    $padSfzPath = Join-Path $outPadsDir ('{0}.sfz' -f $pad.id)
    Write-Utf8Lf -Path $padSfzPath -Content (($padLines -join "`n") + "`n")
}

# 3. Generar SAMPLES_LICENSES.md
$licLines = [System.Collections.Generic.List[string]]::new()
$licLines.Add('# Klyntone Percussion — Sample Pack Licenses & Provenance (CC0 1.0)')
$licLines.Add('')
$licLines.Add(('Pack: `{0}` v`{1}`  ' -f $manifest.name, $manifest.version))
$licLines.Add(('License: **{0}** (Creative Commons Zero v1.0 Universal — Public Domain Dedication)  ' -f $manifest.license))
$licLines.Add(('Files: {0} | Total bytes: {1}' -f $manifest.total_files, $manifest.total_bytes))
$licLines.Add('')
$licLines.Add('All audio samples in this bundle are dedicated to the public domain under CC0 1.0')
$licLines.Add('by their respective authors and redistributed with Klyntone Percussion without')
$licLines.Add('additional restrictions.')
$licLines.Add('')
$licLines.Add('## Upstream Sources (Pinned Commits)')
$licLines.Add('')

foreach ($prop in $manifest.sources.PSObject.Properties) {
    $sid = $prop.Name
    $src = $prop.Value
    $licLines.Add(('### {0} (`{1}`)' -f $src.name, $sid))
    $licLines.Add(('- Repository: <{0}>' -f $src.repository))
    $licLines.Add(('- Pinned Commit: `{0}`' -f $src.commit))
    $licLines.Add(('- License: `{0}` (<{1}>)' -f $src.license, $src.license_url))
    $licLines.Add(('- Credits: {0}' -f $src.authors))
    $licLines.Add('')
}

$licLines.Add('## File Inventory')
$licLines.Add('')
$licLines.Add('| Pad | MIDI | Sample Path | Source | Upstream Path | SHA256 |')
$licLines.Add('| --- | --- | --- | --- | --- | --- |')

foreach ($pad in @($manifest.pads)) {
    foreach ($reg in @($pad.regions)) {
        $licLines.Add(('| {0} ({1}) | {2} | `samples/{3}` | `{4}` | `{5}` | `{6}` |' -f $pad.label, $pad.note_name, $pad.midi_note, $reg.sample, $reg.source, $reg.source_path, $reg.sha256))
    }
}

Write-Utf8Lf -Path $licensesPath -Content (($licLines -join "`n") + "`n")

# 4. Escribir VERSION y MANIFEST_SHA256 al final
Write-Utf8Lf -Path $versionPath -Content ([string]$manifest.version)
Write-Utf8Lf -Path $manifestMarkerPath -Content $manifestSha256

Write-Host ("OK    klyntone-percussion samples ({0}): downloaded={1} cached={2} -> {3}" -f $manifest.version, $downloadedCount, $cachedCount, $OutDir)
