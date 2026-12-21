<#
.SYNOPSIS
  Builds the Musify release exe and, unless told not to, the Inno Setup installer.
.DESCRIPTION
  The dist profile (fat LTO, one codegen unit) is what ships. Output:
  target\dist\musify.exe and installer\output\Musify-Setup-<version>.exe.
  Packaging caches verified playback files in target/playback. Setup runs offline.
  Install Inno Setup once with: winget install --id JRSoftware.InnoSetup -e
.EXAMPLE
  .\scripts\package.ps1
  .\scripts\package.ps1 -Version 0.2.0 -SkipInstaller
#>
[CmdletBinding()]
param(
    [string]$Version = "0.3.1",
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

# Keep this version and the two release asset digests together. The standalone
# x64 executable includes Python. Device playback needs no separate transcoder.
$helperVersion = "2026.11.23"
$release = "https://github.com/yt-dlp/yt-dlp/releases/download/$helperVersion"
$cache = Join-Path $desktop "target/playback/$helperVersion"
New-Item -ItemType Directory -Force -Path $cache | Out-Null

function Get-VerifiedPlaybackFile([string]$Url, [string]$Digest) {
    $path = Join-Path $cache ($Url.Split('/')[-1])
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        $temp = "$path.$PID.part"
        try {
            Invoke-WebRequest -Uri $Url -OutFile $temp -UseBasicParsing -TimeoutSec 120
            if ((Get-FileHash -LiteralPath $temp).Hash -ne $Digest) { throw "Unexpected SHA256 for $Url" }
            Move-Item -LiteralPath $temp -Destination $path
        } finally {
            if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp }
        }
    }
    if ((Get-FileHash -LiteralPath $path).Hash -ne $Digest) {
        throw "Checksum mismatch. Remove the damaged cache file and retry: $path"
    }
}

Get-VerifiedPlaybackFile "$release/yt-dlp.exe" "622ED48023CAC1DAA52A3BF3A6AC38F03514DE214B5F0FA069389FD0F6D17E5C"
Get-VerifiedPlaybackFile "$release/yt-dlp.tar.gz" "8F757547E94C723415FD82BB5DA857D8E1B24BE2E34218890DFAAC134907723E"
Get-VerifiedPlaybackFile "https://raw.githubusercontent.com/spdx/license-list-data/v3.25.0/text/GPL-3.0-or-later.txt" "FB981668C18A279E285FC4D83FBA1E836CC84DD4DAA73C9697D3CFD2D8ACA6E0"
Copy-Item -LiteralPath (Join-Path $cache "yt-dlp.exe") -Destination (Split-Path -Parent $exe) -Force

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

& $iscc "/DAppVersion=$Version" "/DExePath=$exe" "/DPlaybackDir=$cache" $iss
if (-not $?) { throw "Inno Setup compile failed" }

$setup = Join-Path $desktop "installer/output/Musify-Setup-$Version.exe"
if (Test-Path $setup) {
    $hash = (Get-FileHash $setup -Algorithm SHA256).Hash
    Write-Host ("installer: {0} ({1:N1} MiB)" -f $setup, ((Get-Item $setup).Length / 1MB))
    Write-Host "sha256: $hash"
}
