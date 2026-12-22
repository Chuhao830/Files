# Extract how the real File Explorer handles filenames, off a live window on the Windows runner.
# 1) Per view: list each ListItem's UIA Name (logical name the shell exposes) and its rectangle.
# 2) Rename: select the first item, F2 into inline edit, read the edit box rectangle, its current
#    value, and the selection range (base name selected, extension left out). Screenshot the state.
# Every number comes from a real BoundingRectangle / TextPattern; nothing is guessed.

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

$AE = [System.Windows.Automation.AutomationElement]
$CT = [System.Windows.Automation.ControlType]

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class FWin {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
}
"@

function Shot($name) {
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $bmp.Save("$env:GITHUB_WORKSPACE\$name")
    $g.Dispose(); $bmp.Dispose()
}

function Find-Children($root, $controlType) {
    $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $controlType)
    return $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
}

# A long-name file, to observe any truncation per view.
$longName = "2026-12-22 13H59_补充说明_最终版_请勿删除备份文件_副本.step"
if (-not (Test-Path "C:\probe\sample\$longName")) {
    New-Item -ItemType File "C:\probe\sample\$longName" | Out-Null
}

$shell = New-Object -ComObject Shell.Application
$shell.Open("C:\probe\sample")
Start-Sleep -Seconds 4
$win = $shell.Windows() | Where-Object { $_.LocationURL -like "*probe/sample*" } | Select-Object -First 1
if (-not $win) { throw "Explorer window not found" }
$hwnd = [IntPtr]$win.HWND
[FWin]::ShowWindow($hwnd, 3) | Out-Null
Start-Sleep -Milliseconds 800
[FWin]::SetForegroundWindow($hwnd) | Out-Null
Start-Sleep -Milliseconds 800
$root = $AE::FromHandle($hwnd)

# --- 1) Display names per view ---
$views = @(
    @("^+3", "medium"),
    @("^+4", "small"),
    @("^+5", "list"),
    @("^+6", "details"),
    @("^+7", "tiles"),
    @("^+8", "content")
)
foreach ($v in $views) {
    [FWin]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Milliseconds 500
    [System.Windows.Forms.SendKeys]::SendWait($v[0])
    Start-Sleep -Milliseconds 1200
    $items = Find-Children $root $CT::ListItem
    Write-Output "=== names [$($v[1]))] items=$($items.Count) ==="
    foreach ($it in $items) {
        $r = $it.Current.BoundingRectangle
        $nm = $it.Current.Name
        Write-Output ("  name='{0}'  x={1} y={2} w={3} h={4}" -f $nm, [math]::Round($r.X,1), [math]::Round($r.Y,1), [math]::Round($r.Width,1), [math]::Round($r.Height,1))
    }
    Shot "explorer_filename_$($v[1]).png"
}

# --- 2) Rename inline edit ---
# Back to medium, focus the first item via UIA, open inline rename with F2.
[System.Windows.Forms.SendKeys]::SendWait("^+3")
Start-Sleep -Milliseconds 1200
[FWin]::SetForegroundWindow($hwnd) | Out-Null
Start-Sleep -Milliseconds 500
$first = Find-Children $root $CT::ListItem
if ($first.Count -gt 0) {
    $first.Item(0).SetFocus()
    Start-Sleep -Milliseconds 400
    [System.Windows.Forms.SendKeys]::SendWait("{F2}")
    Start-Sleep -Milliseconds 1000
}

$edit = $null
# The inline rename box surfaces as an Edit; list every Edit/Document candidate rectangle.
foreach ($t in @($CT::Edit, $CT::Document)) {
    $cands = Find-Children $root $t
    Write-Output "  $t candidates: $($cands.Count)"
    foreach ($c in $cands) {
        $cr = $c.Current.BoundingRectangle
        Write-Output ("    cand: x={0} y={1} w={2} h={3}" -f [math]::Round($cr.X,1), [math]::Round($cr.Y,1), [math]::Round($cr.Width,1), [math]::Round($cr.Height,1))
        if (-not $edit -and $cr.Width -gt 30 -and $cr.Height -gt 10) { $edit = $c }
    }
}

if ($edit) {
    $r = $edit.Current.BoundingRectangle
    Write-Output "=== rename box ==="
    Write-Output ("  rect: x={0} y={1} w={2} h={3}" -f [math]::Round($r.X,1), [math]::Round($r.Y,1), [math]::Round($r.Width,1), [math]::Round($r.Height,1))

    # Current value
    try {
        $vp = $edit.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
        Write-Output ("  value: '{0}'" -f $vp.Current.Value)
    } catch { Write-Output "  value: <ValuePattern unavailable>" }

    # Selection range: what is highlighted on open.
    try {
        $tp = $edit.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
        $sels = $tp.GetSelection()
        Write-Output "  selection ranges: $($sels.Count)"
        foreach ($s in $sels) {
            $selText = $s.GetText(300)
            Write-Output ("    selected: '{0}'" -f $selText)
        }
    } catch { Write-Output "  selection: <TextPattern unavailable>" }

    Shot "explorer_filename_rename.png"
} else {
    Write-Output "  rename box: <no Edit/Document candidate over 30x10>"
    Shot "explorer_filename_rename.png"
}

# Cancel the rename, leave Explorer as-is.
[System.Windows.Forms.SendKeys]::SendWait("{ESC}")
Start-Sleep -Milliseconds 300
Write-Output "filename probe done"
