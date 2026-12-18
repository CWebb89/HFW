"""Prepare local, blinded Phase 2 jobs. Run via prepare-coupons.fish, never upload."""

import hashlib
import json
import math
import os
from pathlib import Path
import random
import shutil
import struct
import subprocess
import tempfile

import oracle


HFW = Path("target/release/hfw-cli")
BASE = Path("profiles/voron_klipper.cfg")
OUTER_E_PER_MM = 0.95 * (0.2 * (0.4 - 0.2) + math.pi * 0.1**2) / oracle.FILAMENT_AREA
START = """PRINT_START BED=60 EXTRUDER=215
G90
M83
G92 E0
M107
M109 S215
SET_PRESSURE_ADVANCE ADVANCE=0.045"""
END = """G91
G1 Z10 F600
G90
PRINT_END
M104 S0
M140 S0
M107
M84"""
# name: walls, bottom, top, density, layers, deposited centreline bounds
CASES = {
    "01-towers": (2, 0, 0, 0, 60, (151.2, 198.8, 168.2, 181.8)),
    "02-top": (3, 4, 5, 1, 8, (160.2, 189.8, 164.2, 185.8)),
    "03-seam": (3, 0, 0, 0, 60, (159.2, 190.8, 159.2, 190.8)),
}


def prism(cx, outline, height):
    lo = [(cx + x, 175 + y, 0) for x, y in outline]
    hi = [(x, y, height) for x, y, _ in lo]
    for i in range(1, len(lo) - 1):
        yield lo[0], lo[i + 1], lo[i]
        yield hi[0], hi[i], hi[i + 1]
    for i in range(len(lo)):
        yield lo[i - 1], lo[i], hi[i]
        yield lo[i - 1], hi[i], hi[i - 1]


def write_model(path, name):
    def rectangle(x, y):
        return [(-x, -y), (x, -y), (x, y), (-x, y)]

    if name == "01-towers":
        faces = [t for x in (158, 192) for t in prism(x, rectangle(7, 7), 12)]
    elif name == "02-top":
        faces = list(prism(175, rectangle(15, 11), 1.6))
    else:
        angles = (i * math.tau / 128 for i in range(128))
        faces = list(prism(175, [(16 * math.cos(a), 16 * math.sin(a)) for a in angles], 12))
    with path.open("wb") as f:
        f.write(struct.pack("<80sI", b"HFW Phase 2", len(faces)))
        for a, b, c in faces:
            f.write(struct.pack("<12fH", 0, 0, 0, *a, *b, *c, 0))


def hfw_profile(path, walls, bottom, top, density):
    overrides = dict(
        nozzle_temp=215, walls=walls, bottom_layers=bottom, top_layers=top,
        slice_closing_radius=0,
        infill_density=density, skirt_loops=0, wipe="false",
        top_fill_pattern="rectilinear", bottom_fill_pattern="rectilinear",
        first_layer_speed=25, outer_wall_speed=25, inner_wall_speed=25,
        solid_speed=25, infill_speed=25, thin_speed=25, min_layer_time=0,
        infill_retract_min_travel=1.5, avoid_crossing_perimeters="false",
    )
    lines = [s for s in BASE.read_text().splitlines() if s.partition("=")[0].strip() not in overrides]
    lines.extend(f"{k} = {v}" for k, v in overrides.items())
    path.write_text("\n".join(lines) + "\n")


def orca_presets(directory, walls, bottom, top, density):
    machine = dict(oracle.ORCA_MACHINE_PRESET)
    machine.update(
        printable_height="320", machine_start_gcode=START, machine_end_gcode=END,
        disable_m73="1", accel_to_decel_enable="0", auxiliary_fan="0",
        machine_max_acceleration_extruding=["5000"], machine_max_acceleration_travel=["5000"],
        machine_max_acceleration_retracting=["5000"], use_relative_e_distances="1",
        retraction_length=["0.5"], retract_length=["0.5"], retraction_speed=["35"],
        deretraction_speed=["35"], retraction_minimum_travel=["1.5"],
        retract_when_changing_layer=["1"], wipe=["0"], z_hop=["0.2"],
        z_hop_types=["Normal Lift"], layer_gcode="", default_filament_profile=["Generic PLA"],
    )
    process = dict(oracle.ORCA_PROCESS_PRESET)
    process.update(
        layer_height="0.2", initial_layer_print_height="0.2", wall_loops=str(walls),
        slice_closing_radius="0", resolution="0.012",
        top_shell_layers=str(top), bottom_shell_layers=str(bottom),
        top_shell_thickness="0", bottom_shell_thickness="0",
        sparse_infill_density=f"{density * 100}%", sparse_infill_pattern="rectilinear",
        internal_solid_infill_pattern="rectilinear", solid_infill_direction="45",
        top_surface_pattern="rectilinear", bottom_surface_pattern="rectilinear",
        seam_position="aligned", seam_gap="0", wall_sequence="inner wall/outer wall",
        travel_speed="200", travel_speed_z="10", enable_arc_fitting="0",
        reduce_infill_retraction="0", only_one_wall_top="0", only_one_wall_first_layer="0",
        elefant_foot_compensation="0", disable_m73="1", accel_to_decel_enable="0",
    )
    for role in ("default", "travel", "initial_layer", "outer_wall", "inner_wall", "top_surface"):
        process[role + "_acceleration"] = "5000"
    process["line_width"] = "0.4"
    for role in ("initial_layer", "outer_wall", "inner_wall", "sparse_infill",
                 "internal_solid_infill", "top_surface"):
        process[role + "_line_width"] = "0.4"
        process[role + "_speed"] = "25"
    for role in ("small_perimeter", "initial_layer_infill", "gap_infill"):
        process[role + "_speed"] = "25"
    filament = {
        "type": "filament", "name": "Generic PLA", "from": "system", "inherits": "",
        "filament_type": ["PLA"], "filament_diameter": ["1.75"], "filament_density": ["1.24"],
        "filament_flow_ratio": ["0.95"], "filament_max_volumetric_speed": ["15"],
        "nozzle_temperature": ["215"], "nozzle_temperature_initial_layer": ["215"],
        "fan_min_speed": ["100"], "fan_max_speed": ["100"], "close_fan_the_first_x_layers": ["2"],
        "full_fan_speed_layer": ["3"], "slow_down_for_layer_cooling": ["0"],
        "fan_cooling_layer_time": ["1000"], "enable_pressure_advance": ["0"],
        "filament_start_gcode": [""], "filament_end_gcode": [""],
    }
    for plate in ("hot", "cool", "textured", "eng"):
        for suffix in ("", "_initial_layer"):
            filament[plate + "_plate_temp" + suffix] = ["60"]
    directory.mkdir(parents=True)
    paths = []
    for preset in (machine, process, filament):
        path = directory / (preset["type"] + ".json")
        path.write_text(json.dumps(preset, indent=2) + "\n")
        paths.append(path)
    return paths


def slice_pair(work, evidence, name):
    settings = CASES[name][:4]
    model = evidence / (name + ".stl")
    profile = evidence / "hfw.cfg"
    write_model(model, name)
    hfw_profile(profile, *settings)
    jobs = {}
    for threads in ("1", "4"):
        job = work / f"hfw-{threads}.gcode"
        with (evidence / f"hfw-{threads}.log").open("w") as log:
            subprocess.run([HFW, model, "--profile", profile, "--gcode", job],
                           env=dict(os.environ, HFW_THREADS=threads), stdout=log,
                           stderr=subprocess.STDOUT, check=True)
        if jobs and jobs["HFW"].read_bytes() != job.read_bytes():
            raise ValueError(f"{name}: HFW output depends on thread count")
        jobs.setdefault("HFW", job)
    data = work / "data"
    machine, process, filament = orca_presets(data / "system", *settings)
    for path in (machine, process, filament):
        shutil.copyfile(path, evidence / path.name)
    cmd = ["orca-slicer", "--arrange", "0", "--orient", "0", "--slice", "0",
           "--outputdir", str(work), "--datadir", str(data), "--load-settings",
           f"{machine};{process}", "--load-filaments", str(filament), str(model)]
    with (evidence / "orca.log").open("w") as log:
        if not oracle.run(cmd, log):
            raise ValueError(f"{name}: see {log.name}")
    jobs["Orca"] = work / "plate_1.gcode"
    for engine, path in jobs.items():
        result = subprocess.run([HFW, "--check-gcode", path, "--profile", profile],
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        (evidence / (engine + ".check")).write_text(result.stdout)
        if result.returncode or "verify RESULT PASS" not in result.stdout:
            raise ValueError(result.stdout)
    return jobs


def audit(path, name):
    """Extra checks for these two linear M83 writers only, not a general verifier."""
    layers, bounds = CASES[name][-2:]
    body = path.read_text()
    if body.count(START) != 1 or body.count(END) != 1:
        raise ValueError(f"{path}: review start/end macros, temperatures and pressure advance")
    before, motion = body.split(START)
    motion, after = motion.split(END)
    if any(s.partition(";")[0].strip() for s in (before + "\n" + after).splitlines()):
        raise ValueError(f"{path}: unexpected commands outside the job")
    if path.name == "plate_1.gcode":
        for key, value in {"wipe": "0", "seam_position": "aligned", "filament_flow_ratio": "0.95",
                           "retraction_minimum_travel": "1.5", "z_hop": "0.2",
                           "slice_closing_radius": "0", "wall_loops": str(CASES[name][0])}.items():
            if f"; {key} = {value}\n" not in body:
                raise ValueError(f"{path}: check resolved {key}")
    x = y = z = feed = None
    layer = fan = starts = crossings = 0
    retracted = restored = accel = False
    printed = set()
    xs, ys = [], []
    top_rows = 0
    role = ""
    for number, raw in enumerate(motion.splitlines(), before.count("\n") + START.count("\n") + 1):
        if raw.startswith(";LAYER_CHANGE"):
            layer += 1
        if raw.startswith(";TYPE:"):
            role = raw[6:].strip()
        line = raw.partition(";")[0].strip()
        if not line or line.startswith("SET_PRINT_STATS_INFO "):
            continue
        if line in ("G90", "G21", "M83", "M140 S60"):
            continue
        if line == "SET_VELOCITY_LIMIT ACCEL=5000":
            accel = True
            continue
        if line in ("M106 S255", "M106 S0", "M107"):
            fan = 255 if line == "M106 S255" else 0
            continue
        fields = line.split()
        error = f"{path}:{number}: {line}"
        if fields[0] not in ("G0", "G1"):
            raise ValueError(error)
        a = {f[0]: float(f[1:]) for f in fields[1:]}
        feed, z = a.get("F", feed), a.get("Z", z)
        e = a.get("E", 0)
        if not a.keys() & {"X", "Y"}:
            if e:
                if feed != 2100 or abs(e) != 0.5 or retracted != (e > 0) or restored:
                    raise ValueError("retraction mismatch: " + error)
                retracted, restored = e < 0, e > 0
            elif restored and "Z" in a:
                raise ValueError("lift after restore: " + error)
            continue
        u, v = a.get("X", x), a.get("Y", y)
        if e:
            if e < 0 or retracted or not accel or feed != 1500 or z != layer / 5:
                raise ValueError("deposition mismatch: " + error)
            if fan != (255 if layer >= 3 else 0):
                raise ValueError("cooling mismatch: " + error)
            starts += restored
            restored = False
            printed.add(layer)
            xs.extend((x, u))
            ys.extend((y, v))
            if role == "Outer wall" and math.hypot(u - x, v - y) > 0.6:
                if abs(e / math.hypot(u - x, v - y) - OUTER_E_PER_MM) > 0.0001:
                    raise ValueError("outer wall flow mismatch: " + error)
            if role == "Top surface" and layer == layers and abs(u - x) > 1:
                if (u - x) * (v - y) >= 0:
                    raise ValueError("top diagonal mismatch: " + error)
                top_rows += 1
        else:
            if feed != 12000 or restored:
                raise ValueError("travel after restore or wrong speed: " + error)
            if name == "01-towers" and x is not None and (x - 175) * (u - 175) < 0:
                if not retracted or z != (layer + 1) / 5:
                    raise ValueError("unprotected tower crossing: " + error)
                crossings += 1
        x, y = u, v
    if not starts or restored or not retracted or printed != set(range(1, layers + 1)):
        raise ValueError(f"{path}: incomplete job or no final park retract")
    if (min(xs), max(xs), min(ys), max(ys)) != bounds:
        raise ValueError(f"{path}: unexpected placement or rotation")
    if (name == "01-towers" and crossings < layers) or (name == "02-top" and not top_rows):
        raise ValueError(f"{path}: missing test motion")
    return f"layers={layers} bounds={bounds} restores={starts} tower_crossings={crossings}"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    root = Path(tempfile.mkdtemp(prefix="phase2-", dir="target")).resolve()
    print(f"Local preparation only: {root}", flush=True)
    evidence = root / "evidence"
    evidence.mkdir()
    for source in (Path(__file__), Path("scripts/oracle.py"), BASE):
        shutil.copyfile(source, evidence / source.name)
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    diff = subprocess.check_output(["git", "diff", "--binary", "HEAD", "--", "crates", "Cargo.*"])
    (evidence / "engine.patch").write_bytes(diff)
    version = oracle.slicer_version("orca-slicer")
    if "OrcaSlicer-2.5." not in version:
        raise ValueError(f"Review presets before using {version}")
    report = [f"HEAD {head} plus evidence/engine.patch", f"HFW SHA256 {digest(HFW)}", version]
    key = []
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        staged = Path(tmp) / "pairs"
        for name in CASES:
            folder = evidence / name
            folder.mkdir()
            work = Path(tmp) / name
            work.mkdir()
            jobs = slice_pair(work, folder, name)
            for engine, path in jobs.items():
                result = f"{name} {engine} {audit(path, name)}"
                report.append(result)
                print(result)
            pair = staged / name
            pair.mkdir(parents=True)
            for label, engine in zip("AB", random.SystemRandom().sample(list(jobs), 2)):
                filename = f"{name}-{label}.gcode"
                shutil.copyfile(jobs[engine], pair / filename)
                key.append(f"{filename} {engine}")
        (evidence / "key.txt").write_text("\n".join(key) + "\n")
        (evidence / "report.txt").write_text("\n".join(report) + "\n")
        staged.rename(root / "pairs")
    files = sorted(p for p in root.rglob("*") if p.is_file())
    (root / "SHA256SUMS").write_text("".join(f"{digest(p)}  {p.relative_to(root)}\n" for p in files))
    print("Software checks passed. Review docs/PRINT-TESTS.md before 01-towers. Nothing sent.")


if __name__ == "__main__":
    main()
