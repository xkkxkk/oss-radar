> 共享网页客户端迁移说明：默认入口已改为 `client/src/desktop.rs`（tao/wry/WebView2），直接编译嵌入 `web/index.html`。`client/src/legacy.rs` 和下文 egui 客户端细节仅为历史参考，不再参与默认构建。安装器仍使用 egui。新验证入口为 `cargo test --manifest-path client/Cargo.toml` 与 `npm --prefix tests ci && npm --prefix tests test`；旧 `--shot` / `--mdtest` 不再可用。WebView2 不随包内置，缺失时链接到 https://go.microsoft.com/fwlink/p/?LinkId=2124703 。

# 架构说明

本文档描述桌面客户端（`client/`）的内部结构，以及三个子项目之间的关系。网页版（`web/`）是独立的单文件实现，不依赖客户端代码，但两者**界面必须保持一致**——这是本项目最重要的约束，详见 [AI_GUIDE.md](../AI_GUIDE.md)。

## 子项目关系

```
client/target/release/oss-radar.exe
        │
        │  include_bytes!（编译期内嵌）
        ▼
installer/target/release/oss-radar-setup.exe   ← 这就是分发的「安装包」

web/index.html                                  ← 独立，零依赖
```

- **client**：主程序，可以独立运行（绿色版就是它的 exe + 空 `data/` 目录）
- **installer**：把 client 的 exe 塞进自己的二进制里，运行时释放到用户选的目录，创建快捷方式和卸载入口
- **web**：网页版，功能与 client 对等，令牌存 localStorage

安装器的 `Cargo.toml` 里 `include_bytes!("../../client/target/release/oss-radar.exe")` 是相对路径，所以**仓库目录名不能随便改**，或者同步修改这个路径。

## 客户端模块划分

### `main.rs`（约 3300 行）

按职责从上到下大致分为：

| 区域 | 内容 |
|---|---|
| 开头 ~500 行 | README 渲染：`md_view`、`md_table`、`inline_spans`、`build_layout_job`、`video_block`、`is_html_tag` |
| ~510 ~ 570 | 颜色常量 `c_bg()` … `c_danger()`，与网页版 CSS 变量一一对应 |
| ~570 ~ 850 | 字体安装、主题、通用控件（`brand`、`btn`、`btn_primary`、`pf_badge`、`tip`、`chip`、`lang_color`） |
| ~852 ~ 2060 | `struct App` 及其方法：状态、搜索流程、`update`、`top_bar`、`filter_bar`、`results_panel`、`drawer`、`settings_window`、`preview_body` |
| ~2060 ~ 2760 | 抽屉与卡片用的小部件：`tab_pill`、`stat_pill`、`section_title`、`info_grid`、`card`、图标绘制 |
| ~2765 ~ 3090 | `write_bmp`（截图自检）、`help_window`（使用说明弹窗） |
| ~3090 ~ 末尾 | 自检：`selftest`、`md_headless`、`mdtest`、`app_icon`、`main` |

### `net.rs`

纯函数式的网络层，不持有状态，全部由 `App` 通过 `std::thread::spawn` 调用，结果经 `mpsc::Sender<Msg>` 回传。

```
Platform { GitHub, Gitee }
SortKey   { Stars, Forks, Updated }
Filters   { lang, topic, min_stars, max_updated_days, sort, page_size, exclude_archived, exclude_fork }
Repo      列表项
Preview   详情 + README 原文

gh_search(filters, token, page) -> Result<(Vec<Repo>, bool), String>   // bool = has_more
gt_search(filters, token, page) -> Result<(Vec<Repo>, bool), String>
fetch_preview(platform, full_name, token) -> Result<Preview, String>
verify_token(platform, token) -> Result<String, String>
```

Gitee 的 API 与 GitHub 差异较大（排序参数、分页方式、字段名），`gt_search` 内部做了归一化。Gitee 的搜索接口强制要求令牌，`gt_search` 在无令牌时返回明确的错误文案。

### `store.rs`

令牌存储。密钥 = SHA-256(机器指纹 ‖ 本地随机盐)，随机盐存在 `data/` 下。令牌用 AES-256-GCM 加密后写 `data/tokens.bin`。

```
data_dir()        -> 程序所在目录/data
save_tokens() / load_tokens() / clear_tokens()
is_first_run()    -> data/ 不存在时返回 true（用于首次自动弹说明）
save_prefs() / load_prefs()   -> 界面偏好（窗口大小、每页数量等）
```

**安全模型**：加密只是防止令牌明文落盘。能读到 `data/` 目录的人通常也能运行程序，所以这不是对抗本地攻击者的方案，而是避免误分享目录时泄露令牌。

## 状态与数据流

```
用户输入 → App.start_search()
              ├─ pending = (true, true)
              ├─ search_id += 1          ← 用于丢弃过期响应
              ├─ thread: net::gh_search ─┐
              └─ thread: net::gt_search ─┤
                                      ▼
                            mpsc::Sender<Msg>
                                      │
App.drain(ctx)  ← 每帧读取
   MsgKind::Search { id, platform, result, has_more }
      ├─ id != search_id → 丢弃
      ├─ 追加到 items，去重（platform + full_name）
      ├─ sort_items()
      └─ pending.[platform] = false

   MsgKind::Prev { id, result }
      └─ preview = Some(result); preview_loading = false

   MsgKind::Verify { platform, result }
      └─ verify_res[platform] = Some(result)
```

「增量渲染」的实现就是：两个平台各自独立回传，谁先回来谁先把结果塞进 `items`，界面下一帧就能看到。

## 主题机制

`apply_theme(ctx)` 在 `App::new` 里调用一次，做三件事：

1. `Visuals::dark()` 作为底，然后逐个字段覆盖成项目配色
2. **同时写入 Light 主题**：`ctx.style_of(Theme::Light)` 也刷成同一套——eframe 启动时会按系统深浅色选主题，如果只设 Dark，系统是浅色时控件会变白底（已踩坑）
3. `ctx.set_theme(Theme::Dark)` 强制使用深色

颜色常量 `c_*()` 与网页版 `:root` 变量严格对应：

| Rust | CSS | 值 |
|---|---|---|
| `c_bg()` | `--bg` | `#080b11` |
| `c_panel()` | `--panel` | `#111725` |
| `c_panel2()` | `--panel-2` | `#161e2e` |
| `c_line()` | `--line` | `#232d42` |
| `c_line_soft()` | `--line-soft` | `#1b2434` |
| `c_text()` | `--text` | `#e8eefb` |
| `c_muted()` | `--muted` | `#8a99b3` |
| `c_dim()` | `--dim` | `#65758f` |
| `c_accent()` | `--accent` | `#6392ff` |
| `c_accent2()` | `--accent-2` | `#35d6a4` |

## README 渲染

`md_view(ui, text)` 是一个逐行状态机，不是完整的 Markdown 解析器。支持：

- 标题 `#` ~ `####`（h1/h2 带下划线，对齐网页 `.readme h1/h2`）
- 无序 / 有序列表
- 代码块 ` ``` ` / `~~~`
- 引用 `>`
- 分隔线 `---`
- 表格（连续 `|` 行收集成块，`egui::Grid` 分列，单元格描边）
- 行内代码（`inline_spans` 切片 → `LayoutJob` 带 `background`）
- 链接（只保留文字）、图片（整行跳过）
- `<video>` / `<source>` / `.mp4|.webm|.mov|.gifv` → 可点击的视频卡片
- HTML 实体解码；`is_html_tag` 用白名单判断，避免吞掉 `<name>` 这类普通文本

改这块代码后务必跑 `--mdtest`（见下文）。

## 自检参数

程序支持几个无头/半无头自检模式，**改完界面后一定要用它们验证**：

| 参数 | 作用 |
|---|---|
| `--shot=<path.bmp>` | 启动后第 4 帧截屏到指定路径，然后退出 |
| `--shot=... --help` | 打开说明弹窗后截屏 |
| `--shot=... --shot-md` | 打开抽屉，注入 `md_sample.md` 渲染 README 后截屏（离线） |
| `--shot=... --shot-live` | 打开抽屉，**真实拉取** `rtk-ai/rtk` 的详情，加载完成后截屏 |
| `--mdtest` | 无头跑一遍 README 渲染，把结果和检查项写到 `mdtest.txt` |
| `--selftest` | 无头跑一次 GitHub 搜索，验证网络层 |

`--shot-live` 是必须的：有些布局问题只在「骨架屏 → 真实数据」的切换过程中出现，离线注入数据的 `--shot-md` 发现不了。

截图输出是 BMP（避免引入图片编码依赖），用 `ffmpeg -i x.bmp x.png` 转 PNG 后查看。

## 安装器

`installer/src/main.rs` 约 1100 行，单文件。流程：

```
Ready → Run → Ok
   │       │      └─ 「立即运行」/「关闭」
   │       └─ 后台线程：释放 exe → 写卸载脚本 → 创建快捷方式 → 写注册表 Uninstall
   └─ 校验目录可写、显示所需空间

静默参数：--install-quiet / --uninstall-quiet（结果写 %TEMP%\oss_radar_install_result.txt）
```

快捷方式通过 PowerShell `WScript.Shell` COM 创建（`CREATE_NO_WINDOW` 避免黑窗）。卸载脚本是纯 ASCII 的 `.cmd`，中文文件名以 GBK 字节存在 `assets/*.bin` 里，避免编码问题。图标通过 `winres` 在编译期嵌入 exe（`build.rs` + `assets/icon.ico`），否则快捷方式和任务栏都显示白方块。

## 网页版

`web/index.html` 单文件约 1700 行，结构：

- `<style>` 前 300 行是 CSS 变量与组件样式，**这是桌面端配色的唯一基准**
- 之后是 HTML 骨架（topbar / filters / results / drawer / help-modal）
- `<script>` 实现 API 调用、渲染、增量上屏、说明弹窗

改桌面端界面时，流程应该是：打开 `web/index.html` 对照 → 在 CSS 里找对应类 → 在 `main.rs` 里找对应函数 → 改 → `--shot` 截图对比。
