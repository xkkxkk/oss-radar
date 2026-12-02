# 编译 client 和 installer（release）
# 用法：powershell -ExecutionPolicy Bypass -File tools\build.ps1 [-SkipInstaller] [-Clean]
param(
    [switch]$SkipInstaller,
    [switch]$Clean
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "env.ps1")

function Build-One($name) {
    $dir = Join-Path $root $name
    Write-Host "`n===== cargo build --release : $name =====" -ForegroundColor Cyan
    if ($Clean) { cargo clean --manifest-path (Join-Path $dir "Cargo.toml") 2>$null | Out-Null }
    cargo build --release --manifest-path (Join-Path $dir "Cargo.toml")
    if ($LASTEXITCODE -ne 0) { throw "$name 编译失败（exit $LASTEXITCODE）" }
    $exe = Join-Path $dir "target\release\oss-radar.exe"
    if ($name -eq "installer") { $exe = Join-Path $dir "target\release\oss-radar-setup.exe" }
    if (-not (Test-Path $exe)) { throw "$name 编译后未找到 $exe" }
    $mb = [math]::Round((Get-Item $exe).Length / 1MB, 2)
    Write-Host "[ok] $exe  ($mb MB)" -ForegroundColor Green
    return $exe
}

$sw = [Diagnostics.Stopwatch]::StartNew()
$clientExe = Build-One "client"
if (-not $SkipInstaller) {
    # installer 用 include_bytes! 内嵌 client 的 exe，必须先编 client
    $setupExe = Build-One "installer"
}
$sw.Stop()
Write-Host "`n全部完成，耗时 $([math]::Round($sw.Elapsed.TotalMinutes, 1)) 分钟" -ForegroundColor Green

# 顺手跑一次 README 渲染自检
Write-Host "`n===== --mdtest =====" -ForegroundColor Cyan
Push-Location (Join-Path $root "client")
try {
    & $clientExe --mdtest | Out-Null
    Start-Sleep -Milliseconds 500
    if (Test-Path "mdtest.txt") {
        $bad = Get-Content "mdtest.txt" | Select-String -Pattern "CONTAMINATED|BAD"
        if ($bad) { Write-Host "[warn] mdtest 有异常项：" -ForegroundColor Yellow; $bad | ForEach-Object { "  " + $_.Line } }
        else { Write-Host "[ok] mdtest 全部通过" -ForegroundColor Green }
    }
} finally { Pop-Location }
