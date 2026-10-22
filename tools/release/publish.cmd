@echo off
rem Astra Zip - compila, firma y publica una versión nueva.
cd /d "%~dp0..\.."
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0publish.ps1" %*
pause
