//! Diagnostics: what the card spends its time on, by its own timestamps, and
//! what the lists read out of memory that is not the card's
//! (`VICTORY_CARD_TIMES=1`; off unless set, and then nothing here runs).
//!
//! The drawing queue: a ring of [`SLOTS`] timestamps. A timestamp goes
//! between the lists of a submission wherever the kind of list changes
//! ([`interleave`]: a list made once that writes slot `i` and nothing else),
//! and into lists of ours where they are recorded ([`in_list`]: the sends to
//! copies in the card's memory, then their hash passes). Each pair of stamps
//! is a span of one kind; spans are read when the card has written both
//! (never waited for), and dropped when their slots come round again unread.
//! The copy queues (fetches of what shaders wrote, first uploads of
//! textures) are waited for by their threads anyway: a pair of stamps of
//! their own each, read after that wait ([`begin`], [`end`], [`done`]).
//!
//! What a timestamp between lists says: the card had reached that point of
//! the queue. Work of the lists before it may still be in flight in the
//! card's pipeline when it is written, so a span is about the time the queue
//! took past those lists, not exactly theirs.
//!
//! What the lists read ([`read`]): every range a list asks a host copy to be
//! brought up to date for (`Shadow::refresh`: views of tables, root views,
//! vertex and index buffers, indirect arguments, the heap's views) is what
//! that list's shaders may read. Per frame, each copy is counted once, by
//! where its bytes lie ([`crate::shadow::Shadow::home`]).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use super::Host;

/// Whether it is on (`VICTORY_CARD_TIMES=1`).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_CARD_TIMES").is_some_and(|v| v == "1"))
}

/// The kinds of list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cat {
    /// Title bytes sent to copies in the card's memory (copies, scatters).
    Sync,
    /// The hash passes over what was sent.
    Hash,
    /// The compares behind a submission's lists.
    Compare,
    /// Steps done on the card in front of the lists (fills, copies).
    Steps,
    /// A list's prelude: texture uploads, transitions, twin copies.
    Prelude,
    /// The title's lists.
    Title,
    /// The title's lists it sent to a compute queue (all run on the drawing queue here).
    TitleCompute,
    /// Other lists of ours (the timeline's stamps).
    Other,
    /// Fetches of what shaders wrote (the relay's copy queue, or the drawing
    /// queue without one).
    Fetch,
    /// First uploads of textures on their copy queue.
    Uploads,
}

const CATS: usize = 10;

const NAMES: [&str; CATS] = [
    "title bytes sent to card copies",
    "hash passes after the sends",
    "compares after the lists",
    "steps on the card",
    "preludes (texture uploads, transitions)",
    "the title's lists",
    "the title's compute-queue lists",
    "other lists of ours",
    "fetches of what shaders wrote",
    "first texture uploads",
];

impl Cat {
    fn index(self) -> usize {
        self as usize
    }

    fn of(kind: crate::copystat::Timed) -> Cat {
        use crate::copystat::Timed;
        match kind {
            Timed::Prelude => Cat::Prelude,
            Timed::Title(_, false) => Cat::Title,
            Timed::Title(_, true) => Cat::TitleCompute,
            Timed::Steps => Cat::Steps,
            Timed::Compare => Cat::Compare,
            Timed::Other => Cat::Other,
        }
    }
}

/// Timestamps of the drawing queue in the ring.
const SLOTS: usize = 4096;

struct Ring {
    heap: ID3D12QueryHeap,
    back: ID3D12Resource,
    /// The mapping of `back`: a tick count a slot.
    data: usize,
    /// Slot `i`'s list: its timestamp, into `back`.
    lists: Vec<ID3D12CommandList>,
    _allocator: ID3D12CommandAllocator,
    ticks_per_ms: f64,
}

// SAFETY: free-threaded objects, and a mapping read and zeroed under the
// state's lock.
unsafe impl Send for Ring {}
// SAFETY: as above.
unsafe impl Sync for Ring {}

static RING: OnceLock<Option<Ring>> = OnceLock::new();

fn ring() -> Option<&'static Ring> {
    if !on() {
        return None;
    }
    RING.get_or_init(|| {
        let host = super::host()?;
        host.make_time_ring().inspect_err(|e| tracing::warn!(error = %e, "no card times (VICTORY_CARD_TIMES)")).ok()
    })
    .as_ref()
}

struct State {
    /// The next timestamp's number (its slot: the number modulo [`SLOTS`]).
    next: u64,
    /// Spans not read yet: kind, the numbers of their two stamps.
    pending: Vec<(Cat, u64, u64)>,
    /// Since the last line: ticks of the drawing queue by kind, and spans.
    ticks: [u64; CATS],
    spans: [u64; CATS],
    /// Milliseconds and spans of the copy queues by kind.
    copy_ms: [f64; CATS],
    copy_spans: [u64; CATS],
    /// Spans whose slots came round before both were written.
    dropped: u64,
}

static STATE: Mutex<State> = Mutex::new(State {
    next: 0,
    pending: Vec::new(),
    ticks: [0; CATS],
    spans: [0; CATS],
    copy_ms: [0.0; CATS],
    copy_spans: [0; CATS],
    dropped: 0,
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn slot(seq: u64) -> usize {
    (seq % SLOTS as u64) as usize
}

impl Ring {
    fn read(&self, seq: u64) -> u64 {
        // SAFETY: inside the mapping; the card writes whole words.
        unsafe { (self.data as *const u64).add(slot(seq)).read_volatile() }
    }

    /// The next stamp's number; its slot is zeroed for the card to write.
    fn issue(&self, state: &mut State) -> u64 {
        let seq = state.next;
        state.next += 1;
        // SAFETY: inside the mapping.
        unsafe { (self.data as *mut u64).add(slot(seq)).write_volatile(0) };
        seq
    }

    /// Reads the spans the card has written both stamps of.
    fn poll(&self, state: &mut State) {
        // Stamps from this number on still hold their own slots.
        let alive = state.next.saturating_sub(SLOTS as u64 - 64);
        let mut ticks = state.ticks;
        let mut spans = state.spans;
        let mut dropped = 0;
        state.pending.retain(|&(cat, a, b)| {
            if a < alive {
                dropped += 1;
                return false;
            }
            let (x, y) = (self.read(a), self.read(b));
            if x == 0 || y == 0 {
                return true;
            }
            if y >= x {
                ticks[cat.index()] += y - x;
                spans[cat.index()] += 1;
            }
            false
        });
        state.ticks = ticks;
        state.spans = spans;
        state.dropped += dropped;
    }

    /// Records slot `seq`'s timestamp into `list`.
    ///
    /// # Safety
    /// An open direct or compute list.
    unsafe fn record(&self, list: &ID3D12GraphicsCommandList, seq: u64) {
        let i = slot(seq) as u32;
        // SAFETY: the caller's; our heap and buffer, the slot inside them.
        unsafe {
            list.EndQuery(&self.heap, D3D12_QUERY_TYPE_TIMESTAMP, i);
            list.ResolveQueryData(&self.heap, D3D12_QUERY_TYPE_TIMESTAMP, i, 1, &self.back, u64::from(i) * 8);
        }
    }
}

impl Host {
    fn make_time_ring(&self) -> windows::core::Result<Ring> {
        let device = &self.device;
        // SAFETY: plain object creation; lists of one allocator recorded one
        // after the other.
        unsafe {
            let mut heap: Option<ID3D12QueryHeap> = None;
            device.CreateQueryHeap(
                &D3D12_QUERY_HEAP_DESC {
                    Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP,
                    Count: SLOTS as u32,
                    NodeMask: 0,
                },
                &mut heap,
            )?;
            let heap = heap.ok_or_else(windows::core::Error::empty)?;
            let back = self.read_back_buffer(8 * SLOTS as u64).ok_or_else(windows::core::Error::empty)?;
            let mut data = std::ptr::null_mut();
            back.Map(0, None, Some(&mut data))?;
            std::ptr::write_bytes(data.cast::<u8>(), 0, 8 * SLOTS);
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
            let mut lists = Vec::with_capacity(SLOTS);
            for i in 0..SLOTS as u32 {
                let list: ID3D12GraphicsCommandList =
                    device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
                list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, i);
                list.ResolveQueryData(&heap, D3D12_QUERY_TYPE_TIMESTAMP, i, 1, &back, u64::from(i) * 8);
                list.Close()?;
                lists.push(list.cast()?);
            }
            tracing::info!(slots = SLOTS, "card times: timestamps between and in lists (VICTORY_CARD_TIMES=1)");
            Ok(Ring {
                heap,
                back,
                data: data as usize,
                lists,
                _allocator: allocator,
                ticks_per_ms: self.queue.GetTimestampFrequency()? as f64 / 1000.0,
            })
        }
    }
}

/// A submission's lists about to go to the drawing queue: a timestamp goes
/// in front of each list where `marks` (place in `lists`, kind) says a kind
/// begins, and one behind the last; `firsts` (where each run's lists begin)
/// are moved with them, a run beginning at its stamp.
pub(super) fn interleave(lists: &mut Vec<Option<ID3D12CommandList>>, marks: &[(usize, crate::copystat::Timed)], firsts: &mut [usize]) {
    let Some(ring) = ring() else {
        return;
    };
    let mut starts: Vec<(usize, Cat)> = marks.iter().filter(|m| m.0 < lists.len()).map(|&(at, kind)| (at, Cat::of(kind))).collect();
    starts.dedup_by_key(|s| s.0);
    if starts.is_empty() {
        return;
    }
    let mut state = state();
    ring.poll(&mut state);
    let mut out = Vec::with_capacity(lists.len() + starts.len() + 1);
    let mut begun: Vec<(Cat, u64)> = Vec::with_capacity(starts.len());
    let mut k = 0;
    for (i, list) in lists.drain(..).enumerate() {
        if k < starts.len() && starts[k].0 == i {
            let seq = ring.issue(&mut state);
            out.push(Some(ring.lists[slot(seq)].clone()));
            begun.push((starts[k].1, seq));
            k += 1;
        }
        out.push(list);
    }
    let end = ring.issue(&mut state);
    out.push(Some(ring.lists[slot(end)].clone()));
    for (j, &(cat, seq)) in begun.iter().enumerate() {
        let to = begun.get(j + 1).map_or(end, |b| b.1);
        state.pending.push((cat, seq, to));
    }
    for first in firsts.iter_mut() {
        *first += starts.iter().filter(|s| s.0 < *first).count();
    }
    *lists = out;
}

/// A timestamp recorded into `list` (an open direct list of ours) now: its
/// number, for [`span`].
pub(super) fn in_list(list: &ID3D12GraphicsCommandList) -> Option<u64> {
    let ring = ring()?;
    let seq = ring.issue(&mut state());
    // SAFETY: an open direct list (the caller's).
    unsafe { ring.record(list, seq) };
    Some(seq)
}

/// The span from stamp `a` to stamp `b` ([`in_list`]) is of kind `cat`.
pub(super) fn span(cat: Cat, a: Option<u64>, b: Option<u64>) {
    if let (Some(a), Some(b)) = (a, b) {
        state().pending.push((cat, a, b));
    }
}

/// A copy queue's pair of stamps of the thread that records and waits.
struct Pair {
    heap: ID3D12QueryHeap,
    _back: ID3D12Resource,
    data: usize,
}

thread_local! {
    static PAIR: RefCell<Option<Option<Pair>>> = const { RefCell::new(None) };
}

fn make_pair(host: &Host) -> Option<Pair> {
    // SAFETY: plain queries and object creation.
    unsafe {
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS3::default();
        host.device
            .CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS3,
                std::ptr::from_mut(&mut options).cast(),
                std::mem::size_of_val(&options) as u32,
            )
            .ok()?;
        if !options.CopyQueueTimestampQueriesSupported.as_bool() {
            tracing::info!("card times: the copy queues give no timestamps here");
            return None;
        }
        let mut heap: Option<ID3D12QueryHeap> = None;
        host.device
            .CreateQueryHeap(
                &D3D12_QUERY_HEAP_DESC {
                    Type: D3D12_QUERY_HEAP_TYPE_COPY_QUEUE_TIMESTAMP,
                    Count: 2,
                    NodeMask: 0,
                },
                &mut heap,
            )
            .ok()?;
        let back = host.read_back_buffer(16)?;
        let mut data = std::ptr::null_mut();
        back.Map(0, None, Some(&mut data)).ok()?;
        Some(Pair { heap: heap?, _back: back, data: data as usize })
    }
}

/// Stamps around a list of ours that its thread waits for.
pub(crate) enum Around {
    /// On a copy queue, of the given ticks a second: this thread's pair.
    Copy(u64),
    /// On the drawing queue: the ring's stamp.
    Ring(Option<u64>),
}

/// The first stamp of `list` (open, just reset), which goes to `copy` (a copy
/// queue) or, if `None`, to the drawing queue.
pub(crate) fn begin(list: &ID3D12GraphicsCommandList, copy: Option<&ID3D12CommandQueue>) -> Option<Around> {
    if !on() {
        return None;
    }
    let Some(queue) = copy else {
        return Some(Around::Ring(in_list(list)));
    };
    let host = super::host()?;
    PAIR.with(|pair| {
        let mut pair = pair.borrow_mut();
        let pair = pair.get_or_insert_with(|| make_pair(host)).as_ref()?;
        // SAFETY: a plain query; the pair's mapping; an open copy list.
        unsafe {
            let frequency = queue.GetTimestampFrequency().ok()?;
            std::ptr::write_bytes(pair.data as *mut u64, 0, 2);
            list.EndQuery(&pair.heap, D3D12_QUERY_TYPE_TIMESTAMP, 0);
            Some(Around::Copy(frequency))
        }
    })
}

/// The last stamp of `list`, before it is closed; with it, what [`done`]
/// takes.
pub(crate) fn end(list: &ID3D12GraphicsCommandList, around: Option<Around>) -> Option<(Around, Option<u64>)> {
    match around? {
        Around::Ring(a) => Some((Around::Ring(a), in_list(list))),
        Around::Copy(frequency) => PAIR.with(|pair| {
            let pair = pair.borrow();
            let pair = pair.as_ref()?.as_ref()?;
            // SAFETY: an open copy list; our heap and buffer.
            unsafe {
                list.EndQuery(&pair.heap, D3D12_QUERY_TYPE_TIMESTAMP, 1);
                list.ResolveQueryData(&pair.heap, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &pair._back, 0);
            }
            Some((Around::Copy(frequency), None))
        }),
    }
}

/// The list [`end`] stamped has run (its thread waited for it): its time
/// goes to `cat`.
pub(crate) fn done(ended: Option<(Around, Option<u64>)>, cat: Cat) {
    match ended {
        Some((Around::Ring(a), b)) => span(cat, a, b),
        Some((Around::Copy(frequency), _)) => {
            let ticks = PAIR.with(|pair| {
                let pair = pair.borrow();
                let pair = pair.as_ref()?.as_ref()?;
                // SAFETY: inside the mapping, written by the card before the
                // wait this follows.
                let (a, b) = unsafe { ((pair.data as *const u64).read_volatile(), (pair.data as *const u64).add(1).read_volatile()) };
                (a != 0 && b >= a).then_some(b - a)
            });
            if let Some(ticks) = ticks
                && frequency > 0
            {
                let mut state = state();
                state.copy_ms[cat.index()] += ticks as f64 * 1000.0 / frequency as f64;
                state.copy_spans[cat.index()] += 1;
            }
        }
        None => {}
    }
}

/// Of a copy, what lists read of it in one frame: the frame, where its bytes
/// lie, its bytes, and the lowest and highest byte read.
struct Read {
    frame: u64,
    home: usize,
    lo: u64,
    hi: u64,
}

const HOMES: usize = 5;

const HOME_NAMES: [&str; HOMES] = [
    "the card's memory",
    "title memory in place (the PC's)",
    "windows of title memory (the PC's)",
    "title buffers under the least size for the card (the PC's)",
    "title buffers turned down for the card (the PC's)",
];

struct Reads {
    by_copy: Option<HashMap<u64, Read>>,
    /// Since the last line, by home: ranges asked, copies a frame (each once
    /// a frame), their bytes, the bytes from the lowest to the highest read.
    sums: [[u64; 4]; HOMES],
}

static READS: Mutex<Reads> = Mutex::new(Reads {
    by_copy: None,
    sums: [[0; 4]; HOMES],
});

/// A list asks for `len` bytes at `address` of `shadow` to be up to date: its
/// shaders may read them.
pub(crate) fn read(shadow: &crate::shadow::Shadow, address: u64, len: u64) {
    if !on() {
        return;
    }
    let frame = crate::frame::current();
    let home = shadow.home();
    let mut reads = READS.lock().unwrap_or_else(|e| e.into_inner());
    let reads = &mut *reads;
    let by_copy = reads.by_copy.get_or_insert_with(HashMap::new);
    reads.sums[home][0] += 1;
    let (end, size) = (address + len, shadow.span().1);
    let r = by_copy.entry(shadow.id()).or_insert(Read { frame: u64::MAX, home, lo: 0, hi: 0 });
    if r.frame == frame {
        r.lo = r.lo.min(address);
        r.hi = r.hi.max(end);
    } else {
        if r.frame != u64::MAX {
            reads.sums[r.home][3] += r.hi - r.lo;
        }
        reads.sums[home][1] += 1;
        reads.sums[home][2] += size;
        *r = Read { frame, home, lo: address, hi: end };
    }
}

/// For the frame-rate line, over `frames` frames: the card's time by kind of
/// list, against `busy` ms a frame of the card's clock; what lists read by
/// where it lies; how card copies are given out.
pub(super) fn line(frames: f64, busy: f64) {
    if !on() || frames <= 0.0 {
        return;
    }
    if let Some(ring) = ring() {
        let mut state = state();
        ring.poll(&mut state);
        let ms: Vec<f64> = (0..CATS).map(|i| state.ticks[i] as f64 / ring.ticks_per_ms / frames).collect();
        let drawing: f64 = ms.iter().sum();
        let mut text = String::new();
        for i in 0..7 {
            text += &format!("{} {:.2} ms in {:.1} spans, ", NAMES[i], ms[i], state.spans[i] as f64 / frames);
        }
        for i in 7..CATS {
            let copy = state.copy_ms[i] / frames;
            text += &format!(
                "{} {:.2} ms in {:.1} on a copy queue and {:.2} ms in {:.1} on the drawing queue, ",
                NAMES[i],
                copy,
                state.copy_spans[i] as f64 / frames,
                ms[i],
                state.spans[i] as f64 / frames
            );
        }
        tracing::info!(
            sent = crate::host::COMPUTE_SEEN[0].load(std::sync::atomic::Ordering::Relaxed),
            timed = crate::host::COMPUTE_SEEN[1].load(std::sync::atomic::Ordering::Relaxed),
            "card times: lists the title sent to compute queues, and timed as such, since the start"
        );
        tracing::info!(
            "the card's own times per frame (VICTORY_CARD_TIMES=1), between stamps: {text}the drawing queue's spans together {drawing:.1} \
             ms against {busy:.1} ms the card's clock counts it busy (the rest: between submissions, and the card's own handing on); \
             {:.1} spans a frame dropped unread",
            state.dropped as f64 / frames
        );
        state.ticks = [0; CATS];
        state.spans = [0; CATS];
        state.copy_ms = [0.0; CATS];
        state.copy_spans = [0; CATS];
        state.dropped = 0;
    }
    {
        let mut reads = READS.lock().unwrap_or_else(|e| e.into_inner());
        let reads = &mut *reads;
        if let Some(by_copy) = reads.by_copy.as_mut() {
            for r in by_copy.values() {
                reads.sums[r.home][3] += r.hi - r.lo;
            }
            by_copy.clear();
        }
        let mb = |b: u64| b as f64 / 1e6 / frames;
        let mut text = String::new();
        for (home, s) in reads.sums.iter().enumerate() {
            text += &format!(
                "{}: {:.0} ranges, {:.0} copies of {:.1} MB, {:.1} MB from the first byte read to the last; ",
                HOME_NAMES[home],
                s[0] as f64 / frames,
                s[1] as f64 / frames,
                mb(s[2]),
                mb(s[3])
            );
        }
        tracing::info!("what lists may read per frame, by where it lies (each copy once a frame): {text}");
        reads.sums = [[0; 4]; HOMES];
    }
    let [room, room_bytes, capped, capped_bytes, alive, most] = crate::shadow::card_refusals();
    tracing::info!(
        "card copies of title buffers are given first come, first served when a buffer is first looked up, never moved or \
         taken back: {} MB alive of at most {} MB; turned down since the start: {} for room on the card ({} MB), {} for the \
         limit ({} MB)",
        alive >> 20,
        most >> 20,
        room,
        room_bytes >> 20,
        capped,
        capped_bytes >> 20
    );
    pipelines_line(frames);
}

// ---------------------------------------------------------------------------
// The title's lists by pipeline: a timestamp wherever the bound pipeline
// changes inside a title list, from slots of a heap of their own.
//
// A list takes blocks of [`BLOCK`] slots as it stamps, and holds them until it
// is reset (which is only after every submission of it has run) or dropped:
// then its stamps are read, its spans summed by pipeline, and the blocks go
// back. So a list submitted again and again never has its slots taken by
// another, and nothing is read before the card wrote it. Its stamps are
// resolved into the read-back buffer at its close, a block at a time. When no
// block is free a list goes on without stamps (counted).

/// Slots of the title's pipeline stamps, and of a block.
const TITLE_SLOTS: u32 = 65_536;
const BLOCK: u32 = 64;

struct Title {
    heap: ID3D12QueryHeap,
    back: ID3D12Resource,
    data: usize,
    ticks_per_ms: f64,
}

// SAFETY: free-threaded objects, and a mapping whose blocks are each one
// list's, zeroed under the lists' lock.
unsafe impl Send for Title {}
// SAFETY: as above.
unsafe impl Sync for Title {}

static TITLE: OnceLock<Option<Title>> = OnceLock::new();

fn title() -> Option<&'static Title> {
    if !on() {
        return None;
    }
    TITLE
        .get_or_init(|| {
            let host = super::host()?;
            // SAFETY: plain object creation and a mapping of our own.
            unsafe {
                let mut heap: Option<ID3D12QueryHeap> = None;
                host.device
                    .CreateQueryHeap(
                        &D3D12_QUERY_HEAP_DESC {
                            Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP,
                            Count: TITLE_SLOTS,
                            NodeMask: 0,
                        },
                        &mut heap,
                    )
                    .inspect_err(|e| tracing::warn!(error = %e, "no card times by pipeline"))
                    .ok()?;
                let back = host.read_back_buffer(8 * u64::from(TITLE_SLOTS))?;
                let mut data = std::ptr::null_mut();
                back.Map(0, None, Some(&mut data)).ok()?;
                std::ptr::write_bytes(data.cast::<u8>(), 0, 8 * TITLE_SLOTS as usize);
                Some(Title {
                    heap: heap?,
                    back,
                    data: data as usize,
                    ticks_per_ms: host.queue.GetTimestampFrequency().ok()? as f64 / 1000.0,
                })
            }
        })
        .as_ref()
}

/// One pipeline's span in a list: its slots and what ran in it.
#[derive(Clone, Copy, Default)]
struct Span {
    pipe: u32,
    a: u32,
    b: u32,
    draws: u32,
    dispatches: u32,
    indirect: u32,
    groups: u64,
}

#[derive(Default)]
struct ListStamps {
    blocks: Vec<u32>,
    /// Slots taken of the last block.
    used: u32,
    spans: Vec<Span>,
    open: Option<Span>,
    closed: bool,
}

struct Lists {
    free: Vec<u32>,
    by_list: HashMap<usize, ListStamps>,
    /// Since the last line: pipeline changes not stamped for want of a block.
    unstamped: u64,
}

static LISTS: Mutex<Option<Lists>> = Mutex::new(None);

fn lists() -> std::sync::MutexGuard<'static, Option<Lists>> {
    LISTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// What is known of a pipeline, and its sums since the last line.
struct Pipe {
    name: String,
    compute: bool,
    mesh: bool,
    shaders: Vec<std::sync::Arc<crate::pipeline::Shader>>,
    ticks: u64,
    spans: u64,
    draws: u64,
    dispatches: u64,
    indirect: u64,
    groups: u64,
    /// Buffer views bound in tables: [read, written][in the card's memory,
    /// elsewhere].
    bound: [[u64; 2]; 2],
    /// Its static facts were printed.
    told: bool,
}

#[derive(Default)]
struct Pipes {
    ids: HashMap<String, u32>,
    all: Vec<Pipe>,
}

static PIPES: Mutex<Option<Pipes>> = Mutex::new(None);

type Bound = HashMap<u32, [[u64; 2]; 2]>;

thread_local! {
    /// The pipeline this thread binds for now (`u32::MAX`: none).
    static CURRENT: std::cell::Cell<u32> = const { std::cell::Cell::new(u32::MAX) };
    /// Views bound by this thread not yet added in, and how many.
    static BOUND: RefCell<(u32, Bound)> = RefCell::new((0, HashMap::new()));
}

fn pipe_id(p: &crate::pipeline::host::HostPipeline) -> u32 {
    let mut pipes = PIPES.lock().unwrap_or_else(|e| e.into_inner());
    let pipes = pipes.get_or_insert_with(Pipes::default);
    if let Some(&id) = pipes.ids.get(&p.name) {
        return id;
    }
    let id = pipes.all.len() as u32;
    pipes.ids.insert(p.name.clone(), id);
    pipes.all.push(Pipe {
        name: p.name.clone(),
        compute: p.compute,
        mesh: p.mesh,
        shaders: p.stages.iter().map(|s| s.shader.clone()).collect(),
        ticks: 0,
        spans: 0,
        draws: 0,
        dispatches: 0,
        indirect: 0,
        groups: 0,
        bound: [[0; 2]; 2],
        told: false,
    });
    id
}

/// Takes the next slot of the list `key`, a block more if needed.
fn take_slot(title: &Title, lists: &mut Lists, key: usize) -> Option<u32> {
    let stamps = lists.by_list.entry(key).or_default();
    if stamps.closed {
        return None;
    }
    if stamps.blocks.is_empty() || stamps.used == BLOCK {
        let block = lists.free.pop()?;
        // SAFETY: inside the mapping; the block was nobody's.
        unsafe { std::ptr::write_bytes((title.data as *mut u64).add((block * BLOCK) as usize), 0, BLOCK as usize) };
        stamps.blocks.push(block);
        stamps.used = 0;
    }
    let slot = stamps.blocks.last()? * BLOCK + stamps.used;
    stamps.used += 1;
    Some(slot)
}

/// A title list binds `p` (`changed`: another was bound in it just before,
/// or none): a timestamp there ends the span of the one before.
pub(crate) fn binding(list: &super::HostList, p: &crate::pipeline::host::HostPipeline, changed: bool) {
    let Some(title) = title() else {
        return;
    };
    let id = pipe_id(p);
    CURRENT.set(id);
    if !changed {
        return;
    }
    let key = std::ptr::from_ref(list) as usize;
    let mut guard = lists();
    let lists = guard.get_or_insert_with(|| Lists {
        free: (0..TITLE_SLOTS / BLOCK).rev().collect(),
        by_list: HashMap::new(),
        unstamped: 0,
    });
    let Some(slot) = take_slot(title, lists, key) else {
        lists.unstamped += 1;
        if let Some(stamps) = lists.by_list.get_mut(&key) {
            stamps.open = None;
        }
        return;
    };
    // SAFETY: an open list being recorded; our heap, the slot inside it.
    unsafe { list.list.EndQuery(&title.heap, D3D12_QUERY_TYPE_TIMESTAMP, slot) };
    let stamps = lists.by_list.entry(key).or_default();
    if let Some(mut span) = stamps.open.take() {
        span.b = slot;
        stamps.spans.push(span);
    }
    stamps.open = Some(Span { pipe: id, a: slot, ..Span::default() });
}

/// What a title list's bound pipeline ran: a dispatch of `groups` thread
/// groups, an indirect command (`indirect`), or a draw.
pub(crate) fn work(list: &super::HostList, groups: Option<u64>, indirect: bool) {
    if !on() {
        return;
    }
    let key = std::ptr::from_ref(list) as usize;
    let mut guard = lists();
    let Some(span) = guard.as_mut().and_then(|l| l.by_list.get_mut(&key)).and_then(|s| s.open.as_mut()) else {
        return;
    };
    if indirect {
        span.indirect += 1;
    } else if let Some(groups) = groups {
        span.dispatches += 1;
        span.groups += groups;
    } else {
        span.draws += 1;
    }
}

/// A buffer view bound in a table for the pipeline this thread binds:
/// unordered access or not, where its copy lies
/// ([`crate::shadow::Shadow::home`]).
pub(crate) fn bound(uav: bool, home: usize) {
    if !on() {
        return;
    }
    let id = CURRENT.get();
    if id == u32::MAX {
        return;
    }
    BOUND.with(|b| {
        let mut b = b.borrow_mut();
        let e = b.1.entry(id).or_default();
        e[usize::from(uav)][usize::from(home != 0)] += 1;
        b.0 += 1;
        if b.0 >= 512 {
            b.0 = 0;
            let mut pipes = PIPES.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(pipes) = pipes.as_mut() {
                for (id, n) in b.1.drain() {
                    if let Some(p) = pipes.all.get_mut(id as usize) {
                        for k in 0..2 {
                            for h in 0..2 {
                                p.bound[k][h] += n[k][h];
                            }
                        }
                    }
                }
            }
        }
    });
}

/// A title list is closed: its last span ends, its stamps are resolved.
pub(crate) fn title_close(list: &super::HostList) {
    let Some(title) = title() else {
        return;
    };
    let key = std::ptr::from_ref(list) as usize;
    let mut guard = lists();
    let Some(lists) = guard.as_mut() else {
        return;
    };
    if lists.by_list.get(&key).is_none_or(|s| s.closed || s.blocks.is_empty()) {
        return;
    }
    if lists.by_list.get(&key).is_some_and(|s| s.open.is_some()) {
        match take_slot(title, lists, key) {
            Some(slot) => {
                // SAFETY: an open list; our heap.
                unsafe { list.list.EndQuery(&title.heap, D3D12_QUERY_TYPE_TIMESTAMP, slot) };
                let stamps = lists.by_list.entry(key).or_default();
                if let Some(mut span) = stamps.open.take() {
                    span.b = slot;
                    stamps.spans.push(span);
                }
            }
            None => lists.unstamped += 1,
        }
    }
    let stamps = lists.by_list.entry(key).or_default();
    stamps.closed = true;
    stamps.open = None;
    let last = stamps.blocks.len().saturating_sub(1);
    for (k, &block) in stamps.blocks.iter().enumerate() {
        let count = if k == last { stamps.used } else { BLOCK };
        if count == 0 {
            continue;
        }
        let first = block * BLOCK;
        // SAFETY: an open list; every slot of the range was stamped in it.
        unsafe {
            list.list.ResolveQueryData(&title.heap, D3D12_QUERY_TYPE_TIMESTAMP, first, count, &title.back, u64::from(first) * 8)
        };
    }
}

/// A title list is reset or dropped: every submission of it has run. Its
/// spans are summed by pipeline and its blocks given back.
pub(crate) fn title_reset(list: &super::HostList) {
    let Some(title) = TITLE.get().and_then(Option::as_ref) else {
        return;
    };
    let key = std::ptr::from_ref(list) as usize;
    let mut guard = lists();
    let Some(lists) = guard.as_mut() else {
        return;
    };
    let Some(stamps) = lists.by_list.remove(&key) else {
        return;
    };
    // Read before the blocks go back (under the lock: nobody takes and
    // zeroes them meanwhile). The card wrote them before the list's last
    // submission ended.
    let read = |slot: u32| {
        // SAFETY: inside the mapping.
        unsafe { (title.data as *const u64).add(slot as usize).read_volatile() }
    };
    if stamps.closed && !stamps.spans.is_empty() {
        let mut pipes = PIPES.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pipes) = pipes.as_mut() {
            for s in &stamps.spans {
                let (x, y) = (read(s.a), read(s.b));
                let Some(p) = pipes.all.get_mut(s.pipe as usize) else {
                    continue;
                };
                if x != 0 && y >= x {
                    p.ticks += y - x;
                    p.spans += 1;
                }
                p.draws += u64::from(s.draws);
                p.dispatches += u64::from(s.dispatches);
                p.indirect += u64::from(s.indirect);
                p.groups += s.groups;
            }
        }
    }
    lists.free.extend(stamps.blocks.iter().copied());
}

/// For the frame-rate line: the top pipelines of the title's lists.
fn pipelines_line(frames: f64) {
    let Some(title) = TITLE.get().and_then(Option::as_ref) else {
        return;
    };
    let unstamped = lists().as_mut().map_or(0, |l| std::mem::take(&mut l.unstamped));
    let mut guard = PIPES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(pipes) = guard.as_mut() else {
        return;
    };
    let ms = |ticks: u64| ticks as f64 / title.ticks_per_ms / frames;
    let total: u64 = pipes.all.iter().map(|p| p.ticks).sum();
    let compute: u64 = pipes.all.iter().filter(|p| p.compute).map(|p| p.ticks).sum();
    let mesh: u64 = pipes.all.iter().filter(|p| !p.compute && p.mesh).map(|p| p.ticks).sum();
    let mut order: Vec<usize> = (0..pipes.all.len()).filter(|&i| pipes.all[i].spans > 0).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(pipes.all[i].ticks));
    order.truncate(25);
    let top: u64 = order.iter().map(|&i| pipes.all[i].ticks).sum();
    tracing::info!(
        "the title's lists by pipeline per frame (VICTORY_CARD_TIMES=1): {:.1} ms between pipeline stamps, compute {:.1}, mesh {:.1}, \
         vertex {:.1}; the top 25 below {:.1} ms ({:.0}%); {:.1} pipeline changes a frame not stamped for want of slots. A stamp \
         says where the queue was, not when a pipeline's work ended: small spans are unreliable, only sums over many spans count",
        ms(total),
        ms(compute),
        ms(mesh),
        ms(total - compute - mesh),
        ms(top),
        if total > 0 { 100.0 * top as f64 / total as f64 } else { 0.0 },
        unstamped as f64 / frames
    );
    let per = |n: u64| n as f64 / frames;
    let mut untold = Vec::new();
    for (rank, &i) in order.iter().enumerate() {
        let p = &mut pipes.all[i];
        tracing::info!(
            "  {:>2}. {:.2} ms in {:.0} spans, {:.0} dispatches of {:.0} groups, {:.0} indirect, {:.0} draws; buffer views bound in \
             tables: {:.0} read ({:.0} in the PC's memory), {:.0} written ({:.0} in the PC's memory): {} {}",
            rank + 1,
            ms(p.ticks),
            per(p.spans),
            per(p.dispatches),
            per(p.groups),
            per(p.indirect),
            per(p.draws),
            per(p.bound[0][0] + p.bound[0][1]),
            per(p.bound[0][1]),
            per(p.bound[1][0] + p.bound[1][1]),
            per(p.bound[1][1]),
            if p.compute {
                "compute"
            } else if p.mesh {
                "mesh"
            } else {
                "vertex"
            },
            p.name
        );
        if !p.told {
            p.told = true;
            untold.push((p.name.clone(), p.shaders.clone()));
        }
    }
    for p in &mut pipes.all {
        (p.ticks, p.spans, p.draws, p.dispatches, p.indirect, p.groups) = (0, 0, 0, 0, 0, 0);
        p.bound = [[0; 2]; 2];
    }
    drop(guard);
    if !untold.is_empty() {
        // Translated again on a thread of its own, for the form the
        // translator gives the console's waves (it is not kept).
        let _ = std::thread::Builder::new().name("card times: pipelines told".into()).spawn(move || tell(untold));
    }
}

/// Prints once what is known statically of these pipelines' shaders.
fn tell(pipes: Vec<(String, Vec<std::sync::Arc<crate::pipeline::Shader>>)>) {
    let limit = victory_shader::emit::loop_limit();
    for (name, shaders) in pipes {
        for shader in shaders {
            let console = shader.programs().unwrap_or_default();
            let wave64 = console.iter().any(|p| p.wave64);
            let translated = shader.translated();
            let threads = translated.and_then(|t| t.threads);
            let (size, indexed, root_srvs, root_uavs, picks) = translated.map_or((0, 0, 0, 0, 0), |t| {
                (
                    t.host.dxil.len(),
                    t.host.root_indexed_views.len(),
                    t.host.root_srvs.len(),
                    t.host.root_uavs.len(),
                    t.picks.load(std::sync::atomic::Ordering::Relaxed),
                )
            });
            let form = match victory_shader::emit::translate(shader.container()) {
                Ok(_) => victory_shader::emit::last_wave_form(),
                Err(e) => format!("not translated again ({e})"),
            };
            tracing::info!(
                "a top pipeline's {} shader {} ({name}): {size} bytes translated, console {}, threads in a group {threads:?}; {form}; \
                 loops stop at {limit} iterations (VICTORY_SHADER_LOOP_LIMIT; default {}); {root_srvs} root shader-resource and \
                 {root_uavs} root unordered-access views, {indexed} views picked from root state; stores through views picked from \
                 the heap: {}",
                shader.stage,
                shader.hash,
                if wave64 { "wave64" } else { "wave32" },
                victory_shader::emit::DEFAULT_LOOP_LIMIT,
                match picks {
                    2 => "no",
                    3 => "yes",
                    _ => "not asked",
                }
            );
        }
    }
}
