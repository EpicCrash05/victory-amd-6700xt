"""Offline look at the title's ray-tracing structures as the card holds them (a VICTORY_MEMORY_DUMP folder:
pages.txt and arena-<n>.bin). For each structure it reads the 64-byte header and walks the tree from the
root pointer: box nodes (kind 4: 16-bit bounds, 64 bytes; kind 5: 32-bit bounds, 128 bytes) lead to their
children, triangle nodes (kinds 0-3) are counted with their triangles, instance nodes (6) are counted.
What it prints decides how the host's extraction pass reads a bottom level (docs\\hw-ray-tracing-plan.md).

    python -I scripts\\bvh-decode.py <dump folder> [structures to show in detail]
"""
import mmap
import os
import struct
import sys
from collections import Counter

folder = sys.argv[1]
detail = int(sys.argv[2]) if len(sys.argv) > 2 else 3
PAGE = 1 << 16
NONE = 0xFFFFFFFF

pages = {}
packed, built, walked = [], [], []
for line in open(os.path.join(folder, 'pages.txt')):
    p = line.split()
    if not p:
        continue
    if p[0] == 'packed':
        packed.append((int(p[1], 16), int(p[2])))
    elif p[0] == 'built':
        built.append(int(p[1], 16))
    elif p[0] == 'walked':
        walked.append(int(p[1], 16))
    elif p[0].startswith('0x'):
        pages[int(p[0], 16) // PAGE] = (int(p[1]), int(p[2], 16))

arenas = {}


def arena(n):
    if n not in arenas:
        f = open(os.path.join(folder, f'arena-{n}.bin'), 'rb')
        arenas[n] = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)
    return arenas[n]


def read(addr, n):
    out = b''
    while n > 0:
        page = addr // PAGE
        if page not in pages:
            return None
        a, off = pages[page]
        within = addr % PAGE
        take = min(n, PAGE - within)
        try:
            m = arena(a)
        except OSError:
            return None
        out += m[off + within: off + within + take]
        addr += take
        n -= take
    return out


def u32s(b):
    return struct.unpack(f'<{len(b) // 4}I', b)


def walk(base, root, limit=200000):
    """Nodes reached from `root` (a node pointer relative to `base`): counts by kind, triangle nodes."""
    kinds = Counter()
    tri_nodes = set()
    triangles = 0
    stack = [root]
    seen = set()
    while stack and len(seen) < limit:
        ptr = stack.pop()
        if ptr == NONE or ptr in seen:
            continue
        seen.add(ptr)
        kind = ptr & 7
        addr = base + ((ptr >> 3) << 6)
        kinds[kind] += 1
        if kind in (4, 5):
            b = read(addr, 16)
            if b is None:
                kinds['unmapped'] += 1
                continue
            stack.extend(c for c in u32s(b) if c != NONE)
        elif kind <= 3:
            node = addr & ~63
            if node not in tri_nodes:
                tri_nodes.add(node)
            triangles += 1
    return kinds, tri_nodes, triangles


def header(addr):
    b = read(addr, 64)
    return None if b is None else u32s(b)


print(f'{len(pages)} pages mapped, {len(packed)} packed (static) structures, {len(built)} built views, '
      f'{len(walked)} walked addresses')
totals = Counter()
shown = 0
for addr, length in packed:
    h = header(addr)
    if h is None:
        totals['header unmapped'] += 1
        continue
    version, marks = h[0] & 0xFFFF, h[0] >> 16
    totals[f'version {version} marks {marks:#x}'] += 1
    root = h[12]
    kinds, tri_nodes, triangles = walk(addr, root)
    totals['triangles'] += triangles
    totals['triangle nodes'] += len(tri_nodes)
    totals['elements'] += h[3]
    if triangles == h[3]:
        totals['triangles == elements'] += 1
    if shown < detail:
        shown += 1
        print(f'\nstructure {addr:#x}: {length} bytes; header ' + ' '.join(f'{w:08x}' for w in h))
        print(f'  version {version} marks {marks:#x}, nodes {h[1]}, elements {h[3]}, '
              f'bounds {struct.unpack("<6f", struct.pack("<6I", *h[4:10]))}, box offset {h[10]:#x}, '
              f'root {root:#x} (kind {root & 7}), elements offset {h[13]:#x}, parents {h[14]:#x}')
        print(f'  walk: {dict(kinds)}; {len(tri_nodes)} triangle nodes, {triangles} triangles')
        if tri_nodes:
            first = min(tri_nodes)
            node = read(first, 64)
            if node:
                v = struct.unpack('<15f', node[:60])
                print(f'  first triangle node at {first:#x} (+{first - addr:#x}): vertices '
                      + ' '.join(f'({v[i]:.2f},{v[i + 1]:.2f},{v[i + 2]:.2f})' for i in range(0, 15, 3))
                      + f'; ids {node[60:64].hex()}')
print('\ntotals:', dict(totals))
