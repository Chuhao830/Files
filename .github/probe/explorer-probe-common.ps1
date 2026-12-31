# Shared helpers for the Explorer measurement probes (Windows 11, 96 DPI, UI Automation).
# Dot-source from a probe script: . "$PSScriptRoot\explorer-probe-common.ps1"

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing

if (-not ('FPU.Native' -as [type])) {
  Add-Type -Namespace FPU -Name Native -MemberDefinition @'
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
[DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint mapType);
[DllImport("user32.dll")] public static extern int GetSystemMetrics(int index);
public static int[] WinRect(IntPtr h) { RECT r; GetWindowRect(h, out r); return new int[] { r.Left, r.Top, r.Right, r.Bottom }; }
public static int[] Client(IntPtr h) { RECT r; GetClientRect(h, out r); return new int[] { r.Left, r.Top, r.Right, r.Bottom }; }
public static int[] ClientOrigin(IntPtr h) { POINT p; p.X = 0; p.Y = 0; ClientToScreen(h, ref p); return new int[] { p.X, p.Y }; }
public static void Wheel(int delta) { mouse_event(0x0800, 0, 0, unchecked((uint)delta), UIntPtr.Zero); }
public static void Key(byte vk, bool down) { keybd_event(vk, (byte)MapVirtualKey(vk, 0), down ? 0u : 2u, UIntPtr.Zero); }
public static void Click(int x, int y, uint down, uint up) { SetCursorPos(x, y); System.Threading.Thread.Sleep(30); mouse_event(down, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(30); mouse_event(up, 0, 0, 0, UIntPtr.Zero); }
public static void RightClick(int x, int y) { Click(x, y, 0x0008, 0x0010); }
public static void LeftClick(int x, int y) { Click(x, y, 0x0002, 0x0004); }
'@
}
[FPU.Native]::SetProcessDPIAware() | Out-Null

$AE = [System.Windows.Automation.AutomationElement]
$CT = [System.Windows.Automation.ControlType]
$TS = [System.Windows.Automation.TreeScope]
$TP = [System.Windows.Automation.TextPattern]
$VP = [System.Windows.Automation.ValuePattern]
$SIP = [System.Windows.Automation.SelectionItemPattern]
$IP = [System.Windows.Automation.InvokePattern]
$ECP = [System.Windows.Automation.ExpandCollapsePattern]

$attrDefs = @()
$attrPairs = @(
  @('font_name', 'FontNameAttribute'), @('font_size_pt', 'FontSizeAttribute'), @('font_weight', 'FontWeightAttribute'),
  @('italic', 'IsItalicAttribute'), @('underline', 'UnderlineStyleAttribute'), @('fg', 'ForegroundColorAttribute'),
  @('bg', 'BackgroundColorAttribute'), @('h_align', 'HorizontalTextAlignmentAttribute'), @('v_align', 'VerticalTextAlignmentAttribute'),
  @('is_hidden', 'IsHiddenAttribute'), @('cap_style', 'CapStyleAttribute'), @('culture', 'CultureAttribute')
)
$bind = [System.Reflection.BindingFlags]'Public,Static'
foreach ($pair in $attrPairs) {
  $prop = $TP.GetProperty($pair[1], $bind)
  if ($prop) { $attrDefs += @{ key = $pair[0]; id = $prop.GetValue($null) } }
  else {
    $field = $TP.GetField($pair[1], $bind)
    if ($field) { $attrDefs += @{ key = $pair[0]; id = $field.GetValue($null) } }
  }
}

function R2([double]$v) { return [math]::Round($v, 2) }
function Ensure-Dir([string]$p) { New-Item -ItemType Directory -Path $p -Force | Out-Null }
function Save-Json($obj, [string]$path) { $obj | ConvertTo-Json -Depth 16 | Set-Content -LiteralPath $path -Encoding UTF8 }
function Save-Text([string]$text, [string]$path) { Set-Content -LiteralPath $path -Value $text -Encoding UTF8 }
function Log([string]$msg) { Write-Host ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $msg) }

function Norm-Attr($v) {
  if ($null -eq $v) { return $null }
  if ($v -is [string] -or $v -is [int] -or $v -is [long] -or $v -is [double] -or $v -is [single] -or $v -is [bool]) { return $v }
  try { return [string]$v } catch { return '<unprintable>' }
}
function Get-AttrMap($range) {
  $attrs = [ordered]@{}
  foreach ($def in $attrDefs) {
    try { $attrs[$def.key] = Norm-Attr ($range.GetAttributeValue([int]$def.id)) }
    catch { $attrs[$def.key] = 'ERR: ' + $_.Exception.Message }
  }
  return $attrs
}
function Rect-List($rects) {
  $out = @()
  if ($null -ne $rects) {
    try { for ($i = 0; $i + 3 -lt $rects.Length; $i += 4) { $out += [ordered]@{ x = R2 $rects[$i]; y = R2 $rects[$i + 1]; w = R2 $rects[$i + 2]; h = R2 $rects[$i + 3] } } } catch {}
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
    try { $res.full_text = $doc.GetText(800) } catch {}
    try { $res.lines = Rect-List ($doc.GetBoundingRectangles()) } catch {}
    try { $res.attrs = Get-AttrMap $doc } catch {}
    try {
      $sels = $tp.GetSelection()
      $selArr = @()
      if ($null -ne $sels) {
        foreach ($s in $sels) {
          $sd = [ordered]@{}
          try { $sd.text = $s.GetText(500) } catch {}
          try { $sd.rects = Rect-List ($s.GetBoundingRectangles()) } catch {}
          $selArr += $sd
        }
      }
      $res.selection = $selArr
    } catch {}
  } catch { $res.error = $_.Exception.Message }
  return $res
}
function Get-Value($el) {
  try { $vp = $el.GetCurrentPattern($VP::Pattern); if ($vp) { return [string]$vp.Current.Value } } catch {}
  return $null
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
      depth = $depth; type = $c.ControlType.ProgrammaticName; name = $c.Name; aid = $c.AutomationId; cls = $c.ClassName
      x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height
    })
    if ($depth -lt $maxDepth) {
      try {
        $child = $walker.GetFirstChild($node)
        $kids = New-Object System.Collections.ArrayList
        while ($null -ne $child -and $kids.Count -lt 120) { [void]$kids.Add($child); $child = $walker.GetNextSibling($child) }
        for ($k = $kids.Count - 1; $k -ge 0; $k--) { $stack.Push(@($kids[$k], ($depth + 1))) }
      } catch {}
    }
  }
  return $out.ToArray()
}

function Get-HeaderCols($rootEl) {
  $cols = @()
  $hdr = Find-ByName $rootEl 'Header'
  if ($null -eq $hdr) { return $cols }
  try {
    $all = $hdr.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($col in $all) {
      try {
        $cc = $col.Current
        if ($cc.ControlType.ProgrammaticName -ne 'ControlType.SplitButton' -and $cc.ControlType.ProgrammaticName -ne 'ControlType.HeaderItem') { continue }
        $cr = $cc.BoundingRectangle
        if ($cr.Width -le 0 -or $cr.Height -le 0) { continue }
        $cols += [ordered]@{ type = $cc.ControlType.ProgrammaticName; name = $cc.Name; aid = $cc.AutomationId; x = R2 $cr.X; y = R2 $cr.Y; w = R2 $cr.Width; h = R2 $cr.Height }
      } catch {}
    }
  } catch {}
  return $cols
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
      $entry = [ordered]@{ cls = $cls; name = $sb.Current.Name; aid = $sb.Current.AutomationId; x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height }
      try { $entry.tree = @(Get-Tree $sb 4 40) } catch {}
      $sbs += $entry
    }
  }
  $info.scrollbars = $sbs
  $hdr = Find-ByName $rootEl 'Header'
  if ($hdr) {
    $r = $hdr.Current.BoundingRectangle
    $hinfo = [ordered]@{ x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height; columns = @(Get-HeaderCols $rootEl) }
    try {
      $all = $hdr.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
      $nodes = @()
      foreach ($n in $all) {
        try {
          $cc = $n.Current; $cr = $cc.BoundingRectangle
          if ($cr.Width -le 0 -or $cr.Height -le 0) { continue }
          $nodes += [ordered]@{ type = $cc.ControlType.ProgrammaticName; name = $cc.Name; aid = $cc.AutomationId; cls = $cc.ClassName; x = R2 $cr.X; y = R2 $cr.Y; w = R2 $cr.Width; h = R2 $cr.Height }
        } catch {}
      }
      $hinfo.nodes = $nodes
    } catch {}
    $info.header = $hinfo
  }
  return $info
}

function Get-ItemEls($itemsView) {
  $list = New-Object System.Collections.ArrayList
  if ($null -eq $itemsView) { return $list }
  $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $CT::ListItem)
  try {
    $found = $itemsView.FindAll($TS::Descendants, $cond)
    foreach ($it in $found) { [void]$list.Add($it) }
  } catch {}
  return $list
}
function Find-ItemEl($itemsView, [string]$name) {
  foreach ($it in (Get-ItemEls $itemsView)) {
    try { if ($it.Current.Name -eq $name) { return $it } } catch {}
  }
  return $null
}
function Snap-Items($itemsView) {
  $rows = @()
  foreach ($it in (Get-ItemEls $itemsView)) {
    try {
      $c = $it.Current
      $r = $c.BoundingRectangle
      if ($r.Width -le 0 -or $r.Height -le 0) { continue }
      $isSel = $false
      try { $sip = $it.GetCurrentPattern($SIP::Pattern); if ($sip) { $isSel = [bool]$sip.Current.IsSelected } } catch {}
      $rows += [ordered]@{ name = $c.Name; aid = $c.AutomationId; x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height; selected = $isSel }
    } catch {}
  }
  return $rows
}
function Snap-ItemChildren($itemEl, [int]$maxDetail) {
  $children = @()
  if ($null -eq $itemEl) { return $children }
  try {
    $all = $itemEl.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $n = 0
    foreach ($ch in $all) {
      try {
        $cc = $ch.Current; $cr = $cc.BoundingRectangle
        $ct = $cc.ControlType.ProgrammaticName
      } catch { continue }
      if ($cr.Width -le 0 -or $cr.Height -le 0) { continue }
      $node = [ordered]@{ type = $ct; name = $cc.Name; aid = $cc.AutomationId; cls = $cc.ClassName; x = R2 $cr.X; y = R2 $cr.Y; w = R2 $cr.Width; h = R2 $cr.Height }
      try {
        $node.offscreen = [bool]$cc.IsOffscreen
        $node.focusable = [bool]$cc.IsKeyboardFocusable
        $node.focused = [bool]$cc.HasKeyboardFocus
      } catch {}
      $val = Get-Value $ch
      if ($null -ne $val) { $node.value = $val }
      if ($ct -match 'Text|Edit|Document') { $node.text = Get-TextInfo $ch }
      $children += $node
      $n++
      if ($n -ge $maxDetail) { break }
    }
  } catch {}
  return $children
}
function Get-Items($itemsView, [int]$maxDetail) {
  $rows = @()
  if ($null -eq $itemsView) { return $rows }
  $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $CT::ListItem)
  try { $found = $itemsView.FindAll($TS::Descendants, $cond) } catch { return $rows }
  $idx = 0
  foreach ($it in $found) {
    try { $c = $it.Current; $r = $c.BoundingRectangle } catch { continue }
    if ($r.Width -le 0 -or $r.Height -le 0) { continue }
    $item = [ordered]@{ index = $idx; name = $c.Name; aid = $c.AutomationId; x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height }
    try { $sip = $it.GetCurrentPattern($SIP::Pattern); if ($sip) { $item.selected = [bool]$sip.Current.IsSelected } } catch {}
    try { $item.focused = [bool]$c.HasKeyboardFocus } catch {}
    if ($idx -lt $maxDetail) { $item.children = @(Snap-ItemChildren $it 40) }
    $rows += $item
    $idx++
  }
  return $rows
}
function Clear-Selection($itemsView) {
  if ($null -eq $itemsView) { return }
  foreach ($it in (Get-ItemEls $itemsView)) {
    try {
      $sip = $it.GetCurrentPattern($SIP::Pattern)
      if ($sip -and $sip.Current.IsSelected) { $sip.RemoveFromSelection() }
    } catch {}
  }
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

# Capture the whole window state plus a screenshot into <dir>/<tag>.json and <dir>/<tag>.png
function Capture-State($w, [string]$dir, [string]$tag, [int]$maxDetail = 0, [bool]$tree = $false) {
  $eh = [IntPtr]$w.HWND
  $rootEl = $AE::FromHandle($eh)
  $wr = [FPU.Native]::WinRect($eh)
  $cr = [FPU.Native]::Client($eh)
  $co = [FPU.Native]::ClientOrigin($eh)
  $dpi = [FPU.Native]::GetDpiForWindow($eh)
  $sb = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $parts = Get-ViewParts $rootEl
  $iv = Find-ByName $rootEl 'Items View'
  $items = @(Get-Items $iv $maxDetail)
  $shot = Join-Path $dir ($tag + '.png')
  Save-Screen $shot
  $rec = [ordered]@{
    tag = $tag
    mode = $null
    window = [ordered]@{
      left = $wr[0]; top = $wr[1]; right = $wr[2]; bottom = $wr[3]
      w = ($wr[2] - $wr[0]); h = ($wr[3] - $wr[1])
      client_x = $co[0]; client_y = $co[1]; client_w = $cr[2]; client_h = $cr[3]; dpi = $dpi
    }
    screen = [ordered]@{ w = $sb.Width; h = $sb.Height }
    parts = $parts
    items = $items
    screenshot = [System.IO.Path]::GetFileName($shot)
  }
  try { $rec.view_mode = [int]$w.Document.CurrentViewMode; $rec.icon_size = [int]$w.Document.IconSize } catch {}
  if ($tree) { $rec.tree = @(Get-Tree $rootEl 8 500) }
  Save-Json $rec (Join-Path $dir ($tag + '.json'))
  return $rec
}

# ---------------------------------------------------------------- input helpers
function Tap-Key([byte]$vk) {
  [FPU.Native]::Key($vk, $true); Start-Sleep -Milliseconds 35
  [FPU.Native]::Key($vk, $false); Start-Sleep -Milliseconds 45
}
function Send-Combo([byte]$modv, [byte]$vk, [int]$after = 150) {
  [FPU.Native]::Key($modv, $true); Start-Sleep -Milliseconds 45
  Tap-Key $vk
  [FPU.Native]::Key($modv, $false); Start-Sleep -Milliseconds $after
}
function Send-ViewKey([int]$n, [int]$after = 900) {
  [FPU.Native]::Key(0x11, $true); [FPU.Native]::Key(0x10, $true); Start-Sleep -Milliseconds 40
  $vk = [byte](0x30 + $n)
  Tap-Key $vk
  [FPU.Native]::Key(0x10, $false); [FPU.Native]::Key(0x11, $false)
  Start-Sleep -Milliseconds $after
}
function Send-Paste([string]$text) {
  Set-Clipboard -Value $text
  Start-Sleep -Milliseconds 80
  Send-Combo 0x11 0x56 180
}
function Mouse-Move([int]$x, [int]$y) { [FPU.Native]::SetCursorPos($x, $y) | Out-Null; Start-Sleep -Milliseconds 40 }
function Mouse-Click([int]$x, [int]$y, [string]$button = 'left', [switch]$ctrl, [switch]$shift) {
  if ($ctrl) { [FPU.Native]::Key(0x11, $true); Start-Sleep -Milliseconds 50 }
  if ($shift) { [FPU.Native]::Key(0x10, $true); Start-Sleep -Milliseconds 50 }
  Mouse-Move $x $y
  Start-Sleep -Milliseconds 70
  if ($button -eq 'right') { [FPU.Native]::RightClick($x, $y) } else { [FPU.Native]::LeftClick($x, $y) }
  Start-Sleep -Milliseconds 90
  if ($shift) { [FPU.Native]::Key(0x10, $false) }
  if ($ctrl) { [FPU.Native]::Key(0x11, $false) }
  Start-Sleep -Milliseconds 220
}
function Mouse-Drag([int]$x1, [int]$y1, [int]$x2, [int]$y2, [string]$midShot = '', [int]$steps = 10, [int]$after = 250) {
  Mouse-Move $x1 $y1
  Start-Sleep -Milliseconds 120
  [FPU.Native]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 120
  for ($i = 1; $i -le $steps; $i++) {
    $nx = [int]($x1 + ($x2 - $x1) * $i / $steps)
    $ny = [int]($y1 + ($y2 - $y1) * $i / $steps)
    Mouse-Move $nx $ny
    Start-Sleep -Milliseconds 25
  }
  Start-Sleep -Milliseconds 150
  if ($midShot) { Save-Screen $midShot }
  [FPU.Native]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds $after
}
function Mouse-Wheel([int]$delta, [int]$times = 1, [int]$after = 250) {
  for ($i = 0; $i -lt $times; $i++) {
    [FPU.Native]::Wheel($delta)
    Start-Sleep -Milliseconds 120
  }
  Start-Sleep -Milliseconds $after
}

# ---------------------------------------------------------------- menu helpers
function Get-OpenMenuItems {
  $root = [AE]::RootElement
  $items = @()
  $menuRoots = @()
  try {
    $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ClassNameProperty, '#32768')
    foreach ($m in $root.FindAll($TS::Children, $cond)) { $menuRoots += $m }
  } catch {}
  if ($menuRoots.Count -eq 0) {
    try {
      $cond2 = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $CT::Menu)
      foreach ($m in $root.FindAll($TS::Descendants, $cond2)) { $menuRoots += $m }
    } catch {}
  }
  foreach ($m in $menuRoots) {
    try {
      $bitems = $m.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
      foreach ($it in $bitems) {
        try {
          $c = $it.Current
          $ct = $c.ControlType.ProgrammaticName
          if ($ct -ne 'ControlType.MenuItem' -and $ct -ne 'ControlType.Menu' -and $ct -ne 'ControlType.Button') { continue }
          $r = $c.BoundingRectangle
          if ($r.Width -le 0 -or $r.Height -le 0) { continue }
          $items += [ordered]@{ name = $c.Name; type = $ct; x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height; el = $it }
        } catch {}
      }
    } catch {}
  }
  return $items
}
function Get-MenuSnapshot {
  $root = [AE]::RootElement
  $out = @()
  try {
    $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ClassNameProperty, '#32768')
    $menus = $root.FindAll($TS::Children, $cond)
    foreach ($m in $menus) {
      $mr = $null
      try { $mr = $m.Current.BoundingRectangle } catch {}
      $nodes = @(Get-Tree $m 4 160)
      $out += [ordered]@{ rect = if ($mr) { [ordered]@{ x = R2 $mr.X; y = R2 $mr.Y; w = R2 $mr.Width; h = R2 $mr.Height } } else { $null }; nodes = $nodes }
    }
  } catch {}
  return $out
}
function Find-MenuItem([string]$prefix) {
  $items = @(Get-OpenMenuItems)
  foreach ($it in $items) {
    $nm = ($it.name -replace '&', '').Trim()
    if ($nm.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) { return $it }
  }
  return $null
}
function Invoke-MenuItem([string]$prefix, [int]$waitMs = 500) {
  $it = Find-MenuItem $prefix
  if ($null -eq $it) { return $false }
  $done = $false
  try {
    $ip = $it.el.GetCurrentPattern($IP::Pattern)
    if ($ip) { $ip.Invoke(); $done = $true }
  } catch {}
  if (-not $done) {
    try {
      $ecp = $it.el.GetCurrentPattern($ECP::Pattern)
      if ($ecp) { $ecp.Expand(); $done = $true }
    } catch {}
  }
  if (-not $done) {
    $cx = [int]($it.x + $it.w / 2); $cy = [int]($it.y + $it.h / 2)
    Mouse-Move $cx $cy; Start-Sleep -Milliseconds 80
    [FPU.Native]::LeftClick($cx, $cy)
  }
  Start-Sleep -Milliseconds $waitMs
  return $true
}
function Hover-MenuItem([string]$prefix, [int]$waitMs = 700) {
  $it = Find-MenuItem $prefix
  if ($null -eq $it) { return $false }
  $cx = [int]($it.x + $it.w / 2); $cy = [int]($it.y + $it.h / 2)
  Mouse-Move $cx $cy
  Start-Sleep -Milliseconds $waitMs
  return $true
}
function Close-Menus {
  for ($i = 0; $i -lt 3; $i++) { Tap-Key 0x1B; Start-Sleep -Milliseconds 120 }
}

# ---------------------------------------------------------------- Explorer window helpers
$script:Modes = @(
  [ordered]@{ Name = 'extra_large'; Key = 1; Fvm = 1; IconSize = 256 },
  [ordered]@{ Name = 'large'; Key = 2; Fvm = 1; IconSize = 96 },
  [ordered]@{ Name = 'medium'; Key = 3; Fvm = 1; IconSize = 48 },
  [ordered]@{ Name = 'small'; Key = 4; Fvm = 2; IconSize = 16 },
  [ordered]@{ Name = 'list'; Key = 5; Fvm = 3; IconSize = $null },
  [ordered]@{ Name = 'details'; Key = 6; Fvm = 4; IconSize = $null },
  [ordered]@{ Name = 'tiles'; Key = 7; Fvm = 6; IconSize = $null },
  [ordered]@{ Name = 'content'; Key = 8; Fvm = 8; IconSize = $null }
)

function Restart-Explorer {
  Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Seconds 2
  Start-Process explorer.exe
  Start-Sleep -Seconds 5
}
function Set-CompactMode([int]$value) {
  $advanced = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
  Set-ItemProperty -Path $advanced -Name UseCompactMode -Value $value -Type DWord
}
function Open-Explorer([string]$dir, [string]$tag) {
  $shell = New-Object -ComObject Shell.Application
  $shell.Open($dir)
  $w = $null
  for ($i = 0; $i -lt 60 -and -not $w; $i++) {
    try { $w = $shell.Windows() | Where-Object { $_.LocationURL -like "*$tag*" } | Select-Object -First 1 } catch {}
    if (-not $w) { Start-Sleep -Milliseconds 400 }
  }
  if (-not $w) { throw "Explorer window not found (tag=$tag dir=$dir)" }
  Start-Sleep -Milliseconds 400
  return $w
}
function Focus-List($w) {
  $eh = [IntPtr]$w.HWND
  [FPU.Native]::SetForegroundWindow($eh) | Out-Null
  Start-Sleep -Milliseconds 200
  $wr = [FPU.Native]::WinRect($eh)
  $cx = [int]($wr[0] + ($wr[2] - $wr[0]) * 0.72)
  $cy = [int]($wr[1] + ($wr[3] - $wr[1]) * 0.86)
  Mouse-Move $cx $cy
  [FPU.Native]::LeftClick($cx, $cy)
  Start-Sleep -Milliseconds 350
  [FPU.Native]::SetForegroundWindow($eh) | Out-Null
  Mouse-Move 512 10
  Start-Sleep -Milliseconds 150
}
function Switch-View($w, $m) {
  $eh = [IntPtr]$w.HWND
  [FPU.Native]::SetForegroundWindow($eh) | Out-Null
  Start-Sleep -Milliseconds 200
  Send-ViewKey $m.Key 1200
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
    Start-Sleep -Milliseconds 1200
    try { $vm = [int]$doc.CurrentViewMode } catch {}
    try { $isz = [int]$doc.IconSize } catch {}
    $via = 'key+com'
  }
  Start-Sleep -Milliseconds 350
  return @{ vm = $vm; isz = $isz; via = $via }
}

# A tiny always-on-top form used to take focus away from Explorer (selected-but-unfocused state).
function Blur-Explorer {
  if (-not $script:BlurForm) {
    $script:BlurForm = New-Object System.Windows.Forms.Form
    $script:BlurForm.Width = 80; $script:BlurForm.Height = 40
    $script:BlurForm.StartPosition = 'Manual'
    $script:BlurForm.Location = New-Object System.Drawing.Point(0, 720)
    $script:BlurForm.ShowInTaskbar = $false
    $script:BlurForm.TopMost = $true
    $script:BlurForm.FormBorderStyle = 'None'
    $script:BlurForm.Show()
    $script:BlurForm.Refresh()
  }
  [FPU.Native]::SetForegroundWindow($script:BlurForm.Handle) | Out-Null
  Start-Sleep -Milliseconds 300
}
function Refocus-Explorer($w) {
  $eh = [IntPtr]$w.HWND
  [FPU.Native]::SetForegroundWindow($eh) | Out-Null
  Start-Sleep -Milliseconds 250
}
function Hide-Blur {
  if ($script:BlurForm) { try { $script:BlurForm.Hide() } catch {} }
}

function Get-ItemCenter($itemsView, [string]$name) {
  $el = Find-ItemEl $itemsView $name
  if ($null -eq $el) { return $null }
  try {
    $r = $el.Current.BoundingRectangle
    if ($r.Width -le 0 -or $r.Height -le 0) { return $null }
    return @{ x = [int]($r.X + $r.Width / 2); y = [int]($r.Y + $r.Height / 2); left = [int]$r.X; top = [int]$r.Y; right = [int]($r.X + $r.Width); bottom = [int]($r.Y + $r.Height) }
  } catch { return $null }
}
function New-File([string]$dir, [string]$name, [int]$bytes = 16) {
  $p = Join-Path $dir $name
  $fs = [System.IO.File]::Create($p)
  try { if ($bytes -gt 0) { $fs.SetLength($bytes) } } finally { $fs.Dispose() }
}
