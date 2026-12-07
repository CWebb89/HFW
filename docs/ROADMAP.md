# Roadmap

The order of work, so the next action is never a question. State as of
2026-11-17; the numbers here are regenerated, never typed by hand where a script
can produce them.

Related: `../next-layer/docs/ecosystem-status.md` for the verified state of both
projects together, `STATUS.md` for the plain-language summary, `ENGINE-PARITY.md` for the
gate list parity depends on, `next-layer/docs/rust-engine-plan.md` for the phases
that retire the C++ engine, `SETTINGS-LEDGER.md` for the per-setting
inventory (generated), `SETTINGS-GAPS.md` for what is left and what it costs
(generated).

## What this project is for

**Restated 2026-12-06, because the original wording named the wrong application.**

Two jobs, in this order:

1. **Be the slicing engine of NextLayer-Rust** (`~/dev/NextLayer-rust`) — the Rust
   application, which links this engine's Rust API directly. That is the reason the
   project exists.
2. **Be a reference-quality slicer on its own**, so it can be checked by printing and
   compared against OrcaSlicer and PrusaSlicer without either being present.

**The standard** (`~/dev/NextLayer-rust/docs/DECISIONS.md` D114, D123): better than
libslic3r — the engine inside PrusaSlicer and OrcaSlicer — at each thing it is measured
on, one defect at a time, with the number written down before the work starts. libslic3r
is **never** a dependency of either project, only an oracle (D122).

**Two other applications exist and are not the destination.** `~/dev/NextLayer` (Qt/QML)
is the frozen interface reference: it still runs, still slices through `hfw-cli`, and is
what this engine's output is compared against visually and numerically. The phase plan in
`../next-layer/docs/rust-engine-plan.md` that this file used to route work through is
**retired** — it existed to delete `upstream/` from that application, which is now frozen;
see `docs/START-HERE.md`'s 2026-12-06 corrections. What of it landed (`crates/capi`,
`crates/plate`, the settings surface, the preview document, project files) lives on in
this repository and is used every day.

The settings ledger exists to make job 1 measurable: next-layer's rule is that no
control may be shown for a setting the engine ignores, so the ledger has to be
true before the engines meet.

## Standing

**383 engine settings, 364 applicable, 299 applied (82%), 6 partial, 59 missing,
19 n/a.** Outside the buckets a one-extruder machine cannot use, 299 of 307 is
applied (97%).

**Finish line, restated 2026-11-17:** every row is *applied*, *n/a*, or *blocked
on hardware* with the reason written beside it. The old wording ("100% applied")
was unreachable while 57 rows wait for a toolchanger, and a finish line nobody
can reach stops being read.

## The second job: the crates that retire the C++ engine

Replacing libslic3r completely is not a settings problem, so it is not tracked in
the ledger. It is tracked by phase in `next-layer/docs/rust-engine-plan.md`, and
each phase lands as a crate here:

| Phase | Crate | What it is |
| --- | --- | --- |
| 1 | `crates/capi` — **landed 2026-11-20** | The C ABI: mesh handles in, slice out, so the application can hold geometry without a process. `include/hfw.h` is the promise; the gate compiles a C program against it and runs it. |
| 2 | `crates/plate` — **landed 2026-11-20** | The plate model: object, mesh, transform, per-object settings, instances |
| 4 | — (extends `crates/plate` and `crates/capi`) — **landed 2026-11-20** | The preview document: `hfw_plate_preview_json` returns every planned bead per layer with position, per-vertex width, flow and the writer's own `;TYPE:` label, so the application's viewer draws from the engine instead of linking `libvgcode`. Progress and cancel are here too: `hfw_job_start` plans on its own thread, `hfw_job_poll` reports the stage and counters, `hfw_job_cancel` stops between objects, and a cancelled job yields no G-code. Progress is polled, not delivered by callback — see DECISION-13 |
| 6 | — (extends `crates/mesh`, `crates/plate`, `crates/capi`) — **landed 2026-11-20** | A plate saved as a `.3mf` reopens as the same plate and slices to the same bytes. The plan called for `crates/threemf`; 3MF lives in `crates/mesh/src/threemf.rs` and grew the write side there. Still open: plate-wide settings in the project part (only the per-object print keys travel, the ones `key_value` can invert), instances, and a `--project-out` flag on the command line — the application drives this through the ABI, which is where it is proved |
| 5 | — (extends `crates/plate` and `crates/capi`) — **landed 2026-11-20** | Load, scale, rotate, translate, mirror, delete and duplicate are in the document and the ABI; the arranging packer moved out of `cli` into `crates/plate`, so a panel and the command line lay a plate out with the same code. Shelf layout only, as the plan says: a nesting arranger stays out of scope |
| 3 | — (extends `crates/config` and `crates/engine`) — **landed 2026-11-20** | The settings surface next-layer's panel reads, as JSON: `--settings-surface`, `hfw_settings_surface_json`, `hfw_config::surface::json()`, generated beside the ledger so the two numbers cannot drift. Plus per-object settings over the ABI: `Settings::apply_key` sets one print-level setting on one object, accepting either spelling, backed by `hfw_plate_object_set` and `--object-settings`, with 52 published keys and a refusal that names the key and what it accepts |
| 7 | — (extends `tools/gen-settings-ledger.py`) — **landed 2026-11-20** | The parity backlog: one generated table of every capability libslic3r has and this engine does not — text, cut/hollow/split, nesting, AMF, internal bridges, a tiled field, modifier volumes, vendor placeholders, slicing modes, a gated corpus — each with what closing it costs, plus a `state` so a blocked row (STEP awaiting the dependency decision, tool paint and MMU awaiting the tool changer) is not mistaken for a refused one. The surface's `capabilities` array and `docs/PARITY-BACKLOG.md` come from one run, so the panel and the document cannot disagree; the gate checks them from outside Rust |

`AGENTS.md`'s "generated documents are generated" now covers four artifacts from
one run: `docs/SETTINGS-LEDGER.md`, `docs/SETTINGS-GAPS.md`, `docs/PARITY-BACKLOG.md` and
`crates/config/assets/settings-surface.json`.

These are additions to what is here, not a rewrite of it: the slicing path those
crates serve is the one already tested by the gate.

Phase 1 left two things to the phases that own them: per-object settings on the
ABI (phase 3) and the structured toolpath buffer a preview wants (phase 4, so the
ABI returns the G-code file and its verifier verdict, not paths).

Phase 2 landed the document and its ABI: `crates/plate` holds objects with a
stable id, a name, geometry, a placement and per-object settings, and `capi`
carries them as `hfw_plate_*` handles. What it does not have, and phase 5 owns: an
arranger (the CLI still packs its own plate), copies of one object as separate
instances, and the transform gestures a view drives. `hfw-cli` still assembles its
plate with its own `PlatePart`; moving it onto `crates/plate` belongs to phase 5,
when the CLI's load path becomes the app's plate operations, and is deliberately
not riding along with the model's landing because its geometry-in-place order is
what the gate's plate sections pin.

## The order of work

### 1. Preset intake finish line (done)

`--bundle` reads a real profile library and layers a job out of it, and the one
vocabulary it lacked is in: a machine preset's `machine_start_gcode` is templated
with `[bed_temperature_initial_layer_single]` and friends, and every placeholder is
now either substituted (a setting's value, from the preset first) or left for the
writer, which knows the part's extent and the layer. A token nothing can fill fails
the verifier with the token named rather than reaching the printer as text. Orca's
`printable_area` and `printable_height` are read too, so the machine preset's bed is
the machine's own.

### 2. Walls: the bead generator, and the medial axis that is still missing (current)

> **Where this really is, 2026-12-06.** Phases 1–3 of `docs/WALLS-SKELETON.md` are done and
> `Mode::Hfw` (`crates/walls/src/beads.rs`, beads as level sets of the distance to the
> boundary) is the default. What is left is the **exact medial-axis decomposition**: the
> distance field the levels are traced on is sampled on a 0.2 mm grid, so on the Benchy's
> tapered bow a wall path steps by 0.1–0.2 mm and leaves slivers between the steps — that is
> the −6.7 % of filament no other cause explains. The next piece of work, its four acceptance
> numbers and the files it touches are in `~/dev/NextLayer-rust/docs/STATE.md` → "The next
> piece of work"; do not re-derive them here.

The ladder leaves a sliver along the outer loop on rounded geometry and pays it off
as thousands of short gap strands — 5,224 of the Revolver plate's 6,663 start
within 0.6 mm of the outer wall — which is what reads as laps on a printed wall.
The fix is the Arachne shape of the problem: a skeleton from a Voronoi of the layer's
segments, bead widths that absorb the remainder instead of a separate strand, and
transitions between bead counts printed as ramps. The settings are already parsed
and unused; the writer already emits per-vertex widths. `docs/WALLS-SKELETON.md` is
the design, the measured defect it answers, and the five phases.

Phases 1 and 2 are done, with 27 tests in the skeleton crate and four more in
`crates/walls/tests/skeleton_parity.rs`. `crates/skeleton` builds the skeletal
trapezoidation of a layer (one diagram per connected part, a bounded simplifier in
front of it, 130 ms on the heaviest plate layer), measures the layer's section with
two marched rays per sample, turns that into beads, lays one polyline per bead,
joins them at the nodes and cuts anything that leaves the layer.

Against the ladder, wall area for the same profile is **0.90× on a rectangle and
0.98× on a thin wall**, but **6.2× on a ring part and 25× on a disc**: a bead count
cannot change along an edge yet, so where a round part's medial arms converge the
same wall is printed many times. That is the transition stage, and the parity table
in `docs/WALLS-SKELETON.md` is its acceptance test. The wall stage still runs the
ladder, so no print changed.

Phase 3 changed the wall stage. A measurement first: PrusaSlicer's Arachne prints a
disc's three walls as three concentric rings of exactly the same length as the classic
ladder's, so wall *paths* are level sets of the distance to the boundary and the
medial axis carries the width, not the path. `crates/walls/src/beads.rs` now divides
each section among the beads it holds and traces bead `k` as the zero level of
`depth - centre_k`.

Against the ladder: **1.00 on a rectangle, 1.00 on a disc, 1.00 on a V, 1.20 on a
1 mm wall** — where the disc was 25.5 before, when the walls were walked off the
skeleton. On the plate fixture the two thick layers went from 108 and 82 gap strands
to **0 and 0**. `docs/WALLS-SKELETON.md` section 3 has the tables.

What is left is the middle bead of a section holding an odd number of beads: its path
is a ridge of the field rather than a level set, so that strip is still filled by a
strand. `Mode::Classic` keeps the ladder, so the two can be compared layer for layer.

### 3. Per-object scope

next-layer's per-object UI offers settings this engine applies plate-wide: regions
and layer-height ranges. Two call sites exist (the 3MF override table and the plate
report), which is what justifies building it now rather than earlier.

### 4. Finish the ledger tail that is real work

Seven rows. In cost order:

| row | what it costs |
|---|---|
| `slicing_mode` | the even-odd fill rule and small-hole closing at slice time; the largest of the four and the only one that may need a region boolean |
| `fill_pattern` | everything but lightning is drawn (`docs/EXPLAINED.md`); lightning is a spanning tree grown down from the top surface, worth a week on its own |
| `support_material_style` | snug is a boundary-following variant of the grid body; organic is a second tree generator |
| `avoid_crossing_perimeters` | routes around this layer's own loops today; routing outside the part needs an external graph |
| `ensure_vertical_shell_thickness` | `disabled` narrows the solid window; `partial` and `enabled` coincide because the difference upstream is a void region a coverage grid cannot express. **Measured 2026-12-06, on a sphere: 2074.72 mm as `enabled` upstream, 1854.62 mm as `partial`, 1842.00 mm here — so this engine prints the `partial` answer under the `enabled` name, 11.2 % light.** `docs/BUGS.md` has the repro. The same run makes the torus 9.4 % heavy against `partial`, which is the larger of the two deviations and is its own row to fix |
| `max_volumetric_extrusion_rate_slope_positive` / `_negative` | solved per bead path against its widest section; upstream splits the move, which is what closes the remaining boundary step |

The 57 multi-material rows are **not** in this list. They become work when a
toolchanger exists.

### 5. Work the rest of the parity list

`ENGINE-PARITY.md` §7–§11: the tiled distance field, internal bridges, regions
and height profiles, the in-layer G-code channel, and a gated differential corpus
against libslic3r. §1–§5 are done: settings intake, 3MF, arranging, the
acceleration-aware estimate.

### 6. Swap behind a flag, in the app, not here

Boundary first in next-layer: a project in, G-code and a report out. Then both
engines linked, HFW behind a flag, every gate measured on real projects. Then the
default flips. Deleting libslic3r is the last step and the only irreversible one.

## Done, so it stops being asked about

- **Preset bundles.** `--bundle` reads a vendor tree or a sectioned vendor file,
  resolves `inherits`, and layers machine, then filament, then process. Whole Orca
  library indexes in under a second; a name it lacks is an error listing what it has.
- **Plate packing.** MaxRects, quarter turns allowed, centred, refused before
  slicing when it cannot fit.
- **A time estimate with acceleration in it.** Trapezoids with one junction of
  lookahead and the machine's own cornering model; within 4% of the two prints whose
  real duration is recorded.

## What is deliberately not planned

- **Multi-material, toolchanger, wipe tower.** No hardware, no second caller.
- **A GUI.** This is an engine; next-layer is the GUI.
- **SLA.** Different machine class, nothing in common below the mesh.
- **Becoming a general 3D kernel.** Boolean operations, sculpting and repair
  beyond what slicing needs belong to whoever owns the model, not here.

## How the ledger campaign went

Ten batches between 2026-11-11 and 2026-11-17 took the ledger from 240 applied to
299, and the record of each batch — what was tried, what failed, what it cost — is
in the project memory's archive (`~/.pi/agent/projects-memory/HFW/archive/`,
`2026-11-16-to-27-settings-batches.md`). It is not repeated here; this file is for
what comes next.

Two lessons from it that change how work is done here:

- **A ledger row is a measurement, not a feature.** Several batches moved rows by
  finding they were mis-sorted (multi-material keys filed as algorithms) rather
  than by implementing anything, and that is a legitimate way to move a number
  only because the bucket is what a person reads.
- **Every feature perturbs the gate's pinned numbers.** The two-line infill anchor
  moved the shipped cube from 1096.9 to 1192.1 mm and six gate sections had to be
  isolated with `infill_anchor = 0` to keep testing their own feature. Expect it;
  do not paper over it by loosening the assertion.
