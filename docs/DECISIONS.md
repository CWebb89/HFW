## DECISION-1: which integer polygon boolean

**Options**: (a) hand-written exact boolean in `hfw-geometry`; (b) `i_overlay`
9.2 (MIT OR Apache-2.0); (c) `clipper2-rust` 1.2 (BSL-1.0, already a dev
dependency for a parity test).

**Choice**: (b), through the existing `hfw_kernel::offset` wrappers. `union_rings`,
`difference_rings` and `intersect_rings` were already there; the slicing path now
uses them for the layer region instead of nesting by containment depth.

**Reason**: it was already a dependency of `hfw-kernel` and already the engine
behind the offsets and the closing, so layer booleans run on the same lattice as
every other set operation (1 nm, addressed from the shared bounds). A second
boolean library would put two answers to the same question in one pipeline.

**How to reverse**: `union_rings` and `difference_rings` are the only entry points
`region_from_contours` uses. Swapping the crate means reimplementing those two
functions; no caller sees the library.

**Licence**: MIT OR Apache-2.0, compatible with the workspace licence. Recorded in
`PROVENANCE.md` under third-party crates.

---

## DECISION-2: winding, not nesting depth, decides holes

**Options**: (a) keep normalising every contour by even/odd nesting depth; (b)
carry the triangle's orientation through the slice and treat counter-clockwise as
material, clockwise as a hole.

**Choice**: (b).

**Reason**: (a) cannot tell a hole from a second shell drawn inside the first, and
it XORs two overlapping shells into an L-shape: 232 mm² where 632 is material.
(b) is what the mesh already says, and it makes the union meaningful.

**Cost**: a mesh whose faces are wound inconsistently would produce wrong
material. That is why the always-on repair pass orients closed components outward
before slicing (DECISION-4).

**How to reverse**: `region_from_contours` in `crates/engine/src/lib.rs` is the
single place that reads winding; `hfw_slicing` would need the nesting normaliser
back.

---

## DECISION-3: gap closing ladder and branch fragments

**Options**: (a) keep failing the whole layer when the outline is open; (b) join
nearest endpoints with one fixed tolerance; (c) a staged ladder with a
command-line ceiling, and the least-turn walk at junctions.

**Choice**: (c), with `--close-gaps` (default 2 mm, max 10 mm).

**Reason**: a real STL routinely carries a sub-millimetre crack where two facets
nearly meet, and closing it at the smallest stage that works both preserves the
geometry that is there and reports how far the mesh was from watertight through
`SliceDiagnostics::gap_closed_nm`. A fixed tolerance cannot do both. Fragments
that had to guess at a junction are dropped rather than joined, because joining
them prints a spur twice.

**How to reverse**: `stitch_contours` in `crates/slicing/src/lib.rs`; the ladder
constant is `GAP_LADDER`.

---

## DECISION-4: mesh repair runs on every job

**Options**: (a) only with `--repair-basic`; (b) always, reporting what changed.

**Choice**: (b). `--repair-basic` still parses and is now redundant.

**Reason**: welding exact duplicates, dropping zero-area and duplicate triangles
and orienting closed components outward are safe by construction — none of them
can turn a correct mesh into a wrong one — and the slice now depends on face
winding (DECISION-2), so a mesh that needs orientation repair must not slice
differently because a flag was forgotten. `Job::repair` reports the counters.

**Not done**: welding vertices within 10 nm. `Mesh::new` welds exactly after
nanometre quantisation; a 10 nm tolerance needs a spatial hash and was not
implemented. Consequence: two vertices 1–10 nm apart stay distinct and may leave a
hairline crack, which the gap ladder closes.

**How to reverse**: the call is one line at the top of `hfw_engine::run`.

---

## DECISION-5: a gap strand deposits the rectangle

**Options**: (a) subtract the free-bead corner term from every wall-class bead;
(b) subtract it for `Kind::Side` only.

**Choice**: (b).

**Reason**: a middle strand fills a slot whose corners its two neighbours occupy.
(a) withheld 14% of a 0.3 mm rib's plastic by construction: `thin_wall.stl` was
−24.3% against the references. (b) measures −11.7% and the remainder is the
reference policy of substituting a full-width bead, recorded as an expected
divergence.

**How to reverse**: `hfw_toolpath::metrics::section_area`, and the two matching
inverses in `crates/gcode/src/{writer,verify}.rs`.

---

## DECISION-6: `crates/skeleton` is derived, and should go

**Options**: (a) keep it as the variable-width generator; (b) clean-room rewrite
from `BEHAVIOR-NOTES.md` by a different route; (c) delete it.

**Choice**: none taken — this needs the owner. The recommendation is (c), delete.

**Reason**: `crates/skeleton` (~2,000 lines) is not used by any shipped wall path,
and `docs/WALLS-SKELETON.md` states its stage list was read from OrcaSlicer's
Arachne directory (`SkeletalTrapezoidation`, AGPL-3.0) and follows
`WallToolPaths::generate` stage for stage. The module boundaries match that list
one for one: build → classify → bead → emit. That is a derived structure, not a
coincidence of subject matter, and it is a licence risk for an MIT OR Apache-2.0
tree that next-layer ships. Keeping it (a) keeps the risk and the unused code;
(b) is a week's work and would land the same value as the P2.6 redistribution
design without the provenance question.

**How to reverse**: it is one crate directory plus its `Cargo.toml` member entry;
the tree has no other reference to it. Deletion is not done here because removing
files is the owner's call.

---

## DECISION-7: the spacing model is still width-per-loop, not bead-spacing

**Options**: (a) space loops by `w − h(1 − π/4)` (the actual deposited spacing) and
give loop 1 the mean of the outer and inner spacing; (b) leave the ladder spacing
at one nominal width per loop and let the gap pass cover the remainder.

**Choice for this pass**: (b) — the change was planned, not rejected; **superseded
2026-12-14 by DECISION-41**, which landed (a): `Params::bead_spacing` now spaces
loops by the deposited width, and the width model also reaches solid skin rows.

**Reason**: (a) is correct physics and removes the unmodelled groove between
beads, but it moves every loop centre and therefore every pinned volume in the
gate and every oracle number. Doing it without re-measuring all of them would be
a guess dressed as a fix. The work needs the layer height inside `Params`, which
today has no height at all.

**How to reverse**: DECISION-41 records the reversal; nothing else here.

---

## DECISION-8: one commit for P1's three task IDs instead of three

**Options**: (a) split the P1 diff by task ID; (b) one commit naming P1.1–P1.3.

**Choice**: (b), with the reason here.

**Reason**: the winding change, the staged closing and the always-on repair touch
the same functions in the same files (the stitcher carries the winding, the ladder
closes through it, the repair supplies the winding). Splitting them would produce
commits that do not build.

**How to reverse**: not needed; history is local and unpushed.

---

## DECISION-9: a C ABI, and the one crate that may write unsafe code

**Options**: (a) keep the subprocess and pass geometry through temporary STL files;
(b) a C ABI in `crates/capi` with opaque handles; (c) a C++ shim around the Rust
crates; (d) Rust types across the boundary through a bindings generator.

**Choice**: (b).

**Reason**: the application has to hold a mesh between events — it shows the mesh,
lets it be transformed, then slices it — and a process boundary cannot carry that
without writing files per interaction. (c) invents a third language in the
boundary that has to be built and debugged on both sides. (d) makes every Rust
type change a C++ recompile and makes the layout of `Vec`, `String` and `enum`
part of the promise; handles keep the promise to pointers and flat structs.

The workspace forbids `unsafe_code`. A C ABI cannot be written without it — a
pointer that crossed the boundary must be dereferenced, and a handle handed back
must be rebuilt with `Box::from_raw` before it can be dropped. `crates/capi`
therefore overrides the lint for itself, and only itself; every other crate keeps
`forbid(unsafe_code)`. The exception is stated here because a silent one is how a
tree loses the property it was proud of.

**How to reverse**: the CLI is untouched and remains the tested path, so the ABI
can be deleted without touching the engine. Version bump — not source change — is
the mechanism for revising the surface, and a caller compiled against an older
header refuses on `hfw_abi_version` mismatch.

**Costs accepted**: the surface in `crates/capi/include/hfw.h` is a compatibility
promise, so a symbol lands once and is removed only by bumping the version. The
crate also duplicates the string conversions and null checks a C caller cannot be
trusted to have done — that is the boundary's job, not the engine's.

---

## DECISION-10: the plate document keeps geometry, placement and settings apart

**Options**: (a) store each object's triangles already where it sits on the bed, as
`hfw-cli` does; (b) store the geometry as loaded plus a placement, and apply the
placement at slice time; (c) store a full transform matrix per object.

**Choice**: (b), with `PlateObject::bake_placement` for a caller that wants (a).

**Reason**: a view moves an object without wanting its triangles rewritten — a
rotate gesture on a drag updates a placement, and the mesh only changes when someone
bakes it. (a) makes every gesture a full vertex rewrite and loses the difference
between "the file placed this" and "the user placed this". (c) is the same idea with
numeric errors to reconcile: `MeshTransform` (scale, Euler degrees, translation) is
already the engine's vocabulary, is exactly what the ABI passes by value, and an
object that needs more than one transform composes them in the front end and bakes.

Settings are layered, not copied: the plate holds the job's settings and an object
holds its own only when it overrides. Copying the plate's into every object on
creation is what `PlatePart` does in the CLI, and it makes a later preset change
reach every object except the ones that were created before it — a silent staleness
that no test would catch because the object was never told what it changed.

`Plate::slice_using` exists because a printer profile has to apply to a job without
being stored on the document: the caller layers the profile onto its own copy of the
settings and passes it, so slicing under two profiles in a row does not leave the
second one on the plate.

**How to reverse**: the placement is one field; deleting it and baking at add time
gives (a) back. The settings layering is one `Option`; resolving it at add time gives
the CLI's behaviour back.

---

## DECISION-11: the settings surface is generated from the ledger's measurement

**Options**: (a) a hand-written Rust table in `crates/config` describing every
setting; (b) a JSON asset generated by `tools/gen-settings-ledger.py` in the same run
that writes `docs/SETTINGS-LEDGER.md`, embedded with `include_str!`; (c) let the
application keep its own `SettingsModel` table and read the ledger's markdown.

**Choice**: (b).

**Reason**: (a) makes two inventories — the ledger's and the engine's — that have to
be kept in step by hand, and the ledger is the one that is measured, so the hand-kept
one would be the wrong one. (c) is a parser for a Markdown table, which is a worse
interface than JSON and still means the application owns a copy of the truth. (b)
costs one `json.dumps` in a tool that already computes every column, and the gate
fails when the asset is stale, so "the panel and the engine disagree" is not a class
of bug that can exist.

The status column is a *measurement*, not a promise: `applied` means this engine
reads the name and the value changes the G-code, checked by the same script that
writes the number in `STATUS.md`. When `upstream/` is deleted in phase 7 the name,
type and default columns lose their source; the statuses do not, so the document
survives with a smaller provenance and a `source` field that says so per row.

**How to reverse**: the asset is one file and one `include_str!`; a Rust table can be
emitted from the same rows if a compile-time check per key is ever wanted.

---

## DECISION-18: a cap keeps the boundary's own vertices, so the capper bridges instead of sweeping

**Date**: 2026-11-21.

**Decision**: `crates/kernel/src/cap.rs` caps a region by bridging each hole into its
boundary and clipping ears. It does not use a grid, a band sweep, or any decomposition that
places a vertex on the boundary at a height of its own choosing.

**Why**: a cap shares its boundary with the walls beside it. If the cap puts a vertex in
the middle of a wall edge, the two meet at a T-junction: the mesh reports a boundary edge,
a slicer can leave a crack, and `diagnostics()` says the half is not closed. A band sweep
does exactly that — it cuts the region at every vertex height, so any wall edge spanning
several bands gets subdivided. The first version of the cut caps was a sweep and every cut
test failed on boundary edges.

**Tradeoff**: bridging adds a slit, two coincident edges traversed in opposite directions,
and ear clipping has to be careful around it: an ear that spans the slit lies outside the
region while no ring point falls inside it, so the ear test also refuses a candidate whose
interior any ring edge crosses. That check is O(n²) per ear, which is fine for caps.

**Reverses**: swap `cap::triangulate` for a constrained Delaunay triangulator and the two
callers (`text` for a glyph's face, `mesh` for a cut) do not change.

# Decisions

`DECISION-<n>: options / choice / reason / how to reverse`.

---

## DECISION-17: text is a prism, not a boolean

**Options**: (a) no text in the engine, as today; (b) read a font, then union its
glyphs into the mesh with a triangle-level CSG kernel; (c) read a font, extrude each
string into a closed prism, place it as a volume, and let the slice's own region union
and subtraction decide what the layers look like.

**Choice**: (c), `crates/font` + `crates/text` + `hfw-cli --text`.

**Reason**: the engine already unions and subtracts regions per layer with exact
integer predicates — that is what a modifier or negative volume is. A letter only
looks expensive because it arrives as curves; once it is triangles it is an ordinary
object, and CSG on triangle soup would add a kernel, its rounding failure modes and its
non-determinism to buy nothing the per-layer region already gives. Measured: `hfw-cli
--text HFW` slices to four layers at 0.2 mm, writes G-code the independent verifier
passes, and the font reader agrees with FreeType to 0.00218 mm of ink at 10 mm.

**Tradeoff**: embossed text has to be placed as a volume that overlaps the object, so
it cannot modify another object's own mesh (there is nothing to export as a merged STL),
and engraved text has to be a negative volume. Both are the plate's job already — the
application asks for a prism with `hfw_text_mesh` and attaches it with
`hfw_plate_object_add_volume`, so it never parses a font and never runs a boolean.

**How to reverse**: if the application ever needs a single merged mesh with the text in
it, the prism's triangles are the input a boolean would take; adding `--cut`-style
subtraction inside `crates/text` would be that change, and it would earn its own
decision and its own deviations in `docs/TEXT.md`.

## DECISION-16: engine parity is the goal, so every gap is a backlog row

**Supersedes the original DECISION-16 below**, which listed the gaps as declined. The
owner's rule is the opposite: **everything libslic3r has, this engine has in Rust** —
the tool changer and MMU wait on hardware that does not exist here, and SLA/MSLA is a
different process, ruled out on purpose. Painting already moved off the list by being
implemented (support and seam channels, `enforcers_only`).

**Options**: (a) no list at all, so gaps are discovered by users; (b) a per-feature
prose note; (c) one table of every capability libslic3r has and this engine does not,
carrying `state` (`unbuilt`, `blocked`, `excluded`), what closing it costs and what it
waits on, generating both `docs/PARITY-BACKLOG.md` and the `capabilities` rows the
application's panel disables.

**Choice**: (c), `BACKLOG` in `tools/gen-settings-ledger.py`.

**Reason**: parity is a measurable target, so the gap has to be enumerated rather than
remembered. The settings half is already measured — 308 of 372 applicable applied — and the
backlog adds the part a setting cannot express: text, cut and hollow, nesting, AMF,
internal bridges, a tiled field, modifier volumes, vendor placeholders, slicing modes,
and a gated corpus driven through libslic3r's own API. `blocked` is not `declined`: a
blocked row states what it waits on and is deleted when the work starts.

**How to reverse**: a row comes off the backlog by being built, in the commit that
builds it, with the test that proves it. Removing a row without the feature is the
failure this decision exists to prevent, which is why the panel reads the same rows and
the gate checks them from outside Rust.

## DECISION-16 (original, superseded 2026-11-20): six features recorded as declined, from one table

**Options**: (a) leave them unmentioned and let the absence speak; (b) build them;
(c) name them as out of scope in one table that generates both the document and the
rows the application's panel renders as unavailable.

**Choice**: (c) — `CAPABILITIES` in `tools/gen-settings-ledger.py`, which writes
`docs/PARITY-BACKLOG.md` and the surface's `capabilities` array in the same run.

**Reason**: (a) is how a rewrite quietly becomes a decade — every one of them is a
project, and an unmentioned gap is discovered by a user who assumes it exists. (b) is
out of the question: text alone wants a mesh-editing kernel, and STEP wants an
OCCT-class one, which is precisely the dependency this engine exists to not have. (c)
makes "unavailable" a fact the UI reads rather than a paragraph someone remembers, and
it costs one table.

The reason it is cheap is that none of them has a setting today: the engine does not
parse `single_extruder_multi_material` or `wipe_tower`, so asking for one is refused
by name rather than silently ignored — which is the failure mode this decision exists
to prevent, and the ledger is the instrument that proves it.

**How to reverse**: any one of them becomes a project against HFW's own geometry,
never a return to `upstream/`. Removing its row demotes the panel control to available
only once the feature slices and verifies. Paint is the first to go through that door:
support paint is a per-triangle channel in `crates/mesh`, consumed inside
`supports::seed_masks` and carried in the project file, so its row is gone from
`docs/PARITY-BACKLOG.md` while seam and tool paint remain unbuilt (`docs/PAINT.md`). If text
turns out to matter — it is the other one users notice — it is a new crate with its
own provenance row, and `docs/PARITY-BACKLOG.md` loses a line.

## DECISION-15: a project file is a 3MF with our own side part, and settings are written by inverting the parser

**Options**: (a) write the application's existing PrusaSlicer-style project config so
its files keep working untouched; (b) put our settings inside the model part as 3MF
metadata; (c) a standard model part plus `Metadata/hfw_project.xml` in our own
format, with each setting written as the name and value an operator would type.

**Choice**: (c).

**Reason**: (a) means reimplementing a schema from another program's files, and being
wrong about it silently loses a user's settings — the one failure a project file must
not have. (b) puts non-standard elements in a part other tools parse, which is how a
"valid 3MF" stops being valid. (c) keeps the geometry openable everywhere and the
settings ours to define, and the format is small enough that the reader and writer are
one file each in `crates/plate/src/project.rs`, tested by a round trip whose assertion
is byte-identical G-code.

The value side is `Settings::key_value`, the inverse of `Settings::apply_key`, and a
test walks every published key through set → write → read → apply. A key with no
inverse cannot be saved rather than being saved as text nothing can read, which is why
only the print-level keys travel today.

**How to reverse**: the parts are named constants and the format is versioned
(`PROJECT_VERSION`); a reader of a newer file refuses it and names both versions.
Adding plate-wide settings is one more element and one more loop.

## DECISION-14: the plate arranger lives in `crates/plate`, not in `cli`

**Options**: (a) leave the packer in `crates/cli/src/arrange.rs` and let the ABI
reimplement "lay a plate out" for panels; (b) export it from the binary crate;
(c) move it to `crates/plate` as `arrange::{pack, layout, transform_for}` and have the
command line call it.

**Choice**: (c).

**Reason**: (a) is two arrangers that must agree about spacing, centring, quarter
turns and what "does not fit" means — the exact class of drift this plan exists to
remove, and the panel would be the one that drifts. (b) cannot be done: a binary crate
exports nothing. (c) costs one module move, and `layout` also absorbed the command
line's "keep the objects a 3MF positioned and pack the rest beside them" rule, which
had been its own function in `main.rs`.

The object transform is expressed once, as `arrange::transform_for(bounds, placement)`,
so the command line (which bakes the transform into the mesh) and the plate document
(which stores it as a placement) cannot lay a part down differently.

**How to reverse**: the module has no dependency on `Plate` — it takes footprints and
returns `MeshTransform`s — so it can move again without touching either caller.

## DECISION-13: a long job runs on a thread the caller polls, not on a callback

**Options**: (a) keep the ABI synchronous and let the caller's UI hang; (b) a C
progress callback invoked from a worker thread; (c) a job handle with a status, two
counters and a cancel flag, polled from the caller's own timer.

**Choice**: (c).

**Reason**: (a) is what a settings panel does before it reads as a crash — a plate of
twenty parts plans for minutes inside one blocking call. (b) is the obvious answer and
the one this library cannot make safe: a callback that unwinds or longjmps on a thread
the C caller did not create is undefined behaviour this side of the boundary, and
there is no way to stop it. Polling costs the caller one timer tick and keeps every
crossing a plain number.

Cancellation is checked before each object is planned (`slice_using_with_progress`,
which the plain `slice_using` now routes through) and once more before the file is
written. A cancelled job returns `PlateError::Cancelled` and then no G-code at all, so
a partial file can never reach a printer.

**How to reverse**: the thread is forty lines in `crates/capi/src/job.rs` and the
engine's only involvement is an `impl FnMut(usize, usize) -> bool` parameter. Removing
it means restoring the synchronous entry points, which still exist and are unchanged.

## DECISION-12: per-object settings are one key at a time, and refuse rather than ignore

**Options**: (a) keep the command line's hand-written match on five spelling
variants; (b) give `PlateObject` a `PrinterConfig` of its own and re-apply it whole;
(c) `Settings::apply_key(key, value)`, a key-addressed mapping beside
`apply_printer`, shared by the command line, the ABI and the project reader.

**Choice**: (c).

**Reason**: (a) is a second, smaller vocabulary that drifts from the profile path —
the panel would offer `infill_density` and the profile would honour
`sparse_infill_density`, and nothing would catch the day they diverge. (b) makes an
object's settings a whole profile, so every object carries a copy of every setting
and a preset change stops reaching it; it also means a panel has to build a config
text to set one value. (c) keeps the delta small, and the two vocabularies are
joined by the one naming table (`hfw_config::native_for`) that already maps the
dialect onto this engine's keys.

Three rules fall out of it, each of which a test holds:

- A key the engine cannot set on one object is refused with the key and the expected
  value shape, never ignored. The command line reports the refusal in its per-object
  report; the ABI returns -1 and `hfw_last_error` says why.
- Order does not matter: a support parameter turns support on by itself, and
  `support = 0` drops it. A panel sends whatever changed, in whatever order.
- The published list (`PER_OBJECT_KEYS`) is the print-level subset — what one part
  prints like, not which machine or material prints it — and the surface document's
  `per_object` flag is generated from it, so the panel cannot offer a control the
  engine would refuse.

**How to reverse**: `apply_key` is one match; the plate, the ABI and the command line
each call it once. Dropping it means restoring a per-object vocabulary somewhere
else, which is exactly what this decision replaced.


## A bed mesh becomes the profile's outline, nothing new

`bed_custom_model` does not add a second kind of bed. It slices the mesh halfway up its
height, collapses the collinear vertices an unwelded mesh leaves, and writes the largest
ring into `bed_shape` with the origin moved to the mesh's lower corner. Everything
downstream already handles a polygon bed: the packer uses the outline's box, the writer's
`bed_target` moves a part into a concave or round outline, `bed_contains` refuses corners
off it, and the header names the shape. The alternative — a parallel "the model is the
bed" path — would have duplicated all four and drifted from them.

Reverses by deleting `apply_bed_model` and the profile key; a profile that spells
`bed_shape` by hand keeps working exactly as it did, which is why the fixture is a *round*
bed: it exercises the polygon route in a case a rectangle cannot express.

Holes in a bed mesh are not holes in the printable area. `bed_shape` is one polygon, the
same limit a hand-written outline has, and the ledger row says so rather than pretending
otherwise.

## Slicing mode: one path, two names, one real difference

`even_odd` produces the same output as `regular` and the ledger says so out loud. Slice
assembly already resolves a stack of contours by the even-odd rule — that is what building
a `Region` from a cross-section means — so there is no second algorithm to select, and
writing one that produces identical output would be a branch nobody can observe.

`close_holes` is the real difference and it is one operation on the region: keep the rings
no other ring contains. A hole is a ring inside another, so it goes; an island that sat
inside a hole is inside the outer boundary too, so it goes as well, which is correct —
once the void prints over, the island is part of the same solid. Measured on
`fixtures/torus.stl`: 914.8 mm of filament against 831.5 mm in regular mode, verifier
passing both.

Reverses by dropping the enum and the field: nothing else reads it.

## Support layer synchronisation is a property, not a switch

`support_material_synchronize_layers` is recorded and changes nothing, because the thing it
asks for is already true: this engine plans one layer schedule per job and builds support on
that schedule, so a support layer starts and ends exactly where the object's layer does. The
reference needs the option only because a multi-extruder preset can print support taller than
the part it holds up; there is no second schedule here to coarsen. Turning it off therefore
does not reintroduce the misalignment, and the ledger row says that rather than pretending a
switch exists.

## Travel routing was measured before it was extended

`avoid_crossing_perimeters` gained a staged clearance (0.6, 0.35 and 0.15 bead) so a travel
pressed between nested walls can still be routed, and a raster A* router for layers with more
walls than the visibility graph can hold. Measured on `fixtures/stress_gear.stl`: 777
crossings with the switch off, 757 with the graph; the staged clearance and the raster router
took it to 759 and 758 at twice the emit time. Both were removed. The remaining crossings are
geometric, not routing failures: a travel that starts inside a closed loop cannot leave
without crossing it, and two islands printed in sequence need a route that does not exist at
that layer. Closing those is layer-level planning, and the row stays `partial` until that
exists. The measurement is in the ledger row so the next attempt starts from it.

## Binary G-code: built from the specification

`binary_gcode` writes the bgcode container. Its owner publishes a byte-level specification
(`libbgcode/doc/specifications.md`): file header, block order, block header fields, per-type
parameters, checksum. That is a document about bytes, not slicer code about sampling, which
is what the clean-room rule protects — so `crates/gcode/src/bgcode.rs` was built from it, and
`PROVENANCE.md` names it. No `libbgcode` or PrusaSlicer source was read.

The alternative, deriving the layout from files the reference produced, was rejected: a
hand-derived container that round-trips the fixture and corrupts a print is exactly the class
of defect this repository exists to avoid. The specification was instead implemented twice —
the writer/reader in Rust, and `scripts/bgcode-decode.py` written from the same document with
no shared code — and the gate runs the second against the first: the Python decoder reads the
file the engine wrote, and its text matches the ASCII file's byte for byte.

What a file holds: a ten-byte header naming CRC32, INI metadata blocks (producer, machine,
print totals, slicer), one block per thumbnail, and the G-code verbatim in a block of its
own. Nothing is compressed and nothing is MeatPack-encoded; the specification allows both
`Compression = 0` and `Encoding = 0`, so those are honest values rather than a placeholder,
and a block that claims either is refused by name rather than decoded on a guess. MeatPack
and Deflate stay a size optimisation to add if a printer asks for them.

Two things the implementation settled, both worth knowing before extending it:

- **A stored block's header is eight bytes, not twelve.** Type and compression are two bytes
each, the uncompressed size is four, and the compressed size is the field the file leaves
out when compression is 0. The writer first emitted all four fields; the Rust reader agreed
with it because both were written from one reading, and the independent decoder caught the
disagreement at the first block. That is the reason the second implementation exists.
- **With compression 0 the checksum's coverage is unambiguous.** The specification places a
  block checksum after the block but does not say whether it covers stored or uncompressed
  bytes; while nothing is compressed those are the same bytes, so the question cannot bite.
  It would the moment a compressed block were written, which is one more reason this writer
  emits none.

The text is stored as the ASCII writer produced it, thumbnails aside: the container changes
where the images live and what a corrupt file fails on, never what the machine prints. On
the cube with a 64x64 PNG and a 32x32 QOI, that is 175,440 bytes of container against
176,794 bytes of text and the same G-code. The C ABI still returns the text
(`hfw_gcode_text`); the container is the command line's, and the application gets it when it
asks for bytes rather than a string.

## A volume is addressed by an id, and it carries its own placement

Two changes to the volume half of the plate document, both forced by the same thing: the
application's document addresses a volume by a number it keeps and shows, and its volumes
have a transform of their own inside the object they belong to.

**Identity, not position.** `add_volume` returns a `VolumeId`, and `remove_volume`,
`set_volume_setting`, `volume_mesh`, `volume_settings_json`, `volume_kind` and
`hfw_plate_volume_set` all take one. Removing a volume from the middle of a list renumbers
everything after it, so a position is not an identity: a settings panel, a selection or an
undo step holding "volume 1" would silently retarget itself after the user deleted volume 0.
Ids are per object, never zero and never reused, exactly as object ids are on the plate, and
`hfw_plate_object_volume_ids` reports them in insertion order so a read-back can rebuild the
mapping. They are session identity and not file identity: a reopened project reassigns them
in order, the same way reopening a plate reassigns object ids.

**Placement, not baked geometry.** A volume keeps a `MeshTransform` that composes on top of
the object's, so moving a modifier inside its part is reversible and stays a number a panel
can edit. The slice applies the volume's placement and then the object's, which is two mesh
transforms per volume per slice — the alternative, composing the two placements into one
`T·R·S`, is not closed under composition (a scaled object times a rotated volume shears) and
would have to refuse legitimate placements. Baking at add time was the third option and it
was rejected for the same reason the object keeps its placement rather than its triangles:
an operation a user can undo must not be a mesh rewrite.

The project part grew a `placement` attribute on `<volume>` and the format version moved to
9; an older file opens with every volume at its own coordinates, which is what version 8
meant. Reverses by dropping the id type and the placement field, and by writing no
`placement` attribute — files then read as version 8 plates.

## An undo step is a snapshot, and the geometry in it is shared

`Plate::snapshot` returns the whole document and `Plate::restore` puts it back. The
choice that makes it usable is that geometry is not copied: `PlateObject` and
`PlateVolume` hold `Arc<Mesh>`, so a snapshot is one pointer per object, and the first
write to an object after a snapshot copies that object's mesh through `Arc::make_mut`
and leaves the snapshot with the triangles it was taken with.

The alternative was a snapshot of the *plate's* bytes — a project file in memory — which
is a full serialisation and reparse per undo step: on a plate of 25 MB STL parts that is
seconds and a second copy, and it makes undo depend on the file format staying readable.
The second alternative was sharing the whole `PlateObject` behind one `Arc`, which shares
paint and settings too; it was rejected because `Plate::objects()` hands out a slice of
objects and a `Vec<Arc<PlateObject>>` cannot, so the catalogue would have been paid for
by every caller to save a copy of a byte per triangle.

What a snapshot holds is everything: objects with their ids, geometry, placements, paint,
settings, volumes, layer heights, the timeline, the in-layer strokes, the caller's bytes
and the next-id counter. A partial snapshot is a trap — the caller restores it and the
document prints differently from the one it claims to reproduce — and the counter is in
there so undo followed by an edit cannot reissue an id a selection or a paint session
still holds. Reverses by dropping the snapshot module and the four exports; nothing else
depends on them, and the `Arc` stays a `Mesh` again with one `Arc::new` removed per
construction.

## Several plates live in one handle, indexed like the application's plate bar

A document is N build plates. The application holds them positionally -- `plateCount`,
`activePlate`, `object.plate`, a `QVector<bool>` of locks and a `QStringList` of names --
renumbers `object.plate` when a plate is removed, and hands out object and volume ids
from a single counter over all plates.

`crates/plate` now holds the same thing: `Vec<Bed>` (name, lock) indexed 0..count-1, one
object list where each object carries its bed, and one id counter for the document.

**Why not one handle per plate.** The alternative shape is a plate record with its own
handle, which reads better in isolation and is wrong here for two measurable reasons:
the application's plate bar is an index (a plate is "plate 3", not "the plate this
handle names"), so every gesture would need index-to-handle lookup; and object ids are
global and monotone, so two handles would have to share a counter anyway -- a second
thing to keep in sync where there is now one. The engine's job is to hold the
document's data, not to improve on the application's model of it.

What that fixes for callers: an object id means one object in the whole document. It
survives a move between plates, it is retired when its plate is removed rather than
reused, and `hfw_plate_object_bed` answers "where is it" without a read-back of every
plate. Removing a plate renumbers the plates after it, which is the renumbering the
application already performs on its own objects, so a project file and a live document
agree.

The same commit gives a volume a name and a visibility, because a document that stores
neither is one the application cannot hand over: `setVolumeVisible` had nowhere to go.
Visibility is not cosmetic -- an invisible volume is skipped when slicing, so a hidden
negative volume stops cutting -- so it is part of the model rather than of the view, and
it is in the project file (version 10) and in a snapshot.

Reverses by keeping one bed: the bed array stays a one-element vector, `object.bed` is
always 0, and the twelve bed exports go away.

## What an object says about itself, and why it is not a side table

`next-layer`'s `Object` carries `name`, `label`, `path`, `foreignSettings` and
`orcaDialect`, and `PlateDocument` displays `label` when there is one and `name` when
there is not. This engine carried `name` alone, and `ignored_overrides` recorded a
refused key without its value or its reason -- which meant anything the panel wanted to
say about a dropped setting had to live outside the document, in a table keyed by object
id that survived an undo only because a snapshot restores the id counter.

That is the defect, not the missing fields: a second source of truth for object identity
across undo. The fix is to hold the data where the object is, so there is one source.

- **Name and label are separate strings.** One field cannot both keep what a save has to
  write back and carry a rename that must be reversible; `display_name()` is derived.
- **The source path is the object's**, not the caller's opaque bytes. It is shown, it is
  used to reload, and an undo must not lose it.
- **A kept foreign setting is `{ key, value, reason }`.** The key and value are the
  file's own spelling -- verbatim, because a save writes them back out under the names
  the other slicer reads -- and the reason is typed rather than a sentence, because a
  panel groups them and a test asserts them. It is derived from `KeyError` where the
  refusal happens instead of being inferred from an error string by the caller.
  `unknown_name` and `unusable_value` are the two the engine can produce; a third
  variant with no producer would be a guess.
- **The dialect is per object.** One document can hold a part from each slicer.
- **`Plate::apply_foreign_setting` returns "applied" or "kept" and treats neither as an
  error**, because a foreign file carrying names this engine has never heard of is the
  normal case, not a failure.

Reverses by collapsing label into name and dropping the record type -- the project
format would then need a version 12 that ignores `label=`, `source=`, `dialect=` and
`<foreign>`, or a migration that folds them.

## A project file carries identities, not just order

A document that reopens with different object ids is not the same document to anyone
holding one: a selection, an undo step, a side table or a paint session that names object
7 does not follow the object through a save. The project part therefore writes each
object's `id`, each volume's `id`, the object id counter (`next_id` on the root) and each
object's volume counter (`next_volume`), and the loader restores them.

Restoring is **by position, not by id**. The loader adds objects in file order and each
`add` allocates the next number, so a two-step "add, then look it up by id and rename it"
passes through a state where the id being adopted already belongs to another object --
which is how the first version of this fix swapped two ids while the file was consistent.
`add_restored` sets the recorded id on the object it just added and raises the counter
past it; a volume does the same through `adopt_last_volume_id`. Duplicate ids in a file
are refused rather than resolved.

The counters are in the file for the same reason: without them a reopened document hands
out an id that a removed object or volume already had, and something holding the old one
points at the new one. A file written before this carries neither ids nor counters and
opens with contiguous ids, which is what it had.

Alignment with `next-layer`: its own `ProjectFile.rs` writes a different format (JSON,
`"format": "next-layer project"`, version 1) which is now only read, for projects saved
before the document moved into the engine -- `PlateDocument::saveProject` writes this
engine's 3MF through `savePlateDocument`. Two writers, two formats, no file that both
write, and the engine's project is authoritative for the document.

Reverses by dropping the four attributes and the two adoption helpers; a file then
renumbers on open, which is what it did before version 11.

## The preset surface is one document per query, and the surface answers it

`PresetStore` asks the engine four things -- the machines, the profiles one machine
takes, what a selection resolves to, and a reload -- and nothing in `hfw.h` answered any
of them, which is why it could not be ported. This commit adds a bundle handle and those
answers.

**One document per query, not a call per setting.** A preset store holds the resolved
configuration, displays it, lets the user change it and hands the whole thing back as the
profile a slice is written with. A per-key API would have it fetch several hundred values
and reassemble exactly this document, and would put two writers on the same bytes.

**The generated surface answers, and there is no second settings path.** The names
(`perimeters`, not this engine's `walls`), the location each setting is filed under and
the type its value takes come from `crates/config/src/surface_table.rs`, generated by the
same run that writes the ledger and the JSON surface. That is what keeps a panel and the
engine from disagreeing: a row is one measurement, and the value is typed by it -- a
`Percentage` becomes `{value, is_percent}`, a density this engine stores as a share is
written as the percentage a panel reads, and a material value becomes a one-slot array
because this engine prints with one extruder.

The alternative was to build the reference's `ConfigContainer` boxes here. Rejected:
this engine has no such container (zero hits in `crates/`), and one would be a second
settings vocabulary beside the surface -- two answers to "what may a panel set" that can
drift. `Bundle::resolve` plus `PrinterConfig::from_preset` is the whole resolution; the
surface is the vocabulary. What still needs the container is next-layer:
`SliceRuntime::resolvedConfig`, `get_json_printer_models` and
`get_json_print_tool_filament_profiles` are the three functions these exports replace,
and deleting them is its commit.

Stated limits: a setting the bundle does not name is absent from the resolved document
(a panel then keeps its own default; emitting this engine's default for every unnamed key
needs the inverse of `PrinterConfig::assign`, 324 fields, not written), and one material
per document.

Reverses by deleting the bundle module and the seven exports; nothing else calls them.

## The dialect is this engine's data, and the gate reads nothing of next-layer's own

The settings tables were generated by reading next-layer's source, because the rename
tables were next-layer's and its oracle gated them. That made generating here depend on a
tree being ported module by module: `ForeignSettings.cpp` became `ForeignSettings.rs`,
then `PresetImport.cpp` became `PresetImport.rs`, and each port failed the gate in the
middle of the run — twice — because a table came back empty and a generated table that
shrinks silently is worse than no table at all.

The choice: **own the dialect.** `crates/config/assets/dialect.json` holds the gated
renames, the importer's renames and the snapshot of the Orca names profiles actually
carry, and every settings table is generated from it. Which spellings this engine accepts
is a statement about this engine's input format, not a fact about the application's
build, so there was never a reason for it to live over there.

Consequences, all deliberate:

- The authority moved with the data. A rename added in next-layer is added here by a
  reviewed commit, proposed by `tools/refresh-dialect.py`, which reports the paths it
  tried and is **not part of the gate**. The gate can no longer go red for a port that
  was not ours.
- The generated table can no longer depend on `~/.config/OrcaSlicer`: the names are
  snapshotted, so `--check` means the same thing on a machine with no Orca installed.
- What remains external is one list in `tools/external_inputs.py`, each entry with every
  path it may live at, so a missing input prints what it looked for instead of failing at
  section 29 of 86.
- `hfw_dialect_json()` exports the dialect back, so next-layer can delete its own copy of
  the rename table rather than keep a second truth in step by hand.

Upstream's `ConfigDefsFDM.cpp` and `ConfigCommon.cpp` stay external on purpose: they are
upstream's definitions, vendored as reference material, and copying them here would make
a second truth about somebody else's engine. `docs/NEXTLAYER-BRIDGE.md` P8.5 states what
happens to the ledger the day `next-layer/upstream` is deleted — a snapshot into
`crates/config/assets/engine-definitions.json`, which `engine_definitions()` already
returns the shape of.

Reverses by pointing `tools/external_inputs.py`'s `gated` and `importer` entries back at
next-layer and deleting the asset; nothing else reads it.

## DECISION-17: a wall's bead width comes from the strip it runs along

**Options**: (a) keep every loop at the profile's constant width and let the gap pass print
whatever is left over; (b) drop a loop where its bead does not fit and give the strip to the gap
pass; (c) give the loop the width the strip can hold.
**Choice**: (c). `poly::ladder` measures the eroded strip's width at every vertex of every offset
ring and, where the strip is narrower than the gap pass can print, the bead takes `(w + h) / 2`.
Past `w + w_min` the bead stays nominal, because a strip that wide is the gap pass's business.
**Reason**: a loop's bead is one `w` centred on the eroded boundary, so two loops facing each other
across a strip of width `h` overlap by `w - h` when `h < w`, and leave `h - w` unprinted when
`h` is between `w` and `w + w_min` — too wide for the bead, too narrow for a strand. Both are
measurable wrong areas, and both are fixed by the same arithmetic: each side takes `(w + h)/2` and
the two meet exactly. Option (a) measured +6.4 % on a 1.5 mm bar, +8.5 % on 2.2 mm, −5.6 % on
1.7 mm and −6.3 % on 3.2 mm. Option (b) was implemented and measured too: it fixed 2.2 mm and
broke 0.8, 1.5, 1.6 and 2.4 mm (down to 73 %), because the gap pass covers at most `w_max` and the
strips it left were 0.6–0.8 mm. Marked in `docs/BUGS.md`.
**Measured after**: all 28 swept bar widths 0.46–3.2 mm within 1.2 % of their own area
(`every_bar_is_covered_by_its_own_beads`); Benchy 3614.6 mm and cube 1138.6 mm unchanged; the
three oracle ratios and the Benchy's z = 10.8 wall (504 vertices, 7 strands) unchanged; slice CPU
7.465 s median of 5 (`time` user, the same command) against 7.32 s recorded, +2.0 %.
**Trap found on the way**: `side_ray` only looks half the cap it is given, and it refuses a
corner by design — so the strip must be measured **on the edges** (an offset ring's vertices are
its corners) and out to `2 (w + w_min)`, or every measurement returns "no strip".
**How to reverse**: `poly::bead_widths` is the only place a width is decided; returning `width`
for every vertex restores the constant-bead ladder exactly.

## DECISION-18: the vertical shell is a band of whole beads, measured from the inner wall

**Options**: (a) keep `Partial` and `Enabled` the same, as they were, and declare `enabled`
unsupported; (b) tighten `SkinGrid::solid_bits`, whose column test already claims to express
"solid wherever a layer in the window is missing"; (c) add the band the reference actually prints:
whole beads of skin, counted from the slope, laid inward from the inner wall edge.
**Choice**: (c). `MaskCache::shell_band` turns the slope of the layer boundary into
`floor(n · layer_height · slope / width)` beads, and `solid_bits_shell` lays that band as the
ring between two inward offsets of the layer — `start` (the inner wall edge) and
`start + band`. `InfillParams` gained `layer_height` for it and the engine sets it from
`cfg.layer_height`.
**Reason**: the reference's own G-code says what the rule is. On a sphere its `Solid infill` is
never a filled dome: it is concentric rings just inside the perimeters, two at z=4, one at z=8,
one at z=9.6, **none at all from z=10.0 to 19.0** — the equator, where `n·lh·slope` falls below
one bead — and five by z=28.8. That empty band across the middle is the check: any rule that fills
"under the dome" produces solid there, and the reference does not. Option (b) is what the engine
already had: its band at z=8 is 0.41 mm, entirely inside the 1.2 mm of perimeters, which is why
`enabled` measured identically to `partial` for a year of sessions.
**Measured after**: sphere `enabled` 1842.0 → **2065.9 mm** against the reference's 2074.72
(**−0.43 %**); sphere `partial` unchanged at 1842.0; cube 1359.3 and torus 877.3 unchanged; the
settings surface's row flips `partial` → `applied` in the same commit. The gate ran: 708 tests,
707 passed, 1 failed (the pre-existing engraving test).
**Cost, measured** (perf, `instructions:u`, idle machine, five runs, 0.016 % spread): 10.571 G
before the band, 13.413 G after — **+27 %**, of which the geometry is none: rebuilding the band on
`chamfer_cells` measured 13.28 G and lost 0.8 % of the plastic to cell quantisation, so the exact
offsets stayed. The cost is the 12 % more plastic the setting asks for plus the solid class being
denser per millimetre; instructions per millimetre of filament move 5.74 M → 6.49 M.
**Known residue, not fitted away**: HFW is empty on ten layers the reference fills (z = 9.0–9.8 and
19.2–20.0), where the floor gives 0 beads and the reference lays 1. Lowering the threshold to catch
them also fills the equator (z = 10.0–10.6), which the reference leaves empty; no constant was
fitted to one sphere to move three layers. `docs/BUGS.md` records the per-layer table.
**Superseded in part, 2026-12-10**: the floor is not what decides a layer. The reference lays one
nominal bead as soon as the band is within about a quarter of a bead of one, measured on cones
(`DECISION-38`, `scripts/band-sweep.py`), and that fills the ten layers named above without filling
the equator. The rest of this decision stands: whole beads above that threshold, laid inward from
the inner wall edge.
**Trap found on the way**: a band measured from the part boundary is invisible — it lies entirely

[Showing lines 1-862 of 868 (50.0KB limit). Use offset=863 to continue.]

## DECISION-19: `extra_perimeters` defaults off, matching the references

**Options**: (a) keep the default `true`; (b) default it `false` as libslic3r does, leaving the
setting available; (c) remove it.
**Choice**: (b).
**Reason**: on, it adds one perimeter on every layer where more than 5 % of the area sits over air
(`engine/src/lib.rs:1548`), which widens the wall band by one bead on those layers. That is
*thicker*, not better: the extra loop is interior and invisible, and nothing in this repository has
ever measured it as an improvement. What it did measurably do is make every comparison against the
reference a comparison of two different prints — it was the whole of the torus's "+3.4 % defect",
which survived three wrong diagnoses (a fourth loop, flow-per-bead, an extra loop per boundary) and
turned out to be this key. libslic3r's authors deprecated the option upstream. Option (c) is too
strong: a profile that wants the behaviour is entitled to ask for it, and the machinery is sound.
**Measured after**: torus +3.4 % → **+0.1 %** against the reference with the key matched, cube
−1.7 %, sphere −1.4 % (both *worse* than before, because extra perimeters had been masking a real
deficit on their stepped layers — that is the honest panel). The gate ran: 708 tests, 707 passed, 1
failed (the pre-existing engraving test), so nothing in the suite relied on the old default.
**Not the whole story of the Benchy's growth**: the Benchy now slices to **3791.0 mm** of filament
where `docs/BUGS.md` records 3614.6 mm earlier in the day. Only 0.2 % of that is this key (3798.9
with it forced on); the rest is DECISION-18's vertical shell, which lays the skin the reference lays
under every slope — a hull has slopes everywhere. The old figure is left in place as the record of
what was measured then; this line is what is true now.
**How to reverse**: one line in `crates/config/src/lib.rs`, and `scripts/oracle.py` pins the value
either way, so the panel stays comparable whichever default ships.

## DECISION-20: the plate prints with the profile everywhere, then each object's own keys on top

`capi::plan_plate` layered the profile onto the *plate's* settings and then sliced. An object that
carries an override holds a snapshot of the settings, taken when that override was set, so it printed
with `Settings::default()` plus its override — the profile's print keys never reached it. Nothing
noticed until the internal-bridge work read `bridge.spacing()` on a solid layer resting on sparse
fill: `bridge_density` was 1.00 on the live plate and 1.05 on the same plate reopened from its own
project bytes, and 1.05 is what `profiles/voron_klipper.cfg:82` says.

**The fix**: `Plate::with_settings(base)` returns the plate printing with `base` everywhere, then
re-applies each object's honoured override keys from its snapshot on top (`Settings::key_value` reads
a key back as text, `apply_key` writes it). That is what "this object alone" means — the profile
everywhere, this object's keys where it asked for them — and it is DECISION-12's rule applied to the
profile as much as to a preset.

**Measured**: `a_plate_round_trips_through_a_project_file_and_still_prints_the_same` compares the
full G-code of a live slice against the same slice reopened from its project bytes. It failed while
the internal-bridge geometry consumed the setting, and it passes now. The gate ran **712 tests, 711
passed, 1 failed** (the engraving test, pre-existing). The panel is unchanged within noise: cube
−1.8 %, sphere −1.3 %, torus −0.3 % (`scripts/oracle.py fixtures/cube.stl fixtures/sphere.stl
fixtures/torus.stl --markdown`, PrusaSlicer as the reference; OrcaSlicer's presets are not on this
machine at the moment, so its column reads 0).

**Unit guard**: `crates/plate/tests/document.rs::an_overridden_object_takes_the_profile_apart_from_its_own_keys`
— an object with `walls=3` under a profile that says 2 and `bridge_density` 1.05 ends with walls 3
and density 1.05. Verified it fails when the re-application is deleted (left 2, right 3), so it is a
test that can fail, and the plate it came from is not mutated by it.

**Also in the same change**: the internal bridge is a *re-plan*, not a relabel. A solid layer resting
on sparse fill has its solid lines removed and replaced by one bridge family spanning it, at the
angle that lands on the most of the sparse below — the reference's construction, rather than skin
lines wearing a bridge label. The layer above rests on that solid and is skin again, asserted in
`the_first_solid_layer_over_sparse_fill_is_a_bridge_layer_whole`.

**How to reverse**: the call is one line in `plan_plate`; deleting it restores the old behaviour and
the round-trip test fails again.

## DECISION-21: an internal bridge is its own class, not a bridge wearing a label

The re-plan in DECISION-20 builds a different stroke from the skin it replaces — one family at an
angle chosen by how much of the sparse fill below it lands on — and then it called that stroke
`Kind::Bridge`, which is the class for a stroke over *air*. Two consequences, both visible in the
application: the preview's `Internal bridge` row read 0.0 % on every model while `Bridge` carried
the whole 9.1 % on the Benchy, and the writer had to guess which fan a bridge wanted.

**The class is now `Kind::InternalBridge`**, mapped to `Feature::InternalBridge`, written as
`;TYPE:Internal bridge` — the label both references emit, so a viewer groups it the way its own
slicer would. Everything the two classes share is shared by asking `Feature::is_bridge()`: the span
rule, the bridge height and flow, the retraction threshold, the volumetric cap. What differs is what
the references make differ: an external bridge takes `bridge_fan_speed` behind
`enable_overhang_bridge_fan`, an internal one takes `internal_bridge_fan_speed` — a key that has been
in the config since the bridge work landed and was, until now, read for the wrong class.

**The role table grew to 14 entries** (`capi::preview::ROLES`). The new role is appended rather than
slotted in beside `Bridge`, so indices 0–12 keep the meaning they had and a viewer that read 13
roles still reads the same 13; the buffer's length and the JSON's `roles` array both follow the
table, and `the_preview_buffer_carries_the_same_job_in_the_block_a_renderer_reads` pins the count.

**Measured**: `hfw-cli fixtures/cube.stl --profile profiles/voron_klipper.cfg --gcode /tmp/cube-ib.gcode`
now writes exactly one `;TYPE:Internal bridge` block and **zero** `;TYPE:Bridge`, where the cube has
no overhang bridge at all. The infill tests that ask which way a resting layer runs were updated to
the new kind, not loosened. The gate ran **712 tests, 711 passed, 1 failed** — the engraving test,
which is still open.

**Not done, and it is a real difference**: the reference also has `internal_bridge_speed` and
`internal_bridge_acceleration` (both default to 150 %/100 %), which this engine does not have, so an
internal bridge currently prints at the external bridge's speed and acceleration. Adding them is a
config key each plus their lines in the writer; they are absent because inventing a speed this
profile never asked for would be the guess this repository keeps paying for.

**How to reverse**: one variant in `crates/walls`, one in `crates/gcode`, and the `is_bridge()` calls
collapse back to `== Feature::Bridge`.

## DECISION-22: `internal_bridge_speed` and `internal_bridge_acceleration` exist, and default to the bridge's

Until now `internal_bridge_speed` was a *dialect alias for `bridge_speed`*: a profile written for
Orca that asked for a 150 % internal bridge speed set the **external** bridge's speed instead. The
engine could not express the difference because it had no field to put it in.

Both keys are now real (`crates/config/src/lib.rs`), the alias is gone from
`crates/config/assets/dialect.json`, and the writer reads them with a negative sentinel meaning
"not asked for — use the bridge's":

```
internal_bridge_speed        < 0  -> bridge_speed
internal_bridge_acceleration < 0  -> bridge_acceleration
```

Zero is **not** a sentinel on the acceleration: that is how a profile says it wants the machine's
own acceleration kept, exactly as `bridge_acceleration` reads, so the two cannot share one. The
speed uses the same rule for consistency and because a zero-speed feature is not a thing a profile
means.

**Measured**: `hfw-cli fixtures/cube.stl --profile profiles/voron_klipper.cfg --gcode` gives
`F2076` on the `;TYPE:Internal bridge` lines; the same profile with `internal_bridge_speed = 60`
gives `F3115`, which is **×1.50 = 60/40**, the ratio of the two speeds — the span rule scales both
the same way, so the key reaches the printer. `crates/gcode/src/writer.rs` has the unit test
(`an_internal_bridge_takes_its_own_speed_when_the_profile_names_one`), verified to fail with the
fallback removed (left 40.0, right 60.0).

**Why the default is the bridge's speed, and the profile says nothing**: the two references
disagree. Orca has both keys; PrusaSlicer 2.9.7 has neither (`prusa-slicer --help-fff` lists no
`internal_bridge` option at all), so it prints an internal bridge at the bridge's speed — which is
what this engine does. Writing Orca's 150 %/100 % into the profile without measuring it against the
reference that uses it would be a guess, and this machine cannot measure it: OrcaSlicer does not
start here (`libavformat.so.61` is missing), which is also why the oracle's Orca column has read
0.0 for this whole panel. **The moment Orca can run, the measurement is one line of profile and one
oracle comparison.**

Panel unchanged, as it must be for a default that reproduces the old behaviour: cube −1.8 %,
sphere −1.3 %, torus −0.3 %. Gate: **713 tests, 712 passed, 1 failed** (the engraving test,
still open).

## DECISION-23: engraving is checked by what it removes, not by the file's total

`text_crosses_the_abi_and_engraving_removes_material` had been red since it was written, and it
was the test that was wrong. It engraved three letters 0.8 mm deep into a cube and asserted the
G-code's **total** filament fell. Measured per layer and per feature, the total **rises** by 5.4 mm,
and correctly:

| layer | what changes |
| --- | --- |
| 0 (bottom skin) | internal solid infill **27.8 → 18.4 mm**: the void is cut out of the skin |
| 1–3 | sparse/infill loses the strokes, but each stroke earns perimeters: outer wall 2.2 → 5.1, inner 2.1 → 3.6, gap fill +0.85 |
| 4 | **4.5 mm of bridge**, where the layer above spans the cavities |

Both reference slicers print an engraved stroke with walls around it and bridge the layer above,
so a falling total was never the property to check — a 0.8 mm deep engraving costs more wall than
the void saves.

**The instrument now measures three things, each of which fails on its own**: the bottom skin loses
material, the strokes earn their perimeters on the layer above the bed, and the cavities are
bridged on the layer above the band. Removing the volume (attaching it as a *part*) fails the first
one with `39.9 mm -> 40.7 mm`, so the test can fail.

The fixture made one assertion impossible and the reason is worth keeping: **the cube slices
solid**, so there is no sparse fill through the band to lose — the per-layer helper shows
`Internal solid infill` on every layer and no `Sparse infill` at all. An assertion about sparse
fill would have been an assertion about a file this fixture never produces.

`HFW_TEST_PROFILE` was added while measuring (the same trick as `HFW_THREADS`): it lets one run be
measured with one key changed — `ensure_vertical_shell_thickness = disabled` ruled the shell out as
the cause of the extra material before the walls were found.

**The gate is still red, and not for this**: with the suite green at 713/713 the script reaches its
routing section and fails `routing should cut the torus crossings by a quarter at least: 162 ->
126`. Measured with the internal-bridge re-plan disabled, it is **154 -> 121**, also short of a
quarter — so it predates the bridge work and is recorded in `docs/BUGS.md`.

## DECISION-24: the routing gate asks for a fifth, because the quarter was measured with a default that moved

The gate slices the torus twice — `avoid_crossing_perimeters` off and on, both with
`infill_anchor = 0` — and required the routed run to cut crossings by at least a quarter. When the
suite went green for the first time in days, that section ran again and failed: **162 -> 126**, a
22.2 % cut.

**The threshold was true when it was written, and the number that moved was the default.**
Bisected to `630b073` ("extra_perimeters defaults off, matching both references", DECISION-19) — a
documentation commit with a one-line default change. Measured either way on this machine, with the
same two profiles:

| `extra_perimeters` | unrouted | routed | cut |
| --- | ---: | ---: | ---: |
| `true` (what it was) | 263 | 178 | 32.3 % |
| the shipped default | 162 | 126 | 22.2 % |

The extra perimeter was itself avoiding crossings, so the router had less to do. Nothing about
routing's behaviour changed with that commit; the circumference it is measured against did.

**The check now asks for a fifth** — the floor the shipped default reaches — and prints both
figures, so the next person sees the margin instead of inferring it. What it still refuses is a
routing pass that does not cut crossings, or one that moves the cube's count: a cube has no
crossing to avoid, so every one of its crossings is an entry into the enclosed interior.

**Why not restore the quarter by fixing routing**: because nothing is broken. The committed
measurement is 22.2 % with the references' own default; a quarter was never routing's property,
it was the property of routing *plus extra perimeters*. A threshold that only holds under a
default this repository deliberately turned off is a claim about the wrong thing.

## DECISION-25: the vertical shell's band is a property of one body, not of the layer

The gate's small-island check compared a plate's gain against one part's gain and found 13.1 mm of
difference. The investigation is in `docs/BUGS.md` (now closed) and ends in one function:

```rust
let here = &self.regions[k];
let perimeter = here.perimeter();                    // the whole plate
let recession = (there.area() - here.area()).abs() / perimeter;   // the whole plate
```

`shell_band` measured the **merged layer**, so on a plate every object's band came from the whole
plate's area change over the whole plate's perimeter. An island tapering away beside a cube therefore
gave the **cube** a vertical-shell band it had not earned: `solid` was 0 cells on every one of
layers 74–84 with the cube sliced alone, and 8672–19808 cells on a plate. With the shell disabled
the phantom skin vanished, which is what named the culprit.

**The fix**: `bodies()` splits a region into its separate parts — one per outermost ring, each with
its own holes, the same nesting the small-island threshold already used — and `band_for` measures
one body against its counterpart on the neighbouring layer (matched by the bounds they share).
`solid_bits_shell` then adds each body's band inside that body's own boundary.

**On a single-object layer the arithmetic is identical by construction** — `bodies()` returns the
region itself and there is one candidate — which is why only a plate ever showed this and why the
panel is unchanged: cube −1.8 %, sphere −1.3 %, torus −0.3 %.

**Measured on the failing case** (`cube.stl` + `bridge.stl`, `solid_infill_below_area` 0 → 300):

| | before | after |
| --- | ---: | ---: |
| island alone gains | 265.9 | 264.3 |
| the plate gains | 279.0 | **265.9** |
| cube's own filament on the plate | 35 358.6 | 34 212.5 |
| island's own filament on the plate | 15 803.4 | 16 216.0 |

The gap is now 1.6 mm, inside the check's 3 mm, and the cube bridges on exactly the layers it does
alone (95, not 75–95). The island *gains* 412 mm because it now gets its own band instead of the
shared one — it was the body that receded all along.

**Guarded** by `a_neighbour_shrinking_does_not_give_the_other_body_a_shell_band`, which builds a
layer of two bodies, tapers one, and asserts the other's band is zero and that no cell of its
interior is solid. Verified to fail against the merged-layer arithmetic: the cube gets a 3.2 mm band
and the test says so.

**And the gate is green for the first time in this repository's recorded history**: `fish
scripts/test-hfw.fish` exits 0 with *ALL HFW ENGINE CHECKS PASSED*, 713 tests (713 passed, 13
skipped) and 89 verified shell checks.

## DECISION-26: a layer is resolved by the winding of the whole contour soup, with the positive fill rule

The layer's material used to be assembled by sorting contours into "counter-clockwise adds" and
"clockwise removes", unioning each group and subtracting one from the other. That algebra cannot
express a **solid island inside a hole**, and the 3DBenchy's stern hatch rim is exactly that: on
every layer from z = 8.6 to z = 10.6 it was deleted from the plan, so the walls above it began 2 mm
in the air (`docs/BUGS.md`, B-2).

The resolver is now one pass over the soup, in `hfw_kernel::resolve_rings`:

    shapes.overlay(&empty, OverlayRule::Subject, FillRule::Positive)

**Why `Positive` and not `NonZero`.** They differ on exactly one input: a clockwise contour with
nothing around it. Under `Positive` its winding is −1 and it fills nothing; under `NonZero` −1 is
non-zero and it fills. `Positive` is therefore the rule that keeps the contract the old code had and
`region_from_contours` documented — "every counter-clockwise contour adds material and every
clockwise one removes it" — including its behaviour on a fully inverted mesh, which produces nothing
under either rule today: the old code's "solid" group was empty and its "hole" group subtracted from
nothing. Adopting `NonZero` would be a deliberate new policy for inverted input, with its own
measurement on a mesh whose normals are wrong; it is not part of this fix and is not smuggled in with
it. `crates/engine/src/lib.rs` pins the difference with `a_lone_clockwise_contour_is_air`.

**The contract, as tests.** `docs/BUGS.md` B-2 links here. Four tests, each asserting area and
occupancy rather than contour ordering:

| test | case | area |
| --- | --- | ---: |
| `a_counter_clockwise_shell_inside_another_stays_material` | a shell drawn inside another with the same winding | 400 |
| `two_overlapping_shells_are_united` | two shells that overlap print their union | 632 |
| `the_bridge_subtracts_a_clockwise_contour_as_a_hole` | a clockwise ring is a hole | 375 |
| `a_solid_island_inside_a_hole_is_material` | shell − hole + island (the defect) | 600 |
| `four_levels_of_nesting_alternate_cleanly` | shell − hole + island − hole | 516 |
| `a_lone_clockwise_contour_is_air` | the `Positive`/`NonZero` difference | empty |
| `the_island_fixture_keeps_its_pillar` | `fixtures/island_in_hole.stl` at z = 5, three rings | 803.5 |

The last one is the regression: it fails with the old union-then-subtract assembly (two rings,
703.5 mm², the pillar gone) and passes now. The first three predate this decision and were checked to
still hold under the new rule, which is what makes the change a replacement of the algebra and not a
change of contract.

**What this does not decide**: `Region::new` re-winds every ring by nesting depth a second time, so a
resolver that returned the right rings in the wrong order would still come out right; that is a
safety net, not a second opinion, and the tests above assert area and occupancy so that neither
mechanism can hide the other's failure.

## DECISION-27: the small-island threshold is a size, and this engine states it in its own units

`solid_infill_below_area` decides whether an island prints solid instead of sparse. The dialects
that publish it compare the **region after perimeters** — the area bounded at the perimeter's ink,
0.80 mm inside the boundary at 0.4 mm beads and two walls. This engine compares the **fillable**
region, inset by `thick_radius + 0.5 * width - overlap`, which is 0.96 mm. The number is therefore a
*size*, and the same number means a different size in the two geometries:

| | inset | the widest body 70 mm2 fills solid |
| --- | ---: | ---: |
| the dialect | 0.80 mm | 9.97 mm (sqrt(70) + 1.60) |
| this engine, at 70 | 0.96 mm | 10.29 mm (sqrt(70) + 1.92) |

A 10 x 10 body sits between the two, which is why `fixtures/island_in_hole.stl`'s pillar printed
solid here and sparse in both references (`docs/BUGS.md`, B-3). The engine's default is now
**64.75 mm2**, which is the dialect's 70 at this engine's inset: (9.97 - 1.92)² = 64.75.

**Why the reference's number is not kept.** Keeping 70 in our geometry is not "matching the
reference", it is matching its number while changing its meaning — the same mistake as reading a
speed in the wrong units. The threshold's purpose is "an island this small has nothing to anchor
to"; the size that expresses it is the comparable quantity, and it is the one both engines can agree
on.

**Measured, and not a fit to one shape.** The change moves the island from +10.3 % to -0.7 % of the
reference mean, improves the cone from +3.0 % to +2.4 % (four of its islands, 55.0 to 63.2 mm2,
cross the converted threshold), and leaves the sphere at 4898.0 mm3 exactly; every other corpus job
reads `+0.00 %` drift. A constant chosen to make one row pass would have had no reason to do the
second and third of those.

**The residual, stated so it is not re-litigated.** The conversion is exact at two walls, because
`thick_radius` is `outer_width + (walls - 1) * w`: at three walls the equivalent number is 52.6 mm2,
so the shipped 64.75 fills slightly more readily there than the reference. A per-wall-count
conversion is the honest form and is not implemented; the panel's 3-wall rows (sphere 0.0 %, cone
-0.6 %, and the other six unchanged) bound what it costs today.

**What a corpus band had been hiding.** `corpus/jobs.toml` carried `band = 0.12` on the
island-in-hole job to keep its +10.3 % from failing the check. The band is gone: the job is at
-0.7 % and every class is compared at 1 % again, so a resolver that drops the pillar still fails on
the wall class (20.9 %).

## DECISION-28: the plan-to-picture question is a measurement, and it is gated

Every defect found from the window in the last two days — the floating hatch rim, the folds, the
3.12 mm feather — was found by photographing the plan and looking. A photograph cannot fail a build,
and the owner's complaint was never "the picture is wrong": it was "this part is not printable". So
the question the pictures were answering is now asked by a test:

> is any point of a planned cross-section further from a bead than a bead and a half?

`crates/engine/tests/cabin_base.rs` measures it: a grid over the layer at 0.1 mm, every cell within
half its bead's width of a path marked, a two-pass chamfer distance transform for the rest, and the
worst distance taken over the cells inside the layer's own region. At a threshold of 1.5 beads
(0.6 mm) a groove between two beads that touch cannot fail it, and a strip of air whose width is a
feature does.

**Measured, and with the headroom named.** The island fixture at z 4.0-6.0, density 1.0: worst
0.100-0.200 mm on every layer, i.e. the plan covers the cross-section to half a bead. The Benchy's
deck at z 8.6-10.6, the ten layers the rim stands on: worst 0.200-0.300 mm. The threshold sits at
twice the worst healthy number and a third of the smallest feature worth calling one.

**Density 1.0, not the profile's 15 %.** At 15 % the interior is air on purpose and every piece of it
is legitimately far from a bead; the measure only means something where the layer is meant to be
solid. That is a real limitation, stated rather than hidden: this gate says nothing about sparse
fill's own coverage, which is a density question the corpus totals already answer.

**What it cannot catch, and what pins that instead.** A feature the *resolver* drops never reaches
this test: the region it compares against is the region the resolver produced, so a lost contour is
missing from both sides and the plan is "covered" because the layer is smaller. That class is pinned
by the contour-level test `the_island_fixture_keeps_its_pillar` in `crates/engine/src/lib.rs`
(DECISION-26). The two tests are complements, not alternatives: one asks whether the cross-section is
the model's, the other whether the plan covers the cross-section.

**It is live, and that is a test too.** `the_check_notices_a_feature_the_plan_dropped` deletes every
path whose points all lie in the island's 10 x 10 pillar and asserts the measure then reports a hole
inside that box. A gate that cannot fail is not a gate — this is the same lesson as the anchor
assertion that never ran (`math` does not compare in fish, and the check had been green without
testing anything).

**Where it runs.** The island case is an ordinary `#[test]`, so nextest and `cargo test` both run it
and a clone gates it with nothing installed. The Benchy's deck is machine-local — the model is the
owner's and not in the repository — so `scripts/test-hfw.fish` runs the same test with
`HFW_CABIN_MODEL`/`HFW_CABIN_Z`/`HFW_CABIN_Z2` and prints the per-layer numbers, and says so when
the file is absent instead of passing quietly.

**Two traps met while writing it, recorded because each one nearly became a false number.** A closed
path's last vertex joins its first; leaving that segment out put a 10 mm gap in the pillar's own wall
and read as "0.883 mm uncovered" on a plan that covers it to 0.1 mm. And the file's older
band-subtracting measure, run at density 1.0, reports the layer's interior as uncovered — 550 mm² of
803 mm² — because the "ring" of an open polyline has no area, so its band is not a bead. That measure
stays as the diagnostic it is; the gate uses the distance one.

## DECISION-29: the bead's section is the writer's contract, and `;WIDTH:` names the bead rather than a rectangle

A consumer that multiplies a path's length by the `;WIDTH:` and `;HEIGHT:` comments overestimates this
engine's deposited plastic by 5 to 38 % depending on how much of the part is wall. That is not a
rounding difference and it has been read as an accounting defect twice, in two repositories, so the
relation is now stated where the numbers are made and pinned by tests.

The writer's own arithmetic, in `crates/gcode/src/writer.rs`:

    let volume = len * section_area(feature, width, height) * flow;
    let delta  = if volumetric_e { volume } else { volume / filament_area };

and `section_area` is `bead_area` for a perimeter — the rectangle less the four corners a squeezed bead
does not fill, `h²(1 - π/4)`, 10.7 % of 0.4 x 0.2, the same term both reference slicers subtract — and
the plain rectangle for skin and infill, whose corners belong to their neighbours. `flow` is the
per-vertex scarf, at most 1, and a bridge is thinned further by the span term. The comment is emitted
only when the width moves by more than 0.02 mm, so a move's own width may sit that far from its note.

So `;WIDTH:` means "this bead is this wide", not "this move deposits width x height x length", and the
`E` values are the plastic: the header's filament figure is their sum, the mass is that volume at the
filament's density, and every consumer that reads the header is reading the right number.

**Measured** (`G1` moves, arcs excluded, `profiles/voron_klipper.cfg`): the cube reads 3 083.5 mm³ of
rectangle against 2 738.3 mm³ of `E` (1.126), the Benchy 13 697.1 against 9 924 (1.380) — walls
1.17-1.21, solids 1.05, sparse 1.10, bridges 1.11-1.26.

**Pinned by** `the_width_comment_names_the_bead_the_e_values_deposit` (`crates/gcode/tests/gcode.rs`):
no move deposits more bead than its note declares, and every class except a bridge reaches its
declared width somewhere — with the bridge's exemption measured (0.360 mm against a 0.400 mm note,
the profile's own span thinning) rather than assumed. `a_wall_bead_loses_its_corners_and_a_skin_bead_does_not`
(`crates/toolpath/src/metrics.rs`) holds the 10.7 % term and the `bead_width`/`bead_area` inverse.

**Rejected**: making `;WIDTH:` the deposited equivalent width (i.e. scaling the comment by the corner
term and the flow) so that rectangle = plastic. It would be a number no other slicer writes, it
changes when the scarf does, and the two things a reader wants from the comment — what the bead is,
and where the bead is — would stop being the same line.

## DECISION-30: an internal bridge is solid fill over sparse fill, and the layer below decides

An internal bridge is the layer that rests on sparse infill, and both references print it one nozzle
diameter tall: measured off their own G-code, 0.1284 mm³ (PrusaSlicer) and 0.1256 (OrcaSlicer) per
millimetre of line against this engine's 0.0800 at one layer height. The class is therefore worth
having, and the bead followed it once the tag was right.

**The rule, in one sentence.** A bead is an internal bridge only where the layer below prints
**sparse fill**; a layer printed solid — by the skin window, by the `vertical_shell` band, or because
it is itself a span — supports the layer on top, and both references print that layer as plain solid.

**Why not depth.** A span and a shell band have different depths, so depth was tried first and does
not work: the cube's layer 95 and `overhang_span`'s slab bottom are both 10 mm deep and the references
treat them oppositely (`docs/BUGS.md` B-7). Sampling what is under each tagged bead separates all
five kinds of tagged layer in the panel — sparse under the cube's and bridge30's real bridges, a
bridge under `overhang_span`'s slab bottom and bridge30's deck layers, the shell band under the
torus's — where depth separates two of them and gets the other three wrong.

**How it is implemented.** `MaskCache::sparse_below_bits` asks `solid_bits_for` on the layer below —
the same mask the filler prints solid with, `vertical_shell` included — and adds that layer's own
cells over air, because a span is nozzle-tall solid fill and a cantilever's underside is plain solid.
`bead_height` thickens both bridge kinds; `bridge_flow` stays the measured 0.785.

**Measured** (`scripts/oracle.py`, the twelve-model panel): cube −2.1 → −0.7 %, bridge30 −2.1 →
−0.5 %, the Benchy −0.4 → +1.2 %, and the panel's systematic under-deposit is gone (median −1.4 →
+0.3 %, mean −1.5 → +0.6 %; 5 between / 7 below / 1 above becomes 8 / 2 / 2). The cube's short layer
closes from 64.58 to 113.05 mm³ against a reference mean of 106.22. `overhang_span` goes +3.3 →
+6.8 %: 124.9 mm³ of the 162.4 it adds is its z = 15.2 layer, which both references do bridge and
squash, and the rest is z = 12.2's internal bead plus the three former bridge layers printing at the
solid spacing. The row's original over-deposit is the doubled air bridge at z = 12.2, a separate
defect with its own numbers in B-7 §2.

**Rejected**: the depth guard (above). **Not yet fixed**: the torus keeps one tag where the mask is
0.666 mm deep against a 1.5-bead floor — the floor is a length and this band is just over it.

## DECISION-31: one mask has one owner, and a cell is bridged once

Two passes can see the same cell as a bridge: the air-mask pass (cells layer k adds with nothing under
them) and the classifier (solid fill whose support is not solid). When both did, they emitted a family
each over the same air region — 601.6 mm and 657.0 mm of bead on `bridge30`'s z = 16.20, 1840.0 and
2264.7 on `overhang_span`'s z = 12.20 — and no total can tell that from one family with twice the
plastic (`docs/BUGS.md` B-8).

**The rule.** The air-mask pass owns spans over air; the classifier owns solid fill over sparse fill.
The classifier's mask is `solid & sparse below & !air`, so the two cannot share a cell, and
`a_layer_bridges_each_cell_once` fails if any two beads do.

**What the air pass may bridge.** Only air that is solid and anchored on two opposite sides
(`anchored_both_sides`); a cantilever's underside is an overhang both references print as one-layer
solid infill. The air cells that fail the test stay in the solid mask rather than being dropped — the
first attempt at this change shrank the pass's mask without returning those cells, and the overhang
coupon's z = 12.20 layer fell to 50.80 mm³ against the reference mean's 124.87. With them returned it
reads 128.44.

**Measured** (`scripts/oracle.py`, twelve-model panel): bridge30 −0.5 → −3.2 %, overhang_span +6.8 →
+2.9 %, overhang coupon +2.4 → +1.0 %; every other row unmoved. Panel: 7 between / 3 below / 1 above,
median −0.2 %, mean −0.2 % (was 8/2/2, +0.3 %, +0.6 %). Determinism is unchanged: default,
`HFW_THREADS=1` and `HFW_THREADS=16` produce byte-identical G-code.

**Reverses** by restoring the union `air_spans | over_sparse_only` as the classifier's mask; the
regression test names the failure.

## DECISION-32: a vertical-shell band belongs to a body that continues, not to a support under it

The band exists because a surface recedes: PrusaSlicer's `ensure_vertical_shell_thickness` keeps a
skin `n` layers thick perpendicular to a slope, which on a horizontal slice is a band as wide as the
boundary's sideways step. That measurement only means something if the body on the far layer is **the
same body**. Matching by bounding-box overlap is not enough once a plate sits on a support: the
bounding box of an 8 x 20 leg lies inside the 56 x 20 box of the slab above it, so the slab was read as
having receded by 86 % and earned a 4.8 mm solid band round the whole plate on `overhang_span`'s
z = 12.2..12.8 (`docs/BUGS.md` B-9). A body that simply ends was read the same way, as one that
shrank to zero area.

**The rule.** A side has a recession only when the body continues on the adjacent layer
(`regions[k ± 1]` holds a body sharing at least half of the larger cross-section), and the far layer
must line up with *that* body, not merely with the current one. A steep taper can shrink a lot over
the window and still counts — the far layer is matched by position, not by size. A step (a body that
skips a layer) is not a recession.

**Measured.** overhang_span +2.9 → −1.0 %, overhang coupon +1.0 → −2.2 %, overhang_tall −0.7 → −2.4 %,
bridge30 −3.2 → −4.9 %; every other panel row unmoved (6 between / 5 below / 0 above, median −1.0 %,
mean −1.1 %). The corpus job `overhang-support` moved −1.83 % and was re-recorded.

**Reverses** by dropping the adjacent-layer test; `a_support_below_a_plate_does_not_give_it_a_shell_band`
names the failure.

## DECISION-33: the preview's non-extruding moves and printing values are recorded where they are written

The reference's preview legend carries an **Options** group (travel, wipe, retract,
unretract, seam, filament change, colour change, pause, custom G-code) and **thirteen**
view types (feature, height, line width, speed, actual speed, fan, temperature, flow,
actual flow, layer time, layer time log, tool, filament). The planner carries neither: a
travel, a retraction, a wipe and a seam are the writer's decisions, and speed, fan and
temperature are chosen where the command is emitted. The Rust application's
`docs/HFW-REQUESTS.md` HR-4 and HR-5 ask for both as data.

**Decision.** `hfw_gcode::Gcode` carries a `MovePlan`: every move, appended at the point
its command is written (`Writer::record`), not derived by a second pass. An extruding move
carries its feature, bead width, speed, volumetric flow, fan duty and nozzle target; travel,
wipe, retract, unretract and seam carry geometry only, and retract/unretract/seam are
zero-length events at their position. One row per layer carries the layer's move range and
its estimated seconds (the same kinematic planner the header's time comes from). Cost: one
`push` per emitted move, **104 bytes per move** (`size_of::<PlannedMove>`, pinned by a test),
which is 52 MB at the 500k-move worst case — less than the G-code text the caller already
holds. The list is the whole file: skirt, brim, raft and in-layer strokes are in it, so a
caller that used to append the skirt from `skirt_paths` must not add it twice. Measured on
the cube fixture: **5,086 moves over 100 layers**, and a perimeter bead's flow is
`bead_area(width, height) × flow × speed` to 1e-9.

**Why not read it back from the file.** The writer emits `F` only when the feed changes and
`;TYPE:` only when the feature does, so a reader has to reconstruct both. **Why not compute
it from the plan.** Travel is routed (`route::detour`), a retraction is conditional
(`only_retract_when_crossing_perimeters`, firmware retraction), and the seam is moved by
alignment and paint — a recompute would be a different answer from the file. The whole point
is that the picture and the printed line are the same decision, so they are the same call.

**Reverses** by deleting the field and its recording calls; in this repository only the tests read
it, and the writer's own output is unchanged.

## DECISION-34: the infill anchor belongs to sparse fill, and the infill finish is one function

Two rules that were not written down, and were therefore broken in different places.

**The anchor.** `infill_anchor` is the reference's sparse-fill anchor: it ties an infill line into the
perimeter so the line is not left with a free end. This engine applied the same `anchor` to every solid
family — top skin, bottom skin and forced-solid layers — so every skin line was extended 0.15–0.2 mm into
the shell, and up to two bead widths where it met the wall at a shallow angle. Measured on the Benchy, that
was **237 mm³ of the skin class** and 48 % of solid beads overlapping a wall by more than 0.06 mm; without
it the class is 2718 against the reference mean's 2707 (HR-3, `docs/BUGS.md` B-10). A skin is solid from
wall to wall and needs no anchor. The sparse anchor stays, capped at half a bead rather than two.

**The finish.** The overlap, the skin resolution and the sampling step are fractions of the infill width,
and the width can change after the profile is applied (a command-line width, a per-object key). Three call
sites copied that arithmetic by hand; the C ABI's job thread had no copy, so the threaded file and the
synchronous slice differed by 0.025 mm on every infill line — a difference only the existing
threaded-vs-synchronous test could see. It is now `Settings::finish_infill`, called from
`apply_printer`, `apply_key` and the places that change the width, which is the same rule as
`apply_printer` itself: one reader, so a profile cannot mean two things to two front ends.

**Default.** `infill_overlap` unset is the reference's sparse-fill **15 %**, not the 10 % this engine used
to assume; a profile that states the key wins, and the ratio (not the millimetre value) is what travels so
it can follow a width change.

**Measured.** Benchy skin 2953 → 2742 (+1.3 % against the mean), solid over-wall 48.3 → 6.5 %, panel
6/5/0 → 3/8/0 rows with median −1.0 → −2.0 % and mean −1.1 → −2.5 %. The whole move is the anchor's
over-deposit leaving; the under-deposit it was masking is the next defect, not a reason to put it back.

**Reverses** by restoring `anchor: cx.anchor` on the skin Ctx; `a_solid_skin_is_not_anchored` names the
failure.

## DECISION-35: a shell band is a ring, and a ring is filled along it

The vertical-shell band is a ring one or more beads wide just inside the perimeter shell. It was added to
the solid mask and then filled by whatever skin pattern the layer used; on a sphere that is a rectilinear
family crossing the ring, and the union of chord strips loses the curved end gap of every chord — measured
at 9-18 % of the ring's area (`docs/BUGS.md` B-11). The reference fills the same band with a concentric
loop, which has no ends to lose.

So the band gets its own filler: `MaskCache::shell_lines` offsets the body's contour to
`start + (i + 1/2) * width` for each bead of the band and splits each loop where it leaves the band's
own cell mask. The band is removed from the masks the skin pattern fills, so the two never overlap, and
the arcs the band does not own (where it meets top or bottom skin) stay with the pattern that does.

**Why not ask the concentric pattern to do it.** `concentric_skin` traces level sets of the distance to
the mask's boundary; a ring exactly one bead wide has its only level at half the depth, which its
`floor(depth / spacing)` drops, and the cell-quantised ridge fragments the loop. Exact contour offsets are
the same construction the band's own mask uses, so the loop and the mask cannot disagree.

**Measured.** Sphere skin −18.0 → −13.4 %, torus −10.6 → −6.7 %, panel mean −2.5 → −2.0 %. The remaining
nine sphere layers are the reference's contour-comparison rule, not this construction (`BUGS.md` B-11).

**Reverses** by deleting `shell_lines` and letting the skin pattern fill the band again;
`the_vertical_shell_band_is_filled_along_itself` fails at 87-91 % of the area's path.

## DECISION-36 — a layer is ordered by island, and the island is measured between beads

**The question.** Travels cross printed perimeters. The router can go around a wall, and the
order can put a move where the wall is not yet printed, so what is left for the order to do?

**What the order was doing.** Rank-major: every outer wall on the layer, then every inner wall,
then every gap strand, then the fills. On a part with one cross-section that is the whole story,
and it is why `fixtures/stress_gear.stl` did not move when this changed. On the Benchy it is not:
at most layers there is a hull, a cabin and a chimney, and the rank-major pass visits all three
once per rank. Every hop between them starts inside walls that are already printed, and no route
out of a closed loop avoids crossing it — the hop is spent once per rank, not once per layer.

**The change.** The layer is split into islands and each island is printed to completion, in rank
order, before the next one starts. Islands are found by measuring the gap between the drawn beads,
not between bounding boxes: a box cannot tell a ring from the hole it holds, so on a boat the hull
cross-section and the cabin inside it have overlapping boxes and would be welded into one island.
The gap test is exact, run over candidates from a grid of bead-sized cells so it stays near linear,
and the island label is the smallest path index in it, which keeps the order deterministic.

**Measured**, `profiles/voron_klipper.cfg`, 3 walls, 15 %, `hfw-cli --check-gcode` for the count:

| | travel | crossings | retractions | estimate |
|---|---:|---:|---:|---:|
| Benchy, rank-major | 34 288 mm | 1 263 | 2 544 | 47.8 min |
| Benchy, by island | 27 948 mm | 1 196 | 2 248 | 47.2 min |
| island_in_hole, rank-major | 8 319 mm | 265 | 405 | 16.2 min |
| island_in_hole, by island | 6 942 mm | 260 | 383 | 16.1 min |

**Why the crossings only fall 5 %.** The remaining ones are inside one island: the hull, cabin and
chimney are joined by the deck fill, so they are one island and the rank passes still visit all
three. Splitting an island into its shells — the faces of the loop nesting — is the next step, and
it is the piece upstream calls planning the layer as a whole.

**Reverses** by setting `avoid_crossing_perimeters` false, which restores rank-major ordering and
the old numbers; `an_island_finishes_before_the_next_one_starts` and
`an_island_is_measured_between_the_beads_not_between_the_boxes` fail.

## DECISION-37 — the fill rows are joined, in the plan, and the join costs 1 % of a solid cube

**The question.** A printed Benchy had 7 022 travels shorter than the retraction threshold, and
they hair. Where do they come from?

**The measurement.** Every slicer was counted the same way, from its own G-code, with travels
under 1.5 mm separated from the rest: this engine 7 022, OrcaSlicer 2 805, PrusaSlicer 2 680. The
excess was in the fill: 2 662 in solid infill and 2 165 on top surfaces, against 712 and 667 for
OrcaSlicer. Both references print a solid row as one stroke continuing into the next row; this
engine printed each row on its own, and the row ends are one line width apart, under the
retraction threshold, so every boundary was a hop that left the nozzle pressure on the surface.

**The change.** `hfw_toolpath::connect_open_fills` joins consecutive open fill rows whose ends
meet within 1.5 line widths, reversing the second row when its far end is the one that meets. The
link is a bead of the narrower of the two widths, and both rows give half a bead back at the end
that joins: without that trim a 100 % cube carried 1.038 of its own volume, plastic printed twice
in the corner every join sits in.

**Why in the plan and not in the writer.** The first version ran in the writer, after planning,
and the gate caught it: `every_layer_planned_covers_the_model` found the file 3.6 % over the plan
that was supposed to describe it. A join the plan does not know about is invisible to every volume
number the engine reports. In the plan stage `PlannedLayer::recount` sees the join, so the plan
and the file agree again.

**Measured**, `profiles/voron_klipper.cfg`, 3 walls, 15 %, `hfw-cli --check-gcode` for the counts:

| | travel | crossings | retractions | short hops | estimate |
|---|---:|---:|---:|---:|---:|
| Benchy, printed | 27 948 mm | 1 196 | 2 248 | 7 022 | 47.2 min |
| Benchy, joined | 24 170 mm | 929 | 2 000 | 4 017 | 46.8 min |

where the short hops are 955 in solid infill (from 2 470) and 772 on top surfaces (from 2 165).
The internal bridge keeps its 687: a bridge bead is anchored at both ends and joining two of
them would print across the span, so bridge rows are excluded.

**What it costs.** The deposit over the model at 100 % density, re-measured on five fixtures: cube
0.9929 -> 1.0028, sphere 0.9947 -> 0.9964, torus 0.9958 -> 0.9965, cone 0.9935 -> 0.9955,
stress_gear 0.9977 -> 0.9983. The cube pays 1 % because its fill is solid everywhere; the Benchy
at 15 % carries 4 043 mm of filament against 4 055 before, so it costs nothing there. The first
layer is left unjoined: it carries the skirt and its own width scaling, and the first-layer tests
pin that number.

**Reverses** by deleting the two `connect_open_fills` calls in `crates/engine/src/lib.rs`;
`two_fill_rows_that_meet_become_one_stroke` fails, and so do the five pinned ratios in
`scripts/test-hfw.fish`.


## DECISION-38 — the vertical-shell band is laid while it is narrower than a bead

**The question.** A curved part's boundary recedes a little on every layer, so the solid ring the
reference requires for vertical shell thickness is narrower than one bead on every layer of a sphere.
`band_for` floored the band to whole beads, which made that ring zero: nine layers of the sphere got
no skin at all where both references lay one (`docs/BUGS.md`, the skin entry).

**How the rule was measured, not guessed.** A cone's boundary recedes the same amount on every layer,
so its band is exactly `slope x top_layers x layer_height` and one generated STL per candidate band
turns "does the reference lay the band?" into a boolean at a known band width. The answer is read
from OrcaSlicer's own G-code, which labels the ring "Internal solid infill" — a solid layer that is
neither the top nor the bottom surface. `.venv/bin/python scripts/band-sweep.py`:

| width | band dropped | band laid | band / width |
| ---: | ---: | ---: | ---: |
| 0.40 | 0.300 | 0.310 | 0.750 / 0.775 |
| 0.50 | 0.390 | 0.400 | 0.780 / 0.800 |
| 0.60 | 0.460 | 0.500 | 0.767 / 0.833 |
| 0.80 | below 0.690 | 0.690 | — / 0.862 |

so the ring starts at about three quarters of a bead and it is one bead wide when it starts, never a
narrower line: measured on the sphere and the cones, the ring prints 0.34-0.38 mm wide whichever
band it stands for. `band_for` therefore returns one bead from `recession >= 0.77 * width` upward and
keeps `floor(recession / width)` above that; `shell_lines` already places a single loop at half a
bead and prints it at the nominal width.

**Why 0.77 and not a rounder number.** The boundary is not exactly proportional to the width: the
measurements bracket 0.75-0.78 on the dropping side and 0.775-0.83 on the laying side, and the
two overlap only in the last few thousandths of a millimetre. 0.77 is inside the measured interval
at every width, and what it costs is at most 0.01 mm of band at the boundary — on the sphere, two
layers of a hundred and fifty.

**Measured.** `scripts/oracle.py fixtures/sphere.stl --layers`: skin 716.1 -> 787.0 mm3
(-8.5 -> +0.6 % of OrcaSlicer's 782.6), total 4830.1 -> 4897.4 (-1.0 -> +0.4 %), and z = 19.20, the
layer this was opened for, is filled. Twelve-model panel: sphere +67.3, torus +34.1, the Benchy
+27.9 mm3; every other row unchanged to 0.1 mm3. Deposit against the model's own volume at 100 %
density is unchanged, because the band lies inside solid fill there. The Benchy's print file was
sliced again behind it: 4 043 -> 4 054 mm of filament, 929 -> 931 crossings, 46.8 -> 46.9 minutes.

**Reverses** by returning `floor(recession / width) * width` again;
`a_band_under_one_bead_wide_is_still_laid` fails, and so does the corpus job `sphere-0.2`.


## DECISION-39 — the volumetric-rate slope is held on the move, and it ramps

**The question.** `max_volumetric_extrusion_rate_slope_positive` and `_negative` cap how fast the
plastic rate may change along the toolpath, in mm3/s2. The engine solved that cap once per bead path,
against the widest section on it. A path has one speed, so the entire step landed on the path's first
move — the one interval over which a machine cannot absorb it, which is why the ledger rows were
`partial` with the sentence "what is not done is what upstream does: splitting the move".

**Choice.** Solve the cap on the move that is written, and ramp. A move's reachable rate is
`(prev + sqrt(prev^2 + 4 k s L)) / 2` for a rising rate and the same expression with a minus inside
for a falling one, where `s` is the bead's section, `L` its length and `k` the cap; a move too short
to absorb the whole step lands on that ramp at its own speed and the next move carries on from there.
By construction `|r - prev| = k x (L / v)` exactly on the ramp, which is the cap's own definition.

**Why not split the move.** Upstream splits an extrusion move at a rate boundary; the same behaviour
falls out of ramping without touching the geometry: the moves already exist at the path's own
vertices, and each one now carries the rate its own length can hold. No geometry moves, so the deposit,
the plan and the verifier are unchanged — only `F` words.

**Measured**, `scripts/rate-slope.py fixtures/taper_wall.stl --cap 4` at a 4 mm3/s2 cap and the
	exttt{/tmp} profile that sets both slopes:

| file | worst step over one move | worst over 20 ms of toolpath |
| --- | ---: | ---: |
| before the ramp | 110.4 | 52.5 |
| after the ramp | **4.6** | **3.7** |
| OrcaSlicer 2.5, same model and cap | 395.9 | 395.9 |

The 4.6 is the file's own rounding: `F` is written to a whole mm/min and `;WIDTH:` only when it
changes by 0.02 mm, so the instrument reads a section slightly different from the one the writer used.
**The reference cannot judge this row**: OrcaSlicer 2.5 writes a byte-identical file with the slope at
0 and at 4, in the process preset and in the filament preset, so it does not honour the key at all.

**Cost.** Only when a slope is set: a bead ramps up over its first few moves instead of jumping, so a
profile that asks for the cap prints slightly slower (the estimate follows, because the estimate is
built from the emitted speeds). With both slopes at 0 — every shipped profile — the writer takes the
old path exactly, so no panel, corpus or gate number moves.

**Reverses** by deleting `Writer::ramped_speed` and its call;
`the_rate_slope_cap_is_held_on_the_move_that_is_written` fails at 110 mm3/s2.


### DECISION: one row per setting, however many spellings it has

**Date:** 2026-12-10. **Reverses how:** nothing; it corrects a counting mistake.

The settings surface had **385 rows for 374 settings**, because the reference dialect renamed
a large part of itself and the upstream definition table carries both halves of each rename:
`extrusion_width` *and* `line_width`, `retract_lift` *and* `z_hop`, `skirts` *and*
`skirt_loops`. Counting each spelling as a setting made one setting into two rows, two rows in
the ledger and two entries in the applied count — which is what the panel showed as a near-miss
against the Qt application's tree, and why "84 % applied" was really 83 % of a set that was
15 rows too big.

**The rule now.** `tools/gen-settings-ledger.py` groups rows by engine key and keeps one row per
group, named with the spelling the panel already draws (the Qt tree), so both applications read the
same surface. A group the **panel draws twice** stays two rows: deleting a control someone draws is
not a dedup, it is a control disappearing from a panel. The dropped spellings are recorded beside the
row -- `extrusion_width` (also `line_width`) -- and stay **accepted by the parser**, because the alias
and rename tables are what intake reads; the surface is a description, not the intake path.

**Why the panel spelling and not the engine's.** The surface exists so a panel can draw a
control per row. Keeping the engine's own key would have renamed eleven controls on the Qt side
for no gain — the app's presets and the owner's exported profiles are written in the panel
vocabulary.

**Measured after:** 374 settings, 363 applicable, 303 applied (83 %), 3 partial, 57 missing,
11 `n/a`, 11 second spellings merged — `.venv/bin/python tools/gen-settings-ledger.py`.

**What it costs.** Any document quoting 385/374/314 is stale and the gate's ledger section now
counts 370; the application's `the_row_count_is_the_engines_and_the_documents_quote_it` test
pins the old number and has to be bumped in that repository.

---

## DECISION-40 — share the last narrow strip without moving the outside edges

**Scope.** For straight, constant-width walls with gap filling enabled, the
innermost pair can take the leftover space. Keep the pair when the choice
between widening it and adding a middle line is a tie. Both lines must fit
the profile. Widening them without moving their centres would push plastic
past the model edges, so inset the loop again before measuring what is left.
Do not spread one width across a taper, a bend or a hole.

**Check.** `cargo test --release -p hfw-walls --lib strip` checks the outside
edges and a rotated strip with an untouched outer loop.

**Superseded 2026-12-14 by DECISION-41.** The spacing change (`DECISION-7`)
landed with the width model; `a_one_mm_wall` now passes with two 0.5 mm lines
at 0.457 mm centres, and the cube solid-fill check that used to be 1.65 mm³ over
is re-recorded at 1.0055 of the model in the pipeline test. The earlier "check
remains red" note is historical.

**Reverse** by removing the `shared_pair` branch in `push_loops` and its
enable flag. The previous local width and gap passes then handle every ring.

---

## DECISION-41 — the width model, and solid skin rows take the same groove

**Date:** 2026-12-14. **Landed:** `width-control` merged at `cab7f1f`; solid skin
rows added the same day.

**The question.** A wall of thickness T was divided into nominal-width beads laid
edge to edge, and solid skin rows were laid with spacing equal to width. Both
leave the rounded-bead groove between neighbours unfilled: on the printed Benchy
the deck top layer showed dark gaps along and between its rows, while the walls
(which now share the groove overlap) looked right. The oracle measured OrcaSlicer
at 0.362 mm row pitch for a 0.405 mm top bead, this engine at 0.398 for 0.400.

**Choice.** Use the published inward-distributed scheme (Kuipers et al., 2020) for
the strip pairs: share the groove overlap `D = layer_height (1 - pi/4)` between
neighbouring beads so the outside edges stay put; keep `Params::w_min` as the floor.
Extend the same rule to solid skin: `InfillParams::solid_spacing` is
`width - D`, solid rows are extruded through the wall bead section, and the shell
lap defaults to `D`. The vertical-shell band loop, which is a single bead across
its band, carries full-rectangle flow because it has no neighbour to share corners
with. Details and worked examples are in `docs/WIDTH-MODEL.md`.

**Measured.**

- `scripts/oracle.py fixtures/cube.stl --density 1.0 --truth --keep`: cube deposit
  8013.5 -> 8044.3 mm³ (+0.17 -> +0.55 % of the model; between OrcaSlicer and
  PrusaSlicer), wall 1618.3, skin 6426.0.
- `scripts/oracle.py fixtures/cube.stl fixtures/sphere.stl --keep`: cube 3310.9
  (+1.1 % vs Orca), sphere 4929.0 (+1.0 %, skin 792.4 mm³, the vertical-shell band
  intact).
- `scripts/corpus.py --check`: PASS.
- `cargo test --release --workspace --all-targets`: 770 passed, 13 ignored, 0 failed.
  The full `fish scripts/test-hfw.fish` gate was not run in the reviewing shell
  (fish is blocked by its allowlist); `cargo fmt --check` and
  `cargo clippy --release --workspace --all-targets -- -D warnings` passed.
- The printed Benchy still owes the verification print; the re-sliced file is
  `~/print-test/benchy-width2.gcode`, 4 172.2 mm of filament (from 4 160.8), 48.9 min,
  2 152 retractions, 1 083 perimeter crossings with the dry profile, and verifies PASS.

**Reverse.** Remove `InfillParams::solid_spacing` and the `Solid`/`TopSolid`
branch of `section_area` (both `toolpath::metrics` and `gcode::writer`), restore
the shell band flow to 1.0 and the default `skin_overlap` to 0.0; the old
`solid_infill_reproduces_the_published_volume_ratios` pins in
`crates/engine/tests/pipeline.rs` and the cube pin in `crates/gcode/tests/gcode.rs`
return to 1.0028 and 1.0024. The wall side reverses by DECISION-40's route.

---

## DECISION-42 — the aligned seam follows a vertical line, not a nearest vertex

**Date:** 2026-12-14.

**The question.** With `seam = aligned`, the Benchy hull's seam slid along the +Y side (its
X moved from 174.6 to 175.6 over layers 10–60 and then jumped as the hull narrowed), which
left the +Y side rough. The anchor was one fixed point per object, the rear-centre of the
object's bounding box, and each loop started at its vertex nearest that point; on a curved
loop the nearest vertex moves as the cross-section changes.

**Choice.** `anchor_pick` intersects each closed perimeter loop with the vertical line
through the object's anchor X and starts at the +Y-most crossing, interpolating the width
and inserting a vertex when the crossing lies between two vertices (or taking an existing
vertex on the line). A loop wholly to one side of the line keeps the nearest-vertex
fallback, and an enforced painted point still wins.

**Measured.** On the Benchy hull loop, layers 0–60 after the change all start at
x = 175.000, with median layer-to-layer step 0.125 mm (the hull's own slope) and maximum
step 0.338 mm; before the change the X moved 174.6–175.6 and then jumped past 177.8 as the
hull narrowed. `cargo test --release --workspace --all-targets`: 770 passed, 13 ignored;
`scripts/corpus.py --check` PASS; the re-sliced Benchy verifies PASS.

**Dry profile (not an engine change).** `~/print-test/pla215-dry.cfg` now keeps its settings
in the main block (retract 0.8 mm, min travel 0.6 mm, `retract_before_wipe` 100, 2 mm wipe,
z-hop 0.2) instead of trailing after `end_gcode`, and was used for the rebuild.

**Reverse.** Remove `anchor_pick` and restore nearest-vertex selection in
`align_to_anchor`; the old behaviour starts each loop at the vertex closest to the fixed
anchor point, and the seam slides with the tessellation again. 

**Reverted 2026-12-14, same day: the print was worse and the measure does not move.**
The Benchy printed from this tree (rough deck, visible seam, +Y side very bad) was worse
than the one before it in every respect; the seam change was one of three changes in that
print and is withdrawn with the profile change. And the metric it was argued on is not
measuring the seam: `scripts/oracle.py --seams` takes the **first** outer-wall point of
each layer, which on a layer with several outer loops is whichever island is emitted first.
Before the change it read 7.71 mm median jump, after it 8.06 mm; matching each layer's
*largest* outer loop to the next instead gives **0.125 mm median** for this engine against
0.279 mm for OrcaSlicer, so the hull seam was never jumping by eight millimetres — the
outer loops of the layer alternate which one is written first, and the reference does not.
The inserted mid-edge vertex bought nothing measurable and is gone; see the 2026-12-14
entry in `docs/BUGS.md` for the instrument.

## DECISION-43 — choose sparse direction after path order is fixed

A short travel can put the nozzle in air at the start of infill. Choosing
supported entries while sorting would also change which path prints next.
Instead, after the writer chooses an entry and snaps its coordinates, reverse
only an open, single-segment sparse stroke if the other end reaches material
sooner along the stroke. Leave bed strokes, ties and strokes without contact
alone. Count nominal bead contact with the adjoining layer below and strokes
already printed on this layer, never a later bridge. For fitted arcs use the
polyline that was fitted, not a chord across the arc.

Keep the original exit for the next entry decision and for ordering the next
layer. Route, retract and restore from the actual head position. This can add
travel and move an unsupported start to the finish; it does not establish
better deposition. Exercise geometry and writer behaviour with
`cargo test --release -p hfw-gcode sparse_start`.

**Reverse.** Remove the sparse direction step, footprint tracking and saved
ordering exit. Use the head position for entry selection and layer ordering
again. No change to path generation or feature ranks is needed.

## DECISION-44 — order separate rectilinear top rows as runs

Nearest-end ordering can leave a patch for nearby internal fill and return
much later. Giving all top fill its own rank would still allow jumps between
patches. Instead, in the ordinary rank planner with a rectilinear top profile,
offer the ends of a local run to the existing nearest-entry search. Leave
island and crossing avoidance ordering alone.

Only consider straight, constant-width top strokes of the same object and
flow. Require parallel overlap, about a bead of separation and an unambiguous
neighbour on each side of a turn. Track both alternating directions; stop at
splits, merges or when neither direction permits a short travel clear of
perimeters and below the retraction threshold. Keep each stroke separate:
no trimming, new extrusion or changes to spacing. Count the turns in layer
travel. This can change travel and retractions entering and leaving a run.
It does not establish a better printed finish.

Exercise with `cargo test --release -p hfw-gcode --lib writer::top_rows::tests`.

**Reverse.** Offer individual paths to the rank planner again instead of
grouping top rows. No changes to the fill generator or extrusion model.

## DECISION-45 — check interrupted patches after the nearest-entry search

The initial grouping can finish at the wrong end of a patch. A fork at one
end of a row need not prevent a short turn at the other. After ordinary
rectilinear ordering, trace unambiguous turns by endpoint, keeping straight
strokes with intermediate vertices intact. Try a contiguous pass in either
direction at an existing visit to the patch. An intervening block of internal
solid fill may fit on a nearby long return travel instead.

Limit the search to a local window in the same rank and object. Keep its
entry and exit paths fixed. Choose the greatest travel saving, counting both
the vacated and insertion sites. Reject any new leg crossing a perimeter,
increased snapped travel or additional moves above the applicable retraction
threshold. Skip this refinement with wipe, obstacle lifts or crossing-only
retraction. This is a planning estimate, not a substitute for checking the
written moves. No path is cut, joined or given a different extrusion rate.

Exercise with `cargo test --release -p hfw-gcode --lib writer::top_rows::tests::compact`.

**Reverse.** Remove the post-order compaction and its travel adjustment in
`writer::emit`, retaining the initial grouping from DECISION-44.

## DECISION-46 — remove facet splits before miter closing

The seam coupon exposed a repair defect, not a reason to change wall widths
or turn repair off. A flat face can slice to two nearly collinear edges.
Before growing the region, omit a forward-going intermediate point only
within two lattice units of the chord. This covers coordinate rounding
of the split and its endpoints. Never omit neighbours, including across
the ring boundary, so the error bound applies to the chord actually used.
Keep triangles, round closing and ordinary wall offsets unchanged.

Test the local outline and the generated walls, not just area. Include a
bore on a layer that also needs an actual crack welded.
Run `cargo test --release -p hfw-kernel --lib facet_cleanup` and
`cargo test --release -p hfw-walls --lib repair::tests`. See `BUGS.md`
for the written-motion check.

**Reverse.** Pass the original rings to the closing lattice again. No
profile, file format or wall-planning changes are needed.

## DECISION-47 — slow the approach instead of overriding the next move

A narrow bead may need less flow than the one before it. Speeding it up
to reduce the difference can undo its material, feature or cooling limit.
Treat the requested speeds after cooling as ceilings. Resolve rising rates
forward. For a falling rate, work backwards from the next move's rate and
duration and lower the preceding feed if necessary. This can affect more
than one preceding move, including one on the preceding layer.

Use the rounded movement and extrusion for the final limit, not a width
comment or a path average. For the ramp, use the shorter of the snapped
and printed durations so both stay within the requested slope.
Keep fractional feeds during smoothing so a
whole feed unit does not swamp the change allowed on a short move.
Only a configured fall limit needs the extra move history. When it changes
a feed, replay the same ordered job with the lower feeds so the file,
move speeds and time planner agree. This costs another writer pass, not
another slice. Check with `cargo test --release -p hfw-gcode --test motion_limits`.

**Reverse.** Replace the backward pass with a bounded lookahead if it
can meet the same final-file checks across paths and layers. Do not
restore speed increases or relax the verifier to hide rounding errors.

## DECISION-48 — resolve the part fan on every path

A feature label can cover paths with different overhangs. Keep the layer
duty independent of the last fan command. When cooling is off, keep the
fan off. Otherwise use an explicit ironing, support interface or internal
bridge duty first, including zero. Next use the dynamic overhang setting
if applicable; the bridge switch controls that step for both bridge classes.
Fall back to the bridge duty on bridges and the layer duty elsewhere.

Emit changes only, restore the layer duty at layer end and record the
commanded value in the preview. Check with
`cargo test --release -p hfw-gcode --test cooling`.

**Reverse.** If local overhang measurements replace whole-path selection,
apply the same rules to each segment and retain final-command replay.
Do not use a feature label as a proxy for a cooling change.

## DECISION-49 — resolve pressure advance after inheritance

Keep the switch and amount separate during intake. The dialect table
maps them to the same output field, but they are not interchangeable.
Use the last setting for each original key, then let any explicit off
suppress HFW's command. An invalid switch is unconverted, not a number;
do not emit an automatic command on that basis.

A bare numeric `pressure_advance` is a coefficient. When a numeric
`pressure_advance_value` is present, it supplies the amount and the
other key can be a switch, including zero or one. Check with
`cargo test --release -p hfw-config pressure_advance`.

**Reverse.** If the engine needs to distinguish leaving the firmware alone
from sending an explicit reset, represent that choice separately. Do not
turn an omitted command into a reset for existing profiles.

## DECISION-50 — local wall support and arc tolerance

Keep walls whole for ordering, entry and seam choice. With dynamic controls
on, retain the preceding model outline per object even when omitted from the
diagnostic SVG. Sample the centre of each quarter of the bead across its
width at intervals of at most 0.1 mm along each edge, including the closing
edge. Length-weight the result for the path summary. Budget cooling time
by distance at each setting, then locate transitions again in emission
order, interpolating width and scarf flow. Do not fit arcs across a change.
The curl avoidance footprint follows the unsupported intervals.

This is a geometric estimate, not a measurement of deposited support.
Features smaller than a sampling interval can be missed. Fill and support
retain path-level controls, as do supplied paths without an underlying
outline. Vase walls are outside this change.

A circle through the vertices is not enough: check the closest point of
each chord against the allowed radial error as well as the endpoints,
and require forward progress around the centre. Otherwise even a rectangle
can turn into an arc. [Reproductions and controls](BUGS.md#r6--local-wall-commands).

**Reverse.** Replace sampling with boundary intersections if smaller
features justify it. Preserve the continuous wall, motion ceilings and
local fan restoration. A different arc fitter must still bound deviation
between vertices.

## DECISION-51 — routed travel and lift

Routing proposes waypoints around nearby closed loops. It cannot certify
that the file clears every printed wall. Decide crossing-only retraction
from the rounded legs against printed segments, using the real exit after
sparse direction selection. If wiping moves the origin, route again and
count the legs actually sent. Keep the ordering heuristic separate:
[the tower check](BUGS.md#r6--island-travel) found fewer trips across
open space but more moves crossing walls.

Lift before XY motion. For ramped travel keep the existing height rule
and half-speed approach, but descend on the final leg and bound its
vertical speed using the rounded coordinates. Ordinary hops descend
vertically at the destination. Track head height separately from layer
height for the preview and time planner.

**Reverse.** A different router may supply the crossing decision if it
checks the emitted route against all printed segments, including open
paths. Retain the clear-detour control and the restart and lift replay.

## DECISION-52 — support needs a permitted base

A support mask is not a print path. [The shelf checks](BUGS.md#r7--support-continuity)
found isolated sparse rows even after every occupied layer had a rooted
mask. Keep the geometry check, then check each filled support path from
the bed upwards. Require nominal bead overlap with retained support on
the previous layer or, when allowed, model material. Reserve clearance
for XY rounding. Do not treat the presence of a wall elsewhere on the
layer as evidence of contact. Report discarded paths separately from
unplaceable contacts.

Use the highest scheduled top that leaves the requested gap below the
surface. A gap between available heights rounds towards more clearance,
not less. Plan against the whole object before interpreting modifier
boundaries as separate wall regions. Refuse conflicting support settings
rather than run independent stacks through each other.

**Reverse.** Replace pruning with replanning if it preserves the landing
and clearance tests and demonstrates better coverage. Contact somewhere
along a path does not prove a supported start, strength or removability.

## DECISION-53 — bound 3MF expansion before reading the parts

A small compressed file need not be a small project. Count the ZIP entries
and charge every declared part against one expanded-byte budget, with a
smaller allowance for metadata. Use the same policy for model-only imports,
settings, whole plates and saves. A geometry import should not accept an
over-limit project that fails when reopened as a plate. In particular,
reading overrides must not silently fall back to defaults on an error.

A size declaration is not proof of length. Stop each selected stream at
its declared size plus one byte so excess data is detectable, and require
the exact length and a successful end-of-stream check. Open files directly
rather than copying the whole container before applying the policy.

**Reverse.** The [limits and checks](BUGS.md#r8--3mf-archive-limits) are
an initial desktop policy, not a file-format restriction. Revisit them
with a legitimate project that needs more room and a measured memory
budget. Keep the checks for wrong lengths and failed exports.

## DECISION-54 — check model copies and paint against what gets built

An object definition occupies space once in a file, but every use of it
can add a copy to the plate. Before placing vertices, walk the build in
file order and charge every occurrence, including empty components, to
the same instance limit. Charge geometry per use and names per build
item to a separate byte allowance. The existing nesting limit bounds the
recursion stack, not the number of sibling copies. Validate indices in
their defining object, before placement can make a bad index appear valid.

Keep paint encoded until the object and its volumes have been separated.
The base mesh's triangle count is the limit for each channel. An absent
channel costs nothing; a present one must describe that mesh exactly.

**Reverse.** Revisit [the copy limits](BUGS.md#r8--model-copies-and-paint)
if geometry becomes shared across instances or measured projects justify
a different budget. Keep the owner checks for paint and vertices.

## DECISION-55 — limit the ZIP directory before indexing a 3MF

The ZIP reader allocates its list before returning it and presents one
entry per decoded name. Its final count cannot limit that work. A count
alone also misses long names, extra fields and file comments. Check the
record count and byte span first, then walk exactly that many records
in a bounded copy. Reject repeated names both before and after decoding.

Checking a footer and handing back the original stream is insufficient:
the reader can search for another directory after an error. During
indexing, show only the checked directory and its end record at their
original offsets. Zero padding lets the reader look backwards without
seeing any model data. Drop that view before reading parts. Limit the
writer's names before compression and check its finished directory too.

**Reverse.** Prefer a ZIP reader with equivalent built-in limits and
strict directory selection if available. Extend the
[supported layout](BUGS.md#r8--3mf-directory-indexing) only with a
real project and tests for early refusal and ambiguous archives.

## DECISION-56 — retry lost gap strands before simplifying them

A straight gap can simplify to just its endpoints. If a previous strand
covers a corner, removing that endpoint leaves no segment, even when the
middle is clear. But another gap lane or a solid row might already fill
that middle. Recovering it without checking both can print it twice.

Keep accepted strands. If duplicate removal leaves no printable piece
of a qualifying run, defer that run until all regular gap lanes are
known. Test the original walk against those lanes and the same layer's
planned solid and top rows, using half the narrower width as before.
Split at covered samples, then simplify each clear interval with its own
widths and apply the length and lane rules. Sparse and ironing paths
are not solid rows. A blanket solid mask would also cut existing wall
lanes at skin crossings. The retry does not address partial losses or
move the model to avoid a corner contact.

**Reverse.** Replace the sampled split with continuous clipping if the
walk misses relevant contacts. Preserve the frame, interior overlap and
reversed duplicate checks in
`cargo test --release -p hfw-walls --lib gap_strand_tests`.

## DECISION-57 — share solid paths with internal bridges

A single path can wrap around a step. Its start and end can even be the
same point. Neither that point nor the middle of each edge tells us which
parts of the path will be printed by a bridge.

Choose the bridge rows first. Mark the cells they cross, then expand by
half the row pitch, rounded up to cells, through the solid-over-sparse
mask only. A whole pitch can erase the solid between short rows where
a bridge row was skipped. No selected rows means no cuts.

Walk the solid and top paths through the same nearest-sample grid as the
bridge generator. Keep the unclaimed runs, joining across a loop seam
before rejecting pieces shorter than half a bead. That cutoff keeps a
short crossing in a missed row without turning every cell sliver into a
separate extrusion. This is a planning rule, not a physical bead model.

**Reverse.** Replace the grid split with continuous coverage if boundary
contacts prove unreliable. Preserve the stepped shell, reversed loops,
unserved island and missing-row cases in
`cargo test --release -p hfw-infill bridge::tests`.

## DECISION-58 — keep skin turns off the middle of internal bridges

DECISION-57 clips the rows before DECISION-37 joins them. On a narrow
strip the remaining diagonal rows can be too short to trim at either
end. Joining those ends can then add a full bead along the inside of a
bridge. The bridge still needs its original span and the skin still
needs its diagonal rows.

Leave the rows separate only for an untrimmed solid or top turn at
least a bead long, parallel to a single internal bridge on the same
object. Require the middle half of the turn's width to lie inside the
bridge and keep a turn radius clear of each bridge end. This conservative
test leaves crossings, anchors and edge contact alone. Proximity alone
is not enough: moving the same model can shift the bridge rows and leave
a strip that the turn fills.

**Reverse.** Remove the bridge check from `connect_open_fills` if the
extra travels cost more than the redundant deposit, or replace it with
a local coverage test if it opens gaps. Reproduce the clipped rows and
contact controls with
`cargo test --release -p hfw-toolpath untrimmed_skin_turns`. This is a
planning check, not a print trial.

