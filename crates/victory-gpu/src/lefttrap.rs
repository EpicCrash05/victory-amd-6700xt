//! The guard over title memory whose shader results were left on the card (`VICTORY_SKIP_BACK_UNKNOWN`; on with
//! it, `VICTORY_LEFT_TRAP=0` off; `=1` on alone, a census). The 4 KiB pages lying wholly in such a range are made
//! guard pages when the range is left; the first access to each (a read or a write, by the title or by our own
//! copies) raises a guard fault, which the system answers by clearing the guard. This handler, ahead of the
//! others, counts it, notes the page as touched and lets the access go on. A range with a touched page is copied
//! back as before from then on ([`touched`]): the CPU uses that memory, so it gets the card's results again, at
//! the cost of the one access that faulted (which saw what title memory held before). In plain Series S from the
//! user's save no page was ever touched (run wt1: 5138 pages guarded for 4 minutes, no access).

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

const PAGE: usize = 4096;

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = match std::env::var("VICTORY_LEFT_TRAP").as_deref() {
            Ok("1") => true,
            Ok("0") => false,
            _ => crate::wc::skip_unknown(),
        };
        if on {
            install();
        }
        on
    })
}

/// Pages guarded once (a page stays here after a touch, so it is never guarded again).
static ARMED: Mutex<BTreeSet<usize>> = Mutex::new(BTreeSet::new());
/// Pages the CPU touched, as the handler wrote them down without allocating (it may run inside the title's heap
/// code): page + 1 per slot, in order; [`RING_LEN`] slots taken, past the end [`OVERFLOW`] (then every range
/// counts as touched).
const RING: usize = 8192;
static TOUCHES: [AtomicUsize; RING] = [const { AtomicUsize::new(0) }; RING];
static RING_LEN: AtomicUsize = AtomicUsize::new(0);
static OVERFLOW: AtomicBool = AtomicBool::new(false);
/// The touches taken from the ring so far, and how many slots that was.
static TOUCHED: Mutex<(BTreeSet<usize>, usize)> = Mutex::new((BTreeSet::new(), 0));

/// Whether the CPU touched a page of `[from, to)` while results were left on the card there: then they are copied
/// back as before.
pub(crate) fn touched(from: usize, to: usize) -> bool {
    if !on() || to <= from {
        return false;
    }
    if OVERFLOW.load(Ordering::Relaxed) {
        return true;
    }
    let mut t = TOUCHED.lock().unwrap_or_else(|e| e.into_inner());
    let len = RING_LEN.load(Ordering::Acquire).min(RING);
    while t.1 < len {
        let v = TOUCHES[t.1].load(Ordering::Acquire);
        if v == 0 {
            // Taken but not written yet: the next call has it.
            break;
        }
        t.0.insert(v - 1);
        t.1 += 1;
    }
    t.0.range(from / PAGE..=(to - 1) / PAGE).next().is_some()
}

/// Since the last line: pages armed; guard faults by the title reading, the title writing, our own copies; and
/// since the start, the same three.
static COUNTS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
/// The last instruction address of a title access, for the log.
static LAST_SITE: AtomicU64 = AtomicU64::new(0);

/// Shader results over `[from, to)` were left on the card: guard the pages wholly inside, where the memory is
/// plain read-write (anything else is left as it is).
pub(crate) fn arm(from: usize, to: usize) {
    if !on() || crate::wc::kind(from) != crate::wc::Kind::Unknown {
        return;
    }
    use windows_sys::Win32::System::Memory::{PAGE_GUARD, PAGE_READWRITE, VirtualProtect};
    let first = from.div_ceil(PAGE);
    let end = to / PAGE;
    if end <= first {
        return;
    }
    let mut armed = ARMED.lock().unwrap_or_else(|e| e.into_inner());
    let mut page = first;
    while page < end {
        // The run of pages not guarded yet.
        if armed.contains(&page) {
            page += 1;
            continue;
        }
        let mut stop = page + 1;
        while stop < end && !armed.contains(&stop) {
            stop += 1;
        }
        let mut old = 0;
        // SAFETY: a protection change of committed title memory; the guard is answered by `on_guard`.
        let done = unsafe { VirtualProtect((page * PAGE) as *const _, (stop - page) * PAGE, PAGE_READWRITE | PAGE_GUARD, &mut old) } != 0;
        if done && old != PAGE_READWRITE {
            // Not plain memory (or mixed): give the old protection back and leave it.
            let mut again = 0;
            // SAFETY: as above, back to what it was.
            unsafe { VirtualProtect((page * PAGE) as *const _, (stop - page) * PAGE, old, &mut again) };
        } else if done {
            armed.extend(page..stop);
            COUNTS[0].fetch_add((stop - page) as u64, Ordering::Relaxed);
        }
        page = stop;
    }
}

fn install() {
    use windows_sys::Win32::Foundation::{NTSTATUS, STATUS_GUARD_PAGE_VIOLATION};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS,
    };
    unsafe extern "system" fn on_guard(info: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: the system passes the exception being dispatched.
        let r = unsafe { &*(*info).ExceptionRecord };
        if r.ExceptionCode != STATUS_GUARD_PAGE_VIOLATION as NTSTATUS || r.NumberParameters < 2 {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let page = r.ExceptionInformation[1] / PAGE;
        // (Waiting for the set is safe: it is never held while title memory is touched, so the thread holding it
        // cannot be this one, and it waits for nobody. Looking does not allocate.)
        if !ARMED.lock().unwrap_or_else(|e| e.into_inner()).contains(&page) {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let i = RING_LEN.fetch_add(1, Ordering::AcqRel);
        if i < RING {
            TOUCHES[i].store(page + 1, Ordering::Release);
        } else {
            OVERFLOW.store(true, Ordering::Relaxed);
        }
        let slot = if crate::safecopy::failing_exit(r.ExceptionAddress as usize).is_some() {
            3
        } else if r.ExceptionInformation[0] == 1 {
            2
        } else {
            LAST_SITE.store(r.ExceptionAddress as u64, Ordering::Relaxed);
            1
        };
        COUNTS[slot].fetch_add(1, Ordering::Relaxed);
        COUNTS[slot + 3].fetch_add(1, Ordering::Relaxed);
        // The system cleared the guard: the access goes through when it runs again.
        EXCEPTION_CONTINUE_EXECUTION
    }
    // SAFETY: the handler only reads the record and our own set.
    unsafe {
        AddVectoredExceptionHandler(1, Some(on_guard));
    }
    tracing::info!("guard pages over shader results left on the card, counting the CPU's touches (VICTORY_LEFT_TRAP)");
}

/// With the frame-rate line.
pub(crate) fn log() {
    if !on() {
        return;
    }
    let [armed, read, write, ours] = [0, 1, 2, 3].map(|i| COUNTS[i].swap(0, Ordering::Relaxed));
    let [all_read, all_write, all_ours] = [4, 5, 6].map(|i| COUNTS[i].load(Ordering::Relaxed));
    let guarded = ARMED.lock().map(|a| a.len()).unwrap_or(0).saturating_sub(RING_LEN.load(Ordering::Relaxed));
    tracing::info!(
        armed,
        guarded,
        read,
        write,
        ours,
        all_read,
        all_write,
        all_ours,
        site = format_args!("{:#x}", LAST_SITE.load(Ordering::Relaxed)),
        "pages left on the card touched by the CPU since the last line (VICTORY_LEFT_TRAP): first reads and writes \
         by the title, and by our own copies"
    );
}
