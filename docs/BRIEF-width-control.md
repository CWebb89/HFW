# Brief: the width model (band redistribution and bead spacing)

Written 2026-12-15 for a session running a stronger model. Not a design document:
it is a work order. Delete it when the work lands.

## The question

A 1.0 mm wall is printed as 0.4 + 0.4 + 0.2 today. It should be 0.5 + 0.5.
That is DECISION-7 (the spacing model is still width-per-loop) plus the band
redistribution item in `docs/STATUS.md`, and everything else in the wall work
sits on top of it.

## Who reads what

- **The model reads the paper.** The owner does not. If a session needs the owner
  to follow the maths to judge the result, the session has failed this brief.
- **The owner reads the numbers.** Before and after, from the commands below.
  That, and the print, is the whole judgement. There is no step that requires
  understanding a formula.

The paper is in the loop for one reason: it is the **legal, complete** statement
of the method. The alternatives are upstream C++ (AGPL, forbidden) or inventing
an algorithm blind (a guess). It is here for provenance, not for comprehension.

## Allowed inputs — the published method, not the implementation

1. **Kuipers, Doubrovski, Wu and Wang**, *A framework for adaptive width control
   of dense contour-parallel toolpaths in fused deposition modeling*,
   Computer-Aided Design 128 (2020) 102907. Open access: `arXiv:2004.13497`,
   text at `/tmp/kuipers2020.txt`. It states the method in formulas and
   pseudocode, which is what a model needs; the owner needs none of it.
   The part this work needs is the **inward distributed** beading scheme: it
   spreads the width discrepancy over several beads instead of dumping it on the
   centre one, keeping widths within roughly `[0.75 w*, 1.5 w*]`.
2. Prusa's Knowledge Base article on the Arachne perimeter generator, and the
   PrusaSlicer 2.5.0-alpha2 release notes: what each knob does.
3. Measurements: `scripts/oracle.py`, `wallbench`, `class-map.py`.
4. This repository's own documents: `docs/DECISIONS.md` (D7 is the one that
   matters), `docs/STATUS.md`, `docs/ENGINE-PARITY.md`.

## Forbidden inputs

- Any source file from Slic3r, PrusaSlicer, OrcaSlicer, CuraEngine or libArachne,
  **in any language**. A translation is the same derivative work as a copy.
- `docs/WALLS-SKELETON.md` and `crates/skeleton/**`: they record OrcaSlicer's
  stage list (DECISION-6), so a module built from them inherits that structure.
- Anything under `reference/` or `~/dev/reference/`.
- Any request of the form "write it like Arachne" — ask for the paper's method.

## Target

Re-measure first, and use the result as the target; do not trust a number quoted
from memory or from an older document.

```fish
.venv/bin/python scripts/oracle.py fixtures/cube.stl fixtures/torus.stl fixtures/sphere.stl fixtures/cone.stl fixtures/taper_wall.stl fixtures/thin_wall.stl --density 1.0 --truth --markdown
```

`--density 1.0` is required, not optional: without it the slicers print 15 % infill while
`--truth` compares against the *solid* mesh volume, and four models read as failures for that
reason alone. (Found by the first session to run this brief, 2026-12-14.)

`--truth` compares every slicer against the mesh's own volume, so it reports how
far apart the two references are from each other as well as from the truth.
**The target is the references' own spread, not zero.** Chasing agreement tighter
than PrusaSlicer and OrcaSlicer show against each other is chasing noise.

The two fixtures that carry the width question are `taper_wall` and
`thin_wall`; the other four are the regression set and may not move.

## Constraints (from AGENTS.md)

- Clean-room, as above.
- Determinism: byte-identical G-code single- and multi-threaded.
- Nearly zero dependencies: no new crate without it being named and justified.
- The gate is the contract: `fish scripts/test-hfw.fish` must end
  `ALL HFW ENGINE CHECKS PASSED.`
- Layer height has to reach `Params` for the correct spacing `w - h(1 - pi/4)`;
  that is part of the job, not a separate one.
- Nothing in `crates/skeleton` is on the shipped path. Do not build on it, and
  do not extend it.

## How the result is judged, with no maths

1. Run the measurement command above **before** the work and keep its output.
2. Run the same command after. Two tables, numbers side by side.
3. The bar is the references' own spread, not zero. `taper_wall` and
   `thin_wall` are expected to improve; cube, torus, sphere and cone must not
   move.
4. If the numbers do not move, the explanation was wrong — however good it
   sounded. Say so and stop; do not iterate on a story that predicts nothing.
5. The print is the last word. A number that improves while the print gets worse
   is a measurement that measures the wrong thing.

## Deliverable, in this order

1. **Before any edit:** state in plain English, in five sentences or fewer,
   what is wrong today and what the change does; then say which oracle numbers
   should move, in which direction, and why. A prediction the owner cannot
   restate in one sentence is not yet understood by the session either.
2. A failing test first, naming the spacing it expects.
3. The change, with the spacing model in one place.
4. A `docs/DECISIONS.md` entry (own words) recording the model and the reversal
   path, and a `docs/PROVENANCE.md` row naming the paper.
5. The re-measured numbers, with the command that produced them.

Not a rewrite of the wall stage. If the paper's full framework is what is wanted,
that is a separate decision and a separate brief.
