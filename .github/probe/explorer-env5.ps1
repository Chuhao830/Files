# FIFTH ROUND / environment limits probe.
# Gap 7: aggressive retry of DPI, text scaling, high contrast, Chinese MUI.
# New lever: SPI_SETICONTITLELOGFONT / SPI_SETICONMETRICS (real font + spacing changes)
# and SPI_SETHIGHCONTRAST, each followed by explorer restart + geometry capture.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common5.ps1"

$root = 'C:\probe\v5'
Ensure-Dir $root
$shots = Start-Round4 $root 'env'
$sample = Join-Path $root 'env'
Ensure-Dir $sample
1..10 | ForEach-Object { New-File $sample ('T{0:d3}.xlsx' -f $_) (16 + $_ * 16) }
New-File $sample 'Notes.txt' 64
New-File $sample 'Long_File_Name_That_Wraps_In_Icon_Views_0123456789_ABCDEFGHIJ.xlsx' 2048
Ensure-Dir (Join-Path $sample 'AlphaFolder')

Restart-Explorer
$w = Open-Explorer $sample 'env'
Size4 $w 1024 740
Focus-List $w
Switch-View $w $script:Modes[5] | Out-Null
Log 'env init done'

function Reopen5([string]$tag) {
  Restart-Explorer
  $ww = Open-Explorer $sample $tag
  Size4 $ww 1024 740
  Focus-List $ww
  Switch-View $ww $script:Modes[5] | Out-Null
  return $ww
}
function Env-Record5([string]$tag) {
  $e = Get-Env5 $w
  $c = Top-Colors5 (Join-Path $shots ($tag + '.png')) 200 160 500 260 10
  $r = [ordered]@{ tag = $tag; env = $e; colors = $c }
  Save-Json $r (Join-Path $shots ($tag + '-env.json'))
  return $r
}
function Snap-EnvViews5([string]$prefix, [int[]]$idx = @(5, 4, 2, 7, 0)) {
  $out = @()
  foreach ($i in $idx) {
    $m = $script:Modes[$i]
    Switch-View $w $m | Out-Null
    $tag = $prefix + '-' + $m.Name
    $rec = Snap4 $w $shots $tag 0 $true
    $raw = @(Snap-WindowTree5 $w $shots ($tag + '-raw') 900)
    $texts = @($raw | Where-Object { $_.cls -match 'UIProperty|UISmartProperty|UILabel' -or $_.name -eq 'Name' })
    $it0 = if ($rec.items.Count -gt 0) { $rec.items[0] } else { $null }
    Save-Json ([ordered]@{
      tag = $tag; view_mode = $rec.view_mode; icon_size = $rec.icon_size
      items_view = $rec.parts.items_view
      item0 = if ($it0) { [ordered]@{ name = $it0.name; x = $it0.x; y = $it0.y; w = $it0.w; h = $it0.h } } else { $null }
      item_rects = @($rec.items | ForEach-Object { [ordered]@{ name = $_.name; x = $_.x; y = $_.y; w = $_.w; h = $_.h } })
      text_nodes = @($texts | Select-Object -First 40)
      header_columns = @($rec.parts.header.columns)
    }) (Join-Path $shots ($tag + '-summary.json'))
    $out += [ordered]@{ view = $m.Name; item0 = $it0; view_mode = $rec.view_mode; icon_size = $rec.icon_size }
    Log ("$prefix $($m.Name): " + $(if ($it0) { "$($it0.w)x$($it0.h) @($($it0.x),$($it0.y))" } else { 'no items' }))
  }
  Save-Json ([ordered]@{ tag = $prefix + '-views'; rows = $out }) (Join-Path $shots ($prefix + '-views.json'))
  return $out
}

# ================================================================ baseline
try {
  Snap4 $w $shots 'base-details' 0 $true
  Env-Record5 'base-details' | Out-Null
  Save-Json ([ordered]@{ tag = 'baseline-env'; env = (Get-Env5 $w) }) (Join-Path $shots 'baseline-env.json')
  Snap-EnvViews5 'base' @(5, 4, 2, 7, 0, 6, 1, 3) | Out-Null
  Switch-View $w $script:Modes[5] | Out-Null
} catch { Log ("ERR baseline :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ================================================================ 1. DPI registry + explorer restart
$desktop = 'HKCU:\Control Panel\Desktop'
foreach ($v in @(120, 144)) {
  try {
    Set-ItemProperty -Path $desktop -Name LogPixels -Value $v -Type DWord
    Set-ItemProperty -Path $desktop -Name Win8DpiScaling -Value 1 -Type DWord
    Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name TextScaleFactor -Value 125 -Type DWord
    [FP5.Native]::Broadcast('ImmersiveColorSet') | Out-Null
    [FP5.Native]::Broadcast('WindowMetrics') | Out-Null
    $w = Reopen5 'env'
    Snap4 $w $shots ('dpi' + $v + '-details') 0 $true
    $e = Env-Record5 ('dpi' + $v + '-details')
    Save-Json ([ordered]@{ tag = 'dpi' + $v; requested = $v; env = $e.env }) (Join-Path $shots ('dpi' + $v + '.json'))
    Snap-EnvViews5 ('dpi' + $v) @(5, 2) | Out-Null
    Log "dpi$v applied: dpi_window=$($e.env.dpi_window) caps=$($e.env.dpi_caps -join ',') icon_font=$($e.env.icon_font)"
  } catch { Log ("ERR dpi$v :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
}
# restore dpi registry
try {
  Set-ItemProperty -Path $desktop -Name LogPixels -Value 96 -Type DWord
  Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name TextScaleFactor -ErrorAction SilentlyContinue
} catch {}

# ================================================================ 2. real font scaling via SPI
$origFont = [FP5.Native]::GetIconFont()
$origMetrics = [FP5.Native]::GetIconMetrics()
Save-Json ([ordered]@{ tag = 'font-original'; icon_font = $origFont; icon_metrics = $origMetrics }) (Join-Path $shots 'font-original.json')
$origH = [int]($origFont.Split('|')[0])
foreach ($h in @(-16, -20, -24)) {
  try {
    $ok = [FP5.Native]::SetIconFont($h)
    [FP5.Native]::Broadcast('WindowMetrics') | Out-Null
    [FP5.Native]::Broadcast('ImmersiveColorSet') | Out-Null
    $w = Reopen5 'env'
    $tag = 'font' + ([int][math]::Abs($h))
    Snap4 $w $shots ($tag + '-details') 0 $true
    $e = Env-Record5 ($tag + '-details')
    Snap-EnvViews5 $tag @(5, 4, 2, 7, 0) | Out-Null
    Save-Json ([ordered]@{ tag = $tag; set_ok = $ok; requested_height = $h; env = $e.env }) (Join-Path $shots ($tag + '.json'))
    Log "font $h set_ok=$ok read=$($e.env.icon_font) metrics=$($e.env.icon_metrics)"
  } catch { Log ("ERR font$h :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
}
# ================================================================ 3. icon spacing metrics
foreach ($cfg in @(@(100, 100, 1, 0), @(50, 50, 1, 0), @(120, 120, 0, 0))) {
  try {
    $res = [FP5.Native]::SetIconMetrics([int]$cfg[0], [int]$cfg[1], [int]$cfg[2], [int]$cfg[3])
    [FP5.Native]::Broadcast('WindowMetrics') | Out-Null
    $w = Reopen5 'env'
    $tag = 'spacing-' + $cfg[0] + '-' + $cfg[1] + '-wrap' + $cfg[2]
    Snap4 $w $shots ($tag + '-details') 0 $true
    $e = Env-Record5 ($tag + '-details')
    Snap-EnvViews5 $tag @(5, 2, 0, 6) | Out-Null
    Save-Json ([ordered]@{ tag = $tag; result = $res; env = $e.env }) (Join-Path $shots ($tag + '.json'))
    Log "spacing $tag result=$res"
  } catch { Log ("ERR spacing$($cfg[0]) :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
}
# restore font + metrics
try {
  [FP5.Native]::SetIconFont($origH) | Out-Null
  $mp = $origMetrics.Split('|')
  [FP5.Native]::SetIconMetrics([int]$mp[1], [int]$mp[2], [int]$mp[3], [int]$mp[4]) | Out-Null
  [FP5.Native]::Broadcast('WindowMetrics') | Out-Null
} catch {}

# ================================================================ 4. high contrast via SPI
foreach ($on in @($true, $false)) {
  try {
    $res = [FP5.Native]::SetHighContrast($on)
    [FP5.Native]::Broadcast('ImmersiveColorSet') | Out-Null
    Start-Sleep -Milliseconds 500
    $w = Reopen5 'env'
    $tag = if ($on) { 'hc-on' } else { 'hc-off' }
    Snap4 $w $shots ($tag + '-details') 0 $true
    $e = Env-Record5 ($tag + '-details')
    Snap-EnvViews5 $tag @(5, 2) | Out-Null
    Save-Json ([ordered]@{ tag = $tag; result = $res; env = $e.env; colors = $e.colors }) (Join-Path $shots ($tag + '.json'))
    Log "highcontrast $on result=$res read=$($e.env.high_contrast)"
  } catch { Log ("ERR hc$on :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
}

# ================================================================ 5. Chinese MUI capability
try {
  $lang = @{}
  try { $lang.user_languages = @(Get-WinUserLanguageList | ForEach-Object { $_.LanguageTag }) } catch { $lang.user_languages_err = $_.Exception.Message }
  try { $lang.ui_override = [string](Get-WinUILanguageOverride) } catch { $lang.ui_override_err = $_.Exception.Message }
  try { $lang.system_locale = [string](Get-WinSystemLocale).Name } catch {}
  try { $lang.culture = [string](Get-Culture).Name } catch {}
  try { $lang.ui_culture = [string](Get-UICulture).Name } catch {}
  try { $lang.preferred_ui = @(Get-ItemProperty 'HKCU:\Control Panel\Desktop' -Name PreferredUILanguages -ErrorAction SilentlyContinue).PreferredUILanguages } catch {}
  $mui = @()
  foreach ($f in @('C:\Windows\System32\zh-CN\explorerframe.dll.mui', 'C:\Windows\System32\zh-CN\shell32.dll.mui', 'C:\Windows\System32\en-US\explorerframe.dll.mui')) {
    $mui += [ordered]@{ path = $f; exists = (Test-Path $f) }
  }
  $lang.mui_files = $mui
  try {
    $cap = Get-WindowsCapability -Online -Name 'Language.Basic~~~zh-CN~0.0.1.0' -ErrorAction Stop
    $lang.capability = [ordered]@{ name = $cap.Name; state = [string]$cap.State }
  } catch { $lang.capability_err = $_.Exception.Message }
  try { $cap2 = @(Get-WindowsCapability -Online -ErrorAction Stop | Where-Object { $_.Name -like 'Language.Basic~~~zh*' } | ForEach-Object { [ordered]@{ name = $_.Name; state = [string]$_.State } }) ; $lang.zh_capabilities = $cap2 } catch { $lang.zh_capabilities_err = $_.Exception.Message }
  try { Set-WinUILanguageOverride -Language zh-CN -ErrorAction Stop; $lang.set_override = 'OK' } catch { $lang.set_override_err = $_.Exception.Message }
  try { $lang.ui_override_after = [string](Get-WinUILanguageOverride) } catch {}
  Save-Json ([ordered]@{ tag = 'mui'; data = $lang }) (Join-Path $shots 'mui.json')
  Log ("MUI: uiculture=$($lang.ui_culture) override=$($lang.ui_override) set=$($lang.set_override)$($lang.set_override_err)")
} catch { Log ("ERR mui :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ================================================================ restore + verify
try {
  try { Set-WinUILanguageOverride -Language en-US -ErrorAction SilentlyContinue } catch {}
  [FP5.Native]::SetHighContrast($false) | Out-Null
  Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -Name AppsUseLightTheme -Value 1 -Type DWord
  [FP5.Native]::Broadcast('ImmersiveColorSet') | Out-Null
  $w = Reopen5 'env'
  Snap4 $w $shots 'final-restored' 0 $true
  Save-Json ([ordered]@{ tag = 'final-restored'; env = (Get-Env5 $w); icon_font = [FP5.Native]::GetIconFont(); icon_metrics = [FP5.Native]::GetIconMetrics(); high_contrast = [FP5.Native]::GetHighContrast() }) (Join-Path $shots 'final-restored-env.json')
} catch { Log ("ERR restore :: " + $_.Exception.Message) }

Log 'ENV5 DONE'
