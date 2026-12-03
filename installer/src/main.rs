#![windows_subsystem = "windows"]

mod installation;
mod preflight;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use eframe::egui;

const APP: &[u8] = include_bytes!("../../client/target/release/oss-radar.exe");
// GBK 编码的中文片段（cmd 默认按 936 解析，拼进纯 ASCII 脚本里才不会乱码）
const EXE_GBK: &[u8] = include_bytes!("../assets/exe_name.bin");
const LNK_GBK: &[u8] = include_bytes!("../assets/lnk_name.bin");
const APP_NAME: &str = "开源项目雷达";
const VER: &str = "1.0.0";
const TITLE: &str = "开源项目雷达 安装程序";
const NO_WINDOW: u32 = 0x0800_0000;

// ---------------- 配色（QQ 安装器那种浅色） ----------------
fn c_bg() -> egui::Color32 {
    egui::Color32::from_rgb(0xff, 0xff, 0xff)
}
fn c_text() -> egui::Color32 {
    egui::Color32::from_rgb(0x1b, 0x1e, 0x24)
}
fn c_sub() -> egui::Color32 {
    egui::Color32::from_rgb(0x7a, 0x82, 0x8d)
}
fn c_weak() -> egui::Color32 {
    egui::Color32::from_rgb(0xa8, 0xaf, 0xb9)
}
fn c_line() -> egui::Color32 {
    egui::Color32::from_rgb(0xe6, 0xe9, 0xef)
}
fn c_field() -> egui::Color32 {
    egui::Color32::from_rgb(0xf7, 0xf8, 0xfa)
}
fn c_accent() -> egui::Color32 {
    egui::Color32::from_rgb(0x2b, 0x7c, 0xff)
}
fn c_accent_dark() -> egui::Color32 {
    egui::Color32::from_rgb(0x1f, 0x6c, 0xef)
}
fn c_ok() -> egui::Color32 {
    egui::Color32::from_rgb(0x18, 0xb1, 0x78)
}
fn c_err() -> egui::Color32 {
    egui::Color32::from_rgb(0xe0, 0x45, 0x45)
}
fn rgba(c: egui::Color32, a: u8) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

fn hidden(prog: &str) -> Command {
    let mut c = Command::new(prog);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(NO_WINDOW);
    }
    c
}

fn log(line: &str) {
    let path = std::env::temp_dir().join("oss_radar_setup.log");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{line}");
    }
}

// ---------------- 安装 / 卸载 ----------------
enum Ev {
    Step(f32, String),
    Done(PathBuf),
    Cancelled,
    Err(String),
}

fn default_dir() -> PathBuf {
    match std::env::var("LOCALAPPDATA") {
        Ok(b) => PathBuf::from(b).join("Programs").join("OssRadar"),
        Err(_) => PathBuf::from(r"C:\Program Files\OssRadar"),
    }
}

fn installed_dir() -> Option<PathBuf> {
    // Read once at startup. Explicit UTF-8 preserves Chinese and spaced paths.
    let registered = hidden("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command",
            "[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false); $ErrorActionPreference = 'Stop'; try { $p = Get-ItemPropertyValue -LiteralPath 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\OssRadar' -Name InstallLocation; [Console]::Write($p) } catch { exit 1 }"])
        .output().ok().filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .filter(|s| !s.is_empty()).map(PathBuf::from);
    installation::find_existing(registered, &default_dir())
}

fn install(tx: &Sender<Ev>, dir: &Path, desktop: bool) -> Result<Option<PathBuf>, String> {
    let dir = dir.to_path_buf();
    let exe = dir.join(format!("{}.exe", APP_NAME));

    let _ = tx.send(Ev::Step(0.0, "正在检查运行中的程序，请留意确认窗口…".into()));
    if !preflight::prepare(&exe)? {
        return Ok(None);
    }

    let _ = tx.send(Ev::Step(0.03, "正在准备安装目录…".into()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建目录失败：{e}"))?;
    std::fs::create_dir_all(dir.join("data")).map_err(|e| format!("创建目录失败：{e}"))?;

    let _ = tx.send(Ev::Step(0.10, "正在写入程序文件…".into()));
    {
        let mut f = std::fs::File::create(&exe).map_err(|e| format!("写入程序失败：{e}"))?;
        let total = APP.len().max(1);
        let chunk = 192 * 1024;
        let mut off = 0usize;
        while off < total {
            let end = (off + chunk).min(total);
            f.write_all(&APP[off..end])
                .map_err(|e| format!("写入程序失败：{e}"))?;
            off = end;
            let pct = 0.10 + 0.68 * (off as f32 / total as f32);
            let _ = tx.send(Ev::Step(
                pct,
                format!("正在写入程序文件… {}%", off * 100 / total),
            ));
        }
        f.flush().map_err(|e| format!("写入程序失败：{e}"))?;
    }

    std::fs::write(dir.join("marked-LICENSE.md"), include_bytes!("../../web/vendor/marked-LICENSE.md"))
        .map_err(|e| format!("写入第三方许可证失败：{e}"))?;
    std::fs::write(dir.join("WebView2安装说明.txt"), "需要 Microsoft Edge WebView2 Runtime，本安装包不内置运行时。\r\n缺失时下载并运行微软官方安装程序（自动匹配架构，需要联网）：\r\nhttps://go.microsoft.com/fwlink/p/?LinkId=2124703\r\n安装完成后重新打开客户端。\r\n")
        .map_err(|e| format!("写入运行时说明失败：{e}"))?;
    std::fs::write(dir.join("卸载.cmd"), uninstall_cmd())
        .map_err(|e| format!("写卸载脚本失败：{e}"))?;

    let _ = tx.send(Ev::Step(0.84, "正在创建快捷方式…".into()));
    if let Err(e) = make_shortcuts(&dir, &exe, desktop) {
        log(&format!("shortcut: {e}"));
    }

    let _ = tx.send(Ev::Step(0.94, "正在完成安装…".into()));
    register(&dir, &exe);

    let _ = tx.send(Ev::Step(1.0, "安装完成".into()));
    Ok(Some(dir))
}

/// 卸载脚本：只有中文文件名用 GBK 字节拼进去，路径全靠 %~dp0，避免编码问题
fn uninstall_cmd() -> Vec<u8> {
    let mut s: Vec<u8> = Vec::new();
    s.extend_from_slice(b"@echo off\r\ntaskkill /f /im \"");
    s.extend_from_slice(EXE_GBK);
    s.extend_from_slice(b"\" >nul 2>&1\r\ndel \"%USERPROFILE%\\Desktop\\");
    s.extend_from_slice(LNK_GBK);
    s.extend_from_slice(b"\" >nul 2>&1\r\ndel \"%APPDATA%\\Microsoft\\Windows\\Start Menu\\Programs\\");
    s.extend_from_slice(LNK_GBK);
    s.extend_from_slice(b"\" >nul 2>&1\r\n");
    s.extend_from_slice(b"reg delete \"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\OssRadar\" /f >nul 2>&1\r\n");
    s.extend_from_slice(b"timeout /t 1 >nul 2>&1\r\ncd /d \"%~dp0..\"\r\nrmdir /s /q \"%~dp0.\"\r\n");
    s
}

fn uninstall(tx: &Sender<Ev>) -> Result<(), String> {
    let dir = default_dir();
    let _ = tx.send(Ev::Step(0.08, "正在关闭运行中的程序…".into()));
    let _ = hidden("taskkill")
        .args(["/F", "/IM", &format!("{}.exe", APP_NAME)])
        .output();
    std::thread::sleep(Duration::from_millis(450));

    let _ = tx.send(Ev::Step(0.40, "正在删除快捷方式…".into()));
    if let Ok(home) = std::env::var("USERPROFILE") {
        let _ = std::fs::remove_file(
            Path::new(&home)
                .join("Desktop")
                .join(format!("{APP_NAME}.lnk")),
        );
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let _ = std::fs::remove_file(
            Path::new(&appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join(format!("{APP_NAME}.lnk")),
        );
    }

    let _ = tx.send(Ev::Step(0.62, "正在清理注册表…".into()));
    let _ = hidden("reg")
        .args([
            "delete",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\OssRadar",
            "/f",
        ])
        .output();

    let _ = tx.send(Ev::Step(0.80, "正在删除程序文件…".into()));
    std::thread::sleep(Duration::from_millis(250));
    let r = std::fs::remove_dir_all(&dir);
    let _ = tx.send(Ev::Step(1.0, "卸载完成".into()));
    match r {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("删除目录失败：{e}")),
    }
}

fn make_shortcuts(dir: &Path, exe: &Path, desktop: bool) -> Result<(), String> {
    let desk_part = if desktop {
        format!(
            "$desk = [Environment]::GetFolderPath('Desktop')\n\
             $lnk = $ws.CreateShortcut((Join-Path $desk '{name}.lnk'))\n\
             $lnk.TargetPath = $target\n\
             $lnk.WorkingDirectory = $work\n\
             $lnk.IconLocation = $target\n\
             $lnk.Description = '{name}'\n\
             $lnk.Save()\n",
            name = APP_NAME
        )
    } else {
        String::new()
    };
    let ps = format!(
        "$ErrorActionPreference='SilentlyContinue'\n\
         $ws = New-Object -ComObject WScript.Shell\n\
         $target = '{exe}'\n\
         $work = '{dir}'\n\
         {desk}\
         $menu = [Environment]::GetFolderPath('Programs')\n\
         $lnk2 = $ws.CreateShortcut((Join-Path $menu '{name}.lnk'))\n\
         $lnk2.TargetPath = $target\n\
         $lnk2.WorkingDirectory = $work\n\
         $lnk2.IconLocation = $target\n\
         $lnk2.Description = '{name}'\n\
         $lnk2.Save()\n",
        exe = exe.display(),
        dir = dir.display(),
        desk = desk_part,
        name = APP_NAME
    );
    let tmp = std::env::temp_dir().join("oss_radar_shortcut.ps1");
    std::fs::write(&tmp, format!("\u{FEFF}{}", ps)).map_err(|e| format!("写脚本失败：{e}"))?;
    let out = hidden("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&tmp)
        .output()
        .map_err(|e| format!("调用 PowerShell 失败：{e}"))?;
    let _ = std::fs::remove_file(&tmp);
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(())
}

fn register(dir: &Path, exe: &Path) {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\OssRadar";
    let uninst = dir.join("卸载.cmd");
    let loc = dir.display().to_string();
    let icon = exe.display().to_string();
    let un = uninst.display().to_string();
    let items: [(&str, &str); 6] = [
        ("DisplayName", APP_NAME),
        ("DisplayVersion", VER),
        ("Publisher", "本地应用"),
        ("InstallLocation", &loc),
        ("DisplayIcon", &icon),
        ("UninstallString", &un),
    ];
    for (k, v) in items {
        let _ = hidden("reg")
            .args(["add", key, "/v", k, "/t", "REG_SZ", "/d", v, "/f"])
            .output();
    }
    for k in ["NoModify", "NoRepair"] {
        let _ = hidden("reg")
            .args(["add", key, "/v", k, "/t", "REG_DWORD", "/d", "1", "/f"])
            .output();
    }
    let size = (APP.len() / 1024).to_string();
    let _ = hidden("reg")
        .args(["add", key, "/v", "EstimatedSize", "/t", "REG_DWORD", "/d", &size, "/f"])
        .output();
}

/// 原生「选择文件夹」对话框（借 PowerShell 的 WinForms，窗口隐藏）
fn pick_folder(current: &str) -> Option<String> {
    let out_file = std::env::temp_dir().join("oss_radar_pick.txt");
    let _ = std::fs::remove_file(&out_file);
    let ps = format!(
        "Add-Type -AssemblyName System.Windows.Forms\n\
         $d = New-Object System.Windows.Forms.FolderBrowserDialog\n\
         $d.Description = '选择安装位置'\n\
         $d.ShowNewFolderButton = $true\n\
         $d.SelectedPath = '{cur}'\n\
         if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{\n\
           [System.IO.File]::WriteAllText('{out}', $d.SelectedPath)\n\
         }}\n",
        cur = current.replace('\'', "''"),
        out = out_file.display()
    );
    let tmp = std::env::temp_dir().join("oss_radar_pick.ps1");
    if std::fs::write(&tmp, format!("\u{FEFF}{}", ps)).is_err() {
        return None;
    }
    let _ = hidden("powershell")
        .args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&tmp)
        .status();
    let _ = std::fs::remove_file(&tmp);
    let r = std::fs::read_to_string(&out_file).ok();
    let _ = std::fs::remove_file(&out_file);
    r.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

// ---------------- 界面 ----------------
#[derive(PartialEq, Clone, Copy)]
enum Phase {
    Ready,
    Run,
    Ok,
    Bad,
}

struct Setup {
    phase: Phase,
    existing_dir: Option<PathBuf>,
    updating: bool,
    dir: String,
    desktop: bool,
    launch: bool,
    pct: f32,
    detail: String,
    rx: Option<Receiver<Ev>>,
    close_at: Option<f64>,
    opened: bool,
    shot: Option<PathBuf>,
    frames: u32,
    shot_run: bool,
    picking: bool,
    centered: bool,
}

impl Setup {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx);
        let existing_dir = installed_dir();
        let mut s = Setup {
            phase: Phase::Ready,
            dir: existing_dir.clone().unwrap_or_else(default_dir).display().to_string(),
            updating: existing_dir.is_some(),
            existing_dir,
            desktop: true,
            launch: true,
            pct: 0.0,
            detail: String::new(),
            rx: None,
            close_at: None,
            opened: false,
            shot: std::env::args().find_map(|a| a.strip_prefix("--shot=").map(PathBuf::from)),
            frames: 0,
            shot_run: std::env::args().any(|a| a == "--shot-run")
                || std::env::args().any(|a| a == "--shot-ok"),
            picking: false,
            centered: false,
        };
        if std::env::args().any(|a| a == "--shot-ok") {
            // 用于自检「已完成」界面
            s.phase = Phase::Ok;
            s.pct = 1.0;
            s.detail = "已安装到默认目录".to_string();
        } else if s.shot_run {
            s.start();
        }
        s
    }

    fn start(&mut self) {
        if self.phase == Phase::Run {
            return;
        }
        let dir = PathBuf::from(self.dir.trim());
        if dir.as_os_str().is_empty() {
            self.phase = Phase::Bad;
            self.detail = "请先选择安装目录".to_string();
            return;
        }
        self.updating = installation::installed_in(&dir);
        self.phase = Phase::Run;
        self.pct = 0.0;
        self.detail = if self.updating { "正在覆盖更新…" } else { "正在安装…" }.to_string();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let desktop = self.desktop;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            match install(&tx, &dir, desktop) {
                Ok(Some(p)) => {
                    let _ = tx.send(Ev::Done(p));
                }
                Ok(None) => {
                    let _ = tx.send(Ev::Cancelled);
                }
                Err(e) => {
                    let _ = tx.send(Ev::Err(e));
                }
            }
        });
    }

    fn pump(&mut self) {
        let mut end: Option<Ev> = None;
        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    Ev::Step(p, t) => {
                        self.pct = self.pct.max(p);
                        self.detail = t;
                    }
                    other => {
                        end = Some(other);
                        break;
                    }
                }
            }
        }
        if let Some(ev) = end {
            match ev {
                Ev::Done(dir) => {
                    self.phase = Phase::Ok;
                    self.pct = 1.0;
                    self.detail = format!("已安装到 {}", dir.display());
                    if self.launch {
                        self.open_app();
                        self.close_at = None;
                    }
                }
                Ev::Cancelled => {
                    self.phase = Phase::Ready;
                    self.pct = 0.0;
                    self.detail.clear();
                    self.rx = None;
                }
                Ev::Err(e) => {
                    self.phase = Phase::Bad;
                    self.detail = e;
                }
                _ => {}
            }
        }
    }

    fn open_app(&mut self) {
        if self.opened {
            return;
        }
        let dir = PathBuf::from(self.dir.trim());
        let exe = dir.join(format!("{}.exe", APP_NAME));
        if Command::new(exe).current_dir(dir).spawn().is_ok() {
            self.opened = true;
        }
    }
}

impl eframe::App for Setup {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.pump();

        // 窗口第一次跑起来就摆到屏幕正中
        if !self.centered {
            if let Some(cmd) = egui::ViewportCommand::center_on_screen(&ctx) {
                ctx.send_viewport_cmd(cmd);
                self.centered = true;
            }
        }
        // 雷达是动态的，保持刷新（安装中刷得更勤一点）
        ctx.request_repaint_after(Duration::from_millis(if self.phase == Phase::Run {
            40
        } else {
            33
        }));

        // 自检截图
        if let Some(p) = self.shot.clone() {
            self.frames += 1;
            let target = if self.shot_run { 6 } else { 3 };
            if self.frames == target {
                ctx.request_screenshot(move |img| {
                    let _ = write_bmp(&p, &img);
                });
                ctx.request_repaint_after(Duration::from_millis(150));
            } else if self.frames > target {
                if p.exists() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                ctx.request_repaint_after(Duration::from_millis(100));
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        let full = ui.max_rect();
        ui.painter().rect_filled(full, egui::CornerRadius::ZERO, c_bg());

        let inner = full.shrink2(egui::vec2(26.0, 20.0));
        let mut inner_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        let ui = &mut inner_ui;

        // ---- 头部：左边产品与状态，右边雷达动效 ----
        let radar_size = 152.0;
        let left_w = ui.available_width() - radar_size - 16.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, radar_size),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 11.0;
                        let (logo, _) =
                            ui.allocate_exact_size(egui::vec2(42.0, 42.0), egui::Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(logo, egui::CornerRadius::same(10), c_accent());
                        p.text(
                            logo.center(),
                            egui::Align2::CENTER_CENTER,
                            "O",
                            egui::FontId::proportional(21.0),
                            egui::Color32::WHITE,
                        );
                        ui.vertical(|ui| {
                            ui.add_space(2.0);
                            ui.label(
                                egui::RichText::new(APP_NAME).size(17.0).strong().color(c_text()),
                            );
                            ui.add_space(1.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "版本 {}   ·   {:.1} MB   ·   GitHub + Gitee 双源",
                                    VER,
                                    APP.len() as f32 / 1024.0 / 1024.0
                                ))
                                .size(11.0)
                                .color(c_sub()),
                            );
                        });
                    });

                    ui.add_space(16.0);
                    let (title, tcolor, sub) = match self.phase {
                        Phase::Ready => (
                            if installation::installed_in(Path::new(self.dir.trim())) {
                                "已安装，可覆盖更新".to_string()
                            } else if self.existing_dir.is_some() {
                                "检测到已有安装".to_string()
                            } else {
                                "准备安装".to_string()
                            },
                            c_text(),
                            if installation::installed_in(Path::new(self.dir.trim())) {
                                "将替换此目录的程序文件，保留已保存的令牌和设置；请先退出客户端。".to_string()
                            } else if let Some(dir) = &self.existing_dir {
                                format!("原安装位置：{}。当前选择了其他目录，将另行安装并更新快捷方式；原目录不会自动删除。", dir.display())
                            } else {
                                "选好安装位置，点「立即安装」就行。".to_string()
                            },
                        ),
                        Phase::Run => (
                            (if self.updating { "正在覆盖更新" } else { "正在安装" }).to_string(),
                            c_text(),
                            if self.detail.is_empty() {
                                "正在处理…".to_string()
                            } else {
                                self.detail.clone()
                            },
                        ),
                        Phase::Ok => ((if self.updating { "更新完成" } else { "安装完成" }).to_string(), c_ok(), self.detail.clone()),
                        Phase::Bad => ("安装失败".to_string(), c_err(), self.detail.clone()),
                    };
                    ui.label(egui::RichText::new(title).size(15.5).strong().color(tcolor));
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(egui::RichText::new(sub).size(11.5).color(c_sub())).wrap(),
                    );
                },
            );
            ui.add_space(16.0);
            radar(ui, now, self.phase == Phase::Run, radar_size);
        });

        ui.add_space(14.0);
        let y = ui.cursor().top();
        ui.painter()
            .hline(full.x_range(), y, egui::Stroke::new(1.0, c_line()));
        ui.add_space(16.0);

        // ---- 安装位置 ----
        let editable = self.phase == Phase::Ready || self.phase == Phase::Bad;
        ui.label(egui::RichText::new("安装位置").size(11.5).color(c_sub()));
        ui.add_space(6.0);

        let row_w = ui.available_width();
        let btn_w = 72.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let field_w = row_w - btn_w * 2.0 - 16.0;
            egui::Frame::new()
                .fill(c_field())
                .stroke(egui::Stroke::new(1.0, c_line()))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin {
                    left: 12,
                    right: 12,
                    top: 9,
                    bottom: 9,
                })
                .show(ui, |ui| {
                    ui.set_width(field_w - 24.0);
                    let te = egui::TextEdit::singleline(&mut self.dir)
                        .frame(egui::Frame::NONE)
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::ZERO)
                        .font(egui::FontId::proportional(12.5))
                        .text_color(if editable { c_text() } else { c_sub() });
                    ui.add_enabled(editable, te);
                });

            if ui
                .add_enabled(
                    editable,
                    egui::Button::new(egui::RichText::new("更改…").size(12.0).color(c_text()))
                        .fill(c_field())
                        .stroke(egui::Stroke::new(1.0, c_line()))
                        .corner_radius(egui::CornerRadius::same(8))
                        .min_size(egui::vec2(btn_w, 34.0)),
                )
                .clicked()
            {
                self.picking = true;
            }
            if ui
                .add_enabled(
                    editable,
                    egui::Button::new(egui::RichText::new("默认").size(12.0).color(c_sub()))
                        .fill(c_field())
                        .stroke(egui::Stroke::new(1.0, c_line()))
                        .corner_radius(egui::CornerRadius::same(8))
                        .min_size(egui::vec2(btn_w, 34.0)),
                )
                .clicked()
            {
                self.dir = default_dir().display().to_string();
            }
        });

        if self.picking {
            self.picking = false;
            if let Some(d) = pick_folder(&self.dir) {
                self.dir = d;
            }
            self.phase = Phase::Ready;
        }

        ui.add_space(7.0);
        ui.label(
            egui::RichText::new(format!(
                "需要约 {:.1} MB 空间，装在当前用户目录，不会要管理员权限。",
                APP.len() as f32 / 1024.0 / 1024.0 + 0.4
            ))
            .size(10.5)
            .color(c_weak()),
        );

        ui.add_space(16.0);

        // ---- 进度条 ----
        let pct = self.pct.clamp(0.0, 1.0);
        let (bar, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width() - 50.0, 8.0),
            egui::Sense::hover(),
        );
        let p = ui.painter();
        p.rect_filled(
            bar,
            egui::CornerRadius::same(4),
            egui::Color32::from_rgb(0xef, 0xf2, 0xf7),
        );
        if pct > 0.0 {
            let w = (bar.width() * pct).max(8.0);
            let fill = egui::Rect::from_min_size(bar.min, egui::vec2(w, 8.0));
            p.rect_filled(
                fill,
                egui::CornerRadius::same(4),
                if self.phase == Phase::Ok { c_ok() } else { c_accent() },
            );
        }
        p.text(
            egui::pos2(bar.right() + 13.0, bar.center().y),
            egui::Align2::LEFT_CENTER,
            format!("{:.0}%", pct * 100.0),
            egui::FontId::proportional(12.0),
            if self.phase == Phase::Ok { c_ok() } else { c_sub() },
        );

        // ---- 平台动态提示 ----
        ui.add_space(9.0);
        let (hint, hint_col) = if self.phase == Phase::Run {
            ("安装过程不联网，令牌以后加密存在程序的 data 目录里。".to_string(), c_sub())
        } else {
            let idx = ((now / 3.1) as usize) % HINTS.len();
            (HINTS[idx].to_string(), c_weak())
        };
        ui.label(egui::RichText::new(hint).size(10.5).color(hint_col));

        // ---- 底部操作：左复选框 / 右按钮，按钮右缘与「默认」按钮对齐 ----
        let bottom_y = full.bottom() - 20.0 - 40.0;
        ui.add_space((bottom_y - ui.cursor().top()).max(0.0));
        let row_w = ui.available_width();
        let row_h = 40.0;
        let (row_rect, _) = ui.allocate_exact_size(egui::vec2(row_w, row_h), egui::Sense::hover());
        // 左侧复选框
        {
            let mut left = ui.new_child(egui::UiBuilder::new().max_rect(row_rect));
            left.vertical(|ui| {
                ui.checkbox(
                    &mut self.desktop,
                    egui::RichText::new("创建桌面快捷方式").size(11.5).color(c_sub()),
                );
                ui.add_space(2.0);
                ui.checkbox(
                    &mut self.launch,
                    egui::RichText::new("安装完成后运行").size(11.5).color(c_sub()),
                );
            });
        }
        // 右侧按钮：贴行右缘
        {
            let mut right = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(row_rect)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            let ui = &mut right;
            match self.phase {
                Phase::Ready | Phase::Bad => {
                    if primary(ui, if installation::installed_in(Path::new(self.dir.trim())) { "覆盖更新" } else { "立即安装" }, 128.0, 40.0).clicked() {
                        self.start();
                    }
                }
                Phase::Run => {
                    let _ = primary_disabled(ui, "正在安装…", 128.0, 40.0);
                }
                Phase::Ok => {
                    if primary(ui, "立即运行", 116.0, 40.0).clicked() {
                        self.open_app();
                    }
                    ui.add_space(8.0);
                    if ghost(ui, "关闭", 76.0, 40.0).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if self.launch && self.close_at.is_none() {
                        self.close_at = Some(now + 1.8);
                    }
                }
            }
        }

        if let Some(t) = self.close_at {
            if now >= t {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

const HINTS: [&str; 4] = [
    "GitHub 六千多万仓库 · 实时同搜",
    "Gitee 本土开源 · 同一个关键词一起查",
    "两边同时发请求，谁先回来谁先上屏",
    "按 Star、更新时间和语言筛，结果打来源标签",
];

/// 雷达动效：扫描扇形 + 被扫到的仓库点，右下角挂 GitHub / Gitee 平台标
fn radar(ui: &mut egui::Ui, t: f64, running: bool, size: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let c = rect.center();
    let r = size * 0.45;
    let p = ui.painter();

    // 外围柔光，白底上不至于太生硬
    p.circle_filled(c, r * 1.13, rgba(egui::Color32::from_rgb(0x2b, 0x7c, 0xff), 10));
    p.circle_filled(c, r * 1.06, rgba(egui::Color32::from_rgb(0x2b, 0x7c, 0xff), 18));

    // 底盘
    p.circle_filled(c, r, egui::Color32::from_rgb(0x0b, 0x12, 0x1f));
    p.circle_stroke(
        c,
        r,
        egui::Stroke::new(1.0, rgba(egui::Color32::from_rgb(0x2b, 0x7c, 0xff), 110)),
    );
    for k in [0.35f32, 0.63, 0.86] {
        p.circle_stroke(c, r * k, egui::Stroke::new(1.0, rgba(egui::Color32::WHITE, 12)));
    }
    p.line_segment(
        [
            egui::pos2(c.x - r, c.y),
            egui::pos2(c.x + r, c.y),
        ],
        egui::Stroke::new(1.0, rgba(egui::Color32::WHITE, 8)),
    );
    p.line_segment(
        [
            egui::pos2(c.x, c.y - r),
            egui::pos2(c.x, c.y + r),
        ],
        egui::Stroke::new(1.0, rgba(egui::Color32::WHITE, 8)),
    );

    // 扫描扇形（一层层叠出拖尾）
    let speed = if running { 3.1 } else { 1.35 };
    let ang = (t * speed) as f32 % std::f32::consts::TAU;
    let span = 1.15f32;
    let cyan = egui::Color32::from_rgb(0x35, 0xd6, 0xa4);
    for i in 0..20 {
        let a0 = ang - span * (i as f32 / 20.0);
        let a1 = ang - span * ((i + 1) as f32 / 20.0);
        let alpha = (2.0 + 26.0 * (1.0 - i as f32 / 20.0)) as u8;
        p.add(egui::Shape::convex_polygon(
            vec![
                c,
                egui::pos2(c.x + r * a0.cos(), c.y + r * a0.sin()),
                egui::pos2(c.x + r * a1.cos(), c.y + r * a1.sin()),
            ],
            rgba(cyan, alpha),
            egui::Stroke::NONE,
        ));
    }
    p.line_segment(
        [c, egui::pos2(c.x + r * ang.cos(), c.y + r * ang.sin())],
        egui::Stroke::new(1.4, rgba(cyan, 190)),
    );

    // 扫描到的仓库点
    const PTS: [(f32, f32); 10] = [
        (0.55, 0.5),
        (0.82, 1.85),
        (0.38, 2.55),
        (0.95, 3.35),
        (0.52, 4.05),
        (0.74, 4.95),
        (0.30, 5.55),
        (0.88, 0.95),
        (0.62, 3.05),
        (0.44, 1.25),
    ];
    for (rr, aa) in PTS {
        let pos = egui::pos2(c.x + r * rr * aa.cos(), c.y + r * rr * aa.sin());
        let mut d = (ang - aa) % std::f32::consts::TAU;
        if d < 0.0 {
            d += std::f32::consts::TAU;
        }
        let glow = if d < 0.30 {
            1.0
        } else if d < 1.9 {
            (1.0 - (d - 0.30) / 1.6).max(0.0) * 0.9
        } else {
            0.0
        };
        if glow > 0.05 {
            p.circle_filled(pos, 5.5, rgba(cyan, (46.0 * glow) as u8));
        }
        p.circle_filled(
            pos,
            2.1,
            rgba(
                egui::Color32::WHITE,
                (46.0 + 190.0 * glow) as u8,
            ),
        );
    }
    p.circle_filled(c, 3.0, c_accent());
    p.circle_stroke(c, 6.5, egui::Stroke::new(1.0, rgba(c_accent(), 120)));

    // 平台角标：贴在圆盘内部的左上 / 右下
    pill(
        p,
        egui::pos2(c.x - r * 0.74, c.y - r * 0.74),
        egui::Align2::LEFT_TOP,
        "GitHub",
        egui::Color32::from_rgb(0x9a, 0xba, 0xff),
    );
    pill(
        p,
        egui::pos2(c.x + r * 0.74, c.y + r * 0.74),
        egui::Align2::RIGHT_BOTTOM,
        "Gitee",
        egui::Color32::from_rgb(0xff, 0x9e, 0xa0),
    );
}

/// 小胶囊标签，anchor 指定贴哪个角
fn pill(
    p: &egui::Painter,
    at: egui::Pos2,
    anchor: egui::Align2,
    text: &str,
    col: egui::Color32,
) {
    let font = egui::FontId::proportional(9.5);
    let w = 16.0 + text.chars().count() as f32 * 5.8;
    let h = 17.0;
    let min = egui::pos2(
        if anchor.x() == egui::Align::Max { at.x - w } else { at.x },
        if anchor.y() == egui::Align::Max { at.y - h } else { at.y },
    );
    let rect = egui::Rect::from_min_size(min, egui::vec2(w, h));
    p.rect_filled(rect, egui::CornerRadius::same(9), rgba(col, 30));
    p.rect_stroke(
        rect,
        egui::CornerRadius::same(9),
        egui::Stroke::new(1.0, rgba(col, 95)),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        font,
        rgba(col, 240),
    );
}

fn primary(ui: &mut egui::Ui, text: &str, w: f32, h: f32) -> egui::Response {
    ui.add(
        egui::Button::new(
            egui::RichText::new(text)
                .size(13.5)
                .strong()
                .color(egui::Color32::WHITE),
        )
        .fill(c_accent())
        .stroke(egui::Stroke::NONE)
        .corner_radius(egui::CornerRadius::same(8))
        .min_size(egui::vec2(w, h)),
    )
}

fn primary_disabled(ui: &mut egui::Ui, text: &str, w: f32, h: f32) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(text).size(13.5).color(egui::Color32::WHITE))
            .fill(rgba(c_accent(), 150))
            .stroke(egui::Stroke::NONE)
            .corner_radius(egui::CornerRadius::same(8))
            .min_size(egui::vec2(w, h)),
    )
}

fn ghost(ui: &mut egui::Ui, text: &str, w: f32, h: f32) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(text).size(12.5).color(c_sub()))
            .fill(egui::Color32::WHITE)
            .stroke(egui::Stroke::new(1.0, c_line()))
            .corner_radius(egui::CornerRadius::same(8))
            .min_size(egui::vec2(w, h)),
    )
}

/// 把渲染结果存成 24 位 BMP（自检截图用，不引入额外依赖）
fn write_bmp(path: &Path, img: &egui::ColorImage) -> std::io::Result<()> {
    let w = img.size()[0] as u32;
    let h = img.size()[1] as u32;
    let px = img.pixels();
    let row = ((w * 3 + 3) / 4 * 4) as usize;
    let pad = row - (w * 3) as usize;
    let mut data: Vec<u8> = Vec::with_capacity(row * h as usize);
    for y in (0..h as usize).rev() {
        for x in 0..w as usize {
            let c = px[y * w as usize + x];
            data.push(c.b());
            data.push(c.g());
            data.push(c.r());
        }
        for _ in 0..pad {
            data.push(0);
        }
    }
    let mut out: Vec<u8> = Vec::with_capacity(54 + data.len());
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + data.len()) as u32).to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    out.extend_from_slice(&data);
    std::fs::write(path, out)
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for c in [
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\msyh.ttf",
        "C:\\Windows\\Fonts\\Deng.ttf",
        "C:\\Windows\\Fonts\\simhei.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(c) {
            fonts.font_data.insert(
                "cjk".to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(fam).or_default().push("cjk".to_owned());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn apply_theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::light();
    v.override_text_color = Some(c_text());
    v.panel_fill = c_bg();
    v.window_fill = c_bg();
    v.extreme_bg_color = c_field();
    v.faint_bg_color = c_field();
    v.window_stroke = egui::Stroke::new(1.0, c_line());
    v.widgets.noninteractive.bg_fill = c_bg();
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, c_line());
    v.widgets.inactive.bg_fill = c_field();
    v.widgets.inactive.weak_bg_fill = c_field();
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, c_line());
    v.widgets.hovered.bg_fill = egui::Color32::from_rgb(0xf0, 0xf4, 0xff);
    v.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(0xf0, 0xf4, 0xff);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, c_accent());
    v.widgets.active.bg_fill = rgba(c_accent(), 40);
    v.widgets.active.weak_bg_fill = rgba(c_accent(), 40);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, c_accent());
    v.selection.bg_fill = rgba(c_accent(), 60);
    v.selection.stroke = egui::Stroke::new(1.0, c_accent());
    ctx.set_visuals(v);
}

mod dark_title {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attr: u32, val: *const u32, size: u32) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(cls: *const u16, title: *const u16) -> isize;
    }

    pub fn apply(title: &str) {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let h = FindWindowW(std::ptr::null(), wide.as_ptr());
            if h == 0 {
                return;
            }
            let on: u32 = 1;
            DwmSetWindowAttribute(h, 20, &on, 4);
            // 浅色标题栏：白底深字
            let caption: u32 = 0x00_ff_ff_ff;
            let text: u32 = 0x00_24_1e_1b;
            DwmSetWindowAttribute(h, 35, &caption, 4);
            DwmSetWindowAttribute(h, 36, &text, 4);
        }
    }
}

/// 安装器图标（任务栏/标题栏）：与主程序同款 64×64 渐变圆角方块 + 雷达弧
fn app_icon() -> egui::IconData {
    let n = 64usize;
    let mut rgba = vec![0u8; n * n * 4];
    let (ar, ag, ab) = (0x63u8, 0x92u8, 0xffu8);
    let (br, bg_, bb) = (0x35u8, 0xd6u8, 0xa4u8);
    let lerp = |t: f32, x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    let r = 14.0f32;
    let cx = n as f32 / 2.0 - 0.5;
    let cy = n as f32 / 2.0 - 0.5;
    for y in 0..n {
        for x in 0..n {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let qx = (px - cx).abs() - (n as f32 / 2.0 - r);
            let qy = (py - cy).abs() - (n as f32 / 2.0 - r);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let t = ((px + py) / (n as f32 * 2.0) - 0.25).clamp(0.0, 1.0);
            let mut cr = lerp(t, ar, br);
            let mut cg = lerp(t, ag, bg_);
            let mut cb = lerp(t, ab, bb);
            let dist = (px - cx).hypot(py - cy);
            let ang = (py - cy).atan2(px - cx);
            let in_sweep = ang > -2.6 && ang < 0.5;
            let on_ring = [17.0, 24.0].iter().any(|rr| (dist - rr).abs() < 1.6 && in_sweep);
            let on_center = dist < 4.5;
            let scan = (ang - 0.5).abs() < 0.05 && dist < 25.0;
            if on_ring || on_center || scan {
                cr = 0x05;
                cg = 0x12;
                cb = 0x1a;
            }
            let i = (y * n + x) * 4;
            rgba[i] = cr;
            rgba[i + 1] = cg;
            rgba[i + 2] = cb;
            rgba[i + 3] = (cover * 255.0) as u8;
        }
    }
    egui::IconData {
        width: n as u32,
        height: n as u32,
        rgba,
    }
}

fn main() -> eframe::Result {
    if std::env::args().any(|a| a == "--uninstall-quiet") {
        let (tx, _rx) = channel();
        let _ = uninstall(&tx);
        return Ok(());
    }
    if std::env::args().any(|a| a == "--install-quiet") {
        let (tx, _rx) = channel();
        // Even quiet installation requires explicit consent to close a running app.
        // Cancellation/detection failure must not write a result file either.
        if let Ok(Some(p)) = install(&tx, &default_dir(), true) {
            let _ = std::fs::write(
                std::env::temp_dir().join("oss_radar_install_result.txt"),
                format!("ok {}", p.display()),
            );
        } else {
            std::process::exit(1);
        }
        return Ok(());
    }
    #[cfg(windows)]
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(650));
        dark_title::apply(TITLE);
    });
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([620.0, 470.0])
            .with_min_inner_size([620.0, 470.0])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_title(TITLE)
            .with_icon(app_icon()),
        ..Default::default()
    };
    eframe::run_native(TITLE, opts, Box::new(|cc| Ok(Box::new(Setup::new(cc)))))
}
