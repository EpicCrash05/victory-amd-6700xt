# A numbered menu in the console for starting the title on the AMD card (Launcher.cmd opens it). It picks the
# options and starts scripts\start-amd.ps1 with them, which runs scripts\play-amd.ps1 (the tested settings).
# The last choices are kept in %LOCALAPPDATA%\victory-belobug\launcher.json.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$saved = Join-Path $env:LOCALAPPDATA 'victory-belobug\launcher.json'

$o = [ordered]@{ Console = 'series-x'; RayTracing = $true; Output = '1440p'; RenderScale = 'default'; Relay = $true; Build = $false }
if (Test-Path $saved) {
    try {
        $j = Get-Content $saved -Raw | ConvertFrom-Json
        foreach ($k in @($o.Keys)) { if ($null -ne $j.$k) { $o[$k] = $j.$k } }
    } catch { }
}

# The in-game F1 menu saves its choices to victory-settings.txt, which scripts\start-amd.ps1 applies at every
# start: shown here, and what is picked here written there before a start, so both menus agree.
$settingsFile = Join-Path $env:LOCALAPPDATA 'victory-belobug\victory-settings.txt'
$menuVars = [ordered]@{ Console = 'VICTORY_MENU_CONSOLE'; RayTracing = 'VICTORY_MENU_RT'; Output = 'VICTORY_MENU_OUTPUT'; RenderScale = 'VICTORY_MENU_SCALE'; Relay = 'VICTORY_MENU_RELAY' }
function Read-SettingsFile {
    $lines = [ordered]@{}
    if (Test-Path $settingsFile) {
        foreach ($line in Get-Content $settingsFile) { if ($line -match '^\s*(VICTORY_\w+)\s*=\s*(.*?)\s*$') { $lines[$Matches[1]] = $Matches[2] } }
    }
    $lines
}
$fromFile = Read-SettingsFile
if ($fromFile.VICTORY_MENU_CONSOLE -in 'series-x', 'series-s') { $o.Console = $fromFile.VICTORY_MENU_CONSOLE }
if ($fromFile.Contains('VICTORY_MENU_RT')) { $o.RayTracing = $fromFile.VICTORY_MENU_RT -ne '0' }
if ($fromFile.Contains('VICTORY_MENU_RELAY')) { $o.Relay = $fromFile.VICTORY_MENU_RELAY -ne '0' }
if ($fromFile.VICTORY_MENU_OUTPUT -in '1440p', '1080p') { $o.Output = $fromFile.VICTORY_MENU_OUTPUT }
if ($fromFile.VICTORY_MENU_SCALE) { $o.RenderScale = $fromFile.VICTORY_MENU_SCALE }

function Save-SettingsFile {
    $lines = Read-SettingsFile
    $lines.VICTORY_MENU_CONSOLE = $o.Console
    $lines.VICTORY_MENU_RT = if ($o.RayTracing) { '1' } else { '0' }
    $lines.VICTORY_MENU_OUTPUT = $o.Output
    $lines.VICTORY_MENU_SCALE = "$($o.RenderScale)"
    $lines.VICTORY_MENU_RELAY = if ($o.Relay) { '1' } else { '0' }
    New-Item -ItemType Directory -Force (Split-Path $settingsFile) | Out-Null
    $text = @('# Saved by the F1 menu and Launcher.cmd; applied over the presets at every start (an empty value: unset).')
    foreach ($k in $lines.Keys) { $text += "$k=$($lines[$k])" }
    Set-Content -Encoding ascii -Path $settingsFile -Value $text
}

# Measured on the RX 6700 XT (docs\run-amd-6700xt.md), settled fps.
$presets = @(
    @{ Name = 'Best looking: Series X, 1440p, ray tracing'; Fps = '~13 fps'; Console = 'series-x'; RayTracing = $true; Output = '1440p'; RenderScale = 'default' },
    @{ Name = 'Balanced: Series S, 1080p (FSR), ray tracing'; Fps = '~18 fps'; Console = 'series-s'; RayTracing = $true; Output = '1080p'; RenderScale = 'default' },
    @{ Name = 'Fast: Series X, 1440p, no ray tracing'; Fps = '~20 fps'; Console = 'series-x'; RayTracing = $false; Output = '1440p'; RenderScale = 'default' },
    @{ Name = 'Fastest: Series S, 1080p (FSR), no ray tracing'; Fps = '~25 fps'; Console = 'series-s'; RayTracing = $false; Output = '1080p'; RenderScale = 'default' }
)
$scales = @('default', '0.58', '0.75', '0.85', '1.0')

function Show-Line([string]$n, [string]$label, [string]$value) {
    Write-Host ('  {0,2}  {1,-28}' -f $n, $label) -NoNewline
    Write-Host $value -ForegroundColor Cyan
}

function Get-More {
    $more = @{}
    $res = if ($o.Output -eq '1440p') { '2560x1440' } else { '1920x1080' }
    # (Series X's launcher default is 2560x1440; Series S's own output is 1080p)
    if ($o.Console -eq 'series-x' -or $o.Output -ne '1080p') { $more.VICTORY_OUTPUT = $res }
    if ($o.Console -eq 'series-x' -and $o.RenderScale -ne 'default') { $more.VICTORY_RENDER_SCALE = "$($o.RenderScale)" }
    $more
}

function Show-Menu {
    Clear-Host
    Write-Host ''
    Write-Host '  VIctory launcher (RX 6700 XT)' -ForegroundColor White
    Write-Host '  ----------------------------------------------------------'
    Write-Host '  Presets' -ForegroundColor White
    for ($i = 0; $i -lt $presets.Count; $i++) {
        Write-Host ('  {0,2}  {1,-48}' -f ($i + 1), $presets[$i].Name) -NoNewline
        Write-Host $presets[$i].Fps -ForegroundColor DarkGray
    }
    Write-Host ''
    Write-Host '  Options (pick a number to change it)' -ForegroundColor White
    Show-Line '5' 'Console profile' $(if ($o.Console -eq 'series-x') { 'Series X (title upscaler)' } else { 'Series S (FidelityFX / FSR)' })
    Show-Line '6' 'Ray tracing' $(if ($o.RayTracing) { 'on' } else { 'off' })
    Show-Line '7' 'Output resolution' $o.Output
    $scale = if ($o.Console -ne 'series-x') { 'n/a (Series S keeps its own)' } elseif ($o.RenderScale -eq 'default') { 'default (2/3)' } else { $o.RenderScale }
    Show-Line '8' 'Render scale' $scale
    Show-Line '9' 'Relay (send work ahead)' $(if ($o.Relay) { 'on (faster)' } else { 'off' })
    Show-Line '10' 'Rebuild VIctory first' $(if ($o.Build) { 'yes' } else { 'no' })
    Write-Host ''
    Show-Line 'P' 'Prepare shaders + pipelines' 'after a new build or driver: no load-in freezes'
    Show-Line 'S' 'Show the settings used' ''
    Write-Host '        In the game, F1 opens the settings menu (the same choices, and more).' -ForegroundColor DarkGray
    Write-Host '   ' -NoNewline; Write-Host ' Enter' -ForegroundColor Green -NoNewline; Write-Host '  Start the game'
    Show-Line 'Q' 'Quit' ''
    Write-Host ''
}

# (if/elseif, not switch: break and continue inside a switch act on the switch, not on this loop)
$start = $false
while (-not $start) {
    Show-Menu
    $pick = "$(Read-Host '  Choice')".Trim().ToUpperInvariant()
    if ($pick -eq '') { $start = $true }
    elseif ($pick -match '^[1-4]$') {
        $p = $presets[[int]$pick - 1]
        foreach ($k in 'Console', 'RayTracing', 'Output', 'RenderScale') { $o[$k] = $p[$k] }
    }
    elseif ($pick -eq '5') { $o.Console = if ($o.Console -eq 'series-x') { 'series-s' } else { 'series-x' } }
    elseif ($pick -eq '6') { $o.RayTracing = -not $o.RayTracing }
    elseif ($pick -eq '7') { $o.Output = if ($o.Output -eq '1440p') { '1080p' } else { '1440p' } }
    elseif ($pick -eq '8') {
        if ($o.Console -eq 'series-x') {
            $i = [array]::IndexOf($scales, "$($o.RenderScale)")
            $o.RenderScale = $scales[($i + 1) % $scales.Count]
        }
    }
    elseif ($pick -eq '9') { $o.Relay = -not $o.Relay }
    elseif ($pick -eq '10') { $o.Build = -not $o.Build }
    elseif ($pick -eq 'S') {
        & (Join-Path $PSScriptRoot 'play-amd.ps1') -Exe 'x' -Console $o.Console -Relay:$o.Relay -NoRayTracing:(-not $o.RayTracing) -More (Get-More) -ShowSettings
        Read-Host '  Enter to go back' | Out-Null
    }
    elseif ($pick -eq 'P') {
        # Under the options picked now: some of them change the translation, so a cache made under other
        # options does not fit.
        Clear-Host
        Save-SettingsFile
        & (Join-Path $PSScriptRoot 'start-amd.ps1') -Prepare -Console $o.Console -NoRayTracing:(-not $o.RayTracing) -NoRelay:(-not $o.Relay) -Build:$o.Build -More (Get-More)
        Read-Host '  Enter to go back' | Out-Null
    }
    elseif ($pick -eq 'Q') { exit 0 }
}

New-Item -ItemType Directory -Force (Split-Path $saved) | Out-Null
$o | ConvertTo-Json | Set-Content -Encoding utf8 $saved
Save-SettingsFile
$more = Get-More
Clear-Host
Write-Host ''
Write-Host ("  Starting: {0}, ray tracing {1}, {2}{3}" -f $(if ($o.Console -eq 'series-x') { 'Series X' } else { 'Series S' }), $(if ($o.RayTracing) { 'on' } else { 'off' }), $o.Output, $(if ($more.VICTORY_RENDER_SCALE) { ", render scale $($more.VICTORY_RENDER_SCALE)" } else { '' })) -ForegroundColor White
Write-Host ''
& (Join-Path $PSScriptRoot 'start-amd.ps1') -Console $o.Console -NoRayTracing:(-not $o.RayTracing) -NoRelay:(-not $o.Relay) -Build:$o.Build -More $more
