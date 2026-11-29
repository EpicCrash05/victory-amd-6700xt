//! The top level of the mirror (docs\hw-ray-tracing-plan.md, phase 1c): made on the card each frame from
//! the title's own top level, which the title writes on the card (its instance list is never in memory the
//! CPU sees).
//!
//! The title's top level (run hw3's dump): a 64-byte header (dword 3 the instance count, dword 13 the
//! offset of the instance records), then records of 128 bytes: dwords 0-11 world into the bottom level's
//! node space, 12 id and mask, 13 hit group and flags, 14 the bottom level's root pointer, 15 its address
//! in 256-byte units, 16-18 the translation and 19-27 the 3x3 (row-major) of node space into world: what
//! DXR wants as an instance transform, as it is.
//!
//! Per frame, for a top level a walking dispatch is given: its pages are gathered into one buffer, a
//! converter pass writes one `D3D12_RAYTRACING_INSTANCE_DESC` a record (the mirror bottom level found by
//! the title address in a sorted table; mask 0 where there is none), and a DXR top level is built.

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::core::{Interface, s};

/// Instances a mirror top level holds (the title's had 3,415 at most in run hw3).
pub(super) const CAPACITY: u32 = 8192;
/// The title's top level gathered at most (its 11,081 nodes in run hw3 are 709 KB).
pub(super) const GATHER: u64 = 2 << 20;

const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=4, b0), SRV(t0), SRV(t1), UAV(u0)"
cbuffer C : register(b0) { uint table_count; uint capacity; uint gathered; uint pad; };
ByteAddressBuffer tlas : register(t0);
// 32 bytes an entry, sorted by the first: title address / 256, the node space's k per axis (signed bytes
// x, y, z), mirror address (low, high), the bottom level's triangle nodes' offset, nothing.
// The descriptions are followed (at capacity x 64) by four dwords the walkers read: 1, 0, 0, and the title top
// level's records' offset (emit::hwrt_shortcut).
ByteAddressBuffer table : register(t1);
RWByteAddressBuffer descs : register(u0);
// The inverse of an affine 3x4 (rows: three of the 3x3 and the translation in w).
void affine_inverse(float4 a0, float4 a1, float4 a2, out float4 b0, out float4 b1, out float4 b2) {
    float3x3 m = float3x3(a0.xyz, a1.xyz, a2.xyz);
    float3 c0 = cross(m[1], m[2]), c1 = cross(m[2], m[0]), c2 = cross(m[0], m[1]);
    float det = dot(m[0], c0);
    float3x3 inv = transpose(float3x3(c0, c1, c2)) / det;
    float3 t = -mul(inv, float3(a0.w, a1.w, a2.w));
    b0 = float4(inv[0], t.x); b1 = float4(inv[1], t.y); b2 = float4(inv[2], t.z);
}
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    uint i = id.x;
    if (i >= capacity) return;
    uint count = tlas.Load(12);
    uint first = tlas.Load(52);
    if (i == 0) descs.Store4(capacity * 64, uint4(1, 0, 0, first));
    uint o = i * 64;
    uint r = first + i * 128;
    if (i >= count || r + 128 > gathered) {
        [unroll] for (uint k = 0; k < 16; k++) descs.Store(o + 4 * k, 0);
        return;
    }
    uint key = tlas.Load(r + 60);
    uint lo = 0, hi = table_count;
    while (lo < hi) {
        uint mid = (lo + hi) / 2;
        if (table.Load(mid * 32) < key) lo = mid + 1; else hi = mid;
    }
    uint2 va = uint2(0, 0);
    uint kbits = 0;
    uint tri_first = 0;
    if (lo < table_count && table.Load(lo * 32) == key) {
        va = table.Load2(lo * 32 + 8);
        kbits = table.Load(lo * 32 + 4);
        tri_first = table.Load(lo * 32 + 16);
    }
    // Node (or, for a static bottom level, object) space into world: the inverse of the record's world
    // matrix (dwords 0-11; dwords 16-27 are that inverse for dynamic ones only: run hw13).
    float4 w0 = asfloat(tlas.Load4(r)), w1 = asfloat(tlas.Load4(r + 16)), w2 = asfloat(tlas.Load4(r + 32));
    float4 m0, m1, m2;
    affine_inverse(w0, w1, w2, m0, m1, m2);
    // A static bottom level (root pointer bit 30): its vertices are object x 2^k per axis, and the trace
    // programs scale the ray by that themselves: the columns by 2^-k.
    if ((tlas.Load(r + 56) >> 30) & 1) {
        int3 k = int3(int(kbits << 24) >> 24, int(kbits << 16) >> 24, int(kbits << 8) >> 24);
        float3 s = float3(ldexp(1.0, -k.x), ldexp(1.0, -k.y), ldexp(1.0, -k.z));
        m0.xyz *= s; m1.xyz *= s; m2.xyz *= s;
    }
    descs.Store4(o + 0, asuint(m0));
    descs.Store4(o + 16, asuint(m1));
    descs.Store4(o + 32, asuint(m2));
    // A record whose matrix has no usable inverse (a hidden object's zero scale, a record not written yet):
    // NaN, infinite or enormous instance bounds make the card's traversal undefined (a top level whose walk
    // never ends: the device hung 41-192 s into every traced run, hw49-hw54). Such an instance is left out
    // whole: no bottom level, an identity transform.
    float det = dot(w0.xyz, cross(w1.xyz, w2.xyz));
    float4 lim = float4(1e7, 1e7, 1e7, 1e9);
    bool sane = abs(det) > 1e-18 && abs(det) < 1e18
        && all(abs(m0) < lim) && all(abs(m1) < lim) && all(abs(m2) < lim)
        && all(m0 == m0) && all(m1 == m1) && all(m2 == m2);
    if (!sane) {
        va = uint2(0, 0);
        m0 = float4(1, 0, 0, 0); m1 = float4(0, 1, 0, 0); m2 = float4(0, 0, 1, 0);
        descs.Store4(o + 0, asuint(m0));
        descs.Store4(o + 16, asuint(m1));
        descs.Store4(o + 32, asuint(m2));
    }
    // InstanceID: the record's index (13 bits) and the bottom level's triangle nodes' offset / 64 (11 bits);
    // an instance either does not fit is not hit. Flags: triangle culling off (1).
    uint tri64 = tri_first >> 6;
    uint mask = ((va.x | va.y) != 0 && i < 8192 && tri64 < 2048) ? 0xFFu : 0u;
    // (An instance not hit has no bottom level either: no bounds of it in the top level.)
    if (mask == 0u) va = uint2(0, 0);
    descs.Store4(o + 48, uint4((i & 0x1FFFu) | (tri64 << 13) | (mask << 24), 1u << 24, va.x, va.y));
}
"#;

pub(super) struct Converter {
    pub(super) root: ID3D12RootSignature,
    pub(super) pso: ID3D12PipelineState,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Converter {}
unsafe impl Sync for Converter {}

/// The converter's pipeline, made once.
pub(super) fn converter(device: &ID3D12Device) -> Option<&'static Converter> {
    static MADE: std::sync::OnceLock<Option<Converter>> = std::sync::OnceLock::new();
    MADE.get_or_init(|| match make(device) {
        Ok(c) => Some(c),
        Err(e) => {
            tracing::warn!(error = %e, "hardware ray-tracing mirror: no instance converter");
            None
        }
    })
    .as_ref()
}

fn make(device: &ID3D12Device) -> windows::core::Result<Converter> {
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the call; out pointers ours.
    let compiled = unsafe {
        D3DCompile(SOURCE.as_ptr().cast(), SOURCE.len(), s!("hwrt_top"), None, None, s!("main"), s!("cs_5_1"), 0, 0, &mut code, Some(&mut errors))
    };
    if let Err(e) = compiled {
        if let Some(errors) = errors {
            // SAFETY: the blob's own bytes.
            let text = unsafe { std::slice::from_raw_parts(errors.GetBufferPointer().cast::<u8>(), errors.GetBufferSize()) };
            tracing::warn!("hardware ray-tracing mirror, converter: {}", String::from_utf8_lossy(text));
        }
        return Err(e);
    }
    let code = code.ok_or_else(windows::core::Error::empty)?;
    // SAFETY: the blob's own bytes; the root signature is inside the shader.
    unsafe {
        let bytes = std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize());
        let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
        let pso = device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() },
            ..Default::default()
        })?;
        Ok(Converter { root, pso })
    }
}

/// The inputs of a top level of [`CAPACITY`] instances whose descriptions are at `descs`.
pub(super) fn inputs(descs: u64) -> D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
    D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
        Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL,
        // Built anew several times a frame: a fast build (`VICTORY_HWRT_TOP_TRACE=1`: a fast trace, as before).
        Flags: if std::env::var_os("VICTORY_HWRT_TOP_TRACE").is_some_and(|v| v == "1") {
            D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE
        } else {
            D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_BUILD
        },
        NumDescs: CAPACITY,
        DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
        Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { InstanceDescs: descs },
    }
}

/// The interface the converter is recorded through (unused name kept for the module's users).
pub(super) fn list4(list: &ID3D12GraphicsCommandList) -> Option<ID3D12GraphicsCommandList4> {
    list.cast().ok()
}
