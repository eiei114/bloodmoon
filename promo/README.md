# The introduction film

A 21 second film that introduces bloodmoon, 1920x1080 at 60 fps, without sound. It is a [Bloodshot](https://github.com/anomalyco/bloodshot) project: [build.py](build.py) writes the project file and Bloodshot renders it.

```sh
python3 promo/build.py                # writes promo/out/bloodmoon.json and the pictures it uses
cd /path/to/bloodshot                 # a checkout of anomalyco/bloodshot, after ./scripts/bloodshot setup
./scripts/bloodshot project render /path/to/bloodmoon/promo/out/bloodmoon.json -o /path/to/bloodmoon/promo/out/bloodmoon.mp4
```

The film has five scenes: the moon and the name, what bloodmoon is, the memory it uses beside Moonlight, Rust against Blood, and where to find it. The numbers are the ones in [docs/measurements.md](../docs/measurements.md).

The second scene shows two screenshots of the launcher. With footage of a stream (H.264 in MP4 or MOV, about 3:2), `python3 promo/build.py --footage FILE` puts the footage in their place.

The standalone `bloodshot` command (from Homebrew) checks a project (`bloodshot project validate`) but does not render one; rendering needs the checkout.
