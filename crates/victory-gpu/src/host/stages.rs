//! Where a submission's time goes on the thread that prepares it
//! (`VICTORY_STAGE_TIMES=1`; off by default): [`Host::submit`] cut into the
//! stages it runs one after the other, and for each the wall time, the time
//! the thread was on the processor and so the time it was off it. Parts of
//! the stages (the refreshes on the threads beside, textures, preludes, ...)
//! are counted on their own ([`sub`]), and the time taken from the stage they
//! are in. Beside the stages: the time this thread stood blocked in a join
//! with the threads beside, a wait for the card or the landings, and the
//! write watch's locks ([`blocked`]), counted only inside a submission.
//!
//! The time on the processor is the thread's cycles (`QueryThreadCycleTime`,
//! counted in the processor's time-stamp clock on this Windows), over the
//! time-stamp clock's ticks per millisecond measured against the wall clock
//! between two lines. `GetThreadTimes` was not taken: it moves at the clock
//! interrupts (15.6 ms, or 1 ms at best), more than most stages last.
//!
//! The thread's page faults are not counted: Windows tells them per process
//! only.
//!
//! [`Host::submit`]: super::Host::submit

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryThreadCycleTime(thread: *mut std::ffi::c_void, cycles: *mut u64) -> i32;
}

/// Read here: whether the stages are timed (`VICTORY_STAGE_TIMES=1`).
#[inline]
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_STAGE_TIMES").is_some_and(|v| v == "1"))
}

// The stages of a submission, in the order they run.
pub(crate) const LOCK: usize = 0;
pub(crate) const CARD_STEPS: usize = 1;
pub(crate) const FLIGHTS: usize = 2;
pub(crate) const HEAPS_SWEEP: usize = 3;
pub(crate) const GATHER: usize = 4;
pub(crate) const ASK: usize = 5;
pub(crate) const STALE: usize = 6;
pub(crate) const FRONT: usize = 7;
pub(crate) const STEPS: usize = 8;
pub(crate) const LAST: usize = 9;
pub(crate) const SNAPSHOTS: usize = 10;
pub(crate) const CARD: usize = 11;
pub(crate) const HEAPS_END: usize = 12;
pub(crate) const SENDING: usize = 13;
pub(crate) const END_WAIT: usize = 14;
pub(crate) const AIR: usize = 15;
pub(crate) const BACK: usize = 16;
// Parts inside the stages ([`sub`]).
const FIRST_PART: usize = 17;
pub(crate) const FRONT_POOL: usize = 17;
pub(crate) const FLUSH: usize = 18;
pub(crate) const SHADER_WRITES: usize = 19;
pub(crate) const OURS: usize = 20;
pub(crate) const TEXTURES: usize = 21;
pub(crate) const FILLS: usize = 22;
pub(crate) const PRELUDE: usize = 23;
const N: usize = 24;

const NAMES: [&str; N] = [
    "waiting for the submission lock",
    "planning steps done on the card",
    "waiting for flights",
    "the heaps' records and the sweep",
    "gathering what to ask about",
    "asking the write watch",
    "title bytes under flights' writes",
    "refreshes in front (planning them; refreshes ahead of writes)",
    "the lists' steps (copies and the rest not below)",
    "the last refreshes",
    "snapshots",
    "copies in the card's memory",
    "waiting for the heaps' records",
    "sending (and what follows the card's end)",
    "waiting for the card at the end",
    "noting what is in the air",
    "copying back",
    "the refreshes in front on the threads beside (handing out, working, joining)",
    "flushes of refreshes (before steps that write title memory, and the last)",
    "shader-write steps (a copy's refresh, the snapshot)",
    "steps of ours (work run at submission)",
    "textures brought up to date",
    "fills",
    "preludes",
];

// What this thread may stand blocked in ([`blocked`], [`stood`]).
pub(crate) const JOIN: usize = 0;
const STOOD: usize = 1;
/// The write watch's waits by their number in `watch::waited`: the ranges
/// held by another asking, the journal read, the journal noted, the guards.
pub(crate) const WATCH: usize = 2;
/// `VICTORY_TWO_STAGE`: the wait for the next submission's asking made beside
/// (`super::early::take`; that thread's own time is in its own line).
pub(crate) const EARLY: usize = 6;
const NB: usize = 7;

const BLOCKED: [&str; NB] = [
    "joins with the threads beside (wide)",
    "waits for the card or the landings (from just before the wait; at a waited submission's end from its sending)",
    "the asked ranges held by another asking (Asking::hold)",
    "the journal's lock to read",
    "the journal's lock to note",
    "the guards' lock (watch.rs)",
    "the asking made beside for this submission (VICTORY_TWO_STAGE)",
];

/// Per role ([`sending`]: 1, the thread that sends packets with
/// `VICTORY_PIPE`; 0 the one that prepares), per stage: wall nanoseconds, the
/// thread's cycles, times entered.
static STAGES_OF: [[[AtomicU64; 3]; N]; 2] = [const { [const { [const { AtomicU64::new(0) }; 3] }; N] }; 2];
/// Per role, per kind of block: wall nanoseconds, the thread's cycles, times.
static BLOCKS_OF: [[[AtomicU64; 3]; NB]; 2] = [const { [const { [const { AtomicU64::new(0) }; 3] }; NB] }; 2];
/// Per role, submissions (packets) timed, and their wall nanoseconds and
/// cycles in all.
static ALL_OF: [[AtomicU64; 3]; 2] = [const { [const { AtomicU64::new(0) }; 3] }; 2];

thread_local! {
    /// This thread's role (see [`STAGES_OF`]).
    static ROLE: Cell<usize> = const { Cell::new(0) };
}

/// From now on this thread sends packets (`VICTORY_PIPE`, 1) or prepares
/// (0): its stages are counted apart. The role it had.
pub(crate) fn role_as(now: usize) -> usize {
    ROLE.with(|role| role.replace(now.min(1)))
}

fn role() -> usize {
    ROLE.with(Cell::get)
}

#[allow(non_snake_case)]
fn STAGES() -> &'static [[AtomicU64; 3]; N] {
    &STAGES_OF[role()]
}

#[allow(non_snake_case)]
fn BLOCKS() -> &'static [[AtomicU64; 3]; NB] {
    &BLOCKS_OF[role()]
}

#[allow(non_snake_case)]
fn ALL() -> &'static [AtomicU64; 3] {
    &ALL_OF[role()]
}

#[derive(Clone, Copy)]
struct Mark {
    stage: u8,
    at: Instant,
    cycles: u64,
}

thread_local! {
    /// While this thread is in a timed submission: the stage it is in, since
    /// when, and its cycles then.
    static MARK: Cell<Option<Mark>> = const { Cell::new(None) };
    /// The submission's beginning, the same way.
    static BEGAN: Cell<Option<(Instant, u64)>> = const { Cell::new(None) };
}

/// This thread's cycles so far.
#[inline]
fn cycles() -> u64 {
    let mut cycles = 0;
    // SAFETY: the pseudo-handle of the calling thread (`GetCurrentThread`).
    unsafe { QueryThreadCycleTime(-2isize as *mut std::ffi::c_void, &mut cycles) };
    cycles
}

/// The stage this thread is in ends now and `stage` begins; the one that
/// ended, if it is in a timed submission.
fn switch(stage: usize) -> Option<usize> {
    MARK.with(|mark| {
        let was = mark.get()?;
        let (at, cycles) = ended(was);
        if usize::from(was.stage) != stage {
            STAGES()[stage][2].fetch_add(1, Relaxed);
        }
        mark.set(Some(Mark { stage: stage as u8, at, cycles }));
        Some(usize::from(was.stage))
    })
}

/// The stage of `was` ends now, counted; now and the cycles now.
#[inline]
fn ended(was: Mark) -> (Instant, u64) {
    let (at, cycles) = (Instant::now(), cycles());
    let counts = &STAGES()[usize::from(was.stage)];
    counts[0].fetch_add((at - was.at).as_nanos() as u64, Relaxed);
    counts[1].fetch_add(cycles.wrapping_sub(was.cycles), Relaxed);
    (at, cycles)
}

/// Whether this thread is in a timed submission.
#[inline]
fn inside() -> bool {
    MARK.with(|mark| mark.get().is_some())
}

/// A submission timed from here until dropped, in [`LOCK`] first.
pub(crate) struct Submission(bool);

/// At the beginning of [`super::Host::submit`]. (One in another on the same
/// thread is not timed on its own: it is in the stage it began in.)
#[inline]
pub(crate) fn begin() -> Submission {
    if !on() || inside() {
        return Submission(false);
    }
    let (at, cycles) = (Instant::now(), cycles());
    MARK.with(|mark| mark.set(Some(Mark { stage: LOCK as u8, at, cycles })));
    BEGAN.with(|began| began.set(Some((at, cycles))));
    STAGES()[LOCK][2].fetch_add(1, Relaxed);
    Submission(true)
}

impl Submission {
    /// The stage `stage` begins.
    #[inline]
    pub(crate) fn next(&self, stage: usize) {
        if self.0 {
            switch(stage);
        }
    }
}

impl Drop for Submission {
    fn drop(&mut self) {
        if !self.0 {
            return;
        }
        let Some((now, cycles_now)) = MARK.with(|mark| mark.take()).map(ended) else {
            return;
        };
        if let Some((at, cycles)) = BEGAN.with(|began| began.take()) {
            ALL()[0].fetch_add(1, Relaxed);
            ALL()[1].fetch_add((now - at).as_nanos() as u64, Relaxed);
            ALL()[2].fetch_add(cycles_now.wrapping_sub(cycles), Relaxed);
        }
    }
}

/// A part of the stage it is in, until dropped (then that stage again).
pub(crate) struct Sub(u8);

const NONE: u8 = u8::MAX;

/// The part `part` of the stage this thread is in, if it is in a timed
/// submission.
#[inline]
pub(crate) fn sub(part: usize) -> Sub {
    if !on() {
        return Sub(NONE);
    }
    Sub(switch(part).map_or(NONE, |was| was as u8))
}

/// [`sub`] if `when`.
#[inline]
pub(crate) fn sub_if(when: bool, part: usize) -> Sub {
    if when { sub(part) } else { Sub(NONE) }
}

impl Drop for Sub {
    #[inline]
    fn drop(&mut self) {
        if self.0 != NONE {
            switch(usize::from(self.0));
        }
    }
}

/// This thread blocked in `what` until dropped (counted inside a timed
/// submission only).
pub(crate) struct Blocked(usize, Option<(Instant, u64)>);

#[inline]
pub(crate) fn blocked(what: usize) -> Blocked {
    if !on() || !inside() {
        return Blocked(what, None);
    }
    Blocked(what, Some((Instant::now(), cycles())))
}

impl Drop for Blocked {
    #[inline]
    fn drop(&mut self) {
        if let Some((at, cycles)) = self.1 {
            let counts = &BLOCKS()[self.0];
            counts[0].fetch_add(at.elapsed().as_nanos() as u64, Relaxed);
            counts[1].fetch_add(self::cycles().wrapping_sub(cycles), Relaxed);
            counts[2].fetch_add(1, Relaxed);
        }
    }
}

/// `f`, this thread blocked in `what` meanwhile ([`blocked`]).
#[inline]
pub(crate) fn blocking<T>(what: usize, f: impl FnOnce() -> T) -> T {
    let _blocked = blocked(what);
    f()
}

/// `host::stood`: this thread waited for the card or the landings from
/// `since` until now (its time on the processor is not read).
#[inline]
pub(crate) fn stood(since: Instant) {
    if !on() || !inside() {
        return;
    }
    let counts = &BLOCKS()[STOOD];
    counts[0].fetch_add(since.elapsed().as_nanos() as u64, Relaxed);
    counts[2].fetch_add(1, Relaxed);
}

/// The time-stamp clock now.
#[cfg(target_arch = "x86_64")]
fn tsc() -> u64 {
    // SAFETY: a plain read of the clock.
    unsafe { std::arch::x86_64::_rdtsc() }
}

/// (Not known here: the time on the processor is left out of the line.)
#[cfg(not(target_arch = "x86_64"))]
fn tsc() -> u64 {
    0
}

/// Every second of the frame meter, with that second's frames: every 5 s
/// the line, per frame.
pub(crate) fn line(frames: f64) {
    if !on() {
        return;
    }
    // Since the last line: when, the time-stamp clock then, frames.
    static SINCE: std::sync::Mutex<Option<(Instant, u64, f64)>> = std::sync::Mutex::new(None);
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let (now, tsc) = (Instant::now(), tsc());
    let Some((then, tsc_then, counted)) = *since else {
        // The first: what came before is of no frames counted.
        for n in STAGES_OF.iter().flatten().flatten().chain(BLOCKS_OF.iter().flatten().flatten()).chain(ALL_OF.iter().flatten()) {
            n.store(0, Relaxed);
        }
        *since = Some((now, tsc, 0.0));
        return;
    };
    let counted = counted + frames;
    let wall = now - then;
    if wall < std::time::Duration::from_secs(5) {
        *since = Some((then, tsc_then, counted));
        return;
    }
    // Ticks of the time-stamp clock (the thread's cycles' unit) per ms.
    let per_ms = tsc.wrapping_sub(tsc_then) as f64 / (wall.as_secs_f64() * 1e3);
    let frames = counted.max(1.0);
    *since = Some((now, tsc, 0.0));
    drop(since);
    let ms = |ns: u64| ns as f64 / 1e6 / frames;
    let cpu = |cycles: u64| if per_ms > 0.0 { cycles as f64 / per_ms / frames } else { 0.0 };
    let three = |ns: u64, cycles: u64| {
        let (w, c) = (ms(ns), cpu(cycles));
        format!("{w:.2}/{c:.2}/{:.2}", (w - c).max(0.0))
    };
    for role in 0..2 {
        line_of(role, frames, per_ms, &ms, &three);
    }
}

/// [`line`] of the threads of `role` ([`STAGES_OF`]): the sending thread's only
/// when it sent something.
fn line_of(role: usize, frames: f64, per_ms: f64, ms: &dyn Fn(u64) -> f64, three: &dyn Fn(u64, u64) -> String) {
    let (stages_of, blocks_of, all_of) = (&STAGES_OF[role], &BLOCKS_OF[role], &ALL_OF[role]);
    let mut stages = Vec::new();
    let mut parts = Vec::new();
    let (mut sum_ns, mut sum_cycles) = (0, 0);
    for (i, counts) in stages_of.iter().enumerate() {
        let [ns, cycles, n] = [0, 1, 2].map(|k| counts[k].swap(0, Relaxed));
        if n == 0 && ns == 0 {
            continue;
        }
        sum_ns += ns;
        sum_cycles += cycles;
        let text = format!("{} {}", NAMES[i], three(ns, cycles));
        if i < FIRST_PART {
            stages.push(text);
        } else {
            parts.push(format!("{text} ({:.0} times)", n as f64 / frames));
        }
    }
    let mut blocks = Vec::new();
    for (i, counts) in blocks_of.iter().enumerate() {
        let [ns, cycles, n] = [0, 1, 2].map(|k| counts[k].swap(0, Relaxed));
        if n == 0 {
            continue;
        }
        if i == STOOD {
            blocks.push(format!("{} {:.0} times {:.2} ms", BLOCKED[i], n as f64 / frames, ms(ns)));
        } else {
            blocks.push(format!("{} {:.0} times {}", BLOCKED[i], n as f64 / frames, three(ns, cycles)));
        }
    }
    let [submissions, all_ns, all_cycles] = [0, 1, 2].map(|k| all_of[k].swap(0, Relaxed));
    if role == 1 && submissions == 0 {
        return;
    }
    tracing::info!(
        "{} per frame, stage by stage as they run (VICTORY_STAGE_TIMES; ms wall/on the processor/off it, \
         {:.1} {}): {}; inside those, and not counted in them: {}; blocked meanwhile in: {}; in all {} (the stages' sum {}; the \
         processor's time-stamp clock {:.2} GHz as measured)",
        if role == 0 { "the submitting thread's submissions" } else { "the sending thread's packets (VICTORY_PIPE)" },
        submissions as f64 / frames,
        if role == 0 { "submissions" } else { "packets" },
        stages.join(", "),
        if parts.is_empty() { "nothing".to_owned() } else { parts.join(", ") },
        if blocks.is_empty() { "nothing".to_owned() } else { blocks.join(", ") },
        three(all_ns, all_cycles),
        three(sum_ns, sum_cycles),
        per_ms / 1e6,
    );
}
