# Removes the portable data folder even when an external host (Office, CAD, a file dialog
# host) has loaded files_dialog.dll from it. The main Files process exiting does not unload
# a COM DLL from another application.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File .\clean-portable-data.ps1
#   powershell -ExecutionPolicy Bypass -File .\clean-portable-data.ps1 -CloseLockingProcesses
#   powershell -ExecutionPolicy Bypass -File .\clean-portable-data.ps1 -Force -CloseLockingProcesses
#
# -CloseLockingProcesses closes processes found holding files in the data folder.
# -Force skips the final delete confirmation (it does NOT close applications).
# -ScheduleReboot marks the remaining files and folders for deletion at the next restart.
# Without -ScheduleReboot the script leaves the folder and prints what is still open.

[CmdletBinding(DefaultParameterSetName = 'Clean')]
param(
    [Parameter(ParameterSetName = 'Clean', Position = 0)]
    [string]$DataPath,

    [Parameter(ParameterSetName = 'Clean')]
    [switch]$CloseLockingProcesses,

    [Parameter(ParameterSetName = 'Clean')]
    [switch]$ScheduleReboot,

    [Parameter(ParameterSetName = 'Clean')]
    [switch]$Force,

    [Parameter(ParameterSetName = 'Clean')]
    [switch]$NoPrompt
)

$ErrorActionPreference = "Stop"
$script:LastDeleteError = $null

function Resolve-DataPath {
    param([string]$Requested)

    if ($Requested) {
        $resolved = Resolve-Path -LiteralPath $Requested -ErrorAction Stop
        return (Get-Item -LiteralPath $resolved.Path -Force).FullName
    }

    $candidates = @(
        (Join-Path $PSScriptRoot "data"),
        (Join-Path $PSScriptRoot "..\data"),
        (Join-Path $PSScriptRoot "..\..\data")
    )
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Container) {
            return (Get-Item -LiteralPath $candidate -Force).FullName
        }
    }

    throw "Could not find the portable data folder. Pass -DataPath explicitly."
}

function Assert-SafeDataPath {
    param([string]$Path)

    $full = [System.IO.Path]::GetFullPath($Path).TrimEnd([System.IO.Path]::DirectorySeparatorChar, [System.IO.Path]::AltDirectorySeparatorChar)
    $leaf = Split-Path -LiteralPath $full -Leaf
    if ($leaf -ne "data") {
        throw "Refusing to delete '$full': this script only removes a folder named 'data'."
    }

    $root = [System.IO.Path]::GetPathRoot($full).TrimEnd([System.IO.Path]::DirectorySeparatorChar, [System.IO.Path]::AltDirectorySeparatorChar)
    $parent = (Split-Path -LiteralPath $full -Parent).TrimEnd([System.IO.Path]::DirectorySeparatorChar, [System.IO.Path]::AltDirectorySeparatorChar)
    if ([string]::IsNullOrWhiteSpace($parent) -or $parent -eq $root) {
        throw "Refusing to delete a drive root or a top-level system folder: '$full'."
    }
    return $full
}

function Get-DataFiles {
    param([string]$Path)

    # Enumerate through .NET so the cleanup does not depend on the FileSystem
    # provider's dynamic -File parameter set.
    return @([System.IO.Directory]::EnumerateFiles(
        $Path,
        '*',
        [System.IO.SearchOption]::AllDirectories
    ))
}

function Get-RestartManagerLockers {
    param(
        [string]$Path,
        [string[]]$Files
    )

    if ($Files.Count -eq 0) { return @() }

    if (-not ("FilesClean.RestartManager" -as [type])) {
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

namespace FilesClean {
    [StructLayout(LayoutKind.Sequential)]
    public struct FILETIME {
        public int dwLowDateTime;
        public int dwHighDateTime;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct RM_UNIQUE_PROCESS {
        public int dwProcessId;
        public FILETIME ProcessStartTime;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct RM_PROCESS_INFO {
        public RM_UNIQUE_PROCESS Process;

        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)]
        public string strAppName;

        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)]
        public string strServiceShortName;

        public int ApplicationType;
        public uint AppStatus;
        public uint TSSessionId;

        [MarshalAs(UnmanagedType.Bool)]
        public bool bRestartable;
    }

    public static class RestartManager {
        [DllImport("rstrtmgr.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        public static extern int RmStartSession(out uint pSessionHandle, int dwSessionFlags, string strSessionKey);

        [DllImport("rstrtmgr.dll")]
        public static extern int RmEndSession(uint dwSessionHandle);

        [DllImport("rstrtmgr.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        public static extern int RmRegisterResources(
            uint dwSessionHandle,
            uint nFiles,
            string[] rgsFilenames,
            uint nApplications,
            IntPtr rgApplications,
            uint nServices,
            string[] rgsServiceNames);

        [DllImport("rstrtmgr.dll")]
        public static extern int RmGetList(
            uint dwSessionHandle,
            out uint pnProcInfoNeeded,
            ref uint pnProcInfo,
            [Out] RM_PROCESS_INFO[] rgAffectedApps,
            ref uint lpdwRebootReasons);
    }
}
"@
    }

    $handle = [uint32]0
    $key = [Guid]::NewGuid().ToString()
    $started = $false
    try {
        $hr = [FilesClean.RestartManager]::RmStartSession([ref]$handle, 0, $key)
        if ($hr -ne 0) {
            Write-Warning "Restart Manager could not start (0x$($hr.ToString("X8"))); falling back to loaded-module detection."
            return Get-ModuleLockers -Path $Path
        }
        $started = $true

        $hr = [FilesClean.RestartManager]::RmRegisterResources($handle, [uint32]$Files.Count, $Files, 0, [IntPtr]::Zero, 0, $null)
        if ($hr -ne 0) {
            Write-Warning "Restart Manager could not register data files (0x$($hr.ToString("X8")))."
            return @()
        }

        $needed = [uint32]0
        $count = [uint32]0
        $reasons = [uint32]0
        $hr = [FilesClean.RestartManager]::RmGetList($handle, [ref]$needed, [ref]$count, $null, [ref]$reasons)
        if ($hr -eq 234) {
            $count = $needed
            $info = New-Object "FilesClean.RM_PROCESS_INFO[]" ([int]$count)
            $hr = [FilesClean.RestartManager]::RmGetList($handle, [ref]$needed, [ref]$count, $info, [ref]$reasons)
        }

        if ($hr -ne 0) {
            Write-Warning "Restart Manager could not list locking processes (0x$($hr.ToString("X8")))."
            return @()
        }

        $result = @()
        for ($i = 0; $i -lt $count; $i++) {
            $item = $info[$i]
            $name = if ([string]::IsNullOrWhiteSpace($item.strAppName)) {
                "PID $($item.Process.dwProcessId)"
            } else {
                $item.strAppName
            }
            $result += [pscustomobject]@{
                Id = [int]$item.Process.dwProcessId
                Name = [string]$name
                Service = [string]$item.strServiceShortName
            }
        }
        return ($result | Sort-Object Id -Unique)
    }
    finally {
        if ($started) { [void][FilesClean.RestartManager]::RmEndSession($handle) }
    }
}

function Get-ModuleLockers {
    param([string]$Path)

    $prefix = $Path.TrimEnd('\') + '\'
    $result = @()
    foreach ($proc in Get-Process -ErrorAction SilentlyContinue) {
        try {
            foreach ($module in $proc.Modules) {
                if ($module.FileName -like "$prefix*") {
                    $result += [pscustomobject]@{
                        Id = $proc.Id
                        Name = $proc.ProcessName
                        Service = ""
                    }
                    break
                }
            }
        }
        catch {
            # A process of another bitness or a protected process cannot be inspected.
        }
    }
    return ($result | Sort-Object Id -Unique)
}

function Stop-LockingProcesses {
    param([array]$Lockers)

    $ids = @($Lockers | Select-Object -ExpandProperty Id -Unique)
    foreach ($id in $ids) {
        $proc = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($null -eq $proc) { continue }
        Write-Host "Closing $($proc.ProcessName) (PID $id)..."
        & taskkill.exe /PID $id /T /F
        if ($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne 128) {
            Write-Warning "taskkill could not close PID $id (exit code $LASTEXITCODE)."
        }
    }

    foreach ($id in $ids) {
        $proc = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($null -ne $proc) {
            [void]$proc.WaitForExit(10000)
        }
    }
}

function Remove-DataWithRetries {
    param([string]$Path)

    for ($attempt = 1; $attempt -le 20; $attempt++) {
        try {
            Remove-Item -LiteralPath $Path -Recurse -Force -ErrorAction Stop
            $script:LastDeleteError = $null
            return $true
        }
        catch {
            $script:LastDeleteError = $_
            if ($attempt -lt 20) {
                Start-Sleep -Milliseconds 500
            }
        }
    }
    return $false
}

function Register-DeleteAtReboot {
    param([string]$Path)

    if (-not ("FilesClean.PendingDelete" -as [type])) {
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

namespace FilesClean {
    public static class PendingDelete {
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        public static extern bool MoveFileEx(string lpExistingFileName, IntPtr lpNewFileName, int dwFlags);
    }
}
"@
    }

    $depth = {
        param([string]$FullName)
        ($FullName.TrimEnd('\') -split '\\').Count
    }

    $files = @(Get-DataFiles -Path $Path | Sort-Object @{ Expression = $depth; Descending = $true })
    $directories = @(
        [System.IO.Directory]::EnumerateDirectories(
            $Path,
            '*',
            [System.IO.SearchOption]::AllDirectories
        ) | Sort-Object @{ Expression = $depth; Descending = $true }
    )
    $targets = @($files) + @($directories) + @($Path)
    $failed = @()

    foreach ($target in $targets) {
        $ok = [FilesClean.PendingDelete]::MoveFileEx($target, [IntPtr]::Zero, 4)
        if (-not $ok) {
            $failed += [pscustomobject]@{
                Path = $target
                Error = [System.ComponentModel.Win32Exception]::new([System.Runtime.InteropServices.Marshal]::GetLastWin32Error()).Message
            }
        }
    }

    return [pscustomobject]@{
        Scheduled = ($failed.Count -eq 0)
        Failed = $failed
    }
}

$DataPath = Resolve-DataPath -Requested $DataPath
$DataPath = Assert-SafeDataPath -Path $DataPath

if (-not $Force) {
    Write-Host "This permanently deletes all Files settings, history, caches and dialog copies in:" -ForegroundColor Yellow
    Write-Host "  $DataPath" -ForegroundColor Yellow
    $answer = Read-Host "Type DELETE to continue"
    if ($answer -ne "DELETE") {
        Write-Host "Cancelled."
        exit 2
    }
}

Write-Host "Checking files that may be open in other applications..."
$lockers = @(Get-RestartManagerLockers -Path $DataPath -Files @(Get-DataFiles -Path $DataPath))
if ($lockers.Count -gt 0) {
    Write-Host ""
    Write-Host "The following processes are using Files data:" -ForegroundColor Yellow
    $lockers | Format-Table Id, Name, Service -AutoSize | Out-Host

    if ($CloseLockingProcesses) {
        try {
            Stop-LockingProcesses -Lockers $lockers
            Start-Sleep -Seconds 1
        }
        catch {
            Write-Warning "Could not close one or more processes: $($_.Exception.Message)"
        }
    }
    elseif (-not $NoPrompt) {
        $answer = Read-Host "Close these processes now? Unsaved work may be lost. [y/N]"
        if ($answer -match '^(y|yes)$') {
            try {
                Stop-LockingProcesses -Lockers $lockers
                Start-Sleep -Seconds 1
            }
            catch {
                Write-Warning "Could not close one or more processes: $($_.Exception.Message)"
            }
        }
    }
}

Write-Host "Deleting data folder..."
if (Remove-DataWithRetries -Path $DataPath) {
    Write-Host "Deleted: $DataPath" -ForegroundColor Green
    exit 0
}

$errorMessage = if ($script:LastDeleteError) { $script:LastDeleteError.Exception.Message } else { "Unknown error." }
Write-Warning "Could not delete '$DataPath': $errorMessage"

$remaining = @(Get-RestartManagerLockers -Path $DataPath -Files @(Get-DataFiles -Path $DataPath))
if ($remaining.Count -gt 0) {
    Write-Host "Still open by:" -ForegroundColor Yellow
    $remaining | Format-Table Id, Name, Service -AutoSize | Out-Host
    Write-Host "Close the listed applications (or restart Windows), then run this script again."
}

if ($ScheduleReboot) {
    Write-Host "Scheduling the remaining files and folders for deletion at the next restart..."
    $result = Register-DeleteAtReboot -Path $DataPath
    if ($result.Scheduled) {
        Write-Host "Scheduled for deletion at the next Windows restart." -ForegroundColor Green
        exit 0
    }

    Write-Warning "Some paths could not be scheduled for deletion:"
    $result.Failed | Format-Table Path, Error -AutoSize | Out-Host
    exit 1
}

exit 1
