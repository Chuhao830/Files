# FOURTH ROUND / rename edge cases probe.
# Closes gaps: pixel-quantified F2 preselection of the base name, CJK/IME-equivalent
# input, full illegal-character set, reserved device names, whitespace/dot/255-char
# boundaries, clean new-folder duplicate "Try Again" dialog, rename box border/padding.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common4.ps1"

$root = 'C:\probe\v4'
Ensure-Dir $root
$shots = Start-Round4 $root 'rename'
$base = Join-Path $root 'rename'
Ensure-Dir $base

function New-Sample4([string]$name) {
  $d = Join-Path $base $name
  Ensure-Dir $d
  New-File $d 'A.xlsx' 16
  New-File $d 'DUP.xlsx' 16
  New-File $d 'NoExtFile' 16
  New-File $d 'Multi.dot.name.xlsx' 16
  New-File $d '中文文件名.txt' 16
  New-File $d 'Long_File_Name_that_wraps_over_two_lines_in_icon_views_0123456789.xlsx' 16
  Ensure-Dir (Join-Path $d 'ExistingFolder')
  $when = [datetime]'2026-12-30T13:09:00'
  Get-ChildItem $d | ForEach-Object { try { $_.LastWriteTime = $when } catch {} }
  return $d
}
function Cur-Items4($w) {
  return @(Get-Items (Get-IV4 $w) 0 | ForEach-Object { $_.name })
}
function Open-Rename4($w, [string]$name) {
  $iv = Get-IV4 $w
  $el = Find-ItemEl $iv $name
  if ($null -eq $el) { return $false }
  try { $p = $el.GetCurrentPattern($SIP::Pattern); if ($p) { $p.Select() } } catch {}
  try { $el.SetFocus() } catch {}
  Start-Sleep -Milliseconds 250
  Tap-Key 0x71   # F2
  Start-Sleep -Milliseconds 350
  return $true
}
function Snap-Rename4($w, [string]$tag) {
  $f = $null
  try {
    $e = $AE::FocusedElement
    if ($e) {
      $c = $e.Current; $r = $c.BoundingRectangle
      $f = [ordered]@{ cls = $c.ClassName; type = $c.ControlType.ProgrammaticName; name = $c.Name; x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height; patterns = @($e.GetSupportedPatterns() | ForEach-Object { $_.ProgrammaticName }) }
    }
  } catch {}
  Save-Json ([ordered]@{ tag = $tag; rename = $f; items = @(Cur-Items4 $w) }) (Join-Path $shots ($tag + '.json'))
  Shot4 $shots $tag
  return ,$f
}
# Scan the blue text-selection highlight inside the rename box (pixel evidence of preselection)
function Scan-Preselect4([string]$png, [int]$x, [int]$y, [int]$w, [int]$h) {
  $bmp = New-Object System.Drawing.Bitmap $png
  $rows = @()
  for ($yy = $y; $yy -lt ($y + $h); $yy++) {
    $segs = @(); $inSeg = $false; $s = 0
    for ($xx = $x; $xx -lt ($x + $w); $xx++) {
      $p = $bmp.GetPixel($xx, $yy)
      $pr = [int]$p.R; $pg = [int]$p.G; $pb = [int]$p.B
      $blue = (($pb -gt 140) -and (($pb - $pr) -gt 50) -and (($pb - $pg) -gt 20))
      if ($blue -and -not $inSeg) { $s = [int]$xx; $inSeg = $true }
      if (-not $blue -and $inSeg) {
        $a = [int]$s - [int]$x; $b = [int]$xx - 1 - [int]$x
        $segs += ,@($a, $b); $inSeg = $false
      }
    }
    if ($inSeg) { $a = [int]$s - [int]$x; $b = [int]$w - 1; $segs += ,@($a, $b) }
    if ($segs.Count -gt 0) { $dy = [int]$yy - [int]$y; $rows += [ordered]@{ y = $dy; segs = $segs } }
  }
  $bmp.Dispose()
  return [ordered]@{ box = [ordered]@{ x = $x; y = $y; w = $w; h = $h }; blue_rows = $rows }
}
function Crop4([string]$src, [string]$dst, [int]$x, [int]$y, [int]$w, [int]$h) {
  $bmp = New-Object System.Drawing.Bitmap $src
  $rect = New-Object System.Drawing.Rectangle $x, $y, $w, $h
  $crop = $bmp.Clone($rect, $bmp.PixelFormat)
  $crop.Save($dst, [System.Drawing.Imaging.ImageFormat]::Png)
  $crop.Dispose(); $bmp.Dispose()
}

$d0 = New-Sample4 'v1'
Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name HideFileExt -Value 0 -Type DWord
Restart-Explorer
$w = Open-Explorer $d0 'v1'
Size4 $w 1024 740
Focus-List $w
Switch-View $w $script:Modes[5] | Out-Null   # details
Log 'rename4 init done'

# ---------------------------------------------------------------- 1. F2 preselection pixel quantification
$preselect = @('A.xlsx', 'Multi.dot.name.xlsx', 'NoExtFile', '中文文件名.txt', 'DUP.xlsx')
foreach ($nm in $preselect) {
  Try4 "preselect-$nm" {
    Close-Menus
    Open-Rename4 $w $nm | Out-Null
    $tag = 'preselect-' + ($nm -replace '[^\w]', '_')
    $r = Snap-Rename4 $w $tag
    if ($r -and $r['w'] -gt 0) {
      $rx = [int]$r['x']; $ry = [int]$r['y']; $rw = [int]$r['w']; $rh = [int]$r['h']
      $png = Join-Path $shots ($tag + '.png')
      $scan = Scan-Preselect4 $png $rx $ry $rw $rh
      Save-Json ([ordered]@{ tag = $tag; rename = $r; scan = $scan }) (Join-Path $shots ($tag + '-scan.json'))
      Crop4 $png (Join-Path $shots ($tag + '-crop.png')) ($rx - 4) ($ry - 4) ($rw + 8) ($rh + 8)
    }
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 250
  }
}

# ---------------------------------------------------------------- 2. CJK / IME-equivalent input
try {
  Close-Menus
  Open-Rename4 $w 'A.xlsx' | Out-Null
  Send-Paste '中文重命名测试_文件'
  Start-Sleep -Milliseconds 400
  Snap-Rename4 $w 'ime-typed'
  Tap-Key 0x0D
  Start-Sleep -Milliseconds 600
  Snap4 $w $shots 'ime-committed' 0 $true
} catch { Log ("ERR ime-cjk :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }
try {
  Close-Menus
  $nm = @(Cur-Items4 $w) | Where-Object { $_ -like '中文重命名测试*' } | Select-Object -First 1
  if (-not $nm) { $nm = 'A.xlsx' }
  Open-Rename4 $w $nm | Out-Null
  Send-Paste 'ＡＢＣ＿😀_混合'
  Start-Sleep -Milliseconds 400
  Snap-Rename4 $w 'ime-mixed-typed'
  Tap-Key 0x0D
  Start-Sleep -Milliseconds 600
  Snap4 $w $shots 'ime-mixed-committed' 0 $true
} catch { Log ("ERR ime-emoji-fullwidth :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 3. illegal characters / reserved names / boundary names
$names4 = @(
  'bad?name', 'bad<name', 'bad>name', 'bad:name', 'bad"name', 'bad/name', 'bad\name', 'bad|name', 'bad*name',
  'CON', 'PRN', 'AUX', 'NUL', 'COM1', 'LPT1',
  ' leading', 'trailing ', 'dot.', '..dots..', '  ', 'A.B.C',
  ('X' * 200), ('Y' * 250)
)
$idx = 0
foreach ($nn in $names4) {
  $idx++
  Try4 "edge-$idx" {
    Close-Menus
    # pick a stable target that still exists
    $target = @(Cur-Items4 $w) | Where-Object { $_ -like '*.xlsx' -and $_ -notlike 'DUP*' -and $_ -notlike 'Long*' } | Select-Object -First 1
    if (-not $target) { $target = 'A.xlsx' }
    Open-Rename4 $w $target | Out-Null
    Send-Paste $nn
    Start-Sleep -Milliseconds 300
    Tap-Key 0x0D
    Start-Sleep -Milliseconds 500
    $after = @(Cur-Items4 $w)
    Save-Json ([ordered]@{ tag = "edge-$idx"; input = $nn; committed_items = $after; had_dialog = $false }) (Join-Path $shots ("edge-$idx.json"))
    Shot4 $shots "edge-$idx"
    # dismiss any dialog
    for ($i = 0; $i -lt 3; $i++) { Tap-Key 0x1B; Start-Sleep -Milliseconds 120 }
  }
}

# ---------------------------------------------------------------- 4. clean new-folder duplicate dialog
try {
  $d2 = New-Sample4 'v2'
  Restart-Explorer
  $w2 = Open-Explorer $d2 'v2'
  Size4 $w2 1024 740
  Focus-List $w2
  Switch-View $w2 $script:Modes[5] | Out-Null
  # Ctrl+Shift+N
  [FPU.Native]::Key(0x11, $true); [FPU.Native]::Key(0x10, $true); Start-Sleep -Milliseconds 50
  Tap-Key 0x4E
  [FPU.Native]::Key(0x10, $false); [FPU.Native]::Key(0x11, $false)
  Start-Sleep -Milliseconds 700
  Snap-Rename4 $w2 'newfolder-start-clean'
  Send-Paste 'ExistingFolder'
  Start-Sleep -Milliseconds 300
  Snap-Rename4 $w2 'newfolder-dup-typed'
  Tap-Key 0x0D
  Start-Sleep -Milliseconds 800
  $t = @(Get-Tree (Get-Root4 $w2) 9 700)
  Save-Json ([ordered]@{ tag = 'newfolder-dup-clean'; tree = $t; items = @(Cur-Items4 $w2) }) (Join-Path $shots 'newfolder-dup-clean.json')
  Shot4 $shots 'newfolder-dup-clean'
  Close-Menus
} catch { Log ("ERR newfolder-dup-clean :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

# ---------------------------------------------------------------- 5. Medium view: CJK long name wrapping in the rename box
try {
  $d3 = New-Sample4 'v3'
  Restart-Explorer
  $w3 = Open-Explorer $d3 'v3'
  Size4 $w3 1024 740
  Focus-List $w3
  Switch-View $w3 $script:Modes[2] | Out-Null   # medium
  Open-Rename4 $w3 'A.xlsx' | Out-Null
  Send-Paste ('中文超长名称用于测试换行行为_' * 8)
  Start-Sleep -Milliseconds 500
  Snap-Rename4 $w3 'medium-cjk-long'
  Tap-Key 0x1B
} catch { Log ("ERR medium-cjk-long :: " + $_.Exception.Message + " | " + $_.InvocationInfo.PositionMessage) }

Log 'RENAME4 DONE'
