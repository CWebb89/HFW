#!/usr/bin/env python3
"""What class does the layer below a tagged bridge area print under each bead?

The question that separates a span from solid fill over sparse is *not* how deep
the tagged region is (docs/BUGS.md, B-7 §2): it is what the layer below actually
printed where the bead rests. This samples every bead on the tagged layer, finds
the nearest extrusion on the layer directly below, and reports that layer's
';TYPE:' class. Reference files are reported the same way at the same z, so the
class this engine chose can be read beside the class both references chose.

    python3 scripts/oracle.py fixtures/cube.stl --keep        # writes all three files
    python3 scripts/tag-below.py /tmp/hfw-oracle-*/hfw.gcode 19.2 \
        /tmp/hfw-oracle-*/prusa.gcode /tmp/hfw-oracle-*/orca.gcode

A bead whose nearest extrusion is further than 0.5 mm away reports "None": on a
layer over sparse fill that is the 2.7 mm gap between infill lines, which is
supporting nothing and is exactly what an internal bridge is for.
"""

import collections
import math
import sys

# How close an extrusion must be for its class to be "what is under the bead".
REACH = 0.5
# Sampling interval along a bead, in millimetres.
STEP = 0.5


def parse(path):
    """{rounded z: [(class, x0, y0, x1, y1), ...]}, translated to a common origin.

    The three slicers place the same model at different bed coordinates, so each
    file is shifted by its own bounding box; without that the nearest extrusion to
    a bead is always on the other side of the bed.
    """
    layers = collections.OrderedDict()
    z = None
    kind = "none"
    px = py = None
    for line in open(path, errors="replace"):
        text = line.strip()
        if text.startswith(";Z:"):
            try:
                z = round(float(text[3:]), 3)
            except ValueError:
                pass
            layers.setdefault(z, [])
            continue
        if text.startswith(";TYPE:"):
            kind = text[6:].strip()
            continue
        if text.startswith(";"):
            continue
        body = text.split(";")[0].strip()
        if not body.startswith("G1"):
            continue
        x = y = None
        e = 0.0
        for token in body.split()[1:]:
            key = token[:1].upper()
            try:
                value = float(token[1:])
            except ValueError:
                continue
            if key == "X":
                x = value
            elif key == "Y":
                y = value
            elif key == "E":
                e = value
        if x is None or y is None:
            continue
        if e > 0 and z is not None and px is not None:
            layers[z].append((kind, px, py, x, y))
        px, py = x, y
    segs = [s for layer in layers.values() for s in layer]
    if segs:
        ox = min(min(s[1], s[3]) for s in segs)
        oy = min(min(s[2], s[4]) for s in segs)
        for key in layers:
            layers[key] = [
                (k, x0 - ox, y0 - oy, x1 - ox, y1 - oy)
                for k, x0, y0, x1, y1 in layers[key]
            ]
    return layers


def index(segs, cell=1.0):
    """Bucket extrusion segments on a coarse grid so a nearest lookup is local."""
    grid = collections.defaultdict(list)
    for seg in segs:
        _, x0, y0, x1, y1 = seg
        steps = max(1, int(math.hypot(x1 - x0, y1 - y0) / (cell * 0.5)))
        for i in range(steps + 1):
            f = i / steps
            grid[(int((x0 + (x1 - x0) * f) / cell), int((y0 + (y1 - y0) * f) / cell))].append(seg)
    return grid, cell


def nearest(grid, cell, x, y):
    cx, cy = int(x / cell), int(y / cell)
    best = None
    best_d = 1e9
    for ix in range(cx - 1, cx + 2):
        for iy in range(cy - 1, cy + 2):
            for seg in grid.get((ix, iy), ()):
                kind, x0, y0, x1, y1 = seg
                dx, dy = x1 - x0, y1 - y0
                length2 = dx * dx + dy * dy
                f = 0.0 if length2 == 0 else max(0.0, min(1.0, ((x - x0) * dx + (y - y0) * dy) / length2))
                d = math.hypot(x - (x0 + dx * f), y - (y0 + dy * f))
                if d < best_d:
                    best_d, best = d, kind
    return (best, best_d) if best_d <= REACH else (None, best_d)


def sample(beads, grid, cell):
    """Vote the class under every bead, and the median distance to it."""
    votes = collections.Counter()
    dists = []
    for _, x0, y0, x1, y1 in beads:
        steps = max(1, int(math.hypot(x1 - x0, y1 - y0) / STEP))
        for i in range(steps):
            f = (i + 0.5) / steps
            kind, d = nearest(grid, cell, x0 + (x1 - x0) * f, y0 + (y1 - y0) * f)
            votes[kind] += 1
            dists.append(d)
    total = sum(votes.values()) or 1
    top = ", ".join(
        f"{kind} {100 * n / total:.0f}%" for kind, n in votes.most_common(5)
    )
    median = sorted(dists)[len(dists) // 2] if dists else float("nan")
    return top, median


def main(ours_path, ztag, refs):
    ours = parse(ours_path)
    zs = sorted(k for k in ours if k is not None)
    z = min(zs, key=lambda v: abs(v - ztag))
    i = zs.index(z)
    tagged = [s for s in ours[z] if s[0] in ("Bridge", "Internal bridge")]
    print(f"{ours_path}: tagged layer z={z}, {len(tagged)} beads")
    if not tagged or i == 0:
        return
    below = zs[i - 1]
    top, median = sample(tagged, *index(ours[below]))
    print(f"  this engine, layer below z={below}: {top}")
    print(f"  nearest bead: median {median:.2f} mm")
    for ref in refs:
        layers = parse(ref)
        if not layers:
            continue
        refz = min((k for k in layers if k is not None), key=lambda v: abs(v - ztag))
        top, _ = sample(tagged, *index(layers[refz]))
        print(f"  {ref.split('/')[-1]:12s} at z={refz}: {top}")


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    main(sys.argv[1], float(sys.argv[2]), sys.argv[3:])
