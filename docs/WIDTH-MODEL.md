# The width model: where the missing 0.043 mm goes

Written 2026-12-14 on branch `width-control`; saved here so it does not have
to be re-derived. This is the design for DECISION-7's spacing model and the
band-redistribution item, now DECISION-41.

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

## State on master (merged 2026-12-14, `cab7f1f`)

The straight pair shares the overlap. For an inner pair, the offset from each
outside face already includes overlap with earlier loops. Discount that extra
room when deciding whether to add a middle bead, but use the full span when
sizing the pair. On the rotated 1.8 mm strip the outer beads stay at 0.4 mm,
the inner beads are 0.56438 mm each and no middle bead is needed.

The 0.6 mm strip still takes the separate gap-fill path. The worked example
above is the shared-pair calculation, not a measurement of those gap-fill lanes.

The focused checks pass: `cargo test --release -p hfw-walls --lib` for
`a_rotated_strip`, `outer_loop_`, `mm_wall`, `sharing_a_straight_strip` and
`thick_wall_spacing`, and the full test suite (770 passed, 13 ignored,
2026-12-14).

**Solid skin rows (2026-12-14).** The printed Benchy's deck top layer showed gaps
because solid skin rows were still laid touching: on the cube top layer this engine
measured 0.398 mm pitch at 0.400 mm width, while OrcaSlicer measured 0.362 mm pitch at
0.405 mm width (its `top` fill uses the same groove overlap as the walls).
`InfillParams::solid_spacing` now gives solid rows the same overlap as walls, and
`section_area` treats `Solid` / `TopSolid` rows like wall beads; the vertical-shell
band keeps its full-rectangle flow because it is a single bead across the band. The
default shell lap is the groove `D`. Measured: cube 3310.9 mm³ (+1.1 % vs OrcaSlicer),
sphere 4929.0 (+1.0 %), corpus check PASS. Reverse by restoring the old solid row
spacing and the zero skin lap. 
