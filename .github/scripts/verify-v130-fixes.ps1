# Captures the v1.3.0 follow-up fixes on Windows:
#  1. Details rename editing (long filename)
#  2. Tiles rename editing (long filename, centered wrapped lines)
#  3. List selection box / icon left inset
#  4. Extra large / Large / Medium icon grids before and after a mouse wheel scroll
# Runs against the current v1.3.0 portable release asset.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Name VNative -Namespace Win32 -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int X, int Y, int W, int H, bool bRepaint);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, int d, UIntPtr e);
'@
[Win32.VNative]::SetProcessDPIAware() | Out-Null

$root = 'C:\cmpfix'
$sample = 'C:\cmpfix\sample'
$listDir = 'C:\cmpfix\list'
$many = 'C:\cmpfix\many'
$out = 'C:\cmpfix\out'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $sample, $listDir, $many, $out -Force | Out-Null
$logPath = Join-Path $out 'capture.log'
function Log([string]$msg) {
  $line = "[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $msg
  Write-Host $line
  Add-Content -LiteralPath $logPath -Value $line -Encoding UTF8
}
$winW = 1024; $winH = 740
function Save-Shot([string]$Path) {
  $bmp = New-Object System.Drawing.Bitmap $winW, $winH
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  try { $g.CopyFromScreen(0, 0, 0, 0, (New-Object System.Drawing.Size $winW, $winH)); $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png) }
  finally { $g.Dispose(); $bmp.Dispose() }
}
function Shot-Diff([string]$A, [string]$B) {
  $ia = [System.Drawing.Bitmap]::FromFile($A); $ib = [System.Drawing.Bitmap]::FromFile($B)
  try {
    $n = 0
    for ($y = 90; $y -lt ($winH - 40); $y += 4) {
      for ($x = 180; $x -lt ($winW - 30); $x += 4) {
        if ($ia.GetPixel($x, $y).ToArgb() -ne $ib.GetPixel($x, $y).ToArgb()) { $n++ }
      }
    }
    return $n
  } finally { $ia.Dispose(); $ib.Dispose() }
}

$longName = 'B_very_long_file_name_that_should_wrap_and_scroll_inside_the_rename_box_2026_final_reviewed_version.docx'
$names = @(
  'A_short.txt', $longName, 'C_medium_filename_for_layout_test.pdf',
  'D_另一个特别长的中文文件名_用来验证重命名编辑状态在各布局下的显示效果_最终版.xlsx',
  'E_Mixed_中文和English_很长的文件名_abcdefghijklmnopqrstuvwxyz_final.pptx',
  'F_0123456789_0123456789_0123456789_0123456789_0123456789.txt',
  'G_readme.txt', 'H_long_name_without_extension_many_words_for_truncation_check', 'I_short2.txt',
  'J_mid_len_filename_about_fifty_characters_long.docx',
  'K_extremely_long_filename_that_keeps_going_and_going_to_check_scrolling_and_suffix_preservation_in_the_details_rename_box_2026_final_reviewed_version_with_more_text_here.docx'
)
foreach ($n in $names) { [IO.File]::WriteAllBytes((Join-Path $sample $n), (New-Object byte[] 4096)) }
for ($i = 1; $i -le 80; $i++) { [IO.File]::WriteAllBytes((Join-Path $listDir ("T{0:D3}.xlsx" -f $i)), (New-Object byte[] 4096)) }
for ($i = 1; $i -le 120; $i++) { [IO.File]::WriteAllBytes((Join-Path $many ("Item_{0:D3}.txt" -f $i)), (New-Object byte[] 2048)) }
Log 'samples ready'

$pkgZip = 'C:\cmpfix\pkg.zip'
Invoke-WebRequest -Uri 'https://github.com/Chuhao830/Files/releases/download/v1.3.0/files-win-Portable.zip' -OutFile $pkgZip -UseBasicParsing
Expand-Archive -Path $pkgZip -DestinationPath 'C:\cmpfix\files' -Force
$filesExe = 'C:\cmpfix\files\current\files.exe'
if (-not (Test-Path $filesExe)) { throw "Files binary missing: $filesExe" }
Log 'Files release unpacked'

$modeDefs = @{
  extra_large = @{ Kind = 6; LegacyView = 1; GridSize = 4; RowSize = 2; DefaultView = 'grid' }
  large       = @{ Kind = 5; LegacyView = 1; GridSize = 3; RowSize = 2; DefaultView = 'grid' }
  medium      = @{ Kind = 4; LegacyView = 1; GridSize = 2; RowSize = 2; DefaultView = 'grid' }
  list        = @{ Kind = 2; LegacyView = 4; GridSize = 2; RowSize = 2; DefaultView = 'list' }
  details     = @{ Kind = 1; LegacyView = 0; GridSize = 2; RowSize = 2; DefaultView = 'details' }
  tiles       = @{ Kind = 0; LegacyView = 6; GridSize = 2; RowSize = 2; DefaultView = 'tiles' }
}
function New-Config([string]$tag, [string]$folder, $mode) {
  $configDir = "C:\cmpfix\config-$tag"
  New-Item -ItemType Directory -Path $configDir -Force | Out-Null
  $settingsLines = @(
    "default_view = `"$($mode.DefaultView)`"",
    "default_grid_size = $($mode.GridSize)",
    "default_row_size = $($mode.RowSize)",
    'default_spacing = 2',
    'tile_name_lines = 2',
    'explorer_defaults_version = 3',
    'compact_items = true',
    'square_corners = true',
    'single_click = "never"'
  )
  Set-Content -Path "$configDir\settings.toml" -Value $settingsLines -Encoding UTF8
  $viewPrefs = @(1..8 | ForEach-Object { [pscustomobject]@{ text_px = 12; weight = 0 } })
  $layout = [ordered]@{ view = $mode.LegacyView; view_kind = $mode.Kind; sort = 'Name'; desc = $false; dirs_first = $true; files_first = $false; row_size = $mode.RowSize; grid_size = $mode.GridSize; spacing = 2; group = 0; then = @(); view_prefs = $viewPrefs; geometry_version = 1 }
  $layoutMap = [ordered]@{ $folder.ToLower() = $layout }
  Set-Content -Path "$configDir\folder-layouts.json" -Value ($layoutMap | ConvertTo-Json -Depth 10) -Encoding UTF8
  return $configDir
}
function Start-Files([string]$configDir, [string]$argsLine, [string]$tag) {
  Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 600
  $env:RUSTYFILES_CONFIG_DIR = $configDir
  Start-Process -FilePath $filesExe -ArgumentList $argsLine -WorkingDirectory (Split-Path $filesExe) | Out-Null
  $fw = $null
  for ($i = 0; $i -lt 50 -and -not $fw; $i++) {
    Start-Sleep -Milliseconds 400
    $fw = Get-Process Files -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
  }
  if (-not $fw) { throw "Files window not found: $tag" }
  Start-Sleep -Milliseconds 1600
  [Win32.VNative]::MoveWindow($fw.MainWindowHandle, 0, 0, $winW, $winH, $true) | Out-Null
  [Win32.VNative]::SetForegroundWindow($fw.MainWindowHandle) | Out-Null
  Start-Sleep -Milliseconds 1600
  return $fw
}

# 1/2/3: rename in Details and Tiles, list selection box
foreach ($tag in @('details', 'tiles')) {
  $mode = $modeDefs[$tag]
  $cfg = New-Config $tag $sample $mode
  Start-Files $cfg "/select,`"$(Join-Path $sample $longName)`"" $tag | Out-Null
  [System.Windows.Forms.SendKeys]::SendWait('{F2}')
  Start-Sleep -Milliseconds 1200
  Save-Shot (Join-Path $out "files-$tag-rename-long.png")
  Log "$tag rename captured"
}
# Details rename at several lengths: no wrapped/overlapped glyphs and the suffix stays inside the box
$lenNames = @('A_short.txt', 'C_medium_filename_for_layout_test.pdf', 'J_mid_len_filename_about_fifty_characters_long.docx', $longName, 'K_extremely_long_filename_that_keeps_going_and_going_to_check_scrolling_and_suffix_preservation_in_the_details_rename_box_2026_final_reviewed_version_with_more_text_here.docx')
for ($li = 0; $li -lt $lenNames.Count; $li++) {
  $cfg = New-Config "details-len$li" $sample $modeDefs['details']
  $lfw = Start-Files $cfg "/select,`"$(Join-Path $sample $lenNames[$li])`"" "details-len$li"
  [Win32.VNative]::SetForegroundWindow($lfw.MainWindowHandle) | Out-Null
  Start-Sleep -Milliseconds 500
  [System.Windows.Forms.SendKeys]::SendWait('{F2}')
  Start-Sleep -Milliseconds 1400
  Save-Shot (Join-Path $out "files-details-rename-len$li.png")
  if ($li -eq 3) {
    [System.Windows.Forms.SendKeys]::SendWait('{END}')
    Start-Sleep -Milliseconds 500
    Save-Shot (Join-Path $out "files-details-rename-len3-end.png")
    Log 'details rename length 3 with caret at end captured'
  }
  Log "details rename length $li captured"
}
$cfg = New-Config 'list' $listDir $modeDefs['list']
Start-Files $cfg "/select,`"$(Join-Path $listDir 'T037.xlsx')`"" 'list' | Out-Null
Save-Shot (Join-Path $out 'files-list-select.png')
Log 'list select captured'
$cfg = New-Config 'list-rename' $listDir $modeDefs['list']
$lfw = Start-Files $cfg "/select,`"$(Join-Path $listDir 'T001.xlsx')`"" 'list-rename'
[Win32.VNative]::SetForegroundWindow($lfw.MainWindowHandle) | Out-Null
Start-Sleep -Milliseconds 500
[System.Windows.Forms.SendKeys]::SendWait('{F2}')
Start-Sleep -Milliseconds 1200
Save-Shot (Join-Path $out 'files-list-rename.png')
Log 'list rename captured'
# diagnostic: long text in a single-line Input (search box)
Start-Files $cfg "`"$listDir`"" 'search-long' | Out-Null
[System.Windows.Forms.SendKeys]::SendWait('^f')
Start-Sleep -Milliseconds 400
[System.Windows.Forms.SendKeys]::SendWait($longName)
Start-Sleep -Milliseconds 800
Save-Shot (Join-Path $out 'files-search-long.png')
[System.Windows.Forms.SendKeys]::SendWait('^a')
Start-Sleep -Milliseconds 500
Save-Shot (Join-Path $out 'files-search-long-selected.png')
Log 'search long captured'

# 4: icon grids wheel scroll
foreach ($tag in @('extra_large', 'large', 'medium')) {
  $mode = $modeDefs[$tag]
  $cfg = New-Config $tag $many $mode
  Start-Files $cfg "`"$many`"" $tag | Out-Null
  [Win32.VNative]::SetCursorPos(512, 420) | Out-Null
  Start-Sleep -Milliseconds 500
  $before = Join-Path $out "files-$tag-before.png"
  $after = Join-Path $out "files-$tag-after.png"
  Save-Shot $before
  for ($i = 0; $i -lt 8; $i++) {
    [Win32.VNative]::mouse_event(0x0800, 0, 0, -120, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 40
  }
  # (move onto the sidebar so the hover card is dismissed while the scrollbar is still showing)
  [Win32.VNative]::SetCursorPos(120, 500) | Out-Null
  Start-Sleep -Milliseconds 350
  Save-Shot $after
  $diff = Shot-Diff $before $after
  Log "$tag wheel scroll screenshot diff samples: $diff"
}
Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

# ---------------------------------------------------------------- Explorer reference captures
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$adv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
Set-ItemProperty -Path $adv -Name UseCompactMode -Value 1 -Type DWord
Set-ItemProperty -Path $adv -Name HideFileExt -Value 0 -Type DWord
Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 2
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
Start-Sleep -Seconds 3
$shell = New-Object -ComObject Shell.Application
$shell.Open($listDir)
$ew = $null
for ($i = 0; $i -lt 40 -and -not $ew; $i++) {
  $ew = $shell.Windows() | Where-Object { $_.LocationURL -like '*cmpfix/list*' } | Select-Object -First 1
  if (-not $ew) { Start-Sleep -Milliseconds 500 }
}
if (-not $ew) { throw 'Explorer list window not found' }
$eh = [IntPtr]$ew.HWND
[Win32.VNative]::SetForegroundWindow($eh) | Out-Null
[Win32.VNative]::MoveWindow($eh, 0, 0, $winW, $winH, $true) | Out-Null
Start-Sleep -Seconds 1
# Explorer's own List view (FVM 3) — not Details (4) — with T037 selected through the shell document
$ew.Document.CurrentViewMode = 3
[Win32.VNative]::SetForegroundWindow($eh) | Out-Null
Start-Sleep -Seconds 3
$doc = $ew.Document
$it = $doc.Folder.ParseName('T037.xlsx')
if ($it) {
  $doc.SelectItem($it, 1)
} else {
  for ($k = 0; $k -lt $doc.Folder.Items().Count; $k++) {
    $cand = $doc.Folder.Items().Item($k)
    if ($cand.Name -eq 'T037.xlsx') { $doc.SelectItem($cand, 1); break }
  }
}
[Win32.VNative]::SetCursorPos(400, 60) | Out-Null
Start-Sleep -Milliseconds 1000
Save-Shot (Join-Path $out 'explorer-list-select.png')
Log 'explorer list select captured'


# Explorer rename reference in Details and Tiles, from the same sample folder
try { $ew.Quit() } catch {}
Start-Sleep -Seconds 1
$shell.Open($sample)
$ew = $null
for ($i = 0; $i -lt 40 -and -not $ew; $i++) {
  $ew = $shell.Windows() | Where-Object { $_.LocationURL -like '*cmpfix/sample*' } | Select-Object -First 1
  if (-not $ew) { Start-Sleep -Milliseconds 500 }
}
if (-not $ew) { throw 'Explorer sample window not found' }
$eh = [IntPtr]$ew.HWND
[Win32.VNative]::SetForegroundWindow($eh) | Out-Null
[Win32.VNative]::MoveWindow($eh, 0, 0, $winW, $winH, $true) | Out-Null
Start-Sleep -Seconds 1
foreach ($mode in @(@{ Name = 'details'; Fvm = 4 }, @{ Name = 'tiles'; Fvm = 6 })) {
  $ew.Document.CurrentViewMode = [int]$mode.Fvm
  [Win32.VNative]::SetForegroundWindow($eh) | Out-Null
  Start-Sleep -Milliseconds 1800
  $rootEl = [System.Windows.Automation.AutomationElement]::FromHandle($eh)
  $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $longName)
  $el = $rootEl.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cond)
  if (-not $el) { throw "Explorer item not found: $($mode.Name)" }
  $r = $el.Current.BoundingRectangle
  [Win32.VNative]::SetCursorPos([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)) | Out-Null
  Start-Sleep -Milliseconds 150
  [Win32.VNative]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
  [Win32.VNative]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 400
  [Win32.VNative]::SetForegroundWindow($eh) | Out-Null
  [System.Windows.Forms.SendKeys]::SendWait('{F2}')
  Start-Sleep -Milliseconds 1000
  Save-Shot (Join-Path $out "explorer-$($mode.Name)-rename-long.png")
  Log "explorer $($mode.Name) rename captured"
  [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
  Start-Sleep -Milliseconds 500
}
try { $ew.Quit() } catch {}

# ---------------------------------------------------------------- compose comparison sheets
function Compose-Pair([string]$Title, [string]$Left, [string]$Right, [string]$OutPath) {
  $headerH = 44; $labelH = 34; $W = $winW * 2; $H = $headerH + $labelH + $winH
  $bmp = New-Object System.Drawing.Bitmap $W, $H
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  try {
    $g.Clear([System.Drawing.Color]::FromArgb(243, 243, 243))
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::ClearTypeGridFit
    $fh = New-Object System.Drawing.Font('Segoe UI', 15, [System.Drawing.FontStyle]::Bold)
    $fl = New-Object System.Drawing.Font('Segoe UI', 11, [System.Drawing.FontStyle]::Bold)
    $sf = New-Object System.Drawing.StringFormat; $sf.Alignment = [System.Drawing.StringAlignment]::Center; $sf.LineAlignment = [System.Drawing.StringAlignment]::Center
    $sfl = New-Object System.Drawing.StringFormat; $sfl.LineAlignment = [System.Drawing.StringAlignment]::Center
    $g.FillRectangle([System.Drawing.Brushes]::Black, 0, 0, $W, $headerH)
    $g.DrawString('Windows Explorer', $fh, [System.Drawing.Brushes]::White, [System.Drawing.RectangleF]::new(0, 0, $winW, $headerH), $sf)
    $g.DrawString('Files v1.3.0 (fixed)', $fh, [System.Drawing.Brushes]::White, [System.Drawing.RectangleF]::new($winW, 0, $winW, $headerH), $sf)
    $g.FillRectangle((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(225,228,232))), 0, $headerH, $W, $labelH)
    $g.DrawString($Title, $fl, [System.Drawing.Brushes]::Black, [System.Drawing.RectangleF]::new(14, $headerH, $W - 28, $labelH), $sfl)
    $a = [System.Drawing.Image]::FromFile($Left); $b = [System.Drawing.Image]::FromFile($Right)
    try { $g.DrawImageUnscaled($a, 0, $headerH + $labelH); $g.DrawImageUnscaled($b, $winW, $headerH + $labelH) } finally { $a.Dispose(); $b.Dispose() }
    $pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(150,150,150)), 1
    $g.DrawLine($pen, $winW, $headerH + $labelH, $winW, $H); $pen.Dispose()
  } finally { $g.Dispose() }
  $bmp.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
}
function Compose-Scroll([string]$Layout, [string]$Before, [string]$After, [string]$OutPath) {
  $W = $winW * 2; $headerH = 40; $H = 3 * 40 + 2 * $winH
  $bmp = New-Object System.Drawing.Bitmap $W, $H
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  try {
    $g.Clear([System.Drawing.Color]::FromArgb(243,243,243))
    $fl = New-Object System.Drawing.Font('Segoe UI', 12, [System.Drawing.FontStyle]::Bold)
    $sfl = New-Object System.Drawing.StringFormat; $sfl.LineAlignment = [System.Drawing.StringAlignment]::Center
    $y = 0
    $g.FillRectangle([System.Drawing.Brushes]::Black, 0, $y, $W, $headerH)
    $sf = New-Object System.Drawing.StringFormat; $sf.Alignment = [System.Drawing.StringAlignment]::Center; $sf.LineAlignment = [System.Drawing.StringAlignment]::Center
    $g.DrawString($Layout, (New-Object System.Drawing.Font('Segoe UI', 13, [System.Drawing.FontStyle]::Bold)), [System.Drawing.Brushes]::White, [System.Drawing.RectangleF]::new(0, $y, $W, $headerH), $sf)
    $y += $headerH
    foreach ($pair in @(@('before scrolling', $Before), @('after mouse wheel ×8', $After))) {
      $g.FillRectangle((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(225,228,232))), 0, $y, $W, 40)
      $g.DrawString($pair[0], $fl, [System.Drawing.Brushes]::Black, [System.Drawing.RectangleF]::new(14, $y, $W - 28, 40), $sfl)
      $y += 40
      $img = [System.Drawing.Image]::FromFile($pair[1])
      try { $g.DrawImageUnscaled($img, 0, $y) } finally { $img.Dispose() }
      $y += $winH
    }
  } finally { $g.Dispose() }
  $bmp.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
}

Compose-Pair 'Details — rename editing — long filename' (Join-Path $out 'explorer-details-rename-long.png') (Join-Path $out 'files-details-rename-long.png') (Join-Path $out 'compare-details-rename.png')
Compose-Pair 'Tiles — rename editing — long filename (wrapped lines centered)' (Join-Path $out 'explorer-tiles-rename-long.png') (Join-Path $out 'files-tiles-rename-long.png') (Join-Path $out 'compare-tiles-rename.png')
Compose-Pair 'List — selected item — icon inset and selection box' (Join-Path $out 'explorer-list-select.png') (Join-Path $out 'files-list-select.png') (Join-Path $out 'compare-list-select.png')
foreach ($tag in @('extra_large', 'large', 'medium')) {
  Compose-Scroll $tag (Join-Path $out "files-$tag-before.png") (Join-Path $out "files-$tag-after.png") (Join-Path $out "compare-scroll-$tag.png")
}
Get-ChildItem -LiteralPath $out -File | Select-Object Name, Length
