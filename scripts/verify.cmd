@echo off
rem Everything the Windows CI job runs, plus a fresh release binary.
rem
rem   scripts\verify.cmd
rem
rem This wrapper exists because PowerShell's execution policy refuses a `.ps1`
rem from the repository by default. The policy is bypassed for this one process
rem only (the switch is per invocation); nothing on the machine is changed.
setlocal
set "SCRIPT=%~dp0verify.ps1"
powershell -NoProfile -ExecutionPolicy Bypass -File "%SCRIPT%"
exit /b %ERRORLEVEL%
