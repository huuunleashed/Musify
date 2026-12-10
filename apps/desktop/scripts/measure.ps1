<#
.SYNOPSIS
  Measures a Musify release exe: cold start, private memory and CPU at rest (and while playing).
.DESCRIPTION
  Launches the exe (a real window), waits for its window, lets the home page settle, then
  samples PrivateMemorySize64 and CPU time. The default settle is a full minute: the signed-in
  home page's startup artwork burst (~458 concurrent fetches) takes ~45-85 s to drain, and a
  short settle measures the burst tail, not rest. With -Play it then asks the system media session
  (SMTC) to play — which also exercises the media-overlay wiring — waits, and samples again.
  Always kills only the process it started.
.EXAMPLE
  powershell -File scripts\measure.ps1 -Exe target\dist\musify.exe
  powershell -File scripts\measure.ps1 -Exe target\dist\musify.exe -Play
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [int]$SettleSeconds = 60,
    [int]$SampleSeconds = 5,
    [switch]$Play
)
$ErrorActionPreference = "Stop"

function Sample([System.Diagnostics.Process]$Proc, [string]$Label) {
    $Proc.Refresh()
    $cpu0 = $Proc.TotalProcessorTime.TotalSeconds
    Start-Sleep -Seconds $SampleSeconds
    $Proc.Refresh()
    $cpu1 = $Proc.TotalProcessorTime.TotalSeconds
    [pscustomobject]@{
        Label              = $Label
        PrivateMiB         = [math]::Round($Proc.PrivateMemorySize64 / 1MB, 1)
        WorkingSetMiB      = [math]::Round($Proc.WorkingSet64 / 1MB, 1)
        CpuPercentOfOneCore = [math]::Round(100.0 * ($cpu1 - $cpu0) / $SampleSeconds, 2)
        Threads            = $Proc.Threads.Count
    }
}

# Asks the current SMTC session to play. WinRT async from PowerShell needs Windows
# PowerShell 5.1 and the AsTask reflection shim, so the probe runs in a child powershell.
function Invoke-SmtcPlay {
    $probe = @'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
function Await-Op($op, $resultType) {
    $m = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 } | Select-Object -First 1
    $task = $m.MakeGenericMethod($resultType).Invoke($null, @($op)); $task.Wait(); return $task.Result
}
$MgrT = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime]
$mgr = Await-Op ($MgrT::RequestAsync()) $MgrT
$cur = $mgr.GetCurrentSession()
if (-not $cur) { throw "no SMTC session (nothing queued? play a track in the window first)" }
Write-Host "SMTC session: $($cur.SourceAppUserModelId)"
$null = Await-Op ($cur.TryPlayAsync()) ([bool])
'@
    $file = Join-Path $env:TEMP "musify-smtc-probe.ps1"
    Set-Content -Path $file -Value $probe -Encoding UTF8
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $file
    if (-not $?) { throw "SMTC probe failed" }
}

$exePath = (Resolve-Path $Exe).Path
$watch = [System.Diagnostics.Stopwatch]::StartNew()
$proc = Start-Process -FilePath $exePath -PassThru
try {
    while ($proc.MainWindowHandle -eq 0 -and -not $proc.HasExited) { Start-Sleep -Milliseconds 50; $proc.Refresh() }
    $watch.Stop()
    $coldMs = $watch.ElapsedMilliseconds
    Start-Sleep -Seconds $SettleSeconds

    # If single-instance handed our launch to an already-running Musify, measure that one.
    if ($proc.HasExited) {
        $running = Get-Process musify -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not $running) { throw "musify exited at launch and no other instance is running" }
        Write-Host "note: a Musify instance was already running; measuring pid $($running.Id) instead (cold start above is ours)"
        $proc = $running
        $owned = $false
    } else { $owned = $true }

    Write-Host ("cold start to window: {0} ms" -f $coldMs)
    Sample $proc "at rest (home loaded)" | Format-List

    if ($Play) {
        Invoke-SmtcPlay
        Start-Sleep -Seconds $SettleSeconds
        Sample $proc "while playing (via SMTC TryPlay)" | Format-List
    }
} finally {
    if ($owned -and -not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
}