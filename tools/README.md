> 共享网页客户端迁移说明：默认入口已改为 `client/src/desktop.rs`（tao/wry/WebView2），直接编译嵌入 `web/index.html`。`client/src/legacy.rs` 和下文 egui 客户端细节仅为历史参考，不再参与默认构建。安装器仍使用 egui。新验证入口为 `cargo test --manifest-path client/Cargo.toml` 与 `npm --prefix tests ci && npm --prefix tests test`；旧 `--shot` / `--mdtest` 不再可用。`build.ps1` 新增 Node.js 18+ / npm 作为网页测试依赖，仍由 env.ps1 配置 MSVC 与 Rust。WebView2 不随包内置，缺失时链接到 https://go.microsoft.com/fwlink/p/?LinkId=2124703 。

# tools/ — 打包环境

`build.ps1` 在测试阶段结束后默认清理 `tests/node_modules`，包括测试失败时；这只是可重新下载的测试依赖，不是客户端运行文件。需要保留以便调试时传入 `-KeepTestDependencies`。也可运行 `node tools/clean-test-dependencies.cjs` 单独清理。不会删除 tests 源码、package.json、package-lock.json、网页内联脚本、第三方许可证、data、dist 或 Rust target 缓存。

构建只更新 client/target 和 installer/target，不更新 dist。安装或发布前必须再执行 `tools/dist.ps1`，否则 dist 里的旧包仍会安装旧客户端。

这个文件夹是「开源项目雷达」的**构建环境脚本**，目标是让任何一台 Windows 机器（或任何 AI 助手）在新机器上从零到打包，不靠记忆、不靠手敲命令。

> 如果 `.cargo\bin` 下没有 `cargo.exe` 代理（中文用户名下 rustup 会创建失败），脚本会自动退回到 `.rustup\toolchains\stable-x86_64-pc-windows-msvc\bin` 直接使用工具链。

## 文件

| 文件 | 作用 | 什么时候跑 |
|---|---|---|
| `setup.ps1` | 检测/安装 Rust（走清华镜像），写 cargo 镜像配置 | **新机器第一次** |
| `env.ps1` | 探测 MSVC 和 Rust，注入当前 PowerShell 会话，设置镜像环境变量 | 不单独跑，被其他脚本 dot-source |
| `build.ps1` | 编译 `client` → `installer`（release），顺手跑 `--mdtest` | 每次改代码后 |
| `dist.ps1` | 把编译产物打成绿色版 zip + 复制安装包到 `dist/` | 要发版时 |

## 新机器从零到打包

```powershell
# 1. 装环境（需要先装好 VS Build Tools，脚本会检测）
powershell -ExecutionPolicy Bypass -File tools\setup.ps1

# 2. 编译
powershell -ExecutionPolicy Bypass -File tools\build.ps1

# 3. 打包
powershell -ExecutionPolicy Bypass -File tools\dist.ps1
```

产物在 `dist/`：

```
dist/
├── oss-radar-setup-1.0.0.exe      安装包（installer 编译产物）
└── oss-radar-portable-1.0.0.zip   绿色版（exe + 使用说明 + 空 data/）
```

## 在当前会话里手动操作

如果你想在当前 PowerShell 里直接跑 `cargo` 命令：

```powershell
. .\tools\env.ps1          # 注意开头的点
cd client
cargo build --release
```

## 依赖清单

| 组件 | 用途 | 缺了会怎样 |
|---|---|---|
| VS Build Tools（C++ 工作负载） | MSVC 编译器 + Windows SDK，链接器 | `env.ps1` 直接报错 |
| Windows SDK | 链接 `kernel32` 等 | 同上，随 Build Tools 一起装 |
| rustup + stable 工具链 | cargo / rustc | `env.ps1` 直接报错 |
| 清华镜像 | 加速 crates.io / rustup 下载 | 连不上官方源时卡住，脚本已默认设置 |

## 常见问题

**Q: `cargo` 不是 cmdlet？**
A: 没加载 `env.ps1`。要么 `. .\tools\env.ps1`，要么用 `build.ps1`（它会自动加载）。

**Q: rustup-init 报 `could not create link ... rust-analyzer.exe`？**
A: 中文用户名的已知问题。`env.ps1` 会绕过代理直接用 toolchain bin，不受影响。如果非要修，删掉 `.cargo\bin\rust-analyzer.exe`（0 字节残留）再 `rustup toolchain install stable`。

**Q: 编译时 `link.exe not found`？**
A: vcvars 没加载成功。检查 `env.ps1` 输出的 MSVC 路径是否正确；手动验证：`cmd /c "call <vcvars64.bat> && where link.exe"`。

**Q: cargo 报 `SSL connect error (schannel)` 或 `CRYPT_E_REVOCATION_OFFLINE`？**
A: cargo 内置 libcurl 走 Windows Schannel，会做证书吊销检查；公司网络里 CRL 服务器常不可达，于是握手失败。`env.ps1` 已默认设置 `CARGO_HTTP_CHECK_REVOKE=false`（仅当前进程）。需要严格校验时在加载前设置 `$env:CARGO_HTTP_CHECK_REVOKE="true"`。

**Q: `.ps1` 脚本中文乱码 / 解析报错？**
A: PowerShell 5.1 读无 BOM 的 UTF-8 会按 GBK 解析，中文字符串会破坏引号配对。`tools/` 下的脚本都已带 UTF-8 BOM，**不要用不带 BOM 的编辑器另存**。

**Q: 想换镜像？**
A: 改 `env.ps1` 里的 `RUSTUP_DIST_SERVER` 和 `CARGO_REGISTRIES_CRATES_IO_INDEX`，以及 `setup.ps1` 写入 `~/.cargo/config.toml` 的 `[source.tuna]`。可选：中科大 `mirrors.ustc.edu.cn`、字节 `rsproxy.cn`。
