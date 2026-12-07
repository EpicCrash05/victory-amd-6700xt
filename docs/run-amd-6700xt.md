# VIctory on an RX 6700 XT 12 GB (2026-11-27)

Driver 32.0.21045.29003 (2026-11-16), Windows 11, 32 GB of RAM. The tree
this fork started from was tuned with the relay on an RX 7900 XTX (RDNA3);
this card is RDNA2.

How this tree was made to run on an AMD Radeon RX 6700 XT, what was fixed, and
every test run behind the choices in `scripts\play-amd.ps1`.

## How to play

Double-click **`Play.cmd`** in this folder. It reads the game folder from
`victory.toml`, builds the layer first if `target\diag\victory.exe` is not
there (`Play.cmd -Build` rebuilds it after changes), starts the title with
`scripts\play-amd.ps1` and keeps a log of the run in
`%LOCALAPPDATA%\victory-belobug\logs`. Or by hand:

```powershell
scripts\play-amd.ps1 -Exe D:\Games\title\game_scarlett_master.exe
```

Press Enter at the first screen. Defaults: Series S profile, the relay and
sending-ahead off. `-Console series-x` for the sharper profile,
`-Relay` to try the relay again (it crashes this card, see below),
`-ShowSettings` to print what would be set and start nothing.

## What was wrong

### 1. Two D3D12 errors the debug layer reported every frame (fixed)

- **A UAV descriptor read through an SRV table** (`id=646`): the stand-in for
  the indirect light (`crate::ambient`) found the scene's depth by its table
  slot and accepted an *unordered access* view there. Its root signature
  declares an SRV range, static descriptors. NVIDIA reads it anyway; on AMD a
  descriptor of the wrong type is undefined and can fault.
  Fix: `draw.rs`, `table_view` returns a view only if its kind is the one
  asked for (the stand-in is then skipped for that dispatch).
- **A buffer read as a root SRV while in `COPY_DEST`** (`id=538`): the up-copy
  check (`VICTORY_FETCH_CHECK=1`, set by `play-8gb.ps1`) leaves the copies it
  looked at in `COPY_DEST`; when nothing else was sent to one, the hash pass
  read it in that state. Fix: `host\send.rs` and `host.rs` transition every
  hashed copy to `NON_PIXEL_SHADER_RESOURCE` before the hash pass, sent to or
  only looked at. `play-amd.ps1` does not set `VICTORY_FETCH_CHECK` at all.

Both errors are gone in every run since (0 of each).

### 2. The device lost 40-75 s after the title starts loading (worked around)

`DXGI_ERROR_DEVICE_RESET`, "the hardware took an unreasonable amount of time
on a *different* Device Context", no page fault, no unfinished list in the
breadcrumbs, always just as the title starts drawing its first scene (frames
go from 33 ms to over a second). The memory budget the system gives the card
is usually cut a second or two before (that is the hang starting; TDR is 2 s).

**Cause: submissions sent ahead of the card** (`VICTORY_LATE_WAIT`, which
`VICTORY_RELAY` turns on). With it, any stage, every run was lost. Without it,
no run was. Which part of sending ahead hangs this card is **not found yet**;
see "Ruled out" below.

## The runs

"Bare" runs set only the settings named (and the paths); the others use the
launcher of their time. Times are seconds after Enter at the first screen.

| Run | Settings | Result |
|---|---|---|
| user's | `play-8gb.ps1` (relay 2, NVIDIA settings) | lost |
| 1 | `play-amd` first version (relay 2), both D3D12 fixes | lost |
| 2 | + keep-awake queue off | lost |
| 3 | + relay copy queue and uploads ahead off | lost |
| 4 | Series S | lost |
| 5 | Wallpaper Engine closed | lost |
| 6 | `VICTORY_RELAY=0` | **stable**, 3.1 fps |
| 7 | relay 2, `VICTORY_LATE_WAIT=2` (present waits) | lost |
| 8 | relay 2, `VICTORY_CARD_STEPS=0` | lost, 36 s |
| 9 | `VICTORY_RELAY=1` | lost, 36 s |
| 10 | relay 2, `VICTORY_LATE_WAIT=1` | lost, 47 s |
| 11 | bare: `VICTORY_RELAY=2` only | lost, 43 s |
| 12 | bare: relay 2, `VICTORY_LATE_WAIT=0` (copy-back thread, no sending ahead) | **stable** 4 min, 3.1 fps |
| 13 | bare: `VICTORY_RELAY=0`, `VICTORY_LATE_WAIT=3` (sending ahead, no relay) | lost, 45 s |
| 14 | bare: relay 2, `VICTORY_LATE_MET_WRITES=0` (new switch) | lost, 55 s |
| 15 | bare: relay 2, both sweeps off | lost, 41 s |
| 16 | bare: relay 2, `VICTORY_LATE_WAIT_LISTS=24` | lost, 50 s |
| 17 | bare: relay 2, `VICTORY_LATE_WAIT_WRITES=0` | lost, 75 s |
| 19 | bare: relay 0, `VICTORY_VIEW_BYTES=0` | **stable**, 3.1 fps (no gain) |
| 20 | bare: relay 0, Series S | **stable**, 4.6 fps (steady) |
| 21 | bare: relay 0, Series X, `VICTORY_OUTPUT=1920x1080` | **stable**, 4.6 fps (drops to 2) |
| 22 | bare: Series S, `VICTORY_CARD_TIMES=1` (relay on by default) | lost, 36 s |
| 23 | `play-amd` defaults, Series S | **stable** 5 min, 4.5 fps |
| 24 | `play-amd` defaults, Series X | **stable** 5 min, 3.1 fps |
| 25 | defaults, Series S, `VICTORY_CARD_TIMES=1` | **stable**, 4.4 fps |
| 26 | + `VICTORY_CARD_BUFFERS_MIN_KB=32`, `_MB=1024` | **stable**, **5.4 fps** (now a default) |
| 27 | + `VICTORY_CARD_WINDOWS_MB=2048` | stable, 5.3 fps (no gain) |
| 28 | + `VICTORY_WINDOWS_BAR_MB=2048` instead | stable, 5.3 fps (no gain) |
| 29 | **`play-amd` final defaults** (Series S, card buffers) | **stable 10 min, 0 errors, 5.4 fps** (5.1-5.7) |
| 30 | + `VICTORY_PORT_DESCRIPTORS`, `_GUARD`, `_JOURNAL` | stable, 5.5 fps but dips to 4.6 (left off) |
| 31 | relay 2, `VICTORY_D3D12_DRED=1` (full breadcrumbs, every list) | lost, 43 s; still no unfinished list, no page fault |
| 32 | relay 2, `VICTORY_WAIT_RESIDENT=0` | lost, 38 s |
| 33-35 | relay 2 under AMD Radeon GPU Detective | never left the title screen (a Windows Security dialog held the focus) |
| 36 | relay 2 under Radeon GPU Detective, `VICTORY_KEYS` for Enter | lost, 37 s; RGD: "error trying to collect a trace", no dump |
| 37 | relay 2, `VICTORY_LATE_WAIT_LISTS=1` (one list in the air) | lost, 38 s |
| 38 | relay 2, `VICTORY_CARD_ALL=1` (every buffer copy two-sided) | lost, 44 s |
| 39 | relay 2, `VICTORY_CARD_ALL=1`, `VICTORY_WINDOWS_OWN=1` | lost, 46 s |
| 40 | relay 2, `VICTORY_SLOTS_SETTLE=1` (new: slot passes wait for flights) | lost, 43 s |
| 41 | relay 2, `VICTORY_LATE_EACH=1` (new: every submission settled at once) | lost, 44 s |
| 42 | relay 0, `VICTORY_LATE_WAIT=1`, `VICTORY_LATE_EACH=1` (launcher) | lost, 45 s |
| 43 | relay 2, `VICTORY_SEND_OWN=0` (no scatter pass) | lost, 41 s |
| 44 | bare: `VICTORY_LATE_WAIT=1`, `VICTORY_LATE_EACH=1` | stable 5 min |
| 45-54 | the same plus halves of the launcher's settings | 4 stable, 6 lost at 56-89 s, with no one setting common to the losses |
| 55 | **`play-amd` defaults, rebuilt with every fix** | **stable 10 min, 0 errors, 5.3 fps** (4.9-5.6) |
| 56 | Series X, `VICTORY_OUTPUT=1600x900` | stable, 3.5 fps |
| 57 | Series S, `VICTORY_OUTPUT=1280x720` | the title stops: its upscaler wants 1920x1080 on Series S |
| 58 | `VICTORY_CARD_AWAKE=1` | 5.1 fps: the keep-awake queue never started with the relay off |
| 59 | `VICTORY_CARD_AWAKE=1`, after `host.rs` starts it on that path too | **stable 6 min, 8.6 fps** (7.2-8.8) |
| 61 | **`play-amd` defaults (now with the card kept awake)** | **stable 10 min, 0 errors, 8.4 fps** (7.9-8.7) |
| 62 | + ports 2, 6, 7 | stable, 8.5 fps (noise) |
| 63 | + `VICTORY_VIEW_BYTES=0` | stable, 8.4 fps |
| 64 | + `VICTORY_LAND_THREADS=8` | stable, 8.4 fps; copying back still 33 ms |
| 65 | + `VICTORY_LAND_THREADS=8`, `VICTORY_LAND_SKIP=1` | stable, 8.4 fps |
| 66 | + `VICTORY_CARD_BUFFERS_MB=2048` | stable, 8.3 fps; still 1017 MB of card copies (every buffer that qualifies is there already) |
| 67 | + `VICTORY_CARD_BUFFERS_MB=3072`, `_MIN_KB=16` | stable, 8.4 fps |
| 68 | `VICTORY_RELAY=2`, `VICTORY_LATE_WAIT=0` (the relay's copy-back side alone) | stable, 8.4 fps |
| 69 | relay 2, `VICTORY_LIST_POOL=0` (host lists not used again) | lost, 38 s |
| 70 | bare: `VICTORY_LATE_WAIT=3`, `VICTORY_WAIT_RESIDENT=0` (the drawing queue is the title's only context) | lost, 43 s |
| 71 | defaults, `VICTORY_STAGE_TIMES=1` | per frame: 41 ms waiting for the card, 34.5 copying back (30 on the processor), 8.5 copies in the card's memory, 4.1 the write watch |
| 72 | + `VICTORY_CARD_WINDOWS_MB=2048` | 8.3 fps (no gain) |
| 73 | + `VICTORY_PORT_CONSTANTS=1` | 8.7 fps; the 174 MB heap no longer compared on the CPU (365 MB a frame); copying back 32 ms |
| 74 | + `VICTORY_RESIDENT=count` | 1 copy (12.6 MB) could keep its output on the card: not worth building |
| 75 | **defaults + `VICTORY_PORT_CONSTANTS=1`** (now a default) | **stable 10 min, 0 errors, 8.9 fps** (8.0-9.2) |
| 76 | + `VICTORY_WIDE_MERGE=1` | stable 5 min, 8.7 fps: copying back 33-35 ms, no faster on 8 threads |
| 77 | defaults, copying back timed by part | 8.8 fps; copying back 33 ms: 4.8 waiting for the fetch, 28 merging (each piece read, merged a byte at a time, put back through the guards under their one lock, then sent up whole again) |
| 78 | + `VICTORY_SYNC_LAND=1` (new: merged as the relay lands) | stable 5 min, 0 errors, 11.0 fps: merging 8.5 ms, 20 MB a frame sent up against 139, but 149 MB fetched against 69 (the card's hashes of merged pieces went stale) |
| 79 | the same, the compare storing its hashes | **stable 5 min, 0 errors, 12.6 fps** (10.8-13.1): copying back 10.5 ms, 68-84 MB fetched; now a default |
| 80 | A/B: `VICTORY_PORT_GUARD`, `_PORT_JOURNAL`, `_ASK_SPREAD` | stable 6 min; every combination 75-82 ms against 75 with all off: left off |
| 81 | A/B: `VICTORY_GROUP_SKIP` (new), `VICTORY_JOIN_BARRIERS` | stable 6 min; 78.5-80.2 ms, all four within noise: left off. The title's 692 barrier groups a frame all read as the PC's layout; only 55 follow no write |
| 82 | `TdrDelay=8` (set as admin, rebooted) + `-Relay` | **lost the card 35 s after Enter**, as the world began drawing: `DXGI_ERROR_DEVICE_RESET`, no breadcrumbs, the log still being written 2 s before. The longer timeout changed nothing: not a timeout |
| 83 | defaults, after the reboot | stable 4 min, 11.8 fps (84.8 ms), copying back 13.8 ms |
| 84 | + `VICTORY_LAND_THREADS=8`, `VICTORY_WIDE_THREADS=12` (new), `VICTORY_VIEW_THREADS=8` | **stable 4 min, 12.3 fps** (81.4 ms): copying back 10 ms, refreshes no faster; now defaults |
| 85-86 | relay under AMD's Radeon Developer Panel (crash mode, enhanced), the second with `VICTORY_HOLD_ON_LOSS=60` (new) | lost at 34 s; no dump either time ("error trying to collect a trace") |
| 87 | relay, RivaTuner and MSI Afterburner closed | lost at 35 s: not them |
| 88 | relay, `VICTORY_D3D12_DEBUG=1` | lost at 39 s. The debug layer: "Kernel memory failure"; at the loss every submission of ours had finished and the submitting thread had been idle 1 s. Windows logged no display-driver timeout (event 4101) for any loss tonight: not a hang |
| 89 | relay, the process sampled every 1.5 s from outside | private memory 8.6 -> 22 GB and the card's memory in the PC's RAM 1.3 -> 7.5 GB in the 10 s before the loss |
| 90 | relay, page files raised from 10 to 32 GB each (commit limit 51 -> 96 GB) | **lost at 39 s with 57 GB left to commit: not the commit limit**. 6 GB of RAM free at the loss |
| 91 | relay under the panel's command line, after AMD's `AddUserToGroup.bat` (ETW key added) and a reboot | lost; the panel never connected |
| 92 | relay under the Radeon Developer Panel's window, Crash Analysis, hardware crash analysis on | lost at about 35 s; **the panel: "exited with no crash detected"**. The driver saw no GPU crash, hang or fault: the device was removed on Windows' side, every thread of ours finding it gone at its next call |
| 93 | relay under a Windows GPU kernel trace (`wpr -start GPU`) | lost at 41 s; **the trace names the cause** (see "The relay's loss: found") |
| 94 | relay + `VICTORY_WINDOWS_BAR_MB=4096` (windows in the card's memory, no PC side) | lost at 33 s; the card's memory in use 8 -> 10 GB, so windows did move: not enough |
| 95 | relay + windows in the card + `VICTORY_SHARED_WC=1` (new test switch: every `shared_buffer` write-combined) | lost at 47 s: not enough either |
| 96 | relay + `VICTORY_LIST_IDLE_MOST=48` (new) | lost at 44 s; host lists alive unchanged (~1,125) |
| 97 | relay off under a kernel trace | segment 2 peaks at 1.20 GB. The 1 MiB command memory chunks: 632 at the start (a host list for each of the title's lists), 405 as the world loads (preludes) |
| 98-102 | `VICTORY_LAZY_HOSTS=1` (new), its first versions | a double close fixed; it needs thin lists, which only the relay turns on |
| 103 | relay + lazy hosts, empty recordings give their host list back | **58 s** (lost); host lists alive at the title screen 793 -> 176 |
| 104 | + `VICTORY_LIST_IDLE_MOST=24` | **69 s**, in the world at 11-17 fps (lost) |
| 105 | + `VICTORY_LATE_WAIT_LISTS=96` | **191 s** (lost); ~1,050 host lists still alive: held by the retire lag |
| 106 | + `VICTORY_BURY_LAG=16` | **stable 6 min, 11.6 fps** (relay off ran 8.9 in run 99, both without the user's power limit); ~510 host lists alive |

## Ruled out: a preemption timeout (run 82) and the commit limit (run 90)

With the drawing queue as the process's only GPU context (run 70) the device
is still reset (`DXGI_ERROR_DEVICE_RESET`: another context's fault), with no
page fault, no unfinished breadcrumb, and nothing Radeon GPU Detective can
take. What fits every run: when the desktop compositor (DWM) or another
process needs the card, Windows asks it to preempt the title's work; if that
takes longer than the timeout, the card is reset and the waiting context is
the one named. Without sending ahead the card stands idle between the ~40
submissions of a frame, so nothing ever has to be preempted; sending ahead
keeps it busy without gaps (fewer gaps, rarer losses, with
`VICTORY_LATE_EACH`), and the losses begin as the first scene's long
dispatches do. Not proven.

**The test:** raise `TdrDelay` (HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers,
DWORD seconds, default 2; needs an administrator and a restart) to 8 and run
`scripts\play-amd.ps1 -Relay`. A loss that goes away or comes much later is a
timeout, not a hang. **If so, the fix in the layer:** make room for the
compositor without giving up the overlap: split long title submissions,
or cap how long work is queued ahead (`VICTORY_LATE_WAIT_LISTS` counts lists,
not time: a cap in card milliseconds, from the card's timestamps, is the
change), or let the card idle a moment every few milliseconds.

Where an 8.4 fps frame goes (about 116 ms, run 61): 36 ms preparing, 42 ms
on the card, 33 ms copying back what shaders wrote (56 MB), one after the
other on the submitting thread. Overlapping them is what the relay does; on
this card it stays off until its loss is understood.

(Runs 12-22 were meant to use the launcher and ran bare: a slip in the test
script, found at run 22. Their relay results stand, since bare means the relay's
own default, stage 2.)

## What the tools say about the loss

- Full device-removed data (every command of every list breadcrumbed, run 31):
  no list unfinished, no page fault. The card was not stuck in anything we
  sent on the drawing queue.
- AMD's Radeon GPU Detective (run 36) attached to the title's device and,
  at the loss, could not collect a trace: it captures a hang in the
  process's own work, which this is not, by Windows' account too.
- One list in the air at a time (run 37) is lost as 256 are: not a full
  queue starving another context.

- Every submission settled as soon as it is sent (`VICTORY_LATE_EACH=1`,
  runs 41-54): nothing of ours runs on the card while the next is prepared,
  and the card is still lost, later (56-89 s) and not every run. Bisecting the
  launcher's settings under it found no one setting: the loss is a matter of
  chance there, more likely the more is sent ahead. With sending ahead off,
  14 of 14 runs (4-10 min) were stable.

So something sending ahead does on the CPU side, not the card's work itself,
leads to the loss. What is left to look at: when the title is told its work
ran (fence signals and bottom-of-pipe values set behind flights by the relay
thread), and memory the card reads being changed or let go while a
submission runs.

## Ruled out as the cause of the loss

The keep-awake compute queue; the copy queues (relay fetches, uploads ahead);
Wallpaper Engine; the card's memory (Series S has more room and was lost the
same); presenting ahead of the card; the steps done on the card; the relay's
copy-back thread itself (run 12); waits met by a flight's bottom-of-pipe
write; the sweeps that let idle copies go; the number of lists in the air
(even one); flights with bottom-of-pipe writes; the wait for new memory to
be mapped; tiled textures (off: no `UpdateTileMappings` in any run).

Not ruled out, as it needs an administrator: RivaTuner (RTSS, runs elevated,
hooks the title's presents), and a longer GPU timeout (`TdrDelay`, HKLM, needs
a restart) to tell a long stall from a true hang.

## Speed

Median frame rate in the first five minutes of play (frames below 25 fps,
i.e. not menus), relay off:

| | fps |
|---|---|
| Series X | 3.1 |
| Series X, `VICTORY_OUTPUT=1920x1080` | 4.6, with drops to 2 |
| Series S | 4.5 |
| Series S, title buffers on the card | 5.4 |
| the same, the card kept awake | 8.4-8.6 |
| and the constants heap read in place | 8.9 |
| **and what shaders wrote merged as the relay lands it (the launcher now)** | **12.6** |

**The card's clocks.** With the relay off the card stands idle while each of
some 30 submissions a frame is prepared, the driver takes that for a light
load and the clocks fall (seen by the user: low with the relay off, high with
it). `VICTORY_CARD_AWAKE=1` keeps a small compute dispatch running on a queue
of its own between submissions, but it was started only from the paths that
send ahead; `host.rs` now starts it from the waited-for path too. The card
kept high clocks for the whole run without a loss, which also speaks against
the loss with the relay being the card's clocks or power limit.

Output sizes: on Series S the title's upscaler requires 1920x1080 (1280x720
stops the title); Series X at 1600x900 is slower than Series S.

Where the frame goes (Series S, relay off, `VICTORY_CARD_TIMES=1`): the card
runs the title's lists for about 97 ms (compute 70, mesh 17, vertex 12) and
ours for about 6; the submitting thread waits for the card about 127 ms a
frame. Without sending ahead the CPU's preparing and the card's work do not
overlap, which is what the relay was for.

With the relay (before each loss) the same scenes ran 2.4-4.2 fps, the card
doing about 70 ms of work a frame: the loss is not a long job of ours.

Tried without gain: `VICTORY_VIEW_BYTES=0` (the NVIDIA fork's largest win),
windows of title memory on the card (copied or through the BAR).

## The relay's loss: found (run 93)

**Fixed (runs 96-106).** What fills segment 2 is the driver's command memory:
each command allocator's first 1 MiB (and 64 KiB) lies there, and a host list
is an allocator (two with its prelude). A trace of a run without the relay
(run 97) put the segment at 1.2 GB; the relay's extra lists took it over 2 GiB.
The fixes, all in `play-amd.ps1 -Relay`:

- `VICTORY_LAZY_HOSTS=1` (new, `list.rs`, `list/thin.rs`): the lists of ours
  that thin recordings are translated into hold a host list only while they
  record. Submitted, a list's host list is taken and not replaced by a fresh
  one; a recording of nothing (the title makes some 630 lists open and closes
  them) gives its host list back at once. 793 -> 176 at the title screen.
- `VICTORY_BURY_LAG=16` (was 64): a host list that has run is let go 16
  submissions later; with the relay's many lists a frame the 64 held ~1,000.
- `VICTORY_LATE_WAIT_LISTS=96` (was 256) and `VICTORY_LIST_IDLE_MOST=24` (new;
  was 512): fewer lists in the air and kept idle.


A Windows kernel trace of the graphics stack over a relay run, read with
`xperf -a dumper` around the loss:

- The video memory manager, preparing a packet of ours (`PagingPreparation`),
  tried 15 times to reserve room in **segment 2** (`ReserveResource`), and each
  failed with `0xC0000001`. Segment 2 then held 2,143,166,464 bytes.
- It then marked our device as in error itself (`VidSchMarkDeviceAsError`,
  from the System process, not from user mode, reason 12). Every error the
  layer saw came after that.

The card's segments (`ReportSegment`): 1, the card's own 12.8 GB; **2, 2 GiB
exactly, of the PC's memory**; 3, 32 GB of the PC's memory; 4, 34 GB. In the
6 s around the loss the layer made some 3,200 allocations (about 3.7 GB) that
may live only in segment 2, and 2,700 (1.3 GB) that may live in segments 1 or
2. These are the layer's buffers in the PC's memory that the CPU reads as well
(`Host::shared_buffer`: a custom heap, write-back, L0): on this card such
memory is a 2 GiB segment. Without the relay the driver moves what the next
submission does not use out of it between submissions; with flights in the
air, what they use together must stay, and it does not fit. Not a GPU hang,
not RAM, not the commit limit (runs 82-92). The 8 GB NVIDIA card this fork
was tuned on has no such segment.

Runs 94-95: moving the windows to the card's memory and making every
`shared_buffer` write-combined did not stop it. Still to find, with another
kernel trace decoded by heap type: which of the layer's memory ends up in
segment 2 (candidates: the upload heaps of lists and sends, about 2.5 GB
made; title memory opened in place, `crate::inplace` and port 1). Then keep
it out, or keep what the flights in the air use of it under 2 GiB.

The fix is to keep what lives there under 2 GiB while submissions are in the
air: copies the CPU only writes into write-combined memory (segment 3, 32 GB),
or the card's own memory, which the launcher already uses for title buffers.

## What is left

0. **The relay's loss, as of run 90.** Not a hang (no timeout event, nothing
   of ours on the card), not the commit limit, not RTSS. The debug layer's
   "Kernel memory failure" and the burst of memory as the world first loads
   (about 3 GB a second, 7.5 GB of it the card's memory in the PC's RAM,
   which has to stay in physical memory) left physical memory as a suspect, but
   run 84 (relay off, stable) peaked higher than run 90 (relay on, lost):
   9.3 GB of the card's memory and 7.7 GB of the PC's shared with it, against
   8.0 and 6.6. Not memory. What is left needs the driver's own view: AMD's
   crash dump, which needs `scripts\AddUserToGroup.bat` of the tool suite run
   as administrator (and a reboot) before it can collect anything.
   Run 92 did that: the driver saw **no GPU crash at all**. So the card is not
   what fails. The device is removed by Windows' graphics kernel or the D3D12
   runtime, with "Kernel memory failure" from the debug layer and
   `DXGI_ERROR_DEVICE_RESET`: a kernel-side failure in something the relay
   does (it is the same 35 s in, at the first frame of the world, every time).
   Next: a kernel trace of the graphics stack (`wpr -start GPU`, admin) over a
   relay run, which records the failing kernel call.

1. **The relay.** It is what would overlap the CPU and the card and is the
   largest gain left, but this card is lost with it. A next step needs the
   GPU's own view of the hang: AMD's Radeon GPU Detective (a crash dump of the
   card's state) would name the queue and the commands. Raising the TDR delay
   (`TdrDelay` in the registry, needs a restart) would tell a long job from a
   true hang, but changes a system setting.
2. **Ports** (`VICTORY_PORT_GUARD`, `_JOURNAL`, `_DESCRIPTORS`): tried together
   (run 30), no clear gain.

**Copying back.** After each submission what the title's shaders wrote to
copies in the card's memory is fetched and put into title memory. This was
28 of the 33 ms (run 77): each piece read from title memory, merged a byte at
a time, written through the write watch's guards (opening them under their one
lock, which is why 8 threads did no better, run 76) and then sent up to the
card whole before the next submission. `VICTORY_SYNC_LAND=1` merges it the way
the relay's landing does (`land.rs`): one pass a piece on the landing threads,
through a view of the title's pages beside the guards, and nothing sent up
again; the card's compare stores the hashes it makes, so a piece written once
is not flagged at every later submission. Frame 113 -> 79 ms.

## Fixed on the way

- `host\send.rs`: the scatter pass that stores single words into card
  copies wrote through a root UAV with no bounds; a bad offset would land in
  whatever allocation lies behind the copy. It now gets the copy's size and
  skips stores outside it or off 4 bytes. (Not the cause of the loss: run 43.)

## New switches

- `VICTORY_SHARED_WC=1`: a test; the layer's shared buffers in
  write-combined memory (slow CPU reads). Did not stop the relay's loss.
- `VICTORY_HOLD_ON_LOSS=<s>`: the process waits that long when the card is
  lost, for a crash dump tool.
- `VICTORY_WIDE_THREADS=<n>`: the threads kept for refreshes and snapshots
  (default a quarter of the logical processors, 2 to 6). 12 in the launcher.
- `VICTORY_GROUP_SKIP=1`: the title's barrier groups are read (they have
  the PC's `D3D12_BARRIER_GROUP` layout) and the wait for every earlier
  shader write is left out for groups that follow no write. Off: only 55 of
  692 a frame qualify, no gain (run 81). Every run logs what the groups hold.
- `VICTORY_SYNC_LAND=1`: the waited-for path merges what shaders wrote to
  copies in the card's memory as the relay lands it (see Speed). On in the
  launcher.
- `VICTORY_SLOTS_SETTLE=1`: the heap and texture passes that rewrite view
  slots wait for the flights in the air first. Off; did not stop the loss.
- `VICTORY_LATE_EACH=1`: every submission sent ahead is settled at once. Off;
  for diagnosis.

- `VICTORY_LATE_MET_WRITES=0`: a wait for a memory value that a flight's
  bottom-of-pipe write meets waits for the flight to land, so the value is in
  title memory when the work behind the wait runs. Off by default; did not
  stop the loss (run 14).

## Runs 107-110 (2026-11-28, relay with the fix, Afterburner on)

| Run | Settings | Result |
|---|---|---|
| 107 | `play-amd.ps1 -Relay` settings, 10 min | stable, 12.1-12.5 fps, ~500 host lists alive |
| 108 | same, 3 min, who waits for new memory to be mapped | stable, 12.4 fps; ~580 waits a second, all from `HostList::budget` (a 256-byte shared buffer per list made anew) on the list threads |
| 109 | same + budget buffers kept for the next list (`VICTORY_KEEP_BUDGETS=1`) | stable, 11.8 fps; waits 580 -> 180 a second |
| 110 | same build, `VICTORY_KEEP_BUDGETS=0` | stable, 12.4 fps |

The waits were off the submitting thread, so keeping budgets did not pay; it is off by default.
Frame of run 107: 80 ms, of it 35 preparing (copies 12), 33 on the GPU, 19 copying back; the
relay's landing thread waited 55 ms a frame for the card. Relay-off with Afterburner ran ~12.3 fps
earlier, so on this card the relay is now stable but about as fast, not faster.

## Runs 111-117 (2026-11-28): where the frame goes with the relay

All with the `-Relay` settings, 3-4 min, Series S. The card is ~88% busy in every run: the relay has
made the game GPU-bound on this card, and the submitting thread waits ~33 ms a frame for it.

| Run | Change | fps | Reading |
|---|---|---|---|
| 111 | `VICTORY_CARD_AWAKE=0` | 11.9 | no gain: the relay keeps the card fed already |
| 112 | `VICTORY_GPU_TIMING=1` | (7) | the card per frame: title's lists 73.7 ms, preludes 5.5, compares 6.0: ours is ~12 ms |
| 113 | `VICTORY_BARRIER_TEST=both` (unsafe, timing only) | 12.2 | no gain: the 690 full waits a frame cost nothing measurable; artifacts got worse |
| 114 | `VICTORY_D3D12_DRED=faults` | 11.9 | no gain over `light` |
| 115 | timing + `VICTORY_D3D12_DRED=1` | (6) | by command: dispatch 24.7 ms, indirect 27.4 (nearly all compute), mesh+draw 4.6. Heaviest compute pipelines: 919bafe017d59512 8.9 ms, 7a071f906f98311b 4.2, 34fb51b8a0312e82 3.8, 39f0e9aeb156a61c 3.2, 6a6c7b7fde59134f 2.0 |
| 116 | `VICTORY_CARD_BUFFERS_MB=2048`, `MIN_KB=4` | 11.8 | no change: card copies stayed 843 MB, the cap was never hit |
| 117 | `VICTORY_CARD_WINDOWS_MB=3072` | 11.6 | ~600 MB of windows moved to VRAM, no gain |

What is left is the title's own compute shaders as translated: ~52 ms a frame on a card about three
times a Series S, which runs the same work in a 33 ms frame. Getting near 30 fps needs work on the
translated shaders' code (the five pipelines above are 22 ms), not on the layer's settings.

Dark-cutscene artifacts (FSR-looking, in dark areas): gone in the timing runs, where each list runs
alone and is waited for, back in every overlapped run. So they are a race between work in the air and
what it reads or what is copied back, not FSR itself. Next to try, with someone watching the cutscene:
`VICTORY_WINDOWS_OWN=1` (submissions in the air keep the window bytes they were prepared with).

## Other forks tried (2026-11-28)

- Run 118: this tree with the `VICTORY_*` switches of crossducking/RAZDA4A-XEN that exist here
  (SUBMIT_FRAMES=2, PLACED_ORDER, WIDE_SPIN, JOIN_BARRIERS, UP_QUEUE, LAND_SKIP, PORT_JOURNAL/GUARD/DESCRIPTORS,
  THIN_THREADS=4, KEEP_SHOWN=2, ...): 11.8 fps, no gain.
- RAZDA4A-XEN `dev` (4672385) built from source (`a local checkout`, release), its native preset:
  device lost 104 s in (razda1, the relay's segment-2 pattern: LIST_IDLE_MOST=1024, LATE_WAIT_LISTS=160);
  with 24 / 96: stable, **7 fps** (razda2). Its ~31 fps is an RX 9060 XT (RDNA4); its FSR 4 ML upscaler has
  no RDNA2 path here ("DeserializeComputePipelineStateX FAILED ... falling back").
- DexNom/VIctory: ray tracing at 4K, 1.1-1.3 fps on an RX 7900 XTX by its README. Marvisak/VIctory: fixes.

## Runs 119-120: the heaviest shaders

The five heaviest compute programs (run 115) are the title's volumetrics and GI:
`scattering_transmittance_system:CS_Gather_Classified_11` (919bafe017d59512, 8.9 ms),
`CS_GatherRaymarchedLocalLightsClassified20` (7a071f906f98311b, 4.2 ms),
`indirect_diffuse_lighting:CS_ScreenProbes_TemporalResolve_ReflectiveCaustics` (34fb51b8a0312e82, 3.8 ms),
`CS_ScreenProbes_ActivateRays` (39f0e9aeb156a61c, 3.2 ms).

- Run 119, `VICTORY_SKIP_PIPELINES` of the two scattering gathers (13 ms of card time; fog wrong): 12.6 fps
  against 11.9. Taking 13 ms off the card gives ~5 ms of frame: the card is not the only wall.
- New `rdna::LEGACY_NAN` (`VICTORY_RDNA_FLOAT=31`, opt-in): `v_mul_legacy_f32` where neither factor is
  known finite becomes the product and 0 where it is NaN (2 instructions) instead of the
  min(|a|,|b|) == 0 test (5). The gather: 7,983 -> 7,028 instructions, FAbs 637 -> 63, validates.
  Run 120: 11.6 fps, no gain. Left off by default.

The card counts as ~86% busy, but cutting its work barely moves the frame, and the user sees high clocks
at low power: much of that "busy" is likely lists queued behind fences (the relay's waits for flights'
bottom-of-pipe writes, ~17 a frame) rather than shaders running. Next: a GPU timeline (`wpr -start GPU`,
GPUView) to see the gaps; needs an elevated prompt.

## Run 121-122: a GPU timeline (wpr -start GPU, 25 s of play, first 11.3 s decoded)

Per hardware context, time from a DMA packet's start to its completion:
- the layer's main queue: 95.5% busy, 243 packets/s, median 7.4 ms each;
- a second queue of ours: 59.7% (1.4 ms packets);
- the system's paging context (page tables, residency): 6,066 tiny packets/s (45 us), 28% busy;
- Wallpaper Engine (`wallpaper64.exe`): 41% of one context (12 ms packets, 30/s); it keeps rendering
  beside a windowed game.

Run 122 with Wallpaper Engine closed: 12.2 fps (11.9-12.4 before). Small: its packets mostly did not
sit in the game's way. The main queue is busy nearly all the time; what it runs besides shaders is the
next question (~6,000 paging packets a second from placing and mapping title memory).
Decoding: `xperf -i run.etl -tle -a dumper`, lines DmaPacket/QueuePacket, scratch dma.py / ctx.py.

## Runs 122-126: buffers made and let go every second (12.2 -> 21.6 fps)

The GPU timeline (run 121) showed ~6,000 paging packets a second; the layer's counters showed why: ~560
new GPU buffers a second, each a `MakeResident`, a page-table update and a wait (`host::mapped`).

| Run | Change (on the -Relay settings) | fps | New buffers |
|---|---|---|---|
| 122 | Wallpaper Engine closed (it renders beside a windowed game) | 12.2 | shared ~260/s, card ~300/s |
| 123 | `LIST_IDLE_MOST=96`, `KEEP_BUDGETS=1` | 13.0 | 42/s, 20/s |
| 124 | `LIST_IDLE_MOST=192` | 13.7 | 44/s, ~0; ~595 lists alive |
| 125 | `LIST_IDLE_MOST=512` | 13.4 | the same; 712 alive (closer to segment 2's limit) |
| 126 | 192 + new `VICTORY_KEEP_UPLOADS=1` (`HostList::upload`'s shared buffers pooled by size class, back when the list resets) | **21.6** | ~4/s |

Afterburner during run 126: GPU 99%, 141-147 W, 2.78 GHz, 21.4 fps. All of it is now the default of
`Play.cmd` (the relay on; `-NoRelay` for the old path). `scripts\ab-sensors.ps1` reads Afterburner's
sensors; trials log them to `<Name>.sensors.txt`.

## Runs 127-132: the submitting thread, then the image (24.3 -> 25.9 fps)

| Run | Change | fps |
|---|---|---|
| 127 | `VIEW_THREADS=14` | 21.7 (no change) |
| 128 | `VICTORY_PORT_JOURNAL=1`: the heap-sync round asked for at the title's submit (wait 7.3 -> 2.1 ms) | 23.1 |
| 129 | + `PORT_GUARD=1`, `PORT_DESCRIPTORS=1` | 24.3 |
| 130 | `LATE_WAIT_LISTS=128` (544 host lists alive) | **25.9**; card 98% busy |
| 131 | Series S `VICTORY_FFX_SCALE=0.85` | the title crashed at load (as 0.5 did): not usable |
| 132 | `--console series-x`, `VICTORY_OUTPUT=1920x1080`, `VICTORY_RENDER_SCALE=0.85` (~1632x918 rendered) | ~21 (first run: shaders and textures not cached, stutters) |

All of 128-130 are in `play-amd.ps1 -Relay` (the default of Play.cmd).
| 133 | Series S, `VICTORY_GROUP_SKIP=1` (54 of 688 barrier groups a frame follow no write) | 25.9 (no change) |
| 134 | **New default:** `--console series-x`, `VICTORY_OUTPUT=2560x1440` (the user's monitor; the title's own upscaler from 2/3, ~1707x960) | **20.5**, card 98% busy, 588 host lists |

Ray tracing stays off: the title builds its own structures with compute shaders (`VICTORY_BVH_BUILDER=1` turns
the builder on) and walks them with the console's intersection instructions; DXR cannot take the console's
format as is, and with it on frames were 67-85 ms where off they were 45-58 (notquiteog/VIctory's numbers).
Next on the card: our own work there, ~11.5 ms a frame in run 112 (compares 6.0, preludes 5.5). The compares
go away only with shaders marking the pages they write (DexNom/VIctory cd94d3538, +1,058 lines across the
translator and the GPU crate; this tree has none of it yet).

## Runs 135-136: the title's ray tracing on (the user's choice: reflections and lighting right)

- Run 135, `VICTORY_BVH_BUILDER=1` on Series X at 1440p: stable 4 min, ~11.8 fps (20.5 without). Now the default
  of `Play.cmd` (`-NoRayTracing` turns it off). Frame 83 ms: card 93% busy, the submitting thread waits ~40 ms.
  The PC had 1.6 GB of RAM free (the layer's private memory 29.6 GB).
- Run 136 (timing): the heaviest programs are the ray walkers:
  `indirect_diffuse_lighting:CS_ScreenProbes_TraceRays_RayBinning_BVH_Mixed_ShaderBinning_WithFar` (f22a76fcb967ee59) 7.8 ms,
  `sr_tracing:CS_RaytraceVBuffer_RayBinning_ShaderBinning_Mixed_WithFar` (6d7fe7745ab9c6d8) 5.6 ms,
  `indirect_light_probes:CS_IrradianceCache_GatherVBuffer_WithFar` (b58eb3ca6ee46427) 3.1 ms,
  `CS_Primary_GatherVBuffer_WithFar` (3592426e3e9142d8) 2.1 ms, `CS_GatherAlphaVBuffer_WithFar` 1.6 ms.
- `image_bvh_intersect_ray` is emulated (`victory-shader/src/emit/intersect.rs`, exact to the console): each
  node is read from title memory through the copies' directory (`Lower::memory`), one look per 64 bytes. The
  reflection walker's DXIL: 29,280 lines, 786 raw loads, 334 heap handles. Next: keep the page a lane's walk
  stays in (nodes of one structure lie in few 64 KiB pages) instead of a directory look per node, or have the
  structures' memory in one host buffer (`BvhNodes::Resource`'s path) so a node is one load.

## Runs 137-138: what the ray walkers' time is

- Run 137, new `VICTORY_BVH_UNIFORM=1` (a measurement: the node reads take the wave's first lane's host copy, a
  uniform handle, no per-lane loop over copies; `intersect.rs` `UNIFORM_NEXT`, keyed in the shader cache):
  11.5 fps against 11.8. The non-uniform handles cost nothing measurable, so a wave-uniform fast path would not
  pay. What is left is the walk itself: per node a directory read, then the node read that depends on it, and
  the exact box and triangle math.
- Run 138, `VICTORY_RENDER_SCALE=0.58` (about 1485x835 to 1440p): 13.2 fps against 11.8 (+12% for 24% fewer
  pixels). Not made the default (the user wants resolution); `-More @{VICTORY_RENDER_SCALE='0.58'}` gives it.
- Next for the walkers: keep the last directory entry a lane looked up across the walk's loop (most nodes of a
  structure lie in a few 64 KiB pages), which takes the dependent directory read off most node reads. Needs
  state carried through the translated loop: a change to `Lower`'s loop lowering, not to `intersect.rs` alone.

## Runs 139-141: texture loading, and the ray walkers keeping their last page

- Run 139, `VICTORY_TEXTURE_LOOK_MS=250` (now in `play-amd.ps1`): a texture first viewed in part shown whole in
  4.7 s on average (half under 0.5 s) against 10.1 s (half under 2 s) in run 135. Textures whose memory the
  title had not streamed in yet still wait ~20-30 s: the title's own streaming (DirectStorage, 20 workers,
  zlib and BCPack on the CPU); the upload queue had only ~285 slots due.
- New `VICTORY_BVH_PAGE=1` (`emit::bvh_page`, off by default; keyed in the shader cache): each
  `image_bvh*_intersect_ray` also reads and writes three hidden VGPRs above the program's (`ir::effects`):
  the last page + 1, its copy's number and start, carried through the walk's loop by the SSA renaming. A node in
  the same 64 KiB page skips the directory read (`intersect.rs` `bvh_memory_kept`; `Lower::memory` split into
  `memory_page`, `memory_entry`, `memory_view`). All six walkers validate; the picture looked right (run 140).
- Run 141 (timing), per frame against run 136: TraceRays 7.84 -> 4.88 ms, RaytraceVBuffer 5.59 -> 6.29,
  IrradianceCache_GatherVBuffer 3.13 -> 3.83, Primary_GatherVBuffer 2.12 -> 2.81, GatherAlphaVBuffer 1.58 -> 2.21;
  the five 20.3 -> 20.0 ms. The screen-probe walk stays in its pages; the others hop, and pay the branch. A
  per-program choice (on for f22a76fcb967ee59 alone) would keep the 3 ms.

## Runs 142-143: the kept page in one walker only, and how far one timing run can be trusted

- `VICTORY_BVH_PAGE=<hash>,...` now names programs (`emit::for_program`, set by `shader_cache.rs` with the
  pipeline diagnostics' hash). Run 142 (`=f22a76fcb967ee59`, every shader translated anew for the new cache key):
  TraceRays 8.39, RaytraceVBuffer 8.26, the gathers 4.65 / 2.22 / 1.10 ms. Run 143, the same with the cache warm:
  9.56 / 7.17 / 4.47 / 3.61 / 2.44 ms.
- The walkers the switch does not touch moved 30-70% between runs 136, 141, 142 and 143: one 3-minute timing
  run times whatever the cutscene shows at that moment. Run 141's 7.84 -> 4.88 ms is inside that spread, so the
  kept page is not shown to help; it stays off. A walker change needs timing over the same frames (a replay)
  or several runs each way before it counts.
- TraceRays over the other four walkers in the same run: 0.63 (136, off), 0.32 (141, on for all), 0.52 and
  0.54 (142-143, on for it alone). The switch reaches the program (the same blake3 of the same bytes on both
  sides; the pipeline library is named by the translated code), so this ratio moves with the scene too.
- A recorded frame would settle it (`docs/replay.md`), but recording failed twice (runs 144-145, relay on and
  off): the capture stood still >30 s copying the card's memory out (~77 MB/s, 3.7 GB written) and the title's
  own hang check wrote to address 0 and ended it. Recording a ray-traced Series X frame needs a faster
  snapshot first.
- Ray-traced frame on the card (run 136): 85.8 ms; the title's commands 62.0 (the five walkers ~20), the rest
  of its lists 13.2, preludes 7.2, compares 3.4.


## Runs 146-147: one directory read per 128-byte box node, and measuring by the run's average

Timing runs are now read as the average of all of a run's reports (25-27 of them), not the last one: the
last one alone moved 30-70%. By that average, the kept page (`VICTORY_BVH_PAGE`) made TraceRays slower,
7.85 ms (run 136) against 13.4 / 11.2 / 16.0 (runs 141-143): it stays off.

New `VICTORY_BVH_HALF=1` (`emit::bvh_half`, off; keyed in the shader cache): a 32-bit box node's second 64
bytes take their copy from the first half's directory entry; only a node starting in a page's last 64 bytes
reads the directory again (`intersect.rs` `bvh_second_half`). The six walkers validate; their DXIL changes.

| ms a frame, run average | 147 (off, same build) | 146 (`BVH_HALF=1`) | 136 (off, earlier build) |
|---|---|---|---|
| TraceRays f22a76fcb967ee59 | 9.42 | 9.94 | 7.85 |
| RaytraceVBuffer 6d7fe7745ab9c6d8 | 5.79 | 6.04 | 6.78 |
| IrradianceCache_GatherVBuffer b58eb3ca6ee46427 | 4.25 | 4.04 | 3.82 |
| all commands | 60.0 | 61.7 | 60.3 |

No gain: the walkers' time is not in their memory lookups (neither kept pages nor one look less moved them
beyond the runs' own spread, ~10-20% on the average). What is left is the walk itself as the title wrote it,
in emulated node tests; the next step there needs a profiler that sees the card's registers and occupancy
(Radeon GPU Profiler) rather than more guesses.

## Runs 148-149: the default's numbers, what the card's compiler makes of a walker, and memory

- Run 148, `Play.cmd`'s settings (Series X 2560x1440, ray tracing): stable 4 min, 10.6 fps on average over
  the run (2.4-16.9; 12.5-13.9 once the cutscene settles), GPU 95%, 142 W (72-170), 2.76 GHz, CPU 53%,
  VRAM 11.4 GB (to 11.6 of 12). The layer's log: the card's budget 11.05 GB with 10.7-11.0 in use, 9.5-10.2 GB
  of the PC's memory shared with the card in use, the 1 GiB of card copies full (96 small buffers, 6 MB,
  turned down: not the walkers' structures, which lie in arenas on the card).
- `trial-amd.ps1` now logs 15 of Afterburner's sensors every 2 s (framerate, frame time, GPU usage, power,
  clocks, both temperatures, fan, VRAM, CPU usage, clock, power, temperature, RAM) and prints average and range.
- Radeon GPU Analyzer (`rga -s dx12 -c gfx1031 --cs-blob <dxil> --rs-bin <rootsig>`; the root signature
  `CBV(b0), SRV(t254, space=1), UAV(u253, space=1)` with the heap-indexing flags, compiled by the SDK's
  dxc as `rootsig_1_1`: RGA's own parser rejects `CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED`) on TraceRays
  f22a76fcb967ee59: 112 VGPRs, no spills, 331 buffer loads, **125 loops, every one a waterfall** over a
  per-lane descriptor (`v_readfirstlane`, `s_load` of the descriptor, wait, the load). 25 of them are the
  node reads; 100 are the program's other reads of title memory by address.
- Run 149, `VICTORY_BVH_UNIFORM=1` timed (the node reads' waterfalls gone, lanes in other copies read wrong
  nodes): all five walkers 1.3-4x slower, all commands 81 ms against 60 (run 147). Wrong nodes make longer
  walks, so it bounds nothing. RAM in use 29.5 GB of 32 (to 31.2) in that run.

## Runs 150-157: a uniform node read, what ray tracing costs in play, and 160 lists in the air

- Run 150, new `VICTORY_BVH_FAST=1` (off; keyed in the shader cache): a node read takes the wave's first lane's
  handle where every lane of the host wave has that copy (`waveAllTrue`), each lane's own otherwise. Validates;
  TraceRays 9.42 -> 8.53, the others up as much, all 60.0 -> 61.0 ms: no gain.
- **Runs 151-153 were not "ray tracing off"**: `play-amd.ps1` sets `VICTORY_BVH_BUILDER=1` unless
  `-NoRayTracing`, so leaving it out of a trial's settings leaves it on (341 builder dispatches a frame).
  `VICTORY_BVH_BUILDER=0` turns it off (run 154: 0). They are three more ray-traced baselines: 12.4, 12.1, and
  `VICTORY_ASK_EARLY=2` (run 155) 12.9 fps, against 12.9 in run 148 (the layer's line, last 20 reports).
- `scripts\timing-diff.ps1 <runA> <runB>`: two timing runs pipeline by pipeline, averaged over all reports.
- In play, ray tracing doubles the submitting thread's own work: asking the write watch 5.7 -> 11.6 ms,
  refreshes 7.7 -> 15.0, card copies 3.7 -> 6.1; the card stood idle behind it 1.0 -> 10.5 ms a frame (98% ->
  85% busy), after waits for "128 lists in the air" (20 ms).
- Run 156, `VICTORY_LATE_WAIT_LISTS=160`: the card idle behind us 3.3 ms, 94% busy, **13.6 fps** (11.9-14.5),
  550 host lists alive. Now in `play-amd.ps1`.

| Run | Profile | fps (settled) | GPU W | CPU W |
|---|---|---|---|---|
| 156 | Series X 2560x1440, ray tracing, 160 lists | 13.6 (11.9-14.5) | 151 | 100 |
| 154 | Series X 2560x1440, no ray tracing | 20.4 (19.8-21.1) | 162 | 109 |
| 157 | Series S, no ray tracing, run 130's settings | 25.2 (24.8-25.7) | 156 | 119 |

## Runs 158-159 and a register survey: the card is now the limit

- Run 158, 192 lists in the air: 13.1 fps (12.7-13.5), 588 host lists: no better than 160.
- Run 159, 160 lists with `VICTORY_WIDE_THREADS=16`, `LAND_THREADS=12`, `VIEW_THREADS=12`: 12.9 fps; the card 97%
  busy (2.0 ms a frame idle behind us). What is left is the card's own work.
- `scripts\rga-survey.ps1 -Dir <VICTORY_EMIT_DUMP folder>`: each translated compute program through Radeon GPU
  Analyzer for gfx1031 (a root signature made from its bindings), VGPRs, scratch, loops, loads. The census of
  `victory translate` (`VICTORY_SHADER_CENSUS=<file>`) now prints the console program's VGPRs and wave form.

| Program | ms a frame | console VGPRs | host VGPRs | scratch | host branches divergent / uniform |
|---|---|---|---|---|---|
| CS_ScreenProbes_ActivateRays 39f0e9aeb156a61c | ~2.5 | 49 | 256 | 5,536 B (19,766 scratch instructions) | 6,067 / 315 |
| CS_Gather_Classified_11 919bafe017d59512 | ~2.5 | 144 | 256 | 3,136 B | 110 / 17 |
| CS_GatherRaymarchedLocalLightsClassified20 7a071f906f98311b | ~1.5 | 112 | 256 | 3,504 B | 212 / 18 |
| CS_GenerateShadowMasks_Checkerboard 5cf00dc39042edaf | ~0.7 | 87 | 256 | 0 | 179 / 16 |
| ScreenProbes_TraceRays f22a76fcb967ee59 | ~8 | 71 | 112 | 0 | |

  At 256 VGPRs a SIMD holds 4 waves: little to hide memory latency with (the card 97% busy at 150 W of 280).
  ActivateRays is 66,501 console instructions, 40,419 of them scalar, 11,898 branches.
- New `VICTORY_SMEM_UNIFORM=1` (off): scalar loads from memory by address through `WaveReadLaneFirst` and the first
  lane's view. No change in these programs (their scalar loads are not by address).
- New `VICTORY_WIDE_ALL=1` or `=<hash>,...` (off; `emit::structure_for`): every lane-mask branch wave-wide
  (`structure_wide`) where the console's waves are the host's. Worse: scratch 3.5 -> 21 KB (7a071f90), 0 -> 25 KB
  (5cf00dc3), RaytraceVBuffer 9.5 KB; ActivateRays unchanged. The guards on every vector instruction cost more
  than the per-lane phis.
- Next on the card: why the per-lane form of these programs needs 2-5x the console's VGPRs (values the console
  keeps in SGPRs and the host's compiler cannot prove uniform); a change to how the lowering represents them, not
  a switch.

### Where the VGPRs of the heaviest programs go (no run; translations of the title's programs only)

Ruled out as the cause of 256 VGPRs where the console has 49-144 (the census of `victory translate` now also counts
the console's packed and 16-bit instructions, SDWA, indexed registers and lane reads/writes):

- 16-bit or packed math: 0 `v_pk_*`, at most 23 16-bit instructions in any of them.
- Registers picked by an index (`v_movrel*`, `s_set_gpr_idx_*`): none.
- The emitter's own passes: `VICTORY_SHADER_OPT=59` (no `REUSE`) and `=43` (no `REUSE`, no `LOADS`) give the same
  VGPRs and scratch to the byte: the driver's compiler does its own.
- Wave-wide branches (`VICTORY_WIDE_ALL`) and uniform scalar loads (`VICTORY_SMEM_UNIFORM`): worse / no change.

`scripts\dxil-spans.py <dumpbin .ll>`: in CS_Gather_Classified_11 (919bafe017d59512, 144 VGPRs on the console) at
most 228 values are alive at one line: 85 phis (registers carried around loops), 54 bitcasts (the same bits as
float and int), 22 extracts, the rest arithmetic, handles and constants. Close to what the console's own program
holds plus the per-lane form's overhead; the step to 256 and scratch is the driver compiler's scheduling and
allocation of it. ScreenProbes_ActivateRays (39f0e9aeb156a61c) is a 66,501-instruction program with 1,989 lane
reads and writes; RGA's live-register analysis has 160-255 VGPRs alive through nearly all of it and SGPRs spilled
into VGPR lanes (`v_writelane`) as well.

No change of the lowering found here gives the driver less to hold; left at that.

## Runs 160-167: memory over the BAR, render scale, and the title's barriers (ray tracing, 160 lists)

ReBAR is on on this PC. Baseline: run 156, 13.6 fps (the layer's line, last 20 reports).

| Run | Change | fps | Reading |
|---|---|---|---|
| 160 | `VICTORY_WINDOWS_BAR_MB=1024` (windows in card memory the CPU writes over the BAR) | 12.9 | no gain; VRAM 11.7 GB |
| 161 | `VICTORY_SEND_BAR=1` (submissions' sends in card memory) | 10.0 | worse |
| 162 | `VICTORY_RENDER_SCALE=0.58` (from 2/3) | 13.9 | +2% for a softer picture: not taken |
| 163 | `VICTORY_BARRIER_TEST=both` (unsafe: no waits) | **19.3** | the waits are the card's biggest cost |
| 164 | `VICTORY_BARRIER_TEST=indirect` (our clamps' waits out) | 12.0 | nothing |
| 165 | `VICTORY_BARRIER_TEST=groups` (the title's groups' waits out) | **19.5** | all of it is the title's 704 group waits a frame |
| 166 | new `VICTORY_GROUP_NARROW=1` | 13.0 | 163 groups a frame left out (ordered by host transitions), picture right (screenshots); no gain |
| 167 | + new `VICTORY_GROUP_ENHANCED=1` | 10.3 | worse: one enhanced global barrier with the groups' scopes costs the AMD driver more than a UAV barrier |

- `VICTORY_GROUP_NARROW` (`list.rs` `groups_need_wait`): a group's UAV barrier is kept after a global or buffer
  barrier that follows a write other than a render target's or depth's, and after a texture barrier between unordered
  accesses; texture barriers after render target, depth, copy or resolve writes, or from stores to reads, are ordered by
  the transition the texture's next use records (`ensure_state`; no texture is simultaneous-access). Off: no gain.
- `VICTORY_GROUP_ENHANCED` (`group_scopes`, `record_scoped`): the groups' sync and access or'ed into one
  `D3D12_GLOBAL_BARRIER` (compute and copy added; an unknown sync bit waits for all). Off: worse.
- The ~480 waits a frame left after those follow real shader stores to buffers that the next dispatches read. Without
  them dependent dispatches overlap: that, not a cheaper wait, was runs 163/165's 19.5 fps. What would shorten them is
  shorter dispatches (the register use above) or another queue for independent work.

## Runs 168-169: ten minutes of the default, and how the title splits its queues

- Run 168, `Play.cmd`'s settings for 10 minutes: stable, 12.5 fps over the last minutes, host lists alive at most 663
  (613 at the end): 160 lists in the air stays clear of the segment-2 loss (~1,000).
- Run 169: the title submits per frame 10 times to its direct queue (197 lists) and 7 times to its compute queue
  (7 lists), nothing to copy queues. Its compute queue is ~5-8 ms of a frame: a host compute queue for it
  (`docs\async-compute-plan.md`) is not worth its risks.
- Run 170, `VICTORY_CARD_AWAKE=0` with the card ~97% busy: 12.8 fps, the core clock 2.38 GHz on average against 2.75:
  the keep-awake queue still holds the clocks up; it stays on.

## Runs 171-172: Series S with ray tracing (FidelityFX to 1080p), and a menu

- Run 171, Series S, ray tracing on, FidelityFX from 2/3 (1280x720) to 1920x1080, `play-amd.ps1 -Relay` settings with
  160 lists: stable 4 min, **17.7 fps** (16.9-18.5), GPU 99% at 154 W, CPU 108 W, VRAM 11.1 GB. Series X at 2560x1440
  with ray tracing: ~13; Series S without: ~25.
- Run 172, + `VICTORY_FFX_SCALE=0.58`: the title ended 25 s past Enter, at its title screen, as 0.85 did (run 131): the
  title takes no FidelityFX scale but its own.
- `Launcher.cmd` (`scripts\menu-amd.ps1`): a numbered menu in the console: four presets (Series X 1440p ray tracing,
  Series S 1080p ray tracing, Series X 1440p, Series S 1080p) and the options one by one (console, ray tracing,
  output, Series X render scale, relay, rebuild); `S` shows the settings `play-amd.ps1` would use. The last choices
  are kept in `%LOCALAPPDATA%\victory-belobug\launcher.json`.

## 2026-11-29 overnight: load-in freezes, Prepare, and the relay's one-frame artifacts

**Load-in freezes.** A draw whose host pipeline is not made yet waits up to 500 ms a frame
(`VICTORY_PIPELINE_WAIT_MS`), then is dropped. In a 24-minute Series S session (no ray tracing, relay),
the recording threads waited for pipelines **177 s** in all, in bursts of 100-400 ms a frame where new
places came into view. About 700 shaders were translated during play.

- `Launcher.cmd` gained **P (Prepare shaders + pipelines)**. It runs `play-amd.ps1 -Prepare` (through
  `start-amd.ps1 -Prepare`), which does `victory shaders <game dir>` and then `victory warm --used`
  under the picked preset's own settings (some of them change the translation).
  - First pass: 106 s.
  - 3,758 pipelines made, none bad. Median 1.9 ms each, slowest 688 ms.
- After it (run st1, 5.3 min from the same save): **5 s** of pipeline waits in all, against ~36 s per
  5 min before. One 2.4 fps hitch remained, where 17 shaders never seen before were translated.
- The "dropped N without a host pipeline" in no-RT runs (up to ~2,700 a frame) is the ray-tracing
  structure builder's stages, dropped on purpose with ray tracing off. It is not trees. With the new
  reasons counted in `pipeline::note_drop` / `draw::prepare_found`, it was 6,800 a frame in one run, all of
  them "a stage of the ray-tracing structure builder, which is off".
- `Launcher.cmd` no longer stops the title at its first log line. Under the menu's
  `$ErrorActionPreference = 'Stop'`, Windows PowerShell 5.1 made victory.exe's first stderr line a
  terminating error. `play-amd.ps1` now sets 'Continue' before it starts the title.

**The relay's one-frame artifacts (Series X, ray tracing).**
- What they were:
  - characters' meshes bursting into slabs for one frame;
  - the camera smeared for a frame or two;
  - the light jumping brighter or darker for a frame.
- How they were counted: OBS recorded every run of the boat cutscene (4 min). A script counted A-B-A
  frames, where a part of the picture changes for one game frame and goes back ("BIG": score > 5000, not
  the whole screen).

| run | settings (relay on unless said) | BIG | fps |
|---|---|---|---|
| rtx2 | 160 lists in the air (the default then) | 34 | 12.2 |
| rtx3 | relay off | 0 | 7.0 |
| rtx4 | `VICTORY_KEEP_UPLOADS=0` | 33 | ~11.5 |
| rtx6 | the three `VICTORY_PORT_*=0` | 51 | ~11.5 |
| rtx7 | `VICTORY_FETCH_CHECK=1` | 40 | 13.1 |
| rtx8 | `VICTORY_RELAY_COPY=0` | 49 | 9.0 |
| rtx14 | `VICTORY_PORT_CONSTANTS=0` | 128 | 10.4 |
| rtx13 | `VICTORY_LATE_WAIT_LISTS=96` | 115 | 10.3 |
| rtx9 | `VICTORY_LATE_WAIT_LISTS=8` | 0 | 7.6 |
| rtx12, rtx15 | `VICTORY_LATE_WAIT_LISTS=48` | **0, 0** | 9.9, 9.2 |
| rtx10 | `VICTORY_BURY_LAG=64` | crashed at 42 s | - |

- With 48 lists, the longest frame was 552 ms against up to 1,416.
- Without ray tracing (Series S), 160 had 1 BIG in 4 minutes, as 48 did, at **23.3 fps against 17.5**.
- `play-amd.ps1` (both trees) now sets **48 lists with the relay and ray tracing, and keeps 160
  without**.
- The cause underneath is not found. Some per-frame data is read stale when the card lags far behind
  the title. Every single option of the relay's set was tried off, and none of them is it.

**Series S with ray tracing** (fork, launcher preset 2: the title's own Series S profile, FidelityFX from
~1280x720 to 1080p): stable, 18.3 fps on average (run rts1), with 0 ms of pipeline waits after the fork's
Prepare.
- Then **64** with ray tracing (runs rtx16-17): 0 BIG twice, at 11.3 and 9.9 fps (against 48's 9.2-9.9). The
  longest frame was 6.7 s in one run and 966 ms in the other. `play-amd.ps1` now sets 64 with the relay and ray
  tracing.- Series S with ray tracing: 160 had 1 BIG (rts2, 16-18 fps), and 64 had 1 too (rts3, 12.2 fps). So the cap is
  for **Series X with ray tracing only**: `play-amd.ps1` sets 64 when the relay, ray tracing and series-x are all
  on, and keeps 160 otherwise.
## 2026-11-29 afternoon: fixes from other forks (runs fk1-fk9)

About twenty VIctory forks were read for fixes this tree lacks: upstream Marvisak/VIctory, crossducking/RAZDA4A-XEN,
DexNom, fxceless, trustno1-coder/VIctory-NVIDIA, myokex, justr4mzi (also an RX 6700 XT tree), HexNomad23 (same base
as this tree), 101Leafy, Fayberr, arnoudstorm, ITzNomadic, rorodev6, MTrv0 and others. What came over:

| Change | From | Switch | Result here |
|---|---|---|---|
| Card steps learn the places the title writes after sending; submissions with a fill there wait | AvatarManz #434 by Jake (card_steps.rs `late`) | `VICTORY_CARD_STEPS_LEARN` (on) | **The relay's one-frame artifacts are gone at 160 lists**: fk8, OBS recording of the Series X ray-traced cutscene, 0 artifact frames (the detector's only BIG was the loading logo's fade), 12 pages learned. 10.4 fps against 7.8-9.2 with the 64 cap (fk5, fk6). `play-amd.ps1` keeps 160 again (64 only with `VICTORY_CARD_STEPS_LEARN=0`). |
| 64-bit integer compares done on their dwords | upstream #1599 | none (translator version 4) | AMD's D3D12 compiler orders an i64 compare wrong when the operands share a dword. Correctness; Prepare (P) again after this build. |
| Early depth for pixel programs the console tests first (`DB_SHADER_CONTROL` bit 12) | fxceless #907 via justr4mzi 51b78c378 | `VICTORY_EARLY_DEPTH=0` turns it off | The glass prepass no longer writes over characters in front of it. |
| The title's ray-tracing skinning passes left out while the structure builder is off | edsuuu (upstream ab4571df0, c4690eecb) | `VICTORY_RT_SKIN=1` runs them | Presets without ray tracing only (see fk9 below). |
| Full waits after nothing that writes left out | 101Leafy 610e45150 | `VICTORY_QUIET_WAITS=1` (off) | Stable (fk7), ~220 of the waits a frame left out, 9.0 fps against 9.2: no clear gain, off. |
| Raw twins off 16 bytes made from the view's own dword (the trees that drop out for a frame) | AvatarManz #437 by lloyd | `VICTORY_TWIN_EXACT=1` (off) | **Not usable on Windows**: the upstream form is an invalid call, the device is removed 26-33 s in (fk1-fk4, 0x887A0001; justr4mzi turned it off for the same reason). Moving the descriptor in place instead (`move_raw`) is safe but moves nothing on this driver: the slot's bytes are driver pointers, not the descriptor (fk6). About 400 twins a frame stay null, so tree drop-outs remain. |

Looked at and not taken: fxceless's ray-walker second-half look (this tree has it as `VICTORY_BVH_HALF`, no gain
here), the zero-byte constant view fix (this tree already keeps 0), RAZDA4A-XEN's texture lifecycle work (their
build gave no gain here before), static-sampler order (an NVIDIA driver cache issue), and the large squashed
commits of HexNomad23 (no description to check them against).

Later the same day: `VICTORY_CARD_STEPS_LEARN` costs where nothing needed it (Series S without ray tracing
22.0 fps off, fk10, against 17.4 on, fk9), so `play-amd.ps1` turns it on only with the relay, ray tracing and
Series X. The ray-tracing skinning skip measured no gain (fk11, 21.9 with the passes run). Every preset on
both trees after this (4 minutes of the cutscene, relay on, Prepare first, all stable; Afterburner averages
after loading in):

| Preset | main | hardware-rt (VICTORY_HWRT off) |
|---|---|---|
| Series X, 1440p, ray tracing | 10.4 (fk8) | 9.9 (mx-fork-xrt) |
| Series S, 1080p, ray tracing | 18.3 (mx-main-srt) | 18.4 (mx-fork-srt) |
| Series X, 1440p, no ray tracing | 18.5 (mx-main-xno) | 16.7 (mx-fork-xno) |
| Series S, 1080p, no ray tracing | 23.0 (fk10) | 22.4 (mx-fork-sno) |

## 2026-11-29 evening: the title's waits again (Series S without ray tracing, runs wt1-wt2, wc1, wq1-wq3, wb1)

- Timing (wt1/wt2, `VICTORY_GPU_TIMING=1` with `VICTORY_D3D12_DRED=1` for per-command lines): the title's commands
  add up to 26.6 ms a frame, spread thin (the heaviest, ActivateRays 39f0e9aeb156a61c, 1.6 ms), while its lists take
  ~43 ms: ~17 ms a frame goes between commands, mostly the ~710 barrier-group waits. Ours beside it: copy refreshes
  5.8 ms, card compares 3.3 ms (~34 MB compared a frame for ~0.1 MB written back), alias copies 1.3 ms.
- New `VICTORY_GROUP_CENSUS=1` (`list.rs`): the group calls with a write, by their or'ed scopes. Nearly all are
  ALL_SHADING -> ALL_SHADING, UNORDERED_ACCESS -> UNORDERED_ACCESS / SHADER_RESOURCE (~260 a frame), ~34
  COMPUTE -> COMPUTE: exactly what a UAV barrier is. There is no narrower scope to ask the driver for.
- `VICTORY_GROUP_SKIP=1;VICTORY_GROUP_NARROW=1;VICTORY_QUIET_WAITS=1`: 24.2 and 24.1 fps (wq1, wq2) against 23.0-23.5,
  but OBS recordings show the whole picture white for 20-36 s at two scene changes (wq2). SKIP + NARROW alone (wq3):
  the same white stretches, 23.2 fps. The default (wb1, recorded): only the usual 6-s white cut, 23.5 fps. All three
  stay off: leaving any of these waits out breaks the picture.
- What is left toward 30 fps here: our own ~9 ms a frame (upstream's write marks, cd94d3538, would cut the compares;
  a large port), and the length of the title's dispatches on this card (register use; see the survey above).

## 2026-11-29 afternoon (after a reboot): copy queue, write marks, stutter (runs uq*, wm*, mk*, pc1, st10, xq1)

- `VICTORY_UP_QUEUE=1` (the bytes sent up to card copies on a copy queue): Series S without ray tracing 23.6, 23.6,
  23.9, 24.0 fps against 23.0-23.5, the slowest tenth of samples better; recorded (uqa): the same picture. Series X with
  ray tracing: 9.8 against 10.4 (noise). `play-amd.ps1` turns it on without ray tracing.
- **Write marks** (`VICTORY_WRITE_MARKS=1`, new; off): the translator marks the 64 KiB title pages each buffer store
  through a heap view touches (the view's title address from the strides table, `SLOT_VIEW_TABLE` 252, into a
  bitmap, `SLOT_MARKS` 251); the card compare skips pieces of unmarked pages and a pass of its own (`CARD_CLEAR`)
  clears the marks after each compare. Lists note writers that set no marks (root views, by address, typed, card
  steps), whose copies are compared whole. ~5,300 of ~8,700 pieces a frame filtered.
  - Not usable yet: recorded runs are 20-40% darker in the bright part of the cutscene (wm1), and so is
    `VICTORY_WRITE_MARKS_CHECK=1` (mk2), which compares everything and only logs pieces that changed unmarked: the
    marking itself changes the picture, not a missed copy-back. Not found yet.
  - The first version of the clear read the bitmap as a UAV before the compare's group barrier: fxc refused the
    shader (X4026), every copy fell back to the CPU side and memory commit ran away (Rust OOM at ~60 s, wm2, wm3,
    uqr). A test now compiles our card shaders (`card_shaders_compile`).
- Stutter: a frame pacing line (frames over 50/100/250 ms and the longest, between presents) with the frame line.
  Series S without ray tracing (pc1): 16.6% of frames over 50 ms, 177 over 100 ms in four minutes. The worst
  windows are those where the preparing (copies 60-140 MB a frame, the heap pass's textures 10-41 ms) takes 40-50 ms
  of a frame; settles are not it (0.4 ms a frame). `VICTORY_TEXTURE_STAGE_MS=10` (from 250): no better (st10).

## 2026-11-29 evening: stutter and the ray-tracing presets (runs tc0, tc1, tcx, xt1, pcb1, ht0, ht4)

- `VICTORY_TEXTURE_CATCHUP=0` (the texture pass keeps its plain budget under a backlog instead of three times it):
  Series S without ray tracing 24.4 and 24.8 fps against 24.0, the slowest tenth of samples 17.6 and 18.1 against
  14.2, frames over 100 ms 102 and 130 against 177 in four minutes; recorded (tc1): the same picture. With ray
  tracing worse (tcx: 9.3 fps, more frames over 250 ms). `play-amd.ps1` sets it without ray tracing.
- Series X with ray tracing is the CPU's limit, not the card's: in timing runs the card's work per frame is 59.6 ms
  with ray tracing against 51.9 without (ht0, ht4; the ray walkers 8.1 ms of the difference), but the submitting
  thread spends ~49 ms a frame copying (118 MB) and ~21 ms waiting for flights (card steps learning's waits for a
  learned page). More threads (`WIDE_THREADS=18`, `LAND_THREADS=12`, `VIEW_THREADS=12`, xt1): 9.1 fps, no gain.
  `VICTORY_PORT_CBV=1` (constant buffers in place): 4.3 fps (pcb1). What would help: fills of learned pages that do
  not wait for every flight.
- New `VICTORY_LEARN_SNAPSHOT=1` (off): a submission whose card-side fills read a learned page is taken anyway,
  those fills reading the title's bytes copied into the list's upload memory when it is sent. Run ls1 (Series X,
  ray tracing, recorded): the waits for flights went from ~40 ms a frame to 0, but 10.5 fps (against 9.8-10.4), and
  the exploding meshes came back (4 BIG, dark slabs over characters). So the waits were not what limited the frame,
  and the learned pages do not hold all the title rewrites late. Left off.
- Write marks, the darker picture found (recorded runs me0-me2, all with `VICTORY_WRITE_MARKS_CHECK=1`, the bright
  stretch's mean brightness against 119-126 without marks, 97-99 with them): `VICTORY_WRITE_MARKS_EMIT=none` (no
  marking code) 113.8; `=load` (the table and bitmap read, no atomic) 119.1; `=select` (the atomic always, OR of the
  bit or 0, no branch of its own) 116.9. So the darker picture is the atomic in a branch of its own after a read of
  the same bitmap (the driver's compiler, not found further). But the marking costs more than the compares it saves:
  24.8 fps without marks (tc1), 22.5 / 21.0 / 20.0 with them before anything is skipped, against ~3 ms of compares
  a frame to win. Write marks stay off; not worth more here.

## 2026-11-29 late afternoon: the ray-tracing presets' submission thread (runs pp1, ca1, cs1, srA, srB, bi1, wt3)

- Series X with ray tracing: our submission thread works ~107 ms a frame (36 without ray tracing), so the title
  waits ~40 ms a frame at presents. Of it ~30 ms is settles for fills of upload memory that read what flights
  write (the learned pages), the rest preparing.
- `VICTORY_PIPE=1` (prepared and sent on two threads): 10.1 fps (pp1), no gain.
- `VICTORY_CARD_ALL=1` with `VICTORY_CARD_BUFFERS_MB=1536` (every title buffer's copy two-sided, refreshes ordered on
  the queue), learning off, 160 lists (ca1): 10.6 fps, frames over 100 ms 427 against 831, but the one-frame
  artifacts back (an exploded mesh at 4:14, light jumps): one-sided copies are not the whole cause. Left off.
- `VICTORY_CLEAN_STAMP=1` (set by `play-amd.ps1`) did nothing with renderer port #7 on: stamps were never made. New
  `VICTORY_CLEAN_STAMP_PORT7=1` (off) makes and reads them under a hold of the range's parts: ~4,700 refreshes a
  frame answered by the stamp (cs1), but the preparing 63.8 ms a frame against 48.9 and 8.5 fps: no gain.
- Series S with ray tracing, the copy queue and the plain texture budget (srB) against the default (srA): 18.2
  against 17.8 fps, about the same stutter: left as it is.
- Without ray tracing, our indirect clamps' waits out (`VICTORY_BARRIER_TEST=indirect`, unsafe; bi1): 24.2 fps, no
  gain: they cost nothing that shows. Timing (wt3): the card's frame 46.6 ms (title 38.1, preludes 5.4, compares
  3.1).

## 2026-11-29 evening: the multi-second freeze at the world's load (runs bp1, bpr1)

- Nearly every run had one frame of 4-5.5 s some 45 s past Enter (srB 5.6 s, pc1 4.9 s, tc1 4.0 s). In that frame
  the title makes ~3,300 small buffers at once, and each copy took two committed buffers (the PC's side and the
  card's), each made, made resident and waited for until mapped: ~1.3 ms a buffer, one after another under the
  buffer map's lock (750 a second in the log, from 17.0 to 21.1 s of srB). The residency waits themselves are not
  it (2.5 s over a whole run).
- New `crate::suballoc` (`VICTORY_BUFFER_POOL=0`: as before): a copy of up to 1 MiB is a placed buffer in a slot
  of a 32 MiB heap per size class (64 KiB to 1 MiB), the heap made resident and waited for once. A slot let go
  goes back through `retire` (after every submission running then). A slot used before is zeroed on the PC's side
  and its card side marked dirty whole, so it starts as a committed buffer does.
- Series S without ray tracing (bp1, against tc1/pc1): 4,096 copies placed in 0.2 s (66 ms making them); the
  load's frame 1.7 s against 4.0-4.9 s; frames over 250 ms 7 against 13-14; 23.9 fps against 24.0-24.8 (the run
  had the game window brought forward for a screenshot). What is left of the 1.7 s is the title recording the new
  area's first frame (~1,700 pipelines bound for the first time; ours are made off the thread).
- Series S with ray tracing on `hardware-rt` (bpr1, against srA/srB): the longest frame 0.66 s against 1.3-5.6 s,
  p10 11.9 against 10.4-10.7, 17.3 fps against 17.8-18.4. The picture's brightness and one-frame flicker counts as
  before.

## 2026-11-29 evening: from a survey of the other forks (runs bt1, pa1)

- A survey of the 1,030 active forks of Marvisak/VIctory and the VIctory repos search finds (commit titles,
  then the commits that apply to this tree). Marvisak's own `main` stopped on 11-26 and this tree has grown three
  to four times past it; most work is now in trustno1-coder/VIctory-NVIDIA's pull requests and their forks.
- What `bury` lets go is dropped on a thread of its own (`VICTORY_BURY_THREAD=0`: on the thread that found the
  submission finished, as before), after MahanYTT/VIctory-MA eb515fa2, which measured 8-14 ms a frame of the relay
  and ~0.7 s stalls of the driver destroying objects. Series X with ray tracing (bt1): 9.3 fps, as tcx (9.3) and
  xt1 (9.1): no change that shows here, kept since it costs nothing.
- A write fault's "is the page writable by now" asks about its one page (`QueryWorkingSetEx`), not the whole run of
  alike pages around it (`VirtualQuery`), after TabahiAnand/OG_Neo3060ti 0fb1e38e (`VICTORY_PAGE_ASK=0`: as
  before); and the two refresh compares that still went word by word use the AVX2 `word_runs` (3a6b62e5 there).
- Series S without ray tracing with both (pa1, against tc1/bp1): 25.2 fps against 24.8/23.9, the slowest tenth of
  samples 18.8 against 18.1/16.0, frames over 100 ms 74 against 130/124, over 50 ms 11.7 % against 14.5/16.0 %,
  the longest 1.5 s.
- Looked at and not taken: the submitting thread pinned to a P-core (trustno1 #1913; ours already keeps it on the
  16 fast of 20 processors), the card-steps planner speed-up (#1279; ours plans in ~0.35 ms a frame), card steps
  reading title memory in place (edckis/VIopus ae32f0f7; our refused submissions are the learned pages', not that
  case), and a lock-free signature lookup (ReZOn, measured without gain there).
- The texture uploads of lists' preludes up on the copy queue first and copied from there in the card's memory
  (new `VICTORY_TEX_UP_QUEUE=1`, off; as `VICTORY_UP_QUEUE` does for copies in the card's memory; tq1): only 1-5 MB a
  frame go that way (first uploads already have a copy queue of their own, `VICTORY_UPLOAD_AHEAD`), 24.7 fps against
  25.2: no gain, left off. The whole survey is in [fork-survey-2026-11-29.md](fork-survey-2026-11-29.md).
- The release profile without the `diagnostics` feature (rl2, `target\release\victory.exe`): 23.2 fps against 25.2,
  the slowest tenth 14.9 against 18.8: slower here, not faster (another fork measured its release build 8 % faster).
  `play-amd.ps1` keeps the diag build.

## 2026-11-29 evening: the buffer pool's card sides back to committed; a core of its own with ray tracing (runs xl1, xp0, xc1, cp1)

- A screenshot of Series X with ray tracing (xl1) showed a character's hand and neck as coloured noise in the boat
  scene. The same moment with `VICTORY_BUFFER_POOL=0` (xp0) and with only the card sides committed
  (`VICTORY_BUFFER_POOL_CARD=0`, xc1) is clean. Most placements were in fresh slots (2 of 4,096 reused), so it is no
  stale slot: a shader that reads past its view on the card (AMD does not stop it) finds the next slot's copy there.
  The card sides are committed again by default (`VICTORY_BUFFER_POOL_CARD=1` places them); the PC's sides stay
  placed.
- With that (cp1, Series S without ray tracing): the load's long frame 0.35 s (1.5 s in pa1, 4.0 s in tc1), frames
  over 250 ms 2, 25.1 fps, the slowest tenth 19.2: the freeze is gone with only the PC's sides placed.
- `VICTORY_LANE_CORE=1` (the submitting thread on a core of its own) on Series X with ray tracing: 11.5, 9.9 and
  10.2 fps (xl1, xp0, xc1) against 9.3 (bt1, tcx), the slowest tenth 5.6-6.9 against 3.5-4.1. `play-amd.ps1` sets it
  for the ray-tracing presets.
- On Series S with ray tracing (`hardware-rt`) a core of its own cost: 15.9 fps with it (rpf1), 19.9 without (rpf2,
  the best Series S ray-tracing run yet: the slowest tenth 13.2, frames over 250 ms 2, the longest 0.35 s). There the
  submitting thread is not alone in the way, and the core it takes is missed by the helpers. `play-amd.ps1` sets
  `VICTORY_LANE_CORE=1` for Series X with ray tracing only.

## 2026-11-29 night: what the D3D12 guidance suggests, tried (runs xn1, wb1, oc1)

- Series X without ray tracing with tonight's defaults (xn1): 19.8 fps (18.5 before); it reached walking on the beach,
  where a few frames take 1-2 s.
- AMD's and NVIDIA's guidance is 5-10 `ExecuteCommandLists` a frame (each a flush on the card and ~60 us of the
  system's scheduling), and on AMD a fence signal is about a wait for idle. Here a joined submission's parts went in
  a call each (~37 calls a frame). New `VICTORY_ONE_CALL=1` (off) sends them in one (oc1): 22.8 fps against 25.1, the
  slowest tenth 12.7 against 19.2: worse. The calls of their own stay.
- CPU-visible card memory (`D3D12_HEAP_TYPE_GPU_UPLOAD`, resizable BAR) for windows of title memory, the card being
  the limit here (`VICTORY_WINDOWS_BAR_MB=512`, wb1): 24.9 fps against 25.1, no gain (as runs 28, 94 and 160 found
  with ray tracing).
- Narrower barrier scopes (compute to compute) are much cheaper on AMD in its talks, but the enhanced global
  barrier that would say so (`VICTORY_GROUP_ENHANCED`) measured worse in run 167; the legacy UAV barrier stays.

## 2026-11-29 night: hardware-rt behind main on Series X with ray tracing? Drift (runs hxr1, hxr2, xm3)

- `hardware-rt` measured 8.4 and 8.9 fps (hxr1, hxr2) against main's 10.2-11.5 earlier (xl1, xc1). On this preset the
  two trees run the same code (the fork's mirror and shortcut are off; its inventory is counters), the launchers give
  the same settings, the builds the same configuration, and both read the same shader cache (3,895 hits, 0 misses).
- `main` run right after (xm3): 9.1 fps. So most of the gap is the PC slowing over an evening of runs (as the Series
  S runs drifted 18.2 -> 15.9 earlier), not the branch. Comparisons need runs back to back, best after a reboot.
- `VICTORY_LANE_CORE=1` under that drift: the averages (9.1-11.5 with it, 9.3 without, earlier in the day) do not
  settle it; the slowest tenth does: 6.3-6.9 fps with it in every run, 3.5-4.1 without.

## 2026-11-29 night: the sweep timed; card sides with a guard; more from the forks (runs sw1, xg1)

- The once-a-second sweep on the submitting thread is now timed (a line every second). Run sw1 (Series S without ray
  tracing): a third of the sweeps over 5 ms, the longest 23 ms, nearly all in letting go of idle host textures
  (`resource::let_go_idle`, which with a VRAM limit walks every texture each time). New: a look with a limit that
  lets nothing go is not made again for 10 s unless what is to go grows by a quarter
  (`VICTORY_TEXTURE_SWEEP_BACKOFF=0`: every second; after MahanYTT/VIctory-MA 6d2e7f98). In xg1 36 looks were left
  out, but looks that do let textures go still take 5-15 ms: a cheaper look is still to do.
- The load frame came back at 3.4 s in sw1: with the card sides committed again (since the noise fix) the ~3,400
  card sides of the world's load are made one by one. New `VICTORY_BUFFER_POOL_GUARD=1` (off) places card sides with
  a slot twice their size, never used again, so what lies after each is zero, as after a committed buffer. Series X
  with ray tracing (xg1): 4,096 placed in 68 ms, 10.6 fps (9.1 in xm3 before it), characters clean where seen; but
  the run took another path through the cutscenes and the boat shot with the noise was not in it, so it stays off
  until that shot is seen clean. The frame of 3.3 s that is left at the load is not the buffers any more.
- From the forks today: zivyn/codec-d--cool_fox made the same fix as ours for the load (`VICTORY_SHARED_POOL`:
  the PC side of title buffer copies cut from blocks made once). CubeB/paradise-fork and MahanYTT/VIctory-MA carry
  upstream's "coalesce written page parts into copy runs" and refresh-path lock cuts; Xeltax/VIcky measured
  +0.8-1.05 fps on its ray-tracing boat scene from two levers (a shared read of the watch journal, the submitting
  thread's wide jobs first). Leads for next time; none applies as a patch here.
- Researched: AMD and NVIDIA guidance (5-10 `ExecuteCommandLists` a frame, fences as waits for idle, narrow barrier
  scopes, CPU-visible VRAM). Each that this tree can act on was measured tonight and none helped on this card; what
  is left is the title's ~700 barriers a frame without ray tracing and the submitting thread with it.
- The guard checked (runs xg2, gs1, gs2): Series X with ray tracing, the boat shot whose hand showed noise with
  placed card sides is clean with the guard (xg2). But with the guard on by default, Series S without ray tracing
  shows black blotches on both characters' clothes (gs1), clean with it off (gs2). Shaders read past their view on
  the card and expect what follows in a committed buffer: neither another copy's bytes nor zeros stand in for it.
  `VICTORY_BUFFER_POOL_GUARD` stays off (1 GiB of guarded heaps at most, `VICTORY_BUFFER_POOL_GUARD_MB`); card sides
  stay committed. To bring the load fix's card half back, a card side would need what follows its view (the title's
  next bytes, as the PC side has) rather than a stand-in.

## 2026-11-29 night: from the hub's pull requests (runs sl1, gs3)

- Signed in to GitHub, the pull requests of trustno1-coder/VIctory-NVIDIA can be read: #3502 and #3578 cut the same
  idle-texture look we timed at 23 ms (#3502 reports 22.9 ms average, 59.9 most, down to 1.8 / 3.5); #3446 makes
  page marks pay off on an RTX 3080 (18.3 -> 20.0 fps; its key fix, clearing a list's unmarked ranges, does not
  apply here: our lists build theirs anew at each reset); #3446's relay capture (`VICTORY_LAND_CAPTURE`) removes the
  relay's fetch waits there (34-38 ms a frame), a lead for the ray-tracing presets.
- #3578's idea, the look in time slices (`VICTORY_SWEEP_SLICE_US`, after BaRian29): at 2,000 us (sl1) the boat
  scene's characters were nearly black while the boat was lit right; the same build with it off (gs3) was clean.
  But sl1 also let textures go under the card's limit far more often (155 looks cut short; in gs3 the long look ran
  8 times), so it may be letting go under that limit and not the slices. Off by default until that is told apart.
- Reported by the user: in the interview scene the eyes' reflections are wrong (her glasses show a bright cloudy sky
  indoors): reflection probes or the stand-ins (`ambient.rs`, `lightprobe.rs`) are the first suspects. Not looked
  into yet. The intro and the boat scene after the interview are the checkpoints for picture faults.

## 2026-11-29 night: the texture queue in the plane cutscene; a let-go copy not looked at again (runs fq1, fs1, fr1, fr0)

- The cutscene that starts at the plane (before the first chapter title, the user's pick) floods the texture pass:
  up to 22,000-37,000 slots queued, 9,000-14,500 due, 4,000-10,000 waiting for their memory. The ones looked at
  before went first, so the shot on screen waited (the mountain, the coast late by 1-2 s).
- `VICTORY_QUEUE_FRESH_FIRST=1` (after 101Leafy/victory-leafy 3e0124ef; off): slots never looked at first, retries
  at most a quarter of the pass. Series X with ray tracing (fq1): 9.7 fps against 9.2, the mountain sooner. Series S
  with ray tracing, back to back on one build: 17.1 fps with it (fr1), 18.1 without (fr0); frames over 250 ms 7
  against 2. Off by default.
- trustno1-coder/VIctory-NVIDIA #3531 (a copy let go is not looked at again by later looks until it is used anew),
  now always: Series S without ray tracing (fs1, with fresh-first) 24.5 fps against 24.9 (gs3), frames over 250 ms
  3 against 14, the worst 0.33 s against 3.1 s; Series S with ray tracing (fr0) 18.1 fps, the slowest tenth 13.0,
  the worst frame 0.44 s. Pictures clean at the boat scene.

## 2026-11-29 night: the core options together on Series S with ray tracing; hashes pooled (runs cf1, fc1, hp1)

- The user asked whether options that measured worse alone help together. Series S with ray tracing, back to back
  on one build against fr0 (18.1 fps, slowest tenth 13.0, frames over 250 ms 2): `VICTORY_LANE_CORE=1` +
  `VICTORY_FAST_CORES=1` (cf1) 19.6 fps, slowest tenth 12.2, 4 over 250 ms and one load frame of 3.9 s;
  `VICTORY_FAST_CORES=1` alone (fc1, #3416's whole change) 19.3 fps, slowest tenth 13.9, 6 over 250 ms, worst 0.33 s.
  A second pair against drift: the default again (bs2) 19.1 fps, slowest tenth 11.8, 13 over 250 ms; the fast
  cores again (fc2) 18.4, 12.6, 4. So 18.1-19.1 without and 18.4-19.6 with: within what runs differ by, the
  frames over 250 ms a little fewer with them (4-6 against 2-13). Defaults left as they are.
- trustno1-coder/VIctory-NVIDIA #3592 found the card copies' piece-hash buffers made one by one on the submitting
  thread (871 ms of one frame there). Here they are made the same way (`Host::uav_buffer`), so new
  `VICTORY_HASH_POOL=1` (off) places them in the buffer pool's card heaps instead (only our compare reads them, so
  what lies past them does not matter). hp1 (with the fast cores): ~2,000 hashes placed, 19.0 fps, but each took a
  64 KiB slot for a few hundred bytes (5 more heaps, 160 MB of the card's memory at 11.4 of 12 GB), and frames
  over 250 ms 12 against 6, one of 4.1 s. Off. Doing it right takes #3592's slices of one shared buffer (the
  compare reading at an offset), not a resource each.

## 2026-11-30 early: mixtures of switches that did nothing alone, and the process at High priority (runs pr1, mx1b, mx2, mxp1, xb1, xm1)

The card's "usage" reads ~99% even while loading or held at 30 fps, so load is judged by power against the 280 W
limit and clock against 2,800 MHz: at ~2,760 MHz and 135-155 W the card waits on the CPU side in every preset.

| run | preset | settings | fps | slowest tenth | over 100 / 250 ms | W |
|---|---|---|---|---|---|---|
| bs2 | Series S RT | default | 19.1 | 11.8 | 174 / 13 | 144 |
| pr1 | Series S RT | game process at High priority | 18.9 | 14.6 | 126 / 3 | 149 |
| mx1b | Series S RT | `PIPE=1` + `LANE_CORE=1` + `FAST_CORES=1` | 19.8 | 12.6 | 173 / 11 (one 4.0 s) | 150 |
| mx2 | Series S RT | `WINDOWS_BAR_MB=512` + `TEX_UP_QUEUE=1` + `FAST_CORES=1` | 19.9 | 12.2 | 141 / 3 | 152 |
| mxp1 | Series S RT | mx1b's at High priority | 18.6 | 12.9 | 189 / 16 (one 3.7 s) | 143 |
| xb1 | Series X RT | default | 10.6 | 6.6 | 652 / 49 | 125 |
| xm1 | Series X RT | mx2's | 10.4 | 6.1 | 891 / 39 | 128 |

- The same settings swing ~1 fps between runs (mx1b 19.8, mxp1 18.6); the defaults ran 18.1-19.1. The mixtures
  sit at the top of that range on Series S with ray tracing but not on Series X with ray tracing, where the CPU
  side limits most. No default changed. The first mx1 run crashed at the title in OBS's `graphics-hook64.dll`
  (its game capture hooked in) with `PIPE=1`; the rerun was fine.
- High priority for the whole process steadied pr1 (fewest long frames) but not mxp1: not a lever either.
- These switches move where the submitting thread's work runs, not how much of it there is (~107 ms a frame on
  Series X with ray tracing, ~30 ms of it settles). The lead that cuts it is #3446's relay capture
  (`VICTORY_LAND_CAPTURE`), which removed 34-38 ms a frame of the relay's fetch waits on its author's card.

## 2026-11-30: the relay's capture (#3446, `VICTORY_LAND_CAPTURE`), ported (runs lc0, lc1, lc2)

- Ported from trustno1-coder/VIctory-NVIDIA #3446 (closed, not merged), the capture half only (its page marks change
  every shader and our compare has marks of its own): the compare of a flown range copies each 64 KiB piece it
  finds changed into a slot of a ring in PC memory, in the same submission, and the thread that lands merges those
  pieces with no fetch of its own (`Host::land_captured`); pieces past a plan's slots are fetched as before. New
  root parameters on the compare (slots, capture; 11 constants), the ring (`CaptureRing`, its test from the PR), a
  line per frame of what was captured. Off by default; `VICTORY_LAND_CAPTURE_MB` (128) sizes the ring.
- Series X with ray tracing, all on this build, back to back: off (lc0) 11.8 fps, slowest tenth 6.9, frames over
  100 ms 498; on with 128 MB (lc1) 9.7, 4.2, 796 (439 pieces a frame captured, 369 still fetched: the slots ran
  out); on with 512 MB (lc2) 9.9, 4.1, 545 (855 captured, 46 MB a frame, none fetched).
- The user saw the interview's background go brighter and darker in lc1, and much late pop-in in lc2 (the texture
  pass made 18,600 slots due against 38,900 in lc0). One-frame flicker in the recordings is not more (lc0 271 of
  3,247 game frames, lc2 232 of 2,596, none big), so the brightness change is slower than a frame.
- Why it does not pay here: the fetch is not what holds the frame. Both runs spend 57-60 ms a frame in 3 settles,
  the title reading memory flights write (fills of upload memory), waiting for the card; merging the captured
  pieces from PC memory took longer (10.3 ms a frame against 7.7). Left off.
- Title memory used in place, as AnyPS5 (host-pointer imports) and shadPS4 (memory mapped placed) do it:
  `VICTORY_INPLACE=1` (ip1, Series X with ray tracing; 75 windows, 352 MB, opened as host heaps on the title's own
  pages): 9.6 fps against 11.8 (lc0), slowest tenth 5.9, frames over 100 ms 751 against 498; the settles the same
  (61 ms a frame); one-frame flicker 283 (none big). The user saw less pop-in than lc2 but some, and the stutter
  back. The in-place heaps are PC memory in the driver's 2 GiB segment that uploads use too. Left off.
- So on Series X with ray tracing the frame is held by 3 settles a frame (57-61 ms): the title fills upload memory
  from memory that flights in the air write, and the submitting thread waits for the card. Neither the capture
  nor in-place windows touch that wait; it is the next thing to go after.

## 2026-11-30 early: what holds Series X with ray tracing, the card's memory, and the interview's flicker (runs hm1, hm2, hm2b, rp1, ml1, xb2, rr0)

- The 57-61 ms a frame of settles are three small fills (0x190, 0x120, 0xd0 bytes) of bytes a flight's shader
  declares it writes, refused on the card (`card_steps` "a fill reads a place the title was found writing after
  sending"). But removing that wait (`VICTORY_LEARN_SNAPSHOT=1`, ls1, earlier) gave 10.5 fps against ~10: the
  submitting thread waits because the card is busy. Run 112's timing (title 73.7 ms of card time a frame, ours ~12)
  matches lc0's 85 ms frames, and the thread that lands waits 50 ms a frame for the card. The card is the limit,
  at full clock and 125-150 W of 280: stalled on memory, with the heaviest translated programs at 256 VGPRs
  (runs 158-159's register survey).
- **`hardware-rt`'s mirror and the card's memory.** With `VICTORY_HWRT=1` (hm1) the card's memory is over its
  budget: 11,494 MB in use against 10,931 (main, lc0: 9,783 against 10,803). Windows then moves allocations to the
  PC's memory and pauses the process now and then, which fits the plan's unexplained six-fold slowdown of the
  emulated walkers with the mirror on (ht1). hm1 8.8 fps. OBS's encoder (on the same card) failed in that run. With
  the title buffers' card copies capped at 384 MB (`VICTORY_CARD_BUFFERS_MB=384`, hm2b) it fits (9,920 of 11,111
  MB) and ran 9.2 fps; hm2, the same settings, removed the device 33 s in (the mirror's known intermittent hang).
- New `VICTORY_RESIDENCY_HIGH=1` (off; both branches): our buffers in the card's memory (and the mirror's
  structures) get high residency priority, so that over the budget Windows demotes other things first (after the
  D3D12 residency documentation and NVIDIA's memory guidance). Main never goes over its budget, so no effect
  there: rp1 11.2 fps against xb2 10.8 (the evening's drift: lc0 11.8 two hours earlier). To try with the mirror.
- New `VICTORY_LOD_BIAS=<levels>` and `VICTORY_MIN_LOD=<level>` (off): every sampler's bias, and a floor on the most
  detailed level sampled through a mip filter. ml1 (`VICTORY_MIN_LOD=1`): 9.0 fps against 10.8: slower, not
  faster. Left off.
- The interview's flickering light (the user saw it in lc1, hm2b and others): six game frames of lc0 (the default
  build, 1:53.6) show the wall behind her dropping to a dark, smoky look for a frame and coming back at different
  brightness: the room's ray-traced lighting. The brightness tracker (`pulse.py`) finds runs of one-frame drops in
  the right part of the picture at 1:45-1:54 in lc0, not in xb2 (the same settings): it comes and goes. With the
  relay off (rr0, 6.7 fps) none at that spot either, which does not settle it. Open.

## 2026-11-30: FSR 4 on the 4K profile, a faster FSR 4 built from source, and other Xbox Series layers (runs fo1, fp1, fp2)

- The title's FidelityFX calls are served by AMD's PC upscaler from `VICTORY_FIDELITYFX_DIR` with
  `VICTORY_FSR_4K` (`-Fsr4K`; Series X, 3840x2160 output). With AMD's FSR 4.1.2 (FidelityFX SDK 2.4.0, 4.1.2.4555),
  performance mode (1920x1080 rendered), no ray tracing (fo1): 16.2 fps, the slowest tenth 10.6, the card at 189 W
  (the most any run drew); the picture loses the dithered look of the 1440p presets.
- zgauthier2000/fsr4-shader-performance-overrides (faster FSR 4 shaders for RX 6000/7000, built into AMD's DLL): built
  here from its source, nothing prebuilt. AMD's 4.1.1.2740 DLL (the patcher's input, SHA-256 d0dcccc7...) is the one
  BeamNG.drive ships; its 522 FSR 4 shaders extracted (`dll/extract_shaders.py`), 198 rewritten with the RX 6000 options
  of its releases (`DOT4=swap POSORDER=driver PREPASS=hybrid PQ_ORDER=driver INTCONV=direct`) by a Windows copy of
  `windows/dxil/build_dxil_overrides.sh` (the Windows SDK's dxc.exe and dxcompiler.dll; `dxilasm` rewritten in Rust,
  a local folder), then `patch_upscaler_dll.py --any-gpu --name 4.1.2-exact-r2-build`
  (a local folder). The layer takes it as 4.1.2. fp1 (first run, its shaders compiled by the driver as they
  came): 14.7 fps against fo1's 16.2. fp2 repeats it with the driver's cache warm.
- Other Xbox Series layers (GitHub search, 2026-11-30): kylepelham/El1xr (a VIctory derivative, GPL-3.0, ~24 fps at
  1440p on an RTX 5090) fixed two flickers we see in the interview: `VICTORY_TABLE_NULL_ONCE` (a descriptor table
  emptied a texture's slot each time its prepare work was pruned: the background dark for one frame) and
  `VICTORY_AMBIENT_ONCE_SUB` (its ambient stand-in's feedback strobed indoor light every two frames). Neither base
  mode (`VICTORY_TABLE_DEFER`, `VICTORY_AMBIENT_ONCE`) is in this tree; our own stand-in (`VICTORY_AMBIENT=0.8`) is the
  next suspect for the interview (a run with `-NoAmbient`). voidopcode/vilocity (no license: ideas only) runs AMD's
  FSR frame generation from the PC upscale (`ffxCreateContextDescFrameGenerationSwapChainForHwndDX12`, the prepare
  pass after each upscale with its depth, motion vectors and camera), as AMD's integration guide does; the title
  never asks for it. Also: zortos293/XSEmu, sammwyy/xvalkyrie (Durango/Scarlett shader translator to HLSL),
  XPortPC, TomBox, AnyXboxX. AnyPS5's forks are same-day copies; its ARM port aside, nothing for this.

## 2026-11-30 night: AMD frame generation on the 4K FSR profile (runs fg1, fg2, fu1-fu4, fp3)

Rendered fps below is the game's frames our presenter presented (scratchpad `pacing.py`); displayed fps is
Afterburner's, which counts frame generation's frames too. Gains are judged on rendered fps.

- New `VICTORY_FSR_FRAMEGEN=1` (`crates/victory-gpu/src/fsr_fg.rs`, off): AMD's FSR frame generation
  (`amd_fidelityfx_framegeneration_dx12.dll` in `VICTORY_FIDELITYFX_DIR`, SDK 2.4.0): the presenter's swap chain is
  the SDK's (`ffxCreateContextDescFrameGenerationSwapChainForHwndDX12`), and after each title upscale
  (`victory-hle`'s `fidelityfx`) the frame is configured and its prepare pass recorded on the same list with the
  upscale's depth, motion vectors, jitter and camera; presents with no upscale (menus) have it off. Layouts checked
  against the SDK headers in a test. A lock keeps the prepare (title thread) and `Present` (ours, which runs the
  generation) apart, as AMD's thread-safety rules ask: without it the card faulted 51 s in (fg1).
- fg2 (FSR 4.1.2 performance, Series X, no ray tracing): rendered 15.8 fps (15.9 without, fo1), displayed 29.9
  (16.2), stable 4 minutes; in play as clean as without (one-frame flicker 258 against 256; two big ones, both at the
  start-up screens).
- New `VICTORY_FSR_4K=ultra` (FFX's ultra performance, 1280x720 to 4K). fu1: rendered 19.7, displayed 37.2, but the
  user saw artifacts: 34 big, 698 small. Frame generation had the HDR flag on (the upscaler's colour input is HDR,
  0x29), but our back buffer is 8-bit SDR: the flag now only for a float swap chain (fu2: 63 big, 683; so not that).
- The big ones are the relay's exploding meshes (a character blown into slabs for a frame), which frame generation
  then shows twice. Card steps' learned pages fix those with ray tracing on; `play-amd.ps1` turns them off without
  it. fu3 (ultra, frame generation, `VICTORY_CARD_STEPS_LEARN=1`): 1 big (the start-up flash), 351 small; rendered
  13.8 fps (against 17.0 in fu2, partly the evening's drift).
- New `VICTORY_SKIP_WC_BACK=1` (off; after El1xr's, written anew in `wc.rs`): declared ranges over 1 MiB lying wholly
  in write-combined title memory stay on the card. fu4 (fu3 + it): rendered 15.3, but 21 big again: what is left
  there is uploaded over from stale title memory later. Left off.
- Against drift (the PC slows over a night of runs): fg3 repeats fg2 two hours later, 13.5 fps rendered against 15.8.
  So the learned places cost about 8% (fp3, performance with them, 12.4), not the 22% the plain comparison says.
  Performance mode without them had one big frame only (fg3: the start-up flash); the thrown-off meshes are an ultra
  performance matter. `play-amd.ps1` now turns the learned places on with `VICTORY_FSR_FRAMEGEN=1`.
- New `VICTORY_FSR_PROVIDER=3` (off): FSR 3.1 (3.1.6 in SDK 2.4.0) where FSR 4.1.2 is offered. f31: rendered 14.4
  against fg3's 13.5 (FSR 4 costs ~4-5 ms a frame at 4K on this card), but 17 big frames against 1. FSR 4 stays.
- A bug of mine found by the sampler tests before the push: the `VICTORY_MIN_LOD` floor (default 0) raised
  negative minimum levels of detail to 0 with the switch off. Runs from rp1 to f31 had that; fixed for fp4 on.

## 2026-11-30 early morning: every FSR mode with frame generation, and where the 4K profile's card time goes (runs fb1, fq1, gt2, gt3)

All with frame generation and the learned places (the launcher's default with `VICTORY_FSR_FRAMEGEN=1`), Series X,
no ray tracing, 4K output; late in a night of runs, so drifted against the earlier ones:

| run | FSR setting (rendered) | rendered fps | displayed fps | big / small one-frame artifacts |
|---|---|---|---|---|
| fu3 | ultra (1280x720) | 13.8 | 26.4 | 1 / 351 |
| fp3 | performance (1920x1080) | 12.4 | 24.7 | 0 / 315 |
| fp4 | performance, the launcher's default (later) | 10.8 | 20.8 | 2 / 280 |
| fb1 | balanced (2258x1270) | 10.9 | 21.3 | 1 / 297 |
| fq1 | quality (2560x1440) | 9.5 | 18.2 | 0 / 318 |

(The big ones left are the start-up screens' flash.) Balanced costs no more than performance and quality only ~12%:
the frame is not held by the rendered size. Both wait 49-67 ms a frame for the card.

- gt2 (`VICTORY_GPU_TIMING=1`, performance, each list timed alone): the card per frame 84.4 ms: the title's lists 71.8
  (223), our preludes 7.4 (74 lists), our compares 5.2 (33).
- gt3 (+ `VICTORY_D3D12_DRED=1`, per command, 39 reports): the title's commands together 42.1 ms of the lists' 71.8: about
  30 ms of the title's lists is between commands (barriers, our steps recorded among them, idle). Heaviest: an
  indirect draw (vertex e732a8b4, pixel 456f02b5) 4.9 ms; ScreenProbes_ActivateRays (39f0e9ae) 2.7; **our alias
  copies 2.0 ms** (views the title places on textures the host writes, in another format: R32_UINT written, R9G9B9E5
  read, copied texture -> buffer -> texture each time, `texture.rs`); compute 34fb51b8 1.1.
- Lead: the alias copies as no copy at all (both formats 32 bits: a castable-format texture, D3D12 relaxed format
  casting, if the driver takes R9G9B9E5 in the cast list).
- `VICTORY_RESIDENCY_HIGH=1` where the card is over its budget (hm3, `hardware-rt` with the mirror, Series X with ray
  tracing): 12,105 MB in use against 10,841, rendered 6.6 fps against hm1's 9.6, down to ~2 fps late in the run.
  Keeping ours resident makes Windows push the title's out harder. Left off.
- Relaxed format casting is there on this card and driver (D3D12 OPTIONS12; a probe made an R32_UINT texture castable
  to R9G9B9E5_SHAREDEXP and an R9G9B9E5 view of it): the alias copies (2 ms a frame on the 4K profile) could be views.
  Two title objects would share one host texture then (their states tracked apart); not done yet.
- Check of 2026-11-30 ~05:40: no fork commit for this tree (El1xr's new ones speed up the submitting thread: refreshes
  while waiting, staged write-watch asking, skipped refreshes; the 4K profile waits on the card). The ~30 ms a frame
  between the title's commands (gt3) is runs 163-165's finding again: the waits of the title's barrier groups (~700 UAV
  barriers a frame, ~480 of them after real stores the next dispatches read) cost what removing them gave (13.6 ->
  19.5 fps). AMD's "Breaking Down Barriers" (GDC 2019): a barrier costs what the cores idle during its drain, so the
  ways left are shorter dispatches before each wait (the register use above) or independent work on another queue.

### Check of 2026-11-30 14:14 GMT: upstream PR #3894 (dword addresses drop their two low bits), tried and left off

- Fork pass: vilocity's AMD mesh-record fix (Y and Z as written, at most 1) is what this tree already does (indirect.rs). zivyn's `VICTORY_PRELUDE_STAB` / `VICTORY_ECL_BATCH` (fewer state-prelude lists and ExecuteCommandLists calls) sit on their `VICTORY_PRELUDE_FOLD`, which this tree lacks: a lead for the card's list-boundary waits, not a patch. Upstream #3896 (particle light atlas unfolded) needs the folded wave form, which this tree does not have.
- Ported #3894 by hand behind `VICTORY_VMEM_ALIGN4=1` (off; in the shader cache key only when on): scalar loads, scalar buffer loads and dword-or-wider vector buffer loads/stores clear their byte address's two low bits, as the console does in DWORD alignment mode. Shader tests: 306 pass with it on.
- A/B, Series X, 4K FSR performance, no RT, back to back after a warm-up run (al1) that filled its shader cache: al0 (off) 16.0 rendered fps, >250 ms frames 40, 0 big artifacts; al2 (on) 12.6 rendered fps, >250 ms frames 86, 13 big artifacts (an old interior frame flashing in on the beach at 2:53-2:55). Worse on every count: left off.

### 2026-11-30 11:19 EST: AMD's PC FSR 4 and frame generation on the Series S profile

Series S already renders through FSR: the console's FSR 4 (`amd_fidelityfx_upscaler_xbox.dll`, translated), 1280x720 to 1920x1080, FFX's quality ratio. With `VICTORY_FSR_4K` set on Series S, the PC FidelityFX DLL now serves those calls (`run.rs`; no 4K frontend, no display-mode change), and the other presets write their mode and scale into the same render-size selection as Series X's (`fsr_4k::prepare_fsr_series_s`; performance 960x540, ultra 640x360). Frame generation follows the upscale as on Series X. The run now hands the FidelityFX folder it found in victory.toml on to frame generation (it read only `VICTORY_FIDELITYFX_DIR` and stayed off silently: sq1).

Series S, no ray tracing, relay, back to back, recorded (rendered = game frames; shown = Afterburner, generated frames counted):

| Run | Setting | Rendered fps | Shown fps | >250 ms | Big artifacts |
|---|---|---|---|---|---|
| ss0 | stock (console FSR) | 21.9 | 22.5 | 15 | 0 |
| sq1 | PC FSR 4 quality, frame generation off (did not load), learned places on | 19.0 | 19.3 | 12 | - |
| sq2 | PC FSR 4 quality + frame generation, learned places on | 18.2 | 35.7 | 14 | 1 (start-up) |
| sp1 | PC FSR 4 performance + frame generation, learned places on | 19.5 | 38.8 | 21 | 1 (start-up) |
| sq3 | PC FSR 4 quality + frame generation, learned places off | 22.8 | 45.0 | 16 | 2 (start-up; a one-frame lighting change at 3:23) |

The learned places (`VICTORY_CARD_STEPS_LEARN`), which play-amd.ps1 turned on with frame generation for Series X's thrown-off meshes, cost about a fifth here as before (fk9/fk10) and no recording showed a thrown-off mesh without them: on with frame generation for Series X only now. Render size barely moves the rendered rate (quality 18.2, performance 19.5). Launcher.cmd preset 6 and the F1 menu offer FSR on Series S (to 1080p).

### Check of 2026-11-30 11:31 EST: read-to-read buffer barriers (El1xr gpuwaste #512), ported and left off

- Fork pass: El1xr (Kyle Pelham) `VICTORY_BUFFER_BARRIER_SKIP` (98cedde31): a title barrier call whose barriers on buffers only move them from reads to reads gets no full UAV wait. Ported (GPL-3.0, credited) behind `VICTORY_BUFFER_BARRIER_SKIP=1` (off): `list.rs` `read_to_read`, kept when a copy, clear or resolve was recorded in the host list since its last full wait and for the first such call in each host list (`draw.rs` `read_barrier_skip`); a line counts the calls. Czer0xx's narrow barriers (101Leafy d9efde727) are the narrowing tried here before (no narrower scope than a UAV barrier: group census).
- Series S without ray tracing, 4 minutes (bb0, recorded, stable, ~21-23 fps): **no** barrier call of the title's on buffers was read to read (the count line never printed), so the switch has nothing to leave out on this preset; no A/B run. The same log: ~240 full waits a frame follow nothing that writes (`VICTORY_QUIET_WAITS`), already shown not to pay (fk7).
- Research (cheaper texture let-go scan): per-frame residency deltas or an intrusive LRU in place of a scan of every texture (Microsoft's residency starter library, a SIGGRAPH 2025 streaming talk). El1xr's `SWEEP_ASYNC=1` (14ccfd3db; frames over 100 ms 15 -> 1 in their runs) moves the sweep off the frame: a lead for this tree's load hitches.

### 2026-11-30 13:08 EST: the slowdown over a long session was a leak in the placed view table (fixed)

The user's 45-minute session (Series S, ray tracing, FSR 4 quality + frame generation, launcher; recorded): 18-20 fps at the start, 6-8 from minute 27 on, in the city and indoors alike; the submitting thread's preparing 32 -> 110-140 ms a frame; the process's private memory 26.7 -> 41.2 GB, the PC's free memory 20 GB -> 244 MB (17.7 GB of the 41 in memory: the rest paged out). What grew: "distinct views kept" 7,826 entries (3 MB) -> 14,665,329 (6,189 MB), our own small blocks 0.8 -> 8 GB. The shapes of views of placed memory (descriptions without their address, meant to be as many as the title's kinds of textures) reached their cap of 2^22 at minute 13; after it every new placed view was a table entry, and such entries name no resource object, so nothing freed them (550,000 a minute).

`VICTORY_SHAPE_CENSUS=1` (new, diagnostics: distinct values a word of new shapes) found why (sh1, 755,253 shapes in four minutes): the resource description's words 1 and 13 and the view description's word 3 are padding (`D3D12_RESOURCE_DESC`'s gap before the 64-bit `Alignment` and its tail; the gap before the view's union), and word 9 and the like the union words a view's kind does not use: the title leaves its stack in them. `clean_placed` (`descriptor.rs`) zeroes them, by view kind, before the view is kept (`VICTORY_PLACED_CLEAN`, now on by default; `=0` as before).

| Run (Series S RT, FSR 4 quality + frame generation, 4 min, recorded) | Shapes made | View table | Rendered fps | Big artifacts |
|---|---|---|---|---|
| sh1 (as before) | 755,253 | 244 MB | 14.8 | 2 |
| sh2 (`VICTORY_PLACED_CLEAN=1`) | 23,335 | 10 MB | 14.4 | 0 |
| sh4 (on by default) | 20,027 | - | 14.5 | 0 |

At ~6,000 shapes a minute (buffer views' offsets and sizes, real fields) the cap is hours away. Also seen in that session: textures picked by index waiting (8,000-20,700) while the card sat at its budget from minute 23 (they are made only under 90% of it): the pop-in in the trees; and the player's car lights lit nothing at night (street lamps and other lights did).

### Check of 2026-11-30 13:32 EST: alias copies straight across (101Leafy 1c7a28bfd, 1e1106b09), on by default

- Fork pass: 101Leafy's `VICTORY_ALIAS_DIRECT` copies a texture the host writes as R32_UINT/SINT into the R9G9B9E5_SHAREDEXP view the title placed over its memory (and back) with one `CopyTextureRegion`, instead of two copies and two barriers through a buffer (D3D12 copies those formats' bits into each other). These are the alias copies the 4K FSR profile showed at 2.0 ms a frame (gt2/gt3). Ported (applied with offsets), A/B on Series X without ray tracing, FSR 4 performance, recorded: ad0 (through the buffer) 15.1 rendered fps, frames over 50 ms 96%; ad1 (straight) 16.5 fps, 69%; all 59 alias copies straight across; one large one-frame artifact in each recording, the same one (0:29, the same score). On by default now; `VICTORY_ALIAS_DIRECT=0` as before.
- Also seen: zivyn `VRAM_TRIM`/`VRAM_RELIEF` (long-session out-of-VRAM fix) and El1xr `VICTORY_FILL_FREE_PIECES` (waiting textures in free pieces of texture blocks on a full card): leads for the pop-in of a full card (the user's session, card at its budget from minute 23). 101Leafy `VICTORY_KIND_WAITS` (group waits left out when nothing of their kinds was written): the quiet waits' family, which has not paid here.

### Check of 2026-11-30 15:05 EST: settling card copies against torn meshes (vilocity ccb27fd64), tried and left as an option

- Fork pass: voidopcode/vilocity found their torn cars and people (one-frame flat triangles) came from merging the title's bytes into copies in the card's memory beside flights' writes, not from the same merge into copies in the PC's memory (night walks: settled 0 torn of 1,032 frames against 3 of 1,322; 16 ms a frame dearer). Written anew here (no licence there, the idea only): `VICTORY_MERGE_CARD_COPIES=0` makes `merge_under_writes` settle for a copy in the card's memory (`stale_under_writes`); on (merge) by default.
- A/B, Series X with ray tracing and the relay, recorded: xm0 (default, learned places on) 8.8 rendered fps, 1 big artifact; xm1 (learned places off, card copies settle) 7.0 fps, 1 (the start-up flash). Clean both ways, the learned places cheaper: they stay; the switch stays off.
- zivyn d36a297a4 (`VICTORY_LAND_PROPAGATE`: a landing gives twin copies the landed blocks on the card, not again from title memory) and fb06412bf (`VICTORY_SHARE=census`: pool pages of copies aliasing another's physical range): for the memory-split branch (step 3 of its design).
- Research (write-watch cost): no published figures for `GetWriteWatch`/`ResetWriteWatch` on large regions; Linux's equivalents (soft-dirty, userfaultfd write-protect) are described as slow in places and given a combined scan-and-protect call; a get-then-reset must not race the writer.

### 2026-11-30 16:16 EST: a sweep of switches never tried on this card (Series S with ray tracing, FSR 4 quality + frame generation)

485 `VICTORY_*` switches are read by this tree; 341 are not named in these notes. Of the speed-related ones most are on
by default already (`REFRESH_AHEAD`, `HEAP_SYNC_ASIDE`, `HEAP_PASS_ASIDE`, `ASK_ONCE`, `DECLARE_ONCE`, `QUICK_MIRROR`,
`MAP_LEAN`, `SCRATCH_POOL`, `BIND_CACHE`, `LIGHT_REFRESH`). Tried, as one bundle, the off ones that cut the
submitting thread's work: `VICTORY_COPY_BATCH=1` (a list's table views copied in one call, views kept across
recordings), `VICTORY_BIND_SKIP=1` (repeated binds left out), `VICTORY_JOIN_PARTS=8` (a frame's parts prepared
together), `VICTORY_ONE_CALL=1` (a joined submission in one `ExecuteCommandLists`).

| Run (in this order, recorded) | Rendered fps | Frames over 100 ms | Big artifacts |
|---|---|---|---|
| st0 (default) | 12.7 | 188 | (recording kept) |
| st1 (bundle) | 14.5 | 101 | 0 |
| st1b (bundle) | 13.2 | 151 | 0 |
| st0b (default) | 14.3 | 87 | 0 |

The bundle averages 13.85 against 13.5: inside the runs' spread, as expected where the card is the limit (99% busy):
left off. With `VICTORY_GPU_TIMING=1` (mAt, memory-split branch) the card spends 8.7 ms a frame in 78 prelude lists and
5.5 ms in 44 compare lists of ours, of 363 lists a frame (the least one 51 us): fewer, fuller lists is the card-side lead.

### 2026-11-30 16:55 EST: what holds the card's memory, and the texture pool's blocks (Series S with ray tracing, FSR 4 quality + frame generation)

New with the memory line: "the card's memory by what holds it" (`copystat.rs`, the stats panel's split, F3), and the
texture pool's blocks against what its textures hold. vb1, at four minutes: 9,268 MB in use of 10,804: render targets
and written textures 1,194; textures the title fills 4,224 (pool blocks; 800 of them held by no texture, already at the
start: the spare blocks the pool keeps while the card is under 85% of its budget); copies of buffers and windows 810;
ray-tracing arenas 721; other (the driver, 3,587 host pipelines' code, the swap chain, FSR 4 and frame generation,
scratch, heaps) 2,320 (780 at the start, before the world). In the PC's memory: 23.6 GB private, of it 3.9 GB host
copies of title memory (2.6 GB windows outside buffers), 7.1 GB shared with the card in all.

| Run | Pool | Card memory in use | Of pool blocks held by no texture | Rendered fps | Big artifacts |
|---|---|---|---|---|---|
| vb1 | as before (64 MiB blocks) | 9,268 MB | 800 MB | 14.1 | - |
| vp1 | `POOL_FULLEST=1` + `POOL_BLOCK_MB=16` | 8,613 | 193 | 13.9 | (not recorded) |
| vp2 | the same | 8,600 | 205 | 12.1 | 0 |
| vb2 | as before | 9,137 | 774 | 14.1 | - |
| vf1 | `POOL_FULLEST=1` | 9,133 | 716 | 12.7 | 0 |
| vs16 | `POOL_BLOCK_MB=16` | 8,706 | 716 | 13.5 | 0 |

16 MiB blocks are what gives the card back 430-650 MB (fullest-first alone gives nothing in four minutes); the frame
rate of the pool runs averages 13.2 against 14.1, within today's spread but on one side of it. Left off by default; an
option for long sessions, where the card filling to its budget held textures back (the user's 45-minute session).

### 2026-11-30 17:13 EST: which upscaler for Series S with ray tracing

| Run (4 min, recorded) | Upscaler | Rendered fps | Shown fps | Big artifacts |
|---|---|---|---|---|
| r0 | the console's FSR (stock, translated) | 11.6 | 11.7 | - |
| r1 | PC FSR 3.1 quality (`VICTORY_FSR_PROVIDER=3`) + frame generation | 12.8 | 23.1 | 0 |
| vb2 | PC FSR 4 quality + frame generation (the user's launcher preset 6 with ray tracing on) | 14.1 | 25.3 | 0 |

The PC upscaler is ~20% faster than the console's translated one with ray tracing too, and FSR 4 is not slower than 3.1
here: the user's setting is the best of these. The structure builder's switches (`VICTORY_BVH_FAST`, `_HALF`,
`_UNIFORM`, `_PAGE`) were measured before (runs 137-150) and are not worth another round.

### 2026-11-30 17:29 EST: fewer lists: preludes in a front list (`VICTORY_PRELUDE_FRONT`), tried and left off

`HostList::prelude` is now planned (`prelude_plan`) and recorded (`record_preludes`) apart. With
`VICTORY_PRELUDE_FRONT=1` (off) the preludes of a submission's lists that touch no texture an earlier list of the same
submission names, and have no aliasing barrier, are recorded together in one list in front of the submission's first
list (zivyn's `PRELUDE_FOLD` idea, written anew); the others keep a list of their own. Plans are made in submission
order as before, so every texture moves from where the lists before it left it.

pf1 (Series S with ray tracing, FSR 4 quality + frame generation, recorded): of 78 preludes a frame, 26 went to the front
(in 15 front lists), 51 stayed: ~11 lists a frame fewer. 12.9 rendered fps against 14.1 (vb2); the recording clean but
for the start-up flash. Most preludes move a texture an earlier list of the submission named, so they cannot go ahead,
and 11 lists fewer made no difference: the lists' number is not what holds the card here. Left off.

(The first try of pf1 ended 10 s in, in OBS's game-capture hook, `graphics-hook64.dll`, called from frame
generation's present: OBS, not this change; as run mx1.)

### 2026-11-30 17:55 EST: where the card's time goes on Series S with ray tracing, by program (gs1, gs2), and why

`VICTORY_GPU_TIMING=1` with `VICTORY_D3D12_DRED=1` sums commands by pipeline only on the plain submission path:
with `VICTORY_ASYNC_SUBMIT` (on) the title's lists go another way and nothing is noted (gs1: 2 commands a frame).
`VICTORY_ASYNC_SUBMIT=0` (gs2): the title's commands take 57.7 ms of the card a frame (indirect 39.7 ms in 5,541,
dispatches 12.0 in 1,510, mesh 2.7, draws 1.7, our alias copies 1.3 in 92). 953 full waits a frame for its barrier
groups. Names from `victory shader-info -v` (the containers carry them):

| Program | ms a frame | Host VGPRs | Loops (RGA, gfx1031) | Console lane ops (census) |
|---|---|---|---|---|
| sr_tracing CS_RaytraceVBuffer_RayBinning (6d7fe7745ab9c6d8) | 6.78 (3 a frame) | 128 | 279 | 87 |
| indirect_diffuse_lighting CS_ScreenProbes_TraceRays_BVH (f22a76fcb967ee59) | 6.47 | 112 | 125 | 4 |
| indirect_light_probes CS_IrradianceCache_GatherVBuffer (b58eb3ca6ee46427) | 4.23 | 112 | 240 | 44 |
| indirect_light_probes CS_Primary_GatherVBuffer (3592426e3e9142d8) | 3.41 | 112 | 229 | 46 |
| scattering_transmittance CS_Gather_Classified_3 (915ed81ea580a276) | 2.02 | 256 (3 KB scratch) | 0 | 28 |
| indirect_light_probes CS_GatherAlphaVBuffer (36f04a4ed0ad1d9b) | 1.70 | 112 | 130 | 26 |

The loops are waterfalls over per-lane descriptors, and they are the translation's: RaytraceVBuffer's DXIL has 258
non-uniform `createHandleFromHeap` of 334 (785 raw loads), each one title memory by address: the directory's entry
of the page, a fault note if it is missing, the copy's view at `USER_MEMORY_BASE` + its number, chosen per lane. The
console reads the same memory by a flat address. `VICTORY_BVH_FAST` gave only the node reads a wave-uniform path
(run 150: TraceRays 9.42 -> 8.53 ms, the others up). The four ray-tracing programs above are 20.9 ms of the 57.7.

The way out that keeps one copy of the bytes: one reserved buffer whose 64 KiB tiles are mapped
(`UpdateTileMappings`) onto the card memory of every copy that holds by-address pages (the arenas and the title
buffers' copies, placed in heaps of ours), so that a page's directory entry is an offset in that one buffer and every
read by address goes through one uniform view: no waterfall. Pages are 64 KiB already, a tile's size. Not for heaps
opened on title memory (`inplace.rs`: tile mappings into those remove the device).

### 2026-11-30 20:09 EST: one buffer for title memory by address (`VICTORY_MEMORY_ONE`), and the fork state cache (`VICTORY_STATE_CACHE`)

**One buffer** (new `crates/victory-gpu/src/one.rs`; `lower.rs` `memory_one`; off by default, keyed in the shader
cache only when on). Every card copy (arenas, windows, title buffers' copies) lies in one buffer and a directory
entry's place is its place there, so a read by address takes one uniform view (the run's first slot) instead of a
per-lane slot. Card test `tiles::tests::one_buffer_on_the_card` (6700 XT: tiled resources tier 4): a reserved
buffer of 4095 MiB with one raw view of 2^30-2^14 elements, reads at its top tiles right, an unmapped tile and past
the end zeros, a write through it seen in the placed copy. RGA, gfx1031, waterfall loops: RaytraceVBuffer 279 -> 30,
TraceRays 125 -> 0, IrradianceCache Gather 240 -> 11, Primary Gather 229 -> 0, GatherAlpha 130 -> 19 (VGPRs 128 -> 141
in RaytraceVBuffer). 3,480 copies, 1.5 GB, none refused a number.

- Mode 1 (`=1`): a reserved buffer, each copy placed in a heap of its own whose tiles are mapped into it (18-28 us a
  mapping). Needs a guard tile either side of each copy: a page's place may lie before its copy's start (a copy
  starting inside the page) or run past its end, which the copy's own view read as zeros; without them the ray walks
  read neighbours' bytes (go1: 145 pages a frame with no copy).
- Mode 2 (`=2`, `VICTORY_MEMORY_ONE_MB`): one heap, every copy placed in it, a buffer over all of it. No tiles.
- Per-command timing (`ASYNC_SUBMIT=0`) is no measure here: two baselines of the same build gave 56.2 (gs2) and 73.7
  ms (gs3) of the title's commands a frame, the ray-tracing programs 1.5-2.5x apart.
- Fps, Series S RT, FSR 4 quality + FG, back to back (rendered / displayed): baseline fa 14.4 / 25.6, fd 15.0 / 27.9;
  mode 1 fc 13.2 / 23.3; mode 2 at 3072 MB fb 7.1 / 13.9 (card 9.9 of 11.5 GB, textures held 2.7 GB against 3.3);
  mode 2 at 2048 MB with one guard tile fe 14.4 / 25.3, but 801 frames of A-B-A flicker against ~50-70 (the character
  and the table going dark for a frame: reads of stale bytes in the shared guard).
- So the loops were not the cost: a wave's lanes nearly always name the same copy, and the loop runs once (as runs
  137 and 150 found for the node reads). With tiles (mode 1) the card is ~10% slower at the same memory (64 KiB
  mappings against an allocation's large pages, most likely). Kept, off.

**State cache** (port of ReZOnGithub/VIctory-lap a0f4bf8ae, from ProjectLeonida/mandy `rootcache.rs`; 3 of 21 hunks
placed by hand; `VICTORY_STATE_CACHE=1`, off here; new log line "state cache, left out of all asked"). It leaves out
~25% of the calls (root SRVs 74%, index buffers 81%, root constants 2%, tables 6%). In-run A/B (`VICTORY_AB=30,
VICTORY_STATE_CACHE`, run sh, the same scene): off 64.2 / 63.5 / 62.1 ms a frame, on 63.4 / 63.9 / 63.6: no change,
the card is the limit (99%). A separate run (sg) 13.2 rendered fps was run-to-run spread. Kept, off.

Also checked this round: MahanYTT 15cb92b2b (texture pool room under pressure: our pool is another allocator),
ReZ 7ef511af6 (DirectStorage workers: not measured there). Web: a UAV barrier between dispatches drains the queue on
AMD (GDC 2019 "Breaking Down Barriers"); nothing to drop found before (`BUFFER_BARRIER_SKIP`).

### 2026-11-30 21:04 EST: movement runs (pad scripts), where moving frames go, and four CPU-side switches outdoors

**Pad scripts** (port of el1xr's `pad_script.rs`, GPL-3.0; `crates/victory-hle/src/modules/gameinput/pad_script.rs`,
applied to the merged pad in `State::poll`; 5 tests pass): `VICTORY_PAD_SCRIPT=<input>@<start_s>+<hold_s>,...`
(seconds since input started; separate entries with commas: `trial-amd.ps1` splits its settings at `;`). On Series S
the save is at Jason's TV in control from ~85 s. Through the house and out of the deck door ("Y OPEN"):
`LY+@85+6,RX+@91+1.5,LY+@93+10,RX-@103+1.5,LY+@105+22,Y@127.5+0.3,LY+@130+50,A@132+46,RX+@180+0.6,LY+@181+60,A@182+56`.
Spin on the deck: `...,Y@127.5+0.3,LY+@130+12,A@131+11,RX=0.4@144+170`. Scratchpad `pacing_mv.py` measures from the
door on, `ab.py` groups `VICTORY_AB` phases, `series.py` follows the per-frame lines.

- The same script does not take the same path (timing at the door): outdoors 10.0 (mv3), 13.4 (mv4), 17.6 (mv5) rendered
  fps; mv3 had 14 frames over 250 ms (worst 423), mv4 and mv5 none. It is the view: facing the neighbours' houses and
  trees the card is 65-90% busy, facing the water 97-98%.
- Facing the houses (mv3 against mv2 indoors): list calls 52k against 43k a frame, our recording threads 286 against
  237 ms, the submitting thread worked 85 against 69 ms, the title's threads waited 12 against 2.4 ms at presents, the
  card idle 19 against 1.4 ms (5 of it behind the submitting thread, the rest before the title submitted). Hitches
  come with frames where the title takes 20 ms from a present to its first list call (5-8 otherwise). Compiles are not
  it: every translation and host pipeline was made in the first minute.
- In-run A/B (`VICTORY_AB`), each neutral within the spread of phases (one setting's phases range 70-100 ms as the view
  turns): `VICTORY_STATE_CACHE` while circling (on 61.5 / off 62.1 ms), `VICTORY_LANE_CORE` and `VICTORY_ASK_SPREAD`
  while spinning (73.7 / 75.6 / none 78.8 ms; again 78.9 against 83.5), and new `VICTORY_DSTORAGE_FEW` (parks all but
  `VICTORY_DSTORAGE_FEW_N`=4 of the 20 DirectStorage workers; port of ReZ 7ef511af6 `VICTORY_DSTORAGE_WORKERS` too):
  75.5 against 83.5. `victory_gpu::ab_bit`/`ab_on` let other crates flip with `VICTORY_AB`.
- Next for moving frames: a fixed view (a teleport or a camera held on the houses) so a setting is not measured
  against the view; then the submitting thread's 85 ms and the title's late frame starts there.

### 2026-11-30 21:21 EST: residency waits for textures only (`VICTORY_WAIT_RESIDENT=textures`), fork pass

From upstream PR #4644 (isgti07-hub, via CubeB/paradise-fork fd0503de6), written anew here (that tree's `ahead.rs`
buffer store is not in ours): `host.rs` `wait_resident_buffers`, `not_resident_buffer`, `resident_buffer`,
`mapped_at_buffer`, used by `upload_buffer`, `shared_buffer`, `mapped_card_buffer`, `uav_buffer`, the buffer heaps
of `suballoc.rs` and `one.rs`. With `=textures` a new plain buffer is made resident by the system with no
`MakeResident` and no wait for its mapping (only lists made after it name it, and the system's mapping runs ahead of
them); textures and their blocks are still waited for (a slot that shows one may be read by lists already sent: the
device losses of 2026-11-25). Unset or `1`: as before; `0`: no waits at all.

- Waits in a 4-minute movement run: 10,200 / 11,400 (mv4, mv5; 1.24 / 1.16 s, longest 3.7 / 14.6 ms) against 600
  (mvr1, 70 ms, longest 3.2 ms). Stable; its recording clean (the flagged flashes are the loading screen's).
- Fps: the movement route went its own way again (into the water); outdoors 17.0 rendered fps, within the baselines'
  10.0-17.6. The standing profile (wr1) 15.0 against 14.4 / 15.0 (fa, fd): the card is the limit there.
- Kept a switch, not the launcher's default yet: the gain is the time new buffers no longer block a frame's thread
  while a scene streams, which needs a fixed outdoor test to show in fps, and more runs before it is trusted.

Fork pass: also new and not ported this round: CubeB 38c0b7ba4 (DirectStorage workers a quarter of the cores at
normal priority when none are free of the frame's; ours start one per logical processor), 101Leafy 25ac4c695 (the
drawing queue at high priority and the process in the card's high class; `VICTORY_QUEUE_HIGH`, `VICTORY_GPU_PRIO`),
CubeB 82e1559d4 (the write-watch snapshot cached per generation), el1xr 614c11461 (fps measures pinned to noon, a
frozen clock and a heading: the fixed view this tree's movement runs need). Web: no published cost of GetWriteWatch
over large regions; resetting with `WRITE_WATCH_FLAG_RESET` in the same call is the documented cheap path.

### 2026-11-30 22:14 EST: the game first on the card (`VICTORY_QUEUE_HIGH`, `VICTORY_GPU_PRIO`, now on), and the other fork ports

From 101Leafy/victory-leafy 25ac4c695 (`host/prio.rs`): the drawing queue at high priority and the process in
the high class of the card's scheduler (`D3DKMTSetProcessSchedulingPriorityClass`, class 4; status 0, no admin).
Series S, ray tracing, FSR 4 quality + frame generation, every run recorded with OBS (AMF encoder, game capture),
each from the same save (restored before each run): gp0 off 12.8 rendered fps (>100 ms 256), gp1 on 14.6 (70),
gp2 on 15.7 (38), gp3 off 13.2 (123); displayed 26.2 / 28.8 on against 22.5 off. OBS kept more frames with it
on (3,187 / 3,406 game frames in the recording against 1,805 / 2,362). The A-B-A flicker counts (715 / 834) are
the intro movie's title cards in both. Made the default (`=0` / `=normal` off).

Also ported this round, off by default: `VICTORY_DSTORAGE_QUARTER=1` (CubeB 38c0b7ba4 / upstream #4639: a quarter
of the logical processors as DirectStorage workers, 2-8; 5 here instead of 20; not measured yet on a fixed view).
Not ported: CubeB 82e1559d4 (upstream #4532, the write-watch snapshot cached per generation: this tree has no such
snapshot step; 5 of 8 hunks fail), el1xr 614c11461 (noon, a frozen clock and a heading pinned through its mod
menu's native calls, ~1 MB of code; the way to a fixed view for movement runs, a project of its own).

The movement runs moved the save: the game autosaves, and its one kept version now has Jason by the water outside
the house (from 21:54). Backed up to a local backup; scratchpad
`restore-save.sh` puts it back before a run so runs start at one spot. Runs before gp0 started at the TV.

### 2026-11-30 22:48 EST: the user's 13-minute night drive (Series S, ray tracing off, FSR 4 ultra performance + frame generation)

Recording 22-30-08 and run-20261130-223025: GPU priority on (class 4), stable, ended by the user. Rendered fps 20-30
(21-24 driving into the city, 28-30 elsewhere); frames over 100 ms 124 of 19,291 (0.6 %), 36 over 250 ms (up to 724
ms), most of them between 8 and 13 minutes in, driving into the city. Each of the worst 5-s windows (03:40:48, six over
250 ms; 03:41:19, four) is a burst of new shaders translated and 6-8 host pipelines made; windows with one pipeline
had none. A frame waits up to `VICTORY_PIPELINE_WAIT_MS` (500 by default; F1 "WAIT FOR NEW SHADERS") for a pipeline
being made. 60 new pipelines went into the library at the end, so the same roads should hitch less next time. Car
headlights and tail lights shown at night (the missing headlights the user saw were with ray tracing on). Residency
waits 29,000 / 3.2 s in the session (`VICTORY_WAIT_RESIDENT=textures` would take most of them away). The recording's
one large flash is the loading screen; the small ones in play are camera cuts.

### 2026-11-30 23:13 EST: how long a frame waits for a pipeline being made (`VICTORY_PIPELINE_WAIT_MS`), cold

The user's mode (Series S, ray tracing off, FSR 4 ultra performance + frame generation), from their latest save (it loads at the house, at night),
the pipeline library emptied before each run (the translations and the driver's own cache warm), recorded:

| Run | Wait | Rendered fps | Frames > 100 ms | Worst after load (ms) | Draws dropped for a pipeline |
|---|---|---|---|---|---|
| wd500 | 500 (default) | 24.2 | 44 | 495, 436 | 172 |
| wd100 | 100 | 24.5 | 18 | 361, 337 | 283 |
| wd30 | 30 | 24.1 | 14 | 350, 274 | 332 |

Each has 3-4 frames over 250 ms, the loading ones among them. The recordings show nothing more at 30 than at 500 (the
one large flash is the loading screen's). Set to 30 in the user's `victory-settings.txt` at their request ("100 ms or
shorter if it works"); the user's library and save were put back after the runs (backups in a local backup).

### 2026-12-01 01:49 EST: overnight: frame pacing, ReBAR, bundles of switches, where plain Series S spends its frame

All from the user's save (it loads at the house at night; `restore-save.sh` puts it back before each run), a steady
camera turn from 85 s (`VICTORY_PAD_SCRIPT=RX=0.4@85+175`), `VICTORY_PIPELINE_WAIT_MS=30` (the user's setting now).

User's mode then (Series S, no RT, FSR 4 ultra performance + frame generation), recorded:

| Run | Change | Rendered fps | Frames > 50 ms |
|---|---|---|---|
| pc0 | baseline | 24.4 | 7.9 % |
| pc1 | `VICTORY_FRAME_PACE=auto` (new, port of 101Leafy ed24da575 / NV #3851, `pacer.rs`) | 23.5 | 11.5 % (>100 ms 15 -> 9) |
| sb1 | `VICTORY_SEND_BAR=1` (ReBAR is on: "card memory the CPU maps supported=true") | 23.4 | 13.3 % |
| wb1 | `VICTORY_WINDOWS_BAR_MB=1024` (the PC's memory shared with the card 7.0 -> 6.0 GB) | 22.8 | 17.9 % |
| sc1 | new `VICTORY_SCRATCH_BAR=1` (lists' scratch chunks in CPU-mapped card memory) | 24.4 | 8.7 % |
| b1 | WAIT_RESIDENT=textures + DSTORAGE_QUARTER + STATE_CACHE + LANE_CORE + ASK_SPREAD + ASK_EARLY=2 + PRELUDE_FRONT | 23.6 | 12.0 % |
| b2 | SCRATCH_BAR + SEND_BAR + WINDOWS_BAR_MB=512 + RESIDENCY_HIGH + MERGE_CARD_COPIES=0 | ~14 | |

The pacer held presents to a 43-46 ms target (1.5-3.6 s of every 5 s held back). Writing over the BAR costs the CPU
more than the card saves in copies. Nothing of these is made a default.

Plain Series S (no RT, no FSR, no frame generation; the user's choice from now on): base0 20.1 rendered fps, the card
156 W of 280 at 2.76 GHz. Timeline (10 frames, 50.3 ms each): the card runs submissions 41.4 ms a frame and is idle 8.9
(mostly behind the submitting thread's steps); the chain through the frames is the card 17 ms, the title's two
threads 12.5, the submitting thread 9.2, the relay 4.4. Card time by command (gt2, 36.7 ms): 7,470 indirect commands
18.3 ms, no program over 3 ms; the four heaviest compute programs spill (RGA, gfx1031): Gather_Classified_3 256 VGPRs
+ 3.1 KB scratch (console 144), Gather_Classified_2 256 + 2.5 KB (141), GatherRaymarchedLocalLights 256 + 3.5 KB
(112), ScreenProbes_ActivateRays 256 + 5.5 KB and 19,766 spill instructions (49), together 7.9 ms; `VICTORY_SHADER_OPT`
127 / default / 0 changes nothing there. `VICTORY_SKIP_WC_BACK=1` (sw1): copying back 12.5 -> 8.7 ms a frame, 20.1 fps
the same: the card is the limit in this mode. Barriers: 982 groups a frame, 996 full waits (real dependencies, see
runs 163-169). The game's 869 ms frame in base0 was the timeline starting; outside loading there were no long freezes.

Not portable this round: CubeB cfb308eaa (particle light atlas as local waves: a folding this tree does not do on
AMD), zivyn 5cb0f6c0d / baead3126 (a CPU lane for the title's compute queue; another lineage). Memory: Windows memory
compression is on (370 MB compressed store); D3D12 has no buffer compression to ask for; the GPU-upload heap
(ReBAR) is the one way for memory the CPU writes to live on the card, and every use of it measured here costs fps.
Research notes: shadPS4's buffer cache (4 KiB page tracking, write protection, GPU mirror of guest memory; their note
that mapping GPU memory into the guest address space would remove the tracking), yuzu's 4 KiB-aligned buffer cache,
Ryujinx's modified-range lists: the same design as ours.

### 2026-12-01 02:07 EST: every launcher preset on tonight's build (the user's save at night, camera turn, 4 min each, all stable)

| Preset | Run | Rendered fps | Shown (FG) | Frames > 100 ms | GPU W / MHz | CPU % |
|---|---|---|---|---|---|---|
| 1 Series X 1440p, ray tracing | rx0 | 8.7 | 8.2 | 1,631 | 136 / 2773 | 35 |
| 2 Series S, ray tracing | am2 | 13.1 | 13.0 | 69 | 137 / 2768 | 54 |
| 3 Series X 1440p, no RT | am3 | 18.0 | 18.4 | 40 | 163 / 2759 | 63 |
| 4 Series S, no RT (plain) | base0 | 20.1 | 20.8 | 30 | 156 / 2763 | 69 |
| 5 Series X FSR 4 perf. + FG, no RT | am5 | 11.2 | 22.5 | 169 | 166 / 2760 | 48 |
| 6 Series S FSR 4 quality + FG, no RT | am6 | 21.1 | 39.8 | 15 | 150 / 2765 | 72 |

The card runs at its top clock in all of them at 136-166 W of 280: waiting (barriers, register-limited programs),
not working flat out. The labels in `menu-amd.ps1` (~13, ~18, ~20, ~25, ~16, ~23 fps) were measured in other scenes.

### 2026-12-01 02:35 EST: small copies and fills no longer wait for read-backs, small buffers in blocks (ReZ, on)

Ports of ReZOnGithub/VIctory-lap def49934f (`VICTORY_PLACED_TITLE`: a copy of up to 64 KiB into bytes flights
declare written, but that no shader wrote into for 600 frames, is the title's own; `VICTORY_FILL_TITLE` now on, mode
2: a small fill from such bytes goes on without waiting; the copies' rule after ProjectLeonida/mandy) and 9e1132438
(`VICTORY_SMALL_BUFFER_POOL`, `pool/small.rs`: upload and shared buffers up to 4 MiB placed in 64 MiB blocks made
resident once, instead of a committed resource, MakeResident and a mapping wait each). One hunk of each placed by hand.
All three on by default (`=0` gives the old behaviour); tests pass (pool::small 3, place 25).

Plain Series S (no RT, no FSR, no frame generation), the user's save, camera turn, recorded, A-B-B-A:

| Run | The three | Rendered fps | > 50 ms | > 100 ms | 10th percentile fps | Card idle (nothing of ours queued) |
|---|---|---|---|---|---|---|
| rz0 | off | 18.4 | 45.5 % | 58 | 15.6 | |
| rz1 | on | 19.8 | 29.7 % | 38 | 17.8 | 2.7 ms a frame |
| rz1b | on | 19.0 | 40.1 % | 46 | 17.4 | |
| rz0b | off | 17.8 | 52.9 % | 71 | 15.8 | 18.9 ms a frame |

The waits left the card without work; with them gone it is ~94 % fed. Recordings as clean as the old default's (the
one large flash is the loading screen). Other new commits this round: ReZ 310447016 (buffer admission for small cards),
558326912 (diagnostics), 179a2c457 (streaming workers measured, one per logical processor kept: as here); zivyn
heap-walk and bake work (another lineage). Web (rotation: robust buffer access): nothing beyond the card test of
2026-11-30 (descriptor views read zeros past their end on the 6700 XT; root views have no bounds).

## Buffered game-file reads (2026-12-01, 07:06 US Eastern)

Fork pass: azterisx 1ba147611 (port of upstream pr/941 with 082c5c36) applied
cleanly to `crates/victory-hle/src/modules/files.rs`. A read-only, synchronous
open of a title file drops `FILE_FLAG_NO_BUFFERING` and `FILE_FLAG_RANDOM_ACCESS`
so Windows' file cache and read-ahead serve it; writable and overlapped opens keep
their flags. On by default, `VICTORY_FILE_BUFFERED=0` off. The log prints the
first open of each flag kind and a `title ReadFile` line every 2 s during bursts.

Plain Series S (no RT, no FSR, no frame generation), the user's save, camera turn
from 85 s, 4 min past Enter. fb0 ran first so fb1 started with nothing cached.

| run | buffered | launch -> gameplay | host ReadFile per call (load bursts) | rendered fps | >100 ms | worst after load |
|---|---|---|---|---|---|---|
| fb0  | off | 45 s | 251, 83, 61, 57, 58, 72, 46 us | 20.9 | 19 | 288 ms |
| fb1  | on  | 37 s | 209, 6, 3 us | 20.8 | 12 | 153 ms |
| fb1b | on  | 38 s | 89, 5, 3 us | 20.0 | 35 | 313 ms |

`appdata0.rpf` is the archive opened with 0x20000000 (no buffering). About 1 GB is
read at loading either way. In-game numbers are within the spread of earlier plain
runs (12-71 frames over 100 ms); fb1b also had the window brought forward for the
screenshot. Kept on and pushed.

Research (write-watch cost): the main path in `watch.rs` already uses
`WRITE_WATCH_FLAG_RESET`, the atomic get-and-reset, so nothing to change.
Research (UAV barrier drains on RDNA2): only the general advice to group
independent dispatches between barriers; our ~1000 full waits a frame are real
dependencies, so nothing new.

## Memory split: the card's results stay on the card (2026-12-01, 11:28 US Eastern)

Plain Series S copied back about 29 MB a frame of what shaders wrote, 14 ms a frame on the submitting thread
(which was busy ~46 of 47 ms). The census (`VICTORY_WC_STATS=1`, now naming each region with `VirtualQuery`)
split it: 8.6 MB into write-combined title memory, 20 MB into one private allocation (~0x16a_9264_0000, title
memory with no console protection noted: "unknown" kind), with as much of that going up again the next frame.

- `VICTORY_SKIP_WC_BACK` (now on by default, `=0` off): write-combined ranges over 1 MiB are left on the card,
  and the copy then takes only the dwords the title changes (`keep_stores`, from the memory-split branch 9337359).
- `VICTORY_SKIP_BACK_UNKNOWN` (new, on by default, `=0` off): the same for ranges in memory of unknown kind.
- `lefttrap.rs` (on with it, `VICTORY_LEFT_TRAP=0` off): the 4 KiB pages of such a range become guard pages;
  the first CPU access to one (title or our copies) is noted and let through, and a range with a touched page is
  copied back as before from then on. The handler allocates nothing (it may run inside the title's heap code).

| Run | Left on the card | Rendered fps | >50 ms | >100 ms | Copy-back per frame |
|---|---|---|---|---|---|
| wb0 / wb0b / wf0 | nothing | 19.9 / 20.3 / 20.6 | 36 / 26 / 26% | 20 / 20 / 11 | 14 ms, 28.8 MB |
| wb1 / wb1b | write-combined | 20.7 / 21.2 | 22 / 18% | 11 / 10 | 9.8 ms, 20.9 MB |
| wu1 / wt1 | + unknown kind | 22.1 / 21.9 | 16 / 18% | 7 / 9 | 6.1 ms, 0.8 MB |
| dm1 / dm1b | defaults (both, + ReZ texture cap) | 21.7 / 22.7 | 20 / 14% | 15 / 9 | |
| rt1 | both, Series S ray tracing | 13.5 (am2 13.1) | | | |

Guard census: 5138 pages (20 MB) guarded in every run, no CPU access to any in wt1, rt1, dm1, dmo, dmob, dm1b.
Up from unknown memory fell 21.5 -> 0.6 MB a frame (the round trip is gone). Picture checked frame by frame
(five frames 6 s apart in wb0b, wu1, dm1): no difference. Run wf1 crashed at start-up inside OBS's
`graphics-hook64.dll` (a write into read-execute memory), not in this code.

Also from the fork pass (ReZ, close to this tree): the pass over textures picked by index gets 6 ms a frame once
the world has drawn 120 frames (e2bf3ae39; `VICTORY_TEXTURE_STAGE_MS=<n>` fixes it), and up to 1,024 spare indirect
batch buffers (64448a1d9). A-B-B-A here: 21.7 / 22.1 (250 ms) / 21.9 (250 ms) / 22.7: even outdoors; ReZ measured
-3 ms median indoors. Kept as ReZ ships them. Research (texture let-go): per-frame limits that spread the work
(WebRender keeps what the last frame used and evicts a few a frame) agree with ReZ's cap.

## After the split: what is left going up, and what holds the frame (2026-12-01, 12:01 US Eastern)

The 49 MB a frame of "copies" on the frame line is the lengths of the ranges refreshed and copied, not the
bytes sent. The census (`VICTORY_WC_STATS=1`, new lines) splits it: about 30 MB of refreshes of host copies
(the default copy path took 86% of its 4 KiB pieces unchanged: 342 MB the same against 53 MB changed per 5 s,
run st2), 9 MB of batched fills (about 17,500 a frame), 0.1 MB of placed copies and 40 KB of the title's buffer
copies, the latter 1.2 ms a frame with the batch flushes in front of them (st1).

`VICTORY_SEND_CHANGED=1` (dwords that changed only; off since upstream's tile1-0): 22.3 fps, picture right in five
frames, frames over 100 ms 24 against 9-15 (sc1). No gain; stays off (it cannot see a same-value write).

Timeline of 8 frames at 150 s (`VICTORY_TIMELINE`, run tl1): the card runs 38.0 ms of each 41.4 ms frame
(18.8 submissions, 3.4 ms idle between them, of which 0.5 ms waits for our list steps). The chain back through
the frames is mostly the title's own threads (outside our spans) and the card. With the copy-back gone, plain
Series S is held by the card: what is left for frame rate is the card's time (the title's shaders), not the
traffic between the PC's memory and the card.

## Card time: what a second queue could win, and the in-place heap again (2026-12-01, 13:02 US Eastern)

- How the title orders its queues (capture of frame 3001, `VICTORY_CAPTURE_FRAMES`): one graphics queue and four
  compute queues (about 22 one-list submissions a frame); no queue `Wait` calls at all: the lists wait on and
  write memory values inside themselves (`WAIT VALUE ... reference <frame>` / `WRITE VALUE`), graphics and compute
  both ways.
- `VICTORY_CARD_TIMES=1` now splits the title's lists by the queue it sent them to (`HostList::from_compute`, set
  where the line makes its jobs; with `VICTORY_LAZY_HOSTS` a list has no host list when the title submits it):
  per frame the title's graphics-queue lists 37.5 ms, its compute-queue lists **3.3 ms in 19 lists** (run ct4),
  of 44 ms on the drawing queue. An async-compute queue could overlap at most those 3.3 ms (~8%), less with the
  in-list waits between the queues: not worth the rewrite and its risks now.
- `VICTORY_PORT_CONSTANTS=0` (the title's 185 MB graphics heap as a host copy on the card instead of read in place
  from the PC's memory), re-tested after the split: 20.8 fps and 29% of frames over 50 ms against 21.7 / 22.7 and
  14-20% (pc0); picture right. In place stays.
- The card's own list of what lists may read (ct1): 614 MB in card memory, 190 MB in place (65,679 ranges),
  2.0 GB of windows in the PC's memory (37,306 ranges): upper bounds, not reads; windows in card memory were tried
  five times (runs 28, 94, 160, wb1 twice) without gain.
- Research (write-watch cost): a protection downgrade (read-write to read-only) costs a TLB shootdown on every
  core running the process's threads, more with more threads; promotion does not. `protect_here` already guards
  runs of blocks in one call; only `protect_alias` goes block by block.

## foxhound's fixed sampler order: not needed on AMD (2026-12-01, 13:20 US Eastern)

readmet3xt-lab/foxhound (an NVIDIA fork) makes every static sampler in one fixed order in every process
(`VICTORY_SAMPLER_ORDER`): NVIDIA's driver places static samplers in a table by the order a process first makes
them, and its disk cache missed pipelines whenever that order changed, so every start recompiled (3-9 fps for 30 s
of a first scene there). Measured here first, with a new count of library loads by time
(`pipeline library loads by time since the start`): two starts in a row (so1, so2) loaded ~3,500 pipelines each,
2,946 / 2,973 of the first 3,000 under 2 ms, 14 / 2 over 10 ms, 1.6 / 1.4 s in all, the longest 22 / 13 ms. The
AMD driver finds them all: nothing to win; not ported. foxhound's other changes for any card are here already
(`VICTORY_BURY_THREAD`, the fault handler's cached protection) or fix a path this tree does not have
(`VICTORY_PLANE_SAME`).

## RAM: where the PC's memory goes, and send memory let go after loading (2026-12-01, 13:54 US Eastern)

New RAM census (`VICTORY_WC_STATS=1`, every 30 s): a walk of the process's address space, committed memory by
kind. Plain Series S at four minutes (rc2), 24.4 GB private (20.5 GB in memory):

- the title's memory through the console's calls: 2.9 GB private (cached 1.65, write-combined 1.28); its
  physical pages are mapped views (17.4 GB mapped, the GPU-address twin counting them twice);
- 140 allocations of exactly 64 MiB, read-write, at addresses in [4 GiB, 2^37) where the title's own
  allocations go: ~9 GB, the title's own heap (not ours: memory by address holds 1 arena here);
- write-combined upload memory at high addresses (the driver's for our upload heaps): 2 x 512 MiB, 7 x 128,
  48 x ~32, 35 x 8 MiB: ~3.7 GB; 91 x 16,188 KiB read-write (1.4 GB, the driver's);
- host copies of title memory 3.85 GB, of them windows outside buffers 3.2 GB (duplicates of title memory in
  the PC's memory). The card has 1.6 GB of headroom (9.5 of 11.1 GB in use), so they cannot move there whole;
  in place (`OpenExistingHeapFromAddress`) they would go to the driver's 2 GiB segment that removed the device
  in runs 93-106. Left as they are.

`VICTORY_SEND_TRIM` (new, on by default, `=0` off; `host/send.rs`): the memory a submission's sends come from
was kept as spares up to 768 MiB for good, in sizes doubled up to 512 MiB at loading. Spares bigger than any
send asked for in the last 10-20 s are let go when memory comes back. tr1 against rc2: 23.6 GB private (19.5 GB
in memory) against 24.4 (20.5), one 512 MiB block instead of two, 23.4 rendered fps against 23.3.

The "private bytes grew while lists were made" figure of the memory line sums the whole process's growth
during each list's making (other threads included): not the lists' cost.

## All launcher presets with today's build (2026-12-01, 14:35 US Eastern)

Every preset from the user's save, camera turn from 85 s, 4 minutes past Enter, back to back (fm1-fm6), against
last night's build (rx0, am2, am3, base0, am5, am6). All six stable; the picture right in each (one frame each,
a local folder).

| Preset | Last night rendered fps | Today | >100 ms last night / today |
|---|---|---|---|
| 1 Series X, ray tracing | 8.7 | 8.7 | 1,631 / 1,175 (>250 ms 7 / 39) |
| 2 Series S, ray tracing | 13.1 | 12.4, again 14.6 | 69 / 219, 34 |
| 3 Series X, no ray tracing | 18.0 | 19.3 | 40 / 34 |
| 4 Series S plain | 20.1 | **22.5** | 30 / 13 |
| 5 Series X, FSR 4 performance + frame generation | 11.2 (22.5 shown) | 11.4 (22.1 shown) | 169 / 422 |
| 6 Series S, FSR 4 quality + frame generation | 21.1 (39.8 shown) | **23.1 (44.5 shown)** | 15 / 12 |

Series S with ray tracing spreads 12.4-15.5 between runs of the same build; with `VICTORY_TEXTURE_STAGE_MS=250` and
`VICTORY_SEND_TRIM=0` (fm2o) 15.5 in one run: not told apart from the spread.

## The title's counter waits met when the counter moves (ReZ 40218aecf) (2026-12-01, 15:14 US Eastern)

Fork pass: ReZOnGithub/VIctory-lap 40218aecf turned on its `crate::fencewait` (ported whole here as
`fencewait.rs`, with a plain `HashSet` for its address set; hooks: the title's `Sleep` import in
`victory-hle` `host.rs`, `fence::set`, `queue::Written::write` for 8-byte values, and the copy-stats line). The
title waits for counters the card's work moves in one routine (retail build b99f876b74d4a77f, title+0x4fb0ad0):
`monitorx`/`mwaitx` on the value, then `Sleep(0)` and round again. That one `Sleep(0)` (its return address and the
stub's bytes checked) becomes a `WaitOnAddress` on the value for at most 1 ms, woken by whatever of ours writes
it; every other `Sleep` is the system's. `VICTORY_FENCE_WAIT=0` off.

Plain Series S, A-B-B-A (the second B, fw0b, died at start-up in OBS's `graphics-hook64.dll`, as wf1 did; rerun as
fw0c): 26 waits a frame, 21.5 running out their millisecond, 24 ms a frame waited instead of slept.

| Run | Counter waits | Rendered fps | >100 ms | Worst after loading |
|---|---|---|---|---|
| fw1 | on | 22.3 | 7 | 132 ms |
| fw0 | off | 22.4 | 27 | 201 ms |
| fw0c | off | 22.4 | 13 | 237 ms |
| fw1b | on | 22.3 | 10 | 191 ms |

Same rate, fewer long frames with it (as ReZ measured, -0.5 ms a frame there). Kept on.

Research (UAV barrier drains): a barrier between dependent dispatches flushes; its cost is the shader cores left idle
meanwhile (Pettineo's "Breaking Down Barriers"; GPUOpen GDC 2019). Ours are real dependencies (runs 163-169).

## From VIctory-Hydra: engine quality patches and variable rate shading, both kept off (2026-12-01, 16:44 US Eastern)

ToLIManl/VIctory-Hydra (a unification branch on the cool_fox line, tuned on an RTX 3060) was read for what goes after
the card's own time, which is what holds plain Series S now.

- **Engine quality patches** (`victory-loader/src/engine.rs` and `patch.rs`, ported whole; one call in `run.rs` after
  the resolution patcher): byte-verified code and data patches for build 1.0.2.1 (ours), each off unless set and
  reported Done / Differs / Failed: `VICTORY_LOW_SHADOWS`, `VICTORY_LOW_VOLUMETRIC`, `VICTORY_LOD_SCALE`,
  `VICTORY_SMALL_CULL`, `VICTORY_VEHICLE_LOD_BIAS`, `VICTORY_SHADOW_CASCADES`, `VICTORY_SHADOW_DIST`,
  `VICTORY_SHADOW_EXTRAS`, `VICTORY_GRASS_SHADOWS`, `VICTORY_WORLD_DIST_SCALE`, `VICTORY_TREE_*`, `VICTORY_TESS_LOW`
  and others. All four of the set below applied (Done).
- **Variable rate shading** (`vrs.rs`, ported; `VICTORY_VRS=soft|1x2|2x1|2x2`, off): Tier 2 shading-rate image with
  full rate in the middle ~65% and coarser toward the edges, only on passes that draw colour and write depth
  (`HostPipeline::depth_write`, new). The 6700 XT reports Tier 2 with 8x8 tiles. Picture unchanged in a frame.

Plain Series S from the user's save, 4 minutes each:

| Run | Setting | Rendered fps | >100 ms |
|---|---|---|---|
| eg0 | none | 22.1 | 16 |
| eg1 | Hydra's 8-12 GB set: `LOW_SHADOWS=1`, `LOD_SCALE=0.35`, `SMALL_CULL=2`, `VEHICLE_LOD_BIAS=0.5` | 20.5 | 111 |
| eg2 | eg1 + `SHADOW_CASCADES=3`, no grass/particle shadows, `LOW_VOLUMETRIC=1` | 21.4 | 21 |
| vr0 | none (VRS build) | 19.8 | 61 |
| vr1 / vr1b | `VICTORY_VRS=soft` | 21.8 / 21.1 | 19 / 25 |

Neither helps here. Shorter draw distances (eg1) cost: more detail changes while the camera turns, and streaming is
where this layer is weakest. VRS is inside the run-to-run spread: it cuts pixel shading in the main passes, while the
card's time here goes mostly to compute passes and indirect draws. Both stay available, off.

Also in this change, all off unless set: `VICTORY_CLOCK_SCAN=<s>` (`clockscan.rs`: the title's writable image data
read for clock-like values; it found derived hour/minute copies at image+0x74df898 and +0xab5cdd0 that the game
rewrites every frame, so writing them does nothing; gta6master's script natives are what set the time), and
`VICTORY_NET_ONLINE=1` (the connectivity hint says internet access while every server stays blocked; store and
network calls logged). With it the game asks Rockstar's auth service for a ticket (`CreateTicketXbl3`) every few
seconds and loads only story content: its online part is a client of Rockstar's servers, nothing local to reach.

## 2026-12-01 evening: glossy reflections held without rays, and playing without the log (runs long1, refl1-refl5)
- The user's long session (long1, Series S, FSR ultra performance with frame generation, no RT): 27.3 fps over
  23 min, the last 7 min a steady 30. Keypads in the world glared white: without rays the title's glossy
  reflections mirror the open sky's light indoors.
- Ported from ToLIManl/VIctory-Hydra: `Role::Reflect` (`CS_UpdateHistory`), its light held to
  `VICTORY_AMBIENT_REFLECT` times the light around (default 0.5). refl2: it never ran. The title dispatches
  that pass indirectly, and the stand-ins were only hooked after direct dispatches; `execute_indirect` now runs
  them too (refl4/refl5: once a frame, 640x360). `CS_CombinedReflections*` (the other path) never ran here.
- Frame rate, the same settings: refl1 22.9, refl2 21.9 (cap not running), refl4 15.8 (a heavier stretch:
  the next build counted the cap at one run a frame), refl5 24.5. Kept on.
- Playing (`play-amd.ps1`, so `Launcher.cmd`) now sets `VICTORY_LOG=off`; launcher option 16 or
  `-More @{VICTORY_LOG='info'}` turns it back on, and `trial-amd.ps1` keeps it on.

## 2026-12-02: the user's new save, Series S without FSR (runs ns1-ns4)
- The user reported stutter in places without FSR, and artifacting after a while. On their new save (backed up in
  a local backup, put back after), standing still: 26.0 fps over 332 s (ns1); smooth
  27-28 fps until the title's idle camera starts panning (~4 min), then 44-52k list calls a frame instead of ~35k,
  and the submitting thread (queue::behind, "that thread worked") goes from ~34 to 40-49 ms a frame: the stutter.
- Its cost per list call is the measure that does not depend on the scene: ns1 baseline 0.98 us, JOIN_PARTS=16
  1.11 (ns2, worse), LANE_CORE=1 1.00 and 1.07 (ns3, ns4: no gain). Whole-run fps swings between runs of the same
  save with what the idle camera and traffic do (ns4: 20 fps for 2.5 min, then 28), so not usable alone.
- Next: cut the submitting thread's per-call work (code), and the artifacting (relay lists in flight at 160 without
  rays; earlier runs tied one-frame exploded meshes to many lists in flight).

### 2026-12-02: camera-sweep baseline, phone-call audio

- **Camera sweep is repeatable after minute 4.** cs1 and cs2 (Series S, relay, no RT, `VICTORY_PAD_SCRIPT=@camera-sweep.txt`, 7 min) average 27.5–27.7 fps per minute for minutes 4–7. Minutes 1–3 dip at different moments in each run (world streaming), so A/B tests compare minutes 4–7 only.
- **Phone calls had no caller voice:** `dsp.rs` returned silence for every DSP convolution stream, and the game plays phone, TV and underwater voices through that stream (same bug as vesper#6). Ported the host-side convolution (101Leafy fast-forward: `dsp_convolve.rs` partitioned FFT convolver plus `dsp/convolve.rs`, the trustno1 #77 mono mode). The multiply now covers only the lower half of each spectrum (conjugate symmetry), the input history is a ring, and scratch buffers are reused. `VICTORY_DSP_CONVOLVE=0` turns it off, `=mono` selects the #77 mode only, and `VICTORY_DSP_GAIN` scales mono mode. All 12 DSP unit tests pass, including a comparison against a direct convolution.
- **au1** (same sweep with the convolver on): stable for 7 min. 9 convolution shapes are computed on the PC and none play silence. Minutes 4–7: 27.3 / 27.3 / 27.2 / 27.4 fps against the 27.5–27.7 baseline, about 1% lower, near noise. Not checked by ear yet: a phone call needs to be heard in game.
- **The generic convolver made audio worse** (user report: popping, and the game audio mostly missing). `dsp_convolve.rs` reads the response as plain blocks. The retail title's response is overlapped 2048-sample windows followed by a schedule block starting 0xFFFFACE1, which is a NaN as a float, so NaNs reached the mix. The default is now the #77 mono convolver (`dsp/convolve.rs`), which reads that layout and skips the trailer. Every stream the game opens is mono with 1024-frame blocks. A last guard zeroes non-finite samples and clamps the output to ±4. `VICTORY_DSP_CONVOLVE=all` brings back the generic convolver, `=0` turns convolution off. **au2** (4 min sweep): stable at about 27 fps, 10 stream shapes computed, none silent. Confirmed by ear: the caller can be heard in phone calls (user, 2026-12-02).
- **Texture hash every 64th frame (tiadiff 6ea9c0f82, `VICTORY_TEXTURE_HASH_EVERY`, default stays 8):** on an RTX 5070 Ti it took the hash pass from 6.0 to 2.5 ms a frame. Here, same build, 7 min camera sweep, minutes 4–7: h8 27.2 / 27.4 / 27.5 / 27.6 fps, h64b 27.6 / 27.4 / 27.5 / 27.4. That's no gain, and frames over 50 ms were 5–7 per minute against 2–3, which is likely noise. The first h64 run (26.5–26.8 fps, 10–16 slow frames per minute) had a screenshot taken every 31 s through the whole run. That cost about 0.8 fps, so take screenshots only in a run that isn't being measured. The hash pass is not what slows our submitting thread.

### 2026-12-03 (night): null-descriptor copies, native FSR for frame generation

- **Null descriptors made once and copied (`VICTORY_NULL_COPY=1`, Keel62155/VIctoryUnified 5.0.2; now off by default):** their open-world count was 13,500 of 16,000 descriptors per frame as nulls, each a fresh `Create*View`. Here, 7 min camera sweep, minutes 4–7: nc1 (copies) 26.0 / 26.1 / 26.7 / 26.6 fps against nc0 27.6 / 27.7 / 27.9 / 28.0. A consistent 1.3 fps loss: on this AMD driver `CopyDescriptorsSimple` costs more than creating the null descriptor. Their `VICTORY_NOTE_SKIP` (lock-free slot bitsets) is already in our tree.
- **Frame generation without upscaling (a "native" FSR preset, render size equal to output): dropped.** Frame generation needs the depth and motion vectors the title hands its upscaler, which we only see when the PC FidelityFX serves it. Series S with SDK mode 0 (nf1), quality's mode at scale 1 (nf2) and at scale 0.99 (nf3) all crashed the title half a second after the upscaler context was made (crash report to backtrace.io, blocked). qf1 (Series S quality FSR + frame generation, the existing preset) still gets into the game on this build. The other way (catch depth and motion from the console upscaler's own call) is not tried.
- **qf1 numbers (Series S, PC FSR 4 quality + frame generation, 4 min):** about 138 frames prepared per 5 s, i.e. 27.6 rendered fps, the same as the FSR-off baseline (nc0 27.6–28.0). Frame generation roughly doubles what is shown. On Series S, quality is the same 1280x720 → 1080p the console's own FSR already does, so this preset is effectively "frame generation at no rendered cost" with the game's usual render size.

### 2026-12-03 (late night): PC-native memory (ReBAR placement), all switches on, and the black face

- **`VICTORY_PC_MEMORY=1` (new, off by default; ported from Keel62155/VIctoryUnified 5.0.2 `ownership.rs`, steps 2 and 2b):** title buffers made without unordered access (shaders cannot write them) get their one-sided copy in a `GPU_UPLOAD` (Resizable BAR) buffer instead of the PC's memory; one no title copy has filled yet goes there before a two-sided card copy is tried. `VICTORY_PC_MEMORY_BAR_MB` (2048), `VICTORY_PC_MEMORY_BAR_FIRST` (on). Title copies mark the 64 KiB blocks they write (`defer_copy`, `place.rs`); a line with the memory line counts placements and late copies into placed buffers (0.001 MB a frame). Series S, 7 min sweep, minutes 4-7: pm0 (off) 27.1 / 27.7 / 27.7 / 27.6, pm1 (on) 28.2 / 28.1 / 28.4 / 28.4: **+0.7 fps**, 1,832 buffers (117 MB) placed, slowest frame 698 -> 252 ms.
- **Every optional switch on (all1, Series S):** 29.6 / 29.1 / 29.3 / 29.5 (at the 30 cap). Series X (xb0 22.5-22.9, xall 23.7-23.9). But on Series X Jason's face turned black partway through (seen by the user in xall).
- **Bisect with OBS recordings (face crops every 15 s):** half A (TEXTURE_HASH_EVERY=64, SEND_CHANGED, WINDOWS_OWN, WINDOW_KB=1024) black from ~3:15; without the texture switch (bxo) black from 2:15; SEND_CHANGED alone (bxs3) clean; WINDOW_KB=1024 alone (bxk2) clean; **WINDOWS_OWN=1 alone (bxw2) black from ~2:45, and lit buildings go dark.** WINDOWS_OWN alone was also slower (20-21.7 fps last readings against 22.5); it stays out.
- All on without WINDOWS_OWN (xall2, Series X): 22.8 / 22.7 / 22.9 / 22.6, the same as xb0: the Series X gain went with WINDOWS_OWN (and its broken picture).
- Trial harness: `trial-amd.ps1` now taps Alt before taking the foreground (Windows refused it while another app had just shown something: `focus=False`, the run stuck at the title screen).

**Series X, no FSR, A-B-B-A (xa1–xa4), all switches on except WINDOWS_OWN** (PC_MEMORY, BAR 2048, WINDOWS_BAR 1024,
WINDOW_KB 1024, TEXTURE_HASH_EVERY 64, NULL_COPY, SEND_CHANGED, QUIET_WAITS, GROUP_NARROW), minutes 4–7:
base 21.51 / 21.76, all-on 22.67 / 22.91 → **+1.15 fps (+5%)**, stable in all four. Next: copy filter (cf1–cf4) on top.

**Copy filter (ported from ReZOnGithub/VIctory-lap 0388407a6, `VICTORY_COPY_FILTER=1`, opt-in)**, Series X all-on,
A-B-B-A cf1–cf4, minutes 4–7: off 23.10 / 22.54, on 23.10 / 22.93 → +0.2, within drift. It does leave out ~90% of
what it looks at (≈22 of 25 MB per log line, nothing left out wrongly), but the card is at 99% so the copy isn't
what holds the frame back here. Kept as a switch, off by default.

**Picture check, all on except WINDOWS_OWN (Series X, xrec3, OBS-recorded):** stable 7 min, face lit throughout, no
white or black screens apart from the loading screen. QUIET_WAITS / GROUP_NARROW are clean in this build.
(Harness note: a click from the screen-control tool keeps Windows from handing the game the foreground for a few
minutes afterwards; start OBS recording well before the run, or leave it recording across runs.)

**New defaults (play-amd.ps1, no-ray-tracing presets only):** the switches above. **F1 menu toggle:** launcher
option "In-game F1 menu" (menu-amd option 17) sets VICTORY_MENU=0; checked in-game (menu0: no menu even with
VICTORY_MENU_OPEN=1; menu1: the menu opens).

### 2026-12-03 morning: every launcher preset with the new defaults (m1–m6, 7-min camera sweeps, minutes 4–7, rendered fps)

| Preset | 2026-12-01 | Now | |
|---|---|---|---|
| 1 Series X, ray tracing | 8.7 | 8.2 / 8.6 | m1 6.4 was a bad run; repeats m1b, m1b2 |
| 2 Series S, ray tracing | 12.4 / 14.6 | 14.4 | within its usual spread |
| 3 Series X, no ray tracing | 19.3 | **23.3** | new switches |
| 4 Series S, no ray tracing | 22.5 | **27.9** | new switches |
| 5 Series X, FSR 4 performance + frame generation | 11.4 | **14.8** | new switches |
| 6 Series S, FSR 4 quality + frame generation | 23.1 | **27.3** | new switches |

All six stable for 7 minutes.

The new switches with ray tracing, A-B then B-A: Series X m1p 10.09, m1p2 7.93 against m1b 8.22, m1b2 8.58; Series S
m2p 13.48 against m2 14.38. No gain: ray tracing runs spread 6.4-10.1 fps on the same settings. Ray tracing presets left
as they were.

### 2026-12-04 14:26 GMT: the game's dropped list calls (discard, UAV clear)

- Discard: the game never calls the list's DiscardResource slot (no "not implemented" line for it in any run), so a missing discard is not behind long-play artifacts.
- The one list call that was dropped is slot 0x1a8, ClearUnorderedAccessViewUint (PC order: 0x1a8 Uint, 0x1b0 Float). The caller is the game's console FSR library (amd_fidelityfx_upscaler_xbox.dll +0x72f4); it passes four values by pointer as the fifth argument.
- Added: list.rs and list/thin.rs slots 53/54 forward these clears (State::clear_uav in draw.rs; HostHeap::clear_view_at in descriptor/host.rs); VICTORY_CLEAR_UAV=0 drops them as before. Textures only; buffer and depth views are counted and left.
- Trials uav1/uav2 (series-s, no RT, 5 min, logging on): stable, about 27 fps. Over the whole run the game asks for exactly one clear, at FSR startup, and it is of a buffer (left). So the call happens once and is not per frame; it cannot build up over long play. Not pushed.

### 2026-12-04 17:12 ET: play session crash at 6 min (same INVALID_CALL as the 83-minute one)

Played by hand from Play.cmd (diag build of 09:19, which includes VICTORY_CLEAR_UAV), Series S, ray tracing off, relay on,
PIPELINE_WAIT_MS=30, CARD_AWAKE=0, TEXTURE_LOOK_MS=100. Device removed at about 5 min 50 s: "host GPU device removed
after 9 submissions sent ahead (VICTORY_RELAY=1) of 104 lists; breadcrumbs []", DXGI_ERROR_INVALID_CALL (0x887A0001).
Same error as the 83-minute crash of 2026-12-03 (older build, before the UAV-clear change), so the change is not the only
suspect; the 63- and 15-minute sessions of 12-02/12-03 ended cleanly. The FSR4 ACO "falling back to NewBE" lines are in
the clean sessions too. Recorded with OBS (kept locally, crash near 4:10 in the video).

### 2026-12-04 17:48 ET: the debug layer's three errors fixed (dbg1)

A 15-minute play session under the debug layer (VICTORY_D3D12_DEBUG=1, no crash) logged three errors, hundreds a minute:
- 538 (44,078): a root SRV read a title buffer's card copy still in COPY_DEST. The in-place copies (host/place.rs
  place_copy, VICTORY_COPIES_IN_PLACE) left the destination promoted to COPY_DEST, and buffers decay only at the end of the
  whole ExecuteCommandLists, so lists behind it in the same submission read it in that state. Now the destination is
  turned back to COMMON behind each copy, and the same-buffer case goes COPY_SOURCE -> COPY_DEST first
  (VICTORY_COPY_DEST_BACK, on unless 0; upstream #350 did the same).
- 1419 (38,532): a translated compute root signature with SAMPLER_HEAP_DIRECTLY_INDEXED set while no sampler heap was
  bound (the title had set none). Now a one-slot sampler heap is bound in its place (VICTORY_FALLBACK_SAMPLERS, on
  unless 0; VICTORY_FALLBACK_HEAPS=1 still does views too).
- 646 (12,880): the ambient stand-in's depth table (static SRV range) held the image's UAV for the roles that don't read
  depth. That range is DESCRIPTORS_VOLATILE now.

dbg1 (6 min, Series S, relay, no RT, debug layer): 0 of each, only 35 ClearRenderTargetView clear-value warnings (820) and
5 creation-state warnings (1328). STABLE, 8 fps (debug layer). Not yet known whether the INVALID_CALL crash is gone: that
needs a normal play session. Not pushed.

### Play session with the dbg1 fixes (2026-12-04, not pushed)

Normal play launch with the user's saved settings (series-s, relay on, RT off) and the three debug-layer fixes, no debug layer. It ran from 12:57 to 14:37, about 1 h 40 min, and the user closed it. No device-removed or INVALID_CALL line appeared. The same settings crashed at about 6 min earlier the same day. One clean session isn't proof yet, because the crash also once took 83 min to show up, but this is the longest clean run with relay on so far.

### 2026-12-04 afternoon: looking for the user's glitches (recordings 12-57-31 and 15-22-26, not pushed)

- Trails: FSR history not rejected on moving cars. A stack of 4-5 checker-dithered copies of the player's truck trails behind it on every frame, not only generated ones, so frame generation is not the cause. The same stacks are in the pre-fix 12:14 session. At 1:01:48 a dark checkered sheet covers a third of the screen. Leads: per-object motion vectors (previous transforms), the jitter given to FSR (logged as 0 on the first dispatch), and the relay's frames ahead. Untested.
- Driving drops: the title bar shows 10 fps at 10,291 draws/frame with the card idle (647 MHz, 1 %): the submitting thread's per-draw cost (~10 us/draw). 21 fps at 5,149 draws is the card's own time (2,756 MHz, 154 W).
- Rainbow textures (user report, a dirt road near Jason's house, in the truck): not found in either recording by eye or by a hue-noise scan. In a 7-minute logged session, 203 textures picked by index changed after their upload with nothing telling us (161 of them in the first two minutes), each uploaded again when found. Any change we do not find would show stale or garbage texels, the first suspect for rainbow textures. The card never ran out of room in that session.
- Tree pop-in (user report, also affects missions): the forks' fixes are MahanYTT's fading-trees twin slots (ours already has the broader VICTORY_TWIN_EXACT), trustno1-coder's idle-list trim (tree flashing under memory pressure in their tree; ours has no trim_idle, so it is a lead only if the card fills up), and SandBar's cull floor (crashes, not pop-in).
- rc1 (2026-12-04 15:36, the user driving from the 12:40 save, 19 min, logging on, ended by me): new `VICTORY_RECHECK_EVERY=<frames>` (off unless set; draw.rs) keeps looking at textures picked by index after the last of RECHECK_FRAMES (4, 12, 40, 120, 400) instead of leaving them as uploaded. At 120 frames it found 15,001 silent changes in 19 min (~790/min) against 3,001 in 7.5 min (~400/min) without it. In the log's sample of one change in a thousand, 13 of 14 came 500-5,800 frames after the texture's upload. The schedule alone would have left all of those stale for the rest of the run. Stable, no crash. Not pushed; the user's view of pop-in and rainbow textures is pending.
- bc0 (6-min camera sweep, Series S, relay, no RT, 2026-12-04 16:01): the placed unordered texture views the log calls "not mirrored" are all block-compressed (BC1 71/72, BC7 98/99), 256-1024 square, and every one of them is made with address 0: all 16 words are [fmt, 4, 5768, 0, 0, 15, 0 ... 0, 3]. They look like templates whose memory the title gives later through its own descriptor records, not views with lost writes. The planned fix (a writable integer twin copied into the BC texture) needs that address first. Next: how renderer port 2 decodes such a record when the title fills one in. The extra log line (all words, at most 64 views) stays.

### 2026-12-04 night: texture-pool compaction (VICTORY_COMPACT_SPARSE), RT on

Ported the sparse-block compaction of Mehmet Can Özcan's fork (87ab23ea8) behind
`VICTORY_COMPACT_SPARSE=1` (off by default). It runs when the card is at 95 % of
its budget (`VICTORY_COMPACT_CARD_PCT`) or the PC is short of commit. The fork
waited for the card to go over budget, which this card never quite did.
`pool::block_of` and `pool::sparse_texture_blocks` cover the one texture pool.

A/B on Series S with relay and RT, 7 minutes each, from the same save (Jason's
house at night, standing still):

| run | compaction | textures let go by it | pool blocks / holding no texture | last memory line |
|---|---|---|---|---|
| cmp1 | on | 62 (13 MB) in 8 looks | 4,160 / 1,755 MB | 10,054 of 10,489 MB |
| cmp0 | off | none | 4,160 / 1,727 MB | 9,995 of 10,398 MB |

Both runs were stable, and neither showed black textures in the screenshots.
The fps difference (16.8 vs 14.8 average) is the camera, not the switch:
3,481 vs 5,962 draws in the 3-minute shots.

Result: compaction does almost nothing here. Only about 11 of 65 blocks are
under half full; the 1.7 GB of holes is spread thinly across nearly every
block, so no block empties. Standing still also does not bring on the black
textures the user saw over time while moving.

Lead for the black textures: the sweep lets idle textures go under card
pressure and they are made again at next use (cmp1: 124,466 let go, 53,118 made
again). RT raises the pressure, so more go and come back. A remake that comes
back empty would look black. That is the next thing to check.

### 2026-12-04 21:29-21:39 ET: ray tracing with the all-switches set, driven by the user (Series S, relay, logging on)

From the 2026-12-02 test save (truck behind Jason), the user driving into the dense areas.

- rtm1: all switches except WINDOWS_OWN, ReBAR sizes cut to 512 / 256 MB, `POOL_BLOCK_MB=16`, `COMPACT_SPARSE=1`.
  Device lost about 35 s in while loading: E_OUTOFMEMORY (0x8007000E) making a small-buffer block resident, then
  shared buffers and a command list, with the card at 3,252 of 11,474 MB and 20 GB of RAM free. PC_MEMORY had placed
  nothing yet. Suspect: the 16 MB blocks with ray tracing (not repeated yet; they ran stable with RT on 2026-11-30, vp1/vp2).
- rtm2: the same without the 16 MB blocks. In game, but the card was full 1.5 minutes after the world loaded
  (10,080 of 10,324 MB) and "textures picked by index: the card has no room for more; they wait". The user saw textures
  on the road act strangely while loading into dense areas. Buffer copies were 1,461 MB, against 861 in cmp1 without
  the ReBAR switches: PC_MEMORY and WINDOWS_BAR put about 600 MB more into the card with ray tracing.
- rtm3: ReBAR switches and TEXTURE_HASH_EVERY off (WINDOW_KB, NULL_COPY, SEND_CHANGED, QUIET_WAITS, GROUP_NARROW,
  COMPACT_SPARSE on). The card was full again at about 2 minutes (10,044 of 10,379): textures 3,904 MB of blocks of which 1,841
  hold no texture, buffers 1,139, ray-tracing arenas 1,553, targets 1,501. The user still saw the glitches.
  Compaction let 314 textures go (26 MB) and freed no blocks.

Takeaway: with ray tracing on Series S the card fills within two minutes whatever the switches. The largest piece
that can be won back is the 1.8-2.4 GB of empty space inside 64 MB texture blocks. The ReBAR switches make it worse
and stay off with ray tracing.
- rtb (plain ray tracing, only the user's saved settings): the same. Card full at about 2 minutes (10,012 of
  10,305 MB, 1,883 of 3,776 MB of texture blocks held by no texture, ray-tracing arenas 1,617), textures waiting
  for room, and the user saw the same glitches ("might have been glitchy even before all the settings"). So the
  glitches come from ray tracing filling the card, not from the switches.
- Why textures wait with 1.9 GB free in blocks: `room_at` says no room from 96 % of the budget whatever the blocks
  have free (made for an 8 GB card where the holes did not get used). New `VICTORY_ROOM_IN_BLOCKS=<MB>` (off unless
  set) gives the queue room while the blocks have that much free; to pair with `VICTORY_POOL_NO_GROW=1`. Built, not
  yet tried in game (the user restarted the PC).

### 2026-12-05 03:06 ET: texture blocks by size class (VICTORY_POOL_SIZE_CLASSES), RT on

Ported by hand from elaboratecl/VIctory-AMD-4K 2a4dce46 (the patch does not apply: our pool has no draining
list): `VICTORY_POOL_SIZE_CLASSES=1` (off by default) cuts textures of 1 MiB and more from blocks of their own and
the smaller ones from others; an empty block takes the class of its first piece, and a piece crosses classes only
when no new block can be had. The idea was that small textures left in a block keep the big ones' holes from
coming together. Unit test `size_classes_keep_small_pieces_out_of_large_blocks`.

A/B on Series S with relay and RT, 7-minute camera sweep each, from the cmp save (Jason's house at night),
`VICTORY_PIPELINE_WAIT_MS=30` in both, minutes 4-7:

| run | size classes | texture blocks | of which no texture holds | Afterburner fps (avg) | last window fps |
|---|---|---|---|---|---|
| sc1 | on | 3,968 MB | 1,222 MB | 13.9 | 14 10 15 13 15 15 15 15 |
| sc0 | off | 3,904 MB | 1,210 MB | 14.3 | 15 15 15 15 16 15 16 16 |

Both stable for 7 minutes; no piece ever crossed classes (blocks could always be made). Result: no gain. The holes
stay the same size, one more block is made, and fps is a little lower. Off by default, kept for driving tests where
the holes reach 1.8-2.4 GB.

Fork pass the same night: new remotes VGLALALA_ReVictory-RDNA3, Nesyth_ReVIctory-RT, danfq_VIctory-xmem-lab,
ChainedTears_Homecoming, MrLister17_FrameHarbor, elaboratecl_VIctory-AMD-4K (41 in all). Next candidate:
Nesyth 68eb1e10 (`VICTORY_DRAIN_ROOM`): a drain under 95 % of the budget counts the blocks' free room as given back,
so one pass does not let 35,000 textures go and grey the city; needs a hand port into the idle let-go in resource.rs.
Frame generation lead (not ported, FG is not the priority): the FidelityFX swap chain's frame-pacing tuning
(hybrid spin) is never configured here; AMD also asks for about 60 fps before frame generation and Anti-Lag off.

### 2026-12-05 05:05 ET: play build without the diagnostics feature (inconclusive)

ReZOnGithub/VIctory-lap 7746e316 measured 1-3 ms a frame less without `--features diagnostics` in heavy scenes
(38.2-38.7 against 39.1-40.8 ms at 5,500 draws; 42.1 against 44.7-46.4 at 8,000). Our play build
(`scripts\start-amd.ps1`) is built with it. Built the same profile without the feature into `target-nd`
(the tree builds as it is; the fps caption is not behind the feature) and ran it against the play build,
Series S, relay, RT, `VICTORY_PIPELINE_WAIT_MS=30`, 7-minute camera sweeps from the cmp save, minutes 4-7:

| run | build | fps (avg, low) | frame time | draws/frame at the end |
|---|---|---|---|---|
| nd1 | no diagnostics | 14.0 (3.7) | 114.3 ms | 9,278 |
| d1 | diagnostics (play build) | 15.2 (11.9) | 85.2 ms | 5,906 |
| sc0 (03:00) | diagnostics | 14.4 (12.3) | 88.2 ms | |

Both stable. Not comparable: the sweep in nd1 looked at a heavier view (9,278 against 5,906 draws) and had
hitches down to 3.7 fps, and with RT on Series S the card is at 99 % throughout, so a saving on the submitting
thread does not show in fps. Next: the same pair without RT, where the submitting thread is the limit, and a
held view rather than a sweep, as ReZ measured. Nothing changed in the play build.

Fork pass: new remote HioShan_VIctory-xmem-bazzite (42 in all). GPU upload heap research (d): nothing new; the
guides (Microsoft spec, GPUOpen, NVIDIA) say to put only CPU-written, GPU-read data there, keep it small because
it is card memory, and fall back to a plain upload heap. That matches the RT finding that the ReBAR switches
add about 600 MB to the card and stay off with RT.

### 2026-12-05 07:03 ET: no-diagnostics build again, without RT (no gain)

The follow-up to the 05:05 entry: the same two builds, Series S, relay, no RT, `VICTORY_PIPELINE_WAIT_MS=30`,
7-minute camera sweeps from the cmp save, minutes 4-7:

| run | build | fps (avg, low) | draws/frame | card power |
|---|---|---|---|---|
| nd2 | no diagnostics | 21.8 (18.0) | 7,969 | 156 W |
| d2 | diagnostics (play build) | 21.8 (18.8) | 8,628 | 160 W |

Both stable. No difference in fps, even with d2 drawing about 8 % more. ReZ's 1-3 ms is a few percent of
a 45 ms frame and does not show here; the play build keeps the feature (its logs are what the A/Bs read).
The card drew only 156-160 W of its 280 W at 2,763 MHz, so it is waiting, not full, even though Afterburner
shows 99 % usage. Fork pass: nothing relevant; four new ReVictory-RDNA3 copies with no commits of their own,
none added (42 remotes). Research (a): nothing new for us (descriptor updates as the translation layers'
main cost, recording on more threads, push constants for small per-draw data).

### 2026-12-05 11:06 ET: waiting slots keep their texture near the budget (VICTORY_KEEP_SHOWN_ANY_ROOM)

- Ported VIctory-xmem #503 (YaBulochka) behind `VICTORY_KEEP_SHOWN_ANY_ROOM=1`, off by default. With it on, a slot waiting for its new texture keeps showing the old one even when `room_lately()` is false, rather than flashing to the neutral gray texture. That is three sites in `descriptor/host.rs`.
- A/B: Series S, relay, RT on, `VICTORY_PIPELINE_WAIT_MS=30`, same start save, 7-minute camera sweeps, minutes 4-7:
  - ks1 (on): 12.7 fps, 150 W.
  - ks0 (off): 15.4 fps, 153 W.
  - Both runs were stable.
  - Slots that kept their old texture: ks1 144,557, ks0 222,987. The fewer slots kept with the switch on doesn't fit what the change is meant to do. The extra textures it holds alive near the budget likely push other textures out sooner.
- Result: an 18% loss in one A/B. The flicker was not checked by eye, since no unmeasured run was made. The switch stays off. Next is a visual check, and a variant that keeps the old texture only while the texture line is under a cap.
- Fork pass:
  - fixafail/VIctory-FixaFail-Fidelity is gone (repository not found) and was removed.
  - Added Slaktarn700/SlaktarnVI, Lciarallo/VIctory-xmem, LloydNicholson/VIctory-xmem, c0ldpiston/VIctory-xmem and staticman256/ReVIctory, for 46 remotes.
  - SlaktarnVI 02e34f94b, "long-session crash fixed, 1.5 GB less VRAM": the title's range allocator changed under its own lock, plus tight alignment with upload buffers reused (11.9 GB in use against 13.4 GB). This is a candidate for the next port.
  - artslay's OnceLock deadlock fix doesn't apply here, since we have no `exact_pool_on`.
  - elaboratecl Wave 32 is again a snapshot. Its idea is reusing RT-off shader caches to stop a 486-pipeline compile storm with hardware RT (p99 346 ms to 91 ms).
- Research (c): FSR 3.1.4 added opt-in hybrid spin-lock frame pacing for the frame generation swap chain. Our `fsr_fg.rs` doesn't set it, which matches the earlier note.

### 2026-12-05 13:12 ET: ray tracing, building the structures every Nth frame (VICTORY_BVH_BUILD_EVERY) and 32-lane waves (VICTORY_WAVE32_RELAX)

All runs: Series S, relay, RT on, `VICTORY_PIPELINE_WAIT_MS=30`, the same start save, 7-minute camera sweeps, minutes 4-7, all stable.

- **Where RT's card time goes.**
  - `VICTORY_GPU_TIMING=1`: the title's lists take 70.6 ms a frame on the card with RT (tr1), against 54.4 ms without (tr0).
  - `VICTORY_CARD_TIMES=1` (be1 against be2): the title's compute time is 25.5 ms a frame with the builder every frame, and 18.4 ms with it every 2nd frame. The structure builder's 341 dispatches a frame are about 14 ms of card time.
- **New `VICTORY_BVH_BUILD_EVERY=<n>`** (`pipeline.rs` `build_this_frame`, off = 1). The structure builder runs in one frame of every n, all stages or none, the same way `builder_rests` already skips a frame. The walkers then read the last built structures. `ambient::on` now asks `builder_built()`, so the RT-off stand-in doesn't switch on and off with it.

| run | builder | fps (min 4-7) | W |
|---|---|---|---|
| bc1 | every frame | 13.7 | 149 |
| bc2 | every 2nd | **16.1** (+17%) | 147 |
| bc4 | every 4th | **19.7** (+43%) | 152 |
| wr0 (later baseline) | every frame | 13.3 | 148 |

- **Picture, from unmeasured runs** (screenshots in `screenshots\bvh-every`):
  - Every 4th frame (bp4): dark specks on the character's forearm and face in the porch close-up. This fits shadow rays meeting a body pose up to 3 frames old.
  - Every 2nd frame (bq2): the same close-up looks like the baseline (bq1); the specks match the baseline's arm hair.
  - Wide shots of the house look the same in all of them.
  - Every 2nd frame is the setting to try in play.
- **New `VICTORY_WAVE32_RELAX=1` or `=<hash>,...`** (`emit::wave32_relax`, keyed in the shader cache; after NootNoot1234/ReVictory-RDNA2's RDNA 2 wave policy). Console wave64 compute programs whose cross-lane code stays within 32-lane halves are made as host waves of 32 on the 6700 XT too, as on NVIDIA, which is the exact case only.
  - Result: wr1 14.3 fps against wr0 13.3. The warm-up run (wrw, every shader translated anew) was 13.0. Today's RT baselines spread 13.3-15.4, so this isn't shown to help. It stays off.
- Fork pass:
  - Added NootNoot1234/ReVictory-RDNA2 and Xbygone/victory-bygone (48 remotes).
  - Cloned GrandBigC/BigC (an RDNA2 patch set) to `github\GrandBigC_BigC`.
  - ReZOnGithub/VIctory-lap c22c6e674 "Steady frames" (`VICTORY_STEADY`) evens out frame times (half the frames within 1.7 ms of the one before, against 5.3) at the same mean. It is a candidate port for stutter.
- In game, F1 (run f, Series S, ray tracing): the RT STRUCTURE UPDATES line under Lighting, changed to every frame,
  every 4th and back to every 2nd; each change reached the layer at once ("the ray-tracing structure builder's rate
  changed from the F1 menu" in the log). `play-amd.ps1` now sets every 2nd frame with ray tracing; the line is in
  `scripts\graphics-settings.txt`, so `Launcher.cmd`'s graphics screen and the VIctory Launcher show it too.

## 2026-12-05 16:45 ET: the bright night with GROUP_SKIP found and fixed; GROUP_SKIP pays with ray tracing

- Picture runs, one switch group each (Series S RT, builder every 2nd frame): the barrier group
  (QUIET_WAITS + GROUP_NARROW + GROUP_SKIP, cp2) gave a bright dusk and a washed, banded character
  where the scene is night; the upload group (cp1) and the copy group (cp3) were clean. One switch
  each: QUIET_WAITS (gq) and GROUP_NARROW (gn) clean, GROUP_SKIP (gs) bright.
- Census of the groups GROUP_SKIP leaves the wait out of (`VICTORY_GROUP_CENSUS=skipped`, new): most
  go from a read to a write (compute SRV -> UAV 21 a frame, indirect -> UAV 15). The next pass then
  stores over what the last still reads. Treating "no access before" as a write (`VICTORY_GROUP_SKIP_NONE=1`,
  gsn) did not help.
- Fix: `VICTORY_GROUP_SKIP_WAR`: a barrier whose access after writes keeps the wait; on global and
  buffer barriers by default (textures wait in their own transitions), `=1` every kind, `=0` the old
  skip. Waits left out: 41 a frame (was 79; `=1`: 13). Picture right (gwb, gwa).
- Measured, minutes 4-7, 7-minute runs, A B B A order:

  | run | settings | fps |
  |---|---|---|
  | wb0 / wb02 | baseline | 15.47 / 14.38 |
  | ws / ws2 | GROUP_SKIP (fixed) | 21.06 / 19.68 |
  | wc / wc2 | cp3 copy group | 15.05 / 20.80 |
  | wsc / wsc2 | both | 19.70 / 17.04 |

  GROUP_SKIP alone: about +37 pct, both runs over both baselines. The copy group is noise-sized and
  does not add to GROUP_SKIP. All runs stable.
- Rechecked (17:30-18:05 ET): defaults with GROUP_SKIP 12.03 (dft) and 17.26 (dft2), set by hand 16.55 (ws3)
  and 17.78 (ws4), GROUP_SKIP=0 21.55 (wb03). Over all runs: on 17.4 (six), off 17.1 (three). The +37 pct was
  noise: minutes 4-7 land on scenes of about 6,000 or about 11,000 draws a frame from run to run. The picture
  fix holds; the speed is not proven. Left on by default at the user's choice; needs a steadier measure
  (same frames, card time per draw count) before any speed claim.
- Fork pass: 48 remotes, none gone; ZMD-RV added (49; one squashed import, nothing to pick).
  Research (upload heaps / ReBAR): GPUOpen's write-pattern guidance only, nothing to port.

## 2026-12-05 17:30 ET: fork pass

- 49 remotes fetched, none gone. Added alcatel908-ship-it/victory-amd-4kmay (AMD, own HWRT/barrier waves),
  erkexzcx/VIctory-xmem (pool alignment, page-binding timeline), giritsu/VIctory-xmem (baked texture and
  LateView sync fixes): 52.
- borntofrag34 08d1edddc `VICTORY_UNCLAMPED` (no clamp passes, the title's records read in place; -0.66 ms on
  their card): does not apply here, and by its own notes is not for Windows (the argument buffer's state) and gives
  up the bound that keeps an oversized record from resetting the driver. Not ported.
- Other leads noted: ReZ b77ef11d6 (render-target room given up once the world is drawn, windows up to 2 GB),
  staticman256 d772beec8 `VICTORY_TABLE_WRITES` (a buffer view made at once when written into a read table slot:
  long-play artifacts), elaboratecl 54cdce958 (texture residency page fault), Nesyth's hardware RT now default.
- Research (a) per-call cost: only the known advice (contiguous ranges, stable offsets, root CBVs, dirty-only
  table sets); nothing new to try.

### 2026-12-05 20:01 ET: benchmark route fixed, first loading tests on it

- The route port (upstream 24abbb25c) froze the player before moving them, so the move did nothing and the route
  stopped after 60 s waiting for ground that never loaded (rc1). Now moved first, then frozen, and moved back over
  the start each frame while the ground loads: it loaded in 8 s (rtp2) and the flight ran. Pushed (757322d).
- The "a texture already on the card is brought up to date although the card has no room" lines are not
  refusals: they log every 500th refresh of a texture already made. New textures wait in `room()` at 96 % of the
  budget (11,121 MB here with ray tracing).
- `VICTORY_TARGETS_ROOM_GIVE_UP=1` (new, off; the 1,536 MB render-target hold-back cut to 128 MB 10 s into the
  world, after ReZ b77ef11d6), A-B-B-A on the route, minutes 4-7: off 17.31 / 17.45, on 16.71 / 17.86. No change,
  and the late textures stayed. Not the cause; left off.
- Next: `VICTORY_ROOM_IN_BLOCKS=256` + `VICTORY_POOL_NO_GROW=1` (built 12-04, never tried in game).

### 2026-12-05 21:00 ET fork pass (nothing ported)

- Watch list 52 -> 54: added CrumbleCode/VIctory-xmem-Nvidia (inline ray queries against a host structure;
  `VICTORY_CARD_GUARD`, a streaming-budget report) and tommiehansen/VIctory-xmem (shader/pipeline perf).
- Tim-van-Oudheusden 256050408 lowers the route's holding height in steps when the start's ground will not load;
  our move-then-freeze fix already loads it in 8 s, so not ported.
- CrumbleCode 0287038bd: texture blocks are never given back because 36-223 MB of them is held by copies that
  descriptor slots still show. That fits what we saw (about 1.9 GB of free space inside blocks); our
  `VICTORY_ROOM_IN_BLOCKS` reuses that space instead of giving it back.
- Research (a): we already set residency priorities (host.rs); Microsoft/NVIDIA advise staying under the
  QueryVideoMemoryInfo budget yourself, and Dawn caps its own use at 95 %, close to our 96 % line.
- Research list rewritten for the new focus (textures arriving late on the route, measuring with recordings).

### 2026-12-05 21:10 ET: VICTORY_ROOM_IN_BLOCKS + POOL_NO_GROW on the route, and OBS recordings

- A-B-B-A, minutes 4-7: off 15.85 / 17.04, on 18.27 / 15.71 (noise). With the pair on, the card never reached
  "no room" (0 lines against 67,500), at the same card use (10,879 vs 10,861 MB of 11,122).
- OBS recordings (scratchpad obs-rec.ps1 + vidscan.py: new frames in a 60 fps capture give shown frame times;
  dark share with window borders and letterbox rows left out). One each so far:
  vo1 (off) 13.0 shown fps, gaps >200 ms 57, >500 ms 2, max 1.0 s, dark 4.4 %;
  vr1 (on) 13.6 shown fps, gaps >200 ms 69, >500 ms 17, max 2.0 s (a 4.5 fps stretch at 2 min), dark 4.7 %.
  More long hitches with the pair on in this one run; needs the vr2/vo2 runs before a call. Route position at a
  given second differs between runs (the start waits on loading), so compare by place, not time.
- vo1 at 200 s: a building front under a rooftop pool solid black while its balconies are lit: a texture hole
  to look for again. vr1 at 200 s: a faint outline trailing the flying car (ghosting).
- Paused at the user's request (needs the PC).
- (21:40 ET, from the logs, no runs) The texture backlog on the route (scratchpad qstat.sh; averages from minute
  2): slots due off 9,536 / 7,254 / 7,806 (vo1, ra1, ra2), on 5,236 / 4,473 / 5,793 (vr1, rb1x, rb2x): about 35 %
  fewer with ROOM_IN_BLOCKS + POOL_NO_GROW. The oldest due stay 950-1,550 frames (over a minute) either way;
  about 7,000 more wait for their memory to be mapped. Uploads run at 1,200-1,500 a second.
- What holds the rest: once the world is settled the pass gets `stage_span` = 6 ms + 1 ms per 1,024 due past
  4,096 (at most 40), so about 6-10 ms a frame here; the byte budget (192 MB a frame, x3 with a backlog) is not
  reached (about 19 MB a frame). Next to try: `VICTORY_TEXTURE_STAGE_MS=10` (30 ms a frame while 1,024+ are due) with the pair on (A-B-B-A, backlog
  and fps).
- vr1's 2.0 s freeze (01:57:32): the card had nothing queued for 1,877 ms "while the title had not submitted":
  the game's own thread stalled, not the card or our submitting thread.

### 2026-12-05 21:30 ET: wide search of VIctory repos on GitHub and GitLab, two ports built (no runs: the user is on the PC)

Searched GitHub (20 queries, forks included, pushed in the last 5 days): 1,574 repos, 1,208 named like the
project, 1,020 with `crates/victory-gpu`, 120 with commits of their own in the last 5 days. GitLab (8 queries):
28 active projects, 3 with work of their own (BoyfriendOfMandy/victory-linux-nvidia, Xbygone/victory-bygone,
Boil0556/VIctory-Neo). 44 added to a local folder (98 remotes) and fetched 5 days deep.

Ported (both off by default, built, unit tests pass; not run in game yet):
- `VICTORY_PATCH_SSE4A=1` (bymsec/victory-rx580 d0468f787, from ToLIManl/VIctory-Hydra 8321f5f): the console's
  SSE4a `extrq` / `insertq` (immediate forms) are replaced at their first fault by a jump to the same operation in
  SSE2, as `clzero` and the waits already are. Why: on this Intel CPU they fault and are emulated every time, 500
  to 2,900 a second on the route (vr1), most at a few places. Also its `clzero` on a guarded page through a plain
  store. Added here: a fault at a place another thread replaced meanwhile (the bytes now a jump into our stubs)
  resumes there instead of crashing (the race borntofrag34 19bedcf35 fixes with a table); counted on the
  per-second line ("faults resumed at a replaced place").
- `VICTORY_WRITE_SITES=auto` (borntofrag34/VIctory-AMD-Linux 227951ca1): the retail build's two stores of its
  "drawn this frame" flags (image offsets 0x4e9d2ae, 0x4e9d821) look first, no file. borntofrag34 measured guard
  faults 310 -> 145 a frame and -1.73 ms a frame in town. Only for build b99f876b74d4a77f; a place that is not
  such a write is left alone anyway.
- Test ready: scratchpad route-cpu.ps1, A-B-B-A on the route with the room pair on in all four (ca1, cb1, cb2,
  ca2). With ray tracing the card is 99 % busy, so expect hitches and the slowest frames to gain more than the
  mean.

Looked at and not taken:
- Narrow barriers (trustno1-coder VIctory-NVIDIA #799, in borntofrag34 528771a42): +0.06 +- 0.25 ms on their
  AMD card (neutral), held off there; its group part overlaps our RT BARRIER SKIP.
- Builder library stubbed (PR #418, giangero1 467bbf63ab): only while the title's builder programs are off; ours
  run with ray tracing.
- Texture pass time (RileyWen 16de3e373: 8 ms, 12 ms with 2,048+ due): the same idea as our `stage_span`;
  `VICTORY_TEXTURE_STAGE_MS=10` (route-stage.ps1) tests the direction.
- libdeflate for DirectStorage zlib (borntofrag34 fd6c77cac, RileyWen, Tim): we use zlib-rs (zlib-ng's port),
  already fast; first see whether DirectStorage is busy at all (its 5 s line is at debug level).
- DirectStorage order and lock changes (borntofrag34 15e9d43d7): measured neutral there.
- Hardware RT: upstream now has an F1 RAY TRACING row (off / software / hardware), SandBar's card inputs, refits
  off by default, and Nesyth turned it on by default on 12-05 (efb37f95e). Our 11-29 branch was slower (Series X
  8.4 fps). Worth a fresh A/B from upstream's current code; a large port.
- Worth a later look: VICTORY_PRESENT_RELEASE=2 (borntofrag34 cd2c9b892: slowest tenth of frames +1.5 fps,
  median -0.3), VICTORY_CONSTANTS_ONCE and VICTORY_PARTS_ONE_CALL (-0.13 / -0.24 ms there), artslay's PSO
  priority for compiles a draw waits on.
- vr1's 2 s freeze: no shader was translated or pipeline made in the seconds around it (they came after), so it
  was not a compile.

### 2026-12-05 03:50 ET: fork pass, rechecks-last port (built, not run)
- Forks with news: MahanYTT 4b1b04ef (fresh street mips before rechecks), borntofrag34 d0191113 (VICTORY_UNCLAMPED
  +1.7 fps on Linux; its own notes say it relies on a resource-state shortcut vkd3d ignores, "not for Windows", and
  drops the bound on indirect records, so a bad record hangs the driver: not taken), ChainedTears (scalar spilling
  measured 28% slower on Strix), ReZOnGithub host RT, ReTerryDavis recomp waves. No new forks qualified
  (danxoco/victory-sweep is a sweep script, no GPU crate).
- Found in our queue: slots uploaded whole and waiting for a fingerprint recheck get looks=1, so they land in the
  "looked at before" bucket that is served FIRST each pass, and the queue line's "waiting for their memory" counts
  them. So the ~7,000 "waiting on DirectStorage" on the route are partly rechecks; the next run's line splits them.
- `VICTORY_QUEUE_RECHECKS_LAST=1` (new, off): rechecks after retries and fresh slots, at least 1/16 of the pass kept
  for them. Queue line now adds "N waiting for a second look after a whole upload (M due)". Unit test plus 43 queue
  tests pass; diag build done. Risk to watch: a texture the title fills after writing its view stays stale longer.
- Research (a): nothing published on new-before-revalidation ordering; D3D12 guidance is classify/budget/stream
  with QueryVideoMemoryInfo and SetResidencyPriority, sampler-feedback MinMip for what to load next.

### 2026-12-06 05:52 ET: fork pass, water-blocks fix ported (built, not run)
- Ported LloydNicholson/VIctory-xmem ebd0a2df4e (from larp, after Darner first_thread_init): four water
  volumetrics programs seed LDS from thread 0 only, so dry thread-0 groups next to boat hulls / at the horizon
  wrote black 16x16 blocks on the water. code_patch.rs replaces those v_cmpx with s_nop by code hash, always on.
  native.rs hunk done by hand (ours is `pub fn`). 3 tests pass, diag build done. The shader cache rebuilds once,
  so the first run after this has compile hitches: don't measure it.
- Not taken now: borntofrag34 3108733 slot runs (512 dynamic descriptor slots per thread, no heap lock; heap lock
  was 3/4 of their list threads' lock waits). Needs take_shard/clear_range our allocator lacks; their +2-4 fps came
  with a Wine-only clock fix. Worth a later look for the submitting thread. GUARD_HOT_MS: we already have
  VICTORY_GUARD_HOT=<ms>. DEATHGUYJ c3d61b7 / lobomfz 24abbb25c: route revision (downtown waits at its corner,
  first 30 s left out, route_status). Would change our figures mid-series, so only between test series.
- No new forks qualified. Research (b): no published accuracy comparison of 60 fps capture vs PresentMon;
  capture matches PresentMon's MsBetweenDisplayChange (display side), not MsBetweenPresents, and at 60 Hz one
  refresh can hold several frames, so our vidscan gaps read hitches well but under-read short frames.

### 2026-12-06 07:45 ET: CPU ports measured, fork pass
- CPU ports A-B-B-A (Series S + RT, downtown route, room pair on, min 4-7): ca1 15.23, cb1 15.62, cb2 15.09,
  ca2 15.60 -> A 15.42 vs B 15.36 fps: neutral. Both work in the game (extrq/insertq faults 0 a second, 16 places
  replaced, 0 faults resumed at a replaced place; write sites places=2). The card is the limit with RT, as
  expected. Texture backlog unchanged (uploads ~1,740 a second either way). No crashes. Kept off.
- Warm-up log with the new counter: of the ~5,000-11,600 "waiting for their memory", all but ~50 are rechecks of
  textures already uploaded whole, and only 0-319 of them are due at once. So nothing much waits on DirectStorage;
  the backlog is 10,000-17,000 fresh slots due at once: the pass's throughput is the limit.
- Forks: borntofrag34 took VICTORY_UNCLAMPED back out (stray shadows flash at the boat), good that we skipped it.
  DEATHGUYJ 5520d66 range lock (+4.7% downtown on a 3080): the remap lock is held while the title maps pages
  (42% of its mapping thread), and our texback/land readers wait on all of title memory. We have only the global
  title_memory_reading lock, no range-lock base: a bigger port, worth doing. ChainedTears VICTORY_ALIAS_CAST
  (+9%: R32_UINT written textures cast to R9G9B9E5 views, no alias copy): on Windows needs relaxed casting
  (OPTIONS12 RelaxedFormatCastingSupported, Agility 1.7+) and the spec bars float/non-float casts, so unclear on
  D3D12; check our card's caps and count our alias copies first. CrumbleCode VICTORY_LAZY_HOST_LISTS /
  ALLOCATOR_TRIM / EARLY_PIPELINES, VGLALALA "pipelines drawn before kept made at start" (hitches): later.
  No new forks qualified.

### 2026-12-06 08:50 ET: texture time and rechecks-last measured, recording
- Same setup (Series S + RT, downtown, room pair on, min 4-7, A-B-B-A):
  - `VICTORY_TEXTURE_STAGE_MS=10`: sa1 15.79, sb1 17.12, sb2 15.66, sa2 15.54 -> A 15.67 vs B 16.39 fps. Textures
    due 9,178/7,909 -> 1,279/1,211 (-85%), uploads ~1,705 -> ~1,895 a second. The oldest due stays ~900-1,300
    frames (a few slots still wait long). WINNER: now in play-amd.ps1.
  - `VICTORY_QUEUE_RECHECKS_LAST=1`: ka1 16.56, kb1 15.14, kb2 14.62, ka2 16.53 -> A 16.55 vs B 14.88, due
    ~8,030 -> ~9,760. Worse: kept off (few rechecks are due at once, so it only reorders and costs).
  - ka2 (baseline) hit one 0xc0000005 in the title (image+0x4e9b54a, read of -1) at the very end, after its last
    fps line; no other run of the 13 did. Watch for it.
- Recording vk1 (rechecks-last on, unmeasured): 14.2 shown fps, no gap over 500 ms, 16 over 200 ms; dark share
  mean 0.7%. Worst frame at 122 s is the shaded side of a glass tower beside the route car, rendered (no holes);
  the 0.70 frame is the game closing. Water fix not on screen on this route.

### 2026-12-06 09:47 ET: fork pass, window-first ported (built, not run), research list moved
- Ported DEATHGUYJ/NVictory 3bed3f90 by hand: a buffer/constant view's window of title memory (shadow::find,
  which can make host buffers) is found before the slot's lock in mirror_inner, so other threads mirroring the
  slot don't queue behind it. They measured 71% of the lock's held time there, lock waits 6-15% -> 0.1-0.4%,
  +10.3% downtown (3080, Windows). Ours: same spot after our quick-mirror check; window_ask uses our
  buffer_extent plus constant views. `VICTORY_WINDOW_FIRST=1`, off here until measured. 59 descriptor tests
  pass; diag build done.
- Forks: borntofrag34 put VICTORY_UNCLAMPED back on (the boat artefacts were FSR quality, not the clamps); CrumbleCode
  VICTORY_HOST_RT / HOST_RT_SITES (host-built BLAS/TLAS, first runs); Tim-van-Oudheusden/lobomfz RT barrier merging +
  BVH residency (RADV); ReVIctory soft-page guards, texture stand-ins, dstorage staging bump.
- Watch list +1: BenjaminCowling/GTA6-Engine (RX 6700 XT profiles, Windows launcher, patched victory-gpu; claims
  ReVIctory Series X 1080p 17-30 fps on this card: worth comparing).
- Research list rewritten (texture tail, lock contention, measuring, cheaper RT, HW RT). Research (b): WPA's
  ready-thread stacks and summed ready/wait times show lock contention on Windows; or count waits in-process.

**Cron pass 2026-12-06 07:00 EST: per-range mapping locks ported (`VICTORY_MAPPING_RANGES=1`, opt-in, not run)**
- From SovietBearz0r a160a21 (rgroenewoudt/ReVIctory): reads of title memory in place and changes of its mapping
  hold only the bytes they touch (a span journal) instead of one lock over all title memory. Source measured texture
  refreshes waiting 203 ms of an 801 ms frame with the one lock, 0 ms of 486 ms with ranges. Same idea as the
  DEATHGUYJ range lock 5520d66 lead. watch.rs/draw.rs applied as is; lib.rs, texture.rs (refresh holds
  `[start, start+size)`) and xmem.rs (four remap sites + `reach`) by hand. Default changed to off (`=1` only).
  Tests in watch_range_tests.rs, 6 pass with the switch set; xmem tests 17 pass; diag build done.
- Copy filter (e383104, skip unchanged 256-byte blocks): we already have it (`VICTORY_COPY_FILTER`, opt-in).
- Fork pass: borntofrag34 the title's own detail settings (LOD_SCALE 0.35 + SHADOW_CASCADES 2 + more: 58 -> 64 fps
  on their car park; lowers detail, so not for our picture-first preset); ChainedTears VICTORY_TWIN_READ_ONLY;
  artslay fast hashers for host-list twins/shadow flight keys, no per-call list recording locks; Nextena RDNA
  vendor-order fix.
- Watch list +2: rgroenewoudt/ReVIctory (range locks, copy filter, x86-64-v3), extremista13/extreme (RX 7600 measures).
- Research (c), runs needed: today's baselines spread sd 0.55 fps (15.2-16.6) across the day, but only ~0.2 within one
  A-B-B-A series; B arms spread more (sb 17.1/15.7). At sd 0.55, 2 runs/arm show only ~1.5 fps (10%) at 95%/80%
  power, 4 runs ~1.1, 8 runs ~0.8; A-B-B-A within one series is what makes 2 runs usable. Next tests: 3 runs/arm
  (A-B-B-A-A-B) when the expected gain is under 5%. Sources: GamersNexus bench theory, PC Gamer on minimum fps.

**Cron pass 2026-12-06 09:00 EST: fork pass, no port**
- Fork pass, 101 remotes, none gone: artslay AMD descriptor-heap index scalarizing (`Scalarize uniform descriptor-heap
  indices on AMD`, picked from the active adapter) and descriptor slot marking hooks on the title's descriptor
  stores; tommiehansen HW RT remap/TLAS qualification, lazy stream index with a two-frame drain, nested recording
  locks removed; ReVIctory killflash4 (copy taken again when the title gives memory out anew). Nothing applied as is.
- Watch list: 9 new search hits, none with commits of its own in 2 days (khangFG/victory-vega README only).
- Research (d), cheaper RT on RDNA2: in our layer the traversal (stack, instances, culling) is the title's own
  console code; we only lower `image_bvh_intersect_ray` (bvh.rs / emit/intersect.rs). So the LDS short-stack and
  wave32 tips (RADV's 16-entry LDS stack, <1% backtracking; AMD Hybrid Shadows wave32 8x4 tiles) are already in the
  title's code or out of our reach. Our levers: the cost of the lowered node test itself, and the HW RT path (e).

**2026-12-06 10:10 EST: benchmark route no longer gives up when the corner's ground is slow**
- lw1 (window-first, first lock series) stopped at "the ground at the corner did not load in 60 s": the player was
  left frozen 300 m up, then fell onto the airport. 8 of ~35 route logs show the same stop (bxa, fk1, fk2, fk4,
  razda1, rc1, run104, lw1). Now (bench_route.rs): held at 300 m for 20 s, then dropped from 80 m onto the corner
  (invincible), probing each frame; once found, or once the player has stood still 30 frames (its own height - 1 m),
  the car is made as before. Gives up only after 180 s. The series was stopped, the live save restored (v134 v283 v9)
  and the whole series started again from w0.

**Cron pass 2026-12-06 11:00 EST (lock series running, no build)**
- Route fix holds so far: w0, la1, lw1, lr1 ... all reached "start" and lap 1; series at la2.
- Fork pass, 101 remotes, none gone: tommiehansen "filter already served material generations within bounded texture
  queue visits" and "avoid repeated material stamp scans" (texture queue, research a), "bounded backlog catch-up only at
  slower present intervals"; SovietBearz0r (via cyber-punk/ReVIctory-punk 087d7d96d9) VICTORY_HEAP_FIRST_LANE: heap
  indices read once per wave on AMD, after larp-amd, against RDNA 2 device loss in divergent pixel code. We see no
  device loss here, so kept as a lead only (port if a device-removed shows up).
- Watch list +1: cyber-punk/ReVIctory-punk (merges SovietBearz0r's AMD fixes). Slaktarn700/SlaktarnVI was already on it
  (BottyIvan's copy has no commits of its own).
- Research (e), HW RT on RDNA2: no published inline RayQuery vs compute traversal numbers for RX 6000; AMD's
  hardware-vs-DXR-fallback figure (13.8x) is against Microsoft's fallback layer, not against a title's own traversal with
  a lowered node test like ours, so it says little about HW RT gains here. Needs an in-tree A/B once a fork's host RT
  path is stable.

**2026-12-06 11:30 EST: lock fixes in game, 3 runs each (Series S + RT, downtown, room pair + STAGE_MS=10, minutes 4-7)**
- Order la1 lw1 lr1 lr2 lw2 la2 la3 lw3 lr3 (after w0). Baseline 17.29 18.73 15.26 (mean 17.09, median 17.29);
  window-first (`VICTORY_WINDOW_FIRST=1`) 16.66 17.19 19.24 (17.70, median 17.19); range locks
  (`VICTORY_MAPPING_RANGES=1`) 18.45 17.68 16.84 (17.66, median 17.68). Means +3.5% / +3.3%, medians -0.6% / +2.3%:
  inside the ~1.3 fps three runs per arm can show. Textures due 979-1,281, oldest 926-1,266 frames, uploads
  1,541-1,767/s alike in all three. No crashes. Verdict: no measurable gain here; both stay off.
- Route: every run started; the new drop fallback ran once (lw3) and the run went on normally.
- Recording vlk (both on, unmeasured): 15.0 shown fps, no gaps over 500 ms, 21 over 200 ms. Dark share 4.2% (vk1 0.7%)
  is the camera inside the car (seat backs, roof) and the last frame after the game closed; no black holes or
  missing geometry seen.

**Cron pass 2026-12-06 12:55 EST (RT mix series running)**
- Series so far (minutes 4-7): baseline ra1 17.64, ra2 17.06; every 4th build re1 17.92, re2 20.69; mix (every 4th +
  window-first + range locks + WAVE32_RELAX) rm1 21.45, rm2 19.92; RT_POOL_LOW rp1 17.75, rp2 16.56. Third runs to come.
- New, not built yet (series running): `VICTORY_RT_SKIN_WITH_BUILD=1` (pipeline.rs `skips_rt_skin`): the title's
  ray-tracing-only skinning passes (`CSComputeSkinning*`, they pose every animated mesh for the builder) also sit out
  the frames VICTORY_BVH_BUILD_EVERY leaves the builder out of. The draw.rs once-line for skipped skinning still says
  "ray tracing off".
- Fork pass, 102 remotes: cyber-punk/ReVIctory-punk gone (Repository not found), removed. tommiehansen box-test
  lowering: sparse-hit sort bypass (VICTORY_BVH_SPARSE_HIT_SORT), skipping absent nodes / empty payload groups, and
  reusing a wide node's page slot instead of a second directory lookup. Their intersect.rs has diverged (node_skip,
  wide nodes); ours sorts with 5 branch-free compare-swaps and VICTORY_BVH_HALF (the same page idea) showed no gain,
  so not ported. artslay: RDNA2 heap fix probed through D3D12 OPTIONS22. MahanYTT range lock wake-up race fix.
- Watch list: 3 new hits, all carrying only upstream commits.
- Research (a), amortising the build: the usual split is static BLAS built once, skinned meshes refit each frame,
  TLAS rebuilt each frame (NVIDIA RT best practices: only dynamic objects updated, TLAS rebuilt, about 2 ms budget;
  Unreal: dynamic geometry only where rays hit). Our builder's stages run all or none over the whole scene, so a
  per-object split is not reachable from its dispatches; skipping the RT skinning with the build is the part we can do.

**2026-12-06 13:50 EST: RT mix series done (Series S + RT, downtown, room pair + STAGE_MS=10, minutes 4-7, 3 runs/arm)**

| arm | runs | mean |
|---|---|---|
| baseline (builder every 2nd) | 17.64 17.06 17.76 | 17.49 |
| builder every 4th | 17.92 20.69 20.88 | **19.83** (+13%) |
| mix: every 4th + window-first + range locks + WAVE32_RELAX | 21.45 19.92 19.13 | **20.17** (+15%) |
| RT_POOL_LOW=1 | 17.75 16.56 16.66 | 16.99 (-3%) |

- Every 4th is the win; the rest of the mix adds ~2% on top, inside the noise. RT_POOL_LOW: no.
- Recording vrm (the mix, unmeasured): 15.5 shown fps; the 4.2 s gap is in the first minute (loading, before the
  route). Picture: wide shots clean, but at 162.7 s a close shadowed tower wall shows a coarse crosshatch/dither
  over the whole face (vrm-frames\dark-0162.7s); vk1 (every 2nd) at a similar close tower is clean. Not yet known
  whether every 4th, WAVE32_RELAX or the locks cause it: next series records every 4th alone (vre) and the mix
  without WAVE32_RELAX (vrx).
- Next series (started 13:50): every 4th (se), + VICTORY_RT_SKIN_WITH_BUILD=1 (ss, built), + window-first + range
  locks (sx), every 8th + skin-with-build (sh); 3 runs each; recordings vre and vrx after.

### 2026-12-06 15:40: skin series (Series S + RT, downtown, room pair + STAGE_MS=10), minutes 4-7

| Arm | Runs | Mean |
|---|---|---|
| every 4th (se) | 20.19, 19.31, 19.88 | 19.79 |
| every 4th + RT_SKIN_WITH_BUILD (ss) | 17.95, 18.47, 18.33 | 18.25 (-8 %) |
| ss + window-first + range locks (sx) | 21.19, 18.89, 19.80 | 19.96 |
| every 8th + RT_SKIN_WITH_BUILD (sh) | 21.67, 20.85, 20.94 | **21.15** (+7 % on every 4th) |

- Skipping the RT skinning passes outside build frames loses alone (bursty skinning in build frames?); it
  stays off. Every 8th wins even with it on, so the next series tries every 8th without it.
- No crash in 12 runs; every route started (sx2 never logged lap 1 in its 7 minutes).
- Recordings: vre (every 4th alone, no WAVE32_RELAX) shows a faint crosshatch on the seabed at 162.7 s, so the
  pattern is not WAVE32_RELAX's; vrx shows blocky black patches on the Blista's side right after the route's
  drop/teleport: shadows from the car's stale structure (it moved, the structure did not). Picture fix later.
- Fork pass: DEATHGUYJ de60d22b40 runs the DirectStorage workers at the lowest priority (+11.2 % downtown on
  their Series X build). Ported as `VICTORY_DSTORAGE_PRIORITY=<-2..2>` (dstorage.rs; unset/0 normal, off until
  measured; backup patches\dstorage.rs.before-priority); built.
- Next series (eighth-series.ps1): every 8th (h8), + DSTORAGE_PRIORITY=-2 (hp), + detail cuts SHADOW_CASCADES=2
  LOW_VOLUMETRIC=1 SHADOW_EXTRAS=0 GRASS_SHADOWS=0 (hd), all of them + window-first + range locks (hm); 3 runs
  each; recordings vh8 and vhm after.
- 16:50 fork pass: Kapibeba/ReVIctory-exe gone (removed). DEATHGUYJ 2a0b877bb8 (pressure trims keep busy spares,
  +5.3 % on their side) not ported: none of our h-series runs logged host memory pressure. VGLALALA's empty-list
  skip is on larp's code. No new fork added (4 candidates were mirrors). Research: RDNA2 traversal is latency-bound
  (dependent node loads, ~80 ns L2), so our per-node directory read is a likely large cost; removing it is now
  question (a) of the recurring research list.

### 2026-12-06 18:20: every-8th series, minutes 4-7

| Arm | Runs | Mean |
|---|---|---|
| every 8th (h8) | 23.39, 18.62, 20.43 | 20.81 |
| + DSTORAGE_PRIORITY=-2 (hp) | 17.64*, 22.07, 21.81 | 20.51 (21.94 without hp1) |
| + detail cuts (hd) | 20.56, 19.45, 20.83 | 20.28 |
| + both + window-first + range locks (hm) | 23.39, 22.25, 21.20 | **22.28** (+7 % on h8) |

- *hp1 never reached lap 1 in its 7 minutes. Spread inside arms is wide (h8 18.6-23.4); only the mix stands out.
- Two runs (hp1, hm3) logged an access violation in the title's image (+0x4e9b5xx) in the last lines of the log,
  i.e. at the trial's end; ka2 and rb1 (earlier series, before the priority switch existed) have the same site.
  Not the new switch.
- Recordings: vh8 (every 8th alone) shows the grainy crosshatch on a close tower face and a dark band across it,
  so the crosshatch follows the builder's rate (every 2nd was clean), not WAVE32_RELAX or the locks. vhm: a
  car interior close-up looks clean.
- `VICTORY_BVH_BUILD_EVERY` now takes up to 32 (was clamped at 8; backup patches\pipeline.rs.before-every32).
- Next (mix-series.ps1): hm on every 8th (m8), the same on every 16th (mx), hm + WAVE32_RELAX + VRS soft +
  TESS_LOW (mw), hm + RT_SKIN_WITH_BUILD (ms); recordings v16 and vmw after.
- 18:40 pass: no fork gone, nothing ray-tracing related new; none added (SlaktarnVI and CrumbleCode mirrors).
  Picture plan: the builder DLL's stages are an LBVH builder (CalculateMortonCodes, Radix/Bitonic sort,
  BuildNodeGraphLBVH, TreeletOptimize, ConstructBVH4, CopyAndCompactBVH, ...), the same stages for the top level
  and the bottom levels, so they cannot be told apart by program. The added `VICTORY_BVH_TRACE=1` (diagnostics)
  logs every builder dispatch of 3 frames in 240 (frame, place, program, groups, list) to see whether the
  top level's build is the frame's last batch; then: run that batch every frame and the rest every Nth
  (published practice: TLAS rebuilt every frame, BLAS of moving things only, NVIDIA / Call of Duty).

### 2026-12-06 19:30: mix series, minutes 4-7 (mix = DSTORAGE_PRIORITY=-2 + detail cuts + window-first + range locks)

| Arm | Runs | Mean |
|---|---|---|
| mix, every 8th (m8) | 22.07, 21.59, 22.29 | 21.98 |
| mix, every 16th (mx) | 23.61, (mx2 void), 23.54 | **23.58** (+7 %) |
| mix + WAVE32_RELAX + VRS soft + TESS_LOW (mw) | (mw1 void), 21.10, 20.58 | 20.84 (-5 %) |
| mix + RT_SKIN_WITH_BUILD (ms) | 21.91, 18.90, (ms3 void) | 20.41 (-7 %) |

- Void runs: mw1 and ms3 stood at ~30 fps with the route stopped ("no vehicle task type in this script program",
  both had taken TLS slot 11 where the others take 12); mx2's route stopped on a fault in
  SET_ENTITY_COORDS_NO_OFFSET and the title then died (write to 0 at image+0x29e0880).
- Route fix: the TLS search now collects every slot that looks like the game's, and a task-type lookup that fails
  tries the others (bench_route.rs `matching_slots`, `token_in_program`; backup patches\bench_route.rs.before-slot-retry).
- Every 16th wins on fps; WAVE32_RELAX/VRS/TESS_LOW and skin-with-build lose on top of the mix.
- Running: one traced run (bt1, every 8th, VICTORY_BVH_TRACE=1) to find the top level's batch.

## 2026-12-06 20:45 ET: pass, and the trace run restarted

- The first trace run never traced: the series script's one-run list was unrolled by PowerShell
  (`@(@(...))` of one entry iterates its items), so it ran as "b" and "V" with no settings and no time
  limit (~1 h lost). Fixed with `@(,@(...))`; the live save was restored; bt1 restarted at 20:41.
- Forks: 444 new commits, nearly all tommiehansen HWRT/DR checkpoints. MahanYTT's "AMD/NVIDIA perf
  regressions" commit caches on_wine() against a per-view loader-lock storm: ours is already a LazyLock.
  New forks seen: LalondeCx/LaLarp (Linux/Proton, other layout), thiagohille/ReVIctory (overlay) - not added.
- Research (a), directory read per node: RDNA2 traversal is one dependent hop after another (~80 ns L2),
  treelet prefetch cut BVH latency ~54 % in the literature. For us: a BVH4's children sit near the parent,
  so caching the last directory page per ray (skip the lookup when the next node is in the same page)
  should drop most directory reads without a flat mapping. Candidate for after the push.

## 2026-12-06 21:10 ET: the top level built every frame (VICTORY_BVH_TLAS_EVERY_FRAME)

- Trace bt1 (every 8th): ~208 builder dispatches a frame, the same sizes frame to frame: large sorted
  batches (9x31, 16x128 sorts, 9x1290, 4860..6034 groups), then a small tail (32/65/32, 16x8, "87 32 1 1 3"
  repeats). Group counts alone cannot name the top level, and the log kept only the first four fields.
- So the builder's own calls now say it: the loader wraps `XboxBvhBuilder::BuildRaytracingAccelerationStructure`
  (desc `Inputs.Type` at +8: 0 top, 1 bottom) and `...Batched2X` (bottom levels) at import binding
  (victory-loader `bvh_build.rs`, from `WithTitleDlls::resolve`); the call marks its thread
  (victory-core `rt_build`) while it records its dispatches.
- `VICTORY_BVH_TLAS_EVERY_FRAME=1` (off until measured): with `VICTORY_BVH_BUILD_EVERY` above 1, the
  top-level build's dispatches run every frame; bottom levels keep the slower rate. Objects then stand where
  the frame has them; only their own triangles (a pose, a crumpled panel) can be a few frames old.
- The trace line now carries every field in its message (list, ran, level, name).
- Running: vt8, a recorded check (every 8th + the switch + trace).
- vt8 result: the title imports only `...Batched2X` (and Copy, PrebuildInfo, Rehydrate...Batched2X), never
  the plain build call, so nothing was marked top-level: vt8 was a plain every-8th run (13.6 fps recorded).
- Found why every trial log loses line tails: trial-amd.ps1 piped the game's output through `Out-File`,
  which cuts at the console width (~120 columns). Now `-Width 4096`.
- The batched desc (read from the builder's code): 0x50 bytes, entry count at +0x30, entry array at +0x38;
  entries are 16 bytes, a pointer and an op (0/3 one build path, 2 another, 0x10 none). Run bl1 logs
  the batches' contents to find which entries are top-level.
- bl1 (batch log): a batched desc begins with the D3D12 build desc (dest, `Inputs.Type` at +8, flags, count,
  geometry pointer, source, scratch). Each frame one call builds 5 top levels in place (type 0, the main one
  ~1970 instances, instance data double-buffered); bottom levels come up to 16 a call (type 1). No call
  mixes them, so the wrapper marks a call by its descs' type. Running: vt8b (every 8th + the switch, recorded).
- vt8b/bl2: the marks never reached the dispatches. Batched2X returns in ~20 us on a title job thread
  (118/119/128): it records into the title's own list, and the title plays that into ours later on its render
  thread (27). So the loader wrapper and the thread mark are gone again; the level is told from the stream.
- The stream, every frame alike (bl2): one bottom-level call for what moved (2-8 descs): `b0fc` x3, `3b90`,
  `c42a`, `5062` (9646/1140/5080 groups, the sorts), `5279`, `3cea`(1), `f6e4`..., `2891`/`caa7` treelet loops;
  then the top-level call (5 structures): `3cea`(1), `f94e`(32), `190f`(65,35,1,1,1), ... `5552`(87,35,1,1,1).
  `f94e5d8b` appears once a frame and only there; `3cea4534` twice (after `5279` in the bottom level).
- So `top_level_segment` (pipeline.rs): from `f94e` to the frame's end (or the next `b0fc`) is the top level,
  and `3cea` is too unless it follows `5279`. With the switch those run in every frame. Running: vt8c.
- vt8c (every 8th + the switch, recorded): the top-level stages run in skipped frames (frame 1201: 43 ran,
  28 left out; 1441: 52/36), no crash. Picture: vt8b (same settings, mark not working) shows the crosshatch
  plainly over a plaza and the water at 190 s; vt8c's frames through the route show none, the dark Blista's
  interior is clean outside the route's drop. A per-second grid detector (scratchpad hatch.py) did not tell
  them apart (it also finds windows), so this rests on frames looked at, not a count.
- Running: series ta/tb/tc (every 16th + mix, without / with the switch; every 8th + mix with it), 3 each.

## 2026-12-06 22:50 ET: ta/tb/tc series done (Series S + RT, downtown, room pair + STAGE_MS=10 + mix, minutes 4-7)

| arm | runs | mean |
|---|---|---|
| ta: every 16th | 22.69 23.22 21.47 | **22.46** |
| tb: every 16th + top level every frame | 21.74 21.94 22.11 | **21.93** (-2.4%) |
| tc: every 8th + top level every frame | 20.49 20.40 19.21 | 20.03 (-11%) |

- No crashes in 10 runs. The top level every frame costs ~2% (inside the spread of single runs, but every tb
  run sits under ta's mean) and takes the crosshatch away (vt8b/vt8c). Kept: play defaults now every 16th +
  `VICTORY_BVH_TLAS_EVERY_FRAME=1`, and on Series S with RT the mix + room pair (scripts/play-amd.ps1).
- Pass 22:17: forks: DEATHGUYJ moved the once-a-second sweep's slow parts off the submitting thread (+1.4%,
  `VICTORY_SWEEP_REAPER`/`VICTORY_SWEEP_ASIDE`), a port candidate; ChainedTears merged upstream xmem
  (1% lows +7.5%). Added eseval/VIctory-xmem to the watch list (bench routes, perf). Research (b): the
  usual split is the TLAS every frame and BLAS of moving things refit/rebuilt on a cadence, which is what
  the title's stream now does with the switch; the remaining builder cost is its bottom levels.
- Push repo: ported `VICTORY_ROOM_IN_BLOCKS` (resource.rs), built, tests pass (gpu 470, xmem 17, loader 72;
  `a_fault_in_a_guarded_call_is_caught` fails before and after: the guard needs the game's handler).
  Running pc1: the push repo's build with only the route set, to check its defaults.
- pc1 (push repo build, only `VICTORY_BENCH_ROUTE=downtown`, its defaults otherwise): stable 7 min, 21.54 fps
  minutes 4-7 (tb mean 21.93); log shows every=16, the top-level switch and ROOM_IN_BLOCKS on.
- Pushed 6813602 to victory-amd-6700xt (README entry 22:57 ET). Next: further optimization (DEATHGUYJ's
  sweep reaper port, the per-ray directory-page cache in the lowered intersect).

## 2026-12-06 23:00 ET: further optimization, the sweep's host-texture look off the submitting thread

- tb3's log: the once-a-second sweep spends 12-14 ms on the submitting thread, nearly all of it in the
  host-texture look (`resource::let_go_idle`). `VICTORY_SWEEP_ASIDE=1` (host.rs, off until measured) runs that
  look on `victory-sweep-aside`, one at a time (after DEATHGUYJ/NVictory, +1.4% there). Built.
- Running: wa (current defaults) vs wb (+ SWEEP_ASIDE), wa0 warm-up, wa1 wb1 wb2 wa2 wa3 wb3.
- Result (minutes 4-7): wa 19.05 23.99 21.48 -> 21.51; wb 21.81 21.53 21.49 -> 21.61. No crashes in 7 runs.
  fps flat (+0.5%, inside the spread; wb's runs much closer together). The sweep on the submitting thread:
  13-17 ms a second -> 0.2-0.5 ms (host textures 0.0), so one frame a second loses its 13-17 ms hitch.
  Left off by default: no fps gain shown and the picture not yet checked (textures let go from another thread).
  Next: an unmeasured recording with it on, then decide; and the per-ray directory-page cache.

## 2026-12-07 00:30 ET: pass

- Forks: zeex64/ReVIctory fixed a GPU hang (0x887A0006: main CBV slot written on in-place commit, THIN_SPLIT
  guarded against compute/HWRT) and added a live RT toggle with DXR 1.1 auto-standby; DEATHGUYJ: the title's
  write-combined heap committed as used (from larp), the route flies the player on foot after a vehicle fault.
  Tommie Hansen 17 more shader-proof commits. Added Micuks/BaysideVI (103 remotes): `VICTORY_RT_FIREFLY`, a
  pre-upscaler HDR firefly suppressor (for the RT specks; needs their `ambient` module).
- Research list rewritten (cron 99da9c8a): (a) directory read, (b) bottom-level cost, (c) fewer rays,
  (d) HW RT, (e) picture incl. fireflies, (f) frame pacing / 1% lows.
- (a): the published answer is latency hiding (treelet prefetch, short-stack prefetch; arXiv 2605.16253,
  UBC MICRO 2023). This tree already has the cheap forms: `VICTORY_BVH_PAGE` (kept page), `_HALF`, `_FAST`,
  measured one run each in runs 137-150 (before the route, builder every frame) and called noisy. Now that the
  builder runs every 16th, traversal is a larger share: series tr/ra next (PAGE+HALF+FAST together vs defaults).
- Running: vsa, a recording with `VICTORY_SWEEP_ASIDE=1` (picture check of textures let go off-thread).
- vsa (recorded, defaults + `VICTORY_SWEEP_ASIDE=1`, 5 min): no crash; textures present in every frame looked at
  (marina, highway, plaza; recordings\cmp\sa-vs-t8c-*.png), no black or missing surfaces. Darkest frames: a hard
  black slope shadow at 132 s, and at 311 s (the route's drop, camera under the car) a fine grid over the car body
  and the wall behind: the known self-shadow on a car just moved, not texture loss. Sweep-aside stays a candidate
  default (hitch gone, fps flat, picture unchanged in what was looked at).
- Running: walk series tr/ra (BVH_PAGE+HALF+FAST vs defaults), tr0 warm-up fills the shader cache.

## 2026-12-07 01:40 ET: walk series (BVH_PAGE + BVH_HALF + BVH_FAST vs defaults), minutes 4-7

| arm | runs | mean |
|---|---|---|
| ra: defaults (every 16th + top level + mix + room pair) | 22.29 19.89 21.74 | 21.31 |
| tr: + `VICTORY_BVH_PAGE=1` `_HALF=1` `_FAST=1` | 23.54 23.19 21.47 | **22.73** (+6.7%) |

- No crashes in 7 runs. The three node-read switches that each showed nothing alone in runs 137-150 (builder
  every frame, single runs) gain together now that traversal is a larger share. ra2 is low, so confirming:
  walk2 series ts (tr + SWEEP_ASIDE) / tw (tr) / rb (defaults), 3 each, interleaved. Picture check after.

### 2026-12-07 02:52 ET: walk2 confirmation, fork pass, every-32nd series started

- walk2 (minutes 4-7, interleaved): rb defaults 22.01 18.57 22.21 -> 20.93; tw (PAGE+HALF+FAST) 20.58 21.54
  19.99 -> 20.70; ts (tw + SWEEP_ASIDE) 17.50 20.92 19.99 -> 19.47. The +6.7% did not hold: over both series,
  six runs each, defaults 21.12 vs tw 21.72 (+2.8%, inside the run-to-run spread). SWEEP_ASIDE lower both
  times with the switches; stays off. rb2's "unhandled exception" is the caught startup one at the FSR 4
  pipeline loads; the run was stable.
- Fork pass: DEATHGUYJ turned their 20 s zero-reclaim pass off (it held the address-space lock while the
  submitting thread's GetWriteWatch/VirtualQuery waited 12-75 ms; 1% low 7.0 -> 9.2) -- we have no such pass.
  artslay: opt-in spin before short title waits (VICTORY_WAIT_SPIN_US), an 80 us spin window in
  wait_view_makers, heap free-span scan; none measured, noted as frame-pacing candidates. No new forks.
- Research (b): refit after skinning is the usual cheap answer for moving bottom levels, with a full
  rebuild now and then as refit quality decays; our builder is the title's own, so the lever we have is the
  rate. Series b32 started: qb (every 16th) / qe (every 32nd) / qw (every 32nd + PAGE/HALF/FAST), 3 each,
  all with the top level every frame.

### 2026-12-07 04:01 ET: every-32nd series result

- qb (every 16th, the default) 23.47 21.91 20.43 -> 21.94; qe (every 32nd) 23.15 22.26 22.11 -> 22.51 (+2.6%);
  qw (every 32nd + PAGE/HALF/FAST) 23.14 23.26 21.60 -> 22.67 (+3.3%). 9 of 9 stable, no crashes. Gains are
  inside the spread again; every 32nd is tighter run to run. Picture at every 32nd not yet recorded (moving
  things' shadows and reflections refresh half as often); default stays every 16th until a recording is checked.

### 2026-12-07 04:52 ET: fork pass, present pacing ported (VICTORY_PRESENT_PACE=1, off), pace series started

- Fork pass: Tim-van-Oudheusden 0627ba6977 "stabilize frame pacing" (RX 7900 XT, downtown, RT 1440p: avg
  30.1 -> 34.3, 1% low 13.3 -> 21.0). Mostly RADV/vkd3d patches (Linux); the Windows-side piece is present
  pacing: before each Present, wait until the previous present's copy has landed, so the submitting thread
  stops sending two frames back to back and then stalling two frames on the next fence. Ported to host.rs
  behind VICTORY_PRESENT_PACE=1 (off by default; their default is on), built. Their KEEP_HOST_BUFFERS,
  LATE_MOST, TEXTURE_PREWARM_MB are not in our tree. tommiehansen: masked PSO compile on a worker, root
  table scan bypasses (CI work, unmeasured). artslay: descriptor mirror batching, split heap pool locks,
  bounded best-fit for placed heaps (unmeasured).
- Watch list: added lerd2805_VIctory-xmem-gtt (keeps the PC's shared GPU memory under the driver's budget,
  AMD). Checked and skipped: Awakelol/vivid-board (a work board, no code), theantipopau/palmetto (launcher).
  104 remotes.
- Research (c): half-resolution / checkerboard tracing with reconstruction is the usual lever, and the
  denoiser is often the largest share; no public RDNA2 per-pass figures, so per-pass cost has to come from
  our own timestamps of the title's RT dispatches.
- Series pace: pb (defaults) / pp (+ VICTORY_PRESENT_PACE=1), 3 each, interleaved.

### 2026-12-07 05:38 ET: present pacing result: loses, stays off

- pb (defaults) 20.15 20.05 21.65 -> 20.62; pp (VICTORY_PRESENT_PACE=1) 16.45 22.31 20.07 -> 19.61. 6 of 6
  stable. Lows worse with it (Afterburner lowest fps 6.2 / 7.6 / 7.5 vs 8.0 / 10.1 / 8.3; longest frame
  314-385 ms vs 224-257 ms). Holding the present for the last copy costs us the overlap the relay gives;
  their gain came with RADV submit changes we don't have. Off; switch kept for later mixes.

### 2026-12-07 05:48 ET: every-32nd picture check (vqe, unmeasured, recorded)

- Recording vqe (every 32nd + top level every frame, defaults otherwise): stable 7 minutes, no crash. Worst
  "dark" frames are the in-car view at 340 s (normal) and the end-of-run black. Side by side with vsa (every
  16th + top level, same route times 200 s / 280 s): vqe shows a screen-door grid over the band where the
  camera's turn brings new geometry in (right edge, towers and road), vsa is clean there. Automatic grid
  energy at the right edge vs the middle, every 10 s from 60-320 s: vsa 0.85, v16 0.88, vt8c 0.95,
  vqe 1.01 (mean; medians alike), so the grid comes in bursts. Every 32nd brings back part of the
  crosshatch the top level fixed: bottom levels of things just streamed in stay stale too long.
- The default stays every 16th. A fix to try: build bottom levels on the first frames they exist, whatever
  the rate (new structures not yet built), then every 32nd for the rest.

### 2026-12-07 06:54 ET: fork pass, VICTORY_BVH_BURST ported (off), recording vqb running, research list renewed

- Fork pass: DEATHGUYJ daf7f77f67 (+6% Series X downtown, 12 GB card): windows past the 2 GB BAR allowance
  that would get a card side plus a PC side go into card memory the CPU maps. Not ported: our defaults give
  windows no card side (VICTORY_CARD_WINDOWS_MB=0) and BAR windows (VICTORY_WINDOWS_BAR_MB) gained nothing
  in runs 117, 160, wb1, mx2. lerd2805: Linux GTT pressure. borntofrag: ambient depth-plane picture fixes
  (no fps). Six new candidates checked, none added (mirrors, launchers, a mod loader).
- Research (d): no public figures for DXR 1.1 inline queries vs a compute walker on a 6700 XT; only general
  RDNA2 notes (traversal on shader cores, BVH build accelerated). Nothing to act on.
- VICTORY_BVH_BURST=<k> (pipeline.rs, off): with the builder left out of a frame, the title's bottom-level
  batches from the k-th on run all the same. Trace bl2: every batch opens with b0fc38d3 (512 groups), and
  a frame sends 1 to 11 of them; the many-batch frames are taken to be new things streaming in, whose bottom
  levels otherwise wait for the next built frame (the every-32nd edge grid). Built; recording vqb (every
  32nd + BURST=2) running to check the edge grid before any fps series.
- Research list renewed (cron 912bec59): (a) is now telling new-geometry batches from moving ones.

### 2026-12-07 07:02 ET: VICTORY_BVH_BURST=2 at every 32nd (vqb, recorded): no fix, stays off

- The edge grid is still there with the late batches built (right-edge crops at 200 s / 280 s alike), and
  the edge-grid measure is higher, not lower: median / mean / max vsa 0.87 / 0.85 / 1.65, vqe 0.88 / 1.01 /
  2.04, vqb 1.08 / 1.10 / 2.64. The run was slower too (scan fps 10-23, against 16-27 in vqe) and showed the
  black car self-shadow at 157 s. So the grid is not the bottom levels of late batches; the next guesses
  are bottom levels the title builds once (static things streamed in during a left-out frame, never
  rebuilt) or the denoiser's history at the screen edge with stale hits. Off; every 16th stays the default.

### 2026-12-07 13:53 ET: fork pass, research (e) on the edge grid; no runs (game being played)

- Fork pass (437 new commits, 393 of them Tommie Hansen's DR/HWRT bookkeeping on a tree too far from ours to
  apply). borntofrag 001df34bd5 VICTORY_SKIP_EMPTY_LISTS (title lists with no work and no barrier left out
  of ExecuteCommandLists): neutral at their car park (61.0 -> 61.5); a candidate for a later series here,
  since our frames are bound by the card's ray work rather than submission. artslay: AMD adapter caching,
  DRED breadcrumbs, compiler crash guard (stability, no fps). Tim-van-Oudheusden: a RADV fix (Linux only).
  Seven new candidates checked, none added (mirrors, launchers, a Linux first import, no recent own work).
- Research (e): published denoisers keep about 95% of history per frame and only drop it where reprojected
  depth disagrees. A stale bottom level at the screen edge gives wrong hits on pixels whose depth still
  matches, so the bad samples are kept and fade over about 20 frames; with builds every 32nd frame they
  never fully fade before the next stale stretch, which fits the burst pattern in the measure. So the fix
  is still on the build side: build a bottom level on the first frame its target address appears, then
  follow the rate. Next step when the game is closed: a trace of batch target addresses (new vs seen)
  in an every-32nd run, then that switch.

### 2026-12-07 14:10 ET: trace of the bottom-level batches (tg1, VICTORY_BVH_TARGETS=1), BURST=0 series started

- New switch VICTORY_BVH_TARGETS=1 (draw.rs, diagnostics, off): a line for each `b0fc38d3` dispatch with its
  roots. tg1 (every 32nd + top level every frame, 7 min, stable): 6,427 batches over frames 951-8641, but in
  only 2,808 of 7,690 frames; 1 batch in 1,565 of those, up to 33. Every batch has roots of its own (6,413
  distinct of 6,427: two fresh argument views and constants [4000, a, b, n]), so they are one-off work, not
  the per-frame rebuild of moving things. The per-frame work is other stages (3b90165a, c42a3195, 5062bc7a
  with up to 12k groups, 5279ae36), present in frames with no b0fc38d3 at all (bl2 frame 1681).
- So b0fc38d3 marks frames that bring new structures. Left out, the title never sends them again; 6,161 of
  6,427 were left out at every 32nd. And 4,037 of them were batch 0 or 1, which BURST=2 skipped: why vqb kept
  the grid.
- Series started: every 32nd + VICTORY_BVH_BURST=0 (the whole bottom-level segment runs in any frame that
  brings a batch) against every 16th, A-B-B-A-A-B, 3 runs each.

### 2026-12-07 14:56 ET: every 32nd + VICTORY_BVH_BURST=0 series: a loss, stays off

- Downtown, Series S with ray tracing, 7-minute runs, minutes 4-7, all stable: every 16th (default) za1
  20.21, za2 24.39, za3 23.20 -> 22.60; every 32nd + BURST=0 zb1 18.07, zb2 18.69, zb3 16.31 -> 17.69 (-22%,
  about the cost of building every frame). The whole bottom-level segment in a third of the frames costs
  more than every 16th saves. No recording taken (fps lost first).
- Follows from tg1: even every 16th leaves out most one-off b0fc38d3 batches, so new things keep whatever
  their structures held. A cheaper fix to try: in a frame with batches, run only each batch's own stages
  (b0fc38d3 and the 512-group c42a3195 that pairs with it, 3 and 3 in bl2 frame 1920), not the per-frame
  rebuild of moving things (5062bc7a, up to 12k groups); that needs the stage order checked first.

### 2026-12-07 15:54 ET: fork pass, research list renewed, VICTORY_BVH_KEEP_PREP built, recording vkp running

- Fork pass: 568 new commits, 550 Tommie Hansen bookkeeping; none on ray tracing. zeex64 29665359 keeps other
  descriptors 500 ms by default (descriptors, not RT); Tim-van-Oudheusden b6bfb707 guards unready descriptor
  binds (picture/stability); artslay launcher work. One candidate (Project-Whiplash/whiplash): no crates, not
  added.
- Research (a): no public write-up of a batched multi-structure builder with a shared prepare pass; general
  notes only (concurrent builds need their own scratch; batching helps many small structures).
- Stage order from bl2: frames with and without `b0fc38d3` run the same per-frame stages (3b90165a,
  c42a3195 x3 at 512 groups, 5062bc7a, 5279ae36, ...); the only extra in a batch frame is b0fc38d3 itself.
  So the 512-group c42a3195 is not its pair.
- VICTORY_BVH_KEEP_PREP=1 (pipeline.rs, off): b0fc38d3 runs in every frame, the rest keeps the builder's
  rate, on the guess that it queues new structures for the next built frame. Cost is at most one 512-group
  dispatch in a third of frames. Recording vkp (every 32nd + KEEP_PREP) running for the edge-grid measure.
- Research list renewed (cron 86136260): (a) is now building only the new structures, (e) adds what a
  never-built bottom level holds.

### 2026-12-07 16:03 ET: recording vkp (every 32nd + VICTORY_BVH_KEEP_PREP=1): the edge grid mostly gone; series started

- Right-edge contact sheets every 20 s from 70-310 s (x 1290-1440): vqe (every 32nd) shows the screen-door
  strip at 4 of 13 times (210, 230, 250, 270 s); vkp at 1 (170 s). The edge-grid energy measure does not
  separate them (vsa 0.83, vqe 0.93, vkp 0.95 mean, from 60-320 s): it rises with fine detail near the edge
  (vkp's highs were a marina), so the sheets are the check for now. (The scan's measure script had a uint8
  overflow when re-written today; fixed, values above.)
- Series started: every 32nd + KEEP_PREP against every 16th, A-B-B-A-A-B, 3 runs each (ka/kb).

### 2026-12-07 16:50 ET: every 32nd + VICTORY_BVH_KEEP_PREP=1 series: +4.3% with better lows; every 64th next

- Downtown, Series S with ray tracing, 7-minute runs, minutes 4-7, all six stable: every 16th (default) ka1
  22.76, ka2 22.76, ka3 22.82 -> 22.78; every 32nd + KEEP_PREP kb1 24.66, kb2 22.90, kb3 23.72 -> 23.76
  (+4.3%). Lows (Afterburner, whole run): every 16th 8.5 / 5.4 fps lowest, longest frame 308 / 632 ms;
  KEEP_PREP 12.3 / 12.3 fps, 214 / 250 ms.
- Picture (vkp): the edge grid at 1 of 13 sampled times against 4 at plain every 32nd.
- VICTORY_BVH_BUILD_EVERY now goes up to 64 (was 32). Series started: every 32nd vs every 64th, both with
  KEEP_PREP (ha/hb). The play default changes after it, to the better of the two.

### 2026-12-07 17:36 ET: every 32nd vs every 64th (both with KEEP_PREP): no gain; every 32nd + KEEP_PREP made the play default

- All six stable, minutes 4-7: every 32nd ha1 23.22, ha2 23.73, ha3 23.58 -> 23.51; every 64th hb1 23.76,
  hb2 23.46, hb3 23.74 -> 23.65 (+0.6%, noise). The builder's per-frame cost is mostly gone by every 32nd.
- `scripts\play-amd.ps1` with ray tracing now sets VICTORY_BVH_BUILD_EVERY=32, VICTORY_BVH_TLAS_EVERY_FRAME=1 and
  VICTORY_BVH_KEEP_PREP=1 (was every 16th): 23.76 against 22.78 fps in the ka/kb series, lows 12.3 against
  5.4-8.5 fps. Not pushed (pushing needs a yes).

### 2026-12-07 17:54 ET: fork pass, research list renewed, PAGE/HALF/FAST series on the new default started

- Fork pass: 465 new commits (419 Tommie Hansen bookkeeping and perf: on depth ownership/allocations, far from
  our tree); artslay an F10 in-game settings menu and launcher controls; TrademarkPoIicy multiplayer; nothing on
  ray tracing. Two candidates (Brayx1/victory-bogdy, Samy-Sunline/Sunline): launchers/docs, not added.
- Research (b): RADV's RDNA2 tracer keeps a 16-entry stack in LDS and restarts from the root when it runs out
  (under 1% of iterations backtrack); fp16 inner nodes planned. No published numbers on prefetching children.
- Research list renewed (cron 8ba9d5a7): with the builder rare, (a) is now timing where the frame goes;
  (c) the residual picture at every 32nd.
- Series started: the new default (every 32nd + top level every frame + KEEP_PREP) against the same plus
  VICTORY_BVH_PAGE/HALF/FAST, A-B-B-A-A-B (na/nb): with the builder rare, traversal is a bigger share.

### 2026-12-07 18:37 ET: PAGE/HALF/FAST on the new default (na/nb): lower, and one device removal; stay off

- Minutes 4-7: new default na1 24.24, na2 23.09, na3 23.16 -> 23.50; + VICTORY_BVH_PAGE/HALF/FAST nb1 23.41,
  nb2 21.27 (the 3 minutes before it ended), nb3 22.29 -> 22.32 (-5%).
- nb2 ended at 255 s past Enter with the device suspended (0x887A0005, first seen as "no read-back buffer"
  at 18:14:10); breadcrumbs were on but nothing named the stage. No device removal in the other five runs or
  in the ka/kb/ha/hb series (12 runs) of the new default. Earlier walk2 runs with the three on had none, so
  it may be chance, but with a loss as well they stay off.

### 2026-12-07 14:57 ET: fork pass, empty title lists left out (VICTORY_SKIP_EMPTY_LISTS=1, built, series es running)

- Fork pass: no repo gone, no new fork to add (the 2-day search found only remotes already watched, a
  launcher with no victory-gpu, and our own push repo). Worth a look later: Tim-van-Oudheusden d50eae9d
  (blank texture uploads deferred while DirectStorage reads to them are queued, zero sharper mips clamped:
  1% low 20.7 -> 21.9 on their downtown RT run, black flashes on signs and road markings gone);
  ChainedTears VICTORY_ALIAS_CAST (R9G9B9E5 views over R32_UINT without a copy); zeex64 v0.8.0 (descriptor
  slots unpinned behind a fence, VRAM growth on a graphics change).
- Ported ReVictory-RDNA3 f4643bdc / borntofrag VICTORY_SKIP_EMPTY_LISTS (+6.5% claimed on a 7900 XTX: about
  190 lists a frame with nothing for the card, about 6 us each between lists). Our tree's barriers, waits
  and queries are spread over many files, so the port is safe by construction instead of by listing them:
  every use of a host list through its Deref marks it as one that must run, and only the draw
  translation's state setting (pipeline, root arguments, heaps, targets, viewports, blend, stencil, depth
  bounds, input buffers) goes through a new Rec::quiet that does not. A list is left out only when it was
  sent ahead, is not our steps' list, is untouched and was never marked; our own lists (execute,
  execute_own, the present's copy) always run. Count per frame on the frame line. Off by default.
- Research (a): D3D12 timestamps are bottom-of-pipe and comparable within one list; our host/card_times.rs
  already brackets lists, so per-pass RT time is a matter of grouping those by the title's shader names.
