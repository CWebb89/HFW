# HFW

A headless FFF slicing engine in Rust: a model in, printable G-code out, plus an
independent verifier that re-reads the file and checks it before anyone prints it.

It is the merge of two earlier prototypes (a variable-width wall generator and an
integer slicing pipeline). **NextLayer-rust** (`~/dev/NextLayer-rust`) links it as a
Rust library — a plate in, verified G-code out — and the frozen Qt application still
reaches it through `hfw-cli`. It handles one extruder and one material: STL and 3MF,
single and multi-object plates, Klipper and Marlin.

## Read this first

| document | answers |
|---|---|
| `docs/START-HERE.md` | the whole picture: the projects, how they fit, what to run, how to work with the agent |
| `docs/STATUS.md` | where the engine stands, with a command behind every number |
| `docs/EXPLAINED.md` | the pipeline and the parity numbers in plain words |
| `docs/ROADMAP.md` | the order of work and why it is that order |
| `docs/ENGINE-PARITY.md` | the capability checklist, each item with how it is measured |
| `docs/BUGS.md` | one defect per entry: symptom, cause, fix, reproduction |
| `docs/SETTINGS-LEDGER.md` | every setting, applied or not, generated from the reference dialect |
| `docs/ORACLE.md` | measured agreement with OrcaSlicer and PrusaSlicer |
| `docs/README.md` | what every other document is for |

## Build and check

```fish
cargo build --release --workspace
fish scripts/test-hfw.fish
```

The gate runs formatting, Clippy with `-D warnings`, **753 tests (13 skipped)**, the release build,
and **85 end-to-end sections** that run the real binary and read the real output: layer counts,
determinism, material ratios against the model's own volume, every infill pattern, the verifier,
profile rejection, the corpus, and the reference comparison when both other slicers are installed. It
ends with `ALL HFW ENGINE CHECKS PASSED.`

## Use

```fish
# one layer, as an SVG where stroke width is the real bead width
hfw fixtures/cube.stl --z 10 --svg /tmp/layer.svg

# a full stack with a per-layer report
hfw fixtures/sphere.stl --layer-height 0.2 --out-dir /tmp/sphere

# printable G-code for a Voron, verified before you trust it
hfw fixtures/cube.stl --profile profiles/voron_klipper.cfg --gcode /tmp/cube.gcode

# a plate: several STLs, or a 3MF whose build items carry their own placement
hfw a.stl b.stl project.3mf --profile profiles/voron_klipper.cfg --gcode plate.gcode

# a whole profile collection: pick one machine, process and filament
hfw --bundle /opt/orca-slicer/resources/profiles --list-bundle
hfw part.stl --bundle /opt/orca-slicer/resources/profiles \
    --machine "Voron 2.4 350 0.4 nozzle" --process "0.20mm Standard @Voron" \
    --filament "Generic PLA" --gcode part.gcode

# check a file from any slicer
hfw --check-gcode /tmp/cube.gcode --profile profiles/voron_klipper.cfg

# the same job as JSON, for a caller rather than a person
hfw fixtures/cube.stl --profile profiles/voron_klipper.cfg --json --gcode /tmp/cube.gcode
```

`--json` writes one document to stdout (schema, mesh counts, the settings actually
applied, per-layer counts and volumes, the file's totals, the verifier's verdict)
and sends prose to stderr, so a caller never scrapes text. `hfw --help` lists the
rest.

## What works today

- **Slicing** on exact integer nanometres; open or branching contours are reported,
  never invented; STL and 3MF, plates of objects, a project file that reopens to
  byte-identical G-code; cut and split.
- **Walls** as beads divided from each layer's measured section, so a feature narrower
  than its walls is filled by its own beads rather than by a strand beside them; a gap
  pass for what the beads leave, thin walls at their measured width, corner recovery,
  elephant-foot and size compensation. A classic offset ladder is kept as
  `--mode classic`.
- **Infill**: twelve patterns (everything libslic3r has except lightning), a per-island
  solid threshold, ironing, and a sparse anchor that joins fill lines along the wall
  without being applied to solid skin.
- **Bridges**: spans over air and internal bridges over sparse fill, each with one mask
  owner and printed one nozzle diameter tall, as both references print them.
- **Supports**: normal and tree bodies, interface layers, build-plate-only mode,
  enforcers and blockers, support and seam painting.
- **Surface**: scarf seams, staggered inner seams, seam gap, fuzzy skin, brims
  including hole brims, raft, draft shield.
- **Emission**: Klipper and Marlin dialects, arcs, pressure advance, per-feature
  cooling and acceleration, a time estimate planned move by move with the machine's
  own cornering model, PNG/QOI thumbnails, binary G-code, pauses, colour changes,
  substitutions, and a verifier that re-reads the file.
- **Presets**: the PrusaSlicer/OrcaSlicer dialect, whole vendor bundles with
  inheritance resolved, and machine start-G-code placeholders substituted at intake
  or emission.
- **The application boundary**: the C ABI, the plate document, per-object settings,
  the preview document and the move plan, a polled job thread that writes
  byte-identical G-code, undo snapshots, text as a prism.
- **Settings**: 303 of 363 the reference defines for one extruder (99 % of those a
  one-extruder machine can use).

## What it does not do

Multi-material, toolchangers and MMU (no hardware; 56 settings wait with it).
STEP/IGES import and AMF reading. Lightning infill, snug and organic supports, travel
routing outside the part. Nesting on outlines rather than bounding boxes, and SLA.
Each is on `docs/PARITY-BACKLOG.md` with a cost beside it.

## Licence

MIT OR Apache-2.0, at your option — `LICENSE-MIT`, `LICENSE-APACHE`. No
third-party source was copied; `MIGRATION.md` records what came from the two
prototypes and how provenance was checked.
