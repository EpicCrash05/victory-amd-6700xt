//! The one buffer of title memory by address (`VICTORY_MEMORY_ONE=1`; off by default).
//!
//! A shader reads title memory by address through the copy that holds the page
//! (`memory.rs`): the directory gives the copy's number and the page's place in
//! it, and the copy's view is the heap slot `USER_MEMORY_BASE` + the number.
//! Each lane names its own slot, so every such read is a loop over the slots the
//! wave's lanes name (a non-uniform `createHandleFromHeap`): RaytraceVBuffer has
//! 258 of them, TraceRays 125, the light gathers some 230 each, and those four
//! programs were 20.9 of 57.7 ms of the card's time a frame (Series S with ray
//! tracing, run gs2).
//!
//! Here every copy those reads may go to is a buffer placed at the start of a
//! heap of its own, and the heap's tiles are mapped, in order, onto a range of one
//! reserved buffer of 4 GiB less a tile (`UpdateTileMappings`, on the queue ahead
//! of any list that uses it). A directory entry's place is then the place in that
//! one buffer, and the shader reads every page through the one view at the run's
//! first slot: a uniform handle, no loop. The copy keeps its own resource for
//! everything else (copies into it, its states, its own views): the bytes are the
//! same memory (the card test `one_buffer_on_the_card`: a write through the one
//! buffer is read through the placed copy).
//!
//! A copy that is not in the one buffer (in the PC's memory, or made when the
//! buffer had no room) gets no number while this is on: its pages read zeros,
//! and are counted ([`REFUSED`]).

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::{GUID, HRESULT, IUnknown, Interface};

use crate::host::host;

/// The card's tile.
const TILE: u64 = 64 << 10;

/// The tiled one buffer's bytes: 4 GiB less a tile (a raw view counts bytes in 32 bits).
const TILED: u64 = (4 << 30) - TILE;

/// How the one buffer holds its memory (`VICTORY_MEMORY_ONE`): 1, a reserved buffer whose
/// tiles are mapped onto a heap of each copy's own; 2, one heap made at the start
/// (`VICTORY_MEMORY_ONE_MB`, 2048 by default: go2 had 1.5 GB of copies in 3,462, each with a guard tile here; 3072 (run fb) took memory from the textures and halved fps) in which every copy is placed and a buffer over
/// all of it is the one view: no tiles, so the card can map it with its large pages (run go2:
/// with tiles the ray walkers and the gathers got slower while their loops went).
fn mode() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("VICTORY_MEMORY_ONE").as_deref() {
        Ok("2") => 2,
        _ => 1,
    })
}

/// Guard tiles a copy takes ([`uav_buffer`]).
fn guards() -> u32 {
    if mode() == 1 { 2 } else { 1 }
}

/// The bytes of the one buffer.
pub(crate) fn size() -> u64 {
    static SIZE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *SIZE.get_or_init(|| {
        if mode() == 1 {
            return TILED;
        }
        let mb = std::env::var("VICTORY_MEMORY_ONE_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(2048);
        (mb.clamp(256, 4095) << 20).min(TILED)
    })
}

/// Since the start: copies made in the one buffer, their bytes now, ranges
/// given back, copies refused a number for not being in it, mapping calls and
/// their microseconds, copies that found no room.
pub(crate) static STATS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
/// [`STATS`]' place of the copies refused a number (counted by `memory.rs`).
pub(crate) const REFUSED: usize = 3;

/// Whether the switch is on (`VICTORY_MEMORY_ONE=1`) and the card maps tiles of
/// buffers (tier 2: an unmapped tile reads zeros). The translation asks
/// `victory_shader::emit::memory_one` for the same switch.
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        if !victory_shader::emit::memory_one() {
            return false;
        }
        let Some(host) = host() else { return false };
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
        // SAFETY: a plain query into a struct of its own size.
        let asked = unsafe {
            host.device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS, (&raw mut options).cast(), size_of_val(&options) as u32)
        };
        let tier = options.TiledResourcesTier.0;
        let on = asked.is_ok() && (tier >= 2 || mode() == 2) && the().is_some();
        tracing::info!(tier, on, mode = mode(), mb = size() >> 20, "title memory by address through one buffer (VICTORY_MEMORY_ONE)");
        on
    })
}

struct One {
    buffer: ID3D12Resource,
    /// Mode 2: the heap the buffer and every copy are placed in.
    heap: Option<ID3D12Heap>,
    /// Free runs of the buffer's tiles (first, count), in order, none touching.
    free: Vec<(u32, u32)>,
    /// By the placed copy's address: its first byte in the one buffer.
    placed: HashMap<usize, u64>,
}

// SAFETY: the buffer is a device object any thread may name in queue calls;
// the rest is plain data behind the lock.
unsafe impl Send for One {}

static ONE: Mutex<Option<One>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Option<One>> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The one buffer, made at the first ask.
fn the() -> Option<ID3D12Resource> {
    let mut one = lock();
    if let Some(one) = one.as_ref() {
        return Some(one.buffer.clone());
    }
    let host = host()?;
    let desc = buffer_desc(size());
    let mut made: Option<ID3D12Resource> = None;
    let mut heap: Option<ID3D12Heap> = None;
    let asked = if mode() == 1 {
        // SAFETY: plain creation of a buffer without memory.
        unsafe { host.device.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made) }
    } else {
        // SAFETY: plain creation of a heap and of a buffer over all of it.
        unsafe {
            host.device
                .CreateHeap(
                    &D3D12_HEAP_DESC {
                        SizeInBytes: size(),
                        Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                        Alignment: 0,
                        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS | crate::host::not_resident_buffer(),
                    },
                    &mut heap,
                )
                .and_then(|()| heap.as_ref().map_or(Ok(()), |h| crate::host::resident_buffer(&host.device, h)))
                .and_then(|()| match &heap {
                    Some(h) => host.device.CreatePlacedResource(h, 0, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made),
                    None => Ok(()),
                })
        }
    };
    let Some(buffer) = asked.ok().and(made) else {
        tracing::warn!(mode = mode(), "the one buffer of title memory by address could not be made: copies are as before");
        return None;
    };
    crate::host::name(&buffer, || "title memory by address: the one buffer".into());
    *one = Some(One { buffer: buffer.clone(), heap, free: vec![(0, (size() / TILE) as u32)], placed: HashMap::new() });
    Some(buffer)
}

/// The view the shaders read every page through: the whole buffer.
pub(crate) fn buffer() -> Option<ID3D12Resource> {
    if !on() {
        return None;
    }
    lock().as_ref().map(|o| o.buffer.clone())
}

fn buffer_desc(bytes: u64) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    }
}

/// A device-local buffer of `size` bytes (unordered access, common state) placed
/// at the start of a heap of its own whose tiles are the one buffer's at
/// [`place`]; `None` when this is off or the one buffer has no room (the caller
/// makes one as before).
pub(crate) fn uav_buffer(size: u64) -> Option<ID3D12Resource> {
    if !on() {
        return None;
    }
    let host = host()?;
    let tiles = size.max(1).div_ceil(TILE);
    let count = u32::try_from(tiles).ok()?;
    // A tile more of the one buffer either side, never mapped (mode 1) or never
    // written while a guard (mode 2): a read past the copy's end, or before its
    // start in its first page, reads zeros, as through the copy's own view, not
    // a neighbour's bytes (run go1: 145 pages a frame with no copy without them).
    // Mode 2: the leading one only, whose memory is real; the next copy's leading
    // guard is this one's trailing guard.
    let taken = count + guards();
    let first = {
        let mut one = lock();
        let one = one.as_mut()?;
        let Some(i) = one.free.iter().position(|&(_, n)| n >= taken) else {
            STATS[6].fetch_add(1, Ordering::Relaxed);
            return None;
        };
        let (first, n) = one.free[i];
        if n == taken {
            one.free.remove(i);
        } else {
            one.free[i] = (first + taken, n - taken);
        }
        first
    };
    let give_back = || give(first, taken);
    let device = &host.device;
    let start = u64::from(first + 1) * TILE;
    if mode() == 2 {
        let heap = lock().as_ref().and_then(|o| o.heap.clone());
        let Some(heap) = heap else {
            give_back();
            return None;
        };
        let mut placed: Option<ID3D12Resource> = None;
        // SAFETY: a buffer of `size` bytes inside the heap, at a multiple of 64 KiB.
        let made = unsafe { device.CreatePlacedResource(&heap, start, &buffer_desc(size.max(1)), D3D12_RESOURCE_STATE_COMMON, None, &mut placed) };
        let Some(placed) = made.ok().and(placed) else {
            give_back();
            return None;
        };
        STATS[0].fetch_add(1, Ordering::Relaxed);
        STATS[1].fetch_add(tiles * TILE, Ordering::Relaxed);
        if let Some(one) = lock().as_mut() {
            one.placed.insert(placed.as_raw() as usize, start);
        }
        give_back_with(&placed, first, taken);
        return Some(placed);
    }
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: plain creation of a heap of whole tiles.
    let made = unsafe {
        device.CreateHeap(
            &D3D12_HEAP_DESC {
                SizeInBytes: tiles * TILE,
                Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                Alignment: 0,
                Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS | crate::host::not_resident_buffer(),
            },
            &mut heap,
        )
    };
    let Some(heap) = made.ok().and(heap) else {
        give_back();
        return None;
    };
    if crate::host::resident_buffer(device, &heap).is_err() {
        give_back();
        return None;
    }
    let mut placed: Option<ID3D12Resource> = None;
    // SAFETY: a buffer of `size` bytes at the start of a heap of at least that many.
    let made = unsafe { device.CreatePlacedResource(&heap, 0, &buffer_desc(size.max(1)), D3D12_RESOURCE_STATE_COMMON, None, &mut placed) };
    let Some(placed) = made.ok().and(placed) else {
        give_back();
        return None;
    };
    let Some(one) = lock().as_ref().map(|o| o.buffer.clone()) else {
        give_back();
        return None;
    };
    let at = D3D12_TILED_RESOURCE_COORDINATE { X: first + 1, Y: 0, Z: 0, Subresource: 0 };
    let region = D3D12_TILE_REGION_SIZE { NumTiles: count, ..Default::default() };
    let (flags, starts, counts) = ([D3D12_TILE_RANGE_FLAG_NONE], [0u32], [count]);
    let began = std::time::Instant::now();
    // SAFETY: the live one buffer and a live heap of `count` tiles: one region of
    // `count` tiles on one range from the heap's first tile. On the queue every
    // list of ours goes to, ahead of any that names the copy.
    unsafe {
        host.queue().UpdateTileMappings(
            &one,
            1,
            Some(&raw const at),
            Some(&raw const region),
            &heap,
            1,
            Some(flags.as_ptr()),
            Some(starts.as_ptr()),
            Some(counts.as_ptr()),
            D3D12_TILE_MAPPING_FLAG_NONE,
        );
    }
    STATS[4].fetch_add(1, Ordering::Relaxed);
    STATS[5].fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
    STATS[0].fetch_add(1, Ordering::Relaxed);
    STATS[1].fetch_add(tiles * TILE, Ordering::Relaxed);
    if let Some(one) = lock().as_mut() {
        one.placed.insert(placed.as_raw() as usize, start);
    }
    // The placed buffer holds the heap; the range goes back when it goes.
    give_back_with(&placed, first, taken);
    Some(placed)
}

/// Where `buffer`'s first byte is in the one buffer, if it is one of
/// [`uav_buffer`]'s.
pub(crate) fn place(buffer: &ID3D12Resource) -> Option<u64> {
    lock().as_ref()?.placed.get(&(buffer.as_raw() as usize)).copied()
}

/// Tiles `first..first + count` are free again (their copy is gone; nothing
/// reads them: a copy with a number is held for good).
fn give(first: u32, count: u32) {
    let mut one = lock();
    let Some(one) = one.as_mut() else { return };
    let i = one.free.partition_point(|&(f, _)| f < first);
    one.free.insert(i, (first, count));
    // Joined with the runs either side where they touch.
    if i + 1 < one.free.len() && one.free[i].0 + one.free[i].1 == one.free[i + 1].0 {
        one.free[i].1 += one.free[i + 1].1;
        one.free.remove(i + 1);
    }
    if i > 0 && one.free[i - 1].0 + one.free[i - 1].1 == one.free[i].0 {
        one.free[i - 1].1 += one.free[i].1;
        one.free.remove(i);
    }
}

/// What a placed copy holds its range under.
const KEY: GUID = GUID::from_u128(0x3c1f_6a2e_9d47_4b8a_b5e0_51c7_2f9a_0d64);

/// Makes `buffer` give its tiles back (and leave the map of places) when the
/// last reference to it goes.
fn give_back_with(buffer: &ID3D12Resource, first: u32, count: u32) {
    let made = Box::into_raw(Box::new(Reclaim {
        methods: &RECLAIM.0,
        references: AtomicU32::new(1),
        first,
        count,
        raw: buffer.as_raw() as usize,
    }));
    // SAFETY: a COM object of ours with one reference, which this takes and
    // drops at the end; the buffer takes its own.
    unsafe {
        let object = IUnknown::from_raw(made.cast());
        if buffer.SetPrivateDataInterface(&KEY, &object).is_err() {
            // Never given back: the range stays taken.
            std::mem::forget(object);
        }
    }
}

/// An object the placed copy holds and releases when it goes.
#[repr(C)]
struct Reclaim {
    methods: &'static [*const (); 3],
    references: AtomicU32,
    first: u32,
    count: u32,
    raw: usize,
}

struct Methods([*const (); 3]);
// SAFETY: function addresses only.
unsafe impl Sync for Methods {}

static RECLAIM: Methods = Methods([query as *const (), add_ref as *const (), release as *const ()]);

unsafe extern "system" fn query(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    const E_NOINTERFACE: HRESULT = HRESULT(0x8000_4002_u32 as i32);
    // SAFETY: COM's arguments.
    unsafe {
        if out.is_null() {
            return HRESULT(0x8000_4003_u32 as i32);
        }
        if iid.as_ref().is_some_and(|iid| *iid == IUnknown::IID) {
            add_ref(this);
            *out = this;
            return HRESULT(0);
        }
        *out = std::ptr::null_mut();
    }
    E_NOINTERFACE
}

unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
    // SAFETY: one of ours, alive while a reference to it is.
    unsafe { (*this.cast::<Reclaim>()).references.fetch_add(1, Ordering::Relaxed) + 1 }
}

unsafe extern "system" fn release(this: *mut c_void) -> u32 {
    // SAFETY: as above; the last reference frees the box it was made as.
    unsafe {
        let left = (*this.cast::<Reclaim>()).references.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            let gone = Box::from_raw(this.cast::<Reclaim>());
            if let Some(one) = lock().as_mut() {
                one.placed.remove(&gone.raw);
            }
            give(gone.first, gone.count);
            // (The guard tiles were never counted.)
            STATS[1].fetch_sub(u64::from(gone.count - guards()) * TILE, Ordering::Relaxed);
            STATS[2].fetch_add(1, Ordering::Relaxed);
        }
        left
    }
}

/// The report's part: copies in the one buffer and their megabytes, ranges given
/// back, copies refused, mapping calls and their mean microseconds, copies without
/// room.
pub(crate) fn line() -> Option<String> {
    if !on() {
        return None;
    }
    let s: Vec<u64> = STATS.iter().map(|s| s.load(Ordering::Relaxed)).collect();
    Some(format!(
        "one buffer (mode {}, {} MB): {} copies made in it ({} MB now), {} gone, {} refused a number, {} mappings ({} us each), {} without room",
        mode(),
        size() >> 20,
        s[0],
        s[1] >> 20,
        s[2],
        s[REFUSED],
        s[4],
        s[5] / s[4].max(1),
        s[6]
    ))
}
