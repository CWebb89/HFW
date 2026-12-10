# The engine, explained

Written for the person who owns the project, not for a compiler. Read this when a number in
`STATUS.md` stops meaning anything. Last measured **2026-12-09**; every number names the command
that produced it.

---

## 1. What a slicer does, in four steps

Every slicer — PrusaSlicer, OrcaSlicer, this one — does the same four things.

```
model.3mf / .stl
      │
      │  ① SLICING      cut the shape with a horizontal plane every 0.2 mm
      ▼                 → each layer becomes a set of closed outlines (contours)
   outlines
      │
      │  ② PLANNING     decide what to draw inside each outline
      ▼                 → walls: beads at increasing depth from the edge,
                                each as wide as its own section allows
                        → skin: solid fill where a surface is exposed
                        → sparse infill: the cheap lattice inside
                        → supports: columns under anything overhanging air
                        → every path carries a width in millimetres
   paths
      │
      │  ③ G-CODE       turn each path into machine moves
      ▼                 → G1 X.. Y.. E.. F..   go here, push this much, this fast
   out.gcode → Klipper → Voron
```

Four numbers make the whole thing work.

| Number | Unit | What it controls |
|---|---|---|
| **Width** | mm | how wide the squashed bead is; 0.4 for a 0.4 mm nozzle |
| **Height** | mm | layer thickness |
| **Extrusion (E)** | mm of filament | `width × height × length` is a volume; volume ÷ filament cross-section (π × 1.75²/4) gives the filament to push |
| **Speed (F)** | mm/min in the file | the config says mm/s; Klipper multiplies by 60 |

That extrusion formula is why an independent verifier is possible: re-read the file, recompute E
from the geometry, and any mistake shows up as a number that does not match.

---

## 2. What is being compared to what

There are three slicers on this machine, and they are used for different things.

| program | what it is | how it is used here |
|---|---|---|
| **HFW** | our engine, `~/dev/HFW` | the thing being built |
| **PrusaSlicer** | a complete slicer built on libslic3r | an **oracle**: run it on the same model and settings, compare the plastic |
| **OrcaSlicer** | another complete slicer built on libslic3r | a second oracle, because one is not enough to say which of two answers is right |

"libslic3r" is the engine inside both of those applications. It is the thing HFW replaces. It is
**never** linked into HFW or into our application — it is only ever run as a separate program to
produce a number to compare against (`docs/ORACLE.md`).

PrusaSlicer and OrcaSlicer do not agree with each other. On the twelve models in the panel their
totals differ by 1–6 %, and on one row by 9 %. That matters: when HFW sits between them it is
inside the band the two references themselves span, and being "2 % below" can mean "inside the
reasonable range" rather than "wrong".

---

## 3. How close is HFW to libslic3r?

Three different questions hide inside that one sentence. They have three different answers.

### 3a. Does it do the same job? — yes, for one extruder

| job | HFW |
|---|---|
| read STL / 3MF, several objects on a plate | yes |
| read Prusa/Orca preset bundles, resolve inheritance, substitute machine start G-code | yes |
| walls, variable-width beads, gap fill, thin walls | yes |
| solid skin, sparse infill (12 patterns), ironing | yes, except lightning infill |
| bridges over air, bridges over sparse fill | yes |
| supports: normal grid, tree, interface layers, painting | yes; snug and organic styles are not done |
| seams: nearest/rear/aligned/random, scarf, staggered, fuzzy skin | yes |
| pressure advance, per-feature cooling and acceleration, arcs | yes |
| a time estimate that models acceleration | yes, within 4 % of the two prints whose real duration is recorded |
| verify the file it just wrote | yes — the references do not do this |
| multi-material, MMU, toolchanger, wipe tower | **no** — no hardware to test against |
| STEP / IGES import, AMF reading | **no** (STEP needs a CAD kernel dependency) |
| nesting on outlines rather than bounding boxes | **no** — boxes pack; two L-brackets are refused |
| text | prism from a TrueType font; no kerning, shaping or text-on-surface |

The 3MF project, the plate model, the preview data and the job thread exist too, because the
application needs them: that is `NEXTLAYER-BRIDGE.md`.

**Speed**, measured on this machine with the whole job included (slice, plan, write, verify;
release build, 16 threads): cube **53 ms**, sphere **0.83 s**, the 150-layer stress gear
**0.56 s** (`target/release/hfw-cli fixtures/<model>.stl --layer-height 0.2 --density 0.15`,
median of three). The reference slicers were last timed against an older build and are not
quoted here; speed has not been the limiting factor since the wall rewrite.

### 3b. Do the same settings do the same thing? — 98 % of the ones one extruder can use

The reference dialect defines **370 settings**. Of those, **359 apply to a machine with one
extruder**; **299 change HFW's output** (83 %). Ignore the 56 that need a second extruder and it is
**286 of 289 (99 %)**. (Fifteen of the 370 are a second spelling of a setting beside them —
`extrusion_width` for `line_width` — counted once.)

That last sentence is the one to remember, because the 83 % is misleading: most of the missing 60
are settings that mean nothing without a second extruder. The remaining three that a one-extruder
print can feel are named in `SETTINGS-GAPS.md`: lightning infill, travel routing around the part,
and the wipe-tower acceleration.

**What "applied" means**: HFW reads the name, validates the value, and the value changes the
G-code. A setting that is parsed and ignored would be counted as missing, not applied. The ledger
is generated from the engine's own tables and the reference's config files
(`tools/gen-settings-ledger.py`), and the gate checks it is current.

### 3b-bis. Does the nozzle stop and start in the middle of the print? — it lifts far less than it did

A slice is not one line: it is thousands of strokes, and every time a stroke ends the nozzle stops
extruding, travels to the next one and starts again. Plastic keeps oozing during that travel. On the
first printed Benchy that happened **7 022 times with less than 1.5 mm of travel** — under the
profile's retraction threshold, so nothing was pulled back, and the ooze landed on the surface as
hairs. OrcaSlicer does it 2 805 times and PrusaSlicer 2 680, because both print a solid fill as one
continuous stroke that turns at the edge into the next row, and this engine was printing each row on
its own.

Rows are now joined (`DECISION-37`), and the joins are counted by the plan so the reported volume
still matches the file. The same Benchy drops to **4 017** short hops, 24 170 mm of travel and 929
travels that cross an already printed wall, against 27 948 mm and 1 196 before. The cost is real and
small: a solid 20 mm cube now carries 1.0028 of its own volume instead of 0.9929, because each join
lays a bead in a corner the two rows already covered.

### 3c. Does it put down the same amount of plastic? — within about 2 %, and the gap is skin

This is the number that gets quoted, so it needs the most care.

**What the percentage is.** For each model, HFW, OrcaSlicer and PrusaSlicer slice the same file at
the same layer height, infill density and wall count. The program then adds up the volume of
plastic each one deposits. The gap is HFW's total against the average of the other two.

**What it is not.** It is not a score out of 100, and it is not "how much of libslic3r is copied".
A model whose walls are exact and whose infill is exact but whose solid skin is 18 % light reads
−3 %, because skin is a small share of the total. The class breakdown is where the truth is.

| model | walls | skin | sparse | total |
|---|---:|---:|---:|---:|
| cube | −0.2 % | −1.5 % | −1.8 % | **−1.0 %** |
| sphere | −0.8 % | **−13.4 %** | +0.6 % | **−2.3 %** |
| torus | −0.3 % | −6.7 % | +1.6 % | **−1.1 %** |
| bridge30 | −1.0 % | **−19.2 %** | +2.4 % | **−8.6 %** |
| 3DBenchy | −0.3 % | +7.1 % | −8.3 % | **−0.2 %** |

Read that table as three sentences:

1. **Walls are right.** Eleven of the twelve models are within 1 % of both references. The two
   exceptions are the stress gear (−2.3 %) and `taper_wall` (+5.1 %), whose profile asks for a
   width below one bead and is printed at its measured width. This is the part people see first,
   and it is done.
2. **Sparse infill is close.** Within 4 % on every fixture except the Benchy (−8.3 %), where the
   pattern the two references use differs in a way the total cannot resolve.
3. **Solid skin is the deficit, and it used to be worse.** On curved parts HFW lays 6–19 % less
   skin than the references' average: the sphere −13.4 % (it was −18.0 % until the ring was filled along
   itself instead of across it), the torus −6.7 %, bridge30 −19.2 %. The Benchy reads +7.1 %, inside the
   references' own 20 % spread on that class. On the sphere, nine layers still get no ring where both
   references lay one; the criterion for those layers is the reference's comparison of the contours
   *after* the perimeters, which this engine does not construct yet (`BUGS.md` B-7, B-11).

The **thin/gap class** (features narrower than a bead) is unsettled in both directions: the torus
reads +231 % on 19 mm³ where the references deposit 4.5 and 7.0, `taper_wall` −69.5 %, the Benchy
−16.0 %. Errors that point opposite ways mean one constant cannot fix them; the rule is the work
(`BUGS.md` B-6).

**How big is 2 % in the hand?** A 20 mm cube is 8 000 mm³ of plastic. 2 % of that is 160 mm³, which
spread over its six faces is about **0.07 mm** — a fifth of a 0.2 mm layer. It is not a hole and it
is not a visible gap; it is a surface that prints very slightly thin. A 19 % skin deficit on
bridge30 is more visible: the top surface over sparse infill is thinner than the reference's, which can
show as a slightly more translucent or less rigid top surface.

### The one-line answer

**HFW is a working one-extruder slicer whose walls and infill already match the references within
their own disagreement; its solid skin is still measurably light on curved parts (13–19 % on two
shapes, 7 % heavy on a third); it has no
multi-material, no STEP import, and no snug/organic supports; and 98 % of the settings a
one-extruder machine can use do what the reference says.** That is much closer than the 83 %
headline suggests and further away than "it slices" suggests, and both of those are true at once.

---

## 4. Why a percentage is not a score

The 62 unapplied settings are not one kind of thing. `SETTINGS-GAPS.md` sorts them by what closing
each would cost:

| bucket | settings | what closing it needs |
|---|---:|---|
| Multi-material, toolchange and MMU | 56 | a second extruder. Nothing here means anything until HFW can drive two |
| Algorithms still to write | 5 | real geometry or planning work |
| Per-feature speeds and accelerations | 1 | the wipe tower's acceleration, which is also toolchange |
| Everything else | 0 | closed |

Adding the 56 multi-material rows to "one more table entry" tells you nothing about how finished
the engine is. The bucket does. That is why `STATUS.md` quotes both 83 % and 98 %.

Statuses in the ledger:

| status | meaning |
|---|---|
| `applied` | HFW reads the name and the value changes the G-code |
| `partial` | HFW reads a related name but the meaning differs; the note says how |
| `missing` | HFW has no name for it and will reject the key |
| `n/a` | excluded with a written reason |

---

## 5. How the comparison is actually made

`scripts/oracle.py` runs all three programs on the same file with the same settings held equal,
parses each G-code file, and reports plastic per feature class and in total. It is deterministic:
the same command twice gives the same millimetres (`HFW_THREADS=1` and `HFW_THREADS=16` produce
byte-identical G-code, which the gate checks).

`--layers` localises a difference the total cannot show: it prints the per-layer volume of all
three on one layer, so a defect becomes "layer 33, class skin, 0.8 mm³" rather than "the sphere is
3 % light". `docs/ORACLE.md` is the log of those measurements, newest first.

The corpus (`scripts/corpus.py`) is the fixed set of jobs the engine is held to. `--record` writes
the numbers into `corpus/baseline.json`; `--check` re-slices and fails if a job moved more than 1 %
or left its band. The gate runs `--check`, so an engine change that quietly moves ten jobs cannot
land.

---

## 6. Where the time estimate comes from

The number in the file's header is not length ÷ speed. Every emitted move goes into a trapezoidal
planner: it accelerates from the speed the junction behind it allows, cruises if the distance
covers the ramps, and decelerates to whatever the junction ahead allows. Two consecutive moves
share a junction, so the planner holds one move back until the next arrives — the estimate is final
only when the file is.

The junction speed is the machine's own number. Marlin states a junction deviation; Klipper states
`square_corner_velocity`, and the deviation is derived from it the way Klipper does. A profile that
states neither is timed kinematically, and the header says which model it got.

Heat-up, homing and the start G-code's own work are not counted by anything — no planner can know
them. Against the two prints whose real duration was recorded, the estimate is within 4 %.

---

## 7. Traps that have already bitten

- **A percentage is a measurement, not progress.** A row moved by re-sorting a bucket is legitimate
  only because the bucket is what a person reads.
- **Every feature perturbs the gate's pinned numbers.** The infill anchor moved the shipped cube's
  filament by 4.1 mm and six gate sections had to be isolated to keep testing their own feature.
  Expect it; re-record the pin with the cause in the file, never widen the assertion to fit.
- **A setting that is parsed and ignored is worse than a crash**, because the user changes a value
  and gets identical G-code. That is why the ledger's definition of "applied" is "the output
  changes".
- **"Top surface" is not "top skin".** Skin is several layers thick so the surface has backing; only
  the layer the nozzle can reach is visible. Ironing asks the layer above, not the skin thickness.
- **An arc needs its verifier.** Emitting `G2`/`G3` without teaching the checker to measure arc
  length makes every flow and width check wrong from the first curve.
- **Generated files must be stable.** A generator whose output `cargo fmt` rewrites fails its own
  staleness check forever; the generators format their own output before writing.

---

## 8. The projects around this engine

| project | in plain words | where it stands |
|---|---|---|
| **HFW** | the slicing engine: geometry in, verified G-code out | this document |
| **NextLayer-rust** (`~/dev/NextLayer-rust`) | the live application: window, bed, settings, preview | slices through HFW's Rust API; device/printer link in progress |
| **NextLayer (Qt)** (`~/dev/NextLayer`) | the frozen interface reference | still runs and slices through `hfw-cli`; used to compare screens |
| **layer** | the printer control panel | released |
| **LayerMind** | print health: records and explains a failure | frozen on purpose |

The engine is judged by two things and nothing else: **the gate** (does it do what it claims, on a
real file) and **the oracles** (does it deposit what two independent slicers deposit, on the same
model and settings).
