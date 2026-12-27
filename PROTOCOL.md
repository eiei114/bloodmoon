# Wire protocol (v1)

One UDP port. The viewer (Linux) speaks first, so no inbound firewall rule is needed on its side.
Every datagram is `header(16) | ciphertext | tag(16)`, sealed with XChaCha20-Poly1305 under a
32-byte pre-shared key. The header is the associated data and, zero-padded to 24 bytes, the nonce.

Header, little-endian:

| bytes | field |
|---|---|
| 0 | type: 1 video, 2 hello, 3 keyframe request, 4 bye |
| 1 | direction: 0 sender to viewer, 1 viewer to sender |
| 2..4 | zero |
| 4..8 | session id (random per process start) |
| 8..16 | counter (starts at 1, +1 per datagram, never reused in a session) |

Video plaintext: `frame_id u32 | pkt_idx u16 | pkt_cnt u16 | flags u8 (bit 0 = keyframe) | 3 zero |
capture_us u64 | send_us u64 | payload`. Payload is a slice of one HEVC Annex B access unit; every
packet but the last carries exactly 1100 bytes.

Hello plaintext: `"SAKUSAKU" | now_us u64`. The viewer sends it every 500 ms. The sender streams
to the source address of the newest valid hello, refuses hellos whose clock is more than 5 s off or
whose counter does not increase, and stops sending 3 s after the last one.

No retransmission and no FEC: when a frame is incomplete the viewer drops it, asks for a keyframe
and skips frames until one arrives.
