<p align="center"><img src="docs/brand/bloodmoon-icon.svg" width="128" alt=""></p>

<h1 align="center">bloodmoon</h1>

Operate a Mac from a Linux desktop. A small screen-streaming pair and a launcher, written in [Blood](https://github.com/anomalyco/blood).

I used Sunshine + Moonlight to work on my MacBook from a Linux laptop, and rebuilt the whole path for myself: the sender on the Mac, the stream window on Linux and the launcher. Video, sound, keyboard and mouse go through. On my machines it now runs in place of Sunshine and Moonlight.

![The launcher's list of computers](docs/ui-computers.png)

The name: a Moonlight written in Blood.

It is a personal tool, kept small on purpose: one Mac display, one viewer at a time, a pre-shared key instead of pairing, no gamepad.

## Parts

| Part | Runs on | What it does |
|---|---|---|
| `bloodmoon-send` ([send-blood/](send-blood)) | macOS, Apple silicon | A login service. Captures the screen (ScreenCaptureKit), encodes HEVC (VideoToolbox), reads the system's sound from a Core Audio tap and sends it as Opus, and injects keyboard and mouse. Captures nothing while no viewer is connected. |
| `bloodmoon-view` ([view-blood/](view-blood)) | Linux, Wayland | The stream window. Decodes with VAAPI and shows the picture without copying it through main memory (dmabuf to OpenGL), plays the sound through SDL, sends input. |
| `bloodmoon` ([ui-blood/](ui-blood)) | Linux | The launcher, laid out like Moonlight's: computers, apps, settings. Starting a stream replaces the launcher's process with the viewer, and the viewer starts the launcher again when it ends. |
| [shim/](shim) | both | A little C: encryption (Monocypher), clocks, the host probe, the process hand-over. |

## Numbers

Measured on my machines (MacBook Pro to a Linux laptop on Hyprland, Wi-Fi, 1280x832 at 60 fps). How they were taken, and the rest, is in [docs/measurements.md](docs/measurements.md).

| On the Linux side | Moonlight | bloodmoon |
|---|---|---|
| Open and idle | 0.3 % CPU, 91 MB | 0.0 % CPU, 35 MB |
| Streaming | 7.4 % CPU, 106 MB | about 5 % CPU, 45 MB |
| Time until a change on the Mac shows | the same, within the spread of the measurement (5 ms) | |

- The executables are 528 KB (sender), 546 KB (stream window) and 1.5 MB (launcher).
- The sender waits at 0 % CPU and 9 MB.
- In fullscreen, a Hyprland rule halves the wait for the compositor (19.8 ms to 9.9 ms on average).
- The sound arrives an estimated 55 to 65 ms after it was played.

It is not faster than Moonlight. It is smaller, and it is mine to change.

## Quick start

Both machines need the same key in `~/.config/bloodmoon/key` (64 hex characters):

```sh
mkdir -p ~/.config/bloodmoon && head -c 32 /dev/urandom | xxd -p -c 64 > ~/.config/bloodmoon/key && chmod 600 ~/.config/bloodmoon/key
```

On the Mac ([docs/setup-mac.md](docs/setup-mac.md)):

```sh
make
tools/install-mac-service.sh    # builds bloodmoon-send and installs it as a login service
```

On Linux ([docs/setup-linux.md](docs/setup-linux.md)):

```sh
make
tools/build-view-blood.sh
tools/build-ui-blood.sh
./ui-blood/bin/bloodmoon
```

Add the Mac by its address in the launcher and click it. In the stream window, `Ctrl+Alt+Shift+Q` ends the stream, `Ctrl+Alt+Shift+X` switches fullscreen, and `Ctrl+Alt+Shift+G` grabs the keyboard so that Super reaches the Mac as Command. When the window loses focus (another window, another workspace, minimized), the stream pauses and the Mac stops capturing and sending until focus comes back. More in [docs/usage.md](docs/usage.md).

With [mise](https://mise.jdx.dev) (`mise.toml` pins Blood 0.0.23):

```sh
mise install
mise run build
mise run install    # login service on macOS, package under ~/.local on Linux
```

`mise run package` builds a package for this machine: a DMG of the sender on macOS, or a relocatable Linux tar.gz with the launcher, stream window, wgpu-native, icons and an `install.sh`.

## Documentation

| | |
|---|---|
| [Setup on the Mac](docs/setup-mac.md) | Building the sender, the login service, the two permissions |
| [Setup on Linux](docs/setup-linux.md) | Packages, the Blood toolchain, the launcher, the fullscreen rule for Hyprland |
| [Usage](docs/usage.md) | Launcher, settings, keys, command lines |
| [Architecture](docs/architecture.md) | How a frame and a sound travel, the design decisions, what the key protects |
| [Protocol](docs/protocol.md) | The datagrams |
| [Native and unsafe code](docs/native-code.md) | What runs outside Blood's checks, and why |
| [Security](SECURITY.md) | How to report a problem |
| [Measurements](docs/measurements.md) | Every number and how it was taken |
| [The rewrite relay](docs/rewrite-relay.md) | Writing each part in Rust and in Blood in turns, and what that found |
| [Troubleshooting](docs/troubleshooting.md) | When it does not connect, show or sound |
| [Brand](docs/brand/README.md) | The icon and its colours |
| [The introduction film](promo/README.md) | A 21 second film made with Bloodshot, and how to render it |
| [README in Japanese](README.ja.md), [notes in Japanese](docs/notes-ja.md) | 日本語 |

## Rust and Blood

Each of the three parts was written three times, in Rust and in Blood in turns, each version measured against the one before. Speed and memory came out the same in both languages; what made a difference was the design (no copy of the picture, one thread in the viewer, sleeping on the socket). Every port also found something to fix in the version it came from. In the end the Blood versions stayed and the Rust ones were removed. They are in the history, at the tag [`with-rust`](../../tree/with-rust). The story is in [docs/rewrite-relay.md](docs/rewrite-relay.md).

## Limits

- The sender needs an Apple-silicon Mac with macOS 14.2 or later. The viewer and the launcher are tested on Hyprland (Wayland) with an Intel GPU.
- One display, one viewer at a time. No gamepad, no clipboard, no file transfer.
- Access is a pre-shared key. There is no pairing and no user list.
- A computer that is reachable both on the LAN and over Tailscale is added twice; the launcher does not switch by itself.
- Long sessions and a restart of the Mac have not been tested much.

## License

[MIT](LICENSE). The vendored [Monocypher](shim/vendor/monocypher) is under its own licence (BSD-2-Clause or CC0-1.0).
