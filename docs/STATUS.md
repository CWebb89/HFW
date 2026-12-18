# HFW status

**Experimental.** HFW can slice real models and produce good parts. We have
not established repeatable production quality, general preset compatibility
or a supported public release. NextLayer-rust is the live desktop slicer.
The [roadmap](ROADMAP.md) owns the work order; the [reliability register](RELIABILITY.md)
records the software scope and its limits. **R1–R10 passed their software
checks.** This is not a release qualification.

## What the parts tell us

| Evidence | Result | What it does not prove |
|---|---|---|
| Simple wall, cube and bridge | Nominal vase rim and straight bridge strands. The cube missed the X tolerance. | General dimensional accuracy, fit or reliable bridging on other profiles. |
| Blind restart towers | Neither slicer showed visibly missed starts. HFW had small surface pits; backlighting did not show through-holes. | Cause of the pits or restart performance at other speeds. |
| Blind solid top and curved seam | Comparable smoothness; HFW's seam felt slightly smoother on that pair. | Broad superiority or behaviour with default crack closing. |
| Shortened HFW hull | Improved exterior and bow. Less even cabin floor and minor strings. | No paired reference. No isolated cause. The later row-order refinement was not printed. |

See the [print record](real-prints.md) for the builds, controls, photos and
subsequent corrections. The matched trials used controlled profiles with
wipe and crack closing disabled. They do not qualify a general-purpose preset.

## What the software tells us

- **Restarts:** older jobs could start depositing while still retracted.
  The corrected writer restores at the destination and the rebuilt verifier
  rejects those archived failures. **Do not print archived jobs.**
- **Walls:** the clean-cylinder closing regression was corrected in software.
  The original general verifier missed it; a local width and flow check caught
  it. [Defect register and reproductions](BUGS.md).
- **Top rows and bridges:** improved ordering on saved motion is not a
  physical result. Offline inspection found internal bridge ends without
  nominal contact when deposited and long strokes with short gaps underneath.
  These are reasons to test, not proof of sag or a reason to increase flow
  everywhere. [Bridge findings](RELIABILITY.md#r1--bridge-extrusion).
- **Support:** [motion replay](BUGS.md#r7--support-continuity) checks connected
  columns and trees on synthetic shelves. Inspect warnings about omitted paths
  and missing contacts before using an export.
- **3MF files:** [archive limits](BUGS.md#r8--3mf-archive-limits) apply to
  importing models and opening or saving projects. A compressed file can
  be small but exceed the limit when unpacked. [Directory checks](BUGS.md#r8--3mf-directory-indexing)
  reject repeated part names and unsupported ZIP layouts before unpacking.
  [Model copies and paint](BUGS.md#r8--model-copies-and-paint) have separate
  checks. These do not bound total memory use or slicing cost.
- **First offline workflow:** the [PLA cube export](FIRST-WORKFLOW.md)
  verified and repeated byte for byte. Its [CLI totals and heights](BUGS.md#r9--cli-job-reports)
  agree with the plan and extrusion levels. [CLI height overrides](BUGS.md#r10--exported-layer-heights)
  now reach both text and binary metadata.
- **NextLayer-rust adapter:** the [headless comparison](FIRST-WORKFLOW.md#headless-comparison)
  verified the bundled fixtures and real models. The adapter, reopened
  project and CLI replay agreed for the same plate. The [clean offline
  rebuild](INTEGRATION-BASELINE.md) reproduced the bundled results without
  the extra models. This tests local sources, not the normal desktop pin.
- **Model regressions:** a placement change could erase a [gap strand](BUGS.md#corner-contact-could-erase-a-whole-gap-fill-strand)
  (DECISION-56). A stepped support exposed [solid and bridge overlap](BUGS.md#solid-and-internal-bridge-overlap)
  (DECISION-57). A laptop stand and foldable holder exposed a separate
  [redundant skin turn](BUGS.md#skin-turns-along-an-internal-bridge)
  (DECISION-58). All three have software regressions in the gate.
- **Still unproven:** repeatable fit, support strength and removal, normal
  production speeds, imported profile intent, desktop preset restoration,
  the rendered preview and the complete app-to-print workflow. A software pass cannot establish any of these alone.

## Reading the measurements

The panel and engineering notes below are historical snapshots, not a
fresh run of the current tree. The [generated ledger](SETTINGS-LEDGER.md)
classifies setting coverage. It cannot prove that a control changes the
intended moves. The [comparison log](ORACLE.md) measures deposited volume;
matching totals can hide misplaced plastic. See [how to check this file](#how-to-check-this-file).

## The parity panel, re-measured 2026-12-14

Three programs slice the same twelve models; the number is the volume of plastic deposited, and the
gap is against **OrcaSlicer**, named and version-pinned in the output (`--reference prusa` judges the
other way). PrusaSlicer is printed as context. The yardstick used to be the mean of the two, which
made the target a number neither slicer produces: they differ by 1-8 % in total and up to 20 % by
class on these models.

**Median 1.5 % from OrcaSlicer on the eleven two-reference rows.** Seven rows sit between the two
references, cube (+1.1 %) and stress_gear (+1.5 %) sit just above both, bridge30 (−1.5 %) below
both, and taper_wall (+8.3 %) is the expected measured-width divergence. On the two models whose
references agree within 2 % (cube spread 1.0 %, stress_gear 1.4 %) the engine is within 1.5 % of
OrcaSlicer.

| model | HFW mm³ | Orca mm³ | Prusa mm³ | gap vs Orca |
|---|---:|---:|---:|---:|
| cube | 3310.9 | 3274.7 | 3307.6 | +1.1 % |
| sphere | 4929.0 | 4878.0 | 4990.9 | +1.0 % (between) |
| torus | 2327.5 | 2244.1 | 2328.3 | +3.7 % (between) |
| cone | 3335.9 | 3152.1 | 3355.9 | +5.8 % (between) |
| bridge30 | 2224.1 | 2257.1 | 2391.3 | −1.5 % |
| overhang | 2460.3 | 2451.7 | 2527.2 | +0.3 % (between) |
| overhang_span | 4695.4 | 4637.9 | 4769.2 | +1.2 % (between) |
| overhang_tall | 4610.5 | 4599.4 | 4696.8 | +0.2 % (between) |
| stress_gear | 4604.2 | 4537.3 | 4603.1 | +1.5 % |
| taper_wall | 588.1 | 543.1 | 585.8 | +8.3 % |
| thin_wall | 89.0 | 0.0 | 90.0 | −1.1 % (one reference) |
| 3DBenchy | 10540.3 | 9913.7 | 10547.2 | +6.3 % (between) |

From the repository root, set `BENCHY_STL` to the same local model used for the panel, then run:

    python3 scripts/oracle.py fixtures/cube.stl fixtures/sphere.stl fixtures/torus.stl \
        fixtures/cone.stl fixtures/bridge30.stl fixtures/overhang.stl fixtures/overhang_span.stl \
        fixtures/overhang_tall.stl fixtures/stress_gear.stl fixtures/taper_wall.stl \
        fixtures/thin_wall.stl "$BENCHY_STL" --markdown

**What the panel says, in one line each.** Walls are within 1 % of OrcaSlicer on eight of the
eleven models with a wall class; the exceptions are `stress_gear` (−3.0 %), the Benchy (+7.4 %) and
`taper_wall` (+15.7 %, whose profile asks for a width below one bead and is printed at its measured
width), and `thin_wall` has no wall class at all. Sparse fill is within 3.5 % of OrcaSlicer on the
models measured, except the Benchy (−9.3 %). Solid skin is the class where the two references differ
most from each other (up to 20 % by class on these models) and the engine's rows move several points
with the width model; that split remains a policy question, not one constant (`docs/BUGS.md`,
2026-12-09). The thin class is a label and a detection question, measured and closed; one number
cannot tune it. On the Benchy it reads 290.6 against OrcaSlicer's 565.0 (-48.6 %), down from
429.6 (-24.0 %) before the width branch: commit 47bd02a moved 139 mm3 of gap fill into wall
beads (wall +376.6 at that commit), so the plastic is filed elsewhere, not missing -
docs/BUGS.md, 2026-12-14.

The rows more than 2 % from OrcaSlicer are torus +3.7 %, cone +5.8 %, the Benchy +6.3 % and
`taper_wall` +8.3 % — all on models where the two references differ by 3-6 % in total, except
taper_wall's own measured-width divergence. On the two models whose references agree within 2 %, the
engine is within 1.5 % of OrcaSlicer.

Total volume cannot distinguish an evenly filled surface from one with missing
starts and excess material at the ends of paths.

## Historical engineering results

- **Phase 3, geometry and wall consistency.** Default crack closing no
  longer distorts the seam coupon's walls. See `BUGS.md` and DECISION-46
  for the regression tests and motion check.
- **Phase 2, coupons scored and shortened hull reviewed.** See
  `real-prints.md`. The matched coupons had closing disabled on both
  sides. The later top-row refinements are software results only.
- **Restart order corrected.** The rebuilt verifier rejects the archived jobs.
  Both fresh profiles pass the restart check, with identical output across thread
  counts for each profile. Commands: `real-prints.md`.
- **DECISION-42 withdrawn.** Pinning the seam was not an isolated test. The old
  seam metric also confused island order with seam movement.
- **DECISION-41 (2026-12-14): the width model, and solid skin rows share its groove.** The walls
  share the rounded-bead overlap between neighbouring loops; solid skin rows were still laid
  touching (cube top layer 0.398 mm pitch at 0.400 mm width against OrcaSlicer's 0.362 at 0.405),
  a possible contributor to deck gaps. Solid rows now use the same spacing and
  bead section, the shell lap defaults to the groove, and the vertical-shell band keeps its
  full-rectangle flow. Cube deposit 8013.5 -> 8044.3 mm³ (+0.17 -> +0.55 % of the model);
  12-model panel cube 3310.9 (+1.1 % vs Orca), sphere 4929.0 (+1.0 %); corpus PASS.
  The combined print was worse; the skin change alone has not been judged.
- **DECISION-40 (2026-12-14): the straight-pair width share landed** (merged in `width-control`);
  the one-mm wall check now passes at 0.45708 mm centres.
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

## Width decisions and their evidence

**Should a gap strand lap onto the walls?** Measured twice and closed: a 1.06 mm bar whose middle
strip is 0.26 mm wide is printed by OrcaSlicer at 0.303 mm and by PrusaSlicer at 0.346 mm — a lap of
0.04-0.09 mm in total, not the 0.16 the first reading suggested — and this engine's exact width wins
that row outright (−8.9 % thin, −2.4 % total, below both references). Lapping at 0.08 mm a side takes
the same bar to +13 % over both. The engine keeps the exact width (`BUGS.md`, 2026-12-09).

**Should the wall bead deposit the whole box?** Measured and kept: the rounded cross-section is
load-bearing — the rectangle puts the deposit 1.7-3.7 % *over* the model. `BUGS.md`, 2026-12-09.

## How to check this file

```fish
fish scripts/test-hfw.fish                     # standalone; ends ALL HFW ENGINE CHECKS PASSED.
fish scripts/benchmark-slicers.fish            # optional, needs PrusaSlicer and OrcaSlicer
cargo test --release --workspace               # tests only
cargo clippy --release --workspace -- -D warnings
python3 tools/gen-settings-ledger.py --check   # ledger and surface are current
```
