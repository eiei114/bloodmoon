# Measurements

Everything here was measured on two machines, on 2026-12-27 and 28:

- the sender: a MacBook Pro (Apple silicon, 3024x1964 display, macOS 26)
- the viewer: a Linux laptop (Intel Core i7-1068NG7, 2560x1600 at 60 Hz, Arch Linux with Hyprland)
- Wi-Fi, both on the same LAN, 1280x832 at 60 fps and 10 Mbit/s unless said otherwise

CPU is the share of one core. Memory on Linux is PSS. Numbers from another setup will differ; the comparisons are what carries over.

## Against Moonlight, on the Linux side

| | CPU | Memory |
|---|---|---|
| Moonlight, open and idle | 0.3 % | 91 MB |
| bloodmoon launcher, open and idle | 0.0 % | 35 MB |
| Moonlight, streaming | 7.4 % | 106 MB |
| bloodmoon-view, streaming with sound | 3.3 to 5.1 % | 45 to 46 MB |

The time until a change on the Mac shows on the Linux screen is the same as with Moonlight + Sunshine within the spread of the measurement (5 ms), windowed against windowed. bloodmoon is not faster.

## The sender on the Mac

| | CPU | Memory |
|---|---|---|
| Waiting for a viewer | 0 %, no wake-ups | 9 MB |
| Streaming a quiet screen | about 5 % | |
| Streaming while the Mac is in use, with sound | 8 to 13 % | |

The sound costs about 3 % of that while something plays, and nothing while the Mac is silent.

## Where the time goes

| Stage | Time |
|---|---|
| Display to capture | 0.2 to 0.5 ms |
| Encode | 5.5 to 6.5 ms |
| Split, encrypt, send | 0.5 ms |
| Network | about 3 ms |
| Decode | 0.8 to 0.9 ms |
| Draw and swap | 0.3 ms |
| Compositor and display refresh | 19.8 ms windowed, 9.9 ms fullscreen with the Hyprland rule |

With the clock difference between the two machines measured and taken out, a picture was on its way to the compositor 12.6 ms after the Mac's display showed it, and a sound arrived 34 ms after it was played.

Encode time by resolution: 3.4 ms at 320x208, 4.1 ms at 640x416, 6.5 ms at 1280x832, 7.8 ms at 3024x1964.

## From the viewer's swap to the screen

Asked from the compositor with Wayland's presentation-time protocol, about 800 pictures per line, with the moment of each swap spread at random over the refresh interval. (The probe was part of the Rust viewer; it is at the `with-rust` tag.)

| | average | |
|---|---|---|
| Windowed | 19.8 ms | moves between 10 and 30 ms as the two displays drift against each other |
| Fullscreen | 24.7 ms | 13 % of the pictures were replaced before they were shown |
| Fullscreen, `render:direct_scanout` | 14.6 ms | |
| Fullscreen, `general:allow_tearing` and an `immediate` window rule | 9.9 ms | every picture still went out on a refresh |

On a 60 Hz panel the wait for the refresh alone averages 8.3 ms.

120 fps against 60 fps, both fullscreen, three pairs: 120 fps was 1.7 to 9.2 ms faster (about 5 ms on average; in theory 4.2 ms, because the Mac no longer skips every other refresh). CPU went from 5.4 % to about 10 % on the sender and from 4.9 % to 8.1 % on the viewer.

## Sound

Three ways of getting the sound across, measured on the same day (the Mac's output was a Bluetooth headset):

| | ScreenCaptureKit, plain samples | Core Audio tap, plain samples | Core Audio tap, Opus |
|---|---|---|---|
| Length of a block | 20 ms | 10 ms | 10 ms |
| Age of a block's first sample when it arrives (clock difference included) | 63.6 ms | 38.1 ms | 37.5 ms |
| Datagrams | 200 a second, 1.6 Mbit/s | 200 a second, 1.6 Mbit/s | 100 a second, 0.17 Mbit/s |
| Viewer's queue when a datagram arrives | 21 to 34 ms | 10 to 14 ms | 17 to 24 ms with the default cushion of 15 ms |
| Extra CPU on the sender | 3 to 6 % | 2.2 to 3.2 % | 3.0 to 3.2 % |
| Extra CPU on the viewer | 0.4 to 1.9 % | 0.4 to 0.9 % | 0.8 % |

- The whole delay of the sound is an estimated 55 to 65 ms with the tap and Opus (80 to 95 ms with ScreenCaptureKit), 25 to 40 ms behind the picture.
- The tap hands over a block about 31 ms after its first sample was played: the 10 ms of the block and about 21 ms that are there whatever the block length (26.3 ms at 5 ms blocks, 41.4 ms at 20 ms blocks).
- Opus did not lower the sender's CPU. One 10 ms block costs 282 us as plain samples (two datagrams) and about 375 us as Opus (about 250 us of encoding, one datagram). The encoder's effort setting: 450 us at the default of 9, 375 us at 5, 320 us at 2; it is set to 5. What Opus buys is bandwidth.
- The pitch is right: a 1000 Hz tone played on the Mac arrives as 1000 Hz (strength 1552 to 1598 there, 5 to 63 at 919 Hz and 1088 Hz, where it would land if 44.1 kHz and 48 kHz were mixed up). The level is right too: played at 1560, received at 1559.
- Jitter of the arrival times over 90 seconds, in windows of two seconds: median 4.0 ms, largest 10.5 ms. With a cushion of 10 ms the sound broke up once in those 90 seconds; with 15 ms it did not in 60 seconds that held a spike of 15.2 ms.

## Rust against Blood

The same sender and viewer existed in both languages. Three alternating runs each, with the Mac in use and sound playing:

| | Rust | Blood |
|---|---|---|
| Sender CPU | 10.7 / 11.4 / 10.4 % | 12.9 / 7.9 / 11.1 % |
| Viewer CPU | 4.7 / 4.6 / 3.9 % | 5.1 / 3.3 / 4.6 % |
| Viewer memory | 45.4 to 45.5 MB | 45.6 to 46.5 MB |
| Picture, display to shown (clock difference included) | 6.2 to 7.0 ms | 5.3 to 6.8 ms |
| Sound, played to arrived (clock difference included) | 27.7 to 28.1 ms | 27.8 to 28.1 ms |
| Work per 10 ms block of sound on the sender | about 375 us | 352 to 370 us |
| Executables, sender / viewer | 750 KB / 592 KB | 528 KB / 546 KB |

No difference outside the spread. The rounds before this one are in [rewrite-relay.md](rewrite-relay.md).

## What made no difference

- Encoder options (hardware required, a data rate limit, low-latency rate control): 5.4 against 5.5 ms.
- Marking the traffic as interactive video for Wi-Fi: 63.1 against 63.1 ms end to end on a quiet LAN.
- Drawing at the logical instead of the full resolution: 52.8 against 54.9 ms, inside the spread, and the text gets blurry.
- Sending frames from a second thread, the thread the encoder is called from, the process priority, the pixel format.
- V-Sync off in Moonlight, re-measured.

## How to measure

- `--stats` on the sender and on the viewer prints frame rates and the time of each stage. Times that span both machines say *clock offset included*: they contain the difference between the two clocks, which moves (it stepped by 135 ms once during these two days). Compare them only within one run, or take the offset out with [bench/offset.py](../bench/offset.py).
- [bench/run.sh](../bench/run.sh) measures end to end: a panel on the Mac flips its brightness ([flipper.swift](../bench/flipper.swift)), the viewer's window is sampled once per displayed frame ([poll.py](../bench/poll.py)), and [ana.py](../bench/ana.py) reports the time between the two. Its values are not comparable between windowed and fullscreen (the sampling interval differs), and the windowed value moved between 44 and 55 ms within a day.
- [bench/meas.sh](../bench/meas.sh) reads CPU and memory of a process on Linux.
- [bench/tone-check.py](../bench/tone-check.py) and [audio-check.py](../bench/audio-check.py) check a recording of the sound (for example from `parec --monitor-stream`).
- `make capdump` builds a tool that captures and encodes on the Mac without a network.
- `make probe` builds `build/probe`, which sends a pointer position, a key or a click to a sender without opening a window: `build/probe 127.0.0.1 move 20000 20000` puts the pointer at (461, 300) on a 1512 x 982 display.

The scripts in `bench/` are the ones I used and assume my setup: an ssh host named `omarchy` and the checkout in `~/Projects/bloodmoon` there.

The full notebook, in Japanese, is [notes-ja.md](notes-ja.md).
