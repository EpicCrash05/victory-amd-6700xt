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

# What the in-game F1 menu (and Launcher.cmd's menu) saved, over the options given: its VICTORY_MENU_...
# lines are the launcher's choices, the others switches passed on as they are (an empty value: unset).
$settingsFile = Join-Path $env:LOCALAPPDATA 'victory-belobug\victory-settings.txt'
$saved = @{}
if (Test-Path $settingsFile) {
    foreach ($line in Get-Content $settingsFile) {
        if ($line -match '^\s*(VICTORY_\w+)\s*=\s*(.*?)\s*$') { $saved[$Matches[1]] = $Matches[2] }
    }
}
if ($saved.VICTORY_MENU_CONSOLE -in 'series-x', 'series-s') { $Console = $saved.VICTORY_MENU_CONSOLE }
if ($saved.ContainsKey('VICTORY_MENU_RT')) { $NoRayTracing = [switch]($saved.VICTORY_MENU_RT -eq '0') }
if ($saved.ContainsKey('VICTORY_MENU_RELAY')) { $Relay = $saved.VICTORY_MENU_RELAY -ne '0' }
# The picture: what -More asked, unless the menu chose (Series X: 2560x1440 by default; Series S: its own 1080p).
$output = if ($saved.VICTORY_MENU_OUTPUT) { $saved.VICTORY_MENU_OUTPUT } elseif ($More.VICTORY_OUTPUT -eq '1920x1080') { '1080p' } elseif ($More.VICTORY_OUTPUT -eq '2560x1440' -or $Console -eq 'series-x') { '1440p' } else { '1080p' }
$scale = if ($saved.VICTORY_MENU_SCALE) { $saved.VICTORY_MENU_SCALE } elseif ($More.VICTORY_RENDER_SCALE) { $More.VICTORY_RENDER_SCALE } else { 'default' }
if ($saved.ContainsKey('VICTORY_MENU_OUTPUT') -or $saved.ContainsKey('VICTORY_MENU_CONSOLE')) {
    $More.Remove('VICTORY_OUTPUT')
    if ($Console -eq 'series-x' -or $output -ne '1080p') { $More.VICTORY_OUTPUT = if ($output -eq '1440p') { '2560x1440' } else { '1920x1080' } }
}
$More.Remove('VICTORY_RENDER_SCALE')
if ($Console -eq 'series-x' -and $scale -ne 'default') { $More.VICTORY_RENDER_SCALE = "$scale" }
foreach ($k in $saved.Keys) { if ($k -notlike 'VICTORY_MENU_*') { $More[$k] = $saved[$k] } }
# AMD's PC FSR 4 (VICTORY_FSR_4K: quality, balanced, performance or ultra; the F1 menu and Launcher.cmd pick it):
# on Series X to 4K in place of the game's own upscaler, on Series S to 1080p in place of the console's FSR.
# Frame generation and the FSR version go with it. It needs AMD's FidelityFX DLLs: the folder
# VICTORY_FIDELITYFX_DIR names, else victory.toml's fidelityfx_dir, else .\fidelityfx; with no upscaler DLL
# there the game starts with its own upscaler, as said below.
$fsr = "$($More.VICTORY_FSR_4K)".Trim().ToLowerInvariant()
if ($fsr -in '', '0') {
    foreach ($k in 'VICTORY_FSR_4K', 'VICTORY_FSR_FRAMEGEN', 'VICTORY_FSR_PROVIDER') { $More.Remove($k) }
} else {
    $ffx = $env:VICTORY_FIDELITYFX_DIR
    if (-not $ffx -and (Test-Path victory.toml)) {
        $line = Get-Content victory.toml | Where-Object { $_ -match '^\s*fidelityfx_dir\s*=' } | Select-Object -First 1
        if ($line -match "=\s*['""](.+?)['""]") { $ffx = $Matches[1] }
    }
    if (-not $ffx -and (Test-Path (Join-Path $root 'fidelityfx'))) { $ffx = Join-Path $root 'fidelityfx' }
    if (-not $ffx -or -not (Test-Path (Join-Path $ffx 'amd_fidelityfx_upscaler_dx12.dll'))) {
        Write-Host "  FSR 4 upscaling needs AMD's amd_fidelityfx_upscaler_dx12.dll (FidelityFX SDK, Kits\FidelityFX\signedbin):" -ForegroundColor Yellow
        Write-Host "  put its folder in victory.toml (fidelityfx_dir) or VICTORY_FIDELITYFX_DIR. Starting with the game's own upscaler." -ForegroundColor Yellow
        foreach ($k in 'VICTORY_FSR_4K', 'VICTORY_FSR_FRAMEGEN', 'VICTORY_FSR_PROVIDER') { $More.Remove($k) }
    } else {
        $More.VICTORY_FSR_4K = $fsr
        if (-not $env:VICTORY_FIDELITYFX_DIR) { $More.VICTORY_FIDELITYFX_DIR = $ffx }
        # FSR picks the size the game draws at.
        $More.Remove('VICTORY_RENDER_SCALE')
        if ($More.VICTORY_FSR_FRAMEGEN -eq '1' -and -not (Test-Path (Join-Path $ffx 'amd_fidelityfx_framegeneration_dx12.dll'))) {
            Write-Host "  Frame generation needs amd_fidelityfx_framegeneration_dx12.dll in $ffx`: off." -ForegroundColor Yellow
            $More.Remove('VICTORY_FSR_FRAMEGEN')
        }
    }
}
# The choices as they stand, for the F1 menu to show; where it saves; and how it starts the game again.
$More.VICTORY_MENU_CONSOLE = $Console
$More.VICTORY_MENU_RT = if ($NoRayTracing) { '0' } else { '1' }
$More.VICTORY_MENU_RELAY = if ($Relay) { '1' } else { '0' }
$More.VICTORY_MENU_OUTPUT = $output
$More.VICTORY_MENU_SCALE = "$scale"
$More.VICTORY_MENU_FILE = $settingsFile
$More.VICTORY_MENU_PLAY = $PSCommandPath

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
# The mod menu DLL (VICTORY_MOD_MENU=1, the launcher's Mod menu setting): injected once in gameplay by a hidden helper.
if ($More.VICTORY_MOD_MENU -eq '1') {
    Start-Process powershell.exe -WindowStyle Hidden -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'mod-menu.ps1')
}
$More.Remove('VICTORY_MOD_MENU')
& (Join-Path $PSScriptRoot 'play-amd.ps1') -Exe $exe.FullName -Console $Console -Relay:$Relay -NoRayTracing:$NoRayTracing -More $More *>&1 |
    Tee-Object -FilePath $log | Out-Null
$failed = Select-String -Path $log -Pattern 'host GPU failure|unhandled exception' -Quiet
if ($failed) { Write-Host "The run ended with an error; the last lines of the log:"; Get-Content $log -Tail 15 }
else { Write-Host 'The title closed.' }
