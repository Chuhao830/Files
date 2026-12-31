# FIFTH ROUND b / real font scaling phase (independent process).
# SPI_SETICONTITLELOGFONT changes the actual icon title font, then explorer restarts.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common5.ps1"

$parts = @(Init-EnvSample5 'envfont')
$shots = $parts[0]; $sample = $parts[1]
Restart-Explorer
$w = Open-Explorer $sample 'envfont'
Size4 $w 1024 740
Focus-List $w
Switch-View $w $script:Modes[5] | Out-Null
Log 'FONTPHASE init done'

$origFont = [FP5.Native]::GetIconFont()
$origMetrics = [FP5.Native]::GetIconMetrics()
Save-Json ([ordered]@{ tag = 'font-original'; icon_font = $origFont; icon_metrics = $origMetrics }) (Join-Path $shots 'font-original.json')
$origH = [int]($origFont.Split('|')[0])
try {
  Snap4 $w $shots 'font-base-details' 0 $true
  Env-Record5 'font-base-details' | Out-Null
  Snap-EnvViews5 'font-base' @(5, 4, 2, 7, 0) | Out-Null
  Switch-View $w $script:Modes[5] | Out-Null
} catch { Log ("ERR font-base :: " + $_.Exception.Message) }

$hList = if ($env:PROBE_FONT_HEIGHT) { @([int]$env:PROBE_FONT_HEIGHT) } else { @(-16, -20, -24) }
Log ("font heights for this process: " + ($hList -join ','))
foreach ($h in $hList) {
  try {
    $ok = [FP5.Native]::SetIconFont($h)
    [FP5.Native]::Broadcast('WindowMetrics') | Out-Null
    [FP5.Native]::Broadcast('ImmersiveColorSet') | Out-Null
    Start-Sleep -Milliseconds 400
    $w = Reopen5 'envfont'
    $tag = 'font' + [int][math]::Abs($h)
    Snap4 $w $shots ($tag + '-details') 0 $true
    $e = Env-Record5 ($tag + '-details')
    Snap-EnvViews5 $tag @(5, 4, 2, 7, 0) | Out-Null
    Save-Json ([ordered]@{ tag = $tag; set_ok = $ok; requested_height = $h; env = $e.env }) (Join-Path $shots ($tag + '.json'))
    Log "FONT $h set_ok=$ok read=$($e.env.icon_font) metrics=$($e.env.icon_metrics)"
  } catch { Log ("ERR font$h :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
}
try {
  [FP5.Native]::SetIconFont($origH) | Out-Null
  [FP5.Native]::Broadcast('WindowMetrics') | Out-Null
  $w = Reopen5 'envfont'
  Snap4 $w $shots 'font-restored' 0 $true
  Save-Json ([ordered]@{ tag = 'font-restored'; icon_font = [FP5.Native]::GetIconFont(); icon_metrics = [FP5.Native]::GetIconMetrics() }) (Join-Path $shots 'font-restored.json')
} catch { Log ("ERR font-restore :: " + $_.Exception.Message) }
Log 'FONTPHASE DONE'
