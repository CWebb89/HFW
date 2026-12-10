#!/usr/bin/env python3
"""Where the reference starts laying its vertical-shell band, measured on cones.

`MaskCache::band_for` lays one bead of the nominal width when the band the reference
would need reaches `0.77 x width`, and lays nothing below that. That constant is not a
guess: a cone's boundary recedes the same amount on every layer, so its band is exactly
`slope x top_layers x layer_height` and one STL per candidate band is a measurement of
the threshold rather than of a shape.

The ring is OrcaSlicer's own: its G-code labels the band "Internal solid infill" (a solid
layer that is neither the top nor the bottom surface), so the question "did the reference
lay the band on this layer?" is answered by reading its file, not by comparing totals.

    .venv/bin/python scripts/band-sweep.py                 # the recorded sweep
    .venv/bin/python scripts/band-sweep.py --width 0.45    # one width, fine steps
    .venv/bin/python scripts/band-sweep.py --layers 5 4    # a different skin window

A cone is generated into a temporary directory here rather than kept as a fixture: the
measurement is a 0.01 mm band, and a fixture would have to be a new file per step.
"""
import argparse
import math
import os
import re
import struct
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import oracle  # noqa: E402  (the preset chain and the OrcaSlicer invocation live there)

# (width, slope): the pairs that bound the threshold, nearest the two decisions each.
RECORDED = [
    (0.40, 0.30), (0.40, 0.31), (0.40, 0.33),
    (0.50, 0.39), (0.50, 0.40), (0.50, 0.42),
    (0.60, 0.46), (0.60, 0.50),
    (0.80, 0.69), (0.80, 0.71),
]


def write_stl(path, tris):
    with open(path, "wb") as f:
        f.write(b"\0" * 80)
        f.write(struct.pack("<I", len(tris)))
        for a, b, c in tris:
            f.write(struct.pack("<3f", 0.0, 0.0, 0.0))
            for p in (a, b, c):
                f.write(struct.pack("<3f", *p))
            f.write(struct.pack("<H", 0))


def cone(path, slope, height=20.0, base=15.0, segments=96):
    """A cone whose radius loses `slope` millimetres per millimetre of height."""
    top = max(0.0, base - slope * height)
    tris = []

    def at(r, a, z):
        return (r * math.cos(a), r * math.sin(a), z)

    for s in range(segments):
        a0 = 2.0 * math.pi * s / segments
        a1 = 2.0 * math.pi * (s + 1) / segments
        tris.append((at(base, a0, 0.0), at(base, a1, 0.0), at(top, a1, height)))
        tris.append((at(base, a0, 0.0), at(top, a1, height), at(top, a0, height)))
        tris.append(((0.0, 0.0, 0.0), at(base, a1, 0.0), at(base, a0, 0.0)))
    if top <= 1e-9:
        pass
    write_stl(path, tris)


def ring_layers(gcode):
    """Layer z values on which OrcaSlicer laid its "Internal solid infill" ring.

    A cone's own top and bottom shells are internal solid infill too - every shell layer
    but the outermost one is labelled that way - so the shelf layers are excluded; what
    is left is the band, and the question is only whether any of it is there.
    """
    z = 0.0
    kind = None
    rings = set()
    layers = set()
    for line in open(gcode, errors="replace"):
        s = line.strip()
        if s.startswith(";Z:"):
            try:
                z = round(float(s[3:]), 2)
            except ValueError:
                pass
            layers.add(z)
        elif s.startswith(";TYPE:"):
            kind = s[6:].strip()
        elif s.startswith("G1") and " E" in s and kind == "Internal solid infill":
            rings.add(z)
    if not layers:
        return set()
    ordered = sorted(layers)
    shelf = int(os.environ.get("BAND_SWEEP_SHELF", "1"))
    return rings - set(ordered[:shelf * 5]) - set(ordered[-shelf * 5:])


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--width", type=float, default=None,
                        help="one width, swept in 0.01 mm steps (default: the recorded pairs)")
    parser.add_argument("--layers", type=int, nargs=2, default=[5, 4],
                        metavar=("TOP", "BOTTOM"), help="the skin window")
    parser.add_argument("--layer-height", type=float, default=0.2)
    parser.add_argument("--walls", type=int, default=3)
    parser.add_argument("--density", type=float, default=0.15)
    parser.add_argument("--orca", default=None, help="orca-slicer binary")
    parser.add_argument("--keep", action="store_true", help="keep the generated models")
    args = parser.parse_args()
    width, top, bottom = args.width, args.layers[0], args.layers[1]
    # oracle.slice_orca reads the job from this namespace, so the window and the two
    # settings it does not take on the command line are stated here.
    args.top, args.bottom = top, bottom
    args.pattern = "rectilinear"
    args.support = False
    args.orca = args.orca or oracle.shutil.which("orca-slicer") or "orca-slicer"
    pairs = RECORDED
    if width is not None:
        # Every 0.01 mm band from 0.6 to 1.0 of the width: the sweep a new width needs.
        pairs = [(width, round(width * i / 100.0, 3)) for i in range(60, 101)]
    work = tempfile.mkdtemp(prefix="band-sweep-")
    log_path = os.path.join(work, "sweep.log")
    log = open(log_path, "w")
    print("%5s %6s %6s  %-4s %4s  %s"
          % ("width", "slope", "band", "ring", "n", "band / width"))
    for w, slope in pairs:
        model = os.path.join(work, "cone-%.1f-%.2f.stl" % (w, slope))
        cone(model, slope)
        job = os.path.join(work, "job-%.1f-%.2f" % (w, slope))
        os.makedirs(job)
        args.width = w
        gcode = oracle.slice_orca(args, [model], job, log)
        if gcode is None:
            print("%5.2f %6.2f  %6.3f  no gcode from OrcaSlicer" % (w, slope, slope * top * args.layer_height))
            continue
        rings = ring_layers(gcode)
        band = slope * top * args.layer_height
        # A band runs on almost every middle layer; a stray ring inside the shelf
        # window is the cone's own shell and not an answer.
        print("%5.2f %6.2f  %6.3f  %-4s %4d  %.3f"
              % (w, slope, band, "yes" if len(rings) > 5 else "no", len(rings), band / w))
    if args.keep:
        print("kept", work)
    else:
        import shutil
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
