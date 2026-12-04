# A numbered menu in the console for starting the title on the AMD card (Launcher.cmd opens it). It picks the
# options and starts scripts\start-amd.ps1 with them, which runs scripts\play-amd.ps1 (the tested settings).
# The last choices are kept in %LOCALAPPDATA%\victory-belobug\launcher.json.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$saved = Join-Path $env:LOCALAPPDATA 'victory-belobug\launcher.json'

$o = [ordered]@{ Console = 'series-x'; RayTracing = $true; Output = '1440p'; RenderScale = 'default'; Fsr = 'off'; FrameGen = $false; FsrVersion = '4'; Relay = $true; Build = $false; Logging = $false; F1Menu = $true; ModMenu = $false; Rebar = $false }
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
# FSR 4 to 4K and AMD frame generation (the layer's own switches, which the F1 menu shows too).
if ($fromFile.Contains('VICTORY_FSR_4K')) { $o.Fsr = if ($fromFile.VICTORY_FSR_4K -in 'quality', 'balanced', 'performance', 'ultra') { $fromFile.VICTORY_FSR_4K } else { 'off' } }
if ($fromFile.Contains('VICTORY_FSR_FRAMEGEN')) { $o.FrameGen = $fromFile.VICTORY_FSR_FRAMEGEN -eq '1' }
if ($fromFile.Contains('VICTORY_FSR_PROVIDER')) { $o.FsrVersion = if ($fromFile.VICTORY_FSR_PROVIDER -eq '3') { '3.1' } else { '4' } }

function Save-SettingsFile {
    $lines = Read-SettingsFile
    $lines.VICTORY_MENU_CONSOLE = $o.Console
    $lines.VICTORY_MENU_RT = if ($o.RayTracing) { '1' } else { '0' }
    $lines.VICTORY_MENU_OUTPUT = $o.Output
    $lines.VICTORY_MENU_SCALE = "$($o.RenderScale)"
    $lines.VICTORY_MENU_RELAY = if ($o.Relay) { '1' } else { '0' }
    $lines.VICTORY_FSR_4K = if ($o.Fsr -eq 'off') { '' } else { $o.Fsr }
    $lines.VICTORY_FSR_FRAMEGEN = if ($o.FrameGen) { '1' } else { '' }
    $lines.VICTORY_FSR_PROVIDER = if ($o.FsrVersion -eq '3.1') { '3' } else { '' }
    New-Item -ItemType Directory -Force (Split-Path $settingsFile) | Out-Null
    $text = @('# Saved by the F1 menu and Launcher.cmd; applied over the presets at every start (an empty value: unset).')
    foreach ($k in $lines.Keys) { $text += "$k=$($lines[$k])" }
    Set-Content -Encoding ascii -Path $settingsFile -Value $text
}

# Measured on the RX 6700 XT (docs\run-amd-6700xt.md), settled fps (frame generation: the game's frames, then
# the frames shown).
$presets = @(
    @{ Name = 'Best looking: Series X, 1440p, ray tracing'; Fps = '~13 fps'; Console = 'series-x'; RayTracing = $true; Output = '1440p'; RenderScale = 'default'; Fsr = 'off'; FrameGen = $false },
    @{ Name = 'Balanced: Series S, 1080p (FSR), ray tracing'; Fps = '~18 fps'; Console = 'series-s'; RayTracing = $true; Output = '1080p'; RenderScale = 'default'; Fsr = 'off'; FrameGen = $false },
    @{ Name = 'Fast: Series X, 1440p, no ray tracing'; Fps = '~20 fps'; Console = 'series-x'; RayTracing = $false; Output = '1440p'; RenderScale = 'default'; Fsr = 'off'; FrameGen = $false },
    @{ Name = 'Fastest: Series S, 1080p (FSR), no ray tracing'; Fps = '~25 fps'; Console = 'series-s'; RayTracing = $false; Output = '1080p'; RenderScale = 'default'; Fsr = 'off'; FrameGen = $false },
    @{ Name = 'FSR 4 + frame gen: Series X, 4K perf., no RT'; Fps = '~16 fps, ~30 shown'; Console = 'series-x'; RayTracing = $false; Output = '1440p'; RenderScale = 'default'; Fsr = 'performance'; FrameGen = $true },
    @{ Name = 'FSR 4 + frame gen: Series S, quality, no RT'; Fps = '~23 fps, ~45 shown'; Console = 'series-s'; RayTracing = $false; Output = '1080p'; RenderScale = 'default'; Fsr = 'quality'; FrameGen = $true }
)
$fsrModes = @('off', 'quality', 'balanced', 'performance', 'ultra')
$fsrNames = @{ off = "off (the game's own upscaler)"; quality = 'quality (2560x1440 inside, to 4K)'; balanced = 'balanced (2259x1270 inside, to 4K)'; performance = 'performance (1920x1080 inside, to 4K)'; ultra = 'ultra performance (1280x720 inside, to 4K)' }
$fsrNamesS = @{ off = "off (the console's own FSR)"; quality = 'quality (1280x720 inside, to 1080p)'; balanced = 'balanced (1129x635 inside, to 1080p)'; performance = 'performance (960x540 inside, to 1080p)'; ultra = 'ultra performance (640x360 inside, to 1080p)' }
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
    if ($o.Console -eq 'series-x' -and $o.Fsr -eq 'off' -and $o.RenderScale -ne 'default') { $more.VICTORY_RENDER_SCALE = "$($o.RenderScale)" }
    # Playing runs with no log (more frames); a long debug run turns it back on.
    if ($o.Logging) { $more.VICTORY_LOG = 'info' }
    # The in-game F1 settings menu (option 17): off, F1 does nothing in the game.
    if (-not $o.F1Menu) { $more.VICTORY_MENU = '0' }
    # The mod menu DLL (option 18): injected once in gameplay (scripts\mod-menu.ps1).
    if ($o.ModMenu) { $more.VICTORY_MOD_MENU = '1' }
    # ReBAR memory and the upload switches without ray tracing (option 19, experimental).
    if ($o.Rebar) { $more.VICTORY_REBAR_SET = '1' }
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
    $x = $o.Console -eq 'series-x'
    $fsrOn = $o.Fsr -ne 'off'
    Show-Line '7' 'Console profile' $(if ($x) { 'Series X (to 4K with FSR 4)' } else { 'Series S (FSR to 1080p)' })
    Show-Line '8' 'Ray tracing' $(if ($o.RayTracing) { 'on' } else { 'off' })
    Show-Line '9' 'Output resolution' $o.Output
    $scale = if (-not $x) { 'n/a (Series S keeps its own)' } elseif ($fsrOn) { 'n/a (the FSR mode sets it)' } elseif ($o.RenderScale -eq 'default') { 'default (2/3)' } else { $o.RenderScale }
    Show-Line '10' 'Render scale' $scale
    Show-Line '11' 'FSR 4 upscaling (AMD PC)' $(if ($x) { $fsrNames[$o.Fsr] } else { $fsrNamesS[$o.Fsr] })
    Show-Line '12' 'Frame generation (AMD)' $(if (-not $fsrOn) { 'n/a (with FSR 4 only)' } elseif ($o.FrameGen) { 'on (about 2x the frames shown)' } else { 'off' })
    Show-Line '13' 'FSR version' $(if (-not $fsrOn) { 'n/a (with FSR 4 only)' } elseif ($o.FsrVersion -eq '3.1') { 'FSR 3.1 (faster, softer)' } else { 'FSR 4 (default)' })
    Show-Line '14' 'Relay (send work ahead)' $(if ($o.Relay) { 'on (faster)' } else { 'off' })
    Show-Line '15' 'Rebuild VIctory first' $(if ($o.Build) { 'yes' } else { 'no' })
    Show-Line '16' 'Logging (debug runs)' $(if ($o.Logging) { 'on (log in %LOCALAPPDATA%\victory-belobug\logs; costs some fps)' } else { 'off (most fps)' })
    Show-Line '17' 'In-game F1 settings menu' $(if ($o.F1Menu) { 'on (F1 in the game)' } else { 'off (F1 does nothing)' })
    Show-Line '18' 'Mod menu (gta6master DLL)' $(if ($o.ModMenu) { 'on (injected in gameplay; Insert opens it)' } else { 'off' })
    Show-Line '19' 'ReBAR memory (no RT)' $(if ($o.Rebar) { 'on (experimental)' } else { 'off' })
    Write-Host ''
    Show-Line 'P' 'Prepare shaders + pipelines' 'after a new build or driver: no load-in freezes'
    Show-Line 'S' 'Show the settings used' ''
    if ($o.F1Menu) { Write-Host '        In the game, F1 opens the settings menu (the same choices, and more).' -ForegroundColor DarkGray }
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
    elseif ($pick -match '^[1-6]$') {
        $p = $presets[[int]$pick - 1]
        foreach ($k in 'Console', 'RayTracing', 'Output', 'RenderScale', 'Fsr', 'FrameGen') { $o[$k] = $p[$k] }
    }
    elseif ($pick -eq '7') { $o.Console = if ($o.Console -eq 'series-x') { 'series-s' } else { 'series-x' } }
    elseif ($pick -eq '8') { $o.RayTracing = -not $o.RayTracing }
    elseif ($pick -eq '9') { $o.Output = if ($o.Output -eq '1440p') { '1080p' } else { '1440p' } }
    elseif ($pick -eq '10') {
        if ($o.Console -eq 'series-x' -and $o.Fsr -eq 'off') {
            $i = [array]::IndexOf($scales, "$($o.RenderScale)")
            $o.RenderScale = $scales[($i + 1) % $scales.Count]
        }
    }
    elseif ($pick -eq '11') {
        $i = [array]::IndexOf($fsrModes, "$($o.Fsr)")
        $o.Fsr = $fsrModes[($i + 1) % $fsrModes.Count]
    }
    elseif ($pick -eq '12') { if ($o.Fsr -ne 'off') { $o.FrameGen = -not $o.FrameGen } }
    elseif ($pick -eq '13') { if ($o.Fsr -ne 'off') { $o.FsrVersion = if ($o.FsrVersion -eq '3.1') { '4' } else { '3.1' } } }
    elseif ($pick -eq '14') { $o.Relay = -not $o.Relay }
    elseif ($pick -eq '15') { $o.Build = -not $o.Build }
    elseif ($pick -eq '16') { $o.Logging = -not $o.Logging }
    elseif ($pick -eq '17') { $o.F1Menu = -not $o.F1Menu }
    elseif ($pick -eq '18') { $o.ModMenu = -not $o.ModMenu }
    elseif ($pick -eq '19') { $o.Rebar = -not $o.Rebar }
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
$fsrText = if ($o.Fsr -ne 'off') { ", FSR $(if ($o.FsrVersion -eq '3.1') { '3.1' } else { '4' }) $($o.Fsr) to $(if ($o.Console -eq 'series-x') { '4K' } else { '1080p' })$(if ($o.FrameGen) { ' + frame generation' })" } else { '' }
if ($o.Logging) { Write-Host '  Logging is on for this run (option 16).' -ForegroundColor Yellow }
Write-Host ("  Starting: {0}, ray tracing {1}, {2}{3}{4}" -f $(if ($o.Console -eq 'series-x') { 'Series X' } else { 'Series S' }), $(if ($o.RayTracing) { 'on' } else { 'off' }), $o.Output, $(if ($more.VICTORY_RENDER_SCALE) { ", render scale $($more.VICTORY_RENDER_SCALE)" } else { '' }), $fsrText) -ForegroundColor White
Write-Host ''
& (Join-Path $PSScriptRoot 'start-amd.ps1') -Console $o.Console -NoRayTracing:(-not $o.RayTracing) -NoRelay:(-not $o.Relay) -Build:$o.Build -More $more
