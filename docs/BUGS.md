# Defect register

One entry per defect that was found by something other than this repository's own gate —
usually by the application, which is the grader. Each entry carries the symptom as it was
seen, the cause, what it was fixed with, and how to reproduce it. Newest first.

---


## B-1 — `contact_nodes` panics on a hook-shaped support patch (fixed 2026-12-06)

**Symptom.** Slicing a plate with supports on panicked the worker thread:

```
thread 'nextlayer-slice' panicked at crates/support/src/lib.rs:823:46:
attempt to subtract with overflow
```

Seen from `~/dev/NextLayer-rust` (the Rust application) on the owner's fixture, `3DBenchy.stl`,
after the object was turned 15° about Y and 45° about Z with `support` on. The same plate slices
at 259 layers with `support=off` on that object, which is the workaround until this build is in.

**Cause.** `contact_nodes` seeds one node per supported patch at a spacing stride, anchored on
"the patch's smallest cell":

```rust
let (x0, y0) = *members.iter().min().unwrap();      // the smallest *pair*
for (cx, cy) in members {
    if (cx - x0) % cells != 0 || (cy - y0) % cells != 0 { continue; }
```

A tuple's `min()` orders by `x` first, then `y`. For a hook-shaped patch — one cell wide and
several tall on the left, then a row running right along the bottom — the smallest pair is at
the *top* of the left column, so `y0` is large; every member of the bottom row then evaluates
`cy - y0` with `cy < y0` on `usize`, which is an overflow panic in debug builds and a huge
stride in release. Which patches are hook-shaped depends on the geometry, which is why it took a
rotated model to find it.

**Fix.** Each axis's own minimum, in `crates/support/src/lib.rs`:

```rust
let x0 = members.iter().map(|(x, _)| *x).min().unwrap_or(0);
let y0 = members.iter().map(|(_, y)| *y).min().unwrap_or(0);
```

**Reproduction.** Deterministic, no model needed:

```fish
cargo test -p hfw-support a_hook_shaped_patch_is_sampled_without_underflowing
```

The test builds a 1 mm grid over a 10 mm square and marks four cells — `(2,5)`, `(3,5)`, `(3,4)`,
`(3,3)` — which is exactly the shape above. Before the fix it panicked; after it, the patch is
sampled and its nodes are finite.

**Checked, 2026-12-06.**

- `cargo test -p hfw-support` — 20 passed, including the new test.
- `cargo clippy --release -p hfw-support --all-targets -- -D warnings` — clean.
- `fish scripts/test-hfw.fish` — **ran and stopped**: fmt and clippy pass, then the Tests section
  reports `697 tests run: 693 passed, 4 failed`. All four are `hfw-engine::closing`, and all four
  fail on `Io("/home/cwebb/downloads/Revolver All Parts.3mf: No such file or directory")` —
  `crates/engine/tests/closing.rs:30` loads a plate that this machine does not have. With those
  excluded, `cargo nextest run --release --workspace --all-targets` shows no other failure.
  **Fixed 2026-12-08:** that test file now assembles its plate out of eight of the repository's own
  fixtures (`closing::plate`), so the suite depends on nothing outside `fixtures/` and the four tests
  run everywhere: `cargo test --workspace` is **705 passed, 0 failed**. The measured numbers live in
  the file with the command that produced them (ratio `0.99927 .. 1.00000` over 220 layers, worst at
  z=29.3 on the cone's tangent outline; the ring count never changes).
- Everything the gate does *after* its test step — the release build, the C ABI section and the
  82 end-to-end sections — was run by itself (same script, the first three sections removed):
  **83 sections, `ALL HFW ENGINE CHECKS PASSED.`**, with only the two-reference oracle skipped
  (neither OrcaSlicer nor PrusaSlicer is installed here).

## A perimeter can reverse direction at the seam

**Found, 2026-12-06**, while chasing bumps on the preview's outer walls. Reproduce with the
diagnostic that next-layer-rust keeps in `crates/nextlayer-hfw/src/toolpath.rs`:

```fish
cd ~/dev/NextLayer-rust
NEXTLAYER_DIAG_MODEL=~/downloads/3DBenchy.stl NEXTLAYER_DIAG_LAYER=46 \
    cargo test -p nextlayer-hfw how_loops_close -- --ignored --nocapture
```

On the Benchy at 0.2 mm, layer 46, the layer's six wall chains **close exactly** — the distance
from a chain's last end back to its first start is `0.000 mm` for all six — so the loops themselves
are right. But two consecutive beads **reverse**: 

```
SPIKE 165 deg at (71.82,109.11) -> (71.83,100.52) then (71.89,100.74)
SPIKE 158 deg at (71.98,99.06) -> (71.83,99.45) then (71.83,90.78)
```

That is a bead 8.6 mm long down the stern's side, followed by a 0.22 mm bead going back *up* it. Both
sit at `x ≈ 71.8`, the stern's own face, which is where an **aligned seam** puts the start and the end
of the perimeter — so the last segment of one loop overlaps the first segment of the next, pointing
the other way.

**Why it matters**: a preview draws that as a bump on an otherwise flat surface, and on a wall it is
material in the wrong place, not just a wrong pixel. Two per layer on the Benchy, at one place, so it
is invisible in a totals check and obvious in a picture.

**Cause found and fixed, 2026-12-07.** The reversal is not in the seam's own geometry — the six
chains still close exactly, and `hfw-slicing`'s contour has no needle at all (measured: `needles 0`
at stage 1 of the table below). It is the **closing**: `slice_closing_radius` (0.049 mm) grows the
section by `r` and shrinks it back, and where the outline comes back near itself the shrink leaves an
out-and-back **exactly `2r` = 0.049 mm long and of no width**, two per layer, at the two places the
seam puts the perimeter's ends.

```fish
cd ~/dev/HFW
HFW_TURNS_MODEL=~/downloads/3DBenchy.stl HFW_TURNS_Z=10.8 \
    cargo test --release -p hfw-engine --test wall_turns -- --ignored --nocapture one_layer
```

Before: stage 2 (region) `needles 1`, sharpest turn 180.0°. After: `needles 0`, sharpest 93.2° — a
corner of the cabin.

**Fix, first half (2026-12-07).** `crates/kernel/src/offset.rs` cleans every ring it returns:
`without_micro_edges` collapses runs of segments shorter than 5 µm, which are the same defect before it
has grown, and `without_spikes` dropped a vertex whose neighbours' ends landed back within
`MIN_SEGMENT_MM` of each other — zero width, whatever the length. Both are measured (see the staircase
entry below), the closing of a smooth circle returns **exactly the points it was given**, and the
material ratios moved towards 1.0 on all three fixtures (sphere 1.0082 → 1.0041, torus 1.0220 →
1.0107). `without_spikes` could only see a fold **one vertex deep**, and the ladder's own erosion left
longer ones; the second half below replaces it.

**The other half, fixed 2026-12-08.** The plan still had a 180° turn between drawable beads, and it
was *not* in `poly::ladder`'s `without_bead` bookkeeping nor in `simplify`'s closed-ring pass, which is
where the previous session's brief pointed it. It is the same defect one size larger: a **fold**, a run
of a ring that leaves a point and comes back to it with nothing between. `without_spikes` could only
see a fold one vertex deep (`A -> B -> A`); this one is a *ribbon*, with points along both directions.

```fish
cd ~/dev/HFW
HFW_TURNS_MODEL=~/downloads/3DBenchy.stl HFW_TURNS_Z=10.8 HFW_TURNS_DUMP=1 \
    cargo test --release -p hfw-engine --test wall_turns -- --ignored --nocapture one_layer
```

The diagnostic named it `(-6.0628,-6.1133) -> (-2.9444,-6.2866) -> (-6.0619,-6.1127)`: three
millimetres out and back, **ends 1.1 µm apart**. It appears at exactly one loop offset — the Benchy's
layer 54 planned at `-0.99` and `-1.01` mm has no 180° turn at all and its sharpest is 178°; at
`-1.00` mm it is there (`wall_turns`, `a_fold_is_a_coincidence_of_one_offset`, which steps the offset
by 0.005 mm and prints the sharpest turn at each). That is what a collapse landing on the shape's own
scale looks like.

**Fix.** `without_folds` in `crates/kernel/src/offset.rs` replaces `without_spikes`: it removes every
run whose two ends land within `MIN_SEGMENT_MM` of each other **and** whose strip is thinner than that
on average, `2 · |area| / length`. That is a property, not a length: a notch, a slit or a tapering
spike encloses area per unit of its own length and survives whatever its size, and a fold encloses
none — so removing it cannot change the material the ring stands for, which is why it is safe to do
last rather than a smoothing pass. A one-vertex spike is the special case `before -> tip -> after`
whose ends land together with no width between them, so the old test was deleted rather than kept
beside the new one. The scan runs only on rings that could hold a fold — one with a turn over 150°, or
a segment shorter than `MIN_SEGMENT_MM` — which is what keeps it off the rings that cannot.

Measured, Benchy at 0.2 mm, 240 layers, `profiles/voron_klipper.cfg`:

| | before | after |
| --- | --- | --- |
| filament (`hfw <model> --profile profiles/voron_klipper.cfg --gcode out.gcode`) | 3439.3 mm | **3433.4 mm** |
| the 3.12 mm feather in the plan | present | gone |
| slice CPU, 5 runs, median (`getrusage` of the same command) | 8.94 s | 9.36 s (+4.7 %) |

**What is left, and why it is not the same defect.** Loop 2 is still the sharpest turn in the plan,
180° at `(-6.0628,-6.1133)`, and it is a *tapering* spike, not a fold: the eroded region there is a
1.93 × 9.49 mm patch with a 1.37 mm spike on each end whose width runs from 0.42 mm at the base to
nothing. Measured with the same diagnostic (`a_wall_that_is_exactly_twice_the_offset_has_no_room`): the
eroded rings at `-1.0` mm are 1182 points / 274.76 mm² and 125 points / 18.35 mm², and the patch is the
second. Its ends are 0.42 mm apart, which is four hundred times `MIN_SEGMENT_MM`, so it is geometry —
the strip where the wall runs out — and the fold rule must leave it. What *should* happen to a strip
with no room for a bead is not a fold question at all: it is the gap pass's, and PrusaSlicer asked for
the same three perimeters on the same model puts **five** centre lines across that wall
(`prusa-slicer --export-gcode --perimeters 3 --layer-height 0.2 ~/downloads/3DBenchy.stl`; the
crossings of `y=109.304` on its `Z=10.8` layer are at `x` = 70.238, 70.655, 71.089, 71.499, 71.938,
about 0.42 mm apart), where a ladder asking for three loops a side emits six. That is a change to how
every thin wall is planned — the owner's decision, not a fix to slip in while measuring a fold.

## Wall contours arrive staircased, and a preview draws the staircase

**Found, 2026-12-06**; **the diagnosis was wrong and is corrected below (2026-12-07)**.

### What the original measurement counted

The turn histogram said layer 100's outer wall had 52 joints over 60 degrees and concluded a
staircase. It counts *every* vertex, including ones no reader ever sees, and it counts a corner as a
defect. Drawing the same section settles it — `crates/engine/tests/wall_turns.rs`, `one_layer` writes
it to `/tmp/hfw-slice.svg`:

```fish
cd ~/dev/HFW
HFW_TURNS_MODEL=~/downloads/3DBenchy.stl HFW_TURNS_Z=20.0 \
    cargo test --release -p hfw-engine --test wall_turns -- --ignored --nocapture one_layer
```

The section's sharp turns are **the Benchy's own corners** — the cabin's walls, the chimney, the
transom, and the deck's rectangular outline — and the hull's curved contour has none: on that layer
every drawable turn over 60 degrees sits on a straight-edged feature. A turn histogram cannot tell a
staircase from a benchy.

### What *is* wrong, measured

With turns counted only between chords long enough to be drawn as a bead (0.1 mm — a quarter of a
bead's width, which is what the preview skips below), on the Benchy at 0.2 mm, layer 54:

| stage | drawable turns > 60° |
| --- | --- |
| sliced section | 24 |
| region after closing | 16 |
| loop 0 (−0.20 mm), as planned | 29 |
| loop 1 (−0.60 mm), as planned | 34 |
| loop 2 (−1.00 mm), as planned | 14 |
| **all three loops** | **77** |

**The "3.4× amplification" was arithmetic, not a defect.** The table above was read as "one section
gives 24, the plan gives 82, so the planner invents 58 corners". The plan is *three loops* of that
section: every loop goes round the model's own corners, so three loops of a section with 24 drawable
corners is ~72 drawable corners by construction. `where_the_corners_are` prints all of them with
their coordinates, and every sharp turn on loop 0 and loop 1 is one of the section's own, moved out
by its loop's offset — `(-7.0628,-5.7468)` in the section is `(-6.8628,-5.5468)` on loop 0 and
`(-6.4628,-5.1468)` on loop 1. Nothing is invented. (The count rises from 24 to 29 within a single
loop because `simplify` draws a corner as one turn where the section drew it across chords of 5 to
50 µm, which the 0.1 mm filter does not count at all. Two pictures, one corner.)

```fish
cd ~/dev/HFW
HFW_TURNS_MODEL=~/downloads/3DBenchy.stl HFW_TURNS_Z=10.9 \
    cargo test --release -p hfw-engine --test wall_turns -- --ignored --nocapture where_the_corners_are
```

What *was* wrong was a **fold**: a run of a ring that leaves a point and comes back to it with nothing
between, which no bead can follow and which a preview draws as a bead standing out of the wall. It is
fixed, and its measurement, its cause and the numbers that moved are in "A perimeter can reverse
direction at the seam" above. After the fix the plan has **77** drawable turns over 60°, all but two
of them the model's own. The two that are left are the ends of loop 2's *tapering* spike — real
geometry, 0.42 mm wide where it starts — and the difference from PrusaSlicer there is that a thin wall
gets as many beads as fit rather than one on a strip with no room; that entry says what that would
cost and whose decision it is.

**Why it matters**: a wall whose nozzle reverses direction deposits material twice in one place, and
a preview draws the out-and-back as a bead standing out of the wall. A count of corners, without
looking at where they are, cannot tell either from a Benchy's cabin.

## A wall a whole number of beads thick printed its middle bead twice

**Found 2026-12-08, fixed the same day.** The owner's standard for this engine is that HFW must be
better than **libslic3r** — the engine behind PrusaSlicer and OrcaSlicer — and this is the first place
it was not.

The Benchy's hull is a shell **exactly 2.000 mm** thick, and the wall ladder asks for loops at 0.2, 0.6
and **1.0** mm from each surface. The third loop from one side and the third loop from the other are
the *same* line, so the erosion at 1.0 mm returns a strip **1.2 µm wide over 107 mm of the hull's
perimeter** instead of an empty region: the loop path runs out along one side of that strip and back
along the other, and the bead in the middle of the wall is laid twice. Measured against the reference:

| | a 2.0 mm wall, three perimeters requested |
| --- | --- |
| PrusaSlicer | **five** centre lines across it, ~0.42 mm apart |
| HFW, before | **six**, two of them on the same line |

```fish
prusa-slicer --export-gcode --perimeters 3 --layer-height 0.2 ~/downloads/3DBenchy.stl -o /tmp/ref.gcode
```

then count the crossings of `y=109.304` on its `Z=10.8` layer among `Perimeter`/`External perimeter`
moves: `x` = 70.238, 70.655, 71.089, 71.499, 71.938.

**Fix.** Two changes in `crates/walls/src/poly.rs`, and one in the kernel:

1. `ladder` runs every loop's path through `without_folds_within(&ring, width)` — the same fold rule as
   the kernel's own cleanup, with the *bead's* width as the distance — and drops a path ring that does
   not survive. A loop whose two sides are closer than an eighth of its bead is the same bead laid
   twice; anything wider is a bead a fraction too wide for its channel, which libslic3r also accepts.
2. `without_the_band` replaces `without_bead` for the ladder's bookkeeping: the band a bead covers is
   the difference between the path grown and shrunk by half its width, with every ring wound the same
   way, so the same arithmetic is right on the outside of a shape and on the inside of a hole, and a
   loop that was only partly emitted leaves the rest of its material in the remainder.
3. `gap_fill`'s ray now reaches one step past the widest bead, so a strip *exactly* one bead wide —
   which is precisely what dropping a loop leaves — is found instead of falling on the ray's limit.

Measured, Benchy at 0.2 mm, 240 layers, `profiles/voron_klipper.cfg`
(`hfw <model> --profile profiles/voron_klipper.cfg --gcode out.gcode`):

| | before | after |
| --- | --- | --- |
| five beads across the hull's 2.0 mm wall | six, two coincident | **five** |
| filament | 3439.3 mm | 3615.5 mm (+5.1 %) |
| slice CPU, 5 runs, median | 8.94 s | 8.54 s |
| material ratio cube / sphere / torus | 1.0070 / 1.0041 / 1.0107 | 1.0070 / **1.0037** / **1.0151** |

The filament goes *up* because the bookkeeping that had claimed the strips was wrong: they were never
printed, and now the gap pass prints them. The torus ratio goes the other way for the same reason and
is the honest cost — the ratio cannot tell a filled strip from over-extrusion, and a hole in a wall is
the worse of the two.

Covered area against the wall's own area, by mode (`crates/walls/tests/field_beads.rs`,
`what_each_mode_covers_on_a_bar`), on a 40 mm bar:

| bar | bare ladder (`Classic`) | ladder + gap pass (`Hfw`) | medial axis (`Field`) |
| --- | --- | --- | --- |
| 1.1 mm | 0.73 | **1.00** | 0.99 |
| 1.4 mm | 1.45 | **1.14** | 0.99 |
| 2.0 mm | 0.81 | **1.00** | 0.99 |
| 2.4 mm | 1.00 | **1.00** | 1.00 |

**What is still not parity, and it is the next piece of work.** A bar that is a whole number of beads
thick now comes out right, but one *between* those widths does not: at 1.4 mm the ladder keeps two loops
where three beads fit and covers 14 % more than the bar holds, because its offsets are fixed at
`0.5 w + k·w` and cannot be re-spaced; libslic3r chooses the number of beads from the measured thickness
and spreads them. `Mode::Field` — beads traced from a distance field, variable width — already does
that and covers every bar in the table within 1 %, at a cost that grows with the area under the layer
rather than with its boundary. Making that the engine's wall mode, and measuring what it does to slice
time and to the preview, is the work that follows this entry.

## A strip one bead wide on a wall's midline was printed from both sides

**Found and fixed 2026-12-08**, the same day and the same family as the entry above: one bead, laid
twice.

A bar **exactly three beads wide** (1.2 mm at 0.4) is filled by its first loop and nothing else: the two
0.4 mm beads of loop 0 meet in the middle, and what is left between them is a strip exactly one bead
wide sitting on the bar's own midline. The gap pass walks *each ring* of the remainder, and a strip that
thin is bounded by two rings — one from each side — so both walks measure the same gap and each lays a
strand down the middle of it. Measured on a 40 mm bar:

| bar | before | after | the bar holds |
| --- | --- | --- | --- |
| 1.2 mm | 63.3 mm² (158 %) | **47.8 mm² (99.6 %)** | 48.0 mm² |
| 2.0 mm | 79.8 mm² | 79.8 mm² | 80.0 mm² |
| 2.4 mm | 96.0 mm² | 96.0 mm² | 96.0 mm² |

```fish
cargo test -p hfw-walls --test field_beads -- --ignored --nocapture what_each_mode_covers_on_a_bar
```

**Fix.** `poly::gap_fill` keeps the strands it has laid, and `without_strands` cuts a candidate strand
where it lies within half the narrower of the two beads of one already laid; a run that is wholly inside
another is dropped, one that only overlaps at its end is shortened. The test
`a_section_that_divides_exactly_prints_its_middle_bead_once` now checks the ladder as well as the field
generator, and it fails without this (`the ladder laid 63.3 mm² of bead in a 48.0 mm² bar`).

Benchy, 0.2 mm, `profiles/voron_klipper.cfg`: filament 3615.5 → **3613.7 mm** (the case does not occur on
the hull), slice CPU 8.54 → **8.50 s** (median of 5), material ratios unchanged (cube 1.0070, sphere
1.0037, torus 1.0151). A narrow fix for a narrow defect, and the eleven bars in the generator's diagnostic
now cover their own area to within 0.4 % except 1.4 mm (+14 %, the ladder cannot re-space) and 0.46 mm
(+73 %, a wall thinner than one bead).

## Wall mode `Field`: better material, worse paths — measured, and why it is not the default

**Measured 2026-12-08**, when the next piece of work was going to be making the medial-axis generator the
engine's wall mode on the strength of its material ratios. It is not ready, and the reasons are numbers.

| | ladder + gap pass (`hfw`) | medial axis (`field`) |
| --- | --- | --- |
| material ratio cube / sphere / torus | 1.0070 / 1.0037 / 1.0151 | **1.0062 / 1.0022 / 1.0027** |
| Benchy filament, 240 layers at 0.2 | 3613.7 mm | 3371.5 mm (−6.7 %) |
| slice CPU, median of 5 | **8.50 s** | 9.26 s |
| a 1.0 mm bar (holds 40.0 mm²) | 32.2 mm² (81 %) | 45.1 mm² (113 %) |
| vertices on the Benchy's z=10.8 layer | **526** | 757 |

The ratios favour the field generator, and one bar out of eleven favours it strongly — but the paths are
the wrong shape where the layer tapers. On the Benchy's z=10.8 layer the bow's outer wall is a chain of
0.1–0.2 mm steps with slivers of nothing between them, where the ladder's offsets are smooth; the −6.7 %
of filament on the Benchy is not economy, it is the same slivers (a hole in a wall). The cause is in the
method, not in a bug: the paths are iso-lines of a distance field **sampled on a 0.2 mm grid**, and a
bilinear level set can only be as smooth as the grid it is sampled on, while an offset of the true polygon
is exact. Flattening the per-cell width to the nominal one (`HFW_FIELD_FLAT`) does not remove the steps,
which rules out the width as their cause.

So `Mode::Field` stays a diagnostic and `Mode::Hfw` stays the engine's mode. What the field generator
measures — how wide the section is, and therefore how many beads it holds — is still the right input for
the ladder; the step that is missing is an **exact** medial-axis decomposition (Arachne's own approach:
branches of the skeleton, each with its own measured width, offset as polygons), which is a piece of work
of its own and not a mode switch.

## A wall between whole beads was over-filled, and the wedge that fixes it

**Found and fixed 2026-12-08.** The last entry left two bars wrong: 1.4 mm covered 14 % more of itself
than it holds, and 0.46 mm 73 %. Both are the same defect seen at two sizes — **a loop was emitted
where the strand that replaces it could not fit**, so the two loops facing each other across a narrow
strip printed the same material twice.

The rule was an eighth of a bead (`FOLD_WIDTH`, `crates/kernel/src/offset.rs`): a loop's path was
dropped when the eroded region's strip came back narrower than `w/8`. That is right for a *fold* (a
run that leaves a point and returns to it, enclosing nothing) and wrong for a *wall*: two beads whose
centres are `s` apart overlap by `w - s`, so a strip of 0.2 mm between two 0.4 mm beads is a fifth of a
bead of double material, not a fold.

**How narrow is too narrow is arithmetic, not a fraction.** Dropping a loop at distance `r` from the
surface leaves a middle strip `strip + w` wide — the strip the erosion left, plus the bead that was
going to cover its near half — and one gap strand can only cover `w_max`. So the loop is dropped where
its strip is under `w_max - w` (0.2 mm for a 0.4 mm bead with a 0.6 mm widest), and **kept, with the
little overlap libslic3r also accepts, where dropping it would leave a middle too wide for one
strand**. The gap pass's floor also has to reach half a bead rather than `w_min`: a 1.0 mm wall with
0.4 mm beads is 0.4 + 0.2 + 0.4, and a floor of 0.24 leaves that 0.2 mm of wall unprinted.

The kernel gained `without_runs_narrower_than(ring, reach, strip)`, which is `without_folds_within`
with a run's reach and its minimum strip width taken separately; `without_folds_within` is now
`without_runs_narrower_than(ring, d, FOLD_WIDTH * d)`, so every other caller behaves exactly as before.

Measured, `cargo test --release -p hfw-walls --test field_beads -- --ignored --nocapture
what_each_mode_covers_on_a_bar` (covered area over the bar's own; bars are 40 mm long, 0.4 mm beads,
`walls = 3`):

| bar | before | after |
| --- | --- | --- |
| 0.46 mm (18.40 mm²) | 31.73 (172.4 %) | **18.17 (98.8 %)** |
| 0.8 mm (32.00) | 32.00 (100.0 %) | 32.00 (100.0 %) |
| 1.0 mm (40.00) | 32.16 (80.4 %) | **39.95 (99.9 %)** |
| 1.1 mm (44.00) | 43.92 (99.8 %) | 43.92 (99.8 %) |
| 1.2 mm (48.00) | 47.81 (99.6 %) | 47.81 (99.6 %) |
| 1.4 mm (56.00) | 63.68 (113.7 %) | **55.58 (99.2 %)** |
| 2.0 mm (80.00) | 79.81 (99.8 %) | 79.81 (99.8 %) |
| 2.4 mm (96.00) | 96.00 (100.0 %) | 96.00 (100.0 %) |

Every bar is within 1.2 % of its own area, and no bead is wider than `w_max`.
`every_bar_is_covered_by_its_own_beads` pins the table; `a_wall_a_whole_number_of_beads_thick_does_not_print_one_twice`
lost its 1.4 mm row, because a 1.4 mm bar is three beads (0.4 + 0.6 + 0.4) and not four nominal ones —
that expectation was the defect written down.

Everything else that carries a pinned number was re-measured in the same change:

| | before | after |
| --- | --- | --- |
| Benchy filament, 240 layers, `profiles/voron_klipper.cfg` | 3613.7 mm | 3614.6 mm (+0.03 %) |
| Benchy slice CPU, median of 5 (`getrusage`, same command) | 8.41 s | **7.32 s (−13.0 %)** |
| Benchy z=10.8 plan: wall vertices / gap strands (`hfw <m> --z 10.8 --mode hfw --svg`) | 526 / 5 | 504 / 7 |
| material ratio cube / sphere / torus | 1.0070 / 1.0037 / 1.0151 | unchanged |
| cube G-code total, `profiles/voron_klipper.cfg` | 1138.6 mm | unchanged |

The Benchy barely moves because its hull is exactly 2.000 mm — five 0.4 mm beads — which is the case
that was already right. The walls it does lay are still `offset_rings` output, so nothing here
introduces a step: the plan's shortest chord at z = 10.8 is 0.051 mm and `wall_turns` reports
`needles 0`.

**What is still not parity.** A wall whose leftover middle strip is between `w_max` and `2w` (0.6 to
0.8 mm for a 0.4 mm bead) is still over-filled by up to 0.2 mm, because one gap strand cannot cover it
and two would need the gap pass to lay two lanes. libslic3r's Arachne re-spaces every bead from the
measured thickness, which needs the width-driven bead count the skeleton crate is being built for
(`docs/WALLS-SKELETON.md`, phase 4).


#

### The geometry half: attempted, caught by the plate round-trip, reverted

Planning those cells as bridges (rather than relabelling solid lines) was written and measured, and
it is **not in the tree**:

- It works on a single model. The cube's bridge layer goes from 842 mm at 0.4 to 584 mm at
  `bridge.width`, and with `bridge_line_width = 0.64` / `bridge_density = 1.143` — the reference's
  own measured bead — the cube lands at **1361.0 mm** against 1375.12 (**−1.03 %**) where it is
  −1.8 % today.
- It fails an existing test. `hfw-capi --test abi
  a_plate_round_trips_through_a_project_file_and_still_prints_the_same` goes red: a plate sliced
  from a project file no longer matches the plate that was saved. Checked against the base commit
  with the change stashed, where the test passes — so the regression is this change's, not a
  pre-existing flake.

Its own crate's tests were updated honestly on the way (the internal bridge is a bridge, so the
skin-pattern helpers exclude it, and the two orientation tests needed a third skin layer), and that
was the easy half. The plate failure is the interesting one: it says the re-plan **changes plate
output in a way the single-model path does not**, and nothing about the single-model measurement
would have shown it. That is what the round-trip test is for.

**What this leaves:** the detection and the class are shipped (previous commit, gate green minus the
engraving test); the geometry is a measured target with a known obstacle. The next attempt starts
from the round-trip diff rather than from the bead numbers, because the bead numbers were right and
the plate still broke.
### First half landed: the detection, and only the detection

The plating above is now in the tree, and the part that could be built without inventing a number
is built:

- `MaskCache::sparse_below_bits(k, ip, p)` answers *"was layer k−1 actually printed sparse here"*
  with the same three rules the fill itself uses, including the two that are not in
  `solid_bits` — a `solid_every` layer is solid from edge to edge, and an island under
  `solid_below_area` is solid too. Both were found by this crate's tests within a minute of the
  first, wrong version.
- `mark_internal_bridge` re-tags the skin lines whose midpoint lands on that mask, and a layer that
  is itself forced solid is skipped: it bridges nothing.
- Two tests pin it: one that a plain stack produces a bridge layer *and* a plain skin layer above
  it, one that a `solid_every` band is not read as sparse support.

**Measured on the cube:** exactly **one** `;TYPE:Bridge` in the G-code, on the layer the reference
bridges, and the plastic unchanged — 1358.0 mm of filament against 1358.0–1359.3 before. That is the
expected result and the reason this half is worth having: the class carries the bridge **speed and
fan**, which is what stops the first solid layer over 15 % fill sagging, and it makes the file
structurally match the reference.

**What is still missing is the plastic**, and it is a separate change: the reference lays that layer
at ~0.64 mm wide and ~0.56 mm apart (711.9 mm of path for 91.43 mm³) where this engine lays 842 mm
at 0.4 (64.49 mm³). Closing that means planning those cells with `BridgeParams` instead of
re-tagging lines already planned as solid — a geometry change, with the reference's own numbers as
the target rather than a constant of ours.

Gate: 710 tests, 709 passed, 1 failed (the pre-existing engraving test).
## The sphere's remaining −1.4 % is the ten-layer residue, confirmed layer by layer

`scripts/oracle.py --layers fixtures/sphere.stl`, 2026-12-06, at held-equal settings:

- **median layer −0.01 mm³**, 34 of 150 layers within 1 % — the body of the sphere is exact.
- The worst layers are **z = 9.0, 9.2, 9.6** and **19.4, 19.8, 20.0**, at −13.8 to −15.9 % each.
- Over the layers that carry the gap, by class: **skin −65.80 mm³ (−10.8 %)**, wall −1.8 %,
  sparse +1.4 %.

Those are precisely the **ten layers** this entry already names — 9.0–9.8 and 19.2–20.0, five either
side of the equator — where `floor(n · layer_height · slope / width)` gives 0 beads and the
reference still lays one. So the sphere has **no unexplained cause left**: its −10.7 % became −0.43 %
with the rule, and the residual is the cutoff that was deliberately not fitted.

**What closing it would take**, stated so it is not re-litigated: the reference fills where
`n·lh·slope / w` is about **0.70** and does not where it is **0.65** (z = 9.6 against z = 10.0, its
own numbers), so its cutoff is somewhere in that band and is not a whole-bead quantisation of this
engine's form — `floor` is too strict and `round` would fill the equator, which the reference leaves
empty. A rule that reproduces both is a different construction, not a constant, and it is the only
thing standing between this shape and parity.
## Internal bridges: the rule, and why the obvious implementation is wrong

**Started 2026-12-06, reverted the same hour, and the reasons are worth more than the code would
have been.** The cube's −1.7 % against the reference is mostly one layer, and `docs/PARITY-BACKLOG.md`
already names it: *"detect a bridge whose support is infill rather than air, and give it the bridging
flow and direction; the external bridge path exists"*. The measured gap, from the layer table in
`docs/ORACLE.md`:

| z = 19.20 of a 20 mm cube | this engine | reference |
| --- | --- | --- |
| class | `Top surface` | **`Bridge infill`** |
| path | 842.0 mm | 711.9 mm |
| plastic | 64.49 mm³ | **91.43 mm³** |

so the reference prints that layer **wider apart and 41 % heavier**, not merely with a different
label.

**What was tried.** `MaskCache::sparse_below_bits` plus a post-pass that re-tagged `Kind::Solid`
lines whose midpoint lies over sparse fill as `Kind::Bridge`, mirroring `mark_top_skin`. Two
versions of the mask, both wrong, and both caught by the crate's own tests within a minute:

1. `bits(k-1) & !solid_bits(k-1)` — six tests failed. `solid_bits` is the *window* classification
   and knows nothing about the layers this engine prints solid for their own reasons: under the
   area threshold, or on a `solid_every` band. A forced-solid layer read as sparse and the layer
   above it was turned into a bridge for no reason (`a_layer_below_the_area_threshold_is_filled_solid`
   is the test that says so).
2. `sparse_own_bits(k-1, …)` — still six. It is the classification the *fill* uses, but it is
   still not the question being asked.

**Why it needs a design, not a helper.** A solid cell can be solid for three unrelated reasons, and
only one of them is a bridge:

- it is **bottom skin**, resting on the layer under the part — not a bridge;
- it is an **interior top-skin layer**, resting on solid skin below — not a bridge;
- it is the **first solid layer of a solid region whose support below is sparse** — that one is.

The mask has no way to tell the third from the others, and both failed attempts are exactly that
confusion. The rule needs the solid *region* to be classified as a region — its first layer against
its support — which belongs where the solid region is planned, not in a per-cell mask after the
fact. That is a change in the planning loop with the bridge geometry attached to it, and doing it at
the end of a long session would have been the fifth guess of the day.

**The target for whoever takes it**, in the reference's own numbers: 711.9 mm of path at ~0.64 mm
width and ~0.56 mm spacing over the 400 mm² layer, 91.43 mm³, against this engine's 842 mm at 0.4
and 64.49 mm³. HFW's bridge machinery (`BridgeParams`, `Kind::Bridge`, the external-bridge path at
`crates/infill/src/lib.rs`) already prints wider, sparser beads; it needs to be pointed at this case
and the width/spacing checked against the reference rather than invented.

Closing it is worth the cube's −1.7 % → about −0.5 %.
## The torus's +3.4 % is one extra wall loop per side in six bottom layers

**Found 2026-12-06** with `scripts/oracle.py --layers`, which is the tool this needed: the total
said +3.4 % and nothing about where. The layer table put it in **six layers, z = 0.6 … 1.6**, and
the median layer of the whole torus is **+0.02 mm³** — the rest of the part is exact.

| z | HFW wall path | HFW wall mm³ | ref wall path | ref wall mm³ |
| --- | --- | --- | --- | --- |
| 0.20 | 339.8 | 21.58 | 306.2 | 25.04 |
| 0.40 | 473.2 | 32.31 | 486.6 | 40.45 |
| **0.60** | **637.9** | **43.29** | 474.8 | 40.44 |
| **1.00** | **637.6** | **42.99** | 471.3 | 32.27 |
| **1.60** | **632.7** | **43.23** | 464.4 | 32.27 |
| 2.00 | 479.4 | 32.43 | 465.4 | 32.27 |
| 3.00 | 504.0 | 32.26 | 467.9 | 32.27 |

Above z = 2 the two agree to 1.7 % on path and 0.5 % on plastic. In the band, HFW lays **~640 mm
of wall where the reference lays ~470**, and the extra 170 mm is **one loop per side**: at z = 1.2
the wall material sits at four distinct radii on the outside — 13.25, 13.65, 14.05, 14.45, beads of
~85 mm each — against the reference's three at 13.8, 14.2, 14.5.

**The probe, so this is reproducible and not a story:** bucket every wall segment (`Outer wall`,
`Inner wall`, `Perimeter`, `External perimeter`, `Internal perimeter`, `Overhang perimeter`) by its
mid-radius from the slice's own bounding-box centre, in 0.1 mm bins. Three peaks above z = 2, four
in the band. The reference has three in both.

**Why this band.** It is where the tube's radial section is narrowest, so the outer and inner
boundary of the annulus are closest and the third loop's bead has the least room. HFW's ladder
narrows beads to fit (DECISION-17) rather than dropping a loop, and here it does something D125's
measurements did not cover: it finds room for a **fourth** loop. The bar sweep that D125 fixed is
0.46–3.2 mm of solid strip, not a thin *annulus*, and an annulus is the case where adding a loop is
tempting because there is material on both sides.

**Not fixed here, deliberately.** The change is in the wall pass's loop count, which every shape in
the panel depends on; it needs the bar sweep and all four oracle shapes re-run against it, and that
is a session's work, not the end of one. What this entry buys is that the next session starts at a
rule with a number attached instead of at "the torus is heavy".

Closing it is worth **+3.4 % → ~0 %** on the torus, which would put every attributable shape in the
panel inside 1 % of the reference.

### Correction, same session: "one extra loop" is not what the data says

The entry above says HFW prints a fourth loop per side. Checking it against the planner's own
report and against the per-`;TYPE:` radii split does not support that, and the check found something
unreconciled instead:

- `hfw-cli fixtures/torus.stl --z 1.2 --svg` reports **"2 contours … 6 walls, 0 middle, … Wall loops
  3"** — three loops per boundary, which is what the reference prints too.
- The G-code at the same layer splits by `;TYPE:` and radius as: `Outer wall` 162.0 mm at radii
  **9.4 and 14.5** (the two boundaries), `Inner wall` 474.5 mm at radii **9.8, 10.0, 10.2, 10.4,
  10.6, 10.8** and **13.3, 13.7, 14.1**. The reference at the same layer: `External perimeter`
  160.4 mm at 9.4 and 14.5, `Perimeter` 302.7 mm at **9.8, 10.2** and **13.8, 14.2**.

So the spacing is the finding, and the count is not: on the hole side HFW's wall band is built from
radii **0.2 mm apart**, the reference's from **0.4 mm apart**. Six thin loops and three thick ones
cover the same 1.2 mm of wall, which is why the path is 1.36× but the *plastic* should be the same —
and it is not, it is 1.33×, so each thin loop is depositing about as much per millimetre as a full
bead would. That is the defect to chase, and it is a **flow-per-bead** question, not a loop-count
one.

**What is still unexplained, and is the next probe:** the planner says six loops and the G-code's
radii say nine positions of wall material on a surface that is rotationally symmetric. Either loops
are being **chained** into one path without a travel (the run lengths support this — 177.4 mm and
141.5 mm are two-loop runs, and 177.4 + 141.5 + 92.5 + 83.6 + 67.1 + 63.4 = 625.6 mm over 6 runs),
or the wall band is being laid twice. The measurement that settles it is the SVG of the layer, which
the CLI already writes: 762 path elements, and the loop chaining is visible in it.

**The numbers that are settled**, and they are enough to work from: the six layers, the +33 % plastic,
the +36 % path, the 0.2 against 0.4 radial spacing, and that the reference is unchanged through the
band while HFW doubles its excess there.

### Settled: four loops per boundary where the profile asks for three

The two earlier paragraphs in this entry are wrong in their mechanism (one said "a fourth loop per
side" from a radius reading, the next said the finding was spacing and flow-per-bead). What the
layer actually contains, measured four ways:

**1. The wall sweep at z = 1.2**, `--walls` against `--perimeters`, same profile:

| walls | HFW wall path | reference wall path | ratio |
| --- | --- | --- | --- |
| **1** | **323.1 mm** | **159.2 mm** | **2.03** |
| 2 | 480.3 | 311.5 | 1.54 |
| 3 | 636.5 | 463.1 | 1.37 |
| 4 | 793.8 | 613.5 | 1.29 |

Each *additional* wall adds ~157 mm to HFW and ~152 mm to the reference — the increment is right.
**The floor is doubled**: at one wall HFW lays two loops where the reference lays one. An annulus
has two boundaries, so one wall is ~150 mm; the reference's 159.2 is that, and HFW's 323.1 is two
loops on each boundary.

**2. The radii, from the G-code at `--walls 3`:** HFW's outer side carries wall material at
r = 13.35, 13.75, 14.15, 14.55 — **four loops, 0.4 apart**. The reference carries three, at 13.8,
14.2, 14.5. Same on the hole side.

**3. The bead widths are normal**, so this is not over-extrusion: per loop, HFW deposits 0.352–0.356
mm of width against the profile's 0.4 and the reference's ~0.345. The extra loop is an extra loop.

**4. It is confined to the band.** At z = 2.0 the same slice gives 479.4 mm against 465.4 — one
loop count apart by nothing. The extra loop appears only in z = 0.6 … 1.6, where the annulus is
narrowest.

**Where it is not, and the next probe.** The planner's own single-layer report says `Wall loops 3`,
and both loop generators bound their count by the profile — `poly.rs` offsets the region once per
wall, `beads.rs` clamps `count` to `p.walls`. Eight loops from two contours therefore come from
somewhere outside both bounds, and the cheapest way to find it is to make the *full* slice print the
same wall statistics the single-layer path prints (`Wall loops N, gap strands M`), instead of
inferring the count from the G-code. If that says 3, the writer is duplicating; if it says 4, a
generator is running one extra.

**Cost if it is unfixed:** +33 % wall plastic on those six layers, which is the torus's entire
+3.4 %.

### Resolved: it was `extra_perimeters`, a default, not an algorithm

**2026-12-06.** The extra loop is real, and it is a setting. `crates/engine/src/lib.rs:1488` builds
`steps_out` from `settings.extra_perimeters` and line 1548 adds one wall on every layer where more
than 5 % of the area sits over air. That is PrusaSlicer's *legacy* `extra_perimeters`, and:

- **this engine defaults it to `true`** (`crates/config/src/lib.rs:1284`),
- **PrusaSlicer defaults it to `false`** (deprecated upstream),
- and the oracle never held it equal — so every torus comparison in this entry's history was two
  different prints, which is exactly what `docs/ORACLE.md` and D128 exist to prevent.

With `extra_perimeters = 0` on the engine side, matching the reference:

| shape | HFW mm³ | reference mm³ | before | after |
| --- | --- | --- | --- | --- |
| **torus** | 2330.2 | 2328.1 | +3.4 % | **+0.1 %** |
| cube | 3251.0 | 3307.6 | −1.2 % | −1.7 % |
| sphere | 4919.7 | 4990.3 | −0.43 % | −1.4 % |

The torus's band is gone with it: the worst layer is z = 1.6 at +7.4 mm³ instead of +18.3, and the
median layer is −0.08 mm³. The cube and sphere get slightly *worse*, because extra perimeters were
masking a real deficit on their stepped layers — which is a useful correction in itself: the honest
panel under held-equal settings is cube −1.7 %, sphere −1.4 %, torus +0.1 %.

`scripts/oracle.py` now carries a `HELD_EQUAL` table and forces `extra_perimeters = 0` on every run,
so this cannot recur silently.

**Open decision, not a bug:** whether this engine should keep defaulting `extra_perimeters` to `true`.
It fills sloping walls better than the reference does, and it also means a user's print differs from
anything the reference would produce unless they set it. The panel is now honest either way, because
the oracle pins it; the default is a product question and is recorded as one.
## `ensure_vertical_shell_thickness = enabled` — measured, rule recovered, fixed

**Measured 2026-12-06. The last known gap on the panel, and the rule behind it is now known.**
`fixtures/sphere.stl`, the oracle's settings, the same profile with only this key changed:

| | HFW | PrusaSlicer |
| --- | --- | --- |
| `disabled` | 1803.1 mm | (not measured) |
| `partial` | 1842.0 mm | 1854.62 mm — **−0.7 %** |
| `enabled` | **1842.0 mm** | **2074.72 mm** — **−11.2 %** |

`partial` and `enabled` give the *same number*, which is what `crates/infill` says in its own
words: both return `(top_layers, bottom_layers)` from `window()` and only `Disabled` differs. The
reference charges **220.1 mm** for the difference. That is the whole of the sphere's oracle gate.

### What the reference actually does, read off the toolpaths

Per layer, from the G-code of the two reference slices (`;TYPE:Solid infill` segments, grouped by
radius from the layer's own centre):

- **z = 0.2 – 9.8: filled.** The solid is a set of **concentric rings just inside the perimeters**,
  never a filled disc. At z=8.00 that is *one* ring at r = 12.00 of r_out 12.01…13.01 — 127 segments,
  82.7 mm, which is the circumference (2π·12 = 75.4 mm) — a single bead.
- **z = 10.0 – 19.0: empty.** Both settings, no solid infill at all.
- **z = 19.2 – 29.8: filled**, again in rings, more of them as the dome flattens.

The ring count is the rule, and it fits every layer measured:

    rings = floor( top_layers · layer_height · |dr/dz| / extrusion_width )

| z | rout | \|dr/dz\| | N·lh·s | N·lh·s/w | rings measured | depths from edge (mm) |
| --- | --- | --- | --- | --- | --- | --- |
| 4.0 | 8.89 | 1.02 | 1.02 | 2.5 | 2 | 0.0, 0.4 |
| 8.0 | 12.01 | 0.51 | 0.51 | 1.3 | 1 | 0.0 |
| 9.6 | 12.79 | 0.37 | 0.37 | 0.93 | 1 | 0.0 |
| **10.4** | 13.6 | **0.31** | 0.31 | **0.77** | **0** | — |
| 20.0 | 12.99 | 0.36 | 0.36 | 0.90 | 1 | 0.0 |
| 23.2 | 11.47 | 0.68 | 0.68 | 1.7 | 2 | 0.0, 0.5 |
| 26.4 | 8.67 | 1.23 | 1.23 | 3.1 | 2–3 | 0.2, 0.7 |
| 28.8 | 5.02 | 2.64 | 2.64 | 6.6 | 5 | 0.0, 0.5, 1.0, 1.5, 2.0 |

So the rule in words: **the solid skin is `top_layers` layers thick measured perpendicular to the
surface**, which on a layer of slope `|dr/dz|` is a horizontal band of `N·lh·s` mm, laid down as
whole beads from the perimeter inward and **dropped entirely when the band would be less than one
bead**. The empty band 10.0–19.0 is the equator, where the wall is near-vertical and no skin is
needed; the cutoff at z=9.8/10.0 is exactly where `N·lh·s/w` crosses 1.0, which is a coincidence
worth noting because it is a free check on the formula.

### Two hypotheses the data killed, so nobody re-runs them

1. **"Dilate the neighbouring layer and subtract"** — `solid = own − ⋃ⱼ dilate(mask(k±j), (N−j)·lh)`.
   Dies immediately: below the equator the sphere *widens upward*, so the layer above dilated by
   anything still contains the current layer, and the operator predicts **zero** solid at z=8, where
   the reference lays a ring. The same holds for the below-side with `j·lh`.
2. **"Tighten `SkinGrid::solid_bits`"** — its column test (`AND` over the window on both sides)
   is already the ensure-all shape, and it does produce a band at z=8 — of **0.41 mm**, entirely
   inside the 1.2 mm of perimeters, which is why HFW's extra solid is invisible. `partial` is
   −0.7 % *because* of that test; changing it breaks a fixture that is level.

### The implementation

The band width is a **distance from the layer boundary**, so it wants an inward offset, not a
column test, and `hfw_walls::offset_region` already does the geometry (`inset_region` uses it).
Sketch: for layer k and side s (top/bottom), estimate `slope` locally from the window (the height
field implied by the neighbouring masks, or, as a first cut, from the layer's own bounds against
the layer `N` away), compute `w_band = floor(N·lh·slope / extrusion_width) · extrusion_width`,
and add `own − offset(own, −w_band)` to the solid mask, on the `Enabled` path only.

**Acceptance, all four, and the first one is a per-layer table, not a total:**

1. Sphere `enabled` **within 3 %** of 2074.72 mm, *and* the per-layer solid runs are non-zero on
   the same layers the reference fills (1.4–9.8, 19.2–29.8) and zero on 10.0–19.0.
2. Sphere `partial` unchanged at **1842.0 mm**.
3. Cube and torus unchanged at their `partial` numbers.
4. The settings surface's row flips `partial` → `applied` in the same commit — a row that says
   `partial` while behaving as `partial` is honest; one that says `applied` while behaving as
   `partial` is not.


### Result, same session

`MaskCache::solid_bits_shell` (with `shell_band`) lays the band as an **inward offset of the
layer from the inner wall edge** — `offset_region` twice, and the ring between the two — and
`solid_bits_for` selects it on the `Enabled` path only. `InfillParams` gained `layer_height`
(0.2 by default, set from `cfg.layer_height` by the engine), because the band is a number of
*layers* and turning that into millimetres needs the height of one.

| sphere | before | after | PrusaSlicer | |
| --- | --- | --- | --- | --- |
| `disabled` | 1803.1 | 1803.1 | — | unchanged |
| `partial` | 1842.0 | **1842.0** | 1854.62 | −0.7 %, unchanged |
| `enabled` | 1842.0 | **2065.9** | 2074.72 | **−0.43 %** |

Cube 1359.3 and torus 877.3 are unchanged, because they are measured on the `partial` path.
The gate ran: 708 tests, 707 passed, 1 failed (the engraving test, pre-existing).

**What still differs, stated so it is not mistaken for equal:** on a per-layer check against the
reference's own `Solid infill`, HFW is empty on **ten layers the reference fills** — z = 9.0–9.8
and 19.2–20.0, five either side of the equator. That is where `floor(n·lh·slope/w)` gives 0 and
the reference still lays one bead, i.e. its cutoff sits slightly below one bead rather than at it.
The trade was made deliberately: moving the threshold down to capture those ten layers also fills
the equator band (z = 10.0–10.6), which the reference leaves empty, and no constant was fitted to
one sphere to do it. The remaining −0.43 % is that trade. The top six layers of the reference are
also labelled `Solid infill` where HFW writes `Top surface`, which is the classifier artefact
`docs/ORACLE.md` warns about and not a difference in plastic.

### CPU, measured with perf on an idle machine

`perf stat -e instructions:u` is the only instrument that works on this machine: five runs of the
same binary spread **0.016 %**, where user time spread 3 % and wall time spread 80 % earlier in the
day under load. Measured for this change, sphere slice, load average 0.6:

| build | instructions | filament | instructions per mm |
| --- | --- | --- | --- |
| `68859a1`, before the band | **10.571 G** | 1842.0 mm | 5.74 M |
| `215f600`, the band | **13.413 G** | 2065.9 mm | 6.49 M |

So the slice costs **+27 % instructions and +19 % user time (2.17 s → 2.61 s)**, and that is
*not* a regression in the geometry: the reference's own answer to this setting is 12 % more
plastic, and 27 % of the total is what 12 % more plastic plus a denser solid-class path costs.

[Showing lines 1-837 of 846 (50.0KB limit). Use offset=838 to continue.]

---

*The three entries below were destroyed by a line-number splice in commit `c07755b` and restored verbatim from `cb1e592` on 2026-12-06. The splice replaced a range of lines that had shifted since the numbers were taken — the first recovery attempt then quoted `a78df7e`, which is one commit too new and does not have them, which is why the note appeared before the entries did. The register is edited by matching text now, never by position.*

## `ensure_vertical_shell_thickness = enabled` prints the `partial` result

**Measured 2026-12-06.** This is what the sphere's −10.7 % against libslic3r actually is. The
symptom was "the sphere deposits 10.7 % less plastic than PrusaSlicer", and the per-class split
pointed at "skin", which is a classifier artefact: ORACLE.md already warns that a line's class
differs by design between slicers. Per **layer**, HFW and PrusaSlicer agree to 0.1 % on a sphere's
middle (layer 12.00: 15.92 mm against 15.90 mm) and disagree by 3–5 mm on the layers where
PrusaSlicer emits a class HFW never emits — `solid infill` on a layer that is not a top surface.

The cause is one setting. PrusaSlicer 2.9's `ensure_vertical_shell_thickness` takes
`disabled` / `partial` / `enabled`, and on a sphere:

| slice | filament |
| --- | --- |
| PrusaSlicer, `ensure_vertical_shell_thickness = enabled` (its default) | 2074.72 mm |
| PrusaSlicer, `= partial` | **1854.62 mm** |
| HFW, setting left at its default (`enabled`) | **1842.00 mm** |

So HFW's `enabled` is 11.2 % light against the reference's `enabled`, and 0.7 % light against the
reference's **`partial`** — which is the semantics it actually implements. `crates/infill` says so
in its own words: `VerticalShell::Partial` and `VerticalShell::Enabled` both return
`(top_layers, bottom_layers)` from `window()`; only `Disabled` differs. The surface's row already
declares `"status": "partial"` and explains why, and `docs/ROADMAP.md` §4 already lists this as one
of the seven remaining ledger rows. **What was missing was the number**, and this is it.

`enabled` upstream means: fill solid wherever the shell above a layer is not yet `top_solid_layers`
thick, region by region — a decision that needs the layers above, not just whether the next one is
empty. On a dome that makes most of the shell solid; HFW's window test leaves it sparse.

The same configuration makes the **torus** the other way round: against `partial` HFW lays 939.5 mm
where PrusaSlicer lays 858.95 (+9.4 %), so a thin curved section is over-filled. That is a second
defect and it is now the largest deviation in this comparison, so it should not be hidden behind
the sphere's.

Reproduce:

```
cd ~/dev/HFW
sed 's/^flow *=.*/flow = 1.0/' profiles/voron_klipper.cfg > /tmp/oracle_profile.cfg
./target/release/hfw-cli fixtures/sphere.stl --profile /tmp/oracle_profile.cfg --walls 3 \
    --layer-height 0.2 --density 0.15 --skin-top 5 --skin-bottom 4 --pattern rectilinear \
    --gcode /tmp/hfw.gcode
prusa-slicer --export-gcode --output /tmp/prusa.gcode --layer-height 0.2 \
    --first-layer-height 0.2 --fill-density 15% --fill-pattern rectilinear --perimeters 3 \
    --top-solid-layers 5 --bottom-solid-layers 4 --extrusion-width 0.4 \
    --first-layer-extrusion-width 0.4 --skirts 0 --brim-width 0 --ensure-vertical-shell-thickness 0 \
    fixtures/sphere.stl
```


## Engraved text removes less than a millimetre of filament (open, pre-existing)

**Found 2026-12-06** because it fails the workspace tests on `main`:

```
cd ~/dev/HFW
cargo test --release -p hfw-capi --test abi text_crosses_the_abi
```

```
engraving 3 letters removed 0.6 mm of filament from 1144.3 mm
panicked at crates/capi/tests/abi.rs:1819: engraved text removed nothing
```

The test slices a cube, then adds a text prism as a **negative volume**, and requires at least
1.0 mm less filament. 0.6 mm is less, and it is not zero — so the engraving reaches the plate and
removes something, just not the amount the three letters should take from a 20 mm cube's top face.
Two candidate causes, neither measured yet: the negative volume is being thinned by the region
boolean before it reaches the planner, or the top solid layers are re-laid over the engraving (a
0.2 mm deep pocket in a 1 mm solid shell leaves the skin pass one layer of material to put back).
Confirmed not caused by DECISION-17: the same 0.6 mm reproduces with that change stashed.

**Re-measured 2026-12-06 while running the gate for a documentation commit, and the sign flipped:**

```
engraving 3 letters removed -0.4 mm of filament from 1144.3 mm
panicked at crates/capi/tests/abi.rs:1819:
  engraved text removed nothing: 1144.3272 mm before, 1144.7717 mm after
```

So the engraving now *adds* 0.44 mm, where the entry above records it removing 0.6 mm. Nothing in
the engraving path changed between the two runs; the infill's join walk did (that commit is in this
same session). The swing is 1.0 mm on 1144.3 mm — 0.09 % — which means the quantity this test
calls "what the engraving removed" **is inside the noise of the infill walk**, and neither 0.6 nor
−0.4 is a measurement of the engraving. The test is right to fail; its diagnosis is not "0.6 mm is
too little", it is "the difference between two whole-plate filament totals is the wrong instrument".
The next step for this bug is to measure the engraving directly — the pocket's volume off the
planned toolpaths, or `--svg` of the layer that crosses the text — not two totals subtracted.

**Instrument, 2026-12-06: it cannot be reached from a shell.** `hfw-cli` has no text or
negative-volume option, so the only path to this defect is the C ABI the test already uses. The
replacement instrument is therefore a **Rust test**, not a script: slice the cube with and without
the text volume and compare the **layers the text occupies** — the pocket should be a deficit on
exactly those — instead of two whole-plate totals. Until that exists, the numbers here are the only
ones there are, and they are noise.


## The bar table was too coarse: four widths mis-filled, and the fix is per-vertex

**Found and fixed 2026-12-06.** The fix is `DECISION-17`; the numbers below are the record of what
it closed.

**Found 2026-12-06** while looking for the next wall defect. The pinned test sweeps eight widths
(0.46, 0.8, 1.0, 1.1, 1.2, 1.4, 2.0, 2.4) and all eight pass. A finer sweep — 0.46 to 3.2 mm in
0.1 mm steps — finds four that do not:

```
cd ~/dev/HFW
cargo test --release -p hfw-walls --test field_beads -- --ignored --nocapture what_each_mode_covers_on_a_bar
```

| bar | holds | `Mode::Hfw` lays | ratio | what it means |
| --- | --- | --- | --- | --- |
| 1.5 mm | 60.00 mm² | 63.84 | **106.4 %** | 1.6 mm of bead in 1.5 mm of wall |
| 1.7 mm | 68.00 mm² | 64.16 | **94.4 %** | 0.1 mm strip left unprinted |
| 2.2 mm | 88.00 mm² | 95.52 | **108.5 %** | 0.19 mm of double material |
| 3.2 mm | 128.00 mm² | 119.94 | **93.7 %** | 0.2 mm strip left unprinted |

The other sixteen widths are within 1.2 %. `every_bar_is_covered_by_its_own_beads` pins the eight
that happen to be right, which is why the rule it enforces passed while the rule itself was wrong:
the test was pinned to the widths that had been fixed, not swept across the widths a wall can be.
The ignored diagnostic now sweeps all twenty, so the next session sees them at once.

**Two coupled causes, both measured.**

1. **A loop is emitted where its bead does not fit.** The drop test uses
   `room = w_max - width` (0.2 mm at 0.4 mm beads) on the eroded ring's fold test. A loop's bead
   is one width centred on the eroded boundary, so two loops facing each other across a strip
   overlap exactly when the strip is narrower than **one bead**. A 1.5 mm bar erodes to a 0.3 mm
   strip that survives a 0.2 mm floor, so both sides print 0.4 mm beads into it: 1.6 mm of bead,
   +6.4 %. The correct test is `strip < width`, and the strip is the eroded ring's own width —
   measurable as twice the largest inset the ring survives.
2. **Dropping the loop is not enough, because the gap pass does not pick up what is left.**
   Implemented as an experiment, the strict test fixed 2.2 mm (108.5 % → 99.7 %) and broke four
   others: 0.8 mm 100 % → 73 %, 1.5 mm 106.4 % → 92.8 %, 1.6 mm 100 % → 86.8 %, 2.4 mm 100 % →
   91.6 %. What is left behind is a strip of 0.6–0.8 mm, which is the case the entry above already
   records ("A wall between whole beads was over-filled…"): one gap strand covers at most
   `w_max` = 0.6 mm and the lane pass only splits a piece wider than that, so a 0.7 mm strip is
   printed as 0.6 mm and 0.1 mm of wall is lost. **The two changes have to land together**; either
   alone trades over-fill for under-fill. That is why the experiment was reverted, not shipped.

**The fix, in the shape that closes all four.** Not the loop drop alone: give the innermost loop on
each side a bead width that meets its opposite number exactly. If the eroded strip is `h` and the
nominal width is `w`, the two beads overlap by `w - h`, so each should be `(w + h) / 2`:

| bar | h | beads per side | total |
| --- | --- | --- | --- |
| 1.5 mm | 0.3 | 0.4 + (0.4+0.3)/2 = 0.4 + 0.35 | 1.5 exactly |
| 1.7 mm | 0.5 | 0.4 + 0.45 | 1.7 exactly |
| 2.2 mm | 1.0, capped at `w` | 0.4 + 0.4 + 0.4 | 2.4 > 2.2: needs the drop, not the widening |
| 3.2 mm | 0.8 | 0.4·3 + 0.6 | 3.2 exactly |

`Line.width` is already per-vertex and the writer already interpolates flow along it, so the
output side needs nothing. `h` must be measured **per vertex, not per ring**: a ring's narrowest
point is not the whole ring's width, and using it would shrink an entire loop because one corner of
it is tight — which is why the ring-level version of this experiment was reverted too. That is
Arachne's `Distributed` strategy, and it is the same missing piece `docs/WALLS-SKELETON.md` phase 4
names — reached this time from a measurement rather than from the design document.

**Cost, if it is done as one change**: the pinned test's bar list becomes the sweep (20 widths);
the gap pass's lane floor has to accept two lanes down to `w_max`; and every number that carries a
pinned value — Benchy 3614.6 mm, cube 1138.6 mm, the three fixture ratios (1.0070 / 1.0037 /
1.0151), the Benchy's z = 10.8 wall vertex count (504) — is re-measured in the same commit.

### Fixed: all three landed together

`poly::bead_widths` measures the eroded strip at every vertex of every offset ring and gives the
bead `(w + h) / 2` wherever that strip is narrower than the gap pass can print; the gap pass now
keeps a measurement up to two beads instead of capping it at one, so a 0.6–0.8 mm remainder gets
two lanes; and a ring whose whole strip is under the printable floor goes to the gap pass instead
of printing two beads thinner than the profile allows. `DECISION-17` is the reasoning.

| bar | before | after |
| --- | --- | --- |
| 1.5 mm (60.00 mm²) | 63.84 (106.4 %) | **59.94 (99.9 %)** |
| 1.7 mm (68.00) | 64.16 (94.4 %) | **68.10 (100.1 %)** |
| 2.2 mm (88.00) | 95.52 (108.5 %) | **87.89 (99.9 %)** |
| 3.2 mm (128.00) | 119.94 (93.7 %) | **127.28 (99.4 %)** |

The pinned test is now the sweep — 0.46 to 3.2 mm in 0.1 mm steps, 28 widths — and the worst error
anywhere in it is 1.2 % (0.46 mm, at 98.8 %). `a_wall_a_whole_number_of_beads_thick_does_not_print_one_twice`
and the rest of `field_beads`'s eleven tests still pass.

Every pinned number was re-measured in the same change and none moved: Benchy 3614.6 mm
(240 layers), cube 1138.6 mm, the three oracle totals (−1.7 % / −3.3 % / −10.7 % against
PrusaSlicer, so the ratios are unchanged), and the Benchy's z = 10.8 plan at 504 wall vertices and
7 gap strands. Slice CPU on the Benchy is 7.465 s (median of five `time` user runs) against the
7.32 s recorded after the previous change, +2.0 % and inside the 10 % budget — the extra work is
one segment index and one ray per ring vertex per loop.

`cargo test --release --workspace` is **705 passed, 1 failed**; the failure is
`hfw-capi --test abi::text_crosses_the_abi_and_engraving_removes_material`, which reproduces with
this change stashed (it wants 1.0 mm of filament removed by engraving and measures 0.6 mm), so it
is a separate live defect and is left open here.

