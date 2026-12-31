# FIFTH ROUND c / isolated tooltip probe.
# Uses ShowWindow (hide/minimize) instead of WM_CLOSE, and never clicks at
# dialog coordinates, so no native crash / window loss can occur.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common5.ps1"

$root = 'C:\probe\v5'
Ensure-Dir $root
$shots = Start-Round4 $root 'tooltip'
$sample = Join-Path $root 'tooltip'
Ensure-Dir $sample
1..12 | ForEach-Object { New-File $sample ('T{0:d3}.xlsx' -f $_) (16 + $_ * 16) }
New-File $sample 'This_Is_A_Very_Long_File_Name_That_Will_Be_Truncated_In_Most_Views_0123456789_ABCDEFGHIJKLMNOP.txt' 2048
New-File $sample 'Notes.txt' 64
Ensure-Dir (Join-Path $sample 'AlphaFolder')

Restart-Explorer
$w = Open-Explorer $sample 'tooltip'
Size4 $w 1024 740
Focus-List $w
Switch-View $w $script:Modes[5] | Out-Null
$eh = [long]$w.HWND
Log 'TOOLTIP init done'

# hide/minimise overlays (never close them)
$overlay = @()
foreach ($p in @(Get-TopWindows5)) {
  if ($p.cls -eq '#32770' -and $p.visible -and $p.w -gt 0) {
    [FP5.Native]::ShowWindow([IntPtr]$p.hwnd, 0) | Out-Null
    $overlay += [ordered]@{ hwnd = $p.hwnd; cls = $p.cls; title = $p.title; action = 'hide'; rect = [ordered]@{ x = $p.x; y = $p.y; w = $p.w; h = $p.h } }
  } elseif ($p.cls -eq 'CabinetWClass' -and $p.hwnd -ne $eh -and $p.visible) {
    [FP5.Native]::ShowWindow([IntPtr]$p.hwnd, 6) | Out-Null
    $overlay += [ordered]@{ hwnd = $p.hwnd; cls = $p.cls; title = $p.title; action = 'minimize'; rect = [ordered]@{ x = $p.x; y = $p.y; w = $p.w; h = $p.h } }
  }
}
[FPU.Native]::SetForegroundWindow([IntPtr]$eh) | Out-Null
Start-Sleep -Milliseconds 600
Save-Json ([ordered]@{ tag = 'tooltip-overlays'; target_hwnd = $eh; foreground = [long][FP5.Native]::GetForegroundWindow().ToInt64(); overlays = $overlay; windows = @(Get-TopWindows5) }) (Join-Path $shots 'tooltip-overlays.json')

function Snap-Tip5([string]$tag, [int]$cx, [int]$cy, [string]$baseline) {
  $wins = @(Get-TopWindows5)
  $tips = @(Find-All5 $AE::RootElement 1600 | Where-Object { $_.type -eq 'ControlType.ToolTip' -or $_.cls -match 'tooltips_class32|Tooltip|ToolTip' })
  $near = @(Find-All5 $AE::RootElement 1600 | Where-Object { $_.x -ge ($cx - 320) -and $_.x -le ($cx + 420) -and $_.y -ge ($cy - 220) -and $_.y -le ($cy + 220) -and $_.w -gt 20 -and $_.h -gt 8 })
  $trees = @()
  foreach ($p in $wins) {
    if ($p.cls -ne 'tooltips_class32' -or $p.w -le 0 -or $p.h -le 0) { continue }
    try { $trees += [ordered]@{ hwnd = $p.hwnd; rect = [ordered]@{ x = $p.x; y = $p.y; w = $p.w; h = $p.h }; nodes = @(Get-RawTree5 ($AE::FromHandle([IntPtr]$p.hwnd)) 6 200); children = @(Get-ChildWindows5 $p.hwnd) } } catch {}
  }
  Shot4 $shots $tag
  $d = Diff5 $baseline (Join-Path $shots ($tag + '.png')) 100 100 900 650
  Save-Json ([ordered]@{
    tag = $tag; cursor = [ordered]@{ x = $cx; y = $cy }; foreground = [long][FP5.Native]::GetForegroundWindow().ToInt64()
    target_hwnd = $eh; windows = $wins; tooltip_nodes = $tips; tooltip_trees = $trees; near_nodes = $near; diff = $d
  }) (Join-Path $shots ($tag + '.json'))
  Log ("$tag diff=$($d.changed) bbox=" + ($d.bbox | ConvertTo-Json -Compress -Depth 4) + " tips=" + $tips.Count + " trees=" + $trees.Count)
  return $d
}

function Hover-Case5([string]$label, [int]$cx, [int]$cy) {
  Close-Menus
  Mouse-Move 512 10
  Start-Sleep -Milliseconds 700
  $base = Join-Path $shots ('htip-' + $label + '-baseline.png')
  Save-Screen $base
  Mouse-Move ($cx - 120) ($cy - 60)
  Start-Sleep -Milliseconds 300
  Mouse-Move $cx $cy
  Start-Sleep -Milliseconds 100
  Mouse-Move ($cx + 2) $cy
  Start-Sleep -Milliseconds 80
  Mouse-Move $cx $cy
  $prev = 0; $rows = @()
  foreach ($ms in @(300, 800, 1500, 2500, 4000)) {
    Start-Sleep -Milliseconds ($ms - $prev); $prev = $ms
    $tag = 'htip-' + $label + '-' + $ms
    $d = Snap-Tip5 $tag $cx $cy $base
    $rows += [ordered]@{ ms = $ms; changed = $d.changed; bbox = $d.bbox; new_colors = $d.new_colors }
  }
  Save-Json ([ordered]@{ tag = 'htip-' + $label + '-summary'; cursor = [ordered]@{ x = $cx; y = $cy }; rows = $rows }) (Join-Path $shots ('htip-' + $label + '-summary.json'))
}

# case 1: long truncated name in Details view
try {
  $iv = Get-IV4 $w
  $longName = 'This_Is_A_Very_Long_File_Name_That_Will_Be_Truncated_In_Most_Views_0123456789_ABCDEFGHIJKLMNOP.txt'
  $iel = Find-ItemEl $iv $longName
  if (-not $iel) { $iel = Find-ItemEl $iv 'T001.xlsx' }
  $ir = $iel.Current.BoundingRectangle
  Save-Json ([ordered]@{ tag = 'tip-item-target'; rect = [ordered]@{ x = R2 $ir.X; y = R2 $ir.Y; w = R2 $ir.Width; h = R2 $ir.Height }; children = @(Find-All5 $iel 40) }) (Join-Path $shots 'tip-item-target.json')
  Hover-Case5 'longname' ([int]($ir.X + 40)) ([int]($ir.Y + $ir.Height / 2))
} catch { Log ("ERR longname :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# case 2: command bar button (Up arrow) - classic AppBarButton tooltip
try { Hover-Case5 'toolbar' 131 105 } catch { Log ("ERR toolbar :: " + $_.Exception.Message) }
# case 3: column header
try { Hover-Case5 'header' 300 148 } catch { Log ("ERR header :: " + $_.Exception.Message) }
# case 4: navigation pane item
try { Hover-Case5 'navpane' 80 220 } catch { Log ("ERR navpane :: " + $_.Exception.Message) }

# restore hidden/minimized overlays
foreach ($o in $overlay) {
  $cmd = if ($o.action -eq 'hide') { 5 } else { 9 }
  try { [FP5.Native]::ShowWindow([IntPtr]$o.hwnd, $cmd) | Out-Null } catch {}
}
Log 'TOOLTIP5 DONE'
