# Starts this tree on an AMD card (tested on an RX 6700 XT 12 GB, 2026-11-27).
#   scripts\play-amd.ps1 -Exe <path of your own copy's executable>
#
# The default is what ran stably there: submissions are NOT sent ahead of the card (VICTORY_RELAY=0).
# With the relay (any stage) or VICTORY_LATE_WAIT alone, the card was lost (TDR, "a different device
# context") 40-75 s after the title starts loading, in 15 of 15 runs; without it, 0 of 4. See
# docs\run-amd-6700xt.md for every run.
#
# -Relay       submissions sent ahead with the relay at stage 2, as play.ps1 does (faster on NVIDIA; on the
#              6700 XT it crashed every time, and was hardly faster in the scenes where it did run)
# -Console     series-s (default: 1080p output, 4.6 fps against 3.1 in the first minutes of play, and steady)
#              or series-x (sharper; with -More @{VICTORY_OUTPUT='1920x1080'} it was as fast on average,
#              but with drops to 2 fps)
# -NoAmbient   turns the stand-in for the indirect light off (VICTORY_AMBIENT=0)
# -More        other settings: -More @{VICTORY_PANEL='1'}
param(
    [Parameter(Mandatory)][string]$Exe,
    [switch]$Relay,
    [ValidateSet('series-x', 'series-s')][string]$Console = 'series-x',
    [switch]$NoAmbient,
    # Ray tracing off (the title's structure builder not run): ~20.5 fps against ~11.8 with it (runs 134-135).
    [switch]$NoRayTracing,
    [hashtable]$More = @{},
    # Prints the settings the title would be started with, and starts nothing.
    [switch]$ShowSettings,
    # Starts nothing either: translates every shader into the cache and has the driver make every pipeline
    # earlier runs drew with, under these same settings (some of them change the translation, so the cache
    # only fits runs started with them). A draw whose pipeline is not made yet waits up to half a second a
    # frame and is then dropped: 177 s of a 24-minute Series S session went to that, in freezes of 100-400 ms
    # a frame where new places came into view, and what was dropped popped in late. Once after each new build
    # or driver; later passes only do what is new.
    [switch]$Prepare
)
$settings = @{
    VICTORY_TEXTURE_NO_WAIT = '1'; VICTORY_WIDE_BACK = '1'; VICTORY_CARD_REHASH_RUNS = '1'
    VICTORY_JOIN_COPIES = '1'; VICTORY_INDIRECT_WINDOW = '1'; VICTORY_CARD_STEPS = '2'
    VICTORY_INDIRECT_BATCH = '2'; VICTORY_MAP_THREADS = '1'; VICTORY_TITLE_PRIORITIES = '0'
    VICTORY_SHOW_AFTER = '1'; VICTORY_AMBIENT = '0.8'
    VICTORY_THIN = '1'; VICTORY_JOIN_PARTS = '8'; VICTORY_UPLOAD_AHEAD = '1'
    # The relay and sending ahead: off (see above).
    VICTORY_RELAY = '0'
    # A compute queue kept busy between submissions, so the driver keeps the card's clocks up: with the relay
    # off the card stands idle while each submission is prepared and clocks down. 5.3 -> 8.6 fps on the
    # 6700 XT (Series S), once it ran on this path too (host.rs).
    VICTORY_CARD_AWAKE = '1'
    # The title's 174 MB constants heap is read by the card where the title writes it: no copy of it to keep up
    # to date or compare after each submission (365 MB a frame compared on the CPU). 8.4 -> 8.9 fps on the 6700 XT.
    VICTORY_PORT_CONSTANTS = '1'
    # What shaders wrote to copies in the card's memory goes back into title memory as the relay lands it: one
    # pass a piece on several threads, beside the write watch's guards, and not sent up to the card again (the
    # card's compare keeps its hashes). Copying back 33 -> 10.5 ms a frame, 8.8 -> 12.6 fps on the 6700 XT
    # (runs 77-79).
    VICTORY_SYNC_LAND = '1'
    # More of the CPU's threads for landing, refreshes and views (defaults: a quarter of the logical processors,
    # at most 4 to 6). 11.8 -> 12.3 fps on a 20-thread CPU, copying back 13.8 -> 10 ms (runs 83-84).
    VICTORY_LAND_THREADS = '8'; VICTORY_WIDE_THREADS = '12'; VICTORY_VIEW_THREADS = '8'
    # Title buffers from 32 KiB on are copied in the card's memory (up to 1 GiB): in the PC's memory every
    # shader read of them crosses the bus. 4.5 -> 5.4 fps on the 6700 XT (Series S, relay off).
    VICTORY_CARD_BUFFERS_MIN_KB = '32'; VICTORY_CARD_BUFFERS_MB = '1024'
    # Breadcrumbs and page faults if the card is lost (the 8 GB launcher's 'faults' gives no breadcrumbs).
    VICTORY_D3D12_DRED = 'light'
    # Playing: no log at all, for the most frames (the frame lines, censuses and notes cost time on the
    # threads that make the frame). -More @{VICTORY_LOG='info'} brings them back; trials do that themselves.
    VICTORY_LOG = 'off'
    # Not set here, on purpose (play-8gb.ps1 sets them):
    #   VICTORY_FETCH_CHECK=1  a diagnostic that reads back what was sent up, every submission.
    #   VICTORY_POOL_BLOCK_MB / VICTORY_POOL_NO_GROW   for 8 GB; 12 GB has room for the defaults.
    VICTORY_PIPELINE_BOOK = '1'; VICTORY_POOL_FULLEST = '1'; VICTORY_SLOT_CHUNKS = '1'; VICTORY_CLEAN_STAMP = '1'
    # Texture slots waiting for more of their memory looked at every 250 ms at most (unset: up to ~4 s of passes,
    # 13-18 s measured): a texture first seen in part shown whole in 4.7 s on average, not 10.1 (runs 135, 139).
    VICTORY_TEXTURE_LOOK_MS = '250'
    # The texture upload pass gets 10 ms a frame (x3 with 1,024+ due) once the world is settled, not 6: on the
    # downtown route with RT, textures due 8,540 -> 1,245 and fps 15.7 -> 16.4 (A-B-B-A sa/sb, 2026-12-06).
    VICTORY_TEXTURE_STAGE_MS = '10'
    # Refreshes that copy nothing are told so on the refreshing threads from a high-water number per 64 KiB
    # (watch.rs NEWEST, from ReVIctory PR #443) before the page walk: Series X RT 14.9 vs 13.6 (q2) and 15.8 vs
    # 14.6 (q3), Series S RT 22.7 vs 22.2 (s2), 2026-12-10. Mode 1 (also in front, on the submitting thread)
    # lost, 14.0 vs 16.7 (qc). VICTORY_QUICK_CLEAN=0 for the walk alone, as before.
    VICTORY_QUICK_CLEAN = '2'
    # The title's batch culling programs (props, trees) skip their stores into the first 16 MiB of the title's
    # heap, where a rare burst of their adds lands on the title's own records and it crashes at +0x4e9b54a
    # (shader_cache.rs, from SandBar-developer 09909814 / ReVIctory c8e29fa7). Series X RT 16.0 vs 15.8 (cf,
    # within the spread); 2026-12-11 one crash there in 3 runs without, none in 16 with. =0: off.
    VICTORY_CULL_FLOOR_MB = '16'
}
if ($Relay) {
    $settings.VICTORY_RELAY = '2'; $settings.VICTORY_RELAY_COPY = '1'
    # The relay's loss on this card was the driver's 2 GiB segment of the PC's memory overflowing: each command
    # allocator's first 1 MiB of command memory lies there (runs 93-106, kernel traces). Fewer allocators alive:
    # host lists held only while recording, lists let go after 16 submissions not 64, at most 96 in the air and
    # 24 idle. ~1,100 -> ~510 host lists; stable for 6 min at 11.6 fps where relay-off ran 9 (run 106).
    # Then 192 idle and the lists' budget buffers kept (runs 122-124): host lists stop being made and let go
    # ~280 times a second (each new buffer is a residency call and a page-table update on the card), ~600
    # alive, 12.2 -> 13.7 fps.
    $settings.VICTORY_LAZY_HOSTS = '1'; $settings.VICTORY_BURY_LAG = '16'
    $settings.VICTORY_LATE_WAIT_LISTS = '160'; $settings.VICTORY_LIST_IDLE_MOST = '192'
    $settings.VICTORY_KEEP_BUDGETS = '1'
    # The lists' upload buffers kept for the next lists too, by size (run 126): new shared buffers ~44 -> ~4 a
    # second, 13.7 -> 21.6 fps. Each new buffer was a residency call and page-table work the card waited for.
    $settings.VICTORY_KEEP_UPLOADS = '1'
    # The heap-sync round asked for at the title's submit, so it runs while the submission waits in line: the
    # submitting thread's wait for the heaps' records 7.3 -> 2.1 ms, 21.6 -> 23.1 fps (run 128).
    $settings.VICTORY_PORT_JOURNAL = '1'
    # The guards' one lock off the title's write faults, and the title's descriptor writes marking their slots
    # (no per-frame look at every changed heap page): 23.1 -> 24.3 fps (run 129).
    $settings.VICTORY_PORT_GUARD = '1'; $settings.VICTORY_PORT_DESCRIPTORS = '1'
    # 128 lists in the air (not 96) once the churn was gone: ~545 host lists alive, 24.3 -> 25.9 fps (run 130).
    # 160 with ray tracing (Series X 1440p): the card idle behind the submitting thread 9.7 -> 3.3 ms a frame,
    # 94% busy, 12.1-12.9 -> 13.6 fps, 550 host lists alive (run 156; the segment-2 loss came near 1,000).
}
# Series X on a 1440p monitor: the title's own upscaler from 2/3 (about 1707x960) to 2560x1440 (run 132: the
# Series X profile at ~1632x918 ran ~21 fps against Series S's 25.9 at 1280x720, sharper; Series S's FidelityFX
# scale crashed the title above 2/3, run 131). -More @{VICTORY_OUTPUT='1920x1080'} for a 1080p screen.
if ($Console -eq 'series-x') { $settings.VICTORY_OUTPUT = '2560x1440' }
# The title's ray tracing: its structure builder runs (reflections and the rest right; without it they show what
# is left over). Stable, ~11.8 fps on Series X at 1440p (run 135).
if (-not $NoRayTracing) { $settings.VICTORY_BVH_BUILDER = '1' }
# The builder every 2nd frame (2026-12-05, runs bc1/bc2/bc4, Series S, minutes 4-7): 13.7 fps every frame, 16.1 every
# 2nd (the picture the same in screenshots), 19.7 every 4th (specks on characters). The launchers' and F1's
# RT STRUCTURE UPDATES line (VICTORY_BVH_BUILD_EVERY) changes it; F1 at once.
# Then every 16th with the top-level structure (the ~1,970 instances' TLAS) built every frame (2026-12-06, Series S,
# downtown, minutes 4-7, 3 interleaved runs each): every 16th 22.46 fps, every 16th + top level every frame 21.93,
# every 8th + top level 20.03. The top level every frame takes away the crosshatch over plazas and water seen with
# the builder every Nth frame (recordings vt8b/vt8c) for ~2%. VICTORY_BVH_TLAS_EVERY_FRAME=0 leaves it out.
# Then every 32nd with the title's b0fc38d3 stage (it takes in newly streamed structures, about one frame in
# three, never sent again) run in every frame (2026-12-07, Series S, downtown, minutes 4-7, 3 interleaved runs
# each, all stable): every 16th 22.78 fps, every 32nd + VICTORY_BVH_KEEP_PREP=1 23.76, lows 12.3 fps against
# 5.4-8.5. Without KEEP_PREP every 32nd left a screen-door grid where new things stream in (recording vqe: 4
# of 13 sampled times; vkp with it: 1). Every 64th gained nothing more (23.65 against 23.51).
if (-not $NoRayTracing) {
    $settings.VICTORY_BVH_BUILD_EVERY = '32'; $settings.VICTORY_BVH_TLAS_EVERY_FRAME = '1'; $settings.VICTORY_BVH_KEEP_PREP = '1'
}
# Series S with ray tracing: the settings every winning run above had (the RT mix, 2026-12-06): DirectStorage
# workers below normal priority, 2 shadow cascades, low volumetrics, no extra shadows or grass shadows, the window
# drawn first, range locks, and the pool's free room reused in blocks without growing (the room pair).
# Every 16th + mix 23.58 fps against 17.5 with the builder every 2nd alone.
if (-not $NoRayTracing -and $Console -eq 'series-s') {
    $settings.VICTORY_DSTORAGE_PRIORITY = '-2'; $settings.VICTORY_SHADOW_CASCADES = '2'
    $settings.VICTORY_LOW_VOLUMETRIC = '1'; $settings.VICTORY_SHADOW_EXTRAS = '0'; $settings.VICTORY_GRASS_SHADOWS = '0'
    $settings.VICTORY_WINDOW_FIRST = '1'; $settings.VICTORY_MAPPING_RANGES = '1'
    $settings.VICTORY_ROOM_IN_BLOCKS = '256'; $settings.VICTORY_POOL_NO_GROW = '1'; $settings.VICTORY_PIPELINE_WAIT_MS = '30'
}
# With ray tracing the waits of the title's barrier groups that follow only reads and come before no buffer write
# are left out (VICTORY_GROUP_SKIP; the write-after-read waits kept, VICTORY_GROUP_SKIP_WAR), the picture right (gwb).
# Series S, minutes 4-7: 17.4 fps on average over six runs against 17.1 over three without (2026-12-05): within
# the noise of ray-tracing runs. Kept on at the user's choice. The RT BARRIER SKIP line changes it.
if (-not $NoRayTracing) { $settings.VICTORY_GROUP_SKIP = '1' }
# With the relay and ray tracing, 48 lists in the air, not 160 (2026-11-29, OBS recordings of the Series X
# ray-traced boat cutscene, one-frame artifacts counted frame by frame): with 96-160, characters' meshes burst
# into slabs, the camera smeared and the light jumped for a frame, 34-128 times in 4 minutes; with 48 (twice)
# and 8, none. 12.2 -> 9.2-9.9 fps there, the longest frame 1,416 -> 552 ms. Not the uploads kept, the ports,
# the fetch check, the copy queue or the constants read in place (each tried off: as many artifacts).
# Without ray tracing (Series S) 160 had 1 such frame in 4 minutes, as 48 did, at 23.3 fps against 17.5.
# Then 64 (runs rtx16-17): none either, 11.3 and 9.9 fps against 9.2-9.9 with 48.
# Series S with ray tracing (run rts3): 64 had 1 such frame, as 160 did (rts2), at 12.2 fps against 16-18: for Series X only.
# The cause underneath, found in another fork (AvatarManz #434 by Jake, card_steps.rs `late`): the title
# writes some constant buffers again after a submission that reads them was sent, and a submission sent
# far ahead read the old bytes (skinned meshes thrown off). Those places are now learned at landing and a
# submission with a fill there waits (VICTORY_CARD_STEPS_LEARN, on). With it, 160 lists again (run fk8,
# OBS recording): no such frame in 4 minutes, 10.4 fps against 7.8-9.2 with 64 (fk5, fk6).
# It costs where nothing needed it: Series S without ray tracing 22.0 fps with it off (fk10), 17.4 on (fk9).
# So it is on only for Series X with ray tracing and the relay, where it replaces the 64 cap; off elsewhere.
# VICTORY_CARD_STEPS_LEARN=0 there brings the artifacts back, and the cap with it.
if ($Relay -and -not $NoRayTracing -and $Console -eq 'series-x') {
    if ($More['VICTORY_CARD_STEPS_LEARN'] -eq '0') { $settings.VICTORY_LATE_WAIT_LISTS = '64' }
    # The fills on learned places are done by a thread of ours once the card has run what came before, with the
    # queue waiting on our fence, not the submitting thread (VICTORY_LATE_FILLS=2, host.rs late_fills): downtown,
    # minutes 4-7, default RT 13.01 -> 15.42 fps (xl, sl series), HW RT mix 13.67 -> 16.59 / 16.91 / 16.96 (l2, lz,
    # rb); the thread stood 9-22 ms a frame instead of 31-47; 25 min stable (lflong); no thrown-off mesh recorded
    # (rl2). Not Series S: its thread hardly stands there (1-3 ms), 21.50 against 22.29 (sl). VICTORY_LATE_FILLS=0
    # in -More turns it off.
    if (-not $More.Contains('VICTORY_LATE_FILLS')) { $settings.VICTORY_LATE_FILLS = '2' }
    # Every stage's root constants ahead of its root views (VICTORY_ROOT_CONSTANTS_FIRST=1, larp 4f8d3968 / #5401),
    # so the per-draw constants stay in the card's user-data registers instead of being spilled behind the views:
    # downtown, minutes 4-7, 15.07 -> 16.17 (rs) and 15.23 -> 16.49 (r2) with VICTORY_ROOT_DENY_UNUSED=1 too, the
    # card waited on ~10 ms a frame instead of 15-25; alone 16.61 against 15.96 for both (r3), so the deny flags stay
    # off. Not Series S: it hardly waits on the card (~1 ms), 21.7-23.2 either way (rt, rt2). VICTORY_ROOT_CONSTANTS_FIRST=0
    # in -More turns it off. Not with hardware ray tracing (VICTORY_HW_RT=1): with it on, 2 of 3 HW RT mix runs lost
    # the device in their first minute (hc: a removal, and a page fault in freed memory with "no host list for a
    # state prelude"), none of 3 with it off nor any HW RT run before; the cause is not found yet.
    if (-not $More.Contains('VICTORY_ROOT_CONSTANTS_FIRST') -and $More['VICTORY_HW_RT'] -ne '1') {
        $settings.VICTORY_ROOT_CONSTANTS_FIRST = '1'
    }
} elseif ($More['VICTORY_FSR_FRAMEGEN'] -eq '1' -and $Console -eq 'series-x') {
    # With AMD frame generation (VICTORY_FSR_FRAMEGEN=1, the 4K FSR profile) each thrown-off mesh is shown twice
    # (the generated frame is made from it): at ultra performance 34-63 such frames in four minutes without the
    # learned places (fu1, fu2), 1 with them (fu3, the start-up flash), at about 8% of the rendered frame rate.
    # Not on Series S (FSR quality + frame generation, no ray tracing): 18.2 rendered fps with them (sq2), 22.8
    # without (sq3), no thrown-off mesh in either recording.
    $settings.VICTORY_CARD_STEPS_LEARN = '1'
} else { $settings.VICTORY_CARD_STEPS_LEARN = '0' }
# Without ray tracing the bytes sent up to card copies go on a copy queue of their own (VICTORY_UP_QUEUE=1, upq.rs):
# Series S 23.6, 23.6, 23.9, 24.0 fps (uq1, uq2, uqa, pc1) against 23.0-23.5, the slowest tenth 14.2-16.7 against 14.9,
# the picture unchanged (recorded, uqa). With ray tracing no gain (Series X 9.8 against 10.4, xq1): left as it was.
if ($NoRayTracing) { $settings.VICTORY_UP_QUEUE = '1' }
# Series X with ray tracing: our submitting thread is the limit there, a core of its own (runs xl1, xp0, xc1: 9.9-11.5 fps
# against 9.3, the slowest tenth 5.6-6.9 against 3.5-4.1). Not Series S: there it cost (rpf1 15.9 fps, rpf2 without 19.9).
if (-not $NoRayTracing -and $Console -eq 'series-x' -and -not $settings.Contains('VICTORY_LANE_CORE')) { $settings.VICTORY_LANE_CORE = '1' }
# Without ray tracing the texture pass does not triple its budget for a backlog (VICTORY_TEXTURE_CATCHUP=0):
# Series S 24.4 and 24.8 fps (tc0, tc1) against 24.0 (pc1), the slowest tenth 17.6 and 18.1 against 14.2, frames over
# 100 ms 102 and 130 against 177 in four minutes, the same picture (recorded). With ray tracing worse (tcx): left on.
if ($NoRayTracing) { $settings.VICTORY_TEXTURE_CATCHUP = '0' }
# Without ray tracing: the card-side buffers the CPU only writes go to ReBAR memory (VICTORY_PC_MEMORY), the window
# and upload switches on. Series S 29.4 fps (all1, at the cap) against 27.5; Series X A-B-B-A 22.67 / 22.91 against
# 21.51 / 21.76 (xa1-xa4), picture clean (recorded, xrec3). Not WINDOWS_OWN (black faces, slower alone).
# With ray tracing: no gain (m1-m6). 2026-12-04: off by default again: the user found play while moving around worse and
# the picture worse, and one session ended with the device removed (0x887A0001) at 83 min. VICTORY_REBAR_SET=1 (the
# launcher's ReBAR memory option) turns them on.
if ($NoRayTracing -and $More.VICTORY_REBAR_SET -eq '1') {
    $settings.VICTORY_PC_MEMORY = '1'; $settings.VICTORY_PC_MEMORY_BAR_MB = '2048'; $settings.VICTORY_WINDOWS_BAR_MB = '1024'
    $settings.VICTORY_WINDOW_KB = '1024'; $settings.VICTORY_TEXTURE_HASH_EVERY = '64'; $settings.VICTORY_NULL_COPY = '1'
    $settings.VICTORY_SEND_CHANGED = '1'; $settings.VICTORY_QUIET_WAITS = '1'; $settings.VICTORY_GROUP_NARROW = '1'
}
if ($NoAmbient) { $settings.VICTORY_AMBIENT = '0' }
foreach ($k in $More.Keys) { $settings[$k] = $More[$k] }
if ($ShowSettings) { $settings.GetEnumerator() | Sort-Object Name | Format-Table -AutoSize | Out-String | Write-Host; "console: $Console"; return }

$victory = Join-Path $PSScriptRoot '..\target\diag\victory.exe'
if (-not (Test-Path $victory)) { Write-Host "No $victory. Build it first (README.md)."; exit 1 }
if (-not (Test-Path $Exe)) { Write-Host "No $Exe."; exit 1 }
$paths = 'VICTORY_CONFIG', 'VICTORY_GAME_DIR', 'VICTORY_CACHE_DIR', 'VICTORY_DATA_DIR', 'VICTORY_FIDELITYFX_DIR'
Get-ChildItem Env:VICTORY_* | Where-Object { $_.Name -notin $paths } | ForEach-Object { Remove-Item "Env:$($_.Name)" }
foreach ($k in $settings.Keys) { Set-Item "Env:$k" $settings[$k] }
if (-not $env:VICTORY_CACHE_DIR) { $env:VICTORY_CACHE_DIR = Join-Path $env:LOCALAPPDATA 'victory-belobug\cache' }
$Exe = (Resolve-Path $Exe).Path
Push-Location (Join-Path $PSScriptRoot '..')   # victory.toml is looked for here
# victory.exe logs to stderr: under a caller's 'Stop' (the menu) Windows PowerShell 5.1 turns its first log
# line into a terminating error and the game is stopped at once.
$ErrorActionPreference = 'Continue'
if ($Prepare) {
    $archives = Split-Path $Exe
    try {
        Write-Host "1/2 Translating every shader in $archives (a few minutes; done ones are skipped)..."
        & $victory shaders $archives
        Write-Host '2/2 Making the pipelines earlier runs drew with (goes on where it stopped)...'
        & $victory warm --used
        Write-Host 'Prepared.'
    } finally { Pop-Location }
    return
}
try { & $victory run $Exe --console $Console --execute } finally { Pop-Location }
