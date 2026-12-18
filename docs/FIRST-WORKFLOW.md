# First workflow: inspect a PLA cube offline

**Candidate for testing, not a supported release or a print queue.** Start
with a known model and the supplied profile. The question is whether the
slicer describes, previews and exports the same job. A successful cube
export does not establish fit, surface quality or machine compatibility.

## What stays fixed

- **Printer and material:** Voron 2.4 350, Klipper, one 0.4 mm nozzle,
  1.75 mm PLA. Use [the bundled profile](../profiles/voron_klipper.cfg)
  unchanged. No imported presets or machine-specific files.
- **Process:** 0.20 mm first and subsequent layers, 0.4 mm nominal line
  width, two walls, rectilinear infill at density 0.15, four bottom and
  five top layers. Skirt on, supports and brim off. Print by layer.
- **Input:** one [cube STL](../fixtures/cube.stl) in millimetres, original
  scale and orientation, centred on an empty bed. No object overrides,
  modifiers, paint, extra plates or custom commands. Export plain G-code.
  Only a fresh native project made from this setup is in the reopen test.
  A third-party 3MF or an old job is not a substitute.

Read the profile with `grep -vE '^(#|$)' profiles/voron_klipper.cfg`.
It calls `PRINT_START` and `PRINT_END` and uses Klipper pressure advance,
velocity limits and print stats. These are assumptions, not checks of
any printer. The profile is not a calibration for someone else's machine.

## Reproduce the CLI control

From the HFW root in Fish, with Rust, Cargo and standard comparison tools.
Use a new output directory for each build. Stop on a failed command.

```fish
cargo build --release --locked -p hfw-cli
set bin target/release/hfw-cli
set profile profiles/voron_klipper.cfg
set model fixtures/cube.stl
set run target/first-workflow
mkdir $run; or return
git rev-parse HEAD
git status --short
sha256sum $bin $model $profile

HFW_THREADS=1 $bin $model --profile $profile --json --gcode $run/cube.gcode > $run/cube.json
HFW_THREADS=4 $bin $model --profile $profile --gcode $run/repeat.gcode
cmp $run/cube.gcode $run/repeat.gcode
$bin --check-gcode $run/cube.gcode --profile $profile

HFW_THREADS=1 $bin $model --profile $profile --out-dir $run/layers --json \
    --gcode $run/with-layers.gcode > $run/with-layers.json
cmp $run/cube.gcode $run/with-layers.gcode
sha256sum $run/cube.gcode
```

**Observed on the R8 working tree** (base `a8d314b`, not that commit
alone): both comparisons matched. The standalone check reported
`verify RESULT PASS`, 100 layers, Z 0.20 to 20.00 mm and 1158.4 mm of
filament. X and Y each spanned 160.40 to 189.60 mm **including the
skirt**, not the cube's outside dimension. It also reported 100 travels
crossing a printed perimeter. Keep that observation for preview review;
it does not establish scarring. Output SHA-256 from the commands above:
`30c3f649b451c33cd07aa7a85ccde4c1fcabead86a0f60798a60b6dbb3d21a36`.
This identifies the example, not a permanent requirement across builds.

**R9 recheck:** the [corrected reports](BUGS.md#r9--cli-job-reports)
agree with the layer records and the export kept the same hash. Run
`python3 scripts/check-job-report.py $bin` to compare totals and extrusion
heights. The same check covers [CLI height overrides](BUGS.md#r10--exported-layer-heights)
separately. Keep this control on the supplied profile for comparison.

## Headless comparison

**Passed on local working trees, not on the desktop pin.** The comparison
used HFW based on `a8d314b` through DECISION-58 and NextLayer-rust based
on `4a760c3` with D229. Both included uncommitted work. The app manifest
still named `a8d314b` at the time. The comparison builds a temporary adapter
against the local engine; it neither changes the pin nor runs the window.

From NextLayer-rust with the checkouts side by side, the comparison command
for the bundled fixtures is:

```fish
CARGO_NET_OFFLINE=true HFW_THREADS=4 python3 tools/compare-hfw ../HFW
```

For the extended run, append trusted STL paths as positional arguments:

```fish
CARGO_NET_OFFLINE=true HFW_THREADS=4 python3 tools/compare-hfw ../HFW \
    "$stand" "$holder" "$psu" "$benchy"
```

The extended run covered six bundled fixtures plus a laptop stand, foldable
holder, PSU support and Benchy. All 50 exports verified. In each case:

- Adapter export, export after native save/reopen and CLI replay of the
  **same inner plate** were byte-identical. The adapter also compared
  the preview data and warnings on reopen. It reapplied the profile.
- Loose STL exports matched across one and four threads. They differed
  from saved-plate output on the stand, holder and Benchy. The CLI arranges
  and recentres loose inputs; the plate retains the document placement.
  Compare like placements before attributing a change to the adapter.

The extra models are local evidence, not prerequisites for the fixture run.
Keep the tool's input hashes, source status, output directory and check
reports. Base revisions alone cannot reconstruct the local changes.
For a clean replay of the six bundled fixtures, use the [integration
baseline](INTEGRATION-BASELINE.md). It checks both source sets before
building and compares against the original G-code, not just the other
exports from the same run.

## Desktop acceptance still open

The adapter comparison does not test preset restoration or rendered pixels.
Use a desktop build linked to the identified engine. If the desktop cannot
reproduce the supplied profile, stop rather than selecting a similar preset.

1. Import the STL as above. Compare the resolved printer, material,
   process and placement, not just their display names. Inspect the skirt,
   bottom fill, sparse middle, wall contact and closed top in preview.
2. Save a fresh native 3MF, reopen it with the same profile and confirm
   the same object, pose, settings and warnings. Export before and after
   reopening. The native document is a container. For this fresh,
   single-plate save, extract the inner project, then replay it without
   `--place` so the writer retains the document placement:

   ```fish
   unzip -p $run/cube.3mf plate-1.3mf > $run/plate.3mf; or return
   $bin --plate $run/plate.3mf --profile $profile --gcode $run/plate.gcode
   ```

   Compare that replay with the app export. A loose STL is a separate
   control: the CLI arranges it and recentres the output.
3. Run `$bin --check-gcode FILE --profile $profile` for each export.
   Compare the preview with the emitted layers, placement, travel,
   extrusion, speeds, fan changes and start/end commands. Explain any
   file differences. Missing paths, unexplained settings or move changes,
   skipped layers or a failed check block the workflow.

Keep build IDs, input hashes, warnings and the first differing layer or
command. [Report safely](START-HERE.md#who-does-what). Only after this
comparison should a separately approved [physical test](PRINT-TESTS.md)
assess fit and wall-to-top contact. [Public testing](ROADMAP.md#first-public-testing-milestone)
has additional requirements.
