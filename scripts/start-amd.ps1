# One step to play on the AMD card: finds the title's executable from victory.toml, builds the layer if it is
# not built yet, starts scripts\play-amd.ps1 (the tested settings, kept up to date there) and keeps a log of the
# run outside this tree (logs hold the title's data: docs\asset-policy.md).
#   Play.cmd                      (double-click; same as below)
#   scripts\start-amd.ps1 [-Build] [-NoRelay] [-Console series-x] [-More @{...}]
# -Build   rebuild first even if victory.exe is there (after pulling changes)
# -NoRayTracing  the title's ray tracing off (faster, ~20 fps against ~12; reflections wrong)
# -NoRelay submissions not sent ahead (the relay is on by default since runs 122-124: 13.7 fps against ~12.3)
# Other options go to play-amd.ps1 unchanged.
param(
    [switch]$Build,
    [switch]$Relay,
    [switch]$NoRelay,
    [switch]$NoRayTracing,
    [ValidateSet('series-x', 'series-s')][string]$Console = 'series-x',
    [hashtable]$More = @{},
    # Shaders and pipelines made ahead under these settings (play-amd.ps1 -Prepare), and nothing started.
    [switch]$Prepare
)
$ErrorActionPreference = 'Stop'
$Relay = -not $NoRelay
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

# Where the title is: [paths].game_dir in victory.toml, or VICTORY_GAME_DIR.
$gameDir = $env:VICTORY_GAME_DIR
if (-not $gameDir -and (Test-Path victory.toml)) {
    $line = Get-Content victory.toml | Where-Object { $_ -match '^\s*game_dir\s*=' } | Select-Object -First 1
    if ($line -match "=\s*['""](.+?)['""]") { $gameDir = $Matches[1] }
}
if (-not $gameDir -or -not (Test-Path $gameDir)) {
    Write-Host "No game folder: set game_dir in victory.toml (copy victory.example.toml) or VICTORY_GAME_DIR."
    exit 1
}
$exe = Get-ChildItem $gameDir -Filter '*.exe' -File | Where-Object { $_.Name -match '^game_.*\.exe$' } | Select-Object -First 1
if (-not $exe) { Write-Host "No game_*.exe in $gameDir."; exit 1 }

# The layer, built as README.md says, when it is not there or -Build is given.
$victory = Join-Path $root 'target\diag\victory.exe'
if ($Build -or -not (Test-Path $victory)) {
    Write-Host 'Building VIctory (a few minutes)...'
    $env:CARGO_PROFILE_DIAG_LTO = 'thin'; $env:CARGO_PROFILE_DIAG_CODEGEN_UNITS = '1'; $env:RUSTFLAGS = '-C target-cpu=native'
    cargo build --locked --profile diag -p victory --features diagnostics
    if ($LASTEXITCODE -ne 0) { Write-Host 'The build failed (see above).'; exit 1 }
}

if ($Prepare) {
    & (Join-Path $PSScriptRoot 'play-amd.ps1') -Exe $exe.FullName -Console $Console -Relay:$Relay -NoRayTracing:$NoRayTracing -More $More -Prepare
    return
}

# A log of this run, outside the tree.
$logs = Join-Path $env:LOCALAPPDATA 'victory-belobug\logs'
New-Item -ItemType Directory -Force $logs | Out-Null
$log = Join-Path $logs ("run-{0:yyyyMMdd-HHmmss}.log" -f (Get-Date))
Write-Host "Starting $($exe.Name) ($Console$(if ($Relay) { ', relay on' })). Press Enter at the first screen."
Write-Host "Log: $log"
& (Join-Path $PSScriptRoot 'play-amd.ps1') -Exe $exe.FullName -Console $Console -Relay:$Relay -NoRayTracing:$NoRayTracing -More $More *>&1 |
    Tee-Object -FilePath $log | Out-Null
$failed = Select-String -Path $log -Pattern 'host GPU failure|unhandled exception' -Quiet
if ($failed) { Write-Host "The run ended with an error; the last lines of the log:"; Get-Content $log -Tail 15 }
else { Write-Host 'The title closed.' }
