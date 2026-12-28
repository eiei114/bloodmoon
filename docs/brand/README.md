# Brand

A blood moon: the moon in the colour of [Blood](https://github.com/anomalyco/blood), a drop in it. Dark ground, one red, in the manner of the icons of the Blood family.

| File | For |
|---|---|
| [bloodmoon-icon.svg](bloodmoon-icon.svg) | The icon, a rounded square. The source of everything else. |
| [bloodmoon-icon-macos.svg](bloodmoon-icon-macos.svg) | The same on Apple's icon grid (the square is 824 wide in a 1024 canvas) |
| [bloodmoon-mark.svg](bloodmoon-mark.svg) | The moon alone, for a place that has its own background |
| [social-preview.svg](social-preview.svg) | The card for links to the repository, 1280 x 640 |
| `bloodmoon-icon-256.png`, `bloodmoon-icon-macos-1024.png`, `social-preview.png` | Rendered from the SVGs by [tools/make-icons.sh](../../tools/make-icons.sh) |

| Colour | |
|---|---|
| `#dc1f3a` | The red (lighter `#f43f58` towards the light, darker `#b3152d` away from it) |
| `#0e0e0e` | The ground and the drop |
| `#f4f1ea` | Text on the ground |

Where it is used: the README, the Mac app `bloodmoon-send.app` ([tools/install-mac-service.sh](../../tools/install-mac-service.sh) builds its `.icns` from the 1024 PNG), the application menu and window icons on Linux ([tools/install-linux-desktop.sh](../../tools/install-linux-desktop.sh)).
