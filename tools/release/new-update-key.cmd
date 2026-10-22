@echo off
rem Astra Zip - crea la clave que firma las actualizaciones (solo en este PC).
cd /d "%~dp0..\.."
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0new-update-key.ps1" %*
pause
