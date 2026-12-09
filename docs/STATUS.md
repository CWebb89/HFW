# Where HFW stands

Written to be read in two minutes, by someone who does not work on this code.
Every number here is measured, and the command that measures it is named.

Updated 2026-12-09 (seventeenth pass: what separates a span from solid fill over sparse is
the layer below the tag, and with that witness an internal bridge is printed one nozzle diameter
tall - the cube goes -2.1 to -0.7 %, bridge30 to -0.5 %, and the panel's systematic under-deposit
is gone, median +0.3 % and mean +0.6 %). The sixteenth pass: the bridge class was split into a span
and a bridge over sparse fill, a gap strand can no longer ask for a bead wider than `w_max`, and
three class questions were answered by measurement - two are design differences and one was refuted
by the reference's own G-code. The fifteenth pass: the arranger turns a part diagonally, a vendor's
placeholders and functions are decided rather than printed, and hollowing is not an FFF
feature of the reference - it lives in the SLA half of libslic3r. The previous pass, 2026-12-06 (fourteenth pass: the application it feeds is now
`~/dev/NextLayer-rust`, not the frozen Qt one; the wall generator is the bead generator and
the medial-axis decomposition is the open piece; `docs/START-HERE.md` carries the stale-fact
corrections).

> **Read the rest of this file with three things in mind.**
> 1. **The application is `~/dev/NextLayer-rust`.** The Qt application (`~/dev/NextLayer`) is
>    frozen as the *interface reference*; the phases below that describe replacing its C++
>    engine landed as crates and are history (`docs/START-HERE.md` corrections, and
>    `~/dev/NextLayer-rust/docs/DECISIONS.md` D56/D122).
> 2. **Where the work is now is not in this file.** It is
>    `~/dev/NextLayer-rust/docs/STATE.md` → "The next piece of work": the exact medial-axis
>    wall, with four acceptance numbers. This file is the engine's standing, not its next move.
> 3. **The numbers below are dated 2026-11-20 and the wall stage has changed twice since**
>    (`docs/BUGS.md`: "A strip one bead wide…", "A wall between whole beads…", and the bead
>    generator becoming the default). Re-run the command beside a number before quoting it.
>    `fish scripts/test-hfw.fish` is the gate; `docs/PARITY-BACKLOG.md` is what is still
>    missing, generated.

## In one paragraph

HFW is our own slicing engine: it takes a 3D model and a printer profile and
writes printable G-code. It works end to end for **one extruder, one material,
on parts that arrive as STL or 3MF**, and since 2026-11-17 next-layer slices its
plates with it.

What it cannot yet do is take over the *rest* of what libslic3r does in that
application: the project model, the settings system, arrange, preview and project
files. That work is planned phase by phase in `next-layer/docs/rust-engine-plan.md`
and is Rust, here, in this repository — the C++ engine is not the destination for
any of it. `ENGINE-PARITY.md` remains the measured list of what a slicing engine
must honour; it is about parity with the reference slicers now, not about
deciding whether to swap.

## The parity panel, re-measured 2026-12-09

Three programs slice the same twelve models; the number is the volume of plastic, and the reference
mean is PrusaSlicer's and OrcaSlicer's average. **2 rows sit inside the interval the two references
bound, 9 are below both and none is above both; the median gap is −2.2 % and the mean −2.8 %.** No row
over-deposits now. The two between are `cone` (−1.7 %) and the Benchy (−2.0 %); the nine below are
`cube` (−1.2 %), `sphere` (−3.3 %), `torus` (−2.4 %), `bridge30` (−8.8 %), `overhang` (−3.1 %),
`overhang_span` (−1.7 %), `overhang_tall` (−2.9 %), `stress_gear` (−0.8 %) and `taper_wall`
(−4.6 %, the thin class). `thin_wall` has one reference. Every row moved down 0.5–1.5 points in the last
pass because the skin anchor had been over-depositing; the under-deposit it was masking is now visible
and is the next class question.

    cd ~/dev/HFW && python3 scripts/oracle.py fixtures/cube.stl fixtures/sphere.stl fixtures/torus.stl \
        fixtures/cone.stl fixtures/bridge30.stl fixtures/overhang.stl fixtures/overhang_span.stl \
        fixtures/overhang_tall.stl fixtures/stress_gear.stl fixtures/taper_wall.stl \
        fixtures/thin_wall.stl ~/downloads/3DBenchy.stl --markdown

This pass moved two defects. First, **each layer has one bridge family per mask**
(`docs/BUGS.md` B-8): the air-mask pass owns the spans over air (anchored on two sides), the
classifier owns solid fill over sparse fill and its mask is `!air`, so the two cannot print the same
cell. That removed the doubled underside at `bridge30`'s z = 16.20 and `overhang_span`'s z = 12.20
(bridge30 −0.5 → −3.2 %, overhang_span +6.8 → +2.9 %).

Second, **the sparse infill anchor is no longer applied to solid skin** (`docs/BUGS.md` B-10). The
anchor is a sparse-fill setting; applying it to every skin line pushed 48 % of solid beads into the shell
(the application saw it as the top layer overlapping the perimeters, HR-3). The Benchy's skin class went
2953 → 2718 mm³ against a reference mean of 2707, and solid-fill beads overlapping a wall 48.3 → 6.5 %. The
cost is the anchor's plastic on curved models: every row below moved down, bridge30 to −8.8 %.

Third, **the vertical-shell band is measured only against a body that continues on the next layer**
(`docs/BUGS.md` B-9). The shell band had matched `overhang_span`'s 56 x 20 slab against one of the
8 x 20 legs it rests on and laid a 4.8 mm solid band round the whole plate; a body with no counterpart
at all was read the same way. Removing that band put overhang_span at −1.0 %, the coupon at −2.2 % and
overhang_tall at −2.4 %, and exposed `bridge30`'s own thin-leg deficit at −4.9 %.

Before that: an internal bridge is tagged only where the layer below prints sparse fill,
and it is printed one nozzle diameter tall as both references print it (cube −2.1 → −0.7 %,
bridge30 −2.1 → −0.5 %, torus −0.2 → +1.6 %; `docs/BUGS.md` B-7 §2). The previous pass: the bridge
tag landed on the layer that spans (bridge30 −5.3 → −2.1 %), a bridge over air and a bridge on sparse
fill became different kinds (only the first was squashed then), the bridge bead became the measured
0.785 flow, and a gap strand can no longer ask for a bead wider than `w_max` (it was emitting 1.15 mm
beads from a 0.4 mm nozzle).

## One question blocks the next step; the other was answered by measurement

**1. What separates a span from solid fill over sparse? — answered 2026-12-09.** The layer below the
tag. A bead is an internal bridge only where what is under it is **sparse fill**; a layer printed
solid — by the skin window, by the `vertical_shell` band, or because it is itself a bridge — supports
what sits on top, and both references print that layer as plain solid. Sampling every tagged bead
against the layer below separates all five kinds of tagged layer at once, and depth does not: the
cube's layer 95 (sparse under it) and `overhang_span`'s slab bottom (a bridge under it) are both
10 mm deep (`docs/BUGS.md` B-7 §2 has the per-tag table). With that witness and the measured
nozzle-diameter internal bead, the panel reads **cube −2.1 → −0.7 %** and **bridge30 −2.1 → −0.5 %**.
`overhang_span` does **not** stay at +3.3 % — it goes to **+6.8 %**. The change adds 162.4 mm³ to that
row, 124.9 of it at layer z = 15.2, which both references *do* bridge and squash (271.5 and 268.1 mm³
there against this engine's 124.9 at one layer height); that layer is the cube's case exactly, so a
witness that keeps the cube keeps it. The row's original over-deposit is the separate defect
underneath: this engine bridges the slab's underside twice, once from the air mask and once from the
classifier (431.9 mm³ on z = 12.2 against PrusaSlicer's 218.6). That was fixed separately
(`docs/BUGS.md` B-8): the panel now reads +2.9 %.

**2. Should a gap strand lap onto the walls?** The references do (their beads measure 1.22× and 1.42×
the nominal width, which is what welds a strand to the wall); this engine meets them exactly, and its
thin class is therefore 12–20 % lighter on the Benchy. Lapping was implemented and measured: it takes a
free-standing 0.3 mm wall to **+38 %** and a 1.06 mm bar to **1.107** of its own area, which
`every_bar_is_covered_by_its_own_beads` refuses. This one is a decision about over-extrusion, not a
defect, and it needs Curtis rather than another experiment (`docs/BUGS.md` B-7).

## The three numbers

| what | number | what it means | how it is measured |
|---|---|---|---|
| Settings coverage | **309 of 372** (83%) | of every setting the reference slicers define and a one-extruder machine can use, 309 change the output | `python3 tools/gen-settings-ledger.py --check` |
| Single-extruder coverage | **309 of 316** (98%) | the same, ignoring the 57 rows that need a second extruder | same |
| Automated gate | **86 sections, all passing** | every feature is exercised by running the real program and reading the real file | `fish scripts/test-hfw.fish` |

Two more that matter when deciding whether to trust the output:

- **Against two independent slicers**, deposited plastic at 15% infill, re-measured
  2026-11-19 on the current build: cube −1.0%, torus −2.6%, sphere −9.6% and cone −9.4%
  all inside the 10% gate, and `taper_wall` −10.5% with `thin_wall` −24.3% under the
  25% tolerances those two carry on purpose: a wall narrower than a bead prints at its
  measured width here and at a substituted 0.4 mm by both references. On the 18-part
  Revolver plate this engine takes **15.8 s** against PrusaSlicer's 9.4 and
  OrcaSlicer's 14.4 (16 threads, `SLICE-SPEED-STATUS.md` has the breakdown). The Orca
  half of the comparison runs again: `scripts/oracle.py` now loads its presets the way
  OrcaSlicer 2.5.1 insists on, by copying the vendor tree into a datadir instead of
  handing it standalone JSON files.
- **Next-layer would show 175 of its 352 setting controls** with HFW as the
  engine, because the rest are settings we cannot honour. That gap is measured by
  next-layer's own gate, not by us.

## What is actually finished

- Parsing and slicing: STL and 3MF, exact integer geometry, plates of several
  objects, per-object overrides from a 3MF, deterministic output. A layer's material
  is the union of its counter-clockwise contours minus its clockwise ones, and open
  outlines are closed in stages (`--close-gaps`).
- Walls: a ladder of polygon offsets of the layer, one loop at `Params::loop_offset(i)`
  with a miter join, and a gap pass over the strip the beads leave behind so a feature
  narrower than its walls is printed by a strand of its measured width. Beads divided
  from each layer's measured section are kept as `--mode field`, and a plain ladder with
  no gap pass as `--mode classic`. Per-feature bead widths (`outer_wall_width`,
  `wall_distribution_count`), the profile's `resolution` as the simplification tolerance,
  thin walls, corner recovery, size compensation, elephant-foot compensation.
- Infill: twelve patterns, per-island solid threshold, ironing, bridging, the
  two-line anchor that joins fill lines along the wall.
- Supports: normal and tree bodies, interface layers, build-plate-only mode.
- Seams and surface: scarf ramps, staggered seams, fuzzy skin.
- Emission: two dialects, machine limits, pressure advance, cooling, thumbnails,
  pauses, substitutions, and a verifier that re-reads the file and checks it.
- The C ABI (`crates/capi`, version 1): the application holds a mesh or a plate
  without a process, moves it, and asks for G-code, receiving the file plus the
  verifier's own verdict. `crates/capi/include/hfw.h` is the promise; the gate
  compiles a C program against it and runs it. See `NEXTLAYER-BRIDGE.md`.
- The plate document (`crates/plate`): objects with a name, a placement and
  per-object settings, enabled or not, sliced into one job. This is the object
  phase 3 (settings), phase 4 (preview) and phase 6 (project files) attach to.
- A job on its own thread (`hfw_job_start`, `hfw_job_poll`, `hfw_job_cancel`,
  `hfw_job_wait`, `hfw_job_take_gcode`, `hfw_job_free`): progress per object while
  planning and per layer while writing, cancellation observed between objects and
  before the write. A cancelled job yields no file. The threaded job writes
  byte-identical G-code to the synchronous slice — the gate compares the two.
- Text: `crates/font` reads TrueType (`cmap` 4/12, `glyf` simple and composite, quadratic
  flattening) and agrees with FreeType to 0.00002 mm on advances and 0.00218 mm on ink at
  10 mm; `crates/text` extrudes an outline into a closed prism (volume checked against
  polygon area × height, hole preserved); `hfw-cli --text` slices it — the gate requires
  four layers, the letters' walls and a verifier pass. `docs/TEXT.md` lists what is left.
- Cutting and splitting: `Mesh::cut` takes a plane and returns two closed halves, capping
  the opening and any hole it passes through; `Mesh::parts` splits a mesh into its separate
  shells. Both cross the ABI (`hfw_mesh_cut`, `hfw_mesh_part_count`, `hfw_mesh_part`) and are
  measured by volume conservation and by `boundary_edges == 0` on each half. Hollowing is not
  built: it needs a mesh offset, and the offsets in `kernel` are per-layer.
- Parity backlog: `docs/PARITY-BACKLOG.md` (generated) and the surface's `capabilities`
  array — every capability libslic3r has and this engine does not, with a `state`
  (`unbuilt`, `blocked`, `excluded`), what closing it costs and what it waits on.
  **309 of 372 applicable settings applied**; 63 are unapplied, 57 of those need a second
  extruder or the filament loading path, and the remaining 6 are listed by name. The 11
  rows the ledger does not score are colour mixing, purge and wipe volumes — nothing a
  single-extruder engine acts on. `crates/config` now parses `printer_technology`
  (FFF/FDM accepted, SLA refused by name), `thumbnails_format` (PNG and QOI written, JPG
  refused by name), `bed_custom_texture` (recorded; the panel draws it) and
  `bed_custom_model` (a mesh is sliced halfway up its height and its largest ring becomes
  `bed_shape`, so a round bed centres parts and refuses the ones that hang off it) and
  `slicing_mode` (`close_holes` fills every void in a layer: 914.8 mm of filament on
  `fixtures/torus.stl` against 831.5 mm, verifier passing both),
  `support_material_synchronize_layers` (recorded; support already shares the object's one
  layer schedule, so the boundaries always coincide) and `binary_gcode`.
- Binary G-code: `crates/gcode/src/bgcode.rs` writes the bgcode container from the format
  owner's byte-level specification — file header, INI metadata blocks, one block per
  thumbnail, the G-code in a block of its own, CRC32 per block. The text is stored verbatim
  and only the thumbnails move out of the header comment, so a 64x64 PNG and a 32x32 QOI on
  the cube make a 175,440-byte container of a 176,794-byte text file with identical
  G-code. `hfw-cli --check-gcode` decodes a container before verifying it, and
  `scripts/bgcode-decode.py` is a second implementation written from the same document: it
  reads the file the engine wrote and its text matches the ASCII file's, block for block.
  Nothing is compressed and nothing is MeatPack-encoded; a block that claims either is
  refused by name rather than decoded on a guess.
- Travel routing, measured: on `fixtures/stress_gear.stl`, 777 travels cross a printed
  perimeter with `avoid_crossing_perimeters` off and 757 with it on. The router already
  orders a layer's paths by nearest entry and routes round the loops with a visibility
  graph over offset rings; a raster router was built, measured at 758 crossings for twice
  the emit time, and removed. What remains is a layer-level ordering problem, not a routing
  one, and the row stays `partial` saying so. Support and seam painting left that list by being built:
  per-triangle channels consumed inside support generation and by the writer's seam
  chooser (`docs/PAINT.md`).
- Project files: `Plate::to_project`/`from_project`/`save_project`/`open_project`,
  `hfw_plate_project_bytes`/`hfw_plate_open_project`/`hfw_buffer_free`. A saved plate
  reopened slices to byte-identical G-code — asserted in the plate tests, in the ABI
  tests and in the C smoke program. `Settings::key_value` inverts `apply_key` for
  every published key, and a test walks all 52 to prove the value written reads back.
- Plate operations: `hfw_plate_object_duplicate`, `hfw_plate_object_rotate` (about
  the object's own centre), `hfw_plate_object_mirror` (in place, winding corrected)
  and `hfw_plate_arrange` over a bed and a spacing. Scale, translate and any
  placement remain `hfw_plate_object_placement`. The arranger is one implementation
  in `crates/plate/src/arrange.rs`, used by the command line and by the ABI alike;
  it packs unpositioned objects on a MaxRects layout and leaves objects a project
  file positioned where they are. A part that does not fit is refused with its size
  rather than dropped. Each part is offered four orientations in a fixed preference
  order - upright, quarter turn, then the two diagonals - so a 200 x 30 mm part on a
  170 mm bed is placed on the diagonal (162.6 mm) instead of refused; a diagonal
  footprint is (w + h) / sqrt(2) in both directions, which cannot overlap another part
  because it contains the turned box. Concave interlocking is still refused: the packer
  never looks inside a bounding box.
- Undo is a snapshot, not a copy: `Plate::snapshot` / `Plate::restore` (across the ABI,
  `hfw_plate_snapshot` / `hfw_plate_restore` / `hfw_snapshot_free`) keep the whole
  document — objects with their ids, timeline, in-layer strokes, the caller's bytes and
  the id counter — and share each object's geometry with the live plate, so the first
  write after a snapshot copies that object's mesh and the snapshot is unaffected. A
  restored plate slices to byte-identical G-code, which is the test.
- A saved document reopens as the same document, identities included: each object's id,
  each volume's id and both id counters travel in the project part, so a selection, an
  undo step or a paint session holding an id still names the object it named and the
  reopened document cannot hand out an id that was already used.
- An object carries what a panel needs about it and the document cannot lose: a `name`
  and a separate `label` (what a user renamed it to, with `display_name()` as the thing
  to show), the `source` path it was imported from, the `dialect` its settings are
  named in, and the settings a foreign file carried that this engine did not apply --
  kept verbatim with a typed reason (`unknown_name`, `unusable_value`), so a second save
  writes them back out and a panel says what was dropped. `apply_foreign_setting`
  applies or keeps and reports which; all of it rides the snapshot and the project file
  (format version 11).
- The preset surface is an ABI of its own: `hfw_bundle_open` indexes a directory of
  presets, `hfw_bundle_printer_models` lists every machine with its bed,
  `hfw_bundle_profiles_for` lists the processes and materials one machine takes,
  `hfw_bundle_resolved_config` resolves a selection into the configuration the engine
  slices with, and `hfw_bundle_reload` re-reads the directory without a relaunch. The
  resolved document's names, locations and value types come from the generated surface
  table, so a panel and the engine cannot disagree about a setting's name or shape.
- A document holds several plates: `hfw_plate_bed_count`/`_add`/`_remove`, a name and a
  lock per plate, `hfw_plate_add_on_bed` and `hfw_plate_object_set_bed` for membership
  (an object keeps its id when it moves), `hfw_plate_bed_object_ids` to read one plate
  back and `hfw_plate_bed_slice` to print one. Removing a plate renumbers the rest and
  the last plate cannot go, which is the renumbering the application already does. The
  project file carries it (format version 10).
- A volume has a name and a visibility, and a hidden volume is not applied: a hidden
  negative volume stops cutting, which is what the application does with one hidden in
  the viewport, so the control is not a drawing setting. Both travel in the project file
  and in a snapshot.
- Volumes are identified and placed: `hfw_plate_object_add_volume` returns an id that
  removing another volume does not renumber (`hfw_plate_object_volume_ids` reads them
  all back), and `hfw_plate_object_add_volume_placed` / `hfw_plate_object_volume_placement`
  put a volume where the user put it inside its object, as a placement rather than by
  baking its triangles. The project part carries it (format version 9), so a moved
  modifier reopens where it was left. `crates/plate/tests/document.rs` covers the ids
  and the placement; `crates/capi/tests/abi.rs` covers both across the boundary.
- The preview document (`hfw_plate_preview_json`, `hfw_string_free`): every planned
  bead with its position, per-vertex width, flow multiplier and the label the G-code
  writer gives it, grouped per layer. The label comes from the writer's own mapping,
  so a viewer cannot group a path differently from the `;TYPE:` marker in the file a
  printer runs.
- The move plan (`hfw_gcode::Gcode::moves`, `hfw_gcode::MovePlan`): every machine move
  the writer emits — beads with their feature, width, speed, volumetric flow, fan duty
  and nozzle temperature, and the travel, wipe, retract, unretract and seam moves with
  their geometry — plus one row per layer with its move range and estimated seconds.
  Each is recorded where the command is written, so a preview and the file cannot
  describe different plans. This is what the Rust application's `docs/HFW-REQUESTS.md`
  HR-4 and HR-5 ask for; `crates/gcode/tests/gcode.rs` checks that the layer ranges
  partition the list, that a perimeter bead's flow is its section times speed, that the
  extruding count equals the file's, and that the list is deterministic.
- Per-object settings from one key at a time (`Settings::apply_key`, the ABI's
  `hfw_plate_object_set`, the command line's `--object-settings`): 52 print-level
  settings can be set on a single object, by this engine's name or the dialect's, and
  a key or value that cannot be applied is refused with the reason rather than
  silently dropped.
- The settings surface (`--settings-surface`, `hfw_settings_surface_json`): one JSON
  document describing all 383 settings an engine is expected to understand, of which
  299 are honoured here, with the key, location, type, default, unit and status of
  each, and marks the 47 of them a panel may set on one object. It is generated by
  the same run that writes `docs/SETTINGS-LEDGER.md`, so the panel and the ledger
  cannot disagree, and the `per_object` flag is read from the engine's own published
  list rather than restated by hand.

## What is not finished, and what it costs

| item | cost | notes |
|---|---|---|
| 6 ledger rows still `partial` | days to a week | the largest is lightning infill, a spanning tree grown down from the surface; also snug support, routing outside the part, and the slicing-mode fill rules |
| 57 multi-material rows | blocked on hardware | there is no toolchanger; the setting means nothing until there is one |
| Tiled distance field | 2–3 days | a 200 mm plate at fine resolution is refused rather than run |
| Internal bridges | 2–3 days | every bridge we detect today is over air, not over infill |
| Per-object regions and layer-height profiles | a week | next-layer's per-object UI offers settings we cannot scope to a region or a height range |

## What changed in this pass

**A layer is material, not a nesting puzzle.** Each triangle/plane chord is ordered
by its triangle's outward normal, so a contour arrives wound the way the solid is:
counter-clockwise adds, clockwise removes. The layer region is the union of the
positive contours minus each negative one, in the integer kernel. Two overlapping
boxes now print their union — 632.000 mm² at z=12, one ring, against an L-shaped
232 before — and a shell drawn inside another with the same winding stays material
instead of becoming a hole.

**Open outlines close in stages instead of emptying a layer.** Nearest endpoints are
joined at 0, 0.001, 0.1 and 1 mm, then at `--close-gaps` (default 2 mm, max 10). On
the defect corpus that takes `hole_small` from 116 to 120 planned layers and
`hole_large` from 102 to 106 at the default; `--close-gaps 4` plans all 120. A trail
that had to guess at a junction is a fragment of a self-touching surface and is
dropped rather than joined into a spur.

**Mesh repair runs on every job**, not on `--repair-basic`: welding exact duplicates,
dropping degenerate and duplicate triangles and orienting closed components outward
cannot turn a correct mesh wrong, and the slice now depends on face winding. A mesh
with four faces reversed slices to the same 1611.143 mm³ as the clean cube.

**A gap strand is charged for the slot it fills.** `Kind::Middle` fills the slot
between the loops either side of it, so it deposits the rectangle, not a free bead's
rectangle minus the corner term `h²(1 − π/4)`. That term was 14% of a 0.3 mm rib by
construction: `thin_wall` goes from −24.3% to −11.7% against the two references, and
`taper_wall` from −10.5% to −10.3%.

The wall rewrite of the pass before this one, kept because its reasoning still holds:

Walls went back to the polygon offset ladder, the two phases that dominated the clock
were measured and made cheaper, and nothing about the deposited geometry moved by more
than a per-cent:

- **Walls are offsets again, and the section generator is `--mode field`.** The default
  had been a rasterised distance field since 33b9eb9: cost proportional to the area
  under the layer, a 0.2 mm grid resolving a 0.4 mm bead, a 0.07 mm simplification floor
  that beveled every sharp corner, and a 0.5 mm rib that vanished because the level set
  through its medial axis has no sign change. Loop `i` is now the layer offset inward by
  `Params::loop_offset(i)` — the code `poly` already had — followed by the gap pass over
  what the beads leave. On the stress gear that is 0.38% of the wall band uncovered
  against 4.39%, a 0.266 mm maximum distance from the surface to a bead centreline
  against 8.331, the rib covered, and 127 ms of wall work for 150 layers against 2,247.
- **The infill scanline no longer samples the wall band.** It cut its spans on the
  layer boundary and then asked a segment index 5.1 million times whether each 0.1 mm
  sample was inside the wall. The spans are cut on the inset region instead, so the
  question is answered by construction: infill on the gear fell from 6,089 ms to 746 ms.
- **The travel router was quadratic in the layer and unbounded in the search.** Each of
  the gear's 4,629 travels re-measured every wall loop on its layer, and a travel that
  had no route inside its 2 mm budget exhausted the visibility graph before saying so.
  The loops are measured once and the search is A* bounded by the budget: writing the
  gear's G-code fell from 4,517 ms to 1,249 ms, byte-identical output.

The section-bead pass that came before this one, kept because its reasoning still holds
for `--mode field`:

Walls are beads divided from each layer's measured section instead of a ladder of
offsets, and the defects that showed up on the plate once they were are closed:

- **A bead can no longer be printed twice.** Where a section divides exactly, the
  innermost bead sits on the section's medial axis and the tracer returns its level
  set as two branches one grid cell apart — an 11 mm excursion out and back, 0.13 mm
  apart, which is the lap a wall showed. A fold is now collapsed to the longer of its
  two arcs. On the plate that removed every 180° reversal from the walls.
- **A seam follows the loop it grew out of, by its points.** Pairing loops by centre
  and area swapped two loops of a symmetric part whenever their centres sat nearer the
  wrong loop, which moved both seams to the far side of the part. Pairing counts how
  many of a loop's own sampled points land on the loop below instead.
- **Travels keep clear of printed walls, and the seam wins the argument.**
  `avoid_crossing_perimeters` is on by default with the reference 2 mm detour cap, and
  it no longer rotates a closed loop to save a travel: routing the travel costs
  distance, not the seam. On the Revolver plate that is 13,315 crossings against
  17,912, with the seams as they were.
- **Three settings the section generator was dropping**: `outer_wall_width` and
  `wall_distribution_count` (the ledger claimed them applied), `resolution`, and
  `bridge_acceleration` on a profile with no base acceleration — the last of those set
  a bridge's 3000 and left it for the rest of the print.

The parity list from the pass before this one:

- **`--bundle`** indexes a vendor profile tree (Orca's shipped layout) or a
  sectioned vendor file (PrusaSlicer's), resolves `inherits` across it, and layers
  one machine, one process and one filament. Orca's whole library — 1463 machines,
  3277 processes, 6650 filaments — indexes in under a second. Ambiguous names are
  resolved toward the machine's own vendor, because every vendor ships a
  "Generic PLA".
- **The time estimate is planned, not summed.** Trapezoids with one junction of
  lookahead, junction deviation from the profile (Klipper's
  `square_corner_velocity` converted the way Klipper converts it). On the two prints
  whose real duration is recorded it lands within 4% — cube 16.2 against 16 printed,
  sphere 21.8 against 21 — where the old sum was 5–6% low. With travel routing and the
  profile's own `default_accel = 5000` the same two now plan at 15.7 and 21.6 min.
- **Plates are packed** with MaxRects and centred, and a part that cannot fit is
  refused before slicing instead of after.

Two bugs found on the way, both older than this work: a preset's `bed_shape` never
reached the bed size that placement and the fit check use (every `--preset` run was
centred on a 220 mm bed, whatever the machine), and `--scale` was applied *after*
laying out a plate, so scaled parts overlapped or passed a fit check they no longer
met.

Then the last of the intake work: a machine preset's templated start G-code.

- **Its bed and height are read under Orca's own names.** OrcaSlicer writes
  `printable_area` and `printable_height` where PrusaSlicer writes `bed_shape`; the
  rename table came from the application's oracle-gated `ForeignSettings.cpp` and
  now also from its `PresetImport.cpp`, so a Voron 350 preset is a 350 mm machine
  instead of the default 220. The same addition reads `machine_max_speed_x`, the
  firmware ceiling Orca names and the old table did not.
- **Its placeholders are substituted, and intake only names the ones nothing can
  fill.** `[bed_temperature_initial_layer_single]` and its neighbours come from the
  preset or from the configuration; the part's extent, the layer number and the
  layer count are left for the writer, which is the only place they are known. A
  preset that keeps such a token now fails verification with the token named,
  instead of printing the word. Both dialect forms are handled at write time, not only
  by intake: `{layer_height}`, `{initial_layer_print_height}`, `{input_filename_base}`
  and the totals come from the planned layers, and the reference parser's function set
  (round, ceil, int, abs, digits, zdigits, random) is evaluated - `random(low, high)`
  returns the lower bound so a profile produces the same file twice. Measured over the
  420 vendor printer presets the application ships: 34 carried an {if} block and 41 named
  a writer-only value, all of which used to reach the printer as literal text. `--intake-json` works for a bundle job too: it was
  written before the bundle resolved, so the report a caller needs to prove no
  setting vanished could not be produced on the path that needed it.

## What needs a decision from Curtis

1. **The tree is committed and not pushed.** Everything up to and including the
   wall rewrite is on `master` at one commit, which leaves the branch six ahead of
   `origin/master`. Pushing is a decision about the repository, not the code:
   `git@github.com:CWebb89/HFW.git` is public, and the recommendation is to make it
   private first — `STATUS.md` and `ENGINE-PARITY.md` describe next-layer's 352
   controls and the 177 that would be hidden, which is unreleased product strategy.
2. **The swap into next-layer is not the next thing.** The engine is not the
   blocker in next-layer: next-layer's own finish line is *two real prints through
   the app*. Adding HFW before that would hide 177 controls and add a second
   engine to debug at the same time.
3. **What "done" means for the ledger.** Its stated finish line is 100% applied,
   which is unreachable while 57 rows need a toolchanger. The realistic line is
   "applied, n/a, or blocked on hardware, each with the reason written down".

## What is left, in the order it should be done

Speed is no longer the problem in slicing, and G-code emission is: 15.8 s for the plate
at 16 threads, of which 3.9 s is the engine and 8.8 s is rendering and re-reading 29 MB
of G-code single-threaded against PrusaSlicer's 9.4 and OrcaSlicer's 14.4. What is left
is spread over four things, and two of them are bigger than they look.

1. **The band's width policy** — the first of its two pieces is done, the second is
   not:
   - **`bead_area` for a slotted strand** is fixed: a `Kind::Middle` strand deposits the
     rectangle, measured −24.3% → −11.7% on `thin_wall` (`DECISIONS.md` DECISION-5).
   - **Redistribution.** Share the leftover band width across the existing loops
     instead of squeezing a separate strand into it, so a 1.0 mm wall is 0.5 + 0.5
     rather than 0.4 + 0.4 + 0.2. `Params` already carries the parabolic weighting
     and `Line` already carries per-vertex width, so it is a change to how widths
     are chosen plus a transition rule, not new geometry. 3-5 days. The spacing model
     it depends on is DECISION-7.

   `DESIGN.md` under *Walls* holds the measurement and the reasoning; the sub-width
   case (`thin_wall`) and the fractional-band case (`sphere`, `cone`, `taper_wall`)
   are the same question asked twice.
2. **Per-object regions and layer-height profiles** — the settings next-layer
   exposes per object that we can only apply plate-wide. A week.
3. **The two measured performance items** (tasks #31, #32): G-code rendering is now the
   only phase left above a second on the plate — 8.8 s of the 15.8, single-threaded,
  29 MB — and infill is 2.29 s across 16 threads. Neither is needed for parity and both
   are rewrites; do them only when 15.8 s stops being fast enough, or when a job profile
   makes them painful. The breakdown is in `SLICE-SPEED-STATUS.md`.
4. **The ledger tail that is real work**: lightning infill, snug support, external
   travel routing, slicing fill modes. Then the tiled field and internal bridges.

Do not do 3 before 1-2. The engine is already at performance parity and behind on
things a user can see.

## Reading order

- `README.md` — what it is and how to run it.
- `STATUS.md` — this page.
- `ROADMAP.md` — the work order, with the reasoning for it.
- `DECISIONS.md` — every choice the code cannot explain by itself, with the reason
  and how to reverse it.
- `BEHAVIOR-NOTES.md` — what each stage does in plain words, independent of any
  source tree.
- `AUDIT-2026-11.md` — one table per phase, `metric | before | after | command`.
- `PROVENANCE.md` — what was read from where, and the licence audit.
- `NEXTLAYER-BRIDGE.md` — how next-layer hands a job to this engine today and the
  ABI it would need instead.
- `ENGINE-PARITY.md` — what must be true before it can replace libslic3r.
- `SETTINGS-LEDGER.md` — the generated, complete per-setting inventory.
- `ORACLE.md` — the measured comparison against OrcaSlicer and PrusaSlicer.
