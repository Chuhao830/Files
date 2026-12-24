# CI smoke test for the STA-thread Win32 color dialog.
#
# FILES_COLOR_PICKER_SMOKE makes the shipped binary open the same native dialog
# and async Settings writer used by the Appearance color rows. The script sends
# real RGB input and Enter for confirmation, and real Cancel for cancellation.

$ErrorActionPreference = 'Stop'
$workspace = $env:GITHUB_WORKSPACE
$configRoot = 'C:\shot\files'
$logPath = Join-Path $workspace 'color-picker.log'
$failureShot = Join-Path $workspace 'color-picker-failure.png'

Set-Content -Path $logPath -Value "color picker smoke $(Get-Date -Format o)" -Encoding UTF8

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -Name ColorSmokeNative -Namespace Win32 -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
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

function Wait-ColorDialog {
  param([int]$ProcessId, [int]$TimeoutSeconds = 25)
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  $classCondition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ClassNameProperty, '#32770')
  while ((Get-Date) -lt $deadline) {
    $dialog = [System.Windows.Automation.AutomationElement]::RootElement.FindFirst(
      [System.Windows.Automation.TreeScope]::Children, $classCondition)
    if ($dialog -and $dialog.Current.ProcessId -eq $ProcessId) {
      Write-Log "dialog opened: $($dialog.Current.Name)"
      return $dialog
    }
    if ($process.HasExited) {
      throw "Files exited before the color dialog opened (code $($process.ExitCode))"
    }
    Start-Sleep -Milliseconds 250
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

function Set-RgbValues {
  param(
    [System.Windows.Automation.AutomationElement]$Dialog,
    [int[]]$Values
  )
  $editCondition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
    [System.Windows.Automation.ControlType]::Edit)
  $edits = $Dialog.FindAll([System.Windows.Automation.TreeScope]::Descendants, $editCondition)
  $byId = @{}
  $diagnostic = @()
  foreach ($edit in $edits) {
    $id = $edit.Current.AutomationId
    $name = $edit.Current.Name
    $value = ''
    try {
      $pattern = $edit.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
      $value = $pattern.Current.Value
    } catch {}
    $diagnostic += "id='$id' name='$name' value='$value'"
    if ($id -in @('701', '702', '703')) { $byId[$id] = $edit }
  }

  # The classic color dialog also exposes HSL fields. Prefer the stable Win32
  # RGB control IDs; fall back to accessible names for localized runners.
  if ($byId.Count -lt 3) {
    foreach ($edit in $edits) {
      $label = $edit.Current.Name
      if ($label -match 'Red|红') { $byId['701'] = $edit }
      elseif ($label -match 'Green|绿') { $byId['702'] = $edit }
      elseif ($label -match 'Blue|蓝') { $byId['703'] = $edit }
    }
  }

  if ($byId.Count -lt 3) {
    throw "could not find RGB edits (found $($edits.Count)): $($diagnostic -join '; ')"
  }

  foreach ($pair in @(@('701', $Values[0]), @('702', $Values[1]), @('703', $Values[2]))) {
    $edit = $byId[$pair[0]]
    $pattern = $edit.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
    $pattern.SetValue([string]$pair[1])
    Write-Log "set RGB $($pair[0])=$($pair[1])"
  }
}

function Invoke-ColorDialogButton {
  param(
    [System.Windows.Automation.AutomationElement]$Dialog,
    [string]$Name
  )
  $condition = New-Object System.Windows.Automation.AndCondition(
    (New-Object System.Windows.Automation.PropertyCondition(
      [System.Windows.Automation.AutomationElement]::NameProperty, $Name)),
    (New-Object System.Windows.Automation.PropertyCondition(
      [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
      [System.Windows.Automation.ControlType]::Button)))
  $button = $Dialog.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
  if (-not $button) { return $false }
  $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
  return $true
}

function Initialize-Config {
  param([string]$Name)
  $dir = Join-Path $configRoot "data-color-$Name"
  Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force -Path $dir | Out-Null
  @(
    'default_view = "tiles"',
    'explorer_defaults_version = 1',
    'square_corners = true',
    'selection_color = "#00FF00"',
    'tab_active_color = "#00FFFF"'
  ) | Set-Content (Join-Path $dir 'settings.toml') -Encoding UTF8
  return $dir
}

function Assert-Color {
  param([string]$ConfigDir, [string]$Key, [string]$Expected, [string]$ArtifactName)
  $settingsPath = Join-Path $ConfigDir 'settings.toml'
  $deadline = (Get-Date).AddSeconds(8)
  $pattern = '(?m)^\s*' + [regex]::Escape($Key) + '\s*=\s*"' + [regex]::Escape($Expected) + '"'
  while ((Get-Date) -lt $deadline) {
    $text = Get-Content $settingsPath -Raw
    if ($text -match $pattern) {
      Copy-Item $settingsPath (Join-Path $workspace "$ArtifactName.toml") -Force
      Write-Log "PASS persisted $Key=$Expected"
      return
    }
    Start-Sleep -Milliseconds 250
  }
  Copy-Item $settingsPath (Join-Path $workspace "$ArtifactName.failure.toml") -Force
  throw "expected $Key=$Expected; actual settings:`n$text"
}

function Stop-Files {
  param([System.Diagnostics.Process]$Process)
  if ($Process -and -not $Process.HasExited) {
    Stop-Process -Id $Process.Id -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1
  }
}

$process = $null
try {
  # Confirm path: real RGB entry and Enter.
  $config = Initialize-Config 'confirm'
  Get-Process Files -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1

  $env:RUSTYFILES_CONFIG_DIR = $config
  $env:FILES_COLOR_PICKER_SMOKE = 'selection'
  $process = Start-Process 'C:\shot\files\Files.exe' -PassThru
  $dialog = Wait-ColorDialog -ProcessId $process.Id
  if (-not $dialog) {
    Save-FailureShot
    throw 'native color dialog did not open for confirmation'
  }

  [Win32.ColorSmokeNative]::SetForegroundWindow($dialog.Current.NativeWindowHandle) | Out-Null
  Start-Sleep -Milliseconds 300
  Set-RgbValues -Dialog $dialog -Values @(10, 20, 30)
  Start-Sleep -Milliseconds 300
  if (-not (Invoke-ColorDialogButton -Dialog $dialog -Name 'OK')) {
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
  }

  if (-not (Wait-DialogGone -ProcessId $process.Id)) { throw 'color dialog did not close after Enter' }
  Start-Sleep -Seconds 1
  if ($process.HasExited) { throw "Files crashed/exited after confirmation (code $($process.ExitCode))" }
  Assert-Color -ConfigDir $config -Key 'selection_color' -Expected '#0A141E' `
    -ArtifactName 'color-settings-confirm'
  Stop-Files $process

  # Cancel path: real Cancel button (Esc fallback), original value must remain.
  $config = Initialize-Config 'cancel'
  Start-Sleep -Seconds 1
  $env:RUSTYFILES_CONFIG_DIR = $config
  $env:FILES_COLOR_PICKER_SMOKE = 'tab'
  $process = Start-Process 'C:\shot\files\Files.exe' -PassThru
  $dialog = Wait-ColorDialog -ProcessId $process.Id
  if (-not $dialog) {
    Save-FailureShot
    throw 'native color dialog did not open for cancellation'
  }

  $cancelCondition = New-Object System.Windows.Automation.AndCondition(
    (New-Object System.Windows.Automation.PropertyCondition(
      [System.Windows.Automation.AutomationElement]::NameProperty, 'Cancel')),
    (New-Object System.Windows.Automation.PropertyCondition(
      [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
      [System.Windows.Automation.ControlType]::Button)))
  $cancelButton = $dialog.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cancelCondition)
  if ($cancelButton) {
    $pattern = $cancelButton.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $pattern.Invoke()
  } else {
    [Win32.ColorSmokeNative]::SetForegroundWindow($dialog.Current.NativeWindowHandle) | Out-Null
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
  }

  if (-not (Wait-DialogGone -ProcessId $process.Id)) { throw 'color dialog did not close after Cancel' }
  Start-Sleep -Seconds 1
  if ($process.HasExited) { throw "Files crashed/exited after Cancel (code $($process.ExitCode))" }
  Assert-Color -ConfigDir $config -Key 'tab_active_color' -Expected '#00FFFF' `
    -ArtifactName 'color-settings-cancel'
  Stop-Files $process

  Write-Log 'PASS: native confirm/cancel, persistence, and process survival'
} catch {
  Save-FailureShot
  Write-Log "FAIL: $_"
  if ($process -and -not $process.HasExited) {
    $logFile = Join-Path $env:RUSTYFILES_CONFIG_DIR 'files.log'
    if (Test-Path $logFile) {
      Copy-Item $logFile (Join-Path $workspace 'color-picker-files.log') -Force
      Get-Content $logFile -Tail 180 | ForEach-Object { Write-Host $_ }
    }
  }
  throw
} finally {
  Remove-Item Env:\FILES_COLOR_PICKER_SMOKE -ErrorAction SilentlyContinue
  Stop-Files $process
}
