# The rewrite relay

Each part of bloodmoon was written several times, in Rust and in [Blood](https://github.com/anomalyco/blood) in turns. Every version was written by reading the one before it, then both were measured against each other in alternating runs, and what the new version did better was carried back. The question at the start was which language makes a faster streamer. The answer was neither; the relay turned out to be useful for another reason.

At the time the project was called sakusaku-stream and its programs `sk-send`, `sk-view` and `sakusaku`. The history uses those names. The last commit that holds the Rust versions is tagged [`with-rust`](../../../tree/with-rust) (`core/` is the sender and the viewer, `ui-gpui/` the launcher).

## The sender

| Round | Version | What came in |
|---|---|---|
| 0 | C and Objective-C glue under Rust | The start. Encoded frames went into a queue that a second thread polled every 10 ms. The process woke up every 20 ms even with no viewer. |
| 1 | Rust | Objective-C classes and blocks built directly from Rust. A frame is split, encrypted and sent on the encoder's own thread. Without a viewer the process sleeps on its socket. |
| 2 | Blood | Everything a callback touches moved into one block of memory, and the lock went away. Blood's checked arithmetic trapped on a subtraction that could go negative (a start time taken after "now"). |
| 3 | Rust | The shape of round 2 brought back: the viewer's address as one word without a lock, the parts of a datagram that do not change written once per frame, statistics as counters that only grow, the subtraction fixed. |

| | Wake-ups while waiting | Memory, waiting / streaming | CPU while streaming | Encoded to sent |
|---|---|---|---|---|
| Round 0 (C) | 8 to 15 a second | 2.5 / 7.7 to 8.7 MB | 3.4 to 8.0 % | 0.57 to 0.74 ms |
| Round 1 (Rust) | none | 2.3 / 7.6 MB | 4.0 to 6.4 % | 0.52 to 0.63 ms |
| Round 2 (Blood) | none | 2.3 to 2.4 / 7.6 to 7.7 MB | 3.9 to 6.0 % | 0.49 to 0.54 ms |
| Round 3 (Rust) | none | 2.3 to 2.4 / 7.6 to 7.7 MB | 5.3 to 8.8 % | 0.53 to 0.86 ms |

Delay and CPU did not change; the spread is the state of the Mac at the moment, not the version (rounds measured in the same minute were high together or low together). The one thing that changed was the waking while idle. Rust 456 KB and 819 lines, Blood 260 KB and 936 lines.

## The stream window

| Round | Version | What came in |
|---|---|---|
| 0 | C glue under Rust | The start. Every decoded picture was read back into main memory and uploaded again for drawing. |
| 1 | Rust | The VAAPI surface goes to OpenGL as dmabufs. Constants from the SDL and FFmpeg headers are printed by a small C program at build time. |
| 2 | Blood | No network thread any more: one thread waits for the socket and the window together, so a decoded picture reaches the screen without a hand-over. |
| 3 | Rust | The one-thread shape of round 2 brought back. |

| | CPU | Memory | Decode | Decoded to shown |
|---|---|---|---|---|
| Round 0 (C) | 10.8 % | 61 MB | 1.65 ms | (drawing alone 0.45 ms) |
| Round 1 (Rust, two threads) | 5.4 to 5.6 % | 43 to 44 MB | 0.92 ms | 0.45 ms |
| Round 2 (Blood, one thread) | 5.2 to 5.6 % | 43 MB | 0.89 ms | 0.29 ms |
| Round 3 (Rust, one thread) | 5.2 to 5.5 % | 42 to 44 MB | 0.89 ms | 0.29 ms |

The gain of round 1 is the way the picture is handed over, not the language: the Rust version with the copy switched back on measured 11.3 %, 61 MB and 1.70 ms, level with C. Rust 553 KB and 682 lines, Blood 523 KB and 977 lines. Rebuilding after a one-line change took 3.2 s in Rust and 0.4 s in Blood.

## The launcher

| Round | Version | What came in |
|---|---|---|
| 1 | Blood with pkg/ui | The first version. State changes, networking and file writes were mixed in one function. |
| 2 | Rust with gpui | The rules moved into a model without windows that returns what to do as effects, with six tests. Fixed on the way: every computer flashed Offline at each refresh, Enter and Escape in dialogs, going back to the list after a removal. |
| 3 | Blood with pkg/ui | The structure and the six tests of round 2 brought back. The idle wait went from 16 ms to 500 ms. |

| | Blood (round 3) | Rust with gpui (round 2) |
|---|---|---|
| CPU, open and idle | 0.0 % (round 1: 0.2 %) | 0.0 % |
| Memory | 35 MB | 40 MB |
| Threads | 7 | 24 |
| Start to window | 0.28 s | 0.34 s |
| Executable | 1.5 MB | 23.5 MB |
| Full build | a few seconds | 2 min 29 s |
| One-line change to tests done | 2.3 s | 0.9 s |
| Lines without tests | 567 | 573 |

## Sound, and the end of the relay

Sound was written in Rust first (ScreenCaptureKit, then the Core Audio tap and Opus) and ported to Blood afterwards. With both pairs complete, they were measured once more against each other ([measurements.md](measurements.md#rust-against-blood)): no difference outside the spread. The Blood versions became the ones in use and the Rust versions were removed from the tree.

## What the ports found

- **A subtraction that could go negative** in the Rust sender, trapped by Blood's checked arithmetic on the first run of the port.
- **A lock and a second thread that were not needed** in the sender, and **a network thread that was not needed** in the viewer. Both went away when the code had to be laid out again.
- **A screen full of Offline at every refresh** and missing keys in dialogs in the first launcher, found when its rules had to be written down as a model.
- **A use after free in the Blood sender.** The descriptor of a completion block was freed as soon as the block had run, while the copy ScreenCaptureKit keeps still pointed to it. It had been there since round 2 and crashed for the first time when the sound was ported and more memory was being allocated. The Rust version had the descriptor as a static.

One thing that needed a trick: `opus_encoder_ctl` takes its value as a variable argument, and on arm64 macOS those travel on the stack. Blood has no variadic calls, so the declaration fills the six remaining argument registers with unused parameters and the value lands on the stack. The sender reads the setting back to make sure.

## What I take from it

- The two languages measured the same, every time. What made the streamer lighter was design: handing the picture over without a copy, one thread instead of two, sleeping on the socket instead of polling.
- Rewriting in the other language is a review that cannot skim. Each port had to understand every line of the version before it, and each one found something.
- Blood builds much faster and gives smaller executables; Rust gave the quicker test loop for the launcher's rules.
