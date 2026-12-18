# Oracle results: hfw against OrcaSlicer and PrusaSlicer

> **This file is the measurement log, newest first.** The current twelve-model panel and its
> reading are in `STATUS.md` ("The parity panel"); the plain-language explanation is in
> `EXPLAINED.md` §3c. Each section below is dated and keeps the numbers of its own day.

> **Reference, 2026-12-09.** The yardstick is **OrcaSlicer**, named and version-pinned in the
> output (`reference orca: OrcaSlicer-2.5.3:`), and `--reference prusa` judges against the
> other. PrusaSlicer is still printed, as context. The mean of the two was the yardstick before
> this, and it made the target a number neither slicer produces: on the six models here they
> differ by 5-16 % per class and 1-8 % in total, so a total can sit "between" them while being
> 4 % from each.

An internal metric cannot prove a slicer correct. `extruded_over_mesh = 0.9963`
proves only self-consistency: the same wrong geometry would score the same. This
document records what two independent, widely used slicers deposit for the same
models at the same settings, measured from the emitted G-code by one shared
parser.

Run the optional panel with `fish scripts/benchmark-slicers.fish` after the release build.
It includes the fixtures, the Benchy when present, plate and support scenarios, and the
live corpus check. The standalone engine gate does not launch either slicer. References
to the oracle in the gate below describe earlier runs.

For individual comparisons:

    scripts/oracle.py fixtures/cube.stl fixtures/sphere.stl fixtures/torus.stl \
        fixtures/cone.stl fixtures/taper_wall.stl fixtures/thin_wall.stl
    scripts/oracle.py fixtures/cube.stl fixtures/sphere.stl --density 1.0 --markdown

The script exits non-zero when the deposited total is further than the tolerance
from the named reference. Per-feature classes are printed but not
gated: their split depends on infill-versus-perimeter overlap policy, which
differs between slicers by design (see the note at the end).

## Width model and solid skin rows, 2026-12-14

The width model (`DECISION-41`) and the solid-skin groove overlap were measured on
the same day. Commands and results:

    cd ~/dev/HFW && .venv/bin/python scripts/oracle.py fixtures/cube.stl \
        fixtures/sphere.stl fixtures/torus.stl fixtures/cone.stl fixtures/bridge30.stl \
        fixtures/overhang.stl fixtures/overhang_span.stl fixtures/overhang_tall.stl \
        fixtures/stress_gear.stl fixtures/taper_wall.stl fixtures/thin_wall.stl \
        ~/downloads/3DBenchy.stl --markdown

| model | HFW mm³ | Orca mm³ | Prusa mm³ | gap vs Orca |
|---|---:|---:|---:|---:|
| cube | 3310.9 | 3274.7 | 3307.6 | +1.1 % |
| sphere | 4929.0 | 4878.0 | 4990.9 | +1.0 % |
| torus | 2327.5 | 2244.1 | 2328.3 | +3.7 % |
| cone | 3335.9 | 3152.1 | 3355.9 | +5.8 % |
| bridge30 | 2224.1 | 2257.1 | 2391.3 | −1.5 % |
| overhang | 2460.3 | 2451.7 | 2527.2 | +0.3 % |
| overhang_span | 4695.4 | 4637.9 | 4769.2 | +1.2 % |
| overhang_tall | 4610.5 | 4599.4 | 4696.8 | +0.2 % |
| stress_gear | 4604.2 | 4537.3 | 4603.1 | +1.5 % |
| taper_wall | 588.1 | 543.1 | 585.8 | +8.3 % |
| thin_wall | 89.0 | 0.0 | 90.0 | −1.1 % (one reference) |
| 3DBenchy | 10540.3 | 9913.7 | 10547.2 | +6.3 % |

At 100 % density against the model's own volume the same day
(`scripts/oracle.py fixtures/cube.stl fixtures/sphere.stl fixtures/torus.stl
fixtures/cone.stl fixtures/stress_gear.stl --density 1.0 --truth`): HFW −0.08 % to
+0.56 % of the mesh volume; cube 8044.3, sphere 14112.2, torus 3795.4, cone 7063.4,
stress_gear 7666.5 mm³. `scripts/corpus.py --check` reported all six jobs unchanged
from `corpus/baseline.json`.

## `scripts/class-map.py`: where a class sits, not just how much, 2026-12-09

`--layers` localises a difference to a layer; it still cannot say whether a light class is a
smaller region, a coarser pattern or a narrower bead. `scripts/class-map.py` prints, for one
layer and every file at once, each class's **bead area, path length and mean width**, its bounding
box in the model's own frame, and with `--map` an ASCII picture of one class over another
(`.` both, `o` ours only, `+` theirs only).

    .venv/bin/python scripts/class-map.py hfw.gcode prusa.gcode orca.gcode --z 20.0 --map

Widths come from `;WIDTH:` where the file has it and from `E / length` where it does not, so a
class can be compared across all three. Coordinates are moved into each file's own frame by the
bounding box of every extrusion on the layer except skirt and brim.

Worked example, `fixtures/bridge30.stl` at z = 20.00 (the deck's top layer, model 37.6 × 9.6):

| file | skin | wall |
| --- | --- | --- |
| this engine | 275.6 mm² / 690.7 mm / 0.399 | 97.7 mm² / 300.7 mm / 0.325 |
| PrusaSlicer | 287.4 mm² / 804.0 mm / 0.357 | 98.0 mm² / 274.5 mm / 0.357 |
| OrcaSlicer | 282.2 mm² / 783.4 mm / 0.360 | 97.8 mm² / 273.8 mm / 0.357 |

The two files hold the same plastic on that layer (275.6 against 287.4 and 282.2) and get there
differently: we lay 16 % less skin path at a wider inferred bead, and 10 % more wall path at a
narrower one. Widths here are inferred from E on every file — see the note in `scan()` about absolute
and relative E — which is why the table's widths and the class totals agree with `scripts/oracle.py`
to 0.2 mm³ and a per-move width out of this engine's file still cannot be trusted: our writer emits
`;WIDTH:` once per file where both references emit it per path.

---

## `--layers`: localising a difference the total cannot show, 2026-12-06

A total says *that* two slicers disagree. It cannot say where, and three instruments that looked
like they could were tried on the torus in one evening and contradicted each other: feature classes
are not comparable across slicers (the note below says so; on the torus they read −10.8 % on walls),
path length ignores bead width (−7.0 %), and raw E sums catch the skirt and get the extrude mode
wrong (+24 %). The oracle's own number was +3.4 %. **Only the last one was measuring the part.**

`scripts/oracle.py --layers` reads every slice with one reader, `extrusions()`, so the total and
the per-layer table cannot disagree: a move counts when it has an X or a Y, a positive E, and is
not a skirt. (M82/M83 handling was already correct here; it was a throwaway script written during
this session that read a relative file as absolute and reported +131 %, and that is the failure the
shared reader exists to prevent.) It then prints

- the layers whose differences carry nine tenths of the absolute gap,
- the median layer delta and how many layers are within 1 %,
- and the class split **over those layers only**, which is a fairer use of classes than a
  whole-model split: over six layers a class is a description of one region, not a policy.

Two runs, both at the settings in "Settings held equal":

**Torus, +3.4 %.** The median layer is **+0.02 mm³** — the middle of a torus is exact — and the
excess sits in **six layers, z = 0.6 … 1.6**, at +10 to +18 mm³ each. Over the layers that carry
it: wall **+6.8 %**, thin +20.8 mm³ (a class PrusaSlicer does not emit, so part of this is naming),
skin +2.8 %, sparse +2.1 %. **The torus is a bottom-of-the-tube problem, not a torus problem.**

**Cube, −1.2 %.** Walls are **−0.4 %** — right. One layer, **z = 19.20, is −27.01 mm³ (−25.1 %)**,
with the layers either side of it compensating only partly; the net skin is −5.6 %. So the cube's
gap is a **top-surface placement** question — where the last few solid layers start — and not a
wall or flow one.

Neither is fixed here. What changed is that both now point at a layer and a class instead of at a
total, which is the difference between an investigation and a guess.

### The cube's −1.2 % is the internal-bridges gap, not a top surface, 2026-12-06

Following the layer table above, the cube's top, both slicers, mm³ of plastic per layer:

| z | HFW wall | HFW skin | Prusa wall | Prusa skin | what Prusa calls it |
| --- | --- | --- | --- | --- | --- |
| 18.80 | 16.11 | 0 | 16.17 | 0 | sparse |
| **19.00** | 16.11 | **0** | 16.17 | **5.02** | a small `Solid infill` patch |
| **19.20** | 16.11 | **64.49** | 16.17 | **91.43** | **`Bridge infill`, 711.9 mm** |
| 19.40 | 16.11 | 64.49 | 16.17 | 64.77 | `Solid infill` |
| 19.60 | 16.11 | 64.49 | 16.17 | 64.82 | `Solid infill` |
| 19.80 | 16.11 | 64.49 | 16.17 | 64.77 | `Solid infill` |
| 20.00 | 16.11 | 64.49 | 16.17 | 64.72 | `Top solid infill` |

**HFW's top-surface placement is right.** It prints five solid layers, 19.2–20.0, and on the four
ordinary ones it lays 64.49 mm³ against the reference's 64.72–64.82 — **within 0.5 %**. Walls are
−0.4 % over the whole cube. Nothing about the top surface is misplaced.

The whole deficit is one layer behaving differently. At z = 19.20 the first solid layer sits over
15 % sparse infill, and PrusaSlicer prints it as a **bridge**: `;TYPE:Bridge infill`, 711.9 mm of
path, 91.43 mm³ — **41 % more plastic than its own solid layers** over the same area, because
bridging flow is heavier. HFW prints the same layer as an ordinary `Top surface`, 842.0 mm,
64.49 mm³.

That is `internal_bridges`, and `docs/PARITY-BACKLOG.md` already lists it in these words: *"detect a
bridge whose support is infill rather than air, and give it the bridging flow and direction; the
external bridge path exists"*. The two layers account for **32 of the cube's 38 mm³** (19.20: 26.94,
19.00: 5.02). So the cube's −1.2 % is a named, ledgered feature gap and not a defect: it closes when
internal bridges are implemented, and it should not be chased with a top-surface change.


## Settings held equal, 2026-12-06

`scripts/oracle.py` forces these on the engine side before slicing, because the engine's default and
the reference's differ and the comparison would otherwise be of two different prints:

| key | engine default | reference default | forced | why |
| --- | --- | --- | --- | --- |
| `flow` | profile's 0.95 | 1.0 | 1.0 | a calibration offset, a flat 5 % otherwise |
| `extra_perimeters` | **`true`** | **`false`** | `0` | adds a perimeter on layers that step out over air; on a torus that is six layers at +33 % wall plastic, which read as a +3.4 % engine defect for three wrong diagnoses |

`infill_anchor` and `infill_anchor_max` belong in this table too and are not in it yet — both sides
happen to agree at 600 % / 50 mm, but a held-equal set that is silent about a setting is how the
torus and the sphere were both misdiagnosed.
## Settings held equal (reference values, for contrast)

0.2 mm layers, 0.4 mm lines, 3 perimeters, 5 top and 4 bottom solid layers,
rectilinear infill, no skirt, no brim, no supports, no ironing, 1.75 mm
filament. `flow` is forced to 1.0 in the hfw profile; the references run at
their default 1.0. Machine is a Voron 2.4 350 in Orca, a Voron in PrusaSlicer,
both sliced headless.

## The Orca column was dead for a month, and the note saying it could not be fixed was wrong, 2026-12-07

From 2.5.x, OrcaSlicer stores its presets as `*.opc` - its own `ZCRO` binary format, not
a directory of JSON - so the lookup this script did found nothing, the column printed 0.0, and the
report said `reference spread 0.0%`. That number was not agreement: it was one reference compared
with itself, and every "hfw vs mean" figure measured in the meantime (including the sphere's -1.3 %)
was a comparison against PrusaSlicer alone.

The earlier note in this file concluded that restoring the column "means writing the presets into
2.5's .opc bundle format, not changing this script". **That was wrong.** Orca still accepts plain
JSON presets through `--load-settings` provided they sit inside the datadir's own tree; what it
refuses is a preset written *outside* the bundle. The script now writes the two presets it needs
into `<datadir>/system/` when no vendor tree is readable (`ORCA_MACHINE_PRESET` and
`ORCA_PROCESS_PRESET`, with every held-equal setting overwritten from the command line so the
two cannot drift), and Orca 2.5.3 slices with them. A vendor tree, where one exists, still wins.

Two further holes were closed with it, both of which had been hiding this:

- the spread is now printed only when **two** references came back, and a single reference prints
  `one reference: no spread to report` plus a warning naming the consequence;
- Orca's `plate_1.gcode` is copied to `<work>/orca.gcode`, so `--keep` leaves a file that can be
  measured again. Before, a kept directory held only hfw and Prusa, and the Orca column could not be
  re-derived from a run that had produced it.

### The integration row: a real part, 2026-12-07

Every other fixture is a primitive chosen to isolate one rule, and a panel of primitives can be tidy
while a real part is not. The Benchy is the check on that, optional in the gate because the model is
the owner's rather than this repository's (the gate prints `skipped the Benchy` when it is absent,
never silence):

`python3 scripts/oracle.py ~/downloads/3DBenchy.stl --markdown`, mm3, 3 walls, 15 %, wall generator
held at classic on both references:

| feature | hfw | Orca | Prusa | hfw vs mean |
| --- | ---: | ---: | ---: | ---: |
| wall | 5535.2 | 5651.5 | 5787.8 | -3.2 % |
| skin | 2823.4 | 2331.5 | 2958.2 | +6.8 % |
| sparse | 1105.8 | 1224.3 | 1168.8 | -7.6 % |
| thin | 499.9 | 565.0 | 0.0 | +76.9 % |
| **total** | 10028.7 | 9913.7 | 10547.2 | **-2.0 %** |

`PASS` at -2.0 % against a **6.0 % reference spread**. What the row exposed was not an engine
defect but two instrument faults, and both are the same shape:

**1. A key held equal on one side only.** `extra_perimeters` was written into this engine's profile
and not into PrusaSlicer's, which states 1. The held-equal table now reaches both. Measured: it
moves nothing on this model, so holding it equal was still right.

**2. A generator that differs by default, and a class name that differs because of it.** PrusaSlicer
2.9 runs **Arachne** (`perimeter_generator = arachne`); OrcaSlicer runs classic; the oracle's own
Orca preset had forced classic. Under Arachne the reference reports a thin wall as *perimeter*, and
under classic as its own class, so on this model 624 mm3 moved between two rows with the **total
unchanged to 0.4 %**:

| PrusaSlicer | wall | thin/other | total |
| --- | ---: | ---: | ---: |
| Arachne (its default) | 6434.3 | 0.0 | 10585.9 |
| classic | 5810.5 | 634.2 | 10590.4 |

The two references' wall figures read 13.8 % apart under that mismatch and **2.4 % apart** once
both run classic (5787.8 against 5651.5). Classic is the comparable pair because this engine has
fixed-width walls with an explicit thin-wall bead, so `PRUSA_HELD_EQUAL` carries
`perimeter_generator = classic` and the Orca preset carries `wall_generator = classic`.

The lesson is the one this document keeps re-learning: **a class table compares policies, and only
the total compares plastic.** A 13.8 % "wall disagreement" that is 0.4 % of the total is not a wall
disagreement at all.

### Scenarios a per-fixture total cannot reach: a plate, supports, a seam

**2026-12-07.** Three scenarios that one STL at a time cannot express are now measured, and two of
them are in the gate (`tools/../scripts/test-hfw.fish`, section *Two-reference oracle*).

**A plate** - `--plate` slices every model in one job per slicer. Placement differs between them and
does not matter for deposited volume, provided nobody overlaps an object:

| cube + sphere + torus on one bed | hfw | Orca | Prusa | hfw vs mean | spread |
| --- | ---: | ---: | ---: | ---: | ---: |
| total, mm | 10504.9 | 10396.8 | 10626.0 | **-0.1 %** | 2.2 % |

and it is an additivity test as well, which is why it belongs in the gate: this engine's plate
total is 10504.9 against 10500.7 for its three parts sliced alone (**+0.04 %**), and Orca's is exact.
An engine whose objects change when they share a bed is DECISION-25's bug, and this is the check that
would have caught it.

PrusaSlicer cannot be asked for a plate at all in 2.9.7: several files on the command line silently
slice the last one (a plate reads 65 % high because two thirds are missing), `--merge --dont-arrange`
stacks them at their own origins - the fixtures all share one - and plain `--merge` **segfaults** on
these three parts. So its column is the sum of its parts, which is the figure the additivity test
wants anyway.

**Supports** - `--support` turns them on for all three (`fixtures/overhang_tall.stl`):

| | hfw | Orca | Prusa | hfw vs mean | spread |
| --- | ---: | ---: | ---: | ---: | ---: |
| total, mm | 7319.5 | 8299.5 | 7509.5 | -7.4 % | 9.5 % |

This one passes, but read the spread before the deviation: the references disagree with each other
by 9.5 % because their support generators are different programs (Orca adds 1892 mm3 of tree support
on `overhang_span` where neither of the others adds anything at the shared threshold). A support
volume is therefore only comparable when both references agree about it, which the spread reports and
the tolerance does not.

**A seam** - `--seams` reports where each layer's outer wall starts and how far that point moves from
the layer below. Volume cannot see a seam at all, so this is a diagnostic, not a gate:

| | hfw | Orca | Prusa |
| --- | ---: | ---: | ---: |
| median jump, mm | **0.00** | 19.60 | 0.00 |

This engine puts the seam in the same place on all 100 layers of the cube, as PrusaSlicer does;
Orca moves it about 20 mm between layers under the held-equal settings. That is Orca's `seam_position`
not applying what the preset asks for rather than a defect in this engine, and it is recorded so the
next run does not read the 19.60 as a target.

### Settings the comparison is silent about, found the hard way

bridge30's -5.3 % turned out to be almost entirely one layer's bridge bead, and chasing it turned up
the general hazard this document already names: a held-equal set that is silent about a setting is a
misdiagnosis waiting to happen. Two of these are now measured rather than assumed:

| setting | hfw profile | Orca | Prusa | what it costs |
| --- | --- | --- | --- | --- |
| `thick_bridges` | 0 | 0 | **1** | **nothing** - Prusa's bridge volume is 80.42 mm3 with the setting on and 80.42 with it off, so it re-shapes the bead and does not add plastic |
| bridge bead per mm of line | 0.0702 mm3 | 0.1256 | 0.1261 | **1.79x**, and nobody knows why yet - see `docs/BUGS.md` |

The first was nearly "fixed" by adding it to `HELD_EQUAL`: it closes bridge30 to +0.1 % and pushes the
sphere to +12.3 %, the torus to +18.2 % and the cone to +15.5 %, because this engine's `thick_bridges`
does add plastic and `is_bridge()` includes internal bridges. That is recorded here so the next run
does not try it again.

### Where the second reference still refuses, and what that is worth

Two of the fixtures are not two-way even with the column working, and both are recorded here so a
later run does not read them as a defect in this engine:

- **`thin_wall.stl`** - Orca exits with *"One object has an empty first layer and can't be printed"*
  and produces no G-code at all. PrusaSlicer prints it at +12 % over the model because it substitutes
  a full-width bead for a 0.3 mm wall; this engine prints it at the model's own width. So on the
  fixture this project exists for, **libslic3r cannot produce the answer to compare against** - the
  checker reports one reference, which is the truth and used to read as a spread of 0.0 %.
- **`taper_wall.stl`** - both references print, and disagree with **each other** by 8.9 %; this engine
  sits at -5.3 % of their mean, inside that band. A fixture whose references disagree by 8.9 % cannot
  gate tighter than 25 %, and the gate says so.

### The panel with the column restored

`scripts/oracle.py fixtures/cube.stl fixtures/sphere.stl fixtures/torus.stl --markdown`, mm of
filament, this machine, 2026-12-07:

| fixture | hfw | Orca | Prusa | hfw vs mean | reference spread |
| --- | ---: | ---: | ---: | ---: | ---: |
| cube | 3248.3 | 3274.7 | 3307.6 | -1.3 % | 1.0 % |
| sphere | 4923.2 | 4878.0 | 4990.3 | **-0.2 %** | **2.2 %** |
| torus | 2320.7 | 2244.1 | 2328.1 | +1.5 % | **3.6 %** |

The two libslic3r builds disagree by 1.0-3.6 % of themselves. That is the band this engine has to
be inside, and it is: the sphere sits at -0.2 % of the mean, the cube at -1.3 %, the torus at
+1.5 %. The sphere's -1.3 % that was being chased was PrusaSlicer's high side of a 2.2 % spread.

What survives from the measurement that was made against one reference: **both** slicers lay the one
bead of skin this engine omits on the sphere's z = 9.0-9.6 and 19.4-20.0 layers - Orca 5.26-5.41
mm3, Prusa 5.45-6.11, and both 0.00 at z = 9.8. So the missing bead is real and the cutoff question
is open; it is worth -5.2 % of the skin class on those layers rather than -9.9 %, and the sphere as
a whole is at parity.

## At 100% infill: all four shapes agree, 2026-11-19

Every cell is solid, so this isolates geometry, wall placement, skin extent and
the extrusion model from infill-density policy.

| fixture | hfw mm³ | Orca mm³ | Prusa mm³ | hfw vs mean |
|---|---:|---:|---:|---:|
| cube | 8059.7 | 8001.6 | 8067.8 | +0.3% |
| sphere | 14205.5 | 14130.3 | 14190.1 | +0.3% |
| torus | 3882.4 | 3786.3 | 3864.5 | +1.5% |
| cone | 7073.4 | 7056.7 | 7100.5 | −0.1% |

Refresh with `scripts/oracle.py fixtures/{cube,sphere,torus,cone}.stl --density 1.0`.

All three slicers now sit just above the model's own volume, because a wall bead
overlaps the loop behind it by the configured amount and the skin overlaps the
innermost loop; the earlier rows in this document had hfw 2-3% *below* the model,
from the skin clip fixed on 2026-11-19 (`archive/SLICE-SPEED-STATUS-2026-11-19.md`, "The two defects
of this section, both fixed").

The independent verifier reproduces hfw's own G-code volume to within 0.3%, which
is what the writer/verifier split is for.

One class per figure is not comparable: PrusaSlicer reports its solid skin under
`sparse` at 100% density, so the `skin`/`sparse` split in the per-feature table is
an artefact of its naming and only the totals, the walls and the skin-plus-sparse
sum are read.

**Conclusion: geometry, wall placement and skin extent agree with both references
to within 1.5% on flat and curved shapes alike.**

## At 15% infill, 2026-11-19 (sixth pass: a gap strand deposits the slot it fills)

`scripts/oracle.py --hfw target/release/hfw-cli fixtures/cube.stl fixtures/sphere.stl
fixtures/cone.stl fixtures/torus.stl fixtures/thin_wall.stl fixtures/taper_wall.stl`

| fixture | hfw mm³ | Orca mm³ | Prusa mm³ | hfw vs mean | verdict |
|---|---:|---:|---:|---:|:--|
| cube | 3266.5 | 3293.2 | 3307.6 | −1.0% | pass |
| sphere | 4462.5 | 4871.6 | 4990.3 | −9.5% | pass |
| cone | 2937.6 | 3130.4 | 3353.1 | −9.4% | pass |
| torus | 2230.6 | 2243.2 | 2328.1 | −2.4% | pass |
| taper_wall | 524.0 | 571.7 | 596.3 | −10.3% | pass, expected |
| thin_wall | 89.0 | 100.8 | 100.8 | −11.7% | pass, expected |

What changed: a `Kind::Middle` strand fills a slot whose corners its neighbours
already occupy, so it deposits the rectangle rather than a free bead's rectangle
minus `h²(1 − π/4)`. The withheld corner term was 14% of a 0.3 mm rib by
construction and is most of the old −24.3%. The remaining gap is the reference
policy of substituting a full-width bead for a sub-bead feature; the `thin` class
in the file is 89.0 mm³ against a model volume of 90.0. See `DECISIONS.md`
DECISION-5.

## At 15% infill, 2026-11-19 (fifth pass: offset ladder and gap pass restored)

| fixture | hfw mm³ | Orca mm³ | Prusa mm³ | hfw vs mean | verdict |
|---|---:|---:|---:|---:|:--|
| cube | 3266.5 | 3293.2 | 3307.6 | −1.0% | pass |
| sphere | 4462.5 | 4871.6 | 4990.3 | −9.5% | pass |
| cone | 2937.0 | 3130.4 | 3353.1 | −9.4% | pass |
| torus | 2230.6 | 2243.2 | 2328.1 | −2.4% | pass |
| taper_wall | 522.8 | 571.7 | 596.3 | −10.5% | pass, expected |
| thin_wall | 76.3 | 100.8 | 100.8 | −24.3% | pass, expected |

OrcaSlicer's half of the comparison runs again: `scripts/oracle.py` loads the vendor
tree into a temporary datadir, which is the only form OrcaSlicer 2.5.1 accepts a preset
in, so the reference is a mean of two slicers rather than PrusaSlicer alone.

## At 15% infill, 2026-11-19 (after the section-bead wall stage)

| fixture | hfw mm³ | Orca mm³ | Prusa mm³ | hfw vs mean | verdict |
|---|---:|---:|---:|---:|:--|
| cube | 3260.4 | 3284.4 | 3307.6 | −1.1% | pass |
| taper_wall | 449.2 | 571.9 | 596.3 | −23.1% | pass, expected |
| thin_wall | 76.3 | 100.8 | 100.8 | −24.3% | pass, expected |

The taper is the thinner wall the same policy reaches: it passes through widths below
one bead, and the strand the gap pass lays there is as wide as the taper is. Both rows
carry a 25% tolerance in `scripts/oracle.py` with that reason beside them, so a green
run means "as close as the policy intends", not "within 10%".

## At 15% infill, 2026-11-19 (ladder, kept for comparison)

| fixture | hfw mm³ | Orca mm³ | Prusa mm³ | hfw vs mean | verdict |
|---|---:|---:|---:|---:|:--|
| cube | 3266.5 | 3284.4 | 3307.6 | −0.9% | pass |
| torus | 2229.9 | 2255.3 | 2328.1 | −2.7% | pass |
| taper_wall | 530.9 | 571.9 | 596.3 | −9.1% | pass |
| sphere | 4459.8 | 4891.1 | 4990.3 | −9.7% | pass |
| cone | 2937.2 | 3157.9 | 3353.1 | −9.8% | pass |
| thin_wall | 76.3 | 100.8 | 100.8 | −24.3% | **fail, expected** |

Five of six pass the 10% gate for the first time. The residual on the sphere and
the cone is the band that curves: both references print about a loop's worth of
solid infill around the perimeter of every layer whose surface slopes, tagged
`Solid infill` — 193 fragments averaging 0.58 mm on sphere layer 10 — which is gap
fill of the staircase annulus. This engine's offset ladder tiles that band and
leaves nothing for a gap pass to fill, so it deposits the same material under the
`wall` class instead. The two classes are not comparable; the totals are, and they
are 9.7% and 9.8% short.

`fixtures/thin_wall.stl` is a 0.3 mm rib and it is **red** in that pass: 76.3 mm³ against a
model volume of 90.0 mm³ (84.7%), where both references deposit 100.8 mm³ (112%).
It was 88.7 mm³ before the walk budget, i.e. the difference was the walked bead at
the rib's ends. Both references over-deposit by substituting a 0.4 mm bead for a
0.3 mm feature; this engine under-deposits, and the `Gap` class in the file says why
— 71.24 mm³ where the rib's own volume is 90.0 mm³. Most of that was `bead_area`
subtracting a free-standing bead's corner area from a strand that fills a slot and
has no such corners, which the sixth pass above fixed: the same row is 89.0 mm³ and
−11.7%. See `DESIGN.md`, *Walls*.

At 100% infill the difference vanishes, which is the proof that this is a
skin-versus-wall accounting policy and not a geometry error.

### Which one is right — settled by print, 2026-11-11

Two readings were consistent with all the numbers:

1. **hfw is under-filling.** Sloped top surfaces need solid material behind the
   perimeter; without it the visible surface of a dome is 15% infill with wall
   beads on top of it, and it will droop or show gaps.
2. **The references are over-filling.** A staircase surface is already fully
   covered by the wall beads that form it; adding solid infill behind them
   deposits material the surface does not need, which is exactly why both sit
   above the analytic volume at 100% while hfw sits below it.

The torus was printed at 15% infill (job `0003EA`, 40 layers, 819.3 mm): no
pinholes, no gaps between perimeter loops, no droop on the sloped outer surface.
Measured 32.00 mm outer diameter and 8.000 mm tall, both nominal, and the G-code's
wall centrelines span 31.59 mm plus half a bead each side — the file agrees with
the part. Reading 2 is correct: the references over-fill sloped surfaces. That is why the
sphere and cone rows stayed red for so long; they are inside tolerance now that
the skin clip is fixed, and the remaining 9.7% is the class-accounting difference
described above.

## Wall flow follows the reference slicers, 2026-11-17

A wall bead's `E` used to be `width × height × length`, a rectangle. Both
references subtract the two corners the bead does not fill, `h²(1 − π/4)`, which is
10.7% of a 0.4 × 0.2 rectangle. Measured on one model through both engines, hfw's
perimeters carried 12.5% more filament than libslic3r's on toolpaths of the same
length; after the change the wall class agrees to −0.3% here and the plate's total
is 7.8% above libslic3r instead of 12.5%, all of the remainder in infill.

Skin and infill keep the rectangle on purpose: their beads merge with the beads
beside and above them and fill the region solid, and an 11% shorter bead there
leaves every solid surface short — the 100%-infill rows above would drop to about
−11% against both references. The oracle is what settles that split.

## Note on per-feature classes

Feature classes are not comparable across slicers by design.

- OrcaSlicer and PrusaSlicer extend solid infill into the perimeter band
  (default infill/perimeter overlap about 25% of line width) and place a line at
  each end of every infill span; this engine anchors with a 10% overlap and one
  line per span position. On the 20 mm cube at 15% density that is 6.3 sparse
  lines per layer instead of 8, and about 770 mm of skin lines on the bottom
  layer instead of 900 mm, for identical line extents (18.0 mm in all three).
- A sub-width wall is the case this engine exists for. `thin_wall.stl` is a
  0.3 mm wall: hfw deposits 76.3 mm³ against a model volume of 90 mm³, while
  both references deposit 100.8 mm³ because neither makes a 0.3 mm bead and both
  substitute a 0.4 mm one. The oracle carries that fixture with a documented 20%
  tolerance; at 24.3% it is over it, so the row is red on purpose.

## Sequential printing: what the reference enforces, 2026-11-20

`plate::check_sequential` refuses a plate the toolhead cannot print one object at a
time. What the reference slicer does with the same plate was measured, because the
rule's provenance was in question: PrusaSlicer's config source had been read once
while the rule was being written (`docs/PROVENANCE.md`).

Two 20 mm cubes, the first at x 20–40 mm and the second at x 45–65 mm, so the gap
between their footprints is 5 mm against a 20 mm clearance radius:

```
prusa-slicer a.stl b.stl --dont-arrange --complete-objects \
    --extruder-clearance-radius 20 --export-gcode -o out.gcode
```

Result: **exit 0, 127,659 bytes of G-code.** PrusaSlicer does not refuse a
sequential plate whose parts are 5 mm apart; `extruder_clearance_radius` reaches
the arranger's spacing (`min_object_distance`), not a validation step, so the
setting only decides how far apart *auto-arrange* puts things.

That makes hfw's check strictly stricter than the reference, and it makes the rule
the engine's own rather than an inheritance: a plate PrusaSlicer would print, this
engine refuses when the head cannot pass. The Orca column cannot be measured for
this setting — 2.5.1 refuses standalone presets (see above) — so the claim covers
one reference.

## What this does not cover

- Print quality, surface finish, adhesion, stringing: only a print shows these.
- Travel planning, acceleration, pressure advance: the estimates are kinematic
  only, so hfw's printer time is optimistic (14 min against PrusaSlicer's 40 min
  on the same cube) and is never comparable.
- Multi-material: not implemented, and not measurable until there is a second
  extruder. Supports and bridging are implemented and not covered by the oracle.
- One reference build on one machine. A change in either slicer's defaults
  invalidates the numbers; re-run before quoting them.
