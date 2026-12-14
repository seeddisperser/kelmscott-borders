#!/bin/sh
# Find the big face-on roses in a wide border strip.
# usage: trace-roses.sh "<scan.jpg>" <name> <WxH+X+Y>
set -e
K=${K:-target/release/kelm}; O=out/trace-review
magick "$1" -crop "$3" +repage -colorspace gray -resize 200% -depth 8 pgm:$O/$2.detail.pgm
magick $O/$2.detail.pgm -threshold 50% -morphology Close Disk:5 -depth 8 pgm:$O/$2.pgm
$K trace --in $O/$2.pgm --detail $O/$2.detail.pgm --scale 2 --open 22 --min-area 0.3 --out $O/$2.json --svg $O/$2.svg 2>&1 | head -1 || true
resvg $O/$2.svg $O/$2.png
