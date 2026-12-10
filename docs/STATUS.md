# Where HFW stands

Written to be read in two minutes by someone who does not work on this code. Every number here is
measured and the command that measures it is named. Updated **2026-12-10**.

HFW takes a 3D model and a printer profile and writes printable G-code, then re-reads that file and
checks it. It is the engine the Rust application (`~/dev/NextLayer-rust`) links directly. It handles
**one extruder and one material**: STL/3MF in, plates of several objects, Klipper and Marlin out.

## The three numbers

| what | number | what it means | how it is measured |
|---|---|---|---|
| Settings coverage | **299 of 359** (83 %) | of every setting the reference dialect defines and a one-extruder machine can use, 299 change the output | `python3 tools/gen-settings-ledger.py --check` |
| Single-extruder coverage | **286 of 289** (99 %) | the same, ignoring the 56 rows that need a second extruder | same |
| Automated gate | **88 sections, 753 tests (13 skipped), all passing** | every feature is exercised by running the real program and reading the real file | `fish scripts/test-hfw.fish` |
| Deposit vs the model | **−0.48 % to +0.31 %** on five fixtures | the plastic in the file against the volume the mesh encloses — the only standard no slicer can move | `scripts/oracle.py cube.stl sphere.stl torus.stl cone.stl stress_gear.stl --density 1.0 --truth` |

The 60 unapplied settings are bucketed by cost in `SETTINGS-GAPS.md`: 56 need a toolchanger, 1 is
the wipe tower's acceleration (also toolchange), and **3 are real work** — lightning infill, snug
support, and shell-level travel planning inside an island. The 11 rows the ledger does not score are
colour mixing, purge and wipe volumes, which mean nothing to one extruder.

## The parity panel, re-measured 2026-12-10

Three programs slice the same twelve models; the number is the volume of plastic deposited, and the
gap is against **OrcaSlicer**, named and version-pinned in the output (`--reference prusa` judges the
other way). PrusaSlicer is printed as context. The yardstick used to be the mean of the two, which
made the target a number neither slicer produces: they differ by 1-8 % in total and up to 20 % by
class on these models.

**Median 0.8 % from OrcaSlicer, no model above both references, and 6 rows sit inside the interval
the two references bound.** On the two models whose references agree within 2 %, the engine is
within 1 % (cube −0.2 %, stress_gear +0.8 %). The vertical shell band closed the sphere's skin gap
in this run (`BUGS.md`, the skin entry): the sphere, the torus and the Benchy are the only rows it
moved, by +67.3, +34.1 and +27.9 mm³.

| model | HFW mm³ | Orca mm³ | Prusa mm³ | gap vs mean |
|---|---:|---:|---:|---:|
| cube | 3269.7 | 3274.7 | 3307.6 | −0.7 % |
| sphere | 4897.4 | 4878.0 | 4990.9 | −0.8 % (between) |
| torus | 2312.4 | 2244.1 | 2328.3 | +1.1 % (between) |
| cone | 3316.0 | 3152.1 | 3355.9 | +1.9 % (between) |
| bridge30 | 2164.0 | 2257.1 | 2391.3 | −6.9 % |
| overhang | 2440.6 | 2451.7 | 2527.2 | −2.0 % |
| overhang_span | 4655.1 | 4637.9 | 4769.2 | −1.0 % (between) |
| overhang_tall | 4564.8 | 4599.4 | 4696.8 | −1.8 % |
| stress_gear | 4572.3 | 4537.3 | 4603.1 | ±0.0 % (between) |
| taper_wall | 540.2 | 543.1 | 585.8 | −4.3 % |
| thin_wall | 89.0 | 0.0 | 90.0 | −1.1 % (one reference) |
| 3DBenchy | 10241.7 | 9913.7 | 10547.2 | +0.1 % (between) |

    cd ~/dev/HFW && python3 scripts/oracle.py fixtures/cube.stl fixtures/sphere.stl fixtures/torus.stl \
        fixtures/cone.stl fixtures/bridge30.stl fixtures/overhang.stl fixtures/overhang_span.stl \
        fixtures/overhang_tall.stl fixtures/stress_gear.stl fixtures/taper_wall.stl \
        fixtures/thin_wall.stl ~/downloads/3DBenchy.stl --markdown

**What the panel says, in one line each.** Walls are right on nine of twelve models (−0.4 to +0.7 %);
the exceptions are `taper_wall` (+7.2 %, whose profile asks for a width below one bead, so it is
printed at its measured width), `stress_gear` (−2.8 %, its wall paths) and `thin_wall`, which has no
wall class at all. Sparse fill is within 3.5 % everywhere except the Benchy (−10.3 %). Solid skin is
the one class that swings both ways — the sphere +0.6 %, bridge30 −10.2 %, the cone +15.9 %, the
Benchy +22.3 % — and it is the class where the two references differ from each other by 14-20 % on
these very models, so it is a policy split, not a defect (`docs/BUGS.md`, 2026-12-09). The thin class
is a label and a detection question, measured and closed; one number cannot tune it.

The four rows with a deviation over 2 % from OrcaSlicer — cone +5.2 %, bridge30 −4.1 %, the Benchy
+3.3 %, the torus +3.0 % — are all on models where the references disagree by 3-7 % with each other.
On the two models where they agree within 2 %, this engine is within 1 % of OrcaSlicer.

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
| **No physical print has been judged** | two hours, no code | `PRINT-TESTS.md` is an empty sheet. Every number on this page is G-code; wall width and strength, seams, bridge sag and top-surface finish are unverified |
| **The sphere's top-surface rows** — its five top layers at z = 24-29 are 3.5-4.2 mm³ light each | a construction, not a constant | the plain top-surface mask is right and the *pattern* over it is 10-15 % short there; the reference dilates the top surface per cell by `n · layer_height · slope`, which is a distance transform this engine does not build (`BUGS.md`, the skin entry's last paragraph) |
| **The refs-disagreement rows** — cone +5.2 %, bridge30 −4.1 %, Benchy +3.3 %, torus +3.0 % | a decision, not a fix | the two references differ by 3-7 % in total and 14-20 % by class on these models; closing them means choosing one reference's policy over the other's |
| **The thin/gap class** | closed as measurement | the references lap their gap strands onto the walls, this engine meets them exactly, and a lap was measured: it takes a free-standing 0.3 mm wall to +38 %. It is a policy difference, recorded, not a defect |
| Lightning infill | a week | reported as a pattern, not printed: it is a spanning tree from the top surface, not a fill of the area |
| Snug and organic support | days | normal and tree exist |
| Travel routing outside the part | days | the router handles one layer's loops; a whole-layer ordering is the missing piece |
| Tiled distance field | 2–3 days | a 200 mm plate at 0.05 mm is refused by `MAX_FIELD_CELLS` rather than run; no output changes |
| Per-object key breadth | a week | 52 keys reach an object; regions and height ranges work, the panel's full list does not |
| A gated differential corpus | days | the oracle runs at fixture level; it is not driven through libslic3r's API |
| Multi-material, toolchanger, MMU, wipe tower | blocked | no hardware; 56 settings wait with it |
| STEP/IGES import, AMF reading | blocked / small | STEP needs an OCCT-class dependency; AMF is an XML reader |
| SLA/MSLA | ruled out | a different process |

## What is next, in order

1. **Print the sheet** (`PRINT-TESTS.md`). It is the only instrument that can judge a wall, a seam
   and a bridge, and it needs no code. Everything below waits on what it says.
2. **The three ledger rows that are real work**, cheapest first: shell-level planning inside an
   island (`avoid_crossing_perimeters`), snug support, lightning infill.
3. **Breadth**, not mechanism: more per-object keys (52 reach an object), the tiled field (no output
   change), AMF. The engine is at performance parity and behind on breadth, not on geometry.

## What moved recently

Newest first; each has its measurement and repro in `docs/BUGS.md`.

- **DECISION-39 (2026-12-10): the volumetric-rate slope is held on the move, and ramped.** The cap
  used to be solved once per bead path against its widest section, which put the whole step on the
  path's first move. It is now solved on the move being written and ramped: a move too short to take
  the step stops on the ramp and the next continues from there. `scripts/rate-slope.py` on
  `fixtures/taper_wall.stl` at 4 mm³/s²: worst step over one move 110.4 → **4.6**, worst over 20 ms
  of toolpath 52.5 → **3.7**. OrcaSlicer 2.5 does not honour the setting at all (byte-identical file
  at 0 and 4), so it cannot be the judge here; the ledger's two rows are now applied.
- **DECISION-38 (2026-12-10): the vertical-shell band is laid while it is narrower than a bead.**
  `band_for` used to floor the band to whole beads, so a boundary that recedes less than one bead over
  the skin window earned no band at all — every layer of a sphere whose recession never reaches 0.4 mm.
  Measured on cones, whose slope makes the band exact (`scripts/band-sweep.py`), the reference lays one
  bead as soon as the band is within about a quarter of a bead of one. Sphere: skin 716.1 → 787.0 mm³
  (−8.5 → +0.6 % of OrcaSlicer), total −1.0 → +0.4 %, and z = 19.20 — the layer the entry was opened
  for — is filled. Only the sphere (+67.3), the torus (+34.1) and the Benchy (+27.9 mm³) move.
- **DECISION-37 (2026-12-09): the fill rows are joined end to end.** Both references print a
  solid row as one stroke continuing into the next; this engine lifted between them. Benchy: travel
  24 170 mm (from 27 948), crossings 929 (from 1 196), retractions 2 000 (from 2 248), unretracted
  hops under 1.5 mm 4 017 (from 7 022, of which solid infill 2 470 -> 955 and top surface
  2 165 -> 772). Cost: the deposit over the model at 100 % on a cube goes 0.9929 -> 1.0028.
- **DECISION-36 (2026-12-09): a layer is ordered by island.** One cross-section finishes before the
  next starts, and islands are measured between the drawn beads because a bounding box cannot tell a
  ring from the hole inside it. Benchy: travel 34 288 → 27 948 mm, crossings 1 263 → 1 196,
  retractions 2 544 → 2 248, estimate 47.8 → 47.2 min. `island_in_hole`: 8 319 → 6 942 mm.
  `stress_gear`, `torus` and `sphere` are one island per layer and do not move.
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

## Decisions that are now closed

**Should a gap strand lap onto the walls?** Measured twice and closed: a 1.06 mm bar whose middle
strip is 0.26 mm wide is printed by OrcaSlicer at 0.303 mm and by PrusaSlicer at 0.346 mm — a lap of
0.04-0.09 mm in total, not the 0.16 the first reading suggested — and this engine's exact width wins
that row outright (−8.9 % thin, −2.4 % total, below both references). Lapping at 0.08 mm a side takes
the same bar to +13 % over both. The engine keeps the exact width (`BUGS.md`, 2026-12-09).

**Should the wall bead deposit the whole box?** Measured and kept: the rounded cross-section is
load-bearing — the rectangle puts the deposit 1.7-3.7 % *over* the model. `BUGS.md`, 2026-12-09.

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
