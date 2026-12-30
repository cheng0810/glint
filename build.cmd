@echo off
setlocal
set "TASK=%~1"
if "%TASK%"=="" set "TASK=build"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0build.ps1" -Task "%TASK%" %2
exit /b %errorlevel%
