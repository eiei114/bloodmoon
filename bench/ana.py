# usage: ana.py <name> <offset_seconds>   (offset = viewer clock - sender clock)
import json, sys, statistics as st
name = sys.argv[1]; off = float(sys.argv[2]); d = sys.argv[3] if len(sys.argv) > 3 else '/tmp/sk-bench'
flips = [(float(a) + off, int(b)) for a, b in (l.split() for l in open('%s/flip-%s.log' % (d, name)) if l.strip())]
raw = open('%s/poll-%s.txt' % (d, name)).read().strip().splitlines()
js = [l for l in raw if l.startswith('{')]
if not js: print(name, 'no poll output'); sys.exit(0)
pj = json.loads(js[0])
if 'error' in pj: print(name, pj); sys.exit(0)
tr = pj['trans']; lat = []
for T, s in flips:
    c = [t for t, ss, gap in tr if ss == s and gap < 60 and T - 0.02 <= t < T + 0.125]
    if c: lat.append((c[0] - T) * 1000)
lat.sort()
if lat:
    q = lambda p: lat[min(len(lat) - 1, int(p * len(lat)))]
    print('%-12s n=%d mean=%.1f median=%.1f p10=%.1f p90=%.1f | poll=%.1fms b=%d..%d win=%s' % (name, len(lat), st.mean(lat), st.median(lat), q(0.1), q(0.9), pj['period_ms'], pj['bmin'], pj['bmax'], pj['win'][1:3]))
else: print(name, 'no matches', pj['n'], pj['bmin'], pj['bmax'], len(tr), len(flips), pj['win'])
