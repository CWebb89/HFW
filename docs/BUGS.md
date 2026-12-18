# Defect register

For the scope and limits of software checks see the
[reliability register](RELIABILITY.md). The [roadmap](ROADMAP.md) sets priority.
Do not treat historical reproduction instructions as a print queue.

One entry per defect that was found by something other than this repository's own gate —
usually by the application, which is the grader. Each entry carries the symptom as it was
seen, the cause, what it was fixed with, and how to reproduce it. Newest first.

## Index

| entry | state |
|---|---|
| [Skin turns along an internal bridge](#skin-turns-along-an-internal-bridge) | skip untrimmed links along the bridge interior; preserve edge contact |
| [Solid and internal bridge overlap](#solid-and-internal-bridge-overlap) | split mixed paths after selecting the bridge rows |
| [Corner contact could erase a whole gap-fill strand](#corner-contact-could-erase-a-whole-gap-fill-strand) | retry wholly lost runs before simplification |
| [R10 — Exported layer heights](#r10--exported-layer-heights) | model overrides reach both export formats; raft thickness preserved |
| [R9 — CLI job reports](#r9--cli-job-reports) | totals independent of diagnostics; heights checked against extrusion moves |
| [R8 — 3MF directory indexing](#r8--3mf-directory-indexing) | bounded before indexing; duplicate part names refused |
| [R8 — Model copies and paint](#r8--model-copies-and-paint) | bounded placement and paint expansion; vertex ownership checked |
| [R8 — 3MF archive limits](#r8--3mf-archive-limits) | bounded part expansion; damaged overrides no longer silently ignored |
| [R7 — Support continuity](#r7--support-continuity) | software checks on synthetic roofs; removal not tested |
| [R6 — Island travel](#r6--island-travel) | crossing-only retraction, lift sequence and preview corrected |
| [R6 — Local wall commands](#r6--local-wall-commands) | speed, fan and arc fitting corrected |
| [R5 — Pressure advance on import](#r5--pressure-advance-on-import) | resolved after inheritance; firmware state unknown |
| [R4 — Cooling commands](#r4--cooling-commands) | corrected per path; file and preview checked, airflow unmeasured |
| [R3 — Final motion limits](#r3--final-motion-limits) | corrected in generation and verification; commanded motion only |
| [R2 — Shared wall and fill boundary](#r2--shared-wall-and-fill-boundary) | fixed in planning; straight rows checked in the file |
| [R1 — Nonpositive bridge commands](#r1--nonpositive-bridge-commands) | fixed in generation; long-span tuning not assessed |
| Crack closing changed wall widths on a clean circular tube | fixed; original matched coupons used closing off |
| Filament restored after printing; wipes projected off the bead | writer and verifier corrected; physical effect unmeasured |
| The deck's top layer showed gaps between solid rows | spacing changed, physical result open |
| The aligned seam slid along the curved hull side | seam pin withdrawn, physical result open |
| B-11 the shell band filled across the ring | fixed 2026-12-09 |
| B-10 the sparse anchor applied to solid skin | fixed 2026-12-09 |
| B-9 the vertical-shell band matched against a support | fixed 2026-12-09 |
| B-8 two bridge families over one mask | fixed 2026-12-09 |
| B-7 the three class questions | all three answered by measurement; the gap-lap policy is closed (STATUS.md) |
| B-6 a gap strand asked for 2.9 line widths | fixed 2026-12-09 |
| B-5 an internal bridge was a layer height tall | fixed by B-7 §2's tag rule |
| B-4 the bridge tag landed one layer late | fixed 2026-12-08 |
| B-3 a 10 mm pillar filled solid | fixed 2026-12-08 |
| B-2 a solid island in a hole was dropped | fixed 2026-12-08 |
| B-1 `contact_nodes` panicked on a hook | fixed 2026-12-06 |

The entries below B-1 are analyses rather than numbered defects: the seam reversal, the staircased
contours, the doubled middle bead, the one-bead strip, `--mode field`, the over-filled wall, the
sphere's ten-layer residue, the torus's extra loop, `ensure_vertical_shell_thickness`, the sphere's
missing skin bead, bridge30's short layer, the internal-bridge label, the Benchy's gap fill and the
gate's anchor check. Each says what it measured and whether it is fixed, a policy difference, or an
open question.

---

## Skin turns along an internal bridge

**Symptom.** The laptop stand and foldable holder had short top-surface
moves extruding alongside the middle of an internal bridge. These were
not exact duplicate lines. The [headless comparison](FIRST-WORKFLOW.md#headless-comparison)
verified the files even before the repair.

**Cause and repair.** After the bridge split, the connector linked
adjacent diagonal rows too short to trim. The link added material without
covering new ground on the centered models. With the stand moved, similar
links did cover a strip. Removing every nearby turn would be wrong.
Keep the rows separate only for the narrow case described in
[DECISION-58](DECISIONS.md#decision-58--keep-skin-turns-off-the-middle-of-internal-bridges).

**Reproduce.** `cargo test --release -p hfw-toolpath untrimmed_skin_turns`
checks the clipped rows in both orientations and keeps crossings, end
contacts, offset turns and other objects separate from the rejection case.
In the local comparison, the redundant links became travel moves. The
bridge and diagonal extrusions remained, with no measurable loss of
nominal coverage. The shifted stand retained its original file. The full
`fish scripts/test-hfw.fish` gate passed. Travel marks and surface finish
were not tested physically.

## Solid and internal bridge overlap

**Symptom.** A stepped support sliced through NextLayer-rust had solid
infill and an internal bridge extruding along the same lane at the same
height. Reopening the plate and verifying the file both succeeded.
The extra pass was already in the plan, not a preview or writer error.

**Cause and repair.** The midpoint between the first and last vertices
classified an entire solid path. On a loop it could preserve an already
bridged side or erase the opposite side. Split the path only where the
selected bridge rows take over. Keep unbridged sides and the original
flow. See [DECISION-57](DECISIONS.md#decision-57--share-solid-paths-with-internal-bridges).

**Reproduce.** `cargo test --release -p hfw-infill bridge::tests`
checks the owner of each expected lane across a step in both orientations,
a bridge family that misses the part, a skipped short row and both loop
directions. These are software checks, not a print trial.

## Corner contact could erase a whole gap-fill strand

**Symptom.** Moving a hollow frame by a few nanometres could leave one
side without its middle pass. The same loss occurred inside a Benchy
cabin wall. Checking only total filament or whether both placements
agree misses a side that both placements omit.

**Cause and repair.** Duplicate removal tested simplified vertices.
Covering one endpoint of a straight line could leave only a single
point. Retry wholly lost runs on the original samples, respecting
accepted lanes and already planned skin. See [DECISION-56](DECISIONS.md#decision-56--retry-lost-gap-strands-before-simplifying-them).
This is not a general guarantee of placement invariance.

**Reproduce.** `cargo test --release -p hfw-walls --lib gap_strand_tests`
checks the frame at both placements, a reversed duplicate, covered
ends, an interior overlap and the solid-row control.

## R10 — Exported layer heights

**Reproduce.** With the release CLI:

```sh
target/release/hfw-cli fixtures/cube.stl --profile profiles/voron_klipper.cfg --first-layer-height 0.25 --layer-height 0.16 --json --gcode target/heights.gcode
grep -m 8 -E '^; layer_height|^;HEIGHT:|^;Z:' target/heights.gcode
python3 scripts/check-job-report.py target/release/hfw-cli
```

**Failure.** JSON and extrusion moves started at Z 0.25 and 0.41 mm, but the
text header and binary print metadata reported the profile's 0.20 mm for both
heights. A directory output using `{layer_height}` also named the wrong height.
A valid 0.32 mm first layer failed verification against the old 0.20 mm setting.

**Correction.** The CLI now applies the nominal model heights to the export
profile. They are not inferred from a variable or shortened layer. The raft
still uses the original profile's first-layer thickness. Verification checks
the first physical extrusion: raft if present, otherwise model. Repeat the
height flags with `--check-gcode`; the file cannot set its own expectation.

**Checks.** The script above exercises both flags separately and together,
decodes binary blocks independently, compares text and moves, and checks
output naming, raft clearance, mismatched verification and invalid heights.
Before/after cube exports with the supplied settings were byte-identical
in both formats. For the tested overrides only the height header changed
in the decoded text, including with a raft. `fish scripts/test-hfw.fish`
ran and passed. No physical print was assessed.

## R9 — CLI job reports

**Failure.** Run the [first workflow](FIRST-WORKFLOW.md#reproduce-the-cli-control).
Without `--out-dir`, JSON counted no layers, path length, volume or
starts/stops despite 100 processed layers. The prose lost all 91 sparse
infill paths. With or without SVGs, JSON mistook the brim raster pitch
(about 0.067 mm) for the 0.20 mm layer height.

**Correction.** Accumulate each planned layer once before optional file
output. Report the same first and regular heights passed to the planner.
Read `layers[].height` for actual thickness, including a shortened last
layer. Planned path volume and starts/stops are not writer volume and
retractions.

**Two width limits.** In the same cube JSON, `settings.min_bead_width`
remains the wall planner's 0.24 mm threshold from
[`Params::new`](../crates/walls/src/params.rs). Profile intake does not
replace it. The new `settings.printer.min_bead_width` shows the profile's
0.20 mm limit used by [the writer](../crates/gcode/src/writer.rs) to
clamp closed paths and trim open walls. Neither measures a printed bead.

**Reproduce.** After `cargo build --release --locked -p hfw-cli`, run
`python3 scripts/check-job-report.py target/release/hfw-cli`. Before the
fix it failed on zero job layers. Now both summaries agree with layer
records. The script checks actual extrusion Z against every planned layer
for the profile and for `--first-layer-height 0.25 --layer-height 0.16`
(125 layers). The overridden file's [header is a separate issue](RELIABILITY.md#r10--height-overrides-in-exported-metadata).

**File check.** Repeat the first workflow export for each schedule with
`HFW_THREADS=1` and `HFW_THREADS=4`, with and without `--out-dir`.
Use distinct files, `--check-gcode` with the same profile and `cmp`
against the corresponding pre-fix file. All eight verified and matched.

**Gate.** `fish scripts/test-hfw.fish` ran and passed: 860 tests passed,
13 skipped. Only Prusa returned for the thin-wall comparison. The corpus
passed and the gate ended `ALL HFW ENGINE CHECKS PASSED.`

## R8 — 3MF directory indexing

**Failure.** With an empty note repeated in a copy of the cube project,
the CLI accepted 4097 directory records as 4096 names and wrote verified
G-code. The ZIP library had already built the index before HFW checked
its size. A separate test opened an embedded archive when the outer
directory failed. These were small reproductions, not exhaustion tests.

**Correction.** [The directory reader](../crates/mesh/src/threemf/directory.rs)
checks at most 4096 records and 4 MiB of central directory data, including
names, extra fields and file comments. Both limits are inclusive. Reject
duplicates in stored or decoded names. Index only the checked snapshot,
then read the selected parts from the original stream. Apply the same
directory limits to saves.

**Scope.** Use single-disk ZIPs beginning with a ZIP signature, with a
standard directory immediately followed by its end record and optional
archive comment. ZIP64 directories, trailing junk, inconsistent counts,
multiple matching end records and embedded end markers in directory
records are refused. A non-ZIP metadata probe still returns no settings.
These limits do not bound all memory used to open or slice a project.

**Reproduce.** Run `cargo test --release -p hfw-mesh threemf` for the
reader and writer boundaries, comments, duplicate names, malformed
records and embedded archive. After `cargo build --release -p hfw-cli`,
run `python3 scripts/check-3mf.py target/release/hfw-cli`. At both
directory limits together, expect verified output. One record or one
byte over, or with a duplicate name inside the limits, expect no new
file on ordinary import and an unchanged existing file with `--plate`.

**Normal export.** Run
`HFW_THREADS=1 target/release/hfw-cli fixtures/cube-project.3mf --profile profiles/voron_klipper.cfg --gcode normal.gcode`.
Repeat with `HFW_THREADS=4`, with and without `--plate`, and with the
at-limit copy from the directory test. Keep distinct files and compare
with `cmp`. Every export verified and matched the pre-change cube.

**Gate.** `fish scripts/test-hfw.fish` ran and passed: 860 tests passed,
13 skipped. Only Prusa returned for the thin-wall comparison. The corpus
passed and the gate ended `ALL HFW ENGINE CHECKS PASSED.`

## R8 — Model copies and paint

**Failure.** The nesting check alone accepted a shallow repeated
component tree with more occurrences than the new limit. Even empty
leaves took work. In a separate malformed model, merging objects let a
triangle use a vertex from the next object. The separate-object reader
refused it. Paint counts were checked only after allocating and filling
the channel: the cube test reported an extra state, but only after it had
been expanded. These were small reproductions, not exhaustion tests.

**Correction.** Check triangle indices inside the source object. Before
placing any geometry, both model readers share a limit of 65,536 build
items and component occurrences combined, counting every copy. The
separate 256 MiB model allowance counts vertex and triangle data for
every occurrence and source names copied for build items. Native saves
count volumes as build items too. These limits are not a process memory
ceiling. Keep paint runs encoded until the base mesh is known, then
check each run against the remaining triangles before extending either
channel. Missing channels stay empty.

**Reproduce.** Run
`cargo test --release -p hfw-mesh threemf` for the exact instance limit,
one extra item, shared byte allowance, triangle ownership and ordinary
transforms. Run `cargo test --release -p hfw-plate paint` for both
channels, including an excessive second run, the largest count that
fits in a machine word, short channels and a normal round trip.
`python3 scripts/check-3mf.py target/release/hfw-cli` checks both import
routes on the component case and `--plate` for native paint. Rejection
must not create or replace G-code.

**Normal export.** In a temporary copy of `fixtures/cube.3mf`, add a
second build item referencing the cube as a translated component, with
support paint on the original and seam paint on the copy in the native
project part. Run
`HFW_THREADS=1 target/release/hfw-cli --plate copies.3mf --profile profiles/voron_klipper.cfg --gcode copies.gcode`.
Repeat with `HFW_THREADS=4` and without `--plate`, preserving each output.
The plate report retained both paint channels. All files verified and
`sha256sum` matched within each mode across threads and against the
corresponding pre-change files. Only plate mode applies native paint.

**Gate.** `fish scripts/test-hfw.fish` ran and passed: 853 tests passed,
13 skipped. Only one reference returned for the thin-wall case.
`ALL HFW ENGINE CHECKS PASSED.`

## R8 — 3MF archive limits

**Failure.** With an explicit profile, a damaged per-object settings part
in a copy of `fixtures/cube-project.3mf` still produced verified G-code.
The CLI treated an error reading overrides as no overrides. Separately,
the readers collected expanded data without a local limit. Tiny archives
with incorrect lengths returned data, a truncated ZIP appeared to have no
settings, and a project just over the new metadata allowance exported.
No crash or memory exhaustion was needed to reproduce these behaviours.

**Correction.** [The archive reader](../crates/mesh/src/threemf/archive.rs)
checks the entire index before expanding any part. The policy is at most
4096 indexed entries and 256 MiB expanded, including at most 32 MiB under
`Metadata/`. These are inclusive limits, not measurements of process
memory. Each part read must also have its declared length and pass the
ZIP reader's integrity check. The writer uses the same size policy so
a saved plate is not too large to reopen. File-based plate reads no
longer copy the compressed archive into memory first.

**Reproduce.** Run `cargo test --release -p hfw-mesh threemf` for boundary
arithmetic, combined size, short and long streams, truncation and the
non-ZIP metadata probe. The large declared sizes use tiny payloads.
Run `cargo test --release -p hfw-plate project` for native save/reopen
and job comparisons. After `cargo build --release -p hfw-cli`, run
`python3 scripts/check-3mf.py target/release/hfw-cli` for the real
metadata boundary split over multiple parts. At the limit the CLI must
write verified G-code. One byte over, or with damaged overrides, normal
import must leave no file and `--plate` must preserve an existing file.

**Normal export.** Run
`HFW_THREADS=1 target/release/hfw-cli fixtures/cube-project.3mf --profile profiles/voron_klipper.cfg --gcode normal.gcode`.
Repeat with `HFW_THREADS=4`, and with `--plate` before the input path,
using distinct outputs. Each export verified and `cmp` found no change
between thread counts or against the corresponding pre-fix export.

**Gate.** `fish scripts/test-hfw.fish` ran and passed: 849 tests passed,
13 skipped. Native project round trips and CLI boundary checks passed. The thin-wall comparison had only
one reference. The gate ended `ALL HFW ENGINE CHECKS PASSED.`.

**Scope.** Only parts actually read have their contents checked.
[Directory indexing](#r8--3mf-directory-indexing) and
[model copies and paint](#r8--model-copies-and-paint) now have separate
limits. XML processing and downstream slicing have no overall memory cap.

## R7 — Support continuity

Reproduce with `cargo test --release -p hfw-gcode --test support_continuity`
and `cargo test --release -p hfw-support`. The synthetic slabs are built in
the tests; no saved jobs or printer are involved.

**Failures in verified files.** With a roof starting at 2 mm, support
stopped at 0.6 mm when the last model wall disappeared. A tree above a
blocker started at 1 mm in air. With build-plate-only selected, a tree
still started on the lower part. Changing from 0.2 to 0.1 mm layers at
1 mm lost every column under a roof starting at 1.2 mm. After correcting
the layer heights and rooting the masks, replay still found a detached
sparse corner stroke at 0.6 mm.

**Repair and final moves.** Plan support independently of wall presence.
Shift contacts by actual scheduled heights, then trace columns and branches
back to permitted bases. After fill, remove paths with no nominal bead
contact below. The job exposes `stats.support_incomplete` for planning
losses and `stats.detached_support_paths` for removed strokes. The CLI
warns on either. Neither warning is a verifier error.

The replay reads positive XY extrusions and their actual Z, checks that
each connected group touches retained material below, verifies each export
and compares the bytes from one and four threads. Both styles now:

- Run from the bed through 1.8 mm despite the empty slices.
- Start at 0.8 mm over the 0.6 mm part only when model landings are allowed.
- Leave no floating support above the blocker and preserve the other stack
  when only one of two roofs is blocked.
- Stop at 1 mm below the 1.2 mm roof, leaving the requested 0.2 mm gap.

Separate planner checks cover a painted contact, a lower clearance that
previously erased the rest of the column, and an internal modifier boundary.
Support settings must agree across modifiers. See [DECISION-52](DECISIONS.md#decision-52--support-needs-a-permitted-base).

**Fixture and gate.** Run the following for each of `normal` and `tree`
as `STYLE`, substituting `1` and `4` for `N` and a fresh output directory
for `DIR`:

```sh
HFW_THREADS=N target/release/hfw-cli fixtures/overhang.stl \
  --profile profiles/voron_klipper.cfg --support 1 --support-style STYLE \
  --out-dir DIR/STYLE-N --gcode DIR/STYLE-N.gcode
cmp DIR/STYLE-1.gcode DIR/STYLE-4.gcode
```

Both pairs verified and matched byte for byte within each style. The
tree fixture still reports incomplete support; this check does **not**
establish full coverage. `fish scripts/test-hfw.fish` ran and passed
(845 passed, 13 skipped by nextest; `cargo nextest list --workspace
--all-targets --release --run-ignored ignored-only` lists the diagnostics).

**Limits.** Full schedules, nominal bead widths and straight moves on these
cases. No guarantee of complete contact coverage, supported path starts,
mechanical stability, underside finish or easy removal. A missing support
warning calls for inspection, not automatic permission to print.

## R6 — Island travel

Reproduce with `cargo test --release -p hfw-gcode --test island_travel -- --nocapture --test-threads=1`.

**Failures in verified files.** On two separated towers the first ramped
transfer went to X23.443 Y21.443 at layer height, lifted there at F6000,
then returned to layer height at the same XY. The configured Z speed was
8 mm/s. Ordinary hops moved at the correct height but the preview showed
the traverse at layer height and omitted the descent.

In a separate planned layer, a detour between sparse strokes cleared a
square but crossed an already printed open wall at X34. With retraction
limited to crossings, the writer assumed every detour was clear. It sent
neither a retract nor the requested ramped lift.

**Repair and controls.** Check each routed leg against printed walls.
The crossing case now retracts before departure and restores at the
destination, including when the first sparse stroke reverses to start on
material below. Removing the open wall leaves a clear detour with no
retraction. Lift before crossing, stay up through waypoints and descend
on the final ramp leg. The replay checks vertical speed on rounded moves
and compares file positions with the preview, including ordinary hops.
See [DECISION-51](DECISIONS.md#decision-51--routed-travel-and-lift).

**Ordering unchanged.** On the towers with a 0.001 mm grid, switching
avoidance on reduced same-layer gap trips from 18 to 6 and restores from
29 to 21, but increased travel legs crossing printed walls from 13 to 18.
These are different measures. No deposition started retracted. The tower
exports verify and match byte for byte with one and four slicing threads
per configuration, including wipe with firmware retraction. This does
not measure stringing, clearance on a real part or visible marks.

**Gate:** `fish scripts/test-hfw.fish` ran and passed (837 passed,
13 ignored diagnostics; `ALL HFW ENGINE CHECKS PASSED.`). List skips
with `cargo nextest list --workspace --all-targets --release --run-ignored ignored-only`.
The thin-wall oracle had only one reference.

## R6 — Local wall commands

Run the same synthetic cases before and after the repair:

```sh
cargo test --release -p hfw-engine --lib wall_overhang
cargo test --release -p hfw-toolpath --lib each_quarter_of_bead_width
cargo test --release -p hfw-gcode --test local_overhang
cargo test --release -p hfw-gcode --lib corners_on_a_circle
```

**Failure.** A cap crosses a 4 mm gap between piers on two sides. The
engine test measured 0 mm over air with just the corners and 43.89 mm
after adding three collinear vertices instead of the same 8 mm in both
cases. In the file test the original wall verified but stayed at F2400
and fan PWM 51 across the gap on layer index 3.

**Repair and file check.** Measure local unsupported width, keeping one
wall through entry, travel and seam selection. The engine test now measures
8 mm within 0.1 mm either way. The file test replays modal feed and fan
at X27.8, X30.5 and X32.2. Only the middle probe gets F600 and PWM 255;
both neighbours and the next supported layer keep F2400 and PWM 51.
The preview agrees on the spanning wall. It closes without an intervening
travel or restart. Checks include extra vertices, reversed winding,
independent controls and the master switch off. Each export verifies and
is byte-identical with one and four slicing threads.

**Supported control.** With arc fitting enabled, the layer above the gap
lost a straight side: all four rectangle corners fitted a circle, so a
single G2 replaced three edges. The verifier accepted that shape. The
fitter now checks chord interiors too, including extensions of a good arc.
The control keeps its straight wall. See [DECISION-50](DECISIONS.md#decision-50--local-wall-support-and-arc-tolerance).

**Gate:** `fish scripts/test-hfw.fish` ran and passed (833 tests passed,
13 ignored diagnostics; `ALL HFW ENGINE CHECKS PASSED.`). List the skips
with `cargo nextest list --workspace --all-targets --release --run-ignored ignored-only`.
This checks commands, not physical cooling, sag, or marks between islands.

## R5 — Pressure advance on import

**Reproduction** (POSIX shell, after `cargo build --release -p hfw-cli`):

```sh
d=$(mktemp -d)
printf '%s\n' 'flavor = klipper' 'enable_pressure_advance = 0' 'pressure_advance = 0.05' > "$d/off.ini"
target/release/hfw-cli fixtures/cube.stl --preset "$d/off.ini" \
  --out-dir "$d/cube" --gcode "$d/cube.gcode" --intake-json "$d/intake.json"
grep -E '^(SET_PRESSURE_ADVANCE|M900) ' "$d/cube.gcode"
```

**Before.** Intake reported every key applied and verification passed, but
the file contained `SET_PRESSURE_ADVANCE ADVANCE=0.05`. Applying the
switch first zeroed the amount only until the next assignment. Merging
presets by sorted key put the switch first even if the file had it last.

**Correction.** [Preset intake](../crates/config/src/dialect.rs) preserves
the original key for [pressure advance parsing](../crates/config/src/parse.rs).
Resolve the switch and amount once after all assignments (DECISION-49).
An invalid permission such as `enable_pressure_advance = 0.3` is now
unconverted, not an amount. `cargo test --release -p hfw-config pressure_advance`
covers the failing orders, inherited values, first extruder, split spelling,
invalid permission and bare numbers. Both valid keys remain applied when
the switch suppresses the automatic command.

**After.** The reproduction now has no matching command. The “Pressure
advance follows the imported switch” section of `fish scripts/test-hfw.fish`
checks the cube with Klipper and Marlin. Neither disable order emits a
command. A bare amount or an inherited amount re-enabled by a child
emits exactly one `SET_PRESSURE_ADVANCE ADVANCE=0.05` or `M900 K0.05`.
The verified files were byte-identical across one and eight threads for
each case. The gate **ran and passed**: 828 passed, 13 skipped (list with
`cargo nextest list --release --workspace --all-targets --run-ignored ignored-only`).
This does not check custom start commands, firmware state or print quality.

## R4 — Cooling commands

**Reproduction.** `cargo test --release -p hfw-gcode --test cooling` replays
fan commands at each straight extrusion and compares the result with both
the requested duty and the preview move. The adjacent wall sequence is
symmetric so either travel direction exercises the same changes.

**Before.** Neighbouring outer walls stayed at PWM 51 despite different
overhangs. With dynamic cooling and ironing overrides inactive, a support
interface requested off but got 51, and an internal bridge requested 153
but got 204. In another case a bridge inherited ironing's zero instead of
204. A plain bridge got 204 in the file but showed 51 in the preview.
Restoring a layer wrote a command without updating the remembered duty,
so the next layer could miss a needed change.

**Correction.** [The writer](../crates/gcode/src/writer.rs) keeps the
normal layer duty separate from the last command. It selects cooling on
every path, not just when writing a new feature label (DECISION-48).
Explicit zero is a setting. Disabling cooling wins over all path overrides.
The internal bridge setting now has the same range check as the other
optional duties.

**After.** The adjacent walls take 51, 102, 255, 255, 102, 51. Tests also
cover both bridge classes with the overhang control on and off, restoration
on an ordinary wall and across a layer change, and invalid internal duties.
`fish scripts/test-hfw.fish` **ran and passed**: 825 passed, 13 skipped
(list with `cargo nextest list --release --workspace --all-targets --run-ignored ignored-only`).
The gate's “Part fan follows each deposition” section slices
`fixtures/overhang_span.stl` with supports, checks ordinary moves, support
interface and both bridge types in the final file, and compares verified
exports from one and eight threads. They were byte-identical.
No physical test. Custom commands and firmware behaviour are outside this check.

## R3 — Final motion limits

**Reproduction.** Run `cargo test --release -p hfw-gcode --test motion_limits`.
The tests replay the file's XY moves, extrusion and active feed, not the
preview. The width-change case covers absolute and relative extrusion in
both filament length and volume.

**Before.** The internal bridge ran at the external speed of 40 mm/s instead
of 24. A solid row crossing an open bridge and a top row overlapping it ran
at 55 and 45 mm/s instead of 17. The writer only tried to remember bridges
inside a perimeter-only branch, then tested a single vertex for contact.
When a sparse row narrowed, smoothing raised the feed to 44.2 mm/s despite
a 25 mm/s cap. Rounded commands reached 2.000420 mm³/s against a filament
limit of 2. Editing a separate export from F1500 to F1515 raised flow from
2 to 2.02 mm³/s. The verifier accepted it against a 12 mm³/s machine limit.

**Correction.** [The writer](../crates/gcode/src/writer.rs) selects the
bridge class before span adjustment and machine limits. It retains the
printed segments of both bridge types. A solid or top path slows when
any segment overlaps a bridge on the immediately adjacent layer below,
using both bead widths. This is a whole-path cap, not local speed control.

[Rate smoothing](../crates/gcode/src/writer/motion.rs) slows the approach to
a lower flow instead of accelerating the following bead (DECISION-47).
The first gate caught a difference between snapped and printed lengths on
the tapered wall. Use the shorter duration for the ramp and printed distance
for the flow limit. Apply the lower enabled material or machine limit after
extrusion and coordinate rounding, including when smoothing is off. Track
the feed actually written, including after travel. [Verification](../crates/gcode/src/verify.rs)
reconstructs flow from the commands and allows only floating-point noise.

**After.** The same tests check the requested bridge speeds, the external
fallback, span and XY limits, unaffected rows, a gap between layers and
disabled slowdown. The narrowing row stays within speed, flow and rate
limits. The edited file fails with either limit alone or the lower of both,
and passes with both disabled. No hardware test; these are command limits,
not measured nozzle speeds or proof of better bridging.

**Gate and real fixtures.** `fish scripts/test-hfw.fish` **ran and passed**:
817 passed, 13 ignored (list with
`cargo nextest list --release --workspace --all-targets --run-ignored ignored-only`),
`ALL HFW ENGINE CHECKS PASSED.` The ordinary bridge coupon retains its
37.2 mm/s target: round the span target to the nearest feed unit **before**
applying hard limits, not down at every step.

The following six pairs were byte-identical with one and four workers and
passed standalone verification. The extra preset exercises both rate limits
together with a lower filament ceiling, without changing the bundled profiles.

```fish
set d (mktemp -d target/r3-motion.XXXXXXXX)
printf '%s\n' 'bridge_speed = 40' 'internal_bridge_speed = 24' 'over_bridge_speed = 17' \
    'filament_max_volumetric_speed = 2' 'max_volumetric_extrusion_rate_slope_positive = 1' \
    'max_volumetric_extrusion_rate_slope_negative = 1' >$d/limits.ini
for profile in voron_klipper generic_marlin limits
    set opts --profile profiles/$profile.cfg
    if test $profile = limits
        set opts --preset $d/limits.ini --preset-strict
    end
    for model in bridge30 taper_wall
        set base $d/$profile-$model
        for t in 1 4
            env HFW_THREADS=$t target/release/hfw-cli fixtures/$model.stl $opts \
                --layer-height 0.2 --out-dir $base-$t --gcode $base-$t.gcode
        end
        cmp $base-1.gcode $base-4.gcode
        target/release/hfw-cli --check-gcode $base-1.gcode $opts
    end
end
```

## R2 — Shared wall and fill boundary

**Reproduction.** Run
`cargo test --release -p hfw-gcode --test wall_fill -- --nocapture --test-threads=1`.
The tests build a flat plaque and a stepped stack of rectangular slabs in
memory. Each varies one setting or the final thickness. They replay positive
extrusion moves in the rounded Marlin file on the straight left face, away
from corners and the step on the right. A printed turn replaces the last
half-bead of each joined row: check the link reaches the wall, then project
back along the diagonal to compare the original clipping point. Unjoined
ends are measured directly.

**Before.** All seven boundary cases failed, though nearby ordinary layers
passed. The single first wall left the fill endpoint 0.671 mm short of the
wall's inner edge. The topmost and exposed-ledge turns missed the wall.
With a 0.6 mm first-layer width the fill reached 0.643 mm into the wall;
with the extra wall on the step it reached 0.399 mm. Both should have been
about 0.043 mm. On the thick first and short final layers the walls changed
spacing but the rows stayed 0.357 mm apart.

**Correction.** [The planner](../crates/engine/src/lib.rs) now resolves the
scheduled thickness, width and wall count before either parallel pass.
Walls, fill clipping and coverage metrics share that band. Solid spacing and
automatic overlap use the scheduled thickness. The brim keeps its own
previous width. No change to overlap policy or row joining.

Reusing the roof's new wall count to classify the previous layer caused
another failure during the repair. On a 10 mm square with two walls and
a 72 mm² solid-area threshold, the one-wall roof was marked as an internal
bridge over solid fill. [Infill](../crates/infill/src/lib.rs) now checks the
layer below with **its own** settings. The eighth test checks both layers.

**After.** The same command measured 0.042–0.043 mm overlap on the
0.2 mm layers. Row spacing was 0.340 mm on the 0.28 mm first layer and
0.374 mm on the 0.12 mm final layer. All eight exports passed independent
verification and were byte-identical with one and four workers.
`fish scripts/test-hfw.fish` **ran and passed**: 811 passed, 13 ignored
(list with `cargo nextest list --release --workspace --all-targets --run-ignored ignored-only`),
`ALL HFW ENGINE CHECKS PASSED.` These are checks of straight rows against
regular walls, not of curved patterns, thin-feature repairs or printed adhesion.

## R1 — Nonpositive bridge commands

**Reproduction.** Run `cargo test --release -p hfw-gcode --test bridge_flow`.
The test constructs straight diagonal strokes on the bundled profiles so even
the longer cases fit the smaller bed. Before the fix,
`nonpositive_bridge_flow_stops_export` reported these commands for **both**
`Bridge` and `Internal bridge` (relative E, feed in mm/min):

| Stroke | Voron Klipper | Generic Marlin |
|---|---|---|
| 255 mm | `E0.00000 F960` | `E0.00000 F720` |
| 260 mm | `E-0.25796 F-377137` | `E-0.16431 F-473684` |

**Cause and correction.** The linear adjustment uses the distance between
stroke ends, not the longest unsupported gap. It could remove the entire
bead, then turn the volumetric speed limit negative. The writer now rejects
a nonpositive or nonfinite bridge section before calculating speed. At each
move it also checks the rounded feed and the change in the emitted E value,
including consecutive absolute positions. Failure returns `InvalidBridge`
with the feature, stroke length and reason before the caller gets a file.
No new flow floor, profile change or exemption for internal bridges.

**Checks.** The test above replays final E and modal F for short and ordinary
strokes, disabled flow compensation with and without speed compensation,
and the last millimetre below the cutoff. At 254 mm extrusion is positive,
but the independent verifier still rejects the implausibly thin strand.
A positive calculation that rounds to zero also stops generation. The
cutoff is not a recommended bridge length or proof of print quality.

`fish scripts/test-hfw.fish` **ran and passed**: 803 passed, 13 skipped
(the ignored cases listed by `cargo nextest list --release --workspace --all-targets --run-ignored ignored-only`),
`ALL HFW ENGINE CHECKS PASSED.` Both profiles also passed independent
verification on the following fixture, with byte-identical files across
thread counts. Replay of the bridge moves in each file found positive E
and feed for both feature labels. No hardware test.

```fish
for profile in voron_klipper generic_marlin
    set base target/r1-bridge/bridge30-$profile
    for t in 1 4
        env HFW_THREADS=$t target/release/hfw-cli fixtures/bridge30.stl \
            --profile profiles/$profile.cfg --layer-height 0.2 \
            --out-dir $base-$t --gcode $base-$t.gcode
    end
    cmp $base-1.gcode $base-4.gcode
end
```

---

## Crack closing changed wall widths on a clean circular tube (fixed)

**Symptom.** The Phase 2 seam coupon has a constant cross-section. Before
the fix, default closing produced 5,638 width tags from 0.240 to 0.508 mm.
The general motion verifier passed, but the coupon's outer-wall flow check
failed. With closing disabled the file had one 0.400 mm tag.

**Cause.** Slicing across the diagonal of a triangulated flat face splits a
straight edge. Rounding the intersection to the slice lattice can leave a
tiny bend. The grow/shrink operation at that bend could cut a notch in a
clean outline, before wall generation. Ring count and total area alone
did not catch the local damage.

**Correction.** Remove redundant facet splits before miter closing
(DECISION-46). The default and disabled cases now each produce one
0.400 mm tag and pass the coupon flow audit. This is width agreement,
not byte identity between settings or a physical surface measurement.
Keep the original paired files unchanged.

**Reproduce** with an existing Phase 2 evidence directory in `run` and
a release build of `hfw-cli`. The diagnostic files below are not print jobs.

```fish
set s "$run/evidence/03-seam"
set out (mktemp -d)
for radius in 0.049 0
    sed "s/^slice_closing_radius = 0\$/slice_closing_radius = $radius/" "$s/hfw.cfg" > "$out/test.cfg"
    target/release/hfw-cli "$s/03-seam.stl" --profile "$out/test.cfg" --gcode "$out/$radius.txt"
    awk -F: '/^;WIDTH:/{if(!n||$2<lo)lo=$2;if(!n||$2>hi)hi=$2;n++} END{print n,lo,hi}' "$out/$radius.txt"
    .venv/bin/python -B -c 'import sys; from pathlib import Path; sys.path.insert(0, "scripts"); from print_coupons import audit; print(audit(Path(sys.argv[1]), "03-seam"))' "$out/$radius.txt"
end
```

## Filament restored after printing; wipes projected off the bead

**Symptom.** The archived Benchys start deposition while retracted. See
`real-prints.md` for the exact deck move and the independent count. A delayed
restore can starve the beginning of a path and push filament at the end. This
does not isolate the cause of every surface defect.

**Cause.** In `crates/gcode/src/writer.rs`, `Writer::extrude` restored filament
before `travel`, which could retract again. The writer also assumed an initial
retraction. Final balance and volume did not reveal the order. Wipes followed
the last direction for the requested distance even beyond the segment, and
routing still used the position before the wipe.

**Correction.** Start without an invented retraction. Travel, finish any lift,
restore at the destination, then deposit. A layer retract can stay active through
travel; a final park retract need not be undone. The verifier tracks outstanding
filament independently of net balance, including partial restores, absolute E,
volumetric E and firmware retraction. A coordinate reset is not a restore.

Wipe is optional. Bound it to the last straight extrusion on the same layer;
skip arcs, spiral rises and unavailable or unrepresentable segments. Route the
travel from the actual wipe endpoint. The verifier checks the marked move
against the previous printed segment before accepting its crossing exemption.

**Reproduce.** `cargo test --release -p hfw-gcode --test gcode restart_order`
and `cargo test --release -p hfw-gcode --test gcode wipe`. With the archived
inputs, `target/release/hfw-cli --check-gcode benchy-width.gcode --profile pla215.cfg`
must fail with `extrusion while retracted`. See `real-prints.md` for the fresh
slice check. A software pass is not a new print.

**Gate trap.** With a layer retract no longer repeated for the following travel,
the default cube anchor comparison made the same number of retractions with
and without joins. The separate sparse travels were below the infill threshold.
`fish scripts/test-hfw.fish` now checks the travels directly and exercises
retraction at a 1 mm threshold: enabling joins reduces sparse moves from 1001
to 91 and retractions from 1058 to 193. A 1 mm anchor cap restores 1001 moves.

## The deck's top layer showed gaps between solid rows (open)

**Symptom, from the owner's print of `~/print-test/benchy-width.gcode` (engine
`cab7f1f`):** walls, bridges and the small stack looked right, but the deck top layer
had dark gaps between its diagonal rows and their ends did not meet the walls. The
same print showed a visible +Y seam and hairs. The files also contain the
restart defect above.

**Candidate contributor.** Solid skin rows were laid touching. Measured on the cube top layer with
`scripts/oracle.py fixtures/cube.stl --density 1.0 --truth --keep`: this engine's
seed rows ran at 0.398 mm pitch with a 0.400 mm width, OrcaSlicer's at 0.362 mm pitch
with a 0.405 mm width, i.e. OrcaSlicer gives its solid rows the same groove overlap
the wall model uses. The last commit (`f45b275`) had also zeroed the skin-to-shell
lap, so the deck layer's top-surface path fell from 1573.8 to 1510.5 mm.

**Change under test.** `InfillParams::solid_spacing` lays solid rows at the wall’s groove overlap
(`width - D`), solid rows take the wall bead section in `section_area`, and the
default shell lap is `D`. The vertical-shell band keeps the full-rectangle flow
because it is a single bead across the band. See `DECISION-41` and
`docs/WIDTH-MODEL.md`.

**Measured.** `scripts/oracle.py fixtures/cube.stl --density 1.0 --truth` cube
8044.3 mm³ (+0.55 % of the model, between OrcaSlicer and PrusaSlicer); the 12-model
panel cube 3310.9 (+1.1 % vs Orca) and sphere 4929.0 (+1.0 %); `scripts/corpus.py
--check` PASS; `cargo test --release --workspace --all-targets` 770 passed, 13
ignored. The combined print was worse; neither the spacing change nor the
profile was tested in isolation.

## The aligned seam slid along the curved hull side (pin withdrawn)

**Symptom:** the 2026-12-14 Benchy's +Y hull side looked rough while the −Y side was clean,
and the seam was still too visible. Measured from `~/print-test/benchy-width.gcode`: the hull
seam's X drifted from 174.6 to 175.6 over layers 10–60 and jumped to 177.8 and beyond as the
hull narrowed, because `align_to_anchor` chose the loop vertex nearest one fixed point.

**Cause:** a fixed point outside a curved loop does not define a fixed position along the
perimeter; the nearest vertex slides as the cross-section grows and shrinks.

**Withdrawn experiment (`DECISION-42`):** `align_to_anchor` intersected each closed loop with the
object's vertical seam line at the anchor's X on the +Y side and inserted a vertex there when
the edge crosses between vertices; a loop wholly to one side of the line keeps the
nearest-vertex fallback. Measured on the re-sliced file: hull layers 0–60 all start at
x = 175.000, with median layer-to-layer step 0.125 mm (the hull's own slope) instead of the
slide and jump.

The experiment also changed the profile and skin. The old seam statistic
compared different islands. See “The seam metric measured island order, not
the seam” below. Do not infer that pinning or unpinning fixed the surface.

## An imported OrcaSlicer profile aborted on its own bridge width, and printed at the wrong bed temperature

**Found 2026-12-11** importing the owner's *resolved* Voron 2.4 profile (739 keys, taken from the
config block Orca writes into a slice). The intake reported 6 unconverted values, and the slice
then refused to run at all:

    error: 'bridge_line_width' must be 0 for line_width, or up to 2x the nozzle diameter, got 1

**Cause, three of them, all the same kind of mistake — a value whose *meaning* differs.**

- **Widths are ratios in Orca.** `line_width = 100%` and `bridge_line_width = 100%` mean *one
  nozzle width* (0.4 mm on a 0.4 nozzle). Every other width setting in this engine already went
  through `width_mm`, which multiplies a percentage by the nozzle diameter; these two went through
  the plain number reader, which divides by 100 and produced 1.0 mm — a width above the ceiling,
  so the whole slice was refused.
- **OrcaSlicer keeps one bed temperature pair per build plate** and prints with the pair
  `curr_bed_type` names: `cool_plate_temp`, `textured_plate_temp`, `hot_plate_temp`,
  `supertack_plate_temp`, `textured_cool_plate_temp`, `eng_plate_temp`. The intake took whichever
  pair came last in the file, so a profile whose plate is `Cool Plate` (35/35) with the smooth
  plate's 65/60 beside it printed the first benchy at **55 °C**.
- **Six enum words are Orca's**: `support_style = default`, `support_type = normal(auto)` and
  `tree(auto)`, `support_interface_pattern = auto`, `fuzzy_skin = disabled_fuzzy`,
  `ensure_vertical_shell_thickness = ensure_all`, `top_surface_pattern = monotonicline`.

**Fix.** `line_width` and `bridge_line_width` read through `width_mm`; \
`PrinterConfig::adopt_plate_temperatures` reads the pair the selected plate names (longest plate
name first, so a *textured cool* plate is not read as *textured*), and a file that names no plate
keeps its own `hot_plate_temp`; the six words join the enum tables, with `auto` mapping to this
engine's empty "follow the body" pattern rather than to a guess.

**Measured**, `hfw-cli fixtures/cube.stl --preset ~/.local/share/nextlayer-rust/import/voron24-orca-resolved.ini`:
intake **230 applied, 13 partial, 126 recognised, 0 unconverted** (was 225/12/126/6) and the slice
runs to completion at bed 35 °C, matching the `M190 S35` Orca itself emitted for the same preset.

## A per-extruder list was refused whole, so a real preset lost its temperature and pressure advance

**Found 2026-12-10** while answering "will my OrcaSlicer profiles work here": the owner's exported
Voron 2.4 preset applied **3 of 14** filament keys, and the keys that fell out were exactly the ones
that matter — `nozzle_temperature`, `nozzle_temperature_initial_layer`, `hot_plate_temp`,
`filament_flow_ratio`, `pressure_advance`, `filament_max_volumetric_speed`, reported as
*"unconverted: value spelling this engine rejects"*.

**Cause.** Both dialects write every extruder-scoped setting as a list, because one preset can serve a
machine with several nozzles — `nozzle_temperature = ["215", "220", "220"]`,
`filament_flow_ratio = ["0.969", "nil"]`. The preset reader joins an array with commas and the scalar
reader then refuses `"215,220,220"`, so the setting is dropped and the slice silently runs on defaults.

**Fix.** `parse::first_extruder` takes the first field for every *scalar* reader (numbers, booleans):
one extruder means entry zero is the value. Settings that are lists in their own right — the bed
polygon, extruder offsets — keep every field because they are read by their own parser. The same
change exposed its neighbour: `enable_pressure_advance` is renamed onto this engine's one
`pressure_advance` number, so an on word reaching the number reader set the advance **to 1.0**
whenever the permission appeared after the value; it is now read as a permission (on keeps the number,
off zeroes it). [R5](#r5--pressure-advance-on-import) corrects the remaining order dependence.

**Measured**, `hfw-cli fixtures/cube.stl --preset "<their filament preset>"`: **3 applied, 6 unconverted
→ 9 applied, 0 unconverted** (of 14 keys; the 4 remaining are `from`/`version`/`filament_settings_id`/
`compatible_printers` metadata). The slice now carries their 215 °C, 210 °C first layer, 65/60 °C bed,
0.969 flow and 0.05 pressure advance.

**Also fixed: repeated `--preset` discarded earlier settings.** The CLI built a fresh configuration
from each file. The process preset said nothing about pressure advance, so its default replaced the
filament's 0.05. The CLI now uses the same `Preset::with_base` merge as `--bundle`, in command-line
order. Later files override only the keys they supply.

The original reproduction (POSIX shell) gave `pressure_advance is 0` in the G-code audit:

```sh
d=$(mktemp -d /tmp/hfw-pa.XXXXXX)
printf '%s\n' '{"type":"filament","name":"PA test","pressure_advance":["0.05"],"enable_pressure_advance":["1"]}' > "$d/filament.json"
target/release/hfw-cli fixtures/cube.stl \
  --preset fixtures/bundle/machine/demo.json \
  --preset "$d/filament.json" \
  --preset fixtures/bundle/process/demo.json \
  --out-dir "$d/out" --gcode "$d/cube.gcode" > "$d/run.log" 2>&1
printf '%s\n' "$d"
```

The regression test checks that 0.05 survives the process preset:
`cargo test --release -p hfw-cli --bin hfw-cli pressure_advance_survives_three_presets`.

## The crossing count counted wipes, and counted a move that leaves the bead it starts on

**Found 2026-12-10**, while preparing one printed part that could answer several questions at once.
The owner asked whether the retraction and wipe changes could be judged on the same Benchy as the
engine fixes, so the two profiles' *files* were compared before printing anything — and a profile
that only turned `wipe` on reported **1 992** travels crossing a printed perimeter against **931**
for the same slice without it, on a file whose travels had not otherwise moved.

Two causes, both in the counters rather than in the motion:

1. **A wipe is a non-extruding move along the bead it just laid.** By construction every segment it
   can cross is material laid one move ago, so it is not a scar and not a crossing. The writer now
   marks it `;WIPE` and both counters — the writer's own and the verifier's — skip the marked move.
2. **A move that begins *on* a printed segment has not crossed it.** After a wipe the nozzle sits on
   the bead, so the following travel starts on a segment and was counted as crossing it.

**Measured**, `3DBenchy.stl` at `~/print-test/pla215.cfg`, 3 walls, 15 %:

| | wipe off | wipe on |
| --- | ---: | ---: |
| before | 931 | 2 208 |
| after both exclusions | **933** | **1 240** |

The 933 against 931 is the start-on exclusion changing two routing decisions (the router asks the
same question), not a regression. **The residual on the wipe file is named rather than chased:** a
2 mm wipe along a bead of 15 mm radius leaves the nozzle **0.13 mm off** the bead (the wipe runs
straight while the bead curves), which is past the 0.02 mm "starts on" tolerance, so the following
travel begins beside the bead and counts once. It is a counting artefact on a curved wall, not a
scar, and no decision depends on it.

## B-11 — the vertical-shell band was filled across the ring, so 9-18 % of it was never laid (fixed 2026-12-09)

**Symptom.** After B-10 the skin class was the panel's deficit: sphere **−18.0 %** (671.5 mm³ against a
reference mean of 819.1), torus −10.6 %, bridge30 −19.2 %, while walls stayed within 1 %.

**Where it is.** `scripts/oracle.py fixtures/sphere.stl --layers --keep`, then each file's per-layer
`;TYPE:Solid infill` volume and path length, binned by angle around the layer's centroid:

- the ring was **angularly complete** on every layer that had one (72 of 72 five-degree bins), and
- it was **9-18 % short in path**: at z = 8.0 the engine laid 68.0 mm of skin where the ring's own
  circumference is 74.8 mm and PrusaSlicer laid 75.2; at z = 22.6, 60.3 mm against 73.3.

**Cause.** The band `solid_bits_shell` adds is a ring one or more beads wide, but it was filled by the
layer's **skin pattern** — a rectilinear family crossing the ring at 45°. Each line is a short chord with
a square end, so the union of the chords leaves a curved end gap at both ends of every one of them:
about 10 % of a one-bead ring, and more where the ring is tighter. The reference fills the same band with
**one concentric loop**, which is the ring itself and has no ends to lose.

**Fix.** `MaskCache::shell_lines`: for each body, the band is `n` loops at
`start + (i + 1/2) * width`, each an exact inward offset of the body's own contour, split wherever it
leaves the band's cell mask so a layer whose band overlaps top or bottom skin prints those arcs once, by
the skin pattern. The band is taken out of the masks the skin pattern fills, so nothing is laid twice.
`the_vertical_shell_band_is_filled_along_itself` pins the invariant: a mask filled one bead apart holds
`area / width` of path, chords reach only 87-91 % of it, loops reach 93 % on a clipped cone.

**Measured.** Sphere skin **671.5 → 709.5** (−18.0 → **−13.4 %**), torus **537.3 → 560.4** (−10.6 →
−6.7 %), cone **1009.3 → 1107.7** (+3.7 % from −5.5), Benchy **2742.3 → 2899.2** (+1.3 → +7.1 %, inside
the references' 20 % spread on that class), bridge30 **unchanged** (its skin is a top/bottom surface, not
a band). Cube, overhangs and the gear are unchanged: a vertical wall earns no band. Panel: **3 between /
8 below / 0 above, median −1.3 %, mean −2.0 %** (was 3/8/0, −2.0, −2.5).

**What is still there, stated so it is not re-measured.** Nine layers (z = 9.0-9.6 and 19.2-20.0 on the
sphere) get no ring where both references lay one. Their band's slope quantity is 0.88-0.99 of a bead,
while the layers both references leave *empty* sit at 0.86 — the filled and empty sets overlap, which is
the finding the skin entry below already recorded: no threshold on that quantity separates them, and
fitting 0.85 is not a fix. The reference compares the contours *after* the perimeters; that construction
is the next attempt, not a constant.

**Gate.** The corpus recorded the sphere at +0.79 %; every pin at 100 % density is unchanged because a
fully solid layer skips the band. `fish scripts/test-hfw.fish` ends `ALL HFW ENGINE CHECKS PASSED.`

---

## B-10 — the sparse infill anchor was applied to solid skin, so fill landed on the walls (fixed 2026-12-09)

**Symptom.** The application's HR-3, seen by the owner: the top layer's fill overlaps the perimeters in the
preview. Measured there from the plan: internal solid infill was **16.0 / 16.6 %** over a wall on two
layers, gap fill 32.8 / 54.1 %, and one sparse bead's centreline sat **0.000 mm** from an outer wall's
(clearance −0.400 mm).

**Re-measured with one instrument on all three files** (`scripts/oracle.py ~/downloads/3DBenchy.stl
--keep`, then each fill bead's midpoint against the nearest wall bead, clearance = distance − half the two
widths): this engine's internal solid infill had a median clearance of **−0.050 mm and 48.3 % of beads
below −0.06**; PrusaSlicer's solid infill **50.1 %**, OrcaSlicer's internal solid infill **12.0 %**. So the
engine was PrusaSlicer-like; the application's visual reference was the tighter OrcaSlicer. The reference
profiles differ too: PrusaSlicer's header says `infill_overlap = 25 %`, OrcaSlicer's
`infill_wall_overlap = 15 %` and `top_bottom_infill_wall_overlap = 25 %`.

**Cause.** Two, and the first is the whole class difference:

1. **`infill_anchor` was applied to solid skin.** The dialect's anchor is a *sparse fill* setting
   (PrusaSlicer's "infill anchor"), and it ties an infill line into the perimeter. `family` applies
   `cx.anchor` to every solid family as well, so every skin line at a layer boundary was extended 0.15–0.2 mm
   into the shell, and up to two bead widths where the line met the wall at a shallow angle. Measured on the
   Benchy: the anchor added **237 mm³ to the skin class** (2953 with it, 2716 without, against a reference
   mean of 2707) and **195 mm³ to sparse**. It also added 4.1 mm of filament to the gate's cube.
2. **The anchor's reach was capped at two bead widths** (`2.0 * width`), not at a bead's own half-width.

**Fix.** Skin families are built with `anchor: 0.0`; the sparse anchor stays (it is the setting) and is
capped at `0.5 * width`. The infill overlap default is the reference's **15 %**
(`Settings::infill_overlap`, a ratio so it follows the width); a profile's `infill_overlap` wins.
The step that derives overlap/skin-resolution/sampling from the width was copied by hand into the command
line, the C ABI's plate planner and the preview helper — and the job thread had no copy, so the threaded file
and the synchronous slice differed by 0.025 mm on every infill line. It is now one method,
`Settings::finish_infill`, called from `apply_printer`, `apply_key` and the places that change the width.

**Measured.** Benchy, per-class rows from the oracle command above: skin **2953.4 → 2742.3** (+1.3 %
against the reference mean's 2707.5), solid-fill beads
overlapping a wall **48.3 → 6.5 %** (median clearance −0.050 → −0.013), sparse unchanged (its anchor
remains), thin unchanged. Twelve-model panel, re-measured 2026-12-09 after this change: **3 between the
references (cone, stress_gear, Benchy) / 8 below / 0 above**, median **−2.0 %**, mean **−2.5 %**; every row
moved down 0.3–1.0 points because the anchor's plastic left, and the 15 % overlap added a little back (was
6/5/0, −1.0, −1.1). **bridge30 is now −8.6 %** (its skin −19.2 %), which is the anchor having masked
its 2 mm-leg deficit. At 100 % density the cube's plan/mesh ratio is **1.0070 → 0.9826** against the
references' 0.996 (OrcaSlicer) and 1.011 (PrusaSlicer). The row is below the lower reference by 1.3 %; that
deficit is the next class question, not over-extrusion.

**Gate pins re-recorded, each with the cause in the file.** Cube filament **1154.4 → 1150.3 mm**; material
accounting cube 0.9860, sphere 0.9891, torus 0.9831; corpus re-recorded (sphere-0.2 −2.28 %,
overhang-support −6.08 %, island-in-hole +1.28 → +0.32, stress-pattern +1.48 → +0.51). The
`overhang-support` corpus band moved 6 → 7 %: the references differ by 9.5 % on that part and the measured
row is 6.08 %, one point inside the band is not a widened assertion but a band that was set on the old value.

**Tests.** `a_solid_skin_is_not_anchored` (fails on the old code: a skin span of 18.480 mm becomes 18.763),
the anchor cap assertion in `the_anchor_caps_how_far_infill_reaches_into_the_shell`,
`the_infill_finish_follows_the_width`, and the existing threaded-vs-synchronous C ABI test that caught the
missing finish.

**Determinism.** The cube with the Voron profile at default, `HFW_THREADS=1` and `HFW_THREADS=16`:
byte-identical G-code (sha256 `c0136f69…`).

**Gate.** `fish scripts/test-hfw.fish` ends `ALL HFW ENGINE CHECKS PASSED.`

**Reproduce.** `scripts/oracle.py ~/downloads/3DBenchy.stl --keep`, then the clearance table in
`/tmp/clear.py` (or the application's own `role_overlap` test) over the three files: before the fix the
solid class matches PrusaSlicer's overlap, after it is tighter than OrcaSlicer's.

---

## B-9 — the vertical-shell band was measured against a support, and against no body at all (fixed 2026-12-09)

**Symptom.** After B-8, `overhang_span` was still +2.9 %, and its z = 12.2..12.8 layers
were +16 % to +33 % heavy (z = 12.4: 223.70 mm³ against the reference mean's 191.65). Its
slab is 1120 mm² (56 x 20) and rests on two 8 x 20 legs (160 mm² each) that end at
z = 12.0. The engine laid a **4.8 mm solid shell band round the whole slab** on those
layers: the solid mask at z = 12.4 was 1032.8 mm² where the gap between the legs is
800 mm².

**Cause.** `MaskCache::band_for` measured a body's recession against `regions[k - j]` and
matched "the same body on that layer" by bounding-box overlap. The slab's 56 x 20 box
overlaps each leg's 8 x 20 box, so `|160 - 1120|` read as an 86 % recession over the
window and earned 4.8 mm of band. The same fallback read a body that simply *ends*
(no counterpart at k + j) as a body that shrank to zero area, adding a band at a plate's
first layer and at a model's top.

**Fix.** A side has a recession only if the body **continues** there: `regions[k ± 1]`
must hold a body sharing at least half of the larger cross-section. The far layer is then
required to line up with that adjacent body, not merely with the current one, so a leg
two layers under a plate cannot be picked either. A first attempt applied the size test
only against the far layer; it rejected a genuine steep taper, which is why the test is
two-step.

**Measured** (`scripts/oracle.py`, twelve-model panel): overhang_span **+2.9 → −1.0 %**,
overhang coupon **+1.0 → −2.2 %**, overhang_tall **−0.7 → −2.4 %**, bridge30
**−3.2 → −4.9 %**; cube, sphere, torus, cone, stress_gear, taper_wall, thin_wall and the
Benchy are unmoved. Panel: **6 between / 5 below / 0 above**, median −1.0 %, mean −1.1 %.
The coupon's z = 12.2 layer is now 99.73 mm³ against OrcaSlicer's own 100.4 (PrusaSlicer
149.4, whose bridge bead is the heavy one): the ring-shaped underside is plain solid fill,
which is what B-4 decided an overhang is. bridge30's remaining −4.9 % is its 2 mm-wide
legs (~1.17 mm³/layer) and a bottom skin about 20 mm² narrower than the references' — both
width questions, not this defect.

**Corpus.** `overhang-support` moved −1.83 % (6843.7 → 6718.6 mm³), which is the band
leaving a supported model; `scripts/corpus.py --record` re-recorded it and `--check`
passes.

**Tests.** `a_support_below_a_plate_does_not_give_it_a_shell_band` (new: the plate and the
vertical leg both earn nothing) and `a_neighbour_shrinking_does_not_give_the_other_body_a_shell_band`
(fixture changed from a step to a 1 mm/layer taper, because a step is no longer a
recession). `a_layer_bridges_each_cell_once` now uses a top skin with a hole in the layer
below — the layer legitimately carries both an internal bridge and a span — and still fails
on the old `air_spans | over_sparse_only` union.

**Determinism.** overhang_span with default, `HFW_THREADS=1` and `HFW_THREADS=16` wrote
byte-identical G-code (sha256 `24876878…`).

**Gate.** `fish scripts/test-hfw.fish` ends `ALL HFW ENGINE CHECKS PASSED.`

**Reproduce.** `scripts/oracle.py fixtures/overhang_span.stl --layers --keep`: z = 12.2..12.8
are the heavy layers before the fix, and the manifest's solid mask at z = 12.4 covers the
whole slab instead of its 800 mm² gap.

---

## B-8 — two bridge families covered one mask, so every air span was printed twice (fixed 2026-12-09)

**Symptom.** `bridge30`'s z = 16.20 layer deposited 168.57 mm³ against the reference mean's 91.62
(+84 %); `overhang_span`'s z = 12.20 deposited 486.03 against 228.60 (+113 %). The panel carried it
as two rows: bridge30 −0.5 %, overhang_span +6.8 %.

**Cause.** Two passes emitted a family from the same layer. The air-mask pass (the `if air …`
block) covers the cells layer k adds over layer k−1; the classifier built
`bridged = anchored air spans | solid over sparse fill` and emitted a second family over that union.
Where both fired, the air half of the classifier's mask is a subset of the air pass's, so two
`Kind::Bridge` families were printed a fraction of a micron apart.

**Which pass owns which family, measured.** `scripts/oracle.py <model> --keep`, then walk the
`;TYPE:Bridge` beads and histogram their length. Each family has one length, because its extent along
a row comes from its own mask:

| model, layer | air-mask pass | classifier |
| --- | ---: | ---: |
| bridge30, z = 16.20 | 20 beads, 601.6 mm (19 × 30.0 + 31.6) | 20 beads, 657.0 mm (19 × 32.7 + 35.7) |
| overhang_span, z = 12.20 | 46 beads, 1840.0 mm (46 × 40.0) | 15 × 40.0 + 31 × 53.7 = 2264.7 mm, plus 30 short `Internal bridge` beads |

The split was confirmed by printing the bead count and total length at each of the two emit sites: the
numbers are exactly those rows. The two families added up to the layer's whole bridge deposit — 431.85
mm³ at overhang_span's z = 12.20 against PrusaSlicer's 218.60 — and the duplicate is why that row sat
near the mean while its own underside was heavy.

**Fix.** One mask, one owner. The air-mask pass emits the spans over air, and only where the air
region is solid **and** anchored on two opposite sides (`anchored_both_sides`, the B-4 rule); a
cantilever's underside is an overhang, which both references print as plain solid infill at one layer
height. Air cells the pass does not own stay in the solid mask instead of being dropped. The
classifier's mask is now `solid & sparse below & !air` only, so it cannot emit over a cell the air
pass covers. That is the `bridged & !air` question, not a new rule.

**Measured** (`scripts/oracle.py` on the twelve-model panel): bridge30 **−0.5 → −3.2 %**,
overhang_span **+6.8 → +2.9 %**, and the overhang coupon **+2.4 → +1.0 %** (its z = 12.20 layer is
128.44 mm³ against 124.87, where the thick bridge had over-filled it and dropping the family without
returning the cells to the solid mask left 50.80). Everything else is unmoved: cube −0.7, sphere −0.9,
torus +1.6, cone +2.4, overhang_tall −0.7, stress_gear +0.6, taper_wall −4.4, thin_wall −1.1, the
Benchy +0.3. **7 rows between the two references, 3 below both, 1 above both** (thin_wall has one
reference); median −0.2 %, mean −0.2 % (was 8/2/2, +0.3 %, +0.6 %). A later fix (B-9) moved
the coupon, overhang_tall and bridge30 again; the numbers in this entry are as of B-8.

**Test.** `a_layer_bridges_each_cell_once` in `crates/infill/src/lib.rs` walks every bridge bead on
`spanned_plate`'s deck (a gap over air and sparse fill under the legs) and fails when two beads claim
the same cell. On the old code it reports `beads 12 and 73 both bridge the cell at (14.95, 5.60)`;
it passes now.

**Determinism.** `hfw-cli` on bridge30 with default, `HFW_THREADS=1` and `HFW_THREADS=16` wrote
byte-identical G-code (sha256 `74535b9c…`).

**Reproduce.** `scripts/oracle.py fixtures/bridge30.stl fixtures/overhang_span.stl --keep --layers`;
the per-layer table names z = 16.20 and z = 12.20 above the median, and the `;TYPE:Bridge` bead-length
histogram shows the two families while the bug is present.

---

## B-7 — the three questions the class differences came down to, and what the measurements answered

Written 2026-12-09 at the end of the day that closed the unprintable gap bead (B-6). Three defects
were being chased; two of them turned out to be design differences and the third was refuted by the
references' own G-code. Each is recorded with the number that settles it, because "this differs from
libslic3r" is not the same claim as "this is wrong".

### 1. Gap fill: the references lap their strands onto the walls, this engine meets them exactly

The thin class on the Benchy is 502.6 mm³ here against 565.0 (PrusaSlicer) and 632.4 (OrcaSlicer);
on taper_wall it is 19.0 against 59.3 and 65.2; on the torus 19.1 against 4.5 and 7.0. Their gap-fill
beads measure 0.49 (OrcaSlicer) and 0.57 (PrusaSlicer) mm wide against this engine's 0.41, at the same
median bead length — i.e. **they overlap onto both neighbours**, which is what welds a strand to the
wall, and the engine's `(width + h) / 2` rule deliberately does not.

Lapping was implemented two ways and both were measured, not argued:

| version | Benchy thin | taper thin | thin_wall (0.3 mm) | bar sweep |
| --- | ---: | ---: | ---: | --- |
| exact meeting (shipped) | 502.6 | 19.0 | **89.0** | every bar within 1.2 % of its area |
| lap every strand | 648.5 | 26.8 | **124.5 (+38 %)** | — |
| lap only strands longer than three beads | 502.6 | 19.0 | 89.0 | holds, but no strand qualifies |

A blanket lap inflates a free-standing 0.3 mm wall by 38 % (it prints outside the part) and takes a
1.06 mm bar to **1.107** of its own area, which `every_bar_is_covered_by_its_own_beads` refuses; the
"sliver only" rule never fires because **every** gap strand is longer than three beads. So the class
deficit is not a width defect to tune: adopting the lap is a decision to over-extrude by 15 % on
purpose, and it belongs in a decision record, not in a bug fix.

### 2. An internal bridge is one layer height here and one nozzle diameter there — and the class is not separable by depth

The bead is measured off their files: 0.1284 mm³/mm (PrusaSlicer) and 0.1256 (OrcaSlicer) against this
engine's 0.0800, and squashing it is what closes the cube's one short layer (77.86 → 106.22 mm³).

Squashing it everywhere was tried, with a depth guard on the sparse-resting half — a span has to be a
span, and the depths of each shape's deepest tagged layer are **cube 10.00, overhang coupon 10.00 and
2.60, bridge30 1.70, torus 0.28, sphere 0.20** mm:

| shape | shipped | depth guard + squash |
| --- | ---: | ---: |
| cube | −2.1 % | **−0.7 %** |
| bridge30 | −2.1 % | **−0.6 %** |
| torus | −0.2 % | **+1.3 %** |
| sphere | −1.2 % | −0.9 % |
| overhang coupon | −1.4 % | **+2.0 %** |
| overhang_span | +3.3 % | **+8.6 %** |
| the Benchy | −0.4 % | **+0.8 %** |

The guard does what it was built for (the torus's 0.20-0.28 mm bands stop being bridged) and the cube
and bridge30 improve, but `overhang_span` and the coupon get worse: **depth alone does not separate a
span from a solid layer over sparse fill**, because the two shapes that the references treat oppositely
are both 10 mm deep. Reverted; the depth table is the evidence the next attempt needs.

**Answered 2026-12-09: the witness is the layer below the tag.** Every tagged bead is sampled
against the nearest extrusion on the layer below, and the class read off that layer's own `;TYPE:`
blocks — `scripts/tag-below.py <hfw.gcode> <z> <prusa.gcode> <orca.gcode>`, fed by
`scripts/oracle.py <model> --keep`, which writes all three files. Depth is the same everywhere it
matters; what is under the bead is not:

| tag layer | tagged beads | class under them, layer below | references on that tag layer |
| --- | ---: | --- | --- |
| cube 19.2 | 46 | sparse infill 43 %, nothing (a sparse gap) 49 %, wall 8 % | Prusa `Bridge infill` 53 %, Orca `Internal Bridge` 53 % |
| bridge30 19.2 | 20 | sparse infill 41 %, nothing 43 %, wall 15 % | Prusa `Bridge infill` 30 %, Orca `Internal Bridge` 9 % |
| overhang_span 15.2 | 46 | sparse infill 42 %, nothing 51 %, wall 7 % | Prusa `Bridge infill` 66 %, Orca `Internal Bridge` 24 % |
| overhang_span 12.4 | 92 | **bridge 69 %, internal bridge 29 %, sparse 2 %** | Prusa `Solid infill` 35 %, Orca `Internal solid infill` 46 % |
| bridge30 16.4 | 40 | **bridge 48 %, internal solid 47 %, sparse 0 %** | Prusa `Solid infill` 14 %, Orca `Internal solid infill` 38 % |
| torus 6.6 | 251 | **internal solid infill 74 %, sparse 12 %, wall 10 %** | Prusa `Solid infill` 17 % + `Internal infill` 22 %, Orca `Internal solid infill` 17 % |
| torus 7.2 | 126 | **internal bridge 89 %** | Prusa `Solid infill` 53 %, Orca `Internal solid infill` 49 % |

The two torus rows are the tags on the build before this change (`c4db514`), which tagged four layers;
the shipped classifier tags only z = 7.00 there. Reproduce the table on that build with
`git stash`, or read the four rows as the evidence for the rule and the shipped number as the result.

One rule covers every row, and it is a question about the layer below rather than about the tag's
depth: **a bead is an internal bridge only where what is under it is sparse fill.** A layer printed
solid — by the skin window, by the `vertical_shell` band, or because it is itself a bridge — supports
what sits on top of it, and both references print such a layer as plain solid.

**Landed.** `MaskCache::sparse_below_bits` now asks the same mask the filler prints with
(`solid_bits_for`, `vertical_shell` included) and treats the below layer's cells over air as solid
(a span is nozzle-tall solid fill, a cantilever's underside plain solid). With that witness the
nozzle-tall internal bead could follow (`bead_height` thickens both bridge kinds, `bridge_flow`
0.785), and the panel moved to:

| shape | shipped | witness + nozzle-tall internal bead |
| --- | ---: | ---: |
| cube | −2.1 % | **−0.7 %** |
| bridge30 | −2.1 % | **−0.5 %** |
| sphere | −1.2 % | −0.9 % |
| torus | −0.2 % | +1.6 % |
| overhang coupon | −1.4 % | **+2.4 %** |
| overhang_span | +3.3 % | **+6.8 %** |
| the Benchy | −0.4 % | **+1.2 %** |

The cube's short layer closes and overshoots slightly: z = 19.20 reads 113.05 mm³ against the
reference mean 106.22 (`scripts/oracle.py fixtures/cube.stl --layers`), and all 99 other layers are
unchanged. The torus keeps one of its four tags, at z = 7.00, where the mask is 0.666 mm deep against
a 1.5-bead (0.600 mm) floor; the witness removed the other three because 74-89 % of what sat under
them was solid. At 7.00 the same script reads `Internal solid infill` 53 %, `Sparse infill` 31 %,
nothing 9 % — part of the band is new ground over sparse interior, and its mask measures 0.666 mm
against the 0.600 mm floor, so the floor is the piece that decides this one.

**`overhang_span` is the one row that did not stay put, and the reason is measured.** The change adds
162.4 mm³ to that row (+3.5 % of the reference mean): 124.9 at z = 15.2, where both references do
bridge and squash (PrusaSlicer 271.5 mm³, OrcaSlicer 268.1 mm³ against this engine's 124.9 at one
layer height), 11.2 at z = 12.2's internal bead, and 26.1 from the three former bridge layers at
12.4-12.8 printing at the solid spacing. The z = 15.2 layer is the cube's case exactly — sparse fill
under it, squashed by both references — so a witness that keeps the cube must keep it.

The row's original over-deposit is a *different* defect: at z = 12.2 the slab's underside is bridged
twice — once by the air mask (the older path) and once by the classifier, whose mask also covers the
pillar tops — for 431.9 mm³ against PrusaSlicer's 218.6. bridge30's deck at 16.2 is doubled the same
way (141.3 against 79.2 and 46.2). Removing one of the two families would take `overhang_span` back
to about +3.5 % and bridge30 to about −3.5 %, because the duplicate is currently compensating a skin
deficit elsewhere on bridge30; that is why it is its own entry and not folded into this one.

### 3. The 0.300 mm sideways step in the wall is in libslic3r's own G-code, on the same layer

HR-2 asked for a wall path that does not step sideways one line width, and for a coarser chord budget.
Measured on **PrusaSlicer's file for the Benchy, layer 160**, the external perimeter contains
`(112.13, 106.55) -> (111.83, 106.55)` — a **0.300 mm** move perpendicular to the wall — and then
`0.10, 0.06, 0.12` mm chords around the same bend. The step is the hull's own ledge, not a transition
this engine invented, and the chords are the source outline's vertices: raising the arc tolerance from
0.02 to 0.05 changed neither bead count nor chord lengths on that layer.

So HR-2's two plan items are **withdrawn**: the plan matches the reference, and what made it look wrong
was the renderer (nextlayer-rust D133, which drops no beads now).

## B-6 — a gap strand asked for a bead 2.9 line widths wide (fixed 2026-12-09)

**What was wrong.** The gap pass measures the gap at each sample and hands the writer a width *per
point* (that per-point width is what made a tapering gap fill correctly). The lane count, though, is cut
from the piece's **mean** width, so a local pinch that measures wider than `w_max` produced a single
bead at that width. Measured on the Benchy's gap fill, read from the `;WIDTH:` comments:

| | beads | widest bead | median |
| --- | ---: | ---: | ---: |
| this engine, before | 4 812 | **1.15 mm** | 0.41 mm |
| this engine, after | 4 812 | **0.60 mm** | 0.41 mm |
| PrusaSlicer | 6 037 | 0.68 mm | 0.57 mm |
| OrcaSlicer | 6 937 | 0.65 mm | 0.49 mm |

A 1.15 mm bead out of a 0.4 mm nozzle is not a bead; it is a lane-count mistake. Both references cap
the widest gap-fill bead at about 1.7 line widths, which is what `w_max` already is (1.5 × `w`).

**The fix.** Clamp each point width to `widest` after the lanes are cut, and a test
(`a_gap_strand_is_never_wider_than_a_printable_bead`, strips of 0.5, 0.9 and 1.2 mm) that holds it.

**What it did not change.** Not one panel row moved by more than 0.1 %: cube −2.1 %, torus −0.2 %,
taper −4.4 %, sphere −1.2 %, bridge30 −2.1 %, overhang −1.4 %, the Benchy −0.4 %. The clamp removes an
unprintable bead; it does not move plastic between classes.

**What is still wrong with gap fill, measured, and it is two errors in opposite directions.**

| shape | class | this engine | PrusaSlicer | OrcaSlicer |
| --- | --- | ---: | ---: | ---: |
| the Benchy | thin | **502.6** | 565.0 | 632.4 |
| torus | thin | **19.1** | 4.5 | 7.0 |
| taper_wall | thin | **19.0** | 59.3 | 65.2 |

So on the Benchy and the taper this engine fills *fewer* gaps than either reference (−16 % and −69 %)
while on the torus it fills more than four times what they do. A single number cannot be tuned to fix
both: the question is which strips count as a gap. Related counts, same run: 134 sub-0.1 mm gap beads on
the Benchy against PrusaSlicer's 322 and OrcaSlicer's 1 135, so the fragmentation the renderer used to
show as teeth is not this engine's alone.

Lowering the floor from half a bead to a quarter was tried and **not** kept: it added 130 more sub-0.1 mm
beads and 3 mm³ of plastic on the Benchy, which is noise against a 63 mm³ class deficit.

**Reproduce.**

    target/release/hfw-cli ~/downloads/3DBenchy.stl --profile profiles/voron_klipper.cfg \
        --layer-height 0.2 --out-dir /tmp/gf --gcode /tmp/gf/hfw.gcode
    grep -B1 'E' /tmp/gf/hfw.gcode | grep -o ';WIDTH:[0-9.]*' | sort -t: -k2 -n | tail -3
    python3 scripts/oracle.py fixtures/torus.stl fixtures/taper_wall.stl --markdown

## B-5 — an internal bridge is one layer height here and one nozzle diameter there, and the bead cannot move until the tag does

**The symptom.** On the cube, one layer carries more than half of the shape's whole deficit: z = 19.20
reads **77.86 mm³** against the reference mean **106.22**, while all 99 other layers are within 1.6 %
(`scripts/oracle.py fixtures/cube.stl --layers`). That layer is the first of the five top-skin layers,
and it is the one layer of the cube that this engine prints as `Internal bridge` instead of solid fill.

**The reference bead, measured off their own G-code** (`--keep` writes both files):

| slicer | filament per millimetre of an internal bridge line | section |
| --- | ---: | ---: |
| PrusaSlicer | 0.0534 mm | 0.1284 mm³/mm |
| OrcaSlicer | 0.0522 mm | 0.1256 mm³/mm |
| this engine (layer height, flow 1.0) | 0.0333 mm | **0.0800 mm³/mm** |

So both references squash an internal bridge to a nozzle-diameter bead, exactly like an external one.
This engine prints it one layer height tall, which is 63 % of their section.

**And that is where it stops being a one-line change.** With the internal bridge squashed too
(`bridge_height` for every bridge, `bridge_flow = 0.785` for every bridge):

| shape | this engine, layer-height internal bridges | squashed internal bridges |
| --- | ---: | ---: |
| cube | 3 220.5 (−2.1 %) | **3 268.9 (−0.7 %)** — skin +0.7 % |
| sphere | 4 875.7 (−1.2 %) | **4 958.0 (+0.5 %)** |
| torus | 2 281.0 (−0.2 %) | **2 397.5 (+4.9 %)** |
| overhang coupon | 2 453.5 (−1.4 %) | **2 588.8 (+4.0 %)** |
| overhang_span | 4 859.9 (+3.3 %) | **5 109.0 (+8.6 %)** |
| the Benchy | 10 191.1 (−0.4 %) | **10 651.3 (+4.1 %)** |

It fixes the shape whose layer is genuinely a bridge and breaks four shapes that do not have one.

**Why: the tag fires where the references do not.** Counting blocks in the G-code (`--keep`, then
`grep ';TYPE:'`), on the torus:

| | layers with a bridge block |
| --- | --- |
| this engine | **4** (32, 33, 34, 35) |
| PrusaSlicer | **0** |
| OrcaSlicer | **0** |

Their layers 32–35 are `Internal solid infill` / `Solid infill`; ours are `Internal bridge` over
`Sparse infill`. The solid area there is a **shell band about 1 mm deep** riding down the torus's top;
the cube's layer 95 is a solid area about 7 mm deep. Both are "solid fill resting on sparse fill", so
the existing rule tags both, and only one of them is a span the references squash.

**What is ruled out.** The mask layer (B-4), the anchor test, and the bead section are each measured and
none of them is what differs here: with the internal bead squashed the cube's layer closes to within
5 % of the reference while four other shapes swing the other way. The defect is the **tag**, and the
bead change is correct but cannot land before it.

**The next question, stated so it can be settled by measurement.** What separates a span from a shell
band: depth (1 mm against 7 mm), whether the region is contiguous with sparse fill on the same layer, or
the distance to the perimeter (PrusaSlicer's `infill_anchor_max` is 12 mm and would exclude a 1 mm
band wholesale). The measurement that settles it is the same one that produced the table above: run
`--keep` on the torus and the cube and compare the tagged region's depth against the references'
`;TYPE:` blocks.

**Reproduce.**

    python3 scripts/oracle.py fixtures/cube.stl --layers      # the one short layer
    python3 scripts/oracle.py fixtures/torus.stl --keep       # the four spurious blocks
    grep -c ';TYPE:Bridge infill' /tmp/hfw-oracle-*/prusa.gcode

**Resolved 2026-12-09.** The question this entry ends on was answered by the witness it names: the
class the layer below prints inside the tagged area. The nozzle-tall internal bead then landed behind
it, and the cube's short layer closes — z = 19.20 goes 64.58 → **113.05 mm³** against the reference
mean 106.22, total −2.1 → **−0.7 %**; bridge30 −2.1 → **−0.5 %**. `overhang_span` goes +3.3 → +6.8 %
rather than staying put, because its z = 15.2 layer *is* an internal bridge in both references'
G-code (271.5 and 268.1 mm³ there); the rest of that row is the doubled air bridge at z = 12.2 and is
recorded, with the numbers, in B-7 §2. The rule and the per-tag table are in B-7 §2; the code is
`MaskCache::sparse_below_bits` and `bead_height`.

## B-4 — the bridge tag landed one layer late and the thick bead followed the wrong class (both fixed 2026-12-08)

**Three defects, and the third explains why "turn the thick bead on" never closed bridge30.**

**1. The tag masked the wrong layer.** `bridged` was `solid ∩ sparse_below`, and
`sparse_below_bits` masked **layer k−1's** cells while being compared against **layer k's** solid fill.
On bridge30's plate (legs stop at z = 16.0):

| layer | cells with nothing underneath | cells the tag saw as unsupported |
| ---: | ---: | ---: |
| 80, first plate layer over the 30 mm gap | **30 000** | **4 598** |
| 81–83, resting on that plate | 0 | 8 000 each |

The layer that spans air was refused and the three above it were tagged. The mask is now this layer's
cells (`bits(k) ∩ !solid(k−1)`).

**2. "Resting on not-solid" is two claims.** Over sparse fill the lines below support the layer in
principle — an *internal bridge*, and every layer of a 15 % interior is one. Over air the layer spans a
gap, and a span has to be **anchored on two opposite sides** (`anchored_both_sides`): a cantilever's
underside is over air too and rests on one edge, and the references print that as an overhang.
Measured on the coupon, the one-sided rule took its bridge lines from 44 000 cells to none.

**3. The bead followed the whole class.** `Feature::InternalBridge` is thickened by
`thick_bridges`, and that class held both kinds, so thicken-on also put a nozzle-tall bead on layers
resting on sparse fill — support that was already there. Measured with it on and both kinds thickened:
torus **+7.7 %** and the overhang coupon **+8.2 %** against the reference mean. The classifier now emits
`Kind::Bridge` for a line over air and `Kind::InternalBridge` for a line on sparse fill, and
`bead_height` thickens only `Feature::Bridge`.

**Measured after, `profiles/voron_klipper.cfg` (thick bead on, `bridge_flow = 0.785`):**

| shape | before | after |
| --- | ---: | ---: |
| bridge30 | 2 199.9 (−5.3 %) | **2 273.3 (−2.2 %)** — its deck 967.4 against 946.9–1 057.4 |
| torus | 2 312.9 (+1.2 %) | **2 281.0 (−0.2 %)** |
| overhang coupon | 2 449.5 (−1.6 %) | **2 453.5 (−1.4 %)** |
| overhang_tall | 4 550.5 (−2.1 %) | 4 554.5 (−2.0 %) |
| the Benchy | 10 190.1 (−0.4 %) | **10 191.1 (−0.4 %)** |

`bridge_flow` went from 1.0 to the measured 0.785: both references *state* 1.0 but deposit
0.1256 mm³ per millimetre of a nozzle-tall bead, which is 78.5 % of what 1.0 would put there.

**What is still wrong, and it is not the bead.** `overhang_span` reads **+3.3 %** because this engine
tags the whole 800 mm² underside as a span while the references tag less of it, and the topmost layer of
a boxy part is short: on the cube, z = 19.20 reads 64.58 mm³ against 106.22 (the per-layer table below),
which is most of that shape's −2.1 %. Both are class questions, not bead questions.

**Reproduce.**

    python3 scripts/oracle.py fixtures/bridge30.stl fixtures/torus.stl fixtures/overhang.stl --markdown
    python3 scripts/oracle.py fixtures/cube.stl --layers

## B-3 — a 10 mm pillar was filled solid where the references leave sparse (cause found and fixed 2026-12-08)

**Symptom.** `fixtures/island_in_hole.stl` — a tube of outer radius 18 and bore radius 10, with a
10 x 10 x 10 pillar standing in the bore — sat at **+10.3 %** of the reference mean. Its wall class
agreed to **+0.1 %**, so the pillar's walls were not the difference: the pillar's own share was
+262.8 mm3 of wall (the references +262.5 and +263.7) and **+696.3 mm3 of skin against +139.3 and
+145.0**, with no sparse at all. A 10 x 10 x 10 pillar encloses 1 000 mm3, so it was being filled
solid, and that is what the total measured.

**Correction to this entry's first version.** It printed the pillar's skin share as +967.4 mm3,
which does not reconcile with its own rows: 1759.2 - 1062.9 = **696.3**, and 262.8 + 696.3 + 0 =
959.1 is the total's +959.1. The wrong number was consistent with nothing, and it is the one this
entry used to argue for a cause.

**The cause named first was wrong, and measuring it took one A/B.** The first version blamed the
vertical-shell rule (`DECISION-18`, `ensure_vertical_shell_thickness`). With that setting
**disabled** the pillar's share is *identical* — +696.4 mm3 of skin and +0.0 sparse — so the shell
does not touch it: on a body whose cross-section does not change, `band_for` reads a zero
recession, as it must, and `HFW_BAND_PROBE` printed `band 0.0000` for both bodies on every layer.
Disabling the setting changes the layer's top skin from five layers to one, which is what moved the
whole job from +10.3 % to -7.3 %, and that is a different question.

**The cause.** `solid_infill_below_area` — the small-island threshold — applied to an area this
engine measures differently from the dialect:

| | the area the threshold is compared against | inside the boundary | a 10 mm body leaves |
| --- | --- | ---: | ---: |
| PrusaSlicer / OrcaSlicer | the region after perimeters, at the perimeter's edge | 0.80 mm | 70.56 mm2 |
| this engine | the *fillable* region: `thick_radius + 0.5 w - overlap` | 0.96 mm | 65.29 mm2 |

The threshold is 70 mm2 in both, so the fixture's pillar landed on opposite sides of a step that is
a **size**, not an area: sqrt(70) + 2(0.80) = 9.97 mm is the widest body either reference fills
solid, and this engine's fillable area for that body is (9.97 - 1.92)² = 64.75 mm2.

**Fix.** The threshold is 64.75, the same size in this engine's own units — `DECISION-27` has the
derivation and the reasoning, `crates/config/src/lib.rs` and `crates/infill/src/lib.rs` carry it
with the comment. It is a conversion, not a fitted constant: it is the reference's own number
expressed at this engine's inset, and the direction it moves the fixture is the direction the
arithmetic predicts.

**Measured, before → after** (this machine, both references run in the same session):

| shape | before | after | the references |
| --- | ---: | ---: | ---: |
| island-in-hole (0.15, 2 walls) | 4201.0, **+10.3 %** | 3782.7, **-0.7 %** | 3785.5 … 3834.7 |
| its wall class | 1519.4 (+0.1 %) | 1519.4 (+0.1 %) | 1518.1 … 1519.0 |
| its skin class | 1759.2 (+40.5 %) | 1200.2 (-4.1 %) | 1236.5 … 1267.1 |
| cone (the panel's settings) | 3351.4, +3.0 % | **3331.5, +2.4 %** | 3152.1 … 3355.9 |
| sphere (the panel's settings) | 4898.0, -0.7 % | 4898.0, -0.7 % | 4878.0 … 4990.9 |

Every other corpus job moved **0.00 %**: `scripts/corpus.py --check` printed `+0.00 %` for
cube-0.2, sphere-0.2, stress-pattern, thin-wall and overhang-support, and `-9.96 %` for
island-in-hole, which is the fix. The cone improved because four of its small islands (55.0 to
63.2 mm2) crossed the converted threshold and became sparse, which is the conversion working on a
second shape rather than a constant tuned for one.

**What this does not settle.** The conversion is exact at two walls, because `thick_radius` is
`outer_width + (walls - 1) * w`: at three walls the same size would be 52.6 mm2, and the shipped
64.75 is then slightly *more* willing to fill solid than the reference. The sphere and cone rows
above are the 3-wall measurement and they moved by 0.0 % and -0.6 %, so the residual is small, but
a per-wall-count conversion is the honest form and is not done.

**Reproduce.**

    scripts/oracle.py fixtures/island_in_hole.stl --density 0.15 --walls 2 --markdown
    scripts/corpus.py --check

## B-2 — a solid island inside a hole was dropped from every layer (cause found 2026-12-08)

**Symptom.** From the window, on `~/downloads/3DBenchy.stl`: the stern hatch's rim reads as
floating — its walls first appear at z = 10.8, about 2 mm above the deck they stand on, coloured
"Overhang wall" because the engine agrees nothing is under them. The plan looks like it has a
hole where the rim should be. Reported repeatedly as "the bottom of the cabin is still floating".

**Measurement.** Three independent readers of the same model, same placement, layer z = 9.0:

| reader | the rim is in the layer |
| --- | --- |
| the STL itself (triangle/plane intersection) | yes — a 158.8 mm² loop at x −17.6..−1.8, y −7.6..7.6 |
| OrcaSlicer 2.5.3 (`3DBenchy_PLA_39m45s.gcode`, z = 9.0) | yes — its walls are drawn |
| PrusaSlicer 2.9 (`prusa-slicer --export-gcode --layer-height 0.2`, z = 8.55) | yes — `Perimeter` walks the rim from (−17.7, 4.55) round with rounded corners |
| this engine (`hfw-cli … --z 9.0`) | **no** — 5 contours sliced, 3 rings in the region, 6 wall paths |

**Cause.** `region_from_contours` partitioned the contours into "counter-clockwise adds material"
and "clockwise removes it", unioned each group and subtracted one from the other. That algebra
cannot express a **solid island inside a hole**, and the rim is exactly that: it stands inside the
boat's open interior. Either the rim's loop joins the solid union — which swallows it, because it
lies inside the hull's outline — and the interior hole then subtracts it, or it joins the hole
union and disappears into the interior. Both routes delete the feature. The layer above then had
nothing to stand on, which is why the walls were labelled overhang and started in mid air.

**Fix.** `hfw_kernel::resolve_rings` resolves the whole contour soup
in one pass by winding number (`i_overlay`, `OverlayRule::Subject` + `FillRule::Positive`), and
`region_from_contours` is that one call. Each ring adds its own winding, so an island inside a
hole keeps positive winding and survives, while "two overlapping shells print their union" and
"a clockwise ring is a hole" both still hold. **`DECISION-26` records the rule, the
`Positive`-versus-`NonZero` difference and the seven tests that pin the contract** — four of them
new, including `the_island_fixture_keeps_its_pillar`, which fails against the old assembly.

**Measured after** (`hfw-cli`, `--layer-height 0.2 --walls 3 --density 0.1 --width 0.4`, before →
after):

- one layer, z = 9.0: **6 → 11** wall paths (the rim is planned); z = 10.2: 6 → 11.
- the whole Benchy: walls 1 702 → 1 765 paths, skin 9 392 → 10 021, middle 914 → 948,
  extrusion **130 687.2 → 133 222.6 mm (+1.9 %)**.

That +1.9 % is the size of the Benchy row's "−2.0 % against the reference mean" in
`../NextLayer-rust/docs/STATE.md`, which is where this has to be re-measured: the gap was a
missing feature, not a bead-width difference. The skin count moving 6.7 % also re-opens the
top-surface / internal-bridge naming split recorded in this file's 2026-12-07 entry.

**Reproduce.** `hfw-cli ~/downloads/3DBenchy.stl --z 9.0 --svg /tmp/l.svg` and read
"Planned N paths: M walls" — 6 before, 11 after; the SVG draws the rim in the after run and the
deck with a hole in it before.

**Gate and oracle, after.** `fish scripts/test-hfw.fish` exit 0, 0 failures, corpus PASS. The
Benchy against the references, same machine, same revision, before → after: wall 5 535.2 → 5 708.5
mm³ (−3.2 % → −0.2 % of the mean), total 10 008.1 → 10 194.5 (−2.2 % → −0.4 %), and the two
references disagree by 6.0 %, so the total moved from outside their band to inside it.

**The plan-level half is gated too.** `DECISION-28` turns "is any point of a planned layer further
from a bead than a bead and a half" into a test — 0.10-0.20 mm on the island fixture, 0.20-0.30 mm on
the Benchy's deck. It is a complement, not a replacement: this entry's defect was a contour lost in
the *resolver*, which that measure cannot see, and `the_island_fixture_keeps_its_pillar` is what
pins it.

**Not yet done.** NextLayer-rust still pins the revision before this one, so the window still shows
the defect until the pin is bumped; the bump needs this commit on the remote, which has not been
pushed.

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


[Showing lines 1-839 of 1035 (50.0KB limit). Use offset=840 to continue.]
**Resolved 2026-12-06.** The third mask attempt found the classification the entry above was
asking for — solid *lines* whose cells are solid and over sparse — and the planning loop it wanted
is the re-plan next to it: the layer's solid lines are removed and replaced by one bridge family at
the angle that lands on the most of the sparse below. It was blocked for one run on the plate
round-trip, which turned out to be `bridge_density` reaching the live plate and not a reopened one
(DECISION-20); with that fixed the round-trip passes and the layer prints as one bridge. The
width/spacing target above is still open: this prints the bridge bead at the profile's
`bridge_line_width`/`bridge_density`, 0.40 mm at 0.381 mm spacing, not the reference's ~0.64/0.56.

## The sphere's skin is one bead the reference lays and this engine does not, and no constant decides it

**Resolved 2026-12-10: the band is one bead, laid while it is still narrower than one.** What decides
a layer was never the recession; it is whether the band the reference would need is within about a
quarter of a bead of one. A cone recedes by the same amount on every layer, so its band is exactly
`slope x top_layers x layer_height`, and one generated STL per candidate band makes the question a
boolean at a known width. The answer is read from OrcaSlicer's own G-code, which labels the ring
"Internal solid infill" — a solid layer that is neither the top nor the bottom surface.
`.venv/bin/python scripts/band-sweep.py`:

| width | band dropped | band laid | band / width |
| ---: | ---: | ---: | ---: |
| 0.40 | 0.300 | 0.310 | 0.750 / 0.775 |
| 0.50 | 0.390 | 0.400 | 0.780 / 0.800 |
| 0.60 | 0.460 | 0.500 | 0.767 / 0.833 |
| 0.80 | below 0.690 | 0.690 | — / 0.862 |

Where the ring is laid it is one bead of the nominal width — 0.34-0.38 mm measured on the sphere's
and the cones' own files — never a narrower line. `band_for` therefore returns one bead from
`recession >= 0.77 * width` upward and `floor(recession / width)` beads above that; `shell_lines`
already places a single loop half a bead in and prints it at the nominal width. `0.77` sits inside
the measured interval at every width, and what it costs is at most 0.01 mm of band at the boundary —
on the sphere, the two layers just past the threshold (`DECISION-38`).

**Result, `scripts/oracle.py fixtures/sphere.stl --layers`:** skin 716.1 -> 787.0 mm3 (-8.5 -> +0.6 %
of OrcaSlicer's 782.6), total 4830.1 -> 4897.4 (-1.0 -> +0.4 %), and the layer this entry was opened
for (z = 19.20, -5.22 mm3) is filled. Twelve-model panel: only the curved rows move — sphere +67.3,
torus +34.1, the Benchy +27.9 mm3; every other model is unchanged to 0.1 mm3. Deposit against the
model's own volume at 100 % density is unchanged, because the band lies inside solid fill there. The
corpus job `sphere-0.2` was re-recorded at 4897.4 mm3 with this cause. What is *not* closed by it:
the sphere's five top layers (z = 24-29, 3.5-4.2 mm3 light each) are the plain top-surface pattern,
and bridge30's skin stays at -10.2 % — the reference's per-cell dilation, below.

**The mechanism, measured 2026-12-09** (kept as the record of how it was found). At z = 19.20 the surface the ring should fill exists in
this engine's own masks and is thrown away one stage later:

| question | answer at k = 95 (z = 19.20) |
| --- | --- |
| `solid_bits` (the plain top/bottom window) | **2 861 cells = 64.4 mm²** |
| `top_skin_bits(k, 5)` | 2 861 cells, the same ring |
| `shell_bits` (the band beyond plain skin) | **0 cells** |
| `band_for` on this body | `recession = 0.311 mm`, `band = 0` |
| `covered_top` handed to the filler | 2 861 cells, `pattern = Monotonic`, `width = 0.40` |
| lines in the file at that z | walls and sparse only |

So the ring is not missing from the mask. It is the *boundary* ring, which lies under the perimeter
shell, and the filler clips every solid line to `inset_solid` (1.14 mm inside the surface) — the two
sets do not intersect, so nothing is laid. `band_for` is what should translate the ring inward, and it
returns zero because `floor(recession / width)` is 0 for every recession below one bead, which is every
layer of a sphere.

**Why no rule was shipped.** The reference's own layer set defeats every recession-based rule that
can be computed from the masks. The recession over the window, in millimetres, is **0.370** at
z = 20.00 (a layer both references fill) and **0.345** at z = 9.80 (a layer neither fills): a 0.025 mm
margin, and `ceil` fills both while `floor` fills neither. The two directions' *asymmetry* does not
separate them either — 9.6 is filled with up 0.352 / down 0.327, 9.8 is empty with 0.345 / 0.329. What
the reference does is a **local** dilation of the top surface by `n * layer_height * slope` measured
per point, and reproducing it means asking, cell by cell, whether it is within that distance of the
top-surface boundary — which is a distance transform over the mask this engine already builds, not a
constant on an area ratio. That is the next attempt, and it is a real one: the masks are right, the
translation is the missing stage.

**Confirmed with `scripts/class-map.py`, 2026-12-09.** The nine layers are a skin class the
references have and this engine does not: at z = 19.20 and z = 20.00 both references print a
**28.3 / 28.1 mm² and 30.5 / 27.5 mm²** skin ring (0.340-0.375 mm wide) and this engine prints
**none**, while the wall class is the same volume in all three (92.8 against 93.3 / 93.1 mm² at
z = 19.20). Our wall *path* on those layers is 10 % longer at a 10 % narrower mean bead
(289.3 mm at 0.321 against 261.2 at 0.357) — the same "bead narrower than nominal" signature the
bridge30 entry above found, which is now the leading candidate for more than one row of the panel.

**Started 2026-12-07.** The residual is now attributed to the layer and its shape is measured; the rule is
bounded to two candidate constructions and neither is a constant.

**Correction, same day.** Every figure below was measured against **PrusaSlicer alone**, because the
Orca column was dead (`docs/ORACLE.md`, the section now titled "The Orca column was dead for a month").
With Orca back the two references disagree by **2.2 %** on this fixture and the sphere is **-0.2 %**
of their mean, not -1.3 %. The class split and the layer attribution here still hold and are worth
less: the skin gap on those six layers is **-5.2 %**, not -9.9 %. And the one bead is not a policy
difference - **Orca lays it too** (5.26-5.41 mm3 against Prusa's 5.45-6.11, both 0.00 at z = 9.8), so
the missing bead and the cutoff question are real. What changes is how much they are worth.

### Where the -1.3 % actually is

`scripts/oracle.py fixtures/sphere.stl --layers`, this machine, r = 15 sphere, 150 layers:

| feature | hfw mm3 | reference mm3 | delta |
| --- | ---: | ---: | ---: |
| wall | 2249.8 | 2277.5 | -1.2 % |
| **skin** | 788.2 | 855.0 | **-7.8 %** |
| sparse | 1884.8 | 1857.8 | +1.5 % |
| total | 4923.2 | 4990.3 | -1.3 % |

Skin is the whole deficit; wall and sparse cancel to within half a millimetre of it. Six layers carry 35
of the 67 mm3: **z = 9.0, 9.2, 9.6 and 19.4, 19.8, 20.0**, each 5.5-6.7 mm3 short, and on every one of them
this engine lays **0.00 mm3 of skin** while the reference lays one ring.

### What the reference's ring is

Read from its own G-code (`;TYPE:Solid infill` segments, distances to the `External perimeter`):

| z | skin inside the wall | sparse fill starts at |
| --- | --- | --- |
| 9.60 | one bead ring, 0.22-1.03 mm, median 0.97 | 1.35 mm |
| 10.40, no skin | - | 0.99 mm |

So the ring sits at the **innermost perimeter's inner edge**, is **one bead wide** and is 5.45 mm3 of
plastic - 27.2 mm2 over an 88.6 mm circumference, not a multiple of beads and not a full skin layer. Over
the whole equator band the reference never lays more than one bead of it.

### Why no constant can decide it

`HFW_BAND_PROBE` reported this engine's own quantity `x = n*lh*slope/w` per body per side (removed after
the measurement; these are the numbers it printed), joined against the reference's decision by nearest z:

| z | x up (n=5) | x down (n=4) | reference skin | this engine |
| --- | ---: | ---: | ---: | ---: |
| 8.90 | 0.990 | 0.894 | 5.77 | 6.79 |
| 9.10 | 0.971 | 0.917 | 5.62 | **0.00** |
| 9.50 | 0.880 | 0.818 | 5.41 | **0.00** |
| 9.70 | 0.863 | 0.823 | 5.45 | **0.00** |
| 9.90 | 0.807 | 0.785 | **0.00** | 0.00 |
| 10.50 | 0.696 | 0.688 | 0.00 | 0.00 |
| 18.90 | 0.760 | 0.485 | **0.00** | 0.00 |
| 19.10 | 0.778 | 0.508 | 5.65 | **0.00** |
| 19.90 | 0.926 | 0.618 | 5.96 | **0.00** |
| 20.10 | 1.011 | 0.666 | 6.35 | 7.03 |

- **On `max(up, down)` there is no threshold at all**: the reference fills at **0.778** (z = 19.1) and
  leaves it empty at **0.807** (z = 9.9). A fill set and an empty set that overlap cannot be separated by
  any constant.
- **On the narrowing side only** (the side whose neighbour is smaller, the side the shell has to be carried
  down from) the two windows are `(0.785, 0.823]` for n = 4 and `(0.760, 0.778]` for n = 5: **disjoint, by
  0.7 %.** That is small enough to be the approximation error of a global `|dA| / perimeter` slope against
  the reference's local construction, and too large to fit with a constant.

Per-layer agreement is otherwise good: median layer -0.02 mm3, 39 of 150 layers within 1 %.

### Built and measured: the construction does not separate them either

`probe_unbacked`, 2026-12-07. The construction the section below asks for was implemented and run as a
measurement, not a rule: per body and per side, the one-bead ring inside the perimeter roots
(`offset(body, -start) & !offset(body, -(start+w))`) that the matched neighbour's own inner boundary
(`offset(neighbour, -start)`) does not cover. Counted in cells against both references' skin, layer by
layer:

| z | unbacked cells, up | down | Orca skin | Prusa skin |
| --- | ---: | ---: | ---: | ---: |
| 9.50 | 0 | 2707 | 5.38 | 5.41 |
| 9.70 | 0 | 2810 | 5.41 | 5.45 |
| 9.90 | 0 | **2624** | **0.00** | **0.00** |
| 10.10 | 0 | **2314** | **0.00** | **0.00** |
| 18.90 | **2656** | 0 | **0.00** | **0.00** |
| 19.10 | 2689 | 0 | 5.62 | 5.65 |

**The ring is unbacked on every layer of the sphere**, filled or not - 2300-3300 cells everywhere,
and as a fraction of the ring it is 75 % on a layer the references leave empty (z = 9.9) against 77 %
on one they fill (z = 19.1). The construction gives no separation at all, let alone a clean one.

That closes the third explanation. A global slope average does not separate them (the fill and empty
sets overlap by 3.6 %), a narrowing-side threshold gets to 0.7 %, and the local geometric comparison
does not separate them. The reference's decision therefore depends on something this engine does not
model - most plausibly the loop positions it snaps to whole beads, which is what moving the cutoff
band from 0.65 to 0.70 would be fitting, not fixing.

**What that means for the shape**: -5.2 % of the skin class on six layers, about 0.5 % of the sphere's
total, against a reference spread of 2.2 % on the same shape. It is inside the band, and it is not the
place to spend further runs.

### What it would take, stated so it is not re-litigated

The reference is not thresholding an average. It compares the **contours after the perimeters**: the
question it answers is whether this layer's innermost perimeter is backed by the same loop one layer up or
down - which is exactly where its ring lands, 0.97 mm into a 1.2 mm wall. That comparison is local, it
honours the mesh's facets, and it produces a band whose width is whatever the gap is, capped at a bead.

**So the next attempt is the construction, not the cutoff**: per body and per side, compare
`inset(body, start)` against `offset(neighbour, -start)` rather than their areas, and mark the shell that is
unbacked. That is a different function and needs its own run; fitting 0.78 where 0.80 would also fit is the
thing this project has twice refused to do.

**Measured with**: `scripts/oracle.py fixtures/sphere.stl --layers --keep`, then the engine's
`HFW_BAND_PROBE` against the kept `prusa.gcode`. Only this entry changed, so the gate is unaffected.

## bridge30: one layer, a bridge, and both references agree this engine lays 36 % less there

**Found 2026-12-07** by putting every scenario mesh under the two-reference oracle for the first time
(`fixtures/bridge30.stl', `overhang`, `overhang_span`, `overhang_tall`, `stress_gear`, `cone`). All eight
pass the 10 % tolerance; this one is the only layer where both references agree *with each other* and
this engine is far from both.

| fixture | hfw | Orca | Prusa | hfw vs mean | reference spread |
| --- | ---: | ---: | ---: | ---: | ---: |
| bridge30 | 2201.0 | 2257.1 | 2391.7 | -5.3 % | 5.6 % |

By class: **skin -13.1 %** (850.7 against 900.8 and 1057.7), wall -0.5 %, sparse -2.7 %. On the 74
largest layers the skin gap is **-17.1 %**.

### The layer

`scripts/oracle.py fixtures/bridge30.stl --layers --keep`, mm3 of plastic, by layer:

| z | hfw | Orca | Prusa | what it is |
| --- | ---: | ---: | ---: | --- |
| 18.9 | 30.51 | 30.47 | 30.72 | walls only, all three agree |
| **19.1** | **69.61** | **97.95** | **100.03** | the deck's first layer, over air |
| 19.3 | 76.76 | 75.65 | 77.16 | above it, all three agree again |
| 19.5 onwards | 76.76 | 75.65 | 77.16 | agree |

Walls on the disputed layer agree to 0.3 % (19.54 against 19.56 and 19.60). The whole gap is skin:
**50.08 mm3 against 78.40 and 80.43**. Every layer above is within 2 %. So it is one layer, and it is
the bridge.

### What this engine actually emits there

`--json --json-paths` on the same run: layer 95 is `internal_bridge` 802.6 mm, and the layer above is
`top_surface` 805.0 mm - **the same length of line over the same footprint**, so the line count is not
the problem. Its own G-code, measured per tag:

| layer | tag | line | filament | effective width at h = 0.2 |
| --- | --- | ---: | ---: | ---: |
| 19.2 | `Internal bridge` | 714.5 mm | - | 0.35 mm |
| 19.4 | `Top surface` | 716.5 mm | - | 0.39 mm |

And the bridge's line spacing, measured from the G-code's own segment geometry: **0.454 mm** against
the configured `width / bridge_density` = 0.4 / 1.05 = **0.381 mm**.

### Found: the bridge bead is a nozzle-height bead, and this engine tags 82 layers where a sphere needs 2

**2026-12-07.** Two measurements settle it.

**1. The references print bridge lines with `;HEIGHT:0.4`**, a nozzle-diameter-tall bead, where this
engine prints `;HEIGHT:0.2`:

| file, bridge layer of bridge30 | `;WIDTH:` | `;HEIGHT:` |
| --- | ---: | ---: |
| hfw | 0.4 | **0.2** |
| Orca | 0.4 | **0.4** |
| Prusa | 0.4008 | **0.4** |

0.4 x 0.4 = 0.16 mm3 per millimetre against this engine's 0.4 x 0.2 = 0.08; measured 0.1256 against
0.0702, i.e. the references fill about 78 % of the thick bead. This engine has the same idea in
`crates/gcode/src/writer.rs:1994` - `bridge_height` returns the nozzle diameter when `thick_bridges`
is on - and its profile has the key off.

**One earlier claim is withdrawn.** This entry said `thick_bridges` was volume-neutral because Prusa's
bridge volume came back at 80.42 mm3 with the setting forced to 0 through `--load`. Forcing it again
and reading the emitted `;HEIGHT:` shows why that proves nothing: the run still printed 133 of its 176
bridge moves at **0.4**, so either the ini did not reach the bridge height or the height is not what
`thick_bridges` controls in this build. The setting cannot be used as an explanation in either
direction, and the references' 0.4-tall bridge bead stands on its own evidence.

**2. The classifier is 41x too wide on a sphere.** Layers carrying a bridge tag, 150-layer sphere:

| | layers | bead height |
| --- | ---: | --- |
| hfw | **82** | 0.2 everywhere |
| Orca | 2 | one at 0.4, one at 0.2 |
| Prusa | 2 | 0.4 |

So this engine marks **82 of 150 layers** of a sphere as a bridge, and the references mark two. The
marker is not cosmetic: it carries `bridge_speed = 40` and `bridge_fan_speed = 100`, so most of a
sphere is printed slowly with the part fan at full - and it is exactly what amplifies `thick_bridges`
into the +12.3 % / +18.2 % / +15.5 % failures measured on the curved shapes when the key was flipped.

On bridge30 the classification agrees (one bridge layer, both sides), so the rule is right about
plates over sparse fill and wrong about a sphere. The difference is the shape of the unsupported
solid: on the cube and the bridge coupon it is a **plate spanning a gap between two anchored sides**;
on the sphere's equator it is a **one-bead ring hugging the wall**, with one anchor and no span.

### Landed: the span requirement, 82 layers to 2

**2026-12-07.** `interior_depth` (a two-pass chamfer over the bridged mask) measures how far the
deepest cell sits inside that mask, and the internal-bridge block now requires **1.5 bead widths** of
it - a region about three beads across, which is the least that can have a gap in it. The threshold
was chosen by sweeping it against the references, not against the panel:

| threshold | sphere layers tagged | bridge30 layers tagged |
| --- | ---: | ---: |
| 0.75 beads (first attempt) | 36 | 5 |
| 1.0 | 22 | 5 |
| **1.5** | **2** | **5** |
| 2.0 | 2 | 5 |
| 3.0 | 2 | 5 |

Two is what Orca and Prusa each produce on that sphere, and bridge30 keeps all five of its spanning
layers, so 1.5 is the smallest value that matches and 3.0 is the largest that still does. The panel is
unchanged by it (the tag carries speed and fan, not volume): cube -1.3 %, sphere -0.2 %, torus +1.8 %
(was +1.5), cone +3.3 %, bridge30 -5.3 %, overhangs -1.3 / -0.7 / -1.6 %, stress_gear -1.0 %.

`a_one_bead_ring_has_no_span_and_a_plate_has_one` pins the arithmetic, and its own comment says
plainly that the behaviour was measured on the fixtures rather than in the test.

### Not landed: the thick bead, which needs the classifier to agree first

With `thick_bridges = 1` and the measured `bridge_flow = 0.785` (the references deposit 0.1256 mm3 per
millimetre of a nozzle-tall bead whose cross-section is 0.16), the panel reads:

| fixture | before | thick bead on |
| --- | ---: | ---: |
| cube | -1.3 % | **-0.2 %** |
| bridge30 | -5.3 % | **-2.2 %** |
| sphere | -0.2 % | +1.0 % |
| torus | +1.5 % | +5.5 % |
| overhang | -1.3 % | +4.3 % |
| overhang_span | -0.7 % | +5.1 % |
| overhang_tall | -1.6 % | +1.4 % |
| stress_gear | -1.0 % | +1.4 % |
| cone | +2.8 % | +3.3 % |

Mean absolute deviation 1.74 % -> 2.71 %, and six of nine shapes outside their own reference spread
instead of one. The reason is visible in the tag counts: on `overhang.stl` this engine still tags **5**
layers as bridges where both references tag **2**, so the thick bead is applied to three layers they
print as ordinary solid. The profile therefore keeps `thick_bridges = 0` and `bridge_flow = 1.0`, with
the measured values and the reason written beside them, and the next step is the classifier on
overhangs - not a constant.

### What closes both, in one change

1. **Require a span.** The bridged mask must be wide enough to be a bridge at all - at least two
   beads across, so something can actually span. A one-bead ring is not a span and the references do
   not treat it as one. `anchored_fraction` already scores one side; this adds the other.
2. **Then turn `thick_bridges` on** in `profiles/voron_klipper.cfg`, which is the references' bead,
   and re-measure: bridge30 should close from -5.3 % to about 0 %, and the curved shapes must stay
   where they are (-0.2 %, +1.5 %, +2.8 %).

### Measured: neither spanning nor flow, and not `thick_bridges`

**2026-12-07, same day.** With the references' layers tracked from their `G1 Z` moves (the earlier reader
tracked comments and collected nothing), per layer and per class, mm3 of plastic:

| z = 19.2 | line | volume | spacing | volume per mm of line |
| --- | ---: | ---: | ---: | ---: |
| hfw, `Internal bridge` | 713.5 mm | 50.07 | 0.381 | 0.0702 |
| Orca, `Internal bridge` | 623.5 mm | 78.34 | 0.443 | 0.1256 |
| Prusa, `Bridge infill` | 637.6 mm | 80.42 | 0.451 | 0.1261 |

**The coverage is the same** - 272 mm2 of bridged area against 277 - and the spacing is the one
configured (`width / bridge_density` = 0.4 / 1.05 = 0.381), so the earlier 0.454 mm reading was an
artefact of the broken reader. The whole difference is *volume per millimetre of line*: the
references deposit **1.79x** what this engine does on the same bead width. On ordinary paths all
three agree exactly (0.0297 mm of filament per millimetre on the walls and infill of the layer
below), so the difference is specific to bridges and not a units or flow-parsing artefact.

**`thick_bridges` is not the cause.** PrusaSlicer states `thick_bridges = 1` in its G-code; forcing it
off with `--load` (an ini with `thick_bridges = 0`, since the CLI takes it as a switch) leaves its
bridge volume at **80.42 mm3, unchanged to the second decimal**. The setting re-shapes the bead; it
does not add plastic. So the references' extra 1.79x comes from something else - their bridge bead is
about 0.63 mm wide at 0.45 spacing, i.e. 1.4x the layer thickness across the bridged area, while this
engine lays 1.05x.

**And this engine's `thick_bridges` does add plastic**, which is why it cannot be held equal: setting
`thick_bridges = 1` in `HELD_EQUAL` closes bridge30 (**+0.1 %**, skin 850.6 -> 933.9) and then breaks
every curved shape: sphere **+12.3 %**, torus **+18.2 %**, cone **+15.5 %**. `is_bridge()` includes
`Feature::InternalBridge`, so thickening reaches every layer this engine classifies as solid over
sparse - which on a sphere is the whole equator. That was reverted; the profile stays at
`thick_bridges = 0` and the panel keeps its numbers.

**The open question is now precise**: what makes a reference's bridge bead 1.4x the layer thickness in
area terms, and why does it reach the deck of bridge30 but not the equator of a sphere?

### Two candidates, and the measurement that separates them

0.381/0.454 = 0.84 of the shortfall is spacing, and the rest (~0.78 of nominal flow) is flow or bead
width. Both would be a defect in the *bridge* path only, and both are testable next run:

1. **spacing** - the configured 0.381 mm is not what the path lays. `ip.bridge.spacing()` is
   `width / density` and `bridge_density` is 1.05, so something between the params and the family
   call is not using it, or the lines are clipped to the anchored mask and the *offsets* shift.
2. **flow** - the bead is 0.35 mm wide where its own top surface is 0.39, on the same `;WIDTH:0.4`,
   so the flow for `Kind::Bridge` is below 1.0 where `bridge_flow = 1.0` asks for 1.0.

The references' own bridge spacing could not be measured yet: their layers come from `G1 Z` moves and
the layer-by-layer reader used here tracked comments, so their bridge segments were not collected.
**That is the first thing the next run does** - `oracle.extrusions()` already tracks the Z moves, so
the fix is to reuse it, and then the two candidate causes are separable on the same layer.

Gate: now covers all eleven fixtures (this entry's finding came from that change).

## The sparse inset alone is not the fix: measured, and what it costs (2026-12-09)

**The claim it tests.** `corpus/jobs.toml` records that on the sphere this engine's sparse bead is 12 % wide
(0.0802 mm² per mm of path against the references' 0.0714) and its sparse path is 9 % short (418 mm² of each
layer against 457 and 462), and that the inset is the first of the two to fix.

**The experiment.** `InfillParams::inner_offset` was changed from `thick_radius + width/2 - overlap` to
`thick_radius - overlap` — the fill's centreline, rather than its edge, meets the perimeter shell. Panel,
same command as `STATUS.md`:

| model | sparse before | sparse after | total before | total after |
|---|---:|---:|---:|---:|
| cube | −1.8 % | **+3.2 %** | −1.0 % | **+0.7 % (above both references)** |
| sphere | +0.6 % | +0.9 % | −2.3 % | −2.2 % |
| torus | +1.6 % | **+3.3 %** | −1.1 % | −0.4 % |
| 3DBenchy | −8.3 % | −7.3 % | −0.2 % | +0.7 % |

**Why it is not the fix.** Widening the path while the bead stays 0.4 mm wide adds plastic everywhere; the
note already said changing the bead alone would read −9.2 %, and this is the other end of the same pair. The
references get 9 % more path *and* the same area because their sparse bead is narrower (0.357 mm), their
lines are closer together, and their *bead rectangle* is clipped at the infill boundary rather than their
centreline. The Benchy barely moves (1 point), so its −8.3 % is a region shortfall, not a boundary inset.

**What is left to do, in order.** (1) Clip the sparse bead's *area* at the infill boundary instead of its
centreline, which is what gains the half bead without over-extruding; (2) measure the Benchy's per-layer
sparse coverage against both references before touching its region. Reverted; the tree is byte-identical to
`6c4205a`.

---

## bridge30's −5.7 % is how much of the part is printed solid, not how much plastic it needs (2026-12-09)

**The claim to test.** bridge30 is the only large row left in the panel against OrcaSlicer: total
−5.7 %, and the whole of it in the skin class (this engine 814.8 mm³, OrcaSlicer 946.9, PrusaSlicer
1057.4).

**At 100 % density the engine is right, and better than the reference.** `scripts/oracle.py
fixtures/bridge30.stl --density 1.0 --truth`:

| | deposited | model | vs model |
| --- | ---: | ---: | ---: |
| this engine | 2 816.3 | 2 800.0 | **+0.58 %** |
| OrcaSlicer | 2 733.4 | 2 800.0 | −2.39 % |
| PrusaSlicer | 2 887.4 | 2 800.0 | +3.12 % |

Asked to fill the part, this engine deposits the part: within 0.6 % of its own volume, and closer
than either reference. So the −5.7 % at 15 % density is **not missing plastic from the geometry**.

**What it is.** At 15 % density the only plastic is walls, the solid surfaces and the sparse fill, and
which cells are "solid" is a classifier decision. There the engine marks *less* of the deck and the
bridge underside as solid than OrcaSlicer does (814.8 against 946.9 mm³), while at 100 % density it
marks *more* than OrcaSlicer (+5.6 % of that class) — the two directions cannot both be a region
error, so the difference is the solid-region policy, not the geometry. The candidate is the same one
the sphere's nine layers expose: the reference's `ensure_vertical_shell_thickness` band, which adds a
ring inside the boundary scaled by the local slope, and which this engine's `band_for` drops whenever
the recession over the window is under one bead — every interesting case on a curved or steep part.

**Why it is not being chased further.** Reproducing that band means reproducing the reference's
per-cell slope dilation, and the two references disagree with each other by 14 % on this class for
this model (946.9 against 1057.4). Matching OrcaSlicer's solid-region policy here would move the
engine *away* from the model it already matches at +0.58 %. The number is explained; closing it is a
policy decision, not a defect fix.

## The wall bead's rounded corners are what keeps the deposit true (measured, kept)

**The question.** This engine deposits `w h - h^2 (1 - pi/4)` of a rectangle for a wall bead — 89.3 %
of the box at 0.4 x 0.2 — while both references deposit the whole box. Read alone that looks like a
10.7 % under-extrusion on every wall, and with the deposit now measurable against the model's own
volume it was the obvious last suspect for the 0.2-0.7 % that separates this engine from the truth.

**The experiment.** `section_area` in the writer was changed to deposit the rectangle for walls too,
and the truth test re-run at 100 % density (`scripts/oracle.py --density 1.0 --truth`):

| model | rounded (shipped) | rectangle | OrcaSlicer | PrusaSlicer |
| --- | ---: | ---: | ---: | ---: |
| cube | **−0.71 %** | +1.71 % | −0.39 % | +0.85 % |
| torus | **−0.42 %** | +3.69 % | −0.47 % | +2.30 % |

The rectangle takes the engine from below the model to *above both references*: +1.2 % over OrcaSlicer
on the cube and +3.2 % on the torus. Reverted.

**Why, and what it means.** The corner term is compensating the wall *paths*, not the widths: this
engine's loops run about 10 % longer than the perimeter of the shape implies, so a bead that deposits
the whole box along them over-fills by exactly that. The two are a matched pair — a rounded bead on a
longer path deposits the same plastic as a rectangular bead on the nominal one — and the truth test is
what proves the pair is currently right: 0.2-0.7 % under the model, against the references' own
−0.4 % to +2.3 %. It is a fragile-looking balance that measurement, not argument, says to keep.

**What it does not explain.** The remaining 0.3 % between this engine (cube −0.71 %) and OrcaSlicer
(−0.39 %) is not this lever and not the skin overlap it replaced; both were spent. If it is to be
chased, the next instrument is the per-class truth: walls, skin and sparse measured against their own
share of the model's volume, which needs a fixture whose classes can be computed analytically.

## A solid surface reaches into the shell by its own overlap (fixed 2026-12-09)

**What was wrong.** The solid fill used the *sparse* fill's wall overlap — 15 % of the bead width,
0.06 mm — so its edge stopped 1.14 mm inside the surface. The reference dialect states the two
separately and the solid one is 25 % (`top_bottom_infill_wall_overlap`, 0.10 mm), which is 1.10 mm.
They do different jobs: sparse fill only has to tie into the shell, while a solid surface has to meet
it with no seam. 0.055 mm on every side does not sound like much; on a 20 mm cube's 100 layers it is
most of a percent of the whole part.

**How it was found.** Not by comparing slicers — by comparing them with **the model**. A closed,
consistently wound mesh encloses a known volume: the divergence theorem on its triangles gives it
exactly, and no slicer's opinion is involved. At 100 % density a solid part's deposited plastic should
be that number. `scripts/oracle.py --density 1.0 --truth` prints it for every file in the panel.

| model | model volume | before | after | OrcaSlicer |
| --- | ---: | ---: | ---: | ---: |
| cube 20 mm | 8 000.0 | −1.38 % | **−0.71 %** | −0.39 % |
| sphere Ø30 | 14 123.0 | −1.17 % | **−0.61 %** | −0.29 % |
| torus | 3 777.6 | −1.69 % | **−0.42 %** | −0.47 % |
| cone | 7 065.7 | −1.41 % | **−0.69 %** | −0.51 % |
| stress_gear | 7 623.5 | −1.10 % | **−0.15 %** | −0.23 % |

So the engine was 1.1-1.7 % under the model everywhere, and the whole of that was this one overlap.
It is now within 0.71 % of the model on all five, and closer than OrcaSlicer on two of them.

**Why truth and not Orca.** OrcaSlicer and PrusaSlicer disagree with each other by 1-8 % in total and
up to 20 % by class on these models, so "within X % of a reference" measures agreement with one
implementation, not correctness. The model's own volume is the only number here that cannot move when
a slicer is updated or when the judge is changed, and it is the number a print actually cares about.

**What moved with it, re-recorded: the gate's own pins.** `solid_infill_reproduces_the_published_
volume_ratios` cube 0.9826 -> 0.9929, sphere 0.9862 -> 0.9947, torus 0.9770 -> 0.9958 — all towards
1.0, and they now bracket OrcaSlicer's 0.996 instead of sitting under it; the cube's filament total
1150.3 -> 1153.1 mm; the file's own coverage of the cube 0.9908 -> 1.0021.

**One documented divergence.** `overhang_tall` now fails against OrcaSlicer alone (−12.0 %), and the
cause is the references: their support volumes differ by 9.5 % (Orca 3700 mm³, Prusa 2813), more than
the tolerance itself, and this engine carries 2747 (−2.8 % from Prusa, −25.8 % from Orca). It is
listed in the oracle's `EXPECTED` table with that reason so it is visible in every run rather than
hidden by a mean.

---

## A skin line loses a cell to the mask at every boundary, and the slack trades models (2026-12-09)

**The mechanism, from the engine's own plan** (`infill_layer` printed directly, no G-code parsing —
the parser had contradicted itself twice on this fixture). At z = 10.0 on `fixtures/bridge30.stl` the
plan lays 28 skin paths, 46.9 mm, every width 0.400, 3.75 mm³ — exactly `length x width x height`,
so the fill is *not* depositing less than it plans. OrcaSlicer lays 6.34 mm³ on the same layer, and the
difference is the *region*: our skin strip inside each foot is **1.30 mm wide where the inset polygon is
1.72 mm**.

Why: `SkinGrid::packed` marks the cells whose **centres** fall inside a region, and `is_set` tests a
point at its nearest centre, so a line that ends exactly on the region's own boundary is a full cell
outside the last marked centre. One cell is 0.15 mm, and it is lost at every skin boundary.

**The fix that works and the models it costs.** `is_set_near` — the same test, accepting any of the
eight neighbouring cells — recovers that cell. Measured against OrcaSlicer, per model, deviation before
-> after:

| model | total before | total after | skin before | skin after |
| --- | ---: | ---: | ---: | ---: |
| bridge30 | −5.9 % | **−3.2 %** | −14.3 % | **−8.0 %** |
| sphere | −1.2 % | **−0.8 %** | −4.2 % | **−4.2 %** |
| torus | +0.8 % | +2.3 % | −6.7 % | +5.5 % |
| 3DBenchy | +3.0 % | +4.7 % | +18 % | +26 % |
| cube | −0.5 % | −0.5 % | −0.5 % | −0.5 % |

It buys the two models whose skin is a *narrow strip* and costs the two whose skin is a *wide area*, so
the sum of the six deviations is unchanged and the worst row only moves 5.9 -> 4.7. Reverted: it is a
redistribution, not an improvement.

**What that says to do instead.** The slack is only right where the mask boundary *is* the width
constraint — a skin strip narrower than a few beads, as on the feet of this fixture and the sphere's
bands — and wrong on a wide skin, where it inflates a class that is already over OrcaSlicer (the
Benchy's skin is +18 % before the change). The next attempt needs a local measure of "narrow" at the
point, which is the distance to the boundary *on the far side*, not the nearest one.

---

## bridge30's solid fill arrives as slivers: 2.0 mm3 light on fifty layers (2026-12-09)

**The row.** `fixtures/bridge30.stl`: wall -1.0 %, skin **-19.2 %**, sparse +2.4 %, total -8.6 %
(below both references). 192 of the 201 mm3 total gap is skin, and no other class offsets it (unlike
the taper, above).

**Where, measured per layer.** `scripts/class-map.py` (new, `docs/ORACLE.md`) reads every file with
one reader, and its class totals agree with `scripts/oracle.py` to 0.2 mm3 on all three files
(1185.9 / 810.0 / 127.3 here against 1186.1 / 810.1 / 127.3), so the per-layer table can be trusted:

| layer(s) | skin here | reference mean | delta |
| --- | ---: | ---: | ---: |
| z = 16.4, 16.6 (deck underside) | 46.3 | 53.7 | -7.4 each |
| z = 19.0 | 0.0 | 6.0 | -6.0, and no top surface at all |
| z = 0.2, 14.0-16.0 (fifty layers) | 3.8 | 5.8 | **-2.0 each** |

The bulk is the last row: sixty per cent of the deficit is fifty layers that are each 2.0 mm3 light,
which is 10 mm2 of bead, and the *path* on those layers is the same in both files (84.3 mm here
against 81.7 at z = 10.0). The difference is the **width**, and it is not a nominal-width difference:

| file, z = 10.0 | `Internal solid infill` |
| --- | --- |
| this engine | 19.0 mm2 / 84.3 mm / **0.225 mm mean** |
| PrusaSlicer | 31.7 mm2 / 81.7 mm / **0.388 mm mean** |
| OrcaSlicer | (0.403 mm on the same layers) |

Same path, 40 % less plastic: our beads on those layers are narrower than theirs. How narrow cannot
be read move by move from this engine's file, because **the writer emits `;WIDTH:` once in the whole
file** where both references emit it per path — so the widths above are inferred from E, and a move a
few hundredths of a millimetre long has its E rounded hard enough to read as a 0.005 mm bead. That is
the instrument gap to close first: `;WIDTH:` per path in the writer, after which the fragment question
can be answered from the file instead of from arithmetic.

**A lever that improves the numbers and is still wrong.** Moving `skin_offset` half a bead out
(`thick_radius - 0.5 w - overlap`, 1.14 -> 0.94 mm) gives bridge30 skin -19.2 -> -14.3 % and total
-8.6 -> -6.5 %, sphere skin -13.4 -> -10.3 %, torus -1.1 -> +1.8 %, and the Benchy's skin +7.1 ->
+15.3 % with its total +2.3 %. It also lays the fill's first bead 0.26 mm over the innermost
perimeter, a quarter of that bead printed twice, which is not what the references do (their
`top_bottom_infill_wall_overlap` is 25 % of a bead, 0.1 mm, and is worth 1.5 % of the gap). Reverted.

**What to fix.** One thing, and it is now localised: a solid fill line on a strip thinner than two
beads must come out as a full bead of the strip's width, not as a run of sub-width fragments. The
fragment sizes say the line is being clipped by the cell mask at every step (`family` emits `cx.width`
for every line, so the narrow widths are coming from the mask-and-clip path, not from the spacing).
The three layers at 16.4-16.6 and 19.0 are separate, smaller questions and are named above.

---

## The gap-fill lap is smaller than this file said, and the deficit is detection (2026-12-09)

**The claim being tested.** B-7 said the references' gap beads are 0.49 mm (OrcaSlicer) and 0.57 mm
(PrusaSlicer) against this engine's 0.41 "at the same median bead length — i.e. they overlap onto both
neighbours", and that a blanket lap would be "over-extrude by 15 % on purpose".

**A bar with one known strip settles the width.** A 40 × 1.06 × 4 mm box, three perimeters, sliced by
`scripts/oracle.py /tmp/bar106.stl --keep`. Its middle strip is 0.26 mm wide, and all three files tag it:

| file | class | bead width | thin class | total |
| --- | --- | ---: | ---: | ---: |
| OrcaSlicer | `Gap infill` | 0.30292 | 47.5 | 162.5 |
| PrusaSlicer | `Gap fill` | 0.345842 | 40.8 | 155.7 |
| this engine, exact (shipped) | `middle` | 0.26 | **40.2** | **155.2** |

So on a free-standing strip the references lap 0.04 and 0.09 mm *total*, this engine laps nothing, and
this is the one row where the file's own "match their lap" reading cannot hold: exact beats both
references here (−8.9 % thin, −2.4 % total, below both). B-7's 0.49/0.57 figures are what the references
do inside *enclosed* gaps on a real part, where the strip sits between two wall stacks rather than
between the two surfaces of a 1.06 mm bar.

**The lap that reading implies was implemented and measured, and it is too big.** `side_ray` already
gives the walk the strip's width; the experiment added 0.08 mm a side at emission, but only for a strand
whose two edges both have part material beyond them (`RegionIndex::contains` of the layer's own region,
probed half a bead out, then two beads out). Half-bead guard:

| file | thin | total |
| --- | ---: | ---: |
| this engine, exact | 40.2 | 155.2 |
| this engine, lap 0.16 mm | 65.0 | **180.0 (+13 % over both)** |
| OrcaSlicer | 47.5 | 162.5 |
| PrusaSlicer | 40.8 | 155.7 |

`every_bar_is_covered_by_its_own_beads` refuses it too: a 1.06 mm bar reads 1.144 of its own area, and a
1.86 mm bar 1.079 with the probe at two beads. Reverted; the two guards and this table are the evidence
for the next attempt, which is 0.02-0.045 mm a side if the enclosed case ever needs it.

**What the detection experiment found, run the same day (below).** The taper's −69 % is a class *label*,
not a material deficit: taking wall and thin together, this engine lays 537.7 mm³ where OrcaSlicer lays
543.0 and PrusaSlicer 568.3, which is −1.0 % and −5.4 % — inside the references' own 7.3 % spread, and the
same material is filed under `wall` here. The Benchy says the same thing from the other side: its thin is
−11 % while its skin is **+7.1 %**, at a total of −0.3 %. What is left is the sub-0.1 mm beads (134 against
322 and 1 135), and that is a floor question, not a width or a detection one.

---

## The taper's thin class is a label, and two fixes for it measured nothing (2026-12-09)

**The question.** `fixtures/taper_wall.stl` is a 30 mm wedge 0.24 mm wide at one end and 3.0 mm at the
other, 12 mm tall, three perimeters: 60 identical layers. Its thin class is 19.0 mm³ here against 59.3
(OrcaSlicer) and 65.2 (PrusaSlicer), the largest class gap in the panel.

**What the geometry says.** Taking the layer apart with a test that prints every line
(`cargo test --release -p hfw-walls --test field_beads print_the_wedge -- --ignored --nocapture`, a
temporary test, not kept) shows three loops — 46.5 mm at 0.413 mm, 28.0 at 0.354, 19.9 at 0.427 — plus gap
strands at the wall's middle. The wedge's own cross-section is 48.5 mm²; this engine's layer is 44.8 mm²
(8.96 mm³ of plastic), OrcaSlicer's is 45.2 and PrusaSlicer's 47.1 (per-layer volumes from
`scripts/oracle.py fixtures/taper_wall.stl --layers`).

**Why the class differs.** The references file the *narrow end of the wedge* under gap fill (`Gap fill`,
`Gap infill`) and this engine files it under `Side(0)`, because a sub-bead width is a loop the ladder
shrinks rather than a strand the gap pass lays. Measured both ways round:

| class | this engine | OrcaSlicer | PrusaSlicer |
| --- | ---: | ---: | ---: |
| wall | 518.7 (+5.1 %) | 483.7 | 503.1 |
| thin | 19.0 (−69.5 %) | 59.3 | 65.2 |
| **wall + thin** | **537.7** | **543.0** | **568.3** |
| total | 538.4 (−4.6 %) | 543.1 | 585.8 |

So 40 of the 40.3 mm³ "missing" from thin is printed as wall, and the material is −1.0 % against Orca and
−5.4 % against Prusa — inside their 7.3 % spread. PrusaSlicer's own skin column (17.5 against 0.2 and 0.7)
is a third label in the same place.

**Two candidate fixes, both measured, both reverted.**

1. *The claim tolerance in the gap walk.* A sample is claimed by cell, and the claim was held for
   `1.5 * step` of arc while samples step into a 0.3 mm cell three times, so every third sample of a
   straight walk was unclaimed and long strands were cut into two-sample pieces. Widening the tolerance to
   `cell + 1.5 * step` changed **nothing at all**: the wedge's runs and strands came back byte-identical
   (the fragments were not caused by the tolerance).
2. *The band's width in the ladder's bookkeeping.* `without_the_band` subtracted each loop's bead using
   `line.width[0]` — the **first vertex's** width, which on a merged loop is a seam point measuring
   widest. Using the median cleans the leftover region from three nested slivers (25.5, 24.2, 10.1 mm² of
   boolean artifact) to three honest strips (0.64, 0.64, 1.16 mm²), but the strands it then lays are
   1.16 mm² against 1.42, and **every fixture in the panel is unchanged to the tenth of a mm³**. Reverted
   as no evidence of an improvement; the finding is recorded here for the next attempt.

**What is actually left.** The sub-0.1 mm beads: 134 on the Benchy against PrusaSlicer's 322 and
OrcaSlicer's 1 135 (`docs/BUGS.md`, B-6). That is a question about the narrowest strand worth laying, and
it is one number in one place (`narrowest` in `poly::gap_fill`), so it can be answered by sweeping it —
with the bar contract in `field_beads` as the brake.

---

## The internal-bridge label is a policy difference, not a defect, and nothing separates the layers

**Measured and closed 2026-12-07.** The last behavioural difference the Benchy showed: this engine
classifies **8 175 mm** of path as `internal bridge` where OrcaSlicer classifies 2 510 mm, and the
material is the same - the two classes' paths add up to 23 507 against Orca's 24 763 (-5 %). The
label carries `bridge_speed = 40` and `bridge_fan_speed = 100`, so 5 664 mm of it prints slowly with
the part fan at full where the reference prints it at solid speed: **142 s on a job this engine
finishes in 49.9 min against the reference's 107**.

Seventeen layers bridge here and not in OrcaSlicer at all (6 490 mm), and on those Orca prints
`internal solid infill` instead. Two candidate discriminators were measured against all 24 bridging
layers, from a probe of the bridged mask itself:

| | layers | bridged/solid area | interior depth (mm) |
| --- | ---: | --- | --- |
| both references bridge | 6 | 0.29 - 0.48 | 1.12 - 1.70 |
| this engine only | 18 | 0.21 - 0.93 | 0.52 - 7.80 |

**They overlap completely.** The fraction of the solid region that rests on sparse fill does not
separate them, and neither does how deep that region is, so a rule fitted to these numbers would be
a constant invented to match one model - the same mistake the sphere's cutoff and the bridge's
spacing already cost this project. The layers where both bridge are also not the ones where either
bridges most: Orca takes 105 mm of the region there where this engine takes 181-262.

**So this stays as it is.** The difference is real, it is bounded (142 s, full fan over 5.7 m), and
it is the same rule applied more widely rather than a wrong one - both references do apply bridge
fan to their own internal bridges. Recording it here closes it: there is no measurement left that
would tell a fix from a guess.

## The Benchy's gap fill is not a defect, and the claim that said it was is refuted

**Investigated and closed 2026-12-07, before any code was written against it.** The application's
`docs/STATE.md` carried *"gap fill is 3.8 % of the Benchy's material where the reference prints
walls"* as one of the six things that had to empty. Measured three ways on the Benchy, this engine
against both references, it is not true:

| whole model, mm of path | hfw | Orca | Prusa |
| --- | ---: | ---: | ---: | ---: |
| outer wall | 32 182 | 32 593 | 32 386 |
| inner wall | 46 635 | 45 076 | 52 879 |
| **gap infill** | **6 213** | **6 158** | 0 (classed as perimeter) |
| internal solid infill | 15 332 | 22 253 | 27 720 |
| top surface | **11 977** | **3 661** | 3 799 |
| internal bridge | **8 175** | **2 511** | 4 019 |

Gap fill matches the reference to **+0.9 %**, and as a share of the model's plastic this engine's is
*lower* than OrcaSlicer's (5.0 % against 5.7 %), so the claim was not merely unsupported - it had the
sign backwards. The outer wall matches to 1.3 %.

**What the panel does show, and what it means.** The skin classes are labelled differently: this
engine calls 11 977 mm of path "top surface" where OrcaSlicer calls 3 661, and 8 175 mm of "internal
bridge" where Orca reports 2 511. The *totals* of skin-classed path are 35 484 (hfw), 28 425 (Orca) and
35 538 (Prusa): this engine is within 0.2 % of PrusaSlicer and 25 % above OrcaSlicer, i.e. the two
references disagree with each other by more than either differs from this engine. A class name is a
policy; the plastic is the same to -2.0 %.

**A method note that cost an hour of this investigation.** Per-layer positional comparison between two
slicers needs their coordinates aligned, and these two do not agree on placement *or* shape - centring
each layer's outer-wall bounding box still left a median 5 mm gap, which read as "98 % of the outline
is missing" until it was recognised as an alignment artefact. Anything positional has to be diffed
through `libslic3r`'s own API on identical placements (the *gated corpus* row in
`docs/PARITY-BACKLOG.md`), not by matching exported G-code point for point.

## The gate's anchor check could never fail, and it took a `math` error to notice

**Found 2026-12-07** while adding the plate and support scenarios to the gate, by reading a line of its
output that had been there for as long as the check:

```
math: Error: Logical operations are not supported, use `test` instead
'269.6 > 5.0'
```

`if test (math "$gap > 5.0") -ne 1` - `math` does not compare in fish, so the substitution yields
nothing, `test` then fails with *Missing argument at index 3*, and the `fail` it guards never runs.
**The assertion that anchoring changes a cube's deposited volume by more than 5 mm3 has been green
without ever testing anything.** Subtracting and letting `test` compare (`set anchor_excess (math
"$gap - 5.0")`) makes it live, and it passes on the real figure - 269.6 mm3 - so no behaviour was
hiding behind it. The error text is gone from the gate's output; a gate that prints an error while
reporting success is not a gate.

The same hour, two traps in the same file, both kept in mind for the next edit:

- **`set -l` is scoped to its block in fish.** `set -l one (...)` inside an `if` is gone after `end`,
  so a scan of the oracle's output printed nothing and exited 1 while the slicing it captured had
  worked. The scenario loop now uses script-scoped names and a `switch`.
- **A gate section can pass by never running.** Both of the new scenarios first went into the file
  and printed nothing at all, and the gate still ended with *ALL HFW ENGINE CHECKS PASSED* - which
  is why they were read line by line rather than trusted to the exit code.

## The seam metric measured island order, not the seam

**Found 2026-12-14**, when DECISION-42 was reverted after a print that made the seam worse
while `scripts/oracle.py --seams` said nothing had happened.

`seam_stats` takes the **first** outer-wall point of each layer and reports the distance it
moves from one layer to the next. On a layer that carries several outer loops — the Benchy
has 1 to 10 depending on the height — that point belongs to whichever island is emitted
first, so the number tracks the island ordering, not where any loop's seam sits. It read a
7.71 mm median jump for this engine against 0.15 mm for OrcaSlicer while every loop's seam
was in fact stable: matching each layer's **largest** outer loop to the next (the hull) gives
a **0.125 mm median** here against 0.279 mm for OrcaSlicer. The engine's outer loops alternate
which one is written first; the reference keeps one order. That is a routing question, not a
seam defect, and the metric was wrong to imply one — do not read the `--seams` number as
seam wander until `seam_stats` matches loops between layers.

## Three untested changes in one printed Benchy

**Found 2026-12-14.** `~/print-test/benchy-width2.gcode` bundled the dry profile
(retract 0.5 -> 0.8, min travel 1.5 -> 0.6, 2 mm wipe with `retract_before_wipe` 100:
1 630 -> 2 152 retractions, 0 -> 2 024 wipes across several feature types), the solid-skin pitch
change (DECISION-41) and the seam pin (DECISION-42). The print came back worse than
`benchy-width.gcode` in every respect: rough deck, visible seam, +Y side very bad. The
revert plus `pla215.cfg` reproduces `benchy-width.gcode` byte-identical
(`diff` 0 lines), so the bundle is separable without a print. DECISION-41 is kept, the
seam pin is withdrawn, and the profile stays on `pla215.cfg`. One change per print, and
the profile is not a free variable during a code test.


## The Benchy's thin class moved -24 % to -48.6 % in the width model, and no plastic went missing

**Found 2026-12-14** when the Benchy thin row read 290.6 mm3 against OrcaSlicer's 565.0
(-48.6 %) and the 2026-12-09 record said 429.6/502.6. Bisected on the Benchy with
`scripts/oracle.py ~/downloads/3DBenchy.stl --profile ~/print-test/pla215.cfg`:

| commit | wall | skin | sparse | thin | total |
| --- | ---: | ---: | ---: | ---: | ---: |
| b0c0fd2 (master before the width branch) | 5708.5 | 3005.4 | 1098.3 | **429.6** | 10241.7 (+3.3 %) |
| 47bd02a (Split a 1 mm straight wall into 0.5 + 0.5 mm) | 6085.1 | 3114.4 | 1119.7 | **290.6** | 10609.8 (+7.0 %) |
| d12925f (HEAD after f45b275 and DECISION-41) | 6085.1 | 3054.3 | 1110.3 | **290.6** | 10540.3 (+6.3 %) |

The one commit is 47bd02a: wall +376.6, skin +109.0, sparse +21.4, thin -139.0, total
+368.1. Narrow features the reference fills with gap-fill strands are laid as wall beads
by the width model, so the plastic is filed under `wall`, not lost - and the commit
over-deposited by 7.0 % until f45b275 zeroed the solid-skin overlap and brought it to
+6.0 %. Do not quote the thin row alone as a defect; the class is a label, and since the
width model it no longer means the same thing as it did on 2026-12-09.

**Instrument trap.** Bisecting in `git worktree` with one shared `CARGO_TARGET_DIR`
and copying `release/hfw-cli` out of it after building a *later* commit measures the later
commit twice. The first pass of this bisect said 99836c6 was already 290.6 for that reason;
rebuilt one commit at a time it is 429.6. Copy the binary immediately after each build.

