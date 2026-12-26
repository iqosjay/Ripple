@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "client=%~dp0target\release\ripple-email.exe"
if not exist "%client%" set "client=%~dp0Builds\Windows\ripple-email.exe"
if not exist "%client%" (
  echo Build ripple-email first with cargo build --locked --release -p ripple-cli --bin ripple-email
  exit /b 1
)
"%client%"
exit /b %ERRORLEVEL%
