# FIFTH ROUND b / high contrast, Chinese MUI, DPI evidence phase (independent process).
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common5.ps1"

$parts = @(Init-EnvSample5 'envhc')
$shots = $parts[0]; $sample = $parts[1]
Restart-Explorer
$w = Open-Explorer $sample 'envhc'
Size4 $w 1024 740
Focus-List $w
Switch-View $w $script:Modes[5] | Out-Null
Log 'HCPHASE init done'

# ---------------- MUI + DPI evidence FIRST (survive any later native crash)
try {
  $lang = [ordered]@{ tag = 'mui' }
  try { $lang.user_languages = @(Get-WinUserLanguageList | ForEach-Object { $_.LanguageTag }) } catch { $lang.user_languages_err = $_.Exception.Message }
  try { $lang.ui_override = [string](Get-WinUILanguageOverride) } catch { $lang.ui_override_err = $_.Exception.Message }
  try { $lang.system_locale = [string](Get-WinSystemLocale).Name } catch {}
  try { $lang.culture = [string](Get-Culture).Name } catch {}
  try { $lang.ui_culture = [string](Get-UICulture).Name } catch {}
  try { $lang.preferred_ui = @((Get-ItemProperty 'HKCU:\Control Panel\Desktop' -Name PreferredUILanguages -ErrorAction SilentlyContinue).PreferredUILanguages) } catch {}
  $mui = @()
  foreach ($f in @('C:\Windows\System32\zh-CN\explorerframe.dll.mui', 'C:\Windows\System32\zh-CN\shell32.dll.mui', 'C:\Windows\System32\en-US\explorerframe.dll.mui')) {
    $mui += [ordered]@{ path = $f; exists = (Test-Path $f) }
  }
  $lang.mui_files = $mui
  try {
    $cap = Get-WindowsCapability -Online -Name 'Language.Basic~~~zh-CN~0.0.1.0' -ErrorAction Stop
    $lang.capability = [ordered]@{ name = $cap.Name; state = [string]$cap.State }
  } catch { $lang.capability_err = $_.Exception.Message }
  try { Set-WinUILanguageOverride -Language zh-CN -ErrorAction Stop; $lang.set_override = 'OK' } catch { $lang.set_override_err = $_.Exception.Message }
  try { $lang.ui_override_after = [string](Get-WinUILanguageOverride) } catch {}
  Save-Json $lang (Join-Path $shots 'mui.json')
  $props = [ordered]@{}
  try { $props.LogPixels = (Get-ItemProperty 'HKCU:\Control Panel\Desktop' -Name LogPixels -ErrorAction SilentlyContinue).LogPixels } catch {}
  try { $props.Win8DpiScaling = (Get-ItemProperty 'HKCU:\Control Panel\Desktop' -Name Win8DpiScaling -ErrorAction SilentlyContinue).Win8DpiScaling } catch {}
  Save-Json ([ordered]@{ tag = 'dpi-evidence'; env = (Get-Env5 $w); registry = $props }) (Join-Path $shots 'dpi-evidence.json')
  Log ("MUI: uiculture=$($lang.ui_culture) override=$($lang.ui_override) set=$($lang.set_override)$($lang.set_override_err)")
} catch { Log ("ERR mui :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------- baseline capture
try {
  Snap4 $w $shots 'hc-base-details' 0 $true
  Env-Record5 'hc-base-details' | Out-Null
} catch { Log ("ERR dpi-evidence :: " + $_.Exception.Message) }

# ---------------- high contrast via SPI
foreach ($on in @($true, $false)) {
  try {
    $res = [FP5.Native]::SetHighContrast($on)
    [FP5.Native]::Broadcast('ImmersiveColorSet') | Out-Null
    [FP5.Native]::Broadcast('WindowMetrics') | Out-Null
    Start-Sleep -Milliseconds 600
    $w = Reopen5 'envhc'
    $tag = if ($on) { 'hc-on' } else { 'hc-off' }
    Snap4 $w $shots ($tag + '-details') 0 $true
    $e = Env-Record5 ($tag + '-details')
    Snap-EnvViews5 $tag @(5, 2, 0) | Out-Null
    Save-Json ([ordered]@{ tag = $tag; result = $res; env = $e.env; colors = $e.colors }) (Join-Path $shots ($tag + '.json'))
    Log "HIGHCONTRAST $on result=$res read=$($e.env.high_contrast)"
  } catch { Log ("ERR hc$on :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
}

# ---------------- restore
try {
  try { Set-WinUILanguageOverride -Language en-US -ErrorAction SilentlyContinue } catch {}
  [FP5.Native]::SetHighContrast($false) | Out-Null
  Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -Name AppsUseLightTheme -Value 1 -Type DWord
  [FP5.Native]::Broadcast('ImmersiveColorSet') | Out-Null
  $w = Reopen5 'envhc'
  Snap4 $w $shots 'hc-final-restored' 0 $true
  Save-Json ([ordered]@{ tag = 'hc-final-restored'; env = (Get-Env5 $w); high_contrast = [FP5.Native]::GetHighContrast(); icon_font = [FP5.Native]::GetIconFont() }) (Join-Path $shots 'hc-final-restored.json')
} catch { Log ("ERR hc-restore :: " + $_.Exception.Message) }
Log 'HCPHASE DONE'
