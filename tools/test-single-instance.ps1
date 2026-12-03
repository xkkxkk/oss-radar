param([Parameter(Mandatory=$true)][string]$Exe)
$ErrorActionPreference='Stop'
$Exe=(Resolve-Path -LiteralPath $Exe).Path
function Get-RadarInstances {
  @(Get-Process -ErrorAction SilentlyContinue | Where-Object {
    try { $_.Path -eq $Exe } catch { $false }
  })
}
if ((Get-RadarInstances).Count -ne 0) { throw 'Exit existing Radar instances from the tray before running this isolated check.' }
$started=@()
try {
  $started+=Start-Process -FilePath $Exe -PassThru
  Start-Sleep -Seconds 3
  1..5 | ForEach-Object { $started+=Start-Process -FilePath $Exe -PassThru }
  Start-Sleep -Seconds 3
  $live=Get-RadarInstances
  if ($live.Count -ne 1) { throw "Expected one Radar process, got $($live.Count)." }
  if ($live[0].Id -ne $started[0].Id) { throw 'The original process did not remain primary.' }
  Write-Output 'PASS: duplicate launches leave one original process.'
  Write-Output 'Manual checks still required: tray-hidden wake, minimized restore, concurrent cold start, crash then restart.'
} finally {
  foreach ($process in $started) {
    # Stop only processes started by this test, never unrelated Radar instances.
    try { if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() } } catch { Write-Warning $_ }
  }
}
