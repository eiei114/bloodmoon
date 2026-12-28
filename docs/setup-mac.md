# Setup on the Mac

The Mac runs `bloodmoon-send`: it waits on UDP port 47810, and while a viewer is connected it captures the main display and the system's sound, sends them, and applies the viewer's keyboard and mouse.

## What you need

- An Apple-silicon Mac with macOS 14.2 or later (the sound comes from a Core Audio tap, which arrived in 14.2). Built and used on macOS 26.
- The Xcode Command Line Tools (`xcode-select --install`).
- [Blood](https://github.com/anomalyco/blood) 0.0.23. The build scripts call it through [mise](https://mise.jdx.dev) as `mise x github:anomalyco/blood@0.0.23 -- blood`; set `BLOOD` to another command to use your own install. The repository's `mise.toml` pins the same version, so `mise install` fetches it.
- Opus as a static library: `brew install opus` (or set `BLOODMOON_OPUS_LIB` to a directory that holds `libopus.a`). It is linked into the sender, so nothing has to be installed where the sender runs.
- The key, the same file as on the Linux machine: `~/.config/bloodmoon/key`, 64 hex characters, mode 600.

## Install as a login service

```sh
mise run build
mise run install:mac        # or: make && tools/install-mac-service.sh
```

This builds the sender and puts three things in place:

| | |
|---|---|
| `~/Applications/bloodmoon-send.app` | The sender wrapped as an app without a window or a Dock icon, so that macOS can list it by name |
| `~/Library/LaunchAgents/dev.bloodmoon.send.plist` | Starts it at login and keeps it running |
| `~/Library/Logs/bloodmoon/send.log` | Its log |

macOS then shows two dialogs. Allow both in **System Settings > Privacy & Security**:

1. **Screen & System Audio Recording**: switch on *bloodmoon-send*. This also covers the sound.
2. **Accessibility**: switch on *bloodmoon-send*. Without it macOS ignores the injected keyboard and mouse.

Until both are on, the service waits: it logs one line an hour and tries again every twenty seconds or so (a running program does not see a screen recording permission that was granted after it started, so launchd starts it anew). Once both are on it starts by itself. If a sender started by hand holds the port, the service stops it and takes over.

```
12-28 05:27:24 bloodmoon-send ready
12-28 05:27:38 viewer 192.168.1.20:51143 connected: 1280x832 60 fps 10000 kbps, with sound
12-28 05:27:38 sound from the Core Audio tap, as Opus
12-28 05:27:48 viewer left
12-28 05:27:48 capture stopped
```

### The signature and the permissions

macOS ties a permission to the signature of the program it was given to. The install script signs the app with the first code signing identity in the keychain (an Apple Development certificate is enough), or with the one named in `BLOODMOON_SIGN_IDENTITY`. With such an identity the permissions stay valid when you rebuild and install again.

Without any identity the signature is ad hoc and belongs to that exact build: after every update the two switches have to be turned off and on again. When the signature changes, the script forgets the old entries (`tccutil reset All dev.bloodmoon.send`) so that macOS asks again instead of showing switches that are on but no longer work.

### Update and remove

```sh
tools/install-mac-service.sh          # after a git pull: rebuild and replace
tools/install-mac-service.sh remove   # stop and unregister the service
```

`remove` leaves the app in place. To clear everything: delete `~/Applications/bloodmoon-send.app` and run `tccutil reset All dev.bloodmoon.send`.

## Package as a DMG

On the Mac, `mise run package:dmg` (or `mise run package`) builds `dist/bloodmoon-send-<version>.dmg`. It contains `bloodmoon-send.app`, an `Install bloodmoon-send.command` that copies the app to `~/Applications` and writes the login-service plist, and a short readme. The app is signed with the first code signing identity in the keychain (or `BLOODMOON_SIGN_IDENTITY`), or ad hoc when none is available; with an ad hoc signature the two Privacy & Security permissions have to be granted again after an update. The DMG is not notarized.

## Run it by hand instead

```sh
make
tools/build-send-blood.sh
./send-blood/bin/bloodmoon-send --stats
```

Started from a terminal, the sender uses the terminal's permissions (Screen & System Audio Recording and Accessibility for the terminal app).

| Option | |
|---|---|
| `--port N` | UDP port to wait on (47810) |
| `--key PATH` | Key file (`~/.config/bloodmoon/key`) |
| `--fps N`, `--kbps N` | What to stream when a viewer does not say (60, 10000) |
| `--stats` | Print frame rate, bitrate and the time each stage takes, every five seconds |
| `--service` | The mode the login service runs in: wait for the permissions, take over the port |
| `--ask` | Show the two permission dialogs and leave |

## Notes

- Nothing is captured and the CPU stays at 0 % while no viewer is connected. The process holds about 9 MB.
- The Mac keeps playing its sound on its own speakers. A viewer can ask for the Mac to stay silent while it streams (the launcher's *Host speakers* setting); the sound comes back by itself when the stream ends.
- If the macOS firewall is on, allow incoming connections for *bloodmoon-send*.
- FileVault and the login window: the service is a login service, so it runs only while you are logged in.
