# Survey of the other VIctory forks, 2026-11-29

What other forks changed, what of it applies to this tree (an RX 6700 XT build of the Belobug line), what was
taken, and what was looked at and left. Measurements are in [run-amd-6700xt.md](run-amd-6700xt.md).

## How

- The 1,030 forks of Marvisak/VIctory that GitHub lists as active (pushed to after forking), from its public forks
  pages, and the repositories with "victory" in their name or description pushed since 2026-11-27 (search): 1,036
  repositories, 461 of them with commits since 2026-11-28.
- The first page of each one's commits (titles), filtered for what limits this tree: stalls, uploads, copies,
  residency, barriers, the submitting thread, textures, pipelines, ray tracing. About 2,000 commit titles.
- For a candidate, how close its fork is to this tree (lines that differ in `shadow.rs` and `host.rs`), then
  whether the commit applies (`git apply --check`), then whether what it fixes happens here (our logs).

## What the landscape looks like

- Marvisak/VIctory's own `main` stopped on 2026-11-26. This tree has grown three to four times past it
  (`shadow.rs` 6,628 lines against 1,660), so its last commits mostly touch code that is laid out differently here.
- Most of the work now is in trustno1-coder/VIctory-NVIDIA's pull requests (numbers up to ~#3150), which other
  forks cherry-pick ("upstream #2580", "Apply #1925").
- Closest to this tree (lines differing in `shadow.rs`): edckis/VIopus (835), Viva-La-Vice/VIctory-Sh1t-GPU-NVIDIA
  (1,606), TabahiAnand/OG_Neo3060ti (1,709), ReZOnGithub/VIctory-lap (2,790), POMXARK/victory-pc-opt (3,280).

## Taken

| From | What | Here |
|---|---|---|
| TabahiAnand/OG_Neo3060ti 0fb1e38e | A write fault asks about its one page (`QueryWorkingSetEx`), not the run of pages around it | `VICTORY_PAGE_ASK=0`: as before |
| TabahiAnand/OG_Neo3060ti 3a6b62e5 | The two refresh compares that went word by word use the AVX2 compare | always |
| MahanYTT/VIctory-MA eb515fa2 | Retired D3D12 objects are destroyed on a thread of their own | `VICTORY_BURY_THREAD=0`: as before |

Together, Series S without ray tracing: 25.2 fps against 23.9-24.8, frames over 100 ms 74 against 124-130 (pa1).
With ray tracing: within noise.

## Looked at and left

| From | What | Why not |
|---|---|---|
| trustno1 #1913 (azterisx 182b60b6) | The submitting thread on a P-core of a hybrid CPU | Already: our threads keep to the 16 fast of 20 processors (`VICTORY_FAST_CORES`) |
| trustno1 #1279 (CubeB 63b5b429) | A faster card-steps planner | Ours plans in ~0.35 ms a frame; its `card_steps.rs` is another version (3,009 lines against 1,950) |
| edckis/VIopus ae32f0f7 | Card steps read title memory held in place | Our refused submissions are the learned pages', not that case |
| Marvisak 555c112 (#2179) | Pipeline library loads without the save's lock | Already so here |
| ReZOnGithub 4f381638 | Command signatures found without a lock | Measured without gain there |
| maren-halv d58a0062 | Pooled textures' holes counted as room | For cards near the end of their memory; another code base |
| MahanYTT eb515fa2 (rest) | Texture queue lock storm, sweep every 6 frames | Its `sampled.rs` and queue are not in this tree |

## Leads for later

- trustno1 #1925 (submit-thread speed-ups, guards sharded) and #1800 (cheaper card plans, title shadows built
  outside the table lock), as azterisx/VIctory-NVIDIA-Azter applied them: the submitting thread is what limits the
  ray-tracing presets here.
- Xeltax/VIcky's measured "structural stages" for ray tracing (`VICTORY_LOG_BESIDE` +0.5 fps, `FRONT_WIDE`,
  `UNDER_WIDE`, `CARD_SYNC_BATCH`): small gains, another code base.
- POMXARK/victory-pc-opt's `WIDE_WATCH` + `MERGE_SYNC` (-5.4 ms a frame on their PC) and
  `TEXTURE_TRUST_GUARD`.
- Viva-La-Vice's sampled-texture priority (`b1a915f1`) for textures that load late: does not apply as is (21 hunks
  fail).
