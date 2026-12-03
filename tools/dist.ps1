# 打包绿色版 zip 到 dist/（需要先跑 build.ps1）
# 用法：powershell -ExecutionPolicy Bypass -File tools\dist.ps1 [-Version 1.0.0]
param(
    [string]$Version = ""
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "env.ps1")

# 版本号从 client/Cargo.toml 读
if (-not $Version) {
    $cargoToml = Get-Content (Join-Path $root "client\Cargo.toml") -Raw
    if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') { $Version = $Matches[1] }
    else { throw "无法从 client/Cargo.toml 读取 version，请用 -Version 指定" }
}

$clientExe = Join-Path $root "client\target\release\oss-radar.exe"
$setupExe  = Join-Path $root "installer\target\release\oss-radar-setup.exe"
if (-not (Test-Path $clientExe)) { throw "缺少 $clientExe，请先运行 tools\build.ps1" }

$dist = Join-Path $root "dist"
New-Item -ItemType Directory $dist -Force | Out-Null
$stage = Join-Path $env:TEMP "oss-radar-dist-$Version"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory (Join-Path $stage "data") -Force | Out-Null

Copy-Item $clientExe $stage
@'
开源项目雷达  绿色版
======================

直接双击 oss-radar.exe 运行，无需安装。

- 令牌等数据保存在本目录 data\ 下，不写注册表
- 想换电脑：整个文件夹拷走即可
- 想重置：删掉 data\ 目录

系统要求：Windows 10 / 11
项目主页：https://github.com/xkkxkk/oss-radar
'@ | Set-Content (Join-Path $stage "使用说明.txt") -Encoding UTF8

Copy-Item (Join-Path $root "web/vendor/marked-LICENSE.md") (Join-Path $stage "marked-LICENSE.md")

$zip = Join-Path $dist "oss-radar-portable-$Version.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip -CompressionLevel Optimal
Remove-Item $stage -Recurse -Force

$mb = [math]::Round((Get-Item $zip).Length / 1MB, 2)
Write-Host "[ok] $zip  ($mb MB)" -ForegroundColor Green

if (Test-Path $setupExe) {
    $setupOut = Join-Path $dist "oss-radar-setup-$Version.exe"
    Copy-Item $setupExe $setupOut -Force
    $smb = [math]::Round((Get-Item $setupOut).Length / 1MB, 2)
    Write-Host "[ok] $setupOut  ($smb MB)" -ForegroundColor Green
} else {
    Write-Host "[skip] 未找到安装包，跳过（只编了 client？）" -ForegroundColor Yellow
}

Write-Host "`ndist/ 内容：" -ForegroundColor Cyan
Get-ChildItem $dist -File | ForEach-Object { "  {0,-40} {1,8:N2} MB" -f $_.Name, ($_.Length / 1MB) }
