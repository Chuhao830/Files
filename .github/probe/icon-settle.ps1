# Icon-settle probe: open a folder with many file extensions in a fresh Files process and capture
# consecutive frames from the moment the window appears. A colored-fallback -> Windows-icon swap
# shows up as a large difference between the first frames and the settled frame. Facts only.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Path "$env:GITHUB_WORKSPACE\.github\probe\settings-effect.cs"

$workspace = $env:GITHUB_WORKSPACE
$root = 'C:\icon-settle'
$configDir = Join-Path $root 'config'
$sample = Join-Path $root 'sample'
$evidence = Join-Path $workspace 'icon-settle-evidence'
$settingsPath = Join-Path $configDir 'settings.toml'
$exe = 'C:\icon-settle\files\files.exe'
$utf8 = New-Object System.Text.UTF8Encoding($false)
New-Item -ItemType Directory $evidence, $configDir, $sample -Force | Out-Null
$env:RUSTYFILES_CONFIG_DIR = $configDir

$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$W = [Math]::Min(1024, $bounds.Width)
$H = [Math]::Min(752, $bounds.Height)

# Thumbnails off so every tile draws a file-type icon: this probe measures icon swapping, not
# thumbnail decoding.
[IO.File]::WriteAllText($settingsPath, "show_thumbnails = false`r`n", $utf8)

# Generic (per-extension) icons first, so the first screenful is all of them; unique per-file
# icons (exe/dll/lnk, which stay on the worker pool) come after.
$exts = @(
    'xlsx','docx','pptx','pdf','txt','csv','json','xml','html','css',
    'js','py','rs','zip','7z','rar','mp3','wav','mp4','avi',
    'png','jpg','bmp','gif','svg','ico','ttf','otf','ini','log',
    'md','yaml','toml','sqlite','psd','ai','eps','mov','mkv','flac',
    'ogg','webp','doc','xls','ppt','rtf','odt','ods','iso','reg',
    'exe','dll','lnk'
)
for ($i = 0; $i -lt $exts.Count; $i++) {
    $p = Join-Path $sample ('item-{0:D3}.{1}' -f ($i + 1), $exts[$i])
    [IO.File]::WriteAllText($p, 'icon-settle probe')
}
$lnk = Join-Path $sample 'item-051.lnk'
$shell = New-Object -ComObject WScript.Shell
$s = $shell.CreateShortcut($lnk)
$s.TargetPath = "$env:WINDIR\System32\notepad.exe"
$s.Save()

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

# Only the file-list area is compared: the taskbar clock, the sidebar and a hover tooltip are
# not icons. Keep the cursor parked in the bottom-right corner of the window so no row is hovered.
$listX = 240
$listY = 130
$listW = 760
$listH = 600

function Crop-List($p) {
    $buf = New-Object byte[] ($listW * $listH * 4)
    for ($y = 0; $y -lt $listH; $y++) {
        $src = (($listY + $y) * $p.width + $listX) * 4
        [Array]::Copy($p.bytes, $src, $buf, $y * $listW * 4, $listW * 4)
    }
    return $buf
}

function Diff-Of([string]$a, [string]$b) {
    $pa = Get-Pixels $a
    $pb = Get-Pixels $b
    if ($pa.stride -ne $pa.width * 4 -or $pb.stride -ne $pb.width * 4 -or $pa.width -ne $pb.width -or $pa.height -ne $pb.height) {
        return -1
    }
    return [int]([ShotDiff]::DiffBytes((Crop-List $pa), (Crop-List $pb), $listW, $listH).Split(',')[0])
}

[System.Windows.Forms.Cursor]::Position = [System.Drawing.Point]::new($W - 4, $H - 4)
Get-Process Files, files, files-elevated, files-launcher -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 400
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$p = Start-Process $exe -ArgumentList $sample -PassThru
$win = $null
for ($i = 0; $i -lt 250; $i++) {
    $win = Get-Process Files -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    if ($win) { break }
    Start-Sleep -Milliseconds 40
}
if (-not $win) { throw "Files window did not appear (pid $($p.Id))" }
$appearMs = $sw.ElapsedMilliseconds
[ShotDiff]::Place($win.MainWindowHandle)

$frames = @()
Take (Join-Path $evidence '00-first.png')
$frames += @{ name = '00-first.png'; ms = $sw.ElapsedMilliseconds }
for ($i = 1; $i -le 10; $i++) {
    Start-Sleep -Milliseconds 150
    $name = ('{0:D2}-frame.png' -f $i)
    Take (Join-Path $evidence $name)
    $frames += @{ name = $name; ms = $sw.ElapsedMilliseconds }
}
$settled = Join-Path $evidence '10-frame.png'
Start-Sleep -Milliseconds 400
Take (Join-Path $evidence '11-noise.png')
$noise = Diff-Of $settled (Join-Path $evidence '11-noise.png')

$diffs = @()
foreach ($f in $frames) {
    $d = Diff-Of (Join-Path $evidence $f.name) $settled
    $diffs += @{ name = $f.name; ms_since_start = $f.ms; diff_vs_settled = $d }
    Write-Output ("frame {0} @ {1} ms : diff {2}" -f $f.name, $f.ms, $d)
}
Write-Output ("noise (settled vs +400ms): {0}" -f $noise)

$result = @{
    extensions = $exts.Count
    files = $exts.Count
    window_appeared_ms = $appearMs
    noise_diff = $noise
    frames = $diffs
}
[IO.File]::WriteAllText((Join-Path $workspace 'icon-settle.json'), ($result | ConvertTo-Json -Depth 6), $utf8)
