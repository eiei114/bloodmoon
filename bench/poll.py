#!/usr/bin/env python3
# temp latency-test poller: samples the centre pixel of the Moonlight stream window once per displayed frame
import subprocess, time, json, sys, os
dur = float(sys.argv[1]) if len(sys.argv) > 1 else 20
want = sys.argv[2] if len(sys.argv) > 2 else 'oonlight'
uid = os.getuid(); rt = '/run/user/%d' % uid
os.environ['XDG_RUNTIME_DIR'] = rt
os.environ['WAYLAND_DISPLAY'] = sorted(f for f in os.listdir(rt) if f.startswith('wayland-') and f[8:].isdigit())[0]
hs = sorted(os.listdir(rt + '/hypr'), key=lambda d: os.path.getmtime(rt + '/hypr/' + d))[-1]
os.environ['HYPRLAND_INSTANCE_SIGNATURE'] = hs
cl = json.loads(subprocess.run(['hyprctl', 'clients', '-j'], capture_output=True, text=True).stdout)
ml = [c for c in cl if want in (c.get('class') or '')]
if not ml: print(json.dumps({'error': 'no window matching ' + want})); sys.exit(0)
c = max(ml, key=lambda c: c.get('focusHistoryID', 0) * -1)
x = c['at'][0] + c['size'][0] // 2; y = c['at'][1] + c['size'][1] // 2
geo = '%d,%d 2x2' % (x, y)
samples = []; t0 = time.time()
while time.time() - t0 < dur:
    d = subprocess.run(['grim', '-g', geo, '-t', 'ppm', '-'], capture_output=True).stdout
    t = time.time()
    px = d[-3:]
    samples.append((t, sum(px) / 3.0))
trans = []; prev = None; pt = None
for t, b in samples:
    s = 1 if b > 128 else 0
    if prev is not None and s != prev: trans.append([round((t + pt) / 2, 4), s, round((t - pt) * 1000, 1)])
    prev = s; pt = t
bs = [b for _, b in samples]
print(json.dumps({'win': [c.get('title'), c['at'], c['size'], c.get('fullscreen'), c.get('floating')], 'n': len(samples), 'period_ms': round(1000 * dur / max(1, len(samples)), 2), 'bmin': min(bs), 'bmax': max(bs), 'trans': trans}))
