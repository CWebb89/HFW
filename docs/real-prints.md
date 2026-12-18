# Real prints

**Evidence, not instructions.** Records below retain the original observations
and decisions at the time of each run. The matched pairs are complete. No old
file is cleared for reuse. [Current status](STATUS.md) · [Test protocol](PRINT-TESTS.md)

What was printed, measured and found. One block per part; the blanks are in
`PRINT-TESTS.md`. A verdict needs a measurement beside it — "looks fine" is not one.

## 2026-12-09 — first print test, engine `d2e141a`

Filament: PLA, 215 °C nozzle, 60 °C bed, Voron 2.4 350 (Klipper).

### Part 1 — vase cube (1 wall, spiral) — **done, printed 2026-12-09**

```
HFW wall:    0.40 mm on all four walls, measured with calipers at the top rim
zits on one corner:   no
holes or thin spots:  no
outside:              "the cube looks very good"
Orca:                 not printed — 0.40 mm is the nominal width, so there is
                      nothing for the reference to beat on this part
verdict:  the wall prints at its nominal width. The 89.3 % rounded-section
          model in the writer is not producing thin walls, and the spiral-vase
          per-layer retraction did not show as a surface defect. The wall
          question that opened this audit is closed by measurement.
```

Read this first if you only read one block: it is the engine's first physical
print, and the one open question about wall flow was the reason to print it.

### Part 2 — 3-wall cube — **done, printed 2026-12-09**

```
X: 20.13      Y: 20.08      Z: 20.05      (nominal 20.0; see PRINT-TESTS.md)
top surface:    good, no gaps between the lines
one tiny gap:   on the X side (see the open question below)
seam:           one corner, visible and just feelable
light through:  none at all
Orca:           not printed yet
verdict:  X missed the sheet's ±0.10 mm tolerance. Y and Z passed.
          No light through the walls; one small gap and a visible seam.
```

The gap is near the last skin line on the X side. Neither its cause nor the
dimensional offset was isolated by a matched reference print.

### Part 3 — bridge30 — **done, printed 2026-12-09**

```
strands unbroken:  yes, straight
sag:               none to see
loose strand:      one or two, not really loose
pillar walls:      a bit rough, on the wall leading up to the bridge
seam:              the back-right corner looks a bit bad — "not horrible but
                   can be better"
Orca:              not printed
verdict:  the bridge class passes: straight, unbroken strands with no sag, which
          is what both references are judged on. The observations that are left
          are surface finish on the pillars and one corner seam, and they are the
          class the Benchy is being printed to judge at scale.
```

### Part 4 — 3DBenchy — **printed 2026-12-09, defects found**

```
file:       ~/print-test/benchy-hfw.gcode (re-sliced after DECISION-37, then
            again after DECISION-38 and the crossing-counter fix; the first file is
            kept as ~/print-test/benchy-hfw-9b504ea.gcode)
            240 layers, 4 054 mm of filament, 12.09 g, 46.9 minutes
verifier:   PASS (240 layers); 933 travels cross a printed perimeter, down from
            1 196 before the fill rows were joined and 1 263 before islands
printed:    Klipper ran the previous file in 3 290 s (54.8 min) and used 4 065 mm
            of filament against the 4 055 the estimate said, so the machine
            deposited what the file asked for
look at:    seam down the hull, the hull line, the chimney, the overhang
            underside, stringing between the cabin and the bow
```

The verifier reports **931 travels that cross a printed perimeter** on this model:
1 263 before islands were ordered (DECISION-36) and 1 196 before the fill rows were
joined (DECISION-37); the vertical shell band (DECISION-38) added two, and the
eleven millimetres of filament it added are its rings. The counter itself had been
counting wipes and re-departures (BUGS.md, "The crossing count counted wipes"); wipe is off
in this profile, so the number moved by the two routing decisions that fix touches.

The same model at `~/print-test/pla215-dry.cfg` (retract 0.8 / 0.6 mm, wipe 2 mm) is
`~/print-test/benchy-hfw-dry.gcode`: the same 4 054 mm of filament, 2 500 retractions
against 2 001, 48.4 minutes. Look for scars or hairs where the nozzle crossed a wall, a
hair field on the deck and in the arch, and the seam on the stern.

## 2026-12-14 — second Benchy, width model — engine `cab7f1f`

Filament: PLA, 215 °C nozzle, 60 °C bed, Voron 2.4 350 (Klipper).
Profile: `~/print-test/pla215.cfg` (flow 0.95, retract 0.5, min travel 1.5, no wipe — the
dry profile was not used for this print).

```
file:       ~/print-test/benchy-width.gcode
            240 layers, 4 160.8 mm of filament (12.41 g), 46.7 minutes
verifier:   PASS (240 layers)
looked at:  deck, seam down the hull, both Y sides, the cabin, the chimney
```

Owner's report:

- **walls, bridges and the small stack on top:** good.
- **deck top layer:** gaps in the solid rows, and the row ends did not meet the walls
  cleanly.
- **seam:** still too visible; the **+Y back side** of the hull looks bad while the
  **−Y front side** looks much better. The aligned seam was never pinned to a vertical
  line: the hull cross-section put it on the +Y side, and the nearest vertex to the
  object anchor slid from x 174.6 to 175.6 over layers 10–60, then jumped farther as
  the hull narrowed.
- **hairs/stringing:** visible around the cabin and chimney.
- **deck:** row spacing and wall overlap are candidates, not proven causes.

## 2026-12-14 — benchy-width2 printed worse

The owner reported a rough deck, a visible seam line and a much worse +Y side.
Three variables changed together: dry profile (including wipe and more retraction),
skin spacing and flow (DECISION-41), and seam pinning (DECISION-42). The result
does not tell us which change helped or hurt. The pin was withdrawn. The skin
change remains in the engine but has not been validated in isolation.

**Do not reprint these files.** Both jobs, the profile-only comparison and the
proposed next file start paths before restoring retracted filament. The old
verifier passed them. This is a confirmed command-order defect, not proof of
how much of the observed surface damage it caused.

Count first positive XY extrusion moves after a retract and before a standalone
restart, including the final path if no restart follows. This check is specific
to these relative-E, linear HFW files, not a general G-code parser:

```sh
awk '/^G1 E-/{r=1;next} /^G1 E[0-9]/{r=0} /^G1 X.* E[0-9]/ && r {n++;r=0} ENDFILE{print FILENAME,n+0;n=0;r=0}' benchy-*.gcode
```

| Archived file | Incorrect starts |
|---|---:|
| benchy-width.gcode | 1464 |
| benchy-width2.gcode | 2025 |
| benchy-profile-only.gcode | 2088 |
| benchy-next.gcode | 1471 |

Inspect the deck with `sed -n '30583,30590p' benchy-width2.gcode`: retract
0.8 mm, wipe, travel, print a line advancing 0.16355 mm, then restore 0.8 mm.
Use newly generated files only, after the software checks in `ROADMAP.md`.

### Phase 1 — software only, not a print

The rebuilt verifier rejected the width, width2, profile-only, revert and next
files for late restarts. Both new profiles produced zero late starts by the awk
check above, and the single- and multi-thread files matched byte for byte per
profile. These are new slices of the current geometry, not recreations of the
withdrawn seam experiment.

Reproduce from the repo with `model` set to the Benchy STL and `jobs` to the
directory containing the saved profiles and files. Use a fresh output directory:

```fish
set bin target/release/hfw-cli
set out (mktemp -d)
for profile in pla215 pla215-dry
    set files width revert next
    if test "$profile" = pla215-dry
        set files width2 profile-only
    end
    for file in $files
        $bin --check-gcode "$jobs/benchy-$file.gcode" --profile "$jobs/$profile.cfg"
    end
    for t in 1 4
        env HFW_THREADS=$t $bin "$model" --profile "$jobs/$profile.cfg" --walls 3 \
            --out-dir "$out/$profile-$t" --gcode "$out/benchy-$profile-$t.gcode"
    end
    cmp "$out/benchy-$profile-1.gcode" "$out/benchy-$profile-4.gcode"
end
```

The independent awk check used the output directory. The subsequent physical
comparison used coupons with wipe off, not another full Benchy.

### Phase 2 — preparation only, no physical verdict

`fish scripts/test-hfw.fish` ended `ALL HFW ENGINE CHECKS PASSED.`
Then `fish scripts/prepare-coupons.fish` used HFW `a8d314b` **plus the
uncommitted Phase 1 changes** and OrcaSlicer 2.5.3. Keep the run's
`evidence/engine.patch`, binary hash, report, exact profiles and `SHA256SUMS`
together. See `PRINT-TESTS.md` for the blind procedure, not the old print list.

Both files in each pair passed `--check-gcode` and the independent coupon
checks, with no deposition before restore. HFW matched byte for byte at
`HFW_THREADS=1` and `4`. Read `evidence/report.txt` from the command above:

| Coupon | HFW restores before deposition | Orca restores before deposition |
|---|---:|---:|
| Restart towers | 180 | 120 |
| Solid top | 16 | 19 |
| Curved seam | 60 | 60 |

The towers cross the open gap 120 times in HFW and 119 in Orca. Those are
not the verifier's *perimeter* crossings. The slicers order walls differently.
Record raw counts first; after unblinding compare missed starts per restore
and hairs per gap crossing, not raw counts alone. The first restore is
included; the final park retract is not a start. A different count is not
itself a late restart.

Crack closing is off on both sides because of the open cylinder finding in
`BUGS.md`. No conclusion yet about production defaults, skin spacing, the
withdrawn pin or real print quality.

### 2026-12-14 — restart towers, blind photo review

> **Correction after scoring — supersedes the through-hole interpretation below.**
> The operator backlit the original HFW marks and the noticeable mark on the
> repeat. No light passed through. Classify them as surface pits, not confirmed
> wall perforations. The repeat mark was in a different place; repeat file
> identity and conditions were not independently established. The original
> blind observations stand. The cause is unknown.

Run `phase2-3j858nrk`, A first. The uploaded file matched the local copy.
`sha256sum target/phase2-3j858nrk/pairs/01-towers/01-towers-A.gcode`:
`1c26a12ddb1941bbfb86e8dd22b635e3bc16df47a2590da16f6495133e348464`.

Voron 2.4 350, configured 0.4 mm nozzle, PLA loaded, bed clear.
Moonraker `get_printer_status` showed normal speed, nozzle and bed at
the 215/60 °C targets during printing, then A complete with heaters off.
The operator reported a good first layer.

**A, blind visual count** from the original photos in `Tower-A/`:
`20261214_183406.jpg` and `20261214_183531.jpg` (opposite sides),
`20261214_183645.jpg` (top with scale). Inspect the facing corners at
full resolution and trace strands across the gap in both side views.
No visible thin or missing starts, no open wall gaps, no confirmed blobs
and no hairs spanning the gap. The right tower in the first photo has a
fine strand down its face and a whisker above the rim. Neither spans the
gap. The operator inspected both towers closely and judged the bright
spot beside the facing corner likely to be reflected light. No raised bead
was confirmed. Glare and shadow limit the view of the inner corners.

**A inspection complete.** No stop condition observed. The operator
approved B under unchanged conditions.

**B, second print.** Full printer readback matched the local copy.
`sha256sum target/phase2-3j858nrk/pairs/01-towers/01-towers-B.gcode`:
`fb75de8e1290734da16cfa3afcf183d442db57bd9f773ca789ebcd5a1b4cbc2b`.

Moonraker `get_printer_status` confirmed B printing at normal speed with
the same temperature targets and full fan at the check. The operator
reported a good first layer. Moonraker then showed B complete with
both heaters off.

**B, blind visual count** from `Tower-B/20261214_185843.jpg` (front),
`20261214_185916.jpg` (reverse) and `20261214_190000.jpg` (top with scale).
No visible thin or missing starts, no confirmed blobs and no hairs spanning
the gap. Loose strands on the left tower and a forked whisker at its rim
do not reach the other tower. The reverse view is soft near the corners.

The front view shows a small dark mark on each wall, away from the corners.
The lower one is on the right, about 2.6 mm up; the left is about 4 mm up.
Estimate from the upright front image at one-third resolution and nominal
tower height, not caliper measurements:
`python3 -c 'print([round(12*(base-mark)/(base-top),1) for base,mark,top in [(638,560,404),(638,587,404)]])'`.
The operator confirmed both marks are tiny pinholes, one on each B
front wall. Both wall passes cross each estimated location without a
restart. Commanded speed and extrusion per distance match the neighbouring
layers for each pass within rounding. This does not establish how much
plastic actually came out or what caused the holes.

**Blind comparison — hold.** The operator found no pinholes in either
A tower under backlighting. B was worse for wall integrity on this run:
one confirmed pinhole per tower versus none on A. Neither job showed
visible thin or missing starts, confirmed blobs or hairs spanning the gap.
The cause and repeatability of the pinholes remain unknown.

**Towers only, revealed after scoring with operator approval.** From the
run directory, `sha256sum -c --quiet SHA256SUMS` passed. Read the assignment
with `awk '/^01-towers-/' evidence/key.txt` and the exposure counts and build
with `awk '/^01-towers |^HEAD |^HFW SHA256 |^OrcaSlicer-/' evidence/report.txt`.

| Job | Slicer | Visible missed or thin starts / restores | Spanning hairs / gap crossings | Confirmed pinholes |
| --- | --- | --- | --- | --- |
| A | OrcaSlicer 2.5.3 | 0 / 120 | 0 / 119 | 0 |
| B | HFW a8d314b plus `evidence/engine.patch` | 0 / 180 | 0 / 120 | 2 |

HFW binary SHA256: `5b0d0150963c610aae156c6a98c0055b03bf6a04cff9986e96b96240d58d8e53`.
Profiles in `evidence/01-towers/`: `hfw.cfg` and `machine.json`, `process.json`,
`filament.json`. HFW matched the visible restart and spanning-hair results
but had worse wall integrity in this run. No repeat or tuning approved.
The flat top and curved seam remain blind and on hold.

### 2026-12-14 — solid top A, blind photo review

Run `phase2-3j858nrk`, A first. The full printer readback matched
`sha256sum target/phase2-3j858nrk/pairs/02-top/02-top-A.gcode`:
`c74fe1e6492a2713cf01f43c6405ba2ac91687531c96b2b4325f85096dad0818`.

Voron 2.4 350, same 0.4 mm nozzle, plate and PLA spool per operator
preflight. Moonraker `get_printer_status` showed A printing at normal speed
with 215/60 °C targets, then complete with both heaters off. The operator
reported good first-layer adhesion and very good top and bottom surfaces.

**A, final blind score.** Full-resolution inspection of the diagonal rows
and all four edges in `Top-A/20261214_210851.jpg`, with the operator's
in-hand check: no visible open rows, no row ends visibly missing the wall
and no raised ridges. No gap was found to measure. The operator confirmed
the marks along the right and lower edges were reflections and the top
felt very smooth. A fine filament strand is visible at the upper left.
The underside in `Top-A/20261214_210949.jpg` shows regular diagonals and
plate texture. Neither view includes a scale.

**A inspection complete.** No stop condition observed. The operator
approved B under the same conditions.

### 2026-12-14 — solid top B and blind comparison

Same run, B second. The full printer readback matched
`sha256sum target/phase2-3j858nrk/pairs/02-top/02-top-B.gcode`:
`93f571d8bb2a62beebba6fa80855706e2588a2da76a7c1a605e65df706d30963`.
Manual preheat was separate from the print. Moonraker `get_printer_status`
confirmed normal speed and 215/60 °C targets during B, then completion
with both heaters off.

**B, blind score.** Inspect the diagonal rows and all four edges in
`Top-B/20261214_213105.jpg` at full resolution. No visibly open rows
across the face, no confirmed row ends missing the wall and no raised
ridges across the rows. No confirmed gap to measure. Reflections limit
the edge view. The operator reported a very smooth top and a very good
first layer (underside: `Top-B/20261214_213145.jpg`).

**Blind comparison: same top finish, corner difference unresolved.**
The operator judged B as good as A but noted a small glob at B's front
left. Rotate A's top photo a quarter turn counterclockwise to align the
plaques. Both show extra filament at the corresponding corner. A has a
fine projecting strand; B has a more compact clump. The photos do not
establish a raised blob on A or a shared cause. Neither pair of photos
includes a scale. Hold on the reported blob; no reveal or further print
without approval.

**Solid top only, revealed with operator approval after both scores.**
The pinned manifest digest matched and `sha256sum -c --quiet SHA256SUMS`
passed in the run directory. `awk '/^02-top-/' evidence/key.txt` identified
**A as HFW and B as OrcaSlicer**. Build and version from
`awk '/^02-top |^HEAD |^HFW SHA256 |^OrcaSlicer-/' evidence/report.txt`:
HFW `a8d314b` plus `evidence/engine.patch`, OrcaSlicer 2.5.3. Profiles in
`evidence/02-top/`: `hfw.cfg`, `machine.json`, `process.json`, `filament.json`.

HFW matched OrcaSlicer's smooth solid top on this pair. The projecting
strand was on HFW and the small glob on OrcaSlicer. The operator judged
OrcaSlicer's corner worse, accepted HFW's finish and chose to proceed
to the blind curved seam without investigating the corner further.

### 2026-12-14 — curved seam A, blind photo review

Run `phase2-3j858nrk`, A first. The full printer readback matched
`sha256sum target/phase2-3j858nrk/pairs/03-seam/03-seam-A.gcode`:
`72b2a0862f3cfd9b11397be4eb8bbc1f7e7b077062f5ec7d2587c546ccaf38f6`.
Moonraker `get_printer_status` showed normal speed and 215/60 °C targets
during A, then completion with both heaters off.

**A, final blind score.** The operator rated the walls very good. The rear
seam (likely +Y) was slightly noticeable to sight and touch but not raised.
The operator confirmed the filament loop was easily removed.

In `Seam-A/`, `20261214_220207.jpg` shows even wall layers,
`20261214_220235.jpg` shows a narrow, nearly vertical line with a loop
above the rim and a strand crossing the wall, and `20261214_220351.jpg`
shows the rim from above. No confirmed pits, blobs or rough patches away
from the seam. Glare and the strand limit the seam view. Lateral spread
was not measured because the photos lack a scale.

**A inspection complete.** No stop condition observed. The operator
approved B under unchanged conditions.

### 2026-12-14 — curved seam B, blind photo review

Same run, B second. Full printer readback matched
`sha256sum target/phase2-3j858nrk/pairs/03-seam/03-seam-B.gcode`:
`5b0ff31c23e27d8e719b7596bdb53d523d3f838af68cf4fe9554210f85c681b4`.
Moonraker `get_printer_status` showed normal speed and 215/60 °C targets
during B, then completion with both heaters off. The operator reported
a good first layer and very good overall finish.

**B, final blind score.** The operator located the seam toward the front
and described it as straight, very slightly raised and barely detectable
by touch. In `Seam-B/20261214_222707.jpg` the seam runs straight from
base to rim, with a fine strand nearby. The operator confirmed the bright
marks near the base, left of the seam, were reflections. The opposite wall in
`20261214_222734.jpg` shows even layers; `20261214_222750.jpg` shows the
rim from above. No confirmed pits, blobs or rough patches. No scale for
measuring lateral spread.

**Final blind comparison.** Both walls looked very good and both seams
looked straight. A had a slight advantage in seam finish by touch: its
rear seam was not raised, while B's seam toward the front was very
slightly raised.

**Curved seam revealed with operator approval after both scores.** In
`target/phase2-3j858nrk/`, the pinned manifest digest matched and
`sha256sum -c --quiet SHA256SUMS` passed. `awk '/^03-seam-/' evidence/key.txt`
identified **A as HFW and B as OrcaSlicer**. Build and version from
`awk '/^03-seam |^HEAD |^HFW SHA256 |^OrcaSlicer-/' evidence/report.txt`:
HFW `a8d314b` plus `evidence/engine.patch`, OrcaSlicer 2.5.3. Profiles in
`evidence/03-seam/`: `hfw.cfg`, `machine.json`, `process.json`, `filament.json`.

HFW had the slightly smoother seam by touch on this pair. Both seams
looked straight; the photos do not establish a difference in lateral spread.

### 2026-12-15 — Phase 2 shortened hull, HFW only

**Operator report.** The shortened hull looked much better than the previous
two full Benchies. The hull was smooth with barely visible layer lines. The
seam was still visible and slightly perceptible by touch, but much less
pronounced. The bow had clean curves and overhangs. The deck was much better
but still imperfect. The operator also reported a good first layer.

**Photo review — `Benchy-test/`.** The side views
(`20261215_101324.jpg`, `20261215_101824.jpg` and `20261215_101910.jpg`)
show even layers across most of the hull and a clean bow curve. The seam
is visible as a narrow, uneven line below the cabin in `101824`. Fine
strings span the cabin posts and run to the rail.

The overhead views (`20261215_101734.jpg` and `20261215_101747.jpg`)
show fairly regular diagonal rows around the rear hatch. The same pattern
looks less even on the floor between the cabin posts, especially left of
centre with the bow pointing down. The dark lines between rows are not
enough to confirm open gaps. The photos do not establish a flow problem.

**Operator follow-up.** The front deck looks best. The cabin floor does
not feel noticeably rougher than the rear deck, despite the difference in
the photos. The operator considers the fine stringing minor. Its cause
is undetermined.

**Verdict.** A better result on the shared features, not a controlled test
of the infill reversals. The model was shortened and other settings and
engine behaviour differed from the earlier prints. The exterior finish
alone cannot establish how the buried infill ends and bridge starts printed.
There was no paired reference print.

**Record.** Run `target/phase2-hull-direction.lZx1vHz7/`. Build and profile:
`evidence/build.txt` (from `git rev-parse HEAD` and `sha256sum`),
`evidence/engine.patch` and `evidence/hfw.cfg`. Full Voron printer readback
matched `sha256sum target/phase2-preview/HFW-hull-27.4-9c5d6239.gcode`:
`9c5d6239e10e716887a49bbe073d6091563f4ea47207c0c6fc1f99945555f400`.
Moonraker `get_printer_status` confirmed normal speed and 215/60 °C
nozzle/bed targets during printing, then completion with both heaters off.
