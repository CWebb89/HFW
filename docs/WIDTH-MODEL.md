# The width model: where the missing 0.043 mm goes

Written 2026-12-15 by a session working on branch `width-control`; saved here so it
does not have to be re-derived. This is the design for DECISION-7's spacing model and
the band-redistribution item in `docs/STATUS.md`.

## The rule

Keep both outside edges fixed. Share the width lost to overlap equally between the
beads, compute the spacing from those *corrected* widths, and use fewer beads if any
would be narrower than `Params::w_min`.

With wall thickness `T` and overlap `D = layer_height * (1 - pi/4)`:

    bead width w = (T + D) / 2
    centre spacing s = (T - D) / 2        for a two-bead wall
    span = s + w = T                      the outside edges are preserved
    w - s = D                             the neighbours overlap by exactly the groove

## The trap this resolves

`0.45708 mm` is the correct spacing **for 0.5 mm beads**, not for the corrected beads.
The original width, the original spacing and the exact outside dimensions cannot all be
retained at once: applying the spacing alone shrinks a 1.0 mm wall to 0.957 mm.

## Worked examples, 0.2 mm layer, D = 0.04292 mm

| | 1.0 mm wall | 0.6 mm wall |
|---|---:|---:|
| Beads | 2 | 2 (unchanged from today's behaviour) |
| Width of each bead | 0.52146 mm | 0.32146 mm |
| First centre | 0.26073 mm | 0.16073 mm |
| Second centre | 0.73927 mm | 0.43927 mm |
| Centre spacing | 0.47854 mm | 0.27854 mm |
| Planned span | 1.00000 mm | 0.60000 mm |

The 0.6 mm wall keeps whatever bead count the engine already produced there; the rule
may not silently change it.

## What it must and must not change

**Must move:** taper wall, towards the model's volume; every affected wall's bead
widths, centres and commanded extrusion.

**Must not regress:** the cube, sphere, torus and cone totals; the thin wall (89.0 mm3,
a single strand with no neighbour to overlap); the outside dimensions.

A straight-pair correction alone will not fix the taper or the excess solid fill; both
need the same width accounting wherever walls share space.

## State on width-control

The straight pair shares the overlap. For an inner pair, the offset from each
outside face already includes overlap with earlier loops. Discount that extra
room when deciding whether to add a middle bead, but use the full span when
sizing the pair. On the rotated 1.8 mm strip the outer beads stay at 0.4 mm,
the inner beads are 0.56438 mm each and no middle bead is needed.

The 0.6 mm strip still takes the separate gap-fill path. The worked example
above is the shared-pair calculation, not a measurement of those gap-fill lanes.

Reproduce the focused checks with `cargo test --release -p hfw-walls --lib <filter>`
for each of `a_rotated_strip`, `outer_loop_`, `mm_wall`, `sharing_a_straight_strip`
and `thick_wall_spacing`. These passed. The gate and the remaining failures
from the spacing trial have not been checked on this state.
