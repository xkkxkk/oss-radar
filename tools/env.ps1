# 加载 oss-radar 打包所需的编译环境（MSVC + Rust）
# 用法：在 PowerShell 里  . .\tools\env.ps1   （注意开头的点，表示在当前会话执行）
#
# 做的事：
#   1. 探测 VS Build Tools（2022 / 2026 都支持）并调用 vcvars64.bat，把 MSVC + Windows SDK 注入 PATH
#   2. 探测 Rust 工具链（优先 rustup 默认位置，其次 .rustup\toolchains\*\bin）
#   3. 设置国内镜像（清华），避免 crates.io / static.rust-lang.org 连不上
#
# 什么都不安装，只做探测和注入。缺什么会明确报错。

$ErrorActionPreference = "Stop"

# ---------- 1. MSVC ----------
$script:Vcvars = $null
$vsRoots = @(
    "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools",
    "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools",
    "C:\Program Files\Microsoft Visual Studio\2022\BuildTools",
    "C:\Program Files\Microsoft Visual Studio\18\BuildTools"
)
foreach ($r in $vsRoots) {
    $v = Join-Path $r "VC\Auxiliary\Build\vcvars64.bat"
    if (Test-Path $v) { $script:Vcvars = $v; break }
}
if (-not $script:Vcvars) {
    # 兜底：vswhere
    $vswhere = "C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
        $inst = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
        if ($inst) {
            $v = Join-Path $inst "VC\Auxiliary\Build\vcvars64.bat"
            if (Test-Path $v) { $script:Vcvars = $v }
        }
    }
}
if (-not $script:Vcvars) {
    throw "未找到 VS Build Tools（vcvars64.bat）。请安装「使用 C++ 的桌面开发」工作负载。"
}

# 把 vcvars64.bat 设置的环境变量捞回 PowerShell：
# 在 cmd 里 call vcvars 后 set，再逐行解析
$cmdLine = 'call "' + $script:Vcvars + '" >nul 2>&1 && set'
$envDump = cmd /c $cmdLine 2>$null
foreach ($line in $envDump) {
    if ($line -match '^([^=]+)=(.*)$') {
        $k = $Matches[1]; $v = $Matches[2]
        if ($k -eq 'Path') { $env:Path = $v } else { [Environment]::SetEnvironmentVariable($k, $v, 'Process') }
    }
}
Write-Host "[env] MSVC     : $script:Vcvars"

# ---------- 2. Rust ----------
$script:CargoBin = $null
$candidates = @()
if ($env:CARGO_HOME) { $candidates += (Join-Path $env:CARGO_HOME "bin") }
$candidates += (Join-Path $env:USERPROFILE ".cargo\bin")
# 中文用户名下 rustup 可能创建不了代理链接，直接找 toolchain 里的 bin
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE ".rustup" }
if (Test-Path (Join-Path $rustupHome "toolchains")) {
    $candidates += Get-ChildItem (Join-Path $rustupHome "toolchains") -Directory |
        Where-Object { Test-Path (Join-Path $_.FullName "bin\cargo.exe") } |
        ForEach-Object { Join-Path $_.FullName "bin" }
}
foreach ($c in $candidates) {
    if (Test-Path (Join-Path $c "cargo.exe")) { $script:CargoBin = $c; break }
}
if (-not $script:CargoBin) {
    # 最后看 PATH 里有没有
    $cmd = Get-Command cargo.exe -ErrorAction SilentlyContinue
    if ($cmd) { $script:CargoBin = Split-Path $cmd.Source }
}
if (-not $script:CargoBin) {
    throw "未找到 Rust 工具链（cargo.exe）。请安装 rustup：https://rustup.rs"
}
if ($env:Path -notlike "*$($script:CargoBin)*") { $env:Path = "$($script:CargoBin);$($env:Path)" }
Write-Host "[env] Rust     : $($script:CargoBin)"

# ---------- 3. 镜像 ----------
# 清华镜像，仅对当前进程生效
$env:RUSTUP_DIST_SERVER   = "https://mirrors.tuna.tsinghua.edu.cn/rustup"
$env:RUSTUP_UPDATE_ROOT   = "https://mirrors.tuna.tsinghua.edu.cn/rustup/rustup"
$env:CARGO_REGISTRIES_CRATES_IO_PROTOCOL = "sparse"
$env:CARGO_REGISTRIES_CRATES_IO_INDEX    = "sparse+https://mirrors.tuna.tsinghua.edu.cn/crates.io-index/"
Write-Host "[env] 镜像     : 清华 (tuna)"

# ---------- 3b. TLS 吊销检查 ----------
# cargo 内置 libcurl 用 Schannel，公司网络里 CRL 服务器常不可达，
# 会报 CRYPT_E_REVOCATION_OFFLINE / SSL connect error。只对当前进程关掉吊销检查。
# 如需严格校验，运行前自行设置 $env:CARGO_HTTP_CHECK_REVOKE="true"。
if (-not $env:CARGO_HTTP_CHECK_REVOKE) { $env:CARGO_HTTP_CHECK_REVOKE = "false" }
Write-Host "[env] TLS      : CARGO_HTTP_CHECK_REVOKE=$($env:CARGO_HTTP_CHECK_REVOKE)"

# ---------- 汇总 ----------
$rustcVer = & (Join-Path $script:CargoBin "rustc.exe") --version 2>$null
Write-Host "[env] $rustcVer"
Write-Host "[env] 环境已就绪" -ForegroundColor Green
