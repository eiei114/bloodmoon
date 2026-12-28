# Usage

## The launcher

```sh
./ui-blood/bin/bloodmoon
```

| Page | |
|---|---|
| Computers | The Macs you added, each with a dot that says whether its sender answers. **+ Add PC** takes an address (numbers or a name); the name shown is the one the Mac reports. **Remove** asks before it removes. |
| Apps | What the chosen Mac offers: its desktop. Click it to start the stream. |
| Settings | See below. Every change is saved at once. |

`Escape` goes back a page; in a dialog `Enter` confirms and `Escape` cancels.

The dots are refreshed when the launcher opens, when you change the page and when you press **Refresh**. Nothing is checked in the background, so an open launcher costs no CPU.

Starting a stream replaces the launcher's process with the stream window. When the stream ends, the launcher comes back on the app list of the same Mac.

![Settings](ui-settings.png)

| Setting | Choices | |
|---|---|---|
| Resolution | 1280x832, 1512x982, 1920x1248, 3024x1964 | What the Mac scales its display to before encoding. Larger costs encode time (6.5 ms at 1280x832, 7.8 ms at 3024x1964) and bitrate. |
| Frame rate | 30, 60, 120 | 120 is about 5 ms faster than 60 in fullscreen, for about twice the CPU on both sides. |
| Video bitrate | 5, 10, 20, 40 Mbps | |
| Display mode | Windowed, Fullscreen | Fullscreen with the Hyprland rule from [setup-linux.md](setup-linux.md) waits least for the compositor. |
| Video decoder | Hardware, Software | Hardware is VAAPI. |
| Sound | On, Off | |
| Host speakers | On, Muted | Muted keeps the Mac itself silent while its sound is streamed. The sound comes back when the stream ends. |

`bloodmoon --launch N` skips the list and connects to the N-th computer (counted from 0).

The settings and the computers are in `~/.config/bloodmoon/client.conf`:

```
host=MacBook (LAN)|192.168.0.16
host=MacBook (Tailscale)|100.64.0.2
size=0
fps=1
rate=1
mode=0
decoder=0
sound=0
speakers=0
```

Each number is the position of the choice in its row of the settings page, counted from 0. A Mac that is reachable both on the LAN and over Tailscale is added twice, as above; the launcher does not switch between the two by itself.

## In the stream window

| Keys | |
|---|---|
| `Ctrl+Alt+Shift+Q` | End the stream |
| `Ctrl+Alt+Shift+X` | Fullscreen on and off |
| `Ctrl+Alt+Shift+G` | Grab the keyboard: keys the compositor would take (Super and its shortcuts) go to the Mac instead. Again to let go. |

Super arrives as Command and Alt as Option. The pointer is sent as a position inside the picture, so it lands where you point whatever the two resolutions are. When the window loses focus, every key and button that was held is released on the Mac.

The stream pauses while the window has no keyboard focus (another window is active, another workspace is shown, or the window is minimized): the viewer sends its input release and then bye, and stops sending hello and input; the sender stops capturing and sending video and sound. When the window gets focus again, the viewer reconnects and the sender starts capture again; the first picture after resuming waits for the new capture and a keyframe. Leaving a paused stream ends it without further datagrams. Because the sender's capture and tap stop while paused, Host speakers set to Muted returns the Mac's own sound during the pause and mutes it again when the stream resumes.

If the chosen Mac does not answer, the window stays black. `Ctrl+Alt+Shift+Q` goes back.

## The stream window by itself

```sh
./view-blood/bin/bloodmoon-view --host 192.168.0.16 --fullscreen --fps 120
```

| Option | |
|---|---|
| `--host ADDRESS[:PORT]` | The Mac. A name is looked up and its first IPv4 address is used. The port is 47810 unless given. |
| `--size WxH` | Resolution of the stream (1280x832) |
| `--window WxH` | Size of the window (1024x666) |
| `--fps N`, `--kbps N` | Frame rate and bitrate (60, 10000) |
| `--decoder vaapi\|software` | |
| `--fullscreen` | Start in fullscreen |
| `--title TEXT` | Window title |
| `--no-audio` | No sound |
| `--pcm` | Ask for the sound as plain samples instead of Opus (1.6 Mbit/s instead of 0.17) |
| `--mute-host` | Keep the Mac itself silent meanwhile |
| `--audio-cushion MS` | The smallest amount of sound kept queued against late datagrams (15). Raise it if the sound breaks up. |
| `--stats` | Print frame rates and the time each stage takes, every two seconds |
| `--key PATH` | Key file (`~/.config/bloodmoon/key`) |

`BLOODMOON_NO_HIDPI=1` draws at the logical resolution (less sharp); `BLOODMOON_NO_ZERO_COPY=1` copies each picture through main memory, as a fallback for a driver that cannot share its surfaces.

The options of the sender are in [setup-mac.md](setup-mac.md#run-it-by-hand-instead).
