# Engine capability checks — historical baseline

This is the software checklist recorded on 2026-12-09, not a release
scorecard. Green means the named check passed at the time. It does not
guarantee that a profile changes the correct moves or that the printed part
is competitive. Later [reliability checks](RELIABILITY.md) caught and
corrected problems in preset order, bridges, cooling and support.
The restart regression also escaped the original checks.

For current results use [status](STATUS.md) and [physical observations](real-prints.md).
For priorities use the [roadmap](ROADMAP.md). Compare other slicers by
measurement, not by reading or linking their implementations.

## The list

| # | Item | State |
|---|------|-------|
| 1 | **Settings intake** — PrusaSlicer/Orca inheritance, or a translation layer with measured coverage | **green.** `--bundle` indexes a vendor tree or a sectioned vendor file, resolves `inherits` (machine, then filament, then process), and reports every key as applied/partial/unknown. Orca's shipped library — 1463 machines, 3277 processes, 6650 filaments — indexes in under a second. Machine start-G-code placeholders are substituted at intake (a setting's value) or at emission (part extent, layer number, layer count); a token nothing can fill fails the verifier with the token and line named |
| 2 | **Per-object and per-region overrides** | **green, short on breadth.** 52 print-level keys reach an object by either spelling; five volume kinds — part, negative, support blocker, support enforcer, modifier (with its own settings); per-object layer heights; every one travels in the project file and an undo snapshot. What is short is the number of keys a region may carry, not the mechanism |
| 3 | **Arrange** — centring, packing, collision, refusal | **green.** MaxRects, best-short-side fit, a quarter turn and the two diagonals when that is what makes a part fit, spacing as air, centred on the bed, a part that cannot fit refused before slicing. Concave nesting is still refused: the packer never looks inside a box |
| 4 | **Acceleration, junction deviation, honest time estimate** | **green.** Trapezoidal planner with one junction of lookahead; per-move acceleration and junction deviation (Marlin `M205 J`, or Klipper's `square_corner_velocity` converted the way Klipper converts it). Within 4 % of the two prints whose real duration is recorded (cube 16.2 min against 16, sphere 21.8 against 21), where the kinematic sum was 5–6 % low |
| 5 | **3MF and AMF** | **green for 3MF, no AMF.** ZIP, unit, components, per-item transforms, a project's own settings, multi-plate documents. Export writes a 3MF other slicers can open plus our own side part; a saved plate reopens and slices to byte-identical G-code. Paint travels as run lengths. Still missing: AMF, plate-wide settings in the project part, and shared instances |
| 6 | **Multi-extruder and toolchanger** | **deliberately deferred.** No hardware, no second caller. The 56 multi-material settings are `missing` or `n/a` in the ledger, and asking for one is refused by name |
| 7 | **Tiled distance field** | **not started.** Four arrays per cell of the bounding box: a 200 mm plate at 0.05 mm is ~16 M cells and ~450 MB, refused by `MAX_FIELD_CELLS` rather than crashed. No output changes |
| 8 | **Internal bridges over infill** | **green 2026-12-09.** A solid layer over sparse fill is tagged `Internal bridge` only where the layer below prints sparse fill (a solid layer, a `vertical_shell` band and a span all support it), and it is printed one nozzle diameter tall as both references print it. A span over air is a separate class with its own mask, so one cell is bridged once (`BUGS.md` B-7 §2, B-8) |
| 9 | **Differential slice against libslic3r on a fixed corpus** | **green at the CLI level, not through libslic3r's API.** `scripts/corpus.py` holds six jobs, `--record` writes `corpus/baseline.json`, `--check` re-slices and fails on a 1 % move or a job outside its band; the standalone gate uses `--check-hfw` for HFW totals only. The optional oracles run as programs, not linked. Item 9's own check — a corpus driven through libslic3r's API — is the remaining piece |
| 10 | **The in-layer G-code channel and per-role fan** | **green.** `hfw_plate_set_in_layer` carries strokes the model does not describe (a calibration band, its label, width, height, speed, G-code prefix) and the writer prints each as a real bead under `;TYPE:Custom`. `hfw_plate_set_markers` carries custom G-code, pause and colour change at a height, merged with the profile's own under one Z ordering. A tool-change marker is refused rather than emitted, because toolchange is deferred and `T{n}` would name a tool the engine cannot know exists. Every feature has its own fan duty |
| 11 | **Painting and per-object layer heights** | **green for support, seam and layer heights; tool paint not started.** Per-triangle enforcer/blocker states on a mesh or plate object reach `supports::seed_masks`; a painted blocker removes every support line the bare slice built. An enforced facet pins the outer wall's seam to it; a blocked facet is never chosen. Both channels travel in the project file. Per-object `(z, height)` pairs merge the plate on Z, not on layer number |

## Detail worth keeping

### Settings intake (1)

Two paths, both work. The engine reads its own `profiles/*.cfg` with validation before slicing, and
it reads a PrusaSlicer/Orca file through `--preset`: the dialect table renames the reference key
onto the engine name, `inherits` chains resolve among the files it is given, and every key is
reported as applied, partial or unknown — never silently dropped.

`--bundle <dir>` indexes a whole vendor tree and layers one machine, one process and one filament in
the order the references use. A name the bundle lacks is an error listing the names it does hold; a
*parent* it lacks is a warning, because an exported preset routinely inherits from a preset that
lives inside the slicer.

The machine's geometry is read under both spellings: `bed_shape` (PrusaSlicer) and
`printable_area` / `printable_height` (Orca).

**Acceptance check.** Compare the per-key `--intake-json` report for a bundle job with
actual output. A key marked applied should change the intended moves when applicable.

### Per-object and per-region overrides (2)

A modifier volume is a fifth `VolumeKind` whose settings are applied on top of the object's own for
the region it covers; a layer under one carries two settings at once, so the plan is split into
regions and merged back into one layer. 52 keys reach an object and the same list reaches a
modifier.

**Check.** A 0.30 mm per-object layer height must reduce that object's layer count; per-object
`support_material: none` must leave zero support moves. Both are plate tests.

### Internal bridges (8)

Two classes and two masks, one owner each. A span over air is `Bridge`, belongs to the air-mask
pass, and is emitted only where the air region is solid and anchored on two opposite sides; air
cells that fail that test stay in the solid mask. A solid layer over sparse fill is
`Internal bridge`, only where the layer below prints sparse fill, and its mask is `!air`.

**Check.** `scripts/oracle.py fixtures/cube.stl fixtures/bridge30.stl fixtures/torus.stl` — the
cube's z = 19.20 layer reads 113.05 mm³ against the reference mean's 106.22, and the torus tags one
layer where the references tag none.

### The differential corpus (9)

`scripts/corpus.py` is the fixed set of jobs the engine is held to: cube, sphere, stress-pattern,
thin-wall, overhang-support and island-in-hole, each with its settings in `corpus/jobs.toml`.
The gate runs `python3 scripts/corpus.py --check-hfw`: each HFW total must stay within
1 % of its recorded value. No live reference is involved. The optional
`fish scripts/benchmark-slicers.fish` also runs `python3 scripts/corpus.py --check`
to check drift in the gap to the live reference mean and each job's tolerance band.
Only `--record` writes the baseline.

## What the checklist cannot establish

The [generated backlog](PARITY-BACKLOG.md) and [settings ledger](SETTINGS-LEDGER.md)
inventory capabilities. A green helper test can still miss a final writer
branch that bypasses the helper. Check exported moves against the resolved
profile before claiming end-to-end support.

The historical engine-swap plan is retired. NextLayer-rust already calls
HFW through Rust. The [application boundary](NEXTLAYER-BRIDGE.md) also
describes the older Qt integration; its C ABI is not the live app path.
