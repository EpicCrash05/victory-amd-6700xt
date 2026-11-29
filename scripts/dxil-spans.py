"""Long-lived values of a DXIL module (text from `dxc -dumpbin`): for each SSA value, the line it is
defined on and the last line that uses it; the values whose span covers most of the program, by what
defines them, and how many values are alive at the busiest line. A rough look at what the host's
compiler has to keep in registers (it reorders, so its picture differs).

    python -I scripts\\dxil-spans.py <module.ll> [top]
"""
import re
import sys
from collections import Counter

path = sys.argv[1]
top = int(sys.argv[2]) if len(sys.argv) > 2 else 25
lines = open(path, encoding='utf-8', errors='replace').read().splitlines()
body = []
in_main = False
for l in lines:
    if l.startswith('define ') and 'main' in l:
        in_main = True
        continue
    if in_main and l.startswith('}'):
        break
    if in_main:
        body.append(l)

defs = {}
kind = {}
last = {}
d_re = re.compile(r'^\s*(%[\w.]+)\s*=\s*(.*)$')
u_re = re.compile(r'%[\w.]+')
for n, l in enumerate(body):
    m = d_re.match(l)
    rhs = l
    if m:
        name, rhs = m.group(1), m.group(2)
        defs[name] = n
        op = rhs.split()[0]
        if op == 'call':
            c = re.search(r'@dx\.op\.(\w+)', rhs)
            op = 'call ' + (c.group(1) if c else '?')
            k = re.search(r'call \S+ @dx\.op\.\w+(?:\.\w+)?\(i32 (\d+)', rhs)
            if k:
                op += '#' + k.group(1)
        kind[name] = op
    for u in u_re.findall(rhs):
        if u in defs and u != (m.group(1) if m else None):
            last[u] = n
    # a phi names values of other blocks: their uses count where the phi is
total = len(body)
spans = {v: last.get(v, defs[v]) - defs[v] for v in defs}
long = [v for v in defs if spans[v] > total * 0.5]
print(f'{path}: {total} lines, {len(defs)} values, {len(long)} live over half the program')
print('what defines those:')
for k, c in Counter(kind[v] for v in long).most_common(top):
    print(f'  {c:5}  {k}')
# values alive at each line (def..last use)
alive = [0] * (total + 1)
for v in defs:
    a, b = defs[v], last.get(v, defs[v])
    if b > a:
        alive[a] += 1
        alive[b] -= 1
run = 0
peak = (0, 0)
for n in range(total):
    run += alive[n]
    if run > peak[0]:
        peak = (run, n)
print(f'most values alive at once: {peak[0]} (line {peak[1]} of {total})')
live_at = [v for v in defs if defs[v] <= peak[1] < last.get(v, defs[v])]
print('what defines the values alive there:')
for k, c in Counter(kind[v] for v in live_at).most_common(top):
    print(f'  {c:5}  {k}')
