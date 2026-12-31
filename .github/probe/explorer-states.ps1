# UI Automation probe of Explorer's interaction states (Windows 11, 96 DPI, compact=1):
# selection / multi-select / range / all, focus, hover, blur, marquee, context menus
# (item, blank, header), sorting (header clicks), column resizing (drag/double-click),
# grouping (Group by -> Type), inline rename edge cases (illegal chars, duplicate name,
# very long name, blur commit, window resize during edit) and new-folder inline rename.

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common.ps1"

$root = 'C:\probe\states'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
$shots = Join-Path $root 'shots'
Ensure-Dir $shots
$sample = Join-Path $root 'mix'
Ensure-Dir $sample

1..8 | ForEach-Object { New-File $sample ('T{0:d3}.xlsx' -f $_) 16 }
New-File $sample 'Long_File_Name_that_is_fairly_long_for_views_0123456789.xlsx' 16
Ensure-Dir (Join-Path $sample 'Folder_Short')
Ensure-Dir (Join-Path $sample 'Folder_Long_Name_that_is_long_enough_to_wrap_in_icon_views_0123456789')
$when = [datetime]'2026-12-30T13:09:00'
Get-ChildItem $sample | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }

Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name HideFileExt -Value 0 -Type DWord
Set-CompactMode 1
Restart-Explorer

function Snapshot-Edit($rootEl, $itemsView) {
  $ivRect = $null
  if ($itemsView) { try { $ivRect = $itemsView.Current.BoundingRectangle } catch {} }
  $edits = @(); $editCandidates = @(); $primary = $null
  $condEdit = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $CT::Edit)
  $found = @()
  try { $found = $rootEl.FindAll($TS::Descendants, $condEdit) } catch {}
  foreach ($e in $found) {
    try {
      $c = $e.Current; $r = $c.BoundingRectangle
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
  $pick = $null
  foreach ($cand in $editCandidates) { if ($cand.focused -and $cand.cls -ne 'UIProperty') { $pick = $cand; break } }
  if (-not $pick) { foreach ($cand in $editCandidates) { if ($cand.focused) { $pick = $cand; break } } }
  if (-not $pick) { foreach ($cand in $editCandidates) { if ($cand.cls -ne 'UIProperty' -and $cand.w -gt 20 -and $cand.h -gt 5) { $pick = $cand; break } } }
  if ($pick) { $primary = $pick.node }
  $focused = $null
  try {
    $fe = [System.Windows.Automation.AutomationElement]::FocusedElement
    if ($fe) {
      $fc = $fe.Current; $fr = $fc.BoundingRectangle
      $focused = [ordered]@{ type = $fc.ControlType.ProgrammaticName; cls = $fc.ClassName; name = $fc.Name; x = R2 $fr.X; y = R2 $fr.Y; w = R2 $fr.Width; h = R2 $fr.Height }
      $fv = Get-Value $fe
      if ($null -ne $fv) { $focused.value = $fv }
    }
  } catch {}
  return [ordered]@{ primary = $primary; focused = $focused; edit_count = $edits.Count; edits = $edits }
}

function Snap-All($w, [string]$tag, [int]$maxDetail = 0, [bool]$desk = $false) {
  $shot = Join-Path $shots ($tag + '.png')
  Save-Screen $shot
  $eh = [IntPtr]$w.HWND
  $rootEl = $AE::FromHandle($eh)
  $iv = Find-ByName $rootEl 'Items View'
  $wr = [FPU.Native]::WinRect($eh)
  $parts = Get-ViewParts $rootEl
  $items = @(Get-Items $iv $maxDetail)
  $rec = [ordered]@{
    tag = $tag
    window = [ordered]@{ left = $wr[0]; top = $wr[1]; w = ($wr[2] - $wr[0]); h = ($wr[3] - $wr[1]) }
    parts = $parts
    items = $items
    edit = Snapshot-Edit $rootEl $iv
    screenshot = [System.IO.Path]::GetFileName($shot)
  }
  try { $rec.view_mode = [int]$w.Document.CurrentViewMode; $rec.icon_size = [int]$w.Document.IconSize } catch {}
  if ($desk) {
    try { $rec.desktop_tree = @(Get-Tree ([AE]::RootElement) 5 300) } catch {}
  }
  Save-Json $rec (Join-Path $shots ($tag + '.json'))
  return $rec
}

function Save-Menu($tag) {
  $snap = @(Get-MenuSnapshot)
  $flat = @(Get-OpenMenuItems | ForEach-Object { [ordered]@{ name = $_.name; type = $_.type; x = $_.x; y = $_.y; w = $_.w; h = $_.h } })
  Save-Json ([ordered]@{ tag = $tag; menus = $snap; items = $flat }) (Join-Path $shots ($tag + '-menu.json'))
}

function Find-BlankPoint($items, $iv) {
  $cands = @(
    @{ x = [int]($iv.x + 6); y = [int]($iv.y + $iv.h * 0.55) },
    @{ x = [int]($iv.x + $iv.w * 0.55); y = [int]($iv.y + $iv.h - 14) },
    @{ x = [int]($iv.x + $iv.w - 30); y = [int]($iv.y + $iv.h - 14) },
    @{ x = [int]($iv.x + $iv.w * 0.55); y = [int]($iv.y + 4) }
  )
  foreach ($p in $cands) {
    $hit = $false
    foreach ($it in $items) {
      if ($p.x -ge $it.x - 3 -and $p.x -le $it.x + $it.w + 3 -and $p.y -ge $it.y - 3 -and $p.y -le $it.y + $it.h + 3) { $hit = $true; break }
    }
    if (-not $hit) { return $p }
  }
  return $cands[0]
}

function Click-Empty($w, $ivEl, $iv) {
  $items = @(Snap-Items $ivEl)
  $bp = Find-BlankPoint $items $iv
  Mouse-Click $bp.x $bp.y
  Start-Sleep -Milliseconds 250
}
function Find-BlankPoints($items, $iv) {
  $cands = @(
    @{ x = [int]($iv.x + 6); y = [int]($iv.y + $iv.h * 0.55) },
    @{ x = [int]($iv.x + $iv.w * 0.55); y = [int]($iv.y + $iv.h - 14) },
    @{ x = [int]($iv.x + $iv.w - 30); y = [int]($iv.y + $iv.h - 14) },
    @{ x = [int]($iv.x + $iv.w * 0.55); y = [int]($iv.y + 4) },
    @{ x = [int]($iv.x + 6); y = [int]($iv.y + $iv.h - 10) },
    @{ x = [int]($iv.x + $iv.w * 0.8); y = [int]($iv.y + $iv.h * 0.7) }
  )
  $out = @()
  foreach ($p in $cands) {
    $hit = $false
    foreach ($it in $items) {
      if ($p.x -ge $it.x - 3 -and $p.x -le $it.x + $it.w + 3 -and $p.y -ge $it.y - 3 -and $p.y -le $it.y + $it.h + 3) { $hit = $true; break }
    }
    if (-not $hit) { $out += $p }
  }
  if ($out.Count -eq 0) { $out += $cands[0] }
  return $out
}
function Open-BlankMenu([string]$wanted) {
  $rootEl = $AE::FromHandle($ehGlobal)
  $iv = Find-ByName $rootEl 'Items View'
  $ivr = $null
  try { $ivr = $iv.Current.BoundingRectangle } catch {}
  if ($null -eq $ivr) { return $false }
  $ivh = @{ x = $ivr.X; y = $ivr.Y; w = $ivr.Width; h = $ivr.Height }
  $items = @(Snap-Items $iv)
  foreach ($p in (Find-BlankPoints $items $ivh)) {
    Mouse-Click $p.x $p.y 'right'
    Start-Sleep -Milliseconds 700
    if ([string]::IsNullOrEmpty($wanted)) { return $true }
    if ($null -ne (Find-MenuItem $wanted)) { return $true }
    Close-Menus
    Start-Sleep -Milliseconds 200
  }
  return $false
}
function Dismiss-Dialogs {
  for ($i = 0; $i -lt 3; $i++) {
    try {
      $fe = [AE]::FocusedElement
      $t = $fe.Current.ControlType.ProgrammaticName
      if ($t -eq 'ControlType.Window' -or $t -eq 'ControlType.Dialog' -or $t -eq 'ControlType.Button') { Tap-Key 0x1B; Start-Sleep -Milliseconds 300 } else { break }
    } catch { break }
  }
}

function Try-Do([string]$label, [scriptblock]$sb) {
  try { & $sb } catch { Log ("ERR {0}: {1}" -f $label, $_.Exception.Message); try { Close-Menus } catch {} }
}

$w = Open-Explorer $sample 'states/mix'
$eh = [IntPtr]$w.HWND
[FPU.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
$script:ehGlobal = $eh
Start-Sleep -Milliseconds 800
Focus-List $w

# details is measured last: sorting / column widths / grouping would otherwise affect later views.
$order = @('extra_large', 'large', 'medium', 'small', 'list', 'tiles', 'content', 'details')
$modeBy = @{}
foreach ($m in $Modes) { $modeBy[$m.Name] = $m }

$editViews = @('medium', 'list', 'details')

foreach ($mn in $order) {
  $m = $modeBy[$mn]
  $sw = Switch-View $w $m
  $rootEl = $AE::FromHandle($eh)
  $ivEl = Find-ByName $rootEl 'Items View'
  if ($null -eq $ivEl) { Log "no Items View $mn"; continue }
  Clear-Selection $ivEl
  Start-Sleep -Milliseconds 250
  $parts0 = (Get-ViewParts $rootEl).items_view
  Log ("view {0} vm={1} isz={2} via={3}" -f $mn, $sw.vm, $sw.isz, $sw.via)

  Try-Do "$mn base" { Snap-All $w ("view-{0}-base" -f $mn) }
  Try-Do "$mn sel" {
    $c = Get-ItemCenter $ivEl 'T001.xlsx'
    if ($c) { Mouse-Click $c.x $c.y; Start-Sleep -Milliseconds 350 }
    Snap-All $w ("view-{0}-sel" -f $mn) 1 | Out-Null
  }
  Try-Do "$mn multi" {
    $c = Get-ItemCenter $ivEl 'T002.xlsx'
    if ($c) { Mouse-Click $c.x $c.y 'left' -ctrl; Start-Sleep -Milliseconds 350 }
    Snap-All $w ("view-{0}-multi" -f $mn) | Out-Null
  }
  Try-Do "$mn range" {
    $c = Get-ItemCenter $ivEl 'T005.xlsx'
    if ($c) { Mouse-Click $c.x $c.y 'left' -shift; Start-Sleep -Milliseconds 350 }
    Snap-All $w ("view-{0}-range" -f $mn) | Out-Null
  }
  Try-Do "$mn all" {
    Send-Combo 0x11 0x41 300
    Snap-All $w ("view-{0}-all" -f $mn) | Out-Null
  }
  Try-Do "$mn hover" {
    $c = Get-ItemCenter $ivEl 'T003.xlsx'
    if ($c) { Mouse-Move $c.x $c.y; Start-Sleep -Milliseconds 600 }
    Snap-All $w ("view-{0}-hover" -f $mn) | Out-Null
    Mouse-Move 512 10
  }
  Try-Do "$mn blur" {
    Clear-Selection $ivEl
    $c = Get-ItemCenter $ivEl 'T001.xlsx'
    if ($c) { Mouse-Click $c.x $c.y; Start-Sleep -Milliseconds 300 }
    Blur-Explorer
    Snap-All $w ("view-{0}-blur" -f $mn) | Out-Null
    Hide-Blur
    Refocus-Explorer $w
    Start-Sleep -Milliseconds 250
    $rootEl = $AE::FromHandle($eh); $ivEl = Find-ByName $rootEl 'Items View'
  }
  Try-Do "$mn kbd" {
    Clear-Selection $ivEl
    $c = Get-ItemCenter $ivEl 'T001.xlsx'
    if ($c) { Mouse-Click $c.x $c.y; Start-Sleep -Milliseconds 250 }
    Tap-Key 0x28  # Down
    Start-Sleep -Milliseconds 300
    Snap-All $w ("view-{0}-kbd" -f $mn) | Out-Null
  }
  Try-Do "$mn ctx item" {
    Clear-Selection $ivEl
    $c = Get-ItemCenter $ivEl 'T002.xlsx'
    if ($c) { Mouse-Click $c.x $c.y; Start-Sleep -Milliseconds 250; Mouse-Click $c.x $c.y 'right'; Start-Sleep -Milliseconds 800 }
    Snap-All $w ("view-{0}-ctx-item" -f $mn) | Out-Null
    Save-Menu ("view-{0}-ctx-item" -f $mn)
    Close-Menus
    Start-Sleep -Milliseconds 250
  }
  Try-Do "$mn ctx blank" {
    Clear-Selection $ivEl
    $items = @(Snap-Items $ivEl)
    $bp = Find-BlankPoint $items $parts0
    Mouse-Click $bp.x $bp.y 'right'
    Start-Sleep -Milliseconds 800
    Snap-All $w ("view-{0}-ctx-blank" -f $mn) | Out-Null
    Save-Menu ("view-{0}-ctx-blank" -f $mn)
    Close-Menus
    Start-Sleep -Milliseconds 250
  }
  if ($mn -eq 'details') {
    Try-Do "$mn ctx header" {
      $parts = Get-ViewParts $rootEl
      if ($parts.header -and $parts.header.columns.Count -gt 0) {
        $hc = $parts.header.columns[0]
        Mouse-Click ([int]($hc.x + $hc.w / 2)) ([int]($hc.y + $hc.h / 2)) 'right'
        Start-Sleep -Milliseconds 800
        Snap-All $w ("view-{0}-ctx-header" -f $mn) | Out-Null
        Save-Menu ("view-{0}-ctx-header" -f $mn)
        Close-Menus
        Start-Sleep -Milliseconds 250
      }
    }
  }
  Try-Do "$mn marquee" {
    Clear-Selection $ivEl
    $items = @(Snap-Items $ivEl)
    $bp = Find-BlankPoint $items $parts0
    $c = Get-ItemCenter $ivEl 'T002.xlsx'
    if ($c) {
      Mouse-Drag $bp.x $bp.y $c.x $c.y (Join-Path $shots ("view-{0}-marquee-drag.png" -f $mn))
      Start-Sleep -Milliseconds 300
    }
    Snap-All $w ("view-{0}-marquee" -f $mn) | Out-Null
  }

  if ($editViews -contains $mn) {
    Try-Do "$mn rename illegal" {
      Clear-Selection $ivEl
      $c = Get-ItemCenter $ivEl 'T001.xlsx'
      if ($c) { Mouse-Click $c.x $c.y; Start-Sleep -Milliseconds 250 }
      Tap-Key 0x71  # F2
      Start-Sleep -Milliseconds 700
      Snap-All $w ("rename-{0}-start" -f $mn) | Out-Null
      Send-Paste 'bad\name'
      Start-Sleep -Milliseconds 450
      Snap-All $w ("rename-{0}-illegal" -f $mn) | Out-Null
      Tap-Key 0x1B
      Start-Sleep -Milliseconds 350
    }
    Try-Do "$mn rename dup" {
      Clear-Selection $ivEl
      $c = Get-ItemCenter $ivEl 'T001.xlsx'
      if ($c) { Mouse-Click $c.x $c.y; Start-Sleep -Milliseconds 250 }
      Tap-Key 0x71
      Start-Sleep -Milliseconds 700
      Send-Paste 'T002'
      Start-Sleep -Milliseconds 250
      Tap-Key 0x0D  # Enter
      Start-Sleep -Milliseconds 800
      Snap-All $w ("rename-{0}-dup" -f $mn) 0 $true | Out-Null
      Dismiss-Dialogs
      Tap-Key 0x1B; Start-Sleep -Milliseconds 250
      Tap-Key 0x1B; Start-Sleep -Milliseconds 250
    }
    Try-Do "$mn rename long" {
      Clear-Selection $ivEl
      $c = Get-ItemCenter $ivEl 'T001.xlsx'
      if ($c) { Mouse-Click $c.x $c.y; Start-Sleep -Milliseconds 250 }
      Tap-Key 0x71
      Start-Sleep -Milliseconds 700
      Send-Combo 0x11 0x41 150
      Send-Paste (('L' * 90) + '.xlsx')
      Start-Sleep -Milliseconds 450
      Snap-All $w ("rename-{0}-long" -f $mn) | Out-Null
      Tap-Key 0x1B
      Start-Sleep -Milliseconds 350
    }
    Try-Do "$mn rename blur" {
      Clear-Selection $ivEl
      $c = Get-ItemCenter $ivEl 'T001.xlsx'
      if ($c) { Mouse-Click $c.x $c.y; Start-Sleep -Milliseconds 250 }
      Tap-Key 0x71
      Start-Sleep -Milliseconds 700
      Send-Combo 0x11 0x41 120
      Send-Paste 'Renamed_Blur.xlsx'
      Start-Sleep -Milliseconds 250
      $items = @(Snap-Items $ivEl)
      $bp = Find-BlankPoint $items $parts0
      Mouse-Click $bp.x $bp.y
      Start-Sleep -Milliseconds 600
      Snap-All $w ("rename-{0}-blurcommit" -f $mn) | Out-Null
      # rename it back through F2 + select all + paste
      $c2 = Get-ItemCenter $ivEl 'Renamed_Blur.xlsx'
      if ($c2) {
        Mouse-Click $c2.x $c2.y; Start-Sleep -Milliseconds 250
        Tap-Key 0x71; Start-Sleep -Milliseconds 600
        Send-Combo 0x11 0x41 120
        Send-Paste 'T001.xlsx'
        Start-Sleep -Milliseconds 200
        Tap-Key 0x0D
        Start-Sleep -Milliseconds 600
      }
    }
    Try-Do "$mn rename resized" {
      Clear-Selection $ivEl
      $c = Get-ItemCenter $ivEl 'T001.xlsx'
      if ($c) { Mouse-Click $c.x $c.y; Start-Sleep -Milliseconds 250 }
      Tap-Key 0x71
      Start-Sleep -Milliseconds 700
      [FPU.Native]::MoveWindow($eh, 0, 0, 820, 700, $true) | Out-Null
      Start-Sleep -Milliseconds 600
      Snap-All $w ("rename-{0}-resized" -f $mn) | Out-Null
      [FPU.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
      Start-Sleep -Milliseconds 600
      Tap-Key 0x1B
      Start-Sleep -Milliseconds 350
    }
    Try-Do "$mn newfolder" {
      Clear-Selection $ivEl
      Click-Empty $w $ivEl $parts0
      [FPU.Native]::Key(0x11, $true); [FPU.Native]::Key(0x10, $true); Start-Sleep -Milliseconds 50
      Tap-Key 0x4E
      [FPU.Native]::Key(0x10, $false); [FPU.Native]::Key(0x11, $false)
      Start-Sleep -Milliseconds 900
      Snap-All $w ("newfolder-{0}-start" -f $mn) | Out-Null
      Send-Paste 'T002.xlsx'
      Start-Sleep -Milliseconds 250
      Tap-Key 0x0D
      Start-Sleep -Milliseconds 800
      Snap-All $w ("newfolder-{0}-dup" -f $mn) 0 $true | Out-Null
      Dismiss-Dialogs
      Tap-Key 0x1B; Start-Sleep -Milliseconds 250
      Tap-Key 0x1B; Start-Sleep -Milliseconds 250
    }
    Try-Do "$mn newfolder long + illegal" {
      $rootEl = $AE::FromHandle($eh); $ivEl = Find-ByName $rootEl 'Items View'
      $nf = Find-ItemEl $ivEl 'New folder'
      if ($nf) {
        try { $sip = $nf.GetCurrentPattern($SIP::Pattern); if ($sip) { $sip.Select() } } catch {}
        Start-Sleep -Milliseconds 300
        Tap-Key 0x71  # F2
        Start-Sleep -Milliseconds 600
      }
      # only type when the inline edit actually has focus
      $ft = ''
      try {
        $fe = [System.Windows.Automation.AutomationElement]::FocusedElement
        if ($fe) { $ft = $fe.Current.ControlType.ProgrammaticName }
      } catch {}
      if ($ft -eq 'ControlType.Edit') {
        Send-Combo 0x11 0x41 120
        Send-Paste (('N' * 80))
        Start-Sleep -Milliseconds 400
        Snap-All $w ("newfolder-{0}-long" -f $mn) | Out-Null
        Send-Combo 0x11 0x41 120
        Send-Paste 'bad\name'
        Start-Sleep -Milliseconds 400
        Snap-All $w ("newfolder-{0}-illegal" -f $mn) | Out-Null
        Tap-Key 0x1B
        Start-Sleep -Milliseconds 350
      }
      # delete the leftover "New folder" via Delete (recycle bin)
      $rootEl = $AE::FromHandle($eh); $ivEl = Find-ByName $rootEl 'Items View'
      $nf = Find-ItemEl $ivEl 'New folder'
      if ($nf) {
        try { $sip = $nf.GetCurrentPattern($SIP::Pattern); if ($sip) { $sip.Select() } } catch {}
        try { $nf.SetFocus() } catch {}
        Start-Sleep -Milliseconds 250
        Tap-Key 0x2E
        Start-Sleep -Milliseconds 600
      }
    }
  }

  if ($mn -eq 'details') {
    Try-Do "$mn sort" {
      Clear-Selection $ivEl
      $slugs = @{ 'Name' = 'name'; 'Date modified' = 'date'; 'Type' = 'type'; 'Size' = 'size' }
      $parts = Get-ViewParts $rootEl
      $cols = $parts.header.columns
      foreach ($colName in @('Name', 'Name', 'Date modified', 'Type', 'Size')) {
        $c = $cols | Where-Object { $_.name -eq $colName } | Select-Object -First 1
        if (-not $c) { continue }
        Mouse-Click ([int]($c.x + $c.w / 2)) ([int]($c.y + $c.h / 2))
        Start-Sleep -Milliseconds 500
        $slug = $slugs[$colName]
        $n = 0
        if ($colName -eq 'Name') { $n = if ($script:nameSortStep) { 2 } else { 1 }; $script:nameSortStep = $true }
        Snap-All $w ("view-details-sort-$slug-$n") | Out-Null
      }
    }
    Try-Do "$mn column resize" {
      Clear-Selection $ivEl
      $parts = Get-ViewParts $rootEl
      $c0 = $parts.header.columns[0]
      $y = [int]($parts.header.y + 12)
      $bx = [int]($c0.x + $c0.w)
      Mouse-Drag $bx $y ($bx + 60) $y (Join-Path $shots 'view-details-colresize-drag.png')
      Snap-All $w 'view-details-colresize-60' | Out-Null
      $parts = Get-ViewParts $rootEl
      $c0 = $parts.header.columns[0]
      Mouse-Drag ([int]($c0.x + $c0.w)) $y ([int]($c0.x + 30)) $y
      Snap-All $w 'view-details-colresize-min' | Out-Null
      $parts = Get-ViewParts $rootEl
      $c0 = $parts.header.columns[0]
      Mouse-Drag ([int]($c0.x + $c0.w)) $y 995 $y
      Snap-All $w 'view-details-colresize-max' | Out-Null
      $parts = Get-ViewParts $rootEl
      $c0 = $parts.header.columns[0]
      $bx = [int]($c0.x + $c0.w)
      Mouse-Click $bx $y; Start-Sleep -Milliseconds 90; Mouse-Click $bx $y
      Start-Sleep -Milliseconds 400
      Snap-All $w 'view-details-colresize-dbl' | Out-Null
      # restore Name column width to 272
      $parts = Get-ViewParts $rootEl
      $c0 = $parts.header.columns[0]
      Mouse-Drag ([int]($c0.x + $c0.w)) $y ([int]($c0.x + 272)) $y
      Snap-All $w 'view-details-colresize-restored' | Out-Null
    }
    Try-Do "$mn group by" {
      Clear-Selection $ivEl
      $opened = Open-BlankMenu 'Group by'
      Log ("group menu opened={0}" -f $opened)
      $ok = Hover-MenuItem 'Group by' 800
      if (-not $ok) { $ok = Invoke-MenuItem 'Group by' 800 }
      Start-Sleep -Milliseconds 300
      $ok2 = Invoke-MenuItem 'Type' 900
      if (-not $ok2) { $ok2 = Invoke-MenuItem 'Type' 900 }
      Log ("group by hover={0} click={1}" -f $ok, $ok2)
      Start-Sleep -Milliseconds 500
      Snap-All $w 'view-details-group-type' 0 $true | Out-Null
      # back to no grouping
      Close-Menus
      Start-Sleep -Milliseconds 200
      $opened = Open-BlankMenu 'Group by'
      Log ("group reset menu opened={0}" -f $opened)
      $ok = Hover-MenuItem 'Group by' 800
      if (-not $ok) { $ok = Invoke-MenuItem 'Group by' 800 }
      Start-Sleep -Milliseconds 300
      $ok3 = Invoke-MenuItem '(None)' 900
      if (-not $ok3) { $ok3 = Invoke-MenuItem 'None' 900 }
      Log ("group none hover={0} click={1}" -f $ok, $ok3)
      Start-Sleep -Milliseconds 500
      Snap-All $w 'view-details-group-none' 0 $true | Out-Null
    }
  }
}

try { $w.Quit() } catch {}
Log 'STATES DONE'
