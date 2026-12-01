//! Diagnostics (`VICTORY_WC_STATS=1`): how much of what is copied up to the
//! card and back into title memory lies in memory the title asked for as
//! write-combined or uncached, which the console's CPU writes but does not
//! read back (as PC titles keep their per-frame rings in memory they only
//! write). XMem reports every protection the title asks for
//! ([`title_memory_protection`]); copies are counted by the title address
//! they start at, against the newest protection asked for there.
//!
//! Off, every call returns at once. On, a copy costs a read lock and a
//! map lookup.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};

/// Kinds of title memory, by what the title asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Kind {
    /// No protection was ever noted there (host memory, or memory the
    /// runtime gave the title another way).
    Unknown = 0,
    /// Cached for the CPU (no write-combining or uncached bit).
    Cached = 1,
    /// The console's write-combined bit (0x400).
    WriteCombined = 2,
    /// The console's uncached bit (0x200).
    Uncached = 3,
}

const KINDS: usize = 4;
const NAMES: [&str; KINDS] = ["unknown", "cached", "write-combined", "uncached"];

/// The console's protection bits for how the CPU reaches memory.
const UNCACHED: u32 = 0x200;
const WRITE_COMBINED: u32 = 0x400;

/// Whether the title's protections are kept: for the census, or for what is left on the card.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| stats() || skip_back())
}

/// Bytes refreshes took into copies in the card's memory, by 4 KiB pieces: the same as the copy held, changed.
static REFRESHED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// A refresh took `same` bytes the copy held already and `new` changed ones.
pub(crate) fn refreshed(same: u64, new: u64) {
    REFRESHED[0].fetch_add(same, Ordering::Relaxed);
    REFRESHED[1].fetch_add(new, Ordering::Relaxed);
}

/// The census's counting and lines (`VICTORY_WC_STATS=1`).
pub(crate) fn stats() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WC_STATS").is_some_and(|v| v == "1"))
}

/// Whether what shaders wrote to write-combined title memory stays on the card instead of being copied back
/// (`VICTORY_SKIP_WC_BACK`; on by default since 2026-12-01, `=0` off), except declared ranges of at most `VICTORY_SKIP_WC_KEEP` bytes
/// (1 MiB): the console's CPU writes such memory and does not read it back (uncached reads are slow), so what the
/// card writes there is the card's alone; small ranges (an exposure, a count the title may read) still come back.
/// After kylepelham/El1xr's `VICTORY_SKIP_WC_BACK` (from fxceless/victory-fork #868, #1379), written anew here.
/// A copy with a range left on the card takes only the dwords the title changes from then on (`keep_stores`).
/// Plain Series S from the user's save, A-B-B-A: 19.9 and 20.3 rendered fps as before, 20.7 and 21.2 with it;
/// frames over 100 ms 20 and 20 against 11 and 10 (runs wb0, wb1, wb1b, wb0b).
pub(crate) fn skip_back() -> bool {
    skip_wc() || skip_unknown()
}

/// `VICTORY_SKIP_WC_BACK=1` alone.
fn skip_wc() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_SKIP_WC_BACK").is_none_or(|v| v != "0"))
}

/// Memory split (`VICTORY_SKIP_BACK_UNKNOWN`; on by default since 2026-12-01, `=0` off): declared ranges over [`keep_bytes`] lying in memory
/// of unknown kind (no console protection was asked for there: the title's own heap and plain allocations, which
/// in plain Series S take 20 MB a frame of copy-back into one allocation, as much going up again) stay on the card
/// too. Unlike write-combined memory the title may read these with its CPU, so their pages are guarded
/// ([`crate::lefttrap`]): a range the CPU touched is copied back as before from then on. Plain Series S from the
/// user's save: 22.1 and 21.9 rendered fps (runs wu1, wt1) against 19.9-20.6 with neither switch, copying back
/// 14 ms and 29 MB a frame -> 6 ms and 1 MB; no page touched in 4 minutes, with or without ray tracing (wt1, rt1).
pub(crate) fn skip_unknown() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_SKIP_BACK_UNKNOWN").is_none_or(|v| v != "0"))
}

/// `VICTORY_SKIP_WC_KEEP`: declared ranges of at most this many bytes are copied back all the same.
pub(crate) fn keep_bytes() -> usize {
    static KEEP: OnceLock<usize> = OnceLock::new();
    *KEEP.get_or_init(|| std::env::var("VICTORY_SKIP_WC_KEEP").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(1 << 20))
}

/// Pieces left on the card by [`skip_back`] since the frame line took them: count, bytes.
pub(crate) static SKIPPED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Whether shader writes declared over `[from, to)` of title memory are left on the card ([`skip_back`]): the range
/// is over [`keep_bytes`] and lies wholly in one stretch the title asked for as write-combined.
pub(crate) fn leave_on_card(from: usize, to: usize) -> bool {
    if !skip_back() || to <= from || to - from <= keep_bytes() {
        return false;
    }
    let map = ranges().read().unwrap_or_else(|e| e.into_inner());
    let wc = matches!(map.range(..=from).next_back(), Some((_, &(end, Kind::WriteCombined))) if to <= end);
    // (`VICTORY_SKIP_BACK_UNKNOWN`: or no range noted anywhere in `[from, to)`.)
    let unknown = || {
        skip_unknown()
            && !matches!(map.range(..=from).next_back(), Some((_, &(end, _))) if end > from)
            && map.range(from..to).next().is_none()
            && !crate::lefttrap::touched(from, to)
    };
    if wc {
        return skip_wc();
    }
    unknown()
}

/// Start of a range -> (end, kind); ranges never overlap.
fn ranges() -> &'static RwLock<BTreeMap<usize, (usize, Kind)>> {
    static RANGES: OnceLock<RwLock<BTreeMap<usize, (usize, Kind)>>> = OnceLock::new();
    RANGES.get_or_init(|| RwLock::new(BTreeMap::new()))
}

fn kind_of_protection(protect: u32) -> Kind {
    if protect & WRITE_COMBINED != 0 {
        Kind::WriteCombined
    } else if protect & UNCACHED != 0 {
        Kind::Uncached
    } else {
        Kind::Cached
    }
}

/// The title asked for `[at, at + len)` with the console's `protect`
/// (reserved, committed or allocated): the newest word on that range.
pub fn title_memory_protection(at: usize, len: usize, protect: u32) {
    if !on() || at == 0 || len == 0 {
        return;
    }
    insert(&mut ranges().write().unwrap_or_else(|e| e.into_inner()), at, at.saturating_add(len), kind_of_protection(protect));
}

/// Puts `[from, to)` as `kind`, cutting what it overlaps.
fn insert(map: &mut BTreeMap<usize, (usize, Kind)>, from: usize, to: usize, kind: Kind) {
    // A range that starts before `from` and reaches into it keeps its head
    // (and its tail past `to`, if it reaches past).
    if let Some((&start, &(end, k))) = map.range(..from).next_back()
        && end > from
    {
        map.insert(start, (from, k));
        if end > to {
            map.insert(to, (end, k));
        }
    }
    // Ranges that start inside go; the last may keep its tail.
    let inside: Vec<usize> = map.range(from..to).map(|(&s, _)| s).collect();
    for start in inside {
        if let Some((end, k)) = map.remove(&start)
            && end > to
        {
            map.insert(to, (end, k));
        }
    }
    map.insert(from, (to, kind));
}

pub(crate) fn kind(address: usize) -> Kind {
    let map = ranges().read().unwrap_or_else(|e| e.into_inner());
    match map.range(..=address).next_back() {
        Some((_, &(end, k))) if address < end => k,
        _ => Kind::Unknown,
    }
}

/// Bytes copied up to the card (refreshes, copies, fills), by kind, and
/// what of them were counted.
static UP: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];
/// Bytes put back into title memory from what shaders wrote, by kind.
static BACK: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];

/// `bytes` of title memory at `address` were copied up.
pub(crate) fn up(address: usize, bytes: u64) {
    if stats() && bytes != 0 {
        UP[kind(address) as usize].fetch_add(bytes, Ordering::Relaxed);
    }
}

/// The submitting thread's copies of title memory for the title's own steps, by kind (0 copies, 1 fills on the
/// CPU, 2 fills batched, 3 placed copies): count, bytes, microseconds.
static STEPS: [[AtomicU64; 3]; 4] = [const { [const { AtomicU64::new(0) }; 3] }; 4];

/// A step of kind `kind` ([`STEPS`]) copied `bytes` in `us`.
pub(crate) fn step(kind: usize, bytes: u64, us: u64) {
    if stats() {
        STEPS[kind][0].fetch_add(1, Ordering::Relaxed);
        STEPS[kind][1].fetch_add(bytes, Ordering::Relaxed);
        STEPS[kind][2].fetch_add(us, Ordering::Relaxed);
    }
}

/// Of [`BACK`]'s unknown kind, by the address's 4 GiB region (`address >> 32`): bytes, and the
/// lowest address seen there (for asking the system what that memory is).
static BACK_REGION: std::sync::Mutex<BTreeMap<usize, (u64, usize)>> = std::sync::Mutex::new(BTreeMap::new());

/// What the system says the memory at `address` is: its allocation's base, the region's size,
/// state, protection and type.
fn what_is(address: usize) -> String {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a query of our own address space into a local.
    let n = unsafe { VirtualQuery(address as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
    if n == 0 {
        return "not answered".into();
    }
    let kind = match info.Type {
        0x20000 => "private",
        0x40000 => "mapped",
        0x1000000 => "image",
        _ => "-",
    };
    format!(
        "allocation {:#x}, region {:#x} +{} MB, state {:#x}, protect {:#x}, {kind}",
        info.AllocationBase as usize,
        info.BaseAddress as usize,
        info.RegionSize >> 20,
        info.State,
        info.Protect
    )
}

/// `bytes` were put back into title memory at `address`.
pub(crate) fn back(address: usize, bytes: u64) {
    if stats() && bytes != 0 {
        let k = kind(address);
        BACK[k as usize].fetch_add(bytes, Ordering::Relaxed);
        if k == Kind::Unknown {
            let mut map = BACK_REGION.lock().unwrap_or_else(|e| e.into_inner());
            let e = map.entry(address >> 32).or_insert((0, usize::MAX));
            e.0 += bytes;
            e.1 = e.1.min(address);
        }
    }
}

/// MB per frame, by kind, copied up and copied back.
pub(crate) type Sample = Option<([f64; KINDS], [f64; KINDS])>;

/// Takes the counters as the frame-rate line takes its own (every second,
/// over the same frames), so that the line printed beside it matches it.
pub(crate) fn take(frames: f64) -> Sample {
    if !stats() {
        return None;
    }
    let take = |a: &[AtomicU64; KINDS]| -> [f64; KINDS] {
        std::array::from_fn(|i| a[i].swap(0, Ordering::Relaxed) as f64 / 1e6 / frames.max(1.0))
    };
    Some((take(&UP), take(&BACK)))
}

/// With the frame-rate line: what [`take`] took, and the title memory
/// noted of each kind.
pub(crate) fn log(sample: Sample) {
    let Some((up, back)) = sample else {
        return;
    };
    if skip_back() {
        let [n, bytes] = [0, 1].map(|i| SKIPPED[i].swap(0, Ordering::Relaxed));
        tracing::info!(pieces = n, mb = bytes as f64 / 1e6, "left on the card, not copied back (VICTORY_SKIP_WC_BACK) since the last line");
    }
    let mut noted = [0u64; KINDS];
    for (start, (end, k)) in ranges().read().unwrap_or_else(|e| e.into_inner()).iter() {
        noted[*k as usize] += (end - start) as u64;
    }
    let part = |v: &[f64; KINDS]| {
        (0..KINDS).map(|i| format!("{} {:.1}", NAMES[i], v[i])).collect::<Vec<_>>().join(", ")
    };
    let taken = std::mem::take(&mut *BACK_REGION.lock().unwrap_or_else(|e| e.into_inner()));
    let regions: Vec<String> = taken
        .iter()
        .filter(|(_, (bytes, _))| *bytes >= 50_000)
        .map(|(region, (bytes, low))| {
            format!("{region:#x}_0000_0000: {:.1} MB, lowest {low:#x} ({})", *bytes as f64 / 1e6, what_is(*low))
        })
        .collect();
    let names = ["copies", "fills on the CPU", "fills batched", "placed copies"];
    let steps: Vec<String> = (0..4)
        .map(|k| {
            let [n, b, us] = [0, 1, 2].map(|i| STEPS[k][i].swap(0, Ordering::Relaxed));
            format!("{} {n} ({:.1} MB, {:.1} ms)", names[k], b as f64 / 1e6, us as f64 / 1e3)
        })
        .collect();
    tracing::info!("the title's steps done by the CPU since the last line: {}", steps.join(", "));
    let [same, new] = [0, 1].map(|i| REFRESHED[i].swap(0, Ordering::Relaxed));
    tracing::info!(
        same_mb = same as f64 / 1e6,
        changed_mb = new as f64 / 1e6,
        "refreshes into copies in the card's memory since the last line, by 4 KiB pieces: held already, changed"
    );
    if !regions.is_empty() {
        tracing::info!("copied back into memory of unknown kind since the last line, by region: {}", regions.join(", "));
    }
    tracing::info!(
        "title memory by what the title asked for (VICTORY_WC_STATS), MB per frame: copied up {}; copied back {}; \
         noted so far: {}",
        part(&up),
        part(&back),
        (0..KINDS).skip(1).map(|i| format!("{} {} MB", NAMES[i], noted[i] >> 20)).collect::<Vec<_>>().join(", ")
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_protection_wins_and_cuts_older_ranges() {
        let mut map = BTreeMap::new();
        insert(&mut map, 0x1000, 0x9000, Kind::Cached);
        insert(&mut map, 0x3000, 0x5000, Kind::WriteCombined);
        let got: Vec<_> = map.iter().map(|(&s, &(e, k))| (s, e, k)).collect();
        assert_eq!(
            got,
            [(0x1000, 0x3000, Kind::Cached), (0x3000, 0x5000, Kind::WriteCombined), (0x5000, 0x9000, Kind::Cached)]
        );
        insert(&mut map, 0x2000, 0x6000, Kind::Uncached);
        let got: Vec<_> = map.iter().map(|(&s, &(e, k))| (s, e, k)).collect();
        assert_eq!(got, [(0x1000, 0x2000, Kind::Cached), (0x2000, 0x6000, Kind::Uncached), (0x6000, 0x9000, Kind::Cached)]);
    }

    #[test]
    fn protection_bits_pick_the_kind() {
        assert_eq!(kind_of_protection(0x2404), Kind::WriteCombined);
        assert_eq!(kind_of_protection(0x2204), Kind::Uncached);
        assert_eq!(kind_of_protection(0x22004), Kind::Cached);
    }
}
