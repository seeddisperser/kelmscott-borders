#!/usr/bin/env python3
"""Compose nested kelm borders into example surfaces.

Each layout is a list of panels. A panel is rendered with `kelm render` at
its own size, margin and species, then embedded as a nested <svg> at its
position. Panels are listed outermost first so inner panels paint over the
ground of the ones they sit in.

usage: compose_nested.py [--kelm path] [--out dir] [names...]
"""
import os
import re
import subprocess
import sys

KELM = "target/release/kelm"
OUT = "out/nested"
INK = "#0b0a08"
PAPER = "#f3ecd8"


def panel(x, y, w, h, species, margin, seed, book=False, margins=None):
    return dict(x=x, y=y, w=w, h=h, species=species, margin=margin, seed=seed, book=book, margins=margins)


def render(p, path):
    args = [KELM, "render", "--width", str(p["w"]), "--height", str(p["h"]), "--species", p["species"], "--seed", str(p["seed"]), "--out", path]
    if p["margins"]:
        args += ["--margins", ",".join(str(v) for v in p["margins"])]
    elif p["book"]:
        args += ["--margin", str(p["margin"])]
    else:
        m = p["margin"]
        args += ["--margins", f"{m},{m},{m},{m}"]
    subprocess.run(args, check=True, capture_output=True)
    return open(path).read()


def embed(svg, p, idx):
    head, body = svg.split(">", 1)
    body = body[: body.rfind("</svg>")]
    attrs = dict(re.findall(r'([\w:-]+)="([^"]*)"', head))
    for k in ("xmlns", "viewBox", "width", "height", "class", "x", "y"):
        attrs.pop(k, None)
    body = body.replace('id="kelm-foliage"', f'id="kelm-foliage-{idx}"').replace("url(#kelm-foliage)", f"url(#kelm-foliage-{idx})")
    attr_s = " ".join(f'{k}="{v}"' for k, v in attrs.items())
    return f'<svg x="{p["x"]}" y="{p["y"]}" width="{p["w"]}" height="{p["h"]}" viewBox="0 0 {p["w"]} {p["h"]}" {attr_s}>{body}</svg>'


def text_lines(x, y, w, h, n, label=None):
    """Faint paper rules standing in for a column of type."""
    out = []
    step = h / (n + 1)
    for i in range(n):
        ly = y + step * (i + 1)
        lw = w * (0.92 if i % 5 != 4 else 0.6)
        out.append(f'<rect x="{x}" y="{ly:.1f}" width="{lw:.1f}" height="2" fill="{PAPER}" opacity="0.22"/>')
    if label:
        out.append(f'<text x="{x + w / 2}" y="{y + h / 2}" fill="{PAPER}" opacity="0.5" font-family="ui-monospace,monospace" font-size="18" letter-spacing="3" text-anchor="middle">{label}</text>')
    return "".join(out)


def compose(name, W, H, panels, extras=""):
    parts_dir = os.path.join(OUT, "parts", name)
    os.makedirs(parts_dir, exist_ok=True)
    pieces = []
    for i, p in enumerate(panels):
        svg = render(p, os.path.join(parts_dir, f"{i}-{p['species']}.svg"))
        pieces.append(embed(svg, p, i))
    doc = (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}">'
        f'<rect width="100%" height="100%" fill="{INK}"/>' + "".join(pieces) + extras + "</svg>"
    )
    path = os.path.join(OUT, f"{name}.svg")
    open(path, "w").write(doc)
    subprocess.run(["resvg", path, path[:-4] + ".png"], check=True)
    print("wrote", path)


def inner(p, gap):
    """Content rectangle of a panel, inset by its margins plus a gutter."""
    if p["margins"]:
        t, r, b, l = p["margins"]
    else:
        t = r = l = p["margin"]
        b = p["margin"] * (1.4 if p["book"] else 1.0)
    return (p["x"] + l + gap, p["y"] + t + gap, p["w"] - l - r - 2 * gap, p["h"] - t - b - 2 * gap)


LAYOUTS = {}


def layout(fn):
    LAYOUTS[fn.__name__] = fn
    return fn


@layout
def opening_spread():
    """Two-page opening in the Chaucer manner: one acanthus border round the
    spread, a picture frame of roses on the verso, a vine-bordered text block
    on the recto with a small rose cartouche for the title."""
    W, H = 1800, 1200
    outer = panel(0, 0, W, H, "acanthus-kelmscott", 88, 11, book=True)
    ix, iy, iw, ih = inner(outer, 26)
    gutter = 40
    pw = (iw - gutter) / 2
    # verso: picture frame
    verso = panel(ix, iy, round(pw), ih, "rose", 44, 21)
    # recto: text block with a title cartouche
    rx = ix + pw + gutter
    recto = panel(round(rx), iy, round(pw), ih, "grapevine-kelmscott", 40, 31)
    cx, cy, cw, ch = inner(recto, 22)
    cart = panel(round(cx), round(cy), round(cw), 150, "rose", 22, 41)
    # text rules in the recto below the cartouche
    tx, ty, tw, th = cx + 20, cy + 150 + 40, cw - 40, ch - 150 - 60
    extras = text_lines(tx, ty, tw, th, 22)
    vx, vy, vw, vh = inner(verso, 0)
    extras += text_lines(vx, vy, vw, vh, 0, "WOODCUT")
    compose("opening-spread", W, H, [outer, verso, recto, cart], extras)


@layout
def three_deep():
    """Concentric rings: acanthus, then grapevine, then rose, each narrower."""
    W, H = 1500, 1050
    outer = panel(0, 0, W, H, "acanthus-kelmscott", 84, 12, book=True)
    x, y, w, h = inner(outer, 28)
    mid = panel(round(x), round(y), round(w), round(h), "grapevine", 46, 22)
    x, y, w, h = inner(mid, 22)
    core = panel(round(x), round(y), round(w), round(h), "rose", 26, 32)
    x, y, w, h = inner(core, 30)
    compose("three-deep", W, H, [outer, mid, core], text_lines(x, y, w, h, 12))


@layout
def workspace():
    """An editor window: vine round the whole, roses on the sidebar, traced
    vine leaves on the editor, acanthus on the terminal strip."""
    W, H = 1920, 1200
    outer = panel(0, 0, W, H, "grapevine", 60, 13)
    ix, iy, iw, ih = inner(outer, 22)
    g = 26
    sw = 380
    side = panel(round(ix), round(iy), sw, round(ih), "rose", 26, 23)
    ex = ix + sw + g
    ew = iw - sw - g
    th = 260
    editor = panel(round(ex), round(iy), round(ew), round(ih - th - g), "grapevine-kelmscott", 36, 33)
    term = panel(round(ex), round(iy + ih - th), round(ew), th, "acanthus-kelmscott", 28, 43)
    x, y, w, h = inner(editor, 24)
    extras = text_lines(x, y, w, h, 26)
    x, y, w, h = inner(side, 16)
    extras += text_lines(x, y, w, h, 18)
    x, y, w, h = inner(term, 12)
    extras += text_lines(x, y, w, h, 5)
    compose("workspace", W, H, [outer, side, editor, term], extras)


@layout
def gallery():
    """Asymmetric cascade: one big vine-framed panel, a rose-framed column
    of squares, and a wide traced-vine strip along the foot."""
    W, H = 1600, 1100
    outer = panel(0, 0, W, H, "acanthus-kelmscott", 72, 14, book=True)
    ix, iy, iw, ih = inner(outer, 24)
    g = 24
    colw = 300
    footh = 220
    big = panel(round(ix), round(iy), round(iw - colw - g), round(ih - footh - g), "grapevine", 40, 24)
    n = 3
    sq = (ih - footh - g - g * (n - 1)) / n
    col = []
    for i in range(n):
        col.append(panel(round(ix + iw - colw), round(iy + i * (sq + g)), colw, round(sq), "rose", 22, 50 + i))
    foot = panel(round(ix), round(iy + ih - footh), round(iw), footh, "grapevine-kelmscott", 30, 34)
    x, y, w, h = inner(big, 20)
    extras = text_lines(x, y, w, h, 0, "PLATE")
    compose("gallery", W, H, [outer, big, *col, foot], extras)


@layout
def title_page():
    """Portrait title page: traced vine round the leaf, acanthus round the
    text block, a rose cartouche for the title and a small colophon frame."""
    W, H = 1100, 1500
    outer = panel(0, 0, W, H, "grapevine-kelmscott", 76, 15, book=True)
    ix, iy, iw, ih = inner(outer, 24)
    block = panel(round(ix), round(iy), round(iw), round(ih), "acanthus-kelmscott", 44, 25, book=True)
    bx, by, bw, bh = inner(block, 20)
    cart = panel(round(bx + bw * 0.1), round(by + 30), round(bw * 0.8), 200, "rose", 26, 35)
    colo = panel(round(bx + bw * 0.25), round(by + bh - 170), round(bw * 0.5), 150, "rose", 22, 45)
    x, y, w, h = bx + 30, by + 30 + 200 + 50, bw - 60, bh - 200 - 170 - 120
    extras = text_lines(x, y, w, h, 16)
    cx, cy, cw, ch = inner(cart, 0)
    extras += text_lines(cx, cy, cw, ch, 0, "TITLE")
    compose("title-page", W, H, [outer, block, cart, colo], extras)


if __name__ == "__main__":
    args = sys.argv[1:]
    if "--kelm" in args:
        KELM = args[args.index("--kelm") + 1]
    names = [a for a in args if a in LAYOUTS] or list(LAYOUTS)
    os.makedirs(OUT, exist_ok=True)
    for n in names:
        LAYOUTS[n]()
