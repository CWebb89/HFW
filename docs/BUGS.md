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
Per millimetre of filament the engine is 13 % dearer, which is the solid/sparse mix and nothing
else.

**The obvious optimisation was tried and is a dead end.** Two polygon offsets per layer looked
like the cost, so the band was rebuilt on the file's own `chamfer_cells` distance field. It
measured **13.28 G — 1 % cheaper, not cheaper in any useful sense — and lost 0.8 % of the sphere's
total** (2049.0 mm against 2065.9) to cell quantisation at `skin_res = 0.1`. The offsets are exact
and cost the same, so they stayed. Recorded so the next person does not spend an hour there.

Reproduce the whole analysis (30 s each): the two reference slices are

```
prusa-slicer --export-gcode --output /tmp/p-enabled.gcode --layer-height 0.2 \
    --first-layer-height 0.2 --fill-density 15% --fill-pattern rectilinear --perimeters 3 \
    --top-solid-layers 5 --bottom-solid-layers 4 --extrusion-width 0.4 \
    --first-layer-extrusion-width 0.4 --skirts 0 --brim-width 0 \
    --ensure-vertical-shell-thickness enabled fixtures/sphere.stl
```

and the same with `partial`, then group `;TYPE:Solid infill` segments by radius per `;Z:` layer.
HFW's side is `./target/release/hfw-cli fixtures/sphere.stl --profile /tmp/oracle_profile.cfg
--walls 3 --layer-height 0.2 --density 0.15 --skin-top 5 --skin-bottom 4 --pattern rectilinear`.


## The infill walk spent 41 % of the path; it is now bounded by the joins it saves

**Found and fixed 2026-12-06.** The torus's +9.4 % against libslic3r was the shell *walk* that joins
two sparse infill lines into one path to save a retraction. Its budget was `WALK_SHARE = 1.0` of
the fill's **whole path length**, and the code's own comment says why that is wrong:

> it is not worth it on a closed shell, where every line end has a neighbour along the wall and a
> greedy walk chains the whole layer into one long bead around the part.

A torus is exactly that shell. Measured on one layer (z = 4.0, fill at 135°), extruded segments split
by whether they run along the fill or across it:

| | line segments | join segments |
| --- | --- | --- |
| before | 49, 180.8 mm | **130, 126.5 mm — 41 % of the infill path** |
| `infill_anchor = 0` | 18, 148.8 mm | 0, 0.0 mm |

**The fix.** The walk is worth about one spacing of shell per saved retraction, so the budget is now
`WALK_PER_PAIR × spacing × (lines − 1)` — bounded by the number of joins the layer has, not by the
size of the part. The constant was chosen by sweeping it, not by taste:

| `WALK_PER_PAIR` | cube | torus | sphere |
| --- | --- | --- | --- |
| 1.0 | 1326.0 | 853.8 | 1813.7 |
| **1.5** | **1359.3** | **877.3** | **1842.0** |
| 2.0 | 1359.3 | 900.6 | 1842.0 |
| *(before the fix)* | *1359.3* | *939.5* | *1842.0* |
| PrusaSlicer | 1375.12 | 858.95 | 1854.62 |

At 1.5 the cube and the sphere are **byte-identical to before** — their walk never exceeded 1.5
spacings per pair, so the budget only ever bound on the torus — and the torus goes from **+9.4 % to
+2.1 %**. All three shapes now sit within 2.1 % of the reference, where one was 9.4 % out.

Every pinned number, re-measured in the same change:

| | before | after |
| --- | --- | --- |
| Benchy, 240 layers | 3614.6 mm | **3608.9 mm** (−0.16 %) |
| cube fixture, 100 layers (the gate's) | 1138.6 mm | **1138.6 mm** |
| the 28-width wall sweep | all within 2 % | unchanged (walls do not walk) |
| `cargo test --release --workspace --no-fail-fast` | 705 passed, 1 failed | **705 passed, 1 failed** — the same pre-existing `hfw-capi` engraving test |

**CPU cannot be measured on this machine today, and no number is claimed.** The attempt: a
five-run median of 9.09 s appeared against the 7.465 s recorded for the previous build, which would
have been a +22 % regression. An A/B against the parent commit (`WALK_SHARE = 1.0`) then gave a
median of **12.96 s** for the parent against 9.09 s for the change — the opposite conclusion — and
three minutes later the *same* current binary measured **16.07–16.41 s**. Identical binaries, an 80 %
spread, because the load average moved between 1.2 and 6.25 with a stray `orcaslicer_main` (13 %)
and a WebKit process (25 %) running. Every absolute figure in this entry's history is therefore
unverifiable across sessions, and only same-minute A/B means anything. **Re-measure on an idle
machine, two binaries back to back, and take the minimum of five.** Until then the honest statement
is: the change computes a smaller budget and stops walking sooner, which should be cheaper, and that
has not been shown.

## The infill anchor silently turns on zigzag linking: 41 % of the infill path

> **Name corrected, same day.** The mechanism below is `join_shell_ends`, not `link_zigzag` —
> `link_zigzag` is called only for the ZigZag pattern, and the torus was sliced `rectilinear`. The
> numbers stand; the function named in the first commit did not. The entry above records the fix.

**Measured 2026-12-06.** This is the torus's +9.4 % and it is not the anchor's length — it is a
*different behaviour* that the anchor switches on. One layer (z = 4.0, fill at 135°) of
`fixtures/torus.stl`, extruded segments split by whether they run along the fill or across it:

| | line segments | join segments |
| --- | --- | --- |
| `infill_anchor = 600 %` / 50 mm (the default, and PrusaSlicer's) | 49, 180.8 mm | **130, 126.5 mm — 41 % of the infill path** |
| `infill_anchor = 0` | 18, 148.8 mm | 0, 0.0 mm |

130 extruded zigzag links a layer, 126.5 mm long, and the reference lays **none of them** at the
same `infill_anchor = 600 %`. Over the model that is the 149.8 mm of filament — 4.2 mm of E a layer
times 40 layers is 168 mm, against 149.8 measured, so the arithmetic closes to within the layer-to-layer
variation.

**Why this is a defect and not a taste.** `link_zigzag` (`crates/infill/src/lib.rs`) is gated on
`ip.anchor_length()`, so **setting the anchor's length also turns on "connect every infill line to
the next one with an extruded zigzag"**, a different feature with a different cost. Upstream keeps
them apart: its `infill_anchor` controls a stub at the end of a line and nothing else. A user who
sets `infill_anchor` to keep infill from curling at the wall gets 41 % more infill path as well,
and there is no setting that says so.

**What to do — a decision, not a patch.** Connecting infill lines is a real technique (fewer
retractions, no stringing between lines) and it may be right to keep it. Three shapes it could take:

1. **Its own setting**, defaulting off: `connect_infill_lines`, and `link_zigzag` reads that
   instead of `anchor_length()`. Costs one config key and one caller change.
2. **Off until it is measured**: the 41 % is plastic that the print may not want. The reference
   does not do it, and D114's standard is the reference.
3. **On, with its own default**, and *named* in the surface so a user can see it.

Whichever it is, the torus must come back into band: with the links off this engine is −8.1 % on a
torus and −2.7 % on a 13 mm bar against a reference at 858.95 mm.

## Sparse infill: the spacing is right, and the anchor is not held equal

**Measured 2026-12-06.** Three suspects have been eliminated and one has a number. The synthetic
13 mm bar (`/tmp/bar130.stl`: 13 × 40 × 1.0 mm), no walls, no skin, 15 % rectilinear, fill angle
forced to 0 so the lines are countable:

**1. The spacing is exactly right.** 15 horizontal lines at y = 157.34, 160.00, 162.66 … 194.66 —
a pitch of **2.666 mm**, which is `width / density` = 0.4 / 0.15 to the micrometre, on a 40 mm
span. `sparse_spacing()` is not the defect and neither is the line count it produces.

**2. The flow is right.** `section_area` gives perimeters the rounded bead and everything else the
rectangle. Giving sparse infill the rounded bead too — the obvious "fix" — improves the torus
(+9.4 % → +6.1 %) and **breaks the cube (−1.2 % → −4.6 %) and the sphere (−0.7 % → −5.4 %)**. Built,
measured, reverted; the engine is byte-identical.

**3. The anchor is worth 9.6 % on the bar, and the reference was not anchoring at all.**

| 13 mm bar, 5 layers | filament |
| --- | --- |
| HFW, `infill_anchor` at the profile's default | 46.0 mm |
| HFW, `infill_anchor = 0` | **41.6 mm** |
| PrusaSlicer, `--infill-anchor 0` | 42.76 mm |
| PrusaSlicer, its own default | 42.76 mm (unchanged) |

So with anchoring equalised this engine is **−2.7 %**, and the earlier +7.6 % "excess" on the bar
was its anchor against a reference that was not anchoring. Note the reference's own flag changed
nothing: with `--perimeters 0` there is no wall to anchor into, so PrusaSlicer's 42.76 is already
an un-anchored number.

**What this means for the oracle.** `scripts/oracle.py`'s held-equal settings do not name
`infill_anchor`, `infill_anchor_max` or the skin inset, and the two slicers' defaults for them are
not comparable — this engine anchors every infill line into the perimeter, the reference anchors
into the print that is already there. **Three of this session's comparisons were invalid for the
same class of reason** (a profile skirt against `--skirts 0`, an anchor against no anchor, and the
Benchy against PrusaSlicer's own defaults), and each time the apparent defect shrank or vanished
once the settings were actually equal.

**And it is the whole of the torus — but as a behavioural difference, not a settings mismatch.**
A follow-up measurement corrected the first reading. `fixtures/torus.stl`, 3 walls, 15 %, the shell
rule held at `partial` on both sides (the semantics this engine implements):

| | filament |
| --- | --- |
| HFW, `infill_anchor` at the default | 939.5 mm |
| HFW, `infill_anchor = 0` | **789.7 mm** |
| PrusaSlicer, `--infill-anchor 0` | **858.95 mm** |
| PrusaSlicer, its own default | 858.95 mm (unchanged) |

The reference's header for the first row says `infill_anchor = 600%`, `infill_anchor_max = 50`
— **the same defaults this engine carries**. So the *settings are equal*, and the behaviour is not:

| torus, `ensure_vertical_shell_thickness = partial` on both | filament | anchor costs |
| --- | --- | --- |
| HFW, anchor at 600 % / 50 mm | 939.5 mm | |
| HFW, anchor 0 | 789.7 mm | **149.8 mm** |
| PrusaSlicer, anchor at 600 % / 50 mm | 858.95 mm | |
| PrusaSlicer, anchor 0 | 858.95 mm | **0 mm** |

**This engine's anchor deposits 149.8 mm of plastic on a torus; the reference's, at the same nominal
setting, deposits nothing.** That is a real difference in how the anchor is applied, and it is the
torus's whole +9.4 %. It is not a comparison artefact — an earlier reading of this entry said it
was, and the follow-up above corrected it.

**Where it goes wrong, arithmetically.** 149.8 mm of filament is 4 499 mm of path, over 40 layers =
112 mm a layer, against 207 mm of sparse infill a layer: the anchor adds **54 % on top of the infill
it anchors**. The torus has ~2.4 infill lines a layer, so that is ~47 mm of extra path per line, which
is more than half the line itself. An anchor segment at 2.4 mm per end could not produce that. The
suspect is therefore not the anchor's length but the **linking** that carries it — `link_zigzag` in
`crates/infill/src/lib.rs`, whose reach is `1.6 * spacing` and whose gate is `ip.anchor_length()`,
so the whole joining path between consecutive infill lines is charged to the anchor and disappears
when the anchor is switched off. **Next step: count the anchor's moves on one torus layer and separate
"the stub into the wall" from "the join to the next line".**

The anchor itself stays — an infill line that is not anchored at its end curls up at the wall. The
question is why joining two lines costs 47 mm here and nothing upstream.

**Also still true, and cheaper than all of the above:** the list this entry grew out of — cube
−9.2 %, torus +29.2 %, the flow, the spacing, the line count — has had three of its four parts
eliminated by measurement: the spacing is exact (2.666 mm), the flow is correct (its 12 % is
cancelled by the reference's narrower bead), and the line count follows from the anchor.
## Sparse infill is extruded 12 % heavier than walls of the same nominal width

**Measured 2026-12-06, and it is the torus's +9.4 %.** The class split said the excess is sparse
infill (+29.2 % on that class, walls +3.6 %, solid −9.3 %). A synthetic bar says the same thing on
15 lines instead of 40 layers: `6.5 × 40 × 1.0 mm`, no walls, no skin, 15 % rectilinear — this
engine's steady layers are 4.53–4.65 mm of filament against PrusaSlicer's 4.25, **+9.4 %**.

The mechanism is not the line count. It is the **extrusion rate**, measured move by move on one
file, at z = 5.0 of `fixtures/cube.stl`:

| | PrusaSlicer | this engine |
| --- | --- | --- |
| external perimeter / outer wall | 0.02969 E/mm | **0.02969** |
| perimeter / inner wall | 0.02969 | **0.02969** |
| **sparse infill** | 0.02969 | **0.03326** |

`0.03326` is exactly the nominal bead — `0.4 × 0.2 / 2.405` mm² of filament. So **sparse infill is
laid at the nominal cross-section while walls are not**, inside one G-code file, and the reference
makes no such distinction. The ratio is `0.02969 / 0.03326` = **0.893**, and 12 % is the whole of
the torus's +9.4 % once the first-layer skirt is excluded from the comparison (this engine's profile
enables a skirt; the reference run had `--skirts 0`, which is a comparison mistake worth not
repeating).

Two things follow, and the second is the one to fix:

1. Whatever sets a wall bead's flow to 0.893 applies to walls and **not** to infill. `Line` carries a
   `flow` field and `crates/walls`, `crates/infill` both populate it; the writer multiplies by it.
   Find which path leaves sparse infill at 1.0.
2. Until it is found, **every narrow-region comparison against a reference is off by 12 % on the
   infill class**, so the torus, the 6.5 mm bar and the 13 mm bar all read "over-filled" for a
   reason that has nothing to do with how many lines are laid.

**Not a defect in the line count.** On the 6.5 mm bar the path lengths agree (139.8 mm against
143.0 mm at z = 0.6), so the region, the spacing and the pattern are all right.

### The flow was not the cause — an experiment that falsified the claim above

`section_area` (`crates/gcode/src/writer.rs`) gives the corner treatment to perimeters only and the
plain rectangle to everything else, and its own doc comment defends that: skin and infill beads
"merge into their neighbours and fill the region solid", so the rectangle is the right volume.
Giving `Feature::Sparse` the corner treatment too was tried, built and measured:

| | before | with sparse on the bead area | PrusaSlicer |
| --- | --- | --- | --- |
| cube | 1359.3 mm | 1312.0 | 1375.12 |
| torus | 939.5 | 911.3 | 858.95 |
| sphere | 1842.0 | 1754.7 | 1854.62 |

It improves the torus (+9.4 % → +6.1 %) and **breaks the cube and the sphere**, which were −1.2 %
and −0.7 %. So the 12 % flow difference is real but it is *cancelled* on the shapes that were
right, and the thing that varies is the **path length**:

| sparse infill, in filament | HFW | PrusaSlicer | |
| --- | --- | --- | --- |
| cube (wide region) | 440.5 mm | 485.2 mm | **−9.2 %** |
| torus (narrow region) | 275.3 | 213.0 | **+29.2 %** |

With this engine laying the same class 12 % heavier per millimetre, those two numbers mean the
**length** is −19 % on a wide region and **+15 %** on a narrow one. So the defect is the infill
**spacing or anchoring rule**, in `crates/infill` — too few lines where the region is wide, too many
where it is narrow — and the flow constant is a coincidence that hides on a cube. The experiment was
reverted; the engine is unchanged.

## A narrow curved region is infilled ~29 % heavier than 15 % asks

**Measured 2026-12-06.** This is the torus's +9.4 % against libslic3r, and it is **not** walls.
Same settings as the oracle, PrusaSlicer at `ensure_vertical_shell_thickness = partial` (the
semantics this engine implements), filament by class over the whole model:

| class | HFW | PrusaSlicer | |
| --- | --- | --- | --- |
| walls | 556.7 mm | 537.4 mm | +3.6 % |
| solid | 98.4 | 108.5 | −9.3 % |
| **sparse infill** | **275.3** | **213.0** | **+29.2 %** |
| total | 939.5 | 859.0 | +9.4 % |

The control is the cube, a **wide** region: sparse infill 440.5 against 485.2 (−9.2 %) and total
−1.2 %. So the infill rule is right on a large region and wrong on one only a few spacings wide —
the torus's infill band at z = 4 is 8.94 mm minus two 1.2 mm wall bands, **6.5 mm**, against a
15 % rectilinear spacing of `0.4 / 0.15` = **2.67 mm**. That is 2.4 spacings, and this engine lays
about 1.3× the lines it should there.

Ruled out on the way, so they are not re-measured:

- **Not the region.** `hfw-cli fixtures/torus.stl --z 4` reports `2 contours` and `Wall loops 3,
  gap strands 0` — the hole is there and the walls are right.
- **Not the wall clipping.** `--walls 0` gives sparse infill 14.65 mm on that layer against
  10.22 with three walls, so the infill region *is* clipped by the walls.
- **Not the density setting.** Both slicers read `--density 0.15` / `--fill-density 15%`.
- **Not the pattern direction.** Both fill at 135° on that layer.

**Next step, and it is a small one**: a synthetic fixture — a bar `6.5 × 40 mm`, no walls, 15 %
rectilinear — sliced by both, one layer, and **count the infill lines**. HFW should lay
`6.5 / 2.67` ≈ 2–3 lines and the count says whether the extra lines come from an anchor at each
end of every span (which would be right on a long span and wrong when the span count per line is
1) or from the spacing itself. `crates/infill` is where the answer will be.

Reproduce the isolation:

```
cd ~/dev/HFW
sed 's/^flow *=.*/flow = 1.0/' profiles/voron_klipper.cfg > /tmp/oracle_profile.cfg
./target/release/hfw-cli fixtures/torus.stl --profile /tmp/oracle_profile.cfg --walls 3 \
    --layer-height 0.2 --density 0.15 --skin-top 5 --skin-bottom 4 --pattern rectilinear \
    --gcode /tmp/hfw.gcode
prusa-slicer --export-gcode --output /tmp/prusa.gcode --layer-height 0.2 \
    --first-layer-height 0.2 --fill-density 15% --fill-pattern rectilinear --perimeters 3 \
    --top-solid-layers 5 --bottom-solid-layers 4 --extrusion-width 0.4 \
    --first-layer-extrusion-width 0.4 --skirts 0 --brim-width 0 --ensure-vertical-shell-thickness 0 \
    fixtures/torus.stl
```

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

