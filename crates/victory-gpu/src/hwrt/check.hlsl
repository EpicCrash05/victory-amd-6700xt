// The mirror's check (docs\hw-ray-tracing-plan.md, phase 1c): rays traced against the mirror top level
// with an inline ray query, their hits written out for scripts\bvh-check.py to test against the title's
// own structures in an arena dump of the same frame. Compiled ahead with the SDK's dxc into check.cso:
//   dxc -T cs_6_5 -E main -Fo check.cso check.hlsl
#define RS "RootConstants(num32BitConstants=4, b0), SRV(t0), SRV(t1), UAV(u0)"
cbuffer C : register(b0) { uint rays; uint seed; uint gathered; uint pad; };
RaytracingAccelerationStructure scene : register(t0);
// The title's top level as gathered for the converter (header, then 128-byte instance records).
ByteAddressBuffer tlas : register(t1);
// Per ray 48 bytes: origin, direction, status (0 miss, 1 hit), instance index, primitive index, t,
// hit's object-space ray origin x (a check that the transform went the right way), nothing.
RWByteAddressBuffer hits : register(u0);

uint hash(uint x) {
    x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; x ^= x >> 16;
    return x;
}
float unit(uint x) { return (hash(x) & 0xFFFFFFu) / 16777216.0; }

[RootSignature(RS)]
[numthreads(64, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    uint i = id.x;
    if (i >= rays) return;
    uint count = tlas.Load(12);
    uint first = tlas.Load(52);
    uint usable = count;
    if (first + count * 128 > gathered) usable = gathered > first ? (gathered - first) / 128 : 0;
    float3 origin = float3(0, 0, 0);
    if (usable > 0) {
        // Near an instance: its translation (node space into world) and a few metres around.
        uint r = first + (hash(i * 3 + seed) % usable) * 128;
        // the object's origin in world: the translation of the inverse of its world matrix (dwords 0-11)
        float4 w0 = asfloat(tlas.Load4(r)), w1 = asfloat(tlas.Load4(r + 16)), w2 = asfloat(tlas.Load4(r + 32));
        float3x3 m = float3x3(w0.xyz, w1.xyz, w2.xyz);
        float3 c0 = cross(m[1], m[2]), c1 = cross(m[2], m[0]), c2 = cross(m[0], m[1]);
        float3x3 inv = transpose(float3x3(c0, c1, c2)) / dot(m[0], c0);
        origin = -mul(inv, float3(w0.w, w1.w, w2.w));
        origin += (float3(unit(i * 7 + 1), unit(i * 7 + 2), unit(i * 7 + 3)) - 0.5) * 8.0;
    }
    float3 dir = normalize(float3(unit(i * 11 + 4), unit(i * 11 + 5), unit(i * 11 + 6)) * 2.0 - 1.0);
    RayDesc ray;
    ray.Origin = origin;
    ray.Direction = dir;
    ray.TMin = 0.0;
    ray.TMax = 1.0e4;
    RayQuery<RAY_FLAG_NONE> q;
    q.TraceRayInline(scene, RAY_FLAG_NONE, 0xFF, ray);
    while (q.Proceed()) {
        if (q.CandidateType() == CANDIDATE_NON_OPAQUE_TRIANGLE) q.CommitNonOpaqueTriangleHit();
    }
    uint o = i * 48;
    hits.Store3(o, asuint(origin));
    hits.Store3(o + 12, asuint(dir));
    if (q.CommittedStatus() == COMMITTED_TRIANGLE_HIT) {
        hits.Store4(o + 24, uint4(1, q.CommittedInstanceID(), q.CommittedPrimitiveIndex(), asuint(q.CommittedRayT())));
        hits.Store2(o + 40, uint2(asuint(q.CommittedObjectRayOrigin().x), 0));
    } else {
        hits.Store4(o + 24, uint4(0, 0, 0, 0));
        hits.Store2(o + 40, uint2(0, 0));
    }
}
