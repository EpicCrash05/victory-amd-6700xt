# VIctory for AMD (RX 6700 XT) — work in progress

> **Branch `hardware-rt`**: the experiment described under *Branches* below (`VICTORY_HWRT`, `VICTORY_HWRT_SHORTCUT`; both off by default). It is older than `main` in other ways: no F1 settings menu and no ray-tracing list cap tuning beyond what its `scripts\play-amd.ps1` says. The plan and its runs: [docs/hw-ray-tracing-plan.md](docs/hw-ray-tracing-plan.md).


A work-in-progress build of [VIctory](https://github.com/Marvisak/VIctory), a
compatibility layer that runs an Xbox Series title natively on Windows from
files the user supplies. This one is tuned for an AMD Radeon RX 6700 XT 12 GB
(RDNA 2): a numbered launcher, an in-game settings menu, shaders and pipelines
made ahead, and the title's ray tracing.

**This repository contains no game files, code or assets.** You need your own
copy of the game. It is not affiliated with or endorsed by the game's
developer or publisher.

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
- **[XCL](https://github.com/ivall/xcl)** (GPL-2.0-only) was read for how the
  same title behaves under another layer; no code of it is here.
- This build's changes were made with [Claude Code](https://claude.com/claude-code).

## Status (2026-11-29)

Tested on one machine: Windows 11, AMD Radeon RX 6700 XT 12 GB (ReBAR on), a
20-thread CPU, 32 GB RAM, a 1440p monitor.

| Preset (`Launcher.cmd`) | Frame rate | Notes |
|---|---|---|
| Series X, 1440p, ray tracing | ~10-12 fps | stable; the relay keeps 64 lists in the air (more gave one-frame glitches) |
| Series S, 1080p (FidelityFX), ray tracing | ~16-18 fps | stable |
| Series X, 1440p, no ray tracing | ~20 fps | stable |
| Series S, 1080p (FidelityFX), no ray tracing | ~23-25 fps | stable; the card is the limit (99 % busy) |

| Area | State |
|---|---|
| Boot, menus, cutscenes | work, 30 fps where the title asks for 30 |
| The world | renders; ray-traced light and reflections with ray tracing on |
| Load-in freezes | gone once shaders and pipelines are made ahead (**P** in the launcher): 177 s of waiting in a 24-minute session before, about 5 s in 5 minutes after |
| One-frame glitches with ray tracing (exploding meshes, light jumps) | gone on Series X with the relay's 64-list cap; the cause underneath is not found yet |
| Known wrong | some trees and far objects pop in and out; a light flicker in some low-light scenes without ray tracing |

The measurements behind each line, run by run, are in
[docs/run-amd-6700xt.md](docs/run-amd-6700xt.md).

## How to run it

You need Windows 10/11 x64, a CPU with AVX2, a Direct3D 12 GPU with shader
model 6.6 and mesh shaders, Rust (the toolchain is pinned), the MSVC build
tools, and your own dump of the title.

1. Clone this repository, then `copy victory.example.toml victory.toml` and set
   `game_dir` (your dump) and a `cache_dir` (both outside this folder).
2. Double-click **`Launcher.cmd`**. It builds the layer the first time, then
   shows a numbered menu:
   - **1-4**: the presets above; **5-10**: console, ray tracing, output, render
     scale, relay, rebuild, one by one.
   - **P**: make every shader and pipeline ahead for the options picked (a few
     minutes). Do it once after each new build or graphics driver, and once for
     each preset you play: without it the game freezes for up to half a second
     where new things come into view.
   - **S**: show the settings the game would start with; **Enter**: start.
3. Press Enter at the game's first screen.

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
- **The relay's list cap with ray tracing on Series X** (64, not 160): found by
  recording the same cutscene with OBS and counting one-frame glitches frame by
  frame for each setting.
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
