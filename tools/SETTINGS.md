# Reproducing the cross-slicer settings inventory

Start with the [summary](../docs/SETTINGS-INVENTORY.md) or open
[settings-inventory.tsv](../docs/settings-inventory.tsv) as a tab-separated
spreadsheet. It lists **spellings**, not unique behaviors. A shared parser target
is a reason to compare two controls, not permission to merge them.

## Offline check in HFW alone

```fish
python3 tools/gen-settings-inventory.py --check
cargo test --offline --locked --release -p hfw-config --lib settings_inventory_matches_the_preset_resolver
```

The first command reads the frozen [external names](settings-inputs.json),
HFW's settings surface, historical Orca profile names and generated dialect
tables. The second compares every intake class and target with the actual
Rust resolver. Both run in `fish scripts/test-hfw.fish`. Neither needs the
desktop, vendor installations or a preset store.

After an HFW change, refresh the existing ledger, gaps and dialect tables as
needed **first**, then run `python3 tools/gen-settings-inventory.py` and review
both generated files. Do not edit either output to change a status.

## Compare the frozen sources with local versions

Use a clean NextLayer-rust adapter and an **empty, new** scratch directory.
Do not load user profiles or supply a model. From the HFW root in Fish:

```fish
set work (mktemp -d target/settings-exports.XXXXXXXX)
or exit 1
pushd $work
prusa-slicer --datadir prusa-data --save prusa.ini
orca-slicer --datadir orca-data --export-settings orca.json
popd
python3 tools/capture-settings.py ../NextLayer-rust $work/orca.json $work/prusa.ini --check
```

Check the exports succeeded. The versions are taken from the JSON version
field and INI generator header. The display is not needed for CLI exports.
A different version, app revision, layout, extra editor type or set of names
should fail this comparison. It does **not** check defaults or preset values.

To update the snapshot deliberately, repeat the capture command without
`--check`, review the diff in `tools/settings-inputs.json` (especially lost
keys), then regenerate the inventory. Never commit the scratch exports.
Only public names, panel grouping, extra editor types and version identifiers
belong in the snapshot. NextLayer inputs are the adapter's
`assets/settings-layout.json`, `assets/orca-extra.json` and `Cargo.toml`.
No reference slicer source is used.

## Phase 2: verify individual controls

- **Bridge line width** (Process → Quality → Line width): HFW accepts
  `orca_bridge_line_width` and `bridge_line_width` as millimetres or a
  percentage of the final nozzle diameter. Zero restores the fallback.
  The panel spelling is explicitly listed in `gen-dialect-table.py`; do not
  strip prefixes globally.
- Run `fish scripts/test-hfw.fish`, section “Bridge width follows the final
  nozzle and the panel override”. On `fixtures/bridge.stl` the test compares
  the actual spacing of the first two bridge extrusions for equivalent
  percentage and millimetre inputs and an inherited override reset to zero.
  It also compares thread counts and independently verifies each file.
  This checks HFW preset intake, not desktop save/reopen or physical quality.

- **Bridge density** (Process → Quality → Bridging): `orca_bridge_density`
  and `bridge_density` take fractions or explicit percentages. Both preset
  and per-object overrides allow 0.1 through 1.25; zero is not a disable
  switch. The same gate section checks that half density doubles the first
  row spacing without changing extrusion for the first equal-length span,
  and compares an inherited panel override with the native fraction.

- **Internal bridge angle** (Process → Strength → Advanced): HFW previously
  redirected `internal_bridge_angle` to the shared `bridge_angle`. Both
  `internal_bridge_angle` and `orca_internal_bridge_angle` now affect only
  spans over sparse fill. Omitted or `-1` follows the shared direction,
  `0` chooses automatically for internal spans, and whole degrees from
  `1` through `180` force a direction (`180` is horizontal). These are HFW
  conventions, not a measured claim about other slicers' automatic modes.
  Run the same gate, section “Internal bridge angle leaves exposed spans
  alone”. On `fixtures/overhang_span.stl` it checks every straight bridge
  extrusion in both classes, including an inherited override and reset.

- **Internal bridge flow** (Process → Quality → Bridging): HFW now accepts
  `internal_bridge_flow` and `orca_internal_bridge_flow` as a separate preset
  multiplier for spans over sparse fill. Use a ratio from 0.1 to 1.5 or an
  explicit percentage such as `80%`, not a bare `80`. Omitted or `-1` follows
  `bridge_flow`. Span compensation and overall flow still apply. The gate
  section “Internal bridge flow changes only extrusion over sparse fill”
  compares bridge moves on `fixtures/overhang_span.stl` with shared flow 0.9
  and an internal override of 0.8. The frozen panel snapshot records the
  earlier integer editor; re-capture only from a clean app revision. The
  engine gate does not check desktop input or save/reopen.

- **Internal bridge thickness** (Process → Quality → Bridging):
  `thick_internal_bridges` and `orca_thick_internal_bridges` override
  `thick_bridges` only over sparse fill. True uses the nozzle diameter
  for bead height, false uses the layer height, and omitted or `-1` follows
  the shared switch. The gate section “Internal bridge thickness is
  independent of exposed bridge thickness” checks every straight bridge
  extrusion on `fixtures/overhang_span.stl` with a 0.4 mm nozzle and
  0.2 mm layers. It checks both mixed cases and the inherited reset,
  not the physical shape of the printed strands.

- **Maximum bridge length** (Process → Support → Advanced): HFW treats
  `orca_max_bridge_length` and `max_bridge_length` as a distance in mm.
  Zero removes the limit. Longer spans become solid infill. With support
  enabled and `dont_support_bridges` set, the same limit determines which
  spans can go without support. The gate section “Maximum bridge length
  controls both bridge rows and skipped supports” checks both bridge
  classes, support extrusion and a reset on `fixtures/overhang_span.stl`.

- **Normal support expansion** (Process → Support → Advanced):
  `orca_support_expansion` and `support_expansion` offset normal columns
  horizontally, once at each contact, not once per layer. Positive values
  widen and negative values shrink. HFW accepts −10 to 10 mm. The separate
  `support_material_first_layer_expansion` adds 0 to 10 mm only at the bed.
  Both default to zero and use whole grid cells rounded outward in magnitude.
  Neither changes tree branches. The gate section “Normal support expansion
  and first-layer expansion are independent” measures support extrusion
  endpoints on every supported layer of `fixtures/overhang_span.stl`,
  including both controls together and a reset. These are HFW limits and
  behavior, not a comparison with a live reference or desktop save/reopen.

- **First-layer support clearance** (Process → Support → Advanced):
  `support_object_first_layer_gap` and `orca_support_object_first_layer_gap`
  set the horizontal gap from the model on the bed for columns and trees.
  HFW accepts 0 to 10 mm; omitted or `-1` follows `support_xy_gap`. Zero
  keeps the bead-radius allowance. A smaller gap permits a wider support
  foot but does not request expansion. A larger gap can remove the base of
  upper columns or branches; HFW drops unrooted support and reports losses.
  Run the gate section “First-layer support clearance limits the foot
  without leaving floating columns” on `fixtures/overhang_span.stl`.
  It checks support endpoints between the posts, not a physical air gap.
  The support crate tests both styles; the G-code check uses normal columns.

- **Bottom support interface spacing** (Process → Support → Advanced):
  `support_bottom_interface_spacing` and `orca_support_bottom_interface_spacing`
  set line pitch in millimetres for normal support bases. As with HFW's
  shared interface spacing, zero means solid and pitch cannot be smaller
  than the bead width. Omitted or `-1` uses the shared interface setting.
  Set `support_material_bottom_interface_layers` above zero to enable it.
  HFW counts consecutive layers from each column's start, on the bed or
  above a model after any bottom contact gap. Top interface takes priority
  where the two overlap. Tree paths are unchanged.
  The gate section “Bottom support pitch reaches both base layers but not
  the roof” measures median row pitch from G-code on
  `fixtures/overhang_span.stl`. This fixture also warns about omitted support
  paths without contact below, including before the change. The support
  crate tests a raised base and overlapping interfaces separately.

- **Support interface layer counts**: `support_material_interface_layers`,
  `support_interface_top_layers` and `support_interface_layers` set the top
  count. Zero leaves ordinary support at the contact, including tree tips.
  For normal columns, `support_material_bottom_interface_layers` and
  `support_interface_bottom_layers` accept an explicit count or `-1` to
  follow the final top count. Omitted bottom depth defaults to zero; an
  explicit zero does not follow the top. Only the count is inherited,
  not the pitch. The same bottom pitch gate checks inherited and independent
  depths on every support layer, including an ordinary body with both
  interfaces off. Engine tests cover changing the top count on an object
  with support enabled.

- **Per-object support**: disabling support in the profile leaves its
  settings available to individual objects. Turning support on or setting
  a support parameter on one object starts from those values. The gate
  section “Enabling support on one object preserves the profile interfaces”
  compares two copies of `fixtures/overhang_span.stl`: enabling only the
  first must print the same file as enabling support in the profile and
  disabling it on the second.

- **Ignore small overhangs**: `orca_support_remove_small_overhang` and
  `support_remove_small_overhang` toggle HFW's existing connected-patch area
  filter for automatic support. Omission keeps the filter enabled. Turning
  it off bypasses `support_min_area` without overwriting the saved cutoff.
  The “Ignore small overhangs” section of `fish scripts/test-hfw.fish` sets
  the cutoff above the span fixture's overhang area, checks for support
  extrusions with the filter off and compares against a zero cutoff. Turning
  it back on must restore the original file. This tests HFW's area rule,
  not equivalence to another slicer's definition of a small patch.

- **Threshold overlap**: `orca_support_threshold_overlap` and
  `support_threshold_overlap` set the required contact with the preceding
  layer in millimetres or as a percentage of the final outer wall width.
  Set `support_threshold_angle = 0` to use this rule (default contact: 50%).
  Positive angles retain the existing layer-height rule. More contact than
  a whole bead allows no horizontal step. HFW measures this on its support
  mask grid, not by intersecting individual extrusion paths.
  Run `fish scripts/test-hfw.fish`, section “Automatic support overlap”.
  It compares support extrusion on the sphere, equivalent units, positive
  angles and thread counts. The sphere can warn about incomplete support
  and omit unrooted paths; the test checks the effect, not print readiness.

## What counts as evidence

- For an app row, start with its literal key. Check the corresponding export
  name, units, allowed values, save scope and inherited aliases. The scope
  check models NextLayer's `SlicePanel::scope_values` including its nozzle
  exception; it is not a save/reopen test.
- For names outside the panel, separate slicing behavior from preset metadata,
  machine capabilities, app features and conditional settings. A default FFF
  export cannot establish completeness across all printers or versions.
- Before claiming support, exercise a changed and a disabled/control case,
  check the intended moves, commands or other output, verify the file and
  check determinism and app save/reopen. The inventory does not award
  behavioral credit from a name match.
