# Settings-effect probe: for every setting that can be written into settings.toml, start Files
# with ONLY that key changed, capture the same screen region, and diff it against the baseline
# (the untouched defaults). A setting with no visible difference is a candidate for "has no
# effect" -- or one whose effect needs a different scene (context menu, dialogs, integration...).
# Results are facts only; the workflow uploads them, nothing is changed in the app.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Path "$env:GITHUB_WORKSPACE\.github\probe\settings-effect.cs"

$workspace = $env:GITHUB_WORKSPACE
$configDir = 'C:\se\config'
$sample = 'C:\se\sample'
$evidence = Join-Path $workspace 'evidence'
$tmpShot = 'C:\se\shot.png'
$settingsPath = Join-Path $configDir 'settings.toml'
$exe = 'C:\se\files\Files.exe'
$utf8 = New-Object System.Text.UTF8Encoding($false)
New-Item -ItemType Directory $evidence -Force | Out-Null
New-Item -ItemType Directory $configDir -Force | Out-Null
$env:RUSTYFILES_CONFIG_DIR = $configDir

$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$W = [Math]::Min(1024, $bounds.Width)
$H = [Math]::Min(752, $bounds.Height)

function Write-Settings([string[]]$lines) {
    [IO.File]::WriteAllText($settingsPath, (($lines -join "`r`n") + "`r`n"), $utf8)
}

function Restart-Files([string]$path = $script:sample) {
    Get-Process Files, files, files-elevated, files-launcher -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 350
    $p = Start-Process $exe -ArgumentList $path -PassThru
    $win = $null
    for ($i = 0; $i -lt 25; $i++) {
        Start-Sleep -Milliseconds 400
        $win = Get-Process Files -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
        if ($win) { break }
    }
    if (-not $win) { throw "Files window did not appear (pid $($p.Id))" }
    [ShotDiff]::Place($win.MainWindowHandle)
    Start-Sleep -Milliseconds 1200
}

function Take([string]$path) {
    $bmp = [System.Drawing.Bitmap]::new($W, $H, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try {
        $g.CopyFromScreen(0, 0, 0, 0, [System.Drawing.Size]::new($W, $H), [System.Drawing.CopyPixelOperation]::SourceCopy)
        $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    } finally { $g.Dispose(); $bmp.Dispose() }
}

function Get-Pixels([string]$path) {
    $bmp = [System.Drawing.Bitmap]::new($path)
    try {
        $r = [System.Drawing.Rectangle]::new(0, 0, $bmp.Width, $bmp.Height)
        $d = $bmp.LockBits($r, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        try {
            $buf = New-Object byte[] ($d.Stride * $d.Height)
            [System.Runtime.InteropServices.Marshal]::Copy($d.Scan0, $buf, 0, $buf.Length)
            return @{ bytes = $buf; width = $bmp.Width; height = $bmp.Height; stride = $d.Stride }
        } finally { $bmp.UnlockBits($d) }
    } finally { $bmp.Dispose() }
}

function Diff-Of([string]$a, [string]$b) {
    $pa = Get-Pixels $a
    $pb = Get-Pixels $b
    if ($pa.stride -ne $pa.width * 4 -or $pb.stride -ne $pb.width * 4 -or $pa.width -ne $pb.width -or $pa.height -ne $pb.height) {
        return @{ n = -1; minx = 0; miny = 0; maxx = 0; maxy = 0 }
    }
    $r = [ShotDiff]::DiffBytes($pa.bytes, $pb.bytes, $pa.width, $pa.height).Split(',')
    return @{ n = [int]$r[0]; minx = [int]$r[1]; miny = [int]$r[2]; maxx = [int]$r[3]; maxy = [int]$r[4] }
}

# ---- sample folder: targets for as many view settings as possible (attributes, kinds, sizes) ----
New-Item -ItemType Directory $sample -Force | Out-Null
foreach ($d in @('Alpha', 'Beta', 'Empty folder')) { New-Item -ItemType Directory (Join-Path $sample $d) -Force | Out-Null }
$files = @(
    @{ n = 'Report 2026.pdf'; len = 92570 },
    @{ n = 'CNC metal part.x_t'; len = 12083 },
    @{ n = 'notes.txt'; len = 340 },
    @{ n = 'Photo.png'; len = 20480 },
    @{ n = 'Archive.zip'; len = 45120 },
    @{ n = 'Track.mp3'; len = 350000 },
    @{ n = 'Book.xlsx'; len = 8192 }
)
foreach ($f in $files) { [IO.File]::WriteAllBytes((Join-Path $sample $f.n), (New-Object byte[] $f.len)) }
Add-Type -AssemblyName System.Drawing
$bmp = New-Object System.Drawing.Bitmap 120, 90
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::FromArgb(60, 120, 200))
$g.FillRectangle([System.Drawing.Brushes]::White, 10, 10, 40, 30)
$bmp.Save((Join-Path $sample 'Photo.png'))
$g.Dispose(); $bmp.Dispose()
# hidden / hidden+system / dot-name targets (also on the real Desktop, as reported)
$targets = @(
    @{ p = (Join-Path $sample 'hidden-plain.txt'); attr = 'Hidden' },
    @{ p = (Join-Path $sample 'hidden-system.txt'); attr = 'Hidden, System' },
    @{ p = (Join-Path $sample '.dot-name.txt'); attr = 'Normal' },
    @{ p = (Join-Path $env:USERPROFILE 'Desktop\se-hidden-desktop.txt'); attr = 'Hidden' },
    @{ p = (Join-Path $env:USERPROFILE 'Desktop\se-system-desktop.txt'); attr = 'Hidden, System' },
    @{ p = (Join-Path $env:USERPROFILE 'Desktop\se-dot-desktop.txt'); attr = 'Normal' }
)
foreach ($t in $targets) {
    [IO.File]::WriteAllText($t.p, 'probe')
    $it = Get-Item -LiteralPath $t.p -Force
    $it.Attributes = $t.attr
}

$matrix = Get-Content "$workspace\.github\probe\settings-matrix.json" -Raw -Encoding UTF8 | ConvertFrom-Json
Write-Host "matrix: $($matrix.items.Count) testable, $($matrix.manual.Count) manual"

# ---- baseline (defaults) and noise (a second identical run) ----
Write-Settings @()
Restart-Files
Take "$evidence\baseline.png"
$noiseShot = 'C:\se\noise.png'
Restart-Files
Take $noiseShot
$noise = Diff-Of "$evidence\baseline.png" $noiseShot
$threshold = [Math]::Max(300, $noise.n * 3)
Write-Host "noise=$($noise.n) threshold=$threshold"
Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

$results = New-Object System.Collections.ArrayList
$idx = 0
foreach ($it in $matrix.items) {
    $idx++
    $rec = [ordered]@{
        key = $it.key; type = $it.type; default = $it.default; test = $it.test
        scenes = @($it.scenes); diff = -1; bbox = ''; verdict = 'error'; error = ''
    }
    try {
        Write-Settings @("$($it.key) = $($it.test)")
        Restart-Files
        Take $tmpShot
        $d = Diff-Of "$evidence\baseline.png" $tmpShot
        $rec.diff = $d.n
        $rec.bbox = "$($d.minx),$($d.miny),$($d.maxx),$($d.maxy)"
        $rec.verdict = if ($d.n -gt $threshold) { 'changed' } else { 'no-difference' }
        if ($rec.verdict -eq 'changed' -and $results.Count -lt 24 -and $d.n -gt $threshold * 4) {
            Copy-Item $tmpShot "$evidence\ex-$($it.key).png" -Force
        }
    } catch {
        $rec.error = $_.Exception.Message
    }
    [void]$results.Add($rec)
    if ($idx % 25 -eq 0) { Write-Host "done $idx/$($matrix.items.Count) (changed $(@($results | Where-Object { $_.verdict -eq 'changed' }).Count))" }
}
Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

# ---- desktop hidden-file special: exactly the scene the report singled out ----
# The real Desktop holds se-hidden-desktop.txt (HIDDEN), se-system-desktop.txt (HIDDEN|SYSTEM)
# and se-dot-desktop.txt, so these captures show which of them Files actually lists.
$script:sample = Join-Path $env:USERPROFILE 'Desktop'
$desktopBaseline = "$evidence\desktop-baseline.png"
Write-Settings @()
Restart-Files $script:sample
Take $desktopBaseline
$special = @(
    @{ name = 'desktop-hidden-on'; lines = @('show_hidden = true') },
    @{ name = 'desktop-hidden-system-on'; lines = @('show_hidden = true', 'show_system_files = true') },
    @{ name = 'desktop-all-on'; lines = @('show_hidden = true', 'show_system_files = true', 'show_dot_files = true') }
)
$specialResults = @()
foreach ($sp in $special) {
    try {
        Write-Settings $sp.lines
        Restart-Files $script:sample
        Take "$evidence\$($sp.name).png"
        $d = Diff-Of $desktopBaseline "$evidence\$($sp.name).png"
        $specialResults += [ordered]@{ name = $sp.name; diff = $d.n; bbox = "$($d.minx),$($d.miny),$($d.maxx),$($d.maxy)" }
    } catch { $specialResults += [ordered]@{ name = $sp.name; error = $_.Exception.Message } }
}
Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

$changed = @($results | Where-Object { $_.verdict -eq 'changed' }).Count
$none = @($results | Where-Object { $_.verdict -eq 'no-difference' }).Count
$errs = @($results | Where-Object { $_.verdict -eq 'error' }).Count
$summary = [ordered]@{
    screen = "$($bounds.Width)x$($bounds.Height)"; region = "${W}x${H}"
    noise = $noise.n; threshold = $threshold
    tested = $results.Count; changed = $changed; no_difference = $none; errors = $errs
    manual = $matrix.manual.Count
    special = $specialResults
}
$results | ConvertTo-Json -Depth 8 | Set-Content "$workspace\results.json" -Encoding UTF8
$summary | ConvertTo-Json -Depth 8 | Set-Content "$workspace\summary.json" -Encoding UTF8
Get-Content "$workspace\summary.json"
Write-Host "RESULTS: $changed changed / $none no-difference / $errs errors"
