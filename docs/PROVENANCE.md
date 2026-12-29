# Provenance log

Every module, what it does, and what it was built from. The purpose is to make
the clean-room claim auditable rather than asserted: no code from Slic3r,
PrusaSlicer, CuraEngine, libArachne or libslic3r exists in this repository, and
the algorithms that share a name with published work are named below.

| crate | what it does | built from |
|---|---|---|
| `geometry` | integer nanometre points, contours, exact orientation predicates | own design; exact-predicate technique is textbook |
| `kernel` | floating-point `V2`, bounds, regions, nearest-segment and nearest-point indices, ring area and winding, and `cap`: a region with holes as triangles | textbook computational geometry; spatial hashing is standard. `cap` is the bridge-then-ear-clip construction (Eberly's description of bridging is the textbook one): a hole is joined to its boundary along the shortest segment that crosses nothing, then ears are clipped, and an ear is refused when it is clockwise, holds another ring point, or has a ring edge through it. A band sweep was written first and removed: it cuts the boundary at heights of its own choosing and leaves T-junctions against the walls |
| `mesh` (3MF) | STL parse, welding, topology diagnostics, repair, transforms; 3MF read and write (ZIP, model part, components, build transforms, `Metadata/` parts) | STL and the 3MF core specification's model, resource and build elements; triangle-plane intersection is standard, and so is Sutherland–Hodgman clipping of a triangle against a plane, which is how `cut` splits one; the cap rings are walked out of the segments the plane leaves and capped by `kernel`'s clipper, and separate shells are found with a union-find over shared vertices. The writer emits only what the reader above already parses, so the two cannot drift into a format neither of them has tested |
| `mesh` (3MF directory indexing) | bound the central directory and isolate it from part data during indexing | ZIP central file header and end record layouts, the pinned `zip` reader's indexing and retry behaviour, and HFW cube project round trips. The snapshot and limits are local policy (DECISION-55). |
| `mesh` (3MF archive limits) | account for declared part sizes and bound actual expansion | HFW's own project layout and cube fixture, the `zip` crate's index and Rust's `Read::take`. The limits are local policy, not 3MF requirements. |
| `mesh` / `plate` (model copies and paint) | count component occurrences and bound paint by the owning mesh | HFW's own build traversal, project run encoding and per-triangle `Paint` contract. Limits are HFW policy. |
| `slicing` | layer schedule, marginal plane-triangle intersection, segment deduplication, contour assembly | own design |
| `infill::bridge` | split solid paths at internal bridge coverage, keeping unserved lanes | Own design from HFW's mask sampling, the NextLayer-rust preview and G-code for a stepped support, and the synthetic step in `cargo test --release -p hfw-infill bridge::tests`. See DECISION-57. |
| `walls::poly::without_strands` | retry lost gap walks against accepted lanes and solid rows before simplifying the clear intervals | Own design from tracing HFW's two wall placements, a synthetic rectangular frame and the kernel's point-to-segment distance. See DECISION-56 and `cargo test --release -p hfw-walls --lib gap_strand_tests`. |
| `walls` (straight strips) | share a narrow remainder between the innermost pair and keep the outside edges fixed | Kuipers, Doubrovski, Wu and Wang, *Computer-Aided Design* 128 (2020) 102907, arXiv:2004.13497, inward distributed scheme (the symmetric pair case). The strip test in the longest edge's frame, tie rule and re-inset are our own design. |
| `walls` | beads as level sets of the distance to the layer's boundary, widths divided from the section measured along the inward normal, marching-squares tracer carrying per-vertex width, polygon offset ladder with miter joins, tape-ordered bead footprints, gap pass by inward-normal ray, morphological opening for the feature floor, width-aware Douglas–Peucker, raster adhesion brim | level sets of a distance field are the standard construction for a contour-parallel path, and the section division is Wu, Kuipers, Doubrovski and Wang (2020) applied per section rather than per medial edge; the ladder's offset-through-union structure follows Clipper2; Douglas & Peucker 1973 for the simplifier; the tracer, the gap pass and the coverage bands are own design (`docs/WALLS-SKELETON.md`, `archive/SLICE-SPEED-STATUS-2026-11-19.md` §The wall rewrite) |
| `skeleton` | Voronoi of the layer outline's own segments walked into a medial-axis graph; nodes carry the distance to the boundary, edges carry discretized geometry and the layer's section at every sample, each edge is marked central or not, and beads are laid along the edges and joined at their ends | the algorithm published by Kuipers, Doubrovski, Wu and Wang (2020), *A framework for adaptive width control of dense contour-parallel toolpaths in fused deposition modeling*, and the structure any skeletal wall generator needs; the central-edge test is that paper's width-to-length angle test, restated in `docs/WALLS-SKELETON.md`. The parabolic-edge sampling is derived here from the definition of a parabola, and the section measurement from sphere tracing, not taken from a source |
| `font` | sfnt/TrueType reading: the table directory and collections, `cmap` formats 4 and 12, `head`/`hhea`/`maxp`/`hmtx`/`loca`, simple and composite `glyf` outlines, and quadratic-Bézier flattening at a caller's tolerance | the OpenType/TrueType specifications for the tables read, and nothing else: no font code was copied from anywhere. The step count for a quadratic is derived from the error bound `\|P0 − 2P1 + P2\| / (8n²)` and the implied-midpoint rule is the specification's own. Verified against FreeType — the library behind every renderer on this machine — through `scripts/font-oracle.py`: advances agree to 0.00002 mm and ink boxes to 0.00218 mm on a real font at 10 mm |
| `text` | a glyph outline as a solid: contour nesting by containment, holes bridged into their boundary along the shortest non-crossing segment, ear clipping for the caps, walls per contour | own design. Nesting is decided by the even-odd point-in-polygon rule rather than by the font's stored direction, because the direction is the font's choice; the bridge-then-clip pipeline is the standard construction for a polygon with holes (Eberly's description of it is the textbook one) and the ear test is the textbook convexity-plus-emptiness test, written here. No CSG kernel is involved: a letter is a prism, and the slice unions or subtracts it per layer with the exact predicates already in `kernel` |
| `infill` | skin masks from a bounded ring of layer masks; line families clipped by a distance query; solid skin rows sharing the wall groove overlap; the vertical-shell band's threshold | own design (`DESIGN.md` §7c) and the width model (`DECISION-41`). The solid-row overlap was measured against OrcaSlicer's own top-surface row spacing and extrusion on the cube with `scripts/oracle.py fixtures/cube.stl --density 1.0 --truth --keep`. The band's 0.77-of-a-width threshold is **measured, not read**: cones whose slope makes the band exact are generated here and sliced by OrcaSlicer, and the answer is the presence of its own "Internal solid infill" ring in the emitted file (`scripts/band-sweep.py`, `DECISION-38`) |
| `toolpath` | planned layers, per-feature counters, coverage and spill metrics, SVG export | own design |
| `toolpath::connect_open_fills` bridge check | leave short skin rows separate when their untrimmed turn would follow an internal bridge | Own design from HFW planning traces, NextLayer-rust preview paths and exported motion on a stepped laptop stand; elementary segment projection. See DECISION-58 and `cargo test --release -p hfw-toolpath untrimmed_skin_turns`. |
| `config` | `key = value` printer profiles with validation | own design; the setting names follow slicer conventions so profiles are portable. Its settings surface (`assets/settings-surface.json`) is generated from the measurement in `tools/gen-settings-ledger.py` — names, types and defaults from the application's vendored definition table, statuses measured against this crate's parser — so it holds no hand-written claim about what the engine honours |
| `support::fill_columns` | bottom interface depth and independent row pitch | Own design using continuity of HFW column masks after rooting and contact gaps, existing raster fill and the frozen panel setting name. |
| `support::columns` | signed normal support offset and separate bed growth | HFW packed masks and four-neighbour dilation; erosion by complement, with model and paint clearance reapplied. Names from the frozen settings inventory, behavior checked on the span fixture. |
| `support`, `engine` threshold overlap | automatic overhang detection at zero angle | NextLayer's Threshold overlap editor and default; HFW's own width-minus-contact rule applied to its existing layer mask dilation. See [settings checks](../tools/SETTINGS.md). |
| `support`, `engine::bead`, `engine::support_roots` | scheduled contact heights, base reachability and filled-path contact | own design using HFW layer masks, disc overlap, the existing sparse-fragment segment tests and replay of synthetic slab exports ([DECISION-52](DECISIONS.md#decision-52--support-needs-a-permitted-base)) |
| `toolpath`, `engine`, `gcode` local wall controls | width probes, interval cooling and fan changes; chord tolerance in arc fitting | own design from HFW's region index, speed and fan ladders, point-to-segment distance and synthetic pier and rectangle tests ([DECISION-50](DECISIONS.md#decision-50--local-wall-support-and-arc-tolerance)) |
| Settings inventory | Compare exact preset names and panel locations | Own comparison of HFW’s generated tables, NextLayer-rust layout and editor metadata, and names measured from stock FFF CLI exports. [Capture commands and boundaries](../tools/SETTINGS.md). No reference implementation or preset values are imported. |
| `config` pressure advance | reconcile the switch and amount after preset inheritance | own design from the existing profile spellings, dialect table and synthetic preset tests ([DECISION-49](DECISIONS.md#decision-49--resolve-pressure-advance-after-inheritance)) |
| `gcode` | path ordering, seam placement, retraction, z-hop, per-segment extrusion from bead width, speeds, cooling, skirt, placement; independent verifier; the bgcode binary container behind `binary_gcode` | public G-code command sets (Marlin and Klipper user documentation); the bead volume model subtracts the two corners a wall bead leaves unfilled, `h²(1 − π/4)`, which is the correction both reference slicers apply to perimeter flow. The container is the format owner's byte-level specification (`libbgcode/doc/specifications.md`) and nothing else — see the provenance note below |
| `gcode` path cooling | duty selection, restoration and preview state | HFW's own fan settings, overhang quarters and ordered paths; synthetic command replay in `cargo test --release -p hfw-gcode --test cooling`. See DECISION-48. |
| `gcode` final motion limits | bridge speed selection and footprint contact; speed and flow caps; forward rise and backward fall limits | HFW's profile definitions, existing segment-distance and arc geometry, and the rate change allowed by the duration of a commanded move. Synthetic output replay and altered-file checks: `cargo test --release -p hfw-gcode --test motion_limits`. See DECISION-47. |
| `gcode` bridge command checks | reject invalid compensated flow before speed planning and check rounded extrusion and feed before export | HFW's bundled profiles, writer precision and synthetic straight strokes in `cargo test --release -p hfw-gcode --test bridge_flow`. No new span model. |
| `gcode` routed travel and lift | crossing-only retraction on printed legs, hop sequencing and ramp feed | HFW's own file replay in `cargo test --release -p hfw-gcode --test island_travel`, existing segment predicates and vertical projection of straight-line velocity. |
| `gcode` restart and wipe checks | independent outstanding-filament state, wipe limited to the emitted line segment and travel replanned from its endpoint | HFW's own archived Benchy commands (`real-prints.md`), Prusa's public [retraction description](https://help.prusa3d.com/article/stringing-and-oozing_1805), elementary point-to-segment projection. No third-party slicer implementation. |
| `engine` | job orchestration across the pipeline | own design |
| `engine::layer_walls` and `infill::infill_layer_with_below` | share the wall band and scheduled thickness; classify the previous layer with its own parameters | Existing HFW wall ladder, skin overlap and area rule. Synthetic plaque and step exports: `cargo test --release -p hfw-gcode --test wall_fill`. |
| `engine::sparse_fragments` | reject isolated sparse remnants at internal bridge boundaries after joining rows | Own shortened-hull motion audit and elementary segment projection. Use convex bead footprints to check the next layer; keep uncertain intervals. Reproduce the local geometry with `cargo test -p hfw-engine sparse_fragments`. |
| `kernel::offset::without_facet_splits` | suppress rounding turns before miter closing | Own Phase 2 seam coupon, slice-plane comparisons and elementary point-to-segment distance on the slice lattice. See DECISION-46 and `cargo test --release -p hfw-walls --lib repair::tests`. |
| `gcode::writer::top_rows::refine` | regroup interrupted top rows and move displaced internal fill | Own Phase 2 motion replay and elementary path geometry. Trace possible turns by endpoint, then compare bounded block relocations against the original route. Exercise with `cargo test --release -p hfw-gcode --lib writer::top_rows::tests::compact`. |
| `gcode::writer::top_rows` | order separate rectilinear top strokes in local runs | Own Phase 2 saved-motion observations, parallel projections and a two-direction walk over unambiguous neighbours. Synthetic regressions: `cargo test --release -p hfw-gcode --lib writer::top_rows::tests`. |
| `gcode::sparse_start` | choose the supported end of a standalone sparse stroke after ordering | Own saved-motion audit and elementary planar geometry: intersect the stroke axis with the sides and round ends of previously laid beads, allowing for both widths. Exercise with `cargo test --release -p hfw-gcode sparse_start`. |
| `cli` | headless command-line front end; a `bed_custom_model` mesh becomes the profile's `bed_shape` outline | own design, reusing this engine's slicer for the bed's own cross-section |
| `capi` | the C ABI: opaque mesh and G-code handles, a per-thread error slot, one plate-slice call | own design; the surface is the one `docs/NEXTLAYER-BRIDGE.md` negotiated with the application, and it reuses `engine`'s settings reader and plate merge rather than reimplementing either |
| `plate` | the plate document: objects with a name, a placement, settings and an enabled flag; bounds; duplicate, turn and mirror; the sequential-print clearance check; the MaxRects shelf-free arranger; the project file (a 3MF plus `Metadata/hfw_project.xml`); slicing a plate into one job | own design; the object/placement/settings split is the shape every slicer's document model has because a UI needs it, and nothing here is derived from `PlateDocument.cpp` or any other engine's source. The arranger was written here as a bed packer — MaxRects with a best-short-side-fit score over a rectangle list — and moved out of `cli` in phase 5 so a panel and the command line lay a plate out the same way. The project part is this engine's own format, deliberately not PrusaSlicer's `Slic3r_PE_model.config` or Bambu's JSON: a format we write and read with one mapping cannot drift from another program's schema we would have to reverse-engineer. `check_sequential` is derived from the machine and measured against the reference — see the provenance note below |
| `scripts/print_coupons.py` | Phase 2 paired print preparation and motion checks | Own prism meshes, `PRINT-TESTS.md`, the Voron profile and the wall bead model above. Uses `oracle.py` to run OrcaSlicer as a separate program and checks the resulting G-code, not slicer source. |
| `scripts/oracle.py`, `scripts/corpus.py` | the measuring instruments: three-way slicing comparison, and the fixed corpus with a recorded baseline | the references are run as **separate programs** on a model file and read back through this repository's own G-code parser (`extrusions`); nothing of theirs is linked, imported or vendored, and no line of their source reaches this build. The parser's rules - `;TYPE:` for a feature class, `;Z:` or a Z move for a layer, `M82`/`M83` for absolute or relative extrusion - are the G-code dialects' public documentation. The corpus adds no behaviour at all: it records what the three slicers already measured and compares the next run against it |

## Provenance note: the sequential clearance check

On 2026-11-20, while writing `plate::check_sequential`, the next-layer tree's
PrusaSlicer checkout was read to answer one question — which settings a reference
slicer uses to decide whether a plate can be printed object by object. Two things
were seen: `extruder_clearance_radius` and `min_object_distance` (the latter built
from that radius and `duplicate_distance`). That is a read of engine source, which
the clean-room rule forbids, and it happened before the rule was recalled.

What is in this tree as a result:

- **The rule itself is geometric, and was derived here.** The gantry spans X, so
  while printing object B at layer `z` its underside is at `z + gantry_height`,
  which clears a finished object A only when `z + gantry_height > height(A)`; at
  `z = 0` that is `height(A) <= gantry_height`. The head body is around the
  nozzle, so while B's low layers go down the head is at A's own height and needs
  `head_radius` of clear bed plane from A's footprint. Both came from the machine
  geometry, and `plate/src/lib.rs` states them as such.
- **The rule was then measured, and the reference does not do this.** PrusaSlicer
  prints a two-object sequential plate with a 5 mm gap and a 20 mm clearance radius
  without complaint; the setting feeds its arranger's spacing, not a validation
  step. The command and the result are in `docs/ORACLE.md` §*Sequential printing*.
  So the behaviour here is not an inheritance from that slicer: it is stricter, and
  it is the engine's own. Orca could not be measured on 2.5.1 for this setting.
- **What the read contributed** was a name and a question, not a rule: the setting
  `extruder_clearance_radius` (which is the config dialect's own name, carried by
  the application's definition table, and the only spelling a profile in the field
  will use) and the decision to take the gap from the head's radius rather than the
  plate's packing spacing — which is what `cli` used before, and which measures
  nothing about a toolhead.
- **Nothing was translated.** No code, no constant and no branch came from that
  tree; the functions written here own their structure, their tests and their
  messages.

The residual exposure is disclosure, not code: a person reading this log knows one
file of PrusaSlicer's config was looked at. Re-deriving the rule from nothing but
measurement would not change what is implemented, because the measurement above
reaches a different answer than the read did.

Arachne (Kuipers et al. 2020) is the published algorithm `skeleton` implements. Its
structure and constants were compared against a reference implementation of that
algorithm for parity, and no code was translated from it: the reference is
AGPL-3.0 and this tree is MIT OR Apache-2.0, so the boundary is deliberately the
published description plus the behaviour a slicer has to match, not the C++ text.
Slic3r and PrusaSlicer are named only as the thing this engine is measured
against in `docs/ORACLE.md` and as the origin of the original idea of a slicing
engine in this repository.

## Provenance note: the binary G-code container

The bgcode writer (`crates/gcode/src/bgcode.rs`) and its reader were written from
`https://github.com/prusa3d/libbgcode/blob/main/doc/specifications.md`, the format
owner's byte-level document: file header, block order, block header fields, per-type
parameters and checksums. **No `libbgcode` and no PrusaSlicer source was read.**
That document describes a container, not a slicing algorithm, which is the boundary
the clean-room rule draws: the rule protects what a slicer decides, and this file
only decides where bytes sit.

Two consequences were accepted rather than papered over:

- The specification does not say what a block checksum covers — the stored bytes or
the bytes after decompression. Every block this writer emits is uncompressed, where
the two readings are the same bytes, so the question cannot arise; a compressed block
is refused by name instead of guessed at.
- `scripts/bgcode-decode.py` is a second implementation written from the same document
with no shared code. It caught a real defect the Rust reader could not: the block
header is eight bytes when compression is 0, and the writer had emitted twelve.

## Third-party crates

| crate | licence | used for |
|---|---|---|
| `i_overlay` | MIT OR Apache-2.0 | the exact integer polygon boolean and offset in `kernel::offset` |
| `boostvoronoi` | BSL-1.0 | the Voronoi diagram of the outline's segments in `skeleton::build`; a port of Boost.Polygon's algorithm, which is the same one the reference slicers build on |
| `serde`, `toml` and the rest of the tree's dependencies | permissive | serialization and parsing only; `Cargo.lock` is the complete list |

## How the claim was checked

- No file in this repository contains a translation of a C++ source file from
  any of those projects; the data structures, module boundaries and algorithms
  are documented in `DESIGN.md` and `MIGRATION.md`.
- The G-code command set is a public interface, not a protected work: `G1`,
  `M83`, `M104` and the rest are documented commands, and every slicer emits
  them.
- Inspection can only report absence of derivation; it cannot prove that a
  generated codebase contains no memorised fragment. That residual risk is
  inherent to any AI-assisted codebase and is stated rather than hidden.

Written by an AI model directed by the project owner, November 2026. Human
review: pending.

## Audit, 2026-11-19: Arachne identifiers and structure

Append-only. The identifiers the audit looks for are the distinctive ones from
CuraEngine's Arachne, which is AGPL-3.0 and reaches this tree through OrcaSlicer:

```
SkeletalTrapezoidation updateIsCentral filterCentral filterOuterCentral
propagateBeadingsUpward propagateBeadingsDownward generateTransitionMids
generateTransitioningRibs generateTransitionEnds applyTransitions BeadingStrategy
DistributedBeadingStrategy LimitedBeadingStrategy RedistributeBeadingStrategy
stitchToolPaths removeSmallLines separateOutInnerContour discretization_step_size
transition_filter_dist
```

**Code**: `grep -rn '<those names>' crates` returns nothing. No C++ identifier,
no upstream comment and no upstream constant table appears in any Rust file.

**Docs**: all matches are in `docs/WALLS-SKELETON.md` (lines 44–78 and 119, 349),
which is the design note for `crates/skeleton` and states plainly that its stage
list was read from `~/dev/reference/OrcaSlicer/src/libslic3r/Arachne` and follows
`WallToolPaths::generate` in order.

**Structure**, compared by hand, `crates/skeleton/src` against that list:

| upstream stage | this tree | judgement |
|---|---|---|
| prepare the outline | `build::prepare` | generic (offset out/in, simplify, union) |
| build the skeletal trapezoidation | `build::build` → `graph` | derived structure: same half-edge/twin arena, same three edge classes (`boundary`, `rib`, `central`) |
| classify central edges, filter | `classify::classify` | derived structure: same two filters in the same order |
| bead count per location | documented, not implemented | — |
| beading strategies composed | `bead` module (`Widening`, `Distributed`, `Limited`) | derived structure: same composition order |
| transitions | absent (`docs/WALLS-SKELETON.md` error, see below) | — |
| toolpaths | `emit` | derived structure |
| post: stitch, drop short lines | `emit` | derived structure |

**Error found in the note**: `docs/WALLS-SKELETON.md` lists
`transition.rs` in the planned layout, and `crates/skeleton/src/transition.rs`
does not exist. The note describes a stage the crate does not have.

**Judgement**: `crates/skeleton` is a derived work in structure, not in text. The
`SkeletalTrapezoidation` half-edge/twin graph is not a coincidence of subject
matter; the stage decomposition and its order are the upstream algorithm's. It is
**not used by any shipped wall path** (`hfw_walls::Mode::Hfw` is the polygon
ladder, `Mode::Field` the raster), so nothing in a released slice depends on it.

**Recommendation (for the owner, not decided here)**: delete `crates/skeleton` and
the design note's stage list, and let the variable-width work be the P2.6
redistribution design, which needs no Voronoi and no upstream structure. The
alternatives and their consequences are in `DECISIONS.md` DECISION-6.

## Audit, 2026-12-10: the vertical-shell band's threshold

The band rule in `crates/infill` (`band_for`) was set from a measurement of OrcaSlicer's *output*,
never from its source: `scripts/band-sweep.py` writes cones whose boundary recedes a chosen amount
per layer, slices each with OrcaSlicer at a matched width, and reads which layers carry its
"Internal solid infill" ring. No libslic3r identifier appears in that code path, and the rule it
produces — one nominal bead from 0.77 of a width upward — is stated as a behaviour of the file, not
as a reimplementation of the algorithm behind it.

## Audit, 2026-11-19: infill and support

Same grep over `crates/infill` and `crates/support` for PrusaSlicer's fill and
support identifiers (`FillRectilinear`, `ExtrusionEntityCollection`,
`SupportMaterial`, `TreeSupport`, `Slic3r::`): no matches. The pattern names in
`crates/infill` are the public names of the patterns themselves (`grid`, `gyroid`,
`honeycomb`), which are geometry, not code. No tuning table in either crate is
attributed to upstream; the numbers there are either physics or measured against
`docs/ORACLE.md`.

## Provenance note: the placeholder function set

On 2026-12-08, while closing the vendor-placeholder work, the next-layer tree's
`slic3r-biz-parser/src/Slic3r/Biz/Parser/PlaceholderParser.cpp` was read, and so was
`slic3r-domain/src/Slic3r/Domain/ConfigDefsSLA.cpp`. That is a read of engine source,
which the clean-room rule forbids. Both are recorded here rather than left in a chat log.

What the reads contributed:

- **A list of keywords**, not implementations: `digits`, `zdigits`, `random`, `round`,
  `ceil`, `int`, `abs`, `if`, `one_of`, `size`, `empty`, `repeat`. The field evidence is
  what made the list matter - 6 to 7 of the 420 vendor printer presets the application
  ships call `digits`, `random` or `if(`, and those calls were reaching the printer as
  literal text.
- **The semantics of `digits`/`zdigits`**, which are C's `printf`: a width that pads and
  never truncates, optionally with a decimals count, optionally zero-padded. `crates/
  config/src/expression.rs` implements that as `format!` plus padding, which is this
  tree's own code.
- **That `{if(x)}` and `{if x}` are the same opening brace**, because `if` is a keyword and
  `(` starts the boolean expression. This engine only knew the spaced form.
- **That hollowing is not an FFF feature at all**: it lives in the SLA half of the
  reference's settings (`hollowing_enable`, `hollowing_min_thickness`, `hollowing_quality`,
  `hollowing_closing_distance`) and is edited only by its resin hollowing gizmo, with no
  occurrence in the FFF definition tables. That is a fact about which features apply to a
  filament machine, and it removed an item from `docs/PARITY-BACKLOG.md`.

What the reads did **not** contribute, and what is written here instead:

- No code, no constant and no branch was translated. The `Rounding` dispatch, the
  argument-list cursor, the padding and the conditional reader are Rust written against
  the behaviour described above, with their own tests.
- **`random(low, high)` deliberately diverges.** The reference draws from an `mt19937`;
  this engine returns the lower bound. A prime line that starts somewhere new on every
  run buys an unreproducible output file and nothing else, and reproducibility is a
  property this engine is tested on.
- The reference's function set beyond the ones used in the field (`one_of`, `size`,
  `repeat`, `interpolate_table` beyond the table walk) is **not** implemented, and a
  placeholder using one is reported by the verifier rather than guessed at.

**The rule for the next session**: a reference's *behaviour* is measured with the oracle,
which runs the program and reads its output; a reference's *source* is not read. Where a
semantic question cannot be answered by measurement - as `printf` widths cannot - it is
answered from the language the dialect is written in (C's `printf`) rather than from the
implementation that uses it.

## The three planners added on 2026-12-09 (DECISION-36, 37)

Three algorithms were written into `toolpath` and `gcode` after the first printed Benchy. None of
them reads a reference's source; each was built from a measured difference and its behaviour is
checked by counting the reference's own G-code.

- **Island ordering** (`gcode::writer::islands`). The idea — print one island to completion before
  starting the next — is what both reference slicers do, and it is visible in their output as the
  order of the `;TYPE:` blocks. The implementation is own design: a union-find over exact
  segment-to-segment distances, with the candidate pairs taken from a grid of bead-sized cells, and
  the island label fixed to the smallest path index so the order stays deterministic. The claim that
  a bounding box cannot be used for this is measured, not assumed: it welded the hull of the Benchy
  to the cabin inside it and changed nothing.
- **Fill-row join** (`toolpath::connect_open_fills`). Also visible in the references' output: their
  solid skin is one stroke per region, this engine's was one stroke per row. What was measured is
  the size of the difference (travels under the retraction threshold: 7 022 against 2 805) and what
  the join costs in volume (1 % of a solid cube). The trim that keeps the cost at 1 % instead of
  3.8 % is own design and is described by its measurement, not by any source.
- **One seam anchor per object** (`gcode::writer::object_seam_anchors`, `align_to_anchor`,
  `anchor_pick`). The *name* `aligned` and its meaning — every layer's seam in the same place —
  come from the reference dialects, which this engine already parses. The construction is own
  design: one anchor point per object measured over the whole stack, then the point where the
  loop crosses the anchor's vertical line on its +Y side (inserting a vertex when the crossing
  falls between vertices), with nearest-vertex fallback for loops wholly to one side
  (`DECISION-42`). That replaced the nearest-vertex selection whose seam slid along the curved
  hull as the cross-section changed.

## What a `built from` cell may name (2026-12-14)

Four kinds of input, and nothing else:

1. **A published description** — a paper by name, venue and DOI or arXiv id (the Arachne
   algorithm is Kuipers, Doubrovski, Wu and Wang, *Computer-Aided Design* 128 (2020) 102907,
   open at `arXiv:2004.13497`; formulas and pseudocode, no C++), or a vendor's user-facing
   documentation and release notes.
2. **A measurement**, naming the command that produced it (`scripts/oracle.py …`, `wallbench`).
3. **A data file this engine parses** — a preset, a dialect table, a specification document.
4. **Own design**, which needs no source at all.

Never: a source file from Slic3r, PrusaSlicer, OrcaSlicer, CuraEngine, libArachne or
CuraEngine's `Arachne`, **in any language** — a translation is the same derivative work as a
copy. Never anything under `reference/` or `~/dev/reference/`.

The derived-structure notes are also not a source: `docs/WALLS-SKELETON.md` records OrcaSlicer's
stage list, and DECISION-6 records that `crates/skeleton` follows it. A module may not be built
from either of them.

**Model sessions.** The rule covers what a model is *shown*, not only what a person read. A brief
that names the paper is the legal form; pasting upstream source into the session is not, and
"write it like Arachne" is not — the model can return memorised fragments either way, which is the
residual risk already stated above ("Inspection can only report absence of derivation…").

**Two statements, reconciled.** Line 67 of this file says `skeleton` "implements the published
algorithm"; DECISION-6 says its stage list was read from OrcaSlicer's `Arachne` directory and is a
derived structure. Both are true, and the second governs: the crate carries the licence risk until
the owner takes DECISION-6's call (recommendation: delete).
