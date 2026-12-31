# Probe of Explorer's inline rename box (DirectUI class "UIRenameTextElement").
# Uses a fresh folder per view so one failed step cannot contaminate the next view.
# For each of the eight views at 1024x740 (compact=1, HideFileExt=0) it records:
#   - target A.xlsx: rename box rect / text / child tree at start, after 24 typed
#     chars, after replacing with a 90-char name, after confirming a duplicate name
#     (dialog tree + buttons)
#   - Folder_Short: rename box at start
#   - new folder (Ctrl+Shift+N) inline rename + duplicate-name dialog (details, medium,
#     list, content)
#   - window resize to 820x700 during edit (details, medium)
#   - blur commit by clicking empty space (details, medium)
#   - multi-item rename (details)

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common.ps1"

$root = 'C:\probe\rename2'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
$shots = Join-Path $root 'shots'
Ensure-Dir $shots
$when = [datetime]'2026-12-30T13:09:00'
$longFileName = 'Long_File_Name_that_wraps_over_two_lines_in_tiles_and_icon_views_0123456789.xlsx'
$longFolderName = 'Folder_Long_Name_that_is_long_enough_to_wrap_in_icon_views_0123456789'

function New-ViewSample([string]$dir) {
  Ensure-Dir $dir
  Ensure-Dir (Join-Path $dir 'Folder_Short')
  Ensure-Dir (Join-Path $dir $longFolderName)
  New-File $dir 'A.xlsx' 16
  New-File $dir 'DUP.xlsx' 16
  New-File $dir 'NoExtFile' 16
  New-File $dir 'Multi.dot.name.xlsx' 16
  New-File $dir $longFileName 16
  Get-ChildItem $dir | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }
}

Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name HideFileExt -Value 0 -Type DWord
Set-CompactMode 1

function Snap-Rename($w, [string]$tag, [bool]$desk = $false) {
  $eh = [IntPtr]$w.HWND
  $shot = Join-Path $shots ($tag + '.png')
  Save-Screen $shot
  $rootEl = $AE::FromHandle($eh)
  $iv = Find-ByName $rootEl 'Items View'
  $rename = $null
  try {
    $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ClassNameProperty, 'UIRenameTextElement')
    $rename = $rootEl.FindFirst($TS::Descendants, $cond)
  } catch {}
  $info = $null
  if ($null -ne $rename) {
    try {
      $c = $rename.Current; $r = $c.BoundingRectangle
      $patterns = @()
      try { $patterns = @($rename.GetSupportedPatterns() | ForEach-Object { $_.ProgrammaticName }) } catch {}
      $info = [ordered]@{
        cls = $c.ClassName; type = $c.ControlType.ProgrammaticName; name = $c.Name
        x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height
        focused = [bool]$c.HasKeyboardFocus; focusable = [bool]$c.IsKeyboardFocusable
        patterns = $patterns; value = (Get-Value $rename)
        children = @(Get-Tree $rename 4 30)
      }
    } catch { $info = [ordered]@{ error = $_.Exception.Message } }
  }
  $feInfo = $null
  try {
    $e = $AE::FocusedElement
    if ($e) {
      $fc = $e.Current; $fr = $fc.BoundingRectangle
      $feInfo = [ordered]@{ cls = $fc.ClassName; type = $fc.ControlType.ProgrammaticName; name = $fc.Name; x = R2 $fr.X; y = R2 $fr.Y; w = R2 $fr.Width; h = R2 $fr.Height; value = (Get-Value $e) }
    }
  } catch {}
  $items = @(Get-Items $iv 1)
  $rec = [ordered]@{
    tag = $tag; rename = $info; focused = $feInfo; items = $items
    screenshot = [System.IO.Path]::GetFileName($shot)
  }
  try { $rec.view_mode = [int]$w.Document.CurrentViewMode; $rec.icon_size = [int]$w.Document.IconSize } catch {}
  if ($desk) { try { $rec.desktop_tree = @(Get-Tree ($AE::RootElement) 5 280) } catch {} }
  Save-Json $rec (Join-Path $shots ($tag + '.json'))
  return $rec
}

function Open-Rename($w, [string]$ivName) {
  $eh = [IntPtr]$w.HWND
  $rootEl = $AE::FromHandle($eh)
  $iv = Find-ByName $rootEl 'Items View'
  Clear-Selection $iv
  Start-Sleep -Milliseconds 150
  $el = Find-ItemEl $iv $ivName
  if ($null -eq $el) { return $false }
  try { $sip = $el.GetCurrentPattern($SIP::Pattern); if ($sip) { $sip.Select() } } catch {}
  try { $el.SetFocus() } catch {}
  Start-Sleep -Milliseconds 350
  [FPU.Native]::SetForegroundWindow($eh) | Out-Null
  Start-Sleep -Milliseconds 100
  Tap-Key 0x71  # F2
  Start-Sleep -Milliseconds 700
  return $true
}

function Close-Rename {
  for ($i = 0; $i -lt 5; $i++) {
    $state = 'none'
    try {
      $rootEl = $AE::FromHandle($script:ehGlobal)
      $condR = New-Object System.Windows.Automation.PropertyCondition($AE::ClassNameProperty, 'UIRenameTextElement')
      $r = $rootEl.FindFirst($TS::Descendants, $condR)
      $fe = $AE::FocusedElement
      $tp = ''
      if ($fe) { $tp = $fe.Current.ControlType.ProgrammaticName }
      $menuOpen = $false
      try { $menuOpen = (@(Get-OpenMenuItems).Count -gt 0) } catch {}
      if ($null -ne $r) { $state = 'rename' }
      elseif ($tp -eq 'ControlType.Window' -or $tp -eq 'ControlType.Dialog' -or $tp -eq 'ControlType.Button' -or $tp -eq 'ControlType.Pane') { $state = 'dialog' }
      elseif ($menuOpen) { $state = 'menu' }
    } catch {}
    if ($state -eq 'none') { break }
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 320
  }
}

function Delete-ItemByName($w, [string]$ivName) {
  $rootEl = $AE::FromHandle([IntPtr]$w.HWND)
  $iv = Find-ByName $rootEl 'Items View'
  $el = Find-ItemEl $iv $ivName
  if ($null -eq $el) { return }
  try { $sip = $el.GetCurrentPattern($SIP::Pattern); if ($sip) { $sip.Select() } } catch {}
  try { $el.SetFocus() } catch {}
  Start-Sleep -Milliseconds 300
  Tap-Key 0x2E
  Start-Sleep -Milliseconds 600
}

$order = @('extra_large', 'large', 'medium', 'small', 'list', 'tiles', 'content', 'details')
$modeBy = @{}
foreach ($m in $Modes) { $modeBy[$m.Name] = $m }

for ($vi = 0; $vi -lt $order.Count; $vi++) {
  $mn = $order[$vi]
  $m = $modeBy[$mn]
  $dir = Join-Path $root ("v{0}" -f ($vi + 1))
  New-ViewSample $dir
  try {
    Restart-Explorer
    $w = Open-Explorer $dir ("rename2/v{0}" -f ($vi + 1))
    $eh = [IntPtr]$w.HWND
    $script:ehGlobal = $eh
    [FPU.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
    Start-Sleep -Milliseconds 800
    Focus-List $w
    Switch-View $w $m | Out-Null
    Start-Sleep -Milliseconds 300
    Log ("rename2 view {0} dir=v{1}" -f $mn, ($vi + 1))

    # --- target A.xlsx
    if (Open-Rename $w 'A.xlsx') {
      Snap-Rename $w ("rn-{0}-t001-start" -f $mn) | Out-Null
      Tap-Key 0x23  # End
      Start-Sleep -Milliseconds 80
      1..24 | ForEach-Object { Tap-Key 0x58 }  # X
      Start-Sleep -Milliseconds 300
      Snap-Rename $w ("rn-{0}-t001-typed24" -f $mn) | Out-Null
      Send-Combo 0x11 0x41 120
      Send-Paste (('L' * 90) + '.xlsx')
      Start-Sleep -Milliseconds 350
      Snap-Rename $w ("rn-{0}-t001-long90" -f $mn) | Out-Null
      Send-Combo 0x11 0x41 120
      Send-Paste 'DUP'
      Start-Sleep -Milliseconds 200
      Tap-Key 0x0D  # Enter -> duplicate name dialog
      Start-Sleep -Milliseconds 800
      Snap-Rename $w ("rn-{0}-t001-dup" -f $mn) $true | Out-Null
      Close-Rename
    } else { Log ("rename2 A.xlsx missing {0}" -f $mn) }
    Start-Sleep -Milliseconds 250

    # --- Folder_Short
    if (Open-Rename $w 'Folder_Short') {
      Snap-Rename $w ("rn-{0}-fshort-start" -f $mn) | Out-Null
      Close-Rename
    } else { Log ("rename2 Folder_Short missing {0}" -f $mn) }
    Start-Sleep -Milliseconds 250

    if (@('details', 'medium', 'list', 'content') -contains $mn) {
      try {
        $rootEl = $AE::FromHandle($eh); $iv = Find-ByName $rootEl 'Items View'
        Clear-Selection $iv
        $ivr = (Get-ViewParts $rootEl).items_view
        Mouse-Click ([int]($ivr.x + 6)) ([int]($ivr.y + $ivr.h * 0.55))
        Start-Sleep -Milliseconds 200
        [FPU.Native]::Key(0x11, $true); [FPU.Native]::Key(0x10, $true); Start-Sleep -Milliseconds 50
        Tap-Key 0x4E
        [FPU.Native]::Key(0x10, $false); [FPU.Native]::Key(0x11, $false)
        Start-Sleep -Milliseconds 950
        Snap-Rename $w ("rn-{0}-newfolder-start" -f $mn) | Out-Null
        Send-Paste 'DUP.xlsx'
        Start-Sleep -Milliseconds 250
        Tap-Key 0x0D
        Start-Sleep -Milliseconds 800
        Snap-Rename $w ("rn-{0}-newfolder-dup" -f $mn) $true | Out-Null
        Close-Rename
        Start-Sleep -Milliseconds 200
        Delete-ItemByName $w 'New folder'
        foreach ($it in @(Get-ItemEls (Find-ByName ($AE::FromHandle($eh)) 'Items View'))) {
          try {
            $nm = $it.Current.Name
            if ($nm -like 'New folder*') {
              $sip = $it.GetCurrentPattern($SIP::Pattern); if ($sip) { $sip.Select() }
              $it.SetFocus(); Start-Sleep -Milliseconds 250; Tap-Key 0x2E; Start-Sleep -Milliseconds 500
            }
          } catch {}
        }
      } catch { Log ("ERR newfolder {0}: {1}" -f $mn, $_.Exception.Message); Close-Rename }
    }

    if (@('details', 'medium') -contains $mn) {
      try {
        if (Open-Rename $w 'A.xlsx') {
          [FPU.Native]::MoveWindow($eh, 0, 0, 820, 700, $true) | Out-Null
          Start-Sleep -Milliseconds 600
          Snap-Rename $w ("rn-{0}-resized" -f $mn) | Out-Null
          [FPU.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
          Start-Sleep -Milliseconds 600
          Close-Rename
        }
      } catch { Log ("ERR resize {0}: {1}" -f $mn, $_.Exception.Message); Close-Rename }
      try {
        if (Open-Rename $w 'A.xlsx') {
          Send-Combo 0x11 0x41 120
          Send-Paste 'Renamed_Blur.xlsx'
          Start-Sleep -Milliseconds 200
          $rootEl = $AE::FromHandle($eh)
          $ivr = (Get-ViewParts $rootEl).items_view
          Mouse-Click ([int]($ivr.x + 6)) ([int]($ivr.y + $ivr.h * 0.55))
          Start-Sleep -Milliseconds 650
          Snap-Rename $w ("rn-{0}-blurcommit" -f $mn) | Out-Null
          Close-Rename
        }
      } catch { Log ("ERR blur {0}: {1}" -f $mn, $_.Exception.Message); Close-Rename }
    }

    if ($mn -eq 'details') {
      try {
        $rootEl = $AE::FromHandle($eh); $iv = Find-ByName $rootEl 'Items View'
        Clear-Selection $iv
        $e1 = Find-ItemEl $iv 'DUP.xlsx'; $e2 = Find-ItemEl $iv 'NoExtFile'
        if ($e1 -and $e2) {
          $s1 = $e1.GetCurrentPattern($SIP::Pattern); if ($s1) { $s1.Select() }
          $s2 = $e2.GetCurrentPattern($SIP::Pattern); if ($s2) { $s2.AddToSelection() }
          try { $e1.SetFocus() } catch {}
          Start-Sleep -Milliseconds 300
          [FPU.Native]::SetForegroundWindow($eh) | Out-Null
          Start-Sleep -Milliseconds 100
          Tap-Key 0x71
          Start-Sleep -Milliseconds 750
          Snap-Rename $w 'rn-details-multi-start' | Out-Null
          Close-Rename
        }
      } catch { Log ("ERR multi: " + $_.Exception.Message); Close-Rename }
    }

    try { $w.Quit() } catch {}
    Start-Sleep -Milliseconds 600
  } catch { Log ("ERR view {0}: {1}" -f $mn, $_.Exception.Message); try { Close-Rename } catch {} }
}

Log 'RENAME2 DONE'
