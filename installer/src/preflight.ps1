# Embedded in the installer; passed through -Command, never written to a temp file.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
$held = New-Object 'System.Collections.Generic.List[System.Diagnostics.Process]'
try {
    $target = [System.IO.Path]::GetFullPath($env:OSS_RADAR_INSTALL_EXE)
    $name = [System.IO.Path]::GetFileNameWithoutExtension($target)

    function Find-TargetProcesses {
        # No window/title filter: tray-only instances are running instances too.
        foreach ($process in [System.Diagnostics.Process]::GetProcessesByName($name)) {
            $held.Add($process)
            # Retain the OS handle before inspecting identity or asking for consent.
            # Kill/WaitForExit use this same Process object, not a reusable PID lookup.
            $null = $process.Handle
            if ($process.HasExited) { continue }
            $path = $process.MainModule.FileName
            if ([string]::IsNullOrWhiteSpace($path)) {
                throw '无法确定同名进程的路径，已停止安装。'
            }
            if ([string]::Equals([System.IO.Path]::GetFullPath($path), $target,
                    [System.StringComparison]::OrdinalIgnoreCase)) {
                $process
            }
        }
    }

    $running = @(Find-TargetProcesses)
    if ($running.Count -gt 0) {
        Add-Type -AssemblyName System.Windows.Forms
        $ids = ($running | ForEach-Object { $_.Id }) -join ', '
        $message = "发现雷达应用正在使用（包括托盘后台运行）。是否现在安装？`r`n`r`n" +
            "选择「是」将强制结束以下程序的已列出实例，未保存的内容可能丢失，然后继续安装：`r`n" +
            "$target`r`nPID: $ids`r`n`r`n选择「否」取消本次安装，不结束程序、不写入安装文件。"
        $answer = [System.Windows.Forms.MessageBox]::Show($message, '确认现在安装',
            [System.Windows.Forms.MessageBoxButtons]::YesNo,
            [System.Windows.Forms.MessageBoxIcon]::Warning,
            [System.Windows.Forms.MessageBoxDefaultButton]::Button2)
        if ($answer -ne [System.Windows.Forms.DialogResult]::Yes) {
            [Console]::WriteLine('CANCELLED')
            exit 0
        }
        foreach ($process in $running) {
            if (-not $process.HasExited) { $process.Kill() }
            if (-not $process.WaitForExit(10000)) {
                throw '程序未能退出，已停止安装，请手动退出后重试。'
            }
        }
    }
    # Never terminate new instances that were not included in the confirmation.
    if (@(Find-TargetProcesses).Count -gt 0) {
        throw '检测到程序仍在运行或重新启动，已停止安装，请重试。'
    }
    [Console]::WriteLine('READY')
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 1
} finally {
    foreach ($process in $held) { $process.Dispose() }
}
