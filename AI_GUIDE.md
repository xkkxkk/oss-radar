> 共享网页客户端迁移说明：默认入口已改为 `client/src/desktop.rs`（tao/wry/WebView2），直接编译嵌入 `web/index.html`。`client/src/legacy.rs` 和下文 egui 客户端细节仅为历史参考，不再参与默认构建。安装器仍使用 egui。新验证入口为 `cargo test --manifest-path client/Cargo.toml` 与 `npm --prefix tests ci && npm --prefix tests test`；旧 `--shot` / `--mdtest` 不再可用。WebView2 不随包内置，缺失时链接到 https://go.microsoft.com/fwlink/p/?LinkId=2124703 。

# AI 协作指南

给 AI 助手的项目速览。读完这一页就能开始干活，细节再看 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)。

## 这是什么

GitHub + Gitee 聚合搜索工具。一套界面，三个子项目：

| 目录 | 是什么 | 技术 |
|---|---|---|
| `web/` | 单文件网页版，**视觉基准** | 原生 HTML/CSS/JS |
| `client/` | Windows 桌面客户端 | Rust + eframe/egui 0.38 |
| `installer/` | 安装向导，内嵌 client 的 exe | Rust + eframe/egui 0.38 |

## 最重要的约束

**桌面端界面必须与网页版一致。** 这是用户反复强调的要求，改任何界面相关代码前先明确你要对齐网页版的哪个元素。

对照方法：

1. 用浏览器打开 `web/index.html`，找到对应的 DOM 结构和 CSS 类
2. 颜色只从 `:root` 变量取，对应 `main.rs` 里的 `c_*()` 函数（映射表见 ARCHITECTURE.md）
3. 改完用 `--shot` 截图，和网页版并排对比

不要自己发挥配色、间距、圆角。网页版是什么样，桌面端就什么样。

## 编译

Windows，需要 MSVC 工具链 + Rust。**不要手敲 vcvars 路径**，用仓库自带的 `tools/` 脚本：

```powershell
# 一键编译 client → installer，并跑 --mdtest
powershell -ExecutionPolicy Bypass -File tools\build.ps1

# 只编 client
powershell -ExecutionPolicy Bypass -File tools\build.ps1 -SkipInstaller
```

需要在当前会话手动跑 cargo 时，先加载环境（自动探测 VS 2022/2026、Rust，并设置清华镜像）：

```powershell
. .\tools\env.ps1
cargo build --release --manifest-path client\Cargo.toml
```

安装器依赖客户端产物，先编 client 再编 installer（`build.ps1` 已处理顺序）。

新机器缺 Rust 时先跑 `tools\setup.ps1`。详见 [tools/README.md](tools/README.md)。

## 改完必跑的自检

```powershell
# 1. README 渲染无头检查（表格/代码块/尖括号/实体）
.\oss-radar.exe --mdtest
# 结果在 mdtest.txt，最后一列应全为 OK

# 2. 主界面截图
.\oss-radar.exe --shot=C:\tmp\main.bmp
# 3. 说明弹窗
.\oss-radar.exe --shot=C:\tmp\help.bmp --help
# 4. 抽屉（离线，用 md_sample.md）
.\oss-radar.exe --shot=C:\tmp\drawer.bmp --shot-md
# 5. 抽屉（真实网络，必须跑）
.\oss-radar.exe --shot=C:\tmp\live.bmp --shot-live
```

BMP 转 PNG：`ffmpeg -y -i x.bmp x.png`，然后用看图工具检查。

`--shot-live` 会真实请求 GitHub，验证「骨架屏 → 数据填充」的布局切换。很多布局 bug 只在这个阶段出现。

## 已踩过的坑（不要重复）

**egui 0.38 API 与旧版差异很大**，查源码而不是凭记忆：

- `Context::style_mut` 不存在，用 `ctx.all_styles_mut(|s| ...)` 或 `ctx.style_of(theme)`
- `ctx.run` 不存在，用 `ctx.run_ui(raw, |ui| ...)`
- `Ui::allocate_exact_size` 返回 `(Rect, Response)`，不是 `(Response, Rect)`
- `Response::hovered()` / `on_hover_cursor()` 消费 self，需要 `.clone()`
- `ComboBox` 没有 `.fill()`，它读 `ui.style().interact()` 的 `widgets.*`
- `Mesh::colored_vertex` 不是 `add_colored_vertex`
- `egui::TextFormat` 直接在 `egui` 下，不在 `egui::text::format`
- `Area::anchor(RIGHT_TOP)` 在内容宽度变化时会定位错误，抽屉用 `fixed_pos`

**主题**：eframe 会按系统深浅色选主题。只设 `set_visuals(dark)` 的话，系统浅色时 TextEdit / ComboBox 会白底。必须同时写 `style_of(Theme::Light)` 再 `set_theme(Dark)`。

**图标**：`ViewportBuilder::with_icon` 只影响运行时窗口。任务栏 / 快捷方式 / 资源管理器读的是 PE 资源，必须 `winres` 在 `build.rs` 里嵌入 `.ico`。

**ico 格式**：rc.exe 对手写的 BMP 条目很挑（RC2176）。用 .NET `System.Drawing` 生成 PNG 条目再手工拼 ICONDIR 最省事，注意 PowerShell 管道会把 `byte[]` 展开成扁平数组，用 `,` 包一层。

**字体**：msyh 字体缺 `✕` `▶` 等字形，会显示方块。用 `painter().line_segment` 自绘，或者换成文字。

**PowerShell 写 Rust 源码**：`Set-Content -Encoding UTF8` 在 PS7 下无 BOM 没问题；但用 `(Get-Content)[a..b]` 做行号替换时一定要先确认行号，多次因为行号偏移留下残片导致 `unexpected closing delimiter`。

**README 渲染**：`is_html_tag` 必须用标签名白名单，否则 `<name>` 会被当标签吞掉。`<picture><source>` 是图片不是视频。

**搜索框宽度**：egui 的 `horizontal` 里测文字宽度再加 padding 算不准，右侧按钮用 `min_size` 固定宽度，搜索框 = `available_width - 按钮总宽 - 间距`。

## 代码风格

- 单文件大函数（`main.rs` 3300 行）是现状，不要求拆分，但新增功能尽量放在职责相近的区域
- 注释用中文，标明对应的网页版 CSS 类名（如 `// 网页 .stat-pill`）
- 不引入运行时依赖除非必要（当前只有 eframe / ureq / serde / aes-gcm / sha2 / rand / base64）
- 构建产物不进 git（`.gitignore` 已排除 `target/` `*.exe` `*.zip`）

## 提交前

1. 两个项目都能 `cargo build --release` 通过
2. `--mdtest` 全 OK
3. 四种 `--shot` 截图看过
4. 如果改了界面，和网页版并排对比过
5. 如果改了安装器，`--install-quiet` 跑过，检查 `%TEMP%\oss_radar_install_result.txt`
