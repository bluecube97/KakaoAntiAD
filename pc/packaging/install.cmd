@echo off
rem KakaoAntiAD install (no administrator rights needed). Runs install.ps1 next to this file.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
echo.
pause
