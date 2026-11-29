# Starts this tree on an 8 GB card: scripts\play.ps1's settings, plus the Series S profile, title buffers
# from 64 KiB on copied in the card's memory (up to 1 GiB), small texture blocks, the fetch check, and a
# cache folder of this tree's own (another fork's translated shaders are not this translator's).
#   scripts\play-8gb.ps1 -Exe <path of your own copy's executable>
# -Ports   the renderer patches to turn on, by number: 2, 6, 7 are the ones that did not slow an NVIDIA card
#          in the reports (1 and 5 read title memory in place, which waits on the bus there). Default: none.
# -Output  the size the title puts out (1920x1080, 1280x720 ...); its README gives it for the Series X profile.
# -More    other settings: -More @{VICTORY_PANEL='1'}
param(
    [Parameter(Mandatory)][string]$Exe,
    [ValidateSet(1, 2, 5, 6, 7)][int[]]$Ports = @(),
    [string]$Output,
    [string]$Console = 'series-s',
    [hashtable]$More = @{}
)
$settings = @{
    VICTORY_TEXTURE_NO_WAIT = '1'; VICTORY_RELAY = '2'; VICTORY_WIDE_BACK = '1'; VICTORY_CARD_REHASH_RUNS = '1'
    VICTORY_JOIN_COPIES = '1'; VICTORY_INDIRECT_WINDOW = '1'; VICTORY_RELAY_COPY = '1'; VICTORY_CARD_STEPS = '2'
    VICTORY_INDIRECT_BATCH = '2'; VICTORY_MAP_THREADS = '1'; VICTORY_TITLE_PRIORITIES = '0'; VICTORY_CARD_AWAKE = '1'
    VICTORY_SHOW_AFTER = '1'; VICTORY_AMBIENT = '0.8'; VICTORY_D3D12_DRED = 'faults'
    VICTORY_THIN = '1'; VICTORY_JOIN_PARTS = '8'; VICTORY_UPLOAD_AHEAD = '1'
    # Title buffers from 64 KiB on are copied in the card's memory (up to 1 GiB): in the PC's memory every
    # shader read of them crosses the bus.
    VICTORY_CARD_BUFFERS_MIN_KB = '32'; VICTORY_CARD_BUFFERS_MB = '512'; VICTORY_FETCH_CHECK = '1'
    # Texture blocks of 16 MiB, and none made from 85 % of the card's budget on: with blocks of 64 MiB
    # 3,584 MB of them held 1,726 MB of textures, and 1,571 textures were refused for want of room.
    VICTORY_POOL_BLOCK_MB = '8'; VICTORY_POOL_NO_GROW = '1'
    # Without this an NVIDIA card (no raw twins in its view heap) gets a copy of its own for some 2,500 buffer views
    # a frame, and the title's threads wait for that pass: 308 ms a frame with it, 112 without, on an RTX 5060.
    VICTORY_VIEW_BYTES = '0'
    # Runs write down the pipelines they made, so that "victory warm --used" can make them ahead after a new build.
    VICTORY_PIPELINE_BOOK = '1'
    # Textures cut from the fullest block with room (a block with little in it empties and goes back to the card);
    # tables of descriptor slots carved from a run of the list's own (6.8 ms a frame of searching became 1.2);
    # refreshes that copy nothing answered by a stamp on the copy (6,192 of 10,198 a frame).
    VICTORY_POOL_FULLEST = '1'; VICTORY_SLOT_CHUNKS = '1'; VICTORY_CLEAN_STAMP = '1'
}
$names = @{ 1 = 'CONSTANTS'; 2 = 'DESCRIPTORS'; 5 = 'CBV'; 6 = 'GUARD'; 7 = 'JOURNAL' }
foreach ($p in $Ports) { $settings["VICTORY_PORT_$($names[$p])"] = '1' }
if ($Output) { $settings.VICTORY_OUTPUT = $Output }
foreach ($k in $More.Keys) { $settings[$k] = $More[$k] }

$victory = Join-Path $PSScriptRoot '..\target\diag\victory.exe'
if (-not (Test-Path $victory)) { Write-Host "No $victory. Build it first (README.md)."; exit 1 }
if (-not (Test-Path $Exe)) { Write-Host "No $Exe."; exit 1 }
Get-ChildItem Env:VICTORY_* | ForEach-Object { Remove-Item "Env:$($_.Name)" }
foreach ($k in $settings.Keys) { Set-Item "Env:$k" $settings[$k] }
$env:VICTORY_CACHE_DIR = Join-Path $env:LOCALAPPDATA 'victory-belobug\cache'
$Exe = (Resolve-Path $Exe).Path
Push-Location (Join-Path $PSScriptRoot '..')   # victory.toml is looked for here
try { & $victory run $Exe --console $Console --execute } finally { Pop-Location }
