// sakusaku-stream platform shim: the only C/Obj-C in the project.
// Every language version (rust-v1, blood, rust-v2) links this same code, so
// differences between versions come from the pipeline code, not from OS glue.
#ifndef SK_SHIM_H
#define SK_SHIM_H
#include <stddef.h>
#include <stdint.h>

// ---- common (both sides) ----
// XChaCha20-Poly1305. hdr is the 16-byte datagram header: it is the associated
// data and (zero-padded to 24 bytes) the nonce. out must hold n + 16 bytes.
void sk_seal(const uint8_t *key32, const uint8_t *hdr16, const uint8_t *plain, size_t n, uint8_t *out);
// n includes the 16-byte tag. out must hold n - 16 bytes. 0 = ok, -1 = forged.
int sk_open(const uint8_t *key32, const uint8_t *hdr16, const uint8_t *in, size_t n, uint8_t *out);
uint64_t sk_now_us(void);  // wall clock, microseconds
uint64_t sk_mono_us(void); // monotonic, microseconds
int sk_random(uint8_t *buf, size_t n);

// ---- sender (macOS) ----
int sk_cap_start(int width, int height, int fps, int bitrate_kbps);
// Blocks up to timeout_ms for the next encoded frame (HEVC Annex B access unit).
// Returns its length, 0 on timeout, -1 if buf is too small, -2 if stopped.
int sk_cap_next(uint8_t *buf, size_t cap, int timeout_ms, uint64_t *capture_us, uint64_t *encoded_us, int *keyframe);
void sk_cap_request_idr(void);
void sk_cap_stop(void);

// ---- receiver (Linux) ----
int sk_win_open(int width, int height, const char *title);
int sk_dec_open(int use_vaapi);
// Decodes one access unit and shows it. 0 = shown, 1 = nothing to show yet,
// <0 = decode error (ask the sender for a keyframe).
int sk_decode_present(const uint8_t *data, size_t len, uint32_t *decode_us, uint32_t *present_us);
// Pumps window events. Bit 0 set = the user closed the window.
int sk_win_poll(void);
void sk_close(void);

#endif
