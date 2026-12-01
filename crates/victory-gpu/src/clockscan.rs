//! Finding the title's clock (`VICTORY_CLOCK_SCAN=<s>`: from that many seconds into the run, off unless set):
//! the writable memory of the title's image is read once a second for [`SAMPLES`] seconds, and places that behave
//! like a game clock are logged, for a time-of-day setting in the F1 menu. Nothing is written.
//!
//! What is looked for (the engine keeps its clock as statics; a game minute is about two real seconds):
//! - a 32-bit integer in 0..=59 that only ever stays, goes up by one, or wraps from 59 to 0, and moved at least
//!   [`MOVES`] times (minutes; seconds move every sample);
//! - a 32-bit float in [0, 24] that went up at every second sample at least, by small steps (hours as a float);
//!   the dwords around each find are logged too (the hour beside the minute).

use std::sync::OnceLock;

/// Samples, a second apart.
const SAMPLES: usize = 40;
/// Moves a minute-like value makes at least in that time.
const MOVES: u32 = 8;

/// Starts the scan once, if asked for.
pub(crate) fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    let Some(delay) = std::env::var("VICTORY_CLOCK_SCAN").ok().and_then(|v| v.trim().parse::<u64>().ok()) else {
        return;
    };
    STARTED.get_or_init(|| {
        let _ = std::thread::Builder::new().name("victory-clock-scan".into()).spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(delay));
            scan();
        });
    });
}

/// The title image's base, if it is loaded.
pub(crate) fn image_base() -> Option<usize> {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    let name: Vec<u16> = "victory-image-b99f876b74d4a77f.dll\0".encode_utf16().collect();
    // SAFETY: a plain query with a NUL-terminated name.
    let base = unsafe { GetModuleHandleW(name.as_ptr()) } as usize;
    (base != 0).then_some(base)
}

/// The writable regions of the image: (start, length).
fn writable(base: usize) -> Vec<(usize, usize)> {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};
    let mut out = Vec::new();
    let mut at = base;
    loop {
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a query into a local.
        if unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        if info.AllocationBase as usize != base {
            break;
        }
        let writable = matches!(info.Protect & 0xff, 0x04 | 0x08 | 0x40 | 0x80);
        if info.State == MEM_COMMIT && writable && info.Protect & 0x100 == 0 {
            out.push((info.BaseAddress as usize, info.RegionSize));
        }
        at = info.BaseAddress as usize + info.RegionSize;
    }
    out
}

/// The dword at `at` (memory of the image, committed and readable while it is loaded).
fn read(at: usize) -> u32 {
    // SAFETY: an aligned dword in a committed, readable region of the image.
    unsafe { std::ptr::read_volatile(at as *const u32) }
}

fn scan() {
    let Some(base) = image_base() else {
        tracing::info!("clock scan: the title's image is not loaded");
        return;
    };
    let regions = writable(base);
    let bytes: usize = regions.iter().map(|r| r.1).sum();
    tracing::info!(regions = regions.len(), mb = bytes >> 20, base = format_args!("{base:#x}"), "clock scan: the image's writable memory");
    // Candidates: (address, last value, moves, bad).
    let mut ints: Vec<(usize, u32, u32)> = Vec::new();
    let mut floats: Vec<(usize, f32, u32)> = Vec::new();
    for &(start, len) in &regions {
        for at in (start..start + len).step_by(4) {
            let v = read(at);
            if v <= 59 {
                ints.push((at, v, 0));
            }
            let f = f32::from_bits(v);
            if f.is_finite() && (0.0..=24.0).contains(&f) && f != 0.0 {
                floats.push((at, f, 0));
            }
        }
    }
    tracing::info!(ints = ints.len(), floats = floats.len(), "clock scan: first sample");
    for _ in 1..SAMPLES {
        std::thread::sleep(std::time::Duration::from_secs(1));
        ints.retain_mut(|(at, last, moves)| {
            let v = read(*at);
            let ok = v == *last || v == *last + 1 || (*last == 59 && v == 0);
            if v != *last {
                *moves += 1;
            }
            *last = v;
            ok && v <= 59
        });
        floats.retain_mut(|(at, last, ups)| {
            let f = f32::from_bits(read(*at));
            let step = f - *last;
            let ok = f.is_finite() && (0.0..=24.0).contains(&f) && (step == 0.0 || (step > 0.0 && step < 0.5) || (*last > 23.5 && f < 0.5));
            if f != *last {
                *ups += 1;
            }
            *last = f;
            ok
        });
    }
    let minutes: Vec<&(usize, u32, u32)> = ints.iter().filter(|c| c.2 >= MOVES).collect();
    let hours_f: Vec<&(usize, f32, u32)> = floats.iter().filter(|c| c.2 as usize >= SAMPLES / 2).collect();
    tracing::info!(minute_like = minutes.len(), float_hours = hours_f.len(), "clock scan: done ({SAMPLES} samples)");
    let around = |at: usize| -> String {
        (0..12usize)
            .filter_map(|k| {
                let a = (at & !3).checked_sub(16)?.checked_add(k * 4)?;
                let start_ok = regions.iter().any(|&(s, l)| a >= s && a + 4 <= s + l);
                start_ok.then(|| format!("{:+}:{}", a as isize - at as isize, read(a)))
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    for (at, v, moves) in minutes.iter().take(40) {
        tracing::info!(
            "clock scan: minute-like at image+{:#x} = {v}, moved {moves} times in {SAMPLES} s; around: {}",
            at - base,
            around(*at)
        );
    }
    for (at, f, ups) in hours_f.iter().take(40) {
        tracing::info!("clock scan: float hours at image+{:#x} = {f:.3}, moved {ups} times; around: {}", at - base, around(*at));
    }
}

/// The title's clock in the retail build b99f876b74d4a77f, as the scan found it (run cs1, 2026-12-01): a
/// year-like field (1970), then the hour, the minute and the second, 32 bits each; a second copy lies at
/// [`HOUR_COPY`]. Which of them the game keeps its time in is what [`set_hour`]'s test tells.
const HOUR: usize = 0x74d_f898;
const HOUR_COPY: usize = 0xab5_cdd0;

/// The four fields at `at` (year-like, hour, minute, second), if they look like a clock.
fn fields(at: usize) -> Option<[u32; 4]> {
    let f = [read(at - 4), read(at), read(at + 4), read(at + 8)];
    (f[0] >= 1900 && f[0] <= 2200 && f[1] <= 23 && f[2] <= 59 && f[3] <= 59).then_some(f)
}

/// Sets the game's hour (minutes and seconds to 0) in the clock found at `HOUR` (`copy`: the other one too);
/// false if the fields there do not look like a clock (another build).
pub(crate) fn set_hour(hour: u32, copy: bool) -> bool {
    let Some(base) = image_base() else { return false };
    let mut done = false;
    for (at, wanted) in [(base + HOUR, true), (base + HOUR_COPY, copy)] {
        if !wanted || fields(at).is_none() {
            continue;
        }
        // SAFETY: aligned dwords of the image's writable data, checked to be the clock's fields.
        unsafe {
            std::ptr::write_volatile(at as *mut u32, hour.min(23));
            std::ptr::write_volatile((at + 4) as *mut u32, 0);
            std::ptr::write_volatile((at + 8) as *mut u32, 0);
        }
        done = true;
    }
    done
}

/// Test (`VICTORY_CLOCK_SET=<hour>@<s>[,copy]`): sets the hour that many seconds into the run and logs both
/// clocks every 2 s for 20 s.
pub(crate) fn test_set() {
    static STARTED: OnceLock<()> = OnceLock::new();
    let Ok(spec) = std::env::var("VICTORY_CLOCK_SET") else { return };
    let copy = spec.ends_with(",copy");
    let spec = spec.trim_end_matches(",copy");
    let Some((hour, at)) = spec.split_once('@').and_then(|(h, s)| Some((h.trim().parse::<u32>().ok()?, s.trim().parse::<u64>().ok()?))) else {
        return;
    };
    STARTED.get_or_init(|| {
        let _ = std::thread::Builder::new().name("victory-clock-set".into()).spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(at));
            let Some(base) = image_base() else { return };
            tracing::info!(before = ?fields(base + HOUR), copy_before = ?fields(base + HOUR_COPY), "clock set test: before");
            let ok = set_hour(hour, copy);
            tracing::info!(ok, hour, copy, "clock set test: hour written");
            for _ in 0..10 {
                std::thread::sleep(std::time::Duration::from_secs(2));
                tracing::info!(clock = ?fields(base + HOUR), copy = ?fields(base + HOUR_COPY), "clock set test: after");
            }
        });
    });
}
