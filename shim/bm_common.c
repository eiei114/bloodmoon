#include "bm_shim.h"
#include "vendor/monocypher/monocypher.h"
#include <string.h>
#include <time.h>
#include <stdio.h>

void bm_seal(const uint8_t *key32, const uint8_t *hdr16, const uint8_t *plain, size_t n, uint8_t *out) {
    uint8_t nonce[24] = {0};
    memcpy(nonce, hdr16, 16);
    crypto_aead_lock(out, out + n, key32, nonce, hdr16, 16, plain, n);
}

int bm_open(const uint8_t *key32, const uint8_t *hdr16, const uint8_t *in, size_t n, uint8_t *out) {
    if (n < 16) return -1;
    uint8_t nonce[24] = {0};
    memcpy(nonce, hdr16, 16);
    return crypto_aead_unlock(out, in + (n - 16), key32, nonce, hdr16, 16, in, n - 16);
}

uint64_t bm_now_us(void) {
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    return (uint64_t)ts.tv_sec * 1000000ull + (uint64_t)ts.tv_nsec / 1000ull;
}

uint64_t bm_mono_us(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000ull + (uint64_t)ts.tv_nsec / 1000ull;
}

int bm_random(uint8_t *buf, size_t n) {
    FILE *f = fopen("/dev/urandom", "rb");
    if (!f) return -1;
    size_t got = fread(buf, 1, n, f);
    fclose(f);
    return got == n ? 0 : -1;
}
