# Sanity figures for a recording of 48 kHz stereo 16-bit samples: usage audio-check.py FILE LABEL
import array, math, sys
a = array.array('h'); d = open(sys.argv[1], 'rb').read(); a.frombytes(d[:len(d)//4*4])
L = a[0::2]; R = a[1::2]; n = len(L)
# keep the loud part only
idx = [i for i in range(n) if abs(L[i]) > 300 or abs(R[i]) > 300]
if len(idx) < 1000: print(sys.argv[2], 'frames', n, 'almost silent'); sys.exit()
l = [L[i] for i in idx]; r = [R[i] for i in idx]
ml = sum(l)/len(l); mr = sum(r)/len(r)
cov = sum((x-ml)*(y-mr) for x, y in zip(l, r)); vl = sum((x-ml)**2 for x in l); vr = sum((y-mr)**2 for y in r)
zc = sum(1 for i in range(1, n) if (L[i-1] < 0) != (L[i] < 0) and (abs(L[i]) > 300 or abs(L[i-1]) > 300))
loud = len(idx) / 48000.0
print('%s: %d frames, loud for %.1f s, peak %d, left/right correlation %.3f, zero crossings per loud second %.0f' % (sys.argv[2], n, loud, max(abs(x) for x in l), cov / math.sqrt(vl*vr + 1e-9), zc / loud))
