#!/usr/bin/env python3
"""Example pages built from the three rule sets: scroll borders, wave frames
and rules, with filled panels where a woodcut would sit, and code set in
Kelmscott Mono.

Every border and panel is rendered by `kelm` at its own size and nested
into one SVG; resvg rasterises it with the font file.

usage: compose_pages.py [names...]
"""
import html
import os
import re
import subprocess
import sys

KELM = "target/release/kelm"
OUT = "out/pages"
FONT = os.path.expanduser("~/Library/Fonts/KelmscottMono.otf")
FAMILY = "Kelmscott Mono"
INK = "#0b0a08"
PAPER = "#f3ecd8"

CODE = open("crates/kelm-core/src/stem.rs").read().split("\n")[52:82]


def border(x, y, w, h, species, margin, seed, book=False, tier=None, margins=None):
    return dict(kind="border", x=x, y=y, w=w, h=h, species=species, margin=margin, seed=seed, book=book, tier=tier, margins=margins)


def panel(x, y, w, h, species, unit, seed, density=1.0):
    return dict(kind="panel", x=x, y=y, w=w, h=h, species=species, unit=unit, seed=seed, density=density)


def render(p, path):
    if p["kind"] == "panel":
        args = [KELM, "panel", "--width", str(p["w"]), "--height", str(p["h"]), "--unit", str(p["unit"]), "--species", p["species"], "--seed", str(p["seed"]), "--density", str(p["density"]), "--out", path]
    else:
        args = [KELM, "render", "--width", str(p["w"]), "--height", str(p["h"]), "--species", p["species"], "--seed", str(p["seed"]), "--out", path]
        if p["margins"]:
            args += ["--margins", ",".join(str(v) for v in p["margins"])]
        elif p["book"]:
            args += ["--margin", str(p["margin"])]
        else:
            m = p["margin"]
            args += ["--margins", f"{m},{m},{m},{m}"]
        if p["tier"]:
            args += ["--tier", p["tier"]]
    subprocess.run(args, check=True, capture_output=True)
    return open(path).read()


def embed(svg, p, idx):
    head, body = svg.split(">", 1)
    body = body[: body.rfind("</svg>")]
    attrs = dict(re.findall(r'([\w:-]+)="([^"]*)"', head))
    tier = attrs.get("data-tier", "")
    for k in ("xmlns", "viewBox", "width", "height", "class", "x", "y"):
        attrs.pop(k, None)
    body = body.replace('id="kelm-foliage"', f'id="kelm-foliage-{idx}"').replace("url(#kelm-foliage)", f"url(#kelm-foliage-{idx})")
    attr_s = " ".join(f'{k}="{v}"' for k, v in attrs.items())
    return f'<svg x="{p["x"]}" y="{p["y"]}" width="{p["w"]}" height="{p["h"]}" viewBox="0 0 {p["w"]} {p["h"]}" {attr_s}>{body}</svg>', tier


def inner(p, gap):
    """Content rectangle of a border, inset by its margins plus a gutter."""
    if p["margins"]:
        t, r, b, l = p["margins"]
    else:
        t = r = l = p["margin"]
        b = p["margin"] * (1.4 if p["book"] else 1.0)
    return (p["x"] + l + gap, p["y"] + t + gap, p["w"] - l - r - 2 * gap, p["h"] - t - b - 2 * gap)


def text(x, y, s, size, anchor="start", opacity=1.0, spacing=0):
    return (
        f'<text x="{x:.1f}" y="{y:.1f}" font-family="{FAMILY}" font-size="{size}" fill="{PAPER}" '
        f'fill-opacity="{opacity}" text-anchor="{anchor}" letter-spacing="{spacing}" xml:space="preserve">{html.escape(s)}</text>'
    )


def code(x, y, w, h, size=13, lines=None):
    """Code in Kelmscott Mono: paper for code, dimmer paper for comments.
    Lines are clipped to the column width in characters."""
    lines = lines or CODE
    lh = size * 1.55
    cols = int(w / (size * 0.6))
    n = int(h / lh)
    out = []
    for i, line in enumerate(lines[:n]):
        line = line.rstrip()[:cols]
        op = 0.5 if line.lstrip().startswith("//") else 0.92
        out.append(text(x, y + size + i * lh, line, size, opacity=op))
    return "".join(out)


def compose(name, W, H, parts, extras=""):
    parts_dir = os.path.join(OUT, "parts", name)
    os.makedirs(parts_dir, exist_ok=True)
    pieces = []
    tiers = []
    for i, p in enumerate(parts):
        svg = render(p, os.path.join(parts_dir, f"{i}-{p['species']}.svg"))
        piece, tier = embed(svg, p, i)
        pieces.append(piece)
        tiers.append(f"{p['species']}:{tier or p['kind']}")
    doc = (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}">'
        f'<rect width="100%" height="100%" fill="{INK}"/>' + "".join(pieces) + extras + "</svg>"
    )
    path = os.path.join(OUT, f"{name}.svg")
    open(path, "w").write(doc)
    subprocess.run(["resvg", "--use-font-file", FONT, path, path[:-4] + ".png"], check=True)
    print("wrote", path, " ".join(tiers))


LAYOUTS = {}


def layout(fn):
    LAYOUTS[fn.__name__] = fn
    return fn


@layout
def tiers():
    """One frame at five band widths: the rule set changes with the width."""
    W = 1500
    cases = [(8, "rules"), (22, "wave"), (34, "wave"), (56, "scroll"), (92, "scroll")]
    H = 40 + sum(2 * m + 150 + 30 for m, _ in cases)
    parts = []
    extras = ""
    y = 40
    for m, _ in cases:
        h = 2 * m + 150
        parts.append(border(60, y, W - 120, h, "grapevine", m, 3))
        extras += text(W / 2, y + h / 2 + 5, f"margin {m}px", 14, anchor="middle", opacity=0.55, spacing=3)
        y += h + 30
    compose("tiers", W, H, parts, extras)


@layout
def chaucer_page():
    """A page in the Chaucer manner: scroll border, a wave-framed title
    block, a filled panel where the woodcut sits, code in two columns."""
    W, H = 1100, 1500
    outer = border(0, 0, W, H, "grapevine-kelmscott", 80, 11, book=True)
    ix, iy, iw, ih = inner(outer, 22)
    title = border(round(ix), round(iy), round(iw), 108, "rose", 24, 21)
    tx, ty, tw, th = inner(title, 0)
    extras = text(tx + tw / 2, ty + th / 2 + 7, "HERE BEGINNETH THE BORDER", 22, anchor="middle", spacing=4)
    py = iy + 108 + 26
    ps = round(iw * 0.6)
    pan = panel(round(ix + (iw - ps) / 2), round(py), ps, ps, "acanthus-kelmscott", 60, 31)
    cy = py + ps + 34
    ch = iy + ih - cy
    extras += code(ix + 6, cy, iw - 12, ch, 12.5)
    compose("chaucer-page", W, H, [outer, title, pan], extras)


@layout
def docs_desktop():
    """Desktop documentation page: scroll border, wave-framed nav strip,
    wave-framed code block, a filled panel as the figure."""
    W, H = 1920, 1200
    outer = border(0, 0, W, H, "acanthus-kelmscott", 64, 12)
    ix, iy, iw, ih = inner(outer, 20)
    nav = border(round(ix), round(iy), round(iw), 72, "rose", 20, 22)
    nx, ny, nw, nh = inner(nav, 0)
    extras = ""
    for i, item in enumerate(["KELM", "BORDERS", "PANELS", "SPECIES", "PLAYGROUND"]):
        extras += text(nx + 24 + i * 180, ny + nh / 2 + 5, item, 14, spacing=3, opacity=0.9 if i == 0 else 0.6)
    by = iy + 72 + 24
    bh = ih - 72 - 24
    pw = 520
    codeb = border(round(ix), round(by), round(iw - pw - 24), round(bh), "grapevine", 26, 32)
    cx, cy, cw, ch = inner(codeb, 28)
    extras += text(cx, cy + 20, "// crates/kelm-core/src/stem.rs", 14, opacity=0.5)
    extras += code(cx, cy + 44, cw, ch - 44, 15)
    pan = panel(round(ix + iw - pw), round(by), pw, pw, "grapevine", 72, 42)
    cap = border(round(ix + iw - pw), round(by + pw + 24), pw, round(bh - pw - 24), "rose", 18, 52)
    kx, ky, kw, kh = inner(cap, 16)
    extras += text(kx + kw / 2, ky + kh / 2 + 5, "FIG. 1  SPIRAL SPACE FILLING", 13, anchor="middle", spacing=2, opacity=0.7)
    compose("docs-desktop", W, H, [outer, nav, codeb, pan, cap], extras)


@layout
def phone():
    """The same page on a phone: the outer border is now a wave frame, the
    figure a small panel, the code a single column."""
    W, H = 390, 844
    outer = border(0, 0, W, H, "acanthus-kelmscott", 22, 12)
    ix, iy, iw, ih = inner(outer, 14)
    extras = text(ix + iw / 2, iy + 26, "KELM", 16, anchor="middle", spacing=4)
    pan = panel(round(ix + (iw - 260) / 2), round(iy + 48), 260, 260, "grapevine", 44, 42)
    cy = iy + 48 + 260 + 22
    codeb = border(round(ix), round(cy), round(iw), round(iy + ih - cy), "grapevine", 16, 32)
    cx, cy2, cw, ch = inner(codeb, 14)
    extras += code(cx, cy2, cw, ch, 8.5)
    compose("phone", W, H, [outer, pan, codeb], extras)


@layout
def tablet():
    """Tablet: the outer border sits just under the wave threshold, the
    inner code frame well under it."""
    W, H = 834, 1194
    outer = border(0, 0, W, H, "grapevine", 42, 13, book=True)
    ix, iy, iw, ih = inner(outer, 18)
    title = border(round(ix), round(iy), round(iw), 84, "rose", 20, 23)
    tx, ty, tw, th = inner(title, 0)
    extras = text(tx + tw / 2, ty + th / 2 + 6, "THE WAVE RULE SET", 18, anchor="middle", spacing=4)
    py = iy + 84 + 22
    ps = 300
    pan = panel(round(ix), round(py), ps, ps, "rose", 50, 43)
    extras += code(ix + ps + 26, py + 4, iw - ps - 26, ps, 11.5, CODE[:15])
    cy = py + ps + 22
    codeb = border(round(ix), round(cy), round(iw), round(iy + ih - cy), "grapevine-kelmscott", 20, 33)
    cx, cy2, cw, ch = inner(codeb, 18)
    extras += code(cx, cy2, cw, ch, 12, CODE[15:])
    compose("tablet", W, H, [outer, title, pan, codeb], extras)


@layout
def panels():
    """Filled panels alone: four species, two sizes, same seed."""
    W, H = 1500, 760
    parts = []
    extras = ""
    x = 30
    for sp in ["grapevine", "grapevine-kelmscott", "acanthus-kelmscott", "rose"]:
        parts.append(panel(x, 30, 340, 340, sp, 56, 7))
        parts.append(panel(x, 400, 340, 300, sp, 36, 7))
        extras += text(x + 170, 730, sp.upper(), 13, anchor="middle", spacing=3, opacity=0.6)
        x += 370
    compose("panels", W, H, parts, extras)


@layout
def panel_density():
    """The same panel at three densities: the spirals show through as the
    loose fill thins."""
    W, H = 1500, 560
    parts = []
    extras = ""
    for i, d in enumerate([1.0, 0.45, 0.15]):
        parts.append(panel(30 + i * 490, 30, 460, 460, "grapevine", 64, 9, density=d))
        extras += text(30 + i * 490 + 230, 530, f"DENSITY {d}", 13, anchor="middle", spacing=3, opacity=0.6)
    compose("panel-density", W, H, parts, extras)


if __name__ == "__main__":
    names = [a for a in sys.argv[1:] if a in LAYOUTS] or list(LAYOUTS)
    os.makedirs(OUT, exist_ok=True)
    for n in names:
        LAYOUTS[n]()
