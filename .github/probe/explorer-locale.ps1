# UI Automation probe of Explorer's regional format / UI language handling.
# Sets the Windows user culture to zh-CN (date/time/number formats), restarts Explorer,
# and captures Details / Content / Tiles on a sample with sizes, dates, Chinese names and
# a folder; then restores en-US. UI language (MUI strings) stays English on this runner.

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common.ps1"

$root = 'C:\probe\locale'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
$shots = Join-Path $root 'shots'
Ensure-Dir $shots
$sample = Join-Path $root 'sample'
Ensure-Dir $sample

New-File $sample '中文文档_测试.txt' 1024
New-File $sample 'notes.txt' 1536
New-File $sample 'zero.txt' 0
New-File $sample 'big.bin' 1572864
Ensure-Dir (Join-Path $sample '中文文件夹')
1..2 | ForEach-Object { New-File (Join-Path $sample '中文文件夹') ("内部{0}.txt" -f $_) 64 }
try { (Get-Item (Join-Path $sample '中文文档_测试.txt')).LastWriteTime = (Get-Date) } catch {}
try { (Get-Item (Join-Path $sample 'notes.txt')).LastWriteTime = (Get-Date).AddDays(-1) } catch {}
try { (Get-Item (Join-Path $sample 'zero.txt')).LastWriteTime = [datetime]'2026-01-05T10:30:00' } catch {}
try { (Get-Item (Join-Path $sample 'big.bin')).LastWriteTime = [datetime]'2025-06-01T08:15:00' } catch {}
try { (Get-Item (Join-Path $sample '中文文件夹')).LastWriteTime = [datetime]'2026-12-30T13:09:00' } catch {}

Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name HideFileExt -Value 0 -Type DWord
Set-CompactMode 1

function Get-Intl {
  $p = Get-ItemProperty 'HKCU:\Control Panel\International'
  return [ordered]@{
    culture = (Get-Culture).Name
    ui_culture = (Get-UICulture).Name
    locale_name = $p.LocaleName
    sShortDate = $p.sShortDate
    sLongDate = $p.sLongDate
    sTimeFormat = $p.sTimeFormat
    sDecimal = $p.sDecimal
    sThousand = $p.sThousand
    sShortTime = $p.sShortTime
  }
}

function Run-Locale([string]$name) {
  Restart-Explorer
  $w = Open-Explorer $sample 'locale/sample'
  $eh = [IntPtr]$w.HWND
  [FPU.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
  Start-Sleep -Milliseconds 800
  Focus-List $w
  $intl = Get-Intl
  Save-Json $intl (Join-Path $shots ("intl-{0}.json" -f $name))
  Log ("locale {0}: culture={1} date={2} time={3} dec={4} thou={5}" -f $name, $intl.culture, $intl.sShortDate, $intl.sTimeFormat, $intl.sDecimal, $intl.sThousand)
  foreach ($mn in @('details', 'content', 'tiles', 'medium', 'list')) {
    try {
      $m = $Modes | Where-Object { $_.Name -eq $mn } | Select-Object -First 1
      Switch-View $w $m | Out-Null
      $rootEl = $AE::FromHandle($eh)
      $ivEl = Find-ByName $rootEl 'Items View'
      Clear-Selection $ivEl
      Start-Sleep -Milliseconds 150
      Capture-State $w $shots ("locale-{0}-{1}" -f $name, $mn) 20 $false | Out-Null
    } catch { Log ("ERR locale {0}/{1}: {2}" -f $name, $mn, $_.Exception.Message) }
  }
  try { $w.Quit() } catch {}
  Start-Sleep -Milliseconds 500
}

try {
  Set-Culture zh-CN
  Start-Sleep -Milliseconds 400
  Run-Locale 'zh-CN'
} catch { Log ("ERR zh-CN: " + $_.Exception.Message) }

try {
  Set-Culture en-US
  Start-Sleep -Milliseconds 400
  Run-Locale 'en-US'
} catch { Log ("ERR en-US: " + $_.Exception.Message) }

try { Restart-Explorer } catch {}
Log 'LOCALE DONE'
