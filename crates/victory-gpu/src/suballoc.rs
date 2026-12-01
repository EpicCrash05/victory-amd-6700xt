//! Copies of small title buffers placed in shared heaps
//! (`VICTORY_BUFFER_POOL=0`: each its own committed buffers, as before).
//!
//! When the world loads the title makes thousands of small buffers at
//! once. Each copy of one took two committed buffers (the PC's side and the
//! card's), each made, made resident and waited for until mapped: ~1.3 ms a
//! buffer, one after another under the lock of the buffer map, and run srB
//! made ~3,300 of them in a row for a frame of 5.6 s (the same in pc1, 4.9
//! s, and tc1, 4.0 s). Here a buffer of up to 1 MiB is a placed one, in a
//! slot of a heap of [`CHUNK`] made once, made resident once and waited for
//! once.
//!
//! A slot let go returns to its class only once every submission running
//! then has finished ([`crate::host::retire`]), so a list still reading the
//! old copy never sees the new one's bytes. A committed buffer starts zeroed;
//! a heap just made is too, a slot used before is not: the caller clears
//! that ([`Placed::reused`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

/// Bytes of one heap.
const CHUNK: u64 = 32 << 20;

/// The slot sizes; a buffer takes the least one it fits.
const CLASSES: [u64; 5] = [64 << 10, 128 << 10, 256 << 10, 512 << 10, 1 << 20];

/// Which side of a copy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    /// The PC's memory, the CPU maps it (`Host::shared_buffer`).
    Shared = 0,
    /// The card's own memory (`Host::uav_buffer`).
    Card = 1,
}

struct Class {
    heaps: Vec<ID3D12Heap>,
    /// Slots let go and retired: (heap, slot).
    free: Vec<(u32, u32)>,
    /// Slots of the last heap never used.
    fresh: u32,
}
// SAFETY: D3D12 heaps are free-threaded; the lock orders the rest.
unsafe impl Send for Class {}

static POOLS: [[Mutex<Class>; CLASSES.len()]; 2] = [const {
    [const {
        Mutex::new(Class {
            heaps: Vec::new(),
            free: Vec::new(),
            fresh: 0,
        })
    }; CLASSES.len()]
}; 2];

/// Placed buffers made, of them in slots used before, heaps made, and
/// microseconds spent making them all.
static STATS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// Whether small copies are placed in shared heaps (on unless
/// `VICTORY_BUFFER_POOL=0`).
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_BUFFER_POOL").is_none_or(|v| v != "0"))
}

/// Whether the card's sides are placed too (`VICTORY_BUFFER_POOL_CARD=1`;
/// off: committed, as before, and only the PC's sides are placed). With them
/// placed, a character's hands and neck showed noise on Series X with ray
/// tracing (run xl1; clean with them committed, xc1, and with no pool, xp0):
/// a shader reading past its view on the card finds the next slot's copy
/// there, where after a committed buffer it found nothing of the title's.
fn card_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_BUFFER_POOL_CARD").is_some_and(|v| v == "1"))
}

/// Whether card sides are placed with a guard of zeros after them
/// (`VICTORY_BUFFER_POOL_GUARD=1`; off): a slot twice their size, never used
/// again. Shaders read past their view on the card and expect what lies there
/// in a committed buffer: with the next slot's copy there a character's hand
/// showed noise on Series X (xl1); with zeros the same shot is clean (xg2) but
/// clothes on Series S show black blotches (gs1; clean without, gs2). So
/// neither stands in for it, and card sides stay committed.
fn card_guard() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_BUFFER_POOL_GUARD").is_some_and(|v| v == "1"))
}

/// Heaps made for guarded card sides, and the most bytes of them
/// (`VICTORY_BUFFER_POOL_GUARD_MB`, 1024).
static GUARDED_HEAPS: AtomicU64 = AtomicU64::new(0);
static GUARDED_MOST: std::sync::LazyLock<u64> = std::sync::LazyLock::new(|| {
    std::env::var("VICTORY_BUFFER_POOL_GUARD_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(1024) << 20
});

/// A slot of a heap a placed buffer holds: back to its class when dropped.
/// Drop it through [`crate::host::retire`] only.
pub(crate) struct Slot {
    kind: Kind,
    class: u8,
    heap: u32,
    index: u32,
}

impl Drop for Slot {
    fn drop(&mut self) {
        // (A guarded card side's slot is not used again: its zeros stay.)
        if self.kind == Kind::Card && card_guard() {
            return;
        }
        POOLS[self.kind as usize][self.class as usize]
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .free
            .push((self.heap, self.index));
    }
}

/// A placed buffer and its slot.
pub(crate) struct Placed {
    pub(crate) buffer: ID3D12Resource,
    pub(crate) slot: Slot,
    /// The slot held another buffer before: its bytes are not zero.
    pub(crate) reused: bool,
}

/// A buffer of `size` bytes (unordered access, starting in the common
/// state) placed in a slot of `kind`'s heaps: `None` when it is bigger than
/// the biggest slot, the pool is off, or making it failed (the caller makes
/// a committed one).
pub(crate) fn buffer(kind: Kind, size: u64) -> Option<Placed> {
    let guarded = kind == Kind::Card && card_guard();
    if !on() || kind == Kind::Card && !card_on() && !guarded {
        return None;
    }
    place(kind, size, guarded)
}

/// Whether copies' piece hashes on the card are placed in slots
/// (`VICTORY_HASH_POOL=1`; off: committed, as before).
pub(crate) fn hash_pool() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HASH_POOL").is_some_and(|v| v == "1"))
}

/// A placed buffer for the host's own use (no title shader reads it): not
/// held to [`card_on`] or the guard. The caller fills it before use.
pub(crate) fn own_buffer(kind: Kind, size: u64) -> Option<Placed> {
    place(kind, size, false)
}

fn place(kind: Kind, size: u64, guarded: bool) -> Option<Placed> {
    // A guarded card side takes a slot of twice its bytes: what lies after
    // it is zero (slots of card sides are never used again), as nothing of
    // the title's lay after a committed buffer.
    let class = CLASSES.iter().position(|&c| if guarded { size * 2 <= c } else { size <= c })?;
    let host = crate::host::host()?;
    let device = &host.device;
    let started = std::time::Instant::now();
    // Guarded slots are never used again: past `GUARDED_MOST` of their heaps
    // new card sides are committed, as before.
    if guarded && GUARDED_HEAPS.load(Ordering::Relaxed) * CHUNK >= *GUARDED_MOST {
        return None;
    }
    let mut pool = POOLS[kind as usize][class].lock().unwrap_or_else(|e| e.into_inner());
    let per = (CHUNK / CLASSES[class]) as u32;
    let (heap, index, reused) = match if guarded { None } else { pool.free.pop() } {
        Some((heap, index)) => (heap, index, true),
        None => {
            if pool.fresh == 0 {
                let made = new_heap(device, kind)?;
                pool.heaps.push(made);
                pool.fresh = per;
                STATS[2].fetch_add(1, Ordering::Relaxed);
                if guarded {
                    GUARDED_HEAPS.fetch_add(1, Ordering::Relaxed);
                }
            }
            pool.fresh -= 1;
            (pool.heaps.len() as u32 - 1, per - 1 - pool.fresh, false)
        }
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut placed: Option<ID3D12Resource> = None;
    // SAFETY: a buffer inside a live heap of ours, in a slot nothing else
    // holds.
    let made = unsafe {
        device.CreatePlacedResource(
            &pool.heaps[heap as usize],
            index as u64 * CLASSES[class],
            &desc,
            D3D12_RESOURCE_STATE_COMMON,
            None,
            &mut placed,
        )
    };
    let slot = Slot {
        kind,
        class: class as u8,
        heap,
        index,
    };
    let buffer = match (made, placed) {
        (Ok(()), Some(buffer)) => buffer,
        (e, _) => {
            // (Nothing used the slot: it is free again at once.)
            drop(pool);
            drop(slot);
            tracing::warn!(error = ?e.err(), size, ?kind, "no placed buffer for a copy");
            return None;
        }
    };
    drop(pool);
    STATS[0].fetch_add(1, Ordering::Relaxed);
    if reused {
        STATS[1].fetch_add(1, Ordering::Relaxed);
    }
    STATS[3].fetch_add(started.elapsed().as_micros() as u64, Ordering::Relaxed);
    let n = STATS[0].load(Ordering::Relaxed);
    if n.is_power_of_two() && n >= 64 || n.is_multiple_of(4096) {
        tracing::info!(
            "copies placed in shared heaps (VICTORY_BUFFER_POOL=0: not): {n} buffers, {} in slots used before, {} heaps of {} MiB, {:.1} ms making them",
            STATS[1].load(Ordering::Relaxed),
            STATS[2].load(Ordering::Relaxed),
            CHUNK >> 20,
            STATS[3].load(Ordering::Relaxed) as f64 / 1000.0
        );
    }
    Some(Placed { buffer, slot, reused })
}

/// A heap of [`CHUNK`] bytes for `kind`'s buffers, resident and mapped.
fn new_heap(device: &ID3D12Device, kind: Kind) -> Option<ID3D12Heap> {
    let properties = match kind {
        Kind::Shared => D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_CUSTOM,
            CPUPageProperty: if crate::host::shared_wc() {
                D3D12_CPU_PAGE_PROPERTY_WRITE_COMBINE
            } else {
                D3D12_CPU_PAGE_PROPERTY_WRITE_BACK
            },
            MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
            ..Default::default()
        },
        Kind::Card => D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        },
    };
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: CHUNK,
        Properties: properties,
        Alignment: 0,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS | crate::host::not_resident_buffer(),
    };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: plain creation; the heap is made resident and waited for
    // before any buffer is placed in it.
    let made = unsafe {
        device.CreateHeap(&desc, &mut heap).and_then(|()| {
            let h = heap.as_ref().ok_or_else(windows::core::Error::empty)?;
            crate::host::resident_buffer(device, h)?;
            crate::host::mapped_at_buffer(device, std::panic::Location::caller())
        })
    };
    match made {
        Ok(()) => {
            if let Some(h) = &heap {
                crate::host::name(h, || format!("copies of small title buffers ({kind:?})"));
            }
            heap
        }
        Err(e) => {
            crate::residency::allocation_error(&e);
            tracing::warn!(error = %e, ?kind, "no heap for small copies");
            None
        }
    }
}
