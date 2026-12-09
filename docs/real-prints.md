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

### Part 2 — 3-wall cube

```
X: HWF ___  Orca ___      Y: HWF ___  Orca ___      Z: HWF ___  Orca ___
top surface:   HWF ___   Orca ___   (smooth / slightly rough / gaps)
seam:          HWF ___   Orca ___   (line / ridge / scar)
light through walls:  HWF ___   Orca ___
verdict:     <one line>
```

### Part 3 — bridge30

```
strands unbroken:  HWF ___   Orca ___
sag:               HWF ___   Orca ___   (none / slight / a lot)
loose strand:      HWF ___   Orca ___
verdict:     <one line>
```
