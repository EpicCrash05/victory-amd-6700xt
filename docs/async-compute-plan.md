# Plan: the title's compute queue on a host compute queue

Status: a plan, nothing built (2026-11-28). Why, what it touches, in what order, and what could go wrong.

## Why

On the 6700 XT with ray tracing (Series X, 2560x1440, `Play.cmd`), after runs 150-167:

- The card is ~94-97% busy; our own preparation leaves it idle only 2-3 ms a frame.
- The single biggest cost is the title's barrier groups: ~704 a frame, each recorded as a UAV barrier (every
  earlier shader write before anything after). Without them (unsafe, `VICTORY_BARRIER_TEST=groups`) the same
  scene runs 19.5 fps against 13.6 (runs 163, 165).
- ~220 of them can go safely (`VICTORY_GROUP_SKIP`, `VICTORY_GROUP_NARROW`) and that changes nothing (run 166):
  the ~480 left order real stores to buffers that the next dispatches read. They cost because the card drains
  between dependent dispatches with nothing else to run.
- On the console the title runs part of its work on a compute queue (`queue.rs`: "the title's compute queue waits
  for the depth the graphics queue draws"): while one queue drains at a barrier, the other has work. Here every
  queue's lists go to the one host `DIRECT` queue (`host.rs`, `Host::new`), in the order of the title's calls
  (`queue/behind.rs`, one `Lane` for all queues), so nothing fills a drain.

What it could give: some of the gap between 13.6 and 19.5 fps; how much depends on how much of a frame the
title puts on its compute queue, which is the first thing to measure (step 1).

## What stands in the way

Everything after the title's submit assumes one host queue and one timeline:

1. Host lists are `DIRECT` lists (`HostList`, allocators, `LAZY_HOSTS`, `LIST_IDLE_MOST`). A host compute queue
   runs only `COMPUTE` lists: the title's compute lists need host lists of that type, with their own pools.
2. Flights and the relay (`VICTORY_RELAY=2`): "settles", landings, `LATE_WAIT_LISTS` (lists in the air), bottom-
   of-pipe writes, late fence signals, all keyed by one fence on one queue. Two queues finish out of order.
3. Card copies of title memory (`shadow.rs`): refreshes before a list, compares and fetches after it, assume what
   ran before on the card is done when the next list starts. Across queues that holds only where a fence says so.
4. Texture states per list (`ensure_state`, preludes): a compute list may only use compute-legal states, and the
   prelude that moves a texture runs on the queue of the list it is for.
5. The title's cross-queue fence waits and signals (`queue.rs` `wait`/`signal`, `behind::wait`): today a wait
   holds the line; with two host queues it becomes a host `ID3D12CommandQueue::Wait` on a host fence that the
   other queue signals behind the matching flight.
6. The relay's segment-2 limit: two queues double the allocators in the air unless the limit is shared.

## Steps (each one a switch, off by default, measured before the next)

1. **Measure**: per title queue, lists and dispatches a frame, and card time (`VICTORY_GPU_TIMING` by queue).
   If the compute queue holds little of the frame, stop here.
2. **Compute host lists**: host lists created by the type of the title's list (`COMPUTE` for a compute queue's
   lists), their own idle pool. Still run on the one `DIRECT` queue (a compute list runs there too): no change in
   order, only the type. Check: same fps, same picture.
3. **Two lines**: `behind::Lane` keeps one line per title queue; each served in order; a title `Wait` on a fence
   another queue signals becomes a host queue wait on that queue's host fence at the flight that carries the signal.
   Still one host queue at the end. Check: same picture, no hangs (a wait for a signal never sent is the risk).
4. **Second host queue**: the compute line's flights go to a host `COMPUTE` queue with its own fence. Settles and
   landings per queue; card-copy refreshes and compares take the other queue's last fence as a dependency
   (conservative first: a cross-queue wait before any list that touches a copy the other queue may write).
5. **Narrow the conservative waits** from step 4 where the copies' write tracking proves no overlap.

Risks: hangs (cross-queue waits), device loss (a list on the wrong queue type, states illegal on compute),
artifacts (a copy refreshed under the other queue's writes). Each step is checkable on its own; step 4 is the
first that can be faster, and the first that can hang.

## Step 1, measured (run 169): not worth building

`queue.rs` now logs the title's submissions per frame by queue type. Run 169 (Series X, 1440p, ray tracing):
**direct 10.0 submissions (197 lists), compute 7.0 (7 lists), copy 0**. In a timing run (147, "the card's time by
what ran") the single-list submissions take ~2-3 ms each: the compute queue holds roughly 5-8 ms of an ~86 ms
frame, against 33, 15 and 7 ms for the biggest direct submissions. Overlapping all of it would give back a few
milliseconds at most (~5-8% fps), for the whole of steps 2-5 and their risks. Left at step 1.
