//! Read-only preflight until the user explicitly approves closing target processes.

use std::path::Path;

fn decision(success: bool, stdout: &[u8]) -> Result<bool, String> {
    if !success {
        return Err("检测或关闭运行中的程序失败；未开始写入安装文件，请手动退出后重试。".into());
    }
    match std::str::from_utf8(stdout).ok().map(str::trim) {
        Some("READY") => Ok(true),
        Some("CANCELLED") => Ok(false),
        _ => Err("无法确认程序运行状态；未开始写入安装文件。".into()),
    }
}

pub fn prepare(exe: &Path) -> Result<bool, String> {
    let out = crate::hidden("powershell.exe")
        .args(["-NoProfile", "-STA", "-NonInteractive", "-Command",
            include_str!("preflight.ps1")])
        // Keep user-supplied paths out of PowerShell source (quotes, $, Unicode).
        .env("OSS_RADAR_INSTALL_EXE", exe)
        .output()
        .map_err(|e| format!("无法检测程序运行状态，未开始安装：{e}"))?;
    decision(out.status.success(), &out.stdout).map_err(|message| {
        let detail = String::from_utf8_lossy(&out.stderr);
        if detail.trim().is_empty() { message }
        else { format!("{message}\n{}", detail.trim()) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_success_allows_installation() {
        assert_eq!(decision(true, b"READY\r\n"), Ok(true));
        assert_eq!(decision(true, b"CANCELLED\r\n"), Ok(false));
        for output in [b"".as_slice(), b"True", b"READY\nwarning", b"\xff"] {
            assert!(decision(true, output).is_err());
        }
        assert!(decision(false, b"READY").is_err());
        assert!(decision(false, b"CANCELLED").is_err());
    }

    #[test]
    fn script_scopes_consent_to_held_target_processes_and_fails_closed() {
        let script = include_str!("preflight.ps1");
        assert!(script.contains("GetProcessesByName($name)"));
        assert!(script.contains("$process.MainModule.FileName"));
        assert!(script.contains("[System.StringComparison]::OrdinalIgnoreCase"));
        assert!(!script.contains("MainWindowHandle"));
        assert!(!script.contains("taskkill"));
        assert!(!script.contains("Stop-Process"));
        assert!(script.find("$null = $process.Handle").unwrap()
            < script.find("MessageBox]::Show").unwrap());
        assert!(script.contains("$target`r`nPID: $ids"));
        assert!(script.contains("MessageBoxDefaultButton]::Button2"));
        assert!(script.find("WriteLine('CANCELLED')").unwrap()
            < script.find("$process.Kill()").unwrap());
        assert!(script.contains("foreach ($process in $running)"));
        assert!(script.contains("$process.WaitForExit(10000)"));
        assert!(script.find("if (@(Find-TargetProcesses).Count -gt 0)").unwrap()
            < script.find("WriteLine('READY')").unwrap());
        assert!(script.contains("$ErrorActionPreference = 'Stop'"));
        assert!(script.contains("exit 1"));
        assert!(!script.contains("Out-File"));
        assert!(!script.contains("Set-Content"));
    }

    #[test]
    fn installation_gate_precedes_any_writes_and_has_no_name_based_kill() {
        let main = include_str!("main.rs");
        let install = main.split("fn install(").nth(1).unwrap()
            .split("fn uninstall_cmd(").next().unwrap();
        assert!(install.find("preflight::prepare(&exe)?").unwrap()
            < install.find("std::fs::create_dir_all").unwrap());
        assert!(install.contains("return Ok(None)"));
        assert!(!install.contains("taskkill"));
        let quiet = main.split("if std::env::args().any(|a| a == \"--install-quiet\")")
            .nth(1).unwrap().split("#[cfg(windows)]").next().unwrap();
        assert!(quiet.contains("if let Ok(Some(p))"));
    }
}
