//! Title memory shaders cannot write (`VICTORY_GPU_RO_SKIP=1`; off by default until measured).
//!
//! After tyr0nsur/Darner's `DARNER_GPU_RO_SKIP` (docs/findings.md, "Clipping GPU-read-only
//! sub-ranges from shader UAV writes"). A title may reserve one placeholder, replace parts of it
//! with different console protections, and place one buffer with one raw UAV over all of them:
//! the 174 MiB heap starts with a 27 MiB constants ring asked for `PAGE_GRAPHICS_EXECUTE_READ`,
//! followed by 147 MiB `PAGE_GRAPHICS_READWRITE`. Declared whole, the UAV marks the ring as
//! written by shaders, and every fill of it waits for the lists in the air (card steps' late
//! fills, "a fill of upload memory" settles). On the console a shader store there faults, so a
//! write the declaration leaves out cannot happen.
//!
//! XMem reports each protection the title asks for (`wc::title_memory_protection` calls
//! [`noted`]); ranges whose GPU bits are read-only (0x1000 `READONLY`, 0x4000 `EXECUTE`, 0x8000
//! `EXECUTE_READ`, without 0x2000 `READWRITE` or 0x10000 `EXECUTE_READWRITE`) are kept here, and
//! [`Shadow::shader_writes`](crate::shadow::Shadow::shader_writes) declares only the rest.

use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};

const READ_ONLY_BITS: u32 = 0x1000 | 0x4000 | 0x8000;
const WRITABLE_BITS: u32 = 0x2000 | 0x1_0000;

/// Whether the console's `protect` lets shaders read but not write.
pub(crate) fn read_only(protect: u32) -> bool {
    protect & WRITABLE_BITS == 0 && protect & READ_ONLY_BITS != 0
}

/// Whether shader write declarations leave out read-only title memory.
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("VICTORY_GPU_RO_SKIP").is_some_and(|v| v == "1");
        if on {
            tracing::info!("shader writes leave out title memory the title asked to be GPU read-only (VICTORY_GPU_RO_SKIP)");
        }
        on
    })
}

/// Sorted, non-overlapping, non-touching `[start, end)` ranges.
static RANGES: RwLock<Vec<(u64, u64)>> = RwLock::new(Vec::new());
/// Lowest start and highest end in [`RANGES`] (0, 0 when empty): the common case needs no lock.
static BOUNDS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// Bytes left out of shader write declarations since the last report.
pub(crate) static LEFT_OUT: AtomicU64 = AtomicU64::new(0);

fn bounds(all: &[(u64, u64)]) {
    let (lo, hi) = match (all.first(), all.last()) {
        (Some(&(a, _)), Some(&(_, b))) => (a, b),
        _ => (0, 0),
    };
    BOUNDS[0].store(lo, Ordering::Relaxed);
    BOUNDS[1].store(hi, Ordering::Relaxed);
}

fn outside(start: u64, end: u64) -> bool {
    BOUNDS[1].load(Ordering::Relaxed) <= start || BOUNDS[0].load(Ordering::Relaxed) >= end
}

/// The title asked for `[at, at + len)` with `protect`: the newest word on the range.
pub(crate) fn noted(at: usize, len: usize, protect: u32) {
    if len == 0 || !on() {
        return;
    }
    let (start, end) = (at as u64, (at as u64).saturating_add(len as u64));
    if read_only(protect) {
        add(start, end);
        static SAID: AtomicU64 = AtomicU64::new(0);
        if SAID.fetch_add(1, Ordering::Relaxed) < 32 {
            tracing::info!(
                start = format_args!("{start:#x}"),
                len = format_args!("{len:#x}"),
                protect = format_args!("{protect:#x}"),
                "GPU read-only title memory noted (VICTORY_GPU_RO_SKIP)"
            );
        }
    } else {
        remove(start, end);
    }
}

/// The title let go of `[at, at + len)`.
pub(crate) fn freed(at: usize, len: usize) {
    if len != 0 && on() {
        remove(at as u64, (at as u64).saturating_add(len as u64));
    }
}

fn add(start: u64, end: u64) {
    let mut all = RANGES.write().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::with_capacity(all.len() + 1);
    let (mut s, mut e) = (start, end);
    let mut put = false;
    for &(a, b) in all.iter() {
        if b < s {
            out.push((a, b));
        } else if a > e {
            if !put {
                out.push((s, e));
                put = true;
            }
            out.push((a, b));
        } else {
            s = s.min(a);
            e = e.max(b);
        }
    }
    if !put {
        out.push((s, e));
    }
    *all = out;
    bounds(&all);
}

fn remove(start: u64, end: u64) {
    if outside(start, end) {
        return;
    }
    let mut all = RANGES.write().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::with_capacity(all.len() + 1);
    for &(a, b) in all.iter() {
        if b <= start || a >= end {
            out.push((a, b));
        } else {
            if a < start {
                out.push((a, start));
            }
            if b > end {
                out.push((end, b));
            }
        }
    }
    *all = out;
    bounds(&all);
}

/// The parts of `[start, start + len)` shaders may write, if read-only memory lies in it;
/// `None` when none does (the declaration stays whole).
pub(crate) fn writable_parts(start: u64, len: u64) -> Option<Vec<(u64, u64)>> {
    let end = start.saturating_add(len);
    if len == 0 || outside(start, end) {
        return None;
    }
    let all = RANGES.read().unwrap_or_else(|e| e.into_inner());
    let mut i = all.partition_point(|&(_, b)| b <= start);
    if all.get(i).is_none_or(|&(a, _)| a >= end) {
        return None;
    }
    let mut out = Vec::new();
    let mut at = start;
    while let Some(&(a, b)) = all.get(i) {
        if a >= end {
            break;
        }
        if a > at {
            out.push((at, a));
        }
        at = at.max(b.min(end));
        if at >= end {
            break;
        }
        i += 1;
    }
    if at < end {
        out.push((at, end));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes() {
        assert!(read_only(0x8004)); // EXECUTE_READ | PAGE_READWRITE for the CPU
        assert!(read_only(0x1004));
        assert!(!read_only(0x2004));
        assert!(!read_only(0x2404));
        assert!(!read_only(0x9004 | 0x2000));
        assert!(!read_only(0x04));
    }

    #[test]
    fn prefix_clipped_suffix_kept() {
        let base = 0x7_0000_0000u64;
        add(base, base + 0x1b0_0000);
        let parts = writable_parts(base, 0xae0_0000).unwrap();
        assert_eq!(parts, vec![(base + 0x1b0_0000, base + 0xae0_0000)]);
        assert_eq!(writable_parts(base, 0x1000).unwrap(), vec![]);
        assert!(writable_parts(base + 0x1b0_0000, 0x1000).is_none());
        remove(base + 0x10_0000, base + 0x20_0000);
        let parts = writable_parts(base, 0x1b0_0000).unwrap();
        assert_eq!(parts, vec![(base + 0x10_0000, base + 0x20_0000)]);
        remove(base, base + 0x1b0_0000);
        assert!(writable_parts(base, 0xae0_0000).is_none());
    }
}
