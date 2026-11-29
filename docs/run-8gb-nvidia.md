# Starting this tree on an RTX 5060 8 GB: what was done, step by step

2026-11-27, branch `a-publier` at `4eb6cfd`. Machine: Ryzen 7 5700, RTX 5060
8 GB (PCIe 3.0 x8), 64 GB RAM, Windows 11. The game's files are in the folder
above this one (`D:\Games\title`).

## Result

| Run | Settings | Frames over the last 70 s | Picture |
|---|---|---|---|
| 1 | `play-8gb.ps1`, first start, empty pipeline cache | about 3 fps | black: 1,300 pipelines still being made |
| 2 | the same, four minutes | 3.3 fps (210-270 ms a frame at the end) | right once the pipelines were made |
| 3 | plus `VICTORY_VIEW_BYTES=0` | 8.9 fps (100-105 ms at the end) | right (store, characters, prologue title, cell) |
| 4, 5 | the GitHub settings (`VICTORY_CARD_BUFFERS_MB=1536`, `VICTORY_LEVELS_ON_DEMAND=1`); renderer patches 2, 6, 7 | no result | the PC's screen had locked: the scripted Enter did not reach the title and it stayed in the menu. To be repeated |

For comparison, the `cool_fox` tree with its `-LowVram` changes gives about
14 fps in the same scene on this machine.

## Steps

All from a normal (not administrator) PowerShell window in this folder.

1. **Configuration.** `copy victory.example.toml victory.toml`, then in
   `victory.toml`:
   - `game_dir = 'D:\Games\title'` (the example's
     `D:\victory-data\game` does not exist; `victory.exe config` says
     "POLICY VIOLATION: cannot resolve" until it is right);
   - `cache_dir = 'C:\Users\<you>\AppData\Local\victory-belobug\cache'`, a
     folder of this tree's own. The default is shared with other forks, whose
     translated shaders are not this translator's.
   - Check with `target\diag\victory.exe config`: it lists the three folders
     and no violation.
2. **Build** (1.5 minutes here):
   `cargo build --locked --profile diag -p victory --features diagnostics`
3. **Shaders ahead** (80 seconds; 25,694 translated, 195 unused ones do not):
   `target\diag\victory.exe shaders ..\shaders.rpf`
4. **Start it:** `scripts\play-8gb.ps1 -Exe ..\game.exe`
   About 20 seconds after the window appears, press Enter; the world loads in
   about a minute.
5. **The first start is black and slow for three to four minutes** while the
   driver makes about 1,900 pipelines. The frame line in the log says
   "dropped N without a host pipeline (M being made)"; the picture is there
   when M reaches 0. Later starts have them.
   `victory.exe warm --used` makes them ahead only for pipelines written down
   by a run with `VICTORY_PIPELINE_BOOK=1` (the script sets it); after the very
   first run it said "0 pipelines known".

## What `scripts\play-8gb.ps1` is

A new file; `scripts\play.ps1` is unchanged. It sets what `play.ps1` sets (not
`-Safe`), and:

| Setting | Why |
|---|---|
| `--console series-s` | `play.ps1` passes no console, so the title runs as a Series X with 4K targets, which an 8 GB card cannot hold |
| `VICTORY_VIEW_BYTES=0` | The largest effect here. With it on (the default) the log's "buffer views off their copy's elements" line read 2,524 asked for a frame, 369 copies made a frame, 3,892 kept; the card had nothing queued for 160 ms of a frame while the title's threads waited for that pass. 308 ms a frame with it, 112 without. Those views read zeros again without it, which is what it was added to cure; no difference was seen in the screenshots of this scene |
| `VICTORY_CARD_BUFFERS_MIN_KB=64`, `VICTORY_CARD_BUFFERS_MB=1024` | Title buffers from 64 KiB on copied in the card's memory. (Runs 1 to 3 had 1 MiB as the least size, and so 85 copies on the card where `cool_fox` has 3,700: the script was written before this tree's `MIN_KB` was noticed.) |
| `VICTORY_POOL_BLOCK_MB=16`, `VICTORY_POOL_NO_GROW=1` | Texture blocks of 16 MiB and none made from 85 % of the budget on (new here, see below) |
| `VICTORY_FETCH_CHECK=1` | Pieces fetched while a later submission rewrites them are fetched again |
| `VICTORY_D3D12_DRED=faults` | Instead of `light`: only the faulting address of a lost device |
| `VICTORY_PIPELINE_BOOK=1` | So that `warm --used` knows the pipelines later |

Options: `-Ports 2,6,7` turns renderer patches on by number (1 and 5 read
title memory in place, which reports say waits on the bus on NVIDIA),
`-Output 1920x1080`, `-Console series-x`, `-More @{...}`. None of the ports was
tried here.

## Where the time goes after step 3 of the table

About 100 ms a frame: the card is 94 % busy by its own clock, the submitting
thread prepares for 60-70 ms, copying back is 47 MB and about 50 ms on its own
thread, and 1,571 textures were refused for want of room (1,726 MB of textures
on the card in 3,584 MB of blocks). These are the things `cool_fox`'s
`-LowVram` changes address (buffers from 64 KiB on the card, 16 MiB texture
blocks with none made near the budget); this tree has none of them.

## How it was measured

Started unattended, Enter pressed by a script 22 seconds in, 100 seconds in the
world (240 for run 2), then closed. Frame rate: frames presented over the last
70 seconds, from the log's "recording per frame (N frames)" lines. Picture: a
screenshot of the window every ten seconds.

## Changes made to this tree afterwards (measured at the end of this document)

57 unit tests of the pool, the host textures and the buffer copies pass, and
the allocator's 17.

Ported from the `cool_fox` work (`docs/low-vram-8gb-code-changes.md` there says
what each measured):

Five source files are changed (251 lines added, 35 removed; `git diff` shows
them). Nothing is committed. File by file:

### `crates/victory-gpu/src/pool.rs` (texture blocks)

Textures the title fills are cut from large blocks of the card's memory. A
block goes back to the card only when nothing is left in it.

1. **The size of a block is a setting.** It was a fixed 64 MiB. A new function
   reads `VICTORY_POOL_BLOCK_MB` once (4 to 64, a power of two; unset or
   anything else: 64 as before), and every place that used the fixed size now
   asks it: what is too big for a block, which blocks count as empty, the
   making of a block, the upload-buffer blocks, and the numbers in the memory
   line of the log. Smaller blocks empty sooner, so less of the card is held by
   blocks that are mostly holes.
2. **No new block near the budget** (`VICTORY_POOL_NO_GROW=1`; off unless set).
   The function that is told the card's budget and use once a second now also
   keeps a flag: use is below 85 % of the budget or not. When it is not, the
   making of a new block is declined, and a texture that fits in no existing
   block is made as an allocation of its own.
3. **Upload buffers have a switch of their own** (`VICTORY_STAGING_POOL`, 1 or
   0; unset: as textures). They were tied to the texture switch. Not used by
   the script; there so that the two can be tried apart.
4. **A texture can be asked whether it was cut from a block.** The mark such a
   texture already carries (so that its piece is given back when it goes) is
   now readable by a new function. The next file needs it. The pool's existing
   unit test checks it both ways.

### `crates/victory-gpu/src/host.rs` (one condition)

Before the first upload into a texture cut from a block, an aliasing barrier is
recorded, because another texture may have lain in the same place. The
condition was "the pool is on"; it is now "this texture was cut from a block".
With change 2 above some textures are allocations of their own while the pool
is on, the card refuses the barrier for those, and the whole command list then
fails to close (0x80070057). In `cool_fox` this code is in `texture.rs`; here
it is in `host.rs`.

### `crates/victory-gpu/src/resource.rs` (when textures are made and let go)

1. **A reserved texture is not taken from the pool.** One more condition where
   a texture is made: a reserved (tiled) one has no memory of its own, and a
   piece of a block cannot be given tiles.
2. **Less is kept free for render targets on Series S**: 1,536 MB instead of
   3,072 when `VICTORY_CARD_ROOM_FOR_TARGETS_MB` is not set (Series X: 3,072
   as before). Series S targets came to about 1,200 MB, and with 3,072 kept
   the texture queue was refused at 84 % of an 8 GB card.
3. **No texture from 96 % of the budget on.** The rule for "is there room for
   another texture" is moved into a function of its own and gains this
   ceiling, counted as the system counts use. Below it the rule is as before:
   what the blocks have free counts as room, what is kept for buffer copies
   and render targets does not.
4. **From 92 % on, the sweep counts the blocks' free parts as used.** The sweep
   that lets idle textures go took the card's use less what the blocks have
   free. That made a card over its budget look 83 % full, so nothing was let
   go. From 92 % it now takes the system's number as it is.
5. A unit test for 3 and 4.

### `crates/victory-gpu/src/shadow.rs` (which buffer copies changed)

Before every submission (about 50 a frame) the copies on the card that changed
on the CPU side are collected. That walked the list of all of them, each time;
with 64 KiB as the least size there are some 3,700.

1. Two new tables: the copies by their number, and the numbers of those that
   changed since the last collection.
2. Where a copy is marked as changed, its number is put on that list the first
   time (the mark was a plain store; it is now a swap that says whether it was
   set already).
3. The collection takes the list, sorts it (so the order is that of making, as
   before), looks each number up, and does the same work as before on those
   alone. An empty list returns at once.
4. The three places that register a new card copy call one new function that
   enters it in both tables, and puts it on the changed list if it was marked
   before it could be found.
5. Copies that are gone were dropped from the list at each walk; they are now
   dropped every 4,096th collection.

### `crates/victory-hle/src/modules/xmem.rs` (the title's default allocator)

1. **A block of 1 MiB or more is a reservation of its own with write
   tracking**, not memory of the host heap (alignments up to a page; anything
   else as before). The GPU side copies host-heap memory whole every time, but
   of a tracked reservation only the pages written since its last copy. A
   21 MB buffer the title fills each frame was 40 MB of the 93 MB copied a
   frame in `cool_fox`. `VICTORY_XMEM_WATCHED=0` turns it off.
2. Such a block is marked in the header the allocator already writes before
   each block (a bit beside the alignment), and the free function looks at the
   mark: a marked block is released as a reservation, the others as before.
3. **Here, unlike `cool_fox`, the GPU side is told** when such a block is made
   and before it is freed, as this tree does for the title's other
   reservations, so that what it noted of that memory is dropped before the
   address can be given to something else.

### Files that are new, and one left alone

- `victory.toml`: step 1 above.
- `scripts/play-8gb.ps1`: described above.
- This document.
- `Cargo.toml` is not changed; the optimised build is done by environment
  variables (below). `scripts/play.ps1` is not changed.

Not ported: the sync of the descriptor heap that covers earlier submissions
(this tree has renderer patch 7 for the same wait), and the later, untested
`cool_fox` items.

**The build these go with** has link-time optimisation, which this tree turns
off for the `diag` profile, and this processor's instructions:

```powershell
$env:CARGO_PROFILE_DIAG_LTO = 'thin'; $env:CARGO_PROFILE_DIAG_CODEGEN_UNITS = '1'
$env:RUSTFLAGS = '-C target-cpu=native'
cargo build --locked --profile diag -p victory --features diagnostics   # 4 min 47 s here
```

`Cargo.toml` is unchanged; a plain build works too, without those gains.

## Measured (2026-11-27, the build and script above)

Same scene, same way of measuring; one run each.

| Run | Settings | Frames over the last 68 s | At the end | Card in use | Textures refused |
|---|---|---|---|---|---|
| 3 (before) | 1 MiB buffers, plain build | 8.9 fps | 100-105 ms | 6,652 of 7,088 MB | 1,571 |
| 6 | `play-8gb.ps1` as it is now | **12.3 fps** | 72-75 ms (13.3-13.8 fps) | 6,669 of 7,040 MB | 952 |
| 7 | plus `-Ports 2,6,7` | 12.6 fps | 71-73 ms | 6,712 of 7,055 MB | 633 |
| 8 | plus `VICTORY_CARD_BUFFERS_MB=1536`, `VICTORY_LEVELS_ON_DEMAND=1` | 10.6 fps | 73-77 ms | 7,137 of 7,108 MB (over) | 2,327 |

- The picture of run 6 is right in every screenshot, and the interiors are lit
  where run 3's were dark.
- 3,712 buffer copies (1,017 MB) are on the card now, against 85. The card is
  77-85 % busy by its own clock instead of 94 %.
- The renderer patches 2, 6 and 7 change nothing that one run can show
  (12.6 against 12.3), as the reports from NVIDIA cards said.
- The GitHub pair is worse here: the card goes over its budget and more
  textures are refused. 1,024 MB of card buffers is what fits in 8 GB.
- A frame now: the submitting thread prepares for 55-56 ms (copies 20 ms,
  77 MB), and the thread that copies shader writes back is busy 41-44 ms with
  46 MB. That is where `cool_fox` stands too (about 14 fps), so what is left
  is the same list as there.
- Textures are still refused (952) though the card is under its budget; in
  `cool_fox` none were with the same rules. Not looked into yet.

## Second round: algorithms (2026-11-27)

The question was where a frame's work or memory grows with everything that
exists instead of with what changed. Two readings of the code against run 6's
log (one for the processor's side, one for the PC's memory) gave the lists
below. Four changes were made from them; the rest is written down for later.

### What was changed, file by file

**`crates/victory-gpu/src/pool.rs`: the fullest block first**
(`VICTORY_POOL_FULLEST=1`; off unless set; the script sets it)

- Run 6 had 209 texture blocks of 16 MiB (3,344 MB) holding 1,831 MB: the
  sweep had let the idle textures go, but a block returns to the card only
  when nothing is left in it, and the textures still in use lay in all of
  them. So letting textures go freed nothing, and the card stayed at 95 %.
- A piece was cut from the first block with room, in the order the blocks
  were made. It is now cut from the block with the least free bytes that
  still has room. A block with little in it gets nothing new and is empty
  when its few textures go.
- Each block's free ranges now keep their total, so a block without enough
  free bytes is passed over without looking through its ranges.
- The same for the blocks of upload buffers.
- A unit test for the order.
- Not done: moving textures that are in use out of a sparse block. That is
  the full cure, and needs a copy on the card and every descriptor that
  shows the texture written again.

**`crates/victory-gpu/src/descriptor/host.rs`, `draw.rs`: slots by the run**
(`VICTORY_SLOT_CHUNKS=1`; off unless set; the script sets it)

- A draw's table of descriptor slots was found by going through a list of
  taken/free flags slot by slot, under one lock all eight recording threads
  share: 11,416 tables a frame.
- Each list now takes a run of slots under the lock (16, doubling to 1,024)
  and cuts its tables from it with no lock and no search. The runs go back
  together when the list's submission has run, which is when its tables went
  back before.
- Tables over 1,024 slots, sampler heaps, and a heap with a quarter or less
  free use the old way. Three unit tests (no slot handed out twice in 5,000
  tables).

**`crates/victory-gpu/src/shadow.rs`: only the parts written are compared**
(`VICTORY_MERGE_PARTS=0` turns it off; on otherwise)

- Where the title's bytes are put in under shader writes, each stale page of
  64 KiB was read and compared whole: 186 pages, 12 MB, to find 2.4 MB.
- The 4 KiB parts written since the page was last taken are known (the copy
  of buffers already uses them); only those are compared now. A page never
  taken, or with no parts known, is compared whole as before.

**`crates/victory-gpu/src/watch.rs`, `shadow.rs`, `host.rs`: a stamp that says "nothing new"**
(`VICTORY_CLEAN_STAMP=1`; off unless set; the script sets it)

- Of 10,154 refreshes of buffer copies a frame, 9,032 copy nothing. Finding
  that out took three locks and a walk over the pages of the range each
  time: 8,318 MB "checked" a frame, the 174 MB heap alone 11 times.
- A table now holds, for every 2 MiB of title memory, the newest asking of
  the write watch that found a write there. A copy remembers the range it
  was last found clean over and at which asking. If no entry under the range
  is newer, the answer is "nothing new" in two or three steps. Anything else
  goes to the exact look as before, which then sets the stamp.
- Those answered by the stamp are dropped on the submitting thread before
  work is handed to other threads, which were woken for items that did
  nothing.
- Off with renderer patch 7, whose notes are not made in order.
- A new line in the log every 5 seconds says how many the stamp answered.

`resource.rs`, `xmem.rs` and `Cargo.toml` are not changed in this round.

### Measured (run 9: all four on, same scene, one run)

| | Run 6 | Run 9 |
|---|---|---|
| Frame at the end | 72-75 ms | 72-74 ms |
| Frames over the last 67 s | 12.3 fps | 12.9 fps |
| Searching for descriptor slots, all recording threads | 6.8 ms | 1.2 ms |
| Recording, all threads | 265 ms | 231 ms |
| Refreshes on the submitting thread | 21.5 ms | 18.0 ms |
| Refreshes handed to other threads | 9,721 | 4,038 |
| Preparing on the submitting thread | 55.0 ms | 53.7 ms |
| Texture blocks / upload blocks | 3,344 / 624 MB | 3,440 / 544 MB |
| Textures refused | 952 | 740 |

- The stamp answered 6,192 refreshes a frame; 4,006 went to the exact look
  (3,303 of them stamped there for the next time).
- The picture is right in every screenshot. No error, no device lost.
- The counters moved; the frame did not, beyond what one run can show. The
  frame is as long as the submitting thread's work (about 70 ms), and these
  changes took 2 to 4 ms from it.
- The texture blocks did not shrink in 100 seconds: fullest-first only stops
  sparse blocks from being refilled; they empty as the scene changes. A
  longer play would show whether it does.

### What limits the frame now

The submitting thread works about 70 ms a frame, one submission after the
other. Of it: refreshes 18, copies into the card's memory 9, asking the write
watch 7.5, title bytes under shader writes 7, planning the steps done on the
card 6, waiting for the card and for flights 8, the heaps' records 5, sending
2.4. Nothing in it is a single large item any more; 33 ms needs most of them
halved, or the work done for less (fewer buffers looked at at all).

### Found and not done

Processor:

| What | Now | Idea | Guess | Risk |
|---|---|---|---|---|
| Copy-back thread (46 ms) | 51 MB a frame of shader output is put into title memory, from copies nothing was ever sent up to | Keep it on the card and put it in only when the title touches the page | 20-30 ms of that thread | high |
| Pass over the heap's views | The span of each of 4,471 copies is rebuilt from 88,671 views every frame | Keep the spans as the slots are written | 4-6 ms | low to medium |
| Reading title pages for a copy | Three passes over each page through a scratch buffer | One pass, compared in place | 2-4 ms | medium |

Memory of the PC (23 GB private; not the limit on this machine, 33 GB free):

| What | Now | Idea | Saving | Risk |
|---|---|---|---|---|
| Windows of title memory outside buffers | 1,319 windows of 4 or 8 MiB, 5,832 MB, of which 2,417 MB never copied and 1,040 MB twice; none ever let go | One sparse mirror with a page of backing per title page, mapped at the first copy | about 3 GB | high |
| Host lists | 2,086 alive, each with its own allocator at its high-water mark; private bytes grew 2,312 MB as they were made | Allocators in a ring by submission | 1.5-2 GB | medium |
| Upload blocks | 544 MB of blocks for 87 MB in use; a piece rests 2.5 s before it is used again | Rest by submission number; a ring for one-time uploads | about 0.45 GB | low to medium |
| Lists' scratch memory | 418 MB, held until the list is reset | Given back when the card is done | about 0.2 GB | low |
| Shapes of placed views | 276,100 kept, 58 MB table and its index | Leave the two filler words out of the key | about 0.09 GB | low |
| Shader containers | 189 MB kept for ever | Keep the hash of those already translated | about 0.15 GB | medium |

## Third round: where the leverage is (analysis only, 2026-11-27)

Five readings of the code against run 9's log, one per phase of the frame.
Nothing was changed. Figures marked "guess" are not measured.

### The processor's budget

The process uses 693 ms of processor time in a 73.6 ms frame, about nine
threads always busy on eight cores.

| Who | ms a frame | |
|---|---|---|
| Translating the title's list calls (8 threads of the layer) | 259 | measured |
| Submitting thread | 52 running, of 69.5 ms it "works" | measured |
| Copy-back thread and its helpers | about 75 | derived |
| Pass over the heap's views, heap records | about 38 | measured |
| Other helpers | about 25 | guess |
| **The layer** | **about 455** | |
| **The title's own code, by subtraction** | **about 240 (± 50)** | derived |

- At 33 ms a frame this processor has about 350 ms to give. If the title's
  240 ms holds, the layer must go from 455 to about 110. Halving the slow
  thread alone would not reach 30 fps; the total has to fall as well.
- No time is lost in spinning: every pool of threads sleeps when idle.
- The submitting thread is off the processor for 17-20 ms of its 69.5 ms;
  only 6.6 ms of that is counted waiting. It runs at a priority below what
  the title may give its own threads, and nothing is pinned on this
  processor (the code that keeps a core for it does nothing when all cores
  are alike).

### Changes, by what they could give

| # | Change | Gives | Risk, size |
|---|---|---|---|
| 1 | **Shader output that only the card uses stays on the card.** Three buffers the title's processor never wrote (21, 10 and 4 MB) make 47 of the 68 MB fetched back each frame. Mark such a copy "resident", leave it out of the fetch, protect its pages; the first touch by anything lands it once and puts it back to the present way | Copy-back thread 46 to about 18 ms; about 45 ms of processor time a frame; about 5 ms of re-reading on the refresh side (measured per buffer) | medium-high, about 300 lines in 5 files |
| 2 | **A draw that changes nothing binds nothing.** Every draw rebuilds its whole binding: hashes every record of every table, checks every entry behind a lock, looks its pipeline up three times; made tables are kept per list, so each of 203 lists makes them again. Skip when pipeline, roots, heaps and buffers are as at the last draw; share tables between a frame's lists | 100 ms or more of processor time (guess); the main lever on the total | medium, 2 files; timers first |
| 3 | **Constant buffers read where they are on the card.** 6,580 a frame are copied by the processor into upload memory because the title aligns them on 16 bytes and the host wants 256. Renderer patch 5 already reads them as raw views; let it take the heap's copy in the card's memory | 9-10 ms of the submitting thread (planning 5.8, waits 3.5) | medium, 20-40 lines; changes how shaders are translated |
| 4 | **The submitting thread on a core of its own, at the highest priority** | 7-14 ms of the frame (guess) | low, about 10 lines |
| 5 | **Shaders declare what they write, not the whole heap.** Eleven passes a frame declare writes over all 174 MB and write under 3 MB; the 7 ms merge under shader writes, the waits for flights and many refused joins follow from it | 5-9 ms (guess) | medium-high |
| 6 | **"Nothing new" by the gaps for buffers shaders write.** The stamp of round two never answers for the four costliest copies, because a shader range is always pending in them | 3-6 ms (guess) | low-medium, about 20 lines |
| 7 | `VICTORY_PLACED_ORDER=1`: an existing cut for the case that makes the submitting thread wait about 50 ms once every 14 frames | up to 3.5 ms and a hitch | low, a setting |
| 8 | Bytes sent to the card straight from the copies, not through a copy of their own | up to 3.5 ms | medium, about 60 lines |
| 9 | Host lists reset once, not twice | 5-9 ms of processor time, little of the frame | low |
| 10 | The submitting thread as two stages on two threads | up to 20 ms, only once the processor has time to spare | high, 500 lines or more |

### Near their floor (no use working on)

- **The write watch** (7.5 ms): the cost is 1.4 µs for each page found
  written, 10,400 a frame. Asking earlier or without reset was tried
  upstream and gave nothing.
- **Joining submissions:** all but the sending is already done once per
  group; a whole frame joined would save 1-3 ms.
- **The processor's own copying:** "82 MB copied" counts pages compared and
  left; about 42 MB is really copied, already by the 4 KiB parts written.
- **Comparing on the card:** already only over ranges shaders declare; the
  cost is the card's, which has time to spare.
- **The merge of what was fetched** (20 ms): it moves about 270 MB of memory
  for 44 MB that really change; only fetching less (1) shortens it.

### Corrections to earlier statements in this document

- The "recording threads" are the layer's eight translating threads, not the
  title's. The title's threads only write the calls down.
- The log's "what shaders wrote put into title memory: 212 MB" is a counting
  fault in that line (five seconds divided by one second's frames); about
  45 MB is right.
- The "waiting for the submission lock" line adds planning and waits for
  flights; the lock itself costs nothing.
- The write-combined skip tried in `cool_fox` is not safe as written: it
  misses the largest buffer, and one write-combined buffer of 50 MB is
  written by the title every frame.

## Picture check against the unmodified code (2026-11-27)

The picture was reported as wrong: strange colours, black faces, low light,
bright eyes, pixelated skin. To see whether the changes made here cause it,
the unmodified code (`4eb6cfd`) was built in a folder of its own
(`..\belobug-orig`, a git worktree, same optimised build) and run in the same
scene, with screenshots every ten seconds.

| Run | Code | Settings | Frame rate | Picture |
|---|---|---|---|---|
| 9 | changed | `play-8gb.ps1` | 12.9 fps (72-74 ms) | Faces and skin right; interiors dark; the cell scene washed orange; some low-detail textures |
| 10 | unmodified | `play-8gb.ps1` (the new switches mean nothing to it) | 12.3 fps (74-75 ms) | The same as run 9, scene for scene |
| 11 | unmodified | plus `VICTORY_VIEW_BYTES=1` (this tree's default) | 4.6 fps (216 ms) | **White patches over faces, a head missing, black figures** |
| 12 | unmodified | plus `VICTORY_BVH_BUILDER=1` (ray tracing) | 5.6 fps, then the title closed after about 80 s | **Bright eyes, black head, purple and white clothing, a scene with a black ground** |

What this says:

- The faults named are in the unmodified code, with this tree's own
  defaults (run 11) and with ray tracing (run 12). They are not made by the
  changes of this document: run 10 and run 9 show the same picture.
- The best picture this tree gives on this card is with the per-view copies
  off (`VICTORY_VIEW_BYTES=0`), which is what `play-8gb.ps1` sets. It was
  set for speed; it is also what keeps the faces right here.
- What is still wrong in run 9 and run 10 alike: interiors too dark (no ray
  traced light; `VICTORY_AMBIENT=0.8` is this tree's stand-in for it), and
  textures refused for want of room (740 to 1,659 passes) which shows as
  coarse skin and walls.
- Most of the speed came from the settings and the optimised build, not
  from the code changes: the unmodified code with `play-8gb.ps1` runs at
  74-75 ms a frame, the changed code at 72-74 ms. The code changes show in
  the counters (textures refused 1,659 to 740, slot search 6.8 to 1.2 ms)
  and in about 2 ms of the frame.

Runs 11 and 12 were started by script on the PC's screen while it was being
watched; what was seen then was the unmodified code, not this build.

Nothing was reverted.

## Fourth round: four small levers, none moved the frame (2026-11-27)

Built on the third round's list. Each is behind a switch that is off unless
set; `play-8gb.ps1` sets none of them.

### What was added

| Change | Switch | Files |
|---|---|---|
| The submitting and copy-back threads at the highest priority (1); the submitting thread also on a physical core of its own, the rest of the process kept off it by CPU sets (2) | `VICTORY_SUBMIT_CORE` | `cores.rs`, `queue/behind.rs`, one call in `host.rs` |
| "Nothing new" answered for the gaps between shaders' ranges in a buffer copy | `VICTORY_CLEAN_GAPS=1` | `shadow.rs`, a log line in `host.rs` |
| A count of shader output that could stay on the card: copies of 1 MiB or more of whole pages, write-watched, nothing sent up for 30 s, overlapped by no other copy | `VICTORY_RESIDENT=count` | `shadow.rs`, two calls in `host.rs` |

Not built, and why:

- **Constant buffers read on the card** cannot work on NVIDIA. It needs the
  raw twins of descriptor slots, which need a view heap of 4.2 million
  descriptors; NVIDIA allows 1 million, and the log says "raw_twins=false".
- **Shader output kept on the card** (`VICTORY_RESIDENT=1`) is not sound as
  designed. The layer's own reads of title memory do not fault on a
  protected page: they see it as missing and read zeros, which a refresh
  would then send up over the card's bytes. Every read site would have to
  ask first, under locks where a fetch can deadlock against the copy-back
  thread. `=1` warns and counts only.

### Measured (same scene, one run each, all with `VICTORY_RESIDENT=count`)

| Run | Switch | Last 68 s | At the end | Submitting thread worked | of which on the processor |
|---|---|---|---|---|---|
| 13 | none | 13.2 fps | 69-71 ms | 68.3 ms | 47.5 ms |
| 14 | `VICTORY_SUBMIT_CORE=1` | 13.2 fps | 70-71 ms | 66.3 ms | 47.5 ms |
| 15 | `VICTORY_SUBMIT_CORE=2` | 12.9 fps | 68-70 ms | 65.8 ms | 43.4 ms |
| 16 | `VICTORY_CLEAN_GAPS=1` | 13.3 fps | 69-72 ms | 68.8 ms | 47.0 ms |
| 17 | `VICTORY_PLACED_ORDER=1` | 12.8 fps | 71-73 ms | 69.3 ms | 48.6 ms |

- **Priority and a core of its own:** the thread's work is 2.5 ms shorter
  with a core of its own (it runs faster without a sibling on its core),
  but the frame is the same within what one run shows. So the 20 ms the
  thread is off the processor is **not** other threads pushing it aside. It
  is waiting for something the log does not count.
- **Gaps:** 12 refreshes a frame answered, 446 left to the refresh. The
  shader-written copies have no clean gaps to speak of.
- **Placed order:** the wait it was meant to remove is still there
  (0.07 waits a frame).
- **What could stay on the card:** 7 copies, 46 MB, 21.2 MB a frame of the
  67.4 MB fetched, nearly all from one buffer of 21 MB. The other large
  ones do not qualify: the title writes them, or another buffer overlaps
  them. Less than the 47 MB the third round derived.

### What this changes in the plan

- The first thing to find is what the submitting thread waits for during
  those 20 ms: a timer of wall time against processor time for each stage
  of a submission.
- Of the third round's list, what is left with size is the draw that binds
  nothing when nothing changed (processor time of the eight translating
  threads), and the planning of the 6,580 constant fills made cheaper.

## Fifth round: the two changes that were not built, and where the submitting thread's time is (2026-11-27)

### Why the two were "not buildable as designed", and what was tried instead

**Constant buffers read on the card.**

- The host wants a constant-buffer view to begin on 256 bytes; the title's
  constants are on 16. This tree reads them as raw buffer views instead, kept
  in a second set of descriptor slots beside the first ("raw twins"). That
  needs a view heap of 4.2 million descriptors. NVIDIA allows 1 million, so
  the twins do not exist on this card and the translator keeps real
  constant-buffer views.
- Tried next: the raw view in the constant's own slot, without a twin. Not
  sound either. The translator leaves some constant reads as real
  constant-buffer reads (those not through a table), and where a slot's kind
  is known only at run time one shader reads the same slot both ways. A raw
  view there would be read through the wrong kind of descriptor.
- Done instead (`host/card_steps.rs`): the planning of the 6,580 fills made
  cheaper where the result is provably the same. The search for which flight
  holds a fill's bytes is a binary search in a sorted index instead of a pass
  over every writer (always on; a unit test compares it with the old pass).
  With `VICTORY_CARD_STEPS_FAST=1`, a page the runtime's record shows as a
  view of physical pages counts as mapped without asking the kernel. A new
  log line splits the planning by part.

**Shader output kept on the card.**

- First design: protect the buffer's pages, bring the bytes back at the
  first touch. Not sound: the layer's own reads of title memory do not fault
  on a protected page, they take it as missing and read zeros, which a
  refresh would send up over the card's bytes.
- Second design: no protection; only buffers the title cannot read (a
  GPU-only resource it never mapped). Not sound: on the console the card's
  address of a resource is its address for the processor too, and this tree
  hands exactly that to the title (`resource.rs:3352`), for every resource.
  The memory also passes through the title's own allocation hook first. So
  "never mapped" does not mean "never read", and nothing but page protection
  can see such a read.
- What is left: `VICTORY_RESIDENT=count`, which counts. A proof is not to be
  had; only a test build that guards that one 21 MB buffer and counts the
  title's touches over a long play could say whether the risk is real.

### Where the submitting thread's time is (`VICTORY_STAGE_TIMES=1`, run 18)

New: `host/stages.rs` times every stage of a submission on the submitting
thread, by the wall clock and by the thread's own processor time
(`QueryThreadCycleTime`), and counts what it is blocked in. Per frame,
16 submissions:

| Stage | Wall | On the processor | Off it |
|---|---|---|---|
| Refreshes in front, on the threads beside (handing out, working, joining) | 15.0 | 9.8 | 5.2 |
| Copies in the card's memory | 9.5 | 7.8 | 1.7 |
| Title bytes under flights' writes | 8.0 | 5.4 | 2.6 |
| Asking the write watch | 6.2 | 5.3 | 0.9 |
| Planning steps done on the card | 5.4 | 5.1 | 0.3 |
| Planning the refreshes in front | 3.3 | 3.1 | 0.2 |
| Preludes of the lists | 3.2 | 2.4 | 0.9 |
| The heaps' records and the sweep | 2.8 | 1.3 | 1.5 |
| The lists' other steps | 2.4 | 2.1 | 0.3 |
| Flushes of refreshes | 2.3 | 1.7 | 0.5 |
| Waiting for the heaps' records | 2.1 | 0.0 | 2.1 |
| Waiting for flights | 2.0 | 0.1 | 1.9 |
| Sending | 1.9 | 1.6 | 0.3 |
| The rest | 3.0 | 2.6 | 0.4 |
| **In all** | **67.1** | **48.3** | **18.7** |

Blocked in, within those: joins with the threads beside 3.0 ms (42 times),
waits for the card or the landings 3.4, the guards' lock 1.7 (15 times), an
asking held by another 0.8, the journal's locks 0.5.

- **There is no hidden wait.** The 18.7 ms off the processor is spread over
  ten stages, the largest 5.2 ms where work is handed to and joined from the
  threads beside. That is why priority and a core of its own changed nothing.
- **There is no large stage either.** The largest is 15 ms; the others are
  2 to 10.
- Planning the card's steps, by its new line: 1.4 choosing, 0.9 what holds
  the bytes (1,604 looks), 1.4 the list, 1.0 the slots. With
  `VICTORY_CARD_STEPS_FAST=1` 466 of 503 pages a frame are answered without
  the kernel, and the planning is 0.1 ms shorter (run 19: 70-71 ms at the
  end against 71-74; within what one run shows).

### What follows from it

Nothing short of restructuring takes this thread from 67 ms to 33:

1. **Two stages on two threads.** Asking, title bytes under flights and the
   refreshes (about 42 ms) on one; copies in the card's memory, planning,
   heap records and sending (about 23 ms) on the other. The frame would be
   as long as the longer stage. It needs processor time that is not there
   today, so:
2. **Less work on the eight translating threads first** (259 ms a frame): a
   draw that changes nothing binds nothing.

## Sixth round: the two restructurings, and what the translating threads really do (2026-11-27)

### What was built (both off unless set; the launcher sets neither)

**`VICTORY_BIND_SKIP=1`** (`draw.rs`, `list.rs`, `list/thin.rs`): a memo per
list of what the last bind was made from. A stage whose pipeline, heaps,
roots and the list's epoch are as at the last bind keeps its tables; a plain
draw with nothing changed at all skips the bind. Anything else (a call that
is not a setter, a copy, a reset, a moved epoch) takes today's path.
With it, **`VICTORY_BIND_TIMES=1`**: time and count per kind of list call
and per part of a bind, every 5 seconds.

**`VICTORY_TWO_STAGE=1`** (`host/early.rs`, `watch.rs`, `host.rs`,
`queue/behind.rs`): a thread of its own makes the next submission's
write-watch asking while the submitting thread sends the present one. The
full split (preparing N+1 beside sending N) is not sound in this code:
planning N+1's card steps needs what N publishes only once it is sent; the
refreshes of N+1 write the copies' processor sides, and N's take of changed
bytes takes every copy's, not only N's own; the sweep wants nothing in hand.

### Measured (runs 20-23, one each, both timers on)

| Run | Switches | Last 67 s | At the end | Translating, all threads |
|---|---|---|---|---|
| 20 | none | 12.6 fps | 73 ms | 283.9 ms |
| 21 | `VICTORY_BIND_SKIP=1` | 12.9 fps | 71-73 ms | 272.0 ms |
| 22 | `VICTORY_TWO_STAGE=1` | 13.2 fps | 70-72 ms | — |
| 23 | both | 13.2 fps | 71-72 ms | — |

- **Bind skip:** no draw skipped its bind whole; 268 of 8,274 binds ran in
  part (457 of 10,984 stages kept their tables). The title changes something
  before nearly every draw. 12 ms of 284.
- **Two stages:** 4.8 askings a frame made beside, 1.0 taken (the others
  were for other lists, or no longer stood). The submitting thread's sum went
  from 67.1 to 64.3 ms.
- No error, no device lost, the picture as before.

### Where the translating threads' 284 ms go (run 20)

| | ms a frame | Count a frame |
|---|---|---|
| **Binds** | **221.5** | 8,373 |
| of them: tables | 188.7 | 13,687 asked for; 5,113 found in the list, **8,574 made** |
| ... making them | 119.9 | 14 µs a table |
| ... what each entry reads (`readable`) | 60.2 | **107,313 entries**; buffer refresh 35.8, texture upload check 13.5 |
| ... hashing records | 3.4 | |
| of them: head (pipeline, heaps, root signature) | 13.4 | |
| of them: root views | 12.3 | |
| Calls by kind: dispatches | 50.6 | 3,263 |
| draws | 29.3 | 736 |
| "the rest" (the kinds not listed, where most binds are) | 196.9 | 6,271 |
| set-table, set-constants, set-pipeline, barriers | 6.0 | 24,000 |

- **The work is the making of 8,574 descriptor tables and the checking of
  107,313 entries, every frame.** That is 180 of the 284 ms.
- Only 35 of the tables made had been made by another list of the same
  frame, so sharing between a frame's lists would give nothing.
- What was not measured: how many of those 8,574 tables are the same as one
  made **the frame before**. A scene's materials do not change from frame to
  frame, so most are likely to be. A table kept from frame to frame (with
  the slots it lies in) would be found, not made.

### A note for the lighting, later

Screenshots of the same run differ with time: the cell scene is washed
orange for its first 40 seconds and has natural colours from about 110
seconds on (run 20); the diner is dark in one run and lit in another at a
different moment of the scene. The light arrives late rather than wrong.

## Seventh round: why tables cannot be kept, and what making them costs (2026-11-27)

**Tables kept from frame to frame: not possible with today's settings.**
A table is made anew only when it holds a constant buffer (8,244 of the
8,691 made a frame do). That constant buffer's view points into the scratch
memory of the one list that made the table, filled at that list's
submission, so the table cannot serve another list; and the record of a
constant view carries its address, which the title allocates anew every
frame. Measured: 0 of the tables made were made the frame before with the
same records, 40 in the last 8 frames. Only renderer patch 5 (constants read
in place) would change that, and it does not work on NVIDIA.

**Built instead:** `VICTORY_READY_MEMO=1` (`draw.rs`): a shader-resource
view a list already made readable at the same epoch is not made readable
again. Off unless set. And more of `VICTORY_BIND_TIMES=1`.

### Measured (runs 24 and 25)

| | Run 24 | Run 25, `VICTORY_READY_MEMO=1` |
|---|---|---|
| Frame at the end | 73-74 ms | 72-73 ms |
| Translating, all threads | 307.0 ms | 297.5 ms |
| Entries made readable | 110,544 in 53.6 ms | 77,266 in 47.2 ms (26,576 left out) |

### What the translating threads' time is, to the call

| | ms a frame | Count |
|---|---|---|
| `EXECUTE_INDIRECT` calls (where nearly all binds are) | 185.2 | 4,737 |
| dispatches | 59.0 | 3,223 |
| draws | 27.5 | 733 |
| closing and resetting lists | 15.5 | 204 each |
| texture copies | 10.3 | 5 |
| **Inside the binds: making tables** | **146.8** | 8,691 tables |
| ... the list's own views copied into the table, one host call each | **86.7** | **50,464** (1.7 µs each) |
| ... constant-buffer views over scratch | 10.7 | 12,363 |
| ... views made from their description | 4.7 | 5,488 |
| ... taking the slots | 1.9 | |
| Inside the binds: entries made readable | 53.6 | 110,544 |

- **The largest single item in the whole layer is 50,464 one-descriptor
  copies a frame, 87 ms.** They are done one host call at a time. One call
  per table with all its ranges is the next change.
- The memo saves about 6 ms of 300 and nothing of the frame.

### Where this leaves the frame

Seven rounds have taken about 5 ms from the frame (75 to 70-73 ms) and
some 40 ms from the processor's total. The frame is as long as the
submitting thread's work, 64-67 ms in fourteen stages with none above
15 ms, and its stages cannot be run side by side as the code keeps its
state today. What shortens it further is a rewrite of how changed bytes are
tracked per submission, so that two submissions can be prepared at once.

## Eighth round: one host call per table changes nothing (2026-11-27)

**Built** (`descriptor/host.rs`, `draw.rs`; off unless set):
`VICTORY_COPY_BATCH=1` gathers a table's descriptor copies into one host
call with joined ranges, and lets a thread keep the views of its last four
recordings instead of one. `VICTORY_READY_MEMO=1` now also skips the walk
over a found table's entries when they were walked at the same epoch. No raw
twin is made any more where the heap has none (the same result, always on).

| | Run 26 | Run 27, both switches |
|---|---|---|
| Frame at the end | 72-74 ms | 71-74 ms |
| Translating, all threads | 298.3 ms | 294.4 ms |
| The list's own views copied into tables | 77.3 ms in 49,384 | 76.6 ms in 48,527 |
| Entries made readable | 107,673 in 48.1 ms | 63,687 in 44.3 ms |
| The process, all threads | 654 + 53 ms | 654 + 55 ms |

- **The copies cost the same with a sixth of the host calls**, so the
  1.6 µs an entry is not the host call. By reading it is the layer's own
  work per entry: a lock per slot, a reference taken on the resource the
  slot now shows, and the resource it showed before put on a queue under a
  global lock. 16,400 views a frame are also made anew in the threads'
  heaps, with or without the longer memory.
- 44,000 fewer entries are walked and the time for them falls by 4 ms: the
  entries left out were the cheap ones.
- The processor's total did not move.

## Ninth round: the submitting thread as two stages, built and measured (2026-11-27)

The plan of `analysis-8gb-findings.md`, section 7, steps 1 to 5. Off unless
set; the launcher does not set it.

- `VICTORY_PIPE=1`: a submission is prepared and sealed into a packet on the
  preparing thread and sent by a thread of its own ("victory-send").
- `VICTORY_PIPE=2`: the same packets, each sent at once on the preparing
  thread (the new order without the second thread).
- Files: `host/pipe.rs` (new: the queue of two packets, the sending thread,
  drains, counters, a 2-second watchdog), `host.rs` (`card_before` split
  into the take and the recording; packets in hand counted wherever the
  flights' written ranges are rebuilt; signals queued behind packets),
  `shadow.rs` (runs taken by a packet noted under a provisional number and
  renamed when sent; a unit test), `host/card_steps.rs`, `host/stages.rs`,
  `queue/behind.rs`.

### Measured (runs 28-30, one each)

| Run | Switch | Last 68 s | At the end | Preparing thread | Sending |
|---|---|---|---|---|---|
| 28 | off | 13.0 fps | 70-72 ms | 69.5 ms | — |
| 29 | `VICTORY_PIPE=2` | 12.9 fps | 71-72 ms | 60.8 + 5.9 ms | on the same thread |
| 30 | `VICTORY_PIPE=1` | 13.3 fps | 69-71 ms | 64.6 ms | 8.0 ms on its own thread |

- **It works as built:** 15 packets a frame sealed and sent, the preparing
  thread waits 0.3 ms a frame for the sending one, one drain a frame (the
  present). No device lost. "Signals before their packet": 0.
- **It gives about 1 ms.** The sending is 8 ms, not the 9-10 planned, and
  the preparing did not shrink by it: 64.6 ms against 67 before, because
  the sealing and the bookkeeping of packets in hand are new work there.
  The plan's 56 ms for the preparing stage was too low.
- **One fault caught by its own check:** once in the run, "a host list was
  taken for reuse while a packet in hand holds it". That is the path to a
  lost device and has to be found before this switch is used.
- The fetch check's count of pieces "not what their flight ended with" was
  5.3 a frame against 3.4 and 6.1 in the other two runs: no worse.

### Where this leaves the frame

Nine rounds: 75 ms to 69-73 ms. With the sending split off, what is left on
the one thread is 64 ms of preparing: the refreshes (about 21 ms with their
planning and flushes), title bytes under shader writes (8), asking the write
watch (6), planning the card's steps (5), the take (4), heaps, preludes and
steps (about 10), waits (4). All of it is the price of keeping a copy of the
title's memory in step with the card by watching and comparing. The code
this fork started from escapes that price by reading title memory in place
(renderer patches 1 and 5), which is what does not work on NVIDIA: in place
means over the bus, and patch 5 needs a heap NVIDIA does not allow.

## Tenth round: lighting tries, upstream pull requests, and why renderer patch 1 never ran here (2026-11-27)

### Five runs of 150 seconds (runs 31-35)

| Run | Change | Last 67 s | At the end |
|---|---|---|---|
| 31 | none | 13.9 fps | 72 ms |
| 32 | `VICTORY_AMBIENT=1.6` (twice the stand-in light) | 14.2 fps | 69-71 ms |
| 33 | `VICTORY_CARD_BUFFERS_MB=512` (half the buffer copies on the card) | **4.2 fps** | 240 ms |
| 34 | `-Ports 1` | 14.3 fps | 69-70 ms |
| 35 | `-Ports 1,5` | 14.1 fps | 70-71 ms (3 fps for the first minute: new shaders, pipelines compiled again) |

- Halving the card's buffer memory costs two thirds of the frame rate. The
  1 GiB of buffer copies on the card is what this branch's speed rests on;
  no room for textures is to be had there.
- `VICTORY_AMBIENT_SETTLE` already goes by the clock (250 ms), so it is not
  what makes the light arrive late.
- **Renderer patches 1 and 5 changed nothing because patch 1 never engaged.**
  The log: "renderer port 1: title memory not in place, a copy as before ...
  refused by the host: interface not supported (0x80004002)", and every
  5 seconds "0 regions of the title's graphics memory in place". This is the
  patch that took the RX 7900 XTX machine from 57-75 ms to 45.

### Why it is refused, and what the probe says (`VICTORY_INPLACE_PROBE=1`, run 36)

Patch 1 opens a part of the title's memory as a heap with
`OpenExistingHeapFromAddress1`, which needs the device interface
`ID3D12Device13`. That comes with Microsoft's Agility SDK; the D3D12 that
ships in this Windows 11 (build 22000) does not have it, and this tree
bundles no Agility SDK. So it is the Windows runtime, not the NVIDIA driver.

The probe on this card:

| | |
|---|---|
| `ID3D12Device3` / `ID3D12Device13` | yes / **no** |
| Private memory opened whole (`OpenExistingHeapFromAddress`) | works |
| Private memory opened in part (`...Address1`) | refused: no such interface |
| A section made reserved, as the title's page pool is today | refused |
| **A section made committed (`OpenExistingHeapFromFileMapping`)** | **works**: the card reads the view's bytes, the processor reads what the card wrote, also with the view read-only or unmapped |
| The card copying 256 MB out of memory opened in place | 40.4 ms |
| The same out of a shared buffer of today's kind | 40.4 ms |

- **Memory in place is no slower for the card than the copies in the PC's
  memory used today.** "In place is slow on NVIDIA because it crosses the
  bus" was a report, never measured here; the two cross the bus alike.
- So patch 1 can work on this PC by a way that needs only the old
  interface: the title's 185 MB graphics section made committed instead of
  reserved, and opened as a whole by its file mapping. That is the next
  change.
- What it should remove for the 174 MB constants heap: its copy on the card
  and the 11 refreshes of it a frame, the copy-back of what shaders write
  there, most of "title bytes under shader writes" (8 ms) and most of the
  card-step planning (5 ms). The 6,100 fills of table constants stay, as
  plain small copies: patch 5's part for them needs the raw twins NVIDIA's
  heap size does not allow.

### Pull requests taken from Belobug/VIctory-Belobug-AMD

A reading of the open pull requests there. Twelve applied cleanly and are
in, each as a commit of its author's:

| For | Pull requests |
|---|---|
| Coarse textures | #287 (a texture refused for want of memory is tried again after 500 ms, not never), #614 (the mapped tiles of levels-on-demand textures counted) |
| Picture | #577 (a compute program NVIDIA refused every frame runs), #565, #612 (translator fixes) |
| Frame | #437 (card steps: dependency levels by index), #440 (snapshots: a sweep over pending ranges), #434 (uploads planned in one scan), #548, #415, #413 |
| Diagnostics | #476 (`VICTORY_WC_STATS`) |

Still to merge by hand: #578 (16-bit buffer accesses: mouths move), #547
(late constant-buffer writes under card steps), #512 (idle textures let go
when the budget fills).

Looked at and not taken: #611 is in part this branch's own first commit
ported back (its author reached about 55 ms on an RTX 4060 Ti 8 GB with a
Ryzen 5 7600X, per-view copies off as here; it does not make them fast or
right). #477 keeps shader writes into write-combined memory on the card by
evidence (a census of the title's reads), not proof; it would not cover the
largest buffer here.

**Measured with the twelve in (run 36, 300 s):** 14.6 fps, 68-69 ms a
frame at the end (72 before), textures refused 440 passes (740 to 1,659
before). No error, no device lost. The shaders were translated again
(172 s) and the pipelines compiled again in this run.

## Eleventh round: renderer patch 1 made to engage, and what it shows (2026-11-27)

**Built** (`xmem.rs`, `port.rs`, `inplace.rs`; only with `VICTORY_PORT_CONSTANTS=1`,
which the launcher does not set): the title's 185 MB section of 32-bit
graphics pages is made committed, and where the device has no
`ID3D12Device13` it is opened once as a whole by its file mapping, each
buffer placed at its offset in it. `VICTORY_PORT_SECTION=0/1` forces the way.
A unit test on the software adapter. It engages on this card: no error, no
device lost.

| | Run 36, patch 1 off | Run 37, patch 1 on | Run 38, on, `VICTORY_PLACED_ORDER=1` |
|---|---|---|---|
| Frame at the end | 68-69 ms | 163-169 ms | 166-170 ms |
| Submitting thread, wall / on the processor | 67 / 48 ms | 163 / 31 ms | — |
| Planning the card's steps | 5.4 ms | 0.6 ms | |
| Title bytes under shader writes | 8.0 ms | 1.5 ms | |
| Copies in the card's memory | 9.5 ms | 3.8 ms | |
| Waiting for flights | 2.0 ms | 115.9 ms | |
| The card with work of ours queued | about 61 ms a frame | about 148 ms | about 154 ms |

- **The processor's side does what it did on the AMD machine:** the
  submitting thread's work falls from 48 to 31 ms.
- **The card's side does not:** the card has work for 148 ms a frame instead
  of 61. With the heap in place the skinning passes write, and every
  skinned draw reads, the PC's memory over PCIe 3.0 x8. (Inferred from the
  card's clock; no pass is timed.) One fill a frame is refused its place on
  the card and waits for all of it; removing that wait would leave the 148.
- The earlier probe's "256 MB copied out in 40.4 ms either way" is a
  straight copy; it says nothing of many small reads and writes.
- So on this card patch 1 is a loss as it stands. A split of the heap (the
  constants the processor writes in place, what shaders write kept in the
  card's memory) would need the two ranges known; the title's heap is one
  buffer.

**What it says about the frame as a whole.** In the ordinary run the card
has work queued for about 61 of the frame's 70 ms and draws 58 W of its 145.
A card that is busy and cool is waiting, most likely for memory that is not
its own: 9.3 GB of the PC's memory is shared with it (the windows of title
memory, upload buffers), 68 MB a frame is fetched and 80 MB sent up. Halving
the buffer copies kept on the card (run 33) took the frame from 72 to
240 ms. So the frame is tied to how much of what the card reads lies in its
own 8 GB, and to the link; on a 16 or 24 GB card on PCIe 4.0 x16 neither
binds. This corrects the earlier statement here that the card is "not the
limit": the submitting thread and the card are about equally long, and
shortening one alone will not shorten the frame.

## Twelfth round: what the card does with its time (2026-11-27)

**Built** (`host/card_times.rs`, `VICTORY_CARD_TIMES=1`, diagnostics builds,
off unless set): timestamps on the card between the lists of a submission
by kind, and a count of what the lists may read by where it lies.

### The card's 60 ms a frame (run 39)

| On the card | ms a frame |
|---|---|
| **The title's own lists** | **52.5** (207 lists) |
| Title bytes sent to the copies in the card's memory | 4.2 |
| Compares after the lists | 2.1 |
| Preludes (texture uploads, transitions) | 0.7 |
| Hash passes, steps on the card | 0.3 |
| Together | 59.8 of the 61.4 ms the card has work queued |
| Fetches of what shaders wrote (a copy queue, beside) | 9.9 |

What those lists may read each frame: 479 copies in the card's memory
(823 MB), and 368 windows of title memory in the PC's (1,569 MB, 762 MB from
the first byte read to the last). Card copies are given out first come,
first served and never taken back.

- **The layer's own work on the card is about 7 ms. The title's drawing is
  52.** The 832 MB hashed a frame costs 0.15 ms.

### What does not shorten the title's 52 ms

| Run | Change | The title's lists | Frame at the end | Textures refused |
|---|---|---|---|---|
| 39 | none | 52.5 ms | 70-72 ms | 440 |
| 40 | `VICTORY_CARD_WINDOWS_MB=512` (windows on the card) | 47.0 ms | 70-71 ms | 1,458 |
| 41 | `VICTORY_CARD_WINDOWS_MB=1024` | 45.9 ms | 73-75 ms, the card over its budget | 1,679 |
| 42 | Series X profile, output 1280x720 | 45.8 ms | 66-68 ms | 5,400 |
| 43 | Series X profile, output 960x540 (not a mode the title has: 4K targets) | 112 ms | 144-147 ms | |

- Windows in the card's memory take 6 ms off the card and the same amount
  of room from textures; the frame does not move.
- **Fewer pixels do not shorten it:** 720p is as long on the card as 1080p.
  The card is not held up by shading pixels.

### Which of the title's lists (`VICTORY_GPU_TIMING=1`, run 44)

That setting waits for every list, so the frame is 211 ms and only the
shares count. Of 60 ms attributed over twelve groups of submissions, the
longest are 11.2, 7.5, 5.9, 4.4, 3.8, 3.3 and 3.2 ms, and **their pipelines
are almost all compute programs**; the groups that draw (mesh and pixel
programs) are 5.4, 4.7, 3.8 and 3.2 ms.

- So most of the card's time goes into the title's compute passes, which
  is why the resolution does not matter.
- Those programs are the console's, translated: 64-lane wave programs run
  on a 32-lane host, 22,565 groups of indirect mesh dispatches asked a
  frame. Whether they are slow by how they are translated or by what they
  read is the next thing to measure, per pipeline.

### Where this leaves the 30 fps

Two things of the same length set the frame: the submitting thread (about
67 ms) and the card (about 60 ms, 52 of it the title's own lists). On the
RX 7900 XTX machine the same lists take about 36 ms. Reaching 33 ms needs
both halved; neither the pixels nor the layer's own card work is where the
card's time is.

### The title's lists by pipeline (run 45, `VICTORY_CARD_TIMES=1` extended)

A timestamp on the card wherever the bound pipeline changes (about 3,500
times a frame), without making the run wait for anything.

| | ms a frame |
|---|---|
| Between pipeline stamps | 36.0 |
| ... compute programs | 16.3 |
| ... mesh programs | 16.9 |
| ... vertex programs | 2.8 |
| The 25 longest pipelines together | 16.9 (47 %) |
| The longest single one (a mesh program, 244 indirect draws) | 2.3 |

- **No program stands out.** The longest is 2.3 ms, the 25th is 0.24 ms, and
  the other half of the time is spread over hundreds more. There is no
  shader to translate better and win the frame.
- Compute is not most of it after all: compute and mesh programs are even.
  (The earlier grouping by submission put whole groups under "compute"
  because compute programs were the most numerous in them.)
- The draws do read memory that is not the card's: of the views bound by the
  longest mesh pipelines a quarter to four fifths lie in the PC's memory
  (windows of title memory). Putting windows on the card took 6 ms off
  (runs 40, 41) at the price of textures.
- How a 64-lane console compute program runs on NVIDIA's 32 lanes: mostly
  as plain 32-lane waves that take their threads from a counter (cheap);
  where code crosses the two halves, as two waves that exchange through
  shared memory with barriers. No loops over lanes, no extra dispatches. On
  the RX 7900 XTX leaving the barriers out was worth 0.1 ms; here it is not
  measured, and compute as a whole is 16 ms.

So the card's time is many small pieces of work, each with its own pipeline
and tables, not a few heavy ones, and it does not depend on the pixels. That
is the shape of the title's frame; the layer adds the reads from the PC's
memory and about 7 ms of its own.
