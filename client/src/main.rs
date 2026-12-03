#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod instance;
#[cfg(windows)]
fn main() { desktop::run(); }
#[cfg(not(windows))]
fn main() { eprintln!("开源项目雷达桌面客户端仅支持 Windows；其他系统可打开 web/index.html。"); }
