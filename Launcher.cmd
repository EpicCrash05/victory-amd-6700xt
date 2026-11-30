@echo off
rem Double-click for a numbered menu: pick a preset or the options (console, ray tracing, resolution, render
rem scale, FSR 4 to 4K, AMD frame generation, relay), then Enter to start (scripts\menu-amd.ps1, which starts scripts\start-amd.ps1).
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\menu-amd.ps1"
echo.
pause
