# Roadmap

The order of work, so the next action is never a question. State as of **2026-12-14**; numbers are
regenerated, never typed where a script can produce them.

Related: `STATUS.md` for the numbers, `EXPLAINED.md` for the same thing in plain words,
`ENGINE-PARITY.md` for the capability checklist, `BUGS.md` for the defects behind the numbers,
`SETTINGS-LEDGER.md` and `SETTINGS-GAPS.md` for the per-setting inventory (generated).

## What this project is for

1. **Be the slicing engine of NextLayer-rust** (`~/dev/NextLayer-rust`) — the live application,
   which links this engine's Rust API directly. That is the reason the project exists.
2. **Be a reference-quality slicer on its own**, so it can be checked by printing and compared
   against OrcaSlicer and PrusaSlicer without either being present.

**The standard** (`~/dev/NextLayer-rust/docs/DECISIONS.md` D114, D123): better than libslic3r — the
engine inside PrusaSlicer and OrcaSlicer — at each thing it is measured on, one defect at a time,
with the number written down before the work starts. libslic3r is **never** a dependency of either
project, only an oracle (D122).

The Qt application (`~/dev/NextLayer`) is the frozen interface reference. It still runs and still
slices through `hfw-cli`; it is where screen comparison happens, not where work happens.

## Standing

**374 settings defined, 363 applicable to one extruder, 303 applied (83 %), 3 partial, 57 missing.
Outside the multi-material bucket: 293 of 296 (99 %).** Panel against **OrcaSlicer** (the judge is
named and version-pinned; PrusaSlicer is context): median 1.5 % on the eleven two-reference rows;
seven between the two references, cube +1.1 % and stress_gear +1.5 % just above both, bridge30
−1.5 % below both, taper_wall +8.3 % the measured-width divergence. Against the model's own volume
at 100 % density it is −0.08 % to +0.56 % on five fixtures. Tests: 770 passed, 13 ignored
(`cargo test --release --workspace --all-targets`, 2026-12-14); the full fish gate was last green
at `cab7f1f` before the solid-skin change and was not rerun in this shell (fish blocked).

**Finish line:** every row is *applied*, *n/a*, or *blocked on hardware* with the reason beside it.
The old wording ("100 % applied") was unreachable while 56 rows wait for a toolchanger.

## The order of work

### 1. Print and judge the re-sliced Benchy (current)

The 2026-12-09 prints are recorded in `docs/real-prints.md`: the vase cube (wall 0.40 mm on all four
sides, no zits, no holes), the 3-wall cube (X 20.13, Y 20.08, Z 20.05, no light through the walls,
one tiny top-surface gap) and bridge30 (strands straight and unbroken, no sag; pillar walls rough).
The first Benchy found a hair field, an unaligned seam and 7 022 unretracted hops; islands and row
joins fixed the last two (`DECISION-36`, `37`).

The second Benchy (`~/print-test/benchy-width.gcode`, engine `cab7f1f`, 2026-12-14) has walls,
bridges and the small stack right, but the deck top layer showed gaps, the seam is still too visible
and the +Y back side of the hull looks worse than the −Y front side; the hairs remain because it used
`pla215.cfg` rather than the dry profile. The deck gaps are fixed in source (`DECISION-41`:
solid skin rows share the wall groove and the shell lap), the aligned seam is pinned to the
object's vertical line (`DECISION-42`), and the dry profile is cleaned up and used for the
build. **Next action:** the print of `~/print-test/benchy-width2.gcode` was started on
2026-12-14 and was still running at 18:46 UTC (4 172.2 mm of filament, 48.9 min, 2 152
retractions, 1 083 crossings, verifies PASS); judge the deck, seam and hairs when it finishes.

### 2. The vertical-shell band — done 2026-12-10

The rule was measured, not guessed: the reference lays one nominal bead as soon as the band it would
need is within about a quarter of a bead of one, and nothing below that. `scripts/band-sweep.py`
generates cones whose slope makes the band exact and reads OrcaSlicer's own G-code, which is why the
threshold is a table and not an opinion (`DECISION-38`, `BUGS.md` the skin entry). The sphere's nine
missing layers are filled; skin −8.5 → +0.6 % of OrcaSlicer.

What is **not** being done again, and why: thresholding the *area* recession with a constant. The
numbers that rule it out are in `BUGS.md` (0.370 mm on a layer both references fill, 0.345 mm on one
neither fills) — the area is an average over the ring and the reference decides per cell. The
per-cell distance transform would settle the two layers at the threshold on a 150-layer sphere; it
is not worth a second construction until a print says the band is in the wrong place.

### 3. The refs-disagreement rows

`torus` +3.7 %, `cone` +5.8 %, the Benchy +6.3 %, `taper_wall` +8.3 % against OrcaSlicer — all on
models where the two references differ by 3-6 % in total and up to 20 % by class. Closing them means adopting one
reference's policy where the two contradict each other. That is a decision about which slicer this
engine wants to be, not a defect, and it is worth nothing until a print says so.

### 4. The thin/gap class — closed

Measured twice and closed: the references lap their gap strands onto the walls by 0.04-0.09 mm, this
engine meets them exactly, and the exact width *wins* the one row where the strip's width is known
(a 1.06 mm bar: −8.9 % thin, −2.4 % total, below both). Lapping takes that bar to +13 % over both.
Recorded in `BUGS.md`; no work is planned.

### 4b. What the Benchy print found and the engine still owes

- **Internal bridges lift 687 times.** A bridge bead is anchored at both ends, so the fill-row join
  excludes it; joining two of them would print across the span. That needs its own rule.
- **Shell-level planning inside an island.** The remaining 933 crossings are hops between the hull,
  the cabin and the chimney, which one island joins through the deck fill (`DECISION-36`).
- **The hairs are partly settings**: `pla215-dry.cfg` now sets `retract_len` 0.8,
  `retract_min_travel` 0.6, `retract_before_wipe` 100 and a 2 mm wipe, and the re-sliced
  Benchy is built with it. Dry the filament too; that is the cheapest test of the theory.

### 5. The three ledger rows that are real work

Cheapest first. Each changes a one-extruder print, and each has a measurement in
`SETTINGS-GAPS.md`:

| row | what it costs |
|---|---|
| `fill_pattern` (lightning) | a spanning tree grown down from the top surface, worth a week on its own; every other pattern is drawn |
| `support_material_style` (snug) | a boundary-following variant of the grid body; organic is a second tree generator |
| `avoid_crossing_perimeters` | islands are ordered and printed one at a time (`DECISION-36`); what is left is shell-level planning inside an island, and routing outside the part |

The two volumetric-rate slopes left this list on 2026-12-10: the cap is now solved on the move that
is written and ramped across the moves of a widening bead (`DECISION-39`, `scripts/rate-slope.py`).

The 56 multi-material rows are **not** in this list. They become work when a toolchanger exists.

### 6. Breadth, not mechanism

Three things that do not change a single-extruder print but make the engine easier to stand behind:

- **More per-object keys.** 52 reach an object today; regions and height ranges work. The
  application's per-object panel offers more, and the gap is measured by its own capability gate,
  not here.
- **The tiled distance field.** A 200 mm plate at 0.05 mm is refused by `MAX_FIELD_CELLS` (~450 MB)
  rather than run. No output changes; a large plate at fine resolution becomes possible.
- **A gated differential corpus through libslic3r's own API.** The oracle runs at fixture level
  today. This is the swap's actual pass/fail and the last item of `ENGINE-PARITY.md`.

### 7. Swap behind a flag, in the application, not here

Boundary first in the application: a project in, G-code and a report out. Then both engines linked,
HFW behind a flag, every gate measured on real projects. Then the default flips. Deleting libslic3r
is the last step and the only irreversible one. The application's own state document owns this
order; this repository does not schedule it.

## Done, so it stops being asked about

- **Preset bundles.** `--bundle` reads a vendor tree or a sectioned vendor file, resolves
  `inherits`, and layers machine, then filament, then process. Orca's whole library indexes in
  under a second; a name it lacks is an error listing what it has.
- **Machine start G-code placeholders** are substituted at intake or emission, and a token nothing
  can fill fails the verifier with the token and line named.
- **Walls as beads** divided from each layer's measured section, with a gap pass for what the beads
  leave; the offset ladder is kept as `--mode classic` for comparison.
- **The vertical-shell band**, laid as one nominal bead while the band it stands for is within a
  quarter of a bead of one, and filled along the ring (`DECISION-35`, `DECISION-38`).
- **Bridges**, both over air and over sparse fill, with one mask owner each and the measured
  nozzle-diameter height.
- **Support and seam painting**, per-object layer heights, modifier volumes, plates within a
  document, project files that reopen to byte-identical G-code, undo snapshots.
- **Plate packing.** MaxRects with quarter turns and diagonals, centred, refused before slicing when
  it cannot fit. Concave nesting is still refused.
- **A time estimate with acceleration in it**, within 4 % of the two prints whose real duration is
  recorded.
- **The C ABI, the plate model, the preview document, the move plan and the polled job thread.**
- **Text as a prism** from TrueType outlines, checked against FreeType. Kerning, shaping and
  text-on-surface are on `TEXT.md`, not here.

## What is deliberately not planned

- **Multi-material, toolchanger, wipe tower.** No hardware, no second caller.
- **SLA/MSLA.** A different process; libslic3r keeps hollowing in its SLA half, and a filament
  machine has no hollowing setting to match.
- **Becoming a general 3D kernel.** Boolean operations, sculpting and repair beyond what slicing
  needs belong to whoever owns the model.
- **A GUI.** This is an engine; NextLayer-rust is the window.

## How work is done here

- **A ledger row is a measurement, not a feature.** Some batches moved rows by finding they were
  mis-sorted rather than by implementing anything, and that is legitimate only because the bucket is
  what a person reads.
- **Every feature perturbs the gate's pinned numbers.** Re-record the pin with the cause written in
  the file. Do not widen the assertion to fit.
- **One defect at a time, with the number before and after**, in `BUGS.md`: symptom, cause, fix,
  reproduction.

## The import goal, and what "better than both" means

**The goal.** A person exports a profile from OrcaSlicer or PrusaSlicer, imports it here, and every setting in
it is understood: applied, or reported with the reason it was not. Then the panel edits it as this
application's own preset, with no link back to the other slicer. For one extruder, this engine should match
both references and be better where verification, determinism and honesty of the report are worth more than
feature count; a toolchanger is a later chapter, not a precondition.

**Measured on the owner's real Voron 2.4 profile** (`~/.local/share/nextlayer-rust/import/voron24-orca-resolved.ini`,
738 keys, taken from the config block Orca writes into its G-code): **230 applied, 13 partial, 126 recognised,
0 unconverted, 370 unknown** — `hfw-cli fixtures/cube.stl --preset <that file>`. The 0 is the result of the
2026-12-11 value work: widths written as ratios, bed temperature from the plate `curr_bed_type` names, six
Orca enum spellings.

**What is left, and why it is a known quantity rather than 739 items of work:**

| class | count | close it by |
|---|---|---|
| partial — same name, meaning differs here | 13 | one documented decision each |
| recognised — a real decision not implemented | 126, of which **~60 matter to one extruder** | the ledger's gap buckets, named in `SETTINGS-GAPS.md` |
| unknown — not this dialect | 370 | not planned: `zaa_*`, toolchanger, air filtration, identity strings |

**Order.** (1) the pressure-advance-lost-in-sequence defect; (2) an Import action in the application that
shows the report (the library half exists); (3) the ~60 decisions, highest output impact first; (4) the parity
proof on the same model and profile, against Orca's own G-code and a real print; (5) then the advantages —
the independent verifier, byte-identical reruns, exact-predicate geometry, and a report that never claims a
setting it did not apply.


