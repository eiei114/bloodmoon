// Sanity tool: capture + encode for a few seconds, write the raw HEVC stream, print timings.
#include <stdio.h>
#include <stdlib.h>
#include "../shim/sk_shim.h"

int main(int argc, char **argv) {
    const char *path = argc > 1 ? argv[1] : "/tmp/sk-capdump.h265";
    int secs = argc > 2 ? atoi(argv[2]) : 4;
    int w = getenv("SK_W") ? atoi(getenv("SK_W")) : 1280, h = getenv("SK_H") ? atoi(getenv("SK_H")) : 832, fps = getenv("SK_FPS") ? atoi(getenv("SK_FPS")) : 60;
    if (sk_cap_start(w, h, fps, 10000) != 0) return 1;
    FILE *f = fopen(path, "wb");
    static uint8_t buf[4 << 20];
    uint64_t t0 = sk_mono_us(), cap = 0, enc = 0, sum = 0, max = 0, bytes = 0;
    int key = 0, frames = 0, keys = 0;
    while (sk_mono_us() - t0 < (uint64_t)secs * 1000000ull) {
        if (frames == 30) sk_cap_request_idr();
        int n = sk_cap_next(buf, sizeof buf, 200, &cap, &enc, &key);
        if (n < 0) break;
        if (n == 0) continue;
        fwrite(buf, 1, (size_t)n, f);
        if (sk_mono_us() - t0 < (uint64_t)secs * 500000ull) continue; // report the steady second half only
        uint64_t d = enc - cap;
        sum += d; if (d > max) max = d;
        bytes += (uint64_t)n; frames++; keys += key;
    }
    fclose(f);
    sk_cap_stop();
    printf("frames=%d keyframes=%d bytes=%llu display->encoded avg=%.2fms max=%.2fms\n", frames, keys,
           (unsigned long long)bytes, frames ? sum / 1000.0 / frames : 0.0, max / 1000.0);
    return 0;
}
