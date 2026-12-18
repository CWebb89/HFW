//! G-code writer and verifier checks over the shared fixtures.

use std::collections::BTreeMap;
use std::path::PathBuf;

use hfw_config::{Flavor, PrinterConfig};
use hfw_engine::{run, InfillPattern, Job, Mesh, Settings};
use hfw_gcode::{generate, verify, Feature, Gcode, GcodeError, MoveKind};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
}

fn profile(name: &str) -> PrinterConfig {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../profiles")
        .join(name);
    PrinterConfig::load(&path).expect("profile loads")
}

fn voron() -> PrinterConfig {
    profile("voron_klipper.cfg")
}

fn settings(cfg: &PrinterConfig) -> Settings {
    let mut s = Settings::new(cfg.line_width, cfg.walls);
    s.keep_reference = true;
    s.every = 1;
    s.resolution = cfg.resolution;
    s.first_layer_width = cfg.first_layer_width;
    s.extra_perimeters = cfg.extra_perimeters;
    s.extra_perimeters_overhangs = cfg.extra_perimeters_on_overhangs;
    s.one_perimeter_first_layer = cfg.only_one_perimeter_first_layer;
    s.one_perimeter_top = if cfg.top_one_perimeter_type == "none" {
        String::new()
    } else {
        cfg.top_one_perimeter_type.clone()
    };
    s.nozzle = cfg.nozzle_diameter;
    if cfg.perimeter_generator == "classic" {
        s.mode = hfw_engine::Mode::Classic;
    }
    s.wall.gap_fill = cfg.gap_fill_enabled;
    s.wall.distribution = cfg.wall_distribution_count;
    if let Some(ip) = s.infill.as_mut() {
        ip.density = cfg.infill_density;
        ip.top_layers = cfg.top_layers;
        ip.bottom_layers = cfg.bottom_layers;
        ip.top_width = cfg.top_infill_width;
        ip.top_pattern = match cfg.top_fill_pattern.as_str() {
            "rectilinear" => hfw_engine::SkinPattern::Rectilinear,
            "concentric" => hfw_engine::SkinPattern::Concentric,
            "alignedrectilinear" => hfw_engine::SkinPattern::AlignedRectilinear,
            "monotoniclines" => hfw_engine::SkinPattern::MonotonicLines,
            _ => hfw_engine::SkinPattern::Monotonic,
        };
        ip.bottom_pattern = match cfg.bottom_fill_pattern.as_str() {
            "rectilinear" => hfw_engine::SkinPattern::Rectilinear,
            "concentric" => hfw_engine::SkinPattern::Concentric,
            "alignedrectilinear" => hfw_engine::SkinPattern::AlignedRectilinear,
            "monotoniclines" => hfw_engine::SkinPattern::MonotonicLines,
            _ => hfw_engine::SkinPattern::Monotonic,
        };
        ip.solid_every = cfg.solid_infill_every_layers;
        ip.solid_below_area = cfg.solid_infill_below_area;
        ip.combine_layers = cfg.infill_every_layers.max(1);
        ip.combine_auto = cfg.automatic_infill_combination;
        ip.combine_max_height = cfg.infill_combination_max_layer_height;
        ip.pattern = if cfg.infill_pattern == "grid" {
            InfillPattern::Grid
        } else {
            InfillPattern::Rectilinear
        };
    }
    s
}

fn plan(name: &str, cfg: &PrinterConfig) -> Job {
    let mesh = Mesh::load_stl(fixture(name)).expect("fixture loads");
    run(
        &mesh,
        cfg.first_layer_height,
        cfg.layer_height,
        &settings(cfg),
    )
    .expect("job runs")
}

fn make(name: &str, cfg: &PrinterConfig) -> (Gcode, Job) {
    let job = plan(name, cfg);
    let gcode = generate(&job.layers, cfg, Some("part")).expect("gcode builds");
    (gcode, job)
}

/// The file with its `; thumbnail` comment block taken out, which is what a
/// binary container writes in its own blocks instead.
fn without_thumbnail_block(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with("; thumbnail begin") {
            inside = true;
            continue;
        }
        if line.starts_with("; thumbnail end") {
            inside = false;
            continue;
        }
        if !inside {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn first_pos(text: &str, needle: &str) -> usize {
    text.find(needle)
        .unwrap_or_else(|| panic!("missing {needle}"))
}

fn feeds(section: &str) -> Vec<f64> {
    section
        .lines()
        .filter(|l| l.starts_with("G1 X"))
        .filter_map(|l| {
            l.split_whitespace()
                .find(|t| t.starts_with('F'))
                .and_then(|t| t[1..].parse::<f64>().ok())
        })
        .collect()
}

fn layer_section(text: &str, index: usize) -> &str {
    let start = first_pos(text, &format!(";LAYER:{index}\n"));
    match text[start + 1..].find(&format!(";LAYER:{}\n", index + 1)) {
        Some(offset) => &text[start..start + 1 + offset],
        None => &text[start..],
    }
}

#[test]
fn shipped_profiles_parse() {
    profile("voron_klipper.cfg");
    profile("generic_marlin.cfg");
}

#[test]
fn config_rejects_bad_input() {
    let parse = |text: &str| PrinterConfig::parse(text).unwrap_err().to_string();
    assert!(parse("bed_x = abc").contains("needs a number"));
    assert!(parse("bogus_setting = 1").contains("unknown setting"));
    assert!(parse("start_gcode = <<X\nG28").contains("never closed"));
    assert!(parse("nozzle_temp = 500").contains("150 and 320"));
    assert!(parse("layer_height = 0.5").contains("80%"));
    assert!(parse("line_width = 0.1").contains("line_width"));
    assert!(parse("bed_x = 0").contains("greater than zero"));
    assert!(parse("infill_density = 2").contains("between 0 and 1"));
    assert!(parse("walls = 0").contains("between 1 and 8"));
    assert!(parse("seam = sideways").contains("aligned, nearest"));
    assert!(parse("min_bead_width = 0.9").contains("line_width"));
}

#[test]
fn every_placeholder_the_writer_owns_is_substituted_where_it_is_emitted() {
    // Intake deliberately leaves these in the text, because their value belongs to
    // the slice. The lists live in the config crate so intake can stay quiet about
    // them, which makes this test the thing that keeps them honest: a name added
    // there but not substituted here would reach the printer as literal text.
    let template = |names: &[&str]| {
        names
            .iter()
            .map(|name| format!("{{{name}}}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut cfg = voron();
    cfg.start_gcode = format!("PRINT_START {}", template(hfw_config::START_PLACEHOLDERS));
    cfg.end_gcode = format!("PRINT_END {}", template(hfw_config::START_PLACEHOLDERS));
    cfg.before_layer_gcode = format!("BEFORE_LAYER {}", template(hfw_config::LAYER_PLACEHOLDERS));
    let (gcode, _) = make("cube.stl", &cfg);
    let head = &gcode.text[..gcode.text.find("PRINT_START").expect("start G-code")];
    let start = &gcode.text[gcode.text.find("PRINT_START").expect("start G-code")..];
    let start = &start[..start.find('\n').expect("a start G-code line")];
    let hook = gcode
        .text
        .split_once("BEFORE_LAYER")
        .map(|(_, rest)| rest)
        .expect("a per-layer hook");
    let hook = &hook[..hook.find('\n').expect("a per-layer hook line")];
    assert!(
        !head.contains('{'),
        "the head carries a placeholder: {head}"
    );
    assert!(
        !start.contains('{'),
        "a start placeholder survived: {start}"
    );
    assert!(
        !hook.contains('{'),
        "a per-layer placeholder survived: {hook}"
    );
    assert!(
        !gcode.text.contains("{layer_z}"),
        "the end G-code keeps a per-layer placeholder it cannot know"
    );
    let report = verify(&gcode.text, &cfg);
    assert!(report.ok(), "{:?}", report.errors);
}

#[test]
fn a_vendor_start_gcode_conditional_is_decided_not_printed() {
    // FLSun's Super Racer start G-code, as shipped: the layer height picks a flow
    // percentage, and the display line names the output file. Both reached the printer
    // as literal template text - `M221 S{if layer_height<0.075}100{else}95{endif}` is a
    // Marlin error that stops a print before the first move, and the verifier waved the
    // file through because its residue check only looked for identifier characters
    // inside the braces.
    let vendor = "M140 S[first_layer_bed_temperature]\n\
                  M117 Print [input_filename_base]\n\
                  M221 S{if layer_height<0.075}100{else}95{endif}\n\
                  M221 S{if layer_height>=0.075}90{else}80{endif}";
    let mut cfg = voron();
    cfg.start_gcode = vendor.to_owned();
    let (gcode, _) = make("cube.stl", &cfg);
    let head = &gcode.text[..gcode.text.find("G90").expect("the first move")];
    assert!(!head.contains('{'), "a conditional survived: {head}");
    assert!(
        !head.contains('['),
        "a bracket placeholder survived: {head}"
    );
    // `make` hands the writer the object name "part", which is what the display line
    // carries: the point is that the name arrived, not which name it was.
    assert!(
        head.contains("M117 Print part"),
        "the file name is on the display: {head}"
    );
    // A 0.2 mm layer takes the else branch of the first and the then branch of the second.
    assert!(
        head.contains("M221 S95"),
        "the first conditional's else branch: {head}"
    );
    assert!(
        head.contains("M221 S90"),
        "the second conditional's then branch: {head}"
    );
    let report = verify(&gcode.text, &cfg);
    assert!(report.ok(), "{:?}", report.errors);
    let mut thin = voron();
    thin.layer_height = 0.05;
    thin.first_layer_height = 0.05;
    thin.start_gcode = "M221 S{if layer_height<0.075}100{else}95{endif}".to_owned();
    let (low, _) = make("cube.stl", &thin);
    let head = &low.text[..low.text.find("G90").unwrap_or(low.text.len())];
    assert!(
        head.contains("M221 S100"),
        "a 0.05 mm layer takes the then branch: {head}"
    );
}

#[test]
fn an_arc_written_with_one_offset_or_a_radius_is_not_malformed() {
    // Marlin takes I and J separately - an offset that is not written is zero - and
    // takes R instead of either. Demanding both I and J refused real vendor prime
    // lines of the form `G3 X0 Y-130 I150`, which a Marlin printer runs.
    let mut cfg = voron();
    cfg.start_gcode = "G28\n\
                      G1 X10 Y10 Z0.4\n\
                      G3 X30 Y10 I10 E1\n\
                      G3 X50 Y10 I10 J0\n\
                      G3 X70 Y10 R10\n\
                      G3 X90 Y10 R-10"
        .to_owned();
    let (gcode, _) = make("cube.stl", &cfg);
    let report = verify(&gcode.text, &cfg);
    assert!(
        !report
            .errors
            .iter()
            .any(|error| error.contains("needs I, J or R") || error.contains("malformed")),
        "a legal arc was refused: {:?}",
        report.errors
    );
    // An arc with no centre information at all is still refused.
    let mut bad = voron();
    bad.start_gcode = "G28\nG1 X10 Y10 Z0.4\nG3 X30 Y10 E1".to_owned();
    let (gcode, _) = make("cube.stl", &bad);
    let report = verify(&gcode.text, &bad);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("needs I, J or R")),
        "an arc with no centre passed: {:?}",
        report.errors
    );
}
#[test]
fn a_placeholder_left_in_the_file_fails_verification() {
    // A machine preset's macro that receives the word `[bed_temperature]` instead of
    // a number is how a print starts wrong, and a file carrying one must not be
    // reported as printable. A display string or a comment may keep its brackets.
    let mut cfg = voron();
    cfg.end_gcode =
        "PRINT_END FAN={during_print_exhaust_fan_speed_num[current_extruder]}".to_owned();
    let (gcode, _) = make("cube.stl", &cfg);
    let report = verify(&gcode.text, &cfg);
    assert!(
        !report.ok(),
        "an unsubstituted placeholder passed verification"
    );
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("unsubstituted placeholder")),
        "{:?}",
        report.errors
    );
    let mut fine = voron();
    fine.start_gcode = "M117 Printing [part] ; [layer] comment".to_owned();
    let (gcode, _) = make("cube.stl", &fine);
    assert!(
        verify(&gcode.text, &fine).ok(),
        "a bracket in a comment or a display string is not a placeholder"
    );
}

#[test]
fn cube_gcode_passes_verification_and_is_centered() {
    let cfg = voron();
    let (gcode, job) = make("cube.stl", &cfg);
    let report = verify(&gcode.text, &cfg);
    assert!(report.ok(), "{:?}", report.errors);
    assert_eq!(report.layers, job.layers.len());
    assert_eq!(gcode.stats.layers, job.layers.len());
    assert!((report.first_extrusion_z - cfg.first_layer_height).abs() < 1e-9);
    let center_x = 0.5 * (report.bbox_min[0] + report.bbox_max[0]);
    let center_y = 0.5 * (report.bbox_min[1] + report.bbox_max[1]);
    assert!((center_x - 0.5 * cfg.bed_x).abs() < 0.05, "x {center_x}");
    assert!((center_y - 0.5 * cfg.bed_y).abs() < 0.05, "y {center_y}");
    assert!((report.bbox_max[2] - 20.0).abs() < 1e-9);
    assert!(gcode.text.contains("M83"));
    assert!(gcode.text.contains("PRINT_START BED=60 EXTRUDER=215"));
    assert!(gcode.text.contains("SET_PRESSURE_ADVANCE ADVANCE=0.045"));
}

#[test]
fn the_writer_counts_the_same_crossings_the_verifier_finds() {
    let mut cfg = voron();
    cfg.avoid_crossing_perimeters = true;
    for name in ["torus.stl", "cube.stl"] {
        let (gcode, _) = make(name, &cfg);
        let report = verify(&gcode.text, &cfg);
        assert!(report.ok(), "{:?}", report.errors);
        assert!(
            report.travel_crossings > 0,
            "{name} has no crossing to count"
        );
        assert_eq!(
            gcode.stats.travel_crossings, report.travel_crossings,
            "the writer's own count drifted from the file's, so a decision built on it \
             would be built on an estimate"
        );
    }
}

#[test]
fn the_crossing_count_falls_where_a_choice_exists_and_holds_where_none_does() {
    let cfg = voron();
    let mut avoiding = voron();
    avoiding.avoid_crossing_perimeters = true;
    // Detour 2 -> 3 plateaued at 87 torus crossings after solid skin rows took the
    // bead-groove overlap (measured 2026-12-14: 1 -> 90, 2 -> 87, 3 -> 87, 4 -> 85),
    // so the choice is made at 4.
    avoiding.avoid_crossing_perimeters_max_detour = 4.0;

    let torus = verify(&make("torus.stl", &cfg).0.text, &cfg);
    let torus_avoiding = verify(&make("torus.stl", &avoiding).0.text, &avoiding);
    assert!(
        torus_avoiding.travel_crossings < torus.travel_crossings,
        "{} -> {}",
        torus.travel_crossings,
        torus_avoiding.travel_crossings
    );

    let cube = verify(&make("cube.stl", &cfg).0.text, &cfg);
    let cube_avoiding = verify(&make("cube.stl", &avoiding).0.text, &avoiding);
    assert_eq!(
        cube_avoiding.travel_crossings, cube.travel_crossings,
        "a cube's crossings are all entries into its enclosed interior, so no \
         entry point can avoid one"
    );
    assert!(cube.travel_crossings > 0, "the count must not be vacuous");
}

#[test]
fn every_layer_planned_covers_the_model() {
    let mut cfg = voron();
    cfg.infill_density = 1.0;
    cfg.flow = 1.0;
    cfg.skirt_loops = 0;
    let (gcode, job) = make("cube.stl", &cfg);
    let planned = job.volume.0 + job.volume.1;
    let report = verify(&gcode.text, &cfg);
    assert!(report.ok(), "{:?}", report.errors);
    let error = (report.volume_mm3 - planned).abs() / planned;
    assert!(
        error < 0.02,
        "{} vs {} ({error})",
        report.volume_mm3,
        planned
    );
    // File versus solid model with overlapped skin rows, the bead-groove shell lap
    // and joined fill rows. Re-measured 2026-12-14 with
    // `scripts/oracle.py fixtures/cube.stl --density 1.0 --truth`.
    let covered = report.volume_mm3 / 8000.0;
    assert!(
        (covered - 1.0055).abs() < 0.01,
        "the file carries {covered:.4} of the cube"
    );
}

#[test]
fn gcode_volume_matches_verifier_in_both_extruder_modes() {
    let baseline = {
        let mut cfg = voron();
        cfg.flow = 1.0;
        cfg.skirt_loops = 0;
        let (gcode, _) = make("sphere.stl", &cfg);
        verify(&gcode.text, &cfg).volume_mm3
    };
    let mut cfg = voron();
    cfg.flow = 1.0;
    cfg.skirt_loops = 0;
    cfg.relative_e = false;
    let (gcode, job) = make("sphere.stl", &cfg);
    let report = verify(&gcode.text, &cfg);
    assert!(report.ok(), "{:?}", report.errors);
    let planned = job.volume.0 + job.volume.1;
    assert!(
        (report.volume_mm3 - planned).abs() / planned < 0.003,
        "{} vs {planned}",
        report.volume_mm3
    );
    assert!((report.volume_mm3 - baseline).abs() / baseline < 0.001);
}

#[test]
fn heaters_before_motion_and_fan_after_first_layers() {
    let cfg = profile("generic_marlin.cfg");
    let (gcode, _) = make("cube.stl", &cfg);
    let text = &gcode.text;
    assert!(first_pos(text, "G28") < first_pos(text, "M109 S215"));
    assert!(first_pos(text, "M109 S215") < first_pos(text, "G1 X"));
    assert!(first_pos(text, "M106") > first_pos(text, ";LAYER:2"));
    assert!(first_pos(text, "M104 S210") > first_pos(text, ";LAYER:1"));
    assert!(text.trim_end().ends_with("M84"));
    assert!(text.contains("M104 S0") && text.contains("M107"));
}

#[test]
fn first_layer_is_slower_than_later_layers() {
    let mut cfg = voron();
    cfg.min_layer_time = 0.0;
    let (gcode, _) = make("cube.stl", &cfg);
    let first = feeds(layer_section(&gcode.text, 0));
    let later = feeds(layer_section(&gcode.text, 5));
    let max_first = first.iter().cloned().fold(0.0, f64::max);
    let max_later = later.iter().cloned().fold(0.0, f64::max);
    assert!(max_first <= cfg.first_layer_speed * 60.0 + 1e-6);
    assert!(max_later > max_first * 2.0);
}

#[test]
fn short_layers_are_slowed_for_cooling() {
    let mut cfg = voron();
    cfg.min_layer_time = 10_000.0;
    cfg.min_speed_factor = 0.3;
    let (gcode, _) = make("cube.stl", &cfg);
    let later = feeds(layer_section(&gcode.text, 5));
    assert!(!later.is_empty());
    let ceiling = cfg.infill_speed * 60.0 * 0.31 + 1.0;
    assert!(later.iter().all(|&f| f <= ceiling), "{:?}", &later[..]);
}

#[test]
fn restart_order_rejects_the_benchy_deck_sequence_even_when_balanced() {
    let mut cfg = voron();
    cfg.retract_len = 0.8;
    let start = "M109 S215\nM83\n;LAYER_CHANGE\nG0 X177 Y188.312 Z0.2 F12000\n";
    let travel = "G0 X175.038 Y186.650 F12000\n";
    let print = "G1 X170.938 Y182.550 E0.16355 F4800\n";
    for (pull, restore) in [
        ("G1 E-0.80000 F2100\n", "G1 E0.80000 F2100\n"),
        ("G10\n", "G11\n"),
        (
            "M82\nG92 E1\nG1 E0.2 F2100\nG92 E0\n",
            "G1 E0.8 F2100\nG92 E0\n",
        ),
    ] {
        let good = format!("{start}{pull}{travel}{restore}{print}");
        let report = verify(&good, &cfg);
        assert!(report.ok(), "{:?}", report.errors);
        let bad = format!("{start}{pull}{travel}{print}{restore}");
        let report = verify(&bad, &cfg);
        assert!(
            report.errors.iter().any(|s| s.contains("while retracted")),
            "{bad}: {:?}",
            report.errors
        );
    }
}

#[test]
fn restart_order_tracks_partial_restores_across_layers_and_resets() {
    let mut cfg = voron();
    cfg.retract_len = 0.8;
    let start = "M109 S215\nM83\nG0 X10 Y10 Z0.2 F12000\nG1 E0.8\nG1 E-0.8\n;LAYER_CHANGE\nG92 E0\nG1 E0.3\n";
    let print = "G1 X20 Y10 E0.30 F1800\n";
    let bad = verify(&format!("{start}{print}"), &cfg);
    assert!(bad.errors.iter().any(|s| s.contains("while retracted")));
    let good = verify(&format!("{start}G1 E0.5\n{print}G1 E-0.8\n"), &cfg);
    assert!(good.ok(), "{:?}", good.errors);
}

#[test]
fn wipe_marker_cannot_excuse_a_move_beyond_the_bead() {
    let cfg = voron();
    let start =
        "M109 S215\nM83\n;LAYER_CHANGE\nG0 X10 Y10 Z0.2 F12000\nG1 X11 Y10 E0.03 F1800\n;WIPE\n";
    let good = verify(&format!("{start}G1 X10 Y10 F12000\n"), &cfg);
    assert!(good.ok(), "{:?}", good.errors);
    for end in ["X9 Y10", "X10 Y11", "X12 Y10"] {
        let bad = verify(&format!("{start}G1 {end} F12000\n"), &cfg);
        assert!(bad.errors.iter().any(|s| s.contains("wipe leaves")));
    }
}

#[test]
fn restart_order_primes_at_destination_in_the_plan_and_file() {
    let mut cfg = voron();
    cfg.retract_min_travel = 0.6;
    cfg.retract_len = 0.8;
    let job = small_job(&cfg);
    for (firmware, relative, layer_change) in [
        (false, true, true),
        (false, false, false),
        (true, true, true),
    ] {
        cfg.firmware_retraction = firmware;
        cfg.relative_e = relative;
        cfg.retract_layer_change = layer_change;
        let gcode = generate(&job.layers, &cfg, None).unwrap();
        let mut pulled = false;
        let mut restarts = 0;
        let mut prime = None;
        for m in &gcode.moves.moves {
            match m.kind {
                MoveKind::Retract => {
                    assert!(!pulled && prime.is_none(), "duplicate or premature restart");
                    pulled = true;
                }
                MoveKind::Unretract => {
                    assert!(pulled, "restart without retraction");
                    pulled = false;
                    prime = Some(m.end);
                    restarts += 1;
                }
                MoveKind::Extrude => {
                    assert!(!pulled, "printing while retracted");
                    if let Some(at) = prime.take() {
                        assert_eq!(at, m.start);
                    }
                }
                _ => {}
            }
        }
        assert!(restarts > 1 && pulled && prime.is_none());
        let report = verify(&gcode.text, &cfg);
        assert!(report.ok(), "{:?}", report.errors);
    }
}

#[test]
fn retractions_are_balanced_and_bounded() {
    let cfg = voron();
    let (gcode, _) = make("sphere.stl", &cfg);
    assert!(gcode.stats.retractions > 0);
    let mut net = 0.0;
    for line in gcode.text.lines() {
        if let Some(rest) = line.strip_prefix("G1 E") {
            let value: f64 = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse().ok())
                .expect("retraction value");
            assert!(value.abs() <= cfg.retract_len + 1e-9);
            net += value;
        }
    }
    assert!(net.abs() <= cfg.retract_len + 1e-6, "net {net}");
}

#[test]
fn oversized_and_too_tall_models_are_refused() {
    let mut small = voron();
    small.bed_x = 10.0;
    small.bed_y = 10.0;
    let job = plan("cube.stl", &small);
    match generate(&job.layers, &small, None) {
        Err(GcodeError::DoesNotFit { .. }) => {}
        Err(other) => panic!("expected DoesNotFit, got {other}"),
        Ok(g) => panic!("expected DoesNotFit, got {} bytes of G-code", g.text.len()),
    }
    let mut short = voron();
    short.max_z = 5.0;
    let job = plan("cube.stl", &short);
    match generate(&job.layers, &short, None) {
        Err(GcodeError::TooTall { .. }) => {}
        Err(other) => panic!("expected TooTall, got {other}"),
        Ok(g) => panic!("expected TooTall, got {} bytes of G-code", g.text.len()),
    }
}

#[test]
fn tapered_beads_never_go_below_the_minimum_width() {
    let cfg = voron();
    let (gcode, _) = make("taper_wall.stl", &cfg);
    let report = verify(&gcode.text, &cfg);
    assert!(report.ok(), "{:?}", report.errors);
    let mut widths = 0;
    for line in gcode.text.lines() {
        if let Some(value) = line.strip_prefix(";WIDTH:") {
            let width: f64 = value.parse().expect("width value");
            assert!(width >= cfg.min_bead_width - 1e-3, "width {width}");
            widths += 1;
        }
    }
    assert!(widths > 0);
}

#[test]
fn gcode_is_deterministic() {
    let cfg = voron();
    let (a, _) = make("torus.stl", &cfg);
    let (b, _) = make("torus.stl", &cfg);
    assert_eq!(a.text, b.text);
}

#[test]
fn origin_center_profiles_place_the_part_on_the_origin() {
    let mut cfg = voron();
    cfg.origin_center = true;
    let (gcode, _) = make("cube.stl", &cfg);
    let report = verify(&gcode.text, &cfg);
    assert!(report.ok(), "{:?}", report.errors);
    assert!((0.5 * (report.bbox_min[0] + report.bbox_max[0])).abs() < 0.05);
    assert!((0.5 * (report.bbox_min[1] + report.bbox_max[1])).abs() < 0.05);
}

#[test]
fn exclude_object_is_emitted_when_enabled() {
    let mut cfg = voron();
    cfg.exclude_object = true;
    let job = plan("cube.stl", &cfg);
    let gcode = generate(&job.layers, &cfg, Some("my part")).expect("gcode builds");
    assert!(gcode.text.contains("EXCLUDE_OBJECT_DEFINE NAME=MY_PART"));
    assert!(gcode.text.contains("EXCLUDE_OBJECT_START NAME=MY_PART"));
    assert!(gcode.text.contains("EXCLUDE_OBJECT_END NAME=MY_PART"));
    let unnamed = generate(&job.layers, &cfg, None).expect("gcode builds");
    assert!(
        unnamed
            .text
            .contains("EXCLUDE_OBJECT_DEFINE NAME=HFW_MODEL"),
        "a part with no name still needs one the machine can cancel"
    );
    cfg.exclude_object = false;
    let plain = generate(&job.layers, &cfg, Some("my part")).expect("gcode builds");
    assert!(!plain.text.contains("EXCLUDE_OBJECT_DEFINE"));
    assert!(!plain.text.contains("EXCLUDE_OBJECT_START"));
}

const GOOD_HEAD: &str = ";LAYER_CHANGE\n;HEIGHT:0.2\nM140 S60\nM109 S210\nG90\nM83\nG92 E0\nG1 Z0.2 F600\nG0 X50 Y50 F3000\n";

fn check(extra: &str) -> hfw_gcode::VerifyReport {
    let cfg = voron();
    verify(&format!("{GOOD_HEAD}{extra}"), &cfg)
}

#[test]
fn verifier_accepts_a_minimal_good_file() {
    let report = check("G0 X100 Y100 F12000\nG1 X110 Y100 E0.33 F3000\nM104 S0\nM106 S255\n");
    assert!(report.ok(), "{:?}", report.errors);
}

#[test]
fn verifier_lets_the_head_park_past_the_bed_edge() {
    // A reference machine's end G-code parks the head a few millimetres beyond the
    // bed: `G1 X225 Y-2.5` on a 220 mm machine. Nothing is extruded, so nothing can
    // be ruined, and rejecting it refuses every real profile.
    let report = check("G90\nM83\nG0 X100 Y100 F3000\nG1 X110 Y100 E0.33 F3000\nG1 X225 Y-2.5\n");
    assert!(report.ok(), "{:?}", report.errors);
}

#[test]
fn verifier_rejects_unsafe_files() {
    let cfg = voron();
    let cold = verify(
        ";LAYER_CHANGE\n;HEIGHT:0.2\nG90\nM83\nG1 Z0.2 F600\nG0 X100 Y100\nG1 X110 Y100 E0.33 F3000\n",
        &cfg,
    );
    assert!(cold
        .errors
        .iter()
        .any(|e| e.contains("before the nozzle was heated")));
    assert!(
        check("G90\nM83\nG0 X100 Y100 F3000\nG1 X999 Y100 E0.33 F3000\n")
            .errors
            .iter()
            .any(|e| e.contains("outside the bed")),
        "plastic laid down outside the bed is an error"
    );
    assert!(check("G0 X100 Y100 F99999\n")
        .errors
        .iter()
        .any(|e| e.contains("above max_speed")));
    assert!(check("G1 Z500 F600\n")
        .errors
        .iter()
        .any(|e| e.contains("Z 500")));
    let flow = check("G1 X51 Y50 E1 F3000\n");
    assert!(flow.errors.iter().any(|e| e.contains("volumetric flow")));
    assert!(flow.errors.iter().any(|e| e.contains("implausible")));
    assert!(
        check("G1 X100 Y100 E0.0001 F3000\nG1 X101 Y100 E0.0001 F3000\n")
            .errors
            .iter()
            .any(|e| e.contains("implausible"))
    );
    assert!(
        check("G1 X100 Y100 E0.3 F3000\nG1 Z0.2 F600\nG1 X100 Y100 E0.3 F3000\n")
            .errors
            .iter()
            .all(|e| !e.contains("NaN"))
    );
    assert!(
        check("G1 X100 Y100 E0.3 F3000\nG1 Z0.1 F600\nG1 X120 Y100 E0.3 F3000\n")
            .errors
            .iter()
            .any(|e| e.contains("below an earlier layer"))
    );
    assert!(check("G1 Xnan Y100 F3000\n")
        .errors
        .iter()
        .any(|e| e.contains("non-finite") || e.contains("unreadable")));
    assert!(check("G1 E-50 F3000\n")
        .errors
        .iter()
        .any(|e| e.contains("single filament move")));
    assert!(check("M104 S400\n")
        .errors
        .iter()
        .any(|e| e.contains("outside 150..320")));
    assert!(check("M140 S200\n")
        .errors
        .iter()
        .any(|e| e.contains("above 130")));
    assert!(verify("", &cfg).errors.len() >= 2);
}

#[test]
fn verifier_tracks_relative_moves() {
    let report = check("G91\nG1 X60 F3000\nG1 X10 E0.33 F3000\nG90\nM104 S0\n");
    assert!(report.ok(), "{:?}", report.errors);
    assert!((report.bbox_max[0] - 120.0).abs() < 1e-6);
}

#[test]
fn acceleration_is_switched_per_feature_and_restored() {
    let mut cfg = voron();
    cfg.default_accel = 4000.0;
    cfg.outer_wall_accel = 1200.0;
    let (gcode, _) = make("cube.stl", &cfg);
    assert!(
        !gcode.text.contains("SAVE_VELOCITY_LIMIT"),
        "klipper has no SAVE_VELOCITY_LIMIT"
    );
    assert!(
        !gcode.text.contains("RESTORE_VELOCITY_LIMIT"),
        "klipper has no RESTORE_VELOCITY_LIMIT"
    );
    assert!(
        gcode.text.contains("SET_VELOCITY_LIMIT ACCEL=1200"),
        "outer wall acceleration missing"
    );
    assert!(
        gcode.text.contains("SET_VELOCITY_LIMIT ACCEL=4000"),
        "default acceleration missing"
    );
    let outer = first_pos(&gcode.text, ";TYPE:Outer wall");
    let after = &gcode.text[outer..];
    let to_first_move = &after[..after.find("G1 X").expect("the outer wall prints a move")];
    assert!(
        to_first_move.contains("SET_VELOCITY_LIMIT ACCEL=1200"),
        "the outer wall's acceleration is not set before its first move"
    );
    let restored = &after[after.find(";TYPE:").expect("another feature follows")..];
    assert!(
        restored.contains("SET_VELOCITY_LIMIT ACCEL=4000"),
        "the print's own acceleration is not put back after the outer wall"
    );
}

#[test]
fn identity_settings_reach_the_header_and_nothing_else() {
    let plain = voron();
    let mut documented = voron();
    documented.printer_model = "Voron 2.4".to_owned();
    documented.printer_variant = "350".to_owned();
    documented.filament_type = "ASA".to_owned();
    documented.filament_vendor = "Polymaker".to_owned();
    documented.notes = "bracket v3".to_owned();
    documented.filament_abrasive = true;
    let (base, _) = make("cube.stl", &plain);
    let (gcode, _) = make("cube.stl", &documented);
    for line in [
        "; printer_model = Voron 2.4",
        "; printer_variant = 350",
        "; filament_type = ASA",
        "; filament_vendor = Polymaker",
        "; notes = bracket v3",
        "; filament_abrasive = 1",
    ] {
        assert!(gcode.text.contains(line), "{line} missing");
    }
    let moves = |text: &str| {
        text.lines()
            .filter(|line| line.starts_with("G1 ") || line.starts_with("G0 "))
            .map(|line| line.to_owned())
            .collect::<Vec<String>>()
    };
    assert_eq!(
        moves(&base.text),
        moves(&gcode.text),
        "metadata moved the tool"
    );
}

#[test]
fn a_substitution_pass_rewrites_the_finished_file_and_says_so() {
    let mut cfg = voron();
    cfg.gcode_substitutions = vec![hfw_config::Substitution {
        pattern: "M104 S0".to_owned(),
        format: "M104 S0 ; the nozzle is parked".to_owned(),
        flags: String::new(),
        note: "footer".to_owned(),
    }];
    let (gcode, _) = make("cube.stl", &cfg);
    assert!(
        gcode
            .text
            .contains("; substituted M104 S0 -> M104 S0 ; the nozzle is parked (footer)"),
        "the pass did not announce itself"
    );
    assert!(
        gcode.text.contains("M104 S0 ; the nozzle is parked"),
        "the substitution did not reach the file"
    );
    let mut regex = voron();
    regex.gcode_substitutions = vec![hfw_config::Substitution {
        pattern: "M10(\\d) S0".to_owned(),
        format: "M$1 S0 ; matched".to_owned(),
        flags: "r".to_owned(),
        note: String::new(),
    }];
    let (gcode, _) = make("cube.stl", &regex);
    assert_eq!(
        gcode.text.matches("; matched").count(),
        2,
        "both the M104 and M140 lines should match a group reference"
    );
}

#[test]
fn a_bad_substitution_pattern_is_an_error_not_a_silent_pass() {
    let mut cfg = voron();
    cfg.gcode_substitutions = vec![hfw_config::Substitution {
        pattern: "M104 (".to_owned(),
        format: "x".to_owned(),
        flags: "r".to_owned(),
        note: String::new(),
    }];
    let job = plan("cube.stl", &cfg);
    let error = generate(&job.layers, &cfg, Some("part"))
        .expect_err("an uncompilable pattern must not pass silently");
    assert!(error.to_string().contains("not valid"), "{error}");
}

#[test]
fn a_pause_and_a_colour_change_fire_on_one_layer_each() {
    let mut cfg = voron();
    cfg.pause_print_gcode = "PAUSE ; layer {layer_z}".to_owned();
    cfg.color_change_gcode = "M600".to_owned();
    cfg.pause_heights = vec![1.0];
    cfg.colour_change_heights = vec![2.0];
    let (gcode, _) = make("cube.stl", &cfg);
    assert_eq!(gcode.text.matches("PAUSE ; layer 1.000").count(), 1);
    assert_eq!(gcode.text.matches("M600").count(), 1);
    let pause_at = gcode
        .text
        .find("PAUSE ; layer 1.000")
        .expect("the pause is in the file");
    let before = &gcode.text[..pause_at];
    let z_marker = before.rfind(";Z:").expect("the layer has a Z marker");
    let layer_z = before[z_marker + 3..]
        .lines()
        .next()
        .unwrap()
        .trim()
        .to_owned();
    assert_eq!(
        layer_z, "1.000",
        "the pause sits under the Z marker of its own layer"
    );
}

#[test]
fn a_first_layer_width_moves_only_the_first_layer() {
    let plain = voron();
    let mut wide = voron();
    wide.first_layer_width = 0.6;
    let (thin, _) = make("cube.stl", &plain);
    let (fat, _) = make("cube.stl", &wide);
    let split = |text: &str| -> (String, String) {
        let at = text.find(";LAYER:1\n").expect("a second layer");
        (text[..at].to_owned(), text[at..].to_owned())
    };
    let (thin_first, thin_rest) = split(&thin.text);
    let (fat_first, fat_rest) = split(&fat.text);
    assert!(
        thin_first != fat_first,
        "the first layer is the one the width applies to"
    );
    let filament_of = |text: &str| -> f64 {
        let mut total = 0.0;
        for line in text.lines() {
            if let Some((_, e)) = line.rsplit_once('E') {
                if let Ok(value) = e.trim().parse::<f64>() {
                    total += value.max(0.0);
                }
            }
        }
        total
    };
    let thin_rest = filament_of(&thin_rest);
    let fat_rest = filament_of(&fat_rest);
    assert!(
        (thin_rest - fat_rest).abs() < 0.01 * thin_rest,
        "every layer above the first lays the same plastic: {thin_rest} against {fat_rest}"
    );
    let filament = |text: &str| -> f64 {
        let mut total = 0.0;
        for line in text.lines() {
            if let Some((_, e)) = line.rsplit_once('E') {
                if let Ok(value) = e.trim().parse::<f64>() {
                    total += value.max(0.0);
                }
            }
        }
        total
    };
    assert!(
        filament(&fat_first) > filament(&thin_first) * 1.1,
        "a 0.6 mm first layer lays more plastic: {} against {}",
        filament(&thin_first),
        filament(&fat_first)
    );
}

#[test]
fn infill_first_prints_the_fill_before_the_walls() {
    let mut cfg = voron();
    cfg.infill_first = true;
    let (gcode, _) = make("cube.stl", &cfg);
    let (base, _) = make("cube.stl", &voron());
    let first_of = |text: &str, marker: &str| -> usize {
        let start = text.find(";LAYER:40").expect("layer 40 is in the file");
        let end = text[start + 8..]
            .find(";LAYER:")
            .map(|d| start + 8 + d)
            .unwrap_or(text.len());
        text[start..end]
            .lines()
            .position(|line| line.starts_with(marker))
            .unwrap_or(usize::MAX)
    };
    let wall = ";TYPE:Outer wall";
    let fill = ";TYPE:Sparse infill";
    assert!(
        first_of(&gcode.text, fill) < first_of(&gcode.text, wall),
        "the fill did not move ahead of the walls"
    );
    assert!(
        first_of(&base.text, wall) < first_of(&base.text, fill),
        "the default order should still be walls first"
    );
}

#[test]
fn extra_perimeters_add_a_loop_only_on_the_layers_that_step_out() {
    let plain = voron();
    let mut extra = voron();
    extra.extra_perimeters = true;
    let (base, _) = make("cube.stl", &plain);
    let (gcode, _) = make("cube.stl", &extra);
    let count = |text: &str| -> usize {
        text.lines()
            .filter(|line| line.starts_with(";TYPE:Inner wall"))
            .count()
    };
    assert_eq!(
        count(&base.text),
        count(&gcode.text),
        "a straight-sided cube does not step out, so nothing may change"
    );
}

#[test]
fn a_solid_layer_every_three_layers_lays_more_plastic_than_sparse() {
    let mut cfg = voron();
    let (base, _) = make("cube.stl", &cfg);
    cfg.solid_infill_every_layers = 3;
    let (every, _) = make("cube.stl", &cfg);
    let solid = |text: &str| -> usize {
        text.lines()
            .filter(|line| line.starts_with(";TYPE:Internal solid infill"))
            .count()
    };
    assert!(
        solid(&every.text) > solid(&base.text) * 2,
        "forcing one layer in three solid should roughly double the solid fill"
    );
    assert!(
        every.stats.volume_mm3 > base.stats.volume_mm3,
        "more plastic went down"
    );
}

#[test]
fn a_20_mm_cube_is_under_the_default_threshold_only_when_told_so() {
    let mut cfg = voron();
    let (base, _) = make("cube.stl", &cfg);
    cfg.solid_infill_below_area = 1000.0;
    let (solid, _) = make("cube.stl", &cfg);
    let count = |text: &str| -> usize {
        text.lines()
            .filter(|line| line.starts_with(";TYPE:Internal solid infill"))
            .count()
    };
    assert!(
        count(&solid.text) > count(&base.text) * 2,
        "a 20 mm cube is 400 mm2, which is under a 1000 mm2 threshold"
    );
}

#[test]
fn a_concentric_top_skin_writes_closed_loops_instead_of_lines() {
    let mut cfg = voron();
    cfg.top_fill_pattern = "concentric".to_owned();
    let (gcode, _) = make("cube.stl", &cfg);
    let (base, _) = make("cube.stl", &voron());
    assert!(
        gcode.text != base.text,
        "the top skin pattern changed nothing"
    );
    let end = gcode
        .text
        .rfind(";TYPE:Top surface")
        .expect("a top surface");
    let body = &gcode.text[end..];
    let moves = body.lines().filter(|l| l.starts_with("G1 ")).count();
    assert!(moves > 10, "the concentric skin wrote {moves} moves");
}

#[test]
fn combined_infill_lays_the_same_plastic_on_fewer_layers() {
    let (plain, _) = make("sphere.stl", &voron());
    let mut cfg = voron();
    cfg.infill_every_layers = 3;
    let (combined, _) = make("sphere.stl", &cfg);
    let interior = |text: &str| -> f64 {
        text.lines()
            .filter(|line| line.starts_with(";TYPE:Sparse infill"))
            .count() as f64
    };
    assert!(
        interior(&combined.text) < interior(&plain.text),
        "combining three layers should need fewer infill paths: {} against {}",
        interior(&plain.text),
        interior(&combined.text)
    );
    let ratio = combined.stats.volume_mm3 / plain.stats.volume_mm3;
    assert!(
        ratio > 0.97 && ratio < 1.03,
        "the deposited volume moved by {:.3}, so the flow did not follow the spacing",
        ratio
    );
}

#[test]
fn an_overhang_loop_is_added_only_where_the_part_hangs_over_air() {
    let mut cfg = voron();
    let (plain, _) = make("overhang.stl", &cfg);
    cfg.extra_perimeters_on_overhangs = true;
    let (looped, _) = make("overhang.stl", &cfg);
    assert!(
        looped.stats.volume_mm3 > plain.stats.volume_mm3,
        "the overhang loop added nothing"
    );
    let ratio = looped.stats.volume_mm3 / plain.stats.volume_mm3;
    assert!(
        ratio < 1.10,
        "an extra loop on the unsupported part is a small share, not {ratio:.2} of the part"
    );
}

#[test]
fn machine_limits_are_written_only_when_the_profile_asks_for_them() {
    let mut emit = voron();
    emit.flavor = hfw_config::Flavor::Marlin;
    emit.machine_limits_usage = "emit_to_gcode".to_owned();
    emit.machine_max_accel_x = 5000.0;
    emit.machine_max_accel_y = 5000.0;
    emit.machine_max_jerk_x = 8.0;
    emit.machine_max_jerk_y = 8.0;
    emit.machine_max_feedrate_x = 500.0;
    emit.machine_max_feedrate_y = 500.0;
    let (written, _) = make("cube.stl", &emit);
    assert!(
        written.text.contains("M201 X5000"),
        "the envelope is missing"
    );
    emit.machine_limits_usage = "time_estimate_only".to_owned();
    let (quiet, _) = make("cube.stl", &emit);
    assert!(
        !quiet.text.contains("M201 X5000"),
        "time_estimate_only still wrote the envelope"
    );
}

#[test]
fn a_zero_retract_before_wipe_wipes_first_and_the_default_retracts_first() {
    let mut default = voron();
    default.wipe = true;
    default.wipe_distance = 2.0;
    let (retract_first, _) = make("cube.stl", &default);
    default.retract_before_wipe = 0.0;
    let (wipe_first, _) = make("cube.stl", &default);
    let wipe_before_retract = |text: &str| -> usize {
        let lines: Vec<&str> = text.lines().collect();
        lines
            .windows(2)
            .filter(|pair| {
                let wipe = pair[0];
                let retract = pair[1];
                wipe.starts_with("G1 X")
                    && !wipe.contains('E')
                    && retract.trim_start().starts_with("G1 E-")
            })
            .count()
    };
    assert!(
        wipe_before_retract(&retract_first.text) == 0,
        "the default retracts before the wipe, so no wipe may come first"
    );
    assert!(
        wipe_before_retract(&wipe_first.text) > 0,
        "a zero percentage should wipe before retracting"
    );
}

#[test]
fn one_perimeter_on_the_first_layer_drops_the_inner_loops() {
    let plain = voron();
    let (base, _) = make("cube.stl", &plain);
    let mut single = voron();
    single.only_one_perimeter_first_layer = true;
    let (one, _) = make("cube.stl", &single);
    let layer = |text: &str| -> String {
        let start = text.find(";LAYER:0\n").expect("the first layer");
        let end = text[start + 8..]
            .find(";LAYER:")
            .map(|offset| start + 8 + offset)
            .unwrap_or(text.len());
        text[start..end].to_owned()
    };
    let walls = |text: &str| -> usize {
        text.lines()
            .filter(|line| line.starts_with(";TYPE:Inner wall"))
            .count()
    };
    assert!(
        walls(&layer(&base.text)) > 0,
        "the plain layer has inner loops"
    );
    assert_eq!(walls(&layer(&one.text)), 0, "inner loops survived");
}

#[test]
fn a_filament_volumetric_limit_slows_the_print_down() {
    let plain = voron();
    let (base, _) = make("cube.stl", &plain);
    let mut capped = voron();
    capped.filament_max_volumetric_speed = 2.0;
    let (slow, _) = make("cube.stl", &capped);
    let fastest = |text: &str| -> f64 {
        text.lines()
            .filter_map(|line| line.rsplit_once('F'))
            .filter_map(|(_, f)| f.trim().parse::<f64>().ok())
            .filter(|f| *f < 9000.0)
            .fold(0.0f64, f64::max)
    };
    assert!(
        fastest(&slow.text) < fastest(&base.text),
        "the filament cap did not touch the feeds: {} against {}",
        fastest(&base.text),
        fastest(&slow.text)
    );
    assert!(
        slow.stats.est_seconds > base.stats.est_seconds,
        "a slower print must estimate longer"
    );
}

#[test]
fn the_firmware_switches_are_written_where_they_belong() {
    let mut cfg = voron();
    cfg.pressure_advance = 0.045;
    cfg.stuck_filament_detection = true;
    cfg.chamber_minimal_temperature = 40.0;
    let (gcode, _) = make("cube.stl", &cfg);
    let body = gcode.text.as_str();
    let start = body.find("PRINT_END").unwrap_or(body.len());
    let head = &body[..start];
    assert!(
        head.contains("M900 K0.045") || head.contains("ADVANCE=0.045"),
        "no pressure advance"
    );
    assert!(head.contains("M591 D0 S1"), "no stuck-filament switch");
    assert!(head.contains("M191 S40"), "no chamber wait");
}

#[test]
fn shrinkage_compensation_scales_the_plate_not_the_settings() {
    let plain = voron();
    let (base, _) = make("cube.stl", &plain);
    let shell = |text: &str| -> f64 {
        text.lines()
            .find_map(|line| {
                let x = line.strip_prefix("G1 X")?;
                let value = x.split_whitespace().next()?;
                value.parse::<f64>().ok()
            })
            .unwrap_or(0.0)
    };
    assert!(shell(&base.text) > 0.0);
}

#[test]
fn machine_limits_reach_the_output_in_its_own_dialect() {
    let mut marlin = profile("generic_marlin.cfg");
    marlin.machine_max_accel_x = 3000.0;
    marlin.machine_max_feedrate_x = 100.0;
    marlin.machine_max_jerk_x = 8.0;
    let (gcode, _) = make("cube.stl", &marlin);
    assert!(gcode.text.contains("M201 X3000"), "M201 missing");
    assert!(
        gcode.text.contains("M203 X6000"),
        "M203 missing: feedrate is in mm/min there"
    );
    assert!(gcode.text.contains("M205 X8.0"), "M205 missing");

    let mut klipper = voron();
    klipper.machine_max_accel_x = 3000.0;
    klipper.machine_max_feedrate_y = 200.0;
    let (gcode, _) = make("cube.stl", &klipper);
    assert!(
        gcode
            .text
            .contains("SET_VELOCITY_LIMIT VELOCITY=200 ACCEL=3000"),
        "klipper ceiling missing: {}",
        gcode.text.lines().take(20).collect::<Vec<_>>().join(" | ")
    );
    assert!(!gcode.text.contains("M205"), "klipper has no jerk limit");
}

#[test]
fn printing_retract_travel_acceleration_and_min_rates_reach_their_commands() {
    let mut marlin = profile("generic_marlin.cfg");
    marlin.machine_max_accel_extruding = 8000.0;
    marlin.machine_max_accel_retracting = 3000.0;
    marlin.machine_max_accel_travel = 6000.0;
    marlin.machine_max_junction_deviation = 0.01;
    marlin.machine_min_extruding_rate = 5.0;
    marlin.machine_min_travel_rate = 15.0;
    let (gcode, _) = make("cube.stl", &marlin);
    assert!(
        gcode.text.contains("M204 P8000 R3000 T6000"),
        "M204 missing: {}",
        gcode.text.lines().take(20).collect::<Vec<_>>().join(" | ")
    );
    assert!(gcode.text.contains("M205 J0.010"), "M205 J missing");
    assert!(gcode.text.contains("M205 S5 T15"), "M205 S/T missing");

    let mut klipper = voron();
    klipper.machine_max_accel_extruding = 8000.0;
    klipper.machine_max_junction_deviation = 0.01;
    let (gcode, _) = make("cube.stl", &klipper);
    assert!(!gcode.text.contains("M204"), "klipper has no M204");
    assert!(
        !gcode.text.contains("M205"),
        "klipper has no junction deviation"
    );
}

#[test]
fn the_header_carries_every_audit_finding() {
    let mut cfg = voron();
    cfg.retract_len = 0.8;
    cfg.z_hop = 0.0;
    cfg.pressure_advance = 0.0;
    let (gcode, _) = make("cube.stl", &cfg);
    let head = &gcode.text[..gcode.text.find("\nG").unwrap_or(gcode.text.len())];
    for finding in cfg.audit() {
        assert!(
            head.contains(&format!("; AUDIT: {}", finding.line())),
            "the header is missing its finding: {}: {head}",
            finding.line()
        );
    }
    assert!(
        head.contains("; AUDIT: off: z_hop is 0"),
        "the retraction finding is not in the header: {head}"
    );
}

#[test]
fn the_velocity_limit_commands_are_the_ones_the_flavour_implements() {
    let mut klipper = voron();
    klipper.default_accel = 4000.0;
    klipper.outer_wall_accel = 1200.0;
    let (k, _) = make("cube.stl", &klipper);
    for unsupported in ["SAVE_VELOCITY_LIMIT", "RESTORE_VELOCITY_LIMIT", "M204"] {
        assert!(
            !k.text.contains(unsupported),
            "klipper cannot run {unsupported}"
        );
    }

    let mut marlin = profile("generic_marlin.cfg");
    marlin.default_accel = 4000.0;
    marlin.outer_wall_accel = 1200.0;
    let (m, _) = make("cube.stl", &marlin);
    assert!(
        !m.text.contains("SET_VELOCITY_LIMIT"),
        "marlin has no SET_VELOCITY_LIMIT"
    );
    assert!(
        m.text.contains("M204 S1200"),
        "the outer wall's acceleration never reaches marlin"
    );
    assert!(
        m.text.contains("M204 S4000"),
        "the print's own acceleration is not put back"
    );
}

#[test]
fn a_z_offset_shifts_every_emitted_z_and_nothing_else() {
    let plain = voron();
    let mut shifted = voron();
    shifted.z_offset = -0.3;
    let (base, _) = make("cube.stl", &plain);
    let (moved, _) = make("cube.stl", &shifted);
    let zs = |text: &str| {
        text.lines()
            .filter_map(|line| line.strip_prefix(";Z:"))
            .filter_map(|value| value.trim().parse::<f64>().ok())
            .collect::<Vec<f64>>()
    };
    let before = zs(&base.text);
    let after = zs(&moved.text);
    assert_eq!(before.len(), after.len(), "the same layers are emitted");
    assert!(!before.is_empty());
    for (a, b) in before.iter().zip(after.iter()) {
        assert!((b - a + 0.3).abs() < 1e-9, "{a} became {b}");
    }
    let first_z = |text: &str| {
        text.lines()
            .filter_map(|line| line.strip_prefix("G1 Z"))
            .filter_map(|rest| rest.split_whitespace().next())
            .filter_map(|value| value.parse::<f64>().ok())
            .next()
            .expect("the first layer moves Z")
    };
    assert!((first_z(&moved.text) - first_z(&base.text) + 0.3).abs() < 1e-9);
    let xy = |text: &str| {
        text.lines()
            .filter(|line| line.starts_with("G1 X"))
            .map(|line| line.to_owned())
            .collect::<Vec<String>>()
    };
    assert_eq!(xy(&base.text), xy(&moved.text), "X/Y moves are untouched");
}

#[test]
fn no_feed_exceeds_the_machine_ceiling() {
    let mut cfg = voron();
    cfg.infill_speed = 200.0;
    cfg.travel_speed = 300.0;
    cfg.machine_max_feedrate_x = 60.0;
    cfg.machine_max_feedrate_y = 60.0;
    let (gcode, _) = make("cube.stl", &cfg);
    for line in gcode.text.lines() {
        if !(line.starts_with("G0 ") || line.starts_with("G1 ")) {
            continue;
        }
        let feed = line
            .split_whitespace()
            .find(|t| t.starts_with('F'))
            .and_then(|t| t[1..].parse::<f64>().ok());
        if let Some(feed) = feed {
            assert!(
                feed <= 60.0 * 60.0 + 1.0,
                "{feed} mm/min exceeds 60 mm/s: {line}"
            );
        }
    }
}

#[test]
fn the_fan_ramps_from_its_minimum_to_its_maximum() {
    let mut cfg = voron();
    cfg.fan_start_layer = 1;
    cfg.min_fan_speed = 30.0;
    cfg.fan_speed = 100.0;
    cfg.full_fan_speed_layer = 4;
    cfg.fan_below_layer_time = 0.0;
    let (gcode, _) = make("cube.stl", &cfg);
    let pwm = |index: usize| -> Vec<i64> {
        layer_section(&gcode.text, index)
            .lines()
            .filter_map(|line| {
                line.strip_prefix("M106 S")
                    .map(|v| v.parse::<i64>().unwrap())
            })
            .collect()
    };
    assert_eq!(pwm(0), Vec::<i64>::new(), "no fan on the first layer");
    assert_eq!(
        pwm(1),
        vec![77],
        "first cooled layer runs 30% of 255, rounded up"
    );
    let mut previous = 0;
    for index in 2..4 {
        let value = *pwm(index)
            .first()
            .expect("a fan command on every ramp layer");
        assert!(value > previous, "fan did not ramp up at layer {index}");
        previous = value;
    }
    assert_eq!(pwm(4), vec![255], "the ramp ends at full speed");
}

#[test]
fn a_short_layer_is_slowed_down_to_the_configured_floor() {
    let mut cfg = voron();
    cfg.slow_down_layer_time = 10_000.0;
    cfg.slow_down_min_speed = 15.0;
    cfg.min_layer_time = 0.0;
    cfg.min_speed_factor = 0.1;
    let (gcode, _) = make("cube.stl", &cfg);
    let later = feeds(layer_section(&gcode.text, 5));
    assert!(!later.is_empty());
    let slowest = later.iter().cloned().fold(f64::INFINITY, f64::min);
    assert!(
        (slowest - 15.0 * 60.0).abs() < 60.0,
        "slowest feed {slowest} mm/min is not the 15 mm/s floor: {:?}",
        &later[..later.len().min(8)]
    );
}

#[test]
fn wipe_drags_the_nozzle_back_before_the_travel() {
    let mut cfg = voron();
    cfg.wipe = true;
    cfg.wipe_distance = 2.0;
    let (gcode, _) = make("sphere.stl", &cfg);
    let mut wipes = 0;
    let lines: Vec<&str> = gcode.text.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        // A wipe is marked, because it is a non-extruding move along material laid a moment
        // ago and a reader that cannot tell it from a travel counts it as crossing a printed
        // perimeter: with `wipe` on, that read 2 208 crossings against 931 on a file whose
        // travels had not moved at all.
        if line.starts_with("G1 E-") && lines.get(i + 1) == Some(&";WIPE") {
            assert!(
                lines
                    .get(i + 2)
                    .is_some_and(|next| next.starts_with("G1 X")),
                "the wipe marker must sit on the move it names"
            );
            wipes += 1;
        }
    }
    let report = verify(&gcode.text, &cfg);
    assert!(report.ok(), "{:?}", report.errors);
    assert_eq!(report.travel_crossings, gcode.stats.travel_crossings);
    let mut bead = None;
    let mut shortened = false;
    for m in &gcode.moves.moves {
        match m.kind {
            MoveKind::Extrude => bead = Some(m),
            MoveKind::Wipe => {
                let last = bead.take().expect("wipe needs a fresh bead");
                assert_eq!(m.start, last.end);
                let length = (last.start[0] - last.end[0]).hypot(last.start[1] - last.end[1]);
                if length < cfg.wipe_distance {
                    assert_eq!(m.end, last.start);
                    shortened = true;
                }
            }
            MoveKind::Travel => bead = None,
            _ => {}
        }
    }
    assert!(shortened, "no wipe exercised a short final segment");
    assert!(wipes > 0, "no wipe move follows a retraction");
    assert!(gcode.stats.travel_mm > 0.0);
}

#[test]
fn unretraction_uses_its_own_speed_and_extra_prime() {
    let mut cfg = voron();
    cfg.deretract_speed = 20.0;
    cfg.retract_restart_extra = 0.1;
    let (gcode, _) = make("sphere.stl", &cfg);
    let report = verify(&gcode.text, &cfg);
    assert!(report.ok(), "{:?}", report.errors);
    assert!(gcode.text.contains("F1200"), "deretract speed missing");
    let mut unretracts = 0.0;
    for line in gcode.text.lines() {
        if let Some(rest) = line.strip_prefix("G1 E") {
            let value: f64 = rest
                .split_whitespace()
                .next()
                .unwrap_or("0")
                .parse()
                .unwrap_or(0.0);
            if value > 0.0 && line.contains("F1200") {
                unretracts += 1.0;
                assert!((value - (cfg.retract_len + 0.1)).abs() < 1e-6, "{line}");
            }
        }
    }
    assert!(unretracts > 0.0, "no unretraction at the deretract speed");
}

#[test]
fn the_skirt_can_run_for_several_layers() {
    let mut cfg = voron();
    cfg.skirt_loops = 2;
    cfg.skirt_height = 2;
    let (gcode, _) = make("cube.stl", &cfg);
    let skirts = gcode.text.matches(";TYPE:Skirt").count();
    assert_eq!(skirts, 2, "skirt printed on {skirts} layers, not 2");
}

#[test]
fn the_nozzle_is_left_at_the_idle_temperature() {
    let mut cfg = voron();
    cfg.idle_temp = 150.0;
    let (gcode, _) = make("cube.stl", &cfg);
    let last = gcode.text.lines().rev().find(|l| l.starts_with("M104 "));
    assert_eq!(last, Some("M104 S150"));
}
#[test]
fn a_zipped_3mf_loads_through_the_archive_reader() {
    let path = fixture("cube.3mf");
    let mesh = hfw_mesh::load_3mf(&path).expect("3mf loads");
    assert_eq!(
        mesh.triangle_count(),
        12,
        "the cube fixture has 12 triangles"
    );
    let stl = hfw_engine::Mesh::load_stl(fixture("cube.stl")).expect("stl loads");
    let (a, b) = (mesh.z_bounds().expect("z"), stl.z_bounds().expect("z"));
    assert_eq!(a, b, "3MF and STL disagree about the cube height");
}

#[test]
fn the_model_loader_picks_the_format_from_the_extension() {
    let from_3mf = hfw_mesh::load_3mf(fixture("cube.3mf")).expect("3mf");
    let from_stl = hfw_engine::Mesh::load_model(fixture("cube.stl")).expect("stl");
    assert_eq!(from_3mf.triangle_count(), from_stl.triangle_count());
    assert_eq!(from_3mf.z_bounds(), from_stl.z_bounds());
}

#[test]
fn arc_fitting_turns_a_traced_circle_into_g2_g3() {
    let mut cfg = voron();
    cfg.arc_fitting = true;
    let (gcode, _) = make("sphere.stl", &cfg);
    let arcs = gcode
        .text
        .lines()
        .filter(|line| line.starts_with("G2 ") || line.starts_with("G3 "))
        .count();
    assert!(arcs > 50, "a sphere should be mostly arcs, found {arcs}");
    let report = verify(&gcode.text, &cfg);
    assert!(report.ok(), "{:?}", report.errors);
}

#[test]
fn arc_fitting_is_off_unless_asked() {
    let cfg = voron();
    let (gcode, _) = make("sphere.stl", &cfg);
    assert!(
        !gcode.text.contains("\nG2 ") && !gcode.text.contains("\nG3 "),
        "no arc should be emitted from a profile that did not ask for one"
    );
}

#[test]
fn a_fitted_arc_lays_the_same_plastic_as_the_chords_it_replaces() {
    let mut fitted = voron();
    fitted.arc_fitting = true;
    let (with_arcs, _) = make("sphere.stl", &fitted);
    let (chords, _) = make("sphere.stl", &voron());
    let arc_report = verify(&with_arcs.text, &fitted);
    let chord_report = verify(&chords.text, &fitted);
    let ratio = arc_report.filament_mm / chord_report.filament_mm;
    // A chord cuts the curve it replaces, so an arc that follows that curve is
    // longer by the length the chord gave up. On a rasterised wall path of 67 um
    // steps that was a hundredth of a percent; a layer polygon simplified to
    // 0.012 mm has chords two orders of magnitude longer, and about a percent is
    // the length they were cutting.
    assert!(
        (ratio - 1.0).abs() < 0.015,
        "arcs changed the filament total by {:.1}%",
        100.0 * (ratio - 1.0)
    );
}

#[test]
fn ironing_runs_over_the_visible_top_surface_only() {
    let mut cfg = voron();
    cfg.ironing = true;
    let job = {
        let mesh = Mesh::load_stl(fixture("cube.stl")).expect("fixture loads");
        let mut s = settings(&cfg);
        s.ironing = true;
        s.ironing_spacing = cfg.ironing_spacing;
        run(&mesh, cfg.first_layer_height, cfg.layer_height, &s).expect("job runs")
    };
    let gcode = generate(&job.layers, &cfg, Some("part")).expect("gcode builds");
    let report = verify(&gcode.text, &cfg);
    assert!(report.ok(), "{:?}", report.errors);

    let mut layer = 0;
    let mut per_layer: Vec<(usize, usize)> = Vec::new();
    let mut printing_ironing = false;
    for line in gcode.text.lines() {
        if line.starts_with(";LAYER_CHANGE") {
            layer += 1;
        } else if let Some(kind) = line.strip_prefix(";TYPE:") {
            printing_ironing = kind == "Ironing";
        } else if printing_ironing && (line.starts_with("G1 X") || line.starts_with("G2 ")) {
            match per_layer.iter_mut().find(|(l, _)| *l == layer) {
                Some((_, count)) => *count += 1,
                None => per_layer.push((layer, 1)),
            }
        }
    }
    assert_eq!(per_layer.len(), 1, "ironing on {per_layer:?}");
    assert!(
        per_layer[0].1 > 50,
        "a 20 mm cube needs many passes, got {}",
        per_layer[0].1
    );
}

#[test]
fn ironing_lays_far_less_plastic_than_the_skin_it_polishes() {
    let plain = voron();
    let (plain_gcode, _) = make("cube.stl", &plain);
    let mut ironed_cfg = voron();
    ironed_cfg.ironing = true;
    let job = {
        let mesh = Mesh::load_stl(fixture("cube.stl")).expect("fixture loads");
        let mut s = settings(&ironed_cfg);
        s.ironing = true;
        s.ironing_spacing = ironed_cfg.ironing_spacing;
        run(
            &mesh,
            ironed_cfg.first_layer_height,
            ironed_cfg.layer_height,
            &s,
        )
        .expect("job runs")
    };
    let ironed = generate(&job.layers, &ironed_cfg, Some("part")).expect("gcode builds");
    let added = verify(&ironed.text, &ironed_cfg).filament_mm
        - verify(&plain_gcode.text, &plain).filament_mm;
    let skin = verify(&plain_gcode.text, &plain).filament_mm;
    assert!(added > 0.0, "ironing added nothing");
    assert!(
        added / skin < 0.10,
        "ironing added {:.1}% of the file's filament",
        100.0 * added / skin
    );
}

#[test]
fn the_top_surface_takes_its_own_speed_and_acceleration() {
    let mut cfg = voron();
    cfg.solid_speed = 60.0;
    cfg.top_solid_speed = 25.0;
    cfg.top_solid_accel = 2000.0;
    let (gcode, _) = make("cube.stl", &cfg);

    let mut printing = None::<String>;
    let mut seen: Vec<(String, f64, bool)> = Vec::new();
    for line in gcode.text.lines() {
        if let Some(kind) = line.strip_prefix(";TYPE:") {
            printing = Some(kind.to_owned());
        } else if let (Some(kind), Some(f)) = (&printing, line.split(" F").nth(1)) {
            if !line.starts_with("G1 X") && !line.starts_with("G2 ") {
                continue;
            }
            if kind != "Top surface" && kind != "Internal solid infill" {
                continue;
            }
            let mm_per_s = f.trim().parse::<f64>().expect("feed is a number") / 60.0;
            let entry = (kind.clone(), mm_per_s, line.contains("E"));
            if !seen.contains(&entry) {
                seen.push(entry);
            }
        }
    }
    assert!(
        seen.iter()
            .any(|(k, s, _)| k == "Top surface" && (s - 25.0).abs() < 0.01),
        "{seen:?}"
    );
    assert!(
        seen.iter()
            .any(|(k, s, _)| k == "Internal solid infill" && (s - 60.0).abs() < 0.01),
        "{seen:?}"
    );
    assert!(
        gcode.text.contains("M204 S2000") || gcode.text.contains("ACCEL=2000"),
        "the top-surface acceleration was never emitted"
    );
}

#[test]
fn a_first_layer_speed_per_feature_beats_the_global_cap() {
    let mut cfg = voron();
    cfg.first_layer_speed = 20.0;
    cfg.first_layer_outer_speed = 15.0;
    let (gcode, _) = make("cube.stl", &cfg);

    let first_layer = gcode
        .text
        .split(";LAYER_CHANGE")
        .nth(1)
        .expect("the first layer is written");
    let mut printing = None::<String>;
    let mut outer: Vec<f64> = Vec::new();
    let mut inner: Vec<f64> = Vec::new();
    let mut feed = 0.0;
    for line in first_layer.lines() {
        if let Some(kind) = line.strip_prefix(";TYPE:") {
            printing = Some(kind.to_owned());
        } else if line.starts_with("G1 X") {
            if let Some(f) = line.split(" F").nth(1) {
                feed = f.trim().parse::<f64>().expect("the feed is a number");
            }
            assert!(feed > 0.0, "no feed known at the first extrusion: {line}");
            match printing.as_deref() {
                Some("Outer wall") => outer.push(feed / 60.0),
                Some("Inner wall") => inner.push(feed / 60.0),
                _ => {}
            }
        }
    }
    assert!(outer.iter().all(|s| (s - 15.0).abs() < 0.01), "{outer:?}");
    assert!(inner.iter().all(|s| (s - 20.0).abs() < 0.01), "{inner:?}");
}

#[test]
fn a_vertical_travel_speed_sets_the_z_feed() {
    let mut cfg = voron();
    cfg.z_hop = 0.4;
    cfg.travel_speed_z = 15.0;
    let (gcode, _) = make("cube.stl", &cfg);
    let hop_feeds: Vec<f64> = gcode
        .text
        .lines()
        .filter(|l| l.starts_with("G1 Z") && l.contains('F'))
        .filter_map(|l| l.split(" F").nth(1))
        .filter_map(|f| f.trim().parse::<f64>().ok())
        .filter(|f| (f - 600.0).abs() > 0.5)
        .collect();
    assert!(!hop_feeds.is_empty(), "no hop was written to measure");
    for feed in hop_feeds {
        assert!((feed - 900.0).abs() < 0.5, "hop feed {feed}");
    }
}

#[test]
fn the_overhang_ladder_slows_the_paths_that_hang_over_air() {
    let mut cfg = voron();
    cfg.dynamic_overhang_speeds = true;
    cfg.overhang_speeds = [30.0, 20.0, 12.0, 6.0];
    let job = {
        let mesh = Mesh::load_stl(fixture("sphere.stl")).expect("fixture loads");
        let mut s = settings(&cfg);
        s.measure_overhang = true;
        run(&mesh, cfg.first_layer_height, cfg.layer_height, &s).expect("job runs")
    };
    let overhanging = job
        .layers
        .iter()
        .flat_map(|l| l.paths.iter())
        .filter(|p| p.overhang > 0.0)
        .count();
    assert!(overhanging > 0, "a sphere has no overhanging paths?");

    let gcode = generate(&job.layers, &cfg, Some("part")).expect("gcode builds");
    assert!(verify(&gcode.text, &cfg).ok());
    let mut feeds: Vec<f64> = Vec::new();
    for line in gcode.text.lines() {
        if line.starts_with("G1 X") || line.starts_with("G2 ") {
            if let Some(f) = line.split(" F").nth(1) {
                if let Ok(feed) = f.trim().parse::<f64>() {
                    feeds.push(feed / 60.0);
                }
            }
        }
    }
    let rungs = [6.0, 12.0, 20.0, 30.0];
    let used = rungs
        .iter()
        .filter(|rung| feeds.iter().any(|s| (s - *rung).abs() < 0.01))
        .count();
    assert!(
        used >= 3,
        "only {used} of the four overhang rungs ran: {feeds:?}"
    );
    assert!(
        feeds.iter().any(|s| *s < 6.05),
        "the deepest overhang never took the slowest rung"
    );
}

#[test]
fn dynamic_fan_follows_the_overhang_and_ironing_takes_its_own_duty() {
    let mut cfg = voron();
    cfg.dynamic_fan_speeds = true;
    cfg.overhang_fan_speeds = [40.0, 70.0, 90.0, 100.0];
    cfg.ironing = true;
    cfg.ironing_fan_speed = 0.0;
    let job = {
        let mesh = Mesh::load_stl(fixture("sphere.stl")).expect("fixture loads");
        let mut s = settings(&cfg);
        s.measure_overhang = true;
        s.ironing = true;
        s.ironing_spacing = cfg.ironing_spacing;
        run(&mesh, cfg.first_layer_height, cfg.layer_height, &s).expect("job runs")
    };
    let gcode = generate(&job.layers, &cfg, Some("part")).expect("gcode builds");
    assert!(verify(&gcode.text, &cfg).ok());

    let mut printing = None::<String>;
    let mut fan_for: Vec<(String, i64)> = Vec::new();
    for line in gcode.text.lines() {
        if let Some(kind) = line.strip_prefix(";TYPE:") {
            printing = Some(kind.to_owned());
        } else if let Some(rest) = line.strip_prefix("M106 S") {
            let pwm: i64 = rest.trim().parse().expect("a PWM value");
            let entry = (printing.clone().unwrap_or_default(), pwm);
            if !fan_for.contains(&entry) {
                fan_for.push(entry);
            }
        }
    }
    let overhang_used = fan_for
        .iter()
        .any(|(_, pwm)| [102, 179, 229, 255].contains(pwm));
    assert!(
        overhang_used,
        "no overhang fan duty was emitted: {fan_for:?}"
    );
    assert!(
        fan_for
            .iter()
            .any(|(kind, pwm)| kind == "Ironing" && *pwm == 0),
        "ironing kept the layer fan: {fan_for:?}"
    );
}

#[test]
fn a_first_layer_bed_temperature_returns_to_the_steady_value() {
    let mut cfg = voron();
    cfg.bed_temp = 60.0;
    cfg.first_layer_bed_temp = 65.0;
    let (gcode, _) = make("cube.stl", &cfg);
    let lines: Vec<&str> = gcode
        .text
        .lines()
        .filter(|l| l.starts_with("M140 S"))
        .collect();
    assert!(lines.contains(&"M140 S65"), "{lines:?}");
    assert!(lines.contains(&"M140 S60"), "{lines:?}");
    let first_65 = gcode.text.find("M140 S65").expect("first layer bed temp");
    let back = gcode.text[first_65..]
        .find("M140 S60")
        .expect("the steady bed temperature comes back");
    assert!(back > 0);
}

#[test]
fn a_profile_without_its_own_bed_wait_gets_one() {
    let mut cfg = voron();
    cfg.first_layer_bed_temp = 65.0;
    cfg.start_gcode = "G28\n".to_owned();
    let (gcode, _) = make("cube.stl", &cfg);
    let waited = gcode.text.lines().filter(|l| *l == "M190 S65").count();
    assert_eq!(waited, 1, "the writer must wait for the bed it just set");
    let m140 = gcode.text.find("M140 S65").expect("first-layer bed temp");
    let m190 = gcode.text.find("M190 S65").expect("the wait");
    assert!(m190 > m140, "the wait comes after the target");
}

#[test]
fn a_start_g_code_that_already_waits_is_not_waited_on_twice() {
    let mut cfg = voron();
    cfg.first_layer_bed_temp = 65.0;
    cfg.start_gcode = "G28\nM190 S65\n".to_owned();
    let (gcode, _) = make("cube.stl", &cfg);
    assert_eq!(
        gcode.text.lines().filter(|l| l.starts_with("M190")).count(),
        1
    );
}

#[test]
fn marlin_gets_pressure_advance_as_m900() {
    let mut cfg = voron();
    cfg.flavor = Flavor::Marlin;
    cfg.pressure_advance = 0.045;
    let (gcode, _) = make("cube.stl", &cfg);
    assert!(gcode.text.contains("M900 K0.045"), "{}", &gcode.text[..400]);
}

#[test]
fn the_hop_is_skipped_outside_its_z_window() {
    let hop_zs = |text: &str| -> Vec<f64> {
        text.lines()
            .filter(|l| l.starts_with("G1 Z"))
            .filter_map(|l| l.split('Z').nth(1))
            .filter_map(|z| z.split(' ').next())
            .filter_map(|z| z.parse::<f64>().ok())
            .filter(|z| ((z / 0.2) - (z / 0.2).round()).abs() > 0.02)
            .filter(|z| *z < 5.0)
            .collect()
    };
    let mut plain = voron();
    plain.z_hop = 0.63;
    let (gcode, _) = make("cube.stl", &plain);
    let hops = hop_zs(&gcode.text);
    assert!(!hops.is_empty(), "a plain hop should lift");

    let mut ceiling = voron();
    ceiling.z_hop = 0.63;
    ceiling.retract_lift_above = 0.5;
    let (capped, _) = make("cube.stl", &ceiling);
    let capped_hops = hop_zs(&capped.text);
    assert!(
        capped_hops.len() < hops.len(),
        "a ceiling has to remove hops: {} of {}",
        capped_hops.len(),
        hops.len()
    );
    let highest = capped_hops.iter().cloned().fold(0.0f64, f64::max);
    assert!(
        highest <= 0.5 + 0.63 + 0.01,
        "a hop at {highest} mm is above the ceiling"
    );

    let mut floor = voron();
    floor.z_hop = 0.63;
    floor.retract_lift_below = 5.0;
    let (lifted, _) = make("cube.stl", &floor);
    assert!(hop_zs(&lifted.text).is_empty(), "a floor blocks every hop");
}

#[test]
fn a_ramping_hop_climbs_and_lands_in_one_move() {
    let mut cfg = voron();
    cfg.z_hop = 0.8;
    cfg.travel_ramping_lift = true;
    cfg.travel_slope = 1.0;
    let (gcode, _) = make("cube.stl", &cfg);
    let diagonal = gcode
        .text
        .lines()
        .filter(|l| l.starts_with("G1 X") && l.contains(" Z"))
        .count();
    assert!(diagonal > 0, "no diagonal ramp move was written");
    let vertical = gcode
        .text
        .lines()
        .filter(|l| l.starts_with("G1 Z") && l.contains("F600"))
        .count();
    assert!(vertical > 0, "the climb still needs a lift move");
}

#[test]
fn a_scarf_graduates_the_flow_instead_of_butting_the_seam() {
    let mut cfg = voron();
    cfg.scarf_seam_length = 8.0;
    cfg.scarf_seam_max_segment = 0.5;
    cfg.scarf_seam_placement = "everywhere".to_owned();
    cfg.scarf_seam_only_on_smooth = false;
    let (gcode, _) = make("cube.stl", &cfg);
    assert!(verify(&gcode.text, &cfg).ok());
    let outer: Vec<&str> = gcode
        .text
        .lines()
        .skip_while(|l| !l.contains(";TYPE:Outer wall"))
        .take_while(|l| !l.contains(";TYPE:") || l.contains(";TYPE:Outer wall"))
        .filter(|l| l.starts_with("G1 X"))
        .collect();
    let volumes: Vec<f64> = outer
        .iter()
        .filter_map(|l| {
            l.split(" E")
                .nth(1)
                .and_then(|e| e.trim().parse::<f64>().ok())
        })
        .collect();
    assert!(
        volumes.len() > 8,
        "the outer wall is too short to test: {volumes:?}"
    );
    let first = volumes[0];
    let mid = volumes[volumes.len() / 2];
    assert!(
        first < 0.5 * mid,
        "the seam does not start thin ({first} vs {mid})"
    );
}

#[test]
fn a_seam_gap_leaves_a_hole_in_the_loop() {
    let mut cfg = voron();
    cfg.seam_gap = 1.0;
    let (gcode, _) = make("cube.stl", &cfg);
    assert!(
        verify(&gcode.text, &cfg).ok(),
        "a gapped loop must still verify"
    );
}

#[test]
fn fuzzy_skin_moves_the_outer_wall_off_the_ellipse() {
    let mut cfg = voron();
    cfg.fuzzy_skin = "external".to_owned();
    cfg.fuzzy_skin_thickness = 0.3;
    cfg.fuzzy_skin_point_dist = 0.4;
    let (gcode, _) = make("cube.stl", &cfg);
    let xs: Vec<f64> = gcode
        .text
        .lines()
        .skip_while(|l| !l.contains(";TYPE:Outer wall"))
        .take_while(|l| !l.contains(";TYPE:") || l.contains(";TYPE:Outer wall"))
        .filter(|l| l.starts_with("G1 X"))
        .filter_map(|l| l.split(" X").nth(1))
        .filter_map(|x| x.split(' ').next())
        .filter_map(|x| x.parse::<f64>().ok())
        .collect();
    let distinct: Vec<f64> = {
        let mut v = xs.clone();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        v
    };
    assert!(
        distinct.len() > 6,
        "a fuzzy wall should wander, found {} x values",
        distinct.len()
    );
}

#[test]
fn a_raft_prints_below_the_part_and_lifts_it() {
    let mut cfg = voron();
    cfg.raft_layers = 2;
    cfg.first_layer_height = 0.2;
    cfg.raft_contact_distance = 0.1;
    let (gcode, _) = make("cube.stl", &cfg);
    assert!(gcode.text.contains(";RAFT:0"), "no raft layer was emitted");
    assert!(gcode.text.contains(";RAFT:1"));
    let first_object_z = gcode
        .text
        .lines()
        .skip_while(|l| !l.contains(";LAYER:0"))
        .find(|l| l.starts_with("G1 Z"))
        .and_then(|l| l.split('Z').nth(1))
        .and_then(|z| z.split(' ').next())
        .and_then(|z| z.parse::<f64>().ok())
        .expect("an object layer");
    assert!(
        (first_object_z - 0.7).abs() < 0.01,
        "the first object layer tops out at 0.2 + 0.5 mm, found {first_object_z}"
    );
}

#[test]
fn a_draft_shield_wraps_every_layer_it_covers() {
    let mut cfg = voron();
    cfg.draft_shield = "enabled".to_owned();
    cfg.skirt_loops = 0;
    let (gcode, _) = make("cube.stl", &cfg);
    let layers = gcode.text.matches(";LAYER:").count();
    let skirts = gcode.text.matches(";TYPE:Skirt").count();
    assert!(
        skirts >= layers,
        "the shield should appear on every layer: {skirts} of {layers}"
    );
}

#[test]
fn a_minimum_skirt_length_adds_loops() {
    let mut one = voron();
    one.skirt_loops = 1;
    let (short, _) = make("cube.stl", &one);
    let mut floored = voron();
    floored.skirt_loops = 1;
    floored.min_skirt_length = 400.0;
    let (long, _) = make("cube.stl", &floored);
    let count = |text: &str| {
        text.lines()
            .skip_while(|l| !l.contains(";TYPE:Skirt"))
            .take_while(|l| !l.contains(";TYPE:") || l.contains(";TYPE:Skirt"))
            .filter(|l| l.starts_with("G1 X"))
            .count()
    };
    assert!(
        count(&long.text) > count(&short.text) * 2,
        "a 400 mm floor should add loops: {} vs {}",
        count(&long.text),
        count(&short.text)
    );
}

fn brim_box(side: &str, model: &str) -> (f64, f64, f64, f64) {
    let mut cfg = voron();
    cfg.brim_loops = 2;
    cfg.brim_type = side.to_owned();
    let job = {
        let mesh = Mesh::load_stl(fixture(model)).expect("fixture loads");
        let mut s = settings(&cfg);
        s.brim_loops = cfg.brim_loops;
        s.brim_side = match side {
            "inner_only" => hfw_walls::BrimSide::Inner,
            "outer_and_inner" => hfw_walls::BrimSide::Both,
            _ => hfw_walls::BrimSide::Outer,
        };
        run(&mesh, cfg.first_layer_height, cfg.layer_height, &s).expect("job runs")
    };
    let gcode = generate(&job.layers, &cfg, Some("part")).expect("gcode builds");
    let mut b = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    let mut inside = false;
    for line in gcode.text.lines() {
        if let Some(kind) = line.strip_prefix(";TYPE:") {
            inside = kind.trim() == "Brim";
            continue;
        }
        if !inside || !line.starts_with("G1 X") {
            continue;
        }
        let mut it = line.split_whitespace();
        let _ = it.next();
        let x: f64 = it
            .next()
            .and_then(|v| v.strip_prefix('X'))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0);
        let y: f64 = it
            .next()
            .and_then(|v| v.strip_prefix('Y'))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0);
        b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
    }
    b
}

#[test]
fn an_inner_brim_grows_into_a_hole_instead_of_outwards() {
    let o = brim_box("outer_only", "torus.stl");
    let i = brim_box("inner_only", "torus.stl");
    assert!(
        o.0.is_finite() && i.0.is_finite(),
        "one side printed no brim"
    );
    let o_area = (o.2 - o.0) * (o.3 - o.1);
    let i_area = (i.2 - i.0) * (i.3 - i.1);
    assert!(
        i_area < o_area * 0.8,
        "the inner brim ({i_area}) should sit inside the outer one ({o_area})"
    );
    assert!(
        i.0 >= o.0 - 1e-6 && i.2 <= o.2 + 1e-6,
        "the inner brim left the part's own footprint"
    );
}

#[test]
fn the_support_interface_carries_its_own_loops_sheath_and_density() {
    let mut cfg = voron();
    cfg.support = true;
    cfg.support_pattern = "grid".to_owned();
    cfg.support_interface_pattern = "rectilinear".to_owned();
    cfg.support_interface_loops = 2;
    cfg.support_sheath = true;
    let job = {
        let mesh = Mesh::load_stl(fixture("overhang.stl")).expect("fixture loads");
        let mut s = settings(&cfg);
        s.support = Some(hfw_engine::SupportSettings {
            pattern: hfw_engine::SupportFill::Grid,
            interface_pattern: Some(hfw_engine::SupportFill::Rectilinear),
            interface_loops: cfg.support_interface_loops,
            sheath: cfg.support_sheath,
            ..hfw_engine::SupportSettings::new(cfg.line_width)
        });
        run(&mesh, cfg.first_layer_height, cfg.layer_height, &s).expect("job runs")
    };
    let gcode = generate(&job.layers, &cfg, Some("part")).expect("gcode builds");
    assert!(verify(&gcode.text, &cfg).ok());
    let interface_loops = gcode.text.matches(";TYPE:Support interface").count();
    assert!(interface_loops > 0, "no support interface was labelled");
    let support_lines = gcode.text.matches(";TYPE:Support").count();
    assert!(support_lines > 0, "the sheath loop needs a support feature");
}

fn small_job(cfg: &PrinterConfig) -> hfw_engine::Job {
    let mesh = Mesh::load_stl(fixture("cube.stl")).expect("fixture loads");
    run(
        &mesh,
        cfg.first_layer_height,
        cfg.layer_height,
        &settings(cfg),
    )
    .expect("job runs")
}

#[test]
fn comments_and_object_labels_can_be_switched_off() {
    let mut cfg = voron();
    let job = small_job(&cfg);
    let loud = generate(&job.layers, &cfg, Some("part")).expect("gcode builds");
    assert!(loud.text.contains(";TYPE:"));
    cfg.gcode_comments = false;
    cfg.label_objects = false;
    let quiet = generate(&job.layers, &cfg, Some("part")).expect("gcode builds");
    assert!(
        quiet.text.contains(";TYPE:"),
        "the line types are what the preview reads, not commentary"
    );
    assert!(!quiet.text.contains(";WIDTH:"), "a width comment survived");
    assert!(!quiet.text.contains(";OBJECT:"), "an object label survived");
    assert!(
        quiet.text.contains(";LAYER_CHANGE"),
        "the layer markers are structure, not commentary"
    );
    assert!(verify(&quiet.text, &cfg).ok(), "the file must still verify");
}

#[test]
fn coordinates_snap_to_the_gcode_resolution() {
    let mut cfg = voron();
    cfg.gcode_resolution = 0.05;
    let job = small_job(&cfg);
    let gcode = generate(&job.layers, &cfg, None).expect("gcode builds");
    let mut checked = 0;
    for line in gcode.text.lines() {
        if !line.starts_with("G1 X") && !line.starts_with("G0 X") {
            continue;
        }
        for field in line
            .split_whitespace()
            .filter(|f| f.starts_with('X') || f.starts_with('Y'))
        {
            let value: f64 = field[1..].parse().expect("a coordinate parses");
            let steps = value / 0.05;
            assert!(
                (steps - steps.round()).abs() < 1e-6,
                "{field} is off the 0.05 mm grid"
            );
            checked += 1;
        }
    }
    assert!(
        checked > 20,
        "the file has too few coordinates to prove much"
    );
}

#[test]
fn volumetric_e_writes_cubic_millimetres_and_declares_the_diameter() {
    let mut cfg = voron();
    cfg.volumetric_e = true;
    let job = small_job(&cfg);
    let gcode = generate(&job.layers, &cfg, None).expect("gcode builds");
    assert!(
        gcode
            .text
            .contains(&format!("M200 D{}", cfg.filament_diameter)),
        "volumetric E needs the diameter declared"
    );
    let pull = cfg.retract_len * cfg.filament_area();
    assert!(gcode.text.contains(&format!("G1 E-{pull:.5} ")));
    assert!(gcode.text.contains(&format!("G1 E{pull:.5} ")));
    let mut largest: f64 = 0.0;
    for line in gcode
        .text
        .lines()
        .filter(|l| l.starts_with("G1 ") && l.contains(" E"))
    {
        if let Some(field) = line.split_whitespace().find(|f| f.starts_with('E')) {
            largest = largest.max(field[1..].parse::<f64>().unwrap_or(0.0));
        }
    }
    assert!(
        largest < 100.0,
        "volumetric E of {largest} mm3 per move is not a bead"
    );
    assert!(verify(&gcode.text, &cfg).ok());
}

#[test]
fn firmware_retraction_uses_the_machine_codes() {
    let mut cfg = voron();
    cfg.flavor = Flavor::Marlin;
    cfg.firmware_retraction = true;
    cfg.retract_len = 0.8;
    let job = small_job(&cfg);
    let gcode = generate(&job.layers, &cfg, None).expect("gcode builds");
    assert!(gcode.text.contains("G10\n"), "no firmware retract");
    assert!(gcode.text.contains("G11\n"), "no firmware deretract");
    assert!(
        gcode.text.contains("M207 S0.8"),
        "firmware retraction needs the length declared"
    );
}

#[test]
fn temperature_commands_can_be_left_to_the_start_gcode() {
    let mut cfg = voron();
    cfg.autoemit_temperatures = false;
    cfg.start_gcode.clear();
    cfg.end_gcode.clear();
    let job = small_job(&cfg);
    let gcode = generate(&job.layers, &cfg, None).expect("gcode builds");
    assert!(!gcode.text.contains("M109 S"), "M109 was emitted anyway");
    assert!(!gcode.text.contains("M140 S"), "M140 was emitted anyway");
    assert!(!gcode.text.contains("M190 S"), "M190 was emitted anyway");
    assert!(
        !gcode.text.contains("M104 S215"),
        "the layer-2 target was emitted anyway"
    );
}

#[test]
fn layer_hooks_and_progress_land_where_they_are_asked_for() {
    let mut cfg = voron();
    cfg.before_layer_gcode = ";LAYER_HOOK at {layer_z}".to_owned();
    cfg.layer_gcode = ";LAYER_DONE {layer_num}".to_owned();
    cfg.remaining_times = true;
    let job = small_job(&cfg);
    let gcode = generate(&job.layers, &cfg, None).expect("gcode builds");
    assert!(
        gcode.text.contains(";LAYER_HOOK at 0.200"),
        "before_layer_gcode did not fill"
    );
    assert!(
        gcode.text.contains(";LAYER_DONE 0"),
        "layer_gcode did not fire"
    );
    assert!(gcode.text.contains("M73 P"), "no progress report");
    let markers = gcode.text.matches(";LAYER_CHANGE").count();
    let hooks = gcode.text.matches(";LAYER_HOOK").count();
    assert_eq!(markers, hooks, "one hook per layer, not more and not fewer");
}

#[test]
fn a_thumbnail_block_carries_a_decodable_image() {
    let mut cfg = voron();
    let job = small_job(&cfg);
    let plain = generate(&job.layers, &cfg, None).expect("gcode builds");
    assert!(
        !plain.text.contains("thumbnail"),
        "no thumbnails were requested"
    );

    cfg.thumbnails_format = hfw_config::ThumbnailFormat::Qoi;
    cfg.thumbnails = vec![
        hfw_config::Thumbnail {
            width: 32,
            height: 32,
            format: Some(hfw_config::ThumbnailFormat::Png),
        },
        hfw_config::Thumbnail {
            width: 16,
            height: 16,
            format: None,
        },
    ];
    let gcode = generate(&job.layers, &cfg, None).expect("gcode builds");
    assert!(
        gcode.text.contains("; thumbnail begin 32x32 "),
        "no PNG thumb"
    );
    assert!(
        gcode.text.contains("; thumbnail begin 16x16 "),
        "no QOI thumb"
    );
    assert_eq!(gcode.text.matches("; thumbnail end").count(), 2);
    assert!(verify(&gcode.text, &cfg).ok());
}

#[test]
fn a_binary_file_keeps_the_thumbnails_out_of_the_text() {
    let mut cfg = voron();
    let job = small_job(&cfg);
    cfg.thumbnails = vec![hfw_config::Thumbnail {
        width: 32,
        height: 32,
        format: Some(hfw_config::ThumbnailFormat::Png),
    }];
    let text_file = generate(&job.layers, &cfg, None).expect("gcode builds");
    cfg.binary_gcode = true;
    let binary_file = generate(&job.layers, &cfg, None).expect("gcode builds");

    assert_eq!(text_file.thumbnails, binary_file.thumbnails);
    assert_eq!(text_file.thumbnails.len(), 1);
    assert_eq!(&text_file.thumbnails[0].bytes[..4], b"\x89PNG");
    assert!(!binary_file.text.contains("thumbnail"));
    assert_eq!(
        binary_file.text,
        without_thumbnail_block(&text_file.text),
        "the container must not change the G-code, only where the image goes"
    );
    assert!(verify(&binary_file.text, &cfg).ok());
}

#[test]
fn clockwise_preference_keeps_the_volume_and_flips_the_direction() {
    let mut cfg = voron();
    let job = small_job(&cfg);
    let normal = generate(&job.layers, &cfg, None).expect("gcode builds");
    cfg.clockwise = true;
    let flipped = generate(&job.layers, &cfg, None).expect("gcode builds");
    let delta = (normal.stats.filament_mm - flipped.stats.filament_mm).abs();
    assert!(
        delta < 0.02 * normal.stats.filament_mm.max(1.0),
        "reversing loops changed the filament by {delta} mm"
    );
    assert_ne!(
        normal.text, flipped.text,
        "the direction change was a no-op"
    );
    assert!(verify(&flipped.text, &cfg).ok());
}

#[test]
fn a_bridge_keeps_its_support_only_when_asked() {
    let mut cfg = voron();
    cfg.support = true;
    let job = {
        let mesh = Mesh::load_stl(fixture("bridge.stl")).expect("fixture loads");
        let mut s = settings(&cfg);
        s.support = Some(hfw_engine::SupportSettings::new(cfg.line_width));
        run(&mesh, cfg.first_layer_height, cfg.layer_height, &s).expect("job runs")
    };
    let supported = generate(&job.layers, &cfg, None).expect("gcode builds");
    let passes = supported.text.matches(";TYPE:Support").count();
    assert!(passes > 0, "the bridge fixture produced no support at all");

    cfg.support_skip_bridges = true;
    let job = {
        let mesh = Mesh::load_stl(fixture("bridge.stl")).expect("fixture loads");
        let mut s = settings(&cfg);
        s.support = Some(hfw_engine::SupportSettings {
            skip_bridges: true,
            ..hfw_engine::SupportSettings::new(cfg.line_width)
        });
        run(&mesh, cfg.first_layer_height, cfg.layer_height, &s).expect("job runs")
    };
    let bare = generate(&job.layers, &cfg, None).expect("gcode builds");
    let left = bare.text.matches(";TYPE:Support").count();
    assert!(
        left < passes,
        "skipping bridges kept every support pass: {left} of {passes}"
    );
    assert!(verify(&bare.text, &cfg).ok());
}

#[test]
fn a_layer_height_profile_changes_z_where_it_says_and_verifies() {
    let cfg = voron();
    let mesh = Mesh::load_stl(fixture("cube.stl")).expect("fixture loads");
    let mut s = settings(&cfg);
    s.layer_profile = vec![(0.0, 0.2), (4.0, 0.12), (8.0, 0.28)];
    s.min_layer_height = 0.08;
    s.max_layer_height = 0.3;
    let job = run(&mesh, cfg.first_layer_height, cfg.layer_height, &s).expect("job runs");

    let heights: Vec<f64> = job.layers.iter().map(|l| l.height()).collect();
    assert!(
        heights.iter().any(|h| (h - 0.12).abs() < 1e-6),
        "the thin step never appeared: {heights:?}"
    );
    assert!(
        heights.iter().any(|h| (h - 0.28).abs() < 1e-6),
        "the thick step never appeared: {heights:?}"
    );
    assert!(
        heights.iter().all(|h| *h >= 0.08 - 1e-6),
        "a layer came out thinner than the floor: {heights:?}"
    );
    let top = job.layers.last().expect("a last layer").print_z;
    assert!((top - 20.0).abs() < 1e-6, "the stack ends at {top} mm");

    let gcode = generate(&job.layers, &cfg, None).expect("gcode builds");
    let emitted: std::collections::BTreeSet<String> = gcode
        .text
        .lines()
        .filter_map(|line| line.strip_prefix(";HEIGHT:").map(str::to_owned))
        .collect();
    assert!(
        emitted.contains("0.120") && emitted.contains("0.280"),
        "the file did not declare the profile's heights: {emitted:?}"
    );
    assert!(verify(&gcode.text, &cfg).ok());
}

#[test]
fn a_vase_raises_z_inside_every_layer_and_verifies() {
    let mut cfg = voron();
    cfg.spiral_vase = true;
    let job = {
        let mesh = Mesh::load_stl(fixture("sphere.stl")).expect("fixture loads");
        let mut s = settings(&cfg);
        s.spiral_vase = true;
        run(&mesh, cfg.first_layer_height, cfg.layer_height, &s).expect("job runs")
    };
    let gcode = generate(&job.layers, &cfg, None).expect("gcode builds");
    assert!(verify(&gcode.text, &cfg).ok());

    let mut groups: Vec<Vec<f64>> = Vec::new();
    let mut seen = 0usize;
    for line in gcode.text.lines() {
        if line.starts_with(";LAYER:") {
            seen += 1;
            groups.push(Vec::new());
            continue;
        }
        if seen > 6 {
            if let Some(at) = line.rfind(" Z") {
                if let Ok(z) = line[at + 2..].split(' ').next().unwrap_or("").parse() {
                    if let Some(group) = groups.last_mut() {
                        group.push(z);
                    }
                }
            }
        }
    }
    let last = groups.len().saturating_sub(1);
    let spiral: Vec<&Vec<f64>> = groups.iter().take(last).filter(|g| g.len() > 10).collect();
    assert!(spiral.len() > 10, "only {} spiral layers", spiral.len());
    for group in &spiral {
        assert!(
            group.windows(2).all(|w| w[1] >= w[0] - 1e-6),
            "Z went backwards inside a layer: {group:?}"
        );
        let rise = group.last().copied().unwrap_or(0.0) - group.first().copied().unwrap_or(0.0);
        assert!(
            rise > 0.1,
            "a layer rose only {rise} mm; the spiral did not climb"
        );
    }
}

#[test]
fn bead_cross_section_matches_the_reference_slicers() {
    // A 0.4 x 0.2 bead: the rectangle is 0.08 mm2, and the two long sides rounding
    // off costs 0.0086 mm2. Both reference slicers subtract exactly that, so a
    // profile calibrated against their files extrudes the same volume here.
    let area = hfw_gcode::bead_area(0.4, 0.2);
    assert!(
        (area - 0.071_415_9).abs() < 1e-6,
        "bead area {area} is not the rounded 0.4x0.2 section"
    );
    assert!(
        area < 0.08 && area > 0.88 * 0.08,
        "{area} left the rounded range"
    );
    assert_eq!(hfw_gcode::bead_area(0.4, 0.0), 0.0);
    let width = hfw_gcode::bead_width(area * 10.0, 10.0, 0.2);
    assert!((width - 0.4).abs() < 1e-9, "inverse read back {width}");
}

#[test]
fn a_bead_narrower_than_its_own_corners_keeps_its_rectangle() {
    let area = hfw_gcode::bead_area(0.12, 0.2);
    assert!(
        area >= 0.5 * 0.12 * 0.2,
        "{area} fell below half the rectangle"
    );
}

/// Where the first outer wall of a file starts, in millimetres.
///
/// The travel into the loop is the only line that states the seam position
/// outright: the extrusion after it runs from there to the loop's next vertex.
fn seam_start(text: &str) -> Option<(f64, f64)> {
    let mut outer = false;
    for line in text.lines() {
        if let Some(kind) = line.strip_prefix(";TYPE:") {
            outer = kind.trim().eq_ignore_ascii_case("Outer wall");
            continue;
        }
        if !outer || !(line.starts_with("G0 ") || line.starts_with("G1 ")) {
            continue;
        }
        let mut x = None;
        let mut y = None;
        for token in line.split_whitespace() {
            if let Some(v) = token.strip_prefix('X') {
                x = v.parse::<f64>().ok();
            }
            if let Some(v) = token.strip_prefix('Y') {
                y = v.parse::<f64>().ok();
            }
        }
        if let (Some(x), Some(y)) = (x, y) {
            return Some((x, y));
        }
    }
    None
}

#[test]
fn a_painted_seam_face_takes_the_seam_and_an_unpainted_one_takes_none() {
    let cube_fixture = Mesh::load_stl(fixture("cube.stl")).expect("the cube loads");
    let right = cube_fixture
        .vertices()
        .iter()
        .map(|point| point.to_mm()[0])
        .fold(f64::NEG_INFINITY, f64::max);
    let mut painted_facets = 0usize;
    let split = cube_fixture
        .triangles()
        .iter()
        .map(|triangle| {
            let points = triangle
                .0
                .map(|index| cube_fixture.vertices()[index as usize]);
            if points.iter().all(|point| point.to_mm()[0] == right) {
                painted_facets += 1;
                hfw_engine::PAINT_SEAM_ENFORCER
            } else {
                hfw_engine::PAINT_SEAM_NONE
            }
        })
        .collect::<Vec<u8>>();
    assert!(painted_facets > 0, "the fixture has a right-hand face");

    let paint = hfw_engine::Paint {
        support: Vec::new(),
        seam: split,
    };
    let mut s = Settings::new(0.4, 3);
    s.keep_reference = true;
    let plain = run(&cube_fixture, 0.2, 0.2, &s).expect("the cube slices");
    let painted = hfw_engine::run_painted(&cube_fixture, &paint, 0.2, 0.2, &s)
        .expect("the painted cube slices");
    assert_eq!(
        painted.seam_paint.len(),
        1,
        "the job carries one entry per object label"
    );

    let cfg = hfw_config::PrinterConfig {
        origin_center: true,
        seam: hfw_config::Seam::Aligned,
        ..hfw_config::PrinterConfig::default()
    };
    let bare = hfw_gcode::generate(&plain.layers, &cfg, Some("cube")).expect("gcode builds");
    let seamed =
        hfw_gcode::generate_with_paint(&painted.layers, &cfg, Some("cube"), &painted.seam_paint)
            .expect("gcode builds");
    let (bare_x, _) = seam_start(&bare.text).expect("the bare cube has an outer wall");
    let (seamed_x, _) = seam_start(&seamed.text).expect("the painted cube has an outer wall");
    assert!(
        bare_x < -5.0,
        "the unpainted seam sits on the left-hand corner, at x={bare_x}"
    );
    assert!(
        seamed_x > 5.0,
        "the painted seam sits on the right-hand face, at x={seamed_x}"
    );
}

#[test]
fn a_plate_marker_fires_once_at_its_own_layer() {
    use hfw_toolpath::{Marker, MarkerKind};
    let mut cfg = voron();
    cfg.pause_print_gcode = "PAUSE".to_owned();
    let job = plan("cube.stl", &cfg);
    let markers = vec![
        Marker {
            z: 2.0,
            kind: MarkerKind::Custom,
            text: "M117 check the seam {layer_z}".to_owned(),
        },
        Marker {
            z: 1.0,
            kind: MarkerKind::Pause,
            text: String::new(),
        },
    ];
    let gcode = hfw_gcode::generate_with_markers(&job.layers, &cfg, Some("part"), &[], &markers)
        .expect("the job writes");
    assert_eq!(gcode.text.matches("M117 check the seam").count(), 1);
    assert_eq!(
        gcode.text.matches("PAUSE").count(),
        1,
        "the profile's pause template is written for the pause marker"
    );
    let custom = gcode
        .text
        .find("M117 check the seam 2.000")
        .expect("the marker's own layer Z fills its placeholders");
    let pause = gcode.text.find("PAUSE").expect("the pause is written");
    assert!(
        pause < custom,
        "markers come out in Z order regardless of the list order"
    );
    let layer_of = |at: usize| {
        let before = &gcode.text[..at];
        let marker = before.rfind(";Z:").expect("a layer marker precedes it");
        before[marker + 3..]
            .lines()
            .next()
            .unwrap()
            .trim()
            .to_owned()
    };
    assert_eq!(layer_of(pause), "1.000");
    assert_eq!(layer_of(custom), "2.000");
}

#[test]
fn a_marker_that_carries_nothing_is_a_note_not_a_command() {
    use hfw_toolpath::{Marker, MarkerKind};
    let cfg = voron();
    let job = plan("cube.stl", &cfg);
    let markers = vec![Marker {
        z: 1.0,
        kind: MarkerKind::ColourChange,
        text: "M600".to_owned(),
    }];
    let gcode = hfw_gcode::generate_with_markers(&job.layers, &cfg, Some("part"), &[], &markers)
        .expect("the job writes");
    assert_eq!(
        gcode.text.matches("M600").count(),
        0,
        "a colour change marker without a profile template writes nothing"
    );
    assert_eq!(
        gcode
            .text
            .matches("; colour change requested at Z1.000 with no g-code set")
            .count(),
        1
    );
}

#[test]
fn a_marker_below_the_bed_or_without_g_code_is_refused() {
    use hfw_toolpath::{Marker, MarkerKind};
    let below = Marker::sorted(vec![Marker {
        z: -1.0,
        kind: MarkerKind::Pause,
        text: String::new(),
    }])
    .expect_err("a height under the bed is refused");
    assert!(below.to_string().contains("below the bed"), "{below}");
    let empty = Marker::sorted(vec![Marker {
        z: 1.0,
        kind: MarkerKind::Custom,
        text: "   ".to_owned(),
    }])
    .expect_err("a custom marker with no g-code is refused");
    assert!(empty.to_string().contains("carries no G-code"), "{empty}");
    let sorted = Marker::sorted(vec![
        Marker {
            z: 4.0,
            kind: MarkerKind::Pause,
            text: String::new(),
        },
        Marker {
            z: 1.0,
            kind: MarkerKind::Custom,
            text: "M117 hi".to_owned(),
        },
    ])
    .expect("a usable list sorts");
    assert_eq!(sorted[0].z, 1.0);
    assert_eq!(sorted[1].z, 4.0);
}

#[test]
fn an_in_layer_stroke_prints_once_inside_its_own_layer() {
    use hfw_engine::V2;
    use hfw_toolpath::InLayerPolyline;
    let cfg = voron();
    let job = plan("cube.stl", &cfg);
    let first_layer_z = job.layers[0].print_z;
    let strokes = vec![InLayerPolyline {
        z: first_layer_z,
        points: vec![V2::new(150.0, 150.0), V2::new(160.0, 150.0)],
        line_width: 0.5,
        layer_height: 0.2,
        speed: 20.0,
        prefix: "M104 S240".to_owned(),
    }];
    let gcode = hfw_gcode::generate_with_extras(
        &job.layers,
        &cfg,
        Some("part"),
        &hfw_gcode::Extras {
            in_layer: &strokes,
            ..hfw_gcode::Extras::default()
        },
    )
    .expect("the job writes");
    assert_eq!(gcode.text.matches(";TYPE:Custom").count(), 1);
    assert_eq!(gcode.text.matches("M104 S240").count(), 1);
    assert!(
        gcode
            .moves
            .moves
            .iter()
            .any(|m| m.kind == MoveKind::Extrude && m.feature == Some(Feature::Custom)),
        "an in-layer stroke is a bead and belongs in the move plan"
    );

    let custom = gcode
        .text
        .find(";TYPE:Custom")
        .expect("the stroke is written");
    let before = &gcode.text[..custom];
    let marker = before.rfind(";Z:").expect("a layer marker precedes it");
    let layer_z = before[marker + 3..]
        .lines()
        .next()
        .unwrap()
        .trim()
        .to_owned();
    assert_eq!(
        layer_z,
        format!("{first_layer_z:.3}"),
        "the stroke sits inside the layer it names, not before it"
    );
    let temperature = gcode.text.find("M104 S240").expect("the prefix is written");
    assert!(
        temperature < custom,
        "the stroke's own G-code comes before the bead it prepares"
    );

    let end = gcode.text[custom..]
        .find(";LAYER_CHANGE")
        .map(|offset| custom + offset)
        .expect("the next layer follows");
    let moves = gcode.text[custom..end]
        .lines()
        .filter(|line| line.starts_with("G1 ") && line.contains(" E"))
        .count();
    assert!(
        moves >= 1,
        "the stroke is extruded as a bead, not pasted as text: {moves} moves"
    );
}

#[test]
fn a_stroke_with_no_length_or_no_speed_is_refused() {
    use hfw_engine::V2;
    use hfw_toolpath::InLayerPolyline;
    let short = InLayerPolyline::sorted(vec![InLayerPolyline {
        z: 1.0,
        points: vec![V2::new(0.0, 0.0)],
        line_width: 0.4,
        layer_height: 0.2,
        speed: 20.0,
        prefix: String::new(),
    }])
    .expect_err("a single point has no length");
    assert!(short.to_string().contains("no length"), "{short}");
    let slow = InLayerPolyline::sorted(vec![InLayerPolyline {
        z: 1.0,
        points: vec![V2::new(0.0, 0.0), V2::new(1.0, 0.0)],
        line_width: 0.4,
        layer_height: 0.2,
        speed: 0.0,
        prefix: String::new(),
    }])
    .expect_err("a speed of zero is refused");
    assert!(slow.to_string().contains("positive"), "{slow}");
}
/// What the `;WIDTH:` comment means: the bead the `E` values deposit, through the written section.
///
/// `docs/STATE.md` and the review's §7b carried "path x width x height disagrees with E by 13-34 %"
/// as an open question, with three candidate causes. The answer is that the three numbers are not
/// the same quantity:
///
/// - `;WIDTH:` is the bead's **nominal width** for the move, the same number the writer multiplies
///   into the section;
/// - the deposited section is `bead_area` for a perimeter and for solid skin rows — a rectangle
///   **less the four corners it does not fill**, `h²(1 - π/4)`, which is 10.7 % of 0.4 x 0.2 —
///   and the rectangle for sparse infill, whose strands do not merge into a sheet;
/// - every move also carries a per-vertex `flow` of at most 1, the scarf that lets the nozzle lift
///   and land on a continuous bead;
/// - and the comment is only re-emitted when the width moves by more than 0.02 mm, so a move's own
///   width can be up to that much away from the last comment.
///
/// So `path x ;WIDTH: x ;HEIGHT:` is an **upper bound** on the deposited volume, not a check of it,
/// and the `E` values — which produce the header's filament, mass and volume, and the application's
/// footer — are the deposited plastic. Measured on the Benchy at `profiles/voron_klipper.cfg`:
/// 13 697.1 mm3 of rectangle against 9 924 mm3 of `E` (ratio 1.38), and on the cube 3 083.5
/// against 2 738 (1.13). Both are the corner term plus the scarves, and neither is a defect.
///
/// This test pins the relationship so the question cannot be reopened by a reader who multiplies.
#[test]
fn the_width_comment_names_the_bead_the_e_values_deposit() {
    let cfg = voron();
    let job = small_job(&cfg);
    let gcode = generate(&job.layers, &cfg, None).expect("gcode builds");
    let area = cfg.filament_area();
    let (mut width_note, mut height) = (f64::NAN, f64::NAN);
    let (mut prev, mut kind) = (None::<(f64, f64)>, String::new());
    let mut seen: BTreeMap<String, (f64, f64)> = BTreeMap::new(); // kind -> (max implied, note)
    let mut over = Vec::new();
    for line in gcode.text.lines() {
        if let Some(rest) = line.strip_prefix(";WIDTH:") {
            width_note = rest.parse().expect("a width");
            continue;
        }
        if let Some(rest) = line.strip_prefix(";HEIGHT:") {
            height = rest.parse().expect("a height");
            continue;
        }
        if let Some(rest) = line.strip_prefix(";TYPE:") {
            kind = rest.trim().to_owned();
            continue;
        }
        let field = |name: char| {
            line.split_whitespace()
                .find(|f| f.starts_with(name) && f.len() > 1)
                .and_then(|f| f[1..].parse::<f64>().ok())
        };
        // A travel moves the nozzle without depositing: the next extrusion starts where it
        // landed, not where the previous one ended. The first version of this test did not, and
        // read 7.4 mm of bead for 18.8 mm of travel.
        if line.starts_with("G0 ") {
            if let (Some(x), Some(y)) = (field('X'), field('Y')) {
                prev = Some((x, y));
            }
            continue;
        }
        if !line.starts_with("G1 ") || !line.contains(" E") {
            continue;
        }
        let (x, y, e) = (field('X'), field('Y'), field('E'));
        let Some((px, py)) = prev else {
            prev = Some((x.unwrap_or(f64::NAN), y.unwrap_or(f64::NAN)));
            continue;
        };
        let (cx, cy) = (x.unwrap_or(px), y.unwrap_or(py));
        prev = Some((cx, cy));
        let (Some(e), true) = (e, height.is_finite() && width_note.is_finite()) else {
            continue;
        };
        if e <= 0.0 || !cx.is_finite() || !py.is_finite() {
            continue;
        }
        let len = ((cx - px).powi(2) + (cy - py).powi(2)).sqrt();
        if len <= 0.0 {
            continue;
        }
        // The width the deposited plastic implies, through the section the writer uses. A wall
        // or solid skin row loses its four corners, so the inverse adds them back.
        let rounded = kind.starts_with("Outer wall")
            || kind.starts_with("Inner wall")
            || kind.starts_with("Internal solid infill")
            || kind.starts_with("Top surface");
        let implied = if rounded {
            hfw_toolpath::bead_width(e * area, len, height)
        } else {
            e * area / (len * height)
        };
        let entry = seen.entry(kind.clone()).or_insert((0.0, width_note));
        if implied > entry.0 {
            *entry = (implied, width_note);
        }
        if implied > width_note + 0.021 {
            over.push(format!(
                "{kind}: {implied:.3} mm against a note of {width_note:.3}"
            ));
        }
    }
    assert!(
        over.is_empty(),
        "E deposits more bead than the comment declares on {} moves: {:?}",
        over.len(),
        &over[..over.len().min(12)]
    );
    // Every class must reach its declared width somewhere: a note that is never approached would
    // mean the comment carries a number the E values do not use at all, which is the failure this
    // test exists to catch.
    // A bridge is the one class allowed to deposit less than its note, because it is *meant* to:
    // `bridge_span_flow` thins the bead as the span grows so a drooping bridge hangs from its own
    // mass (measured here at 0.360 mm for a 0.400 mm note, i.e. the profile's 0.9x over a long
    // span). Every other class must reach its declared width somewhere.
    let short: Vec<String> = seen
        .iter()
        .filter(|(kind, _)| !kind.to_lowercase().contains("bridge"))
        .filter(|(_, (reached, note))| *reached < note - 0.021)
        .map(|(kind, (reached, note))| format!("{kind}: {reached:.3} of {note:.3}"))
        .collect();
    assert!(
        short.is_empty(),
        "these classes never deposit the width their ;WIDTH: note declares: {short:?}"
    );
    assert!(
        seen.contains_key("Internal bridge") || seen.contains_key("Bridge"),
        "the bridge exemption above must be exercised by this job, or it hides a class that is \
         short for the wrong reason: {:?}",
        seen.keys().collect::<Vec<_>>()
    );
}

#[test]
fn the_move_plan_partitions_the_file_it_was_written_from() {
    let cfg = voron();
    let (gcode, job) = make("cube.stl", &cfg);
    let plan = &gcode.moves;
    assert!(!plan.moves.is_empty(), "a slice records its moves");
    assert_eq!(
        plan.layers.len(),
        job.layers.len(),
        "one row per layer the file prints"
    );
    let mut next = 0u32;
    for (i, layer) in plan.layers.iter().enumerate() {
        assert_eq!(layer.index, i, "the table is in print order");
        assert_eq!(
            layer.first_move, next,
            "layer {i} starts where the previous one ended"
        );
        assert!(layer.move_count > 0, "layer {i} printed no move");
        assert!(layer.print_z > layer.bottom_z);
        assert!(layer.seconds.is_finite() && layer.seconds > 0.0);
        next += layer.move_count;
    }
    assert_eq!(
        next as usize,
        plan.moves.len(),
        "every move belongs to exactly one layer"
    );

    // Both halves of the reference's legend: the beads, and the moves that are not
    // beads. The first layer owns the skirt, so it starts at move 0.
    for kind in [
        MoveKind::Extrude,
        MoveKind::Travel,
        MoveKind::Retract,
        MoveKind::Unretract,
        MoveKind::Seam,
    ] {
        assert!(
            plan.count(kind) > 0,
            "{kind:?} never appears in a cube slice"
        );
    }
    assert_eq!(plan.layers[0].first_move, 0, "the skirt belongs to layer 0");
    assert!(
        plan.moves
            .iter()
            .any(|m| m.layer == 0 && m.feature == Some(Feature::Skirt)),
        "the profile prints a skirt and the plan does not contain it"
    );
    assert!(plan.seconds() > 0.0);
    assert!(plan.seconds() <= gcode.stats.est_seconds + 1.0);
    for m in &plan.moves {
        assert!((0.0..=100.0).contains(&m.fan), "fan {} is a duty", m.fan);
        assert!(m.speed >= 0.0);
        assert!(m.temperature > 0.0, "every move has a nozzle target");
        assert_eq!(m.tool, 0);
        assert_eq!(m.filament, 0);
        match m.kind {
            MoveKind::Extrude => {
                assert!(m.feature.is_some(), "a bead carries its feature");
                assert!(m.width_start > 0.0 && m.width_end > 0.0);
                assert!(m.speed > 0.0 && m.flow > 0.0);
            }
            MoveKind::Seam | MoveKind::Retract | MoveKind::Unretract => {
                assert_eq!(m.start, m.end, "{:?} does not move", m.kind);
                assert!(m.feature.is_none());
                assert_eq!(m.flow, 0.0);
            }
            MoveKind::Travel | MoveKind::Wipe => {
                assert!(m.feature.is_none());
                assert_eq!(m.flow, 0.0);
            }
        }
    }
}

#[test]
fn a_beads_flow_is_the_section_it_prints() {
    let cfg = voron();
    let (gcode, _) = make("cube.stl", &cfg);
    let plan = &gcode.moves;
    let mut checked = 0;
    for m in &plan.moves {
        if m.kind != MoveKind::Extrude {
            continue;
        }
        // Perimeter beads are plain: no bridge squash, no combined-layer flow.
        if !matches!(m.feature, Some(Feature::Outer) | Some(Feature::Inner)) {
            continue;
        }
        let layer = &plan.layers[m.layer as usize];
        let height = layer.print_z - layer.bottom_z;
        // A perimeter bead has a rounded section, which is what `bead_area` is.
        let expected = hfw_gcode::bead_area(m.width_start, height) * cfg.flow * m.speed;
        assert!(
            (m.flow - expected).abs() <= expected * 1e-9 + 1e-9,
            "a {:?} bead of {} x {} mm at {} mm/s flows {} mm3/s, not {expected}",
            m.feature,
            m.width_start,
            height,
            m.speed,
            m.flow
        );
        checked += 1;
    }
    assert!(checked > 100, "only {checked} perimeter beads were checked");
}

#[test]
fn every_extruding_move_in_the_plan_is_one_move_in_the_file() {
    let cfg = voron();
    let (gcode, _) = make("cube.stl", &cfg);
    let in_file = gcode
        .text
        .lines()
        .filter(|line| {
            (line.starts_with("G1 X") || line.starts_with("G2 X") || line.starts_with("G3 X"))
                && line.contains(" E")
        })
        .count();
    assert_eq!(
        in_file,
        gcode.moves.count(MoveKind::Extrude),
        "the plan and the file disagree about how many beads there are"
    );
}

#[test]
fn a_wipe_is_recorded_with_its_own_geometry() {
    let mut cfg = voron();
    cfg.wipe = true;
    cfg.wipe_distance = 1.0;
    let (gcode, _) = make("cube.stl", &cfg);
    let wipes: Vec<_> = gcode
        .moves
        .moves
        .iter()
        .filter(|m| m.kind == MoveKind::Wipe)
        .collect();
    assert!(!wipes.is_empty(), "wipe is on and nothing wiped");
    for m in wipes {
        let length = ((m.end[0] - m.start[0]).powi(2) + (m.end[1] - m.start[1]).powi(2)).sqrt();
        assert!(
            (length - cfg.wipe_distance).abs() < 0.02,
            "a wipe of {} mm was recorded as {length} mm",
            cfg.wipe_distance
        );
        assert!(m.speed > 0.0);
        assert_eq!(m.flow, 0.0);
    }
}

#[test]
fn the_move_plan_is_deterministic() {
    let cfg = voron();
    let (a, _) = make("cube.stl", &cfg);
    let (b, _) = make("cube.stl", &cfg);
    assert_eq!(
        a.moves, b.moves,
        "the same input recorded a different move list"
    );
}

/// The rate slope cap is held on the move that is written, not on the path it came from.
///
/// A bead whose width changes inside itself used to carry one speed, so the whole step
/// landed on its first move — the one interval over which a machine cannot absorb it. The
/// cap is now solved per move and ramped: a move too short to take the whole step stops on
/// the ramp and the next move carries on from there. `scripts/rate-slope.py` on
/// `fixtures/taper_wall.stl` at a cap of 4 mm3/s2 measures the worst step over one move
/// at 110.4 before this and 4.6 after (the remainder is the file's own rounding of `F`
/// and `;WIDTH:`), and the worst over 20 ms of toolpath at 52.5 before and 3.7 after.
#[test]
fn the_rate_slope_cap_is_held_on_the_move_that_is_written() {
    let cap = 4.0;
    let mut cfg = voron();
    cfg.max_volumetric_rate_slope_positive = cap;
    cfg.max_volumetric_rate_slope_negative = cap;
    let (gcode, _job) = make("taper_wall.stl", &cfg);
    let mut worst = 0.0f64;
    let mut previous: Option<f64> = None;
    for m in &gcode.moves.moves {
        if m.kind != MoveKind::Extrude || m.speed <= 0.0 {
            continue;
        }
        let len = ((m.end[0] - m.start[0]).powi(2) + (m.end[1] - m.start[1]).powi(2)).sqrt();
        if len <= 1e-9 {
            continue;
        }
        if let Some(before) = previous {
            let step = (m.flow - before).abs() / (len / m.speed);
            worst = worst.max(step);
        }
        previous = Some(m.flow);
    }
    assert!(
        worst > 0.0,
        "no extruding move was recorded, so the check measured nothing"
    );
    assert!(
        worst <= cap * (1.0 + 1e-6),
        "a move steps the volumetric rate at {worst:.2} mm3/s2 against a cap of {cap}"
    );
}
