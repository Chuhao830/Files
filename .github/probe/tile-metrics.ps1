# Measure Windows Explorer Tiles with the same long names and three metadata lines
# used by the user's report. Every geometry number is read from live UIA rectangles.
# Outputs:
#   tile-metrics-summary.csv  one row per Explorer item / text / icon element
#   tile-metrics.log          human-readable pitch and per-item line gaps
#   tile-metrics.png          final Tiles screenshot for visual cross-check

$ErrorActionPreference = "Stop"
$OutputDir = Join-Path $env:GITHUB_WORKSPACE "tile-metrics-out"
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class TileProbeNative {
    [DllImport("user32.dll")]
    public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hWnd);
}
"@
[TileProbeNative]::SetProcessDPIAware() | Out-Null

$sample = "C:\probe\tile-metrics"
Remove-Item -LiteralPath $sample -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $sample -Force | Out-Null

# Sizes are rounded from the user's KiB labels (1 KiB = 1024 bytes).
$files = @(
    @{ Name = "21141-2TB1080 Slider Leg.PDF"; Bytes = 92570 },
    @{ Name = "CNC金属-21141-2TB1080 Slider Leg.x_t"; Bytes = 12083 },
    @{ Name = "cnc金属-21141-2tb1080_slider_leg.prt"; Bytes = 152576 },
    @{ Name = "PO261223-25876.pdf"; Bytes = 101171 }
)
$threeHoursAgo = (Get-Date).AddHours(-3)
foreach ($file in $files) {
    $path = Join-Path $sample $file.Name
    $bytes = New-Object byte[] $file.Bytes
    [System.IO.File]::WriteAllBytes($path, $bytes)
    (Get-Item -LiteralPath $path).LastWriteTime = $threeHoursAgo
}

# Match the user's Explorer: file extensions are visible.
$advanced = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"
Set-ItemProperty -Path $advanced -Name HideFileExt -Value 0 -Type DWord
Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 3

$shell = New-Object -ComObject Shell.Application
$shell.Open($sample)
Start-Sleep -Seconds 5

$window = $null
for ($attempt = 0; $attempt -lt 10 -and -not $window; $attempt++) {
    $window = $shell.Windows() |
        Where-Object { $_.LocationURL -like "*tile-metrics*" } |
        Select-Object -First 1
    if (-not $window) { Start-Sleep -Seconds 1 }
}
if (-not $window) { throw "Explorer window for $sample was not found" }

$hwnd = [IntPtr]$window.HWND
try {
    $window.Width = 1400
    $window.Height = 900
    $window.Left = 0
    $window.Top = 0
} catch { Write-Warning "Could not resize Explorer: $_" }
[TileProbeNative]::SetForegroundWindow($hwnd) | Out-Null
Start-Sleep -Milliseconds 800

# ShellViewMode 6 is Tiles in the legacy Shell folder-view enumeration.
try {
    $window.Document.CurrentView.ViewMode = 6
    Start-Sleep -Milliseconds 1200
} catch { Write-Warning "COM Tiles switch failed: $_" }

function Save-ScreenShot([string]$Path) {
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bitmap = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $bitmap.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose()
    $bitmap.Dispose()
}
Save-ScreenShot (Join-Path $OutputDir "after-com-tiles.png")

# The keyboard shortcut is the same path used by the existing metrics probe.
[TileProbeNative]::SetForegroundWindow($hwnd) | Out-Null
[System.Windows.Forms.SendKeys]::SendWait("^+7")
Start-Sleep -Seconds 2
$viewMode = $null
try { $viewMode = $window.Document.CurrentView.ViewMode } catch {}
Save-ScreenShot (Join-Path $OutputDir "tile-metrics.png")

$dpiX = 0.0
try {
    $graphics = [System.Drawing.Graphics]::FromHwnd([IntPtr]::Zero)
    $dpiX = [math]::Round($graphics.DpiX, 2)
    $graphics.Dispose()
} catch {}

$AE = [System.Windows.Automation.AutomationElement]
$CT = [System.Windows.Automation.ControlType]
$root = $AE::FromHandle($hwnd)
$itemCondition = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $CT::ListItem)
$items = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $itemCondition)

$rows = New-Object System.Collections.Generic.List[object]
function Add-Row([hashtable]$Values) {
    $rows.Add([pscustomobject]$Values)
}

Add-Row @{
    kind = "environment"
    name = "dpi_x"
    text = $dpiX
    x = $null; y = $null; width = $null; height = $null
    gap_to_next_top = $null
    bottom_gap_to_next = $null
}
Add-Row @{
    kind = "environment"
    name = "shell_view_mode"
    text = [string]$viewMode
    x = $null; y = $null; width = $null; height = $null
    gap_to_next_top = $null
    bottom_gap_to_next = $null
}
Add-Row @{
    kind = "environment"
    name = "item_count"
    text = [string]$items.Count
    x = $null; y = $null; width = $null; height = $null
    gap_to_next_top = $null
    bottom_gap_to_next = $null
}

$itemRects = @()
for ($i = 0; $i -lt $items.Count; $i++) {
    $item = $items.Item($i)
    $rect = $item.Current.BoundingRectangle
    if ($rect.Width -le 0 -or $rect.Height -le 0) { continue }
    $itemRects += ,$rect

    $itemName = $item.Current.Name
    Add-Row @{
        kind = "item"
        index = $i
        name = $itemName
        text = $itemName
        x = [math]::Round($rect.X, 2)
        y = [math]::Round($rect.Y, 2)
        width = [math]::Round($rect.Width, 2)
        height = [math]::Round($rect.Height, 2)
        gap_to_next_top = $null
        bottom_gap_to_next = $null
    }

    $children = $item.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $textElements = @()
    foreach ($child in $children) {
        try {
            $current = $child.Current
            $childRect = $current.BoundingRectangle
            if ($childRect.Width -le 0 -or $childRect.Height -le 0) { continue }
            $typeName = $current.ControlType.ProgrammaticName
            if ($typeName -notmatch "Text|Edit") {
                if ($typeName -match "Image|Button|CheckBox") {
                    Add-Row @{
                        kind = "element"
                        index = $i
                        name = $itemName
                        element_type = $typeName
                        class_name = $current.ClassName
                        text = $current.Name
                        x = [math]::Round($childRect.X, 2)
                        y = [math]::Round($childRect.Y, 2)
                        width = [math]::Round($childRect.Width, 2)
                        height = [math]::Round($childRect.Height, 2)
                        gap_to_next_top = $null
                        bottom_gap_to_next = $null
                    }
                }
                continue
            }

            $textElements += [pscustomobject]@{
                Name = $current.Name
                Type = $typeName
                Rect = $childRect
            }
        } catch {}
    }

    $sortedTexts = $textElements | Sort-Object { $_.Rect.Y }, { $_.Rect.X }
    for ($j = 0; $j -lt $sortedTexts.Count; $j++) {
        $text = $sortedTexts[$j]
        $nextTopGap = $null
        $bottomGap = $null
        if ($j + 1 -lt $sortedTexts.Count) {
            $next = $sortedTexts[$j + 1].Rect
            $currentRect = $text.Rect
            $nextTopGap = [math]::Round($next.Y - $currentRect.Y, 2)
            $bottomGap = [math]::Round($next.Y - ($currentRect.Y + $currentRect.Height), 2)
        }
        Add-Row @{
            kind = "text"
            index = $i
            line_index = $j
            name = $itemName
            element_type = $text.Type
            text = $text.Name
            x = [math]::Round($text.Rect.X, 2)
            y = [math]::Round($text.Rect.Y, 2)
            width = [math]::Round($text.Rect.Width, 2)
            height = [math]::Round($text.Rect.Height, 2)
            gap_to_next_top = $nextTopGap
            bottom_gap_to_next = $bottomGap
        }
    }
}

# Cluster item tops into visual rows, then report horizontal/vertical pitches.
$rowClusters = New-Object System.Collections.Generic.List[object]
foreach ($rect in ($itemRects | Sort-Object Y, X)) {
    $cluster = $null
    foreach ($existing in $rowClusters) {
        if ([math]::Abs($existing.Top - $rect.Y) -le 3) { $cluster = $existing; break }
    }
    if (-not $cluster) {
        $cluster = [pscustomobject]@{ Top = $rect.Y; Rects = New-Object System.Collections.Generic.List[object] }
        $rowClusters.Add($cluster)
    }
    $cluster.Rects.Add($rect)
}

$summaryLines = New-Object System.Collections.Generic.List[string]
$summaryLines.Add("dpi=$dpiX view_mode=$viewMode items=$($itemRects.Count)")
$previousRowTop = $null
$previousRowBottom = $null
foreach ($cluster in ($rowClusters | Sort-Object Top)) {
    $sorted = $cluster.Rects | Sort-Object X
    $minX = ($sorted | ForEach-Object { $_.X } | Measure-Object -Minimum).Minimum
    $maxRight = ($sorted | ForEach-Object { $_.X + $_.Width } | Measure-Object -Maximum).Maximum
    $minHeight = ($sorted | ForEach-Object { $_.Height } | Measure-Object -Minimum).Minimum
    $maxHeight = ($sorted | ForEach-Object { $_.Height } | Measure-Object -Maximum).Maximum
    $widths = @($sorted | ForEach-Object { [math]::Round($_.Width, 2) }) -join ","
    $heightText = "$([math]::Round($minHeight,2))..$([math]::Round($maxHeight,2))"
    $columnPitches = @()
    for ($i = 1; $i -lt $sorted.Count; $i++) {
        $columnPitches += [math]::Round($sorted[$i].X - $sorted[$i - 1].X, 2)
    }
    $pitchText = if ($columnPitches.Count) { ($columnPitches -join ",") } else { "<one-column>" }
    $verticalPitch = if ($previousRowTop -ne $null) { [math]::Round($cluster.Top - $previousRowTop, 2) } else { $null }
    $verticalBottomGap = if ($previousRowBottom -ne $null) { [math]::Round($cluster.Top - $previousRowBottom, 2) } else { $null }
    $line = "row_top=$([math]::Round($cluster.Top,2)) x=$([math]::Round($minX,2)) right=$([math]::Round($maxRight,2)) width=$([math]::Round($maxRight-$minX,2)) item_h=$heightText widths=[$widths] column_pitch=[$pitchText] vertical_pitch=$verticalPitch row_gap=$verticalBottomGap"
    $summaryLines.Add($line)
    $previousRowTop = $cluster.Top
    $previousRowBottom = ($sorted | ForEach-Object { $_.Y + $_.Height } | Measure-Object -Maximum).Maximum
}

$csvPath = Join-Path $OutputDir "tile-metrics-summary.csv"
$rows | Export-Csv -Path $csvPath -NoTypeInformation -Encoding UTF8
$logPath = Join-Path $OutputDir "tile-metrics.log"
$summaryLines | Set-Content -Path $logPath -Encoding UTF8

Write-Output "=== TILE METRICS SUMMARY ==="
$summaryLines | ForEach-Object { Write-Output $_ }
Write-Output "=== TEXT ELEMENTS ==="
$rows | Where-Object { $_.kind -eq "text" } | Format-Table index,line_index,x,y,width,height,gap_to_next_top,bottom_gap_to_next,text -AutoSize | Out-String | Write-Output
Write-Output "=== FILES ==="
Get-ChildItem -LiteralPath $sample -File | Select-Object Name,Length,LastWriteTime | Format-Table -AutoSize | Out-String | Write-Output
Write-Output "Outputs: $OutputDir"
