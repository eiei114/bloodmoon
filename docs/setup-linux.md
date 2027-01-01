# Setup on Linux

The Linux machine runs the launcher `bloodmoon` and the stream window `bloodmoon-view`.

Tested on one setup: Arch Linux (Omarchy) with Hyprland, an Intel GPU with VAAPI, SDL 3.4, FFmpeg 9.1, PipeWire.

## What you need

- Wayland, and a GPU whose VAAPI driver decodes HEVC (`--decoder software` works without one, slower).
- Packages. On Arch:

  ```sh
  sudo pacman -S --needed base-devel pkgconf sdl3 ffmpeg opus clang lld libva intel-media-driver
  ```

  (`intel-media-driver` is the VAAPI driver for Intel; use the one for your GPU. clang must be 19 or later.)
- [Blood](https://github.com/anomalyco/blood) 0.0.30. The build scripts call it through [mise](https://mise.jdx.dev) as `mise x github:anomalyco/blood@0.0.30 -- blood`; set `BLOOD` to another command to use your own install. The repository's `mise.toml` pins the same version, so `mise install` fetches it.
- For the launcher only, because Blood's `pkg/ui` builds on Linux only inside the Blood workspace:
  - a checkout of Blood at the same tag:

    ```sh
    git clone --branch v0.0.30 https://github.com/anomalyco/blood ~/.local/share/bloodmoon/blood-src
    ```

    (or anywhere, with `BLOOD_SRC` pointing to it). A checkout of an older tag does not build the launcher; move it with `git fetch --depth 1 origin tag v0.0.30 && git checkout v0.0.30`.
  - [wgpu-native](https://github.com/gfx-rs/wgpu-native/releases) v29 unpacked to `~/.local/wgpu-native` (so that `include/` and `lib/` are in it), or anywhere with `WGPU_NATIVE` pointing to it.
- The key, the same file as on the Mac: `~/.config/bloodmoon/key`, 64 hex characters, mode 600.

## Build

With [mise](https://mise.jdx.dev):

```sh
mise install
mise run build              # the C core, viewer and launcher
mise run build:view         # viewer only
mise run build:ui           # launcher only
```

Or with the scripts directly:

```sh
make                        # the C core
tools/build-view-blood.sh   # view-blood/bin/bloodmoon-view
tools/build-ui-blood.sh     # ui-blood/bin/bloodmoon
```

`build-view-blood.sh` first compiles and runs [tools/gen-ffi.c](../tools/gen-ffi.c), which prints the constants and struct offsets of the SDL3 and FFmpeg headers on this machine, so the viewer never carries numbers copied from a header by hand. Rebuild the viewer after a major FFmpeg or SDL update.

`build-ui-blood.sh` copies the launcher's sources into the Blood checkout (`apps/bmui`) and builds there, with [tools/wgpu-cc](../tools/wgpu-cc) as the C compiler.

## Run

```sh
./ui-blood/bin/bloodmoon
```

The launcher starts the viewer that lies beside it in the same checkout (`view-blood/bin/bloodmoon-view`); `BLOODMOON_VIEW` names another one.

To install it, build the package and put it under `~/.local`:

```sh
mise run install            # builds, packages and installs under ~/.local
```

This installs `~/.local/bin/bloodmoon`, the binaries and `libwgpu_native.so` under `~/.local/lib/bloodmoon`, the icons, and desktop entries for the launcher and stream window. Use `mise run install -- --prefix /path` (or `PREFIX=/path`) for another prefix. If that prefix's `bin` directory is not in `PATH`, the installer prints the `export PATH=...` line to add. `mise run install -- remove` removes the installed files.

For development from the checkout, `mise run install:desktop` (or `tools/install-linux-desktop.sh`) writes desktop entries pointing directly at this checkout's binaries instead. `tools/install-linux-desktop.sh remove` takes those out again.

## Package

```sh
mise run package:linux      # or: mise run package
```

This writes `dist/bloodmoon-<version>-linux-<arch>.tar.gz` with the launcher, the viewer, `libwgpu_native.so`, the icons, desktop entries and an `install.sh`. Extract it and install under a prefix (`~/.local` by default):

```sh
tar -xzf bloodmoon-0.1.0-linux-x86_64.tar.gz
cd bloodmoon-0.1.0-linux-x86_64
./install.sh --prefix ~/.local
~/.local/bin/bloodmoon
```

The system packages (SDL3, FFmpeg, Opus, EGL/GLES, Wayland, libva and the VAAPI driver) are not bundled. `install.sh` checks the binaries with `ldd` before copying anything; if a library is missing it prints the missing files and, on Arch, a `pacman -S --needed` command. `./install.sh --remove --prefix ~/.local` removes the installed files.

## Hyprland: less waiting in fullscreen

A picture that the viewer hands to the compositor waits for the compositor's next frame and then for the display's next refresh. In fullscreen, Hyprland can skip the first wait for one window. Measured from the viewer's swap to the picture on screen, on a 60 Hz panel:

| | average |
|---|---|
| Windowed | 19.8 ms |
| Fullscreen, no setting | 24.7 ms (13 % of the pictures were never shown) |
| Fullscreen with `render:direct_scanout` | 14.6 ms |
| Fullscreen with `general:allow_tearing` and an `immediate` rule for the viewer | 9.9 ms |

The last line is what I use. With Hyprland's Lua configuration as Omarchy ships it:

```lua
-- looknfeel.lua
hl.config({ general = { allow_tearing = true } })
-- windows.lua
o.window("^dev\\.bloodmoon\\.view$", { immediate = true })
```

In a classic `hyprland.conf` the same two settings are `general { allow_tearing = true }` and a window rule `immediate` for the class `dev.bloodmoon.view` (not tested here).

Despite the name, nothing tears on this GPU: every picture still went out on a refresh. What changes is that Hyprland draws the picture the moment it arrives. With a 60 Hz panel the wait for the refresh alone averages 8.3 ms, so 9.9 ms is close to the floor. Windowed mode is not affected.

In the launcher, *Display mode: Fullscreen* with *Frame rate: 120* is the most direct combination (about 5 ms faster than 60 fps, for about twice the CPU on both sides).
