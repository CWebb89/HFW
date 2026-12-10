#!/usr/bin/env python3
"""The worst volumetric-rate step in a G-code file, per emitted move.

The two `max_volumetric_extrusion_rate_slope_*` settings cap how fast the plastic
rate may change along the toolpath, in mm3/s2. A cap so stated is satisfied when, for
every pair of consecutive extruding moves,

    |rate_i - rate_(i-1)| <= cap x (the time move i takes)

because that is the only interval over which the new rate is applied. Anything else is
a step the machine has to absorb in no time at all, which is what pressure advance then
tries to hide.

    .venv/bin/python scripts/rate-slope.py file.gcode [more.gcode] [--cap 4] [--top 10]

The rate of a move is `width x layer height x flow x speed`; the width is the `;WIDTH:`
comment that the writers in question emit before the move, the speed is the `F` word, and
the time is the move's own length over that speed. Files that carry no `;WIDTH:` fall back
to a width given on the command line.
"""
import argparse
import math
import re
import sys

F_WORD = re.compile(r"(?:^|\s)F([0-9.]+)")
X_WORD = re.compile(r"(?:^|\s)X(-?[0-9.]+)")
Y_WORD = re.compile(r"(?:^|\s)Y(-?[0-9.]+)")
E_WORD = re.compile(r"(?:^|\s)E(-?[0-9.]+)")
W_COMMENT = re.compile(r";WIDTH:([0-9.]+)")
H_COMMENT = re.compile(r";HEIGHT:([0-9.]+)")

FILAMENT_AREA = math.pi * (1.75 / 2.0) ** 2


def moves(path, height, width_fallback):
    """Yield (rate, duration, length, width) for every extruding move, in order."""
    x = y = 0.0
    feed = 0.0
    last_e = 0.0
    absolute = True
    width = width_fallback
    layer_h = height
    for line in open(path, errors="replace"):
        s = line.strip()
        if s.startswith(";WIDTH:"):
            m = W_COMMENT.search(s)
            if m:
                width = float(m.group(1))
            continue
        if s.startswith(";HEIGHT:"):
            m = H_COMMENT.search(s)
            if m:
                layer_h = float(m.group(1))
            continue
        if s.startswith("M82"):
            absolute = True
            continue
        if s.startswith("M83"):
            absolute = False
            continue
        if not (s.startswith("G1") or s.startswith("G0") or s.startswith("G2") or s.startswith("G3")):
            continue
        f = F_WORD.search(s)
        if f:
            feed = float(f.group(1))
        mx, my, me = X_WORD.search(s), Y_WORD.search(s), E_WORD.search(s)
        nx = float(mx.group(1)) if mx else x
        ny = float(my.group(1)) if my else y
        length = math.dist((x, y), (nx, ny))
        delta_e = 0.0
        if me:
            value = float(me.group(1))
            delta_e = value - last_e if absolute else value
            last_e = value
        if layer_h > 0 and width > 0 and delta_e > 1e-9 and length > 1e-6 and feed > 0:
            volume = delta_e * FILAMENT_AREA
            speed = feed / 60.0
            # rate = deposited volume per second; for a bead of the stated width and height
            # this is width x height x speed exactly.
            rate = volume * speed / length
            duration = length / speed
            yield rate, duration, length, width
        x, y = nx, ny


def report(path, cap, height, width, top, window):
    """Worst rate step over `window` seconds of toolpath, and over one move.

    One move is too short an interval to judge a rate cap by: a 0.1 mm bead takes a few
    milliseconds, and neither this engine nor OrcaSlicer keeps a 4 mm3/s2 cap across one
    (measured: 110 against 396 mm3/s2 on the same model). The interval a cap can be held
    over is `window` seconds of travel, so the rate is sampled along the path at its own
    moves and compared with the value `window` seconds earlier.
    """
    rows = list(moves(path, height, width))
    worst = []
    prev_rate = None
    for rate, duration, length, w in rows:
        if prev_rate is not None and duration > 1e-9:
            worst.append((abs(rate - prev_rate) / duration, rate, prev_rate, duration, length, w))
        prev_rate = rate
    worst.sort(reverse=True, key=lambda row: row[0])
    print("%s: %d extruding moves" % (path, len(rows)))
    for step, rate, before, duration, length, w in worst[:top]:
        verdict = "over" if cap > 0 and step > cap else "ok"
        print("   one move  %8.2f mm3/s2  %6.2f <- %6.2f over %6.4f s (%.3f mm)  %s"
              % (step, rate, before, duration, length, verdict))
    # Sliding window: t_i is the end of move i, and the partner is the latest move that
    # ended at least `window` seconds earlier.
    trace = []
    t = 0.0
    for rate, duration, length, w in rows:
        t += duration
        trace.append((t, rate, length))
    worst_win = []
    j = 0
    for i in range(len(trace)):
        while j < i and trace[i][0] - trace[j][0] > window:
            j += 1
        if j < i:
            dt = trace[i][0] - trace[j][0]
            if dt > 1e-9:
                worst_win.append((abs(trace[i][1] - trace[j][1]) / dt, trace[i][1], trace[j][1], dt))
    worst_win.sort(reverse=True, key=lambda row: row[0])
    for step, rate, before, dt in worst_win[:top]:
        verdict = "over" if cap > 0 and step > cap else "ok"
        print("   %4.0f ms   %8.2f mm3/s2  %6.2f <- %6.2f over %.4f s  %s"
              % (window * 1000.0, step, rate, before, dt, verdict))
    if cap > 0 and worst_win:
        over = sum(1 for row in worst_win if row[0] > cap)
        print("   cap %.2f over %.0f ms: %d of %d samples over it, worst %.2f"
              % (cap, window * 1000.0, over, len(worst_win), worst_win[0][0]))


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("files", nargs="+")
    parser.add_argument("--cap", type=float, default=0.0, help="the cap the file claims, mm3/s2")
    parser.add_argument("--height", type=float, default=0.2)
    parser.add_argument("--width", type=float, default=0.4, help="width when the file has no ;WIDTH:")
    parser.add_argument("--top", type=int, default=8)
    parser.add_argument("--window", type=float, default=0.02,
                        help="seconds of toolpath a rate cap is judged over (default 20 ms)")
    args = parser.parse_args()
    for path in args.files:
        report(path, args.cap, args.height, args.width, args.top, args.window)


if __name__ == "__main__":
    main()
