# Engine reliability register

[Development order](ROADMAP.md) · [Evidence so far](STATUS.md) · [Resolved cases and reproductions](BUGS.md)

**R1–R10 are closed for the software cases below.** The scope notes identify
what those tests cannot establish. They are not a list of ten outstanding
repairs or evidence that a print will succeed.

Later model checks also caught [lost gap strands](BUGS.md#corner-contact-could-erase-a-whole-gap-fill-strand),
[duplicate solid and bridge passes](BUGS.md#solid-and-internal-bridge-overlap)
and [redundant skin turns](BUGS.md#skin-turns-along-an-internal-bridge).
See [the first workflow](FIRST-WORKFLOW.md) for the distinction between
the tested adapter and the desktop.

## R1 — Bridge extrusion

**Fixed in generation.** Both bridge types now reject invalid compensated
flow before speed planning, and reject nonpositive or nonfinite extrusion
increments and feed after rounding. [Failure, regression tests and final
file checks](BUGS.md#r1--nonpositive-bridge-commands).

**Still separate:** distance between stroke ends can overstate the free
span over sparse fill. The [bridge ladder](../fixtures/bridge_ladder.stl)
is evidence for investigating long rows, not a basis for a new flow floor.
Positive commands alone do not establish a printable strand.

## R2 — Walls and fill

**Fixed in planning.** Walls and fill share the resolved layer band and
thickness. The support check uses the preceding layer's own band.
[Plaque and step failures, final moves and controls](BUGS.md#r2--shared-wall-and-fill-boundary).

**Scope:** straight solid rows on regular walls. Concentric and curved skins
use masks rather than the straight-row clipping path; their wall contact
is not established by these checks. Physical contact still needs a print trial.

## R3 — Final motion limits

**Fixed in generation and verification.** Bridge speeds use the selected
class. Solid paths are checked against bridge segments on the layer below.
Smoothing only slows moves, and the lower enabled volumetric ceiling applies
to the rounded commands. [Failing cases, controls and altered-file check](BUGS.md#r3--final-motion-limits).

**Scope:** overlap slows the whole solid path. Commanded speed is not
measured nozzle speed. See R4 for the separate cooling checks.

## R4 — Cooling commands

**Fixed in generation.** The writer resolves cooling for every path and
records the commanded duty in the preview. Internal bridges and support
interfaces no longer need unrelated controls enabled.
[Failures, command replay and thread comparison](BUGS.md#r4--cooling-commands).

**Scope:** engine-generated fan commands. This does not measure airflow or
establish how well the overhang samples locate unsupported sections (R6).

## R5 — Pressure advance on import

**Fixed in intake.** Resolve the switch and amount after inheritance.
An explicit disable suppresses the automatic command in either key order.
[Reproduction, intake report and final Klipper and Marlin commands](BUGS.md#r5--pressure-advance-on-import).

**Scope:** omitting a command is not a firmware reset. Custom G-code,
firmware state and physical effects are outside these checks.

## R6 — Local overhangs and travel

**Wall commands fixed in software.** A straight wall spanning a gap missed
the speed and fan changes even though the file verified. Both now change
locally without another wall start. The supported control also exposed
an arc fitting error. [Reproductions and scope](BUGS.md#r6--local-wall-commands).

**Travel commands fixed in software.** A detour could cross an open wall
without the requested retraction. Ramped travel could lift only after
arrival. [File replay, preview and controls](BUGS.md#r6--island-travel).

**Scope:** fewer trips between islands did not mean fewer moves across
printed walls. Ordering is unchanged. Visible marks and stringing require
a separately approved print trial.

## R7 — Support continuity

**Corrected on the software cases.** Columns and trees print on support-only
layers, respect the permitted base and leave clearance using actual layer
heights. Detached strokes and failed placements are reported separately.
[Failing files, connected-path replay and controls](BUGS.md#r7--support-continuity).

**Scope:** synthetic roofs, a blocker, a lower part and a thickness change.
Contact somewhere along a path does not prove that its start is supported.
Strength, removal and underside quality need separate physical tests.

## R8 — Large and malformed inputs

**3MF part expansion bounded.** Model, metadata and plate reads check
the combined size and limit each decoded stream. An explicit profile no
longer hides damaged per-object settings. [Limits, rejected exports and
round-trip checks](BUGS.md#r8--3mf-archive-limits).

**After unpacking.** Count all model occurrences and their geometry
before placement. Require triangles to reference vertices in their own
object. Limit paint runs to the owning mesh before expanding them.
[Model copies and paint](BUGS.md#r8--model-copies-and-paint).

**Before indexing.** Check the ZIP directory's record count and byte
span before constructing the index. Reject duplicate names and isolate
the checked directory so the reader cannot switch to an embedded ZIP.
[Directory limits and supported layout](BUGS.md#r8--3mf-directory-indexing).
These are local limits, not a process-wide memory ceiling or a guarantee
for arbitrary untrusted files.

## R9 — CLI job reports

**Fixed in the CLI.** Job totals no longer depend on diagnostic files.
JSON distinguishes the first and regular layer heights and the wall
planner's bead threshold from the writer's profile limit.
[Cube failures, move checks and unchanged exports](BUGS.md#r9--cli-job-reports).

## R10 — Height overrides in exported metadata

**Fixed in CLI export.** Text and binary metadata and templated filenames
use the resolved model heights. Raft thickness remains profile-controlled.
[Reproduction, verifier behaviour and checks](BUGS.md#r10--exported-layer-heights).

## Recording a new finding

Separate a demonstrated defect from a risk that still needs a reproducer.
For a risk, describe the check needed without claiming it has run.
For a confirmed defect, record the triggering input, expected behaviour, failing test, correction,
final file check and gate outcome in [the defect register](BUGS.md).
Link that entry here. Keep physical acceptance separate in the
[print record](real-prints.md), including what was not tested.
