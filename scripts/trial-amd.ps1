# A test run for this card (scripts\play-amd.ps1 with extra settings): starts the title, presses Enter at the
# first screen, and waits until it crashes or has run -Minutes past Enter, then closes it and prints one line.
#   scripts\trial-amd.ps1 -Name run82 -Console series-s -Minutes 5 -Settings 'VICTORY_KEYS=30:Enter,40:Enter;VICTORY_RELAY=2'
# Logs: %LOCALAPPDATA%\victory-belobug\logs\trials\<Name>.log
# -Victory <exe> (with -Bare): another build's victory.exe, run from its own folder.
param([string]$Name, [string]$Settings = '', [int]$Minutes = 4, [switch]$Bare, [string]$Console = 'series-x', [string]$Victory = '', [switch]$Relay, [switch]$NoRayTracing, [string]$Route = '')
# Logs hold the title's data: outside this tree (docs\asset-policy.md).
$dir = Join-Path $env:LOCALAPPDATA 'victory-belobug\logs\trials'
New-Item -ItemType Directory -Force $dir | Out-Null
$log = Join-Path $dir "$Name.log"
$more = @{}
foreach ($kv in ($Settings -split ';' | Where-Object { $_ })) { $k, $v = $kv -split '=', 2; $more[$k.Trim()] = $v.Trim() }
# -Route downtown|drive: the fixed benchmark route (VICTORY_BENCH_ROUTE), the same places every run.
if ($Route) { $more['VICTORY_BENCH_ROUTE'] = $Route }
# Trials read the log (frame rate, crashes): it stays on here, though playing turns it off.
if (-not $more.Contains('VICTORY_LOG')) { $more['VICTORY_LOG'] = 'info' }
# The F1 menu in a trial saves to a file of the trial's own, not to the settings the launcher plays with.
if (-not $more.Contains('VICTORY_MENU_FILE')) { $more['VICTORY_MENU_FILE'] = Join-Path $dir "$Name.settings.txt" }
Add-Type -Namespace W -Name K -MemberDefinition @'
[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, System.UIntPtr extra);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr h);
[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
'@ -ErrorAction SilentlyContinue
$repo = Split-Path $PSScriptRoot -Parent
# The title's executable: game_*.exe in [paths].game_dir of victory.toml, or VICTORY_GAME_DIR.
$gameDir = $env:VICTORY_GAME_DIR
if (-not $gameDir) {
    $line = Get-Content (Join-Path $repo 'victory.toml') | Where-Object { $_ -match '^\s*game_dir\s*=' } | Select-Object -First 1
    if ($line -match "=\s*['""](.+?)['""]") { $gameDir = $Matches[1] }
}
$gameExe = (Get-ChildItem $gameDir -Filter 'game_*.exe' -File | Select-Object -First 1).FullName
$bareFlag = $Bare.IsPresent
$job = Start-Job -ScriptBlock {
    param($repo, $more, $log, $bare, $console, $gameExe, $victory, $flags)
    Set-Location $repo
    if ($bare) {
        # Only the given settings (and where the files are): no launcher defaults.
        $keep = 'VICTORY_CONFIG', 'VICTORY_GAME_DIR', 'VICTORY_CACHE_DIR', 'VICTORY_DATA_DIR', 'VICTORY_FIDELITYFX_DIR'
        Get-ChildItem Env:VICTORY_* | Where-Object { $_.Name -notin $keep } | ForEach-Object { Remove-Item "Env:$($_.Name)" }
        foreach ($k in $more.Keys) { Set-Item "Env:$k" $more[$k] }
        if (-not $env:VICTORY_CACHE_DIR) { $env:VICTORY_CACHE_DIR = Join-Path $env:LOCALAPPDATA 'victory-belobug\cache' }
        if ($victory) { Set-Location (Split-Path (Split-Path (Split-Path $victory))) } else { $victory = '.\target\diag\victory.exe' }
        & $victory run $gameExe --console $console --execute *>&1 | Out-File -Encoding utf8 -Width 4096 $log
    } else {
        & .\scripts\play-amd.ps1 -Exe $gameExe -More $more -Console $console @flags *>&1 | Out-File -Encoding utf8 -Width 4096 $log
    }
} -ArgumentList $repo, $more, $log, $bareFlag, $Console, $gameExe, $Victory, @{ Relay = $Relay.IsPresent; NoRayTracing = $NoRayTracing.IsPresent }
$start = Get-Date; $p = $null
while (-not $p -and (Get-Date) -lt $start.AddMinutes(4)) { Start-Sleep 2; $p = Get-Process victory -ErrorAction SilentlyContinue | Where-Object { $_.StartTime -gt $start.AddSeconds(-5) -and $_.MainWindowTitle -match 'fps' } | Select-Object -First 1 }
if (-not $p) { "$Name : no game window"; Stop-Job $job; return }
$until = (Get-Date).AddMinutes(3)
while ((Get-Date) -lt $until) { $p.Refresh(); if ($p.HasExited) { break }; if ($p.MainWindowTitle -match ' (11|13) draws') { break }; Start-Sleep 2 }
Start-Sleep 3
$presses = @()
for ($i = 0; $i -lt 10 -and -not $p.HasExited; $i++) {
    $p.Refresh(); if ($p.MainWindowTitle -notmatch ' (11|13) draws') { break }
    # A bare Alt tap first: Windows refuses to hand the foreground over while another window (an app that just
    # showed something) holds it, and a key event lifts that lock (focus=False otherwise, stuck at the title).
    [W.K]::keybd_event(0x12, 0x38, 0, [UIntPtr]::Zero); [W.K]::keybd_event(0x12, 0x38, 2, [UIntPtr]::Zero)
    $ws = New-Object -ComObject WScript.Shell; $null = $ws.AppActivate($p.Id); [W.K]::SetForegroundWindow($p.MainWindowHandle) | Out-Null; Start-Sleep -Milliseconds 300
    [W.K]::keybd_event(0x0D, 0x1C, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 450; [W.K]::keybd_event(0x0D, 0x1C, 2, [UIntPtr]::Zero)
    Start-Sleep 6; $p.Refresh()
    $focused = [W.K]::GetForegroundWindow() -eq $p.MainWindowHandle
    $screen = $p.MainWindowTitle -replace '.*ms/frame ', ''
    $presses += @("focus=$focused screen=$screen")
}
$entered = Get-Date
# Afterburner's sensors every 2 s while it plays (what its overlay shows: framerate and frame time, the card's
# usage, power, clocks, temperatures, fan and memory, the CPU's usage, clock, power and temperature, RAM), live
# in <Name>.sensors.txt (scripts\ab-sensors.ps1).
$sensorsLog = Join-Path $dir "$Name.sensors.txt"
Remove-Item $sensorsLog -ErrorAction SilentlyContinue
$sensorsMatch = '^Framerate$|^Frametime$|^GPU usage$|^Power$|^Core clock$|^Memory clock$|^GPU temperature$|^GPU temperature 2$|^Fan speed$|^Memory usage$|^CPU usage$|^CPU clock$|^CPU power$|^CPU temperature$|^RAM usage$'
$sensors = Start-Job -ScriptBlock { param($s, $sec, $out, $m) & $s -Seconds $sec -Every 2 -Match $m *>&1 | ForEach-Object { $_; $_ | Out-File -Append -Encoding utf8 $out } } -ArgumentList (Join-Path $PSScriptRoot 'ab-sensors.ps1'), ($Minutes * 60), $sensorsLog, $sensorsMatch
"$Name presses: " + ($presses -join ' | ')
$titles = @()
while (-not $p.HasExited -and (Get-Date) -lt $entered.AddMinutes($Minutes)) { Start-Sleep 3; $p.Refresh(); if ($p.MainWindowTitle -match '([\d.]+) fps') { $titles += $Matches[1] } }
$alive = -not $p.HasExited
if ($alive) { Stop-Process -Id $p.Id -Force; Start-Sleep 3 }
Wait-Job $job -Timeout 20 | Out-Null; Remove-Job $job -Force
Stop-Job $sensors -ErrorAction SilentlyContinue; Remove-Job $sensors -Force -ErrorAction SilentlyContinue
$samples = if (Test-Path $sensorsLog) { Get-Content $sensorsLog | Select-Object -Skip 15 } else { @() }   # past the first 30 s
$avg = foreach ($k in 'Framerate', 'Frametime', 'GPU usage', 'Power', 'Core clock', 'Memory clock', 'GPU temperature', 'GPU temperature 2', 'Fan speed', 'Memory usage', 'CPU usage', 'CPU clock', 'CPU power', 'CPU temperature', 'RAM usage') {
    # (the number with its unit right after it: "GPU temperature 2 46C" is not "GPU temperature" 2)
    $v = $samples | ForEach-Object { if ($_ -match "(^|\| |  )$k ([\d.]+)[^\d.\s|]") { [double]$Matches[2] } }
    if ($v) { $m = $v | Measure-Object -Average -Minimum -Maximum; '{0} {1:0.#} ({2:0.#}-{3:0.#})' -f $k, $m.Average, $m.Minimum, $m.Maximum }
}
"$Name Afterburner averages, (low-high) ($(@($samples).Count) samples): $($avg -join ', ')"
$text = Get-Content $log -Raw
$fps = ([regex]::Matches($text, '(\d+\.\d) fps, (\d+\.\d) ms/frame') | Select-Object -Last 8 | ForEach-Object { $_.Groups[1].Value }) -join ' '
$inGame = ([regex]::Matches($text, '(\d+) draws/frame') | Where-Object { [int]$_.Groups[1].Value -gt 500 }).Count
$crash = if ($text -match 'host GPU failure') { 'CRASHED' } elseif ($inGame -eq 0) { 'NEVER ENTERED THE GAME (title screen only)' } elseif ($alive) { "STABLE for $Minutes min past Enter" } else { 'EXITED (other)' }
"$Name window fps (last 8): $(($titles | Select-Object -Last 8) -join ' ')"
"$Name [$Settings] : $crash ; ran $([int]((Get-Date) - $entered).TotalSeconds) s past Enter ; last fps: $fps"
