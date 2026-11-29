# What was found: where a frame's time and memory go, and what could be done

2026-11-27. Tree `VIctory-Belobug-AMD`, branch `a-publier` at `4eb6cfd` plus
the changes listed in `run-8gb-nvidia.md`. Machine: Ryzen 7 5700 (8 cores,
16 threads), RTX 5060 8 GB on PCIe 3.0 x8, 64 GB RAM. Scene: the first
minutes of the prologue, started by `scripts\play-8gb.ps1`.

This file is the analysis only. Nothing in it is done unless it says so.
Seven readings of the code were made against the logs of runs 6 and 9, each
by a separate reader. "Measured" means the number is in the log; "derived"
means computed from such numbers; "guess" means an estimate by reading.
File and line numbers are of the files as they stood on that day.

**Open problem before any of this is acted on:** the picture of the present
build is not right (colours and lighting; see `run-8gb-nvidia.md`). The
changes made so far are to be checked against the unmodified code first.

---

## 1. The frame as measured (run 9)

73.6 ms a frame, 13.6 fps. The title is capped at 30 fps (33 ms).

### 1.1 The submitting thread: 69.5 ms, one submission after the other

| Step | ms | What it is |
|---|---|---|
| Refreshes of buffer copies | 18.0 | 10,415 refreshes in 34 flushes; 9,359 known to copy nothing. Texture refreshes are in this figure too (6.3 ms of thread time) |
| Other steps in the lists | 10.3 | Not split by the log: planning the fronts, the loop over 22,678 steps, shader-write steps, texture refreshes outside the flush, the lists' preludes |
| Copies in the card's memory | 9.0 | 31 MB sent up in 41,135 ranges; 12,701 pieces compared on the card |
| Asking the write watch | 7.5 | 218 kernel askings; 10,400 pages found written |
| Title bytes under shader writes | 7.2 | 163 stale pages, 43,698 changed runs, 2.1 MB |
| Planning steps done on the card | 5.8 | 6,580 fills |
| Waiting for flights | 3.5 | 0.07 waits a frame of about 50 ms each |
| Descriptor heap records | 5.0 | |
| Sending the lists | 2.4 | |

Of the 69.5 ms the thread is on the processor for 52 ms (38.0 user + 8.7
kernel inside submissions, 5.2 between them). The other 17-20 ms it is
waiting or pushed aside; only 6.6 ms of that is counted as waiting.

### 1.2 Beside it

| Thread | ms | |
|---|---|---|
| Copy-back thread | 46.0 | 20.0 merging what was fetched (65.8 on four threads), 16.7 waiting for fetches, about 9 guards and read-backs; idle 20.9 ms with nothing to land |
| The layer's eight translating threads | 31-38 each | 38,966 list calls, 231 ms together |
| The card | 4.7 "on the GPU" | 82 % busy; idle 12.3 ms a frame behind the submitting thread |

### 1.3 The processor as a whole

693 ms of processor time a frame (644 user + 49 kernel): about nine threads
always busy on eight cores.

| Who | ms a frame | |
|---|---|---|
| Translating list calls (8 threads) | 259 | measured; contains the 231 ms called "recording" |
| Submitting thread | 52 | measured |
| Copy-back thread | about 29 | derived (46 less 16.7 waiting) |
| Its helpers | about 46 | derived |
| Pass over the heap's views beside the recording | about 18 | measured |
| Heap records | about 20 | measured |
| Wide pool (refreshes on several threads, bytes under flights) | about 15 | guess |
| Other helpers | about 10 | guess |
| **The layer** | **about 455** | |
| **The title's own code** | **about 240 (± 50)** | by subtraction |

- Sixteen logical processors give the work of 10 to 11 cores: about 350 ms
  in a 33 ms frame. With 240 ms for the title, the layer may use about 110.
  It uses 455.
- Nothing spins. Every pool sleeps on a condition variable or an event
  (`shadow.rs:1566`, `land.rs:252`, `list/thin.rs:314`, `host.rs:3467`,
  `host.rs:3612`). The wide pool's spin is off unless `VICTORY_WIDE_SPIN` is
  set. `VICTORY_CARD_AWAKE` costs about 1 ms a frame.
- The guards' lock: 318 waits and 68.6 ms a frame over all threads, close to
  the 323 guard faults a frame. The waiters sleep; they are probably the
  title's threads in fault handlers, which is the title's wall time lost.
- Nothing is pinned on this processor: the code that keeps "fast" cores
  returns early when all cores are alike (`cores.rs:263`, `cores.rs:114`),
  so `VICTORY_LANE_CORE` does nothing here. The submitting thread runs at
  ABOVE_NORMAL (`queue/behind.rs:766`), while `VICTORY_TITLE_PRIORITIES=0`
  lets the title's own priorities through.

### 1.4 What the log's numbers do not mean

- "82 MB copied" a frame counts pages compared and left alone
  (`shadow.rs:4510`). Really copied: about 42 MB, which is the 10,373 pages
  of 4 KiB found written.
- "copied from ... MB/frame" counts each range's length, not bytes moved
  (`copystat.rs:343`): 1,994 MB a frame for the heap is 10.9 refreshes of
  183 MB.
- "what shaders wrote put into title memory: 212 MB" divides five seconds'
  bytes by one second's frames (`host.rs:9467`, `host.rs:9596`). About 45 MB.
- "waiting for the submission lock 11.2 ms" is planning, waits for flights
  and the sweep (`host.rs:5799`, `host.rs:5803`). The lock costs 0.0 ms.
- The "recording threads" are the layer's translating threads
  (`list.rs:152`, `list/thin.rs:308`), not the title's. What a list call
  costs the title's own thread is a few words appended and is not measured.
- "about 1,050 refreshes that copy" is only those not known to copy nothing;
  how many really copy is not counted.

---

## 2. Changes that could give much

### 2.1 Shader output that only the card uses stays on the card

- **Now.** 1,150 pieces (67 MB) are fetched from the card a frame and 44 MB
  merged into title memory. 47.5 MB of it comes from copies nothing was ever
  sent up to. The three largest: `0x14dd0fe0000` (21 MB, 320 pieces),
  `0x960710000` (10.5 MB), `0x963410000` (3.7 MB). Each shows "0.00 MB up"
  in every traffic line of the run: the title's processor never wrote them
  after they were made.
- **Who made them.** The two at `0x96...` lie in a region asked for with the
  write-combined protection bit (0x400). The 21 MB one is above 2^40, the
  memory of a committed resource (`resource.rs:1008`, `xmem.rs:359`); nothing
  records its kind.
- **Whether the title reads them is not known.** Pages are only ever trapped
  on writes (`watch.rs:3954`); there is no read-fault mechanism.
- **Who else needs the bytes in title memory:** the refresh (it reads what
  was landed again: "37.1 MB held already and left"), other host copies over
  the same memory (buffers are keyed by start and resource,
  `shadow.rs:5251`, so bytes reach an alias only through title memory; not
  countable from this log), and the layer's own copies and texture uploads
  done by the processor.
- **Change.** Mark a copy in the card's memory "resident" when it is whole
  4 KiB pages of private write-watched memory, nothing was ever sent up, and
  no other live copy overlaps it. Leave its ranges out of the card plan
  (`host.rs:4844`): no snapshot, no compare, no fetch. Make its pages
  no-access. A read or write fault there, or one of the layer's own reads,
  demotes the copy: one fetch and landing, protection restored, the present
  way from then on.
- **Rules to keep.** A landing is finished before a fence is signalled
  (`host.rs:5086`, `land.rs:19`). No whole-page send over the card's bytes
  (`shadow.rs:2117`). Processor steps wait for shader-written ranges
  (`host.rs:2943`). A copy is never dropped or rebuilt from stale title
  memory without landing first.
- **Gives (derived).** Copy-back thread 46 to about 18 ms. About 45 ms of
  processor time a frame. About 5 ms less re-reading on the refresh side
  (2.38 and 2.51 ms measured for two of the buffers).
- **Risk** medium-high: an exception path on the title's threads, and the
  aliases. About 300 lines in `shadow.rs`, `host.rs`, `watch.rs`,
  `resource.rs`, `xmem.rs`.
- **To settle first.** A diagnostics mode that puts a guard on landed pages
  of candidate copies and counts reads and writes by site; a count of bytes
  per landing that another live copy covers; the kind of allocation in the
  line "a buffer's host copy is in the card's memory".
- **The write-combined skip tried in `cool_fox` (`VICTORY_SKIP_WC`) is not
  safe.** It misses the 21 MB buffer; `0xac6160000` is write-combined, 50 MB,
  and written by the title at 8.5 MB a frame; it has no protection against a
  read, an alias, or the layer's own steps.

### 2.2 A draw that changes nothing binds nothing

- **Now.** `bind` (`draw.rs:1545`-`1822`) runs over every stage on every
  draw. It hashes every record of every table (`draw.rs:3490`); checks every
  entry (`draw.rs:4392`: a buffer refresh, a texture upload check, state and
  twin, each behind a lock); looks vertex and index buffers up under a
  global lock (`draw.rs:1481`); looks the pipeline up three times. Made
  tables are kept per list only, so each of 203 lists makes them again.
  38,966 calls cost 6.6 µs each on average; a draw probably about 45 µs
  (guess).
- **Change.** Skip `bind` when pipeline, roots, heaps, vertex and index
  views and the list's epoch are as at the last draw (the check at
  `draw.rs:3501` already does this for tables). Share made tables between
  the lists of a frame.
- **Rules to keep.** What the card reads stays as it is until the list has
  run (`list/thin.rs:20`). The epoch rule (`host.rs:6640`). Refreshes are
  already deduplicated per list (`host.rs:7224`).
- **Gives.** 100 ms or more of processor time (guess). It does not shorten
  the frame by itself, but it is the main lever on the total.
- **Risk** medium, two files. Timers first: time per kind of call in
  `translate` (`list/thin.rs:713`), and `bind` split into tables, entries
  and buffers.

### 2.3 Constant buffers read where they are on the card

- **Now.** A constant buffer in a draw's table is on 16 bytes in the title
  and the host wants 256. So the processor copies its bytes into upload
  memory at submission (`draw.rs:3641`): 6,580 "fills" a frame. The
  constants lie in the 174 MB heap, which eleven skinning passes a frame
  declare written whole, so every fill counts as blocked behind flights.
  `take_steps` (`host/card_steps.rs:686`-`860`) then plans them on the card:
  a pass over every step, rounds of planning, a scan of all flights' ranges
  per place, kernel reads per page, one copy per place, 6,580 descriptor
  writes.
- **Change.** Renderer patch 5 reads constants as raw views on 16 bytes
  (`port_cbv.rs:1`). Its in-place branch (`draw.rs:3629`) accepts only
  memory read in place, which crosses the bus on NVIDIA. Let it also take
  the heap's copy in the card's memory, with a refresh step for the range.
- **Rules to keep.** The queue-order argument of `host/card_steps.rs:36`;
  16-byte alignment; the refusal for unmapped pages.
- **Gives (derived).** 9-10 ms of the submitting thread: planning 5.8, waits
  3.5, part of "copies and fills".
- **Risk** medium: it changes how shaders are translated, and raw loads on
  NVIDIA are not measured. 20-40 lines in `draw.rs` and a refresh hook.

### 2.4 The submitting thread on a core of its own

- **Now.** See 1.1 and 1.3: 17-20 ms off the processor, ABOVE_NORMAL,
  nothing pinned.
- **Change.** Let the core-keeping code reserve a core when all cores are
  alike; submitting and copy-back threads at HIGHEST. About 10 lines.
- **Gives.** 7-14 ms of the frame (guess). Whether the lost time is
  preemption is itself a guess; a timer (thread cycle time against wall time
  per stage of `submit`) settles it.
- **Risk** low.

### 2.5 Shaders declare what they write, not the whole heap

- **Now.** "A view in a table 11.0x" a frame declares writes over all of
  `0x8060000+0xae00000` (174 MB). What is really written there: 2.78 MB in
  80 pieces. Every flight is "pending" over the whole heap, so: the merge of
  title bytes under shader writes (7.2 ms), the waits for fills, refused
  joins of submissions, and the stamp of 2.6 never answering.
- **Change.** Bound the declaration of a view in a table to what the shader
  can store to (analysis of store addresses, or a bound per view).
- **Gives.** 5-9 ms (guess). **Risk** medium-high; must stay conservative
  (`host.rs:2580`).

### 2.6 "Nothing new" by the gaps for buffers shaders write

- **Now.** `nothing_new` and `stamped_clean` answer "not clean" whenever a
  shader range is pending in the copy (`shadow.rs:4152`, `shadow.rs:4224`).
  The costly copies are all shader-written (the heap, `0x960710000`,
  `0xac6160000`, `0x14dd0fe0000`), so each of their refreshes takes the full
  path: the write-watch answer, a walk of 2,784 pages of 64 KiB, the parts.
  About 12 ms of thread time a frame.
- **Change.** Answer gap by gap, as `update` already does
  (`shadow.rs:4116`). Rules: `watch.rs:1392`, `watch.rs:1478`.
- **Gives.** 3-6 ms (guess). **Risk** low-medium, about 20 lines.

### 2.7 Smaller ones

| Change | Now | Gives | Risk |
|---|---|---|---|
| `VICTORY_PLACED_ORDER=1` | A fill that reads what a copy "at its place" writes makes the thread wait about 50 ms, once in 14 frames; the cut for it exists and is off (`host/card_steps.rs:86`, `463`) | up to 3.5 ms and a hitch | low, a setting |
| Landed pages are not read again | The refresh reads and compares what the copy-back just wrote: 37.1 of 38.3 MB the same (`shadow.rs:4455`). Put guards on a landing's blocks and mark the pages taken | 2-4 ms (guess); covered by 2.1 for the big buffers | medium |
| Bytes go up straight from the copies | 674 runs (28.9 MB) are copied into upload memory of their own first, 3.87 ms measured (`host/send.rs:195`) | up to 3.5 ms | medium, 60 lines |
| The heap copy's span as a union of ranges | The span is lowest to highest address: the whole heap each time (`host.rs:8059`) | unknown; needs a counter | medium |
| Fetch overlapped with the merge | The merge starts when the whole fetch has arrived (`host.rs:4994`) | landing 37 to 22 ms; 2-4 ms of the frame (guess) | low-medium, 60 lines |
| Host lists reset once | Reset when recycled, closed, then reset again by the translator (`list.rs:288`, `list/thin.rs:740`) | 5-9 ms of processor time | low |
| Pass over the heap's views | Each of 4,471 spans rebuilt from 88,671 views every frame (`draw.rs:957`) | 4-6 ms (guess) | low-medium |
| Reading title pages for a copy | Three passes through a scratch buffer (`shadow.rs:4352`) | 2-4 ms (guess) | medium |
| Two stages on two threads | One thread asks, refreshes, plans and sends. Shared state that blocks it: `self.submitted`, the journal's single standing asking (`watch.rs:1111`), `line().written` (`host.rs:5426`) | up to 20 ms, once the processor has time to spare | high, 500 lines |

---

## 3. Near their floor

- **The write watch (7.5 ms).** 1.4 µs for each page found written and
  reset (`watch.rs:893`); 10,400 pages a frame. 4.9 of the 5.5 ms of kernel
  time is in the 1.7 askings a frame of a millisecond or more. Asking early
  and asking without reset were tried upstream and gave nothing.
- **Joining submissions.** 28 parts are 16 host submissions; all but the
  sending is done once per group. A join is refused for: 8 parts already;
  more than 48 lists; a title buffer copy or host run in the next part; a
  step that reads what the group declares written; a wait not met; a present
  (`queue/behind.rs:554`, `host.rs:3300`). A whole frame joined: 1-3 ms.
- **The number of flushes.** Sixteen are one per preparation, the rest
  before copies and runs. The cost goes with the items, not the flushes.
- **The processor's own copying.** Already by the 4 KiB parts written.
- **Comparing and hashing on the card.** Only over ranges shaders declare,
  hashes only for copies with a declared write (`host.rs:4467`,
  `host.rs:4493`). The cost is the card's, which has time to spare.
- **The merge of what was fetched (20 ms).** About 270 MB of memory traffic
  for 44 MB that change; only fetching less shortens it. The fetch itself
  runs at 4.0 GB/s, what this bus carries.
- **The 41,135 ranges.** Already batched: 674 large runs as one copy each,
  the 40,400 small ones as 211,510 (offset, word) pairs stored by one pass
  per copy (`host/send.rs:30`).

---

## 4. Memory

### 4.1 The card (7,040 MB budget, 6,669 in use in run 6)

| What | MB |
|---|---|
| Texture blocks (209 of 16 MiB) | 3,344, holding 1,831 |
| Render targets and other copies the host writes | 1,311 |
| Buffer copies | 1,017 |
| The rest (heaps, twins, driver) | about 1,000 |

- 1,513 MB of the blocks is free and held: a block returns to the card only
  when nothing is left in it. The sweep lets idle textures go and frees
  nothing by it, so the card stays at 95 % and textures are refused (952
  passes).
- Done: the fullest block first (`VICTORY_POOL_FULLEST`), which stops sparse
  blocks being refilled. Not done: moving textures in use out of a sparse
  block (a copy on the card and every descriptor that shows it written
  again).
- Small textures lie at multiples of 64 KiB unless `VICTORY_POOL_SMALL=1`
  (up to 60 KiB lost each). Two device losses with 4 KiB placement are noted
  in `pool.rs`; left as it is.

### 4.2 The PC (23,090 MB private; 33 GB free, so not the limit here)

| What | Now | Idea | Saving | Risk |
|---|---|---|---|---|
| Windows of title memory outside buffers (`shadow.rs:5572`) | 1,319 windows of 4 or 8 MiB, 5,832 MB over 4,792 MB of title memory; 2,417 MB never copied (committed zeros); none ever let go, since every heap slot holds its resource | One sparse mirror, a page of backing per title page mapped at the first copy; windows are ranges in it | about 3 GB, up to 4.5 | high |
| Host lists (`host.rs:4234`) | 2,086 alive, 1,641 preludes, each with an allocator at its high-water mark; reset only 64 submissions later; private bytes grew 2,312 MB as they were made | Allocators in a ring by submission | 1.5-2 GB | medium |
| Upload blocks (`pool.rs`) | 544-624 MB for 87 MB in use; a piece rests 2.5 s | Rest by submission number; a ring for one-time uploads | about 0.45 GB | low-medium |
| Lists' scratch memory (`host.rs:2007`) | 534 chunks, 418 MB | Given back when the card is done | about 0.2 GB | low |
| Shapes of placed views (`descriptor.rs:1094`) | 276,100 kept; a 58 MB table and about 40 MB of index | Leave the two filler words out of the key | about 0.09 GB | low |
| Shader containers (`pipeline.rs:81`) | 19,127, 189 MB, kept for ever | The hash alone for those translated | about 0.15 GB | medium |

- Why a window is 4 MiB: a view asked for without a length reads "to its
  window's end", and a finer grid (256 KiB) raised copying from 120 to
  350 MB a frame (`shadow.rs:5366`).
- The 1.35 million allocations under 4 KiB (274 MB) have no single source
  that was found.
- About 11.5 GB of the 23 GB is most likely the title's own memory.

---

## 5. Timers and counters to add before the larger changes

- Thread cycle time against wall time for each stage of `submit`.
- The unsplit 10.3 ms: front planning, texture refreshes outside the flush,
  the preludes, shader-write steps, the rest of the step loop.
- Per flush: the stamp pass, the asking, the wall time of the wide pass, the
  longest item and its copy.
- How many refreshes really copy, per copy.
- The 5.1 ms rest of "copies in the card's memory" and the 5.8 ms of
  `take_steps`, by part.
- One counter per reason a join is refused.
- For askings over 1 ms: the address and the pages found.
- The guards' lock waits by kind of thread.
- Processor time per title thread.
- Per kind of list call in `translate`, and `bind` by part.
- Reads and writes by the title of landed pages; bytes per landing that
  another copy covers.

---

## 6. What was already done from these findings

See `run-8gb-nvidia.md`, "Second round": the fullest block first, descriptor
slots by the run, only the written parts compared, the "nothing new" stamp.
Together about 2 ms of the frame; searching for slots 6.8 to 1.2 ms;
refreshes handed to other threads 9,721 to 4,038.

---

## 7. Plan: the submitting thread as two stages (not started)

Written after eight rounds of smaller changes left the frame at 71-73 ms
(`run-8gb-nvidia.md`). The frame is as long as the submitting thread's work.
This is the one change left that shortens that work's wall time.

### What it is

- **Stage A** (the present thread) prepares a submission and ends by
  **sealing** it: everything the sending needs is taken out of shared state
  into a packet that nothing changes afterwards (the command lists, the
  bytes taken out of the buffer copies into the submission's own upload
  memory, the declared writes, the changed runs, the heaps' records ended).
- **Stage B** (a new thread) takes packets strictly in order: records the
  copy and compare lists, executes, signals, enters the submission in the
  line of flights, tells the title's fences.
- B touches nothing A writes, so A can prepare the next submission while B
  sends the present one.

### Why it is sound without changing the write watch

Only stage A uses the write watch's standing asking. The bytes are taken out
of the copies at the end of A(N), before A(N+1) starts, so every changed run
belongs to submissions up to N and needs no tag. One gap has to be closed:
between A's take and B's numbering, a run is in neither the "changed" nor the
"sent" list, and a landing in that window would put older card bytes over
newer ones. The runs are noted as sent under a provisional number at the
take, and renamed by B.

### What stays in stage A, and so what it gives

Planning the card's steps and the waits for flights need the earlier
submissions' declared writes, which the packets carry, so they can stay in A;
but they are A's time.

| | ms a frame |
|---|---|
| Stage A | about 56 (planning 5.4, flights 2.0, heaps 2.8, asking 6.2, title bytes under writes 8.0, refreshes 15.0 + 3.3 + 2.3, steps 2.4, preludes 3.2, sealing 4.5) |
| Stage B | about 9-10 |
| Drains to serial (waits for flights, settles: 0.3-0.5 a frame) | 2-4 |
| **Frame** | **about 58-60, against 71-73 today (about 17 fps)** |

After it, stage A is the limit; what it needs next is narrower write
declarations over the 174 MB heap (8.0 + 2.0 ms), the refreshes' waiting on
the helper threads (5.2 ms), and the card planning (5.4 ms).

### Steps (each compiles, and is the same as today with the switch off)

| # | Step | Size | How it is checked |
|---|---|---|---|
| 1 | The packet as a value, sealed and sent on one thread still (`host.rs` `submit`) | about 250 lines | the fetch check's "not what their flight ended with" stays about 3.5 a frame |
| 2 | Provisional numbers for sent runs (`shadow.rs`) | about 40 | a unit test |
| 3 | Packets "in hand" counted wherever the flights' written ranges are rebuilt (`host.rs`, `host/card_steps.rs`) | about 80 | a counter that reads 0 while still serial |
| 4 | The lock split, and A drains B before any wait (`host.rs`) | about 60 | counters that read 0 while still serial |
| 5 | The second thread, a queue of two packets (new `host/pipe.rs`) | about 200 | **the first step with a gain**; wall time of A and B, waits, drains by reason |
| 6 | The early asking of round six removed | | |

### Risks, and what would show each early

- **Stale bytes on the card** from the gap above: the fetch check's counter,
  an upload-check run, step 2's unit test.
- **A lost device** from a list or allocator used again while still in a
  packet: an assertion where lists are taken for reuse.
- **A deadlock** between the two stages: B never takes A's locks; a warning
  after 2 seconds of either waiting for the other.
- **A fence told too early:** a counter of signals set while their packet is
  still in hand, which must read 0.

Two things were not verified by reading: whether the heaps' records tolerate
the next round beginning right after the seal, and whether the sending part
marks copies as being written.
