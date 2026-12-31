# Full UI Automation measurement of Windows 11 Explorer's eight views.
# Captures, on a real Windows runner at 96 DPI:
#   - window / Items View / header / scrollbar rectangles
#   - every visible ListItem rectangle (all items)
#   - every child control of the first N items (type, rect, value)
#   - for child Text/Edit controls: UIA TextPattern attributes (font name, size in pt,
#     weight, italic, underline, foreground/background colour, alignment) plus the
#     per-line bounding rectangles from TextPatternRange.GetBoundingRectangles()
#   - screenshots for cross-checking
# Runs compact=1 and compact=0, two sample folders, and several window sizes so
# column/row formulas can be derived instead of guessed.

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type -Namespace FPN -Name Native -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
[StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int X, int Y, int W, int H, bool bRepaint);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT r);
[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hWnd, out RECT r);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT p);
[DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hWnd);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
public static int[] WinRect(IntPtr h) { RECT r; GetWindowRect(h, out r); return new int[] { r.Left, r.Top, r.Right, r.Bottom }; }
public static int[] Client(IntPtr h) { RECT r; GetClientRect(h, out r); return new int[] { r.Left, r.Top, r.Right, r.Bottom }; }
public static int[] ClientOrigin(IntPtr h) { POINT p; p.X = 0; p.Y = 0; ClientToScreen(h, ref p); return new int[] { p.X, p.Y }; }
'@
[FPN.Native]::SetProcessDPIAware() | Out-Null

$AE = [System.Windows.Automation.AutomationElement]
$CT = [System.Windows.Automation.ControlType]
$TS = [System.Windows.Automation.TreeScope]
$TP = [System.Windows.Automation.TextPattern]
$VP = [System.Windows.Automation.ValuePattern]
$SIP = [System.Windows.Automation.SelectionItemPattern]

function R2([double]$v) { return [math]::Round($v, 2) }

# Resolve the static TextPattern attribute ids reflectively so a missing member on a
# different .NET build only drops that attribute instead of aborting the probe.
$attrDefs = @()
$attrPairs = @(
  @('font_name', 'FontNameAttribute'),
  @('font_size_pt', 'FontSizeAttribute'),
  @('font_weight', 'FontWeightAttribute'),
  @('italic', 'IsItalicAttribute'),
  @('underline', 'UnderlineStyleAttribute'),
  @('fg', 'ForegroundColorAttribute'),
  @('bg', 'BackgroundColorAttribute'),
  @('h_align', 'HorizontalTextAlignmentAttribute'),
  @('v_align', 'VerticalTextAlignmentAttribute'),
  @('is_hidden', 'IsHiddenAttribute'),
  @('cap_style', 'CapStyleAttribute'),
  @('culture', 'CultureAttribute')
)
$bind = [System.Reflection.BindingFlags]'Public,Static'
foreach ($pair in $attrPairs) {
  $prop = $TP.GetProperty($pair[1], $bind)
  if ($prop) {
    $id = $prop.GetValue($null)
    $attrDefs += @{ key = $pair[0]; id = $id }
  } else {
    $field = $TP.GetField($pair[1], $bind)
    if ($field) {
      $id = $field.GetValue($null)
      $attrDefs += @{ key = $pair[0]; id = $id }
    }
  }
}
Write-Host "text attribute ids resolved: $($attrDefs.Count)"

function Norm-Attr($v) {
  if ($null -eq $v) { return $null }
  if ($v -is [string] -or $v -is [int] -or $v -is [long] -or $v -is [double] -or $v -is [single] -or $v -is [bool]) { return $v }
  try { return [string]$v } catch { return '<unprintable>' }
}

function Get-AttrMap($range) {
  $attrs = [ordered]@{}
  foreach ($def in $attrDefs) {
    try {
      $v = $range.GetAttributeValue([int]$def.id)
      $attrs[$def.key] = Norm-Attr $v
    } catch {
      $attrs[$def.key] = 'ERR: ' + $_.Exception.Message
    }
  }
  return $attrs
}

function Rect-List($rects) {
  $out = @()
  if ($null -ne $rects) {
    try {
      for ($i = 0; $i + 3 -lt $rects.Length; $i += 4) {
        $out += [ordered]@{ x = R2 $rects[$i]; y = R2 $rects[$i + 1]; w = R2 $rects[$i + 2]; h = R2 $rects[$i + 3] }
      }
    } catch {}
  }
  return $out
}

function Get-TextInfo($el) {
  $res = [ordered]@{ ok = $false }
  try {
    $tp = $el.GetCurrentPattern($TP::Pattern)
    if ($null -eq $tp) { $res.error = 'no TextPattern'; return $res }
    $res.ok = $true
    $doc = $tp.DocumentRange
    try { $res.full_text = $doc.GetText(800) } catch { $res.full_text_err = $_.Exception.Message }
    try { $res.lines = Rect-List ($doc.GetBoundingRectangles()) } catch { $res.lines_err = $_.Exception.Message }
    try { $res.attrs = Get-AttrMap $doc } catch { $res.attrs_err = $_.Exception.Message }
    try {
      $sels = $tp.GetSelection()
      $selArr = @()
      if ($null -ne $sels) {
        foreach ($s in $sels) {
          $sd = [ordered]@{}
          try { $sd.text = $s.GetText(500) } catch { $sd.text_err = $_.Exception.Message }
          try { $sd.rects = Rect-List ($s.GetBoundingRectangles()) } catch { $sd.rects_err = $_.Exception.Message }
          try { $sd.attrs = Get-AttrMap $s } catch {}
          $selArr += $sd
        }
      }
      $res.selection = $selArr
    } catch { $res.selection_err = $_.Exception.Message }
  } catch {
    $res.error = $_.Exception.Message
  }
  return $res
}

function Get-Value($el) {
  try {
    $vp = $el.GetCurrentPattern($VP::Pattern)
    if ($vp) { return [string]$vp.Current.Value }
  } catch {}
  return $null
}

function Get-Items($itemsView, [int]$maxDetail) {
  $rows = @()
  if ($null -eq $itemsView) { return $rows }
  $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $CT::ListItem)
  $found = $itemsView.FindAll($TS::Descendants, $cond)
  $idx = 0
  foreach ($it in $found) {
    try {
      $c = $it.Current
      $r = $c.BoundingRectangle
    } catch { continue }
    if ($r.Width -le 0 -or $r.Height -le 0) { continue }
    $item = [ordered]@{
      index = $idx; name = $c.Name; aid = $c.AutomationId
      x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height
    }
    try {
      $sip = $it.GetCurrentPattern($SIP::Pattern)
      if ($sip) { $item.is_selected = [bool]$sip.Current.IsSelected }
    } catch {}
    $children = @()
    if ($idx -lt $maxDetail) {
      try {
        $all = $it.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $n = 0
        foreach ($ch in $all) {
          try {
            $cc = $ch.Current
            $cr = $cc.BoundingRectangle
            $ct = $cc.ControlType.ProgrammaticName
          } catch { continue }
          if ($cr.Width -le 0 -or $cr.Height -le 0) { continue }
          $node = [ordered]@{
            type = $ct; name = $cc.Name; aid = $cc.AutomationId; cls = $cc.ClassName
            x = R2 $cr.X; y = R2 $cr.Y; w = R2 $cr.Width; h = R2 $cr.Height
          }
          if ($ct -match 'Text|Edit|Document') {
            try {
              $node.offscreen = [bool]$cc.IsOffscreen
              $node.focusable = [bool]$cc.IsKeyboardFocusable
              $node.focused = [bool]$cc.HasKeyboardFocus
            } catch {}
            $val = Get-Value $ch
            if ($null -ne $val) { $node.value = $val }
            $node.text = Get-TextInfo $ch
          }
          $children += $node
          $n++
          if ($n -ge 40) { break }
        }
      } catch {}
    }
    $item.children = $children
    $rows += $item
    $idx++
  }
  return $rows
}

function Get-Tree($el, [int]$maxDepth, [int]$maxNodes) {
  $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
  $out = New-Object System.Collections.ArrayList
  $stack = New-Object System.Collections.Stack
  $stack.Push(@($el, 0))
  while ($stack.Count -gt 0 -and $out.Count -lt $maxNodes) {
    $pair = $stack.Pop()
    $node = $pair[0]
    $depth = [int]$pair[1]
    try { $c = $node.Current; $r = $c.BoundingRectangle } catch { continue }
    [void]$out.Add([ordered]@{
      depth = $depth; type = $c.ControlType.ProgrammaticName; name = $c.Name
      aid = $c.AutomationId; cls = $c.ClassName
      x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height
    })
    if ($depth -lt $maxDepth) {
      try {
        $child = $walker.GetFirstChild($node)
        $kids = New-Object System.Collections.ArrayList
        while ($null -ne $child -and $kids.Count -lt 150) {
          [void]$kids.Add($child)
          $child = $walker.GetNextSibling($child)
        }
        for ($k = $kids.Count - 1; $k -ge 0; $k--) { $stack.Push(@($kids[$k], ($depth + 1))) }
      } catch {}
    }
  }
  return $out.ToArray()
}

function Find-ByName($root, [string]$name) {
  try {
    $cond = New-Object System.Windows.Automation.PropertyCondition($AE::NameProperty, $name)
    return $root.FindFirst($TS::Descendants, $cond)
  } catch { return $null }
}

function Find-ByClass($root, [string]$cls) {
  try {
    $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ClassNameProperty, $cls)
    return $root.FindFirst($TS::Descendants, $cond)
  } catch { return $null }
}

function Get-ViewParts($rootEl) {
  $info = [ordered]@{}
  $iv = Find-ByName $rootEl 'Items View'
  if ($iv) {
    $r = $iv.Current.BoundingRectangle
    $info.items_view = [ordered]@{ x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height }
  }
  $sfv = Find-ByName $rootEl 'Shell Folder View'
  if ($sfv) {
    $r = $sfv.Current.BoundingRectangle
    $info.shell_folder_view = [ordered]@{ x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height }
  }
  $sbs = @()
  foreach ($cls in @('LineVScrollBar', 'LineHScrollBar')) {
    $sb = Find-ByClass $rootEl $cls
    if ($sb) {
      $r = $sb.Current.BoundingRectangle
      $sbs += [ordered]@{ cls = $cls; name = $sb.Current.Name; aid = $sb.Current.AutomationId; x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height }
    }
  }
  $info.scrollbars = $sbs
  $hdr = Find-ByName $rootEl 'Header'
  if ($hdr) {
    $r = $hdr.Current.BoundingRectangle
    $hinfo = [ordered]@{ x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height; columns = @() }
    try {
      $cols = $hdr.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
      foreach ($col in $cols) {
        try {
          $cc = $col.Current
          if ($cc.ControlType.ProgrammaticName -ne 'ControlType.SplitButton' -and $cc.ControlType.ProgrammaticName -ne 'ControlType.HeaderItem') { continue }
          $cr = $cc.BoundingRectangle
          $hinfo.columns += [ordered]@{ type = $cc.ControlType.ProgrammaticName; name = $cc.Name; aid = $cc.AutomationId; x = R2 $cr.X; y = R2 $cr.Y; w = R2 $cr.Width; h = R2 $cr.Height }
        } catch {}
      }
    } catch {}
    $info.header = $hinfo
  }
  return $info
}

function Clear-Selection($itemsView) {
  if ($null -eq $itemsView) { return }
  try {
    $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $CT::ListItem)
    $items = $itemsView.FindAll($TS::Descendants, $cond)
    foreach ($it in $items) {
      try {
        $sip = $it.GetCurrentPattern($SIP::Pattern)
        if ($sip -and $sip.Current.IsSelected) { $sip.RemoveFromSelection() }
      } catch {}
    }
  } catch {}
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

function Send-ViewKey([int]$n) {
  $vk = [byte](0x30 + $n)
  [FPN.Native]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero)
  [FPN.Native]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero)
  [FPN.Native]::keybd_event($vk, 0, 0, [UIntPtr]::Zero)
  [FPN.Native]::keybd_event($vk, 0, 2, [UIntPtr]::Zero)
  [FPN.Native]::keybd_event(0x10, 0, 2, [UIntPtr]::Zero)
  [FPN.Native]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 200
}

$root = 'C:\probe\full-layout'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
$shots = Join-Path $root 'shots'
New-Item -ItemType Directory -Path $shots -Force | Out-Null
$mix = Join-Path $root 'mix'
$short = Join-Path $root 'short'
New-Item -ItemType Directory -Path $mix -Force | Out-Null
New-Item -ItemType Directory -Path $short -Force | Out-Null
$when = [datetime]'2026-12-30T13:09:00'
$names = @(
  'A_This_is_a_long_file_name_that_wraps_over_two_lines_in_tiles_and_icon_views_0123456789.xlsx',
  'B_Second_long_file_name_that_wraps_over_two_lines_in_tiles_view_abcdefghijklmnop.xlsx',
  'C_short.xlsx',
  'D_short.xlsx',
  'E_Medium_length_name_for_testing.xlsx'
)
foreach ($n in $names) { Set-Content -LiteralPath (Join-Path $mix $n) -Value 'x' }
1..30 | ForEach-Object { Set-Content -LiteralPath (Join-Path $mix ('S{0:d3}.xlsx' -f $_)) -Value 'x' }
New-Item -ItemType Directory -Path (Join-Path $mix 'Folder_Long_Name_that_wraps_over_two_lines_in_tiles_view_0123456789') -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $mix 'Folder_Short') -Force | Out-Null
Get-ChildItem $mix | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }
1..40 | ForEach-Object { Set-Content -LiteralPath (Join-Path $short ('T{0:d3}.xlsx' -f $_)) -Value 'x' }
Get-ChildItem $short | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }

$advanced = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
Set-ItemProperty -Path $advanced -Name HideFileExt -Value 0 -Type DWord

# Environment: Windows build, DPI, system fonts.
$cv = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$envRec = [ordered]@{
  host = $env:COMPUTERNAME
  os_caption = (Get-CimInstance Win32_OperatingSystem).Caption
  build = [string]$cv.CurrentBuild
  ubr = $cv.UBR
  display_version = $cv.DisplayVersion
  powershell = $PSVersionTable.PSVersion.ToString()
  attribute_count = $attrDefs.Count
  attribute_keys = @($attrDefs | ForEach-Object { $_.key })
  system_fonts = [ordered]@{}
}
try {
  foreach ($fn in @('IconTitleFont', 'MessageBoxFont', 'DefaultFont', 'DialogFont')) {
    $f = [System.Drawing.SystemFonts]::$fn
    if ($f) {
      $envRec.system_fonts[$fn] = [ordered]@{ name = $f.Name; size = $f.Size; size_pt = $f.SizeInPoints; height_px = $f.Height; unit = [string]$f.Unit; style = [string]$f.Style }
    }
  }
} catch { $envRec.system_fonts_err = $_.Exception.Message }
$envRec | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $root 'env.json') -Encoding UTF8

$modes = @(
  [ordered]@{ Name = 'extra_large'; Key = 1; Fvm = 1; IconSize = 256 },
  [ordered]@{ Name = 'large'; Key = 2; Fvm = 1; IconSize = 96 },
  [ordered]@{ Name = 'medium'; Key = 3; Fvm = 1; IconSize = 48 },
  [ordered]@{ Name = 'small'; Key = 4; Fvm = 2; IconSize = 16 },
  [ordered]@{ Name = 'list'; Key = 5; Fvm = 3; IconSize = $null },
  [ordered]@{ Name = 'details'; Key = 6; Fvm = 4; IconSize = $null },
  [ordered]@{ Name = 'tiles'; Key = 7; Fvm = 6; IconSize = $null },
  [ordered]@{ Name = 'content'; Key = 8; Fvm = 8; IconSize = $null }
)

function Open-Explorer([string]$dir, [string]$tag) {
  $shell = New-Object -ComObject Shell.Application
  $shell.Open($dir)
  $w = $null
  for ($i = 0; $i -lt 50 -and -not $w; $i++) {
    try { $w = $shell.Windows() | Where-Object { $_.LocationURL -like "*full-layout/$tag*" } | Select-Object -First 1 } catch {}
    if (-not $w) { Start-Sleep -Milliseconds 400 }
  }
  if (-not $w) { throw "Explorer window not found (tag=$tag)" }
  return $w
}

function Focus-List($w) {
  $eh = [IntPtr]$w.HWND
  [FPN.Native]::SetForegroundWindow($eh) | Out-Null
  Start-Sleep -Milliseconds 150
  $wr = [FPN.Native]::WinRect($eh)
  $cx = [int]($wr[0] + ($wr[2] - $wr[0]) * 0.68)
  $cy = [int]($wr[1] + ($wr[3] - $wr[1]) * 0.82)
  [FPN.Native]::SetCursorPos($cx, $cy) | Out-Null
  [FPN.Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
  [FPN.Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 400
  [FPN.Native]::SetForegroundWindow($eh) | Out-Null
  [FPN.Native]::SetCursorPos(512, 10) | Out-Null
}

function Switch-View($w, $m) {
  $eh = [IntPtr]$w.HWND
  [FPN.Native]::SetForegroundWindow($eh) | Out-Null
  Start-Sleep -Milliseconds 200
  Send-ViewKey $m.Key
  Start-Sleep -Milliseconds 1400
  $doc = $w.Document
  $vm = -99; $isz = -1
  try { $vm = [int]$doc.CurrentViewMode } catch {}
  try { $isz = [int]$doc.IconSize } catch {}
  $via = 'key'
  $okVm = ($vm -eq $m.Fvm) -or ($m.Fvm -eq 6 -and $vm -eq 7)
  $okIsz = ($null -eq $m.IconSize) -or ($isz -eq $m.IconSize)
  if (-not ($okVm -and $okIsz)) {
    try { $doc.CurrentViewMode = [int]$m.Fvm } catch {}
    if ($null -ne $m.IconSize) { try { $doc.IconSize = [int]$m.IconSize } catch {} }
    Start-Sleep -Milliseconds 1500
    try { $vm = [int]$doc.CurrentViewMode } catch {}
    try { $isz = [int]$doc.IconSize } catch {}
    $via = 'key+com'
  }
  Start-Sleep -Milliseconds 350
  return @{ vm = $vm; isz = $isz; via = $via }
}

function Capture($w, [int]$compact, [string]$sample, $m, [string]$sizeTag, $sw) {
  $eh = [IntPtr]$w.HWND
  $rootEl = $AE::FromHandle($eh)
  $wr = [FPN.Native]::WinRect($eh)
  $cr = [FPN.Native]::Client($eh)
  $co = [FPN.Native]::ClientOrigin($eh)
  $dpi = [FPN.Native]::GetDpiForWindow($eh)
  $sb = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $parts = Get-ViewParts $rootEl
  $iv = Find-ByName $rootEl 'Items View'
  $items = @(Get-Items $iv 12)
  $shotName = "c{0}-{1}-{2}-{3}.png" -f $compact, $sample, $m.Name, $sizeTag
  $shotPath = Join-Path $shots $shotName
  Save-Screen $shotPath
  $rec = [ordered]@{
    use_compact = $compact
    sample = $sample
    mode = $m.Name
    key = "ctrl+shift+$($m.Key)"
    via = $sw.via
    view_mode = $sw.vm
    icon_size = $sw.isz
    size_tag = $sizeTag
    window = [ordered]@{
      left = $wr[0]; top = $wr[1]; right = $wr[2]; bottom = $wr[3]
      w = ($wr[2] - $wr[0]); h = ($wr[3] - $wr[1])
      client_x = $co[0]; client_y = $co[1]; client_w = $cr[2]; client_h = $cr[3]; dpi = $dpi
    }
    screen = [ordered]@{ w = $sb.Width; h = $sb.Height }
    parts = $parts
    items = $items
    screenshot = $shotName
  }
  $out = Join-Path $root ("c{0}-{1}-{2}-{3}.json" -f $compact, $sample, $m.Name, $sizeTag)
  $rec | ConvertTo-Json -Depth 14 | Set-Content $out -Encoding UTF8
  Write-Host ("compact={0} sample={1} mode={2} size={3} items={4}" -f $compact, $sample, $m.Name, $sizeTag, $items.Count)
}

foreach ($compact in @(1, 0)) {
  Set-ItemProperty -Path $advanced -Name UseCompactMode -Value $compact -Type DWord
  Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Seconds 2
  Start-Process explorer.exe
  Start-Sleep -Seconds 5

  $sampleDefs = @()
  if ($compact -eq 1) {
    $sampleDefs += [ordered]@{ tag = 'mix'; dir = $mix; sizes = @(@{ tag = '1024x740'; W = 1024; H = 740 }) }
    $sampleDefs += [ordered]@{ tag = 'short'; dir = $short; sizes = @(
      @{ tag = '1024x740'; W = 1024; H = 740 },
      @{ tag = '860x700'; W = 860; H = 700 },
      @{ tag = '720x700'; W = 720; H = 700 },
      @{ tag = '1024x560'; W = 1024; H = 560 }
    ) }
  } else {
    $sampleDefs += [ordered]@{ tag = 'mix'; dir = $mix; sizes = @(@{ tag = '1024x740'; W = 1024; H = 740 }) }
    $sampleDefs += [ordered]@{ tag = 'short'; dir = $short; sizes = @(@{ tag = '1024x740'; W = 1024; H = 740 }) }
  }

  foreach ($sd in $sampleDefs) {
    $w = Open-Explorer $sd.dir $sd.tag
    $eh = [IntPtr]$w.HWND
    [FPN.Native]::SetForegroundWindow($eh) | Out-Null
    foreach ($sz in $sd.sizes) {
      [FPN.Native]::MoveWindow($eh, 0, 0, [int]$sz.W, [int]$sz.H, $true) | Out-Null
      Start-Sleep -Milliseconds 700
      Focus-List $w
      foreach ($m in $modes) {
        $sw = Switch-View $w $m
        $rootEl = $AE::FromHandle($eh)
        $iv = Find-ByName $rootEl 'Items View'
        Clear-Selection $iv
        Start-Sleep -Milliseconds 150
        # record switch state into the capture by re-reading after a moment
        Capture $w $compact $sd.tag $m $sz.tag $sw
      }
    }
    try { $w.Quit() } catch {}
    Start-Sleep -Seconds 1
  }
}
Write-Host 'LAYOUT DONE'
