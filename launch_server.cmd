@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "server=%~dp0target\release\ripple-server.exe"
if not exist "%server%" set "server=%~dp0Builds\Windows\ripple-server.exe"
if not exist "%server%" (
  echo Build the server first with cargo build --locked --release -p ripple-server
  exit /b 1
)
if not defined RIPPLE_BIND set "RIPPLE_BIND=127.0.0.1:7444"
if not defined RIPPLE_TLS_CERT goto setup
if not defined RIPPLE_TLS_KEY goto setup
"%server%" --email --bind "%RIPPLE_BIND%" --cert "%RIPPLE_TLS_CERT%" --key "%RIPPLE_TLS_KEY%"
exit /b %ERRORLEVEL%

:setup
echo Set RIPPLE_TLS_CERT, RIPPLE_TLS_KEY and the email environment described in Docs\Email.md.
exit /b 1
