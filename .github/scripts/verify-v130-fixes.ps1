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
  'G_readme.txt', 'H_long_name_without_extension_many_words_for_truncation_check', 'I_short2.txt'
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
$cfg = New-Config 'list' $listDir $modeDefs['list']
Start-Files $cfg "/select,`"$(Join-Path $listDir 'T037.xlsx')`"" 'list' | Out-Null
Save-Shot (Join-Path $out 'files-list-select.png')
Log 'list select captured'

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
    Start-Sleep -Milliseconds 120
  }
  Start-Sleep -Milliseconds 1200
  Save-Shot $after
  $diff = Shot-Diff $before $after
  Log "$tag wheel scroll screenshot diff samples: $diff"
}
Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Get-ChildItem -LiteralPath $out -File | Select-Object Name, Length
