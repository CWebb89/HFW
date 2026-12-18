"""Replay the recorded headless integration baseline in a new directory, offline."""

import argparse
import hashlib
import os
from pathlib import Path
import runpy
import subprocess

ROOT = Path(__file__).resolve().parents[1]
BASELINE = ROOT / "docs/baseline"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def manifest(name):
    path = BASELINE / f"{name}.sha256"
    print(name, digest(path))
    entries = {}
    for line in path.read_text().splitlines():
        if line.startswith("#"):
            continue
        expected, relative = line.split("  ", 1)
        if relative in entries or Path(relative).is_absolute() or ".." in Path(relative).parts:
            raise SystemExit(f"Invalid manifest path: {relative}")
        entries[relative] = expected
    return entries


def snapshot(source, destination, name):
    for relative, expected in manifest(name).items():
        try:
            data = (source / relative).read_bytes()
        except FileNotFoundError:
            raise SystemExit(f"Missing {name} input: {relative}") from None
        if hashlib.sha256(data).hexdigest() != expected:
            raise SystemExit(f"Not the recorded {name} input: {relative}")
        path = destination / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("nextlayer", type=Path, help="NextLayer-rust source directory")
    parser.add_argument("run", type=Path, help="new evidence directory")
    parser.add_argument("--hfw", type=Path, default=ROOT, help="alternate HFW source directory")
    args = parser.parse_args()
    run = args.run.resolve()
    try:
        run.mkdir()
    except FileExistsError:
        raise SystemExit("Use a new evidence directory for each run") from None
    hfw = run / "HFW"
    app = run / "NextLayer-rust"
    snapshot(args.hfw, hfw, "hfw")
    snapshot(args.nextlayer, app, "nextlayer")
    expected = manifest("outputs")

    os.environ.update(CARGO_NET_OFFLINE="true", HFW_THREADS="4")
    suite = runpy.run_path(str(app / "tools/compare-hfw"))
    if set(expected) != {"Cargo.lock"} | {f"{name}/app.gcode" for name in suite["FIXTURES"]}:
        raise SystemExit("Fixture list does not match the recorded outputs")
    subprocess.run(["rustc", "-vV"], check=True)
    subprocess.run(["cargo", "-V"], check=True)
    subprocess.run(
        ["cargo", "build", "--frozen", "--release", "-p", "hfw-cli", "--target-dir", hfw / "target"],
        cwd=hfw,
        check=True,
    )
    cli = hfw / "target/release/hfw-cli"
    results = run / "results"
    results.mkdir()
    adapter = suite["build_adapter"](hfw, results)
    for binary in (cli, adapter):
        print(binary.name, digest(binary))
    if digest(results / "Cargo.lock") != expected["Cargo.lock"]:
        raise SystemExit("Scratch adapter dependency resolution changed")

    profile = hfw / "profiles/voron_klipper.cfg"
    for name in suite["FIXTURES"]:
        model = hfw / "fixtures" / f"{name}.stl"
        out = results / name
        suite["compare"](cli, adapter, profile, model, out, fixture=True)
        for label in ("app", "reopened", "plate", "loose", "repeat"):
            if digest(out / f"{label}.gcode") != expected[f"{name}/app.gcode"]:
                raise SystemExit(f"{name}/{label} differs from the recorded G-code")
    print("All bundled exports verified and matched the integration baseline.")


if __name__ == "__main__":
    main()
