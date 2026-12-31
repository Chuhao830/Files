# UI Automation probe of Explorer scrolling:
#  - wheel step per notch (first item movement), scroll to end (bottom padding / last item)
#  - vertical scrollbar thumb geometry for 10 / 40 / 150 / 600 items (formula for thumb size)
#  - Details header fixed while scrolling
#  - narrow window (600x700): horizontal scrollbars / column reduction in every view
#  - scrollbar idle / hover / scrolled / after 3.5s screenshots (auto-hide behaviour)
#  - List view scrolling with many columns (600 items)

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common.ps1"

$root = 'C:\probe\scroll'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
$shots = Join-Path $root 'shots'
Ensure-Dir $shots

$when = [datetime]'2026-12-30T13:09:00'
$counts = @{ 'many10' = 10; 'short40' = 40; 'many150' = 150; 'many600' = 600 }
foreach ($name in $counts.Keys) {
  $dir = Join-Path $root $name
  Ensure-Dir $dir
  1..($counts[$name]) | ForEach-Object { New-File $dir ('S{0:d3}.xlsx' -f $_) 16 }
  Get-ChildItem $dir | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }
}

Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name HideFileExt -Value 0 -Type DWord
Set-CompactMode 1
Restart-Explorer

$detailsM = $Modes | Where-Object { $_.Name -eq 'details' } | Select-Object -First 1
$mediumM = $Modes | Where-Object { $_.Name -eq 'medium' } | Select-Object -First 1

function Open-Scroll([string]$dir, [string]$tag) {
  $w = Open-Explorer $dir $tag
  $eh = [IntPtr]$w.HWND
  [FPU.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
  Start-Sleep -Milliseconds 800
  Focus-List $w
  return $w
}

# ---------------------------------------------------------------- 1. thumb geometry by item count
foreach ($name in @('many10', 'short40', 'many150', 'many600')) {
  try {
    $dir = Join-Path $root $name
    $w = Open-Scroll $dir ("scroll/$name")
    $eh = [IntPtr]$w.HWND
    foreach ($m in @($detailsM, $mediumM)) {
      Switch-View $w $m | Out-Null
      $rootEl = $AE::FromHandle($eh)
      $ivEl = Find-ByName $rootEl 'Items View'
      Clear-Selection $ivEl
      Capture-State $w $shots ("thumb-$name-$($m.Name)") 0 $false | Out-Null
    }
    try { $w.Quit() } catch {}
    Start-Sleep -Milliseconds 700
  } catch { Log ("ERR thumb {0}: {1}" -f $name, $_.Exception.Message) }
}

# ---------------------------------------------------------------- 2. per-view scroll behavior on many150 and many600 (list)
foreach ($sampleName in @('many150', 'many600')) {
  try {
    $dir = Join-Path $root $sampleName
    $w = Open-Scroll $dir ("scroll/$sampleName")
    $eh = [IntPtr]$w.HWND
    $viewList = if ($sampleName -eq 'many600') { @($Modes | Where-Object { $_.Name -in @('list', 'details') }) } else { $Modes }
    foreach ($m in $viewList) {
      try {
        Switch-View $w $m | Out-Null
        $rootEl = $AE::FromHandle($eh)
        $ivEl = Find-ByName $rootEl 'Items View'
        Clear-Selection $ivEl
        # ensure list focus and top
        Send-Combo 0x11 0x24 450
        $ivr = $ivEl.Current.BoundingRectangle
        $cx = [int]($ivr.X + $ivr.Width * 0.55); $cy = [int]($ivr.Y + $ivr.Height * 0.55)
        $tag = "{0}-{1}" -f $sampleName, $m.Name
        Capture-State $w $shots ("scroll-$tag-top") 0 $false | Out-Null
        Mouse-Move $cx $cy
        Mouse-Wheel -120 1 350
        Capture-State $w $shots ("scroll-$tag-wheel1") 0 $false | Out-Null
        Mouse-Wheel -120 1 350
        Capture-State $w $shots ("scroll-$tag-wheel2") 0 $false | Out-Null
        Send-Combo 0x11 0x23 600  # Ctrl+End
        Capture-State $w $shots ("scroll-$tag-end") 0 $false | Out-Null
        Send-Combo 0x11 0x24 450  # Ctrl+Home
        if ($sampleName -eq 'many150') {
          # narrow window behavior for every view
          [FPU.Native]::MoveWindow($eh, 0, 0, 600, 700, $true) | Out-Null
          Start-Sleep -Milliseconds 600
          Capture-State $w $shots ("narrow-$($m.Name)") 0 $false | Out-Null
          [FPU.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
          Start-Sleep -Milliseconds 600
        }
      } catch { Log ("ERR scroll {0}/{1}: {2}" -f $sampleName, $m.Name, $_.Exception.Message) }
    }
    if ($sampleName -eq 'many150') {
      # scrollbar visibility screenshots on Details
      try {
        Switch-View $w $detailsM | Out-Null
        $rootEl = $AE::FromHandle($eh); $ivEl = Find-ByName $rootEl 'Items View'
        Clear-Selection $ivEl
        Mouse-Move 512 10
        Start-Sleep -Milliseconds 450
        Save-Screen (Join-Path $shots 'sb-details-idle.png')
        Mouse-Move 1007 400
        Start-Sleep -Milliseconds 550
        Save-Screen (Join-Path $shots 'sb-details-hover.png')
        Mouse-Move 500 400
        Mouse-Wheel -120 2 60
        Save-Screen (Join-Path $shots 'sb-details-scrolled.png')
        Start-Sleep -Milliseconds 3500
        Save-Screen (Join-Path $shots 'sb-details-after3500.png')
        # keyboard navigation on details
        Send-Combo 0x11 0x24 400
        Tap-Key 0x28; Tap-Key 0x28; Tap-Key 0x28; Start-Sleep -Milliseconds 300
        Capture-State $w $shots 'kbdnav-details-down3' 0 $false | Out-Null
        Tap-Key 0x22  # Page Down
        Start-Sleep -Milliseconds 400
        Capture-State $w $shots 'kbdnav-details-pagedown' 0 $false | Out-Null
        Tap-Key 0x23  # End
        Start-Sleep -Milliseconds 400
        Capture-State $w $shots 'kbdnav-details-end' 0 $false | Out-Null
      } catch { Log ("ERR sb shots: " + $_.Exception.Message) }
    }
    try { $w.Quit() } catch {}
    Start-Sleep -Milliseconds 700
  } catch { Log ("ERR scroll sample {0}: {1}" -f $sampleName, $_.Exception.Message) }
}

try { Restart-Explorer } catch {}
Log 'SCROLL DONE'
