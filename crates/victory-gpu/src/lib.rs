//! D3D12.X on host D3D12.
//!
//! D3D12.X records commands from code inlined into the title, which writes
//! packets into the command list while its put pointer is below a limit and
//! calls the list's method otherwise. Our lists keep the limits at zero, so
//! every command arrives here as a call, to be run on host D3D12. The
//! title's GPU addresses are CPU addresses (console memory is unified).
//!
//! [`device`] is the device object titles create, [`dxgi`] its adapter side,
//! [`resource`] heaps and resources, [`fence`] fences, [`queue`] command
//! queues, [`list`] command allocators and lists, [`descriptor`]
//! descriptor heaps, [`root`] root signatures, [`query`] query heaps,
//! [`signature`] command signatures, [`pipeline`] pipeline states,
//! [`frame`] frame pacing, [`object`] what all console graphics objects
//! share, [`console`] which console model the title sees. Planned:
//! `present` (swap chain).

/// Whether the F1 settings menu is shown (`host::menu`): the input module gives the title no keyboard
/// while it is.
pub static SETTINGS_MENU_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
mod ambient;
#[cfg(windows)]
mod lightprobe;
#[cfg(windows)]
mod texlate;
#[cfg(windows)]
mod texstore;
#[cfg(all(windows, feature = "diagnostics"))]
mod capture;
#[cfg(windows)]
mod compose;
pub mod console;
mod wc;
mod gpu_ro;
pub mod hwrt;
mod hwrt_compat;
mod lefttrap;
#[cfg(all(windows, feature = "diagnostics"))]
mod copystat;
#[cfg(all(windows, feature = "diagnostics"))]
mod faultbook;
#[cfg(windows)]
mod cores;
pub mod descriptor;
pub mod device;
#[cfg(windows)]
mod draw;
pub mod dxgi;
#[cfg(windows)]
pub mod external;
pub mod fence;
pub mod frame;
pub mod fsr_fg;
#[cfg(windows)]
pub mod fsr_clean;
#[cfg(all(windows, feature = "diagnostics"))]
mod book;
#[cfg(windows)]
mod host;
#[cfg(windows)]
mod indirect;
#[cfg(windows)]
mod inplace;
#[cfg(windows)]
mod suballoc;
#[cfg(windows)]
mod port;
#[cfg(windows)]
mod port_cbv;
#[cfg(windows)]
pub mod port_descriptors;
#[cfg(windows)]
mod port_journal;
#[cfg(windows)]
mod land;
pub mod list;
pub mod object;
pub mod pipeline;
#[cfg(windows)]
mod picked;
#[cfg(windows)]
mod pool;
#[cfg(all(windows, feature = "diagnostics"))]
mod popwatch;
#[cfg(windows)]
mod primitive;
pub mod query;
pub mod queue;
#[cfg(all(windows, feature = "diagnostics"))]
pub mod replay;
#[cfg(windows)]
mod residency;
pub mod resource;
mod rootcache;
pub mod root;
#[cfg(windows)]
mod safecopy;
#[cfg(windows)]
mod sampler;
#[cfg(windows)]
pub mod shader_cache;
#[cfg(windows)]
mod memory;
#[cfg(windows)]
mod ownership;
#[cfg(windows)]
mod shadow;
#[cfg(windows)]
mod tiles;
#[cfg(windows)]
mod one;
/// Even frame pacing (`VICTORY_FRAME_PACE`; from 101Leafy/victory-leafy ed24da575, NV #3851 by
/// duckey-dev, GPL-3.0).
#[cfg(windows)]
mod pacer;
pub mod signature;
mod switch;
#[cfg(all(windows, feature = "diagnostics"))]
mod ab;

/// The number of `switch` among those `VICTORY_AB` flips while the title runs, for other crates
/// (diagnostics builds; `None` elsewhere or when it is not named there).
pub fn ab_bit(switch: &str) -> Option<u32> {
    #[cfg(all(windows, feature = "diagnostics"))]
    {
        ab::bit(switch)
    }
    #[cfg(not(all(windows, feature = "diagnostics")))]
    {
        let _ = switch;
        None
    }
}

/// Whether the `VICTORY_AB` switch of that number ([`ab_bit`]) is on now.
pub fn ab_on(bit: u32) -> bool {
    #[cfg(all(windows, feature = "diagnostics"))]
    {
        ab::on(bit)
    }
    #[cfg(not(all(windows, feature = "diagnostics")))]
    {
        let _ = bit;
        false
    }
}
#[cfg(windows)]
mod tdr;
#[cfg(windows)]
mod texture;
pub mod timeline;
#[cfg(windows)]
pub(crate) mod clockscan;
#[cfg(windows)]
mod vrs;
#[cfg(windows)]
pub mod fencewait;
#[cfg(windows)]
pub mod titlewrite;
#[cfg(windows)]
mod upload;
#[cfg(windows)]
mod watch;
#[cfg(windows)]
mod texback;

#[cfg(windows)]
pub use host::on_failure;

/// Whether `switch` is on now, if it is one of those `VICTORY_AB` turns on and
/// off while the title runs (`ab`).
#[cfg(all(windows, feature = "diagnostics"))]
pub fn switched(switch: &str) -> Option<bool> {
    ab::pick(switch)
}

/// What the frame is at (`copystat::phase`), for the sampling profiler.
#[cfg(all(windows, feature = "diagnostics"))]
pub fn frame_phase() -> u32 {
    copystat::phase()
}

/// Frames the title has begun (its frame waits that ended), for logs.
pub fn frames_begun() -> u64 {
    frame::current()
}

/// When the first frame of 500 draws or more was presented: the world, past the menus and loading
/// screens. The frame pacer (`pacer.rs`, `VICTORY_FRAME_PACE`) paces only from it.
pub fn world_since() -> Option<std::time::Instant> {
    WORLD_SINCE.get().copied()
}

static WORLD_SINCE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// At a present: the draws run on the host so far.
#[cfg(windows)]
pub(crate) fn world_frame(drawn: u64) {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static LAST: AtomicU64 = AtomicU64::new(0);
    let before = LAST.swap(drawn, Relaxed);
    if WORLD_SINCE.get().is_none() && drawn.saturating_sub(before) >= 500 && WORLD_SINCE.set(std::time::Instant::now()).is_ok() {
        tracing::info!(frames = frames_begun(), "the world: the first frame of 500 draws or more");
    }
}
#[cfg(windows)]
pub use inplace::{title_memory_freeing, title_memory_section, title_memory_section_gone, title_memory_view};
pub use wc::{title_memory_part_protection, title_memory_protection};
#[cfg(windows)]
pub use watch::{
    kernel_writing, title_memory_allocated, title_memory_freed, title_memory_reading, title_memory_reading_of,
    title_memory_remapped, title_memory_remapping, title_memory_remapping_of, title_memory_remapping_of_ranges,
    title_memory_splitting, title_memory_unmapping, title_memory_written,
    writing as kernel_will_write,
};
