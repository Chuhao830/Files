Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
}
"@

function Shot($name) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $bmp.Save("$env:GITHUB_WORKSPACE\$name")
  $g.Dispose(); $bmp.Dispose()
}

Get-Process explorer -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -eq 'sample' } | ForEach-Object { $_.CloseMainWindow() | Out-Null }
Start-Sleep -Seconds 1
$shell = New-Object -ComObject Shell.Application
$shell.Open("C:\probe\sample")
Start-Sleep -Seconds 4
$win = $shell.Windows() | Where-Object { $_.LocationURL -like "*probe/sample*" } | Select-Object -First 1
if (-not $win) { throw "window not found" }
$h = [IntPtr]$win.HWND
[Win]::ShowWindow($h, 3) | Out-Null   # maximize
Start-Sleep -Milliseconds 800
[Win]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 800

$keys = @(@("^+1", "xlarge"), @("^+2", "large"), @("^+3", "medium"), @("^+4", "small"), @("^+6", "details"), @("^+7", "tiles"), @("^+8", "content"))
foreach ($k in $keys) {
  [Win]::SetForegroundWindow($h) | Out-Null
  Start-Sleep -Milliseconds 500
  [System.Windows.Forms.SendKeys]::SendWait($k[0])
  Start-Sleep -Milliseconds 2000
  Shot "explorer_view_$($k[1]).png"
}
Write-Output "views done"