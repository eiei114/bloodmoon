#!/bin/sh
# Makes the film, promo/out/bloodmoon.mp4, from nothing: the type, the moon's maps, the 3D plate of the
# moon, the sound, and the cut.
#
#   BLOODSHOT=/path/to/bloodshot promo/render.sh
#
# BLOODSHOT is a checkout of github.com/anomalyco/bloodshot after ./scripts/bloodshot setup (a Mac with
# Apple silicon). It also needs curl, ffmpeg and python3. What is already made and still up to date is
# kept; delete promo/out to start again.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
out="$here/out"
shot="${BLOODSHOT:?set BLOODSHOT to a checkout of github.com/anomalyco/bloodshot}"
assets="$shot/target/bm-assets"
mkdir -p "$out/fonts" "$out/moon" "$assets" "$shot/src/examples/studies"

# The type: Instrument Serif, under the Open Font License.
for face in InstrumentSerif-Regular.ttf InstrumentSerif-Italic.ttf; do
    [ -s "$out/fonts/$face" ] || curl -fsSL -o "$out/fonts/$face" "https://github.com/google/fonts/raw/main/ofl/instrumentserif/$face"
done

# The moon's colour and height, from NASA's CGI Moon Kit (svs.gsfc.nasa.gov/4720). The height becomes a normal map.
kit=https://assets.science.nasa.gov/content/dam/science/cds/svs/a000000/a004700/a004720
if [ ! -s "$assets/moon-albedo.png" ] || [ ! -s "$assets/moon-normal.png" ]; then
    [ -s "$out/moon/color.tif" ] || curl -fsSL -o "$out/moon/color.tif" "$kit/lroc_color_poles_4k.tif"
    [ -s "$out/moon/height.tif" ] || curl -fsSL -o "$out/moon/height.tif" "$kit/ldem_16_uint.tif"
    ffmpeg -v error -y -i "$out/moon/color.tif" "$assets/moon-albedo.png"
    ffmpeg -v error -y -i "$out/moon/height.tif" -vf scale=4096:2048:flags=area -f rawvideo -pix_fmt gray16le "$out/moon/height.raw"
    python3 "$here/normal_map.py" "$out/moon/height.raw" "$out/moon/normal.raw"
    ffmpeg -v error -y -f rawvideo -pix_fmt rgb24 -s 4096x2048 -i "$out/moon/normal.raw" "$assets/moon-normal.png"
    rm -f "$out/moon/height.raw" "$out/moon/normal.raw"
fi

# The two films in Blood: the plate of the moon (about three minutes) and the sound.
cp "$here/film/bm_moon.blood" "$here/film/bm_score.blood" "$shot/src/examples/studies/"
if [ ! -s "$out/moon-plate.mp4" ] || [ "$here/film/bm_moon.blood" -nt "$out/moon-plate.mp4" ]; then
    (cd "$shot" && ./scripts/bloodshot build bm_moon &&
        ./scripts/bloodshot render bm_moon target/bm-moon-plate.mp4 --size 1440x1440 --scale 1 --preset master --timeout 1800)
    cp "$shot/target/bm-moon-plate.mp4" "$out/moon-plate.mp4"
fi
(cd "$shot" && ./scripts/bloodshot build bm_score && ./target/bm_score --audio-out target/bm-assets/score-16.wav)
cp "$assets/score.wav" "$out/score.wav"

# The cut.
cp "$here/../docs/ui-settings.png" "$out/"
python3 "$here/build.py"
(cd "$shot" && ./scripts/bloodshot project render "$out/bloodmoon.json" -o "$out/bloodmoon.mp4" --replace)
