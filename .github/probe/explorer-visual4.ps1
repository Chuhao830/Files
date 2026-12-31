# FOURTH ROUND / visual states probe.
# Closes gaps: isolated hover colour, focus rectangle (Tab/Shift+Tab), dark-theme
# selected+hover on a clean unsorted folder, scrollbar auto-hide timing (pixel scan),
# exact wheel-step pixels, sort-arrow pixels, cut/undo/F5/file-change, empty folder,
# thumbnail loading placeholder.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common4.ps1"

$root = 'C:\probe\v4'
Ensure-Dir $root
$shots = Start-Round4 $root 'visual'
$sample = Join-Path $root 'visual'
Ensure-Dir $sample
1..40 | ForEach-Object { New-File $sample ('T{0:d3}.xlsx' -f $_) 16 }
New-File $sample 'A_Very_Long_File_Name_That_Should_Trigger_A_Tooltip_When_Hovered_0123456789.xlsx' 16
Ensure-Dir (Join-Path $sample 'DestFolder')
$empty = Join-Path $root 'empty'; Ensure-Dir $empty
$when = [datetime]'2026-12-30T13:09:00'
Get-ChildItem $sample | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }

function Scan-SB4([string]$png) {
  $bmp = New-Object System.Drawing.Bitmap $png
  $segs = @(); $colors = @{}; $inSeg = $false; $s = 0
  for ($y = 136; $y -lt 708; $y++) {
    $p = $bmp.GetPixel(1007, $y)
    $key = "$($p.R),$($p.G),$($p.B)"
    if (-not $colors.ContainsKey($key)) { $colors[$key] = 0 }
    $colors[$key] = $colors[$key] + 1
    $pr = [int]$p.R; $pg = [int]$p.G; $pb = [int]$p.B
    $isThumb = (($pr -lt 200) -and ([math]::Abs($pr - $pg) -lt 6) -and ([math]::Abs($pg - $pb) -lt 6))
    if ($isThumb -and -not $inSeg) { $s = [int]$y; $inSeg = $true }
    if (-not $isThumb -and $inSeg) { $yPrev = [int]$y - 1; $segs += ,@([int]$s, $yPrev); $inSeg = $false }
  }
  if ($inSeg) { $segs += ,@([int]$s, 707) }
  $bmp.Dispose()
  $top = (($colors.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 5 | ForEach-Object { "$($_.Key):$($_.Value)" }) -join ' ')
  return [ordered]@{ thumb_segments = $segs; column_colors = $top }
}
function Crop4([string]$src, [string]$dst, [int]$x, [int]$y, [int]$w, [int]$h) {
  $bmp = New-Object System.Drawing.Bitmap $src
  $rect = New-Object System.Drawing.Rectangle $x, $y, $w, $h
  $crop = $bmp.Clone($rect, $bmp.PixelFormat)
  $crop.Save($dst, [System.Drawing.Imaging.ImageFormat]::Png)
  $crop.Dispose(); $bmp.Dispose()
}
function Set-Light4([int]$v) {
  $p = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
  Set-ItemProperty -Path $p -Name AppsUseLightTheme -Value $v -Type DWord
  Set-ItemProperty -Path $p -Name SystemUsesLightTheme -Value $v -Type DWord
}

Set-Light4 1
Restart-Explorer
$w = Open-Explorer $sample 'visual'
Size4 $w 1024 740
Focus-List $w
$iv = Get-IV4 $w
$vm = Switch-View $w $script:Modes[5]   # details
Log "visual init vm=$($vm.vm)"

# ---------------------------------------------------------------- 1. isolated hover
try {
  Clear-Selection $iv
  Mouse-Move 330 230; Start-Sleep -Milliseconds 500
  Snap4 $w $shots 'hover-details-clean' 0 $false @{ note = 'no selection, mouse on row 3 (y=209..230)' }
  Mouse-Move 330 272; Start-Sleep -Milliseconds 700
  Shot4 $shots 'hover-details-clean-2'
  # selected row + hover on a different (unselected) row
  Click-Item4 $w 'T001.xlsx'
  Mouse-Move 330 272; Start-Sleep -Milliseconds 600
  Snap4 $w $shots 'hover-vs-selected' 0 $false @{ note = 'T001 selected (row 4), mouse on row 6' }
  Shot4 $shots 'hover-vs-selected-late'
} catch { Log ("ERR hover-clean :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
foreach ($mi in @(4, 2, 7, 6)) {   # list, medium, content, tiles
  Try4 "hover-view-$mi" {
    $m = $script:Modes[$mi]; Switch-View $w $m | Out-Null
    Clear-Selection (Get-IV4 $w)
    Mouse-Move 300 200; Start-Sleep -Milliseconds 500
    $p = Join-Path $shots ("hover-$($m.Name).png"); Save-Screen $p
    Snap4 $w $shots "hover-$($m.Name)"
  }
}
Switch-View $w $script:Modes[5] | Out-Null

# ---------------------------------------------------------------- 2. focus rectangle
try {
  Clear-Selection $iv
  Focus-List $w
  for ($i = 1; $i -le 6; $i++) {
    Tap-Key 0x09
    Start-Sleep -Milliseconds 220
    Snap-Focus4 $shots "focus-tab$i"
    Shot4 $shots "focus-tab$i"
  }
  for ($i = 1; $i -le 3; $i++) {
    [FPU.Native]::Key(0x10, $true); Tap-Key 0x09; [FPU.Native]::Key(0x10, $false)
    Start-Sleep -Milliseconds 220
    Snap-Focus4 $shots "focus-shifttab$i"
    Shot4 $shots "focus-shifttab$i"
  }
  Tap-Key 0x28  # Down
  Start-Sleep -Milliseconds 250
  Snap-Focus4 $shots 'focus-keyboard-down'
  Snap4 $w $shots 'focus-keyboard-down-state'
} catch { Log ("ERR focus-tab :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 3. dark theme clean selection + hover
try {
  Set-Light4 0
  Restart-Explorer
  $w = Open-Explorer $sample 'visual'
  Size4 $w 1024 740
  Focus-List $w
  Switch-View $w $script:Modes[5] | Out-Null
  $iv = Get-IV4 $w
  Click-Item4 $w 'T001.xlsx'
  Mouse-Move 330 272; Start-Sleep -Milliseconds 600
  Snap4 $w $shots 'dark-details-sel-clean'
  Mouse-Move 330 188; Start-Sleep -Milliseconds 500
  Shot4 $shots 'dark-details-hover-clean'
  Switch-View $w $script:Modes[2] | Out-Null   # medium
  $iv = Get-IV4 $w
  Click-Item4 $w 'T001.xlsx'
  Mouse-Move 520 200; Start-Sleep -Milliseconds 500
  Snap4 $w $shots 'dark-medium-sel-hover'
  Set-Light4 1
  Restart-Explorer
  $w = Open-Explorer $sample 'visual'
  Size4 $w 1024 740
  Focus-List $w
  Switch-View $w $script:Modes[5] | Out-Null
  $iv = Get-IV4 $w
} catch { Log ("ERR dark-clean :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
Log 'dark-clean done (top-level scope, w refreshed)'

# ---------------------------------------------------------------- 4. scrollbar auto-hide timing (pixel scan)
try {
  Clear-Selection $iv
  Focus-List $w
  Mouse-Wheel -120 3
  $marks = @(0, 500, 1500, 3000, 6000)
  $prev = 0
  foreach ($ms in $marks) {
    if ($ms -gt $prev) { Start-Sleep -Milliseconds ($ms - $prev) }
    $prev = $ms
    $p = Join-Path $shots "sbt-$ms.png"; Save-Screen $p
    $scan = Scan-SB4 $p
    Save-Json ([ordered]@{ tag = "sbt-$ms"; elapsed_ms = $ms; scan = $scan }) (Join-Path $shots "sbt-$ms.json")
  }
  Mouse-Move 1007 300; Start-Sleep -Milliseconds 400
  $p = Join-Path $shots 'sbt-hover.png'; Save-Screen $p
  Save-Json ([ordered]@{ tag = 'sbt-hover'; scan = (Scan-SB4 $p) }) (Join-Path $shots 'sbt-hover.json')
} catch { Log ("ERR scrollbar-timing :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 5. exact wheel step
try {
  Focus-List $w
  Send-Combo 0x11 0x24 300   # Ctrl+Home
  Mouse-Move 600 400          # wheel events only reach the list when the cursor is over it
  Snap4 $w $shots 'wheel-step-0'
  for ($i = 1; $i -le 6; $i++) {
    Mouse-Wheel -120 1
    Snap4 $w $shots "wheel-step-$i"
  }
} catch { Log ("ERR wheel-steps :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 6. sort arrows (crop + pixel)
try {
  Focus-List $w
  $head = @(Get-HeaderCols (Get-Root4 $w))
  Save-Json ([ordered]@{ tag = 'sort-arrow-cols'; columns = $head }) (Join-Path $shots 'sort-arrow-cols.json')
  Mouse-Click 300 148
  Start-Sleep -Milliseconds 350
  $p = Join-Path $shots 'sort-arrow-1.png'; Save-Screen $p
  Crop4 $p (Join-Path $shots 'sort-arrow-1-crop.png') 168 136 272 25
  Snap4 $w $shots 'sort-arrow-1-state'
  Mouse-Click 300 148
  Start-Sleep -Milliseconds 350
  $p2 = Join-Path $shots 'sort-arrow-2.png'; Save-Screen $p2
  Crop4 $p2 (Join-Path $shots 'sort-arrow-2-crop.png') 168 136 272 25
  Snap4 $w $shots 'sort-arrow-2-state'
} catch { Log ("ERR sort-arrows :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 7. cut / undo / F5 / external file change / empty folder
try {
  Focus-List $w
  Clear-Selection $iv
  Click-Item4 $w 'T001.xlsx'
  Send-Combo 0x11 0x58 400    # Ctrl+X
  Snap4 $w $shots 'cut-state'
  Shot4 $shots 'cut-state-late'
  Send-Combo 0x11 0x5A 500    # Ctrl+Z
  Snap4 $w $shots 'undo-state'
} catch { Log ("ERR cut-undo :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
try {
  $nf = Join-Path $sample 'NEW_AFTER_PROBE.txt'
  New-File $sample 'NEW_AFTER_PROBE.txt' 32
  Start-Sleep -Milliseconds 250
  Tap-Key 0x74   # F5
  Start-Sleep -Milliseconds 600
  Snap4 $w $shots 'after-f5-new'
  Remove-Item $nf -Force
  Tap-Key 0x74
  Start-Sleep -Milliseconds 600
  Snap4 $w $shots 'after-f5-delete'
} catch { Log ("ERR f5-file-change :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
try {
  $we = Open-Explorer $empty 'empty'
  Size4 $we 1024 740
  Focus-List $we
  foreach ($m in $script:Modes) {
    Switch-View $we $m | Out-Null
    Snap4 $we $shots "empty-$($m.Name)" 0 $true
  }
} catch { Log ("ERR empty-folder :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 8. thumbnail loading placeholder
try {
  $thumb = Join-Path $root 'thumb'; Ensure-Dir $thumb
  # real 256x256 PNG and JPG via System.Drawing
  $bmp = New-Object System.Drawing.Bitmap 256, 256
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.Clear([System.Drawing.Color]::FromArgb(30, 120, 220))
  $g.FillRectangle([System.Drawing.Brushes]::White, 40, 40, 176, 176)
  $g.Dispose()
  $bmp.Save((Join-Path $thumb 'pic.png'), [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Save((Join-Path $thumb 'photo.jpg'), [System.Drawing.Imaging.ImageFormat]::Jpeg)
  $bmp.Dispose()
  1..6 | ForEach-Object { New-File $thumb ('F{0:d2}.xlsx' -f $_) 16 }
  $wt = Open-Explorer $thumb 'thumb'
  Size4 $wt 1024 740
  Focus-List $wt
  Switch-View $wt $script:Modes[0] | Out-Null   # extra large
  Shot4 $shots 'thumbnail-immediate'
  Snap4 $wt $shots 'thumbnail-immediate-state'
  Start-Sleep -Seconds 3
  Shot4 $shots 'thumbnail-loaded'
  Snap4 $wt $shots 'thumbnail-loaded-state'
} catch { Log ("ERR thumbnails :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

Log 'VISUAL4 DONE'
