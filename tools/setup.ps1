# 一键安装本项目打包所需的环境（Rust + 镜像配置）
# 用法：powershell -ExecutionPolicy Bypass -File tools\setup.ps1
#
# 不安装 VS Build Tools（太大，且需要 UAC），如果检测不到会提示。
# 已安装的组件会跳过。

$ErrorActionPreference = "Stop"
$mirror = "https://mirrors.tuna.tsinghua.edu.cn/rustup"
$rustupExe = Join-Path $env:USERPROFILE ".cargo\bin\rustup.exe"

# ---------- 检查 MSVC ----------
$vc = Get-ChildItem "C:\Program Files (x86)\Microsoft Visual Studio" -Recurse -Depth 4 -Filter vcvars64.bat -ErrorAction SilentlyContinue |
      Where-Object { $_.FullName -like "*BuildTools*" } | Select-Object -First 1
if ($vc) {
    Write-Host "[ok] 已有 VS Build Tools: $($vc.FullName)" -ForegroundColor Green
} else {
    Write-Host "[!!] 未检测到 VS Build Tools。" -ForegroundColor Yellow
    Write-Host "     请安装「Visual Studio Build Tools」并勾选「使用 C++ 的桌面开发」工作负载："
    Write-Host "     https://visualstudio.microsoft.com/visual-cpp-build-tools/"
    Write-Host "     装完后重新打开 PowerShell 再运行本脚本。"
    exit 1
}

# ---------- 检查 / 安装 rustup ----------
if (-not (Test-Path $rustupExe)) {
    Write-Host "[..] 下载 rustup-init（清华镜像）"
    $init = Join-Path $env:TEMP "rustup-init.exe"
    Invoke-WebRequest -Uri "$mirror/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe" -OutFile $init -UseBasicParsing
    $env:RUSTUP_DIST_SERVER = $mirror
    $env:RUSTUP_UPDATE_ROOT = "$mirror/rustup"
    Write-Host "[..] 安装 rustup"
    & $init -y --default-toolchain stable --profile minimal --no-modify-path
} else {
    Write-Host "[ok] 已有 rustup: $rustupExe" -ForegroundColor Green
}

# ---------- 安装工具链 ----------
$env:RUSTUP_DIST_SERVER = $mirror
$env:RUSTUP_UPDATE_ROOT = "$mirror/rustup"
$toolchains = & $rustupExe toolchain list 2>$null
if ($toolchains -notmatch "stable") {
    Write-Host "[..] 安装 stable 工具链"
    & $rustupExe toolchain install stable --profile minimal
} else {
    Write-Host "[ok] 已有 stable 工具链" -ForegroundColor Green
}

# ---------- 用户级镜像配置（cargo） ----------
$cargoConfigDir = Join-Path $env:USERPROFILE ".cargo"
New-Item -ItemType Directory $cargoConfigDir -Force | Out-Null
$cargoConfig = Join-Path $cargoConfigDir "config.toml"
$config = @"
# oss-radar 打包环境：国内镜像（清华）
[source.crates-io]
replace-with = "tuna"

[source.tuna]
registry = "sparse+https://mirrors.tuna.tsinghua.edu.cn/crates.io-index/"

[net]
git-fetch-with-cli = true
"@
Set-Content -Path $cargoConfig -Value $config -Encoding UTF8
Write-Host "[ok] 写入 $cargoConfig" -ForegroundColor Green

# ---------- 验证 ----------
Write-Host "`n===== 验证 =====" -ForegroundColor Cyan
. (Join-Path $PSScriptRoot "env.ps1")
Write-Host "`n环境就绪。接下来：tools\build.ps1 编译，tools\dist.ps1 打包。" -ForegroundColor Green
