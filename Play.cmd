@echo off
rem Double-click to play: builds VIctory if needed and starts the title with the tested AMD settings
rem (scripts\start-amd.ps1, which uses scripts\play-amd.ps1). "Play.cmd -Build" rebuilds first.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\start-amd.ps1" %*
echo.
pause
