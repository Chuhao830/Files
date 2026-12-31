# FOURTH ROUND / drag & drop + interaction probe.
# Closes gaps: drag highlight/insert indicator, drag to folder/blank/nav pane,
# multi-select drag, item tooltips, window maximize/snap, header sync on horizontal
# scroll, very long path.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common4.ps1"

$root = 'C:\probe\v4'
Ensure-Dir $root
$shots = Start-Round4 $root 'interact'
$sample = Join-Path $root 'interact'
Ensure-Dir $sample
1..12 | ForEach-Object { New-File $sample ('T{0:d3}.xlsx' -f $_) 16 }
New-File $sample 'A_Very_Long_File_Name_That_Should_Trigger_A_Tooltip_When_Hovered_0123456789_ABCDEFGHIJ.xlsx' 16
Ensure-Dir (Join-Path $sample 'DestFolder')
Ensure-Dir (Join-Path $sample 'SubFolder')
$when = [datetime]'2026-12-30T13:09:00'
Get-ChildItem $sample | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }

Restart-Explorer
$w = Open-Explorer $sample 'interact'
Size4 $w 1024 740
Focus-List $w
Switch-View $w $script:Modes[5] | Out-Null   # details
$iv = Get-IV4 $w
Log 'interact init done'

# ---------------------------------------------------------------- 1. drag & drop
Try4 'drag-to-folder' {
  $src = Get-ItemCenter $iv 'T001.xlsx'
  $dst = Get-ItemCenter $iv 'DestFolder'
  if ($src -and $dst) {
    Mouse-Drag ([int]$src.x) ([int]$src.y) ([int]$dst.x) ([int]$dst.y) (Join-Path $shots 'drag-to-folder-mid.png') 16 700
    Snap4 $w $shots 'drag-to-folder-after' 0 $true
  } else { Log 'MISS drag-to-folder centres' }
}
Try4 'drag-to-blank' {
  $iv = Get-IV4 $w
  $src = Get-ItemCenter $iv 'T002.xlsx'
  if ($src) {
    Mouse-Drag ([int]$src.x) ([int]$src.y) 900 600 (Join-Path $shots 'drag-to-blank-mid.png') 16 700
    Snap4 $w $shots 'drag-to-blank-after'
  }
}
Try4 'drag-multi' {
  $iv = Get-IV4 $w
  Clear-Selection $iv
  Click-Item4 $w 'T003.xlsx'
  Click-Item4 $w 'T004.xlsx' -ctrl
  $src = Get-ItemCenter $iv 'T003.xlsx'
  $dst = Get-ItemCenter $iv 'SubFolder'
  if ($src -and $dst) {
    Mouse-Drag ([int]$src.x) ([int]$src.y) ([int]$dst.x) ([int]$dst.y) (Join-Path $shots 'drag-multi-mid.png') 16 700
    Snap4 $w $shots 'drag-multi-after' 0 $true
  }
}
Try4 'drag-navpane' {
  $iv = Get-IV4 $w
  $src = Get-ItemCenter $iv 'T005.xlsx'
  if ($src) {
    Mouse-Drag ([int]$src.x) ([int]$src.y) 80 222 (Join-Path $shots 'drag-navpane-mid.png') 18 700
    Snap4 $w $shots 'drag-navpane-after'
  }
}
Try4 'drag-marquee-visual' {
  $iv = Get-IV4 $w
  Clear-Selection $iv
  Mouse-Drag 190 175 700 500 (Join-Path $shots 'marquee-drag-visual-mid.png') 18 400
  Snap4 $w $shots 'marquee-drag-visual'
}

# ---------------------------------------------------------------- 2. tooltips
Try4 'tooltips' {
  $iv = Get-IV4 $w
  Clear-Selection $iv
  $c = Get-ItemCenter $iv 'A_Very_Long_File_Name_That_Should_Trigger_A_Tooltip_When_Hovered_0123456789_ABCDEFGHIJ.xlsx'
  if ($c) {
    Mouse-Move ([int]($c.x - 40)) ([int]$c.y)
    Start-Sleep -Seconds 2
    $tt = @(Get-Tooltips4)
    Save-Json ([ordered]@{ tag = 'tooltip-longname'; tooltips = $tt }) (Join-Path $shots 'tooltip-longname.json')
    Shot4 $shots 'tooltip-longname'
    Start-Sleep -Seconds 2
    Save-Json ([ordered]@{ tag = 'tooltip-longname-late'; tooltips = @(Get-Tooltips4) }) (Join-Path $shots 'tooltip-longname-late.json')
    Shot4 $shots 'tooltip-longname-late'
  }
  $cf = Get-ItemCenter $iv 'DestFolder'
  if ($cf) {
    Mouse-Move ([int]$cf.x) ([int]$cf.y); Start-Sleep -Seconds 2
    Save-Json ([ordered]@{ tag = 'tooltip-folder'; tooltips = @(Get-Tooltips4) }) (Join-Path $shots 'tooltip-folder.json')
    Shot4 $shots 'tooltip-folder'
  }
  Mouse-Move 300 148; Start-Sleep -Seconds 2
  Save-Json ([ordered]@{ tag = 'tooltip-header'; tooltips = @(Get-Tooltips4) }) (Join-Path $shots 'tooltip-header.json')
  Shot4 $shots 'tooltip-header'
  Mouse-Move 255 110; Start-Sleep -Seconds 2
  Save-Json ([ordered]@{ tag = 'tooltip-toolbar'; tooltips = @(Get-Tooltips4) }) (Join-Path $shots 'tooltip-toolbar.json')
  Shot4 $shots 'tooltip-toolbar'
}

# ---------------------------------------------------------------- 3. window maximize / snap
Try4 'window-states' {
  # Win+Up = maximize
  [FPU.Native]::Key(0x5B, $true); Tap-Key 0x26; [FPU.Native]::Key(0x5B, $false)
  Start-Sleep -Milliseconds 800
  Snap4 $w $shots 'window-maximized' 0 $true
  # Win+Left snap
  [FPU.Native]::Key(0x5B, $true); Tap-Key 0x25; [FPU.Native]::Key(0x5B, $false)
  Start-Sleep -Milliseconds 800
  Snap4 $w $shots 'window-snap-left' 0 $true
  # Win+Right snap
  [FPU.Native]::Key(0x5B, $true); Tap-Key 0x27; [FPU.Native]::Key(0x5B, $false)
  Start-Sleep -Milliseconds 800
  Snap4 $w $shots 'window-snap-right' 0 $true
  # restore
  [FPU.Native]::Key(0x5B, $true); Tap-Key 0x28; [FPU.Native]::Key(0x5B, $false)
  Start-Sleep -Milliseconds 800
  Size4 $w 1024 740
  Snap4 $w $shots 'window-restored'
}

# ---------------------------------------------------------------- 4. header sync on horizontal scroll
Try4 'hscroll-header' {
  Size4 $w 600 700
  Focus-List $w
  Snap4 $w $shots 'hscroll-0' 0 $false
  # horizontal scrollbar at (168,651,407,17): drag its thumb to the right
  Mouse-Drag 250 659 480 659 (Join-Path $shots 'hscroll-drag-mid.png') 12 500
  Snap4 $w $shots 'hscroll-1' 0 $false
  Mouse-Drag 480 659 560 659 '' 8 500
  Snap4 $w $shots 'hscroll-2' 0 $false
  Size4 $w 1024 740
}

# ---------------------------------------------------------------- 5. very long path
Try4 'long-path' {
  $deep = Join-Path $root 'longpath'
  Ensure-Dir $deep
  $p = $deep
  for ($i = 1; $i -le 8; $i++) {
    $p = Join-Path $p ('Segment_' + ('A' * 24) + ('{0:d2}' -f $i))
    Ensure-Dir $p
  }
  New-File $p 'DeepFile.xlsx' 16
  Save-Json ([ordered]@{ tag = 'longpath-meta'; path = $p; length = $p.Length }) (Join-Path $shots 'longpath-meta.json')
  $wl = Open-Explorer $p 'longpath'
  Size4 $wl 1024 740
  Focus-List $wl
  Switch-View $wl $script:Modes[5] | Out-Null
  Snap4 $wl $shots 'longpath-details' 0 $true
  $t = @(Get-Tree (Get-Root4 $wl) 9 600)
  Save-Json ([ordered]@{ tag = 'longpath-tree'; nodes = $t }) (Join-Path $shots 'longpath-tree.json')
  Shot4 $shots 'longpath-tree'
}

Log 'INTERACT4 DONE'
