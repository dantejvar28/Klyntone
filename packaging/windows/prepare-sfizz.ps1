#!/usr/bin/env pwsh
#Requires -Version 5.1
<#
.SYNOPSIS
    Descarga y verifica el release oficial de libsfizz 1.2.3 para Windows x64.

.DESCRIPTION
    Prepara un prefijo SFIZZ_PREFIX con el build compartido oficial de
    sfztools/sfizz (MSVC x64, autocontenido contra KERNEL32.dll):

        <Prefix>/
          bin/sfizz.dll    runtime DLL (copiada a Contents/x86_64-win/)
          lib/sfizz.lib    import library para sfizz-sys
          VERSION          versión instalada (ej. 1.2.3)

    Si <Prefix>/bin/sfizz.dll, <Prefix>/lib/sfizz.lib y <Prefix>/VERSION ya
    existen con la versión esperada y sfizz.dll pasa validación PE x86_64,
    omite la descarga y extracción (fast-path).

.PARAMETER CacheDir
    Carpeta de cache para el ZIP. Default: packaging/windows/.cache/sfizz.

.PARAMETER Prefix
    Prefijo de salida para SFIZZ_PREFIX. Default: packaging/windows/.cache/sfizz/prefix.

.PARAMETER Version
    Versión fijada de sfizz. Default: 1.2.3.

.EXAMPLE
    pwsh -NoProfile -File packaging/windows/prepare-sfizz.ps1
#>
[CmdletBinding()]
param(
    [string]$CacheDir,
    [string]$Prefix,
    [string]$Version = '1.2.3'
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$PinnedReleases = @{
    '1.2.3' = @{
        Url    = 'https://github.com/sfztools/sfizz/releases/download/1.2.3/sfizz-1.2.3-win64.zip'
        Sha256 = '7431cbe9b7f2e71a9ff4b12fbbe82c766dbf75b1eedecca627e7506cb06a9fcc'
    }
}

if (-not $PinnedReleases.ContainsKey($Version)) {
    throw "Versión de sfizz no soportada '$Version'. Versiones fijadas: $($PinnedReleases.Keys -join ', ')."
}

$release = $PinnedReleases[$Version]
$RepoRoot = (Resolve-Path (Join-Path (Join-Path $PSScriptRoot '..') '..')).Path

function Resolve-RepoPath {
    param([string]$Path)
    if ([IO.Path]::IsPathRooted($Path)) { return $Path }
    return (Join-Path $RepoRoot $Path)
}

if (-not $CacheDir) {
    $CacheDir = Join-Path $PSScriptRoot '.cache/sfizz'
}
else {
    $CacheDir = Resolve-RepoPath $CacheDir
}

if (-not $Prefix) {
    $Prefix = Join-Path $PSScriptRoot '.cache/sfizz/prefix'
}
else {
    $Prefix = Resolve-RepoPath $Prefix
}

function Test-PeX64 {
    param([string]$Path)

    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
    $bytes = [IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 0x40 -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) { return $false }

    $peOffset = [BitConverter]::ToInt32($bytes, 0x3C)
    if ($peOffset -lt 0 -or ($peOffset + 6) -ge $bytes.Length) { return $false }
    if ($bytes[$peOffset] -ne 0x50 -or $bytes[$peOffset + 1] -ne 0x45) { return $false }

    $machine = [BitConverter]::ToUInt16($bytes, $peOffset + 4)
    return ($machine -eq 0x8664)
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

function Get-Sha256 {
    param([string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Find-ExtractedFile {
    param(
        [string]$Root,
        [string]$RelativeSuffix
    )

    $direct = Join-Path $Root $RelativeSuffix
    if (Test-Path -LiteralPath $direct -PathType Leaf) {
        return $direct
    }

    $normalizedSuffix = '/' + ($RelativeSuffix -replace '\\', '/')
    $matched = @(Get-ChildItem -LiteralPath $Root -Recurse -File | Where-Object {
        ($_.FullName -replace '\\', '/').EndsWith($normalizedSuffix, [System.StringComparison]::OrdinalIgnoreCase)
    })

    if ($matched.Count -eq 1) {
        return $matched[0].FullName
    }
    if ($matched.Count -gt 1) {
        throw "El archivo comprimido de sfizz contiene múltiples coincidencias para '$RelativeSuffix' en $Root."
    }
    throw "El archivo comprimido de sfizz no contiene '$RelativeSuffix'."
}

$prefixBinDir = Join-Path $Prefix 'bin'
$prefixLibDir = Join-Path $Prefix 'lib'
$prefixDll = Join-Path $prefixBinDir 'sfizz.dll'
$prefixLib = Join-Path $prefixLibDir 'sfizz.lib'
$versionFile = Join-Path $Prefix 'VERSION'

if ((Test-Path -LiteralPath $prefixDll -PathType Leaf) -and
    (Test-Path -LiteralPath $prefixLib -PathType Leaf) -and
    (Test-Path -LiteralPath $versionFile -PathType Leaf)) {
    $cachedVersion = (Get-Content -LiteralPath $versionFile -Raw -Encoding UTF8).Trim()
    if ($cachedVersion -eq $Version -and (Test-PeX64 -Path $prefixDll)) {
        Write-Host "CACHE sfizz $Version listo en $Prefix (bin/sfizz.dll + lib/sfizz.lib)"
        return
    }
}

New-Item -ItemType Directory -Force -Path $CacheDir | Out-Null
$archive = Join-Path $CacheDir ("sfizz-{0}-win64.zip" -f $Version)

if (Test-Path -LiteralPath $archive -PathType Leaf) {
    $cachedHash = Get-Sha256 -Path $archive
    if ($cachedHash -eq $release.Sha256) {
        Write-Host "CACHE sfizz-$Version-win64.zip ($cachedHash)"
    }
    else {
        Write-Warning "SHA256 distinto en cache para sfizz-$Version-win64.zip; se vuelve a descargar."
        Remove-Item -LiteralPath $archive -Force
    }
}

if (-not (Test-Path -LiteralPath $archive -PathType Leaf)) {
    Write-Host "DESCARGA $($release.Url)"
    try {
        $tls12 = [System.Enum]::Parse([System.Net.SecurityProtocolType], 'Tls12')
        [System.Net.ServicePointManager]::SecurityProtocol = [System.Net.ServicePointManager]::SecurityProtocol -bor $tls12
    }
    catch {
        # Ignorar si la plataforma no expone Tls12 en SecurityProtocolType.
    }

    try {
        Invoke-WebRequest -Uri $release.Url -OutFile $archive -UseBasicParsing
    }
    catch {
        if (Test-Path -LiteralPath $archive) { Remove-Item -LiteralPath $archive -Force }
        throw "No se pudo descargar sfizz $Version desde $($release.Url): $($_.Exception.Message)"
    }
}

$actualHash = Get-Sha256 -Path $archive
if ($actualHash -ne $release.Sha256) {
    Remove-Item -LiteralPath $archive -Force
    throw "SHA256 no coincide para sfizz-$Version-win64.zip. Esperado: $($release.Sha256); obtenido: $actualHash. El archivo fue descartado."
}
Write-Host "OK    SHA256 sfizz-$Version-win64.zip = $actualHash"

$extractDir = Join-Path $CacheDir 'extracted'
if (Test-Path -LiteralPath $extractDir) {
    Remove-Item -LiteralPath $extractDir -Recurse -Force
}

try {
    Expand-Archive -LiteralPath $archive -DestinationPath $extractDir -Force

    $extractedDll = Find-ExtractedFile -Root $extractDir -RelativeSuffix 'bin/Release/sfizz.dll'
    $extractedLib = Find-ExtractedFile -Root $extractDir -RelativeSuffix 'lib/Release/sfizz.lib'

    New-Item -ItemType Directory -Force -Path $prefixBinDir, $prefixLibDir | Out-Null
    Copy-Item -LiteralPath $extractedDll -Destination $prefixDll -Force
    Copy-Item -LiteralPath $extractedLib -Destination $prefixLib -Force

    Assert-PeX64 -Path $prefixDll
    Set-Content -LiteralPath $versionFile -Value $Version -Encoding UTF8 -NoNewline
}
finally {
    if (Test-Path -LiteralPath $extractDir) {
        Remove-Item -LiteralPath $extractDir -Recurse -Force
    }
}

$dllBytes = (Get-Item -LiteralPath $prefixDll).Length
Write-Host "OK    sfizz ${Version}: bin/sfizz.dll ($dllBytes bytes) + lib/sfizz.lib en $Prefix"
