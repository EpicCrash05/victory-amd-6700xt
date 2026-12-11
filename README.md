# VIctory for AMD (RX 6700 XT) — work in progress

A work-in-progress build of [VIctory](https://github.com/Marvisak/VIctory), a
compatibility layer that runs an Xbox Series title natively on Windows from
files the user supplies. This one is tuned for an AMD Radeon RX 6700 XT 12 GB
(RDNA 2): a numbered launcher, an in-game settings menu, shaders and pipelines
made ahead, and the title's ray tracing.

**This repository contains no game files, code or assets.** You need your own
copy of the game. It is not affiliated with or endorsed by the game's
developer or publisher.

## Building and playing

### What you need

- Windows 10 or 11 (x64), a CPU with AVX2, and a Direct3D 12 GPU with shader model 6.6 and mesh
  shaders. The settings here are tuned for an AMD Radeon RX 6700 XT 12 GB.
- Your own dump of the title (the folder with its `game_*.exe`). Nothing of the game is in this
  repository.
- Git, Rust and the MSVC build tools. If you don't have them, in PowerShell:

  ```powershell
  winget install --id Git.Git -e
  winget install --id Rustlang.Rustup -e
  winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
  ```

  Open a new PowerShell window afterwards. The Rust version is pinned in `rust-toolchain.toml`;
  rustup fetches it on the first build.

### Set it up (once)

```powershell
git clone https://github.com/EpicCrash05/victory-amd-6700xt.git
cd victory-amd-6700xt
copy victory.example.toml victory.toml
notepad victory.toml
```

In `victory.toml`, set `game_dir` to your dump and, if you like, `cache_dir` and `data_dir`. Every
path must be outside the repository folder. For the FSR 4 upscaler, also set `fidelityfx_dir`; for
the trainer, `mod_menu_dir` (see Mod menu below).

### Build it

You don't have to build by hand: `Play.cmd`, `Launcher.cmd` and the VIctory Launcher build the layer
the first time they start it (a few minutes). To build it yourself, from the repository folder:

```powershell
$env:CARGO_PROFILE_DIAG_LTO = 'thin'; $env:CARGO_PROFILE_DIAG_CODEGEN_UNITS = '1'; $env:RUSTFLAGS = '-C target-cpu=native'
cargo build --locked --profile diag -p victory --features diagnostics
```

That makes `target\diag\victory.exe`. The VIctory Launcher is its own small program
(`cd launcher-app`, then `cargo build --release`); `VIctory Launcher.cmd` builds it the first time.

**After an update** (`git pull`), build again: `Play.cmd -Build`, the rebuild option in
`Launcher.cmd`, or the commands above. Then make the shaders ahead again (**P**, below).

### Start the game

Three ways, all with the same settings (they share
`%LOCALAPPDATA%\victory-belobug\victory-settings.txt`):

- **`VIctory Launcher.cmd`**: a game library window with the game's art; pick options and press Play.
- **`Launcher.cmd`**: a numbered menu in a console window.
  - **1-4**: the presets in the Status table below; **5-10**: console, ray tracing, output, render scale,
    relay and rebuild, one by one; the graphics screen has every setting (the same list as F1).
  - **P**: make every shader and pipeline ahead for the options picked (a few minutes). Do it once
    after each new build or graphics driver, and once for each preset you play: without it the game
    freezes for up to half a second where new things come into view.
  - **S**: show the settings the game would start with; **Enter**: start.
- **`Play.cmd`**: starts at once with the tested settings (`Play.cmd -Build` rebuilds first).

Press Enter at the game's first screen. Playing runs with all logging off; the log of the last start
is in `%LOCALAPPDATA%\victory-belobug\logs`.

**Ray tracing.** Turn it on with the ray tracing option (Series S with ray tracing is the tested
preset on this card). Two settings under Lighting make it faster and are on by default with it:
**RT STRUCTURE UPDATES** (every 2nd frame; every frame looks the same but is slower, every 4th is
faster with specks on moving people) and **RT BARRIER SKIP** (on; turn it off if you see flicker).

### Mod menu (optional)

The launchers can load the **gta6master** trainer once the game reaches gameplay (Insert opens it
in the game). It is a separate project, not part of VIctory, made for the Xbox Series build 1.0.2.1:
[oakboat/gta6master](https://github.com/oakboat/gta6master). To build it you need CMake 3.24 or
later (`winget install --id Kitware.CMake -e`) and the MSVC build tools from above. In PowerShell,
from a folder outside this repository:

```powershell
git clone https://github.com/oakboat/gta6master.git
cd gta6master
cmake -S . -B build -G "Visual Studio 17 2022" -A x64 -DBUILD_TESTING=OFF
cmake --build build --config Release --parallel
cmake --install build --config Release --prefix D:\victory-data\gta6master
```

Use any folder you like for `--prefix`; it ends up with `gta6master-cli.exe`, `gta6master.dll` and
`gta6master.exe`. (The project's GitHub Actions page also has ready builds, under Actions, Windows
build, Artifacts.)

Then tell VIctory where it is. In `victory.toml`, under `[paths]`:

```toml
mod_menu_dir = 'D:\victory-data\gta6master'
```

(or put the three files in `mods\gta6master` inside this folder, the default, or set the
`VICTORY_MOD_MENU_DIR` environment variable). Turn it on with **Mod menu (gta6master)** in the VIctory Launcher or
option **18** in `Launcher.cmd`, start the game, and press **Insert** once you are in Story Mode.
Without the launcher, start the game, run `gta6master.exe`, pick the VIctory window and click
**Inject DLL**. If nothing happens, `mod-menu.log` in `%LOCALAPPDATA%\victory-belobug\logs` says
why (for example "No mod menu: gta6master-cli.exe and gta6master.dll are not in ...").

### In the game

- **F1**: the settings menu. Up/Down pick, Left/Right change, Enter does it,
  Esc closes. The same choices as the launcher (console, ray tracing, output,
  render scale, relay), the stats panel, the light estimate, how long a frame
  waits for a shader being made, and the main speed switches. A change is saved
  at once to `%LOCALAPPDATA%\victory-belobug\victory-settings.txt` and applies
  at the next start (lines marked LIVE at once); **SAVE AND RESTART NOW** does
  that for you, and **PREPARE SHADERS + PIPELINES** makes them ahead and starts
  the game again. The game sees no keyboard while the menu is open (a pad
  still works).
- **F3**: the stats panel (frame rate, frame time, GPU, VRAM, RAM, CPU).


## Credits

This is a tree of other people's work with more on top.

- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and its
  contributors is the base of everything here: the loader, the runtime
  services, the Direct3D 12 back end and the shader recompiler. Licensed
  GPL-3.0-or-later; so is this.
- **[myokex/victory-amd](https://github.com/myokex/victory-amd)**: the AMD fork
  this one's README is modelled on; the guard over every view of a page (with
  Spexivus, joroyt and tightfall), and Joshua Odom's reads into title memory.
- **[arnoudstorm/VIctory-cycle-vi](https://github.com/arnoudstorm/VIctory-cycle-vi)**:
  the F1 settings menu and its font, adapted here for this launcher's AMD
  choices.
- **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**:
  the AMD-tuned tree this line of work started from; the ambient light idea,
  pipeline workers, and work by romainhedouin.
- **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**,
  **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)** (and the
  people whose pull requests it carries), **[DexNom/VIctory](https://github.com/DexNom/VIctory)**
  (ray tracing fixes, cube gradients, sparse textures, the PC FidelityFX bridge)
  and **[FQY55kai/ZJOU-VICTORY](https://github.com/FQY55kai/ZJOU-VICTORY)**.
- **Geckomacabre** and **cxy0072019-sketch**: the texture read-back.
- **[SandBar-developer/VIctory-SandBar](https://github.com/SandBar-developer/VIctory-SandBar)**: late fills,
  adapted here as `VICTORY_LATE_FILLS`; **ballsimulation** (as carried by
  [brendanbell87/VIctory-Neo](https://github.com/brendanbell87/VIctory-Neo)): the lazy compare.
- **[ilgusmanoff/ReVIctory-RU](https://github.com/ilgusmanoff/ReVIctory-RU)** and ReVIctory PR #443: the
  quick-clean check (`VICTORY_QUICK_CLEAN`) and the safe-copy routine (`VICTORY_SMALL_COPY_KB`, off).
- **larp** (the git.gtahub.st larp tree, 4f8d3968 / #5401 by SnakeD): AMD root signatures, adapted here as
  `VICTORY_ROOT_CONSTANTS_FIRST` and `VICTORY_ROOT_DENY_UNUSED`.
- **SandBar-developer** (09909814) and **ReVIctory** (c8e29fa7): the cull floor (`VICTORY_CULL_FLOOR_MB`).
- **[XCL](https://github.com/ivall/xcl)** (GPL-2.0-only) was read for how the
  same title behaves under another layer; no code of it is here.
- This build's changes were made with [Claude Code](https://claude.com/claude-code).

## Status (2026-12-11, morning)

Tested on one machine: Windows 11, AMD Radeon RX 6700 XT 12 GB (ReBAR on), a
20-thread CPU, 32 GB RAM, a 1440p monitor.

Measured on the fixed benchmark route (`VICTORY_BENCH_ROUTE=downtown`) with this push's build, right before it:
one 7-minute run per preset after a warm-up run, minutes 4-7 averaged, relay on, the launcher's defaults.
"Lows" is the slowest 5% of the 2-second samples. Single runs vary by about ±15% on this route; the
"series" column is the average of the interleaved three-run series behind this push's changes.

| Preset (`Launcher.cmd`) | fps (status run) | lows | series average | Notes |
|---|---|---|---|---|
| Series X, 1440p, ray tracing, **hardware RT mix** | 18.4 | 13.1 | 16.6-17.0 | off unless set (mix below); late fills on; root constants first off |
| Series X, 1440p, ray tracing | 16.1 | 8.0 | 15.8-16.6 | late fills, quick-clean, root constants first |
| Series S, 1080p (FidelityFX), ray tracing | 23.0 | 11.4 | 21.9-22.5 | quick-clean |
| Series X, 1440p, no ray tracing | 18.6 | 5.2 | 18.5 | quick-clean |
| Series S, 1080p (FidelityFX), no ray tracing | 23.3 | 15.2 | | quick-clean |

Every preset also runs with the cull floor (`VICTORY_CULL_FLOOR_MB=16`, below). All five status runs finished
the route without a crash. The hardware RT mix:
`VICTORY_HW_RT=1;VICTORY_BVH_BUILDER=0;VICTORY_HW_RT_OVERLAP=1;VICTORY_HW_RT_BLAS_BUDGET_MB=640;VICTORY_HW_RT_COMPACT=1;VICTORY_HW_RT_NO_UPDATE=1;VICTORY_POOL_FULLEST=1;VICTORY_POOL_BLOCK_MB=32;VICTORY_HW_RT_MESHLET_CACHE=0`

Where a frame goes now (Series X with ray tracing, 58-80 ms a frame): the thread that sends the title's work
prepares for 37-43 ms of it, and the card is 72-91% busy.

- Preparing: some 55-65 MB of game memory copied up to the card (13-15 ms; the cost is per piece, not
  bandwidth) and the list steps (23-27 ms, of which refreshes 10-12 ms in about 34 joins of the threads).
- Finding what the game changed: asking Windows 8-9 ms a frame, page guards 15-25 ms across threads.
- On Series S the thread hardly waits on the card (1-2 ms); preparing (~32 ms) sets the frame.
- The game uses about 26 GB of RAM on a 32 GB machine, and waits for new memory up to 0.7 s at a time:
  the next work, with the hitches and the black surfaces while things stream in.

| Area | State |
|---|---|
| Boot, menus, cutscenes | work, 30 fps where the title asks for 30 |
| The world | renders; ray-traced light and reflections with ray tracing on, software or hardware |
| Load-in freezes | gone once shaders and pipelines are made ahead (**P** in the launcher) |
| One-frame glitches with ray tracing (exploding meshes, light jumps) | fixed by `VICTORY_CARD_STEPS_LEARN` (from AvatarManz #434); its waits now done on the card's timeline (`VICTORY_LATE_FILLS=2`) |
| Known crashes | 0xc0000005 in one title function (+0x4e9b4xx-5xx), about 1 run in 10; a null write at +0x23cf683 (hardware RT mix, and 1 in 17 runs with late fills); rarely "no host list for a state prelude" at start-up (2 in ~25 runs) and a null write at +0x29e0880 |
| Known wrong | some trees and far objects pop in and out; a light flicker in some low-light scenes without ray tracing; under hardware RT, faces and arms can render near black in close shots inside cars |

The measurements behind each line, run by run, are in
[docs/run-amd-6700xt.md](docs/run-amd-6700xt.md).

## Progress log

One entry per day of work, newest first. The run-by-run measurements are in
[docs/run-amd-6700xt.md](docs/run-amd-6700xt.md) (and, for `hardware-rt`,
`docs/hw-ray-tracing-plan.md`).

### 2026-12-11 (last updated 07:36 US Eastern)

- **The title's culling programs keep out of its own records (`VICTORY_CULL_FLOOR_MB=16`, on).** The title's
  batch culling programs for props and trees (CS_Prop_BatchCull, CS_Tree_BatchCull and two more) add through a
  view of the title's whole heap; every few minutes a burst of those adds lands within its first 256 KiB,
  over the title's own records, and the title crashes at +0x4e9b54a: our most common crash. Their stores below
  16 MiB of that heap are now skipped in the translated program (a lane guard; only those four programs change).
  From SandBar-developer (09909814), ported there from ReVIctory (c8e29fa7). Tonight that crash hit one of 3 runs
  without it and none of 16 with it; Series X with ray tracing 16.0 without, 15.8 with (within the spread).
- Measured, no gain, left out of this push: a blank-texture hold (Tim-van-Oudheusden d50eae9d / 3849a098: about
  3,000 uploads held a run, fps and hitches no better), in-place indirect draws prepared one at a time (trees
  dropping out; Series S with ray tracing 22.1 -> 16.7), the 32 GB memory budget (`VICTORY_RESIDENCY=1`: RAM
  stayed at about 31 GB), and four stutter switches together (upload-ahead off, the pipeline library saved at
  the end only, a lock per pipeline name, DirectStorage oldest first: fps even, frames over 250 ms 61 -> 39 but
  not in every run).
- Picture on Series S with ray tracing: 2048 textures, 16x filtering, the game's own shadow size and texture
  sharpness, 3 shadow cascades, medium trees and fog cost nothing measurable (22.1 -> 22.3); the card waits
  only 1-2 ms a frame there. The settings that cut the title's own work (detail distance, small-object cull,
  foliage) are what set its frame rate.
- Playing still runs with all logging off.

### 2026-12-11 (last updated 01:21 US Eastern)

- **Refreshes that find nothing new are cut short (`VICTORY_QUICK_CLEAN=2`, on).** Before copying a piece of
  game memory up to the card, the threads that refresh it now check a table of when each 64 KiB stretch was
  last written; a stretch nobody wrote since its last copy is skipped without the full check. Of about 7,300
  refreshes a frame, some 6,000 copied nothing. From ReVIctory PR #443 (as carried by ilgusmanoff/ReVIctory-RU).
  Downtown route, minutes 4-7, three interleaved runs per setup:

  | Preset | without | with `VICTORY_QUICK_CLEAN=2` |
  |---|---|---|
  | Series X, ray tracing | 13.6 / 14.6 | **14.9 / 15.8** (two series) |
  | Series S, ray tracing | 22.2 | **22.7** |
  | Series X, no ray tracing | 16.8 | **18.5** |

  A first mode that checked on the sending thread itself (`=1`) was slower (14.0 against 16.7).
- **Root constants first on Series X with ray tracing (`VICTORY_ROOT_CONSTANTS_FIRST=1`).** Each pipeline's
  per-draw constants now come before its root views in the root signature, so AMD's driver keeps them in the
  card's registers instead of spilling them to memory behind the views. Ported from larp (4f8d3968, #5401).
  Series X with ray tracing: 15.1 -> 16.2 and 15.2 -> 16.5 (two series), 16.6 in a third; the time waiting on
  the card fell from 15-25 ms a frame to about 10. Not on Series S (it hardly waits on the card: 21.7-23.2
  either way). Not with hardware ray tracing: 2 of 3 hardware RT runs with it lost the device in their first
  minute, none without, so play-amd.ps1 leaves it off when `VICTORY_HW_RT=1`. Its companion,
  `VICTORY_ROOT_DENY_UNUSED=1` (deny root access to unused stages), added nothing and stays off.
- Measured, no gain, left off: ReVIctory-RU's copy routine with SSE2 / AVX2 paths (`VICTORY_SMALL_COPY_KB`,
  `VICTORY_COPY_AVX2`: copies took the same 12-15 ms; their cost is per piece), one thread wake-up for textures
  and refreshes together (`VICTORY_ONE_SPAWN`), and the title's small-object cull 2.0 with detail distance 0.6
  (15.5 either way).
- Playing still runs with all logging off.

### 2026-12-10 (last updated 08:37 US Eastern)

- **Series X with ray tracing: the sending thread no longer waits for the card (+19-24%).** Some constant
  buffers the title rewrites after sending are filled late (`VICTORY_CARD_STEPS_LEARN`, the fix for exploding
  meshes). Until now, a submission that read one waited on the sending thread for every earlier submission to
  finish, about 30 ms a frame. With `VICTORY_LATE_FILLS=2` those fills are taken out of the submission and done
  by a thread of ours once the card has run what came before them, while the card's queue waits on our fence
  in front of the submission. Adapted from SandBar-developer's late fills (12de54b7). Downtown route, minutes
  4-7, three interleaved runs per setup:

  | Series X | before | with `VICTORY_LATE_FILLS=2` |
  |---|---|---|
  | ray tracing (default) | 13.0 fps | **15.4** |
  | hardware RT mix | 13.7 | **16.6 / 16.9 / 17.0** (three series) |

  The sending thread stood 9-22 ms a frame instead of 31-47, and the card went from about 60-67% busy to
  75-89%. 25 minutes stable; no thrown-off mesh in a recorded run. It is now the default for Series X with
  ray tracing (`scripts/play-amd.ps1`, `-More @{VICTORY_LATE_FILLS='0'}` turns it off). Not on Series S,
  where the thread hardly waited (21.5 against 22.3). A first mode that waited for the earlier submissions'
  write-back instead (`=1`) was slower (13.1 against 13.7): it only moved the wait onto the card.
- **Lazy compare** (`VICTORY_LAZY_COMPARE_MB`, `VICTORY_LAZY_NARROW`, off): ported from ballsimulation
  (brendanbell87/VIctory-Neo 8556a378). It compares the 174 MB constants heap only where written lately; no
  gain on top of late fills here (15.4 against 16.9), so it stays off.
- Also measured, no gain on top of late fills, left as they were: the launcher's ReBAR memory group with ray
  tracing (17.5 against 17.0), `VICTORY_LEARN_EXACT`, `VICTORY_UP_QUEUE=1` with `VICTORY_TEXTURE_CATCHUP=0`.
- Playing still runs with all logging off.

### 2026-12-08 (last updated 22:23 US Eastern)

- **Hardware ray tracing on Series X: about 12.0 to about 14.6 fps on the downtown route (+21%).** The title's
  ray-tracing structures can now be built by the card's own ray-tracing hardware (DXR 1.1), and the title's
  structure walks in its shaders become hardware ray queries. Ported from Darner's hardware RT, with fixes
  from ReVIctory. It is off unless `VICTORY_HW_RT=1` is set; the mix that fits a 12 GB card is:

  `VICTORY_HW_RT=1;VICTORY_BVH_BUILDER=0;VICTORY_HW_RT_OVERLAP=1;VICTORY_HW_RT_BLAS_BUDGET_MB=640;VICTORY_HW_RT_COMPACT=1;VICTORY_HW_RT_NO_UPDATE=1;VICTORY_POOL_FULLEST=1;VICTORY_POOL_BLOCK_MB=32;VICTORY_HW_RT_MESHLET_CACHE=0`

  Seven-minute runs on the benchmark route (Series X with ray tracing), minutes 4 to 7, three per setup,
  interleaved, no crashes:

  | Setting | fps | lowest 5% of samples |
  |---|---|---|
  | default | 12.02 | 5.4 to 8.7 |
  | hardware RT mix | 14.60 | 7.6 to 9.8 |

  A 15-minute run of the mix held, with card memory flat at 11.1 to 11.5 GB.
- **The picture with hardware RT matches the default.** Two switches darkened it and are left out of the mix:
  - the decoded meshlet index cache made surfaces black (`VICTORY_HW_RT_MESHLET_CACHE=0` turns it off, at no
    cost);
  - hooking the title's structure free function (`VICTORY_HW_RT_FREE_HOOK`) blacked out buildings for about
    90 s after loading, even when the hook did nothing.
- Fixed: the small-buffer pool made 64 MiB heaps while using only part of each (PC memory), and the benchmark
  route no longer moves a car the game has removed.
- Off by default and only for testing: Series X timing probes, a read-only GPU memory path, and new hardware
  RT diagnostics.
- Playing still runs with all logging off.

### 2026-12-07 (last updated 14:59 US Eastern)

- **Ray tracing on Series S: about 22.8 to about 23.8 fps on the downtown route, and far fewer hitches.** The
  title's ray-tracing structures are now rebuilt every 32nd frame instead of every 16th. One stage of the
  title's structure builder (`b0fc38d3`, which takes in newly streamed structures about one frame in three and
  never sends them again) now runs in every frame, so new things no longer show a screen-door grid
  (`VICTORY_BVH_KEEP_PREP=1`). Seven-minute runs on the benchmark route, minutes 4 to 7, three per setup,
  interleaved, no crashes in 15 runs of the new default:

  | Setting | fps | lowest fps | longest frame |
  |---|---|---|---|
  | every 16th (the old default) | 22.78 | 5.4 to 8.5 | 308 to 632 ms |
  | every 32nd + KEEP_PREP (now the default) | 23.76 | 12.3 | 214 to 250 ms |
  | every 64th + KEEP_PREP | 23.65 | | |

  In a recording, the grid showed at 1 of 13 sampled moments, against 4 of 13 without KEEP_PREP. The F1
  menu's and the launcher's RT STRUCTURE UPDATES setting now offers every 32nd, 16th, 8th, 2nd or every frame
  (`VICTORY_BVH_BUILD_EVERY`, now up to 64).
- Tried and left off: the ray-search switches (`VICTORY_BVH_PAGE`, `HALF`, `FAST`) were 5% slower on the new
  default, and one of their runs lost the graphics device. Building the many-batch frames in full
  (`VICTORY_BVH_BURST=0`) was 22% slower.
- Playing still runs with all logging off.

### 2026-12-06, evening (last updated 22:57 US Eastern)

- **Ray tracing on Series S: about 17.5 to about 22 fps on the downtown route, with the picture fixed.** The
  title's ray-tracing structures are now rebuilt every 16th frame instead of every 2nd, and the top-level
  structure (where every object stands) is still rebuilt every frame, so objects never trail their own
  reflections or shadows. Without that, every-16th showed a crosshatch over plazas and water; with it,
  none in the recordings. The cost is about 2%. Ten 7-minute runs on the benchmark route, minutes 4 to 7,
  three per setup, no crashes:

  | Setting | fps |
  |---|---|
  | every 16th | 22.46 |
  | every 16th + top level every frame (now the default) | 21.93 |
  | every 8th + top level every frame | 20.03 |

  How it works: the title records the structure builder's work on its job threads and plays it back on its
  render thread later, so the layer tells the top-level stages apart by the title's own shader programs in
  that stream (`VICTORY_BVH_TLAS_EVERY_FRAME=1`; `VICTORY_BVH_BUILD_EVERY` sets the rate).
- **New play defaults for Series S with ray tracing** (`scripts\play-amd.ps1`): DirectStorage workers below
  normal priority, 2 shadow cascades, low volumetrics, no extra or grass shadows, the window drawn first,
  locks per memory range, and texture room reused inside the existing blocks (`VICTORY_ROOM_IN_BLOCKS=256`
  with `VICTORY_POOL_NO_GROW=1`). Every winning run had these.
- The benchmark route retries a slot instead of giving up when a corner's ground loads slowly, and trial
  logs keep their full lines.
- Checked with this repository's own build and only the route set: stable for 7 minutes, 21.54 fps in minutes 4 to 7.
- Playing still runs with all logging off.

### 2026-12-06 (last updated 09:50 US Eastern)

- **Textures arrive sooner: the texture upload pass gets 10 ms a frame instead of 6.** On the downtown
  benchmark route with ray tracing (Series S profile), the textures waiting to be uploaded fell from about
  8,540 to 1,245 and uploads went up about 11%, so far fewer surfaces show blurry or missing textures while
  the world streams in. Four runs in A-B-B-A order, minutes 4 to 7: 15.67 fps without, 16.39 fps with
  (`VICTORY_TEXTURE_STAGE_MS=10`, now set by `scripts\play-amd.ps1`). A few textures still wait a long
  time; that tail is the next thing to work on.
- Tried and left off: serving textures that are only being looked at again after the new ones (14.88 vs
  16.55 fps, more textures waiting), and two processor-instruction ports (no fps change).
- Playing still runs with all logging off.

### 2026-12-05 (last updated 19:22 US Eastern)

- **A fixed benchmark route, so tests measure the same thing every run.** With
  `VICTORY_BENCH_ROUTE=downtown` the layer drives the player itself: a car flies a 2,400 m square
  over the city's densest blocks at 30 m/s and 40 m up, the camera sweeping, at 12:00 with the clock
  paused, sunny weather and no wanted level (`drive`: the game's AI drives a loop in the hills,
  experimental). Ported from upstream VIctory-xmem (2d1a3ec6b and its revision 24abbb25c), which
  follows ViceHook's (MIT) way of calling the game's script functions; for game build 1.0.2.1 only,
  checked at start. Our old test (a camera sweep from a save) swung between 12 and 22 fps from run to
  run, enough to turn a switch's noise into a "+37%". A **BENCHMARK ROUTE** line (Off / Downtown flight /
  Hills drive) is in the F1 menu and both launchers, and `scripts\trial-amd.ps1 -Route downtown`
  uses it. Leave it off to play. Fixed here: the revision froze the player before moving them,
  so the move did nothing and the route gave up waiting for the ground at its start; now the player
  is moved first, then held over the start until the ground loads (8 s here). With ray tracing on, a
  7-minute run averaged 19.7 fps over minutes 4 to 7, and the flight still shows textures arriving
  late (next item to work on).
- **Ray tracing: the card's waits between passes that only read are left out (RT BARRIER SKIP).**
  The game puts about 990 barrier groups a frame in its lists, and each became a wait for all of
  the card's earlier work. With ray tracing, the waits after groups that only follow reads are now
  left out (`VICTORY_GROUP_SKIP=1`, set by `play-amd.ps1` with ray tracing; about 40 a frame).
  An earlier version of this switch made night scenes bright and washed out: it also left out the
  wait before a pass writes a buffer the last pass still reads. Those waits are kept now
  (`VICTORY_GROUP_SKIP_WAR`, on by default; `=0` the old way), and the night looks right again.
  Speed: Series S with ray tracing, minutes 4–7 of 7-minute runs, 17.4 fps on average over six runs
  against 17.1 over three without it. Ray-tracing runs swing between about 12 and 22 fps from run
  to run, so no gain is proven yet; it stays on by default while longer tests run.
  A new **RT BARRIER SKIP** line under Lighting (On / Off) is in the F1 menu, `Launcher.cmd`'s
  graphics screen and the VIctory Launcher; it applies at the next start. Turn it off if you see
  flicker.
- **README: how to build it, start it, and set up the mod menu.** A "Building and playing" section
  at the top: what to install, `victory.toml`, the build commands, the three ways to start the
  game, the ray-tracing settings, and building the gta6master trainer and pointing `mod_menu_dir`
  at it.
- **Ray tracing about 17% faster: the ray-tracing structures are rebuilt every 2nd frame.**
  With ray tracing on, the game rebuilds the structures its rays search on the card every frame,
  about 341 small jobs and roughly 14 ms of card time a frame. They are now rebuilt one frame in
  two (`VICTORY_BVH_BUILD_EVERY=2`, set by `play-amd.ps1` with ray tracing); in between, the rays
  use the last structures built. Series S with ray tracing, 7-minute camera sweeps, minutes 4–7:
  13.7 fps every frame, **16.1** every 2nd frame, 19.7 every 4th frame. Every 2nd frame looked
  the same as every frame in screenshots. Every 4th frame left dark specks on moving characters
  (shadow rays meeting a pose up to 3 frames old), so it is a choice, not the default.
  A new **RT STRUCTURE UPDATES** line under Lighting (Every 2nd frame / Every frame / Every 4th)
  is in the F1 menu, `Launcher.cmd`'s graphics screen and the VIctory Launcher. In F1 it applies
  at once (checked in game: every change reached the layer).
  Note: playing still runs with all logging off.

- **FSR 3.1: the colour is cleaned before the upscaler reads it (untested against the
  artifact).** With FSR 3.1 (`VICTORY_FSR_PROVIDER=3`), surfaces such as curtains and plants
  turned purple, and the sky broke into square blocks, in the Lucia deck scene at dusk. With FSR
  off, the same spot was clean. A small compute pass (`crates/victory-gpu/src/fsr_clean.rs`)
  now copies the title's colour into a texture of ours before FSR 3.1 reads it, setting NaN to 0
  and clamping values to 0–65504. FSR 3.1 reads that copy instead. FSR 4 is left alone.
  `VICTORY_FSR_CLEAN=1` turns the pass on for FSR 4 too, and `=0` turns it off. The cost was
  within noise in trials. The automated trials never reach that scene, and they showed no purple
  even without the pass, so the fix is not proven yet. FSR 4 remains the recommended upscaler.
  The log now says "FSR 3.1, as asked" when 3.1 was chosen, instead of a warning.
  Note: playing still runs with all logging off.

- **A PC-style graphics settings menu, in game (F1) and in the launcher.** The game's own
  graphics come first, grouped like a PC game: textures (quality, anisotropic filtering,
  sharpness), shadows, world detail (level of detail, draw distance, trees, foliage) and lighting,
  with Low / Medium / High / Ultra presets (High is the console's own). Display, FSR and the
  performance switches are on a second page. Each setting says whether it applies now or needs a
  restart; saved settings are used at the next start, and the run log shows each game patch as
  done. The list lives in one file, `scripts/graphics-settings.txt`, that the F1 menu, `Launcher.cmd`
  and the launcher app all read.
- **New: anisotropic filtering setting** (`VICTORY_ANISO`, 2x-16x), only where the game already
  filters that way.
- **Game folder and FidelityFX folder settings.** The launcher (and `Launcher.cmd`, options F and X)
  writes them into `[paths]` of `victory.toml`; FSR 4 needs the FidelityFX folder set.
- Trials save F1 changes to a settings file of their own, not the one you play with.

Note: playing still runs with all logging off.

### 2026-12-04 (last updated 05:16 US Eastern)

- **ReBAR memory is off by default again.** Yesterday's no-ray-tracing defaults (ReBAR placement
  and the upload switches) measured faster in the camera-sweep tests, but in real play moving
  around felt worse and the picture looked worse, and one 83-minute session ended with the device
  removed (0x887A0001, cause not found yet). They are now a launcher option, "ReBAR memory (no ray
  tracing)" (option 19 in `Launcher.cmd`, `VICTORY_REBAR_SET=1`), off unless turned on.

Note: playing still runs with all logging off.

### 2026-12-03 (last updated 15:00 US Eastern)

- **Faster without ray tracing: ReBAR placement on by default.** Card-side buffers the CPU only
  writes now go to ReBAR memory (`VICTORY_PC_MEMORY`, ported from VIctoryUnified), with the
  upload and window switches on. Every launcher preset was rerun with the new defaults:

  | Preset | Dec 1 | Now |
  |---|---|---|
  | Series X, ray tracing | 8.7 | 8.2 / 8.6 |
  | Series S, ray tracing | 12.4 / 14.6 | 14.4 |
  | Series X, no ray tracing | 19.3 | 23.3 |
  | Series S, no ray tracing | 22.5 | 27.9 |
  | Series X, FSR 4 performance + frame gen | 11.4 | 14.8 |
  | Series S, FSR 4 quality + frame gen | 23.1 | 27.3 |

  The picture was checked on a recording and is clean. With ray tracing the same switches gave
  no gain, so those presets are left as they were.
- **Mod menu setting:** the launcher has an F1 menu on/off option (`VICTORY_MENU=0` turns it off).
- **Mod menu DLL from the launcher:** a "Mod menu (gta6master)" setting (also option 18 in
  `Launcher.cmd`) injects the gta6master trainer DLL once the game reaches gameplay; Insert opens it.
  It is not part of VIctory: build it from [oakboat/gta6master](https://github.com/oakboat/gta6master)
  and point `mod_menu_dir` in `victory.toml` at its folder (default `mods\gta6master`). Tested: menu
  up in game, run stable at about 29 fps.
- **Copy filter** (from ReZ's tree, `VICTORY_COPY_FILTER=1`): skips about 90% of copied bytes but
  gave no fps gain on this card, so it stays opt-in.

Note: playing still runs with all logging off.

### 2026-12-02 (last updated 14:58 US Eastern)

- **Phone calls: the caller can be heard.** The game plays phone, TV and other in-world speakers
  through the console's audio DSP convolution, which VIctory left silent. It is now computed on the
  PC with the convolver from trustno1's PR #77 (via 101Leafy's tree), which reads the retail
  game's overlapped response windows and skips their schedule block. Output is guarded against
  NaN and runaway peaks. Confirmed by ear in game; costs about 1% fps. `VICTORY_DSP_CONVOLVE=0`
  turns it off. Note: playing still runs with all logging off.
- **Repeatable A/B runs:** a scripted camera sweep (`VICTORY_PAD_SCRIPT`) gives the same fps
  within 0.2 from minute 4 on, so fixes for stutter are now compared on minutes 4 to 7.

### 2026-12-01 (last updated 22:51 US Eastern)

- **VIctory Launcher: My library.** A library folder (a folder full of games) is searched one
  folder deep: each folder in it with a `game_*.exe` is a game, and new ones show up by themselves.
  Every game is listed under My library, a grid with a tab per folder; the home row is now "Jump
  back in", most recently played first, with My library and Add tiles. Note: playing still runs
  with all logging off.

- **VIctory Launcher** (`VIctory Launcher.cmd`, source in `launcher-app/`): a game library styled
  after the Xbox Series home, showing each game's own art and details from its folder
  (`MicrosoftGame.Config`, the splash and logos). It starts games through `scripts\start-amd.ps1`
  with the same presets and options as `Launcher.cmd` and the F1 menu (shared settings), with
  Stop, live fps, the run's log, shader preparation, and keyboard or controller navigation.
  It builds itself the first time. Note: playing still runs with all logging off; the
  launcher's Logging switch turns it on for a debug run.

- **Note: playing now runs with all logging off, for the most frames.**
  `scripts\play-amd.ps1` (and so `Launcher.cmd`) starts the game with
  `VICTORY_LOG=off`. For a long debug run, turn on option 16 ("Logging") in
  the launcher, or pass `-More @{VICTORY_LOG='info'}`. Trials
  (`scripts\trial-amd.ps1`) keep their log on, since they read it.
- **Keypads, screens and glossy counters no longer glare white without ray
  tracing.** Without rays the game's glossy reflections mirror the open sky's
  light indoors. They are now held to half of the light around them
  (`VICTORY_AMBIENT_REFLECT`, default 0.5, `0` off; ported from VIctory-Hydra).
  The game runs that reflection pass (`CS_UpdateHistory`) as an indirect
  dispatch, which the light stand-ins never followed before; now they do. It
  runs once a frame at 640x360, and frame rate is unchanged (Series S, FSR
  ultra performance with frame generation: 22.9 / 21.9 fps before, 24.5 after).
- `VICTORY_PAD_RECORD=<file>` records the controller as a script that
  `VICTORY_PAD_SCRIPT=@<file>` plays back.

- **The game's waits for the card handled without giving its processor away**
  (from ReZ's fork). When the game waits for a counter the card's work moves it
  calls Sleep(0) about 26 times a frame; that one call now waits on the counter
  itself, woken the moment we write it. Plain Series S, both orders: the same
  frame rate, frames over 100 ms 7 and 10 against 27 and 13.
  `VICTORY_FENCE_WAIT=0` turns it off.
- **All six launcher presets, today against last night:** Series S plain 20.1 ->
  22.5 rendered fps (frames over 100 ms 30 -> 13); Series S FSR quality + frame
  generation 21.1 -> 23.1 (44.5 shown); Series X without ray tracing 18.0 -> 19.3;
  the ray-tracing presets about the same (Series X 8.7; Series S 12.4-14.6 against
  13.1, within run-to-run spread). All stable, picture right.
- **About 0.8 GB less RAM.** Upload memory for sending data to the card was kept
  for the whole session in the biggest sizes loading needed (blocks of 512 MiB).
  Spares bigger than anything asked for in the last 10-20 s are now let go:
  23.6 GB private instead of 24.4, the same frame rate. `VICTORY_SEND_TRIM=0`
  turns it off. A new RAM census shows the rest: about 9 GB is the game's own
  heap, 3.2 GB copies of game memory the card reads, 3.7 GB the driver's upload
  memory.
- **Memory split: the card keeps its own results (+9%, fewer long frames).** Each
  frame we copied about 29 MB of what the card wrote back into the game's memory
  (14 ms a frame), and most of it went straight back up the next frame. Large
  ranges in write-combined memory (which the console's CPU never reads) and in
  the game's plain allocations now stay on the card; the pages of the latter are
  guard pages, and anything the CPU touches is copied back as before from then
  on. No page was touched in any run. Plain Series S from the user's save:
  19.9-20.6 -> 21.7-22.7 rendered fps, copy-back 14 ms -> 6 ms, frames over
  50 ms 26-36% -> 14-20%. `VICTORY_SKIP_WC_BACK=0`, `VICTORY_SKIP_BACK_UNKNOWN=0`
  turn the two halves off. Also from ReZ: a 6 ms cap on the per-frame texture
  pass and more spare indirect-batch buffers (about even here, faster indoors).
- **Faster loading (about 8 s off a 45 s load).** The game opens its archives
  without Windows' file cache and reads about a gigabyte in tens of thousands
  of small calls, each waiting on the drive (about 60 us a call). Read-only
  opens now go through the cache and read-ahead (3-6 us a call); the bytes are
  the same, and opens that write or use overlapped reads keep their flags
  (from azterisx's fork, upstream pr/941). Plain Series S, three runs: launch to
  gameplay 45 s -> 37-38 s; in-game fps and long frames unchanged within the
  usual spread. `VICTORY_FILE_BUFFERED=0` turns it off.
- **Fewer waits before small copies (+7%, steadier frames).** The game copies a
  few hundred bytes of constants into memory our bookkeeping thought the GPU
  was still writing, so the copy and the fill reading it waited for every
  submission in flight; the GPU sat idle 19 ms a frame. Bytes no shader has
  written for 600 frames are now treated as the game's own, and small upload
  buffers come from blocks made once (both from ReZ's fork). Plain Series S
  (no RT, no FSR, no frame generation), both orders: 18.4 and 17.8 -> 19.8 and
  19.0 rendered fps, frames over 50 ms 45-53% -> 30-40%, the GPU idle 2.7 ms a
  frame. `VICTORY_PLACED_TITLE=0`, `VICTORY_FILL_TITLE=0`,
  `VICTORY_SMALL_BUFFER_POOL=0` turn them off.
- **Tested overnight and left off:** frame pacing (`VICTORY_FRAME_PACE`, -4%),
  more memory in resizable-BAR VRAM (`VICTORY_SEND_BAR`, `VICTORY_WINDOWS_BAR_MB`,
  new `VICTORY_SCRATCH_BAR`: no gain or worse), bundles of earlier switches.

### 2026-11-30 (last updated 22:14 US Eastern)

- **The game gets the graphics card first (+16% while recording).** Windows
  shares the card between programs in time slices; with OBS recording (its
  capture and encoder on the same card) the game's passes waited their turn.
  The game's drawing queue is now high priority and the process asks for the
  high class in the card's scheduler (no admin rights needed; from 101Leafy's
  fork). Series S with ray tracing, FSR 4 quality and frame generation,
  recorded, in both orders from one save: 12.8 and 13.2 -> 14.6 and 15.7
  rendered fps, frames over 100 ms 256 and 123 -> 70 and 38.
  `VICTORY_QUEUE_HIGH=0` / `VICTORY_GPU_PRIO=normal` turn it off.
- **New, off unless asked:** scripted movement for test runs
  (`VICTORY_PAD_SCRIPT`, from el1xr's fork), residency waits for textures
  only (`VICTORY_WAIT_RESIDENT=textures`, 95% fewer waits while streaming),
  fewer DirectStorage workers (`VICTORY_DSTORAGE_QUARTER=1`), and two
  experiments that did not pay on this card: one buffer for ray-tracing memory
  (`VICTORY_MEMORY_ONE`) and a root-state cache (`VICTORY_STATE_CACHE`).

- **Alias copies straight across (+9% on the 4K FSR profile).** Textures the
  game reads in another format than they were written (R32 as R9G9B9E5) were
  copied through a buffer, two copies and two barriers each; now one direct
  copy (from 101Leafy's fork). Series X without ray tracing, FSR 4
  performance: 15.1 -> 16.5 rendered fps, frames over 50 ms 96% -> 69%, the
  same picture in the recordings.
- **Long sessions no longer slow down and eat memory.** Over a 45-minute
  session the frame rate fell from 18-20 to 6-8 fps and the game's memory grew
  from 26.7 to 41.2 GB until the PC had 244 MB free. The cause was a table of
  texture views that filled up after 13 minutes and then grew without limit
  (14.7 million entries, 6.2 GB): the game leaves leftover bytes in unused
  parts of its view descriptions, so every view looked new. Those bytes are now
  cleared first: 20,000 view shapes in four minutes instead of 755,000, the
  table 10 MB instead of 244 MB, same picture and frame rate in short runs.
- **FSR 4 and frame generation on Series S.** The Series S profile already
  renders through FSR (the console's, 1280x720 to 1080p); AMD's PC FSR 4 now
  serves it when an FSR mode is picked, with frame generation after it.
  Series S without ray tracing, FSR 4 quality + frame generation: **22.8 fps
  rendered, 45.0 shown**, against 21.9 / 22.5 for the stock profile in the same
  session; stable, recorded. Performance (960x540) and the other modes work
  too. Launcher.cmd preset 6 and the F1 menu offer it.
- **FSR 4 and frame generation in the launcher and the F1 menu.**
  `Launcher.cmd` has a new preset (FSR 4 performance to 4K with AMD frame
  generation, Series X without ray tracing) and three options: the FSR 4 mode
  (off, quality, balanced, performance, ultra performance), frame generation,
  and the FSR version (4 or 3.1). The in-game F1 menu shows the same three,
  each hidden where it does not apply (FSR is Series X only; frame generation
  and the version need FSR on; the render scale is FSR's while it is on).
  `scripts/start-amd.ps1` finds AMD's DLLs (`VICTORY_FIDELITYFX_DIR`,
  `fidelityfx_dir` in `victory.toml`, or `.idelityfx`) and, without them,
  says so and starts with the game's own upscaler.
- Tried and left off: dword buffer addresses dropping their two low bits
  (upstream PR #3894, `VICTORY_VMEM_ALIGN4=1`): 12.6 against 16.0 fps and
  13 one-frame glitches against none on Series X with FSR 4 performance.
- **AMD frame generation on the 4K FSR profile.** New `VICTORY_FSR_FRAMEGEN=1`
  (with `-Fsr4K` / `VICTORY_FSR_4K` and AMD's FidelityFX SDK 2.4.0 folder):
  AMD's FSR frame generation makes a picture between every two the game
  renders. The game renders at the same rate as without it (15.8 against 15.9
  fps, FSR 4 performance, Series X without ray tracing) and the screen shows
  about twice as many (29.9 against 16.2). Stable in eight four-minute runs.
  A new `ultra` FSR setting (1280x720 to 4K) is there too. With frame
  generation the launcher turns on the fix for one-frame mesh glitches, which
  generation would otherwise show twice.
- **Faster FSR 4 for RX 6000, built from source.** The community shader
  overrides (zgauthier2000/fsr4-shader-performance-overrides) were built here
  from their scripts into AMD's own DLL; on this card they measured level with
  AMD's FSR 4.1.2 (16.5 against 16.2 fps).
- Tried and left off (details in the run notes): the relay's capture of
  changed pieces (from VIctory-NVIDIA #3446), title memory in place, high
  residency priority, a texture detail floor, a finer window grid, skipping
  copy-back of write-combined memory, FSR 3.1 instead of 4.

### 2026-11-29 (last updated 22:38 US Eastern)

- **Texture loading in busy cutscenes.** A copy the sweep has let go is no
  longer looked at again until it is used anew (from VIctory-NVIDIA #3531).
  On Series S, the longest hitches dropped from up to 3.1 s to ~0.4 s, at the
  same fps. An option to load never-seen textures first
  (`VICTORY_QUEUE_FRESH_FIRST=1`) brought the plane cutscene's scenery in
  sooner but cost 1 fps on Series S with ray tracing, so it is off.

- **Ports from a survey of the other forks.** The 1,030 active forks of
  Marvisak/VIctory and the VIctory repos search finds were read commit by
  commit; three changes that apply here were taken. Write faults ask about one
  page instead of a whole memory region, refresh compares use AVX2 everywhere,
  and retired objects are destroyed on their own thread. Series S without ray
  tracing: 25.2 fps (from 23.9-24.8), slowest tenth 18.8, frames over 100 ms
  74 against 124-130. The survey, what was taken and what was left and why,
  is in [docs/fork-survey-2026-11-29.md](docs/fork-survey-2026-11-29.md).

- **Leads from the hub's pull requests** (now readable with a GitHub sign-in):
  a cheaper idle-texture scan, page marks that pay off, and a relay change
  that removes fetch waits. The scan in slices made characters black in one
  run, so it is off until the cause is told apart. Eye reflections in the
  interview scene are wrong (reported, not yet looked into).
- **The once-a-second clean-up timed:** up to 23 ms on the submitting thread,
  from scanning every texture. Scans that free nothing now back off for 10 s.
  A guarded way to bring the card side of the load fix back
  (`VICTORY_BUFFER_POOL_GUARD=1`) fixes the Series X noise but blots clothes on
  Series S, so it stays off.
- **`hardware-rt` behind `main` on Series X with ray tracing: mostly drift.**
  The fork measured 8.4-8.9 fps; `main`, run right after, 9.1 (10.2-11.5
  earlier tonight). Same code, settings and caches on that preset: the PC slows
  over a long evening of runs. Numbers in the table are best-of-evening.
- **Tried from the D3D12 guidance, no gain**: one submission call instead of
  several (worse: 22.8 fps against 25.1), windows of game memory in CPU-visible
  VRAM (no change). Series X without ray tracing now 19.8 fps (from 18.5).
- **A fault found in the freeze fix, and fixed.** Placing the card's side of
  those copies made a character's hands show coloured noise on Series X with ray
  tracing. Only the PC's side is placed now; the card's side is a buffer of its
  own again. Without ray tracing the freeze is still gone (longest frame 0.35 s,
  25.1 fps, slowest tenth 19.2).
- **Series X with ray tracing: a core of its own for the submitting thread**
  (`VICTORY_LANE_CORE=1`, now the default there): 9.9-11.5 fps against 9.3, and
  the slowest tenth nearly doubled. Not on Series S, where it cost 4 fps.
- **Series S with ray tracing (`hardware-rt`): 19.9 fps**, its best yet (from
  ~18), the slowest tenth 13.2, and no frame over 0.35 s.
- **The multi-second freeze at the world's load fixed.** Nearly every run had one
  frame of 4-5.5 s about 45 s in: the title makes ~3,300 small buffers at once,
  and each of our copies of one took two committed buffers made one after
  another (~1.3 ms each). Copies up to 1 MiB are now placed in slots of shared
  32 MiB heaps (`VICTORY_BUFFER_POOL=0` turns it off): 4,096 of them in 0.2 s.
  The load's frame fell to 1.7 s without ray tracing (from 4.0-4.9 s) and to
  0.66 s with it (from 1.3-5.6 s), and frames over 250 ms halved. On both
  branches.

- **Fixes ported from other VIctory forks.**
  - Card steps learn the places the title writes after sending. This fixes the
    one-frame exploding meshes and light jumps with ray tracing on Series X at
    160 lists: 10.4 fps, where the old 64-list cap gave ~9.
  - 64-bit compares done on their dwords (an AMD compiler bug).
  - Early depth for pixel programs the console tests first.
- **Copy queue for uploads** without ray tracing: Series S 23.6-24.0 fps
  against 23.0-23.5, with better dips. On by default there.
- **Every preset measured on both branches.** All are stable; the table and
  charts are above.
- **Stutter measured and reduced.** A new frame-pacing line counts the frames
  over 50/100/250 ms. The hitches come from bursts of preparation on the CPU
  when new areas stream in. Without ray tracing, the texture pass no longer
  triples its budget under a backlog: the slowest 10% of samples rose from
  14.2 to 17.6-18.1 fps, and frames over 100 ms fell by a quarter to a half.
- **Tried and left off**, each with its reason in the run log:
  - leaving out some of the title's barrier waits (the picture goes white at
    scene changes);
  - write marks (the picture goes darker; unfinished);
  - a smaller time budget for the texture pass (`VICTORY_TEXTURE_STAGE_MS`);
  - constant buffers in place (`VICTORY_PORT_CBV`, 4.3 fps).
  - for the ray-tracing presets: card fills from a snapshot of learned pages,
    every buffer in card memory, two-thread submission, and clean stamps under
    renderer port #7. The first two bring the one-frame glitches back; none
    raises fps.
  - Write marks: the darker picture traced to the conditional atomic, but the
    marking costs more than the compares it saves, so they stay off.
- **`hardware-rt`: the hang fixed.**
  - Hidden objects' degenerate transforms gave the card NaN instance bounds;
    those instances are now left out. Shortcut runs now last.
  - Dynamic bottom levels are refit in place.
  - Measured: on the RX 6700 XT the card's own ray tracing does not yet beat
    the emulated walkers, because the mirror slows them about six-fold. It
    stays off by default.
- **Where the time goes.**
  - Without ray tracing, the card is the limit (99% busy). About 17 ms of a
    43 ms Series S frame goes to the title's ~700 full waits for earlier
    shader writes, every one of them asked for by the title.
  - With ray tracing, our submission thread is the limit: ~107 ms of work a
    frame, ~30 ms of it settles for title data the card writes. Removing the
    waits alone does not help, because the preparing then fills the frame.

## Branches

- **`main`**: what the table above describes.
- **`hardware-rt`**: an experiment that mirrors the title's ray-tracing
  structures into DirectX Raytracing ones (`VICTORY_HWRT=1`) and, for chosen
  shaders, answers their rays with the card's own ray tracing
  (`VICTORY_HWRT_SHORTCUT`). The mirror is stable on its own; tracing it still
  ends the device after a few minutes, so it is off by default. Its plan and
  every run are in `docs/hw-ray-tracing-plan.md` there.

## What is different here

- **A launcher for this card** (`Launcher.cmd`, `scripts\menu-amd.ps1`,
  `scripts\start-amd.ps1`, `scripts\play-amd.ps1`): measured settings for the
  RX 6700 XT, the relay (submissions sent ahead of the card), a compute queue
  that keeps the card's clocks up, the title's constants read in place, and
  more threads for the copy-back work. Each setting's comment in
  `play-amd.ps1` says what it was worth.
- **Shaders and pipelines made ahead** (`play-amd.ps1 -Prepare`, **P**): every
  shader translated and every pipeline earlier runs drew with made, under the
  preset's own settings.
- **Fixes from other forks** (2026-11-29): card steps learning where the title
  writes after sending (the relay's one-frame glitches), 64-bit compares on their
  dwords (AMD's compiler orders them wrong), early depth for pixel programs the
  console tests first, and the ray-tracing skinning passes left out when ray
  tracing is off. Found by recording the same cutscene with OBS and counting
  one-frame glitches frame by frame; every source is in
  [docs/run-amd-6700xt.md](docs/run-amd-6700xt.md).
- **The F1 settings menu**, sharing its settings file with the launcher.
- **Test tools** (`scripts\trial-amd.ps1`, `scripts\timing-diff.ps1`,
  `scripts\rga-survey.ps1`): unattended timed runs with GPU and CPU sensors,
  averaged timing reports, and a per-shader cost survey with Radeon GPU Analyzer.

## Documents

- [docs/run-amd-6700xt.md](docs/run-amd-6700xt.md): every run on the RX 6700 XT.
- [docs/asset-policy.md](docs/asset-policy.md): nothing from the game is ever
  stored here.
- The other documents in `docs/` come from the trees this one is built on.

## License

GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE); the one file that is not
covered is named in [docs/asset-policy.md](docs/asset-policy.md).
