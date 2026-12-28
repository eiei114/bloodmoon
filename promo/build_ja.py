#!/usr/bin/env python3
"""Writes promo/out/bloodmoon-ja.json, a Bloodshot project: the earlier, Japanese introduction of bloodmoon,
21 seconds, 1920x1080 at 60 fps, no sound. The film with sound is build.py. The type is large on purpose: most people see it on a phone.

    python3 promo/build_ja.py
    cd <a checkout of anomalyco/bloodshot, after ./scripts/bloodshot setup>
    ./scripts/bloodshot project render <this repo>/promo/out/bloodmoon-ja.json -o <this repo>/promo/out/bloodmoon-ja.mp4

The second scene shows two screenshots of the launcher. That is the place for footage of a stream:
with --footage FILE (H.264 in MP4 or MOV, about 3:2) the footage takes the place of the screenshots.
"""
import json, os, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "promo", "out")
W, H = 1920, 1080
INK, MUTED, RED, GROUND, GREY = "#F4F1EA", "#A8A29E", "#DC1F3A", "#0E0E0E", "#57524F"
OUTEASE = {"ease": "bezier", "bezier": [0.16, 1, 0.3, 1]}
SMOOTH = {"ease": "smooth"}
LEAVE = 14  # frames an element takes to fade out at the end of its scene

media, clips = {}, []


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
    clip = {"id": "c%02d" % len(clips), "track": len(clips), "src": src, "at": int(at), "in": 0, "duration": int(end - at)}
    if rect:
        clip["rect"] = [int(v) // 2 * 2 for v in rect]
    clip.update(fields)
    clips.append(clip)
    return clip


def enter(at, end, rise=18, dy=26, dx=0):
    """Fade and slide in at 'at', stay, fade out so that it is gone at 'end'."""
    d = end - at
    t = {"opacity": keys((0, 0), (rise, 1), (d - LEAVE, 1), (d, 0))}
    if dy:
        t["ty"] = keys((0, dy), (rise, 0))
    if dx:
        t["tx"] = keys((0, dx), (rise, 0))
    return t


def text(name, string, size, color=INK, weight="bold", align="left", **more):
    media[name] = dict({"type": "text", "text": string, "size": size, "color": color, "weight": weight, "align": align}, **more)
    return name


def reveal(frames=30):
    """Letters rise into place from left to right."""
    return {"ty": 34, "opacity": 0, "selector": {"shape": "ramp_up", "end": 0.4, "offset": keys((0, -0.4), (frames, 1), ease=SMOOTH)}}


def line(name, string, size, at, end, rect, color=INK, weight="bold", align="left", dy=26, **more):
    return add(text(name, string, size, color, weight, align, **more), at, end, rect, transform=enter(at, end, dy=dy))


def bar(name, color, at, end, x, y, width, height, grow=40):
    media[name] = {"type": "solid", "color": color, "radius": 12}
    d = end - at
    t = {"scale_x": keys((0, 0.001), (grow, 1)), "anchor_x": x, "opacity": keys((0, 1), (d - LEAVE, 1), (d, 0), ease=SMOOTH)}
    return add(name, at, end, [x, y, width, height], transform=t)


def build(footage=None):
    s1, s2, s3, s4, s5, total = 0, 180, 480, 800, 1070, 1270
    media["ground"] = {"type": "solid", "color": GROUND}
    add("ground", 0, total)
    # A few embers drifting up, all through the film.
    media["embers"] = {"type": "particles", "seed": 7, "rate": 10, "life_ms": 5200, "life_random": 0.4, "shape": "box", "origin": [0.5, 1.02],
                       "extent": [980, 10], "angle": -90, "spread": 16, "speed": 70, "speed_random": 0.6, "drag": 0.05,
                       "color": "#DC1F3A", "end_color": "#DC1F3A00", "size": [4, 5, 1], "fade": [0, 0.6, 0], "fade_at": 0.2, "blend": "add"}
    add("embers", 0, total, transform={"opacity": 0.6})
    media["moon"] = "moon.png"

    # 1. The moon and the name.
    end = s2 - 8
    t = enter(s1, end, rise=30, dy=0)
    t["scale_x"] = keys((0, 0.8), (46, 1), (end - LEAVE, 1), (end, 1.05))
    t["scale_y"] = keys((0, 0.8), (46, 1), (end - LEAVE, 1), (end, 1.05))
    add("moon", s1, end, [650, 60, 620, 620], transform=t)
    media["name"] = {"type": "text", "text": "bloodmoon", "size": 196, "color": INK, "weight": "bold", "align": "center", "tracking_em": -0.03, "animator": reveal(34)}
    add("name", s1 + 22, end, [160, 650, 1600, 250], transform=enter(s1 + 22, end, rise=1, dy=0))
    line("tag", "Sunshine+Moonlightを自作に置き換えた", 62, s1 + 62, end, [160, 890, 1600, 100], MUTED, "medium", "center")

    # 2. What it is, beside the launcher (or footage of a stream).
    end = s3 - 8
    line("h2", "MacをLinuxから操作する", 72, s2, end, [100, 250, 900, 120])
    line("p21", "映像と音声とキーボードと", 48, s2 + 26, end, [100, 400, 900, 80], MUTED, "medium")
    line("p22", "マウスが通る", 48, s2 + 34, end, [100, 472, 900, 80], MUTED, "medium")
    line("p23", "送信も表示もランチャーも", 48, s2 + 60, end, [100, 590, 900, 80], MUTED, "medium")
    line("p24", "全部Blood製", 92, s2 + 84, end, [100, 680, 900, 140], RED)
    card = [990, 246, 850, 566]
    frame = {"type": "frame", "radius": 22, "border_width": 2, "border": [1, 1, 1, 0.14], "shadow_alpha": 0.5, "shadow_dx": 0, "shadow_dy": 18, "shadow_softness": 40}
    if footage:
        media["footage"] = footage
        add("footage", s2 + 8, end, card, fit="cover", audio=False, effects=[frame], transform=enter(s2 + 8, end, rise=24, dy=0, dx=70))
    else:
        media["shot1"] = "ui-computers.png"
        media["shot2"] = "ui-settings.png"
        half = s2 + 8 + (end - s2 - 8) // 2
        add("shot1", s2 + 8, half + 10, card, fit="cover", effects=[frame], transform=enter(s2 + 8, half + 10, rise=24, dy=0, dx=70))
        add("shot2", half - 8, end, card, fit="cover", effects=[frame], transform=enter(half - 8, end, rise=18, dy=0))

    # 3. The numbers, to one scale: a megabyte is 14 pixels.
    end = s4 - 8
    per_mb = 1500 / 106
    line("h3", "手元の実測", 44, s3, end, [150, 70, 900, 70], MUTED, "medium")
    for i, (title, theirs, ours, y, at) in enumerate([("配信中のメモリ", 106, 45, 160, s3 + 8), ("待機中のメモリ", 91, 35, 500, s3 + 100)]):
        line("r%dt" % i, title, 60, at, end, [150, y, 1200, 90])
        bar("r%da" % i, GREY, at + 10, end, 150, y + 96, theirs * per_mb, 84)
        line("r%dal" % i, "Moonlight  %dMB" % theirs, 48, at + 24, end, [180, y + 106, 900, 70], INK, "medium", dy=0)
        bar("r%db" % i, RED, at + 32, end, 150, y + 196, ours * per_mb, 84)
        line("r%dbl" % i, "bloodmoon  %dMB" % ours, 48, at + 46, end, [180, y + 206, 900, 70], INK, "bold", dy=0)
    line("f3", "遅延は同じくらい", 60, s3 + 196, end, [150, 880, 1500, 90], MUTED, "medium")

    # 4. Rust and Blood.
    end = s5 - 8
    line("h4", "RustとBloodで交互に3回書き直した", 70, s4, end, [150, 110, 1650, 110])
    bar("b4r", GREY, s4 + 30, end, 150, 280, 1300, 92)
    line("b4rl", "Rust", 54, s4 + 44, end, [184, 290, 500, 76], INK, "bold", dy=0)
    bar("b4b", RED, s4 + 44, end, 150, 400, 1300, 92)
    line("b4bl", "Blood", 54, s4 + 58, end, [184, 410, 500, 76], INK, "bold", dy=0)
    line("p41", "速さもメモリも同じ", 76, s4 + 84, end, [150, 560, 1650, 110])
    line("p42", "効いたのは言語じゃなく設計", 62, s4 + 122, end, [150, 690, 1650, 100], MUTED, "medium")
    line("p43", "Rust版は消してBlood版にそろえた", 56, s4 + 170, end, [150, 850, 1650, 90], RED, "medium")

    # 5. Where to find it.
    end = total
    t = enter(s5, end + LEAVE, rise=26, dy=0)
    t["scale_x"] = keys((0, 0.9), (36, 1))
    t["scale_y"] = keys((0, 0.9), (36, 1))
    add("moon", s5, end, [130, 270, 540, 540], transform=t)
    media["name5"] = {"type": "text", "text": "bloodmoon", "size": 170, "color": INK, "weight": "bold", "align": "left", "tracking_em": -0.03, "animator": reveal(30)}
    add("name5", s5 + 12, end, [720, 290, 1180, 220], transform={"opacity": 1})
    stay = lambda at, **k: enter(at, end + LEAVE, **k)
    add(text("url", "github.com/eiei114/bloodmoon", 58, RED, "medium"), s5 + 40, end, [728, 510, 1180, 90], transform=stay(s5 + 40))
    add(text("sz", "送信528KB  表示546KB  ランチャー1.5MB", 44, MUTED, "medium"), s5 + 58, end, [728, 630, 1180, 70], transform=stay(s5 + 58))
    add(text("made", "Bloodで書いたMoonlight", 44, MUTED, "medium"), s5 + 74, end, [728, 700, 1180, 70], transform=stay(s5 + 74))
    return {"version": 1, "rate": "60", "size": [W, H], "media": media, "clips": clips}


def main():
    footage = None
    if "--footage" in sys.argv:
        footage = os.path.abspath(sys.argv[sys.argv.index("--footage") + 1])
    os.makedirs(OUT, exist_ok=True)
    # The pictures the project names lie beside it: the moon rendered from its SVG, the screenshots copied.
    moon = os.path.join(OUT, "moon.svg")
    src = open(os.path.join(ROOT, "docs", "brand", "bloodmoon-icon.svg")).read()
    src = src.replace('viewBox="0 0 1024 1024"', 'viewBox="62 62 900 900"').replace('<rect width="1024" height="1024" rx="224" fill="url(#bg)"/>\n', "")
    open(moon, "w").write(src)
    subprocess.run(["sips", "-s", "format", "png", moon, "--out", os.path.join(OUT, "moon.png")], check=True, stdout=subprocess.DEVNULL)
    for name in ("ui-computers.png", "ui-settings.png"):
        subprocess.run(["cp", os.path.join(ROOT, "docs", name), os.path.join(OUT, name)], check=True)
    path = os.path.join(OUT, "bloodmoon-ja.json")
    json.dump(build(footage), open(path, "w"), ensure_ascii=False, indent=1)
    print(path)


if __name__ == "__main__":
    main()
