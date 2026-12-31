# UI Automation probe of Explorer's inline rename box (the real element is the
# DirectUI class "UIRenameTextElement", ControlType.Pane; the first edit probe only
# looked for ControlType.Edit and therefore missed it in most views).
# Records for every view: rename element rect / text / supported patterns /
# TextPattern selection + line rects / child tree, layout before vs during edit,
# growth after typing, duplicate-name error, new-folder inline rename, blur commit,
# window resize during edit, and multi-item rename.

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common.ps1"

$root = 'C:\probe\rename2'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
$shots = Join-Path $root 'shots'
Ensure-Dir $shots
$sample = Join-Path $root 'mix'
Ensure-Dir $sample

$longFile = 'Long_File_Name_that_is_fairly_long_for_views_0123456789.xlsx'
$longFolder = 'Folder_Long_Name_that_is_long_enough_to_wrap_in_icon_views_0123456789'
New-File $sample 'T001.xlsx' 16
New-File $sample 'T002.xlsx' 16
New-File $sample 'A.xlsx' 16
New-File $sample 'NoExtFile' 16
New-File $sample 'Multi.dot.name.xlsx' 16
Ensure-Dir (Join-Path $sample 'Folder_Short')
New-File $sample $longFile 16
Ensure-Dir (Join-Path $sample $longFolder)
$when = [datetime]'2026-12-30T13:09:00'
Get-ChildItem $sample | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }

Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name HideFileExt -Value 0 -Type DWord
Set-CompactMode 1
Restart-Explorer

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
  if ($null -eq $rename) {
    try {
      $fe = [AE]::FocusedElement
      if ($fe -and $fe.Current.ClassName -eq 'UIRenameTextElement') { $rename = $fe }
    } catch {}
  }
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
        patterns = $patterns; value = (Get-Value $rename); text = (Get-TextInfo $rename)
        children = @(Get-Tree $rename 4 40)
      }
    } catch { $info = [ordered]@{ error = $_.Exception.Message } }
  }
  $feInfo = $null
  try {
    $e = [AE]::FocusedElement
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
  if ($desk) { try { $rec.desktop_tree = @(Get-Tree ([AE]::RootElement) 5 250) } catch {} }
  Save-Json $rec (Join-Path $shots ($tag + '.json'))
  return $rec
}

function Open-Rename([string]$w, [string]$ivName) {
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
  Start-Sleep -Milliseconds 750
  return $true
}

function Esc-Rename {
  for ($i = 0; $i -lt 3; $i++) {
    try {
      $fe = [AE]::FocusedElement
      $cl = ''; $tp = ''
      if ($fe) { $cl = $fe.Current.ClassName; $tp = $fe.Current.ControlType.ProgrammaticName }
      if ($cl -eq 'UIRenameTextElement' -or $tp -eq 'ControlType.Window' -or $tp -eq 'ControlType.Dialog' -or $tp -eq 'ControlType.Button') { Tap-Key 0x1B; Start-Sleep -Milliseconds 280 } else { break }
    } catch { break }
  }
  Tap-Key 0x1B; Start-Sleep -Milliseconds 250
}

function Delete-ItemByName([string]$w, [string]$ivName) {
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

$w = Open-Explorer $sample 'rename2/mix'
$eh = [IntPtr]$w.HWND
[FPU.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
Start-Sleep -Milliseconds 800
Focus-List $w

$order = @('extra_large', 'large', 'medium', 'small', 'list', 'tiles', 'content', 'details')
$modeBy = @{}
foreach ($m in $Modes) { $modeBy[$m.Name] = $m }

try {
  foreach ($mn in $order) {
    $m = $modeBy[$mn]
    try { Switch-View $w $m | Out-Null } catch { Log ("ERR switch {0}: {1}" -f $mn, $_.Exception.Message); continue }
    Log ("rename2 view {0}" -f $mn)
    foreach ($tgt in @('T001.xlsx', 'Folder_Short')) {
      try {
        $ok = Open-Rename $w $tgt
        if (-not $ok) { Log ("rename2 target missing {0}/{1}" -f $mn, $tgt); continue }
        $slug = if ($tgt -eq 'T001.xlsx') { 't001' } else { 'fshort' }
        Snap-Rename $w ("rn-{0}-{1}-start" -f $mn, $slug) | Out-Null
        if ($tgt -eq 'T001.xlsx') {
          Tap-Key 0x23  # End
          Start-Sleep -Milliseconds 80
          1..24 | ForEach-Object { Tap-Key 0x58 }  # X
          Start-Sleep -Milliseconds 300
          Snap-Rename $w ("rn-{0}-{1}-typed24" -f $mn, $slug) | Out-Null
          Send-Combo 0x11 0x41 120
          Send-Paste (('L' * 90) + '.xlsx')
          Start-Sleep -Milliseconds 350
          Snap-Rename $w ("rn-{0}-{1}-long90" -f $mn, $slug) | Out-Null
          Send-Combo 0x11 0x41 120
          Send-Paste 'T002'
          Start-Sleep -Milliseconds 200
          Tap-Key 0x0D  # Enter -> duplicate name
          Start-Sleep -Milliseconds 750
          Snap-Rename $w ("rn-{0}-{1}-dup" -f $mn, $slug) $true | Out-Null
        }
        Esc-Rename
        Start-Sleep -Milliseconds 250
      } catch { Log ("ERR rename2 {0}/{1}: {2}" -f $mn, $tgt, $_.Exception.Message); try { Esc-Rename } catch {} }
    }
    if (@('details', 'medium', 'list', 'content') -contains $mn) {
      try {
        # new folder inline rename
        $rootEl = $AE::FromHandle($eh); $iv = Find-ByName $rootEl 'Items View'
        Clear-Selection $iv
        $ivr = (Get-ViewParts $rootEl).items_view
        $items = @(Snap-Items $iv)
        # blank point: left strip mid height
        $bp = @{ x = [int]($ivr.x + 6); y = [int]($ivr.y + $ivr.h * 0.55) }
        Mouse-Click $bp.x $bp.y
        Start-Sleep -Milliseconds 200
        [FPU.Native]::Key(0x11, $true); [FPU.Native]::Key(0x10, $true); Start-Sleep -Milliseconds 50
        Tap-Key 0x4E
        [FPU.Native]::Key(0x10, $false); [FPU.Native]::Key(0x11, $false)
        Start-Sleep -Milliseconds 950
        Snap-Rename $w ("rn-{0}-newfolder-start" -f $mn) | Out-Null
        Send-Paste 'T002.xlsx'
        Start-Sleep -Milliseconds 250
        Tap-Key 0x0D
        Start-Sleep -Milliseconds 800
        Snap-Rename $w ("rn-{0}-newfolder-dup" -f $mn) $true | Out-Null
        Esc-Rename
        Start-Sleep -Milliseconds 250
        Delete-ItemByName $w 'New folder'
        # if still present (or renamed), try delete any leftover 'New folder*'
        $rootEl = $AE::FromHandle($eh); $iv = Find-ByName $rootEl 'Items View'
        foreach ($it in @(Get-ItemEls $iv)) {
          try {
            $nm = $it.Current.Name
            if ($nm -like 'New folder*') {
              $sip = $it.GetCurrentPattern($SIP::Pattern); if ($sip) { $sip.Select() }
              $it.SetFocus(); Start-Sleep -Milliseconds 250; Tap-Key 0x2E; Start-Sleep -Milliseconds 500
            }
          } catch {}
        }
      } catch { Log ("ERR newfolder {0}: {1}" -f $mn, $_.Exception.Message); try { Esc-Rename } catch {} }
    }
    if (@('details', 'medium') -contains $mn) {
      try {
        # blur commit
        if (Open-Rename $w 'T001.xlsx') {
          Send-Combo 0x11 0x41 120
          Send-Paste 'Renamed_Blur.xlsx'
          Start-Sleep -Milliseconds 200
          $rootEl = $AE::FromHandle($eh)
          $ivr = (Get-ViewParts $rootEl).items_view
          Mouse-Click ([int]($ivr.x + 6)) ([int]($ivr.y + $ivr.h * 0.55))
          Start-Sleep -Milliseconds 600
          Snap-Rename $w ("rn-{0}-blurcommit" -f $mn) | Out-Null
          # rename back
          if (Open-Rename $w 'Renamed_Blur.xlsx') {
            Send-Combo 0x11 0x41 120
            Send-Paste 'T001.xlsx'
            Start-Sleep -Milliseconds 200
            Tap-Key 0x0D
            Start-Sleep -Milliseconds 550
          }
        }
      } catch { Log ("ERR blur {0}: {1}" -f $mn, $_.Exception.Message); try { Esc-Rename } catch {} }
    }
    if (@('details', 'medium') -contains $mn) {
      try {
        # resize during edit
        if (Open-Rename $w 'T001.xlsx') {
          [FPU.Native]::MoveWindow($eh, 0, 0, 820, 700, $true) | Out-Null
          Start-Sleep -Milliseconds 600
          Snap-Rename $w ("rn-{0}-resized" -f $mn) | Out-Null
          [FPU.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
          Start-Sleep -Milliseconds 600
          Esc-Rename
        }
      } catch { Log ("ERR resize {0}: {1}" -f $mn, $_.Exception.Message); try { Esc-Rename } catch {} }
    }
    if ($mn -eq 'details') {
      try {
        # multi-item rename
        $rootEl = $AE::FromHandle($eh); $iv = Find-ByName $rootEl 'Items View'
        Clear-Selection $iv
        $e1 = Find-ItemEl $iv 'T001.xlsx'; $e2 = Find-ItemEl $iv 'T002.xlsx'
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
          Esc-Rename
        }
      } catch { Log ("ERR multi: " + $_.Exception.Message); try { Esc-Rename } catch {} }
    }
  }
} catch { Log ("ERR rename2 loop: " + $_.Exception.Message) }

try { $w.Quit() } catch {}
Log 'RENAME2 DONE'
