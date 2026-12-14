# Print test sheet

Three parts. For each one, print it with HFW and with OrcaSlicer, label them A and B
without knowing which is which, then fill the blanks. Calipers and eyes only — no scale
needed.

The files to print are in `~/print-test/`. Slice the Orca half with the settings in
`#print-tests` at the bottom of this page so the only difference is the engine.

---

## Part 1 — vase cube: how wide is the wall?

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

## Part 2 — cube, 3 walls: size, top surface, seam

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

**What it means.** Gaps in the top surface, or light through a side wall, is the
vertical-shell band item. A ridge or scar at the seam is the seam settings.

---

## Part 3 — bridge30: the underside

File: `bridge30-hfw.gcode` (3 walls, 15 % infill). 16 minutes.

Look at the underside of the long bridge:

- Strands straight and unbroken, or broken?  HFW: straight, unbroken.  Orca: ______
- Do they sag, and how much? Measure the gap between the underside and a straight edge,
  or just say: none / slight / a lot.  HFW: none.  Orca: ______
- Any loose strand hanging?  HFW: one or two, not really loose.  Orca: ______

**What it means.** Broken or loose strands are a bridge cooling/speed problem, and it is
the one class where the two references print differently from each other.

---

## Orca settings for the same part

Use your own Voron 2.4 350 preset and change only these:

- layer 0.20 mm, **3 wall loops**, top 5 / bottom 4, **sparse 15 %, grid**
- every line width **0.4 mm**
- **extrusion multiplier 0.95** (matches HFW's `flow = 0.95`)
- PLA **215 °C nozzle / 60 °C bed**
- seam nearest, skirt 0, no brim
- only for the vase: spiral vase on, 1 wall loop, 0 top layers, 2 bottom layers, 0 % infill

---

## Part 4 — 3DBenchy: seam, deck and hairs

Files: `~/print-test/benchy-hfw.gcode` (2026-12-09), `~/print-test/benchy-width.gcode`
(2026-12-14, engine `cab7f1f`). The 2026-12-14 print used `pla215.cfg`, not the dry
profile.

| observation | 2026-12-09 | 2026-12-14 |
| --- | --- | --- |
| walls | good | good |
| bridges | — | good |
| chimney/small stack | — | good |
| deck top layer | — | **gaps** (fixed in source, re-print needed) |
| seam / +Y back side | seam not aligned | seam visible; +Y side rough, −Y side much better |
| hairs/stringing | hair field | still visible (old retract settings) |

The deck gap was caused by solid skin rows being laid touching instead of sharing the
wall's groove overlap, and the zero shell lap from `f45b275` (`DECISION-41`). The seam
is now pinned to the object's vertical line (`DECISION-42`). `~/print-test/benchy-width2.gcode`
(4 172.2 mm, 48.9 min, 2 152 retractions, verified PASS) is sliced with the cleaned dry
profile and was printing at 2026-12-14 18:46 UTC; judge the deck, seam and hairs when it finishes.

---

## Writing the result down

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
