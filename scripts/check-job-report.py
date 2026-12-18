"""Check CLI summaries against the cube plan and its relative-E extrusion moves."""

import json
import math
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile


def extrusion_levels(gcode):
    z = None
    levels = []
    for line in gcode.splitlines():
        words = line.partition(";")[0].split()
        if not words or words[0] not in ("G0", "G1"):
            continue
        axes = {word[0]: float(word[1:]) for word in words[1:]}
        z = axes.get("Z", z)
        if axes.get("E", 0) > 0 and ("X" in axes or "Y" in axes):
            if not levels or levels[-1] != z:
                levels.append(z)
    return levels


def check_header(text, first, regular):
    headers = [line for line in text.splitlines() if line.startswith("; layer_height = ")]
    assert headers == [f"; layer_height = {regular} first_layer_height = {first}"], headers


def check(binary, directory, first, regular, *overrides):
    reference = None
    for threads, diagnostics in (("1", False), ("4", True)):
        output = directory / f"{first}-{regular}-{threads}.gcode"
        command = [binary, "fixtures/cube.stl", "--profile", "profiles/voron_klipper.cfg",
                   *overrides, "--json", "--gcode", output]
        if diagnostics:
            command.extend(["--out-dir", directory / f"layers-{first}-{regular}"])
        result = subprocess.run(command, env=dict(os.environ, HFW_THREADS=threads),
                                capture_output=True, text=True, timeout=60)
        assert result.returncode == 0, result.stderr
        report = json.loads(result.stdout)
        job, layers = report["job"], report["layers"]
        assert report["verify"]["ok"] and not job["skipped_layers"], result.stderr
        assert job["layers"] == job["processed_layers"] == len(layers), job
        assert job["layers_with_paths"] == sum(layer["paths"] > 0 for layer in layers)
        for total, field in (("path_length", "length"), ("path_volume", "volume"),
                             ("starts_stops", "starts_stops")):
            expected = sum(layer[field] for layer in layers)
            assert expected > 0 and math.isclose(job[total], expected), (total, job[total], expected)
        counts = ", ".join(f"{sum(layer['counts'][key] for layer in layers)} {key}"
                           for key in ("walls", "middle", "skin", "infill"))
        assert f"Paths: {counts};" in result.stderr, result.stderr
        assert f"{job['starts_stops']} starts/stops." in result.stderr, result.stderr

        settings = report["settings"]
        assert settings["layer_height"] == regular and settings["first_layer_height"] == first, settings
        assert settings["min_bead_width"] == 0.24 and settings["printer"]["min_bead_width"] == 0.2
        gcode = output.read_bytes()
        check_header(gcode.decode(), first, regular)
        levels = extrusion_levels(gcode.decode())
        assert len(levels) == len(layers) == report["gcode"]["layers"] == report["verify"]["layers"]
        for i, (z, layer) in enumerate(zip(levels, layers)):
            expected_z = min(first + i * regular, 20.0)
            assert math.isclose(z, expected_z) and math.isclose(layer["print_z"], z), (i, z, layer)
            assert math.isclose(layer["height"], z - (levels[i - 1] if i else 0)), layer
        assert levels[-1] == 20.0
        if reference is None:
            reference = gcode, layers
        else:
            assert (gcode, layers) == reference, "diagnostics or thread count changed the cube"
    print(f"Verified {first}/{regular} mm: {len(layers)} layers, {counts}; identical exports.")
    return gcode


def check_binary(binary, directory, first, regular, overrides, plain):
    profile = directory / "binary.cfg"
    profile.write_text(Path("profiles/voron_klipper.cfg").read_text()
                       + "\nbinary_gcode = true\noutput_filename_format = {input_filename}-{layer_height}.gcode\n")
    out = directory / f"binary-{first}-{regular}"
    out.mkdir()
    subprocess.run([binary, "fixtures/cube.stl", "--profile", profile, *overrides, "--gcode", out],
                   check=True, stdout=subprocess.DEVNULL, timeout=60)
    path = out / f"cube-{regular}mm.bgcode"
    decode = runpy.run_path(str(Path(__file__).with_name("bgcode-decode.py")))["walk"]
    decoded = decode(path.read_bytes())
    assert decoded["text"].encode() == plain, "embedded G-code differs from plain export"
    block, = (b for b in decoded["blocks"] if b["type"] == "print metadata")
    settings = dict(line.split(" = ", 1) for line in block["ini"].splitlines())
    assert float(settings["first_layer_height"]) == first, settings
    assert float(settings["layer_height"]) == regular, settings
    verify = [binary, "--check-gcode", path, "--profile", profile]
    subprocess.run([*verify, *overrides], check=True, stdout=subprocess.DEVNULL, timeout=60)
    if first == 0.32:
        mismatch = subprocess.run(verify, capture_output=True, text=True, timeout=60)
        assert mismatch.returncode and "first extrusion is at Z" in mismatch.stdout + mismatch.stderr


def check_raft(binary, directory):
    profile = directory / "raft.cfg"
    profile.write_text(Path("profiles/voron_klipper.cfg").read_text()
                       + "\nraft_layers = 2\nraft_contact_distance = 0.1\n")
    output = directory / "raft.gcode"
    overrides = ["--first-layer-height", "0.12", "--layer-height", "0.16"]
    subprocess.run([binary, "fixtures/cube.stl", "--profile", profile, *overrides, "--gcode", output],
                   check=True, stdout=subprocess.DEVNULL, timeout=60)
    text = output.read_text()
    check_header(text, 0.12, 0.16)
    levels = extrusion_levels(text)
    assert levels[:4] == [0.2, 0.4, 0.62, 0.78] and levels[-1] == 20.5, levels
    subprocess.run([binary, "--check-gcode", output, "--profile", profile, *overrides],
                   check=True, stdout=subprocess.DEVNULL, timeout=60)
    print("Verified: raft heights and model clearance preserved under model overrides.")


def check_invalid_heights(binary, directory):
    for flag in ("--first-layer-height", "--layer-height"):
        output = directory / "invalid.gcode"
        result = subprocess.run([binary, "fixtures/cube.stl", "--profile", "profiles/voron_klipper.cfg",
                                 flag, "0.35", "--gcode", output], capture_output=True, text=True, timeout=60)
        key = flag[2:].replace("-", "_")
        assert result.returncode and not output.exists(), result
        assert f"'{key}'" in result.stderr and "0.35" in result.stderr, result.stderr
    print("Verified: out-of-range model heights are named and refused before export.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        for first, regular, overrides in (
            (0.2, 0.2, []),
            (0.32, 0.2, ["--first-layer-height", "0.32"]),
            (0.2, 0.16, ["--layer-height", "0.16"]),
            (0.25, 0.16, ["--first-layer-height", "0.25", "--layer-height", "0.16"]),
        ):
            plain = check(sys.argv[1], Path(tmp), first, regular, *overrides)
            check_binary(sys.argv[1], Path(tmp), first, regular, overrides, plain)
        check_raft(sys.argv[1], Path(tmp))
        check_invalid_heights(sys.argv[1], Path(tmp))
