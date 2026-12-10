# Real prints

What was printed, measured and found. One block per part; the blanks are in
`PRINT-TESTS.md`. A verdict needs a measurement beside it — "looks fine" is not one.

## 2026-12-09 — first print test, engine `d2e141a`

Filament: PLA, 215 °C nozzle, 60 °C bed, Voron 2.4 350 (Klipper).

### Part 1 — vase cube (1 wall, spiral) — **done, printed 2026-12-09**

```
HWF wall:    0.40 mm on all four walls, measured with calipers at the top rim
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
