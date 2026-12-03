# 开源项目雷达（oss-radar）

一键同搜 GitHub + Gitee，结果合并去重排序，右侧抽屉直接预览仓库 README。
同一套界面，两种形态：**单文件网页版** 和 **Windows 桌面客户端**（安装版 / 绿色版）。

![主界面](assets/screenshot-main.png)

## 功能

- **双平台同搜**：GitHub 和 Gitee 并发请求，谁先回来谁先上屏，结果按 Star / Fork / 更新时间排序后合并去重
- **来源徽标 + 平台页签**：每条结果带 GitHub / Gitee 徽标，可切「全部 / GitHub / Gitee」
- **六字段筛选**：编程语言、Topic 标签（仅 GitHub 生效）、Star 数量、最近更新、排序方式、每页数量
- **排除项**：可勾选排除已归档 / 外包项目、排除 Fork 复刻
- **仓库详情抽屉**：统计胶囊、直达链接（主页 / Issues / Releases）、项目信息网格、README 渲染（标题 / 列表 / 表格 / 代码块 / 引用 / 行内代码 / 视频链接）
- **令牌合并面板**：一个面板同时管理 GitHub 与 Gitee 令牌，支持「验证」按钮即时校验
- **Gitee 搜索接口必须配令牌**：未配置时提示并一键直达设置
- **增量渲染 + 骨架占位**：搜索过程中先出骨架，结果分批上屏，不卡界面
- **按地址直达**：输入 `owner/repo` 直接打开该仓库详情，跳过搜索列表
- **使用说明弹窗**：右上角 `?` 随时打开，首次启动自动弹出

![详情抽屉](assets/screenshot-drawer.png)

## 两种形态

| | 网页版 | 桌面客户端 |
|---|---|---|
| 入口 | `web/index.html`，浏览器直接打开 | `开源项目雷达.exe` |
| 令牌存储 | 浏览器 localStorage | 程序目录 `data/`，AES-256-GCM 加密 |
| Gitee 搜索 | 需要令牌（接口限制） | 需要令牌（接口限制） |
| 安装 | 无 | 安装包 或 绿色版解压即用 |
| 适合 | 临时查一下、跨平台 | 长期使用、令牌不进浏览器 |

两者界面完全一致，桌面端是按网页版的 HTML/CSS 逐项对照实现的。

## 下载与安装

到 [Releases](https://github.com/xkkxkk/oss-radar/releases) 下载：

- **`setup-x.y.z.exe`**（安装包）：QQ 风格安装向导，可选安装目录、创建桌面快捷方式、开始菜单 entry，带卸载程序
- **`portable-x.y.z.zip`**（绿色版）：解压即用，令牌存在解压目录下的 `data/`，不写注册表

> Windows 10 / 11，需要 Microsoft Edge WebView2 Runtime（不内置）。[直接下载微软在线安装程序](https://go.microsoft.com/fwlink/p/?LinkId=2124703)，自动匹配架构；安装后重新打开客户端。

### 使用

1. 首次打开会自动弹出「使用说明」，看完点「知道了」
2. 点右上角「令牌设置」，分别填入 GitHub 和 Gitee 的访问令牌（GitHub 不填也能搜，但有速率限制；**Gitee 不填无法搜索**）
3. 输入关键词，回车或点「同搜两边」

令牌获取方式：
- GitHub：Settings → Developer settings → Personal access tokens → 勾选 `public_repo` 即可
- Gitee：设置 → 私人令牌 → 勾选 `projects` 即可

![安装向导](assets/screenshot-installer.png)

## 从源码构建

### 环境

- Rust 工具链（1.80+，项目在 1.100 上验证）
- Windows：Visual Studio Build Tools（含 MSVC 与 Windows SDK），用于编译 `winres` 嵌入图标
- 国内网络建议配置镜像，`tools/` 下的脚本已默认走清华源

### 一键脚本（推荐）

仓库自带 `tools/` 打包环境脚本，自动探测 MSVC / Rust 并设置镜像：

```powershell
# 新机器第一次：安装 Rust + 写镜像配置（VS Build Tools 需自行安装，脚本会检测）
powershell -ExecutionPolicy Bypass -File tools\setup.ps1

# 编译 client → installer，运行 Rust 与共享网页回归测试
powershell -ExecutionPolicy Bypass -File tools\build.ps1

# 打包绿色版 zip + 复制安装包到 dist/
powershell -ExecutionPolicy Bypass -File tools\dist.ps1
```

详见 [tools/README.md](tools/README.md)。

### 手动构建

```powershell
# 加载环境（MSVC + Rust + 镜像），注意开头的点
. .\tools\env.ps1

# 客户端
cargo build --release --manifest-path client\Cargo.toml
# 产物：client/target/release/oss-radar.exe

# 安装包（通过 include_bytes! 内嵌客户端 exe，必须先编客户端）
cargo build --release --manifest-path installer\Cargo.toml
# 产物：installer/target/release/oss-radar-setup.exe
```

### 网页版

`web/index.html` 是单文件，没有依赖，直接用浏览器打开，或部署到任意静态托管。

客户端顶部的地球按钮“浏览器打开”会在默认浏览器中打开当前内嵌网页版，并把客户端已保存的 GitHub / Gitee 令牌单向带入。网页端修改不会回写客户端；交接的令牌仅在当前页面内存中使用，不写入 localStorage。关闭或刷新页面后，请从客户端再次打开。

交接通过仅监听 `127.0.0.1` 的随机端口和随机入口完成，不把令牌写进导出文件或打开的 URL；响应禁止缓存，成功传送一次后关闭入口，未使用的入口在 90 秒后过期。不要分享交接地址；该机制不防御已经能读取本机进程内存的恶意软件。浏览器中的 API 请求仍受平台 CORS 和网络策略限制，并非借用客户端网络代理。

标题栏图标和启动时隐藏子进程的变更需重新编译客户端。执行 `tools/build.ps1` 成功后再执行 `tools/dist.ps1`，安装新的分发包；仅修改 HTML 不会更新已安装 EXE。

## 目录结构

```
oss-radar/
├── client/              桌面客户端（Rust + tao/wry + WebView2，共用 web/index.html）
│   ├── src/
│   │   ├── main.rs      界面、状态、README 渲染、说明弹窗、自检
│   │   ├── net.rs       GitHub / Gitee API、搜索、详情、README 拉取
│   │   └── store.rs     令牌 AES-256-GCM 加密存取
│   ├── assets/          图标（编译期嵌入 exe）
│   ├── md_sample.md     --mdtest 自检样例
│   └── build.rs         winres 嵌入图标与版本信息
├── installer/           安装向导（Rust + eframe/egui）
│   ├── src/main.rs      安装 / 卸载 / 快捷方式 / 注册表
│   └── assets/          快捷方式文件名（GBK 字节）、卸载脚本模板
├── web/
│   └── index.html       单文件网页版
├── tools/               打包环境脚本（setup / env / build / dist）
├── docs/
│   ├── ARCHITECTURE.md  架构、数据流、主题机制、自检参数
│   └── CONTRIBUTING.md  贡献指南（含 AI 协作约定）
├── AI_GUIDE.md          给 AI 助手的项目速览
├── assets/              README 用截图
└── LICENSE
```

## 给 AI 助手

这个项目欢迎 AI 协作开发。开始前请先读 [AI_GUIDE.md](AI_GUIDE.md)，里面有：

- 三个子项目的边界和依赖关系
- 界面「必须与网页版一致」的约束和对照方法
- 编译命令、自检参数、截图验证流程
- 已踩过的坑（egui 0.38 API、资源编译器、字体字形等）

详细架构见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)，贡献流程见 [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md)。

## 技术栈

- 桌面端：Rust + tao/wry（WebView2 渲染，共享网页界面）、ureq 2（HTTP）、aes-gcm（令牌加密）、winres（图标嵌入）
- 网页版：原生 HTML / CSS / JS，内联 marked 18.0.12（MIT）；无运行时 CDN 依赖
- 安装器：Rust + eframe，快捷方式与注册表通过 PowerShell / reg 完成

## 已知限制

- Gitee 搜索接口强制要求令牌，不配置只能浏览不能搜（GitHub 不受影响）
- 两边搜索索引都只收录公开项目，私有仓库不会出现
- Gitee 不支持 Topic 筛选，语言筛选只对 GitHub 生效
- README 中的图片不会在客户端内加载（避免外链追踪），视频以链接卡片形式提供，点击用浏览器打开
- 桌面端目前仅支持 Windows

## License

[MIT](LICENSE)
