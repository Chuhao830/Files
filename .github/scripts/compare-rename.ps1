# Captures the inline rename-editing state in Windows Explorer and Files v1.2.95
# for all eight layouts, once for a short name and once for a very long name.
# GitHub-hosted Windows runner, 1024x740 window, 100% DPI, Explorer compact view on.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type -Name RNative -Namespace Win32 -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int X, int Y, int W, int H, bool bRepaint);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
'@
[Win32.RNative]::SetProcessDPIAware() | Out-Null

$root = 'C:\cmprename'
$sample = 'C:\cmprename\sample'
$out = 'C:\cmprename\out'
$raw = 'C:\cmprename\out\raw'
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
  } finally { $g.Dispose(); $bmp.Dispose() }
}
function Click-At([int]$X, [int]$Y) {
  [Win32.RNative]::SetCursorPos($X, $Y) | Out-Null
  Start-Sleep -Milliseconds 150
  [Win32.RNative]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
  [Win32.RNative]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}

$shortName = 'A_short.txt'
$longName = 'B_very_long_file_name_that_should_wrap_and_scroll_inside_the_rename_box_2026_final_reviewed_version.docx'
$names = @(
  $shortName,
  $longName,
  'C_medium_filename_for_layout_test.pdf',
  'D_另一个特别长的中文文件名_用来验证重命名编辑状态在各布局下的显示效果_最终版.xlsx',
  'E_Mixed_中文和English_很长的文件名_abcdefghijklmnopqrstuvwxyz_final.pptx',
  'F_0123456789_0123456789_0123456789_0123456789_0123456789.txt',
  'G_readme.txt',
  'H_long_name_without_extension_many_words_for_truncation_check',
  'I_short2.txt'
)
$when = [datetime]'2026-12-30T13:09:00'
foreach ($n in $names) {
  $p = Join-Path $sample $n
  [IO.File]::WriteAllBytes($p, (New-Object byte[] 4096))
  (Get-Item -LiteralPath $p).LastWriteTime = $when
}
Log "sample ready: $((Get-ChildItem -LiteralPath $sample).Count) items"

$modeDefs = @(
  @{ Name = 'extra_large'; Fvm = 1; IconSize = 256; Kind = 6; LegacyView = 1; GridSize = 4; RowSize = 2; DefaultView = 'grid' },
  @{ Name = 'large';       Fvm = 1; IconSize = 96;  Kind = 5; LegacyView = 1; GridSize = 3; RowSize = 2; DefaultView = 'grid' },
  @{ Name = 'medium';      Fvm = 1; IconSize = 48;  Kind = 4; LegacyView = 1; GridSize = 2; RowSize = 2; DefaultView = 'grid' },
  @{ Name = 'small';       Fvm = 2; IconSize = 16;  Kind = 3; LegacyView = 1; GridSize = 1; RowSize = 2; DefaultView = 'grid' },
  @{ Name = 'list';        Fvm = 3; IconSize = $null; Kind = 2; LegacyView = 4; GridSize = 2; RowSize = 2; DefaultView = 'list' },
  @{ Name = 'details';     Fvm = 4; IconSize = $null; Kind = 1; LegacyView = 0; GridSize = 2; RowSize = 2; DefaultView = 'details' },
  @{ Name = 'tiles';       Fvm = 6; IconSize = $null; Kind = 0; LegacyView = 6; GridSize = 2; RowSize = 2; DefaultView = 'tiles' },
  @{ Name = 'content';     Fvm = 8; IconSize = $null; Kind = 7; LegacyView = 5; GridSize = 2; RowSize = 2; DefaultView = 'content' }
)

# ---------------------------------------------------------------- Explorer rename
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
  $ew = $shell.Windows() | Where-Object { $_.LocationURL -like '*cmprename/sample*' } | Select-Object -First 1
  if (-not $ew) { Start-Sleep -Milliseconds 500 }
}
if (-not $ew) { throw 'Explorer window not found' }
$eh = [IntPtr]$ew.HWND
[Win32.RNative]::SetForegroundWindow($eh) | Out-Null
[Win32.RNative]::MoveWindow($eh, 0, 0, $winW, $winH, $true) | Out-Null
Start-Sleep -Seconds 2

function Find-ExplorerItem([string]$name) {
  $rootEl = [System.Windows.Automation.AutomationElement]::FromHandle($eh)
  $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $name)
  return $rootEl.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cond)
}

function Capture-ExplorerRename([string]$modeName, [string]$name, [string]$kind) {
  $el = Find-ExplorerItem $name
  if (-not $el) { throw "Explorer item not found: $name ($modeName)" }
  $r = $el.Current.BoundingRectangle
  if ($r.Width -lt 2 -or $r.Height -lt 2) { throw "Explorer item has no rect: $name ($modeName)" }
  Click-At ([int]($r.X + $r.Width / 2)) ([int]($r.Y + $r.Height / 2))
  Start-Sleep -Milliseconds 450
  [Win32.RNative]::SetForegroundWindow($eh) | Out-Null
  [System.Windows.Forms.SendKeys]::SendWait('{F2}')
  Start-Sleep -Milliseconds 1000
  $p = Join-Path $raw ("explorer-" + $modeName + "-" + $kind + ".png")
  Save-Region $p
  Log "explorer $modeName $kind : $((Get-Item $p).Length) bytes"
  [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
  Start-Sleep -Milliseconds 500
}

foreach ($mode in $modeDefs) {
  $doc = $ew.Document
  try { $doc.CurrentViewMode = [int]$mode.Fvm } catch { Log "explorer view $($mode.Name): $_" }
  if ($null -ne $mode.IconSize) { try { $doc.IconSize = [int]$mode.IconSize } catch { Log "explorer icon $($mode.Name): $_" } }
  [Win32.RNative]::SetForegroundWindow($eh) | Out-Null
  [Win32.RNative]::SetCursorPos(512, 762) | Out-Null
  Start-Sleep -Milliseconds 1800
  Capture-ExplorerRename $mode.Name $shortName 'short'
  Capture-ExplorerRename $mode.Name $longName 'long'
}
try { $ew.Quit() } catch {}
Start-Sleep -Seconds 1

# ---------------------------------------------------------------- Files rename
$pkgZip = 'C:\cmprename\pkg.zip'
Invoke-WebRequest -Uri 'https://github.com/Chuhao830/Files/releases/download/v1.2.95/files-win-Portable.zip' -OutFile $pkgZip -UseBasicParsing
Expand-Archive -Path $pkgZip -DestinationPath 'C:\cmprename\files' -Force
$filesExe = 'C:\cmprename\files\current\files.exe'
if (-not (Test-Path $filesExe)) { throw "Files binary missing: $filesExe" }
Log 'Files release unpacked'

function New-FilesConfig($mode) {
  $configDir = "C:\cmprename\config-" + $mode.Name
  New-Item -ItemType Directory -Path $configDir -Force | Out-Null
  $settingsLines = @(
    "default_view = `"$($mode.DefaultView)`"",
    "default_grid_size = $($mode.GridSize)",
    "default_row_size = $($mode.RowSize)",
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
  )
  Set-Content -Path "$configDir\settings.toml" -Value $settingsLines -Encoding UTF8
  $viewPrefs = @(1..8 | ForEach-Object { [pscustomobject]@{ text_px = 12; weight = 0 } })
  $layout = [ordered]@{
    view = $mode.LegacyView
    view_kind = $mode.Kind
    sort = 'Name'
    desc = $false
    dirs_first = $true
    files_first = $false
    row_size = $mode.RowSize
    grid_size = $mode.GridSize
    spacing = 2
    group = 0
    then = @()
    view_prefs = $viewPrefs
    geometry_version = 1
  }
  $layoutMap = [ordered]@{ $sample.ToLower() = $layout }
  Set-Content -Path "$configDir\folder-layouts.json" -Value ($layoutMap | ConvertTo-Json -Depth 10) -Encoding UTF8
  return $configDir
}

foreach ($mode in $modeDefs) {
  $configDir = New-FilesConfig $mode
  foreach ($pair in @(@('short', $shortName), @('long', $longName))) {
    $kind = $pair[0]
    $target = Join-Path $sample $pair[1]
    Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 700
    $env:RUSTYFILES_CONFIG_DIR = $configDir
    Start-Process -FilePath $filesExe -ArgumentList "/select,`"$target`"" -WorkingDirectory (Split-Path $filesExe) | Out-Null
    $fw = $null
    for ($i = 0; $i -lt 50 -and -not $fw; $i++) {
      Start-Sleep -Milliseconds 400
      $fw = Get-Process Files -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    }
    if (-not $fw) {
      $flog = Join-Path $configDir 'files.log'
      if (Test-Path $flog) { Log (Get-Content $flog -Tail 40 | Out-String) }
      throw "Files window not found for $($mode.Name) $kind"
    }
    Start-Sleep -Seconds 2
    [Win32.RNative]::MoveWindow($fw.MainWindowHandle, 0, 0, $winW, $winH, $true) | Out-Null
    [Win32.RNative]::SetForegroundWindow($fw.MainWindowHandle) | Out-Null
    [Win32.RNative]::SetCursorPos(512, 762) | Out-Null
    Start-Sleep -Seconds 2
    [System.Windows.Forms.SendKeys]::SendWait('{F2}')
    Start-Sleep -Milliseconds 1200
    $p = Join-Path $raw ("files-" + $mode.Name + "-" + $kind + ".png")
    Save-Region $p
    Log "files $($mode.Name) $kind : $((Get-Item $p).Length) bytes"
    Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 700
  }
}

# ---------------------------------------------------------------- compose sheets
$display = @{
  extra_large = '1. Extra large icons'; large = '2. Large icons'; medium = '3. Medium icons'; small = '4. Small icons'
  list = '5. List'; details = '6. Details'; tiles = '7. Tiles'; content = '8. Content'
}
$order = @('extra_large', 'large', 'medium', 'small', 'list', 'details', 'tiles', 'content')

function Compose-Sheet {
  param([string]$Kind, [string[]]$Names, [string]$OutPath)
  $headerH = 44; $labelH = 34; $W = $winW * 2; $H = $headerH + $Names.Count * ($labelH + $winH)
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
    $y = $headerH
    $suffix = if ($Kind -eq 'long') { 'rename editing — long filename' } else { 'rename editing — short filename' }
    foreach ($name in $Names) {
      $g.FillRectangle($bar, 0, $y, $W, $labelH)
      $labelW = $W - 28
      $g.DrawString("$($display[$name]) — $suffix", $fontLabel, $ink, (New-Object System.Drawing.RectangleF 14, $y, $labelW, $labelH), $sfLeft)
      $imgY = $y + $labelH
      $imgL = [System.Drawing.Image]::FromFile((Join-Path $raw ("explorer-" + $name + "-" + $Kind + ".png")))
      $imgR = [System.Drawing.Image]::FromFile((Join-Path $raw ("files-" + $name + "-" + $Kind + ".png")))
      try {
        $g.DrawImageUnscaled($imgL, 0, $imgY)
        $g.DrawImageUnscaled($imgR, $winW, $imgY)
      } finally { $imgL.Dispose(); $imgR.Dispose() }
      $pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(150, 150, 150)), 1
      $g.DrawLine($pen, $winW, $imgY, $winW, $imgY + $winH)
      $pen.Dispose()
      $y += $labelH + $winH
    }
  } finally { $g.Dispose() }
  $bmp.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Log "sheet $OutPath : $((Get-Item $OutPath).Length) bytes"
}

foreach ($kind in @('long', 'short')) {
  Compose-Sheet -Kind $kind -Names $order[0..3] -OutPath (Join-Path $out "rename-$kind-1.png")
  Compose-Sheet -Kind $kind -Names $order[4..7] -OutPath (Join-Path $out "rename-$kind-2.png")
}
Get-ChildItem -LiteralPath $out -File | Select-Object Name, Length
