# Real-Windows UIA comparison of Explorer's List vs Files' List: row pitch, column gap,
# icon/text offsets and selection rect (with T003.xlsx selected), same folder & window size.
# Facts only; nothing in the app is changed here. Results: list-spacing.json + evidence/*.png.

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type -Namespace LSP -Name Native -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int X, int Y, int W, int H, bool bRepaint);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT r);
public static int[] WinRect(IntPtr h) { RECT r; GetWindowRect(h, out r); return new int[] { r.Left, r.Top, r.Right, r.Bottom }; }
public static void LeftClick(int x, int y) { SetCursorPos(x, y); mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero); mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero); }
'@
[LSP.Native]::SetProcessDPIAware() | Out-Null

$AE = [System.Windows.Automation.AutomationElement]
$CT = [System.Windows.Automation.ControlType]
$TS = [System.Windows.Automation.TreeScope]
$SIP = [System.Windows.Automation.SelectionItemPattern]

function R2([double]$v) { return [math]::Round($v, 2) }
function Rect($r) {
  if ($null -eq $r) { return $null }
  return [ordered]@{ x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height }
}
function Save-Screen([string]$Path) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  try {
    $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
  } finally { $g.Dispose(); $bmp.Dispose() }
}
function Get-Items([IntPtr]$hwnd) {
  $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
  if ($null -eq $root) { return @() }
  $cond = New-Object System.Windows.Automation.PropertyCondition($AE::NameProperty, 'T001.xlsx')
  $sample = $root.FindFirst($TS::Descendants, $cond)
  if ($null -eq $sample) { return @() }
  # Walk up to the Items View (the closest ancestor that contains many items), then collect its ListItems.
  $parent = $sample.Parent
  for ($i = 0; $i -lt 6 -and $null -ne $parent; $i++) {
    $kids = $parent.FindAll($TS::Children, [System.Windows.Automation.Condition]::TrueCondition)
    if ($kids.Count -ge 10) { break }
    $parent = $parent.Parent
  }
  $listCond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $CT::ListItem)
  $all = $parent.FindAll($TS::Descendants, $listCond)
  $out = @()
  foreach ($el in $all) {
    try {
      $c = $el.Current
      if ($c.Name -notmatch '^T\d{3}\.xlsx$') { continue }
      $sel = $false
      try { $sel = $el.GetCurrentPattern($SIP::Pattern).Current.IsSelected } catch {}
      $children = @()
      $ccs = $el.FindAll($TS::Children, [System.Windows.Automation.Condition]::TrueCondition)
      foreach ($cc in $ccs) {
        try {
          $k = $cc.Current
          $children += [ordered]@{ name = $k.Name; type = $k.ControlType.ProgrammaticName; rect = Rect $k.BoundingRectangle }
        } catch {}
      }
      $out += [ordered]@{ name = $c.Name; rect = Rect $c.BoundingRectangle; selected = $sel; children = $children }
    } catch {}
  }
  return $out
}
function Select-Item([IntPtr]$hwnd, [string]$name) {
  $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
  $cond = New-Object System.Windows.Automation.PropertyCondition($AE::NameProperty, $name)
  $el = $root.FindFirst($TS::Descendants, $cond)
  if ($null -eq $el) { return 'not-found' }
  try {
    $p = $el.GetCurrentPattern($SIP::Pattern)
    if ($null -ne $p) { $p.Select(); return 'uia-select' }
  } catch {}
  $r = $el.Current.BoundingRectangle
  [LSP.Native]::SetForegroundWindow($hwnd) | Out-Null
  Start-Sleep -Milliseconds 250
  [LSP.Native]::LeftClick([int]($r.X + $r.Width * 0.75), [int]($r.Y + $r.Height * 0.5))
  Start-Sleep -Milliseconds 400
  return 'mouse-click'
}
function Measure-List([string]$label, [IntPtr]$hwnd, [string]$png) {
  $wr = [LSP.Native]::WinRect($hwnd)
  $before = @(Get-Items $hwnd)
  $how = Select-Item $hwnd 'T003.xlsx'
  Start-Sleep -Milliseconds 600
  $after = @(Get-Items $hwnd)
  Save-Screen $png
  $col1 = @($after | Where-Object { $_.rect -and [math]::Abs($_.rect.x - $after[0].rect.x) -lt 2 } | Sort-Object { $_.rect.y } | Select-Object -First 12)
  $pitches = @()
  for ($i = 1; $i -lt $col1.Count; $i++) { $pitches += R2 ($col1[$i].rect.y - $col1[$i - 1].rect.y) }
  $firstRow = @($after | Where-Object { $_.rect -and [math]::Abs($_.rect.y - $col1[0].rect.y) -lt 2 } | Sort-Object { $_.rect.x })
  $colGaps = @()
  for ($i = 1; $i -lt $firstRow.Count; $i++) {
    $a = $firstRow[$i - 1]; $b = $firstRow[$i]
    $colGaps += R2 ($b.rect.x - ($a.rect.x + $a.rect.w))
  }
  $sel = @($after | Where-Object { $_.selected })
  $t001 = $after | Where-Object { $_.name -eq 'T001.xlsx' } | Select-Object -First 1
  return [ordered]@{
    label = $label
    window_rect = $wr
    how_selected = $how
    item_count = $after.Count
    first_item = $t001
    first_column = $col1 | Select-Object -First 8
    row_pitches = $pitches
    first_row = $firstRow | Select-Object -First 8
    column_gaps = $colGaps
    selected = $sel
    before_count = $before.Count
  }
}

$ws = $env:GITHUB_WORKSPACE
New-Item -ItemType Directory (Join-Path $ws 'list-spacing-evidence') -Force | Out-Null
New-Item -ItemType Directory 'C:\list-spacing' -Force | Out-Null
$folder = 'C:\list-spacing\short'
New-Item -ItemType Directory $folder -Force | Out-Null
1..684 | ForEach-Object {
  [IO.File]::WriteAllBytes((Join-Path $folder ('T{0:D3}.xlsx' -f $_)), (New-Object byte[] 2048))
}

# Explorer: compact mode on, List view, same window size.
$advanced = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
Set-ItemProperty -Path $advanced -Name UseCompactMode -Value 1 -Type DWord
Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
Start-Process explorer.exe
Start-Sleep -Seconds 5
$shell = New-Object -ComObject Shell.Application
$shell.Open($folder)
$ex = $null
for ($i = 0; $i -lt 40 -and -not $ex; $i++) {
  $ex = $shell.Windows() | Where-Object { $_.LocationURL -like '*list-spacing/short*' } | Select-Object -First 1
  if (-not $ex) { Start-Sleep -Milliseconds 400 }
}
if (-not $ex) { throw 'Explorer window not found' }
$eh = [IntPtr]$ex.HWND
[LSP.Native]::MoveWindow($eh, 0, 0, 1024, 752, $true) | Out-Null
[LSP.Native]::SetForegroundWindow($eh) | Out-Null
Start-Sleep -Seconds 1
$ex.Document.CurrentViewMode = 3
Start-Sleep -Seconds 2
$exResult = Measure-List 'explorer' $eh (Join-Path $ws 'list-spacing-evidence/explorer-list.png')

# Files: default settings, List view, same window size.
$configDir = 'C:\list-spacing\data'
New-Item -ItemType Directory $configDir -Force | Out-Null
@(
  'default_view = "list"',
  'default_grid_size = 2',
  'default_row_size = 2',
  'default_spacing = 2',
  'compact_items = true',
  'list_columns_first = true',
  'square_corners = true',
  'explorer_defaults_version = 1'
) | Set-Content -Path "$configDir\settings.toml" -Encoding UTF8
$viewPrefs = @(1..8 | ForEach-Object { [pscustomobject]@{ text_px = 12; weight = 0 } })
$layout = [ordered]@{
  view = 4; view_kind = 2; sort = 'Name'; desc = $false; dirs_first = $true; files_first = $false
  row_size = 2; grid_size = 2; spacing = 2; group = 0; then = @(); view_prefs = $viewPrefs; geometry_version = 1
}
$layoutMap = [ordered]@{ 'c:\list-spacing\short' = $layout }
$layoutMap | ConvertTo-Json -Depth 10 | Set-Content -Path "$configDir\folder-layouts.json" -Encoding UTF8
Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1
$env:RUSTYFILES_CONFIG_DIR = $configDir
Start-Process 'C:\list\files\files.exe' -ArgumentList $folder | Out-Null
$filesWin = $null
for ($i = 0; $i -lt 40 -and -not $filesWin; $i++) {
  $filesWin = Get-Process Files -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
  if (-not $filesWin) { Start-Sleep -Milliseconds 400 }
}
if (-not $filesWin) { throw 'Files window not found' }
$fh = $filesWin.MainWindowHandle
[LSP.Native]::MoveWindow($fh, 0, 0, 1024, 752, $true) | Out-Null
[LSP.Native]::SetForegroundWindow($fh) | Out-Null
Start-Sleep -Seconds 3
$filesResult = Measure-List 'files' $fh (Join-Path $ws 'list-spacing-evidence/files-list.png')

$result = [ordered]@{
  folder = $folder
  window = '1024x752'
  explorer = $exResult
  files = $filesResult
}
$result | ConvertTo-Json -Depth 12 | Set-Content -Path (Join-Path $ws 'list-spacing.json') -Encoding UTF8
Write-Host 'list-spacing.json written'
