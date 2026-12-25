@echo off
setlocal EnableExtensions DisableDelayedExpansion
call "%~dp0launch_client_remote.cmd" email
exit /b %ERRORLEVEL%
