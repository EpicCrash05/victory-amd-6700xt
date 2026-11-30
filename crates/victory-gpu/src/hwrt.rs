//! The host's own ray-tracing structures mirroring the title's (`VICTORY_HWRT=1`; off): phase 1 of
//! docs\hw-ray-tracing-plan.md. A DXR bottom level is built for each of the title's static bottom
//! levels once the title has unpacked it on the card; nothing traces against them yet.
//!
//! What a bottom level is, as the card holds it (run hw3, `scripts\bvh-decode.py`): a 64-byte header
//! (dword 0 version 6 and marks: 0x8000 bottom level, 0x2 unpacked, 0x100 still packed; dword 3 the
//! triangle count; dword 13 the offset of the triangle nodes), then one triangle a 64-byte triangle node,
//! contiguous, its vertices 0-2 in dwords 0-8, in node space (the title's instance matrix maps world
//! space into it). So a DXR geometry reads the arena directly: vertices R32G32B32 with a 4-byte stride
//! from the first triangle node, and one shared index buffer `16t, 16t+3, 16t+6`.
//!
//! The header is only on the card: a few frames after a structure is first unpacked its header is copied
//! into a buffer the CPU reads, and a few frames after that the build is recorded.

use std::collections::HashMap;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use crate::host::{HostList, host};

mod top;

thread_local! {
    /// Set when the mirror recorded work of its own (a compute pipeline and root signature) into a list
    /// during a draw's preparation: the draw sets its own again ([`took_list`]).
    static TOOK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the mirror recorded a pipeline and root signature of its own since the last asking.
pub(crate) fn took_list() -> bool {
    TOOK.replace(false)
}

/// Whether the mirror is built (`VICTORY_HWRT=1`).
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HWRT").is_some_and(|v| v == "1"))
}

/// Which parts of the mirror run (`VICTORY_HWRT_PARTS`, a bit set; all by default): 1 the static bottom
/// levels, 2 the top levels, 4 the dynamic (and split static) bottom levels. To find which part hangs the card.
fn parts() -> u32 {
    static PARTS: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *PARTS.get_or_init(|| std::env::var("VICTORY_HWRT_PARTS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(7))
}

/// The most of the card's memory the mirror's bottom levels take (`VICTORY_HWRT_MB`, 768).
fn most_bytes() -> u64 {
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| std::env::var("VICTORY_HWRT_MB").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(768u64) << 20)
}

/// Frames after a structure is first unpacked before its header is read back, and after that before
/// the copy is read.
const SETTLE: u64 = 4;
/// Headers read back at a time.
const SLOTS: usize = 1024;
/// Triangles a bottom level has at most for the shared index buffer.
const MOST_TRIANGLES: u32 = 1 << 20;
/// Title memory's pages.
const PAGE: u64 = 1 << 16;
/// Builds recorded in one list at most.
const BUILDS_A_LIST: usize = 16;
/// The scratch memory kept for builds (a bigger one is skipped).
const SCRATCH: u64 = 64 << 20;

/// Where a structure lies on the card: the arena's buffer and the structure's byte in it.
pub(crate) struct OnCard {
    pub(crate) buffer: ID3D12Resource,
    pub(crate) offset: u64,
}

enum Step {
    /// Unpacked by the title in this frame (it was landed).
    Landed(u64),
    /// Its header copied into slot `n` in this frame.
    Asked(u64, usize),
}

/// A dynamic bottom level ([`Mirror::built_view`]).
struct Dyn {
    triangles: u32,
    first: u64,
    /// For a static structure built this way (split across arena places): its node space's k; built once.
    k: [u8; 3],
    once: bool,
    /// The frame the builder last wrote it in, the one it was last built here in.
    dirty: u64,
    built: u64,
    result: Option<(ID3D12Resource, u64)>,
    /// In-place refits since its last full build ([`refits`]); 0 also when the result cannot be refit.
    refits: u32,
}

/// Refits of a dynamic bottom level between full builds (`VICTORY_HWRT_REFITS`, 30 by default; 0: always
/// a full build, as before). A refit moves the vertices of a structure built with updates allowed and
/// keeps its tree: much cheaper than a build, and the mirror's dynamic builds were most of its cost (the
/// mirror cost 9.9 -> 8.3 fps, runs hw60-hw63); the tree degrades as the mesh deforms, so it is built anew
/// every so often.
fn refits() -> u32 {
    static N: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_HWRT_REFITS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(30))
}

/// A slice of the gather ring.
const RING: u64 = 16 << 20;
/// Dynamic bottom levels rebuilt in one top level's making at most.
const DYNAMIC_A_TOP: usize = 96;
/// The length a header read is asked for under (a dynamic structure's length is not known yet).
const DYNAMIC: u64 = u64::MAX;

struct Built {
    _result: ID3D12Resource,
    bytes: u64,
    triangles: u32,
    /// Node space against object space per axis: node = object x 2^k ([`scale_bits`]).
    k: [u8; 3],
    /// The offset of its triangle nodes (header dword 13): the shortcut makes triangle pointers of it.
    first: u64,
    /// The first frame a top level may name it: its build is recorded in a list that may run after the list
    /// that makes this frame's top level (lists are recorded on several threads and sent in the title's
    /// order); a top level naming a structure not built yet hung the card (runs hw10, hw17, hw21).
    usable: u64,
}

/// Frames after a bottom level's build before a top level names it.
const USABLE_AFTER: u64 = 4;

/// Per axis the k of node space (object x 2^k): the largest with max(|min|, |max|) x 2^k < 65,536, from
/// the header's object-space bounds (dwords 4-9). For a static bottom level the title's instance matrix is
/// object space into world, and the trace programs scale by 2^k themselves (run hw12: instance 1213's
/// matrix scales by 256, 256, 2048 where its bounds give k = 8, 8, 11).
fn scale_bits(h: &[u32]) -> [u8; 3] {
    std::array::from_fn(|a| {
        let most = f32::from_bits(h[4 + a]).abs().max(f32::from_bits(h[7 + a]).abs());
        if !(most.is_finite() && most > 0.0) {
            return 0;
        }
        let mut k = 0i32;
        while k < 40 && f64::from(most) * 2f64.powi(k + 1) < 65536.0 {
            k += 1;
        }
        while k > -40 && f64::from(most) * 2f64.powi(k) >= 65536.0 {
            k -= 1;
        }
        (k.clamp(-64, 63) as i8) as u8
    })
}

#[derive(Default)]
pub(crate) struct Mirror {
    steps: HashMap<u64, (u64, Step)>,
    /// Headers read that say a bottom level is there: (address, length, triangles, first node), built
    /// [`BUILDS_A_LIST`] at a time.
    ready: Vec<(u64, u64, u32, u64, [u8; 3])>,
    built: HashMap<u64, Built>,
    /// The dynamic bottom levels: built or refit by the title's builder, rebuilt here each frame it
    /// writes them (`built_view`), just before the top level is made.
    dynamic: HashMap<u64, Dyn>,
    /// Views the builder wrote whose header is not a bottom level's (scratch, top levels, ...).
    rejected: std::collections::HashSet<u64>,
    /// Where split structures' pages are gathered for a build: four slices of [`RING`] (by frame and call).
    ring: Option<ID3D12Resource>,
    /// Bottom levels forgotten, kept until top levels made before can no longer be running: (frame, it).
    graveyard: Vec<(u64, ID3D12Resource)>,
    /// The last frame the mirror was told of.
    frame: u64,
    readback: Option<(ID3D12Resource, *mut u8)>,
    free_slots: Vec<usize>,
    index: Option<ID3D12Resource>,
    scratch: Option<ID3D12Resource>,
    top: Top,
    bytes: u64,
    stats: Stats,
}

/// The top level made each frame ([`top`]).
#[derive(Default)]
struct Top {
    /// The title's top level gathered, the converter's descriptions, the scratch.
    gather: Option<ID3D12Resource>,
    descs: Option<ID3D12Resource>,
    scratch: Option<ID3D12Resource>,
    /// The structures and the walkers' info buffers, four sets (by frame and by which of a frame's two top
    /// levels): a walker of the frame before may still be running; and whether the info buffer is readable.
    sets: [Option<Set>; SETS],
    /// The top levels made this frame: title address, structure, info.
    /// (Per list: a top level built in one list may not have run when another list, of another queue or sent
    /// earlier, traces it. Title address, the list and its recording, structure, info.)
    given: Vec<(u64, (usize, u64), u64, u64)>,
    /// For walkers with no mirror (they walk as before): an empty top level (the shader traces before it
    /// reads the info) and a zeroed info buffer.
    fallback: Option<(ID3D12Resource, ID3D12Resource)>,
    /// The sorted table title address -> mirror, its entry count, and whether bottom levels came since.
    table: Option<(ID3D12Resource, u32)>,
    stale: bool,
    /// The frame the table was last made in.
    table_frame: u64,
    /// The title top levels made in this frame (at most two a frame).
    frame: u64,
    made: Vec<u64>,
    builds: u64,
    failed: u64,
    /// The check (`VICTORY_MEMORY_DUMP` with its `go` file): rays traced against the mirror in the frame
    /// the arenas are dumped, written out beside them.
    check: Option<Check>,
    checked: bool,
}

/// Rays of the check, and its read-backs: the hits, the title's top level as gathered.
const CHECK_RAYS: u32 = 4096;

struct Check {
    due: u64,
    address: u64,
    gathered: u64,
    hits: (ID3D12Resource, *mut u8),
    tlas: (ID3D12Resource, *mut u8),
    descs: (ID3D12Resource, *mut u8),
}

/// The dump folder, if one is asked for (`VICTORY_MEMORY_DUMP`) and its `go` file is there.
fn check_folder() -> Option<std::path::PathBuf> {
    let folder: std::path::PathBuf = std::env::var_os("VICTORY_MEMORY_DUMP")?.into();
    folder.join("go").exists().then_some(folder)
}

/// The check's pipeline, from `hwrt/check.cso` (`hwrt/check.hlsl`, compiled ahead with dxc).
fn check_pipeline(device: &ID3D12Device) -> Option<&'static (ID3D12RootSignature, ID3D12PipelineState)> {
    struct Made(Option<(ID3D12RootSignature, ID3D12PipelineState)>);
    // SAFETY: D3D12 objects are free-threaded.
    unsafe impl Send for Made {}
    unsafe impl Sync for Made {}
    static MADE: std::sync::OnceLock<Made> = std::sync::OnceLock::new();
    const CODE: &[u8] = include_bytes!("hwrt/check.cso");
    MADE.get_or_init(|| {
        // SAFETY: the compiled program with its root signature inside.
        Made(unsafe {
            (|| -> windows::core::Result<_> {
                let root: ID3D12RootSignature = device.CreateRootSignature(0, CODE)?;
                let pso: ID3D12PipelineState = device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: CODE.as_ptr().cast(), BytecodeLength: CODE.len() },
                    ..Default::default()
                })?;
                Ok((root, pso))
            })()
            .inspect_err(|e| tracing::warn!(error = %e, "hardware ray-tracing mirror: no check pipeline"))
            .ok()
        })
    })
    .0
    .as_ref()
}

#[derive(Default)]
struct Stats {
    asked: u64,
    read: u64,
    builds: u64,
    triangles: u64,
    split: u64,
    not_unpacked: u64,
    too_big: u64,
    full: u64,
    forgotten: u64,
    dynamic_builds: u64,
    dynamic_gathered: u64,
    dynamic_refits: u64,
}

// SAFETY: the mapping is of memory the mirror owns; all access is under the memory module's mutex.
unsafe impl Send for Mirror {}

impl Mirror {
    /// A static structure of `len` bytes at title address `address` was landed (it is unpacked on
    /// the card in this frame).
    pub(crate) fn landed(&mut self, address: u64, len: u64, frame: u64) {
        if on() {
            // (a structure landed where another was: the mirror's copy of that one goes)
            self.forget(address);
            self.steps.insert(address, (len, Step::Landed(frame)));
        }
    }

    /// The title's builder wrote the view at `address` in `frame` (a structure it builds or refits, or its
    /// scratch): a dynamic bottom level is rebuilt before this frame's top level; one not known yet has its
    /// header read first.
    pub(crate) fn built_view(&mut self, address: u64, frame: u64) {
        if !on() || parts() & 4 == 0 || self.rejected.contains(&address) || self.built.contains_key(&address) {
            return;
        }
        if let Some(d) = self.dynamic.get_mut(&address) {
            d.dirty = frame;
        } else if !self.steps.contains_key(&address) {
            self.steps.insert(address, (DYNAMIC, Step::Landed(frame)));
        }
    }

    /// The title's structure at `address` is gone: the mirror's copy of it goes too (the top levels made
    /// from here on no longer find it), and a header still on its way is dropped.
    pub(crate) fn forget(&mut self, address: u64) {
        if let Some(b) = self.built.remove(&address) {
            self.graveyard.push((self.frame, b._result.clone()));
            self.bytes = self.bytes.saturating_sub(b.bytes);
            self.top.stale = true;
            self.stats.forgotten += 1;
        }
        if let Some(d) = self.dynamic.remove(&address) {
            if let Some((r, _)) = d.result {
                self.graveyard.push((self.frame, r));
                self.top.stale = true;
            }
        }
        self.steps.remove(&address);
        self.ready.retain(|r| r.0 != address);
    }

    /// At a list's first use of title memory by address: headers to ask for, headers that came,
    /// builds. `place` says where a structure lies on the card if it lies in one piece.
    pub(crate) fn tick(&mut self, list: &HostList, frame: u64, place: &dyn Fn(u64, u64) -> Option<OnCard>) {
        self.frame = frame;
        // (top levels are made in the frame they are used; 16 frames is well past any in flight)
        self.graveyard.retain(|(at, _)| at + 16 > frame);
        if !on() || self.steps.is_empty() && self.ready.is_empty() {
            return;
        }
        let Some(host) = host() else { return };
        if self.readback.is_none() {
            self.readback = host.shared_buffer((SLOTS * 64) as u64);
            self.free_slots = (0..SLOTS).rev().collect();
        }
        let Some((readback, mapped)) = self.readback.clone() else { return };
        let mut done = Vec::new();
        for (&address, (len, step)) in self.steps.iter_mut() {
            match *step {
                Step::Landed(at) if frame >= at + SETTLE => {
                    // (the header alone: a static structure split across arena places is gathered for its build)
                    let Some(on_card) = place(address, 64) else {
                        self.stats.split += 1;
                        done.push(address);
                        continue;
                    };
                    let Some(slot) = self.free_slots.pop() else { continue };
                    // SAFETY: an open list; live buffers; the arena is in its common state between uses.
                    unsafe {
                        let l: &ID3D12GraphicsCommandList = &list.list;
                        l.CopyBufferRegion(&readback, (slot * 64) as u64, &on_card.buffer, on_card.offset, 64);
                    }
                    list.keep(&readback);
                    *step = Step::Asked(frame, slot);
                    self.stats.asked += 1;
                }
                Step::Asked(at, slot) if frame >= at + SETTLE => {
                    // SAFETY: the slot's copy ran frames ago (submissions in the air settle well within).
                    let h = unsafe { std::slice::from_raw_parts(mapped.add(slot * 64).cast::<u32>(), 16) };
                    let (version, marks, triangles, first) = (h[0] & 0xFFFF, h[0] >> 16, h[3], u64::from(h[13]));
                    self.free_slots.push(slot);
                    self.stats.read += 1;
                    done.push(address);
                    if *len == DYNAMIC {
                        // A dynamic bottom level: its triangle nodes lie before its box nodes (one node of
                        // padding at most); anything else the builder wrote is not one.
                        let boxes = u64::from(h[10]);
                        let fits = version == 6
                            && marks & 0x8000 != 0
                            && marks & 0x100 == 0
                            && (1..=MOST_TRIANGLES).contains(&triangles)
                            && first >= 64
                            && first + u64::from(triangles) * 64 <= boxes
                            && boxes <= first + u64::from(triangles) * 64 + 128;
                        if fits {
                            self.dynamic.insert(address, Dyn { triangles, first, k: [0; 3], once: false, dirty: frame, built: 0, result: None, refits: 0 });
                        } else {
                            self.rejected.insert(address);
                        }
                        continue;
                    }
                    if version != 6 || marks & 0x8000 == 0 || marks & 0x100 != 0 || triangles == 0 {
                        self.stats.not_unpacked += 1;
                        continue;
                    }
                    if triangles > MOST_TRIANGLES || first + u64::from(triangles) * 64 > *len {
                        self.stats.too_big += 1;
                        continue;
                    }
                    if place(address, *len).is_none() && parts() & 4 != 0 {
                        // Split across arena places: built once from its gathered pages, as dynamic ones are.
                        self.stats.split += 1;
                        self.dynamic.insert(address, Dyn { triangles, first, k: scale_bits(h), once: true, dirty: frame, built: 0, result: None, refits: 0 });
                        continue;
                    }
                    self.ready.push((address, *len, triangles, first, scale_bits(h)));
                }
                _ => {}
            }
        }
        for address in done {
            self.steps.remove(&address);
        }
        let take = if parts() & 1 != 0 { self.ready.len().min(BUILDS_A_LIST) } else { 0 };
        if parts() & 1 == 0 {
            self.ready.clear();
        }
        let builds: Vec<_> = self.ready.drain(..take).collect();
        if builds.is_empty() {
            return;
        }
        let Ok(device) = host.device.cast::<ID3D12Device5>() else { return };
        let plain: &ID3D12GraphicsCommandList = &list.list;
        let Ok(list4) = plain.cast::<ID3D12GraphicsCommandList4>() else { return };
        let Some(index) = self.index(host) else { return };
        let Some(scratch) = self.scratch(host) else { return };
        for (n, (address, len, triangles, first, k)) in builds.into_iter().enumerate() {
            let Some(on_card) = place(address, len) else { continue };
            // SAFETY: live buffers.
            let (vertices, indices) = unsafe { (on_card.buffer.GetGPUVirtualAddress() + on_card.offset + first, index.GetGPUVirtualAddress()) };
            let geometry = D3D12_RAYTRACING_GEOMETRY_DESC {
                Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
                Flags: D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE,
                Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
                    Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                        Transform3x4: 0,
                        IndexFormat: DXGI_FORMAT_R32_UINT,
                        VertexFormat: DXGI_FORMAT_R32G32B32_FLOAT,
                        IndexCount: triangles * 3,
                        VertexCount: triangles * 16 - 7,
                        IndexBuffer: indices,
                        VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE { StartAddress: vertices, StrideInBytes: 4 },
                    },
                },
            };
            let inputs = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
                Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL,
                Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE,
                NumDescs: 1,
                DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
                Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { pGeometryDescs: &geometry },
            };
            let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
            // SAFETY: inputs that live through the call.
            unsafe { device.GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &mut info) };
            let size = info.ResultDataMaxSizeInBytes.next_multiple_of(256);
            if info.ScratchDataSizeInBytes > SCRATCH {
                self.stats.too_big += 1;
                continue;
            }
            if self.bytes + size > most_bytes() {
                self.stats.full += 1;
                continue;
            }
            let Some(result) = structure_buffer(&device, size) else { continue };
            // SAFETY: an open list; the arena is moved to a state builds read and back; the scratch is
            // ordered after the last build by a UAV barrier.
            unsafe {
                if n > 0 {
                    plain.ResourceBarrier(&[uav(&scratch)]);
                }
                list4.BuildRaytracingAccelerationStructure(
                    &D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
                        DestAccelerationStructureData: result.GetGPUVirtualAddress(),
                        Inputs: inputs,
                        SourceAccelerationStructureData: 0,
                        ScratchAccelerationStructureData: scratch.GetGPUVirtualAddress(),
                    },
                    None,
                );
            }
            list.keep(&on_card.buffer);
            self.bytes += size;
            self.stats.builds += 1;
            self.stats.triangles += u64::from(triangles);
            self.built.insert(address, Built { _result: result, bytes: size, triangles, k, first, usable: frame + USABLE_AFTER });
            self.top.stale = true;
        }
        // (the scratch is free for the next list's builds)
        // SAFETY: an open list.
        unsafe { plain.ResourceBarrier(&[uav(&scratch)]) };
        list.keep(&scratch);
        list.keep(&index);
    }

    /// A walking dispatch reads the title's top level at `address`: once a frame for each of at most two
    /// top levels, its pages are gathered (`page` says where a page of title memory lies on the card),
    /// converted, and a mirror top level is built.
    pub(crate) fn top_level(&mut self, list: &HostList, frame: u64, address: u64, page: &dyn Fn(u64) -> Option<(ID3D12Resource, u64)>) -> Option<(u64, u64)> {
        if !on() || parts() & 2 == 0 || self.built.is_empty() || self.built.contains_key(&address) {
            return None;
        }
        if self.top.frame != frame {
            self.top.frame = frame;
            self.top.made.clear();
            self.top.given.clear();
        }
        let which = (std::ptr::from_ref(list) as usize, list.epoch());
        if let Some(&(_, _, va, info)) = self.top.given.iter().find(|g| g.0 == address && g.1 == which) {
            return Some((va, info));
        }
        if let Some(c) = &self.top.check
            && frame >= c.due
        {
            self.write_check();
        }
        if self.top.made.len() >= MADE_MOST {
            return None;
        }
        self.top.made.push(address);
        match self.make_top(list, address, page) {
            Some((va, info)) => {
                self.top.given.push((address, which, va, info));
                Some((va, info))
            }
            None => {
                self.top.failed += 1;
                None
            }
        }
    }

    /// An empty top level and a zeroed info buffer: a walker with no mirror reads "none" and walks as before.
    /// Built once, in `list`.
    pub(crate) fn fallback(&mut self, list: &HostList) -> Option<(u64, u64)> {
        if self.top.fallback.is_none() {
            let device = host()?.device.cast::<ID3D12Device5>().ok()?;
            let plain: &ID3D12GraphicsCommandList = &list.list;
            let list4 = top::list4(plain)?;
            let mut inputs = top::inputs(0);
            inputs.NumDescs = 0;
            let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
            // SAFETY: inputs that live through the call.
            unsafe { device.GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &mut info) };
            let result = structure_buffer(&device, info.ResultDataMaxSizeInBytes.next_multiple_of(256).max(256))?;
            let scratch = made_buffer(&device, info.ScratchDataSizeInBytes.next_multiple_of(256).max(256), D3D12_RESOURCE_STATE_UNORDERED_ACCESS)?;
            let zeros = made_buffer(&device, 256, D3D12_RESOURCE_STATE_COMMON)?;
            // SAFETY: an open list; live buffers it keeps.
            unsafe {
                list4.BuildRaytracingAccelerationStructure(
                    &D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
                        DestAccelerationStructureData: result.GetGPUVirtualAddress(),
                        Inputs: inputs,
                        SourceAccelerationStructureData: 0,
                        ScratchAccelerationStructureData: scratch.GetGPUVirtualAddress(),
                    },
                    None,
                );
                plain.ResourceBarrier(&[uav(&result)]);
            }
            for object in [&result, &scratch, &zeros] {
                list.keep(object);
            }
            self.top.fallback = Some((result, zeros));
        }
        // SAFETY: live buffers.
        self.top.fallback.as_ref().map(|(r, z)| unsafe { (r.GetGPUVirtualAddress(), z.GetGPUVirtualAddress()) })
    }

    fn make_top(&mut self, list: &HostList, address: u64, page: &dyn Fn(u64) -> Option<(ID3D12Resource, u64)>) -> Option<(u64, u64)> {
        let host = host()?;
        let device = host.device.cast::<ID3D12Device5>().ok()?;
        let converter = top::converter(&host.device)?;
        let plain: &ID3D12GraphicsCommandList = &list.list;
        let list4 = top::list4(plain)?;
        // (each build its own set, in turn: one in use by a list of the frame before is not built over, and two
        // builds in lists of different queues write nothing in common)
        let set = (self.top.builds % SETS as u64) as usize;
        if self.top.sets[set].is_none() {
            let descs = made_buffer(&device, u64::from(top::CAPACITY) * 64 + 256, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)?;
            // SAFETY: a live buffer.
            let inputs = top::inputs(unsafe { descs.GetGPUVirtualAddress() });
            let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
            // SAFETY: inputs that live through the call.
            unsafe { device.GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &mut info) };
            self.top.sets[set] = Some(Set {
                result: structure_buffer(&device, info.ResultDataMaxSizeInBytes.next_multiple_of(256))?,
                walkers: made_buffer(&device, 256, D3D12_RESOURCE_STATE_COMMON)?,
                readable: false,
                gather: made_buffer(&device, top::GATHER, D3D12_RESOURCE_STATE_COPY_DEST)?,
                descs,
                scratch: made_buffer(&device, info.ScratchDataSizeInBytes.next_multiple_of(256).max(256), D3D12_RESOURCE_STATE_UNORDERED_ACCESS)?,
            });
        }
        let Set { result, walkers, readable, gather, descs, scratch } = self.top.sets[set].clone()?;
        // SAFETY: a live buffer.
        let inputs = top::inputs(unsafe { descs.GetGPUVirtualAddress() });
        self.build_dynamic(list, &device, page);
        // (bottom levels built some frames ago become usable now)
        let since = self.top.table_frame;
        if self.built.values().any(|b| b.usable > since && b.usable <= self.top.frame) {
            self.top.stale = true;
        }
        if self.top.stale || self.top.table.is_none() {
            let mut entries: Vec<(u32, u64, u32, u32)> = self
                .built
                .iter()
                .filter(|(_, b)| b.usable <= self.top.frame)
                // SAFETY: live buffers.
                .map(|(&a, b)| ((a >> 8) as u32, unsafe { b._result.GetGPUVirtualAddress() }, u32::from_le_bytes([b.k[0], b.k[1], b.k[2], 0]), b.first as u32))
                .chain(self.dynamic.iter().filter_map(|(&a, d)| {
                    // SAFETY: a live buffer.
                    d.result.as_ref().map(|r| ((a >> 8) as u32, unsafe { r.0.GetGPUVirtualAddress() }, u32::from_le_bytes([d.k[0], d.k[1], d.k[2], 0]), d.first as u32))
                }))
                .collect();
            entries.sort_unstable();
            let (buffer, mapped) = host.shared_buffer((entries.len().max(1) * 32) as u64)?;
            // SAFETY: a mapping of that many bytes, written before any list that reads it is recorded.
            let words = unsafe { std::slice::from_raw_parts_mut(mapped.cast::<u32>(), entries.len() * 8) };
            for (n, (key, va, k, first)) in entries.iter().enumerate() {
                words[8 * n..8 * n + 8].copy_from_slice(&[*key, *k, *va as u32, (*va >> 32) as u32, *first, 0, 0, 0]);
            }
            self.top.table = Some((buffer, entries.len() as u32));
            self.top.stale = false;
            self.top.table_frame = self.top.frame;
        }
        let (table, table_count) = self.top.table.clone()?;
        // The title's top level, page by page into one buffer.
        let mut gathered = 0u64;
        let mut copies = Vec::new();
        while gathered < top::GATHER {
            let at = address + gathered;
            let Some((buffer, offset)) = page(at / PAGE) else { break };
            let n = (PAGE - at % PAGE).min(top::GATHER - gathered);
            copies.push((buffer, offset + at % PAGE, gathered, n));
            gathered += n;
        }
        if gathered < 64 {
            return None;
        }
        TOOK.set(true);
        // SAFETY: an open list; live buffers; the arenas go back to their common state.
        unsafe {
            for (buffer, from, to, n) in &copies {
                plain.CopyBufferRegion(&gather, *to, buffer, *from, *n);
                list.keep(buffer);
            }
            plain.ResourceBarrier(&[turn(&gather, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
            plain.SetComputeRootSignature(&converter.root);
            plain.SetPipelineState(&converter.pso);
            let constants = [table_count, top::CAPACITY, gathered as u32, 0];
            plain.SetComputeRoot32BitConstants(0, 4, constants.as_ptr().cast(), 0);
            plain.SetComputeRootShaderResourceView(1, gather.GetGPUVirtualAddress());
            plain.SetComputeRootShaderResourceView(2, table.GetGPUVirtualAddress());
            plain.SetComputeRootUnorderedAccessView(3, descs.GetGPUVirtualAddress());
            plain.Dispatch(top::CAPACITY / 64, 1, 1);
            plain.ResourceBarrier(&[
                turn(&descs, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                turn(&gather, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_DEST),
            ]);
            list4.BuildRaytracingAccelerationStructure(
                &D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
                    DestAccelerationStructureData: result.GetGPUVirtualAddress(),
                    Inputs: inputs,
                    SourceAccelerationStructureData: 0,
                    ScratchAccelerationStructureData: scratch.GetGPUVirtualAddress(),
                },
                None,
            );
            // The walkers' four dwords, after the descriptions, into this set's info buffer.
            let before = if readable { D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE } else { D3D12_RESOURCE_STATE_COMMON };
            plain.ResourceBarrier(&[
                turn(&descs, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_SOURCE),
                turn(&walkers, before, D3D12_RESOURCE_STATE_COPY_DEST),
                uav(&result),
            ]);
            plain.CopyBufferRegion(&walkers, 0, &descs, u64::from(top::CAPACITY) * 64, 16);
            plain.ResourceBarrier(&[
                turn(&descs, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
                turn(&walkers, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
            ]);
        }
        if let Some(s) = self.top.sets[set].as_mut() {
            s.readable = true;
        }
        if !self.top.checked && self.top.check.is_none() && gathered >= 4096 && check_folder().is_some() {
            self.record_check(list, &device, &gather, &result, address, gathered);
        }
        for object in [&gather, &descs, &result, &scratch, &table, &walkers] {
            list.keep(object);
        }
        self.top.builds += 1;
        // SAFETY: live buffers.
        Some(unsafe { (result.GetGPUVirtualAddress(), walkers.GetGPUVirtualAddress()) })
    }

    /// Rebuilds the dynamic bottom levels the builder wrote in this frame, before the top level is made: from
    /// the arena where a structure is in one piece, else from its pages gathered into the ring.
    fn build_dynamic(&mut self, list: &HostList, device: &ID3D12Device5, page: &dyn Fn(u64) -> Option<(ID3D12Resource, u64)>) {
        let frame = self.top.frame;
        let due: Vec<u64> = self
            .dynamic
            .iter()
            .filter(|(_, d)| if d.once { d.built == 0 } else { d.dirty == frame && d.built != frame })
            .map(|(&a, _)| a)
            .take(DYNAMIC_A_TOP)
            .collect();
        if due.is_empty() {
            return;
        }
        let Some(host) = host() else { return };
        let (Some(index), Some(scratch)) = (self.index(host), self.scratch(host)) else { return };
        if self.ring.is_none() {
            self.ring = made_buffer(device, 4 * RING, D3D12_RESOURCE_STATE_COPY_DEST);
        }
        let Some(ring) = self.ring.clone() else { return };
        let plain: &ID3D12GraphicsCommandList = &list.list;
        let Ok(list4) = plain.cast::<ID3D12GraphicsCommandList4>() else { return };
        let slice = ((frame % 2) * 2 + self.top.made.len().saturating_sub(1).min(1) as u64) * RING;
        let mut used = 0u64;
        let mut n = 0;
        // SAFETY (the block): an open list; live buffers; arenas back to their common state, the ring to
        // copy destination, the scratch ordered between builds by UAV barriers.
        unsafe {
            for address in due {
                let (triangles, first) = {
                    let d = &self.dynamic[&address];
                    (d.triangles, d.first)
                };
                let len = first + u64::from(triangles) * 64;
                // In one piece?
                let pages: Vec<_> = (address / PAGE..=(address + len - 1) / PAGE).map(&page).collect();
                if pages.iter().any(Option::is_none) {
                    continue;
                }
                let pages: Vec<(ID3D12Resource, u64)> = pages.into_iter().flatten().collect();
                let one_piece = pages.windows(2).all(|w| w[0].0 == w[1].0 && w[1].1 == w[0].1 + PAGE);
                let (source, source_buffer, gathered) = if one_piece {
                    let (b, off) = &pages[0];
                    (b.GetGPUVirtualAddress() + off + address % PAGE, b.clone(), false)
                } else {
                    if used + len > RING {
                        continue;
                    }
                    let mut at = 0u64;
                    for (i, (b, off)) in pages.iter().enumerate() {
                        let from = if i == 0 { address % PAGE } else { 0 };
                        let take = (PAGE - from).min(len - at);
                        plain.CopyBufferRegion(&ring, slice + used + at, b, off + from, take);
                        list.keep(b);
                        at += take;
                    }
                    let va = ring.GetGPUVirtualAddress() + slice + used;
                    used += len.next_multiple_of(256);
                    self.stats.dynamic_gathered += 1;
                    (va, ring.clone(), true)
                };
                let geometry = D3D12_RAYTRACING_GEOMETRY_DESC {
                    Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
                    Flags: D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE,
                    Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
                        Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                            Transform3x4: 0,
                            IndexFormat: DXGI_FORMAT_R32_UINT,
                            VertexFormat: DXGI_FORMAT_R32G32B32_FLOAT,
                            IndexCount: triangles * 3,
                            VertexCount: triangles * 16 - 7,
                            IndexBuffer: index.GetGPUVirtualAddress(),
                            VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE { StartAddress: source + first, StrideInBytes: 4 },
                        },
                    },
                };
                let allow = if refits() > 0 { D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_ALLOW_UPDATE } else { Default::default() };
                let mut inputs = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
                    Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL,
                    Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_BUILD | allow,
                    NumDescs: 1,
                    DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
                    Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { pGeometryDescs: &geometry },
                };
                let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
                device.GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &mut info);
                if info.ScratchDataSizeInBytes > SCRATCH {
                    continue;
                }
                let size = info.ResultDataMaxSizeInBytes.next_multiple_of(256);
                let reuse = self.dynamic[&address].result.as_ref().is_some_and(|r| r.1 >= size);
                // A refit: the structure there was built with updates allowed from this many triangles
                // (the vertices only move), and not refit too often since its last build.
                let refit = reuse && {
                    let d = &self.dynamic[&address];
                    d.refits > 0 && d.refits <= refits() && info.UpdateScratchDataSizeInBytes <= SCRATCH
                };
                if refit {
                    inputs.Flags |= D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PERFORM_UPDATE;
                }
                if !reuse {
                    let Some(made) = structure_buffer(device, size) else { continue };
                    if let Some(old) = self.dynamic.get_mut(&address).and_then(|d| d.result.replace((made, size))) {
                        self.graveyard.push((self.frame, old.0));
                    }
                    self.top.stale = true;
                }
                let dest = self.dynamic[&address].result.as_ref().map(|r| r.0.clone());
                let Some(dest) = dest else { continue };
                if n > 0 {
                    plain.ResourceBarrier(&[uav(&scratch)]);
                }
                let (before, after) = if gathered {
                    (D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_DEST)
                } else {
                    (D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_COMMON)
                };
                // (an arena is read in its common state, promoted for the build: no transition of a buffer other queues use)
                if gathered {
                    plain.ResourceBarrier(&[turn(&source_buffer, before, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
                }
                list4.BuildRaytracingAccelerationStructure(
                    &D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
                        DestAccelerationStructureData: dest.GetGPUVirtualAddress(),
                        Inputs: inputs,
                        SourceAccelerationStructureData: if refit { dest.GetGPUVirtualAddress() } else { 0 },
                        ScratchAccelerationStructureData: scratch.GetGPUVirtualAddress(),
                    },
                    None,
                );
                if gathered {
                    plain.ResourceBarrier(&[turn(&source_buffer, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, after)]);
                }
                plain.ResourceBarrier(&[uav(&dest)]);
                list.keep(&source_buffer);
                list.keep(&dest);
                if let Some(d) = self.dynamic.get_mut(&address) {
                    d.built = frame;
                    // (1 after a full build with updates allowed: the next may refit)
                    d.refits = if refits() == 0 { 0 } else if refit { d.refits + 1 } else { 1 };
                }
                if refit {
                    self.stats.dynamic_refits += 1;
                } else {
                    self.stats.dynamic_builds += 1;
                }
                n += 1;
            }
            if n > 0 {
                plain.ResourceBarrier(&[uav(&scratch)]);
                list.keep(&scratch);
                list.keep(&index);
                list.keep(&ring);
            }
        }
    }

    /// Records the check after a top level's build: rays against it, the hits and the gathered title top
    /// level copied where the CPU reads them.
    fn record_check(&mut self, list: &HostList, device: &ID3D12Device5, gather: &ID3D12Resource, result: &ID3D12Resource, address: u64, gathered: u64) -> Option<()> {
        let host = host()?;
        let (root, pso) = check_pipeline(&host.device)?;
        let bytes = u64::from(CHECK_RAYS) * 48;
        let hits = made_buffer(device, bytes, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)?;
        let hits_back = host.shared_buffer(bytes)?;
        let tlas_back = host.shared_buffer(top::GATHER)?;
        let descs_back = host.shared_buffer(u64::from(top::CAPACITY) * 64)?;
        let descs = self.top.descs.clone()?;
        let plain: &ID3D12GraphicsCommandList = &list.list;
        // SAFETY: an open list; live buffers; the gathered copy goes back to its copy-destination state.
        unsafe {
            plain.ResourceBarrier(&[turn(gather, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
            plain.SetComputeRootSignature(root);
            plain.SetPipelineState(pso);
            let constants = [CHECK_RAYS, 0x5eed, gathered as u32, 0];
            plain.SetComputeRoot32BitConstants(0, 4, constants.as_ptr().cast(), 0);
            plain.SetComputeRootShaderResourceView(1, result.GetGPUVirtualAddress());
            plain.SetComputeRootShaderResourceView(2, gather.GetGPUVirtualAddress());
            plain.SetComputeRootUnorderedAccessView(3, hits.GetGPUVirtualAddress());
            plain.Dispatch(CHECK_RAYS / 64, 1, 1);
            plain.ResourceBarrier(&[
                turn(&hits, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE),
                turn(gather, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_SOURCE),
            ]);
            plain.CopyBufferRegion(&hits_back.0, 0, &hits, 0, bytes);
            plain.CopyBufferRegion(&tlas_back.0, 0, gather, 0, gathered);
            plain.ResourceBarrier(&[
                turn(gather, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST),
                turn(&descs, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE),
            ]);
            plain.CopyBufferRegion(&descs_back.0, 0, &descs, 0, u64::from(top::CAPACITY) * 64);
            plain.ResourceBarrier(&[turn(&descs, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
        }
        for object in [&hits, &hits_back.0, &tlas_back.0, &descs_back.0] {
            list.keep(object);
        }
        self.top.check = Some(Check { due: self.top.frame + 12, address, gathered, hits: hits_back, tlas: tlas_back, descs: descs_back });
        tracing::info!(address = format!("{address:#x}"), gathered, "hardware ray-tracing mirror: the check's rays are traced");
        Some(())
    }

    /// Writes the check's read-backs beside the arena dump.
    fn write_check(&mut self) {
        let Some(c) = self.top.check.take() else { return };
        self.top.checked = true;
        let Some(folder) = check_folder().or_else(|| std::env::var_os("VICTORY_MEMORY_DUMP").map(Into::into)) else { return };
        // SAFETY: the copies ran frames ago; mappings of those sizes.
        let (hits, tlas) = unsafe {
            (
                std::slice::from_raw_parts(c.hits.1, (CHECK_RAYS * 48) as usize),
                std::slice::from_raw_parts(c.tlas.1, c.gathered as usize),
            )
        };
        let _ = std::fs::write(folder.join("hits.bin"), hits);
        let _ = std::fs::write(folder.join("tlas.bin"), tlas);
        // SAFETY: as above.
        let descs = unsafe { std::slice::from_raw_parts(c.descs.1, (top::CAPACITY * 64) as usize) };
        let _ = std::fs::write(folder.join("descs.bin"), descs);
        let _ = std::fs::write(folder.join("check.txt"), format!("top level {:#x}\ngathered {}\nrays {}\n", c.address, c.gathered, CHECK_RAYS));
        let hit = hits.chunks_exact(48).filter(|r| r[24] == 1).count();
        tracing::info!(hit, rays = CHECK_RAYS, "hardware ray-tracing mirror: the check is written out");
    }

    /// The shared index buffer: `16t, 16t+3, 16t+6` for every triangle up to [`MOST_TRIANGLES`].
    fn index(&mut self, host: &crate::host::Host) -> Option<ID3D12Resource> {
        if self.index.is_none() {
            let n = MOST_TRIANGLES as usize * 3;
            let (buffer, mapped) = host.shared_buffer((n * 4) as u64)?;
            // SAFETY: a mapping of that many dwords, written once before any build reads it.
            let words = unsafe { std::slice::from_raw_parts_mut(mapped.cast::<u32>(), n) };
            for t in 0..MOST_TRIANGLES as usize {
                let v = (16 * t) as u32;
                words[3 * t..3 * t + 3].copy_from_slice(&[v, v + 3, v + 6]);
            }
            self.index = Some(buffer);
        }
        self.index.clone()
    }

    fn scratch(&mut self, host: &crate::host::Host) -> Option<ID3D12Resource> {
        if self.scratch.is_none() {
            let device = host.device.cast::<ID3D12Device5>().ok()?;
            self.scratch = made_buffer(&device, SCRATCH, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
        }
        self.scratch.clone()
    }

    /// For the memory module's line.
    pub(crate) fn line(&self) -> Option<String> {
        if !on() {
            return None;
        }
        let s = &self.stats;
        let triangles: u64 = self.built.values().map(|b| u64::from(b.triangles)).sum();
        let bytes: u64 = self.built.values().map(|b| b.bytes).sum();
        Some(format!(
            "hardware ray-tracing mirror (VICTORY_HWRT=1): {} bottom levels built ({} triangles, {} MB of {} MB); since the \
             start {} headers asked, {} read, {} builds ({} triangles); skipped: {} not in one piece, {} not unpacked, {} too big, \
             {} over the memory limit; {} waiting, {} read and not built yet; top levels made {} ({} could not be); {} forgotten (their structures gone); \
             dynamic bottom levels {} known ({} views not one), {} builds ({} from gathered pages), {} refits (VICTORY_HWRT_REFITS)",
            self.built.len(),
            triangles,
            bytes >> 20,
            most_bytes() >> 20,
            s.asked,
            s.read,
            s.builds,
            s.triangles,
            s.split,
            s.not_unpacked,
            s.too_big,
            s.full,
            self.steps.len(),
            self.ready.len(),
            self.top.builds,
            self.top.failed,
            s.forgotten,
            self.dynamic.len(),
            self.rejected.len(),
            s.dynamic_builds,
            s.dynamic_gathered,
            s.dynamic_refits
        ))
    }
}

/// What one top-level build writes, its own (builds in lists of different queues run side by side): the
/// structure, the walkers' info, whether that is readable, the gathered title top level, the descriptions, the
/// scratch.
#[derive(Clone)]
struct Set {
    result: ID3D12Resource,
    walkers: ID3D12Resource,
    readable: bool,
    gather: ID3D12Resource,
    descs: ID3D12Resource,
    scratch: ID3D12Resource,
}

/// Top levels built in a frame, at most, and the sets of structures and info buffers they take in turn.
const MADE_MOST: usize = 4;
const SETS: usize = 12;

/// A buffer for a structure: the card's memory, unordered access, in the structure state.
fn structure_buffer(device: &ID3D12Device5, size: u64) -> Option<ID3D12Resource> {
    made_buffer(device, size, D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE)
}

/// A buffer in the card's memory with unordered access, made in `state`.
fn made_buffer(device: &ID3D12Device5, size: u64, state: D3D12_RESOURCE_STATES) -> Option<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut out: Option<ID3D12Resource> = None;
    // SAFETY: plain creation.
    unsafe {
        device
            .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut out)
            .ok()?;
    }
    if let (Some(b), Ok(d)) = (&out, device.cast::<ID3D12Device>()) {
        crate::host::residency_high(&d, b);
    }
    out
}

fn turn(buffer: &ID3D12Resource, before: D3D12_RESOURCE_STATES, after: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: the same pointer, not counted; the barrier is used while the buffer lives.
                pResource: unsafe { std::mem::transmute_copy(buffer) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}

fn uav(buffer: &ID3D12Resource) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                // SAFETY: as in `turn`.
                pResource: unsafe { std::mem::transmute_copy(buffer) },
            }),
        },
    }
}
