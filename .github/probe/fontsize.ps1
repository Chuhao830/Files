# Measure the real File Explorer font size off a live window on the Windows runner.
# For each view mode, walks the ListItem / Text elements and tries to read the UIA TextPattern
# FontSize attribute; when TextPattern is unavailable (Explorer self-draws the list), it records
# the Text element rectangle height as a fallback cross-check. No guessed px: values come from UIA.

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms

$AE = [System.Windows.Automation.AutomationElement]
$CT = [System.Windows.Automation.ControlType]
$TP = [System.Windows.Automation.Text.TextPattern]

function Find-Children($root, $ct) {
    $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $ct)
    return $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
}

function Try-FontSize($el) {
    try {
        $tp = $el.GetCurrentPattern($TP::Pattern)
        if (-not $tp) { return $null }
        $rng = $tp.DocumentRange
        if (-not $rng) { return $null }
        $v = $rng.GetAttributeValue($TP::FontSizeAttribute)
        if ($v -is [double] -or $v -is [single]) { return [double]$v }
        return $null
    } catch { return $null }
}

function Measure-Font($name) {
    Start-Sleep -Milliseconds 1200
    $root = $null
    try { $root = $AE::FromHandle($script:hwnd) } catch { Write-Output "  root err: $_" }
    if (-not $root) { return }

    $items = Find-Children $root $CT::ListItem
    $sizes = @(); $theights = @(); $textW = @()
    foreach ($it in $items) {
        $fs = Try-FontSize $it
        if ($null -ne $fs) { $sizes += $fs }
        $txts = Find-Children $it $CT::Text
        foreach ($t in $txts) {
            $r = $t.Current.BoundingRectangle
            if ($r.Height -gt 0) { $theights += $r.Height; $textW += $r.Width }
        }
        if ($txts.Count -gt 0) {
            $fs2 = Try-FontSize $txts.Item(0)
            if ($null -ne $fs2) { $sizes += $fs2 }
        }
    }

    Write-Output "=== $name  items=$($items.Count) ==="
    if ($sizes.Count) {
        $avg = [math]::Round(($sizes | Measure-Object -Average).Average, 2)
        $min = ($sizes | Measure-Object -Minimum).Minimum
        $max = ($sizes | Measure-Object -Maximum).Maximum
        Write-Output "  FontSize avg=$avg min=$min max=$max"
    } else {
        Write-Output "  FontSize: <TextPattern unavailable>"
    }
    if ($theights.Count) {
        $ha = [math]::Round(($theights | Measure-Object -Average).Average, 2)
        $wa = [math]::Round(($textW | Measure-Object -Average).Average, 2)
        Write-Output "  text rect h avg=$ha  w avg=$wa"
    }
}

$shell = New-Object -ComObject Shell.Application
$shell.Open("C:\probe\sample")
Start-Sleep -Seconds 4
$win = $shell.Windows() | Where-Object { $_.LocationURL -like "*probe/sample*" } | Select-Object -First 1
if (-not $win) { throw "Explorer window not found" }
$script:hwnd = [IntPtr]$win.HWND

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

[System.Windows.Automation.AutomationElement]::FromHandle($script:hwnd) | Out-Null
foreach ($v in $views) {
    [System.Windows.Forms.SendKeys]::SendWait($v[0])
    Measure-Font $v[1]
}
Write-Output "fontsize done"
