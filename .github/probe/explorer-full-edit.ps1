# UI Automation probe of Explorer's inline rename (F2) across all eight views.
# For every view, sample and target name it records:
#   - item rectangles before editing, all visible item rectangles during editing
#   - every Edit control in the view while editing, with class, rect, focus, value
#   - the rename edit box: rectangle, full text, selection range text + rects,
#     UIA TextPattern font attributes and per-line rectangles
#   - screenshots of the selected state, the rename box, and after typing 24 extra
#     characters (edit-box growth test)
# Runs compact=1 on a short-name folder and a long-name folder, compact=0 on a subset.

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type -Namespace FPE -Name Native -MemberDefinition @'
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
[FPE.Native]::SetProcessDPIAware() | Out-Null

$AE = [System.Windows.Automation.AutomationElement]
$CT = [System.Windows.Automation.ControlType]
$TS = [System.Windows.Automation.TreeScope]
$TP = [System.Windows.Automation.TextPattern]
$VP = [System.Windows.Automation.ValuePattern]
$SIP = [System.Windows.Automation.SelectionItemPattern]

function R2([double]$v) { return [math]::Round($v, 2) }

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
  if ($prop) { $attrDefs += @{ key = $pair[0]; id = $prop.GetValue($null) } }
  else {
    $field = $TP.GetField($pair[1], $bind)
    if ($field) { $attrDefs += @{ key = $pair[0]; id = $field.GetValue($null) } }
  }
}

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

function Get-ItemEls($itemsView) {
  $list = New-Object System.Collections.ArrayList
  if ($null -eq $itemsView) { return $list }
  $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $CT::ListItem)
  $found = $itemsView.FindAll($TS::Descendants, $cond)
  foreach ($it in $found) { [void]$list.Add($it) }
  return $list
}

function Find-ItemEl($itemsView, [string]$name) {
  $els = Get-ItemEls $itemsView
  foreach ($it in $els) {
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
        if ($n -lt $maxDetail) { $node.text = Get-TextInfo $ch }
      }
      $children += $node
      $n++
      if ($n -ge 40) { break }
    }
  } catch {}
  return $children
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
  try { $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png) }
  finally { $g.Dispose(); $bmp.Dispose() }
}

function Send-ViewKey([int]$n) {
  $vk = [byte](0x30 + $n)
  [FPE.Native]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero)
  [FPE.Native]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero)
  [FPE.Native]::keybd_event($vk, 0, 0, [UIntPtr]::Zero)
  [FPE.Native]::keybd_event($vk, 0, 2, [UIntPtr]::Zero)
  [FPE.Native]::keybd_event(0x10, 0, 2, [UIntPtr]::Zero)
  [FPE.Native]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 200
}

function Tap-Key([byte]$vk) {
  [FPE.Native]::keybd_event($vk, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 35
  [FPE.Native]::keybd_event($vk, 0, 2, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 45
}

function Snapshot-EditState($rootEl, $itemsView, [string]$targetName, $beforeRect) {
  $ivRect = $null
  if ($itemsView) { try { $ivRect = $itemsView.Current.BoundingRectangle } catch {} }
  $edits = @()
  $editCandidates = @()
  $primary = $null
  $condEdit = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $CT::Edit)
  $found = $rootEl.FindAll($TS::Descendants, $condEdit)
  foreach ($e in $found) {
    try {
      $c = $e.Current
      $r = $c.BoundingRectangle
      if ($r.Width -le 0 -or $r.Height -le 0) { continue }
    } catch { continue }
    $inside = $false
    if ($null -ne $ivRect) {
      $inside = ($r.X -ge $ivRect.X - 30 -and $r.Y -ge $ivRect.Y - 30 -and ($r.X + $r.Width) -le ($ivRect.X + $ivRect.Width + 30) -and ($r.Y + $r.Height) -le ($ivRect.Y + $ivRect.Height + 30))
    }
    if (-not $inside -and -not $c.HasKeyboardFocus) { continue }
    $node = [ordered]@{
      type = $c.ControlType.ProgrammaticName; cls = $c.ClassName; name = $c.Name; aid = $c.AutomationId
      x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height
      focused = [bool]$c.HasKeyboardFocus; focusable = [bool]$c.IsKeyboardFocusable; offscreen = [bool]$c.IsOffscreen
    }
    $val = Get-Value $e
    if ($null -ne $val) { $node.value = $val }
    $isRealEdit = ($c.ClassName -ne 'UIProperty') -or $c.HasKeyboardFocus
    if ($isRealEdit) {
      $node.text = Get-TextInfo $e
      $editCandidates += @{ node = $node; focused = [bool]$c.HasKeyboardFocus; cls = $c.ClassName; w = $r.Width; h = $r.Height }
    }
    $edits += $node
  }
  # pick the rename editor: focused non-UIProperty, focused, non-UIProperty, else null
  $pick = $null
  foreach ($cand in $editCandidates) { if ($cand.focused -and $cand.cls -ne 'UIProperty') { $pick = $cand; break } }
  if (-not $pick) { foreach ($cand in $editCandidates) { if ($cand.focused) { $pick = $cand; break } } }
  if (-not $pick) { foreach ($cand in $editCandidates) { if ($cand.cls -ne 'UIProperty' -and $cand.w -gt 20 -and $cand.h -gt 5) { $pick = $cand; break } } }
  if ($pick) { $primary = $pick.node }

  $focused = $null
  try {
    $fe = [System.Windows.Automation.AutomationElement]::FocusedElement
    if ($fe) {
      $fc = $fe.Current
      $fr = $fc.BoundingRectangle
      $focused = [ordered]@{
        type = $fc.ControlType.ProgrammaticName; cls = $fc.ClassName; name = $fc.Name
        x = R2 $fr.X; y = R2 $fr.Y; w = R2 $fr.Width; h = R2 $fr.Height
      }
      $fv = Get-Value $fe
      if ($null -ne $fv) { $focused.value = $fv }
    }
  } catch {}

  # target item + its children during edit (match by name, else nearest to previous rect)
  $itemDuring = $null
  $tEl = $null
  if ($itemsView) {
    $tEl = Find-ItemEl $itemsView $targetName
    if ($null -eq $tEl) {
      $bestDist = 1e9
      foreach ($it in (Get-ItemEls $itemsView)) {
        try {
          $r = $it.Current.BoundingRectangle
          $cx = $r.X + $r.Width / 2; $cy = $r.Y + $r.Height / 2
          $bcx = $beforeRect[0] + $beforeRect[2] / 2; $bcy = $beforeRect[1] + $beforeRect[3] / 2
          $d = [math]::Abs($cx - $bcx) + [math]::Abs($cy - $bcy)
          if ($d -lt $bestDist) { $bestDist = $d; $tEl = $it }
        } catch {}
      }
    }
  }
  if ($null -ne $tEl) {
    try {
      $tc = $tEl.Current
      $tr = $tc.BoundingRectangle
      $itemDuring = [ordered]@{
        name = $tc.Name; aid = $tc.AutomationId; x = R2 $tr.X; y = R2 $tr.Y; w = R2 $tr.Width; h = R2 $tr.Height
        children = @(Snap-ItemChildren $tEl 8)
      }
      try { $sip = $tEl.GetCurrentPattern($SIP::Pattern); if ($sip) { $itemDuring.is_selected = [bool]$sip.Current.IsSelected } } catch {}
    } catch {}
  }

  $itemsDuring = @()
  if ($itemsView) { $itemsDuring = @(Snap-Items $itemsView) }

  return [ordered]@{
    primary = $primary
    edits = $edits
    focused = $focused
    target_item = $itemDuring
    items = $itemsDuring
  }
}

$root = 'C:\probe\full-edit'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
$shots = Join-Path $root 'shots'
New-Item -ItemType Directory -Path $shots -Force | Out-Null

$short = Join-Path $root 'edit_short'
$long = Join-Path $root 'edit_long'
New-Item -ItemType Directory -Path $short -Force | Out-Null
New-Item -ItemType Directory -Path $long -Force | Out-Null
$when = [datetime]'2026-12-30T13:09:00'

$shortFiles = @('T001.xlsx', 'A.xlsx', 'NoExtFile', 'Multi.dot.name.xlsx')
foreach ($n in $shortFiles) { Set-Content -LiteralPath (Join-Path $short $n) -Value 'x' }
New-Item -ItemType Directory -Path (Join-Path $short 'Folder_Short') -Force | Out-Null
Get-ChildItem $short | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }

$longFile = 'A_This_is_a_long_file_name_that_wraps_over_two_lines_in_tiles_and_icon_views_0123456789.xlsx'
$longFolder = 'Folder_Long_Name_that_wraps_over_two_lines_in_tiles_view_0123456789'
Set-Content -LiteralPath (Join-Path $long $longFile) -Value 'x'
Set-Content -LiteralPath (Join-Path $long 'T001.xlsx') -Value 'x'
New-Item -ItemType Directory -Path (Join-Path $long $longFolder) -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $long 'Folder_Short') -Force | Out-Null
Get-ChildItem $long | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }

$advanced = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
Set-ItemProperty -Path $advanced -Name HideFileExt -Value 0 -Type DWord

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
    try { $w = $shell.Windows() | Where-Object { $_.LocationURL -like "*full-edit/$tag*" } | Select-Object -First 1 } catch {}
    if (-not $w) { Start-Sleep -Milliseconds 400 }
  }
  if (-not $w) { throw "Explorer window not found (tag=$tag)" }
  return $w
}

function Focus-List($w) {
  $eh = [IntPtr]$w.HWND
  [FPE.Native]::SetForegroundWindow($eh) | Out-Null
  Start-Sleep -Milliseconds 150
  $wr = [FPE.Native]::WinRect($eh)
  $cx = [int]($wr[0] + ($wr[2] - $wr[0]) * 0.68)
  $cy = [int]($wr[1] + ($wr[3] - $wr[1]) * 0.82)
  [FPE.Native]::SetCursorPos($cx, $cy) | Out-Null
  [FPE.Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
  [FPE.Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 400
  [FPE.Native]::SetForegroundWindow($eh) | Out-Null
  [FPE.Native]::SetCursorPos(512, 10) | Out-Null
}

function Switch-View($w, $m) {
  $eh = [IntPtr]$w.HWND
  [FPE.Native]::SetForegroundWindow($eh) | Out-Null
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

function Run-EditTarget($w, [int]$compact, [string]$sampleTag, $m, $sw, $target, [bool]$typeTest) {
  $eh = [IntPtr]$w.HWND
  $rootEl = $AE::FromHandle($eh)
  $iv = Find-ByName $rootEl 'Items View'
  if ($null -eq $iv) { Write-Host "no Items View ($sampleTag/$($m.Name)/$($target.name))"; return }
  Clear-Selection $iv
  Start-Sleep -Milliseconds 150
  $itemEl = Find-ItemEl $iv $target.name
  if ($null -eq $itemEl) {
    Write-Host "TARGET NOT FOUND compact=$compact sample=$sampleTag mode=$($m.Name) target=$($target.name)"
    return
  }
  try {
    $sip = $itemEl.GetCurrentPattern($SIP::Pattern)
    if ($sip) { $sip.Select() }
  } catch {}
  try { $itemEl.SetFocus() } catch {}
  Start-Sleep -Milliseconds 450
  [FPE.Native]::SetForegroundWindow($eh) | Out-Null
  Start-Sleep -Milliseconds 100

  if ($target.slug -eq 't001') {
    Start-Sleep -Milliseconds 150
    Save-Screen (Join-Path $shots ("sel-c{0}-{1}-{2}.png" -f $compact, $sampleTag, $m.Name))
  }

  # refresh target rect / items after selecting (focus may scroll)
  $itemEl = Find-ItemEl $iv $target.name
  if ($null -eq $itemEl) { Write-Host "TARGET LOST after select $($target.name)"; return }
  $tr0 = $null
  try { $tr0 = $itemEl.Current.BoundingRectangle } catch {}
  $beforeRect = @($tr0.X, $tr0.Y, $tr0.Width, $tr0.Height)
  $itemsBefore = @(Snap-Items $iv)
  $itemBefore = [ordered]@{
    name = $itemEl.Current.Name; aid = $itemEl.Current.AutomationId
    x = R2 $tr0.X; y = R2 $tr0.Y; w = R2 $tr0.Width; h = R2 $tr0.Height
    children = @(Snap-ItemChildren $itemEl 8)
  }

  Tap-Key 0x71  # F2
  Start-Sleep -Milliseconds 800
  $stateEdit = Snapshot-EditState $rootEl $iv $target.name $beforeRect

  $editShot = "edit-c{0}-{1}-{2}-{3}.png" -f $compact, $sampleTag, $m.Name, $target.slug
  Save-Screen (Join-Path $shots $editShot)

  $rec = [ordered]@{
    use_compact = $compact
    sample = $sampleTag
    mode = $m.Name
    target = $target.name
    slug = $target.slug
    via = $sw.via
    view_mode = $sw.vm
    icon_size = $sw.isz
    before = [ordered]@{ target_item = $itemBefore; items = $itemsBefore }
    edit = $stateEdit
    edit_screenshot = $editShot
  }

  if ($typeTest) {
    Tap-Key 0x23  # End
    Start-Sleep -Milliseconds 80
    for ($i = 0; $i -lt 24; $i++) { Tap-Key 0x58 }  # X
    Start-Sleep -Milliseconds 350
    $stateTyped = Snapshot-EditState $rootEl $iv $target.name $beforeRect
    $typedShot = "typed-c{0}-{1}-{2}-{3}.png" -f $compact, $sampleTag, $m.Name, $target.slug
    Save-Screen (Join-Path $shots $typedShot)
    $rec.typed = $stateTyped
    $rec.typed_screenshot = $typedShot
  }

  $out = Join-Path $root ("edit-c{0}-{1}-{2}-{3}.json" -f $compact, $sampleTag, $m.Name, $target.slug)
  $rec | ConvertTo-Json -Depth 14 | Set-Content $out -Encoding UTF8
  Write-Host ("edit compact={0} sample={1} mode={2} target={3} edits={4} primary={5}" -f $compact, $sampleTag, $m.Name, $target.slug, $stateEdit.edits.Count, ($null -ne $stateEdit.primary))

  # cancel rename
  Tap-Key 0x1B  # Esc
  Start-Sleep -Milliseconds 350
  try {
    $fe = [System.Windows.Automation.AutomationElement]::FocusedElement
    if ($fe -and $fe.Current.ControlType.ProgrammaticName -eq 'ControlType.Edit') { Tap-Key 0x1B; Start-Sleep -Milliseconds 250 }
  } catch {}
  Clear-Selection $iv
  Start-Sleep -Milliseconds 150
}

$shortTargetsAll = @(
  @{ name = 'T001.xlsx'; slug = 't001' },
  @{ name = 'A.xlsx'; slug = 'a' },
  @{ name = 'NoExtFile'; slug = 'noext' },
  @{ name = 'Multi.dot.name.xlsx'; slug = 'multi' },
  @{ name = 'Folder_Short'; slug = 'fshort' }
)
$shortTargetsC0 = @(
  @{ name = 'T001.xlsx'; slug = 't001' },
  @{ name = 'NoExtFile'; slug = 'noext' },
  @{ name = 'Folder_Short'; slug = 'fshort' }
)
$longTargetsAll = @(
  @{ name = $longFile; slug = 'longfile' },
  @{ name = $longFolder; slug = 'flong' },
  @{ name = 'T001.xlsx'; slug = 't001' }
)
$longTargetsC0 = @(
  @{ name = $longFile; slug = 'longfile' }
)

foreach ($compact in @(1, 0)) {
  Set-ItemProperty -Path $advanced -Name UseCompactMode -Value $compact -Type DWord
  Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Seconds 2
  Start-Process explorer.exe
  Start-Sleep -Seconds 5

  $samples = @(
    @{ tag = 'edit_short'; dir = $short; targets = $(if ($compact -eq 1) { $shortTargetsAll } else { $shortTargetsC0 }) },
    @{ tag = 'edit_long'; dir = $long; targets = $(if ($compact -eq 1) { $longTargetsAll } else { $longTargetsC0 }) }
  )
  foreach ($sd in $samples) {
    $w = Open-Explorer $sd.dir $sd.tag
    $eh = [IntPtr]$w.HWND
    [FPE.Native]::SetForegroundWindow($eh) | Out-Null
    [FPE.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
    Start-Sleep -Milliseconds 800
    Focus-List $w
    foreach ($m in $modes) {
      $sw = Switch-View $w $m
      foreach ($t in $sd.targets) {
        $doType = ($compact -eq 1 -and $sd.tag -eq 'edit_short' -and $t.slug -eq 't001')
        Run-EditTarget $w $compact $sd.tag $m $sw $t $doType
      }
    }
    try { $w.Quit() } catch {}
    Start-Sleep -Seconds 1
  }
}
Write-Host 'EDIT DONE'
