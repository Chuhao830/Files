# Desktop hidden-toggle probe: on a real Windows desktop folder, measure what the *running*
# "show hidden items" switch (toolbar eye / Ctrl+H) actually does, next to the same setting
# applied at startup. The settings-effect probe only restarts Files with a settings.toml key, so
# it cannot tell whether the click itself works. Facts only: nothing in the app is changed here.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Path "$env:GITHUB_WORKSPACE\.github\probe\settings-effect.cs"

$workspace = $env:GITHUB_WORKSPACE
$configDir = 'C:\dht\config'
$desktop = Join-Path $env:USERPROFILE 'Desktop'
$evidence = Join-Path $workspace 'dht-evidence'
$settingsPath = Join-Path $configDir 'settings.toml'
$exe = 'C:\dht\files\files.exe'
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

function Restart-Files {
    Get-Process Files, files, files-elevated, files-launcher -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 400
    $p = Start-Process $exe -ArgumentList $desktop -PassThru
    $win = $null
    for ($i = 0; $i -lt 25; $i++) {
        Start-Sleep -Milliseconds 400
        $win = Get-Process Files -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
        if ($win) { break }
    }
    if (-not $win) { throw "Files window did not appear (pid $($p.Id))" }
    [ShotDiff]::Place($win.MainWindowHandle)
    Start-Sleep -Milliseconds 1500
}

function Foreground-Files {
    $win = Get-Process Files -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    if (-not $win) { throw 'Files window disappeared' }
    [ShotDiff]::Place($win.MainWindowHandle)
    Start-Sleep -Milliseconds 350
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
        return @{ diff = -1; bbox = '' }
    }
    $r = [ShotDiff]::DiffBytes($pa.bytes, $pb.bytes, $pa.width, $pa.height).Split(',')
    return @{ diff = [int]$r[0]; bbox = "$($r[1]),$($r[2]),$($r[3]),$($r[4])" }
}

# ---- targets on the real system Desktop, with the same attributes Explorer cares about ----
$targets = @(
    @{ n = 'dht-plain.txt'; attr = 'Normal' },
    @{ n = 'dht-hidden.txt'; attr = 'Hidden' },
    @{ n = 'dht-system.txt'; attr = 'System' },
    @{ n = 'dht-both.txt'; attr = 'Hidden, System' },
    @{ n = '.dht-dot.txt'; attr = 'Normal' }
)
foreach ($t in $targets) {
    $p = Join-Path $desktop $t.n
    # A hidden file from an earlier run cannot be overwritten in place (Windows refuses it).
    if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Force }
    [IO.File]::WriteAllText($p, 'probe')
    (Get-Item -LiteralPath $p -Force).Attributes = $t.attr
}
$desktopIni = Join-Path $desktop 'desktop.ini'
$listing = @()
foreach ($t in $targets) {
    $p = Join-Path $desktop $t.n
    $listing += @{ name = $t.n; attributes = (Get-Item -LiteralPath $p -Force).Attributes.ToString() }
}
if (Test-Path -LiteralPath $desktopIni) {
    $listing += @{ name = 'desktop.ini'; attributes = (Get-Item -LiteralPath $desktopIni -Force).Attributes.ToString() }
}

$shot = { param($name) Join-Path $evidence $name }

# ---- 1. startup: setting off ----
Write-Settings @()
Restart-Files
Take (& $shot '01-startup-off.png')
$noise = (& $shot '02-noise.png')
Restart-Files
Take $noise

# ---- 2. startup: setting on (the reference for what the switch is supposed to do) ----
Write-Settings @('show_hidden = true')
Restart-Files
Take (& $shot '03-startup-on.png')

# ---- 3. the running switch: Ctrl+H from off to on, then back ----
Write-Settings @()
Restart-Files
Take (& $shot '04-before-toggle.png')
Foreground-Files
[System.Windows.Forms.SendKeys]::SendWait('^h')
Start-Sleep -Milliseconds 1600
Take (& $shot '05-after-toggle.png')
$settingAfterFirstToggle = (Get-Content $settingsPath -Raw -Encoding UTF8).Trim()
Foreground-Files
[System.Windows.Forms.SendKeys]::SendWait('^h')
Start-Sleep -Milliseconds 1600
Take (& $shot '06-toggled-back.png')

# ---- 4. also read back the settings file so we know the click reached Settings ----
$settingAfter = (Get-Content $settingsPath -Raw -Encoding UTF8).Trim()

# ---- 5. how the eye button itself looks: expose the address-bar copy of the hidden button and
#         photograph both states. It must switch pictures (Eye / EyeOff), never wear a selected fill.
Write-Settings @('address_buttons = ["hidden"]', 'show_hidden = true')
Restart-Files
Take (& $shot '07-eye-on.png')
Foreground-Files
[System.Windows.Forms.SendKeys]::SendWait('^h')
Start-Sleep -Milliseconds 1600
Take (& $shot '08-eye-off.png')

$d = @{
    startup_off_vs_startup_on = Diff-Of (& $shot '01-startup-off.png') (& $shot '03-startup-on.png')
    noise = Diff-Of (& $shot '01-startup-off.png') $noise
    before_vs_after_toggle = Diff-Of (& $shot '04-before-toggle.png') (& $shot '05-after-toggle.png')
    after_vs_toggled_back = Diff-Of (& $shot '05-after-toggle.png') (& $shot '06-toggled-back.png')
    startup_off_vs_toggled_back = Diff-Of (& $shot '01-startup-off.png') (& $shot '06-toggled-back.png')
    after_toggle_vs_startup_on = Diff-Of (& $shot '05-after-toggle.png') (& $shot '03-startup-on.png')
    eye_on_vs_eye_off = Diff-Of (& $shot '07-eye-on.png') (& $shot '08-eye-off.png')
    settings_after_first_toggle = $settingAfterFirstToggle
    settings_after_two_toggles = $settingAfter
    desktop_files = $listing
}
$d | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $workspace 'dht-results.json') -Encoding UTF8
$d | ConvertTo-Json -Depth 5
