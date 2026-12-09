# Where HFW stands

Written to be read in two minutes by someone who does not work on this code. Every number here is
measured and the command that measures it is named. Updated **2026-12-09**.

HFW takes a 3D model and a printer profile and writes printable G-code, then re-reads that file and
checks it. It is the engine the Rust application (`~/dev/NextLayer-rust`) links directly. It handles
**one extruder and one material**: STL/3MF in, plates of several objects, Klipper and Marlin out.

## The three numbers

| what | number | what it means | how it is measured |
|---|---|---|---|
| Settings coverage | **312 of 374** (83 %) | of every setting the reference dialect defines and a one-extruder machine can use, 312 change the output | `python3 tools/gen-settings-ledger.py --check` |
| Single-extruder coverage | **312 of 318** (98 %) | the same, ignoring the 56 rows that need a second extruder | same |
| Automated gate | **88 sections, 747 tests, all passing** | every feature is exercised by running the real program and reading the real file | `fish scripts/test-hfw.fish` |

The 62 unapplied settings are bucketed by cost in `SETTINGS-GAPS.md`: 56 need a toolchanger, 1 is
the wipe tower's acceleration (also toolchange), and **5 are real work** — lightning infill, snug
support, travel routing outside the part, and the two volumetric-rate slopes. The 11 rows the ledger
does not score are colour mixing, purge and wipe volumes, which mean nothing to one extruder.

## The parity panel, re-measured 2026-12-09

Three programs slice the same twelve models; the number is the volume of plastic deposited, and the
gap is against the average of PrusaSlicer's and OrcaSlicer's.

**3 rows sit inside the interval the two references bound, 9 are below both, none is above both.
The median gap is −1.3 % and the mean −2.0 %.**

| model | HFW mm³ | Orca mm³ | Prusa mm³ | gap vs mean |
|---|---:|---:|---:|---:|
| cube | 3259.3 | 3274.7 | 3307.6 | −1.0 % |
| sphere | 4818.6 | 4878.0 | 4990.9 | −2.3 % |
| torus | 2261.5 | 2244.1 | 2328.3 | −1.1 % |
| cone | 3304.3 | 3152.1 | 3355.9 | +1.5 % (between) |
| bridge30 | 2123.4 | 2257.1 | 2391.3 | −8.6 % |
| overhang | 2424.9 | 2451.7 | 2527.2 | −2.6 % |
| overhang_span | 4631.9 | 4637.9 | 4769.2 | −1.5 % |
| overhang_tall | 4549.1 | 4599.4 | 4696.8 | −2.1 % |
| stress_gear | 4553.2 | 4537.3 | 4603.1 | −0.4 % (between) |
| taper_wall | 538.4 | 543.1 | 585.8 | −4.6 % |
| thin_wall | 89.0 | 0.0 | 90.0 | −1.1 % (one reference) |
| 3DBenchy | 10207.2 | 9913.7 | 10547.2 | −0.2 % (between) |

    cd ~/dev/HFW && python3 scripts/oracle.py fixtures/cube.stl fixtures/sphere.stl fixtures/torus.stl \
        fixtures/cone.stl fixtures/bridge30.stl fixtures/overhang.stl fixtures/overhang_span.stl \
        fixtures/overhang_tall.stl fixtures/stress_gear.stl fixtures/taper_wall.stl \
        fixtures/thin_wall.stl ~/downloads/3DBenchy.stl --markdown

**What the panel says, in one line each.** Walls are right on eleven of twelve models (−0.2 to
−1.0 %); the two exceptions are stress_gear (−2.3 %, its wall paths) and taper_wall (+5.1 %, whose
profile asks for a width below one bead, so it is printed at its measured width). Sparse fill is
within 4 % everywhere except the Benchy (−8.3 %). **Solid skin is still the deficit, and it used to be
worse**: the sphere is −13.4 % (was −18.0 before B-11), torus −6.7 %, cone +3.7 %, the Benchy +7.1 %
(inside the references' own 20 % spread on that class), and bridge30 is unchanged at −19.2 %. The thin
class is unsettled in both directions (torus +231 %, taper_wall −69.5 %, thin_wall with one
reference); one number cannot tune it. `docs/BUGS.md` B-7 and B-11 have the per-layer measurements.

A 2 % total gap on a 20 mm cube is about 0.07 mm of material spread over each face — a fifth of one
layer. It is not visible as a hole; it is visible as a surface that comes out very slightly thin.

## What is finished

- **Slicing**: STL and 3MF, exact integer nanometre geometry, plates of several objects with
  per-object transforms and settings, a project 3MF that reopens and slices to byte-identical
  G-code. Closed-surface and open-contour repair, scale, shrink, cut and split.
- **Walls**: a bead generator that divides each layer's measured section into beads of their own
  width, a gap pass over what the beads leave, thin walls printed at their measured width, corner
  recovery, elephant-foot and XY size compensation, per-feature widths, an offset-ladder mode kept
  for comparison.
- **Infill**: twelve patterns (everything libslic3r has except lightning), the per-island solid
  threshold, skin, the sparse anchor, ironing, gap fill.
- **Bridges**: spans over air and internal bridges over sparse fill, each with one mask owner and
  printed one nozzle diameter tall, as both references print them.
- **Supports**: normal grid and tree bodies, interface layers, build-plate-only mode, enforcers and
  blockers, support painting and seam painting.
- **Surface**: scarf ramps, staggered inner seams, seam gap, fuzzy skin, brims including hole brims,
  raft, draft shield.
- **Emission**: Klipper and Marlin dialects, arcs, pressure advance, per-feature cooling and
  acceleration, a planned time estimate with the machine's own cornering model (within 4 % of the
  two prints whose real duration is recorded), PNG/QOI thumbnails, binary G-code, pauses, colour
  changes, substitutions, and an independent verifier that re-reads the file.
- **Presets**: the PrusaSlicer/OrcaSlicer dialect, a whole vendor bundle with inheritance resolved,
  machine start-G-code placeholders substituted at intake or emission, and an intake report naming
  every key and its state.
- **The application boundary**: the C ABI (handle in, verified G-code out), the plate document,
  per-object settings, the preview document and the move plan, a job on a polled thread that writes
  byte-identical G-code, undo snapshots, plates within a document, project files.
- **Text**: TrueType outlines read and measured against FreeType, extruded into a closed prism and
  sliced; kerning, shaping and text-on-surface are not done (`docs/TEXT.md`).

## What is not finished

| item | cost | where it stands |
|---|---|---|
| **The skin deficit** — −13.4 % on the sphere, −19.2 % on bridge30 | weeks | the panel's only large number. The band-filling defect is fixed (B-11); what is left on the sphere is nine layers where the reference lays a ring this engine does not, and its criterion is the contours after the perimeters (`BUGS.md` B-7, B-11) |
| **bridge30's thin legs** | days | the last overhang row at −8.6 %; its walls are right, its skin is not (`BUGS.md` B-7) |
| **The thin/gap class** | days | errors in opposite directions — torus +231 % on 19 mm³ (references 4.5 and 7.0), taper_wall −69.5 %, Benchy −16.0 % — so it is a rule question, not a constant (`BUGS.md` B-6) |
| Lightning infill | a week | reported as a pattern, not printed: it is a spanning tree from the top surface, not a fill of the area |
| Snug and organic support | days | normal and tree exist |
| Travel routing outside the part | days | the router handles one layer's loops; a whole-layer ordering is the missing piece |
| The two volumetric-rate slopes | days | solved per bead path; upstream splits moves at a width boundary |
| Tiled distance field | 2–3 days | a 200 mm plate at 0.05 mm is refused by `MAX_FIELD_CELLS` rather than run; no output changes |
| Per-object key breadth | a week | 52 keys reach an object; regions and height ranges work, the panel's full list does not |
| A gated differential corpus | days | the oracle runs at fixture level; it is not driven through libslic3r's API |
| Multi-material, toolchanger, MMU, wipe tower | blocked | no hardware; 56 settings wait with it |
| STEP/IGES import, AMF reading | blocked / small | STEP needs an OCCT-class dependency; AMF is an XML reader |
| SLA/MSLA | ruled out | a different process |

## What is next, in order

1. **The skin deficit** (`BUGS.md` B-7, B-11). The band-filling half is fixed (sphere skin
   −18.0 → −13.4 %). What is left on the sphere is nine layers where the reference lays a ring this
   engine does not; the reference compares the contours after the perimeters, and that exact
   construction is the next experiment. bridge30's top layer and bottom face are each about a third
   light and are a separate row.
2. **bridge30's thin legs** — the same measurement on a 2 mm leg.
3. **The five algorithm rows** above, cheapest first.
4. **Breadth**, not mechanism: more per-object keys, the tiled field, a corpus through libslic3r's
   API. Do these after 1–2; the engine is already at performance parity and behind on things a user
   can see.

## What moved recently

Newest first; each has its measurement and repro in `docs/BUGS.md`.

- **B-11 (2026-12-09): the vertical-shell band is filled along the ring.** The band is a ring one or
  more beads wide; it was filled by the layer's rectilinear skin pattern, whose chords lose the curved
  end gap (9–18 % of the ring). Sphere skin −18.0 → −13.4 %, torus −10.6 → −6.7 %, panel mean −2.5 → −2.0 %.
- **B-10: the sparse infill anchor is no longer applied to solid skin.** Skin is solid
  from wall to wall; the anchor pushed 48 % of solid beads into the shell. Solid-fill beads
  overlapping a wall 48.3 → 6.5 %, the Benchy's skin class 2953 → 2718 mm³ against a reference mean
  of 2707, and the infill finish (overlap, skin resolution, sampling) became one function — the job
  thread had been missing its copy, so threaded and synchronous slices differed by 0.025 mm.
- **B-9: a vertical-shell band belongs to a body that continues**, not to a support under it.
- **B-8: one mask has one owner** — the classifier no longer bridges air the air pass covers.
- **B-7: an internal bridge is solid fill over sparse fill** and is printed one nozzle diameter
  tall, as both references print it.
- **B-6: a gap strand asked for a bead 2.9 line widths wide**; it is capped at `w_max` now.

## The one decision waiting on the owner

**Should a gap strand lap onto the walls?** The references do — their beads measure 1.22× and 1.42×
the nominal width, which is what welds a strand to a wall — and this engine meets them exactly, so
its thin class is 12–20 % lighter on the Benchy. Lapping was implemented and measured: it takes a
free-standing 0.3 mm wall to **+38 %** and a 1.06 mm bar to 1.107 of its own area, which the gate's
`every_bar_is_covered_by_its_own_beads` refuses. This is a decision about over-extrusion, not a
defect (`BUGS.md` B-7, question 2).

## How to check this file

```fish
fish scripts/test-hfw.fish                     # the gate; ends ALL HFW ENGINE CHECKS PASSED.
cargo test --release --workspace               # tests only
cargo clippy --release --workspace -- -D warnings
python3 tools/gen-settings-ledger.py --check   # ledger and surface are current
```

## Reading order

- `README.md` — what it is and how to run it.
- `STATUS.md` — this page.
- `EXPLAINED.md` — the pipeline and the parity numbers in plain words.
- `ROADMAP.md` — the work order, with the reasoning.
- `ENGINE-PARITY.md` — the capability checklist, each item with how it is measured.
- `DECISIONS.md` — every choice the code cannot explain by itself, and how to reverse it.
- `BUGS.md` — one defect per entry: symptom, cause, fix, reproduction.
- `BEHAVIOR-NOTES.md` — what each stage does, independent of the source.
- `PROVENANCE.md` — what was read from where, and the licence audit.
- `NEXTLAYER-BRIDGE.md` — how the application hands a job to this engine.
- `SETTINGS-LEDGER.md` — the generated per-setting inventory.
- `ORACLE.md` — the measured comparison against OrcaSlicer and PrusaSlicer.
