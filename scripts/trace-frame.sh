#!/bin/sh
# Trace the elongated fronds of the narrow frame round the woodcut on a Kelmscott page.
# usage: trace-frame.sh "<scan.jpg>" <name> <WxH+X+Y>
# Fronds are found on a vein-closed mask (so each stays whole) while their outlines
# and ink cuts come from the original scan (`--detail`).
set -e
K=${K:-target/release/kelm}; O=out/trace-review
magick "$1" -crop "$3" +repage -colorspace gray -resize 300% -depth 8 pgm:$O/$2.detail.pgm
magick $O/$2.detail.pgm -threshold 50% -morphology Close Disk:5 -depth 8 pgm:$O/$2.pgm
$K trace --in $O/$2.pgm --detail $O/$2.detail.pgm --scale 3 --open 10 --min-area 0.05 --out $O/$2.json --svg $O/$2.svg 2>&1 | head -1 || true
resvg $O/$2.svg $O/$2.png
