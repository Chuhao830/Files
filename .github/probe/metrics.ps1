# Measure the real File Explorer item metrics off a live window on the Windows runner.
# For each view mode, walks the AutomationElement tree under the Explorer HWND, collects
# ListItem rectangles and their Image (icon) / Text (name) child rectangles, and prints the
# measured row height, item width, icon size, icon->text gap and left padding.
# No guessed constants: every number below comes from a real BoundingRectangle.

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms

$AE = [System.Windows.Automation.AutomationElement]
$CT = [System.Windows.Automation.ControlType]

function Find-Children($root, $controlType) {
    $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $controlType)
    return $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
}

function Round3($v) { [math]::Round([double]$v, 2) }

function Measure-View($name) {
    Start-Sleep -Milliseconds 1200
    $root = $null
    try { $root = $AE::FromHandle($script:explorerHwnd) } catch { Write-Output "  root err: $_" }
    if (-not $root) { return }

    $items = Find-Children $root $CT::ListItem
    $rects = @()
    $icons = @()
    $texts = @()
    foreach ($it in $items) {
        $r = $it.Current.BoundingRectangle
        if ($r.Width -le 0 -or $r.Height -le 0) { continue }
        $rects += ,$r
        $img = Find-Children $it $CT::Image
        if ($img.Count -gt 0) { $icons += ,$img.Item(0).Current.BoundingRectangle }
        $txt = Find-Children $it $CT::Text
        if ($txt.Count -gt 0) { $texts += ,$txt.Item(0).Current.BoundingRectangle }
    }

    $n = $rects.Count
    Write-Output "=== $name  items=$n ==="
    if ($n -eq 0) { return }

    # Row height: vertical gap between stacked items (details/list). Item height otherwise.
    $ys = $rects | Sort-Object { $_.Y } | ForEach-Object { $_.Y }
    $rowGaps = @()
    for ($i = 1; $i -lt $ys.Count; $i++) { $rowGaps += [math]::Abs($ys[$i] - $ys[$i - 1]) }
    $rowGaps = $rowGaps | Where-Object { $_ -gt 4 }
    $rowH = if ($rowGaps.Count) { Round3 (($rowGaps | Measure-Object -Average).Average) } else { Round3 ($rects[0].Height) }

    # Item width: horizontal gap between side-by-side items (icon views).
    $xs = $rects | Sort-Object { $_.X } | ForEach-Object { $_.X }
    $colGaps = @()
    for ($i = 1; $i -lt $xs.Count; $i++) { $colGaps += [math]::Abs($xs[$i] - $xs[$i - 1]) }
    $colGaps = $colGaps | Where-Object { $_ -gt 4 }
    $itemW = if ($colGaps.Count) { Round3 (($colGaps | Measure-Object -Average).Average) } else { Round3 ($rects[0].Width) }

    $itemH = Round3 (($rects | ForEach-Object { $_.Height } | Measure-Object -Average).Average)
    $leftPad = Round3 (($rects | ForEach-Object { $_.X } | Measure-Object -Minimum).Minimum)

    if ($icons.Count) {
        $iw = Round3 (($icons | ForEach-Object { $_.Width } | Measure-Object -Average).Average)
        $ih = Round3 (($icons | ForEach-Object { $_.Height } | Measure-Object -Average).Average)
        Write-Output "  icon: ${iw} x ${ih} px"
    } else {
        Write-Output "  icon: <no Image element>"
    }

    if ($icons.Count -and $texts.Count) {
        $gaps = @()
        $m = [math]::Min($icons.Count, $texts.Count)
        for ($i = 0; $i -lt $m; $i++) {
            $gap = $texts[$i].X - ($icons[$i].X + $icons[$i].Width)
            if ($gap -gt -40) { $gaps += $gap }
        }
        if ($gaps.Count) { Write-Output "  icon->text gap: $(Round3 (($gaps | Measure-Object -Average).Average)) px" }
    }

    Write-Output "  row_h=$rowH  item_w=$itemW  item_h=$itemH  left_x=$leftPad"
}

# Open the sample folder, like the existing views.ps1 probe.
$shell = New-Object -ComObject Shell.Application
$shell.Open("C:\probe\sample")
Start-Sleep -Seconds 4
$win = $shell.Windows() | Where-Object { $_.LocationURL -like "*probe/sample*" } | Select-Object -First 1
if (-not $win) { throw "Explorer window not found" }
$script:explorerHwnd = [IntPtr]$win.HWND

# ViewMode shortcuts: 1 XLarge, 2 Large, 3 Medium, 4 Small, 5 List, 6 Details, 7 Tiles, 8 Content.
$views = @(
    @("^+1", "xlarge"),
    @("^+2", "large"),
    @("^+3", "medium"),
    @("^+4", "small"),
    @("^+5", "list"),
    @("^+6", "details"),
    @("^+7", "tiles"),
    @("^+8", "content")
)

[System.Windows.Automation.AutomationElement]::FromHandle($script:explorerHwnd) | Out-Null
foreach ($v in $views) {
    [System.Windows.Forms.SendKeys]::SendWait($v[0])
    Measure-View $v[1]
}
Write-Output "metrics done"
