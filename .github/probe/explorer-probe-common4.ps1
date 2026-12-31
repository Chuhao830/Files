# Shared helpers for the FOURTH Explorer measurement round (gap-closing probes).
# Dot-source AFTER explorer-probe-common.ps1 is loaded by this file.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common.ps1"

function Try4([string]$label, [scriptblock]$body) {
  try { & $body; Log "OK  $label" }
  catch { Log "ERR $label :: $($_.Exception.Message)" }
}

function Get-IV4($w) {
  $eh = [IntPtr]$w.HWND
  return Find-ByName ($AE::FromHandle($eh)) 'Items View'
}
function Get-Root4($w) {
  $eh = [IntPtr]$w.HWND
  return $AE::FromHandle($eh)
}
function Shot4([string]$dir, [string]$tag) {
  Save-Screen (Join-Path $dir ($tag + '.png'))
}
function Snap4($w, [string]$dir, [string]$tag, [int]$maxDetail = 0, [bool]$tree = $false, $extra = $null) {
  $rec = Capture-State $w $dir $tag $maxDetail $tree
  if ($null -ne $extra) {
    foreach ($k in $extra.Keys) { $rec[$k] = $extra[$k] }
    Save-Json $rec (Join-Path $dir ($tag + '.json'))
  }
  return $rec
}
function Snap-Menu4([string]$dir, [string]$tag) {
  $items = @(Get-OpenMenuItems | ForEach-Object {
    [ordered]@{ name = $_.name; type = $_.type; x = $_.x; y = $_.y; w = $_.w; h = $_.h }
  })
  $menus = @(Get-MenuSnapshot)
  Save-Json ([ordered]@{ tag = $tag; items = $items; menus = $menus }) (Join-Path $dir ($tag + '.json'))
  Shot4 $dir $tag
  return $items
}
function Snap-Focus4([string]$dir, [string]$tag) {
  $f = $null
  try {
    $e = $AE::FocusedElement
    if ($e) {
      $c = $e.Current; $r = $c.BoundingRectangle
      $f = [ordered]@{
        type = $c.ControlType.ProgrammaticName; cls = $c.ClassName; name = $c.Name; aid = $c.AutomationId
        x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height
        focused = [bool]$c.HasKeyboardFocus
        patterns = @($e.GetSupportedPatterns() | ForEach-Object { $_.ProgrammaticName })
      }
    }
  } catch {}
  Save-Json ([ordered]@{ tag = $tag; focused = $f }) (Join-Path $dir ($tag + '.json'))
  return $f
}
function Click-Item4($w, [string]$name, [switch]$ctrl, [switch]$shift) {
  $iv = Get-IV4 $w
  $c = Get-ItemCenter $iv $name
  if ($null -eq $c) { Log "MISS item $name"; return $false }
  Mouse-Click ([int]($c.x)) ([int]($c.y)) -ctrl:$ctrl -shift:$shift
  return $true
}
function Rect4($e) {
  if ($null -eq $e) { return $null }
  try { $r = $e.Current.BoundingRectangle; return [ordered]@{ x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height } } catch { return $null }
}
function Size4($w, [int]$width, [int]$height) {
  $eh = [IntPtr]$w.HWND
  [FPU.Native]::MoveWindow($eh, 0, 0, $width, $height, $true) | Out-Null
  Start-Sleep -Milliseconds 500
  [FPU.Native]::SetForegroundWindow($eh) | Out-Null
  Start-Sleep -Milliseconds 250
}
function Start-Round4([string]$root, [string]$sub) {
  Remove-Item (Join-Path $root $sub) -Recurse -Force -ErrorAction SilentlyContinue
  $shots = Join-Path $root ('shots-' + $sub)
  Ensure-Dir $shots
  Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name HideFileExt -Value 0 -Type DWord
  Set-CompactMode 1
  return $shots
}
# Read the visible tooltip windows (class tooltips_class32 / Windows.UI.Core.CoreWindow)
function Get-Tooltips4 {
  $out = @()
  try {
    $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $CT::ToolTip)
    foreach ($t in $AE::RootElement.FindAll($TS::Descendants, $cond)) {
      try {
        $c = $t.Current; $r = $c.BoundingRectangle
        $out += [ordered]@{ type = $c.ControlType.ProgrammaticName; cls = $c.ClassName; name = $c.Name; x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height; offscreen = [bool]$c.IsOffscreen }
      } catch {}
    }
  } catch {}
  return $out
}
