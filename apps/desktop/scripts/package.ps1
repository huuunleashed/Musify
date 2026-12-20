<#
.SYNOPSIS
  Builds the Musify release exe and, unless told not to, the Inno Setup installer.
.DESCRIPTION
  The dist profile (fat LTO, one codegen unit) is what ships. Output:
  target\dist\musify.exe and installer\output\Musify-Setup-<version>.exe.
  The installer itself needs no network: it only carries the exe.
  Install Inno Setup once with: winget install --id JRSoftware.InnoSetup -e
.EXAMPLE
  .\scripts\package.ps1
  .\scripts\package.ps1 -Version 0.2.0 -SkipInstaller
#>
[CmdletBinding()]
param(
    [string]$Version = "0.3.0",
    [ValidateSet("dist", "release")][string]$Profile = "dist",
    [switch]$SkipInstaller,
    [switch]$SkipBuild
)
$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$desktop = Split-Path -Parent $PSScriptRoot
$manifest = Join-Path $desktop "Cargo.toml"

if (-not $SkipBuild) {
    Push-Location $desktop
    try {
        cargo build --profile $Profile --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed (exit $LASTEXITCODE)" }
    } finally { Pop-Location }
}

$exe = Join-Path $desktop "target/$Profile/musify.exe"
if (-not (Test-Path $exe)) { throw "built exe not found: $exe" }
Write-Host ("exe: {0} ({1:N1} MiB)" -f $exe, ((Get-Item $exe).Length / 1MB))

if ($SkipInstaller) { return }

$iss = Join-Path $desktop "installer/musify.iss"
$isccCmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
$iscc = if ($isccCmd) { $isccCmd.Source } else { $null }
if (-not $iscc) {
    foreach ($candidate in @(
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    )) { if (Test-Path $candidate) { $iscc = $candidate; break } }
}
if (-not $iscc) { throw "ISCC.exe not found; install Inno Setup (winget install --id JRSoftware.InnoSetup -e)" }

& $iscc "/DAppVersion=$Version" "/DExePath=$exe" $iss
if (-not $?) { throw "Inno Setup compile failed" }

$setup = Join-Path $desktop "installer/output/Musify-Setup-$Version.exe"
if (Test-Path $setup) {
    $hash = (Get-FileHash $setup -Algorithm SHA256).Hash
    Write-Host ("installer: {0} ({1:N1} MiB)" -f $setup, ((Get-Item $setup).Length / 1MB))
    Write-Host "sha256: $hash"
}
