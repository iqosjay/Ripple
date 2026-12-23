@echo off
setlocal EnableExtensions DisableDelayedExpansion
powershell.exe -NoLogo -NoProfile -File "%~dp0tools\launch_demo.ps1" -Mode server
set "result=%ERRORLEVEL%"
if not "%result%"=="0" if not defined RIPPLE_DEMO_ALLOW_PIPE pause
exit /b %result%
