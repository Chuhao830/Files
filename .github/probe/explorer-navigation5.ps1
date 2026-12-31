# FIFTH ROUND / navigation, tooltip, search results, tabs probe.
# Gap 3: navigation pane splitter hit point (coordinate scan + child window classes).
# Gap 4: tooltip real rectangle (top-level window enumeration + pixel diff).
# Gap 5: search-results mode list geometry (RawView / FindAll descendants).
# Gap 6: multi-tab chrome geometry with COM object re-acquisition.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common5.ps1"

$root = 'C:\probe\v5'
Ensure-Dir $root
$shots = Start-Round4 $root 'nav'
$sample = Join-Path $root 'nav'
Ensure-Dir $sample
1..12 | ForEach-Object { New-File $sample ('T{0:d3}.xlsx' -f $_) (16 + $_ * 16) }
New-File $sample 'This_Is_A_Very_Long_File_Name_That_Will_Be_Truncated_In_Most_Views_0123456789_ABCDEFGHIJKLMNOP.txt' 2048
New-File $sample 'Notes.txt' 64
Ensure-Dir (Join-Path $sample 'AlphaFolder')
Ensure-Dir (Join-Path $sample 'BetaFolder')

Restart-Explorer
$w = Open-Explorer $sample 'nav'
Size4 $w 1024 740
Focus-List $w
Switch-View $w $script:Modes[5] | Out-Null   # details
$iv = Get-IV4 $w
Log 'nav init done'

function Reacquire5([string]$tag) {
  $shell = New-Object -ComObject Shell.Application
  $cand = @()
  for ($i = 0; $i -lt 30 -and $cand.Count -eq 0; $i++) {
    try { $cand = @($shell.Windows() | Where-Object { $_.LocationURL -like "*$tag*" }) } catch {}
    if ($cand.Count -eq 0) { Start-Sleep -Milliseconds 300 }
  }
  if ($cand.Count -eq 0) { return $null }
  return $cand[0]
}
function IV-X5 {
  $p = Get-ViewParts (Get-Root4 $w)
  if ($p.items_view) { return @($p.items_view.x, $p.items_view.w, $p.items_view.y, $p.items_view.h) }
  return @(-1, -1, -1, -1)
}

function Dismiss-SystemDialogs5 {
  # runner sometimes shows a "System Properties / temporary paging file" #32770 dialog
  # that covers the file list and blocks hover/tooltip behaviour.
  $n = 0
  foreach ($p in @(Get-TopWindows5)) {
    if ($p.cls -ne '#32770' -or -not $p.visible -or $p.w -le 0) { continue }
    try {
      $el = $AE::FromHandle([IntPtr]$p.hwnd)
      $btn = $el.FindFirst($TS::Descendants, (New-Object System.Windows.Automation.PropertyCondition($AE::NameProperty, 'OK')))
      if ($btn) {
        $ip = $btn.GetCurrentPattern($IP::Pattern); $ip.Invoke(); $n++
      } else {
        Mouse-Click ([int]($p.x + $p.w / 2)) ([int]($p.y + $p.h - 20)); $n++
      }
      Start-Sleep -Milliseconds 300
    } catch {}
  }
  if ($n -gt 0) { Log "dismissed $n system dialog(s)" }
  return $n
}

# ================================================================ 1. splitter coordinate scan
try {
  $eh = [long]$w.HWND
  $kids = @(Get-ChildWindows5 $eh)
  Save-Json ([ordered]@{ tag = 'child-windows'; hwnd = $eh; windows = $kids }) (Join-Path $shots 'child-windows.json')
  $raw = @(Snap-WindowTree5 $w $shots 'splitter-raw-baseline' 1100)
  $near = @($raw | Where-Object { $_.x -ge 150 -and $_.x -le 185 -and $_.h -gt 100 })
  Save-Json ([ordered]@{ tag = 'splitter-candidate-nodes'; nodes = $near }) (Join-Path $shots 'splitter-candidate-nodes.json')
  $scan = @()
  $before = IV-X5
  Log "splitter baseline IV = $($before -join ',')"
  foreach ($xx in @(155, 157, 159, 161, 163, 165, 167, 169, 171, 173, 175, 177)) {
    Close-Menus
    Mouse-Move 512 10
    Start-Sleep -Milliseconds 200
    $b = IV-X5
    Mouse-Drag $xx 400 ($xx + 76) 400 '' 8 420
    $a = IV-X5
    $hit = ($a[0] -ne $b[0]) -or ($a[1] -ne $b[1])
    $scan += [ordered]@{ x = $xx; before = $b; after = $a; hit = $hit }
    Log "splitter x=$xx before=$($b -join ',') after=$($a -join ',') hit=$hit"
    if ($hit) {
      Shot4 $shots ('splitter-hit-' + $xx)
      Snap4 $w $shots ('splitter-hit-state-' + $xx) 0 $true
      Mouse-Drag ($xx + 76) 400 $xx 400 '' 8 420
      $c = IV-X5
      Log "splitter restored x=$xx -> $($c -join ',')"
      $scan[-1].restored = $c
    }
  }
  Save-Json ([ordered]@{ tag = 'splitter-scan'; baseline = $before; rows = $scan }) (Join-Path $shots 'splitter-scan.json')
  Shot4 $shots 'splitter-scan-final'
} catch { Log ("ERR splitter :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ================================================================ 2. tooltip
try {
  Close-Menus
  Dismiss-SystemDialogs5 | Out-Null
  Mouse-Move 512 10
  Start-Sleep -Milliseconds 700
  Shot4 $shots 'tip-baseline'
  $baseWins = @(Get-TopWindows5)
  Save-Json ([ordered]@{ tag = 'tip-baseline-windows'; windows = $baseWins }) (Join-Path $shots 'tip-baseline-windows.json')
  $longName = 'This_Is_A_Very_Long_File_Name_That_Will_Be_Truncated_In_Most_Views_0123456789_ABCDEFGHIJKLMNOP.txt'
  $iel = Find-ItemEl (Get-IV4 $w) $longName
  if (-not $iel) { $iel = Find-ItemEl (Get-IV4 $w) 'T001.xlsx' }
  $ir = $iel.Current.BoundingRectangle
  $cx = [int]($ir.X + 40); $cy = [int]($ir.Y + $ir.Height / 2)
  Log "tooltip over name text ($cx,$cy) item rect=($($ir.X),$($ir.Y),$($ir.Width),$($ir.Height))"
  Save-Json ([ordered]@{ tag = 'tip-target'; cursor = [ordered]@{ x = $cx; y = $cy }; item = [ordered]@{ x = R2 $ir.X; y = R2 $ir.Y; w = R2 $ir.Width; h = R2 $ir.Height } }) (Join-Path $shots 'tip-target.json')
  Mouse-Move ($cx - 150) ($cy - 100)
  Start-Sleep -Milliseconds 350
  Mouse-Move $cx $cy
  Start-Sleep -Milliseconds 120
  Mouse-Move ($cx + 2) $cy     # generate a real WM_MOUSEMOVE on the item
  Start-Sleep -Milliseconds 80
  Mouse-Move $cx $cy
  $rows = @()
  $prevMs = 0
  foreach ($ms in @(200, 500, 900, 1500, 2500, 4000)) {
    Start-Sleep -Milliseconds ($ms - $prevMs)
    $prevMs = $ms
    $tag = 'tip-' + $ms
    $wins = @(Get-TopWindows5)
    $near = @(Find-All5 $AE::RootElement 1600 | Where-Object { $_.x -ge ($cx - 300) -and $_.x -le ($cx + 400) -and $_.y -ge ($cy - 200) -and $_.y -le ($cy + 200) -and $_.w -gt 20 -and $_.h -gt 8 })
    Shot4 $shots $tag
    $d = Diff5 (Join-Path $shots 'tip-baseline.png') (Join-Path $shots ($tag + '.png')) 168 136 1016 708
    $trees = @()
    foreach ($p in @(Get-PopupWindows5)) {
      if ($p.w -le 0 -or $p.h -le 0) { continue }
      try { $trees += [ordered]@{ hwnd = $p.hwnd; cls = $p.cls; title = $p.title; rect = [ordered]@{ x = $p.x; y = $p.y; w = $p.w; h = $p.h }; nodes = @(Get-RawTree5 ($AE::FromHandle([IntPtr]$p.hwnd)) 6 250) } } catch {}
    }
    $tips = @(Find-All5 $AE::RootElement 1600 | Where-Object { $_.type -eq 'ControlType.ToolTip' -or $_.cls -match 'tooltips_class32|Tooltip|ToolTip' })
    Save-Json ([ordered]@{ tag = $tag; wait_ms = $ms; cursor = [ordered]@{ x = $cx; y = $cy }; windows = $wins; popup_trees = $trees; near_nodes = $near; tooltip_nodes = $tips; diff = $d }) (Join-Path $shots ($tag + '.json'))
    $rows += [ordered]@{ ms = $ms; diff = $d; windows = @($wins | Where-Object { $_.cls -match 'tooltip|CoreWindow|Xaml|Popup' } | ForEach-Object { [ordered]@{ cls = $_.cls; title = $_.title; x = $_.x; y = $_.y; w = $_.w; h = $_.h } }) }
    Log "tooltip $ms ms diff=$($d.changed) bbox=$($d.bbox | ConvertTo-Json -Compress -Depth 4)"
  }
  Save-Json ([ordered]@{ tag = 'tooltip-summary'; rows = $rows }) (Join-Path $shots 'tooltip-summary.json')
  # tooltip on column header and toolbar button
  foreach ($t in @(@{ tag = 'tip-header'; x = 300; y = 148 }, @{ tag = 'tip-toolbar'; x = 163; y = 105 })) {
    Dismiss-SystemDialogs5 | Out-Null
    Mouse-Move 512 10; Start-Sleep -Milliseconds 400
    Mouse-Move ([int]$t.x) ([int]$t.y)
    Start-Sleep -Milliseconds 1800
    Shot4 $shots $t.tag
    $d = Diff5 (Join-Path $shots 'tip-baseline.png') (Join-Path $shots ($t.tag + '.png')) 100 100 700 500
    $wins = @(Get-TopWindows5)
    Save-Json ([ordered]@{ tag = $t.tag; windows = $wins; diff = $d; near = @(Find-All5 $AE::RootElement 1600 | Where-Object { $_.x -ge ($t.x - 250) -and $_.x -le ($t.x + 350) -and $_.y -ge ($t.y - 100) -and $_.y -le ($t.y + 200) -and $_.w -gt 20 }) }) (Join-Path $shots ($t.tag + '.json'))
  }
} catch { Log ("ERR tooltip :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ================================================================ 3. search results
try {
  Close-Menus
  Mouse-Move 512 10
  Shot4 $shots 'search-baseline'
  Mouse-Click 880 60
  Start-Sleep -Milliseconds 400
  Snap-WindowTree5 $w $shots 'searchbox-active-raw' 1100 | Out-Null
  Send-Paste 'T00'
  Start-Sleep -Seconds 3
  $rec = Snap4 $w $shots 'search-results' 0 $true
  $raw = @(Snap-WindowTree5 $w $shots 'search-results-raw' 1400)
  $desc = @(Find-All5 (Get-Root4 $w) 1400)
  $d = Diff5 (Join-Path $shots 'search-baseline.png') (Join-Path $shots 'search-results.png') 168 136 1016 708
  Save-Json ([ordered]@{
    tag = 'search-results-summary'; view_mode = $rec.view_mode; items = @($rec.items | ForEach-Object { $_.name })
    parts = $rec.parts; raw_count = $raw.Count; descendants = $desc; diff = $d
  }) (Join-Path $shots 'search-results-summary.json')
  Log "search results: items=$($rec.items.Count) raw=$($raw.Count) desc=$($desc.Count) diff=$($d.changed)"
  # second query with a name that has no result
  Send-Combo 0x11 0x41 200
  Send-Paste 'ZZZ_NO_MATCH'
  Start-Sleep -Seconds 2
  Snap4 $w $shots 'search-noresult' 0 $true
  Snap-WindowTree5 $w $shots 'search-noresult-raw' 1200 | Out-Null
  Send-Combo 0x11 0x41 200
  Tap-Key 0x1B
  Start-Sleep -Milliseconds 800
  Snap4 $w $shots 'search-closed' 0 $true
} catch { Log ("ERR search :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ================================================================ 4. tabs
try {
  Close-Menus
  $w = Reacquire5 'nav'
  Size4 $w 1024 740
  Focus-List $w
  Switch-View $w $script:Modes[5] | Out-Null
  Snap-WindowTree5 $w $shots 'tabs-1-raw' 1100 | Out-Null
  Shot4 $shots 'tabs-1'
  $tabRows = @()
  foreach ($i in @(2, 3)) {
    Send-Combo 0x11 0x54 1100    # Ctrl+T
    $w2 = Reacquire5 'nav'
    if ($w2) { $w = $w2 } else { Log "MISS reacquire after Ctrl+T $i" }
    Size4 $w 1024 740
    $tag = 'tabs-' + $i
    Snap4 $w $shots $tag 0 $true
    $raw = @(Snap-WindowTree5 $w $shots ($tag + '-raw') 1200)
    $tabs = @($raw | Where-Object { $_.type -match 'TabItem' -or $_.name -match 'Tab|Add New' -or $_.cls -match 'Tab|ListViewItem' })
    Save-Json ([ordered]@{ tag = $tag + '-nodes'; tab_nodes = $tabs }) (Join-Path $shots ($tag + '-nodes.json'))
    $tabRows += [ordered]@{ n = $i; hwnd = [long]$w.HWND; nodes = $tabs }
    Log "tabs $i hwnd=$($w.HWND) tab_nodes=$($tabs.Count)"
  }
  # Ctrl+Tab switch and Ctrl+W close one of three tabs (safe now)
  Send-Combo 0x11 0x09 700   # Ctrl+Tab
  $w = Reacquire5 'nav'
  Snap4 $w $shots 'tabs-ctrl-tab' 0 $true
  Snap-WindowTree5 $w $shots 'tabs-ctrl-tab-raw' 1200 | Out-Null
  Send-Combo 0x11 0x57 700   # Ctrl+W
  $w = Reacquire5 'nav'
  if ($w) {
    Snap4 $w $shots 'tabs-after-close' 0 $true
    Snap-WindowTree5 $w $shots 'tabs-after-close-raw' 1200 | Out-Null
  } else { Log 'MISS reacquire after Ctrl+W' }
  Save-Json ([ordered]@{ tag = 'tabs-summary'; rows = $tabRows }) (Join-Path $shots 'tabs-summary.json')
  # colors of active / inactive tab areas
  $cols = Top-Colors5 (Join-Path $shots 'tabs-3.png') 0 0 320 40 12
  Save-Json ([ordered]@{ tag = 'tabs-colors'; colors = $cols }) (Join-Path $shots 'tabs-colors.json')
} catch { Log ("ERR tabs :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

Log 'NAV5 DONE'
