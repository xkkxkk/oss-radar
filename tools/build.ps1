# 编译 client 和 installer（release）
# 用法：powershell -ExecutionPolicy Bypass -File tools\build.ps1 [-SkipInstaller] [-Clean] [-KeepTestDependencies]
param(
    [switch]$SkipInstaller,
    [switch]$Clean,
    [switch]$KeepTestDependencies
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

if (-not (Get-Command node -ErrorAction SilentlyContinue) -or -not (Get-Command npm -ErrorAction SilentlyContinue)) {
    throw "共享网页回归测试需要 Node.js 18+ 与 npm。请安装后重新运行 build.ps1。"
}
$nodeMajor = [int]((& node -p "process.versions.node.split('.')[0]").Trim())
if ($nodeMajor -lt 18) { throw "共享网页测试需要 Node.js 18+" }
$sw = [Diagnostics.Stopwatch]::StartNew()
$clientExe = Build-One "client"
if (-not $SkipInstaller) {
    # installer 用 include_bytes! 内嵌 client 的 exe，必须先编 client
    $setupExe = Build-One "installer"
}
# 新客户端的实际回归检查，不再运行旧 egui --mdtest。
Push-Location $root
try {
    & cargo test --manifest-path client/Cargo.toml
    if ($LASTEXITCODE -ne 0) { throw "客户端测试失败" }
    & npm --prefix tests ci --no-audit --no-fund
    if ($LASTEXITCODE -ne 0) { throw "网页测试依赖安装失败" }
    & npm --prefix tests test
    if ($LASTEXITCODE -ne 0) { throw "共享网页回归失败" }
} finally {
    try {
        if (-not $KeepTestDependencies) {
            & node (Join-Path $PSScriptRoot "clean-test-dependencies.cjs")
            if ($LASTEXITCODE -ne 0) { Write-Warning "测试依赖清理未完成；请关闭占用文件的进程后重试。" }
        }
    } finally { Pop-Location }
}
$sw.Stop()
Write-Host "`n编译与测试通过，耗时 $([math]::Round($sw.Elapsed.TotalMinutes, 1)) 分钟" -ForegroundColor Green
Write-Host "[next] 此步骤只更新 target/，不更新 dist/。安装或发布前请执行 tools\dist.ps1，避免使用旧安装包。" -ForegroundColor Yellow
