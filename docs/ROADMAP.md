# Roadmap

The order of work, so the next action is never a question. State as of **2026-12-09**; numbers are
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

**385 settings defined, 374 applicable to one extruder, 312 applied (83 %), 5 partial, 57 missing.
Outside the multi-material bucket: 312 of 318 (98 %).** Panel: 3 rows inside the references' band,
8 below both, 0 above; median −2.0 %, mean −2.5 %. Gate: 88 sections, 747 tests, green.

**Finish line:** every row is *applied*, *n/a*, or *blocked on hardware* with the reason beside it.
The old wording ("100 % applied") was unreachable while 56 rows wait for a toolchanger.

## The order of work

### 1. The skin deficit (current)

**The number:** solid skin is −18.0 % on the sphere and −19.2 % on bridge30 against the reference
mean, while walls are within 1 % and sparse within 2.4 % on the same rows. It is the largest number
a user can see; the thin/gap class is the other unsettled one (below).

**Why it is first:** it is the largest gap a user can see (a top surface printed thinner than
either reference's), and unlike the remaining rows it has no setting to hide behind.

**Done in this pass: the band was filled across the ring** (`docs/BUGS.md` B-11). The
vertical-shell band is a ring, and it was filled by the layer's rectilinear skin pattern; the chords
lost 9-18 % of the ring. It is now filled along itself. Sphere skin −18.0 → −13.4 %, torus −10.6 →
−6.7 %, panel mean −2.5 → −2.0 %.

**What is left is a rule, not a filler.** Nine sphere layers get no ring where both references lay
one; their slope quantity is 0.88-0.99 of a bead and the layers both references leave *empty* sit at
0.86, so no threshold on it separates them (`BUGS.md` B-7). The reference compares the contours
*after* the perimeters; that construction — an exact polygon comparison, not a cell grid and not a
constant — is the next attempt. bridge30 is a separate row: its skin is a top/bottom surface, and its
top layer and bottom face are each about a third light.

### 2. bridge30's thin legs

The same measurement on a 2 mm leg. Its walls are right; its skin is not. If the skin rule from
step 1 fixes it, this row closes with it; if not, the leg is its own case, because a 2 mm leg has
no room for a full bead of skin inside its walls.

### 3. The thin/gap class

Errors in opposite directions on features narrower than a bead: torus +231 % (19.1 mm³ against
4.5 and 7.0), `taper_wall` −69.5 %, Benchy −16.0 %. The measurement that decides it is the one
B-6 already ran (a strand deposits the slot it fills, but the references lap it onto the wall by
1.22–1.42× the nominal width). That lapping is the open owner decision in `STATUS.md`; until it is
answered, no constant can move this class.

### 4. The five ledger rows that are real work

Cheapest first. Each changes a one-extruder print, and each has a measurement in
`SETTINGS-GAPS.md`:

| row | what it costs |
|---|---|
| `fill_pattern` (lightning) | a spanning tree grown down from the top surface, worth a week on its own; every other pattern is drawn |
| `support_material_style` (snug) | a boundary-following variant of the grid body; organic is a second tree generator |
| `avoid_crossing_perimeters` | the router handles one layer's loops; routing outside the part and whole-layer ordering are the missing pieces |
| `max_volumetric_extrusion_rate_slope_positive` / `_negative` | solved per bead path today; upstream splits the move at a width boundary |

The 56 multi-material rows are **not** in this list. They become work when a toolchanger exists.

### 5. Breadth, not mechanism

Three things that do not change a single-extruder print but make the engine easier to stand behind:

- **More per-object keys.** 52 reach an object today; regions and height ranges work. The
  application's per-object panel offers more, and the gap is measured by its own capability gate,
  not here.
- **The tiled distance field.** A 200 mm plate at 0.05 mm is refused by `MAX_FIELD_CELLS` (~450 MB)
  rather than run. No output changes; a large plate at fine resolution becomes possible.
- **A gated differential corpus through libslic3r's own API.** The oracle runs at fixture level
  today. This is the swap's actual pass/fail and the last item of `ENGINE-PARITY.md`.

### 6. Swap behind a flag, in the application, not here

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
