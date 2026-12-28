# The film

A 24 second film that introduces bloodmoon: 1920x1080 at 60 fps, with sound. Everything in it is made with [Bloodshot](https://github.com/anomalyco/bloodshot), the film tool written in Blood.

```sh
BLOODSHOT=/path/to/bloodshot promo/render.sh     # writes promo/out/bloodmoon.mp4
```

`BLOODSHOT` is a checkout of anomalyco/bloodshot after `./scripts/bloodshot setup`, on a Mac with Apple silicon. The script also needs curl, ffmpeg and python3. The first run takes about four minutes, most of it the moon.

## What it is made of

| Part | File | What it does |
|---|---|---|
| The moon | [film/bm_moon.blood](film/bm_moon.blood) | A Bloodshot film in Blood: a path-traced moon in eclipse, turning for ten seconds. Its colour and its craters are NASA's maps. |
| The sound | [film/bm_score.blood](film/bm_score.blood) | A Bloodshot film in Blood with a black picture: 24 seconds at 120 beats a minute, all synthesized. No recordings, no voice. |
| The cut | [build.py](build.py) | Writes the Bloodshot project: the type, the numbers, where the moon and the sound go. |
| The craters | [normal_map.py](normal_map.py) | Turns NASA's height map into the normal map the moon is shaded with. |
| All of it | [render.sh](render.sh) | Fetches what is needed, runs the four parts above and renders the film. |

The picture is cut to the sound. A beat is half a second, 30 frames, and every card and every number comes in on one. [bm_score.blood](film/bm_score.blood) and [build.py](build.py) carry the same times; change them together.

## The scenes

| Time | Picture | Sound |
|---|---|---|
| 0.0 s | `$ bloodmoon` is typed | Ten keys |
| 1.5 s | "I rebuilt Moonlight in Blood." and the moon; below it, "A low-latency remote desktop." | A low hit |
| 4.0 s | "A remote desktop that keeps up." Control a Mac from Linux at 60 fps | The pulse starts |
| 7.0 s | "Smaller." on red | A hit, alone |
| 8.0 s | Memory while streaming: 106 MB, then 45 MB | A thump, then a chime |
| 11.0 s | Memory while idle: 91 MB, then 35 MB | A thump, then a chime |
| 13.5 s | Nothing | Nothing |
| 14.0 s | "No faster. Just smaller." | A hit and a held note |
| 17.0 s | The three programs and their sizes | A tick for each |
| 21.0 s | The name, what it is in one line, and the address | The last hit, ringing out |

In the two scenes about memory the moon's area is the number on the screen. The numbers are the ones in [docs/measurements.md](../docs/measurements.md); `python3 promo/build.py --check` prints them.

## What is fetched

- [Instrument Serif](https://github.com/Instrument/instrument-serif) from Google Fonts, under the SIL Open Font License.
- The colour and height maps of the moon from [NASA's CGI Moon Kit](https://svs.gsfc.nasa.gov/4720/) (NASA's Scientific Visualization Studio; LROC and LOLA data), which is free to use.

Neither is kept in this repository. `promo/out/` is not tracked.

## The earlier film

[build_ja.py](build_ja.py) writes the first introduction: Japanese, 21 seconds, no sound, no 3D. It takes `--footage FILE` to show footage of a stream in its second scene.

```sh
python3 promo/build_ja.py
cd /path/to/bloodshot
./scripts/bloodshot project render /path/to/bloodmoon/promo/out/bloodmoon-ja.json -o /path/to/bloodmoon/promo/out/bloodmoon-ja.mp4
```

## Notes

- The standalone `bloodshot` command from Homebrew checks a project (`bloodshot project validate`) but does not render one; rendering needs the checkout.
- The sound was written without being heard by its author and was checked by measurement and by a second listener. Listen before you publish a change to it.
