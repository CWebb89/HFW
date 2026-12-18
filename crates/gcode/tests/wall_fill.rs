//! Measure the shared wall/skin boundary in rounded, relative-E output.

use hfw_config::PrinterConfig;
use hfw_engine::{run, Mesh, MeshTransform, Settings, V2};
use hfw_gcode::{generate, verify};
use std::path::Path;

fn profile() -> PrinterConfig {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../profiles/generic_marlin.cfg");
    PrinterConfig {
        skirt_loops: 0,
        gcode_resolution: 0.001,
        ..PrinterConfig::load(&path).unwrap()
    }
}

fn export(mesh: &Mesh, cfg: &PrinterConfig) -> String {
    let slice = |threads| {
        let mut settings = Settings::default();
        settings.apply_printer(cfg);
        settings.threads = threads;
        let job = run(mesh, cfg.first_layer_height, cfg.layer_height, &settings).unwrap();
        generate(&job.layers, cfg, None).unwrap().text
    };
    let text = slice(1);
    assert!(text == slice(4), "thread count changed the export");
    let report = verify(&text, cfg);
    assert!(report.ok(), "{:?}", report.errors);
    text
}

fn plaque(cfg: &PrinterConfig) -> String {
    export(&Mesh::box_mm(16., 16., 1.).unwrap(), cfg)
}

fn step(cfg: &PrinterConfig) -> String {
    let slab = |width, z| {
        Mesh::box_mm(width, 16., 0.6)
            .unwrap()
            .transformed(MeshTransform {
                translation_mm: [0., 0., z],
                ..MeshTransform::default()
            })
            .unwrap()
    };
    let mesh = Mesh::merged(&[slab(16., 0.), slab(20., 0.6), slab(16., 1.2)]).unwrap();
    export(&mesh, cfg)
}

/// Measure the straight left face away from the corners and the step on the right.
/// Rows cross this face at 45 degrees. Where a printed link joins two rows,
/// project the half-bead trim back along the row to recover the clipping point.
fn check(text: &str, layer: usize, walls: usize, width: f64, height: f64) {
    let mut feature = "";
    let mut pos = V2::ZERO;
    let mut sides = Vec::new();
    let mut ends = Vec::new();
    let mut links = Vec::new();
    let section = text.split(";LAYER_CHANGE").nth(layer + 1).unwrap();
    for line in section.lines() {
        if let Some(label) = line.strip_prefix(";TYPE:") {
            feature = label;
        }
        let mut words = line.split_whitespace();
        if !matches!(words.next(), Some("G0" | "G1")) {
            continue;
        }
        let field = |key| {
            words
                .clone()
                .find_map(|s| s.strip_prefix(key))
                .map(|v| v.parse::<f64>().unwrap())
        };
        let (Some(x), Some(y)) = (field('X'), field('Y')) else {
            continue;
        };
        let from = pos;
        pos = V2::new(x, y);
        if field('E').unwrap_or(0.) <= 0. {
            continue;
        }
        match feature {
            "Inner wall" | "Outer wall" if x == from.x && (y - from.y).abs() > 6. => {
                sides.push((x, y.min(from.y)));
            }
            "Top surface" | "Internal solid infill" if (x - from.x).abs() > 2. => {
                ends.push(if x < from.x { pos } else { from });
            }
            "Top surface" | "Internal solid infill" if x == from.x => {
                links.extend([from, pos]);
            }
            _ => {}
        }
    }
    sides.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(sides.len(), 2 * walls, "layer {layer}: {sides:?}");
    let edge = sides[walls - 1].0 + width / 2.;
    let bottom = sides[0].1 - width / 2.;
    let mid = (sides[0].0 + sides.last().unwrap().0) / 2.;
    ends.retain(|p| p.x < mid && (3.0..12.0).contains(&(p.y - bottom)));
    let trim = width / (2. * std::f64::consts::SQRT_2);
    for end in &mut ends {
        if links.contains(end) {
            assert!(end.x - width / 2. < edge, "join misses wall at {end:?}");
            end.x -= trim;
            end.y -= trim;
        }
    }
    ends.sort_by(|a, b| a.y.total_cmp(&b.y));
    assert!(ends.len() >= 10, "layer {layer}: {ends:?}");
    let overlap = height * (1. - std::f64::consts::FRAC_PI_4);
    let pitch = width - overlap;
    for pair in sides[..walls].windows(2) {
        assert!(
            (pair[1].0 - pair[0].0 - pitch).abs() < 0.002,
            "layer {layer}: {pair:?}"
        );
    }
    let spacing = |pair: &[V2]| (pair[1].y - pair[0].y) / std::f64::consts::SQRT_2;
    eprintln!(
        "layer {layer}: edge {edge:.3}, first end {:.3}, overlap {:.3}, pitch {:.3}",
        ends[0].x,
        edge - ends[0].x,
        spacing(&ends[..2])
    );
    for end in &ends {
        assert!(
            (edge - end.x - overlap).abs() < 0.002,
            "layer {layer}: edge {edge}, end {end:?}, expected overlap {overlap}"
        );
    }
    for pair in ends.windows(2) {
        assert!(
            (spacing(pair) - pitch).abs() < 0.002,
            "layer {layer}: spacing {}, expected {pitch}",
            spacing(pair)
        );
    }
}

#[test]
fn topmost_wall_and_ordinary_layer_below() {
    let mut cfg = profile();
    cfg.top_one_perimeter_type = "topmost".into();
    let text = plaque(&cfg);
    check(&text, 3, 3, 0.4, 0.2);
    check(&text, 4, 1, 0.4, 0.2);
}

#[test]
fn one_first_wall_and_ordinary_second_layer() {
    let mut cfg = profile();
    cfg.only_one_perimeter_first_layer = true;
    let text = plaque(&cfg);
    check(&text, 1, 3, 0.4, 0.2);
    check(&text, 0, 1, 0.4, 0.2);
}

#[test]
fn wider_first_layer() {
    let mut cfg = profile();
    cfg.first_layer_width = 0.6;
    let text = plaque(&cfg);
    check(&text, 1, 3, 0.4, 0.2);
    check(&text, 0, 3, 0.6, 0.2);
}

#[test]
fn thick_first_layer() {
    let mut cfg = profile();
    cfg.first_layer_height = 0.28;
    let text = plaque(&cfg);
    check(&text, 1, 3, 0.4, 0.2);
    check(&text, 0, 3, 0.4, 0.28);
}

#[test]
fn short_final_layer() {
    let cfg = profile();
    let text = export(&Mesh::box_mm(16., 16., 0.92).unwrap(), &cfg);
    check(&text, 3, 3, 0.4, 0.2);
    check(&text, 4, 3, 0.4, 0.12);
}

#[test]
fn extra_wall_only_where_the_step_extends() {
    let mut cfg = profile();
    cfg.extra_perimeters = true;
    let text = step(&cfg);
    check(&text, 2, 3, 0.4, 0.2);
    check(&text, 4, 3, 0.4, 0.2);
    check(&text, 3, 4, 0.4, 0.2);
}

#[test]
fn a_one_wall_roof_does_not_reclassify_the_solid_layer_below() {
    let mut cfg = profile();
    cfg.walls = 2;
    cfg.top_layers = 1;
    cfg.bottom_layers = 1;
    cfg.top_solid_min_thickness = 0.;
    cfg.bottom_solid_min_thickness = 0.;
    cfg.solid_infill_below_area = 72.;
    cfg.top_one_perimeter_type = "topmost".into();
    let mesh = Mesh::box_mm(10., 10., 1.).unwrap();
    let text = export(&mesh, &cfg);
    let mut layers = text.split(";LAYER_CHANGE");
    let below = layers.nth(4).unwrap();
    assert!(below.contains(";TYPE:Internal solid infill"));
    assert!(!below.contains(";TYPE:Sparse infill"));
    let roof = layers.next().unwrap();
    assert!(!roof.contains(";TYPE:Internal bridge"));
    assert!(roof.contains(";TYPE:Top surface"));
}

#[test]
fn one_wall_on_the_exposed_ledge() {
    let mut cfg = profile();
    cfg.top_one_perimeter_type = "top".into();
    let text = step(&cfg);
    check(&text, 4, 3, 0.4, 0.2);
    check(&text, 6, 3, 0.4, 0.2);
    check(&text, 5, 1, 0.4, 0.2);
}
