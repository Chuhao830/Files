# Real Win32 color-dialog interaction for the two Appearance color rows.
# The test uses the shipped GUI: open Settings, activate a color row, change RGB
# through the native dialog, confirm; then cancel the second dialog and verify
# persistence/cancellation. A crash or a missing write fails the job.

$ErrorActionPreference = 'Stop'
$workspace = $env:GITHUB_WORKSPACE
$configDir = 'C:\shot\files\data-color-smoke'
$sampleDir = 'C:\shot\sample'
$logPath = Join-Path $workspace 'color-picker.log'
$failureShot = Join-Path $workspace 'color-picker-failure.png'

New-Item -ItemType Directory -Force -Path $configDir, $sampleDir | Out-Null
@(
  'default_view = "tiles"',
  'explorer_defaults_version = 1',
  'square_corners = true',
  'selection_color = "#00FF00"',
  'tab_active_color = "#00FFFF"'
) | Set-Content (Join-Path $configDir 'settings.toml') -Encoding UTF8

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -Name ColorSmokeNative -Namespace Win32 -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
'@

function Write-Log {
  param([string]$Message)
  $line = "[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss.fff'), $Message
  Add-Content -Path $logPath -Value $line
  Write-Host $line
}

function Save-FailureShot {
  if (Test-Path $failureShot) { return }
  try {
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bitmap = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $bitmap.Save($failureShot, [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose()
    $bitmap.Dispose()
  } catch {
    Write-Log "screenshot failed: $_"
  }
}

function Wait-UiElement {
  param(
    [System.Windows.Automation.AutomationElement]$Root,
    [System.Windows.Automation.Condition]$Condition,
    [int]$TimeoutSeconds = 15
  )
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  while ((Get-Date) -lt $deadline) {
    $element = $Root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $Condition)
    if ($element -and $element.Current.IsEnabled) { return $element }
    Start-Sleep -Milliseconds 250
  }
  return $null
}

function Find-ByName {
  param(
    [System.Windows.Automation.AutomationElement]$Root,
    [string]$Name,
    [int]$TimeoutSeconds = 10
  )
  $condition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::NameProperty, $Name)
  return Wait-UiElement -Root $Root -Condition $condition -TimeoutSeconds $TimeoutSeconds
}

function Click-UiElement {
  param([System.Windows.Automation.AutomationElement]$Element)

  $walker = [System.Windows.Automation.TreeWalker]::RawViewWalker
  $current = $Element
  for ($depth = 0; $current -and $depth -lt 10; $depth++) {
    try {
      $pattern = $current.GetCurrentPattern(
        [System.Windows.Automation.InvokePattern]::Pattern)
      if ($pattern) {
        $pattern.Invoke()
        return
      }
    } catch {}

    $rect = $current.Current.BoundingRectangle
    if ($rect.Width -gt 0 -and $rect.Height -gt 0 -and $current.Current.IsEnabled) {
      $x = [int]($rect.X + ($rect.Width / 2))
      $y = [int]($rect.Y + ($rect.Height / 2))
      [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point($x, $y)
      Start-Sleep -Milliseconds 120
      [Win32.ColorSmokeNative]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
      Start-Sleep -Milliseconds 60
      [Win32.ColorSmokeNative]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
      return
    }
    $current = $walker.GetParent($current)
  }
  throw "No invokable/clickable point found for $($Element.Current.Name)"
}

function Wait-ColorDialog {
  param([int]$ProcessId, [int]$TimeoutSeconds = 20)
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  $classCondition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ClassNameProperty, '#32770')
  while ((Get-Date) -lt $deadline) {
    $dialog = [System.Windows.Automation.AutomationElement]::RootElement.FindFirst(
      [System.Windows.Automation.TreeScope]::Children, $classCondition)
    if ($dialog -and $dialog.Current.ProcessId -eq $ProcessId) {
      $title = $dialog.Current.Name
      Write-Log "color dialog opened: $title"
      return $dialog
    }
    Start-Sleep -Milliseconds 200
  }
  return $null
}

function Wait-DialogGone {
  param([int]$ProcessId, [int]$TimeoutSeconds = 10)
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  $classCondition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ClassNameProperty, '#32770')
  while ((Get-Date) -lt $deadline) {
    $dialog = [System.Windows.Automation.AutomationElement]::RootElement.FindFirst(
      [System.Windows.Automation.TreeScope]::Children, $classCondition)
    if (-not $dialog -or $dialog.Current.ProcessId -ne $ProcessId) { return $true }
    Start-Sleep -Milliseconds 200
  }
  return $false
}

function Assert-SettingsColor {
  param([string]$Name, [string]$Expected)
  Start-Sleep -Milliseconds 900
  $settingsPath = Join-Path $configDir 'settings.toml'
  $text = Get-Content $settingsPath -Raw
  $pattern = '(?m)^\s*' + [regex]::Escape($Name) + '\s*=\s*"' + [regex]::Escape($Expected) + '"'
  if ($text -notmatch $pattern) {
    Copy-Item $settingsPath (Join-Path $workspace 'color-settings-after-failure.toml') -Force
    throw "Expected $Name=$Expected; settings were:`n$text"
  }
  Copy-Item $settingsPath (Join-Path $workspace "color-settings-$Name.toml") -Force
  Write-Log "persisted $Name=$Expected"
}

$process = $null
try {
  Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
  $env:RUSTYFILES_CONFIG_DIR = $configDir
  $process = Start-Process 'C:\shot\files\Files.exe' `
    -ArgumentList '--settings=appearance', $sampleDir -PassThru

  $mainWindow = $null
  for ($attempt = 0; $attempt -lt 30 -and -not $mainWindow; $attempt++) {
    Start-Sleep -Milliseconds 500
    if ($process.HasExited) { throw "Files exited during startup with code $($process.ExitCode)" }
    $mainWindow = Get-Process -Id $process.Id -ErrorAction SilentlyContinue |
      Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
  }
  if (-not $mainWindow) { throw 'Files main window was not found' }

  $hwnd = $mainWindow.MainWindowHandle
  [Win32.ColorSmokeNative]::ShowWindow($hwnd, 9) | Out-Null
  [Win32.ColorSmokeNative]::SetForegroundWindow($hwnd) | Out-Null
  Start-Sleep -Seconds 3

  $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
  $labelCondition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::NameProperty, 'Selected item color')

  $colorRow = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $labelCondition)
  if (-not $colorRow) {
    Write-Log 'color row not initially visible; opening Appearance navigation'
    $appearance = Find-ByName -Root $root -Name 'Appearance' -TimeoutSeconds 8
    if ($appearance) { Click-UiElement $appearance }
    Start-Sleep -Seconds 2

    for ($page = 0; $page -lt 12 -and -not $colorRow; $page++) {
      $colorRow = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $labelCondition)
      if ($colorRow) { break }
      [System.Windows.Forms.SendKeys]::SendWait('{PGDN}')
      Start-Sleep -Milliseconds 500
    }
  }
  if (-not $colorRow) {
    Save-FailureShot
    throw 'Selected item color row was not found after Appearance navigation/scroll'
  }

  Write-Log 'clicking Selected item color'
  Click-UiElement $colorRow
  $dialog = Wait-ColorDialog -ProcessId $process.Id
  if (-not $dialog) {
    Save-FailureShot
    throw 'native color dialog did not open for Selected item color'
  }
  [Win32.ColorSmokeNative]::SetForegroundWindow($dialog.Current.NativeWindowHandle) | Out-Null
  Start-Sleep -Milliseconds 500
  [System.Windows.Forms.SendKeys]::SendWait('%r')
  Start-Sleep -Milliseconds 150
  [System.Windows.Forms.SendKeys]::SendWait('10')
  [System.Windows.Forms.SendKeys]::SendWait('%g')
  Start-Sleep -Milliseconds 150
  [System.Windows.Forms.SendKeys]::SendWait('20')
  [System.Windows.Forms.SendKeys]::SendWait('%b')
  Start-Sleep -Milliseconds 150
  [System.Windows.Forms.SendKeys]::SendWait('30')
  Start-Sleep -Milliseconds 200
  [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')

  if (-not (Wait-DialogGone -ProcessId $process.Id)) {
    Save-FailureShot
    throw 'color dialog did not close after confirming RGB 10,20,30'
  }
  Start-Sleep -Seconds 1
  if ($process.HasExited) { throw "Files exited after color confirmation with code $($process.ExitCode)" }
  Assert-SettingsColor -Name 'selection_color' -Expected '#0A141E'

  Write-Log 'clicking Active tab color and cancelling'
  $tabLabel = Find-ByName -Root $root -Name 'Active tab color' -TimeoutSeconds 10
  if (-not $tabLabel) {
    for ($page = 0; $page -lt 12 -and -not $tabLabel; $page++) {
      [System.Windows.Forms.SendKeys]::SendWait('{PGUP}')
      Start-Sleep -Milliseconds 400
      $tabLabel = Find-ByName -Root $root -Name 'Active tab color' -TimeoutSeconds 2
    }
  }
  if (-not $tabLabel) { throw 'Active tab color row was not found' }
  Click-UiElement $tabLabel
  $cancelDialog = Wait-ColorDialog -ProcessId $process.Id
  if (-not $cancelDialog) { throw 'native color dialog did not open for Active tab color' }
  $cancelButton = Find-ByName -Root $cancelDialog -Name 'Cancel' -TimeoutSeconds 5
  if ($cancelButton) {
    Click-UiElement $cancelButton
  } else {
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
  }
  if (-not (Wait-DialogGone -ProcessId $process.Id)) { throw 'color dialog did not close after Cancel' }
  Start-Sleep -Seconds 1
  if ($process.HasExited) { throw "Files exited after color cancellation with code $($process.ExitCode)" }
  Assert-SettingsColor -Name 'tab_active_color' -Expected '#00FFFF'

  Write-Log 'PASS: color confirm/cancel/persist/no-crash'
} catch {
  Save-FailureShot
  Write-Log "FAIL: $_"
  if ($process -and -not $process.HasExited) {
    $logPath = Join-Path $configDir 'files.log'
    if (Test-Path $logPath) {
      Copy-Item $logPath (Join-Path $workspace 'color-picker-files.log') -Force
      Get-Content $logPath -Tail 160 | ForEach-Object { Write-Host $_ }
    }
  }
  throw
} finally {
  if ($process -and -not $process.HasExited) {
    Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
  }
}
