$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
$apps = [System.Collections.Generic.List[object]]::new()
try {
  foreach ($hive in @([Microsoft.Win32.RegistryHive]::CurrentUser, [Microsoft.Win32.RegistryHive]::LocalMachine)) {
    foreach ($view in @([Microsoft.Win32.RegistryView]::Registry64, [Microsoft.Win32.RegistryView]::Registry32)) {
      if ($view -eq [Microsoft.Win32.RegistryView]::Registry64 -and -not [Environment]::Is64BitOperatingSystem) { continue }
      $root = [Microsoft.Win32.RegistryKey]::OpenBaseKey($hive, $view)
      try {
        $uninstall = $root.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Uninstall', $false)
        if ($null -eq $uninstall) { continue }
        try {
          foreach ($name in $uninstall.GetSubKeyNames()) {
            $key = $uninstall.OpenSubKey($name, $false)
            if ($null -eq $key) { continue }
            try {
              $display = [string]$key.GetValue('DisplayName', '')
              if ([string]::IsNullOrWhiteSpace($display) -or $key.GetValue('SystemComponent', 0) -eq 1) { continue }
              $apps.Add([pscustomobject]@{
                id = "$hive/$view/$name"; name = $display
                version = [string]$key.GetValue('DisplayVersion', '')
                publisher = [string]$key.GetValue('Publisher', '')
                homepage = [string]$key.GetValue('URLInfoAbout', '')
                # A registry view is not proof of binary architecture. Preserve
                # explicit publisher metadata and install location separately.
                architecture = [string]$key.GetValue('DisplayArchitecture', '')
                registryView = [string]$view
                installLocation = [string]$key.GetValue('InstallLocation', '')
              })
            } finally { $key.Dispose() }
          }
        } finally { $uninstall.Dispose() }
      } finally { $root.Dispose() }
    }
  }
  ConvertTo-Json -InputObject @($apps.ToArray() | Sort-Object name, id) -Depth 4 -Compress
} catch { [Console]::Error.WriteLine('读取已安装应用失败：' + $_.Exception.Message); exit 1 }
