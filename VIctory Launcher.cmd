@echo off
rem The VIctory Launcher: a game library with each game's own art, and the same options as Launcher.cmd
rem (launcher-app\). Builds it the first time (Rust, about a minute).
cd /d "%~dp0launcher-app"
if not exist "target\release\victory-launcher.exe" (
  echo Building the VIctory Launcher...
  cargo build --release || (pause & exit /b 1)
)
start "" "target\release\victory-launcher.exe"
