#!/usr/bin/env python3
"""Three-way slicing oracle: hfw against OrcaSlicer and PrusaSlicer.

The point of this script is that none of the three slicers is trusted. Each one
slices the same STL at matched settings, and the deposited volume is measured
from the emitted G-code by one shared parser, so a disagreement is a real
disagreement rather than a difference in bookkeeping.

Usage:
    scripts/oracle.py fixtures/cube.stl
    scripts/oracle.py fixtures/sphere.stl --density 1.0
    scripts/oracle.py fixtures/*.stl --markdown

The script exits non-zero when the deposited total is further than the tolerance
from the *named* reference (`--reference`, OrcaSlicer by default), or from the
model's own volume under `--truth`. The per-class rows are printed and are not a
pass/fail: their split depends on infill-versus-perimeter overlap policy, which
differs between slicers by design. `EXPECTED` overrides the tolerance per fixture,
with the reason printed beside it.
"""

import argparse
import glob
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile

FILAMENT_AREA = 3.141592653589793 * (1.75 / 2) ** 2

# OrcaSlicer 2.5 ships its presets as `*.opc` — its own `ZCRO` binary format, not a
# directory of JSON — so on this machine there is no vendor tree to read. The held-equal
# settings are written out instead: a machine whose only job is the same bed and nozzle,
# and a process built from the command-line arguments, which is where every setting that
# must match is already stated. A readable tree, when one exists, still wins.
ORCA_MACHINE_REL = "Voron/machine/Voron 2.4 350 0.4 nozzle.json"
ORCA_PROCESS_REL = "Voron/process/0.20mm Standard @Voron.json"
ORCA_ROOTS = (
    os.environ.get("HFW_ORCA_PROFILES", ""),
    os.path.expanduser("~/.config/OrcaSlicer/system"),
    "/opt/orca-slicer/resources/profiles",
    os.path.expanduser("~/dev/reference/OrcaSlicer/resources/profiles"),
)
ORCA_ROOT = next(
    (root for root in ORCA_ROOTS
     if root and os.path.isfile(os.path.join(root, ORCA_MACHINE_REL))),
    None,
)
ORCA_MACHINE = os.path.join(ORCA_ROOT, ORCA_MACHINE_REL) if ORCA_ROOT else ""
ORCA_PROCESS = os.path.join(ORCA_ROOT, ORCA_PROCESS_REL) if ORCA_ROOT else ""

# The presets written when no vendor tree is readable. The machine's only job is the same
# bed and nozzle; the process carries the values that must match this engine's and the
# references' equally (widths, shells, density, pattern), and `slice_orca` overwrites the
# ones that come from the command line so the two files cannot drift apart.
ORCA_MACHINE_PRESET = {
    "type": "machine",
    "name": "Voron 2.4 350 0.4 nozzle",
    "inherits": "",
    "from": "system",
    "printer_model": "Voron 2.4",
    "printer_variant": "0.4",
    "nozzle_diameter": ["0.4"],
    "printable_area": ["0x0", "350x0", "350x350", "0x350"],
    "printable_height": "330",
    "bed_exclude_area": [],
    "machine_max_acceleration_x": ["5000"],
    "machine_max_acceleration_y": ["5000"],
    "machine_max_acceleration_z": ["100"],
    "machine_max_acceleration_e": ["5000"],
    "machine_max_feedrate_x": ["500"],
    "machine_max_feedrate_y": ["500"],
    "machine_max_feedrate_z": ["15"],
    "machine_max_feedrate_e": ["50"],
    "machine_max_jerk_x": ["10"],
    "machine_max_jerk_y": ["10"],
    "machine_max_jerk_z": ["0.2"],
    "machine_max_jerk_e": ["2.5"],
    "gcode_flavor": "klipper",
    "use_relative_e_distances": "0",
    "layer_gcode": "G92 E0",
    "machine_start_gcode": "G28",
    "machine_end_gcode": "M104 S0",
    "retraction_length": ["0.8"],
    "retract_length": ["0.8"],
    "z_hop": ["0.4"],
    "nozzle_type": "hardened_steel",
    "thumbnails": [],
    "silent_mode": "1",
    "single_extruder_multi_material": "0",
    "printer_structure": "i3",
    "auxiliary_fan": "1",
    "default_print_profile": "0.20mm Standard @Voron",
    "default_filament_profile": ["Generic ABS"],
    "before_layer_change_gcode": "",
}

ORCA_PROCESS_PRESET = {
    "type": "process",
    "name": "0.20mm Standard @Voron",
    "inherits": "",
    "from": "system",
    "compatible_printers": [ORCA_MACHINE_PRESET["name"]],
    "compatible_printers_condition": "",
    "wall_generator": "classic",
    "spiral_mode": "0",
    "enable_support": "0",
    "brim_type": "no_brim",
    "skirt_loops": "0",
    "enable_prime_tower": "0",
    "ironing_type": "no ironing",
    "gcode_comments": "1",
    "exclude_object": "0",
    "seam_position": "nearest",
}

# The three writers name the same material differently, and a label missing from these
# sets is not "no class" - it is silently filed under "other", which is how this engine's
# own "Overhang wall" and "Bridge" came to be counted outside every class while the total
# still included them. Every label the engine can emit, Orca emits and Prusa emits has a
# home here; "support", "ironing" and "custom" are deliberately not material classes.
WALL = {"outer wall", "inner wall", "perimeter", "external perimeter",
        "internal perimeter", "overhang perimeter", "overhang wall"}
SKIN = {"solid infill", "internal solid infill", "top solid infill",
        "top surface", "bottom surface", "bridge infill", "internal bridge", "bridge"}
SPARSE = {"sparse infill", "internal infill"}
# "Gap fill" is PrusaSlicer's spelling and "Gap infill" is Orca's and this engine's; the
# bucket knew only the latter, so 632 mm3 of the Benchy's gap fill - and the whole thin
# column in every Prusa row - was filed under "other" and reported as Prusa emitting none.
THIN = {"gap infill", "gap fill", "thin wall"}

# Fixtures where a reference is known to be the outlier, with the reason and the
# tolerance that still applies. A sub-width wall is the case this engine exists
# for: both references substitute a full-width bead for a 0.3 mm wall and
# therefore deposit about 12% more plastic than the model contains.
EXPECTED = {
    "thin_wall.stl": ("references substitute a full-width bead for a 0.3 mm wall", 0.25),
    "taper_wall.stl": (
        "the taper passes through widths below one bead, printed at their measured width",
        0.25,
    ),
    # The two references' support volumes differ by 9.5 % here (OrcaSlicer 3700 mm3,
    # PrusaSlicer 2813), which is more than the tolerance itself, so no single reference can
    # judge this model: this engine carries 2747 mm3 of support, -2.8 % from PrusaSlicer and
    # -25.8 % from OrcaSlicer. It is listed so the disagreement is visible in every run
    # rather than hidden by a mean.
    "overhang_tall.stl": (
        "the references' own support volumes differ by 9.5 %; this engine is with PrusaSlicer",
        0.25,
    ),
}


def bucket(label):
    name = label.strip().lower()
    if name in WALL:
        return "wall"
    if name in SKIN:
        return "skin"
    if name in SPARSE:
        return "sparse"
    if name in THIN:
        return "thin"
    if name == "skirt" or name == "skirt/brim":
        return None
    return "other"


def read_profile(path):
    values, block = {}, None
    body, tag = [], None
    for raw in open(path):
        line = raw.strip()
        if tag is not None:
            if line == tag:
                values[block] = "\n".join(body)
                tag, body = None, []
            else:
                body.append(raw.rstrip("\n"))
            continue
        if not line or line.startswith("#"):
            continue
        key, _, value = line.partition("=")
        key, value = key.strip(), value.strip()
        if value.startswith("<<"):
            block, tag = key, value[2:].strip()
            continue
        values[key] = value
    return values


def extrusions(path):
    """Yield (layer, kind, filament_mm) for every deposited move.

    The single reader behind both the totals and the per-layer table, so the two
    cannot disagree about what counts. A move needs an X or a Y and a positive E,
    which is what excludes travels and retractions; a skirt is dropped by
    `bucket` because it is not the part. `kind` is None for a move that is not
    scored.

    Both extrude modes appear in these files — PrusaSlicer writes M82, this engine
    writes M83 — and getting that wrong makes a total meaningless: an absolute
    reading of a relative file undercounts by the belt, a relative reading of an
    absolute file counts the running total on every move.
    """
    layer = 0.0
    current = "none"
    extruder = 0.0
    relative_e = False
    for line in open(path, errors="replace"):
        if line.startswith(";"):
            if line.startswith(";TYPE:"):
                current = line[6:].strip()
            elif line.startswith(";Z:"):
                try:
                    layer = float(line[3:])
                except ValueError:
                    pass
            continue
        body = line.split(";")[0].strip()
        if not body:
            continue
        tokens = body.split()
        code = tokens[0].upper()
        if code == "M82":
            relative_e = False
            continue
        if code == "M83":
            relative_e = True
            continue
        if code == "G92":
            for token in tokens[1:]:
                if token[:1].upper() == "E":
                    try:
                        extruder = float(token[1:])
                    except ValueError:
                        pass
            continue
        if code not in ("G0", "G1"):
            continue
        delta, moved, z = None, False, None
        for token in tokens[1:]:
            key = token[:1].upper()
            try:
                value = float(token[1:])
            except ValueError:
                continue
            if key == "E":
                delta = value if relative_e else value - extruder
                if not relative_e:
                    extruder = value
            elif key in ("X", "Y"):
                moved = True
            elif key == "Z":
                z = value
        if z is not None and not moved:
            layer = z
        if delta is None or delta <= 1e-9 or not moved:
            continue
        yield layer, bucket(current), delta


def parse_gcode(path):
    """Deposited volume in mm³, by feature class, with the skirt excluded."""
    per = {}
    for _, kind, delta in extrusions(path):
        if kind is None:
            continue
        per[kind] = per.get(kind, 0.0) + delta * FILAMENT_AREA
    return per


def parse_layers(path):
    """The same volume, keyed by layer height in mm."""
    per = {}
    for layer, kind, delta in extrusions(path):
        if kind is None:
            continue
        entry = per.setdefault(round(layer, 2), {})
        entry[kind] = entry.get(kind, 0.0) + delta * FILAMENT_AREA
    return per


def parse_seconds(text):
    """Seconds from "1h 2m 3s", "13m 54s" or "907"."""
    text = text.strip().rstrip(".")
    if re.fullmatch(r"[\d.]+", text):
        return float(text)
    total = 0.0
    for value, unit in re.findall(r"([\d.]+)\s*([hms])", text):
        total += float(value) * {"h": 3600.0, "m": 60.0, "s": 1.0}[unit]
    return total


def parse_time(path):
    """Each slicer own estimate, read from the file it wrote.

    Reading the header rather than re-deriving the time is deliberate: the
    question is what each slicer *says* the job costs, and then whether the three
    of them agree about the same G-code.
    """
    patterns = [
        re.compile(r";\s*estimated printing time \(normal mode\)\s*=\s*(.+)$"),
        re.compile(r";\s*estimated printing time\s*=\s*([\d.]+\s*s)"),
        re.compile(r";\s*PRINTING_TIME\s*[:=]\s*(.+)$"),
        re.compile(r";\s*TIME\s*:\s*([\d.]+)$"),
    ]
    for line in open(path, errors="replace"):
        if not line.startswith(";"):
            continue
        for pattern in patterns:
            found = pattern.search(line)
            if found:
                seconds = parse_seconds(found.group(1))
                if seconds > 0:
                    return seconds
    return None


def time_line(times):
    """One row comparing the three planners own time estimates, in minutes."""
    if not times.get("hfw"):
        return None
    references = [value for name, value in times.items() if name != "hfw" and value]
    mean = sum(references) / len(references) if references else 0.0
    delta = (times["hfw"] - mean) / mean * 100.0 if mean else float("nan")
    cells = " ".join(
        "{:9.1f}".format(times[name] / 60.0) if times.get(name) else "{:>9s}".format("-")
        for name in ("hfw", "orca", "prusa"))
    return "  {:8s} {} {:+8.1f}%".format("time min", cells, delta)


def run(cmd, log):
    result = subprocess.run(cmd, capture_output=True, text=True)
    if result.returncode != 0:
        log.write("COMMAND FAILED: " + " ".join(cmd) + "\n")
        log.write(result.stdout[-4000:] + "\n" + result.stderr[-4000:] + "\n")
    return result.returncode == 0


# Settings this engine applies by default and the references do not. Each is forced to
# the reference's default before the comparison, because a setting that differs is a
# comparison of two different prints — which is how the sphere looked like an engine
# defect twice before it turned out to be one key (D128).
#
# `extra_perimeters` is the case that found this table: this engine defaults it on,
# PrusaSlicer defaults it off, and with it on the engine adds a perimeter on every
# layer that steps out over air. On a torus that is six bottom layers at +33 % wall
# plastic, which read as "the torus is 3.4 % heavy" and survived three wrong diagnoses.
HELD_EQUAL = {
    "extra_perimeters": "0",
}

# Keys only the references carry, spelled as each of them spells it. PrusaSlicer 2.9 runs
# Arachne by default and OrcaSlicer classic, and the two label a thin wall differently: under
# Arachne the reference reports it as perimeter, under classic as its own class. On the Benchy
# that is 624 mm3 moving between two rows with the total unchanged, which read as a 13.8 %
# wall disagreement between the references until it was measured. Classic on both sides is the
# comparable pair: this engine has fixed-width walls with an explicit thin-wall bead.
PRUSA_HELD_EQUAL = {"perimeter_generator": "classic"}


def neutralised_profile(source, work, support=False):
    """A copy of the profile with the extrusion multiplier removed.

    `flow` is a calibration offset the user tunes against a measured wall. The
    two reference slicers run at 1.0, so leaving it at 0.95 would put a flat
    5% into every comparison and hide real differences. `HELD_EQUAL` is applied
    on top, last, so it wins over whatever the profile says.
    """
    lines = []
    for line in open(source):
        stripped = line.strip()
        if stripped.startswith("flow") and "=" in stripped:
            lines.append("flow = 1.0\n")
        else:
            lines.append(line)
    if lines and not lines[-1].endswith("\n"):
        lines.append("\n")
    if support:
        # Last, so it wins over the profile own support = 0.
        lines.append("support = 1\n")
    for key, value in HELD_EQUAL.items():
        lines.append(f"{key} = {value}\n")
    path = os.path.join(work, "oracle_profile.cfg")
    open(path, "w").writelines(lines)
    return path


def slice_hfw(args, models, work, log):
    out = os.path.join(work, "hfw")
    os.makedirs(out, exist_ok=True)
    gcode = os.path.join(work, "hfw.gcode")
    profile = args.profile if args.keep_flow else neutralised_profile(args.profile, work, args.support)
    cmd = [args.hfw, *models, "--profile", profile,
           "--walls", str(args.walls),
           "--layer-height", str(args.layer_height),
           "--density", str(args.density),
           "--skin-top", str(args.top), "--skin-bottom", str(args.bottom),
           "--pattern", args.pattern,
           "--out-dir", out, "--gcode", gcode]
    if not run(cmd, log):
        return None
    return gcode


def slice_orca(args, models, work, log):
    """OrcaSlicer reads a preset only if it sits inside the bundle it loaded.

    OrcaSlicer 2.5 refuses a preset written to a temporary directory — it resolves
    `--load-settings` against the presets of the datadir — so the system tree is
    copied into the work directory and the process preset is edited in place. It
    also refuses a preset that states `use_relative_e_distances` at all, so the key
    is left out and the flow parser reads absolute E, which is what the preset
    already defaults to.
    """
    out = os.path.join(work, "orca")
    os.makedirs(out, exist_ok=True)
    data = os.path.join(work, "orca-datadir")
    system = os.path.join(data, "system")
    if ORCA_ROOT:
        if not os.path.isdir(system):
            shutil.copytree(ORCA_ROOT, system)
        machine_path = os.path.join(system, os.path.relpath(ORCA_MACHINE, ORCA_ROOT))
        process_path = os.path.join(system, os.path.relpath(ORCA_PROCESS, ORCA_ROOT))
        machine = json.load(open(machine_path))
        machine["layer_gcode"] = "G92 E0"
        process = json.load(open(process_path))
    else:
        # No vendor tree: write the two presets. Orca resolves --load-settings against the
        # datadir's own tree, so they go inside it; a preset outside the bundle is refused.
        os.makedirs(system, exist_ok=True)
        machine_path = os.path.join(system, ORCA_MACHINE_REL.split("/")[-1])
        process_path = os.path.join(system, ORCA_PROCESS_REL.split("/")[-1])
        machine = dict(ORCA_MACHINE_PRESET)
        process = dict(ORCA_PROCESS_PRESET)
    process.update({
        "compatible_printers": [machine["name"]],
        "compatible_printers_condition": "",
        "layer_height": str(args.layer_height),
        "initial_layer_print_height": str(args.layer_height),
        "wall_loops": str(args.walls),
        "top_shell_layers": str(args.top),
        "bottom_shell_layers": str(args.bottom),
        "line_width": str(args.width),
        "outer_wall_line_width": str(args.width),
        "inner_wall_line_width": str(args.width),
        "initial_layer_line_width": str(args.width),
        "sparse_infill_line_width": str(args.width),
        "internal_solid_infill_line_width": str(args.width),
        "top_surface_line_width": str(args.width),
        "sparse_infill_density": f"{args.density * 100:g}%",
        "sparse_infill_pattern": args.pattern,
        "enable_support": "1" if args.support else "0",
        "brim_type": "no_brim",
        "skirt_loops": "0",
        "enable_prime_tower": "0",
        "ironing_type": "no ironing",
        "gcode_comments": "1",
        "exclude_object": "0",
        "seam_position": "nearest",
    })
    json.dump(machine, open(machine_path, "w"), indent=1)
    json.dump(process, open(process_path, "w"), indent=1)
    cmd = [args.orca, "--slice", "0", "--outputdir", out,
           "--datadir", data,
           "--load-settings", f"{machine_path};{process_path}", *models]
    if not run(cmd, log):
        return None
    produced = glob.glob(os.path.join(out, "*.gcode"))
    if not produced:
        return None
    # Orca writes plate_1.gcode inside its own output directory. Copy it next to the other
    # two, so --keep leaves a file that can be measured again instead of one that is deleted
    # with the work directory.
    kept = os.path.join(work, "orca.gcode")
    shutil.copyfile(produced[0], kept)
    return kept


def slice_prusa(args, models, work, log):
    """PrusaSlicer, one part per invocation, summed for a plate.

    Three ways to ask it for a plate all fail: with several files on the command line it
    silently slices the last one (a plate comparison then reads 65 % high because two thirds
    of it are missing), `--merge --dont-arrange` keeps every model at its own origin and these
    fixtures all share one, and plain `--merge` **segfaults** on these three parts in 2.9.7.
    So a plate is the sum of its parts here, which is the more useful figure anyway: compared
    with this engine slicing the same plate, it is an additivity test as well.
    """

    # HELD_EQUAL applied to this engine only is not held equal: PrusaSlicer 2.9 ships
    # extra_perimeters = 1 and the oracle forces the engine to 0, so on a model with
    # stepped-over layers the reference prints an extra loop and the comparison reads as a
    # wall deficit. --load with an ini is how a key with no boolean switch is set.
    held = os.path.join(work, "prusa-held.ini")
    with open(held, "w") as ini:
        for key, value in {**HELD_EQUAL, **PRUSA_HELD_EQUAL}.items():
            ini.write(f"{key} = {value}\n")

    def one(part, out):
        cmd = [args.prusa, "--export-gcode", "--output", out, "--load", held,
               "--layer-height", str(args.layer_height),
               "--first-layer-height", str(args.layer_height),
               "--fill-density", f"{args.density * 100:g}%",
               "--fill-pattern", args.pattern,
               "--perimeters", str(args.walls),
               "--top-solid-layers", str(args.top),
               "--bottom-solid-layers", str(args.bottom),
               "--extrusion-width", str(args.width),
               "--first-layer-extrusion-width", str(args.width),
               "--skirts", "0", "--brim-width", "0",
               *(["--support-material"] if args.support else []),
               part]
        return run(cmd, log)

    gcode = os.path.join(work, "prusa.gcode")
    if len(models) == 1:
        return gcode if one(models[0], gcode) else None
    parts = []
    for i, part in enumerate(models):
        out = os.path.join(work, f"prusa-{i}.gcode")
        if not one(part, out):
            return None
        parts.append(out)
    with open(gcode, "w") as dst:
        for part in parts:
            dst.write(open(part, errors="replace").read())
    return gcode


def seam_stats(path):
    """Where each layer's outer wall starts, and how far that moves between layers.

    A seam is the point where the outermost loop begins and ends, so its position is the
    first point of the layer's outer-wall extrusion. Volume cannot see a seam at all, and a
    seam that jumps around is the most visible defect a slicer can produce - so this reports
    the distance the seam moves from one layer to the next. Smaller is better and zero means
    every layer put its seam in the same place.
    """
    layer = 0.0
    tag = ""
    armed = False
    points = {}
    for line in open(path, errors="replace"):
        text = line.strip()
        if text.startswith(";TYPE:"):
            tag = text[6:].strip().lower()
            armed = True
            continue
        if text.startswith(";"):
            continue
        body = text.split(";")[0].strip()
        if not body.startswith(("G1", "G0")):
            continue
        tokens = body.split()
        x = y = z = None
        for token in tokens[1:]:
            key = token[:1].upper()
            try:
                value = float(token[1:])
            except ValueError:
                continue
            if key == "X":
                x = value
            elif key == "Y":
                y = value
            elif key == "Z":
                z = value
        if z is not None and x is None and y is None:
            layer = z
            continue
        if x is None and y is None:
            continue
        if armed and ("external perimeter" in tag or tag in ("outer wall", "perimeter")):
            points.setdefault(round(layer, 2), (x, y))
            armed = False
    order = sorted(points)
    jumps = []
    for a, b in zip(order, order[1:]):
        (x0, y0), (x1, y1) = points[a], points[b]
        jumps.append(math.hypot(x1 - x0, y1 - y0))
    if not jumps:
        return 0, 0.0, 0.0
    jumps.sort()
    return len(order), jumps[len(jumps) // 2], sum(jumps) / len(jumps)


def compare(results, tolerance, model, reference="orca"):
    """Per-feature volumes are reported as diagnostics; the total is the gate against **one**
    reference slicer.

    Until 2026-12-09 the yardstick was the mean of both references, and that made the target
    something neither slicer actually produces: on the six models in the panel they differ
    from each other by 5-16 % per class and 1-8 % in total, so a number can sit "between"
    them while being 4 % from each. The reference is now named, OrcaSlicer by default, and
    the other slicer is printed as context - it says which side of Orca a number falls on,
    and nothing more.

    Feature classes are not comparable across slicers by design. OrcaSlicer and
    PrusaSlicer extend solid infill into the perimeter band and add a line at
    each end of every infill span, while this engine's wall beads already cover
    that band. At 15% density those policies move 15-25% of the infill class
    without changing the part, so gating on a class would flag a policy
    difference as a bug. The deposited total is comparable, and that is what the
    tolerance applies to.
    """
    # "other" is printed when it is non-zero, because a table of classes that does not add
    # up to its own total is a table a reader cannot check.
    # A reference can refuse a model - OrcaSlicer calls `thin_wall.stl` an empty first layer -
    # and a run that fails because one of them stayed home would hide the other's verdict.
    # The named reference is the judge when it answered; otherwise the one that did, and the
    # summary says which (the warning above already says the spread is not measured).
    names = [n for n in results if n != "hfw"]
    anchor_name = reference if reference in names else (names[0] if names else None)
    order = ["wall", "skin", "sparse", "thin", "other"]
    rows = []
    for kind in order:
        values = {name: r.get(kind, 0.0) for name, r in results.items()}
        if all(v == 0.0 for v in values.values()):
            continue
        hfw = values.get("hfw", 0.0)
        anchor = values.get(anchor_name, 0.0) if anchor_name else 0.0
        delta = (hfw - anchor) / anchor * 100.0 if anchor > 0 else float("nan")
        rows.append((kind, hfw, values.get("orca", 0.0), values.get("prusa", 0.0), delta))
    total = {name: sum(r.values()) for name, r in results.items()}
    refs = [v for name, v in total.items() if name != "hfw"]
    anchor_total = total.get(anchor_name, 0.0) if anchor_name else 0.0
    delta = (total.get("hfw", 0.0) - anchor_total) / anchor_total if anchor_total else float("nan")
    references_agree = 0.0
    if len(refs) == 2 and max(refs) > 0:
        references_agree = abs(refs[0] - refs[1]) / max(refs)
    status = "NONE" if not refs or anchor_name is None else (
        "PASS" if abs(delta) <= tolerance else "FAIL")
    # Two different questions, and the difference matters. The tolerance above is a
    # symmetric band around the reference mean; "between the references" is the stricter
    # question of whether this engine's number lies inside the interval the two of them
    # bound. A run can pass the first and fail the second (a number just under both), so
    # both are printed and neither is called the other.
    hfw_total = total.get("hfw", 0.0)
    if len(refs) < 2:
        placement = "one reference only"
    elif min(refs) < hfw_total < max(refs):
        placement = "between the two references"
    elif hfw_total <= min(refs):
        placement = "below both references"
    else:
        placement = "above both references"
    # The count travels with the spread: 0.0 % from a single reference is not agreement,
    # it is one number compared with itself, and it used to be printed as if it were.
    return (
        rows,
        total,
        delta * 100.0,
        abs(delta),
        status,
        references_agree,
        len(refs),
        placement,
        anchor_name,
    )


def layer_rows(produced, order=("hfw", "orca", "prusa")):
    """Per-layer volume for every slice, so a total can be localised.

    A total tells you *that* two slicers disagree; it cannot tell you where. The
    per-layer table is the instrument that ends the guessing: a rule that is
    wrong shows as a band of adjacent layers with a constant offset, a stage that
    dropped work shows as one layer, and a difference spread evenly across a
    curved part is a bead-width or spacing question rather than a region one.
    """
    layers = {name: parse_layers(path) for name, path in produced.items()}
    totals = {}
    for name, per in layers.items():
        for layer, kinds in per.items():
            totals.setdefault(layer, {})[name] = sum(kinds.values())
    return layers, totals


def report_layers(produced, worst=6):
    """Print the per-layer comparison a total cannot show."""
    layers, totals = layer_rows(produced)
    if "hfw" not in layers:
        return
    refs = [n for n in produced if n != "hfw"]
    if not refs:
        return
    common = sorted(set(layers["hfw"]) & set.intersection(
        *(set(layers[n]) for n in refs)))
    if not common:
        print("  per layer: no layer is present in every slice")
        return
    print(f"  per layer ({len(common)} layers, mm³ of plastic, hfw against the reference mean):")
    deltas = []
    for layer in common:
        hfw = sum(layers["hfw"][layer].values())
        ref = sum(totals[layer].get(n, 0.0) for n in refs) / len(refs)
        deltas.append((hfw - ref, layer, hfw, ref))
    spread = sorted(deltas, key=lambda t: -abs(t[0]))[:worst]
    median = sorted(d[0] for d in deltas)
    mid = median[len(median) // 2]
    for delta, layer, hfw, ref in spread:
        pct = delta / ref * 100.0 if ref else float("nan")
        print(f"    z={layer:6.2f}  hfw {hfw:8.2f}  ref {ref:8.2f}  {delta:+8.2f} ({pct:+6.1f}%)")
    near = sum(1 for d in deltas if abs(d[0]) <= 0.01 * (d[3] or 1.0))
    print(f"    median layer delta {mid:+6.2f} mm³; {near} of {len(deltas)} layers within 1 % of the reference")
    # Which layers carry the difference, and what it is made of. Sorted by size
    # until the biggest ones account for nine tenths of the absolute difference:
    # a spread of 1 % over every layer and a band of six layers at +20 % look
    # nothing alike, and only one of them has a cause.
    by_size = sorted(deltas, key=lambda t: -abs(t[0]))
    total_abs = sum(abs(d[0]) for d in deltas)
    outside, carried = [], 0.0
    for entry in by_size:
        outside.append(entry)
        carried += abs(entry[0])
        if total_abs and carried >= 0.9 * total_abs:
            break
    if not outside:
        return
    print(f"    the {len(outside)} largest layers carry {carried:.0f} of {total_abs:.0f} mm³ "
          f"of absolute difference ({carried / total_abs * 100:.0f} % of it)")
    by_kind = {}
    for _, layer, _, _ in outside:
        for kind in set(layers["hfw"][layer]) | {
                k for n in refs for k in layers[n].get(layer, {})}:
            hfw = layers["hfw"][layer].get(kind, 0.0)
            ref = sum(layers[n].get(layer, {}).get(kind, 0.0) for n in refs) / len(refs)
            entry = by_kind.setdefault(kind, [0.0, 0.0])
            entry[0] += hfw
            entry[1] += ref
    print("    those layers, by class (hfw vs ref mean, mm³):")
    for kind, (hfw, ref) in sorted(by_kind.items(), key=lambda kv: -abs(kv[1][0] - kv[1][1])):
        delta = hfw - ref
        pct = delta / ref * 100.0 if ref else float("nan")
        print(f"      {kind:8s} hfw {hfw:8.2f}  ref {ref:8.2f}  {delta:+8.2f} ({pct:+6.1f}%)")


def mesh_volume(path):
    """The volume of a closed mesh, exactly, from its triangles.

    This is the one number in this file that owes nothing to a slicer: a closed, consistently
    wound surface encloses a volume, and the divergence theorem gives it as the sum of
    `dot(a, cross(b, c)) / 6` over its triangles. It is the standard every slicer in the panel
    is judged by, so a fixture's answer does not move when OrcaSlicer is upgraded or when one
    of them changes a label.

    Read as binary first and as ASCII when that fails: a binary STL's triangle count is at
    offset 80 and must account for the file length exactly, which is a cheap and reliable test.
    """
    import struct

    data = open(path, "rb").read()
    tris = []
    guessed = None
    if len(data) > 84:
        count = struct.unpack("<I", data[80:84])[0]
        if 84 + count * 50 == len(data):
            guessed = "binary"
    if guessed == "binary":
        for i in range(count):
            base = 84 + i * 50 + 12
            v = struct.unpack("<9f", data[base:base + 36])
            tris.append(((v[0], v[1], v[2]), (v[3], v[4], v[5]), (v[6], v[7], v[8])))
    else:
        vertices = []
        for line in data.decode("utf-8", "replace").splitlines():
            parts = line.split()
            if len(parts) == 4 and parts[0].lower() == "vertex":
                vertices.append(tuple(float(x) for x in parts[1:]))
        tris = [tuple(vertices[i:i + 3]) for i in range(0, len(vertices) - 2, 3)]
    total = 0.0
    for a, b, c in tris:
        total += (
            a[0] * (b[1] * c[2] - b[2] * c[1])
            + a[1] * (b[2] * c[0] - b[0] * c[2])
            + a[2] * (b[0] * c[1] - b[1] * c[0])
        ) / 6.0
    return abs(total)


def slicer_version(binary):
    """The first line that names a version, or the binary's path when it will not say.

    `orca-slicer --version` rejects the flag: it prints an error banner on stderr and its own
    banner on stdout, so this reads both and keeps the first line with a version number in it.
    """
    try:
        run = subprocess.run([binary, "--version"], capture_output=True, text=True, timeout=60)
        for line in (run.stdout + "\n" + run.stderr).splitlines():
            if re.search(r"\d+\.\d+", line) and "Invalid" not in line:
                return line.strip()
    except (OSError, subprocess.SubprocessError):
        pass
    return binary


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("models", nargs="+")
    parser.add_argument("--hfw", default="target/release/hfw-cli")
    parser.add_argument("--orca", default=shutil.which("orca-slicer") or "orca-slicer")
    parser.add_argument("--prusa", default=shutil.which("prusa-slicer") or "prusa-slicer")
    parser.add_argument("--profile", default="profiles/voron_klipper.cfg")
    parser.add_argument("--layer-height", type=float, default=0.2)
    parser.add_argument("--density", type=float, default=0.15)
    parser.add_argument("--walls", type=int, default=3)
    parser.add_argument("--width", type=float, default=0.4)
    parser.add_argument("--top", type=int, default=5)
    parser.add_argument("--bottom", type=int, default=4)
    parser.add_argument("--pattern", default="rectilinear")
    parser.add_argument("--tolerance", type=float, default=0.10,
                        help="fractional tolerance against the named reference")
    parser.add_argument("--truth", action="store_true",
                        help="judge against the model's own volume instead of the reference: "
                             "only meaningful with --density 1.0")
    parser.add_argument("--reference", default="orca", choices=("orca", "prusa"),
                        help="the slicer this engine is judged against; the other is context")
    parser.add_argument("--markdown", action="store_true")
    parser.add_argument("--layers", action="store_true",
                        help="print the per-layer comparison a total cannot show")
    parser.add_argument("--keep", action="store_true",
                        help="keep the work directory for inspection")
    parser.add_argument("--seams", action="store_true",
                        help="report where each layer puts its outer-wall seam")
    parser.add_argument("--support", action="store_true",
                        help="generate supports on all three slicers")
    parser.add_argument("--plate", action="store_true",
                        help="slice every model together on one bed, not one at a time")
    parser.add_argument("--keep-flow", action="store_true",
                        help="use the profile's flow multiplier instead of 1.0")
    args = parser.parse_args()

    for tool in (args.hfw, args.orca, args.prusa):
        if not shutil.which(tool) and not os.path.exists(tool):
            print(f"missing tool: {tool}", file=sys.stderr)
            return 2

    failures = 0
    printed_reference = False
    # A plate is several objects on one bed. Placement differs between the slicers and does
    # not matter for the number this compares - deposited volume - as long as none of them
    # overlaps or clips an object, so a plate is one job per slicer.
    jobs = ([args.models] if args.plate else [[m] for m in args.models])
    for models in jobs:
        for model in models:
            if not os.path.exists(model):
                print(f"missing model: {model}", file=sys.stderr)
                return 2
        label = models[0] if len(models) == 1 else " + ".join(os.path.basename(m) for m in models)
        work = tempfile.mkdtemp(prefix="hfw-oracle-")
        log = open(os.path.join(work, "oracle.log"), "w")
        print(f"\n=== {label}")
        produced = {}
        hfw = slice_hfw(args, models, work, log)
        if hfw:
            produced["hfw"] = hfw
        orca = slice_orca(args, models, work, log)
        if orca:
            produced["orca"] = orca
        prusa = slice_prusa(args, models, work, log)
        if prusa:
            produced["prusa"] = prusa
        if not hfw:
            print("  hfw produced no G-code; see", os.path.join(work, "oracle.log"))
            failures += 1
        results = {name: parse_gcode(path) for name, path in produced.items()}
        times = {name: parse_time(path) for name, path in produced.items()}
        reason, tolerance = EXPECTED.get(
            os.path.basename(models[0]) if len(models) == 1 else "", (None, args.tolerance))
        (rows, total, total_delta, worst, status, agreement, reference_count, placement,
         anchor) = compare(results, tolerance, label, args.reference)
        # The reference moves between releases, and a bar that quietly moves with it is not a
        # bar: the binary that produced this row is named once, in the summary line below.
        if not printed_reference:
            printed_reference = True
            binary = args.orca if (anchor or args.reference) == "orca" else args.prusa
            print(f"  reference {anchor or args.reference}: {slicer_version(binary)}")
        spread_text = (
            f"reference spread {agreement * 100:.1f}%"
            if reference_count >= 2
            else "one reference: no spread to report"
        )
        truth = mesh_volume(models[0]) if len(models) == 1 else None
        if args.truth and truth:
            truth_rows = []
            for name, per in results.items():
                vol = sum(per.values())
                truth_rows.append((name, vol, (vol - truth) / truth * 100.0))
            worst_name, worst_vol, worst_dev = max(truth_rows, key=lambda r: abs(r[2]))
            if args.markdown:
                print(f"| slicer | deposited mm3 | model mm3 | vs model |")
                print("|---|---:|---:|---:|")
                for name, vol, dev in truth_rows:
                    print(f"| {name} | {vol:.1f} | {truth:.1f} | {dev:+.2f}% |")
                print()
            else:
                print(f"  {'slicer':8s} {'deposited':>12s} {'model':>10s} {'vs model':>9s}")
                for name, vol, dev in truth_rows:
                    print(f"  {name:8s} {vol:12.1f} {truth:10.1f} {dev:+8.2f}%")
            hfw_dev = [dev for name, _, dev in truth_rows if name == "hfw"][0]
            status = "PASS" if abs(hfw_dev) <= tolerance * 100.0 else "FAIL"
            print(f"  {status}: hfw {hfw_dev:+.2f}% from the model's own volume "
                  f"({truth:.1f} mm3), tolerance {tolerance * 100:.0f}%")
        where_text = f"hfw {placement}"
        if reference_count < 2:
            print(
                "  warning: only one reference came back, so the deviation is against it"
                " alone - this is not agreement, and the spread is not measured",
                file=sys.stderr,
            )

        if args.markdown:
            print(f"| feature | hfw mm3 | Orca mm3 | Prusa mm3 | hfw vs {anchor} |")
            print("|---|---:|---:|---:|---:|")
            for kind, h, o, p, delta in rows:
                print(f"| {kind} | {h:.1f} | {o:.1f} | {p:.1f} | {delta:+.1f}% |")
            print(f"| **total** | {total.get('hfw', 0):.1f} | {total.get('orca', 0):.1f} | "
                  f"{total.get('prusa', 0):.1f} | {total_delta:+.1f}% |")
            time_row = time_line(times)
            if time_row:
                print(time_row.replace("  ", "| ", 1))
            print(f"\n`{status}` total deviation {total_delta:+.1f}% from {anchor} "
                  f"(tolerance {tolerance * 100:.0f}%), " + spread_text + f", {where_text}"
                  + (f" — expected divergence: {reason}" if reason else "") + "\n")
        else:
            print(f"  {'feature':8s} {'hfw':>10s} {'Orca':>10s} {'Prusa':>10s} "
                  f"{'vs ' + (anchor or args.reference):>9s}")
            for kind, h, o, p, delta in rows:
                print(f"  {kind:8s} {h:10.1f} {o:10.1f} {p:10.1f} {delta:+8.1f}%")
            print(f"  {'total':8s} {total.get('hfw', 0):10.1f} {total.get('orca', 0):10.1f} "
                  f"{total.get('prusa', 0):10.1f} {total_delta:+8.1f}%")
            time_row = time_line(times)
            if time_row:
                print(time_row)
            print(f"  {status}: total deviation {total_delta:+.1f}% from {anchor} "
                  f"(tolerance {tolerance * 100:.0f}%), " + spread_text + f", {where_text}")
            if reason:
                print(f"  expected divergence: {reason}")
            if args.seams:
                print(f"  {'seam':8s} {'layers':>7s} {'median jump':>12s} {'mean jump':>10s}")
                for name, path in produced.items():
                    n, med, avg = seam_stats(path)
                    print(f"  {name:8s} {n:7d} {med:11.2f}mm {avg:9.2f}mm")
        # Both output modes carry the per-layer table: `--markdown --layers` used to print
        # the total table and silently drop it, which read as "the mode does not work".
        if args.layers:
            report_layers(produced)
        log.close()
        if status != "PASS":
            failures += 1
        if not args.keep:
            shutil.rmtree(work, ignore_errors=True)
        elif not args.markdown:
            print(f"  kept {work}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
