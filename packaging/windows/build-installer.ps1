#!/usr/bin/env pwsh
#Requires -Version 5.1
<#
.SYNOPSIS
    Construye el MSI (WiX v4) y el zip portable de Klyntone para Windows x64.

.DESCRIPTION
    Orquesta el empaquetado de P7 (docs/platform-targets.md §4):

      1. compila klyntone.exe en release para x86_64-pc-windows-msvc;
      2. copia las DLLs de FFmpeg que produce vcpkg (installed\<triplet>\bin);
      3. descarga ffmpeg.exe y rubberband.exe de URLs fijas y verifica SHA256;
      4. arma los bundles VST3 invocando build-plugins.ps1 (manifiesto único);
      5. genera installer\generated\payload.wxs (DLLs + bundles) y llama a
         `wix build` con installer\klyntone.wxs;
      6. comprime la misma carpeta de staging en un zip portable.

    Destino del MSI (perMachine):
      <ProgramFiles>\Klyntone\klyntone.exe, *.dll, klyntone.ico, tools\*
      <CommonFiles>\VST3\<plugin>.vst3\Contents\x86_64-win\<plugin>.vst3
      Menú Inicio > Klyntone

    La firma Authenticode está diferida (§9.1). `-Sign` invoca sign.ps1 si el
    hook ya está configurado; sin certificado no se firma y el MSI se publica
    sin firmar.

.PARAMETER Target
    Target de Rust. Default x86_64-pc-windows-msvc.

.PARAMETER VcpkgRoot
    Raíz de vcpkg. Default: $env:VCPKG_INSTALLATION_ROOT, $env:VCPKG_ROOT o C:\vcpkg.

.PARAMETER Triplet
    Triplet de vcpkg. Default x64-windows.

.PARAMETER StageDir
    Carpeta de staging. Default packaging/windows/stage.

.PARAMETER OutDir
    Carpeta de salida (MSI + zip). Default packaging/windows/out.

.PARAMETER ToolCache
    Cache de descargas. Default packaging/windows/.cache/tools.

.PARAMETER SkipApp
    No compila la app; exige klyntone.exe ya presente en el staging.

.PARAMETER SkipPlugins
    No invoca build-plugins.ps1. Solo para desarrollo local: viola §10.3.

.PARAMETER NoZip
    Genera solo el MSI.

.PARAMETER Sign
    Firma klyntone.exe y el MSI con sign.ps1 (requiere certificado y signtool).

.EXAMPLE
    pwsh -NoProfile -File packaging/windows/build-installer.ps1

.EXAMPLE
    pwsh -NoProfile -File packaging/windows/build-installer.ps1 -SkipPlugins -NoZip
#>
[CmdletBinding()]
param(
    [string]$Target = 'x86_64-pc-windows-msvc',
    [string]$VcpkgRoot,
    [string]$Triplet = 'x64-windows',
    [string]$StageDir,
    [string]$OutDir,
    [string]$ToolCache,
    [switch]$SkipApp,
    [switch]$SkipPlugins,
    [switch]$NoZip,
    [switch]$Sign
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot = (Resolve-Path (Join-Path (Join-Path $PSScriptRoot '..') '..')).Path
if (-not $StageDir) { $StageDir = Join-Path $PSScriptRoot 'stage' }
if (-not $OutDir) { $OutDir = Join-Path $PSScriptRoot 'out' }
if (-not $ToolCache) { $ToolCache = Join-Path $PSScriptRoot '.cache/tools' }

# ---------------------------------------------------------------------------
# Descargas fijadas. Cada entrada es un ZIP inmutable con SHA256 publicado.
# La URL y el hash se verifican antes de copiar nada al staging; si la descarga
# no está disponible, el script falla sin generar un instalador incompleto.
# Documentación: packaging/windows/README.md > Instalador MSI.
# ---------------------------------------------------------------------------
$ToolDownloads = @(
    [pscustomobject]@{
        Name        = 'ffmpeg'
        DisplayName = 'FFmpeg 9.0.2 (essentials build, gyan.dev)'
        Url         = 'https://www.gyan.dev/ffmpeg/builds/packages/ffmpeg-9.0.2-essentials_build.zip'
        Sha256      = '60f467265b1e312373dbcd92200c2618a74850f98d3d078e94296bb3fa2047ba'
        Binaries    = @(
            @{ Leaf = 'ffmpeg.exe'; Destination = 'ffmpeg.exe' }
        )
        LicenseLeaf = 'LICENSE'
        LicenseName = 'ffmpeg-LICENSE.txt'
    },
    [pscustomobject]@{
        Name        = 'rubberband'
        DisplayName = 'Rubber Band Library 4.0.0 (CLI GPL para Windows)'
        Url         = 'https://breakfastquay.com/files/releases/rubberband-4.0.0-gpl-executable-windows.zip'
        Sha256      = 'f2d47fc64dbb42f6cc62edf7933ac4fa89d8f0ef8b9cf97b6afc263a7fe05644'
        Binaries    = @(
            @{ Leaf = 'rubberband.exe'; Destination = 'rubberband.exe' }
            # rubberband.exe del build oficial enlaza dinámicamente sndfile.
            @{ Leaf = 'sndfile.dll'; Destination = 'sndfile.dll' }
        )
        LicenseLeaf = 'COPYING.txt'
        LicenseName = 'rubberband-COPYING.txt'
    }
)

$RequiredDllPatterns = @(
    'avcodec-*', 'avdevice-*', 'avfilter-*', 'avformat-*',
    'avutil-*', 'swresample-*', 'swscale-*'
)

function Assert-WindowsHost {
    if ([System.Environment]::OSVersion.Platform -ne [System.PlatformID]::Win32NT) {
        throw 'build-installer.ps1 debe ejecutarse en Windows: WiX, vcpkg y el target MSVC no se pueden empaquetar desde Linux. La validación real corre en .github/workflows/windows-installer.yml.'
    }
}

function Get-ProductVersion {
    param([string]$ManifestPath)

    $inWorkspacePackage = $false
    foreach ($raw in (Get-Content -LiteralPath $ManifestPath -Encoding UTF8)) {
        $line = $raw.Trim()
        if ($line -eq '[workspace.package]') { $inWorkspacePackage = $true; continue }
        if ($line.StartsWith('[')) { $inWorkspacePackage = $false; continue }
        if ($inWorkspacePackage -and $line -match '^version\s*=\s*"([^"]+)"') {
            return $Matches[1]
        }
    }

    throw "No se pudo leer [workspace.package] version de $ManifestPath."
}

function Resolve-VcpkgRoot {
    param([string]$ExplicitRoot)

    $candidates = New-Object System.Collections.Generic.List[string]
    if ($ExplicitRoot) { $candidates.Add($ExplicitRoot) }
    if ($env:VCPKG_INSTALLATION_ROOT) { $candidates.Add($env:VCPKG_INSTALLATION_ROOT) }
    if ($env:VCPKG_ROOT) { $candidates.Add($env:VCPKG_ROOT) }
    $candidates.Add('C:\vcpkg')

    $vcpkgCommand = Get-Command vcpkg -ErrorAction SilentlyContinue
    if ($vcpkgCommand) { $candidates.Add((Split-Path -Parent $vcpkgCommand.Source)) }

    foreach ($candidate in $candidates) {
        if (-not $candidate) { continue }
        if (Test-Path -LiteralPath (Join-Path $candidate 'installed') -PathType Container) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }

    throw 'No se encontró vcpkg. Definí VCPKG_INSTALLATION_ROOT (CI) o pasá -VcpkgRoot. Instalación: https://github.com/microsoft/vcpkg'
}

function Initialize-VcpkgEnvironment {
    param(
        [string]$Root,
        [string]$VcpkgTriplet
    )

    $prefix = Join-Path (Join-Path $Root 'installed') $VcpkgTriplet
    if (-not (Test-Path -LiteralPath $prefix -PathType Container)) {
        throw "vcpkg no tiene instalado el triplet '$VcpkgTriplet' ($prefix). Ejecutá: vcpkg install ffmpeg:${VcpkgTriplet}"
    }

    if (-not $env:FFMPEG_DIR) { $env:FFMPEG_DIR = $prefix }
    $pkgConfigDir = Join-Path $prefix 'lib/pkgconfig'
    if (Test-Path -LiteralPath $pkgConfigDir -PathType Container) {
        if ($env:PKG_CONFIG_PATH) { $env:PKG_CONFIG_PATH = "$pkgConfigDir;$env:PKG_CONFIG_PATH" }
        else { $env:PKG_CONFIG_PATH = $pkgConfigDir }
    }
    $pkgconfDir = Join-Path $prefix 'tools/pkgconf'
    if ((Test-Path -LiteralPath $pkgconfDir -PathType Container) -and ($env:PATH -notlike "*$pkgconfDir*")) {
        $env:PATH = "$pkgconfDir;$env:PATH"
    }

    return $prefix
}

function Get-Sha256 {
    param([string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-VerifiedArchive {
    param(
        [pscustomobject]$Tool,
        [string]$CacheDir
    )

    New-Item -ItemType Directory -Force -Path $CacheDir | Out-Null
    $archive = Join-Path $CacheDir ($Tool.Name + '.zip')

    if (Test-Path -LiteralPath $archive -PathType Leaf) {
        $cachedHash = Get-Sha256 -Path $archive
        if ($cachedHash -eq $Tool.Sha256) {
            Write-Host "CACHE $($Tool.DisplayName) ($cachedHash)"
        }
        else {
            Write-Warning "Hash distinto en la cache para $($Tool.Name); se vuelve a descargar."
            Remove-Item -LiteralPath $archive -Force
        }
    }

    if (-not (Test-Path -LiteralPath $archive -PathType Leaf)) {
        Write-Host "DESCARGA $($Tool.Url)"
        try {
            Invoke-WebRequest -Uri $Tool.Url -OutFile $archive -UseBasicParsing
        }
        catch {
            throw "No se pudo descargar $($Tool.DisplayName) desde $($Tool.Url): $($_.Exception.Message). Sin este binario el instalador queda incompleto; ver packaging/windows/README.md > Instalador MSI > Bloqueos."
        }
    }

    $actualHash = Get-Sha256 -Path $archive
    if ($actualHash -ne $Tool.Sha256) {
        Remove-Item -LiteralPath $archive -Force
        throw "SHA256 no coincide para $($Tool.DisplayName). Esperado: $($Tool.Sha256); obtenido: $actualHash. El archivo se descartó y no se empaquetó nada. Si el upstream republicó el ZIP, actualizá URL y hash en build-installer.ps1 y en el README (decisión §9)."
    }
    Write-Host "OK    SHA256 $($Tool.Name) = $actualHash"

    $extractDir = Join-Path $CacheDir ($Tool.Name + '-extracted')
    if (Test-Path -LiteralPath $extractDir) { Remove-Item -LiteralPath $extractDir -Recurse -Force }
    Expand-Archive -LiteralPath $archive -DestinationPath $extractDir
    return $extractDir
}

function Find-ArchiveLeaf {
    param(
        [string]$Root,
        [string]$Leaf,
        [string]$ToolName
    )

    $foundFiles = @(Get-ChildItem -LiteralPath $Root -Recurse -File -Filter $Leaf)
    if ($foundFiles.Count -eq 0) {
        throw "El ZIP de $ToolName no contiene '$Leaf'; no se puede armar tools\."
    }
    if ($foundFiles.Count -gt 1) {
        throw "El ZIP de $ToolName contiene más de un '$Leaf'; revisá la descarga antes de empaquetar."
    }
    return $foundFiles[0].FullName
}

function Install-ToolPayload {
    param(
        [string]$ToolsDir,
        [string]$CacheDir
    )

    foreach ($tool in $ToolDownloads) {
        $extractDir = Get-VerifiedArchive -Tool $tool -CacheDir $CacheDir
        foreach ($binary in $tool.Binaries) {
            $source = Find-ArchiveLeaf -Root $extractDir -Leaf $binary.Leaf -ToolName $tool.Name
            Copy-Item -LiteralPath $source -Destination (Join-Path $ToolsDir $binary.Destination) -Force
            Write-Host "  $($tool.Name): $($binary.Leaf) -> tools\$($binary.Destination)"
        }

        $licenseSource = Find-ArchiveLeaf -Root $extractDir -Leaf $tool.LicenseLeaf -ToolName $tool.Name
        Copy-Item -LiteralPath $licenseSource -Destination (Join-Path $ToolsDir $tool.LicenseName) -Force
    }
}

function Build-KlyntoneApp {
    param(
        [string]$RustTarget,
        [string]$Destination
    )

    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'No se encontró `cargo`. Instalá Rust con rustup (https://rustup.rs).'
    }

    Write-Host "BUILD klyntone.exe ($RustTarget)"
    Push-Location $RepoRoot
    try {
        & cargo build --release --locked --target $RustTarget --bin klyntone
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build falló (exit $LASTEXITCODE). Revisá la salida anterior."
        }
    }
    finally {
        Pop-Location
    }

    $exe = Join-Path (Join-Path (Join-Path $RepoRoot 'target') $RustTarget) 'release/klyntone.exe'
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
        throw "cargo no generó klyntone.exe en $exe."
    }
    Copy-Item -LiteralPath $exe -Destination $Destination -Force
}

function Copy-FfmpegDlls {
    param(
        [string]$Prefix,
        [string]$Destination
    )

    $binDir = Join-Path $Prefix 'bin'
    if (-not (Test-Path -LiteralPath $binDir -PathType Container)) {
        throw "No existe $binDir. Ejecutá: vcpkg install ffmpeg:x64-windows"
    }

    $dlls = @(Get-ChildItem -LiteralPath $binDir -Filter '*.dll' -File)
    if ($dlls.Count -eq 0) {
        throw "vcpkg no produjo DLLs de FFmpeg en $binDir; el MSI no puede quedar sin runtime."
    }
    foreach ($pattern in $RequiredDllPatterns) {
        $found = @($dlls | Where-Object { $_.Name -like $pattern })
        if ($found.Count -eq 0) {
            throw "Falta la DLL '$pattern' en $binDir. Revisá la instalación de vcpkg ffmpeg:x64-windows antes de empaquetar."
        }
    }

    $dlls | Copy-Item -Destination $Destination -Force
    Write-Host "OK    $($dlls.Count) DLL(s) de FFmpeg copiadas desde $binDir"
}

function Read-PluginsManifest {
    param([string]$ManifestPath)

    if (-not (Test-Path -LiteralPath $ManifestPath -PathType Leaf)) {
        throw "No existe el manifiesto de plugins: $ManifestPath"
    }

    $meta = @{}
    $plugins = New-Object System.Collections.Generic.List[object]
    $current = $null

    foreach ($raw in (Get-Content -LiteralPath $ManifestPath -Encoding UTF8)) {
        $line = $raw.Trim()
        if ($line -eq '' -or $line.StartsWith('#')) { continue }

        if ($line -eq '[[plugin]]') {
            if ($null -ne $current) { $plugins.Add([pscustomobject]$current) }
            $current = @{}
            continue
        }
        if ($line.StartsWith('[')) {
            throw "Manifiesto ${ManifestPath}: sección no soportada '$line'. Solo [[plugin]]."
        }

        $match = [regex]::Match($line, '^(?<key>[A-Za-z_][A-Za-z0-9_]*)\s*=\s*(?<value>.+)$')
        if (-not $match.Success) {
            throw "Manifiesto ${ManifestPath}: se esperaba 'clave = valor', se leyó '$line'."
        }

        $valueText = $match.Groups['value'].Value.Trim()
        if ($valueText -eq 'true') { $value = $true }
        elseif ($valueText -eq 'false') { $value = $false }
        elseif ($valueText -match '^-?[0-9]+$') { $value = [int]$valueText }
        elseif ($valueText -match '^"(?:[^"\\]|\\.)*"$') { $value = $valueText.Substring(1, $valueText.Length - 2) }
        else {
            throw "Manifiesto ${ManifestPath}: valor no soportado '$valueText'."
        }

        if ($null -ne $current) { $current[$match.Groups['key'].Value] = $value }
        else { $meta[$match.Groups['key'].Value] = $value }
    }

    if ($null -ne $current) { $plugins.Add([pscustomobject]$current) }
    return [pscustomobject]@{ Meta = [pscustomobject]$meta; Plugins = $plugins.ToArray() }
}

function Invoke-PluginBuild {
    param(
        [string]$ManifestPath,
        [string]$RustTarget
    )

    $buildScript = Join-Path $PSScriptRoot 'build-plugins.ps1'
    Write-Host 'BUILD bundles VST3 (build-plugins.ps1)'
    & $buildScript -Manifest $ManifestPath -Target $RustTarget
    & $buildScript -Manifest $ManifestPath -Target $RustTarget -VerifyOnly
}

function Get-Vst3Bundles {
    param(
        [string]$ManifestPath,
        [string]$ArchDir
    )

    $data = Read-PluginsManifest -ManifestPath $ManifestPath
    $bundles = New-Object System.Collections.Generic.List[object]
    $skipped = New-Object System.Collections.Generic.List[string]

    foreach ($plugin in $data.Plugins) {
        if ($plugin.PSObject.Properties['name'] -eq $null -or $plugin.PSObject.Properties['bundle'] -eq $null -or $plugin.PSObject.Properties['windows'] -eq $null) {
            throw "Manifiesto ${ManifestPath}: cada [[plugin]] necesita name, bundle y windows."
        }

        $bundlePath = Join-Path $RepoRoot $plugin.bundle
        if (-not $plugin.windows) {
            $reason = 'sin motivo declarado'
            if ($plugin.PSObject.Properties['reason'] -and $plugin.reason) { $reason = $plugin.reason }
            $skipped.Add("$($plugin.name): $reason")
            continue
        }
        if (-not (Test-Path -LiteralPath $bundlePath -PathType Container)) {
            throw "Falta el bundle de '$($plugin.name)': $bundlePath. Ejecutá build-plugins.ps1 antes de empaquetar."
        }

        $expected = Join-Path (Join-Path (Join-Path $bundlePath 'Contents') $ArchDir) ($plugin.name + '.vst3')
        if (-not (Test-Path -LiteralPath $expected -PathType Leaf)) {
            throw "El bundle de '$($plugin.name)' no contiene Contents/$ArchDir/$($plugin.name).vst3."
        }

        $bundles.Add([pscustomobject]@{
            Name = $plugin.name
            Path = (Resolve-Path -LiteralPath $bundlePath).Path
        })
    }

    if ($bundles.Count -eq 0) {
        throw 'Ningún plugin tiene windows = true. El MSI no puede publicarse sin los plugins propios (docs/platform-targets.md §10.3).'
    }

    return [pscustomobject]@{ Bundles = $bundles.ToArray(); Skipped = $skipped.ToArray() }
}

function Get-Md5Hex {
    param([string]$Text)
    $md5 = [System.Security.Cryptography.MD5]::Create()
    try {
        $bytes = $md5.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($Text.ToLowerInvariant()))
        return ([System.BitConverter]::ToString($bytes) -replace '-', '').ToLowerInvariant()
    }
    finally {
        $md5.Dispose()
    }
}

function New-StableGuid {
    param([string]$Seed)

    $md5 = [System.Security.Cryptography.MD5]::Create()
    try {
        $bytes = $md5.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($Seed.ToLowerInvariant()))
        $guid = New-Object System.Guid -ArgumentList (,$bytes)
        return $guid.ToString('B').ToUpperInvariant()
    }
    finally {
        $md5.Dispose()
    }
}

function New-WixId {
    param(
        [string]$Prefix,
        [string]$Text,
        [int]$MaxLength = 48
    )

    $safe = [regex]::Replace($Text.ToLowerInvariant(), '[^a-z0-9]', '_')
    if ($safe.Length -gt $MaxLength) { $safe = $safe.Substring(0, $MaxLength) }
    return ('{0}_{1}_{2}' -f $Prefix, $safe, (Get-Md5Hex -Text $Text).Substring(0, 8))
}

function New-DirectoryNode {
    param(
        [string]$Name,
        [string]$Id,
        [string]$Seed
    )
    return @{
        Name     = $Name
        Id       = $Id
        Seed     = $Seed
        Files    = New-Object System.Collections.Generic.List[object]
        Children = @{}
    }
}

function Add-FileToTree {
    param(
        [hashtable]$RootNode,
        [string]$RelativeDirectory,
        [string]$FilePath,
        [string]$RelativeFilePath
    )

    $node = $RootNode
    if ($RelativeDirectory) {
        foreach ($segment in ($RelativeDirectory -split '[\\/]')) {
            if (-not $segment) { continue }
            if (-not $node.Children.ContainsKey($segment)) {
                $childSeed = "$($node.Seed)/$segment"
                $node.Children[$segment] = New-DirectoryNode -Name $segment -Id (New-WixId -Prefix 'Dir' -Text $childSeed) -Seed $childSeed
            }
            $node = $node.Children[$segment]
        }
    }

    $node.Files.Add([pscustomobject]@{
        Path            = $FilePath
        RelativePath    = $RelativeFilePath
        ComponentId     = New-WixId -Prefix 'Cmp' -Text $RelativeFilePath
        FileId          = New-WixId -Prefix 'Fil' -Text $RelativeFilePath -MaxLength 40
        Guid            = New-StableGuid -Seed $RelativeFilePath
    })
}

function Write-ComponentXml {
    param(
        [pscustomobject]$FileEntry,
        [System.Collections.Generic.List[string]]$Lines,
        [int]$Level
    )

    $pad = '  ' * $Level
    $source = [System.Security.SecurityElement]::Escape($FileEntry.Path)
    $Lines.Add(('{0}<Component Id="{1}" Guid="{2}">' -f $pad, $FileEntry.ComponentId, $FileEntry.Guid))
    $Lines.Add(('{0}  <File Id="{1}" Source="{2}" KeyPath="yes" />' -f $pad, $FileEntry.FileId, $source))
    $Lines.Add(('{0}</Component>' -f $pad))
}

function Write-TreeXml {
    param(
        [hashtable]$Node,
        [System.Collections.Generic.List[string]]$Lines,
        [int]$Level
    )

    $pad = '  ' * $Level
    foreach ($fileEntry in $Node.Files) { Write-ComponentXml -FileEntry $fileEntry -Lines $Lines -Level $Level }

    foreach ($name in ($Node.Children.Keys | Sort-Object)) {
        $child = $Node.Children[$name]
        $escapedName = [System.Security.SecurityElement]::Escape($child.Name)
        $Lines.Add(('{0}<Directory Id="{1}" Name="{2}">' -f $pad, $child.Id, $escapedName))
        Write-TreeXml -Node $child -Lines $Lines -Level ($Level + 1)
        $Lines.Add(('{0}</Directory>' -f $pad))
    }
}

function Get-TreeComponents {
    param([hashtable]$Node)

    $components = New-Object System.Collections.Generic.List[object]
    foreach ($fileEntry in $Node.Files) { $components.Add($fileEntry) }
    foreach ($name in ($Node.Children.Keys | Sort-Object)) {
        foreach ($entry in (Get-TreeComponents -Node $Node.Children[$name])) { $components.Add($entry) }
    }
    return $components
}

function New-PayloadWxs {
    param(
        [string]$StagePath,
        [object[]]$Bundles,
        [string]$OutputPath
    )

    $dllFiles = @(Get-ChildItem -LiteralPath $StagePath -Filter '*.dll' -File | Sort-Object Name)
    if ($dllFiles.Count -eq 0) {
        throw "El staging no contiene DLLs ($StagePath); no se genera un MSI sin runtime de FFmpeg."
    }

    $dllTree = New-DirectoryNode -Name '' -Id 'INSTALLFOLDER' -Seed 'install'
    foreach ($dll in $dllFiles) {
        Add-FileToTree -RootNode $dllTree -RelativeDirectory '' -FilePath $dll.FullName -RelativeFilePath ('install/' + $dll.Name)
    }

    $vst3Tree = New-DirectoryNode -Name '' -Id 'VST3FOLDER' -Seed 'vst3'
    foreach ($bundle in $Bundles) {
        $bundleRoot = Split-Path -Parent $bundle.Path
        $bundleName = Split-Path -Leaf $bundle.Path
        $files = @(Get-ChildItem -LiteralPath $bundle.Path -Recurse -File)
        if ($files.Count -eq 0) {
            throw "El bundle '$bundleName' está vacío."
        }
        foreach ($file in $files) {
            $relative = $file.FullName.Substring($bundleRoot.Length).TrimStart('\', '/')
            $relative = $relative -replace '\\', '/'
            $directory = Split-Path -Parent $relative
            if ($directory -eq '.') { $directory = '' }
            Add-FileToTree -RootNode $vst3Tree -RelativeDirectory $directory -FilePath $file.FullName -RelativeFilePath ('vst3/' + $relative)
        }
    }

    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add('<?xml version="1.0" encoding="utf-8"?>')
    $lines.Add('<!-- GENERADO por packaging/windows/build-installer.ps1. No editar a mano. -->')
    $lines.Add('<Wix xmlns="http://wixtoolset.org/schemas/v4/wxs">')

    $lines.Add('  <Fragment>')
    $lines.Add('    <DirectoryRef Id="INSTALLFOLDER">')
    Write-TreeXml -Node $dllTree -Lines $lines -Level 3
    $lines.Add('    </DirectoryRef>')
    $lines.Add('  </Fragment>')

    $lines.Add('  <Fragment>')
    $lines.Add('    <DirectoryRef Id="VST3FOLDER">')
    Write-TreeXml -Node $vst3Tree -Lines $lines -Level 3
    $lines.Add('    </DirectoryRef>')
    $lines.Add('  </Fragment>')

    $dllComponents = Get-TreeComponents -Node $dllTree
    $lines.Add('  <Fragment>')
    $lines.Add('    <ComponentGroup Id="FfmpegDllComponents">')
    foreach ($entry in $dllComponents) { $lines.Add(('      <ComponentRef Id="{0}" />' -f $entry.ComponentId)) }
    $lines.Add('    </ComponentGroup>')
    $lines.Add('  </Fragment>')

    $vst3Components = Get-TreeComponents -Node $vst3Tree
    $lines.Add('  <Fragment>')
    $lines.Add('    <ComponentGroup Id="Vst3Components">')
    foreach ($entry in $vst3Components) { $lines.Add(('      <ComponentRef Id="{0}" />' -f $entry.ComponentId)) }
    $lines.Add('    </ComponentGroup>')
    $lines.Add('  </Fragment>')

    $lines.Add('</Wix>')

    $parent = Split-Path -Parent $OutputPath
    New-Item -ItemType Directory -Force -Path $parent | Out-Null
    Set-Content -LiteralPath $OutputPath -Value $lines -Encoding UTF8
    Write-Host "OK    payload WiX: $OutputPath ($($dllComponents.Count) DLL(s), $($vst3Components.Count) archivo(s) VST3)"
}

function Assert-Wix {
    $wix = Get-Command wix -ErrorAction SilentlyContinue
    if (-not $wix) {
        throw 'No se encontró `wix` (WiX v4). Instalación: dotnet tool install --global wix --version 4.* (requiere .NET SDK).'
    }

    $rawVersion = (& wix --version) -join ''
    if ($LASTEXITCODE -ne 0) { throw '`wix --version` falló; revisá la instalación de WiX.' }
    $rawVersion = ($rawVersion -split '\+')[0].Trim()
    $major = 0
    if ($rawVersion -match '^(\d+)\.') { $major = [int]$Matches[1] }
    if ($major -lt 4) {
        throw "Se requiere WiX v4 o superior; se encontró '$rawVersion'. Ejecutá: dotnet tool update --global wix --version 4.*"
    }
    Write-Host "OK    WiX $rawVersion"
}

function Invoke-WixBuild {
    param(
        [string]$MainWxs,
        [string]$PayloadWxs,
        [string]$StagePath,
        [string]$IconPath,
        [string]$Version,
        [string]$MsiPath
    )

    $arguments = @(
        'build',
        $MainWxs,
        $PayloadWxs,
        '-arch', 'x64',
        '-d', "ProductVersion=$Version",
        '-d', "StageDir=$StagePath",
        '-d', "IconPath=$IconPath",
        '-o', $MsiPath
    )

    Write-Host "WIX   $MsiPath"
    & wix @arguments
    if ($LASTEXITCODE -ne 0) {
        throw "`wix build` falló (exit $LASTEXITCODE). Revisá installer\klyntone.wxs y el payload generado."
    }
    if (-not (Test-Path -LiteralPath $MsiPath -PathType Leaf)) {
        throw "WiX no generó el MSI esperado: $MsiPath"
    }
}

function Invoke-Signing {
    param(
        [string[]]$Files
    )

    $signScript = Join-Path $PSScriptRoot 'sign.ps1'
    if (-not (Test-Path -LiteralPath $signScript -PathType Leaf)) {
        throw "Se pidió -Sign pero no existe $signScript. La firma está diferida (§9.1)."
    }
    foreach ($file in $Files) {
        & $signScript -File $file
        if ($LASTEXITCODE -ne 0) { throw "La firma de $file falló (exit $LASTEXITCODE)." }
    }
}

# ---------------------------------------------------------------------------
# Ejecución
# ---------------------------------------------------------------------------
Assert-WindowsHost
Assert-Wix

$version = Get-ProductVersion -ManifestPath (Join-Path $RepoRoot 'Cargo.toml')
$vcpkgRoot = Resolve-VcpkgRoot -ExplicitRoot $VcpkgRoot
$vcpkgPrefix = Initialize-VcpkgEnvironment -Root $vcpkgRoot -VcpkgTriplet $Triplet

Write-Host "Klyntone $version | target $Target | triplet $Triplet | vcpkg $vcpkgRoot"

if (Test-Path -LiteralPath $StageDir) { Remove-Item -LiteralPath $StageDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
$StageDir = (Resolve-Path -LiteralPath $StageDir).Path
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = (Resolve-Path -LiteralPath $OutDir).Path
$toolsStage = Join-Path $StageDir 'tools'
New-Item -ItemType Directory -Force -Path $toolsStage | Out-Null

$exeStage = Join-Path $StageDir 'klyntone.exe'
if ($SkipApp) {
    if (-not (Test-Path -LiteralPath $exeStage -PathType Leaf)) {
        throw "-SkipApp requiere klyntone.exe ya presente en $exeStage."
    }
    Write-Host 'SKIP  build de la app (-SkipApp)'
}
else {
    Build-KlyntoneApp -RustTarget $Target -Destination $exeStage
}

Copy-FfmpegDlls -Prefix $vcpkgPrefix -Destination $StageDir

$iconSource = Join-Path (Join-Path $RepoRoot 'packaging/icons') 'klyntone.ico'
if (-not (Test-Path -LiteralPath $iconSource -PathType Leaf)) {
    throw "Falta el icono Windows: $iconSource"
}
Copy-Item -LiteralPath $iconSource -Destination (Join-Path $StageDir 'klyntone.ico') -Force

Install-ToolPayload -ToolsDir $toolsStage -CacheDir $ToolCache

$pluginManifest = Join-Path $PSScriptRoot 'plugins.toml'
if ($SkipPlugins) {
    Write-Warning '-SkipPlugins: el MSI no incluirá los plugins propios y viola docs/platform-targets.md §10.3. Solo para desarrollo local.'
}
else {
    Invoke-PluginBuild -ManifestPath $pluginManifest -RustTarget $Target
}

$pluginData = Read-PluginsManifest -ManifestPath $pluginManifest
$archProperty = $pluginData.Meta.PSObject.Properties['vst3_arch_dir']
if (-not $archProperty -or -not $archProperty.Value) {
    throw "El manifiesto $pluginManifest no define vst3_arch_dir."
}
$archDir = $archProperty.Value

if ($SkipPlugins) {
    $bundles = @()
    $bundleReport = [pscustomobject]@{ Bundles = @(); Skipped = @() }
}
else {
    $bundleReport = Get-Vst3Bundles -ManifestPath $pluginManifest -ArchDir $archDir
    $bundles = $bundleReport.Bundles
}
foreach ($skipped in $bundleReport.Skipped) { Write-Host "SKIP  $skipped" }

# Copia de los bundles al staging para el zip portable (el MSI los toma del
# manifiesto, no de aquí).
if ($bundles.Count -gt 0) {
    $portableVst3 = Join-Path $StageDir 'vst3'
    New-Item -ItemType Directory -Force -Path $portableVst3 | Out-Null
    foreach ($bundle in $bundles) {
        Copy-Item -LiteralPath $bundle.Path -Destination $portableVst3 -Recurse -Force
    }
}

if ($Sign) {
    Invoke-Signing -Files @($exeStage)
}

$zipPath = Join-Path $OutDir ("klyntone-{0}-win64-portable.zip" -f $version)
if (-not $NoZip) {
    if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
    Write-Host "ZIP   $zipPath"
    Compress-Archive -Path (Join-Path $StageDir '*') -DestinationPath $zipPath -CompressionLevel Optimal
    if (-not (Test-Path -LiteralPath $zipPath -PathType Leaf)) { throw "No se generó el zip portable: $zipPath" }
}

$payloadPath = Join-Path (Join-Path $PSScriptRoot 'installer/generated') 'payload.wxs'
New-PayloadWxs -StagePath $StageDir -Bundles $bundles -OutputPath $payloadPath

$msiPath = Join-Path $OutDir ("klyntone-{0}-win64.msi" -f $version)
Invoke-WixBuild -MainWxs (Join-Path $PSScriptRoot 'installer/klyntone.wxs') `
    -PayloadWxs $payloadPath `
    -StagePath $StageDir `
    -IconPath $iconSource `
    -Version $version `
    -MsiPath $msiPath

if ($Sign) {
    Invoke-Signing -Files @($msiPath)
}
else {
    Write-Host 'FIRMA diferida (§9.1): MSI y portable se publican sin firmar.'
}

$msiSize = [math]::Round((Get-Item -LiteralPath $msiPath).Length / 1MB, 1)
Write-Host "LISTO MSI $msiPath ($msiSize MB)"
if (-not $NoZip) {
    $zipSize = [math]::Round((Get-Item -LiteralPath $zipPath).Length / 1MB, 1)
    Write-Host "LISTO ZIP $zipPath ($zipSize MB)"
}
