# Captures Windows Explorer and Files v1.2.98 side by side in all eight layouts
# on a GitHub-hosted Windows runner (1024x740 window, 100% DPI, compact view on)
# and composes the comparison sheets.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Name CmpNative -Namespace Win32 -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int X, int Y, int W, int H, bool bRepaint);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
'@
[Win32.CmpNative]::SetProcessDPIAware() | Out-Null

$root = 'C:\cmplong'
$sample = 'C:\cmplong\sample'
$out = 'C:\cmplong\out'
$expOut = 'C:\cmplong\out\raw'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $sample, $expOut -Force | Out-Null
$logPath = Join-Path $out 'capture.log'
function Log([string]$msg) {
  $line = "[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $msg
  Write-Host $line
  Add-Content -LiteralPath $logPath -Value $line -Encoding UTF8
}

$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Log "screen: $($screen.Width)x$($screen.Height)"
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

# ---------------------------------------------------------------- sample folder
New-Item -ItemType Directory -Path $sample -Force | Out-Null
$names = @(
  'A_short.txt',
  'B_medium_filename_for_layout_test.pdf',
  'C_very_long_file_name_that_should_wrap_onto_three_lines_in_icon_views_and_tiles_2026_final_reviewed_version.docx',
  'D_另一个特别长的中文文件名_用来验证在各种布局下中文换行省略以及编辑框显示的最终版.xlsx',
  'E_0123456789_0123456789_0123456789_0123456789_0123456789_0123456789_0123456789_0123456789.txt',
  'F_Mixed_中文和English_很长的文件名_abcdefghijklmnopqrstuvwxyz_0123456789_final.pptx',
  'G_long_name_without_any_extension_and_many_words_to_check_how_the_label_is_truncated_or_wrapped',
  'H_photo_preview_long_file_name_for_image_thumbnail_in_all_eight_layouts_2026.png',
  'I_readme.txt'
)
$when = [datetime]'2026-12-30T13:09:00'
foreach ($n in $names) {
  $p = Join-Path $sample $n
  [IO.File]::WriteAllBytes($p, (New-Object byte[] 4096))
  (Get-Item -LiteralPath $p).LastWriteTime = $when
}
Add-Type -AssemblyName System.Drawing
$bmp = New-Object System.Drawing.Bitmap 120, 90
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::FromArgb(60, 120, 200))
$g.FillRectangle([System.Drawing.Brushes]::White, 10, 10, 40, 30)
$bmp.Save((Join-Path $sample 'H_photo_preview_long_file_name_for_image_thumbnail_in_all_eight_layouts_2026.png'))
$g.Dispose(); $bmp.Dispose()
Log "sample ready: $((Get-ChildItem -LiteralPath $sample).Count) items"

# ---------------------------------------------------------------- Explorer
$adv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
Set-ItemProperty -Path $adv -Name UseCompactMode -Value 1 -Type DWord
Set-ItemProperty -Path $adv -Name HideFileExt -Value 0 -Type DWord
Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 2
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
Start-Sleep -Seconds 3
Log "UseCompactMode=$((Get-ItemProperty -Path $adv -Name UseCompactMode).UseCompactMode)"

$explorerModes = @(
  @{ Name = 'extra_large'; Fvm = 1; IconSize = 256 },
  @{ Name = 'large';       Fvm = 1; IconSize = 96 },
  @{ Name = 'medium';      Fvm = 1; IconSize = 48 },
  @{ Name = 'small';       Fvm = 2; IconSize = 16 },
  @{ Name = 'list';        Fvm = 3; IconSize = $null },
  @{ Name = 'details';     Fvm = 4; IconSize = $null },
  @{ Name = 'tiles';       Fvm = 6; IconSize = $null },
  @{ Name = 'content';     Fvm = 8; IconSize = $null }
)

$shell = New-Object -ComObject Shell.Application
$shell.Open($sample)
$ew = $null
for ($i = 0; $i -lt 40 -and -not $ew; $i++) {
  $ew = $shell.Windows() | Where-Object { $_.LocationURL -like '*cmplong/sample*' } | Select-Object -First 1
  if (-not $ew) { Start-Sleep -Milliseconds 500 }
}
if (-not $ew) { throw 'Explorer window not found' }
$eh = [IntPtr]$ew.HWND
[Win32.CmpNative]::SetForegroundWindow($eh) | Out-Null
[Win32.CmpNative]::MoveWindow($eh, 0, 0, $winW, $winH, $true) | Out-Null
Start-Sleep -Seconds 2

foreach ($mode in $explorerModes) {
  $doc = $ew.Document
  try { $doc.CurrentViewMode = [int]$mode.Fvm } catch { Log "explorer view $($mode.Name): $_" }
  if ($null -ne $mode.IconSize) { try { $doc.IconSize = [int]$mode.IconSize } catch { Log "explorer icon $($mode.Name): $_" } }
  [Win32.CmpNative]::SetCursorPos(512, 762) | Out-Null
  Start-Sleep -Milliseconds 1800
  $p = Join-Path $expOut ("explorer-" + $mode.Name + ".png")
  Save-Region $p
  Log "explorer $($mode.Name): $((Get-Item $p).Length) bytes"
}
try { $ew.Quit() } catch {}
Start-Sleep -Seconds 1

# ---------------------------------------------------------------- Files v1.2.98
$pkgZip = 'C:\cmplong\pkg.zip'
Invoke-WebRequest -Uri 'https://github.com/Chuhao830/Files/releases/download/v1.2.98/files-win-Portable.zip' -OutFile $pkgZip -UseBasicParsing
Expand-Archive -Path $pkgZip -DestinationPath 'C:\cmplong\files' -Force
$filesExe = 'C:\cmplong\files\current\files.exe'
if (-not (Test-Path $filesExe)) { throw "Files binary missing: $filesExe" }
& $filesExe --geometry 2 2>&1 | Out-File -FilePath (Join-Path $out 'geometry.json') -Encoding utf8
Log "Files release unpacked: $((Get-Item $filesExe).Length) bytes"

$filesModes = @(
  @{ Name = 'extra_large'; Kind = 6; LegacyView = 1; GridSize = 4; RowSize = 2; DefaultView = 'grid' },
  @{ Name = 'large';       Kind = 5; LegacyView = 1; GridSize = 3; RowSize = 2; DefaultView = 'grid' },
  @{ Name = 'medium';      Kind = 4; LegacyView = 1; GridSize = 2; RowSize = 2; DefaultView = 'grid' },
  @{ Name = 'small';       Kind = 3; LegacyView = 1; GridSize = 1; RowSize = 2; DefaultView = 'grid' },
  @{ Name = 'list';        Kind = 2; LegacyView = 4; GridSize = 2; RowSize = 2; DefaultView = 'list' },
  @{ Name = 'details';     Kind = 1; LegacyView = 0; GridSize = 2; RowSize = 2; DefaultView = 'details' },
  @{ Name = 'tiles';       Kind = 0; LegacyView = 6; GridSize = 2; RowSize = 2; DefaultView = 'tiles' },
  @{ Name = 'content';     Kind = 7; LegacyView = 5; GridSize = 2; RowSize = 2; DefaultView = 'content' }
)

foreach ($mode in $filesModes) {
  $configDir = "C:\cmplong\config-" + $mode.Name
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
    throw "Files window not found for $($mode.Name)"
  }
  Start-Sleep -Seconds 2
  [Win32.CmpNative]::MoveWindow($fw.MainWindowHandle, 0, 0, $winW, $winH, $true) | Out-Null
  [Win32.CmpNative]::SetForegroundWindow($fw.MainWindowHandle) | Out-Null
  [Win32.CmpNative]::SetCursorPos(512, 762) | Out-Null
  Start-Sleep -Seconds 2
  $p = Join-Path $expOut ("files-" + $mode.Name + ".png")
  Save-Region $p
  Log "files $($mode.Name): $((Get-Item $p).Length) bytes"
  Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 800
}

# ---------------------------------------------------------------- compose sheets
$display = @{
  extra_large = '1. Extra large icons'
  large       = '2. Large icons'
  medium      = '3. Medium icons'
  small       = '4. Small icons'
  list        = '5. List'
  details     = '6. Details'
  tiles       = '7. Tiles'
  content     = '8. Content'
}
$order = @('extra_large', 'large', 'medium', 'small', 'list', 'details', 'tiles', 'content')

function Compose-Sheet {
  param([string[]]$Names, [string]$OutPath)
  $headerH = 44
  $labelH = 34
  $W = $winW * 2
  $H = $headerH + $Names.Count * ($labelH + $winH)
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
    $g.FillRectangle($dark, 0, 0, $W, $headerH)
    $g.DrawString('Windows Explorer', $fontHeader, $white, (New-Object System.Drawing.RectangleF 0, 0, $winW, $headerH), $sf)
    $g.DrawString('Files v1.2.98', $fontHeader, $white, (New-Object System.Drawing.RectangleF $winW, 0, $winW, $headerH), $sf)

    $y = $headerH
    foreach ($name in $Names) {
      $g.FillRectangle($bar, 0, $y, $W, $labelH)
      $g.DrawString($display[$name], $fontLabel, $ink, (New-Object System.Drawing.RectangleF 14, $y, 900, $labelH), (New-Object System.Drawing.StringFormat))
      $imgY = $y + $labelH
      $imgL = [System.Drawing.Image]::FromFile((Join-Path $expOut ("explorer-" + $name + ".png")))
      $imgR = [System.Drawing.Image]::FromFile((Join-Path $expOut ("files-" + $name + ".png")))
      try {
        $g.DrawImageUnscaled($imgL, 0, $imgY)
        $g.DrawImageUnscaled($imgR, $winW, $imgY)
      } finally {
        $imgL.Dispose(); $imgR.Dispose()
      }
      $pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(150, 150, 150)), 1
      $g.DrawLine($pen, $winW, $imgY, $winW, $imgY + $winH)
      $pen.Dispose()
      $y += $labelH + $winH
    }
  } finally {
    $g.Dispose()
  }
  $bmp.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Log "sheet $OutPath : $((Get-Item $OutPath).Length) bytes"
}

Compose-Sheet -Names $order[0..3] -OutPath (Join-Path $out 'longname-compare-1.png')
Compose-Sheet -Names $order[4..7] -OutPath (Join-Path $out 'longname-compare-2.png')
Compose-Sheet -Names $order -OutPath (Join-Path $out 'longname-compare-all.png')
Get-ChildItem -LiteralPath $out -File | Select-Object Name, Length
