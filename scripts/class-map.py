#!/usr/bin/env python3
"""Where one class of one layer sits, in all three files, side by side.

`scripts/oracle.py` answers "how much plastic" per class. This answers "where", which is
the question a class deficit actually asks: a row 15 % light is either a smaller region, a
coarser pattern, or a narrower bead, and the three files' `;TYPE:` blocks plus their
`;WIDTH:` comments say which without guessing.

    .venv/bin/python scripts/class-map.py <hfw.gcode> <other.gcode> [more] --z 20.0 [--class skin] [--map]

Areas are bead area (length x width), summed over the moves of that class on that layer.
Coordinates are moved into each file's own model frame: the bounding box of every
extrusion on the layer except skirt and brim, which every slicer centres on its own bed.
A `--map` prints an ASCII picture of the class, ours against the first reference, which
is how a missing band or a different line direction becomes obvious.
"""
import argparse
import math
import sys

WALL = {"outer wall", "inner wall", "perimeter", "external perimeter",
        "internal perimeter", "overhang perimeter", "overhang wall"}
SKIN = {"solid infill", "internal solid infill", "top solid infill",
        "top surface", "bottom surface", "bridge infill", "internal bridge", "bridge"}
SPARSE = {"sparse infill", "internal infill"}
THIN = {"gap infill", "gap fill", "thin wall"}
SKIP = {"skirt", "skirt/brim", ""}


def cls(label):
    name = label.strip().lower()
    if name in WALL:
        return "wall"
    if name in SKIN:
        return "skin"
    if name in SPARSE:
        return "sparse"
    if name in THIN:
        return "thin"
    if name in SKIP:
        return None
    return "other"


def scan(path, z):
    """Every extruding move on layer `z`: (class, x1, y1, x2, y2, width)."""
    out = []
    layer = 0.0
    cur = None
    width = None
    x = y = None
    # Extruder position, and whether E is absolute (M82) or relative (M83). The engine's
    # writer emits relative, both references emit absolute, and reading one as the other
    # is the mistake that reported +131 % on a torus once (docs/ORACLE.md). A move's
    # plastic is the *change* in E, which is E itself only in relative mode.
    absolute = False
    last_e = 0.0
    for line in open(path, errors="replace"):
        if line.startswith(";"):
            body = line[1:].strip()
            if body.startswith("TYPE:"):
                cur = body[5:].strip()
            elif body.startswith("WIDTH:"):
                try:
                    width = float(body[6:])
                except ValueError:
                    width = None
            elif body.startswith("Z:"):
                try:
                    layer = float(body[2:])
                except ValueError:
                    pass
            continue
        parts = line.split(";")[0].split()
        if not parts:
            continue
        if parts[0].upper() == "M82":
            absolute = True
            continue
        if parts[0].upper() == "M83":
            absolute = False
            continue
        if parts[0].upper() != "G1":
            continue
        nx, ny, nz, e = x, y, layer, None
        for token in parts[1:]:
            key, rest = token[:1].upper(), token[1:]
            try:
                value = float(rest)
            except ValueError:
                continue
            if key == "X":
                nx = value
            elif key == "Y":
                ny = value
            elif key == "Z":
                nz = value
            elif key == "E":
                e = value
        plastic = None
        if e is not None:
            plastic = e - last_e if absolute else e
            last_e = e
        if plastic is not None and plastic > 0.0 and x is not None and abs(layer - z) < 1e-6:
            length = math.hypot(nx - x, ny - y)
            if length > 1e-9:
                out.append((cls(cur) if cur else None, x, y, nx, ny,
                            plastic * 2.405 / (length * 0.2)))
        x, y, layer = nx, ny, nz
    return out


def frame(moves):
    xs = [p[1] for p in moves] + [p[3] for p in moves]
    ys = [p[2] for p in moves] + [p[4] for p in moves]
    return min(xs), min(ys)


def summarise(name, moves):
    ox, oy = frame(moves)
    areas = {}
    lengths = {}
    for kind, x1, y1, x2, y2, w in moves:
        if kind is None:
            continue
        length = math.hypot(x2 - x1, y2 - y1)
        areas[kind] = areas.get(kind, 0.0) + w * length
        lengths[kind] = lengths.get(kind, 0.0) + length
    xs = [min(p[1], p[3]) - ox for p in moves]
    xe = [max(p[1], p[3]) - ox for p in moves]
    ys = [min(p[2], p[4]) - oy for p in moves]
    ye = [max(p[2], p[4]) - oy for p in moves]
    boxes = {}
    for kind, x1, y1, x2, y2, w in moves:
        if kind is None:
            continue
        box = boxes.setdefault(kind, [1e9, 1e9, -1e9, -1e9])
        box[0] = min(box[0], x1 - ox, x2 - ox)
        box[1] = min(box[1], y1 - oy, y2 - oy)
        box[2] = max(box[2], x1 - ox, x2 - ox)
        box[3] = max(box[3], y1 - oy, y2 - oy)
    spans = ", ".join(
        f"{k} x {b[0]:5.2f}..{b[2]:5.2f} y {b[1]:5.2f}..{b[3]:5.2f}" for k, b in sorted(boxes.items())
    )
    print(f"        {spans}")
    print(f"  {name:>22}  model {max(xe):6.2f} x {max(ye):6.2f} mm, "
          + ", ".join(
              f"{k} {v:7.1f} mm2 / {lengths[k]:6.1f} mm / {v / lengths[k]:.3f} mm wide"
              for k, v in sorted(areas.items())
          ))
    return areas, (ox, oy)


def picture(moves, kind, cells, n=0.25):
    ox, oy = frame(moves)
    grid = {}
    for k, x1, y1, x2, y2, w in moves:
        if k != kind:
            continue
        length = math.hypot(x2 - x1, y2 - y1)
        steps = max(1, int(length / (0.5 * n)))
        radius = max(1, int(round(0.5 * w / n)))
        for i in range(steps + 1):
            u = i / steps
            cx = int((x1 + (x2 - x1) * u - ox) / n)
            cy = int((y1 + (y2 - y1) * u - oy) / n)
            for dx in range(-radius, radius + 1):
                for dy in range(-radius, radius + 1):
                    grid[(cx + dx, cy + dy)] = 1
    return grid


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("files", nargs="+")
    ap.add_argument("--z", type=float, required=True)
    ap.add_argument("--class", dest="kind", default="skin")
    ap.add_argument("--map", action="store_true")
    ap.add_argument("--scale", type=float, default=0.5)
    args = ap.parse_args()

    print(f"z = {args.z:.2f}, {len(args.files)} file(s)")
    grids = []
    for path in args.files:
        moves = scan(path, args.z)
        if not moves:
            print(f"  {path}: nothing on this layer")
            continue
        summarise(path.split("/")[-1], moves)
        grids.append(picture(moves, args.kind, cells=None, n=args.scale))
    if not args.map or len(grids) < 2:
        return
    a, b = grids[0], grids[1]
    keys = sorted(set(a) | set(b))
    x0 = min(k[0] for k in keys)
    y0 = min(k[1] for k in keys)
    x1 = max(k[0] for k in keys)
    y1 = max(k[1] for k in keys)
    step = max(1, int(round(1.0 / args.scale)))
    print(f"   map {args.kind}: '.' both, 'o' ours only, '+' theirs only, "
          f"{args.scale:.2f} mm per row-pair")
    for y in range(y1, y0 - 1, -step):
        row = ""
        for x in range(x0, x1 + 1, step):
            here, there = (x, y) in a, (x, y) in b
            row += "*" if here and there else ("o" if here else ("+" if there else " "))
        print("   " + row)


if __name__ == "__main__":
    sys.exit(main())
