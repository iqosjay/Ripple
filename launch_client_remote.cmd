@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "RIPPLE_DEMO_USER=%~1"
powershell.exe -NoLogo -NoProfile -File "%~dp0tools\launch_demo.ps1" -Mode remote
set "result=%ERRORLEVEL%"
if not "%result%"=="0" if not defined RIPPLE_DEMO_ALLOW_PIPE pause
exit /b %result%
