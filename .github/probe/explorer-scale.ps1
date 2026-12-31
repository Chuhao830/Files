# UI Automation probe of Explorer environment variations:
#  - persistence of view / column width / sort across view switches and reopen
#  - Ctrl+wheel continuous icon-size zoom levels (every tier: geometry + screenshot)
#  - light vs dark theme (selection, hover, context menu, all main views)
#  - attempts to change DPI (120/144), text scale (125), high contrast inside the runner
#    session; each attempt records whether Explorer actually picked it up.

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common.ps1"

$root = 'C:\probe\scale'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
$shots = Join-Path $root 'shots'
Ensure-Dir $shots
$sample = Join-Path $root 'short'
Ensure-Dir $sample
1..40 | ForEach-Object { New-File $sample ('T{0:d3}.xlsx' -f $_) 16 }
$when = [datetime]'2026-12-30T13:09:00'
Get-ChildItem $sample | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }

$advanced = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
Set-ItemProperty -Path $advanced -Name HideFileExt -Value 0 -Type DWord
Set-CompactMode 1

function Get-RegValue([string]$path, [string]$name) {
  try { return (Get-ItemProperty -Path $path -Name $name -ErrorAction Stop).$name } catch { return $null }
}
function Set-RegDword([string]$path, [string]$name, [int]$value) {
  if (-not (Test-Path $path)) { New-Item -Path $path -Force | Out-Null }
  Set-ItemProperty -Path $path -Name $name -Value $value -Type DWord
}
function Reopen-Light([string]$dir, [string]$tag, [int]$compact = 1) {
  Set-CompactMode $compact
  Restart-Explorer
  $w = Open-Explorer $dir $tag
  $eh = [IntPtr]$w.HWND
  [FPU.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
  Start-Sleep -Milliseconds 800
  Focus-List $w
  return $w
}
function Snap-Env($w, [string]$tag) {
  $eh = [IntPtr]$w.HWND
  $dpi = [FPU.Native]::GetDpiForWindow($eh)
  $wr = [FPU.Native]::WinRect($eh)
  $rec = [ordered]@{
    tag = $tag; dpi = $dpi; window_w = ($wr[2] - $wr[0]); window_h = ($wr[3] - $wr[1])
    screen = @([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width, [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Height)
    apps_light = Get-RegValue 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' 'AppsUseLightTheme'
    text_scale = Get-RegValue 'HKCU:\Software\Microsoft\Accessibility' 'TextScaleFactor'
    log_pixels = Get-RegValue 'HKCU:\Control Panel\Desktop' 'LogPixels'
    applied_dpi = Get-RegValue 'HKCU:\Control Panel\Desktop\WindowMetrics' 'AppliedDPI'
    hc_flags = Get-RegValue 'HKCU:\Control Panel\Accessibility\HighContrast' 'Flags'
  }
  try { $rec.view_mode = [int]$w.Document.CurrentViewMode; $rec.icon_size = [int]$w.Document.IconSize } catch {}
  $rootEl = $AE::FromHandle($eh)
  $iv = Find-ByName $rootEl 'Items View'
  $it0 = @(Get-Items $iv 1)
  if ($it0.Count -gt 0) {
    $rec.item0 = [ordered]@{ name = $it0[0].name; x = $it0[0].x; y = $it0[0].y; w = $it0[0].w; h = $it0[0].h; children = $it0[0].children }
    $sel = $it0[0].children | Where-Object { $_.name -eq 'Name' } | Select-Object -First 1
    if ($sel) { $rec.item0_name = [ordered]@{ x = $sel.x; y = $sel.y; w = $sel.w; h = $sel.h } }
  }
  return $rec
}

# ---------------------------------------------------------------- 1. light baseline states
$w = Reopen-Light $sample 'scale/short'
$eh = [IntPtr]$w.HWND
$detailsM = $Modes | Where-Object { $_.Name -eq 'details' } | Select-Object -First 1
$mediumM = $Modes | Where-Object { $_.Name -eq 'medium' } | Select-Object -First 1
$listM = $Modes | Where-Object { $_.Name -eq 'list' } | Select-Object -First 1
$tilesM = $Modes | Where-Object { $_.Name -eq 'tiles' } | Select-Object -First 1
$contentM = $Modes | Where-Object { $_.Name -eq 'content' } | Select-Object -First 1

try {
  Switch-View $w $detailsM | Out-Null
  $rootEl = $AE::FromHandle($eh); $ivEl = Find-ByName $rootEl 'Items View'
  Clear-Selection $ivEl
  Capture-State $w $shots 'light-details-base' 1 $false | Out-Null
  $c = Get-ItemCenter $ivEl 'T001.xlsx'
  if ($c) { Mouse-Click $c.x $c.y; Start-Sleep -Milliseconds 350 }
  Capture-State $w $shots 'light-details-sel' 1 $false | Out-Null
  $c2 = Get-ItemCenter $ivEl 'T002.xlsx'
  if ($c2) { Mouse-Move $c2.x $c2.y; Start-Sleep -Milliseconds 500 }
  Capture-State $w $shots 'light-details-hover' 0 $false | Out-Null
  if ($c2) { Mouse-Click $c2.x $c2.y 'right'; Start-Sleep -Milliseconds 800 }
  Capture-State $w $shots 'light-details-ctx' 0 $false | Out-Null
  $flat = @(Get-OpenMenuItems | ForEach-Object { [ordered]@{ name = $_.name; x = $_.x; y = $_.y; w = $_.w; h = $_.h } })
  Save-Json $flat (Join-Path $shots 'light-details-ctx-menu.json')
  Close-Menus
  Clear-Selection $ivEl
  Switch-View $w $mediumM | Out-Null
  $rootEl = $AE::FromHandle($eh); $ivEl = Find-ByName $rootEl 'Items View'
  Clear-Selection $ivEl
  Capture-State $w $shots 'light-medium-base' 0 $false | Out-Null
  $c = Get-ItemCenter $ivEl 'T001.xlsx'
  if ($c) { Mouse-Click $c.x $c.y; Start-Sleep -Milliseconds 350 }
  Capture-State $w $shots 'light-medium-sel' 0 $false | Out-Null
  Clear-Selection $ivEl
  foreach ($pair in @(@('list', $listM), @('tiles', $tilesM), @('content', $contentM))) {
    try {
      Switch-View $w $pair[1] | Out-Null
      Clear-Selection $ivEl
      Capture-State $w $shots ("light-{0}-base" -f $pair[0]) 0 $false | Out-Null
    } catch { Log ("ERR light " + $pair[0] + ": " + $_.Exception.Message) }
  }
} catch { Log ("ERR light baseline: " + $_.Exception.Message) }

# ---------------------------------------------------------------- 2. persistence across view switch / reopen
try {
  Switch-View $w $detailsM | Out-Null
  $rootEl = $AE::FromHandle($eh); $ivEl = Find-ByName $rootEl 'Items View'
  Clear-Selection $ivEl
  $parts = Get-ViewParts $rootEl
  $c0 = $parts.header.columns | Where-Object { $_.name -eq 'Name' } | Select-Object -First 1
  $y = [int]($parts.header.y + 12)
  if ($c0) { Mouse-Drag ([int]($c0.x + $c0.w)) $y ([int]($c0.x + 392)) $y }
  $parts = Get-ViewParts $rootEl
  $cN = $parts.header.columns | Where-Object { $_.name -eq 'Name' } | Select-Object -First 1
  if ($cN) { Mouse-Click ([int]($cN.x + $cN.w / 2)) ([int]($cN.y + $cN.h / 2)); Start-Sleep -Milliseconds 500 }
  Capture-State $w $shots 'persist-details-after-resize-sort' 0 $false | Out-Null
  Switch-View $w $listM | Out-Null
  Capture-State $w $shots 'persist-list' 0 $false | Out-Null
  Switch-View $w $detailsM | Out-Null
  Capture-State $w $shots 'persist-details-back' 0 $false | Out-Null
  # close and reopen the folder
  try { $w.Quit() } catch {}
  Start-Sleep -Seconds 2
  $shell = New-Object -ComObject Shell.Application
  $shell.Open($sample)
  $w = $null
  for ($i = 0; $i -lt 60 -and -not $w; $i++) {
    try { $w = $shell.Windows() | Where-Object { $_.LocationURL -like '*scale/short*' } | Select-Object -First 1 } catch {}
    if (-not $w) { Start-Sleep -Milliseconds 400 }
  }
  [FPU.Native]::MoveWindow([IntPtr]$w.HWND, 0, 0, 1024, 740, $true) | Out-Null
  Start-Sleep -Milliseconds 900
  Focus-List $w
  Capture-State $w $shots 'persist-reopen' 0 $false | Out-Null
  # restore default: drag Name column back to 272 and click Name again to restore sort
  $rootEl = $AE::FromHandle([IntPtr]$w.HWND)
  $parts = Get-ViewParts $rootEl
  $cN = $parts.header.columns | Where-Object { $_.name -eq 'Name' } | Select-Object -First 1
  if ($cN) {
    Mouse-Drag ([int]($cN.x + $cN.w)) ([int]($parts.header.y + 12)) ([int]($cN.x + 272)) ([int]($parts.header.y + 12))
    Start-Sleep -Milliseconds 300
    Mouse-Click ([int]($cN.x + $cN.w / 2)) ([int]($cN.y + $cN.h / 2))
    Start-Sleep -Milliseconds 400
  }
} catch { Log ("ERR persistence: " + $_.Exception.Message) }

# ---------------------------------------------------------------- 3. Ctrl+wheel icon-size zoom tiers
try {
  Switch-View $w $mediumM | Out-Null
  $eh = [IntPtr]$w.HWND
  $rootEl = $AE::FromHandle($eh); $ivEl = Find-ByName $rootEl 'Items View'
  Clear-Selection $ivEl
  $ivr = $ivEl.Current.BoundingRectangle
  Mouse-Move ([int]($ivr.X + $ivr.Width * 0.6)) ([int]($ivr.Y + $ivr.Height * 0.5))
  [FPU.Native]::Key(0x11, $true)
  Start-Sleep -Milliseconds 150
  $seqUp = @(); $seqDown = @(); $seen = @{}
  $noChange = 0
  $prev = -1
  for ($i = 0; $i -lt 40; $i++) {
    [FPU.Native]::Wheel(120)
    Start-Sleep -Milliseconds 240
    $isz = -1
    try { $isz = [int]$w.Document.IconSize } catch {}
    $seqUp += $isz
    if ($isz -eq $prev) { $noChange++ } else { $noChange = 0 }
    $prev = $isz
    if ($noChange -ge 4) { break }
    if (-not $seen.ContainsKey("$isz")) {
      $seen["$isz"] = $true
      $rec = Capture-State $w $shots ("zoom-{0}" -f $isz) 3 $false
      $cols = @($rec.items | Select-Object -First 8 | ForEach-Object { $_.x })
      Log ("zoom up tier {0} vm={1} item0={2},{3} {4}x{5}" -f $isz, $rec.view_mode, $rec.items[0].x, $rec.items[0].y, $rec.items[0].w, $rec.items[0].h)
    }
  }
  # wheel back down to the smallest tier
  $noChange = 0; $prev = -1
  for ($i = 0; $i -lt 40; $i++) {
    [FPU.Native]::Wheel(-120)
    Start-Sleep -Milliseconds 240
    $isz = -1
    try { $isz = [int]$w.Document.IconSize } catch {}
    $seqDown += $isz
    if ($isz -eq $prev) { $noChange++ } else { $noChange = 0 }
    $prev = $isz
    if ($noChange -ge 4) { break }
    if (-not $seen.ContainsKey("$isz")) {
      $seen["$isz"] = $true
      Capture-State $w $shots ("zoom-{0}" -f $isz) 3 $false | Out-Null
      Log ("zoom down tier {0}" -f $isz)
    }
  }
  [FPU.Native]::Key(0x11, $false)
  Save-Json ([ordered]@{ up = $seqUp; down = $seqDown }) (Join-Path $shots 'zoom-sequence.json')
} catch { Log ("ERR zoom: " + $_.Exception.Message); try { [FPU.Native]::Key(0x11, $false) } catch {} }

# ---------------------------------------------------------------- 4. dark theme
try {
  $pers = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
  $oldApps = Get-RegValue $pers 'AppsUseLightTheme'
  $oldSys = Get-RegValue $pers 'SystemUsesLightTheme'
  Set-RegDword $pers 'AppsUseLightTheme' 0
  try { Set-RegDword $pers 'SystemUsesLightTheme' 0 } catch {}
  Restart-Explorer
  $w = Open-Explorer $sample 'scale/short'
  $eh = [IntPtr]$w.HWND
  [FPU.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
  Start-Sleep -Milliseconds 800
  Focus-List $w
  $rootEl = $AE::FromHandle($eh); $ivEl = Find-ByName $rootEl 'Items View'
  foreach ($m in $Modes) {
    try {
      Switch-View $w $m | Out-Null
      Clear-Selection $ivEl
      Start-Sleep -Milliseconds 150
      Capture-State $w $shots ("dark-{0}-base" -f $m.Name) 0 $false | Out-Null
    } catch { Log ("ERR dark " + $m.Name + ": " + $_.Exception.Message) }
  }
  Switch-View $w $detailsM | Out-Null
  $rootEl = $AE::FromHandle($eh); $ivEl = Find-ByName $rootEl 'Items View'
  Clear-Selection $ivEl
  $c = Get-ItemCenter $ivEl 'T001.xlsx'
  if ($c) { Mouse-Click $c.x $c.y; Start-Sleep -Milliseconds 400 }
  Capture-State $w $shots 'dark-details-sel' 0 $false | Out-Null
  $c2 = Get-ItemCenter $ivEl 'T002.xlsx'
  if ($c2) { Mouse-Click $c2.x $c2.y 'right'; Start-Sleep -Milliseconds 800 }
  Capture-State $w $shots 'dark-details-ctx' 0 $false | Out-Null
  Close-Menus
  Clear-Selection $ivEl
  Switch-View $w $mediumM | Out-Null
  $c = Get-ItemCenter $ivEl 'T001.xlsx'
  if ($c) { Mouse-Click $c.x $c.y; Start-Sleep -Milliseconds 400 }
  Capture-State $w $shots 'dark-medium-sel' 0 $false | Out-Null
  try { $w.Quit() } catch {}
  # restore light
  Set-RegDword $pers 'AppsUseLightTheme' $(if ($null -ne $oldApps) { [int]$oldApps } else { 1 })
  if ($null -ne $oldSys) { Set-RegDword $pers 'SystemUsesLightTheme' ([int]$oldSys) }
  Start-Sleep -Milliseconds 300
} catch { Log ("ERR dark: " + $_.Exception.Message); try { Set-RegDword 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' 'AppsUseLightTheme' 1 } catch {} }

# ---------------------------------------------------------------- 5. DPI attempts (120 / 144)
foreach ($dpiTry in @(120, 144)) {
  try {
    $oldLog = Get-RegValue 'HKCU:\Control Panel\Desktop' 'LogPixels'
    $oldApplied = Get-RegValue 'HKCU:\Control Panel\Desktop\WindowMetrics' 'AppliedDPI'
    $oldWin8 = Get-RegValue 'HKCU:\Control Panel\Desktop' 'Win8DpiScaling'
    Set-RegDword 'HKCU:\Control Panel\Desktop' 'LogPixels' $dpiTry
    Set-RegDword 'HKCU:\Control Panel\Desktop' 'Win8DpiScaling' 1
    Set-RegDword 'HKCU:\Control Panel\Desktop\WindowMetrics' 'AppliedDPI' $dpiTry
    Start-Sleep -Milliseconds 300
    $w = Reopen-Light $sample 'scale/short'
    $eh = [IntPtr]$w.HWND
    Switch-View $w $detailsM | Out-Null
    $env1 = Snap-Env $w ("dpi{0}-details" -f $dpiTry)
    Capture-State $w $shots ("dpi{0}-details" -f $dpiTry) 1 $false | Out-Null
    Switch-View $w $mediumM | Out-Null
    Capture-State $w $shots ("dpi{0}-medium" -f $dpiTry) 0 $false | Out-Null
    $env2 = Snap-Env $w ("dpi{0}-medium" -f $dpiTry)
    Save-Json ([ordered]@{ attempt = $dpiTry; details = $env1; medium = $env2 }) (Join-Path $shots ("dpi{0}-env.json" -f $dpiTry))
    Log ("dpi attempt {0}: actual={1} screen={2}x{3}" -f $dpiTry, $env1.dpi, $env1.screen[0], $env1.screen[1])
    try { $w.Quit() } catch {}
    # restore
    if ($null -ne $oldLog) { Set-RegDword 'HKCU:\Control Panel\Desktop' 'LogPixels' ([int]$oldLog) } else { Remove-ItemProperty 'HKCU:\Control Panel\Desktop' -Name 'LogPixels' -ErrorAction SilentlyContinue }
    if ($null -ne $oldApplied) { Set-RegDword 'HKCU:\Control Panel\Desktop\WindowMetrics' 'AppliedDPI' ([int]$oldApplied) }
    if ($null -ne $oldWin8) { Set-RegDword 'HKCU:\Control Panel\Desktop' 'Win8DpiScaling' ([int]$oldWin8) }
    Start-Sleep -Milliseconds 300
  } catch { Log ("ERR dpi {0}: {1}" -f $dpiTry, $_.Exception.Message) }
}

# ---------------------------------------------------------------- 6. text scale attempt (125)
try {
  $acc = 'HKCU:\Software\Microsoft\Accessibility'
  $oldScale = Get-RegValue $acc 'TextScaleFactor'
  Set-RegDword $acc 'TextScaleFactor' 125
  Start-Sleep -Milliseconds 300
  $w = Reopen-Light $sample 'scale/short'
  Switch-View $w $detailsM | Out-Null
  $envT = Snap-Env $w 'textscale125-details'
  Capture-State $w $shots 'textscale125-details' 1 $false | Out-Null
  Switch-View $w $mediumM | Out-Null
  Capture-State $w $shots 'textscale125-medium' 0 $false | Out-Null
  Save-Json $envT (Join-Path $shots 'textscale125-env.json')
  Log ("textscale attempt: text_scale={0} dpi={1}" -f $envT.text_scale, $envT.dpi)
  try { $w.Quit() } catch {}
  if ($null -ne $oldScale) { Set-RegDword $acc 'TextScaleFactor' ([int]$oldScale) } else { Set-RegDword $acc 'TextScaleFactor' 100 }
  Start-Sleep -Milliseconds 300
} catch { Log ("ERR textscale: " + $_.Exception.Message); try { Set-RegDword 'HKCU:\Software\Microsoft\Accessibility' 'TextScaleFactor' 100 } catch {} }

# ---------------------------------------------------------------- 7. high contrast attempt
try {
  $hc = 'HKCU:\Control Panel\Accessibility\HighContrast'
  $oldFlags = Get-RegValue $hc 'Flags'
  if (-not (Test-Path $hc)) { New-Item -Path $hc -Force | Out-Null }
  Set-ItemProperty -Path $hc -Name 'Flags' -Value '127' -Type String
  Start-Sleep -Milliseconds 300
  $w = Reopen-Light $sample 'scale/short'
  Switch-View $w $detailsM | Out-Null
  $envH = Snap-Env $w 'highcontrast-details'
  Capture-State $w $shots 'highcontrast-details' 0 $false | Out-Null
  Save-Json $envH (Join-Path $shots 'highcontrast-env.json')
  Log ("highcontrast attempt: flags={0}" -f $envH.hc_flags)
  try { $w.Quit() } catch {}
  if ($null -ne $oldFlags) { Set-ItemProperty -Path $hc -Name 'Flags' -Value ([string]$oldFlags) -Type String }
  Start-Sleep -Milliseconds 300
} catch { Log ("ERR highcontrast: " + $_.Exception.Message) }

# leave the machine in the default state
try { Set-CompactMode 1; Restart-Explorer } catch {}
Log 'SCALE DONE'
