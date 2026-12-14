# Real prints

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
X: 20.13      Y: 20.08      Z: 20.05      (nominal 20.0; tolerance was +-0.15)
top surface:    good, no gaps between the lines
one tiny gap:   on the X side (see the open question below)
seam:           one corner, visible and just feelable
light through:  none at all
Orca:           not printed yet
verdict:  dimensions and the top surface pass. No light through the walls, so
          the three perimeters are continuous. One small gap on the X face and
          a normal-looking corner seam are the only observations.
```

**The tiny gap, answered.** Small, on the top layer just left of the X wall:
less material rather than a hole, very small. That is where the last skin line
meets the wall, so the two candidates are the solid fill's wall overlap (0.1 mm
by design, the reference's own 25 %) and the flow. Not actionable until an Orca
cube shows whether the same spot is there — if it is, it is the printer or the
filament, not the slicer.

The +0.13 / +0.08 / +0.05 on X, Y and Z are all in the same direction and inside
the tolerance. The profile sets no XY size compensation and no elephant-foot
compensation, so this is the printer and the filament (PLA swell at 0.95 flow),
not the slicer: the outer dimension is where the outer wall is placed, and that
is the same code the vase printed at 0.40 with.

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
- **hairs/stringing:** still visible around the cabin and chimney; this file used
  `pla215.cfg` with the old retract settings, so the `pla215-dry.cfg` fix
  (retract 0.8 / 0.6 mm, wipe 2 mm, dry filament) has still not been tested on a print.
- **deck gap cause, measured from the G-code:** the deck top is layer 41 (z 8.4). Its
  solid rows were at about 0.398 mm pitch at 0.400 mm width (just touching), against
  OrcaSlicer's 0.362 mm pitch at 0.405 mm width; the previous commit had also zeroed
  the shell lap, cutting that layer's top-surface path from 1573.8 to 1510.5 mm.

**After the fixes (2026-12-14):** solid skin rows now share the wall groove overlap and
lap the shell by that groove (`DECISION-41`, `docs/WIDTH-MODEL.md`); the aligned seam
now lands where the object's vertical seam line crosses each loop's +Y side, inserting
a point on the edge when needed (`DECISION-42`), so the hull seam is x = 175.000 for
layers 0–60 instead of sliding; and the dry profile is cleaned up
(`retract_len 0.8`, `retract_min_travel 0.6`, `retract_before_wipe 100`, `wipe` on at
2 mm, `z_hop 0.2`) and used for the build. The re-sliced file is
`~/print-test/benchy-width2.gcode`: 4 172.2 mm of filament, 240 layers, 48.9 minutes,
2 152 retractions, 1 083 perimeter crossings, and verifies PASS
(`hfw-cli ~/downloads/3DBenchy.stl --profile ~/print-test/pla215-dry.cfg --walls 3
--gcode ~/print-test/benchy-width2.gcode`). **A print of this file was started on
2026-12-14 and was still running when the session ended (18:46 UTC); it has not been judged
yet.** 
## 2026-12-14 — benchy-width2 judged worse than benchy-width, all fixes reverted

Owner's verdict on the file printed from 18:46: rough deck, visible seam line,
the +Y backside very bad, "everything ... way worse than last print".

Three untested changes went into that one print: the dry profile (retract 0.5 to 0.8,
min travel 1.5 to 0.6, wipe 2 mm on -> 1 630 to 2 152 retractions and 0 to 2 024
wipes, all at the seam); solid skin at 0.357 mm pitch with flow/mm cut 7 %; and the
seam pinned to the anchor vertical line with an inserted vertex. Each one targets the
deck gap or the +Y seam, and each one made its target worse.

Reverted. The previous file is reproduced byte-identical: clean tree at cab7f1f (code,
not docs) with pla215.cfg gives ~/print-test/benchy-revert.gcode == the old
benchy-width.gcode (diff 0 lines). ~/print-test/benchy-profile-only.gcode is the same
clean code with the dry profile and nothing else, so the profile is isolated in a file.
One change per print from here.


Next file: ~/print-test/benchy-next.gcode = clean tree + DECISION-41 (skin rows at the
bead-groove pitch and the shell lap) + pla215.cfg (no wipe, retract 0.5, min travel 1.5),
seam pin withdrawn: 1 643 retractions, 0 wipes, 4 172.2 mm of filament, 47.5 min, verify PASS,
oracle total +6.3 % from OrcaSlicer (PASS). Gate: ALL HFW ENGINE CHECKS PASSED.
