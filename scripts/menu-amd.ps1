# A numbered menu in the console for starting the title on the AMD card (Launcher.cmd opens it). It picks the
# options (G: the graphics settings screen, shared with the in-game F1 menu) and starts scripts\start-amd.ps1 with them, which runs scripts\play-amd.ps1 (the tested settings).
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

# The game graphics screen (G): the GAME GRAPHICS page of scripts\graphics-settings.txt, the table the in-game F1
# menu compiles in too (its other page, display, FSR and speed, is this main screen's options). A choice is written to victory-settings.txt at once; start-amd.ps1 applies it at the next start.
$graphicsTable = Join-Path $PSScriptRoot 'graphics-settings.txt'
$levels = @('low', 'medium', 'high', 'ultra')
function Read-GraphicsTable {
    $items = @()
    if (-not (Test-Path $graphicsTable)) { return $items }
    foreach ($line in Get-Content $graphicsTable) {
        $t = $line.Trim()
        if ($t -eq '' -or $t.StartsWith('#')) { continue }
        $f = $t -split '\|', 7 | ForEach-Object { $_.Trim() }
        if ($f.Count -lt 7) { continue }
        $values = @(foreach ($v in $f[4] -split ';') { $kv = $v -split '=', 2; if ($kv.Count -eq 2) { [pscustomobject]@{ Value = $kv[0].Trim(); Name = $kv[1].Trim() } } else { [pscustomobject]@{ Value = $v.Trim(); Name = $v.Trim() } } })
        $presets = $null
        if ($f[5] -ne '-') { $p = @($f[5] -split ';' | ForEach-Object { $_.Trim() }); if ($p.Count -eq 4) { $presets = $p } }
        $place = $f[0] -split '/', 2
        $page = if ($place.Count -eq 2) { $place[0].Trim() } else { 'GAME GRAPHICS' }
        $grp = $place[-1].Trim()
        $items += [pscustomobject]@{ Page = $page; Group = $grp; Var = $f[1]; Label = $f[2]; Now = ($f[3] -eq 'now'); Values = $values; Presets = $presets; About = $f[6] }
    }
    $items
}

# The value a line has now: what the settings file says, else play-amd.ps1's own (the first value when there is
# no empty one, the convention of the table), else unset.
function Get-GraphicsValue($item, $file) {
    if ($file.Contains($item.Var)) { return "$($file[$item.Var])" }
    if (@($item.Values | Where-Object { $_.Value -eq '' }).Count -gt 0) { return '' }
    "$($item.Values[0].Value)"
}

# The preset all lines with presets match, or custom.
function Get-GraphicsPreset($items, $file) {
    for ($l = 0; $l -lt 4; $l++) {
        $all = $true
        foreach ($it in $items) { if ($it.Presets -and (Get-GraphicsValue $it $file) -ne $it.Presets[$l]) { $all = $false; break } }
        if ($all) { return $levels[$l] }
    }
    'custom'
}
$presetNames = @{ custom = 'Custom'; low = 'Low'; medium = 'Medium'; high = 'High (the console''s own)'; ultra = 'Ultra' }

function Write-GraphicsValues([hashtable]$set) {
    $lines = Read-SettingsFile
    foreach ($k in $set.Keys) { $lines[$k] = $set[$k] }
    New-Item -ItemType Directory -Force (Split-Path $settingsFile) | Out-Null
    $text = @('# Saved by the F1 menu and Launcher.cmd; applied over the presets at every start (an empty value: unset).')
    foreach ($k in $lines.Keys) { $text += "$k=$($lines[$k])" }
    Set-Content -Encoding ascii -Path $settingsFile -Value $text
}

function Show-Graphics {
    $items = @(Read-GraphicsTable)
    if ($items.Count -eq 0) { Write-Host "  No $graphicsTable." -ForegroundColor Yellow; Read-Host '  Enter to go back' | Out-Null; return }
    $shown = @($items | Where-Object { $_.Page -eq 'GAME GRAPHICS' -and $_.Var -ne 'VICTORY_MENU_QUALITY' })
    $picked = -1
    while ($true) {
        $file = Read-SettingsFile
        $preset = Get-GraphicsPreset $items $file
        Clear-Host
        Write-Host ''
        Write-Host '  Game graphics (the same as the F1 menu in the game)' -ForegroundColor White
        Write-Host '  ----------------------------------------------------------'
        Write-Host '  Preset: ' -NoNewline; Write-Host $presetNames[$preset] -ForegroundColor Cyan
        Write-Host '      L Low    M Medium    H High (the console''s own)    U Ultra' -ForegroundColor DarkGray
        $group = ''
        for ($i = 0; $i -lt $shown.Count; $i++) {
            $it = $shown[$i]
            if ($it.Group -ne $group) { $group = $it.Group; Write-Host ''; Write-Host "  $group" -ForegroundColor White }
            $v = Get-GraphicsValue $it $file
            $name = ($it.Values | Where-Object { $_.Value -eq $v } | Select-Object -First 1).Name
            if (-not $name) { $name = if ($v -eq '') { 'not set' } else { $v } }
            $when = if ($it.Now) { 'in game: applies now' } else { 'in game: needs a restart' }
            Write-Host ('  {0,3}  {1,-30}' -f ($i + 1), $it.Label.ToLowerInvariant()) -NoNewline
            Write-Host ('{0,-24}' -f $name.ToLowerInvariant()) -ForegroundColor Cyan -NoNewline
            Write-Host $when -ForegroundColor DarkGray
        }
        Write-Host ''
        if ($picked -ge 0) { Write-Host "  $($shown[$picked].Label.ToLowerInvariant()): $($shown[$picked].About)" -ForegroundColor DarkGray; Write-Host '' }
        Write-Host '  A number changes that line (to its next value); Enter goes back. Every line applies at the next start.' -ForegroundColor DarkGray
        $pick = "$(Read-Host '  Choice')".Trim().ToUpperInvariant()
        if ($pick -eq '') { return }
        $level = @{ L = 0; M = 1; H = 2; U = 3 }[$pick]
        if ($null -ne $level) {
            $set = @{ VICTORY_MENU_QUALITY = $levels[$level] }
            foreach ($it in $items) { if ($it.Presets) { $set[$it.Var] = $it.Presets[$level] } }
            Write-GraphicsValues $set
            $picked = -1
        }
        elseif ($pick -match '^\d+$' -and [int]$pick -ge 1 -and [int]$pick -le $shown.Count) {
            $picked = [int]$pick - 1
            $it = $shown[$picked]
            $values = @($it.Values | ForEach-Object { $_.Value })
            $i = [array]::IndexOf($values, (Get-GraphicsValue $it $file))
            $set = @{ $it.Var = $values[($i + 1) % $values.Count] }
            Write-GraphicsValues $set
            Write-GraphicsValues @{ VICTORY_MENU_QUALITY = (Get-GraphicsPreset $items (Read-SettingsFile)) }
        }
    }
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

# Folders in victory.toml (git-ignored; made from victory.example.toml when there is none): [paths] game_dir, where
# the title is, and fidelityfx_dir, AMD's FidelityFX DLLs for FSR 4 and frame generation. start-amd.ps1 reads both.
$tomlFile = Join-Path $root 'victory.toml'
function Get-TomlPath([string]$key) {
    if (-not (Test-Path $tomlFile)) { return '' }
    $line = Get-Content $tomlFile | Where-Object { $_ -match "^\s*$key\s*=" } | Select-Object -First 1
    if ($line -match "=\s*['""](.*?)['""]") { return $Matches[1] }
    ''
}
function Set-TomlPath([string]$key, [string]$value) {
    $lines = if (Test-Path $tomlFile) { @(Get-Content $tomlFile) } elseif (Test-Path (Join-Path $root 'victory.example.toml')) { @(Get-Content (Join-Path $root 'victory.example.toml')) } else { @('[paths]') }
    $new = "$key = '$value'"
    # The key set, or its commented example, replaced; else added under [paths].
    $at = -1
    for ($i = 0; $i -lt $lines.Count; $i++) { if ($lines[$i] -match "^\s*$key\s*=") { $at = $i; break } }
    if ($at -lt 0) { for ($i = 0; $i -lt $lines.Count; $i++) { if ($lines[$i] -match "^\s*#\s*$key\s*=") { $at = $i; break } } }
    if ($at -ge 0) { $lines[$at] = $new }
    else {
        $p = [array]::FindIndex([string[]]$lines, [Predicate[string]] { param($l) $l -match '^\s*\[paths\]\s*$' })
        if ($p -ge 0) { $lines = @($lines[0..$p]) + $new + @(if ($p + 1 -lt $lines.Count) { $lines[($p + 1)..($lines.Count - 1)] }) }
        else { $lines = @('[paths]', $new, '') + $lines }
    }
    # UTF-8 without a byte-order mark (TOML).
    [IO.File]::WriteAllLines($tomlFile, [string[]]$lines, (New-Object Text.UTF8Encoding $false))
}
# Asks for a folder; checked before it is saved. $need: a file pattern the folder must hold.
function Read-Folder([string]$key, [string]$what, [string]$need) {
    Write-Host ''
    Write-Host "  $what" -ForegroundColor White
    $now = Get-TomlPath $key
    Write-Host "  Now: $(if ($now) { $now } else { 'not set' })" -ForegroundColor DarkGray
    $dir = "$(Read-Host '  Folder (paste the path; Enter keeps it)')".Trim().Trim('"').TrimEnd('\')
    if ($dir -eq '') { return }
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) { Write-Host "  No folder $dir." -ForegroundColor Yellow; Read-Host '  Enter to go back' | Out-Null; return }
    $full = (Resolve-Path -LiteralPath $dir).Path.TrimEnd('\')
    if (($full + '\').StartsWith($root.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)) {
        Write-Host '  That folder is inside the VIctory folder, which VIctory refuses: pick one outside it.' -ForegroundColor Yellow; Read-Host '  Enter to go back' | Out-Null; return
    }
    if ($full.Contains("'")) { Write-Host "  A path with ' in it cannot go into victory.toml." -ForegroundColor Yellow; Read-Host '  Enter to go back' | Out-Null; return }
    if (-not (Get-ChildItem -LiteralPath $full -Filter $need -File -ErrorAction SilentlyContinue | Select-Object -First 1)) {
        Write-Host "  No $need in $full." -ForegroundColor Yellow; Read-Host '  Enter to go back' | Out-Null; return
    }
    Set-TomlPath $key $full
    Write-Host "  Saved in victory.toml: $key = '$full'" -ForegroundColor Green
    Start-Sleep -Milliseconds 900
}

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
    $gfx = @(Read-GraphicsTable)
    Write-Host '  Game graphics' -ForegroundColor White
    Show-Line 'G' 'Graphics settings' "$($presetNames[(Get-GraphicsPreset $gfx (Read-SettingsFile))]) (textures, shadows, detail, lighting, ray tracing)"
    Write-Host ''
    Write-Host '  Speed presets (console profile, resolution, FSR)' -ForegroundColor White
    for ($i = 0; $i -lt $presets.Count; $i++) {
        Write-Host ('  {0,2}  {1,-48}' -f ($i + 1), $presets[$i].Name) -NoNewline
        Write-Host $presets[$i].Fps -ForegroundColor DarkGray
    }
    Write-Host ''
    Write-Host '  Display, FSR + performance (pick a number to change it)' -ForegroundColor White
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
    Write-Host '  Folders (saved in victory.toml)' -ForegroundColor White
    $gameDir = Get-TomlPath 'game_dir'
    Show-Line 'F' 'Game folder' $(if ($gameDir) { $gameDir } else { 'not set: pick F before starting' })
    $ffxDir = Get-TomlPath 'fidelityfx_dir'
    Show-Line 'X' 'FidelityFX folder (FSR 4)' $(if ($ffxDir) { $ffxDir } else { 'not set (FSR 4 and frame generation stay off)' })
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
    elseif ($pick -eq 'G') {
        Save-SettingsFile
        Show-Graphics
        # Ray tracing is on both screens: what G saved wins.
        $f = Read-SettingsFile
        if ($f.Contains('VICTORY_MENU_RT')) { $o.RayTracing = $f.VICTORY_MENU_RT -ne '0' }
    }
    elseif ($pick -eq 'F') { Read-Folder 'game_dir' 'Game folder: the one with the game''s game_*.exe in it' 'game_*.exe' }
    elseif ($pick -eq 'X') { Read-Folder 'fidelityfx_dir' 'FidelityFX folder: AMD''s FidelityFX SDK DLLs (Kits\FidelityFX\signedbin)' 'amd_fidelityfx_upscaler_dx12.dll' }
    elseif ($pick -eq 'S') {
        $show = Get-More
        $file = Read-SettingsFile
        foreach ($k in $file.Keys) { if ($k -notlike 'VICTORY_MENU_*' -and $k -notlike 'VICTORY_FSR_*') { $show[$k] = $file[$k] } }
        & (Join-Path $PSScriptRoot 'play-amd.ps1') -Exe 'x' -Console $o.Console -Relay:$o.Relay -NoRayTracing:(-not $o.RayTracing) -More $show -ShowSettings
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
