# The engine, explained

Written for the person who owns the project, not for a compiler. Read this when a number in
`STATUS.md` stops meaning anything. Last measured **2026-12-14**; every number names the command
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
| **HFW** | our engine, this repository | the thing being built |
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

### 3b. Does the setting change the right move?

The [settings ledger](SETTINGS-LEDGER.md) describes the intended coverage of
the parser and engine. Generating the table does not exercise each setting
on a part. For example, a helper can choose a speed for an internal bridge
while the final writer uses the external bridge speed instead.

The useful check is to give those paths different speeds and read the actual
file. See the [motion findings](RELIABILITY.md) and the dated comparisons
below. A setting can also work partially: changing the order of a wipe does
not establish how much filament was retracted during it.

### 3b-bis. Does the filament return before the next path?

A retract pulls filament back. After a travel the engine must restore it at the
destination **before** starting the next printed line. The archived Benchys did
this after printing the path. The amounts still balanced, so the old verifier
passed them. Counting travels, crossings or filament totals cannot test order.

### 3c. How do commanded volumes compare?

This is the number that gets quoted, so it needs the most care.

**What the percentage is.** For each model, HFW, OrcaSlicer and PrusaSlicer slice the same file at
the same layer height, infill density and wall count. The program then adds up the volume of
plastic each one commands. The gap is HFW's total against OrcaSlicer.

**What it is not.** It is not a score out of 100, and it is not "how much of libslic3r is copied".
A model whose walls are exact and whose infill is exact but whose solid skin is 18 % light reads
−3 %, because skin is a small share of the total. The class breakdown is where the truth is.

| model | walls | skin | sparse | total |
|---|---:|---:|---:|---:|
| cube | +0.3 % | +1.8 % | +1.9 % | **+1.1 %** |
| sphere | +0.1 % | +1.3 % | +2.1 % | **+1.0 %** |
| torus | −0.1 % | +8.0 % | +4.8 % | **+3.7 %** |
| bridge30 | +0.8 % | −5.5 % | +7.3 % | **−1.5 %** |
| 3DBenchy | +7.4 % | +24.3 % | −9.3 % | **+6.3 %** |

The columns are HFW against OrcaSlicer from the 2026-12-14 panel (`scripts/oracle.py ... --markdown`,
recorded in `STATUS.md` and `ORACLE.md`). Read it as three sentences:

1. **Walls are right on the simple shapes** — within 1 % on eight of the eleven models with a wall
   class. The exceptions are `stress_gear` (−3.0 %), the Benchy (+7.4 %) and `taper_wall`
   (+15.7 %, whose profile asks for a width below one bead and is printed at its measured width).
2. **Sparse infill is close** on the simple shapes (within 3.5 %), except the Benchy (−9.3 %), where
   the two references use a different pattern; the torus reads +4.8 %.
3. **Solid skin swings with the model and the references.** The width model and the 2026-12-14
   skin-row overlap moved the sphere's skin to +1.3 % and the cube to +1.8 %, while the torus is
   +8.0 %, bridge30 −5.5 % and the Benchy +24.3 % (the two references themselves differ by up to
   20 % by class on these models), so it remains a policy split rather than one constant.

The **thin/gap class** (features narrower than a bead) is a label and detection question, closed by
measurement: on the torus it reads +442.9 % on 24.2 mm³ where the references deposit 4.5 and 7.0,
and the Benchy —48.6 %. Errors that point opposite ways mean one constant cannot fix them; the rule
is the work (`BUGS.md` B-6).

The same volume can be distributed very differently. A missing line and a blob
can cancel in the total. HFW is a working experimental engine, not a demonstrated
print-quality match for the established engines. The [matched tower comparison](real-prints.md)
showed no visible missed starts on either slicer. Surface pits on HFW remain
unexplained. A result on towers is not a verdict on every model.

---

## 4. Why a percentage is not a score

A missing toolchanger feature and a speed setting that silently does
nothing have very different consequences on a single-material machine.
[Generated gaps](SETTINGS-GAPS.md) describe missing coverage; the
[reliability register](RELIABILITY.md) covers problems in existing behaviour.

Statuses in the ledger:

| status | meaning |
|---|---|
| `applied` | intended to affect output; check the emitted commands |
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

The gate runs `python3 scripts/corpus.py --check-hfw` to re-slice the fixed jobs with HFW
alone. A total more than 1 % from its value in `corpus/baseline.json` fails the gate.
The optional `fish scripts/benchmark-slicers.fish` runs the oracle and the full corpus
`--check`, including drift against live references and each job's band. Only a deliberate
`--record` replaces the baseline.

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
| **NextLayer-rust** | the live application: window, bed, settings, preview | slices through HFW's Rust API; device/printer link in progress |
| **NextLayer (Qt)** | the frozen interface reference | still runs and slices through `hfw-cli`; used to compare screens |
| **layer** | the printer control panel | released |
| **LayerMind** | print health: records and explains a failure | frozen on purpose |

The engine is judged by two things and nothing else: **the gate** (does it do what it claims, on a
real file) and **the oracles** (does it deposit what two independent slicers deposit, on the same
model and settings).
