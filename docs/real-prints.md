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

**Open question on the tiny gap.** Needs three words to be useful: is it a short
spot or a vertical line, how far from a corner, and is it between two wall lines
or a missing patch of wall. A vertical line is a geometry or width question; a
short spot is usually a retraction or a wet-filament artefact.

The +0.13 / +0.08 / +0.05 on X, Y and Z are all in the same direction and inside
the tolerance. The profile sets no XY size compensation and no elephant-foot
compensation, so this is the printer and the filament (PLA swell at 0.95 flow),
not the slicer: the outer dimension is where the outer wall is placed, and that
is the same code the vase printed at 0.40 with.

### Part 3 — bridge30

```
strands unbroken:  HWF ___   Orca ___
sag:               HWF ___   Orca ___   (none / slight / a lot)
loose strand:      HWF ___   Orca ___
verdict:     <one line>
```
