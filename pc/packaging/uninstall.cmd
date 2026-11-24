@echo off
rem KakaoAntiAD uninstall. Closes the running app (KakaoTalk layout is restored), then removes it.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" -Uninstall %*
echo.
pause
