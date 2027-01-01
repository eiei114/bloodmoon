# Native and unsafe code

bloodmoon is mostly glue between operating system libraries, so a good part of it runs outside what the Blood compiler checks. [`blood-scanner`](https://github.com/hashgraph-online/blood-scanner) reports this as `UNSAFE_CODE`, `FFI_SELF` and `FFI_DEP`. Those findings are correct. This page says what they cover and why they stay.

## Unsafe code

`std.Unsafe` is used in the sender and the viewer. The launcher has none of its own.

Addresses become pointers in two groups of one-line helpers: `rd8` to `wr64` in [send-blood/sys.blood](../send-blood/sys.blood), and `rd_i32` to `wr_u64` in [view-blood/glue.blood](../view-blood/glue.blood). The other places the scanner lists are functions that say `needs { std.Unsafe }` because they call these helpers, directly or further down, and the `provide` blocks in `main` and the callbacks. Those blocks also cover the C functions called through their address (`objc_msgSend`, and EGL's extension functions).

| Where | What is read or written | Why not safe Blood |
|---|---|---|
| Sender, callbacks (`capture.blood`, `sound.blood`) | The stream block, one allocation with fixed offsets | ScreenCaptureKit, VideoToolbox and Core Audio call back on threads Blood did not start, and hand over only an address |
| Sender, setup | Arguments and results of Apple's C and Objective-C calls: `CMTime`, completion blocks, `sockaddr_in` | The APIs take pointers to C structs |
| Sender, datagrams (`send.blood`, `input.blood`) | The receive, plaintext and send buffers | The same buffers go to the socket, the cipher and the encoder's thread without a copy |
| Viewer, decode and draw (`glue.blood`) | Fields of FFmpeg's context, packet, frame and DRM descriptor | FFmpeg has no accessor for them. `tools/gen-ffi.c` takes the offsets from the installed headers at build time |

The sender checks the length of every datagram first, then reads the direction byte of its header, and uses nothing else of it until the datagram was authenticated with the key.

The helpers could move into C, and the finding would go away. The same memory would be accessed in the same way, only where neither the compiler nor the scanner looks, so they stay in Blood.

## Native code

| Package | What it links | What for |
|---|---|---|
| `send-blood` | Apple's frameworks, libopus, the C core | Screen and sound capture, HEVC encoding, input, sound encoding |
| `view-blood` | SDL3, FFmpeg, EGL, OpenGL ES, Wayland, libopus, the C core | Window, input, decoding, drawing, sound |
| `ui-blood` | The C core | Asking a host whether it is up, and starting the viewer in the launcher's place |

The C core is [shim/bm_common.c](../shim/bm_common.c), [shim/bm_monitor.c](../shim/bm_monitor.c) and the vendored [Monocypher](../shim/vendor/monocypher): encryption, clocks, the host probe and the process hand-over.

`ui-blood` also grants `allow_ffi` to one dependency, `ui`. It is Blood's own interface package from the Blood repository, and it draws through native libraries.

## Toolchain

All three packages and `mise.toml` name Blood 0.0.23. The launcher is built inside a Blood checkout, where only the workspace may name a toolchain, so `tools/build-ui-blood.sh` leaves that line out of the copy.
