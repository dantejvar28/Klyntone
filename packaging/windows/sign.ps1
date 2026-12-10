#!/usr/bin/env pwsh
#Requires -Version 5.1
<#
.SYNOPSIS
    Hook de firma Authenticode para P7 (diferida, docs/platform-targets.md §9.1).

.DESCRIPTION
    Firma con `signtool` un archivo (klyntone.exe o el MSI). No hay secretos ni
    certificado en el repo: cuando la firma se active, CI debe exponer el
    certificado y su password como secretos y llamar a este script con -Sign
    desde build-installer.ps1.

    Variables de entorno:
      KLYNTONE_SIGN_CERT        thumbprint del certificado en el store, o ruta a .pfx
      KLYNTONE_SIGN_PASSWORD    password del .pfx (solo si es .pfx)
      KLYNTONE_TIMESTAMP_URL    default http://timestamp.digicert.com

    Sin KLYNTONE_SIGN_CERT el script falla con un mensaje explícito: el paquete
    se publica sin firmar mientras la firma siga diferida.

.PARAMETER File
    Archivo a firmar (.exe o .msi).

.EXAMPLE
    pwsh -NoProfile -File packaging/windows/sign.ps1 -File packaging/windows/out/klyntone-0.1.0-win64.msi
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$File
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $File -PathType Leaf)) {
    throw "No existe el archivo a firmar: $File"
}

$signtool = Get-Command signtool -ErrorAction SilentlyContinue
if (-not $signtool) {
    $kits = @(
        'C:\Program Files (x86)\Windows Kits\10\bin',
        'C:\Program Files\Windows Kits\10\bin'
    )
    foreach ($kit in $kits) {
        if (-not (Test-Path -LiteralPath $kit -PathType Container)) { continue }
        $candidate = Get-ChildItem -LiteralPath $kit -Recurse -Filter 'signtool.exe' -File -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\' } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($candidate) { $signtool = $candidate; break }
    }
}
if (-not $signtool) {
    throw 'No se encontró signtool.exe. Instalá los Windows SDK Signing Tools antes de firmar (§9.1).'
}

$certificate = $env:KLYNTONE_SIGN_CERT
if (-not $certificate) {
    throw 'Firma no configurada: definí KLYNTONE_SIGN_CERT (thumbprint o .pfx) y KLYNTONE_SIGN_PASSWORD. La firma está diferida a pre-release (§9.1); el MSI se publica sin firmar.'
}

$timestamp = $env:KLYNTONE_TIMESTAMP_URL
if (-not $timestamp) { $timestamp = 'http://timestamp.digicert.com' }

$arguments = @('sign', '/fd', 'SHA256', '/tr', $timestamp, '/td', 'SHA256')
if ($certificate -match '\.pfx$') {
    if (-not (Test-Path -LiteralPath $certificate -PathType Leaf)) {
        throw "No existe el .pfx indicado en KLYNTONE_SIGN_CERT: $certificate"
    }
    $arguments += @('/f', $certificate)
    if ($env:KLYNTONE_SIGN_PASSWORD) { $arguments += @('/p', $env:KLYNTONE_SIGN_PASSWORD) }
}
else {
    $arguments += @('/sha1', $certificate)
}
$arguments += @($File)

$signtoolPath = if ($signtool -is [System.Management.Automation.ApplicationInfo]) { $signtool.Source } else { $signtool.FullName }
Write-Host "SIGN  $File"
& $signtoolPath @arguments
if ($LASTEXITCODE -ne 0) {
    throw "signtool falló (exit $LASTEXITCODE) al firmar $File."
}

Write-Host "OK    firmado: $File"
