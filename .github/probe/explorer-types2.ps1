# Second pass over the many-types sample:
#  - all items (Details / List / Content / Medium / Tiles) at top and scrolled to the end,
#    because UIA only exposes the realized (visible) rows
#  - with "show hidden items" enabled: hidden / system files and hidden folder

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common.ps1"
Add-Type -AssemblyName System.Drawing, System.IO.Compression.FileSystem

$root = 'C:\probe\types2'
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
$shots = Join-Path $root 'shots'
Ensure-Dir $shots
$sample = Join-Path $root 'types'
Ensure-Dir $sample
$tmp = Join-Path $root 'tmp'
Ensure-Dir $tmp

# real PNG / JPEG
$bmp = New-Object System.Drawing.Bitmap 96, 64
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::FromArgb(60, 130, 200))
$g.FillRectangle([System.Drawing.Brushes]::Orange, 10, 10, 40, 30)
$g.Dispose()
$bmp.Save((Join-Path $sample 'pic.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Save((Join-Path $sample 'photo.jpg'), [System.Drawing.Imaging.ImageFormat]::Jpeg)
$bmp.Dispose()

New-File $sample 'notes.txt' 1024
New-File $sample 'empty.bin' 0
New-File $sample 'tiny.txt' 1
New-File $sample 'k1023.txt' 1023
New-File $sample 'k1024.txt' 1024
New-File $sample 'k1025.txt' 1025
New-File $sample 'kb1536.bin' 1536
New-File $sample 'm1.bin' 1048576
New-File $sample 'm15.bin' 1572864
New-File $sample 'm12.bin' 12582912
New-File $sample 'doc.pdf' 2048
New-File $sample 'video.mp4' 4096
New-File $sample 'song.mp3' 4096
New-File $sample 'book.xlsx' 4096
New-File $sample 'slides.pptx' 4096
New-File $sample 'memo.docx' 4096
New-File $sample 'readme.md' 128
New-File $sample 'script.js' 128
New-File $sample 'page.html' 512
New-File $sample 'data.json' 64
New-File $sample 'config.ini' 64
New-File $sample 'run.bat' 64
New-File $sample 'run.cmd' 64
New-File $sample 'README' 32
New-File $sample '.gitignore' 32
New-File $sample 'UPPER.TXT' 32
New-File $sample 'multi.dot.name.txt' 32
New-File $sample 'archive.zip' 1024

# real zip
$zdir = Join-Path $tmp 'zipone'
Ensure-Dir $zdir
New-File $zdir 'inside.txt' 64
Remove-Item (Join-Path $sample 'archive.zip') -Force -ErrorAction SilentlyContinue
[System.IO.Compression.ZipFile]::CreateFromDirectory($zdir, (Join-Path $sample 'archive.zip'))

# executable (copy a small system exe)
try { Copy-Item 'C:\Windows\System32\where.exe' (Join-Path $sample 'tool.exe') -Force } catch { New-File $sample 'tool.exe' 4096 }

# shortcut
try {
  $ws = New-Object -ComObject WScript.Shell
  $sc = $ws.CreateShortcut((Join-Path $sample 'shortcut.lnk'))
  $sc.TargetPath = (Join-Path $sample 'notes.txt')
  $sc.Save()
} catch { Log ("shortcut failed: " + $_.Exception.Message) }

# attributes
foreach ($a in @(@('hidden.txt', '+h'), @('system.txt', '+s +h'), @('readonly.txt', '+r'))) {
  New-File $sample $a[0] 64
  try { & attrib.exe $a[1] (Join-Path $sample $a[0]) | Out-Null } catch {}
}

# date samples
$dateNames = @{
  'date_today.txt' = (Get-Date)
  'date_yesterday.txt' = (Get-Date).AddDays(-1)
  'date_week.txt' = (Get-Date).AddDays(-6)
  'date_old.txt' = [datetime]'2026-01-05T10:30:00'
  'date_2025.txt' = [datetime]'2025-06-01T08:15:00'
  'date_future.txt' = [datetime]'2027-01-01T09:00:00'
}
foreach ($k in $dateNames.Keys) {
  New-File $sample $k 64
  try { (Get-Item (Join-Path $sample $k)).LastWriteTime = $dateNames[$k] } catch {}
}

# names
New-File $sample '中文文件名_测试.txt' 64
New-File $sample '中文长文件名_用于换行测试_0123456789_这是一个很长的文件名称.txt' 64
New-File $sample 'emoji_😀_file.txt' 64
New-File $sample 'ＡＢＣ＿全角.txt' 64
New-File $sample 'Name with many spaces in it to test wrapping behaviour in views.txt' 64
New-File $sample 'NoSpacesVeryLongFileNameWithoutAnySpacesToTestWrappingBehaviour0123456789.txt' 64
New-File $sample 'hyphen-name-with-segments-for-wrapping-tests-abcdef0123456789.txt' 64
New-File $sample 'paren (name) [brackets] {braces} & plus + hash #.txt' 64

# folders
Ensure-Dir (Join-Path $sample 'EmptyFolder')
$f3 = Join-Path $sample 'Folder_with_3_files'
Ensure-Dir $f3
1..3 | ForEach-Object { New-File $f3 ("inside{0}.txt" -f $_) 64 }
Ensure-Dir (Join-Path $sample '中文文件夹')
$hf = Join-Path $sample '隐藏文件夹'
Ensure-Dir $hf
try { & attrib.exe +h $hf | Out-Null } catch {}
Ensure-Dir (Join-Path $sample 'Folder_Long_Name_that_wraps_over_two_lines_in_tiles_and_icon_views_0123456789')

$when = [datetime]'2026-12-30T13:09:00'
Get-ChildItem $sample -Force | ForEach-Object {
  try { if ($_.Name -notlike 'date_*' -and $_.Name -notlike 'pic.*' -and $_.Name -notlike 'photo.*') { $_.LastWriteTime = $when } } catch {}
}

Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name HideFileExt -Value 0 -Type DWord
Set-CompactMode 1
Restart-Explorer
$w = Open-Explorer $sample 'types2/types'
$eh = [IntPtr]$w.HWND
[FPU.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
Start-Sleep -Milliseconds 800
Focus-List $w

function Scroll-Capture([string]$viewName, [string]$tagPrefix) {
  $m = $Modes | Where-Object { $_.Name -eq $viewName } | Select-Object -First 1
  Switch-View $w $m | Out-Null
  $rootEl = $AE::FromHandle($eh)
  $ivEl = Find-ByName $rootEl 'Items View'
  Clear-Selection $ivEl
  Send-Combo 0x11 0x24 450
  Capture-State $w $shots ("{0}-{1}-top" -f $tagPrefix, $viewName) 60 $false | Out-Null
  Send-Combo 0x11 0x23 600
  Capture-State $w $shots ("{0}-{1}-end" -f $tagPrefix, $viewName) 60 $false | Out-Null
  Send-Combo 0x11 0x24 400
}

try {
  foreach ($v in @('details', 'list', 'content', 'medium', 'tiles')) {
    try { Scroll-Capture $v 'shown' } catch { Log ("ERR shown {0}: {1}" -f $v, $_.Exception.Message) }
  }
} catch { Log ("ERR shown: " + $_.Exception.Message) }

# enable show hidden items
try {
  Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name Hidden -Value 1 -Type DWord
  try { $w.Quit() } catch {}
  Start-Sleep -Milliseconds 700
  Restart-Explorer
  $w = Open-Explorer $sample 'types2/types'
  $eh = [IntPtr]$w.HWND
  [FPU.Native]::MoveWindow($eh, 0, 0, 1024, 740, $true) | Out-Null
  Start-Sleep -Milliseconds 800
  Focus-List $w
  foreach ($v in @('details', 'list', 'medium')) {
    try { Scroll-Capture $v 'hidden' } catch { Log ("ERR hidden {0}: {1}" -f $v, $_.Exception.Message) }
  }
} catch { Log ("ERR hidden: " + $_.Exception.Message) }

try { $w.Quit() } catch {}
Log 'TYPES2 DONE'
