# Icon-freeze probe: open a folder with many file types + real pictures in a fresh Files process
# with thumbnails and the preview pane on, then ping the UI thread every 50 ms with a bounded
# SendMessageTimeout(WM_NULL). A UI thread blocked in a synchronous icon wait shows up as
# timeouts / long ping latencies and as a growing thread count. Facts only; nothing in the app
# is changed here. Results: icon-freeze.json + icon-freeze-evidence/.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class UiPing {
    [DllImport("user32.dll", SetLastError = true)]
    public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam,
        uint fuFlags, uint uTimeout, out IntPtr lpdwResult);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);
    public static bool Alive(IntPtr h, uint ms, out long us) {
        var sw = System.Diagnostics.Stopwatch.StartNew();
        IntPtr r;
        IntPtr ok = SendMessageTimeout(h, 0, IntPtr.Zero, IntPtr.Zero, 0x2, ms, out r);
        sw.Stop(); us = sw.ElapsedMilliseconds;
        return ok != IntPtr.Zero;
    }
    public static void Place(IntPtr h, int x, int y, int w, int hh) {
        SetWindowPos(h, IntPtr.Zero, x, y, w, hh, 0x0040);
    }
}
'@

$workspace = $env:GITHUB_WORKSPACE
$root = 'C:\icon-freeze'
$configDir = Join-Path $root 'config'
$sample = Join-Path $root 'sample'
$evidence = Join-Path $workspace 'icon-freeze-evidence'
$settingsPath = Join-Path $configDir 'settings.toml'
$exe = 'C:\icon-freeze\files\files.exe'
$utf8 = New-Object System.Text.UTF8Encoding($false)
New-Item -ItemType Directory $evidence, $configDir, $sample -Force | Out-Null
$env:RUSTYFILES_CONFIG_DIR = $configDir

$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$W = [Math]::Min(1024, $bounds.Width)
$H = [Math]::Min(752, $bounds.Height)
$PING_MS = 120
$SAMPLE_COUNT = 240     # 240 * (50 ms + ping) ~= 12 s
$SLEEP_MS = 50

# The user's case: many files, thumbnails visible, preview pane showing a picture.
[IO.File]::WriteAllText($settingsPath, "show_thumbnails = true`r`npreview_open = true`r`n", $utf8)

# Many distinct extensions => many generic-icon keys resolved on the first draw. A handful of
# real PNGs give the shell thumbnail providers / preview pane actual pictures to decode, which
# is what makes their handlers slow on a cold (first) run.
$exts = @(
    'xlsx','docx','pptx','pdf','txt','csv','json','xml','html','css',
    'js','py','rs','zip','7z','rar','mp3','wav','mp4','avi',
    'png','jpg','bmp','gif','svg','ico','ttf','otf','ini','log',
    'md','yaml','toml','sqlite','psd','ai','eps','mov','mkv','flac',
    'ogg','webp','doc','xls','ppt','rtf','odt','ods','iso','reg'
)
for ($i = 0; $i -lt $exts.Count; $i++) {
    $p = Join-Path $sample ('item-{0:D3}.{1}' -f ($i + 1), $exts[$i])
    [IO.File]::WriteAllText($p, 'icon-freeze probe')
}
for ($i = 0; $i -lt 12; $i++) {
    $bmp = [System.Drawing.Bitmap]::new(256, 256)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try {
        $c = [System.Drawing.Color]::FromArgb(255, (40 + $i * 17) % 256, (90 + $i * 29) % 256, (150 + $i * 11) % 256)
        $g.Clear($c)
        $g.FillEllipse([System.Drawing.Brushes]::White, 40, 40, 176, 176)
        $bmp.Save((Join-Path $sample ('photo-{0:D2}.png' -f ($i + 1))), [System.Drawing.Imaging.ImageFormat]::Png)
    } finally { $g.Dispose(); $bmp.Dispose() }
}

function Take([string]$path) {
    $bmp = [System.Drawing.Bitmap]::new($W, $H, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try {
        $g.CopyFromScreen(0, 0, 0, 0, [System.Drawing.Size]::new($W, $H), [System.Drawing.CopyPixelOperation]::SourceCopy)
        $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    } finally { $g.Dispose(); $bmp.Dispose() }
}

# Park the cursor: no hover tooltip, no hovered row repaint during the measurement.
[System.Windows.Forms.Cursor]::Position = [System.Drawing.Point]::new($W - 4, $H - 4)
Get-Process Files, files, files-elevated, files-launcher -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 400
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$proc = Start-Process $exe -ArgumentList $sample -PassThru
$win = $null
for ($i = 0; $i -lt 250; $i++) {
    $win = Get-Process Files -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    if ($win) { break }
    Start-Sleep -Milliseconds 40
}
if (-not $win) { throw "Files window did not appear (pid $($proc.Id))" }
$appearMs = $sw.ElapsedMilliseconds
$hwnd = $win.MainWindowHandle
[UiPing]::Place($hwnd, 0, 0, $W, $H)

$procId = $win.Id
$threadStart = (Get-Process -Id $procId).Threads.Count
Take (Join-Path $evidence '00-first.png')

$samples = @()
$unresponsive = 0
$totalBlocked = 0
$longestGap = 0
$currentGap = 0
$maxPing = 0
$maxThreads = $threadStart
$firstCalmMs = -1
$calmRun = 0
for ($i = 0; $i -lt $SAMPLE_COUNT; $i++) {
    $us = [long]0
    $alive = [UiPing]::Alive($hwnd, $PING_MS, [ref]$us)
    $ms = $sw.ElapsedMilliseconds
    if ($us -gt $maxPing) { $maxPing = $us }
    if (-not $alive) {
        $unresponsive++
        $totalBlocked += $us
        $currentGap += $us
        if ($currentGap -gt $longestGap) { $longestGap = $currentGap }
        $calmRun = 0
    } else {
        $currentGap = 0
        if ($us -lt 15) { $calmRun++ } else { $calmRun = 0 }
        if ($firstCalmMs -lt 0 -and $calmRun -ge 20) { $firstCalmMs = $ms }
    }
    $samples += [ordered]@{ ms = $ms; alive = $alive; ping_ms = $us }
    if ($i % 10 -eq 0) {
        $p = Get-Process -Id $procId -ErrorAction SilentlyContinue
        if ($p) { if ($p.Threads.Count -gt $maxThreads) { $maxThreads = $p.Threads.Count } }
        if ($i -eq 60) { Take (Join-Path $evidence '01-mid.png') }
    }
    Start-Sleep -Milliseconds $SLEEP_MS
}
Take (Join-Path $evidence '02-last.png')
$p = Get-Process -Id $procId -ErrorAction SilentlyContinue
$threadEnd = if ($p) { $p.Threads.Count } else { -1 }

$result = [ordered]@{
    tag = $env:PROBE_TAG
    files = $exts.Count + 12
    distinct_extensions = $exts.Count
    thumbnails = $true
    preview_open = $true
    window_appeared_ms = $appearMs
    sample_count = $SAMPLE_COUNT
    ping_timeout_ms = $PING_MS
    unresponsive_samples = $unresponsive
    total_blocked_ms = $totalBlocked
    longest_unresponsive_gap_ms = $longestGap
    max_ping_ms = $maxPing
    first_calm_ms = $firstCalmMs
    threads_start = $threadStart
    threads_max = $maxThreads
    threads_end = $threadEnd
    samples = $samples
}
[IO.File]::WriteAllText((Join-Path $workspace 'icon-freeze.json'), ($result | ConvertTo-Json -Depth 6), $utf8)
Write-Output ("tag={0} window={1}ms unresponsive={2}/{3} blocked={4}ms longest_gap={5}ms max_ping={6}ms threads {7}->{8}->{9} first_calm={10}" -f `
    $env:PROBE_TAG, $appearMs, $unresponsive, $SAMPLE_COUNT, $totalBlocked, $longestGap, $maxPing, $threadStart, $maxThreads, $threadEnd, $firstCalmMs)
