# Captures Windows Explorer and Files v1.2.95 side by side in List view on a
# folder of 160 short-named files (T001.xlsx .. T160.xlsx), on a GitHub-hosted
# Windows runner: 1024x740 window, 100% DPI, Explorer compact view on.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Name LManyNative -Namespace Win32 -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int X, int Y, int W, int H, bool bRepaint);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
'@
[Win32.LManyNative]::SetProcessDPIAware() | Out-Null

$root = 'C:\cmplist'
$sample = 'C:\cmplist\short'
$out = 'C:\cmplist\out'
$raw = 'C:\cmplist\out\raw'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $sample, $raw -Force | Out-Null
$logPath = Join-Path $out 'capture.log'
function Log([string]$msg) {
  $line = "[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $msg
  Write-Host $line
  Add-Content -LiteralPath $logPath -Value $line -Encoding UTF8
}
$winW = 1024
$winH = 740
function Save-Region([string]$Path) {
  $bmp = New-Object System.Drawing.Bitmap $winW, $winH
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  try {
    $g.CopyFromScreen(0, 0, 0, 0, (New-Object System.Drawing.Size $winW, $winH))
    $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
  } finally {
    $g.Dispose(); $bmp.Dispose()
  }
}

# 160 short-named files in one flat folder.
$when = [datetime]'2026-12-30T13:09:00'
1..160 | ForEach-Object {
  $p = Join-Path $sample ('T{0:D3}.xlsx' -f $_)
  [IO.File]::WriteAllBytes($p, (New-Object byte[] 2048))
  (Get-Item -LiteralPath $p).LastWriteTime = $when
}
Log "sample ready: $((Get-ChildItem -LiteralPath $sample -File).Count) files"

# ---------------------------------------------------------------- Explorer (List, compact)
$adv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
Set-ItemProperty -Path $adv -Name UseCompactMode -Value 1 -Type DWord
Set-ItemProperty -Path $adv -Name HideFileExt -Value 0 -Type DWord
Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 2
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
Start-Sleep -Seconds 3
Log "UseCompactMode=$((Get-ItemProperty -Path $adv -Name UseCompactMode).UseCompactMode)"

$shell = New-Object -ComObject Shell.Application
$shell.Open($sample)
$ew = $null
for ($i = 0; $i -lt 40 -and -not $ew; $i++) {
  $ew = $shell.Windows() | Where-Object { $_.LocationURL -like '*cmplist/short*' } | Select-Object -First 1
  if (-not $ew) { Start-Sleep -Milliseconds 500 }
}
if (-not $ew) { throw 'Explorer window not found' }
$eh = [IntPtr]$ew.HWND
[Win32.LManyNative]::SetForegroundWindow($eh) | Out-Null
[Win32.LManyNative]::MoveWindow($eh, 0, 0, $winW, $winH, $true) | Out-Null
try { $ew.Document.CurrentViewMode = 3 } catch { Log "explorer list mode: $_" }
[Win32.LManyNative]::SetCursorPos(512, 762) | Out-Null
Start-Sleep -Seconds 3
$expShot = Join-Path $raw 'explorer-list-many.png'
Save-Region $expShot
Log "explorer list: $((Get-Item $expShot).Length) bytes"
try { $ew.Quit() } catch {}
Start-Sleep -Seconds 1

# ---------------------------------------------------------------- Files v1.2.95 (List)
$pkgZip = 'C:\cmplist\pkg.zip'
Invoke-WebRequest -Uri 'https://github.com/Chuhao830/Files/releases/download/v1.2.95/files-win-Portable.zip' -OutFile $pkgZip -UseBasicParsing
Expand-Archive -Path $pkgZip -DestinationPath 'C:\cmplist\files' -Force
$filesExe = 'C:\cmplist\files\current\files.exe'
if (-not (Test-Path $filesExe)) { throw "Files binary missing: $filesExe" }
Log "Files release unpacked"

$configDir = 'C:\cmplist\config-list'
New-Item -ItemType Directory -Path $configDir -Force | Out-Null
@(
  'default_view = "list"',
  'default_grid_size = 2',
  'default_row_size = 2',
  'default_spacing = 2',
  'tile_name_lines = 2',
  'card_fact_type = true',
  'card_fact_size = true',
  'card_fact_date = true',
  'card_fact_folder = false',
  'explorer_defaults_version = 3',
  'compact_items = true',
  'square_corners = true',
  'single_click = "never"'
) | Set-Content -Path "$configDir\settings.toml" -Encoding UTF8

$viewPrefs = @(1..8 | ForEach-Object { [pscustomobject]@{ text_px = 12; weight = 0 } })
$layout = [ordered]@{
  view = 4
  view_kind = 2
  sort = 'Name'
  desc = $false
  dirs_first = $true
  files_first = $false
  row_size = 2
  grid_size = 2
  spacing = 2
  group = 0
  then = @()
  view_prefs = $viewPrefs
  geometry_version = 1
}
$layoutMap = [ordered]@{ $sample.ToLower() = $layout }
Set-Content -Path "$configDir\folder-layouts.json" -Value ($layoutMap | ConvertTo-Json -Depth 10) -Encoding UTF8

Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 700
$env:RUSTYFILES_CONFIG_DIR = $configDir
Start-Process -FilePath $filesExe -ArgumentList $sample -WorkingDirectory (Split-Path $filesExe) | Out-Null
$fw = $null
for ($i = 0; $i -lt 50 -and -not $fw; $i++) {
  Start-Sleep -Milliseconds 400
  $fw = Get-Process Files -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
}
if (-not $fw) {
  $flog = Join-Path $configDir 'files.log'
  if (Test-Path $flog) { Log (Get-Content $flog -Tail 40 | Out-String) }
  throw 'Files window not found for List'
}
Start-Sleep -Seconds 2
[Win32.LManyNative]::MoveWindow($fw.MainWindowHandle, 0, 0, $winW, $winH, $true) | Out-Null
[Win32.LManyNative]::SetForegroundWindow($fw.MainWindowHandle) | Out-Null
[Win32.LManyNative]::SetCursorPos(512, 762) | Out-Null
Start-Sleep -Seconds 3
$filesShot = Join-Path $raw 'files-list-many.png'
Save-Region $filesShot
Log "files list: $((Get-Item $filesShot).Length) bytes"
Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

# ---------------------------------------------------------------- compose
$headerH = 44
$labelH = 36
$W = $winW * 2
$H = $headerH + $labelH + $winH
$bmp = New-Object System.Drawing.Bitmap $W, $H
$g = [System.Drawing.Graphics]::FromImage($bmp)
try {
  $g.Clear([System.Drawing.Color]::FromArgb(243, 243, 243))
  $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::ClearTypeGridFit
  $fontHeader = New-Object System.Drawing.Font('Segoe UI', 15, [System.Drawing.FontStyle]::Bold)
  $fontLabel = New-Object System.Drawing.Font('Segoe UI', 11, [System.Drawing.FontStyle]::Bold)
  $white = [System.Drawing.Brushes]::White
  $dark = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(32, 32, 32))
  $bar = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(225, 228, 232))
  $ink = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(25, 25, 25))
  $sf = New-Object System.Drawing.StringFormat
  $sf.Alignment = [System.Drawing.StringAlignment]::Center
  $sf.LineAlignment = [System.Drawing.StringAlignment]::Center
  $sfLeft = New-Object System.Drawing.StringFormat
  $sfLeft.LineAlignment = [System.Drawing.StringAlignment]::Center
  $g.FillRectangle($dark, 0, 0, $W, $headerH)
  $g.DrawString('Windows Explorer', $fontHeader, $white, (New-Object System.Drawing.RectangleF 0, 0, $winW, $headerH), $sf)
  $g.DrawString('Files v1.2.95', $fontHeader, $white, (New-Object System.Drawing.RectangleF $winW, 0, $winW, $headerH), $sf)
  $g.FillRectangle($bar, 0, $headerH, $W, $labelH)
  $labelW = $W - 28
  $g.DrawString('List view — 160 files (T001.xlsx … T160.xlsx), compact view, window 1024×740', $fontLabel, $ink, (New-Object System.Drawing.RectangleF 14, $headerH, $labelW, $labelH), $sfLeft)
  $imgY = $headerH + $labelH
  $imgL = [System.Drawing.Image]::FromFile($expShot)
  $imgR = [System.Drawing.Image]::FromFile($filesShot)
  try {
    $g.DrawImageUnscaled($imgL, 0, $imgY)
    $g.DrawImageUnscaled($imgR, $winW, $imgY)
  } finally {
    $imgL.Dispose(); $imgR.Dispose()
  }
  $pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(80, 80, 80)), 1
  $g.DrawLine($pen, $winW, $imgY, $winW, $imgY + $winH)
  $pen.Dispose()
} finally {
  $g.Dispose()
}
$sheet = Join-Path $out 'list-many-compare.png'
$bmp.Save($sheet, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Log "sheet $sheet : $((Get-Item $sheet).Length) bytes"
Get-ChildItem -LiteralPath $out -File | Select-Object Name, Length
