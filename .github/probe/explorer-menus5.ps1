# FIFTH ROUND / menus + grouping probe.
# Gap 1: Sort by / Group by submenu item list (XAML popup layer).
# Gap 2: Group by each dimension (via IShellFolderViewDual GroupBy) and group headers.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common5.ps1"

$root = 'C:\probe\v5'
Ensure-Dir $root
$shots = Start-Round4 $root 'menus'
$sample = Join-Path $root 'menus'
Ensure-Dir $sample
1..8 | ForEach-Object { New-File $sample ('T{0:d3}.xlsx' -f $_) (16 + $_ * 32) }
New-File $sample 'Notes.txt' 64
New-File $sample 'Picture.png' 2048
New-File $sample 'Manual.pdf' 12288
New-File $sample 'Long_Name_For_Grouping_Test_0123456789_ABCDEFGHIJ.xlsx' 65536
Ensure-Dir (Join-Path $sample 'AlphaFolder')
Ensure-Dir (Join-Path $sample 'BetaFolder')
$when = [datetime]'2026-12-30T13:09:00'
Get-ChildItem $sample | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }
# give a few items different dates so grouping by date has >1 group
try { (Get-Item (Join-Path $sample 'T001.xlsx')).LastWriteTime = [datetime]'2025-03-04T09:15:00' } catch {}
try { (Get-Item (Join-Path $sample 'T002.xlsx')).LastWriteTime = [datetime]'2025-03-04T09:15:00' } catch {}
try { (Get-Item (Join-Path $sample 'Notes.txt')).LastWriteTime = [datetime]'2024-01-02T17:40:00' } catch {}

Restart-Explorer
$w = Open-Explorer $sample 'menus'
Size4 $w 1024 740
Focus-List $w
Switch-View $w $script:Modes[5] | Out-Null   # details
$iv = Get-IV4 $w
Log 'menus init done'

# ================================================================ 1. submenu popups
function Save-AllWindows5([string]$tag) {
  $wins = @(Get-TopWindows5)
  Save-Json ([ordered]@{ tag = $tag; windows = $wins }) (Join-Path $shots ($tag + '.json'))
  return $wins
}
function Snap-Sub5([string]$tag, [int]$cx, [int]$cy) {
  $wins = @(Get-PopupWindows5)
  $trees = @()
  foreach ($p in $wins) {
    if ($p.w -le 0 -or $p.h -le 0) { continue }
    try {
      $el = $AE::FromHandle([IntPtr]$p.hwnd)
      $trees += [ordered]@{ hwnd = $p.hwnd; cls = $p.cls; title = $p.title; rect = [ordered]@{ x = $p.x; y = $p.y; w = $p.w; h = $p.h }; nodes = @(Get-RawTree5 $el 8 500) }
    } catch {}
  }
  $near = @(Find-All5 $AE::RootElement 1600 | Where-Object { $_.x -ge ($cx - 320) -and $_.x -le ($cx + 420) -and $_.y -ge ($cy - 320) -and $_.y -le ($cy + 420) })
  $menu = @(Get-OpenMenuItems | ForEach-Object { [ordered]@{ name = $_.name; type = $_.type; x = $_.x; y = $_.y; w = $_.w; h = $_.h } })
  Save-Json ([ordered]@{ tag = $tag; cursor = [ordered]@{ x = $cx; y = $cy }; windows = $wins; popup_trees = $trees; near_nodes = $near; menu_items = $menu; menus = @(Get-MenuSnapshot) }) (Join-Path $shots ($tag + '.json'))
  Shot4 $shots $tag
  Crop5 (Join-Path $shots ($tag + '.png')) (Join-Path $shots ($tag + '-crop.png')) ([int]($cx - 300)) ([int]($cy - 220)) 700 520
  return $wins
}

try {
  Close-Menus
  Save-AllWindows5 'windows-baseline' | Out-Null
  Mouse-Click 900 600 'right'
  Start-Sleep -Milliseconds 500
  $base = @(Snap-Menu4 $shots 'blank-menu-base')
  Save-AllWindows5 'windows-with-menu' | Out-Null
  foreach ($label in @('Sort by', 'Group by')) {
    $it = @($base | Where-Object { ($_.name -replace '&', '').Trim().StartsWith($label, [System.StringComparison]::OrdinalIgnoreCase) }) | Select-Object -First 1
    if (-not $it) { Log "MISS menu item $label"; continue }
    $cx = [int]($it.x + $it.w / 2); $cy = [int]($it.y + $it.h / 2)
    Log "$label at ($cx,$cy) rect=($($it.x),$($it.y),$($it.w),$($it.h))"
    # (a) pure hover, 1.2s
    Mouse-Move $cx $cy
    Start-Sleep -Milliseconds 1200
    Snap-Sub5 ('sub-' + ($label -replace ' ', '') + '-hover') $cx $cy | Out-Null
    # (b) hover then move to the right edge (submenu usually opens to the right)
    Mouse-Move ([int]($it.x + $it.w - 12)) $cy
    Start-Sleep -Milliseconds 900
    Snap-Sub5 ('sub-' + ($label -replace ' ', '') + '-edge') $cx $cy | Out-Null
    # (c) invoke via InvokePattern then capture immediately
    $ok = Invoke-MenuItem $label 180
    Snap-Sub5 ('sub-' + ($label -replace ' ', '') + '-invoke') $cx $cy | Out-Null
    Save-Json ([ordered]@{ tag = $label; invoked = $ok }) (Join-Path $shots ('sub-' + ($label -replace ' ', '') + '-invoke-ok.json'))
    Close-Menus
    Start-Sleep -Milliseconds 250
  }
  # (d) keyboard navigation: right-click blank, Down×n, Right to expand
  Mouse-Click 900 600 'right'
  Start-Sleep -Milliseconds 450
  $kb = @(Get-OpenMenuItems)
  Save-Json ([ordered]@{ tag = 'kbd-menu-base'; items = @($kb | ForEach-Object { [ordered]@{ name = $_.name; x = $_.x; y = $_.y; w = $_.w; h = $_.h } }) }) (Join-Path $shots 'kbd-menu-base.json')
  for ($i = 1; $i -le 5; $i++) {
    Tap-Key 0x28   # Down
    Start-Sleep -Milliseconds 140
    Snap-Focus4 $shots ('kbd-down-' + $i) | Out-Null
  }
  Tap-Key 0x27     # Right - expand submenu
  Start-Sleep -Milliseconds 700
  Snap-Sub5 'sub-kbd-right' 900 600 | Out-Null
  Snap-Focus4 $shots 'kbd-right-focus' | Out-Null
  Close-Menus
} catch { Log ("ERR submenu :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------- 1b. precise submenu expansion (focus sequence: Down x1 = Sort by, x2 = Group by)
try {
  # (e) keyboard: Down to item then Right / Enter
  foreach ($cfg in @(@('SortBy',1), @('GroupBy',2))) {
    $label = $cfg[0]; $downs = [int]$cfg[1]
    foreach ($act in @('Right','Enter')) {
      Close-Menus
      Mouse-Click 900 600 'right'
      Start-Sleep -Milliseconds 450
      for ($k=0; $k -lt $downs; $k++) { Tap-Key 0x28; Start-Sleep -Milliseconds 130 }
      if ($act -eq 'Right') { Tap-Key 0x27 } else { Tap-Key 0x0D }
      Start-Sleep -Milliseconds 750
      Snap-Sub5 ('sub-kbd-' + $label + '-' + $act) 900 600 | Out-Null
      Snap-Focus4 $shots ('sub-kbd-' + $label + '-' + $act + '-focus') | Out-Null
      Close-Menus
    }
  }
  # (f) physical click on the menu item centre
  foreach ($cfg in @(@('SortBy',377), @('GroupBy',409))) {
    Close-Menus
    Mouse-Click 900 600 'right'
    Start-Sleep -Milliseconds 450
    Mouse-Click 766 ([int]$cfg[1])
    Start-Sleep -Milliseconds 850
    Snap-Sub5 ('sub-' + $cfg[0] + '-click') 766 ([int]$cfg[1]) | Out-Null
    Close-Menus
  }
  # (g) View submenu (keyboard Down x0 -> View is first) for comparison
  Close-Menus
  Mouse-Click 900 600 'right'
  Start-Sleep -Milliseconds 450
  Tap-Key 0x28
  Tap-Key 0x27
  Start-Sleep -Milliseconds 700
  Snap-Sub5 'sub-kbd-View-Right' 900 600 | Out-Null
  Close-Menus
} catch { Log ("ERR submenu-expand :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ================================================================ 2. GroupBy via COM
function Group-Probe5([string]$key, [string]$label, [string]$view) {
  try {
    if ($view -ne '') { Switch-View $w $script:Modes[[int]$view] | Out-Null }
    $doc = $w.Document
    if ($key -eq 'NONE') { $doc.GroupBy = $null } else { $doc.GroupBy = $key }
    Start-Sleep -Milliseconds 1100
    $read = ''
    $sort = ''
    try { $read = [string]$doc.GroupBy } catch { $read = 'ERR:' + $_.Exception.Message }
    try { $sort = [string]$doc.SortColumns } catch {}
    $tag = 'grp-' + $label + $(if ($view -ne '') { '-' + $view } else { '' })
    $rec = Snap4 $w $shots $tag 0 $true
    $raw = @(Snap-WindowTree5 $w $shots ($tag + '-raw') 1100)
    $groups = @($raw | Where-Object { $_.type -match 'Group' -or $_.cls -match 'Group|Header' -or ($_.name -match '\(\d+\)' -and $_.w -gt 100) })
    Save-Json ([ordered]@{
      tag = $tag; key = $key; readback = $read; sort_columns = $sort; view_mode = $rec.view_mode
      item_names = @($rec.items | ForEach-Object { $_.name })
      item_rects = @($rec.items | ForEach-Object { [ordered]@{ name = $_.name; x = $_.x; y = $_.y; w = $_.w; h = $_.h } })
      group_nodes = $groups
      header_columns = @($rec.parts.header.columns)
    }) (Join-Path $shots ($tag + '-summary.json'))
    Log "GROUP $label readback=$read n_items=$($rec.items.Count) group_nodes=$($groups.Count)"
  } catch { Log ("ERR group-$label :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
}

try {
  $doc = $w.Document
  try { Log ("GroupBy API available: " + [string]$doc.GroupBy) } catch { Log ("GroupBy API ERR " + $_.Exception.Message) }
  try { Log ("SortColumns: " + [string]$doc.SortColumns) } catch {}
  Save-Json ([ordered]@{ tag = 'com-api'; groupby = [string]$doc.GroupBy; sortcolumns = [string]$doc.SortColumns; viewmode = [int]$doc.CurrentViewMode }) (Join-Path $shots 'com-api.json')
} catch { Log ("ERR com-api :: " + $_.Exception.Message) }

Group-Probe5 'System.ItemNameDisplay' 'Name' ''
Group-Probe5 'System.DateModified' 'DateModified' ''
Group-Probe5 'System.ItemTypeText' 'Type' ''
Group-Probe5 'System.Size' 'Size' ''
Group-Probe5 'System.DateCreated' 'DateCreated' ''
Group-Probe5 'NONE' 'None' ''
Group-Probe5 'System.ItemTypeText' 'Type' 4   # list
Group-Probe5 'System.ItemTypeText' 'Type' 2   # medium
Group-Probe5 'NONE' 'None' 5                 # back to details, no grouping

# group header collapse / expand on Type grouping in details
try {
  Group-Probe5 'System.ItemTypeText' 'Type' 5
  $g = @(Snap-WindowTree5 $w $shots 'grp-collapse-before-raw' 1100)
  $hdrs = @($g | Where-Object { $_.type -match 'Group' -or $_.cls -match 'Group' -or $_.name -match '\(\d+\)' })
  Save-Json ([ordered]@{ tag = 'grp-collapse-headers'; headers = $hdrs }) (Join-Path $shots 'grp-collapse-headers.json')
  if ($hdrs.Count -gt 0) {
    $h = $hdrs[0]
    Mouse-Click ([int]($h.x + 10)) ([int]($h.y + [math]::Min(8, $h.h / 2)))
    Start-Sleep -Milliseconds 600
    Snap4 $w $shots 'grp-collapse-click' 0 $true
    Snap-WindowTree5 $w $shots 'grp-collapse-after-raw' 1100 | Out-Null
    Mouse-Click ([int]($h.x + 10)) ([int]($h.y + [math]::Min(8, $h.h / 2)))
    Start-Sleep -Milliseconds 500
    Snap4 $w $shots 'grp-expand-click' 0 $true
  }
  Group-Probe5 'NONE' 'FinalNone' 5
} catch { Log ("ERR collapse :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

Log 'MENUS5 DONE'
