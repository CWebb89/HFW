# Physical test protocol

**No active print queue.** The original matched coupons were scored and
revealed. The shortened hull was HFW-only. See [observations and follow-up](real-prints.md).
Never resume archived jobs, including old Benchys, or use this sheet as
permission to print. [Development order and prerequisites](ROADMAP.md).

## Before a new comparison

Write down the question, the acceptable result and what would count as
worse **before** creating jobs. Use the intended app export as well as the
engine checks. Record resolved settings, check the preview against the file
and confirm verification on the exact candidate. Require operator approval
for the specific machine and job. Stop on a mismatch or uncertain setup.

| Question | Observe on both parts |
|---|---|
| Do walls meet the top and does the part fit? | Measure outside dimensions and bores against the drawing, test the mating part, inspect the wall edge under grazing light. |
| Does a roof over sparse fill close? | Inspect open rows, ridges and unsupported edges; distinguish visible lines from through-gaps. |
| Are overhangs and bridges usable? | Compare underside, sag, loose ends and curled edges at the same orientation. |
| Are separate islands clean? | Inspect starts, pits, seams and hairs. Backlight suspected holes. |
| Does support work? | Record failures, removal effort, damage, underside finish and fit. |

Hold printer, spool, placement, temperatures, speeds, cooling, pressure advance,
flow, retraction and seam mode constant. Start with wipe off. Label parts blind,
photograph both sides and the top, and record the exact builds and profiles.
Change one variable per comparison. Stop on missing starts, blobs or visible gaps.
The historical observations below do not clear new output.

## Matched coupon method

For an approved **new** batch only. Keep its files, profiles, photos and
manifest together. From the batch directory run `sha256sum -c SHA256SUMS`.
Stop on any mismatch. Do not regenerate one side or mix batches: each run
assigns A and B independently. For towers, each file contains both towers;
A and B identify jobs, not the left and right towers.

**New batch only.** From the repository root, run `fish scripts/test-hfw.fish`.
Only after `ALL HFW ENGINE CHECKS PASSED.`, run `fish scripts/prepare-coupons.fish`.
This creates a new local directory under `target/` without a printer connection.
Check the new manifest as above.

**Preflight.** These are diagnostic jobs for the Voron 2.4 350, not general
printer profiles. Confirm the machine, nozzle, PLA spool, plate, clean primed
nozzle, working `PRINT_START BED=60 EXTRUDER=215` and `PRINT_END` macros,
Klipper pressure advance and print stats support. Check both previews and
confirm the first layer sticks. The verifier cannot check the macros or hardware.
Stop if anything differs; do not tune one file.

The recipe in `scripts/print_coupons.py` and the generated profiles define the
controls. Both use the same centred STL per pair, 0.4 mm nozzle and nominal
line width, 0.20 mm layers, 1.75 mm PLA, 215/60 °C, flow 0.95, pressure advance
0.045, 0.5 mm retract and restore at 35 mm/s, 1.5 mm travel threshold, 0.2 mm
lift setting, aligned seams, inner walls first. No wipe, skirt, brim or automatic
slowdown. Print at 25 mm/s, travel at 200 mm/s, acceleration 5000 mm/s², fan
off for the first two layers then full. These are not the Benchy settings.
Crack closing is disabled on these clean meshes in **both** slicers; see
`BUGS.md` for why the default is not cleared by this test.
The slicer is the only intentional change **within a pair**. Path order, actual
restart count, seam location and row spacing are outputs, not held equal.

**Operator:** use only the current subfolder of `pairs/`. Print A then B as
separate jobs in the same place with identical preparation and overrides. Label
each underside or tray immediately; mark +Y before removal. Keep file headers,
previews and `evidence/` away from the grader. The key is independent per pair.
Photograph +Y, −Y and top with a scale under the same light; add a close-up of
the worst spot. Record both blind scores before revealing **only that pair**.
For towers, run this inside the batch directory after scoring:

```fish
awk '/^01-towers-/' evidence/key.txt
```

Keep the other pairs blind. Use `evidence/report.txt` to interpret counts
after scoring, as described in `real-prints.md`.

| Order | Inspect blind | Record for A and B |
|---|---|---|
| 01-towers | Two open square tubes; look inside and outside the facing corners, then across the gap. | Missing or thin starts, blobs, distinct spanning hairs. Note side and first affected height. |
| 02-top | Solid plaque; use grazing light across the diagonal rows and inspect every edge. | Open rows, longest gap in mm, row ends missing the wall, raised ridges. |
| 03-seam | Open round tube; rotate it to find the actual seam, not just the rear. | Seam side, sideways spread in mm, pits, blobs, roughness away from the seam. |

**Stop** on missing starts, blobs, visible gaps, adhesion loss or scraping.
Do not advance on a worse or inconclusive result. Locate the first suspect move
by height and side in the saved file; if both parts fail, check shared conditions
first. Repeat a questionable pair unchanged before changing one factor. A clean
pair clears only that coupon, not the next job or a cause of the Benchy defects.
Record any repeat separately. A result is not permission to start another job.

Copy to `real-prints.md` after each trial:

```
date / pair / run ID / file hashes / print order:
printer / nozzle / plate / spool / overrides / conditions:
A counts and measurements / first defect side and height / photos:
B counts and measurements / first defect side and height / photos:
after scoring: key / HFW build and patch / Orca version / profiles:
verdict: better, same, worse or inconclusive / stop or next check:
```

---

## Historical tests — not a print queue

### Part 1 — vase cube: how wide is the wall?

File: `cube-vase-hfw.gcode` (1 wall, spiral vase, 2-layer base). 8 minutes.

Measure the wall with calipers at mid-height, four sides:

| | HFW (d2e141a) | Orca (___) |
| --- | --- | --- |
| north wall | 0.40 | |
| east wall | 0.40 | |
| south wall | 0.40 | |
| west wall | 0.40 | |
| **average** | 0.40 | |

Then look at it:

- Is there a line of small zits up one corner?  HFW: no.  Orca: ___
- Any hole or thin spot in the wall?  HFW: no.  Orca: ___

**What it means.** Both should be 0.40 ± 0.03 mm. If HFW's wall is more than 0.03 mm
thinner than Orca's, the engine is printing thin walls and that is the next thing to fix.

---

### Part 2 — cube, 3 walls: size, top surface, seam

File: `cube-hfw.gcode` (3 walls, 15 % infill). 16 minutes.

| measurement | HFW (d2e141a) | Orca | should be |
| --- | --- | --- | --- |
| X (mm) | 20.13 | | 20.0 ± 0.10 |
| Y (mm) | 20.08 | | 20.0 ± 0.10 |
| Z (mm) | 20.05 | | 20.0 ± 0.15 |

Then look at the top and the side:

- **Top surface:** HFW good, one tiny gap on the X side; Orca ___.
- **Seam:** HFW one corner, visible and just feelable; Orca ___.
- **Side walls:** hold it up to a light — light through the walls? HFW no; Orca ___.

Check restart locations before attributing gaps or scars to geometry or settings.

---

### Part 3 — bridge30: the underside

File: `bridge30-hfw.gcode` (3 walls, 15 % infill). 16 minutes.

Look at the underside of the long bridge:

- Strands straight and unbroken, or broken?  HFW: straight, unbroken.  Orca: ______
- Do they sag, and how much? Measure the gap between the underside and a straight edge,
  or just say: none / slight / a lot.  HFW: none.  Orca: ______
- Any loose strand hanging?  HFW: one or two, not really loose.  Orca: ______

**What it means.** Broken or loose strands are a bridge cooling/speed problem, and it is
the one class where the two references print differently from each other.

---

### Historical settings — not a current profile

Use the same settings on both sides. The historical reference sheet below
is not a match for the archived Benchy profile: that profile used rectilinear
fill, an aligned seam and skirts. Check the resolved values in both files.

- layer 0.20 mm, **3 wall loops**, top 5 / bottom 4, **sparse 15 %, grid**
- every line width **0.4 mm**
- **extrusion multiplier 0.95** (matches HFW's `flow = 0.95`)
- PLA **215 °C nozzle / 60 °C bed**
- seam nearest, skirt 0, no brim
- only for the vase: spiral vase on, 1 wall loop, 0 top layers, 2 bottom layers, 0 % infill

---

### Part 4 — 3DBenchy: seam, deck and hairs

Files: `benchy-hfw.gcode` (2026-12-09), `benchy-width.gcode`
(2026-12-14, engine `cab7f1f`). The 2026-12-14 print used `pla215.cfg`, not the dry
profile.

| observation | 2026-12-09 | 2026-12-14 |
| --- | --- | --- |
| walls | good | good |
| bridges | — | good |
| chimney/small stack | — | good |
| deck top layer | — | **gaps** (cause not isolated) |
| seam / +Y back side | seam not aligned | seam visible; +Y side rough, −Y side much better |
| hairs/stringing | hair field | still visible (old retract settings) |

The subsequent `benchy-width2.gcode` print was worse. The seam pin was withdrawn.
Both files have late restarts (see `real-prints.md`). Compare new output against
the reference before drawing conclusions about spacing, seam placement or hairs.

---

### Writing the result down

Copy this into `docs/real-prints.md`, one block per part:

```
part:      vase cube | 3-wall cube | bridge30
engine:    HFW <commit>   vs   OrcaSlicer <version>
filament:  PLA, 215 C, <brand>
measured:  <the blanks above, filled>
verdict:   <what it means, one line>
```

Blank lines are honest. A part that printed badly and was not measured is worth less than
half a page that says what was measured and what was not.
