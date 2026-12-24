@echo off
setlocal
set "SCRIPT=%~dp0clean-portable-data.ps1"
if not exist "%SCRIPT%" (
  echo clean-portable-data.ps1 was not found next to this command.
  pause
  exit /b 1
)

powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%SCRIPT%" %*
set "CODE=%ERRORLEVEL%"

if "%~1"=="" pause
exit /b %CODE%
