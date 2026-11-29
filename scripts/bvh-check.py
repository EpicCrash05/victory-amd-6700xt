"""The mirror's check (docs\\hw-ray-tracing-plan.md, phase 1c): rays the card traced against the mirror
(hits.bin, 48 bytes a ray: origin, direction, status, instance index, primitive index, t, ...) tested
against the title's own structures of the same frame (an arena dump with tlas.bin, the title top level the
mirror was made from).

1. For every hit: the title's instance record, the ray taken into its node space by the record's matrix,
   the title's triangle `primitive` of that bottom level intersected: the same distance?
2. For a sample of rays: the title's top level and bottom levels walked as its trace programs do (box
   nodes, instance records, triangle nodes): the nearest hit, against the mirror's.

    python -I scripts\\bvh-check.py <dump folder> [rays to walk]
"""
import math
import os
import struct
import sys

folder = sys.argv[1]
walk_n = int(sys.argv[2]) if len(sys.argv) > 2 else 150
sys.argv = ['x', folder, '0']
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'bvh-decode.py')).read().split("print(f'{len(pages)}")[0])

tlas = open(os.path.join(folder, 'tlas.bin'), 'rb').read()
hits = open(os.path.join(folder, 'hits.bin'), 'rb').read()
T = struct.unpack_from('<16I', tlas, 0)
count, first, root = T[3], T[13], T[12]
print(f'title top level: {count} instances, records at {first:#x}, root {root:#x}; gathered {len(tlas)} bytes')


def record(i):
    r = first + 128 * i
    if r + 128 > len(tlas):
        return None
    d = struct.unpack_from('<32I', tlas, r)
    f = struct.unpack_from('<32f', tlas, r)
    return d, f


def to_node(f, o, v):
    m = f[0:12]
    on = tuple(m[4 * k] * o[0] + m[4 * k + 1] * o[1] + m[4 * k + 2] * o[2] + m[4 * k + 3] for k in range(3))
    dn = tuple(m[4 * k] * v[0] + m[4 * k + 1] * v[1] + m[4 * k + 2] * v[2] for k in range(3))
    return on, dn


def scale_bits(h):
    """Per axis k of node space (object x 2^k) from the header's object-space bounds."""
    out = []
    for a in range(3):
        lo, hi = struct.unpack('<2f', struct.pack('<2I', h[4 + a], h[7 + a]))
        most = max(abs(lo), abs(hi))
        if not (math.isfinite(most) and most > 0):
            out.append(0)
            continue
        k = 0
        while k < 40 and most * 2.0 ** (k + 1) < 65536:
            k += 1
        while k > -40 and most * 2.0 ** k >= 65536:
            k -= 1
        out.append(k)
    return out


def node_ray(d, f, o, v):
    """The ray in the bottom level's node space: the record's world-to-object matrix, and for a static
    bottom level (root pointer bit 30) 2^k per axis on top."""
    on, dn = to_node(f, o, v)
    if d[14] & (1 << 30):
        h = header(d[15] * 256)
        if h is not None:
            k = scale_bits(h)
            on = tuple(on[a] * 2.0 ** k[a] for a in range(3))
            dn = tuple(dn[a] * 2.0 ** k[a] for a in range(3))
    return on, dn


def tri_hit(o, d, a, b, c):
    """Moller-Trumbore, both faces: t or None."""
    e1 = [b[k] - a[k] for k in range(3)]
    e2 = [c[k] - a[k] for k in range(3)]
    p = [d[1] * e2[2] - d[2] * e2[1], d[2] * e2[0] - d[0] * e2[2], d[0] * e2[1] - d[1] * e2[0]]
    det = sum(e1[k] * p[k] for k in range(3))
    if abs(det) < 1e-12:
        return None
    inv = 1.0 / det
    s = [o[k] - a[k] for k in range(3)]
    u = sum(s[k] * p[k] for k in range(3)) * inv
    if u < -1e-6 or u > 1 + 1e-6:
        return None
    q = [s[1] * e1[2] - s[2] * e1[1], s[2] * e1[0] - s[0] * e1[2], s[0] * e1[1] - s[1] * e1[0]]
    v = sum(d[k] * q[k] for k in range(3)) * inv
    if v < -1e-6 or u + v > 1 + 1e-6:
        return None
    t = sum(e2[k] * q[k] for k in range(3)) * inv
    return t if t >= 0 else None


def triangle(blas, p):
    h = header(blas)
    if h is None:
        return None
    b = read(blas + h[13] + 64 * p, 36)
    if b is None:
        return None
    v = struct.unpack('<9f', b)
    return v[0:3], v[3:6], v[6:9]


def box_enter(o, inv, lo, hi):
    t0, t1 = 0.0, math.inf
    for k in range(3):
        a = (lo[k] - o[k]) * inv[k]
        b = (hi[k] - o[k]) * inv[k]
        if a > b:
            a, b = b, a
        t0, t1 = max(t0, a), min(t1, b)
    return t0 if t0 <= t1 else None


def f16(h):
    return struct.unpack('<e', struct.pack('<H', h))[0]


def children(get, base, ptr):
    """(child pointer, box) of a box node, read by `get(address, n)`."""
    k = ptr & 7
    a = base + ((ptr >> 3) << 6)
    if k == 4:
        b = get(a, 64)
        if b is None:
            return []
        ch = struct.unpack_from('<4I', b, 0)
        hs = struct.unpack_from('<24H', b, 16)
        return [(ch[i], [f16(x) for x in hs[6 * i:6 * i + 3]], [f16(x) for x in hs[6 * i + 3:6 * i + 6]]) for i in range(4) if ch[i] != 0xFFFFFFFF]
    if k == 5:
        b = get(a, 128)
        if b is None:
            return []
        ch = struct.unpack_from('<4I', b, 0)
        fs = struct.unpack_from('<24f', b, 16)
        return [(ch[i], fs[6 * i:6 * i + 3], fs[6 * i + 3:6 * i + 6]) for i in range(4) if ch[i] != 0xFFFFFFFF]
    return []


def tget(a, n):
    return tlas[a:a + n] if a + n <= len(tlas) else None


def inv3(d):
    return [1.0 / x if abs(x) > 1e-30 else 1e30 for x in d]


def walk_blas(blas, rootp, o, d, best):
    inv = inv3(d)
    stack, nodes = [rootp], 0
    while stack and nodes < 20000:
        ptr = stack.pop()
        nodes += 1
        k = ptr & 7
        if k <= 3:
            a = blas + ((ptr >> 3) << 6)
            b = read(a, 36)
            if b is None:
                continue
            v = struct.unpack('<9f', b)
            t = tri_hit(o, d, v[0:3], v[3:6], v[6:9])
            if t is not None and t < best:
                best = t
            continue
        for c, lo, hi in children(read, blas, ptr):
            t = box_enter(o, inv, lo, hi)
            if t is not None and t < best:
                stack.append(c)
    return best


def walk(o, d):
    """The title's nearest hit: (t, instance index) or (inf, None)."""
    inv = inv3(d)
    best, inst = 1.0e4, None
    stack = [root]
    while stack:
        ptr = stack.pop()
        k = ptr & 7
        if k in (4, 5):
            for c, lo, hi in children(tget, 0, ptr):
                t = box_enter(o, inv, lo, hi)
                if t is not None and t < best:
                    stack.append(c)
            continue
        # an instance: its record
        a = (ptr >> 3) << 6
        i = (a - first) // 128
        rec = record(i) if a >= first else None
        if rec is None:
            continue
        dd, f = rec
        on, dn = node_ray(dd, f, o, d)
        # (bit 30 of the root pointer marks a static bottom level)
        t = walk_blas(dd[15] * 256, dd[14] & 0x3FFFFFFF, on, dn, best)
        if t < best:
            best, inst = t, i
    return best, inst


rays = []
for n in range(len(hits) // 48):
    o = struct.unpack_from('<3f', hits, 48 * n)
    v = struct.unpack_from('<3f', hits, 48 * n + 12)
    status, inst, prim = struct.unpack_from('<3I', hits, 48 * n + 24)
    t = struct.unpack_from('<f', hits, 48 * n + 36)[0]
    rays.append((o, v, status, inst, prim, t))
hit_rays = [r for r in rays if r[2] == 1]
print(f'{len(rays)} rays, {len(hit_rays)} hit the mirror')

same = off = missing = 0
examples = []
for o, v, status, inst, prim, t in hit_rays:
    rec = record(inst)
    if rec is None:
        missing += 1
        continue
    d, f = rec
    tri = triangle(d[15] * 256, prim)
    if tri is None:
        missing += 1
        continue
    on, dn = node_ray(d, f, o, v)
    tt = tri_hit(on, dn, *tri)
    if tt is not None and abs(tt - t) <= 1e-3 * max(1.0, t):
        same += 1
    else:
        off += 1
        if len(examples) < 5:
            examples.append((inst, prim, t, tt))
print(f'1. the title triangle the mirror names, at the same distance: {same}; not: {off} (e.g. {examples}); '
      f'records or triangles not in the dump: {missing}')

agree = disagree = 0
diffs = []
for o, v, status, inst, prim, t in rays[:walk_n]:
    tw, iw = walk(o, v)
    mirror = t if status == 1 else math.inf
    title = tw if iw is not None else math.inf
    if (math.isinf(mirror) and math.isinf(title)) or (not math.isinf(mirror) and not math.isinf(title) and abs(mirror - title) <= 1e-3 * max(1.0, title)):
        agree += 1
    else:
        disagree += 1
        if len(diffs) < 8:
            diffs.append((round(mirror, 3), inst if status else None, round(title, 3), iw))
print(f'2. the title walked, nearest hit against the mirror\'s, {walk_n} rays: agree {agree}, differ {disagree} '
      f'(mirror t, instance / title t, instance: {diffs})')

# 3. The converter's descriptions against the title's records (descs.bin, when the check wrote it).
path = os.path.join(folder, 'descs.bin')
if os.path.exists(path):
    descs = open(path, 'rb').read()
    good = bad = masked = 0
    shown = []
    for i in range(min(count, len(descs) // 64)):
        rec = record(i)
        if rec is None:
            break
        d, f = rec
        df = struct.unpack_from('<12f', descs, 64 * i)
        du = struct.unpack_from('<4I', descs, 64 * i + 48)
        want = (f[19], f[20], f[21], f[16], f[22], f[23], f[24], f[17], f[25], f[26], f[27], f[18])
        same = all(abs(a - b) <= 1e-5 * max(1.0, abs(b)) for a, b in zip(df, want)) and (du[0] & 0xFFFFFF) == i
        if du[0] >> 24 == 0:
            masked += 1
        if same:
            good += 1
        else:
            bad += 1
            if len(shown) < 3:
                shown.append((i, [round(x, 4) for x in df], [round(x, 4) for x in want], hex(du[0])))
    print(f'3. converter descriptions against the records: {good} as expected, {bad} not ({masked} with mask 0, not mirrored); e.g. {shown}')
