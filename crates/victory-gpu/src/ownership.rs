//! PC-native memory, steps 2 and 2b (`VICTORY_PC_MEMORY=1`; off by default,
//! and then nothing here runs). Ported from Keel62155/VIctoryUnified 5.0.2
//! (`ownership.rs`), without its census (step 1) and step 2c, which needs
//! their in-order card copies for title copies (`place.rs`) and settle.
//!
//! The console has one memory. Here a title buffer the card uses has a host
//! copy ([`crate::shadow`]): what the title's CPU writes goes up to it before a
//! submission (a refresh). A buffer made without unordered access cannot be
//! written by shaders, so it is CPU-only from the start:
//!
//! - **Step 2:** where its copy would otherwise have its one side in the PC's
//!   memory (read by the card over the bus at every use), that side is a
//!   `D3D12_HEAP_TYPE_GPU_UPLOAD` buffer (Resizable BAR), which the CPU's
//!   refresh writes as it wrote the PC's memory and shaders read in the card's
//!   own memory.
//! - **Step 2b** (`VICTORY_PC_MEMORY_BAR_FIRST`, on with step 2): the same,
//!   before a two-sided card copy is looked for, for a buffer whose memory no
//!   title buffer copy has written so far: no CPU side, no sends of changed
//!   runs with each submission, no steps on the card for it. Title copies mark
//!   the 64 KiB blocks they write ([`title_copied`]); a buffer filled by a copy
//!   before its first use keeps its card copy. A title copy into a placed
//!   buffer afterwards is counted in the line ("copied into after placement"):
//!   it is done on the CPU under submissions that may still read the buffer.
//!
//! Budget: `VICTORY_PC_MEMORY_BAR_MB` (2048), and a fifth of the card's budget
//! stays free.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Whether the PC-native memory steps are on (`VICTORY_PC_MEMORY=1`).
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PC_MEMORY").is_some_and(|v| v == "1"))
}

/// Whether step 2 is on: with `VICTORY_PC_MEMORY=1`, unless
/// `VICTORY_PC_MEMORY_BAR_MB=0`.
pub(crate) fn bar_copies() -> bool {
    on() && bar_most() > 0
}

/// Whether step 2b is on (with step 2; `VICTORY_PC_MEMORY_BAR_FIRST`, on).
pub(crate) fn bar_first() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    bar_copies() && *ON.get_or_init(|| std::env::var_os("VICTORY_PC_MEMORY_BAR_FIRST").is_none_or(|v| v != "0"))
}

/// The most bytes of such copies at once (`VICTORY_PC_MEMORY_BAR_MB`, 2048).
fn bar_most() -> u64 {
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| {
        std::env::var("VICTORY_PC_MEMORY_BAR_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(2048) << 20
    })
}

/// Copies alive (bytes, count); refusals
/// (count, bytes); step-2b placements; bytes title copies wrote into placed
/// buffers after placement.
static BAR_LIVE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static BAR_REFUSED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static BAR_FIRST: AtomicU64 = AtomicU64::new(0);
static BAR_COPIED_INTO: AtomicU64 = AtomicU64::new(0);

/// Takes room for a copy of `size` bytes; false at the most.
pub(crate) fn bar_take(size: u64) -> bool {
    if BAR_LIVE[0].fetch_add(size, Relaxed) + size > bar_most() {
        BAR_LIVE[0].fetch_sub(size, Relaxed);
        bar_refused(size);
        return false;
    }
    BAR_LIVE[1].fetch_add(1, Relaxed);
    true
}

/// Gives back the room of a copy of `size` bytes.
pub(crate) fn bar_gone(size: u64) {
    BAR_LIVE[0].fetch_sub(size, Relaxed);
    BAR_LIVE[1].fetch_sub(1, Relaxed);
}

/// A buffer that could have had such a copy did not (budget, most, or host).
pub(crate) fn bar_refused(size: u64) {
    BAR_REFUSED[0].fetch_add(1, Relaxed);
    BAR_REFUSED[1].fetch_add(size, Relaxed);
}

/// Blocks of 64 KiB of title memory below this address are marked; above it a
/// block counts as written (never placed by step 2b).
const MARKED_BELOW: usize = 1 << 40;
const BLOCK_SHIFT: u32 = 16;
const MARK_WORDS: usize = (MARKED_BELOW >> BLOCK_SHIFT) / 64;
const WRITTEN: usize = 0;
const PLACED: usize = 1;

/// One bit per 64 KiB block: written by a title buffer copy; and covered by a
/// step 2/2b copy (set when one is placed, left set when it goes).
fn marks(which: usize) -> &'static [AtomicU64] {
    static MARKS: [std::sync::OnceLock<Box<[AtomicU64]>>; 2] = [const { std::sync::OnceLock::new() }; 2];
    MARKS[which].get_or_init(|| (0..MARK_WORDS).map(|_| AtomicU64::new(0)).collect())
}

fn blocks(at: usize, len: usize) -> std::ops::Range<usize> {
    (at >> BLOCK_SHIFT)..((at + len.max(1) - 1) >> BLOCK_SHIFT) + 1
}

fn set(which: usize, at: usize, len: usize) {
    if at.saturating_add(len) > MARKED_BELOW {
        return;
    }
    let m = marks(which);
    for b in blocks(at, len) {
        m[b / 64].fetch_or(1 << (b % 64), Relaxed);
    }
}

fn any(which: usize, at: usize, len: usize) -> bool {
    if at.saturating_add(len) > MARKED_BELOW {
        return true;
    }
    let m = marks(which);
    blocks(at, len).any(|b| m[b / 64].load(Relaxed) & (1 << (b % 64)) != 0)
}

/// A title buffer copy writes `[at, at + len)` of title memory: marked, and
/// counted if a placed copy may hold it.
pub(crate) fn title_copied(at: usize, len: usize) {
    if !bar_copies() || len == 0 {
        return;
    }
    if bar_first() {
        set(WRITTEN, at, len);
    }
    if BAR_LIVE[1].load(Relaxed) > 0 && any(PLACED, at, len) {
        BAR_COPIED_INTO.fetch_add(len as u64, Relaxed);
    }
}

/// Whether a title buffer copy wrote any of `[at, at + len)` so far.
pub(crate) fn title_written(at: usize, len: usize) -> bool {
    any(WRITTEN, at, len)
}

/// A copy of step 2 holds `[at, at + len)`.
pub(crate) fn bar_holds(at: usize, len: usize) {
    set(PLACED, at, len);
}

/// A step-2b copy holds `[at, at + len)`.
pub(crate) fn bar_placed(at: usize, len: usize) {
    bar_holds(at, len);
    BAR_FIRST.fetch_add(1, Relaxed);
}

#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
/// The line, with the frame-rate line (`frames` since the last one).
pub(crate) fn line(frames: f64) {
    if !bar_copies() || frames <= 0.0 {
        return;
    }
    let mb = |b: u64| b as f64 / (1u64 << 20) as f64;
    tracing::info!(
        "PC memory (VICTORY_PC_MEMORY=1, BAR_MB={}, BAR_FIRST={}): {} title buffers in card memory the CPU writes, {:.0} MB \
         ({} placed before a card copy so far); per frame {:.3} MB copied into after placement \
         by title copies (on the CPU; should stay near 0); {} turned down so far ({:.0} MB: budget or most)",
        bar_most() >> 20,
        u8::from(bar_first()),
        BAR_LIVE[1].load(Relaxed),
        mb(BAR_LIVE[0].load(Relaxed)),
        BAR_FIRST.load(Relaxed),
        mb(BAR_COPIED_INTO.swap(0, Relaxed)) / frames,
        BAR_REFUSED[0].load(Relaxed),
        mb(BAR_REFUSED[1].load(Relaxed)),
    );
}
