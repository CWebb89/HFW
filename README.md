# HFW

HFW is the independent Rust slicing engine behind **NextLayer-rust**, a desktop
slicer for filament printers. The aim is to make parts people can use, reproduce
and share, starting with single-material printing.

NextLayer-rust provides the workspace, settings and preview. It calls HFW's Rust
libraries directly. HFW turns STL or 3MF models into layers, plans where plastic
goes, writes Klipper or Marlin G-code and independently checks the emitted file.
The command-line tool exercises the engine without the app.

**Experimental — for development and inspection.** A verification pass is not
proof of print quality or compatibility with a machine. Do not print archived
jobs. Older files passed checks despite starting paths with filament retracted.

## Start here

- **Interested in the slicer?** [How it works](docs/START-HERE.md) · [What has actually printed](docs/STATUS.md)
- **Working on the engine?** [Development plan](docs/ROADMAP.md) · [Reliability checks and limits](docs/RELIABILITY.md) · [Contributor rules](AGENTS.md)
- **Reproducing the first workflow?** [Offline cube and app acceptance checks](docs/FIRST-WORKFLOW.md)
- **Looking for details?** [Documentation index](docs/README.md)

## Build and check

From the repository root, with Rust, Fish and Python 3.11 or newer installed:

```fish
cargo build --release --workspace
fish scripts/test-hfw.fish
```

The software gate runs formatting, Clippy, tests, a release build and checks of
the real output. It compares HFW's deposited volumes with the checked-in
[baseline](corpus/baseline.json). It never launches another slicer or a printer.
Read the skips as well as the final `ALL HFW ENGINE CHECKS PASSED.` line.

**Optional benchmark:** after the release build, run
`fish scripts/benchmark-slicers.fish` with PrusaSlicer and OrcaSlicer installed.
It runs the [oracle panel](docs/ORACLE.md) and the live corpus comparisons.
Its result is separate from engine verification.

## Use

```fish
# one layer, as an SVG where stroke width is the real bead width
./target/release/hfw-cli fixtures/cube.stl --z 10 --svg /tmp/layer.svg

# a full stack with a per-layer report
./target/release/hfw-cli fixtures/sphere.stl --layer-height 0.2 --out-dir /tmp/sphere

# generate a Voron file for inspection
./target/release/hfw-cli fixtures/cube.stl --profile profiles/voron_klipper.cfg --gcode /tmp/cube.gcode

# a plate: several STLs, or a 3MF whose build items carry their own placement
./target/release/hfw-cli a.stl b.stl project.3mf --profile profiles/voron_klipper.cfg --gcode plate.gcode

# a whole profile collection: pick one machine, process and filament
./target/release/hfw-cli --bundle /opt/orca-slicer/resources/profiles --list-bundle
./target/release/hfw-cli part.stl --bundle /opt/orca-slicer/resources/profiles \
    --machine "Voron 2.4 350 0.4 nozzle" --process "0.20mm Standard @Voron" \
    --filament "Generic PLA" --gcode part.gcode

# check a file from any slicer
./target/release/hfw-cli --check-gcode /tmp/cube.gcode --profile profiles/voron_klipper.cfg

# the same job as JSON, for a caller rather than a person
./target/release/hfw-cli fixtures/cube.stl --profile profiles/voron_klipper.cfg --json --gcode /tmp/cube.gcode
```

`--json` writes one document to stdout and sends prose to stderr.
[Job totals](docs/BUGS.md#r9--cli-job-reports) do not require `--out-dir`.
[Height overrides](docs/BUGS.md#r10--exported-layer-heights) now reach the
export metadata. Repeat the same height flags with `--check-gcode` so the
verifier checks the intended first extrusion.
`./target/release/hfw-cli --help` lists the rest.

## Scope

The first target is dependable single-material FFF printing. Work includes
variable-width walls, solid surfaces and infill, bridges, supports, seams,
multi-object plates and preset import. These are not equally mature. See
[known limitations](docs/RELIABILITY.md) before evaluating a profile.
Multi-material printing, toolchangers and resin printing are outside this target.

## Licence

[MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE), at your option.
See [project origins](MIGRATION.md) and [provenance](docs/PROVENANCE.md).
