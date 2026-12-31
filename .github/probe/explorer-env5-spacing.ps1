# FIFTH ROUND b / icon spacing (ICONMETRICS) phase (independent process).
# iHorzSpacing / iVertSpacing / iTitleWrap drive icon-view grid spacing.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common5.ps1"

$parts = @(Init-EnvSample5 'envspacing')
$shots = $parts[0]; $sample = $parts[1]
Restart-Explorer
$w = Open-Explorer $sample 'envspacing'
Size4 $w 1024 740
Focus-List $w
Switch-View $w $script:Modes[5] | Out-Null
Log 'SPACINGPHASE init done'

$orig = [FP5.Native]::GetIconMetrics()
$mp = $orig.Split('|')
Save-Json ([ordered]@{ tag = 'spacing-original'; icon_metrics = $orig }) (Join-Path $shots 'spacing-original.json')
try {
  Snap-EnvViews5 'spacing-base' @(5, 2, 0, 6, 4) | Out-Null
  Switch-View $w $script:Modes[5] | Out-Null
} catch { Log ("ERR spacing-base :: " + $_.Exception.Message) }

foreach ($cfg in @(@(100,100,1), @(50,50,1), @(120,120,0))) {
  try {
    $res = [FP5.Native]::SetIconMetrics([int]$cfg[0], [int]$cfg[1], [int]$cfg[2], 0)
    [FP5.Native]::Broadcast('WindowMetrics') | Out-Null
    [FP5.Native]::Broadcast('ImmersiveColorSet') | Out-Null
    Start-Sleep -Milliseconds 400
    $w = Reopen5 'envspacing'
    $tag = 'spacing-' + $cfg[0] + '-' + $cfg[1] + '-wrap' + $cfg[2]
    Snap4 $w $shots ($tag + '-details') 0 $true
    $e = Env-Record5 ($tag + '-details')
    Snap-EnvViews5 $tag @(5, 2, 0, 6, 4) | Out-Null
    Save-Json ([ordered]@{ tag = $tag; result = $res; env = $e.env }) (Join-Path $shots ($tag + '.json'))
    Log "SPACING $tag result=$res"
  } catch { Log ("ERR spacing$($cfg[0]) :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
}
try {
  [FP5.Native]::SetIconMetrics([int]$mp[1], [int]$mp[2], [int]$mp[3], [int]$mp[4]) | Out-Null
  [FP5.Native]::Broadcast('WindowMetrics') | Out-Null
  $w = Reopen5 'envspacing'
  Snap4 $w $shots 'spacing-restored' 0 $true
  Save-Json ([ordered]@{ tag = 'spacing-restored'; icon_metrics = [FP5.Native]::GetIconMetrics() }) (Join-Path $shots 'spacing-restored.json')
} catch { Log ("ERR spacing-restore :: " + $_.Exception.Message) }
Log 'SPACINGPHASE DONE'
