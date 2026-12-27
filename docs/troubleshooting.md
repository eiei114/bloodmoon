# Troubleshooting

## The Mac shows as Offline in the launcher

- Is the sender running? On the Mac: `tail ~/Library/Logs/bloodmoon/send.log` should end with `bloodmoon-send ready` or a later line. `waiting for permission ...` means one of the two switches in System Settings is still off ([setup-mac.md](setup-mac.md)).
- Is the key the same on both machines? `shasum ~/.config/bloodmoon/key` must print the same on both. A wrong key looks exactly like no answer: datagrams that do not open are ignored.
- Is UDP port 47810 reachable? The macOS firewall has to allow *bloodmoon-send*.
- Are the clocks right? A hello whose time is more than 5 seconds from the Mac's is refused.

## The stream window stays black

The Mac did not answer the hello: the same causes as above. `Ctrl+Alt+Shift+Q` goes back to the launcher.

If the log says `no display to capture (is screen recording allowed?)`, the screen recording permission is missing or belongs to an older build (see below).

## The permissions are on but it still waits

The switches belong to another build. This happens with an ad hoc signature after an update: the entry stays in the list, switched on, and no longer applies. Turn each switch off and on again, or run `tccutil reset All dev.bloodmoon.send` and install again so that macOS asks afresh. A code signing identity avoids this ([setup-mac.md](setup-mac.md#the-signature-and-the-permissions)).

## Keyboard and mouse do nothing

The Accessibility switch is off. The log then has `warning: no Accessibility permission` at the start.

## No sound

- The output volume on the Linux side.
- The sender's log says where the sound comes from: `sound from the Core Audio tap, as Opus`. `no sound: ...` gives the reason when the tap could not be opened (it needs macOS 14.2 or later, and a tap that delivers 48 kHz).
- Nothing is sent while the Mac is silent, so a silent Mac shows no sound datagrams in `--stats` either.
- The launcher's *Sound* setting, or `--no-audio`.

## The sound breaks up

Datagrams arrive later than the queue covers. The viewer raises its cushion by itself when that happens (5 ms at a time, up to 80 ms); to start higher, run the viewer with `--audio-cushion 30`. `--stats` shows the cushion in use, how many datagrams came late and the jitter.

## The Mac's own speakers stay on with *Host speakers: Muted*

Muting works through the Core Audio tap. The log line says `this Mac itself muted meanwhile` when it is in effect.

## The picture is slow or stutters

- `--stats` on both sides prints where the time goes. The encode time on the Mac depends on the resolution; the wait for the compositor depends on windowed or fullscreen ([measurements.md](measurements.md)).
- `VAAPI unavailable, decoding on the CPU` in the viewer's output means the hardware decoder was not found (the VAAPI driver for your GPU).
- On Wi-Fi, the 5 GHz band and no other heavy traffic.

## Building

- `no libopus.a in ...` on the Mac: `brew install opus`, or set `BLOODMOON_OPUS_LIB`.
- `no Blood checkout at ...` on Linux: the launcher needs the Blood sources ([setup-linux.md](setup-linux.md)).
- The viewer fails after an FFmpeg or SDL update: run `tools/build-view-blood.sh` again; it reads the struct offsets from the installed headers.
- The linker says `was built for newer 'macOS' version` for every object of libopus: harmless, Homebrew builds the library for the newest macOS only. The build script hides these lines.
