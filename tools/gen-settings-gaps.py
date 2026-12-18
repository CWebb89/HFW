#!/usr/bin/env python3
"""Writes `docs/SETTINGS-GAPS.md`: group unapplied settings by the work involved.

Read the ledger generator's canonical rows, not its Markdown presentation.
Aliases share a row and must not hide a setting or count it twice.

    tools/gen-settings-gaps.py            rewrite the document
    tools/gen-settings-gaps.py --check    fail if the committed copy is stale
"""

from __future__ import annotations

import json
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SURFACE = ROOT / "crates/config/assets/settings-surface.json"
TARGET = ROOT / "docs/SETTINGS-GAPS.md"

BUCKETS: list[tuple[str, str, tuple[str, ...], tuple[str, ...]]] = [
    (
        "Multi-material, toolchange and MMU",
        "Tool assignment, loading, purging and material changes are outside the first single-material workflow.",
        ("filament_", "mmu_", "wipe_tower", "toolchange", "ooze_prevention",
         "standby_temperature", "multimaterial", "single_extruder_multi_material",
         "high_current_on_filament_swap", "parking_pos", "cooling_tube",
         "extra_loading_move", "wiping_volumes", "enable_pressure_advance_during_ramming",
         "wipe_into", "extruder_clearance", "interlocking"),
        ("extruder", "infill_extruder", "perimeter_extruder",
         "solid_infill_extruder", "support_material_extruder",
         "support_material_interface_extruder", "bed_temperature_extruder",
         "extruder_offset", "retract_length_toolchange",
         "retract_restart_extra_toolchange", "retract_before_wipe",
         "filament_flush_speed", "filament_flush_volume"),
    ),
    (
        "Printer and filament identity, not slicing",
        "Printer identity, cost and descriptive metadata.",
        (),
        ("printer_model", "printer_variant", "printer_vendor", "printer_notes",
         "notes", "default_print", "default_material", "default_tool_print",
         "extruder_colour", "filament_colour", "filament_cost", "filament_type",
         "filament_vendor", "filament_notes", "filament_soluble", "filament_abrasive",
         "filament_spool_weight", "custom_parameters_filament",
         "custom_parameters_print", "custom_parameters_printer", "post_process",
         "output_filename_format", "template_custom_gcode"),
    ),
    (
        "G-code emission options",
        "File formatting, thumbnails, custom commands and firmware options.",
        ("gcode_", "thumbnails", "binary_gcode", "remaining_times", "silent_mode",
         "autoemit_temperature_commands", "use_volumetric_e", "use_firmware_retraction",
         "stuck_filament_detection", "prefer_clockwise_movements", "before_layer_gcode",
         "layer_gcode", "start_filament_gcode", "end_filament_gcode",
         "pause_print_gcode", "color_change_gcode", "between_objects_gcode",
         "toolchange_gcode", "filament_change_time"),
        (),
    ),
    (
        "Per-feature speeds and accelerations",
        "Speeds and acceleration by feature, including wipe-tower moves.",
        (),
        ("overhang_speed_0", "overhang_speed_1", "overhang_speed_2", "overhang_speed_3",
         "over_bridge_speed", "travel_acceleration", "travel_short_distance_acceleration",
         "wipe_tower_acceleration", "first_layer_acceleration_over_raft",
         "first_layer_speed_over_raft"),
    ),
    (
        "Cooling and fan shaping",
        "Fan overrides, overhang cooling and slowdowns.",
        ("overhang_fan_speed_", "fan_always_on", "initial_layer_fan_speed",
         "ironing_fan_speed", "internal_bridge_fan_speed",
         "support_material_interface_fan_speed", "enable_dynamic_fan_speeds",
         "enable_dynamic_overhang_speeds", "enable_overhang_bridge_fan",
         "cooling_slowdown_logic", "cooling_perimeter_transition_distance",
         "filament_cooling_", "filament_ramming", "filament_loading_speed",
         "filament_unloading_speed", "filament_toolchange_delay"),
        ("chamber_minimal_temperature", "cooling_slowdown_logic",
         "cooling_perimeter_transition_distance", "enable_overhang_bridge_fan",
         "internal_bridge_fan_speed"),
    ),
    (
        "Z hop and travel shaping",
        "Travel lift, ramping and obstacle clearance.",
        ("retract_lift_above", "retract_lift_below", "travel_lift_before_obstacle",
         "travel_max_lift", "travel_ramping_lift", "travel_slope"),
        (),
    ),
    (
        "Support details",
        "Support patterns, placement and style. The style selector covers normal and tree, not every variant.",
        ("support_material_style", "support_material_pattern", "support_material_interface_pattern",
         "support_material_angle", "support_material_bottom_contact_distance",
         "support_material_bottom_interface_layers", "support_material_enforce_layers",
         "support_material_closing_radius", "support_material_interface_contact_loops",
         "support_material_synchronize_layers", "support_material_with_sheath",
         "support_tree_angle_slow", "support_tree_branch_diameter_double_wall",
         "support_tree_top_rate", "support_material_first_layer_",
         "dont_support_bridges", "interface_shells"),
        (),
    ),
    (
        "Seams and surface finish",
        "Seam placement, scarfing and surface texture.",
        ("scarf_seam", "seam_gap_distance", "staggered_inner_seams", "fuzzy_skin"),
        (),
    ),
    (
        "Adhesion and object handling",
        "Skirts, brims, rafts and sequential printing.",
        ("brim_", "raft_", "draft_shield", "min_skirt_length",
         "complete_objects", "only_one_perimeter_first_layer", "top_one_perimeter_type"),
        (),
    ),
    (
        "Defaults that only out-of-the-box Orca/Prusa jobs use",
        "Preset menu choices rather than slicing instructions.",
        ("default_print", "default_material", "default_tool_print"),
        (),
    ),
    (
        "Geometry and planning",
        "Geometry and path planning, including pattern choices and travel across walls.",
        ("slicing_mode",
         "gcode_resolution", "slice_closing_radius",
         "resolution", "extra_perimeters",
         "ensure_vertical_shell_thickness", "wall_transition", "wall_distribution_count",
         "perimeter_generator",
         "infill_every_layers", "solid_infill_every_layers",
         "automatic_infill_combination", "solid_infill_below_area", "fill_angle",
         "infill_first", "infill_overlap", "top_fill_pattern", "bottom_fill_pattern",
         "top_solid_min_thickness", "bottom_solid_min_thickness",
         "pressure_advance_value", "max_volumetric_extrusion_rate",
         "first_layer_bed_temperature", "filament_infill_max_crossing_speed",
         "filament_infill_max_speed", "filament_max_volumetric_speed",
         "filament_shrinkage_compensation_xy", "filament_shrinkage_compensation_z",
         "gap_fill_enabled", "overhangs", "machine_max_acceleration_extruding",
         "machine_max_acceleration_retracting", "machine_max_acceleration_travel",
         "machine_max_junction_deviation", "machine_min_extruding_rate",
         "machine_min_travel_rate", "z_offset", "automatic_extrusion_widths",
         "filament_shrinkage", "only_retract_when_crossing_perimeters",
         "cooling_perimeter"),
        (),
    ),
]


def bucket_of(name: str) -> int:
    """Explicit membership first, then prefixes, so a listed name always wins."""
    for index, (_title, _why, _prefixes, names) in enumerate(BUCKETS):
        if name in names:
            return index
    for index, (_title, _why, prefixes, _names) in enumerate(BUCKETS):
        if prefixes and name.startswith(prefixes):
            return index
    return len(BUCKETS) - 1


def render() -> str:
    surface = json.loads(SURFACE.read_text(encoding="utf-8"))
    totals = surface["counts"]
    groups: list[list[str]] = [[] for _ in BUCKETS]
    statuses = Counter()
    seen = set()
    for row in surface["settings"]:
        name, status = row["name"], row["status"]
        if name in seen:
            raise ValueError(f"Duplicate canonical setting: {name}")
        seen.add(name)
        if row["tier"] == "n/a" or status == "n/a":
            continue
        statuses[status] += 1
        if status in ("missing", "partial"):
            groups[bucket_of(name)].append(name)

    expected = {s: totals[s] for s in ("applied", "partial", "missing")}
    if statuses != Counter(expected) or sum(statuses.values()) != totals["applicable"]:
        raise ValueError("Settings rows disagree with the ledger totals; regenerate the ledger")

    grouped = sum(map(len, groups))
    if grouped != totals["partial"] + totals["missing"]:
        raise ValueError("The gap breakdown must include every partial and missing setting")

    out = [
        "# Settings gaps",
        "",
        "Generated by `python3 tools/gen-settings-gaps.py` from the settings surface",
        "written by `python3 tools/gen-settings-ledger.py`. Do not edit by hand.",
        "",
        f"Of {totals['applicable']} applicable settings, {statuses['applied']} are applied, "
        f"{statuses['partial']} partial and {statuses['missing']} missing.",
        "Each canonical setting counts once, including rows with alternative spellings.",
        "",
        "These groups describe the work involved, not the order of development.",
        "See the [ledger](SETTINGS-LEDGER.md) for individual limitations and the",
        "[roadmap](ROADMAP.md) for the current single-material workflow.",
        "",
        "| Bucket | Settings | Scope |",
        "|---|---|---|",
    ]
    for (title, why, _, _), members in zip(BUCKETS, groups):
        if members:
            out.append(f"| {title} | {len(members)} | {why} |")
    out.append(f"| **Total unapplied** | **{grouped}** | |")
    out.append("")
    out.append("## The settings in each bucket")
    out.append("")
    for (title, _, _, _), members in zip(BUCKETS, groups):
        if members:
            out.append(f"### {title} ({len(members)})")
            out.append("")
            out.append(", ".join(f"`{name}`" for name in sorted(members)))
            out.append("")
    return "\n".join(out)


def main() -> int:
    text = render()
    if "--check" in sys.argv:
        if not TARGET.exists() or TARGET.read_text(encoding="utf-8") != text:
            print(f"{TARGET} is stale: run tools/gen-settings-gaps.py")
            return 1
        print(f"{TARGET} up to date")
        return 0
    TARGET.write_text(text, encoding="utf-8")
    print(f"wrote {TARGET}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
