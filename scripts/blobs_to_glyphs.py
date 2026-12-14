#!/usr/bin/env python3 -I
"""Turn `kelm trace` blobs into GlyphData records.

usage: blobs_to_glyphs.py OUT.json PREFIX MIN_ASPECT MAX_ASPECT KIND TRACE.json [TRACE.json ...] [--keep 1,2,5]
--keep lists 1-based candidate numbers (after filtering) to keep, from a review sheet.
Keeps blobs that do not touch the crop edge, are big enough, and whose long/short
axis ratio lies in [MIN_ASPECT, MAX_ASPECT]. The axis is the principal axis of the
outline; `base` is the narrower end (where a leaf joins its stem), `tip` the other.
"""
import json, math, re, sys

out, prefix, lo, hi, kind, *files = sys.argv[1:]
keep = None
if "--keep" in files:
    i = files.index("--keep")
    keep = {int(x) for x in files[i + 1].split(",")}
    files = files[:i]
lo, hi = float(lo), float(hi)
num = re.compile(r"-?\d+\.?\d*")

def subpaths(d):
    return [[(float(a), float(b)) for a, b in zip(*[iter(num.findall(s))] * 2)] for s in d.split("Z") if s.strip()]

def area(p):
    return abs(sum(p[i][0] * p[(i + 1) % len(p)][1] - p[(i + 1) % len(p)][0] * p[i][1] for i in range(len(p)))) / 2

glyphs = []
for f in files:
    tag = re.sub(r"\W+", "", f.split("/")[-1].replace(".json", ""))
    for b in json.load(open(f)):
        if b["touches_edge"]:
            continue
        subs = subpaths(b["outline"])
        if not subs:
            continue
        outer = max(subs, key=area)
        pts = outer
        n = len(pts)
        mx = sum(p[0] for p in pts) / n
        my = sum(p[1] for p in pts) / n
        sxx = sum((p[0] - mx) ** 2 for p in pts) / n
        syy = sum((p[1] - my) ** 2 for p in pts) / n
        sxy = sum((p[0] - mx) * (p[1] - my) for p in pts) / n
        th = 0.5 * math.atan2(2 * sxy, sxx - syy)
        ux, uy = math.cos(th), math.sin(th)
        along = [(p[0] - mx) * ux + (p[1] - my) * uy for p in pts]
        across = [-(p[0] - mx) * uy + (p[1] - my) * ux for p in pts]
        length = max(along) - min(along)
        width = max(across) - min(across)
        if kind == "leaf" and (width <= 0 or not (lo <= length / width <= hi) or length < 10):
            continue
        def end_width(lo_a, hi_a):
            vals = [c for a, c in zip(along, across) if lo_a <= a <= hi_a]
            return (max(vals) - min(vals)) if vals else 0.0
        if kind != "leaf":
            # Flowers: `face` is seen head-on (base = centre, tip on the rim);
            # `side` has its stalk at the bottom of the box.
            xs = [p[0] for p in pts]; ys = [p[1] for p in pts]
            cx, cy = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2
            r = max(max(xs) - min(xs), max(ys) - min(ys)) / 2
            base, tip = ([cx, cy], [cx, cy - r]) if kind == "face" else ([cx, max(ys)], [cx, min(ys)])
            glyphs.append({"name": f"{prefix}-{len(glyphs) + 1}", "kind": kind, "outline": b["outline"], "veins": b["veins"],
                           "detail": "", "detail_width": 0.0, "base": [round(v, 2) for v in base], "tip": [round(v, 2) for v in tip], "src": tag})
            continue
        a0, a1 = min(along), max(along)
        w0 = end_width(a0, a0 + 0.25 * length)
        w1 = end_width(a1 - 0.25 * length, a1)
        # base = narrower end; its point is the outline extreme there
        if w0 <= w1:
            bi, ti = along.index(a0), along.index(a1)
        else:
            bi, ti = along.index(a1), along.index(a0)
        glyphs.append({
            "name": f"{prefix}-{len(glyphs) + 1}",
            "kind": kind,
            "outline": b["outline"],
            "veins": b["veins"],
            "detail": "",
            "detail_width": 0.0,
            "base": [round(pts[bi][0], 2), round(pts[bi][1], 2)],
            "tip": [round(pts[ti][0], 2), round(pts[ti][1], 2)],
            "src": tag,
            "aspect": round(length / width, 2),
        })
if keep is not None:
    glyphs = [g for i, g in enumerate(glyphs, 1) if i in keep]
    for i, g in enumerate(glyphs, 1):
        g["name"] = f"{prefix}-{i}"
json.dump({"source": "Kelmscott Chaucer (1896), traced with `kelm trace` (scripts/trace-frame.sh, trace-roses.sh)", ("leaves" if kind == "leaf" else "flowers"): glyphs}, open(out, "w"), indent=1)
print(f"{len(glyphs)} glyphs -> {out}")
