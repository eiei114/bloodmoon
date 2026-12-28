#!/usr/bin/env python3
"""Turns the moon's height map into a tangent-space normal map (green up), for promo/render.sh.

    normal_map.py height.raw normal.raw

height.raw is 4096x2048 unsigned 16-bit little endian, half a metre a count, east to the right and
north up (NASA's ldem_16_uint, scaled down). normal.raw is the same size in 8-bit RGB. The slopes are
made six times as steep as they are: at this size the real moon is nearly smooth.
"""
import array, math, sys

W, H = 4096, 2048
STEEPER = 6.0
METRES_PER_COUNT = 0.5
METRES_PER_TEXEL = 2 * math.pi * 1737400.0 / W   # at the equator


def main():
    src, dst = sys.argv[1], sys.argv[2]
    h = array.array("H")
    h.frombytes(open(src, "rb").read())
    assert len(h) == W * H, "expected %d by %d 16-bit samples" % (W, H)
    out = bytearray(W * H * 3)
    sqrt = math.sqrt
    for y in range(H):
        # A texel covers less ground toward the poles, so the same step in height is a steeper slope there.
        across = max(math.cos((0.5 - (y + 0.5) / H) * math.pi), 0.02)
        kx = STEEPER * METRES_PER_COUNT / (2 * METRES_PER_TEXEL * across)
        ky = STEEPER * METRES_PER_COUNT / (2 * METRES_PER_TEXEL)
        above, below, row = max(y - 1, 0) * W, min(y + 1, H - 1) * W, y * W
        o = row * 3
        for x in range(W):
            dx = (h[row + (x + 1 if x < W - 1 else 0)] - h[row + (x - 1 if x > 0 else W - 1)]) * kx
            dy = (h[above + x] - h[below + x]) * ky
            inv = 1.0 / sqrt(dx * dx + dy * dy + 1.0)
            out[o] = int((-dx * inv * 0.5 + 0.5) * 255.0 + 0.5)
            out[o + 1] = int((-dy * inv * 0.5 + 0.5) * 255.0 + 0.5)
            out[o + 2] = int((inv * 0.5 + 0.5) * 255.0 + 0.5)
            o += 3
    open(dst, "wb").write(out)


if __name__ == "__main__":
    main()
