#!/usr/bin/env python3 -I
"""Strip foliage layers from a kelm SVG, leaving frame, stem and branches (skeleton view)."""
import re, sys
s = open(sys.argv[1]).read()
for cls in ("kelm-foliage", "kelm-under", "kelm-over", "kelm-bloom"):
    s = re.sub(r'<g class="%s">.*?</g>' % cls, "", s, flags=re.S)
open(sys.argv[2], "w").write(s)
