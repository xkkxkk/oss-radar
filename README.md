# 开源项目雷达（oss-radar）

一个关键词，同时搜 GitHub 和 Gitee。结果合并去重后按 Star / Fork / 更新时间排序，右侧抽屉直接看 README。
**同一份界面**跑两种形态：浏览器里打开的单文件网页版，和把同一份 HTML 嵌进 WebView2 的 Windows 客户端。

![主界面](assets/screenshot-main.png)

## 功能

- **双平台同搜**：GitHub 与 Gitee 并发请求，谁先回谁先上屏，列表末尾用骨架占位，不阻塞界面
- **结果标注**：每条结果带 GitHub / Gitee 来源徽标，另有「超热门」「本周活跃」「GVP」「已归档」状态徽标；页签可切「全部 / GitHub / Gitee」，每个页签带条数
- **六字段筛选**：编程语言、Topic 标签（仅 GitHub）、Star 数量、最近更新、排序方式（Star / Fork / 最近更新 / 默认）、每页数量（每平台 20–100）
- **排除项**：一键排除「已归档 / 外包项目」与「Fork 复刻」，支持「重置条件」
- **按名称找**：临时清掉语言、Star、更新时间等条件，只按关键词搜
- **仓库详情抽屉**：README 内嵌渲染，支持标题、列表、表格、代码块、引用、行内代码、`iframe` 视频与**外链图片**；抽屉可拖拽调宽，也支持方向键微调
- **直达仓库**：粘贴 `owner/repo` 或仓库网址直接打开详情，不用先搜列表
- **我的收藏**：本地收藏仓库，不改动对方的 Star
- **消息中心**：桌面端检查已关联应用的发行版，有新版本时进消息列表，带未读角标与任务栏提醒

![详情抽屉](assets/screenshot-drawer.png)

## 应用更新工作区（桌面端）

顶栏铃铛进入「应用工作区」，左侧四个分区：

| 分区 | 作用 |
|---|---|
| 消息 | 已关联应用的新版本通知，可按全部 / 未读筛选，批量标为已读 / 未读 / 删除，需要时下载发行版附件 |
| 已关联应用 | 查看已确认关联的应用、当前版本、对应的 GitHub / Gitee 仓库，可解除关联 |
| 发现与关联 | 扫描本机已安装的应用，匹配候选仓库，由你逐条确认 |
| 后台设置 | 后台驻留与提醒：开启后每 6 小时检查正式发行版，不设开机启动，右键托盘可退出 |

![应用更新工作区](assets/screenshot-updates.png)

设计上刻意保守，几条边界写在界面上也写在这里：

- **扫描默认离线**：读取本机安装登记（注册表卸载项）来识别应用，不上传、不联网
- **联网匹配要你勾选**：只有勾选「允许联网匹配」后，才会把**未匹配应用的名称**逐个发到 GitHub / Gitee 查询，结果只在本次运行内缓存 24 小时
- **候选不是认证**：候选仓库是按名称相似度给出的建议，不是官方认证；来源核对通过也不代表二进制签名已验证
- **确认前不检查**：只有你确认关联的应用才会进入发行版检查；程序不会自动下载或自动安装
- **上限**：最多关联 20 个应用，消息最多 10000 条
- **版本判定**：两边都能解析成数字版本才比较大小；无法比较的（如 `nightly-7`）标成「版本格式不同，请核对是否需要更新」，不会谎报为新版本
- **下载两步走**：先预览（列出资产、架构、体积、摘要），确认后才开始；队列最多同时下载两项，可取消、可重试，**下载完不会自动安装**
- **下载限制**：附件只允许 GitHub / Gitee 官方发布域名，逐跳校验重定向目标，拒绝私有地址，单文件上限 4 GiB

## 两种形态

| | 网页版 | Windows 客户端 |
|---|---|---|
| 入口 | 浏览器打开 `web/index.html` | `开源项目雷达.exe`（安装版 / 绿色版） |
| 界面 | `web/index.html` | **同一份** `web/index.html`，编译期内嵌，用自定义协议加载 |
| 网络 | 浏览器直连 API，受 CORS 与浏览器策略限制 | 全部请求经本地桥接发出，不受 CORS 限制 |
| 令牌 | 浏览器 localStorage | 程序目录 `data/`，AES-256-GCM 加密，密钥绑定本机 |
| 收藏 / 设置 | localStorage | 程序目录 `data/library.json`、`prefs.json` |
| 应用更新、附件下载、托盘后台 | 无 | 有 |
| 适合 | 临时查一下、非 Windows 设备 | 长期使用、令牌不进浏览器 |

客户端不是「照着网页版重画一遍」，而是把同一份 HTML 塞进 WebView2——所以两边永远不会跑偏，改界面只改 `web/index.html`。

## 下载与安装

到 [Releases](https://github.com/xkkxkk/oss-radar/releases) 下载：

- **`oss-radar-setup-1.0.0.exe`**（安装包，约 5.9 MB）：安装向导可选目录、建桌面快捷方式与开始菜单项，自带卸载程序；检测到已安装时变成「覆盖更新」，保留原令牌与设置
- **`oss-radar-portable-1.0.0.zip`**（绿色版，约 1.1 MB）：解压即用，不写注册表，数据放在解压目录的 `data/`

> Windows 10 / 11，需要 [Microsoft Edge WebView2 Runtime](https://go.microsoft.com/fwlink/p/?LinkId=2124703)。Win11 与较新的 Win10 一般已自带；缺失时客户端会弹框引导下载，装完重开即可。

### 使用

1. 首次打开自动弹出「使用说明与注意事项」，看完点「知道了」
2. 打开「设置 → 平台与令牌 → 管理令牌」，填 GitHub / Gitee 令牌（GitHub 不填也能搜，有速率限制；**Gitee 不填搜不到**）
3. 输入关键词回车，或点「同搜两边」

令牌获取：

- GitHub：Settings → Developer settings → Personal access tokens，勾 `public_repo` 即可
- Gitee：设置 → 私人令牌，勾 `projects` 即可

![使用说明](assets/screenshot-help.png)

![安装向导](assets/screenshot-installer.png)

## 从源码构建

### 环境

- Rust 1.80+（项目在 1.100 上验证）
- Visual Studio Build Tools（MSVC + Windows SDK），`winres` 嵌图标、`windows-sys` 调系统接口都要它
- Node.js（只用于跑 `tests/` 下的网页回归测试，可选）
- 国内网络建议走镜像，`tools/` 脚本默认清华源

### 一键脚本（推荐）

```powershell
# 首次：装 Rust、写镜像配置（VS Build Tools 需自行安装，脚本会检测）
powershell -ExecutionPolicy Bypass -File tools\setup.ps1

# 编 client → installer，跑 Rust 测试与共享网页回归测试
powershell -ExecutionPolicy Bypass -File tools\build.ps1

# 打绿色版 zip，把安装包一起放进 dist/
powershell -ExecutionPolicy Bypass -File tools\dist.ps1
```

详见 [tools/README.md](tools/README.md)。

### 手动构建

```powershell
# 加载环境（MSVC + Rust + 镜像），注意开头的点
. .\tools\env.ps1

# 客户端（会把 web/index.html 编进去）
cargo build --release --manifest-path client\Cargo.toml
# 产物：client/target/release/oss-radar.exe

# 安装包（include_bytes! 内嵌上面的 exe，必须先编客户端）
cargo build --release --manifest-path installer\Cargo.toml
# 产物：installer/target/release/oss-radar-setup.exe
```

### 测试

```powershell
cargo test --manifest-path client\Cargo.toml   # Rust：存储、下载白名单、发行版判定、候选发现、单实例

cd tests
npm install
npm test                                       # 网页：设置、收藏、消息、抽屉、滚动、动效等回归
```

`web/index.html` 是单文件、零外部依赖，直接用浏览器打开就能用；也可以丢到任意静态托管上。客户端里点「浏览器打开」会在默认浏览器打开同一份页面，并**单向**带入已保存的令牌：令牌只在当前页面内存里用，不写 localStorage，关掉页面就没了。

## 目录结构

```
oss-radar/
├── client/                     Windows 客户端（Rust + tao/wry + WebView2）
│   ├── src/
│   │   ├── main.rs             启动壳
│   │   ├── desktop.rs          创建窗口、注册自定义协议、IPC 注入、托盘与后台调度
│   │   ├── bridge.rs           命令分发、GitHub / Gitee 请求转发、参数校验
│   │   ├── store.rs            令牌加密存储、prefs / library 落盘
│   │   ├── library.rs          已关联应用、版本比对、发行版合并
│   │   ├── discovery.rs        已安装应用 → 候选仓库的匹配与缓存
│   │   ├── releases.rs         发行版接口
│   │   ├── notifications.rs    消息批量操作
│   │   ├── downloads.rs        附件下载：域名白名单、体积上限、文件名清理
│   │   ├── settings.rs         更新中心设置项的默认值与校验
│   │   ├── browser.rs          「浏览器打开」的令牌交接
│   │   ├── instance.rs         单实例锁
│   │   ├── tray.rs             托盘图标与通知
│   │   ├── installed_apps.ps1  只读扫描安装登记（编译期内嵌）
│   │   ├── legacy.rs           旧 egui 界面归档（未参与编译）
│   │   └── net.rs              旧版网络层，仅被 legacy.rs 引用（未参与编译）
│   ├── tests/                  Rust 集成测试
│   └── build.rs                winres 嵌图标与版本信息
├── installer/                  安装向导（Rust + eframe/egui）
│   ├── src/
│   │   ├── main.rs             安装 / 卸载 / 快捷方式 / 注册表
│   │   ├── preflight.rs        安装前检查（进程占用、权限）
│   │   ├── preflight.ps1       检查脚本
│   │   └── installation.rs     已安装位置探测
│   └── assets/                 快捷方式名称（GBK 字节）、卸载脚本模板
├── web/
│   ├── index.html              唯一界面：网页版直接打开，客户端内嵌同一份
│   └── vendor/                 第三方组件许可证（内联 marked 18）
├── tests/                      网页端回归测试（jsdom + node）
├── tools/                      打包环境脚本（setup / env / build / dist）
├── docs/
│   ├── ARCHITECTURE.md         架构与数据流
│   └── CONTRIBUTING.md         贡献指南
├── AI_GUIDE.md                 给 AI 助手的项目速览
├── assets/                     README 截图
└── LICENSE
```

## 数据与隐私

客户端所有本地数据都在**程序目录的 `data/`**（绿色版与安装版一致，卸载时删除）：

| 文件 | 内容 |
|---|---|
| `salt.bin` / `tokens.bin` | 令牌密文与盐，AES-256-GCM，密钥掺入本机 MachineGuid |
| `prefs.json` | 界面偏好（搜索条件、动效等），写入前会拒绝任何形如 token / password 的字段 |
| `library.json` | 收藏、已关联应用、消息、后台开关 |

- 除 GitHub / Gitee 域名与扫描安装登记外，程序不访问其他地址；附件下载逐跳校验域名白名单
- 应用扫描只读取本机安装登记，默认不联网；联网匹配必须手动勾选，且只发送应用名称
- WebView2 使用独立的用户数据目录，不与日常浏览器共享 Cookie 或缓存
- 客户端内页面 CSP 为 `connect-src 'none'`：页面自身无法直连任何地址，所有网络都必须经过本地桥接

## 给 AI 助手

本项目欢迎 AI 协作。动手前先读 [AI_GUIDE.md](AI_GUIDE.md)，里面写了子项目边界、改界面只改 `web/index.html` 的约束、构建与测试命令、以及踩过的坑。架构细节见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)，提交规范见 [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md)。

## 技术栈

- 客户端：Rust + `tao` / `wry`（WebView2 渲染共享网页）、`ureq` 2（HTTP）、`aes-gcm` + `sha2`（令牌加密）、`serde_json`（IPC 协议）、`windows-sys`（窗口图标、托盘、ShellExecute）、`winres`（图标与版本信息）
- 网页版：原生 HTML / CSS / JS 单文件，内联 `marked` 18（MIT），无运行时 CDN 依赖
- 安装器：Rust + `eframe` / `egui`，快捷方式与注册表通过 PowerShell / reg 完成

## 已知限制

- Gitee 搜索接口强制要求令牌，不配置只能浏览不能搜（GitHub 不受影响）
- Gitee 不认 `language:` / `topic:` / `stars:>` 这类原生语法，发过去会被剔除；语言、Star、更新时间只能在取回的前 100 条里本地二次筛选，所以结果通常少于 GitHub
- Gitee 没有 Topic 筛选，Topic 只对 GitHub 生效
- 两边索引都只收公开项目，私有仓库不会出现
- README 里个别站点禁止 `iframe` 嵌入，视频会降级为链接卡片，点开用浏览器看
- 应用更新只跟踪**正式发行版**（跳过 draft 与 prerelease）
- 桌面端目前仅支持 Windows；网页版本身跨平台

## License

[MIT](LICENSE)
