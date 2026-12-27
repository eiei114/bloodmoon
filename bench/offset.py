import subprocess, time, sys
p = subprocess.Popen(sys.argv[1:], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
best = None
for i in range(40):
    t1 = time.time(); p.stdin.write('x\n'); p.stdin.flush(); r = float(p.stdout.readline()); t2 = time.time()
    rtt = t2 - t1; off = r - (t1 + t2) / 2
    if best is None or rtt < best[0]: best = (rtt, off)
    time.sleep(0.05)
p.stdin.close()
print('%.5f %.5f' % (best[1], best[0]))
