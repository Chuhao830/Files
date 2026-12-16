Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win2 {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
}
"@
Set-ItemProperty 'HKCU:\Control Panel\Desktop' LogPixels 144 -Type DWord
Set-ItemProperty 'HKCU:\Control Panel\Desktop' Win8DpiScaling 1 -Type DWord
Set-ItemProperty 'HKCU:\Control Panel\Desktop\WindowMetrics' AppliedDPI 144 -Type DWord
Stop-Process -Name explorer -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 3
Start-Process explorer.exe
Start-Sleep -Seconds 8
$shell = New-Object -ComObject Shell.Application
$shell.Open("C:\probe\sample")
Start-Sleep -Seconds 5
$win = $shell.Windows() | Where-Object { $_.LocationURL -like "*probe/sample*" } | Select-Object -First 1
if ($win) {
  $h = [IntPtr]$win.HWND
  [Win2]::ShowWindow($h, 3) | Out-Null
  Start-Sleep -Milliseconds 800
  [Win2]::SetForegroundWindow($h) | Out-Null
  Start-Sleep -Milliseconds 800
  [System.Windows.Forms.SendKeys]::SendWait("^+3")
  Start-Sleep -Seconds 2
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $bmp.Save("$env:GITHUB_WORKSPACE\explorer_dpi150_medium.png")
  $g.Dispose(); $bmp.Dispose()
  [Win2]::SetForegroundWindow($h) | Out-Null
  Start-Sleep -Milliseconds 500
  [System.Windows.Forms.SendKeys]::SendWait("^+2")
  Start-Sleep -Seconds 2
  $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $bmp.Save("$env:GITHUB_WORKSPACE\explorer_dpi150_large.png")
  $g.Dispose(); $bmp.Dispose()
} else { Write-Output "dpi window not found" }
Write-Output "dpi done"
# restore 100%
Set-ItemProperty 'HKCU:\Control Panel\Desktop' LogPixels 96 -Type DWord
Set-ItemProperty 'HKCU:\Control Panel\Desktop' Win8DpiScaling 0 -Type DWord
Set-ItemProperty 'HKCU:\Control Panel\Desktop\WindowMetrics' AppliedDPI 96 -Type DWord