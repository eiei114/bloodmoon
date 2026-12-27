# Wire protocol

What travels between `bloodmoon-send` (the Mac) and `bloodmoon-view` or the launcher (Linux). Version 1 is the base; versions 2 and 3 added datagram types and fields without changing what was there.

## Version 1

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

Hello plaintext: `"BM_HELLO" | now_us u64`. The viewer sends it every 500 ms. The sender streams
to the source address of the newest valid hello, refuses hellos whose clock is more than 5 s off or
whose counter does not increase, and stops sending 3 s after the last one.

No retransmission and no FEC: when a frame is incomplete the viewer drops it, asks for a keyframe
and skips frames until one arrives.

## Version 2 additions

More datagram types: 5 ping, 6 pong, 7 input.

Hello may carry what the viewer wants, after the 16 bytes above: `width u16 | height u16 | fps u16 |
kbps u32`. The sender captures nothing until a viewer says hello, starts capturing with those values,
and stops when the viewer says bye or goes silent for 3 s.

Ping (anyone holding the key, to the sender): `"BM_PING_" | now_us u64 | nonce u64`.
Pong (reply to the ping's address): `"BM_PONG_" | nonce u64 | display width u16 | display height u16 |
busy u8 (1 = a viewer is connected) | name length u8 | host name`. A ping never changes who the
sender streams to.

Input (viewer to sender): `first_seq u32 | count u8 | 3 zero | count events`. One event is 12 bytes:
`kind u8 | a u8 | code u16 | x i32 | y i32`.

| kind | meaning |
|---|---|
| 1 key | a = 1 down / 0 up, code = USB HID keyboard usage |
| 2 pointer move | x, y = position, 0..65535 across the picture |
| 3 button | a = 1 left / 2 middle / 3 right, code = 1 down / 0 up, x, y = position |
| 4 wheel | x, y = scroll in pixels |
| 5 release all | let go of every key and button (focus lost, stream ending) |

Events are numbered from 1 per viewer session. Every input datagram repeats the last 16 events,
and the last datagram is sent three times 8 ms apart, so a lost datagram loses nothing. The sender
applies an event only when its number is higher than the last one it applied, which also makes a
replayed datagram harmless. Input is accepted only from the session that is being streamed to.

## Version 3 additions

One more datagram type: 8 sound (sender to viewer).

Hello may carry one more byte after `kbps`: flags. Bit 0 = send the sound too, bit 1 = the viewer
decodes Opus, bit 2 = keep the sender's own speakers silent while the sound is being sent (only
together with bit 0). A sender that does not know the byte ignores it; a viewer that does not send
it gets no sound.

Sound: `seq u32 | frames u16 | channels u8 (2) | codec u8 | capture_us u64 | data`. `seq` counts sound
datagrams from 1 per capture. `capture_us` is the sender's wall clock for the first frame. The sound
is 48 kHz stereo.

| codec | data |
|---|---|
| 0 | the samples: signed 16-bit little-endian, left and right alternating, at most 256 frames |
| 1 | one Opus packet of `frames` frames (480 = 10 ms), sent only when the hello had bit 1 |

Silence is not sent (after 20 ms of it): after a pause, `seq` goes on but `capture_us` jumps, which is
how the viewer tells a pause from a datagram that came late or was lost. Lost sound is not repeated;
with Opus the decoder makes up to three lost packets up from the sound before them.
