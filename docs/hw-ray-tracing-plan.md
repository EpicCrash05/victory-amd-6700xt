# Hardware ray tracing for the title's traces (fork `I:\Claude\VIctory-hwrt`)

Status: design, 2026-11-28. Nothing built yet in this fork beyond the copy.

## Why

With the title's ray tracing on, the RX 6700 XT runs ~13 fps at Series X 2560x1440 and ~17.7 at Series S 1080p,
against ~20 and ~25 without it (docs\run-amd-6700xt.md). Its traces are compute programs that walk the title's own
structures node by node, each node test emulated in DXIL (`emit/intersect.rs`), behind ~480 dependent barriers a
frame, at 112-256 VGPRs. The card's ray accelerators stand idle. A walk done by the card's own traversal
(`RayQuery`, DXR tier 1.1, which the 6700 XT has) costs a fraction of that.

## The idea: the walk short-cut at its first node test

The title's walkers (59 trace programs) keep their own stack and call the node test
(`image_bvh64_intersect_ray`) per node:

- box node: the instruction returns up to four child pointers, nearest first; the program pushes them;
- instance node (kind 6): the program reads the 128-byte instance itself, transforms the ray, goes on at the
  bottom level's root;
- triangle node: the instruction returns t's numerator, the denominator, and I and J's numerators; the program
  keeps the nearest hit (and for alpha-tested geometry tests the texture and may go on).

The emitter can answer differently without the program knowing, as long as the answers are ones the console
could give on some walk. So, per ray (lane):

1. At the ray's **first** node test (a hidden VGPR of the walk is 0; the same mechanism as `emit::bvh_page`'s
   hidden registers, `ir::effects`), the emitter runs a `RayQuery` against the host's mirror of the structures
   (below) with the ray's origin, direction and extent, and stores in hidden VGPRs: the instance node pointer of
   the hit, the triangle node pointer with its triangle (kind 0-3), and a stage (top / bottom / done).
2. **Box node tests** then return only the next pointer on the hit's path, the rest `NONE`: in the top level the
   hit's instance node pointer, in the bottom level its triangle node pointer; after that nothing.
3. **Triangle node tests** run as now (exact), so the program's hit, its distance and barycentrics are the
   console's arithmetic.
4. A miss returns `NONE` from the first box test: the program's stack empties at once.

A walk becomes about four node tests instead of dozens to hundreds, with no change to the 59 programs' own code.

Not exact, and to check by eye: the program's own culling (masks, flags, back faces) where the mirror does not
apply the same; alpha-tested geometry (the program rejects a hit after the texture test and would go on; with
the shortcut there is nothing left on its stack: a candidate ray query that hands the program each candidate in
turn is the exact form, later); rays that start inside a box.

## The mirror: DXR structures from the title's

The formats are known (docs\fork-ray-tracing.md, "The structures"):

- **Bottom levels**: a 64-byte header (dword 0 version and marks, 0x8000 bottom level; 3 the element count;
  10 the box nodes' offset; 12 the root pointer; 13 the elements' offset), triangle nodes of five vertices and up
  to four triangles (`bvh::TRIANGLE_VERTICES`).
- **Top level**: instances of 128 bytes at offset 13: a 3x4 matrix, id and mask, flags, the root pointer, the
  bottom level's address in 256-byte units.

Steps for the host (`crates/victory-gpu`, beside `memory.rs` which already knows where every structure is):

1. **Extract**: one compute pass per new or rebuilt bottom level reads its triangle nodes from the arena (on the
   card) and writes a vertex buffer (three positions a triangle) and a table triangle -> (triangle node pointer,
   kind). Static structures once (after rehydration), dynamic ones after each build or refit.
2. **Build**: `BuildRaytracingAccelerationStructure` per bottom level (static: prefer-fast-trace, compacted;
   dynamic: allow-update, refit with `PERFORM_UPDATE` when the title refits).
3. **Top level** each frame from the title's instances: transform, `InstanceID` = an index into a table of the
   title's instance node pointers, the mirror bottom level's address.
4. Bind the top level and the tables to the trace programs (root SRVs of our own, as `SLOT_MEMORY` is).

## The emitter

- DXIL ops for inline ray queries (SM 6.5): `AllocateRayQuery`, `RayQuery_TraceRayInline`, `RayQuery_Proceed`,
  `RayQuery_CommittedStatus`, `RayQuery_CommittedInstanceID`, `RayQuery_CommittedPrimitiveIndex`,
  `RayQuery_CommittedRayT` (and the geometry index), with the shader model and flags they need.
- The hidden VGPRs and their threading through the walk's loops: `ir::effects` already does this for
  `bvh_page`.
- Behind a switch (`VICTORY_BVH_HARDWARE=1`), per program hash at first (`emit::for_program`).

## Phases, each measured before the next

0. **Inventory** (diagnostics only): bottom levels static and dynamic, their triangles, top-level instances per
   frame, how many are rebuilt or refit a frame. Decides the cost of step 1-3 above.
1. **Mirror, unused**: extract and build the bottom levels, the top level each frame; check by tracing a few
   hundred rays both ways in a test pass (the emulated walk on the title's structures, `RayQuery` on the
   mirror) and comparing the hits.
2. **One program**: the shortcut in the screen-probe tracer (f22a76fcb967ee59, ~8 ms a frame) alone; picture and
   time.
3. **All trace programs**, then alpha-tested geometry exactly (candidate loop).

Risks: memory (a mirror of ~1,500 MB of structures; DXR structures of the same triangles are of that order:
VRAM is already at ~11 GB of 12, so the mirror may have to replace the emulated walk's copies rather than sit
beside them); dynamic structures that the title builds overlapping each other (fork-ray-tracing.md, known gaps);
the build cost of many small dynamic bottom levels each frame.

## Phase 0, measured (run hw1, Series X 2560x1440, ray tracing, 4 min)

`memory.rs` now logs a "ray-tracing inventory" line every ten seconds:

- **3,993 static bottom levels** unpacked by the opening's end: 482 MB in the title's format, **4.49 million
  elements** (1,125 a level on average; elements of a bottom level are its primitives).
- **343 builder dispatches a frame** (dynamic structures built and refit: characters, vehicles, props).
- Upload memory naming structures: ~44 blocks a frame, 117 addresses each on average, 604 at most; **8,192
  distinct bottom levels** named over the run (some of these blocks may be builder inputs, not top-level
  instances: to be told apart by reading the 128-byte instance layout).

What it means for the mirror:

- 4.5 million triangles as DXR bottom levels: on the order of 300-450 MB on AMD (compacted), plus a vertex
  buffer of ~160 MB only while building. VRAM stands at ~11 of 12 GB with ray tracing today: the mirror needs
  room made for it (the emulated walk's arenas, 1.6 GB, are what it would replace once every trace program
  uses it; until then both are alive).
- Static levels can be built once each as they are unpacked (a few hundred a second during streaming).
- The dynamic ones are the cost: up to a few hundred refits a frame. DXR refits (`PERFORM_UPDATE`) of small
  levels are cheap on the card, but each needs the title's refitted triangles extracted first.

Emitter: shader model 6.6 already (`shader.rs`), so inline ray queries (6.5) need no change of model: the ops
(`AllocateRayQuery` 178, `RayQuery_TraceRayInline` 179, `RayQuery_Proceed` 180, `RayQuery_CommittedStatus` 184,
`RayQuery_CommittedRayT` 200, `RayQuery_CommittedInstanceID` 208, `RayQuery_CommittedGeometryIndex` 209,
`RayQuery_CommittedPrimitiveIndex` 210; numbers to confirm against the validator) and a handle annotated as an
acceleration structure (resource kind 16) bound as a root SRV of our own, as `SLOT_MEMORY` is.

Next: phase 1, the mirror unused (extraction pass, bottom-level builds of the static levels as they unpack,
a top level each frame), with VRAM watched.

## Phase 1a: the bottom levels as the card holds them (run hw3, `VICTORY_MEMORY_DUMP`, `scripts\bvh-decode.py`)

1,191 static structures in the dump: 1,184 unpacked (marks 0x8002), 7 still packed (0x8102). Walking each from
the header's root pointer reaches **exactly the header's element count of triangles in 1,158 of them** (1.30
million triangles).

- **One triangle a triangle node**, every triangle pointer kind 0. The triangle nodes are **contiguous**, 64 bytes
  each, at the header's elements offset (dword 13): triangle `i` is at `structure + h[13] + 64 i`. No walk is
  needed to find them.
- A triangle node: vertices 0, 1, 2 (triangle 0 = `TRIANGLE_VERTICES[0]`) in dwords 0-8, a fourth vertex in 9-11,
  then dword 12 `0x80`/`0x81` (flags: opaque or not, to confirm), 13 `0`, 14 `1`, 15 the id bytes (`0x904`).
- **Node space**: box bounds and vertices are the object-space positions times a power of two **per axis**, no
  offset: x by 2^17, y by 2^17, z by 2^18 in one structure (each axis the largest power of two that keeps it
  within about ±65,536); the header's bounds (dwords 4-9) are in object space. The ray the walker tests is
  therefore already in node space: the instance's 3x4 matrix maps world space into node space, scale included.
  The mirror uses node-space vertices as they are and the inverse of the title's matrix as the instance transform.
- **DXR straight from the arena**: a vertex buffer of R32G32B32_FLOAT with a 4-byte stride at
  `structure + h[13]` and one shared 32-bit index buffer `16t, 16t+3, 16t+6` for t = 0.. (the same for every
  bottom level; only the count differs). No extraction pass for the vertices.
- Contiguity: 1,005 of the 1,191 lie in consecutive pages of one arena (930 of them in a single 64 KiB page);
  186 are split across arena places and need their pages gathered into one buffer first (a copy per page).

Next: a host module that builds a DXR bottom level for each static structure some frames after it is unpacked
(`memory.rs` `land`), keyed by its title address, with a log of how many, their sizes and the build time.

## Phase 1b: the static bottom levels built (runs hw4-hw5, `VICTORY_HWRT=1`, `crates/victory-gpu/src/hwrt.rs`)

- A static structure's header is copied back from its arena 4 frames after it is landed (unpacked), read 4 frames
  later, and if it is an unpacked bottom level a DXR bottom level is built straight from the arena (4-byte vertex
  stride, shared index buffer `16t, 16t+3, 16t+6`), 16 builds a list, prefer-fast-trace, one 64 MB scratch.
- Run hw5 (Series X 2560x1440, ray tracing, 4 min): **3,378 bottom levels, 3.13 million triangles, 487 MB**;
  every header read was an unpacked bottom level and was built; 322 skipped as not in one piece (their pages lie
  apart in the arenas: a gather copy is still to do). The driver takes the 4-byte stride; stable.
- fps unchanged (13.7 settled, hw4's 9.8 was the opening's streaming). VRAM 11.9 GB on average, **12.1 at peak**:
  with the emulated walk's 1.6 GB of arenas alive beside the mirror there is no room left; the arenas' copies of
  bottom levels can go only once every trace program uses the mirror.
- Not checked yet: that the bottom levels are right (phase 1c: a top level from the title's instances and a test
  pass tracing the same rays both ways).

Next: phase 1c. The top level needs the title's instances: read the 128-byte instance records the title's top-level
builds take from upload memory (`memory.rs` `named_in_upload`; layout in fork-ray-tracing.md: 3x4 matrix, id and mask,
flags, root pointer, the bottom level's address in 256-byte units), map each bottom level's title address to its
mirror, and build a top level each frame with the matrix inverted (the title's maps world into node space).

## Phase 1c, first findings: where the instances are

- The per-axis scale rule, checked offline on the dump (`$TEMP\scale.py` pattern): node coordinate = object
  coordinate x 2^k per axis, k the largest with max(|min|, |max|) x 2^k < 65,536 from the header's object-space
  bounds (dwords 4-9). It holds for 3,213 of 3,280 axes; the 67 others are structures whose node coordinates are
  garbage (tens of millions: structures the title wrote over). So each mirror bottom level keeps node space, and
  the instance transform carries 2^-k per axis.
- **The title's instances are not in upload memory.** Upload blocks that name structures are the packed
  structures' streaming jobs (records of 40 bytes: size, then address) and the dynamic builds' geometry inputs
  (counts, then an address); none is an array of 64-byte instance records (runs hw7-hw8, a diagnostic in
  `named_in_upload`). The title writes its instance list on the card, with compute programs, and the CPU never
  sees it.

So the top level has to be made on the card:

1. **Which top level**: the structures the trace programs are given (the dump's `walked` addresses; at run time
   the root views and constants of the walking dispatches, which `memory.rs` already sees).
2. **A converter pass** (a compute program of ours, D3DCompile as `indirect.rs` does): one thread per instance
   record of the title's top level (128 bytes each at its offset 13, the count in its header's dword 3): the 3x4
   matrix (world into node space) inverted and multiplied by 2^-k per axis of its bottom level, the bottom level's
   title address (dword at the record's end, 256-byte units) looked up in a table the host uploads (title address,
   mirror GPU address, k per axis; sorted, binary search), written as `D3D12_RAYTRACING_INSTANCE_DESC` (mask 0 for
   one not mirrored: never hit). `InstanceID` = the record's index, so a hit gives the title's instance node back.
3. **The build**: `BuildRaytracingAccelerationStructure` of a top level with the descriptions in that buffer
   (their count rounded up to a fixed capacity; the extra ones zero, mask 0).
4. **The check (phase 1c proper)**: a test program (shader model 6.5 for `RayQuery`, compiled ahead with the SDK's
   dxc and embedded) traces a grid of rays against the mirror; the same rays walked through the title's structure
   by the emulated walk; hits compared.

## Phase 1c done: a top level each frame, checked against the title's own structures (runs hw9-hw15)

- `hwrt/top.rs`: for a top level a walking dispatch reads (two a frame at most), its pages are gathered into one
  buffer, a converter pass (D3DCompile, cs_5_1) writes a `D3D12_RAYTRACING_INSTANCE_DESC` per record, and a DXR top
  level of 8,192 instances is built. `draw.rs` sets the draw's own root signature and pipeline again after it
  (`hwrt::took_list`). Stable; fps unchanged (~13 settled).
- **Instance records, corrected**: dwords 0-11 are world into the bottom level's space for every record; dwords 16-27
  are its inverse only for dynamic bottom levels. For a static one (root pointer bit 30) dwords 16-27 hold something
  else (a 2^k diagonal and an offset: the packed form's), dwords 12-13 too, and dwords 0-11 are world into *object*
  space (the trace programs multiply by 2^k per axis themselves). So: transform = inverse(dwords 0-11), and for a
  static bottom level its columns times 2^-k (k from the header's object bounds, `scale_bits`).
- **Streaming**: static structures come and go (2,642 forgotten in 4 minutes); a new one may land at an old one's
  address. `memory.rs` `gone` now tells the mirror (`Mirror::forget`), `landed` replaces, and forgotten bottom levels
  are kept 16 frames before they are released (top levels in flight may still name them).
- **The check** (`VICTORY_MEMORY_DUMP` + `go`: `hwrt/check.hlsl` traces 4,096 rays with an inline ray query in the
  frame the arenas are dumped; `scripts\bvh-check.py` tests them against the dump). Run hw15: **259 of 259 mirror hits
  are the title's own triangle at the same distance**; the title's walk and the mirror agree on 127 of 150 rays; the
  rest are hits on bottom levels the mirror does not have (dynamic ones: ~85% of a top level's instances), and a few
  far hits the Python walk does not reach.

Coverage now: the static bottom levels in one piece and resident (~1,070 at a time, 0.8 million triangles, 126 MB).
Not mirrored: dynamic bottom levels (built and refit by the title's builder every frame), static ones split across
arena places (278), triangle nodes with more than one triangle.

Next: phase 1d, the dynamic bottom levels (the builder's outputs: their addresses are the "built" views `memory.rs`
sees; their headers can be read back like the static ones; a DXR build or refit each frame they change), then
phase 2: the shortcut in `emit/intersect.rs` for one trace program.

## Phase 1d: dynamic and split bottom levels, and the hang (runs hw16-hw33)

- Dynamic bottom levels have the static layout (one triangle a 64-byte node, contiguous at dword 13's offset, one
  node of padding before the box nodes; marks 0x8004 compacted or 0x8000). A top level's ~1,160 dynamic instances
  name only ~64 distinct ones. `memory.rs` tells the mirror of every view the builder writes (`built_view`); a new
  one has its header read, validated (version 6, bottom level, not packed, triangles before boxes), and from then
  on it is rebuilt (prefer-fast-build, its result buffer kept while it fits) in every frame the builder writes it,
  right before the top level is made. Root pointers carry flags in bits 30 and 31.
- Structures split across arena places (dynamic, and static ones: 5,524 skipped before) are gathered page by page
  into a ring (4 x 16 MB) in the same list and built from there; static ones once.
- Run hw16 check: 918 of 1,014 testable mirror hits are the title's triangle; the others are dynamic ones that
  moved between the check and the dump 12 frames later.
- **The hang** (device hung 0x887A0006, ~60-90 s in, about one run in three; hw10, hw17, hw21, hw22, hw29): not
  the debug layer's to see (hw18-hw19 clean). Bisected with `VICTORY_HWRT_PARTS` (1 static, 2 top levels, 4
  dynamic): static alone 3 of 3 stable, static + top levels crashed. Cause: the converter's compute root signature
  set during a *draw's* preparation was left bound, and the draw state's cache (`host_roots[1]`) still named the
  title's: the next dispatch ran against the converter's root signature. `draw.rs` now forgets the compute root
  signature after the mirror recorded work. Then 3 of 3 runs with everything on were stable (hw31-hw33).
  Also made safe on the way: no explicit state changes of the arenas (other queues use them; buffers in their
  common state are promoted for copies and builds), a static bottom level enters the table 4 frames after its
  build (`USABLE_AFTER`), forgotten ones are released 16 frames later.
- Cost now: 10-12 fps settled against ~13 without the mirror (per-frame dynamic rebuilds, gathers, two top levels a
  frame). To be cut (refits instead of rebuilds, one top level a frame) once the shortcut shows what it gives.

Next: phase 2, the shortcut in `emit/intersect.rs` for one trace program.

## Phase 2 design: the shortcut in the emitter (exact)

DXIL (from `hwrt/check.hlsl` through the SDK's dxc, `-T cs_6_6 -Fc`):

- Handle: `createHandleFromBinding(217, ResBind{slot, slot, ROOT_CBV_SPACE, 0 /*SRV*/}, slot, false)`, then
  `annotateHandle(216, h, ResourceProperties{16, 0})` (16: RTAccelerationStructure). Resource metadata: an SRV entry
  with `%struct.RaytracingAccelerationStructure = type { i32 }`, shape 16, no element type. Root signature: a root SRV
  like the others (`Binding { kind: 4, dxil_kind: 16 }`).
- `i32 allocateRayQuery(178, i32 constRayFlags)`
- `void rayQuery_TraceRayInline(179, i32 rq, handle, i32 rayFlags, i32 mask, f32 ox, oy, oz, f32 tmin, f32 dx, dy, dz, f32 tmax)`
- `i1 rayQuery_Proceed.i1(180, rq)`; `void rayQuery_CommitNonOpaqueTriangleHit(182, rq)`
- `i32 rayQuery_StateScalar.i32(184 CommittedStatus | 185 CandidateType | 208 CommittedInstanceID | 210 CommittedPrimitiveIndex, rq)`
- `f32 rayQuery_StateScalar.f32(200 CommittedRayT, rq)`

The walk (per lane), with hidden VGPRs carried through the walk's loop as `bvh_page`'s are (`ir::effects`):
`stage` (0 none yet, 1 top level, 2 bottom level, 3 done), `root` (the pointer of the walk's first node test),
`instance` and `triangle` (node pointers of the hit; 64-bit form: absolute, `address >> 3 | kind`).

1. A box test with `stage == 0`, or with `stage == 3` and the pointer equal to `root` (a new walk): the ray query
   against the mirror's top level for this dispatch (the ray as given: the top level's space is world). A miss:
   `stage = 3`, the result all `NONE`. A hit: `instance = (tlas + first + 128 * InstanceID) >> 3 | 6` (tlas address
   and its records' offset from a small buffer the converter fills), the bottom level's address and its triangle
   nodes' offset read through title memory (`memory()`: the instance record's dword 15, the bottom level header's
   dword 13), `triangle = (blas + first_b + 64 * PrimitiveIndex) >> 3 | 0`; `stage = 1`; the result
   `{instance, NONE, NONE, NONE}`.
2. A box test with `stage == 1` (the program is in the bottom level now): `stage = 2`, the result
   `{triangle, NONE, NONE, NONE}`.
3. A triangle test: as now (exact); `stage = 3` after it.
4. Any other box test: all `NONE` (the program's stack empties).

The host: a root SRV slot of its own (`SLOT_TLAS`) bound to the mirror's top level for the dispatch (one result
buffer per title top level, not one shared), and the info buffer (tlas address, records' offset). Behind
`VICTORY_HWRT_SHORTCUT=<hash>` (one program first: f22a76fcb967ee59, the screen-probe tracer).

## Phase 2 runs (2026-11-29)

- hw34-37 ran an old `target\diag\victory.exe`: `trial-amd.ps1` runs the diag build, which wants
  `--features diagnostics` (without it: half the frame rate, no debug layer).
- Host side: the two slots (`SLOT_TLAS`, `SLOT_TLAS_INFO`) must stay root descriptors (`pipeline/host.rs`
  "ours"). Bounded root SRVs had turned them into one-view tables. With no mirror, an empty top level is bound
  (`Mirror::fallback`). The shader reads the info word before it traces, and traces only rays with an extent in
  (0, 1e30) and no NaN.
- The shortcut shader hung the card about 40 s past Enter in every run, even with no mirror (the trace never
  taken). The bisect:
  - `VICTORY_HWRT_NO_QUERY=1` (the walk as with it, no ray query): stable (hw47).
  - `allocateRayQuery` with constant flags **0**, as dxc emits, not 1 (force opaque): stable (hw48).
- With the mirror (real traces): crashed at 41 s (hw49).
- `VICTORY_HWRT_MISS_ONLY=1` (a miss ends the walk, a hit is walked emulated; no pointers of ours handed to the
  walk): crashed at 192 s (hw51), at 5-11 fps.
- So tracing the mirror itself still fails in time. Suspect a bottom level let go (or rebuilt) while a top level
  or a walker in the air still names it. Next: keep bottom levels alive until no top level of the last N frames
  names them, and check the TLAS against what each built bottom level holds (a trace check pass per frame).- Static bottom levels only (`VICTORY_HWRT_PARTS=3`), miss only: crashed at 41 s (hw52). The dynamic ones' in-place
  rebuilds are not it.
- Two races fixed in `hwrt.rs`:
  - A top level is reused only in the list that built it: `given` is now keyed by the list and its recording. A
    top level built in one list was handed to other lists of the frame, which may run first or on another queue.
  - Each build has its own set (structure, info, gathered title top level, descriptions, scratch), 12 in turn,
    at most 4 a frame.
  - Still crashed at 149 s (hw53).
- Debug layer (hw54, crashed at 43 s): its only message is a title buffer bound as a root SRV in COPY_DEST
  (promoted from COMMON). The same message came at the crash of hw43. It may or may not be the cause.
- `Top::{gather, descs, scratch}` are left over and unused since the sets. `record_check` still reads
  `top.descs`, so the trace check needs moving to the set's descriptions.
## Phase 2, 2026-11-29 afternoon (runs hw60-hw65, ht0-ht3)

- **The hang found**: the instance converter (`hwrt/top.rs`) gave a record whose world-to-node matrix has no usable
  inverse (a hidden object's zero scale, a record not written yet) NaN, infinite or enormous transforms, with a
  bottom level and a full mask. Such bounds make the card's traversal undefined. Now such an instance is left out
  whole (no bottom level, an identity transform), and every instance with mask 0 has no bottom level. Shortcut runs
  (`VICTORY_HWRT_SHORTCUT=f22a76fcb967ee59`): before, 6 of 6 hung 41-192 s in; after, hw60, hw62, hw65 ran four
  minutes each. (Timing runs with the shortcut, which run each list alone, still crashed twice: ht2 152 s, ht3 41 s.
  A mirror-only run hung once in a structure build, hw61, and not on the repeat, hw63.)
- Dynamic bottom levels are refit in place (built with updates allowed; `VICTORY_HWRT_REFITS`, 30 refits between
  builds; 0: always built): 8,462 refits against 4,633 builds in hw65. Top levels are built for a fast build
  (`VICTORY_HWRT_TOP_TRACE=1`: fast trace, as before). hw65 8.3 fps against 7.6-8.0.
- **What it is worth, card time per frame (timing runs, Series X 1440p, ray tracing)**: no mirror 59.6 ms (ht0); the
  mirror alone 95.5 (ht1); mirror and shortcut 68.8 (ht2). The screen-probe tracer f22a76fc: 4.2 ms with no mirror,
  26.8 with the mirror (not traced by the card), 6.6 traced by the card. So the mirror makes the emulated walkers
  about six times slower (where the title's ray-tracing memory lies with it on, not found yet), and the card's own
  tracing is slower than the emulated walk without the mirror. Normal runs agree: no mirror 9.9 fps, mirror 8.3,
  shortcut 7.6-8.3.
- On the RX 6700 XT the shortcut is not a gain as things stand. The way it could be: find what the mirror does to
  the walkers' memory (6x), then compare the card's tracing against the 4.2 ms emulated walk again.
