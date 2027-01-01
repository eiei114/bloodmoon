# Architecture

```
            Mac: bloodmoon-send                                  Linux: bloodmoon-view

picture     ScreenCaptureKit -> VideoToolbox (HEVC) -> split      reassemble -> VAAPI decode -> dmabuf -> OpenGL
sound       Core Audio tap (10 ms) -> Opus                        Opus decode -> queue -> SDL -> PipeWire
input       CGEvent  <-  apply the events not seen yet            window events, the last 16 in every datagram

                 every datagram: XChaCha20-Poly1305 under the shared key, one UDP port (47810)
```

The launcher (`bloodmoon`) asks the Macs it knows whether they are there, and replaces itself with the viewer when a stream starts.

## The path of a picture

Times are for 1280x832 at 60 fps on my machines.

| Stage | Where | Time |
|---|---|---|
| The display shows a picture, ScreenCaptureKit delivers it | Mac, capture queue | 0.2 to 0.5 ms |
| HEVC encode | Mac, the hardware encoder | 5.5 to 6.5 ms |
| Split into datagrams of 1100 bytes, encrypt, send | Mac, the encoder's own thread | 0.5 ms |
| Network | Wi-Fi, same LAN | about 3 ms |
| Reassemble, decode | Linux, the viewer's one thread | 0.8 to 0.9 ms |
| Hand to OpenGL and swap | Linux | 0.3 ms |
| Wait for the compositor and the display's refresh | Linux | 20 ms windowed, 10 ms fullscreen with the rule |

The encode time belongs to the hardware and depends on the resolution: 3.4 ms at 320x208, 4.1 ms at 640x416, 6.5 ms at 1280x832, 7.8 ms at 3024x1964. Encoder settings, the calling thread, the process priority and the pixel format did not move it.

### The sender

- **One thread sleeps on the socket**, for ever while no viewer is connected, and handles hello, keyframe requests, bye, ping and input. Capture runs exactly while a viewer wants it; without one the process uses no CPU.
- **A frame never changes threads after it is encoded.** The encoder's callback splits it, encrypts it and sends it on the spot. An earlier version put frames in a queue for a second thread that polled every 10 ms.
- **Callbacks touch one block of plain memory.** They run on threads the program did not start (ScreenCaptureKit's queue, VideoToolbox's thread, Core Audio's thread), so everything they need lies at fixed offsets in one block: no locks, no allocation per frame.
- **The encoder runs on a timeline eight times faster than the stream** (standard rate control). It paces itself to that timeline: encode time was 8.0 ms at 2x, 6.8 ms at 4x and 6.0 ms at 8x. The bitrate is scaled to land on the requested one.
- **The capture interval is 0.9 of the frame interval.** At exactly 1/fps the window server holds back two or three pictures a second (57.8 instead of 60 fps), and each of those arrives one refresh late.
- **Keyframes only on request.** When a frame is incomplete, the viewer drops it and asks for a keyframe. If the screen is still, the sender encodes the newest picture again as one.

### The viewer

- **One thread** sleeps until the socket or the window has something. A decoded picture goes to the screen without a hand-over between threads (0.29 ms from decoded to shown, against 0.45 ms with a network thread).
- **The picture is never copied through main memory.** The VAAPI surface goes to OpenGL as two dmabufs (luma, chroma) and a shader converts the colours. Against reading each picture back and uploading it: 5.3 % instead of 10.8 % CPU, 43 MB instead of 61 MB.
- **Only the newest picture is shown.** One that is still waiting when the next arrives is skipped.
- **The stream pauses while the window is not focused.** On focus loss the viewer sends the release-all input, then bye, clears its frame and sound state and stops sending hello and input; the sender stops capture and sound on the bye. On focus gain the viewer starts over with a hello, and the sender starts capture and requests a keyframe; input numbering continues from where it left off.
- **Input goes out at once**, and the last datagram twice more 8 ms apart. Every input datagram carries the last 16 events, numbered, so a lost datagram loses nothing and a repeated one does nothing.

## The path of a sound

| Stage | Time |
|---|---|
| The tap delivers 10 ms of what the system plays | about 31 ms after the first of those samples was played (21 ms of it whatever the block length; measured with a Bluetooth output) |
| Opus encode (128 kbit/s, 10 ms frames, the low-delay mode) and send | 0.3 to 0.4 ms, plus 2.5 ms of look-ahead |
| Network | about 3 ms |
| The viewer's queue | 15 to 24 ms |
| Output (PipeWire runs at 256 frames for this stream) | 5 ms |

- **A tap instead of ScreenCaptureKit's sound.** ScreenCaptureKit hands the sound over 20 ms at a time and about 34 ms late; the tap is read like a sound card. The screen recording permission covers it.
- **Silence is not sent.** While nothing plays there are no sound datagrams at all. The first 20 ms of a silence still go out, so that the encoder can finish what it holds.
- **The queue on the viewer is all delay, so it is kept small and adapts.** It starts at 15 ms. A datagram that arrives when the queue has run dry raises it by 5 ms (up to 80 ms); after a while without that, it comes down again (a minute at first, twice as long after every late datagram). What the queue holds beyond it is cut away, and up to three lost packets are made up by the Opus decoder.
- **Muting the Mac itself** uses the tap's own behaviour: what is captured is not played while the tap is being read, so the sound returns when the stream ends, whatever the reason.

## The launcher

- The rules (state, messages, effects) are in [model.blood](../ui-blood/model.blood), free of windows and sockets, with six tests. [app.blood](../ui-blood/app.blood) draws and carries out the effects.
- **The launcher is not in memory while a stream runs.** It replaces its own process with the viewer (`exec`), and the viewer does the same in the other direction when it ends.
- **Nothing runs in the background.** Hosts are asked when the launcher opens, when the page changes and on Refresh.

## What the key protects

- One 32-byte key, the same file on both machines. Every datagram is sealed with XChaCha20-Poly1305; its 16-byte header (type, direction, session, counter) is the associated data and the nonce.
- The sender streams to the address of the newest valid hello. It refuses a hello whose clock is more than 5 seconds off or whose counter does not increase, and it takes input only from the session it streams to.
- A replayed input datagram does nothing: events are numbered and applied once.
- **Whoever has the key can see and control the Mac.** There are no per-device keys, no pairing, no forward secrecy and no user list. Treat the key file like a password, and keep the port off the open internet (a LAN or Tailscale).

The datagrams themselves are in [protocol.md](protocol.md). What is native or unsafe, and why, is in [native-code.md](native-code.md).

## Where things are

| | |
|---|---|
| [send-blood/send.blood](../send-blood/send.blood) | The sender's control thread, the service mode |
| [send-blood/capture.blood](../send-blood/capture.blood) | Capture, encode, the video send path |
| [send-blood/sound.blood](../send-blood/sound.blood) | The tap, Opus, the sound send path |
| [send-blood/input.blood](../send-blood/input.blood) | Keyboard and mouse injection |
| [send-blood/sys.blood](../send-blood/sys.blood) | Every call that leaves Blood on the Mac |
| [view-blood/view.blood](../view-blood/view.blood) | The viewer's loop, frame reassembly |
| [view-blood/glue.blood](../view-blood/glue.blood) | Window, input capture, decode, drawing |
| [view-blood/sound.blood](../view-blood/sound.blood) | The sound queue, Opus decode |
| [view-blood/proto.blood](../view-blood/proto.blood) | Framing, the key, command-line helpers |
| [ui-blood/](../ui-blood) | The launcher |
| [shim/bm_common.c](../shim/bm_common.c), [shim/bm_monitor.c](../shim/bm_monitor.c) | Encryption and clocks; the host probe and the process hand-over |
| [shim/mac/](../shim/mac), [shim/linux/](../shim/linux) | The first C glue, kept for the measuring tool `make capdump` |
| [bench/](../bench), [tools/](../tools) | Measuring scripts; build and install scripts |
