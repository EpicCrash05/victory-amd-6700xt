# Injects a mod menu DLL into the game once it is in gameplay: the launcher's "Mod menu" setting (VICTORY_MOD_MENU=1)
# starts this hidden next to the game. Made for gta6master (github.com/oakboat/gta6master, GPL-3.0; build it from
# source, it is not part of VIctory): its gta6master-cli.exe does the injecting. In the game, Insert opens its menu.
# Where it is: VICTORY_MOD_MENU_DIR, else victory.toml's mod_menu_dir, else .\mods\gta6master.
#   scripts\mod-menu.ps1 [-Dir <folder>] [-WaitMinutes 30]
param([string]$Dir = '', [int]$WaitMinutes = 30)
$root = Split-Path $PSScriptRoot -Parent
$logs = Join-Path $env:LOCALAPPDATA 'victory-belobug\logs'
New-Item -ItemType Directory -Force $logs | Out-Null
$log = Join-Path $logs 'mod-menu.log'
function Write-Log([string]$text) { "{0:yyyy-MM-dd HH:mm:ss} {1}" -f (Get-Date), $text | Out-File -Append -Encoding utf8 $log }

if (-not $Dir) { $Dir = $env:VICTORY_MOD_MENU_DIR }
if (-not $Dir -and (Test-Path (Join-Path $root 'victory.toml'))) {
    $line = Get-Content (Join-Path $root 'victory.toml') | Where-Object { $_ -match '^\s*mod_menu_dir\s*=' } | Select-Object -First 1
    if ($line -match "=\s*['""](.+?)['""]") { $Dir = $Matches[1] }
}
if (-not $Dir) { $Dir = Join-Path $root 'mods\gta6master' }
$cli = Join-Path $Dir 'gta6master-cli.exe'
if (-not (Test-Path $cli) -or -not (Test-Path (Join-Path $Dir 'gta6master.dll'))) {
    Write-Log "No mod menu: gta6master-cli.exe and gta6master.dll are not in $Dir (set mod_menu_dir in victory.toml)."
    return
}

# The game's window (its title carries "fps ... draws/frame"), started after this script.
$start = Get-Date; $p = $null
while (-not $p -and (Get-Date) -lt $start.AddMinutes($WaitMinutes)) {
    Start-Sleep 3
    $p = Get-Process victory -ErrorAction SilentlyContinue | Where-Object { $_.StartTime -gt $start.AddSeconds(-60) -and $_.MainWindowTitle -match 'fps' } | Select-Object -First 1
}
if (-not $p) { Write-Log 'No game window came up: nothing injected.'; return }
# Gameplay: over 500 draws a frame (the title screen draws a dozen). The menu hooks the game's script thread,
# which runs from then on.
while (-not $p.HasExited -and (Get-Date) -lt $start.AddMinutes($WaitMinutes)) {
    $p.Refresh()
    if ($p.MainWindowTitle -match '([\d]+) draws/frame' -and [int]$Matches[1] -gt 500) { break }
    Start-Sleep 3
}
if ($p.HasExited) { Write-Log 'The game closed before gameplay: nothing injected.'; return }
Start-Sleep 10
$out = & $cli attach $p.Id 2>&1 | Out-String
Write-Log "attach $($p.Id) (exit $LASTEXITCODE): $($out.Trim())"
