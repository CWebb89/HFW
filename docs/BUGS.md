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

**Not fixed.** The cause is in how the seam's closing segment is emitted (either the last point is
repeated, or the loop is closed by a segment back to a point that is already behind the path). The
next step is to print the seam points for the two chains that spike: their last three and first three
beads, with the loop's start point, and see whether the duplication is at the source path or at the
seam's rotation.
