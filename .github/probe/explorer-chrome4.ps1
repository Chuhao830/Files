# FOURTH ROUND / window chrome + menus probe.
# Closes gaps: navigation pane items & width drag, address bar breadcrumbs, search box
# and search-result list, tab bar, "Show more options" legacy menu, header context menu
# retry, column Filter dropdown, Sort by / Group by submenus + group headers/collapse,
# column double-click autofit retry.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common4.ps1"

$root = 'C:\probe\v4'
Ensure-Dir $root
$shots = Start-Round4 $root 'chrome'
$sample = Join-Path $root 'chrome'
Ensure-Dir $sample
1..8 | ForEach-Object { New-File $sample ('T{0:d3}.xlsx' -f $_) 16 }
New-File $sample 'Notes.txt' 64
New-File $sample 'Long_Name_For_Column_Autofit_Test_0123456789_ABCDEFGHIJ.xlsx' 2048
Ensure-Dir (Join-Path $sample 'AlphaFolder')
Ensure-Dir (Join-Path $sample 'BetaFolder')
$when = [datetime]'2026-12-30T13:09:00'
Get-ChildItem $sample | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }

function DoubleClick4([int]$x, [int]$y) {
  [FPU.Native]::SetCursorPos($x, $y) | Out-Null; Start-Sleep -Milliseconds 60
  [FPU.Native]::LeftClick($x, $y); Start-Sleep -Milliseconds 90
  [FPU.Native]::LeftClick($x, $y); Start-Sleep -Milliseconds 600
}
function Full-Tree4($w, [string]$tag) {
  $t = @(Get-Tree (Get-Root4 $w) 9 900)
  Save-Json ([ordered]@{ tag = $tag; nodes = $t }) (Join-Path $shots ($tag + '.json'))
  Shot4 $shots $tag
  return $t
}
function Snap-Header4($w, [string]$tag) {
  $h = @(Get-HeaderCols (Get-Root4 $w))
  Save-Json ([ordered]@{ tag = $tag; columns = $h }) (Join-Path $shots ($tag + '.json'))
  Shot4 $shots $tag
  return $h
}

Restart-Explorer
$w = Open-Explorer $sample 'chrome'
Size4 $w 1024 740
Focus-List $w
Switch-View $w $script:Modes[5] | Out-Null   # details
$iv = Get-IV4 $w
Log 'chrome init done'

# ---------------------------------------------------------------- 1. navigation pane
try {
  $t = Full-Tree4 $w 'navpane-tree'
  $nav = @($t | Where-Object { $_.name -match 'Home|Gallery|Desktop|Downloads|Documents|Pictures|Music|Videos|This PC|Network|Quick|Navigation|OneDrive|Linux|Temp' })
  Save-Json ([ordered]@{ tag = 'navpane-items'; nodes = $nav }) (Join-Path $shots 'navpane-items.json')
} catch { Log ("ERR navpane-tree :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
try {
  Mouse-Drag 164 400 240 400 (Join-Path $shots 'navpane-drag-mid.png') 12 500
  Snap4 $w $shots 'navpane-resized' 0 $true
  Mouse-Drag 240 400 164 400 '' 12 500
  Snap4 $w $shots 'navpane-restored'
} catch { Log ("ERR navpane-width-drag :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
try {
  Mouse-Click 30 220   # This PC expander area
  Start-Sleep -Milliseconds 400
  Full-Tree4 $w 'navpane-expanded'
  Shot4 $shots 'navpane-expanded-shot'
} catch { Log ("ERR navpane-expand :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 2. address bar breadcrumbs
try {
  Full-Tree4 $w 'addressbar-tree'
  Mouse-Click 300 60
  Start-Sleep -Milliseconds 350
  Full-Tree4 $w 'addressbar-clicked'
  Snap-Menu4 $shots 'breadcrumb-menu'
} catch { Log ("ERR addressbar :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 3. search box & search results
try {
  Close-Menus
  Mouse-Click 880 60
  Start-Sleep -Milliseconds 300
  Full-Tree4 $w 'searchbox-active'
  Send-Paste 'T00'
  Start-Sleep -Seconds 2
  Snap4 $w $shots 'search-results' 0 $true
  Full-Tree4 $w 'search-results-tree'
  Send-Combo 0x11 0x41 250   # Ctrl+A
  Tap-Key 0x1B
  Start-Sleep -Milliseconds 600
  Snap4 $w $shots 'search-closed'
} catch { Log ("ERR search :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 4. tabs
try {
  Send-Combo 0x11 0x54 900   # Ctrl+T new tab
  $w = Open-Explorer $sample 'chrome'   # COM object can go stale after a new tab
  Size4 $w 1024 740
  Snap4 $w $shots 'tab-2' 0 $true
  Full-Tree4 $w 'tabs-tree'
  Shot4 $shots 'tabs-shot'
  Mouse-Click 230 22
  Start-Sleep -Milliseconds 400
  Snap4 $w $shots 'tab-back'
  # NOTE: do not send Ctrl+W here - it closes the only Explorer window and
  # invalidates $w.HWND for every following block.
} catch { Log ("ERR tabs :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
# Tab operations can invalidate the COM window object; re-acquire it in script scope.
$w = Open-Explorer $sample 'chrome'
Size4 $w 1024 740
Focus-List $w
Switch-View $w $script:Modes[5] | Out-Null
$iv = Get-IV4 $w
Log 'chrome window re-acquired after tabs'

# ---------------------------------------------------------------- 5. legacy "Show more options" menu
try {
  Close-Menus
  $c = Get-ItemCenter $iv 'T001.xlsx'
  if ($c) { Mouse-Click ([int]$c.x) ([int]$c.y) 'right' }
  Start-Sleep -Milliseconds 400
  $m1 = Snap-Menu4 $shots 'chrome-ctx-item'
  $ok = Hover-MenuItem 'Show more options' 900
  if (-not $ok) { $ok = Invoke-MenuItem 'Show more options' 900 }
  $m2 = Snap-Menu4 $shots 'legacy-menu'
  Save-Json ([ordered]@{ tag = 'legacy-menu-items'; first = $m1; legacy = $m2 }) (Join-Path $shots 'legacy-menu-items.json')
  Close-Menus
} catch { Log ("ERR legacy-menu :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 6. header context menu retry
try {
  Close-Menus
  Mouse-Click 300 148 'right'
  Start-Sleep -Milliseconds 500
  Snap-Menu4 $shots 'header-ctx-menu'
  Full-Tree4 $w 'header-ctx-tree'
  Close-Menus
} catch { Log ("ERR header-ctx :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 7. column filter dropdown
try {
  Close-Menus
  Mouse-Click 431 148
  Start-Sleep -Milliseconds 600
  Snap-Menu4 $shots 'filter-dropdown'
  Full-Tree4 $w 'filter-dropdown-tree'
  Close-Menus
} catch { Log ("ERR filter-dropdown :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 8. Sort by / Group by submenus
try {
  Close-Menus
  Mouse-Click 900 600 'right'
  Start-Sleep -Milliseconds 400
  Snap-Menu4 $shots 'chrome-blank-menu'
  $okSort = Invoke-MenuItem 'Sort by' 900
  Snap-Menu4 $shots 'sortby-submenu'
  Save-Json ([ordered]@{ tag = 'sortby-submenu-invoke'; invoked = $okSort }) (Join-Path $shots 'sortby-submenu-invoke.json')
  Close-Menus
} catch { Log ("ERR sortby-submenu :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
try {
  Close-Menus
  Mouse-Click 900 600 'right'
  Start-Sleep -Milliseconds 400
  $okGroup = Invoke-MenuItem 'Group by' 900
  Snap-Menu4 $shots 'groupby-submenu'
  Save-Json ([ordered]@{ tag = 'groupby-submenu-invoke'; invoked = $okGroup }) (Join-Path $shots 'groupby-submenu-invoke.json')
  Close-Menus
} catch { Log ("ERR groupby-submenu :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
foreach ($g in @('Name', 'Date modified', 'Type', 'Size')) {
  Try4 "group-$g" {
    Close-Menus
    Mouse-Click 900 600 'right'
    Start-Sleep -Milliseconds 350
    Hover-MenuItem 'Group by' 800 | Out-Null
    Start-Sleep -Milliseconds 300
    $ok = Invoke-MenuItem $g 900
    Start-Sleep -Milliseconds 600
    $tag = 'group-' + ($g -replace ' ', '_')
    Snap4 $w $shots $tag 0 $true
    Full-Tree4 $w ($tag + '-tree')
    Save-Json ([ordered]@{ tag = $tag; invoked = $ok }) (Join-Path $shots ($tag + '-invoke.json'))
    Close-Menus
  }
}
try {
  Close-Menus
  Mouse-Click 900 600 'right'
  Start-Sleep -Milliseconds 350
  Hover-MenuItem 'Group by' 800 | Out-Null
  Invoke-MenuItem 'Type' 900 | Out-Null
  Start-Sleep -Milliseconds 700
  Snap4 $w $shots 'group-headers' 0 $true
  Full-Tree4 $w 'group-headers-tree'
  # try to collapse the first group header (left edge of first row)
  Mouse-Click 190 175
  Start-Sleep -Milliseconds 400
  Snap4 $w $shots 'group-collapse-attempt'
  # back to no grouping
  Mouse-Click 900 600 'right'
  Start-Sleep -Milliseconds 350
  Hover-MenuItem 'Group by' 800 | Out-Null
  Invoke-MenuItem 'None' 900 | Out-Null
  Close-Menus
} catch { Log ("ERR group-headers-collapse :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 9. column double-click autofit retry
try {
  Close-Menus
  Snap-Header4 $w 'col-before-dbl'
  DoubleClick4 440 148     # Name / Date modified boundary
  Snap4 $w $shots 'col-after-dbl' 0 $false
  Snap-Header4 $w 'col-after-dbl-header'
  DoubleClick4 584 148     # Date / Type boundary
  Snap-Header4 $w 'col-after-dbl2-header'
  Snap4 $w $shots 'col-after-dbl2'
  # restore by dragging the boundary back
  $h = @(Get-HeaderCols (Get-Root4 $w))
  Log "autofit columns: $(($h | ForEach-Object { $_.name + '=' + $_.w }) -join ', ')"
} catch { Log ("ERR column-autofit :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

Log 'CHROME4 DONE'
