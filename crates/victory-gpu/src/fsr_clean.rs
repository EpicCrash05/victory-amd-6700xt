//! The colour the title hands its upscaler, cleaned for FSR 3.1: NaN to 0,
//! below 0 to 0, above half-float range to 65504, into a texture of ours
//! that the upscaler reads in its place.
//!
//! FSR 3.1 (unlike FSR 4's network and the title's own console upscaler)
//! carries such pixels into its colour history and its luminance pyramid:
//! surfaces turned purple (curtains, plants) and the sky in square blocks.
//! A copy at render size costs a fraction of a millisecond.
//!
//! `VICTORY_FSR_CLEAN`: unset, with FSR 3.1 only; `1` with FSR 4 too; `0`
//! never.

use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::s;

/// Logs once per call site.
macro_rules! once {
    ($level:ident, $($rest:tt)*) => {{
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::$level!($($rest)*));
    }};
}

const SOURCE: &str = r#"
#define RS "DescriptorTable(SRV(t0), UAV(u0))"
Texture2D<float4> src : register(t0);
RWTexture2D<float4> dst : register(u0);
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint2 id : SV_DispatchThreadID) {
    float4 c = src[id];
    uint4 b = asuint(c);
    c = ((b & 0x7fffffff) > 0x7f800000) ? 0 : c;
    dst[id] = clamp(c, 0, 65504);
}
"#;

/// How many descriptor pairs the ring holds: written in turn, so a pair is
/// rewritten only that many upscalings later, long after its frame ran.
const RING: u32 = 64;

/// Whether the colour is cleaned for the upscaler that was selected
/// (`fsr_4`: FSR 4.1.2).
pub fn wanted(fsr_4: bool) -> bool {
    static ASKED: OnceLock<Option<bool>> = OnceLock::new();
    let asked = *ASKED.get_or_init(|| match std::env::var("VICTORY_FSR_CLEAN") {
        Ok(v) if v.trim() == "0" => Some(false),
        Ok(v) if v.trim() == "1" => Some(true),
        _ => None,
    });
    asked.unwrap_or(!fsr_4)
}

struct Cleaner {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    heap: ID3D12DescriptorHeap,
    step: u32,
    next: u32,
    /// Ours, in unordered access between upscalings.
    target: Option<(ID3D12Resource, u64, u32, DXGI_FORMAT)>,
}
// SAFETY: D3D12 objects are free-threaded; the mutex orders our own use.
unsafe impl Send for Cleaner {}

static CLEANER: OnceLock<Mutex<Option<Cleaner>>> = OnceLock::new();

fn compile() -> windows::core::Result<ID3DBlob> {
    let mut code: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the call.
    unsafe {
        D3DCompile(SOURCE.as_ptr().cast(), SOURCE.len(), s!("fsr_clean"), None, None, s!("main"), s!("cs_5_1"), 0, 0, &mut code, None)?;
    }
    code.ok_or_else(windows::core::Error::empty)
}

impl Cleaner {
    fn new(device: &ID3D12Device) -> windows::core::Result<Self> {
        let cs = compile()?;
        // SAFETY: the blob's own bytes, alive through the calls.
        unsafe {
            let bytes = std::slice::from_raw_parts(cs.GetBufferPointer().cast::<u8>(), cs.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.GetBufferPointer(), BytecodeLength: cs.GetBufferSize() },
                ..Default::default()
            };
            let pso = device.CreateComputePipelineState(&desc)?;
            let heap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: RING * 2,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            Ok(Cleaner {
                root,
                pso,
                heap,
                step: device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV),
                next: 0,
                target: None,
            })
        }
    }

    fn target(&mut self, device: &ID3D12Device, width: u64, height: u32, format: DXGI_FORMAT) -> windows::core::Result<ID3D12Resource> {
        if let Some((t, w, h, f)) = &self.target
            && (*w, *h, *f) == (width, height, format)
        {
            return Ok(t.clone());
        }
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: width,
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: a plain default-heap texture.
        unsafe {
            device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                None,
                &mut made,
            )?;
        }
        let made = made.ok_or_else(windows::core::Error::empty)?;
        // A list in flight may still read the old one (lists hold no references): left alive rather than freed
        // under a frame. Only a change of render size makes a new one.
        if let Some((old, ..)) = self.target.take() {
            std::mem::forget(old);
        }
        self.target = Some((made.clone(), width, height, format));
        Ok(made)
    }
}

fn barrier(list: &ID3D12GraphicsCommandList, resource: &ID3D12Resource, before: D3D12_RESOURCE_STATES, after: D3D12_RESOURCE_STATES) {
    if before == after {
        return;
    }
    let b = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: borrowed for the call, not released by the barrier.
                pResource: unsafe { std::mem::transmute_copy(resource) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    };
    // SAFETY: an open list; a live resource in `before`.
    unsafe { list.ResourceBarrier(&[b]) };
}

/// Records the cleaning of `source` (in host state `state`) on `list` and
/// returns our clean copy, in compute-read state until [`after`]; `None`
/// (the upscaler reads the title's own) for a format we do not clean or when
/// the pass could not be made.
pub fn before(list: &ID3D12GraphicsCommandList, source: &ID3D12Resource, state: u32) -> Option<ID3D12Resource> {
    // SAFETY: a live texture.
    let desc = unsafe { source.GetDesc() };
    let format = desc.Format;
    if ![DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT].contains(&format) {
        once!(warn, format = format.0, "FSR colour clean: not a float colour; the upscaler reads the title's own");
        return None;
    }
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: the list's own device.
    unsafe { list.GetDevice(&mut device) }.ok()?;
    let device = device?;
    let mut slot = CLEANER.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none() {
        match Cleaner::new(&device) {
            Ok(c) => *slot = Some(c),
            Err(e) => {
                once!(warn, error = %e, "FSR colour clean: the pass could not be made");
                return None;
            }
        }
    }
    let c = slot.as_mut()?;
    let target = match c.target(&device, desc.Width, desc.Height, format) {
        Ok(t) => t,
        Err(e) => {
            once!(warn, error = %e, "FSR colour clean: no texture for it");
            return None;
        }
    };
    let at = c.next % RING;
    c.next = c.next.wrapping_add(1);
    // SAFETY: an open list, live textures; the descriptor pair is one no frame in flight reads.
    unsafe {
        let cpu = c.heap.GetCPUDescriptorHandleForHeapStart();
        let gpu = c.heap.GetGPUDescriptorHandleForHeapStart();
        let offset = (at * 2 * c.step) as usize;
        let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
        };
        device.CreateShaderResourceView(source, Some(&srv), D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + offset });
        let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        device.CreateUnorderedAccessView(&target, None, Some(&uav), D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + offset + c.step as usize });
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let given = D3D12_RESOURCE_STATES(state as i32);
        let source_state = if given.0 & read.0 != 0 { given } else { read };
        barrier(list, source, given, source_state);
        list.SetDescriptorHeaps(&[Some(c.heap.clone())]);
        list.SetComputeRootSignature(&c.root);
        list.SetPipelineState(&c.pso);
        list.SetComputeRootDescriptorTable(0, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu.ptr + offset as u64 });
        list.Dispatch((desc.Width as u32).div_ceil(8), desc.Height.div_ceil(8), 1);
        barrier(list, source, source_state, given);
        barrier(list, &target, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, read);
    }
    once!(info, format = format.0, width = desc.Width, height = desc.Height, "FSR colour clean: the upscaler reads a cleaned copy of the title's colour");
    Some(target)
}

/// After the upscaling: our copy back to unordered access for the next one.
pub fn after(list: &ID3D12GraphicsCommandList, target: &ID3D12Resource) {
    barrier(list, target, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
}
