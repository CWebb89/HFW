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
corner of the cabin. The wall offset's own erosion produced more of them (up to 3.1 mm long) and
those are gone too.

**Fix.** `crates/kernel/src/offset.rs` cleans every ring it returns: `without_spikes` drops a vertex
whose neighbours' ends land back within `MIN_SEGMENT_MM` of each other — zero width, whatever the
length — and `without_micro_edges` collapses runs of segments shorter than 5 µm, which are the same
defect before it has grown. Both are measured (see the staircase entry below), and the closing of a
smooth circle now returns **exactly the points it was given**.

**Still open**: the *paths* at layer 54 still contain a 180° turn between drawable beads. The
diagnostic names it `(-6.0628,-6.1133) -> (-2.9444,-6.2866) -> (-6.0619,-6.1127)`: three millimetres
out and back, ends 1.1 µm apart. It is a sliver created *after* the kernel — by `poly::ladder`'s
`without_bead` or by `simplify`'s closed-ring pass, which anchors at the ring's first point and never
looks at the segment that closes the loop — and it is the same defect the staircase entry counts.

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
bead's width, which is what the preview skips below):

| stage | drawable turns > 60° |
| --- | --- |
| sliced section | 24 (the model's corners) |
| region after closing | 16 |
| kernel offset −0.4 mm | 26 |
| wall paths as planned | **82** |

So the *planner* amplifies corners 3.4× between the section it was given and the paths it emits,
which is 58 extra sharp corners a layer, and two per sliver. Two mechanisms were found and one is
fixed:

1. **Fixed, 2026-12-07**: the integer offsetting returned runs of vertices a few microns apart —
   1 nm to 2.5 µm — wherever it came back to where it started. A segment with no direction has no
   normal, so the next offset turned each run into a needle: the closing left **two 0.049 mm
   out-and-backs per layer** on the Benchy (exactly `2 × slice_closing_radius`, at the two places the
   seam puts the perimeter's ends) and the wall offset left more, up to 3.1 mm long. Both are gone
   (`MIN_SEGMENT_MM`, `without_spikes` in `crates/kernel/src/offset.rs`). Measured: closing a
   256-point circle of radius 15 mm by 0.049 mm now returns **exactly its own points**, the sphere's
   wall paths have **zero** sharp joints, and the material ratios moved towards 1.0 on all three
   fixtures (cube 1.0070 unchanged, sphere 1.0082 → 1.0041, torus 1.0220 → 1.0107).
2. **Not fixed**: the erosion still emits slivers where a thin neck pinches, and the two sides of
   each sliver are two of the 58. The next number to move is the 26 → 82 amplification; the
   instrument is the same diagnostic, and the likely place is `poly::ladder`'s `without_bead`
   bookkeeping plus `simplify`'s closed-ring pass, which anchors at the ring's first point and never
   examines the segment that closes the loop.

**Why it matters**: no renderer can draw a sliver smoothly, and a wall whose nozzle reverses
direction deposits material twice in one place.
