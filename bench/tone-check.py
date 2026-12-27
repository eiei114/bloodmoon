# Checks that a tone played on the Mac arrives at its own pitch (a wrong sample rate would shift it).
#   tone-check.py make FILE.wav     writes two seconds of a quiet 1000 Hz tone, to play with afplay
#   tone-check.py FILE.raw LABEL    48 kHz stereo 16-bit samples: how strong 919, 1000 and 1088 Hz are
# (1088 and 919 Hz are where the tone lands when 44.1 kHz and 48 kHz are mixed up.)
import array, math, struct, sys

if sys.argv[1] == 'make':
    rate, seconds = 48000, 2.0
    n = int(rate * seconds)
    fade = lambda i: min(1.0, i / 2400, (n - i) / 2400)
    data = b''.join(struct.pack('<hh', *(2 * [int(2600 * fade(i) * math.sin(2 * math.pi * 1000 * i / rate))])) for i in range(n))
    with open(sys.argv[2], 'wb') as f:
        f.write(b'RIFF' + struct.pack('<I', 36 + len(data)) + b'WAVEfmt ' + struct.pack('<IHHIIHH', 16, 1, 2, rate, rate * 4, 4, 16) + b'data' + struct.pack('<I', len(data)) + data)
    sys.exit()

a = array.array('h')
d = open(sys.argv[1], 'rb').read()
a.frombytes(d[:len(d) // 4 * 4])
left = a[0::2]
window = 24000  # half a second

def power(samples, hz):
    # Goertzel: the strength of one frequency.
    w = 2 * math.cos(2 * math.pi * hz / 48000)
    s1 = s2 = 0.0
    for x in samples:
        s1, s2 = x + w * s1 - s2, s1
    return math.sqrt(max(0.0, s1 * s1 + s2 * s2 - w * s1 * s2)) / len(samples) * 2

best = {}
for start in range(0, max(1, len(left) - window), window // 2):
    part = left[start:start + window]
    for hz in (919, 1000, 1088):
        best[hz] = max(best.get(hz, 0.0), power(part, hz))
print('%s: %.1f s, strongest half second at 919 Hz %.0f, 1000 Hz %.0f, 1088 Hz %.0f' % (sys.argv[2], len(left) / 48000, best[919], best[1000], best[1088]))
