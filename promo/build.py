#!/usr/bin/env python3
"""Writes promo/out/bloodmoon.json, a Bloodshot project: the 24 second film that introduces bloodmoon,
1920x1080 at 60 fps, with sound. promo/render.sh makes everything this needs and renders it.

The film is cut to its sound, promo/film/bm_score.blood: 120 beats a minute, so a beat is 30 frames.
The moon is a plate rendered by promo/film/bm_moon.blood. In the two scenes about memory its area is
the number on the screen: it shrinks from 106 to 45 and from 91 to 35.

With --check the texts that carry numbers are printed, to compare with docs/measurements.md.
"""
import json, os, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "promo", "out")
W, H = 1920, 1080
INK, MUTED, RED, BLACK = "#F3ECE0", "#9A8F88", "#EA2630", "#000000"
SERIF, ITALIC = "fonts/InstrumentSerif-Regular.ttf", "fonts/InstrumentSerif-Italic.ttf"
OUTEASE = {"ease": "bezier", "bezier": [0.16, 1, 0.3, 1]}
SMOOTH = {"ease": "smooth"}
BEAT = 30
PLATE = 1440          # the moon plate is square
MOON = 0.88           # and the moon fills this much of it
# Megabytes, measured on the Linux machine at 1280x832 and 60 fps (docs/measurements.md).
THEIRS_STREAM, OURS_STREAM, THEIRS_IDLE, OURS_IDLE = 106, 45, 91, 35
# Advance of a string in Instrument Serif, in em (from 'bloodshot project measure').
ADVANCE = {"106": 1.113, "45": 0.775, "91": 0.651, "35": 0.753, "528": 1.219, "546": 1.179, "1.5": 0.844}
MONO = 0.618         # the advance of the system's mono face, in em

media, clips, numbers = {}, [], []


def frame(seconds):
    return int(round(seconds * 60))


def keys(*points, ease=OUTEASE):
    """(frame, value) pairs in clip-local frames; every segment gets the same easing."""
    out = []
    for i, (at, value) in enumerate(points):
        k = {"at": int(at), "value": value}
        if i < len(points) - 1:
            k.update(ease)
        out.append(k)
    return out


def add(src, at, end, rect=None, **fields):
    clip = {"id": "c%03d" % len(clips), "track": len(clips), "src": src, "at": int(at), "in": 0, "duration": int(end - at)}
    if rect:
        clip["rect"] = [int(v) // 2 * 2 for v in rect]
    clip.update(fields)
    clips.append(clip)
    return clip


def enter(at, end, rise=10, leave=8, dy=22, dx=0):
    """Appear on the frame 'at' (it is on a beat), stay, and be gone at 'end'."""
    d = end - at
    t = {"opacity": keys((0, 0), (rise, 1), (d - leave, 1), (d, 0))} if leave else {"opacity": keys((0, 0), (rise, 1))}
    if dy:
        t["ty"] = keys((0, dy), (rise + 8, 0))
    if dx:
        t["tx"] = keys((0, dx), (rise + 8, 0))
    return t


def text(string, size, color=INK, font=None, weight="medium", align="left", **more):
    name = "t%03d" % len(media)
    m = {"type": "text", "text": string, "size": size, "color": color, "align": align}
    if font:
        m["font"] = font
    else:
        m["weight"] = weight
    m.update(more)
    media[name] = m
    return name


def line(string, size, at, end, x, y, color=INK, font=None, weight="medium", align="left", width=None, **more):
    """One line of type. y is the top of its box; the box is 1.3 em high."""
    width = width or (W - x - 40 if align == "left" else W)
    return add(text(string, size, color, font, weight, align), at, end, [x, y, width, size * 1.3], transform=enter(at, end, **more))


def figure(value, unit, size, at, end, x, y, color):
    """A number in the serif with its unit beside it, smaller, on the same baseline."""
    numbers.append("%s %s" % (value, unit))
    line(value, size, at, end, x, y, color, SERIF)
    small = size * 0.42
    line(unit, small, at, end, x + ADVANCE[value] * size + size * 0.06, y + size * 0.573, color, SERIF)


def moon(at, end, cx, cy, diameter, start, transform):
    """The plate, placed so that the moon has this diameter around (cx, cy). 'start' is the plate's first frame."""
    side = diameter / MOON
    # The plate's black must not cover the haze, and the red is pushed a little: it has to read as blood on a phone.
    look = [{"type": "grade", "stops": 0.15, "gain": [1.18, 0.82, 0.72]}]
    return add("plate", at, end, [cx - side / 2, cy - side / 2, side, side], audio=False, blend="screen", effects=look, transform=transform, **{"in": start})


def build():
    total = frame(24)
    media["ground"] = {"type": "solid", "color": BLACK}
    add("ground", 0, total)
    # A red haze low in the frame and a few embers, all through the film.
    media["haze"] = {"type": "gradient", "from": "#5A070C", "to": "#5A070C00", "angle": -90}
    add("haze", 0, total, [0, 700, W, 380], transform={"opacity": 0.34})
    media["embers"] = {"type": "particles", "seed": 7, "rate": 9, "life_ms": 5200, "life_random": 0.4, "shape": "box", "origin": [0.5, 1.02],
                       "extent": [980, 10], "angle": -90, "spread": 16, "speed": 70, "speed_random": 0.6, "drag": 0.05,
                       "color": "#EA2630", "end_color": "#EA263000", "size": [4, 5, 1], "fade": [0, 0.6, 0], "fade_at": 0.2, "blend": "add"}
    add("embers", 0, total, transform={"opacity": 0.5})
    media["plate"] = "moon-plate.mp4"
    media["score"] = "score.wav"

    # 0.0 s. A command is typed: nine keys and the return key, where the sound has them.
    typed = [frame((250 + 85 * i) / 1000) for i in range(9)]
    enter_key = frame(1.1)
    size, step = 76, 76 * MONO
    x0 = (W - 11 * step) / 2
    line("$", size, 0, 84, x0, 480, MUTED, "mono", dy=0)
    shown = [{"at": 0, "value": 0, "ease": "hold"}] + [{"at": f, "value": (i + 1) / 9, "ease": "hold"} for i, f in enumerate(typed)]
    media["cmd"] = {"type": "text", "text": "bloodmoon", "size": size, "color": INK, "font": "mono", "align": "left",
                    "animator": {"opacity": 0, "selector": {"shape": "ramp_up", "start": 0, "end": 0.001, "offset": shown}}}
    add("cmd", 0, 84, [x0 + 2 * step, 480, 9 * step + 60, size * 1.3], transform={"opacity": keys((0, 1), (76, 1), (84, 0), ease=SMOOTH)})
    media["cursor"] = {"type": "solid", "color": RED}
    moves = [{"at": 0, "value": 0, "ease": "hold"}] + [{"at": f, "value": (i + 1) * step, "ease": "hold"} for i, f in enumerate(typed)]
    add("cursor", 0, enter_key, [x0 + 2 * step, 494, step - 6, size], transform={"tx": moves})

    # 1.5 s. The title, and the moon beside it. The moon stays for the next scene.
    a, b, c = frame(1.5), frame(4), frame(7)
    t = {"opacity": keys((0, 0), (24, 1), (c - a - 10, 1), (c - a, 0), ease=SMOOTH),
         "scale_x": keys((0, 1.07), (70, 1)), "scale_y": keys((0, 1.07), (70, 1))}
    moon(a, c, 1460, 556, 1010, 0, t)
    line("I rebuilt", 220, a, b, 110, 90, INK, SERIF)
    line("Moonlight", 220, a + 4, b, 110, 300, INK, SERIF)
    line("in Blood.", 220, a + 8, b, 110, 510, RED, ITALIC)
    line("A low-latency remote desktop.", 50, a + 2 * BEAT, b, 118, 826, INK)

    # 4.0 s. What it is, in plain words, for someone who has never heard of Moonlight.
    line("A remote desktop", 142, b, c, 110, 170, INK, SERIF)
    line("that keeps up.", 142, b + 4, c, 110, 310, RED, ITALIC)
    line("Control a Mac from Linux at 60 fps.", 50, b + 2 * BEAT, c, 118, 580, INK)
    line("Video, sound, keyboard and mouse.", 50, b + 2 * BEAT + 4, c, 118, 650, INK)
    line("On the LAN or over Tailscale.", 40, b + 4 * BEAT, c, 118, 770, MUTED)

    # 7.0 s. One word on red, for a second.
    d = frame(8)
    media["red"] = {"type": "solid", "color": "#D91C28"}
    add("red", c, d)
    grow = {"scale_x": keys((0, 1), (d - c, 1.04), ease={"ease": "linear"}), "scale_y": keys((0, 1), (d - c, 1.04), ease={"ease": "linear"})}
    add(text("Smaller.", 360, "#0A0203", SERIF, align="center"), c, d, [0, 290, W, 470], transform=grow)

    # 8.0 s and 11.0 s. Memory, before and after. The moon's area follows the number.
    e, g = frame(11), frame(13.5)
    rel = lambda mb: (mb / THEIRS_STREAM) ** 0.5
    swap1, swap2 = frame(9.5), frame(12.5)
    sizes = keys((0, 1), (swap1 - d, 1), (swap1 - d + 26, rel(OURS_STREAM)), (e - d - 1, rel(OURS_STREAM)), (e - d + 9, rel(THEIRS_IDLE)),
                 (swap2 - d, rel(THEIRS_IDLE)), (swap2 - d + 26, rel(OURS_IDLE)))
    t = {"opacity": keys((0, 0), (10, 1), (g - d - 8, 1), (g - d, 0), ease=SMOOTH), "scale_x": sizes, "scale_y": sizes}
    moon(d, g, 440, 590, 640, 250, t)
    x = 1000
    for start, swap, end, theirs, ours, what, where in ((d, swap1, e, THEIRS_STREAM, OURS_STREAM, "Memory while streaming", "1280 x 832 at 60 fps"),
                                                        (e, swap2, g, THEIRS_IDLE, OURS_IDLE, "Memory while idle", "open, waiting to connect")):
        line("Before", 42, start, swap, x, 190, MUTED)
        line("Moonlight", 58, start, swap, x, 246, INK, weight="semibold")
        figure(str(theirs), "MB", 300, start, swap, x - 8, 330, INK)
        line("After", 42, swap, end, x, 190, MUTED)
        line("bloodmoon", 58, swap, end, x, 246, INK, weight="semibold")
        figure(str(ours), "MB", 300, swap, end, x - 8, 330, RED)
        line(what, 50, start + 8, end, x, 740, INK)
        line(where, 44, start + 12, end, x, 808, INK)
        line("on the Linux side", 44, start + 16, end, x, 868, MUTED)

    # 13.5 s. Half a second of nothing.
    # 14.0 s. The turn.
    h, i = frame(14), frame(17)
    line("No faster.", 230, h, i, 0, 210, INK, SERIF, align="center")
    line("Just smaller.", 230, h + 2 * BEAT, i, 0, 440, RED, ITALIC, align="center")
    line("Same latency as Moonlight.", 48, h + 3 * BEAT, i, 0, 790, INK, align="center")
    line("Same speed as my Rust version.", 48, h + 4 * BEAT, i, 0, 860, INK, align="center")

    # 17.0 s. Three programs, one a beat.
    j = frame(20.5)
    for n, (name, value, unit) in enumerate((("Sender", "528", "KB"), ("Viewer", "546", "KB"), ("Launcher", "1.5", "MB"))):
        at, y = i + n * BEAT, 130 + n * 200
        line(name, 50, at, j, 124, y + 78, MUTED)
        figure(value, unit, 170, at, j, 420, y, INK)
    line("All three written", 104, i + 4 * BEAT, j, 118, 760, INK, SERIF)
    line("in Blood.", 104, i + 4 * BEAT + 4, j, 118, 880, RED, ITALIC)
    media["launcher"] = "ui-settings.png"
    card = {"type": "frame", "radius": 22, "border_width": 2, "border": [1, 1, 1, 0.14], "shadow_alpha": 0.5, "shadow_dx": 0, "shadow_dy": 18, "shadow_softness": 40}
    add("launcher", i, j, [960, 220, 880, 500], fit="cover", fit_align=[0.5, 0], effects=[card], transform=enter(i, j, rise=16, dy=0, dx=60))

    # 20.5 s. A breath.
    # 21.0 s. The name.
    k = frame(21)
    t = {"opacity": keys((0, 0), (20, 1), ease=SMOOTH), "scale_x": keys((0, 0.9), (50, 1)), "scale_y": keys((0, 0.9), (50, 1))}
    moon(k, total, 960, 270, 380, 420, t)
    hold = dict(leave=0)
    add(text("bloodmoon", 190, INK, weight="bold", align="center", tracking_em=-0.03), k, total, [0, 470, W, 250], transform=enter(k, total, dy=0, **hold))
    line("A low-latency remote desktop, written in Blood", 56, k + BEAT, total, 0, 730, INK, align="center", **hold)
    line("github.com/eiei114/bloodmoon", 50, k + 2 * BEAT, total, 0, 812, MUTED, align="center", **hold)
    line("MIT license. Film and sound made with Bloodshot.", 30, k + 3 * BEAT, total, 0, 980, MUTED, "mono", align="center", **hold)

    add("score", 0, total, video=False)
    return {"version": 1, "rate": "60", "size": [W, H], "media": media, "clips": clips}


def main():
    project = build()
    if "--check" in sys.argv:
        print("\n".join(numbers))
        return
    os.makedirs(OUT, exist_ok=True)
    path = os.path.join(OUT, "bloodmoon.json")
    json.dump(project, open(path, "w"), ensure_ascii=False, indent=1)
    print(path)


if __name__ == "__main__":
    main()
