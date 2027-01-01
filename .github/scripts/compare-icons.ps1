# Captures Windows Explorer and Files v1.2.97 side by side with real files of many
# formats (PDF, PNG, JPG, TXT, DOCX, XLSX, PPTX, ZIP, EXE, folder) in Large icons and
# Extra large icons, plus a PDF-only folder for a zoomed sharpness comparison.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Name INative -Namespace Win32 -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int X, int Y, int W, int H, bool bRepaint);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
'@
[Win32.INative]::SetProcessDPIAware() | Out-Null

$root = 'C:\cmpicons'
$sample = 'C:\cmpicons\sample'
$pdfonly = 'C:\cmpicons\pdfonly'
$out = 'C:\cmpicons\out'
$raw = 'C:\cmpicons\out\raw'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $sample, $pdfonly, $raw -Force | Out-Null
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

# ---------------------------------------------------------------- sample formats
$when = [datetime]'2026-12-30T13:09:00'
$pdfB64 = 'JVBERi0xLjQKJeLjz9MKMSAwIG9iago8PCAvVHlwZSAvQ2F0YWxvZyAvUGFnZXMgMiAwIFIgPj4KZW5kb2JqCjIgMCBvYmoKPDwgL1R5cGUgL1BhZ2VzIC9LaWRzIFszIDAgUl0gL0NvdW50IDEgPj4KZW5kb2JqCjMgMCBvYmoKPDwgL1R5cGUgL1BhZ2UgL1BhcmVudCAyIDAgUiAvTWVkaWFCb3ggWzAgMCA1MDAgMzYwXSAvUmVzb3VyY2VzIDw8IC9Gb250IDw8IC9GMSA0IDAgUiA+PiA+PiAvQ29udGVudHMgNSAwIFIgPj4KZW5kb2JqCjQgMCBvYmoKPDwgL1R5cGUgL0ZvbnQgL1N1YnR5cGUgL1R5cGUxIC9CYXNlRm9udCAvSGVsdmV0aWNhID4+CmVuZG9iago1IDAgb2JqCjw8IC9MZW5ndGggMjc1ID4+CnN0cmVhbQpxIDAuOTMgMC45NSAwLjk5IHJnIDAgMCA1MDAgMzYwIHJlIGYgMC4xNSAwLjM1IDAuODUgcmcgMjQgMjQgNDUyIDEwMCByZSBmIDAuOSAwLjI1IDAuMiByZyA0MCAxNTAgMTIwIDEyMCByZSBmIDAuMSAwLjYgMC4zIHJnIDE5MCAxNzAgMTEwIDExMCByZSBmIEJUIC9GMSAyNiBUZiAxIDEgMSByZyA0OCA2MCBUZCAoUERGIFNBTVBMRSAyMDI2KSBUaiBFVCBCVCAvRjEgMTYgVGYgMC4xIDAuMSAwLjEgcmcgMTkwIDE0NSBUZCAoRmlsZXMgaWNvbiBzaGFycG5lc3MgdGVzdCkgVGogRVQgUQplbmRzdHJlYW0KZW5kb2JqCnhyZWYKMCA2CjAwMDAwMDAwMDAgNjU1MzUgZiAKMDAwMDAwMDAxNSAwMDAwMCBuIAowMDAwMDAwMDY0IDAwMDAwIG4gCjAwMDAwMDAxMjEgMDAwMDAgbiAKMDAwMDAwMDI0NyAwMDAwMCBuIAowMDAwMDAwMzE3IDAwMDAwIG4gCnRyYWlsZXIKPDwgL1NpemUgNiAvUm9vdCAxIDAgUiA+PgpzdGFydHhyZWYKNjQzCiUlRU9GCg=='
[IO.File]::WriteAllBytes((Join-Path $sample '01_sample.pdf'), [Convert]::FromBase64String($pdfB64))
[IO.File]::WriteAllBytes((Join-Path $pdfonly 'sample.pdf'), [Convert]::FromBase64String($pdfB64))
Set-Content -LiteralPath (Join-Path $sample '04_notes.txt') -Value @('Files icon sharpness sample', 'The quick brown fox jumps over the lazy dog.', '0123456789') -Encoding UTF8

# Real 512x512 PNG and JPG with crisp shapes and text.
$bmp = New-Object System.Drawing.Bitmap 512, 512
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::None
$g.Clear([System.Drawing.Color]::FromArgb(28, 92, 188))
$blue = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 255, 255))
$g.FillRectangle($blue, 24, 24, 464, 110)
$red = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(228, 62, 52))
$g.FillEllipse($red, 40, 170, 150, 150)
$yellow = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 196, 42))
$g.FillRectangle($yellow, 215, 170, 140, 140)
$g.FillRectangle($blue, 375, 170, 110, 140)
$g.DrawRectangle((New-Object System.Drawing.Pen ([System.Drawing.Color]::Black), 4), 215, 330, 270, 140)
$font = New-Object System.Drawing.Font('Segoe UI', 36, [System.Drawing.FontStyle]::Bold)
$g.DrawString('PNG 2026', $font, (New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::Black)), 34, 46)
for ($i = 0; $i -lt 12; $i++) {
  $g.FillRectangle((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(20, 20, 20))), 230 + $i * 21, 350, 10, 100)
}
$bmp.Save((Join-Path $sample '02_photo.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Save((Join-Path $sample '03_scan.jpg'), [System.Drawing.Imaging.ImageFormat]::Jpeg)
$g.Dispose(); $bmp.Dispose()

foreach ($n in @('05_document.docx', '06_sheet.xlsx', '07_slides.pptx')) {
  [IO.File]::WriteAllBytes((Join-Path $sample $n), (New-Object byte[] 4096))
}
Compress-Archive -Path (Join-Path $sample '04_notes.txt') -DestinationPath (Join-Path $sample '08_archive.zip') -Force
$exeSrc = if (Test-Path 'C:\Windows\System32\notepad.exe') { 'C:\Windows\System32\notepad.exe' } else { 'C:\Windows\System32\charmap.exe' }
Copy-Item -LiteralPath $exeSrc -Destination (Join-Path $sample '09_app.exe') -Force
New-Item -ItemType Directory -Path (Join-Path $sample '10_folder') -Force | Out-Null
Get-ChildItem -LiteralPath $sample | ForEach-Object { $_.LastWriteTime = $when }
Log "sample ready: $((Get-ChildItem -LiteralPath $sample).Count) items"

$modeDefs = @(
  @{ Name = 'extra_large'; Fvm = 1; IconSize = 256; Kind = 6; LegacyView = 1; GridSize = 4; RowSize = 2; DefaultView = 'grid' },
  @{ Name = 'large';       Fvm = 1; IconSize = 96;  Kind = 5; LegacyView = 1; GridSize = 3; RowSize = 2; DefaultView = 'grid' }
)

# ---------------------------------------------------------------- Explorer icons
$adv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
Set-ItemProperty -Path $adv -Name UseCompactMode -Value 1 -Type DWord
Set-ItemProperty -Path $adv -Name HideFileExt -Value 0 -Type DWord
Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 2
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
Start-Sleep -Seconds 3
Log "UseCompactMode=$((Get-ItemProperty -Path $adv -Name UseCompactMode).UseCompactMode)"

function Capture-ExplorerFolder([string]$folder, [string]$match, $modes, [string]$prefix) {
  $shell = New-Object -ComObject Shell.Application
  $shell.Open($folder)
  $ew = $null
  for ($i = 0; $i -lt 40 -and -not $ew; $i++) {
    $ew = $shell.Windows() | Where-Object { $_.LocationURL -like $match } | Select-Object -First 1
    if (-not $ew) { Start-Sleep -Milliseconds 500 }
  }
  if (-not $ew) { throw "Explorer window not found: $folder" }
  $eh = [IntPtr]$ew.HWND
  [Win32.INative]::SetForegroundWindow($eh) | Out-Null
  [Win32.INative]::MoveWindow($eh, 0, 0, $winW, $winH, $true) | Out-Null
  Start-Sleep -Seconds 3
  $doc = $ew.Document
  # Warm-up: Explorer ignores the first IconSize change while switching into the icon
  # view, so apply an icon size once before the screenshots, then change it per mode.
  try { $doc.CurrentViewMode = 1 } catch {}
  Start-Sleep -Milliseconds 900
  try { $doc.IconSize = 96 } catch {}
  Start-Sleep -Seconds 2
  foreach ($mode in $modes) {
    try { $doc.CurrentViewMode = [int]$mode.Fvm } catch { Log "explorer view $($mode.Name): $_" }
    Start-Sleep -Milliseconds 1000
    if ($null -ne $mode.IconSize) { try { $doc.IconSize = [int]$mode.IconSize } catch { Log "explorer icon $($mode.Name): $_" } }
    [Win32.INative]::SetCursorPos(512, 762) | Out-Null
    $wait = if ($mode.Name -eq 'extra_large') { 9 } else { 6 }
    Start-Sleep -Seconds $wait
    $p = Join-Path $raw ("$prefix-" + $mode.Name + ".png")
    Save-Region $p
    Log "explorer $prefix $($mode.Name): $((Get-Item $p).Length) bytes"
  }
  try { $ew.Quit() } catch {}
  Start-Sleep -Seconds 1
}

Capture-ExplorerFolder $sample '*cmpicons/sample*' $modeDefs 'explorer'
$pdfMode = @(@{ Name = 'extra_large'; Fvm = 1; IconSize = 256 })
Capture-ExplorerFolder $pdfonly '*cmpicons/pdfonly*' $pdfMode 'explorer-pdfonly'

# ---------------------------------------------------------------- Files icons
$pkgZip = 'C:\cmpicons\pkg.zip'
Invoke-WebRequest -Uri 'https://github.com/Chuhao830/Files/releases/download/v1.2.97/files-win-Portable.zip' -OutFile $pkgZip -UseBasicParsing
Expand-Archive -Path $pkgZip -DestinationPath 'C:\cmpicons\files' -Force
$filesExe = 'C:\cmpicons\files\current\files.exe'
if (-not (Test-Path $filesExe)) { throw "Files binary missing: $filesExe" }
Log 'Files release unpacked'

function New-FilesConfig([string]$name, [string]$folder, $mode) {
  $configDir = "C:\cmpicons\config-$name"
  New-Item -ItemType Directory -Path $configDir -Force | Out-Null
  $settingsLines = @(
    "default_view = `"$($mode.DefaultView)`"",
    "default_grid_size = $($mode.GridSize)",
    "default_row_size = $($mode.RowSize)",
    'default_spacing = 2',
    'tile_name_lines = 2',
    'show_thumbnails = true',
    'list_thumbnails = true',
    'icon_theme = "windows"',
    'windows_placeholder_icons = false',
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
  $layoutMap = [ordered]@{ $folder.ToLower() = $layout }
  Set-Content -Path "$configDir\folder-layouts.json" -Value ($layoutMap | ConvertTo-Json -Depth 10) -Encoding UTF8
  return $configDir
}

function Capture-FilesFolder([string]$folder, [string]$name, $mode, [string]$prefix) {
  $configDir = New-FilesConfig $name $folder $mode
  Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 700
  $env:RUSTYFILES_CONFIG_DIR = $configDir
  Start-Process -FilePath $filesExe -ArgumentList $folder -WorkingDirectory (Split-Path $filesExe) | Out-Null
  $fw = $null
  for ($i = 0; $i -lt 50 -and -not $fw; $i++) {
    Start-Sleep -Milliseconds 400
    $fw = Get-Process Files -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
  }
  if (-not $fw) {
    $flog = Join-Path $configDir 'files.log'
    if (Test-Path $flog) { Log (Get-Content $flog -Tail 40 | Out-String) }
    throw "Files window not found for $name $($mode.Name)"
  }
  Start-Sleep -Seconds 2
  [Win32.INative]::MoveWindow($fw.MainWindowHandle, 0, 0, $winW, $winH, $true) | Out-Null
  [Win32.INative]::SetForegroundWindow($fw.MainWindowHandle) | Out-Null
  [Win32.INative]::SetCursorPos(512, 762) | Out-Null
  Start-Sleep -Seconds 5
  $p = Join-Path $raw ("$prefix-" + $mode.Name + ".png")
  Save-Region $p
  Log "files $prefix $($mode.Name): $((Get-Item $p).Length) bytes"
  Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 700
}

foreach ($mode in $modeDefs) {
  Capture-FilesFolder $sample ("sample-" + $mode.Name) $mode 'files'
}
Capture-FilesFolder $pdfonly 'pdfonly' @{ Name = 'extra_large'; Kind = 6; LegacyView = 1; GridSize = 4; RowSize = 2; DefaultView = 'grid' } 'files-pdfonly'

# ---------------------------------------------------------------- compose full-window sheets
function Compose-IconsSheet([string]$expPath, [string]$filesPath, [string]$label, [string]$OutPath) {
  $headerH = 44; $labelH = 34; $W = $winW * 2; $H = $headerH + $labelH + $winH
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
    $sf.Alignment = [System.Drawing.StringAlignment]::Center; $sf.LineAlignment = [System.Drawing.StringAlignment]::Center
    $sfLeft = New-Object System.Drawing.StringFormat
    $sfLeft.LineAlignment = [System.Drawing.StringAlignment]::Center
    $g.FillRectangle($dark, 0, 0, $W, $headerH)
    $g.DrawString('Windows Explorer', $fontHeader, $white, (New-Object System.Drawing.RectangleF 0, 0, $winW, $headerH), $sf)
    $g.DrawString('Files v1.2.97', $fontHeader, $white, (New-Object System.Drawing.RectangleF $winW, 0, $winW, $headerH), $sf)
    $g.FillRectangle($bar, 0, $headerH, $W, $labelH)
    $labelW = $W - 28
    $g.DrawString($label, $fontLabel, $ink, (New-Object System.Drawing.RectangleF 14, $headerH, $labelW, $labelH), $sfLeft)
    $imgL = [System.Drawing.Image]::FromFile($expPath); $imgR = [System.Drawing.Image]::FromFile($filesPath)
    try {
      $g.DrawImageUnscaled($imgL, 0, $headerH + $labelH)
      $g.DrawImageUnscaled($imgR, $winW, $headerH + $labelH)
    } finally { $imgL.Dispose(); $imgR.Dispose() }
    $pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(80, 80, 80)), 1
    $g.DrawLine($pen, $winW, $headerH + $labelH, $winW, $H)
    $pen.Dispose()
  } finally { $g.Dispose() }
  $bmp.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
  Log "sheet $OutPath : $((Get-Item $OutPath).Length) bytes"
}
Compose-IconsSheet (Join-Path $raw 'explorer-large.png') (Join-Path $raw 'files-large.png') 'Large icons — PDF, PNG, JPG, TXT, DOCX, XLSX, PPTX, ZIP, EXE, folder (shell icons / thumbnails)' (Join-Path $out 'icons-large-compare.png')
Compose-IconsSheet (Join-Path $raw 'explorer-extra_large.png') (Join-Path $raw 'files-extra_large.png') 'Extra large icons — PDF, PNG, JPG, TXT (256 px shell icons / thumbnails)' (Join-Path $out 'icons-extra_large-compare.png')
Get-ChildItem -LiteralPath $out -File | Select-Object Name, Length
