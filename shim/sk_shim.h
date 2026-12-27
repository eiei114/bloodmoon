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

// ---- host monitor and hand-over (launcher UI; in libskcore only) ----
// Text arguments are (pointer, length) pairs, not C strings, so every language can pass its own strings.
// Loads the key (empty path = ~/.config/sakusaku/key) and opens a socket. 0 = ok.
int sk_mon_open(const uint8_t *key_path, size_t key_path_len);
// Asks the host in slot 0..31 whether it is up. host_port is "host" or "host:port". Never waits for the answer.
void sk_mon_ping(int slot, const uint8_t *host_port, size_t host_port_len);
// Collects answers that arrived. One record per answer:
// slot u8 | busy u8 | display width u16 | display height u16 | name length u8 | 0 | name (64 bytes).
#define SK_MON_RECORD_SIZE 72
int sk_mon_poll(uint8_t *out, size_t cap_bytes);
void sk_sleep_ms(int ms);
// Replaces this process with another program. args holds argv, each entry ending in a NUL byte.
// Returns only on failure.
int sk_exec(const uint8_t *path, size_t path_len, const uint8_t *args, size_t len);

// ---- sender (macOS) ----
int sk_cap_start(int width, int height, int fps, int bitrate_kbps);
// Blocks up to timeout_ms for the next encoded frame (HEVC Annex B access unit).
// Returns its length, 0 on timeout, -1 if buf is too small, -2 if stopped.
int sk_cap_next(uint8_t *buf, size_t cap, int timeout_ms, uint64_t *capture_us, uint64_t *encoded_us, int *keyframe);
void sk_cap_request_idr(void);
void sk_cap_stop(void);

// ---- input events (both sides) ----
// One event is 12 bytes: kind u8 | a u8 | code u16 | x i32 | y i32 (little-endian).
#define SK_INPUT_EVENT_SIZE 12
#define SK_IN_KEY 1         // a = 1 down / 0 up, code = USB HID keyboard usage
#define SK_IN_MOVE 2        // x, y = pointer position, 0..65535 across the picture
#define SK_IN_BUTTON 3      // a = 1 left / 2 middle / 3 right, code = 1 down / 0 up, x, y = position
#define SK_IN_WHEEL 4       // x, y = scroll amount in pixels
#define SK_IN_RELEASE_ALL 5 // let go of every key and button (focus lost, stream ending)

// ---- sender (macOS), input and host facts ----
int sk_input_allowed(void); // 1 when this process may post input events
void sk_input_apply(const uint8_t *events, size_t count);
void sk_input_release_all(void);
int sk_display_size(int *width, int *height);
int sk_hostname(uint8_t *buf, size_t cap); // returns the length written
int sk_cap_running(void);

// ---- receiver (Linux) ----
int sk_win_open(int width, int height, const char *title);
int sk_dec_open(int use_vaapi);
// Decodes one access unit and shows it. 0 = shown, 1 = nothing to show yet,
// <0 = decode error (ask the sender for a keyframe).
int sk_decode_present(const uint8_t *data, size_t len, uint32_t *decode_us, uint32_t *present_us);
// Pumps window events. Bit 0 set = the user closed the window.
int sk_win_poll(void);
// Window with options. flags: bit 0 = start fullscreen.
int sk_win_open2(int width, int height, const char *title, int flags);
// Copies up to cap_events pending input events (12 bytes each) and returns how many.
// Events are gathered by sk_win_poll(). Ctrl+Alt+Shift+Q asks to quit (bit 0 of sk_win_poll),
// +X toggles fullscreen, +G toggles the keyboard grab.
int sk_input_take(uint8_t *buf, size_t cap_events);
// Two-thread viewer: the network thread decodes, the main thread waits for events and presents.
// sk_win_wait bits: 1 quit, 2 a decoded picture is waiting, 4 input events are waiting.
int sk_win_wait(int timeout_ms);
int sk_decode(const uint8_t *data, size_t len, uint32_t *decode_us);
int sk_present(uint32_t *present_us);
void sk_close(void);

#endif
