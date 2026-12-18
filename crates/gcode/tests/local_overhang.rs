//! Replay modal feed and fan across a continuous wall spanning two piers.

use hfw_config::PrinterConfig;
use hfw_engine::{run, Mesh, MeshTransform, Settings};
use hfw_gcode::{generate, verify, MoveKind};
use hfw_walls::Kind;

fn coupon() -> Mesh {
    let slab = |x, z, width| {
        Mesh::box_mm(width, 12., 0.6)
            .unwrap()
            .transformed(MeshTransform {
                translation_mm: [x, 10., z],
                ..MeshTransform::default()
            })
            .unwrap()
    };
    Mesh::merged(&[slab(10., 0., 18.), slab(32., 0., 18.), slab(10., 0.6, 40.)]).unwrap()
}

fn config() -> PrinterConfig {
    PrinterConfig {
        keep_position: true,
        skirt_loops: 0,
        min_layer_time: 0.,
        fan_start_layer: 0,
        fan_below_layer_time: 0.,
        fan_speed: 20.,
        dynamic_fan_speeds: true,
        dynamic_overhang_speeds: true,
        overhang_speeds: [30., 20., 15., 10.],
        overhang_fan_speeds: [40., 60., 80., 100.],
        gcode_resolution: 0.001,
        ..PrinterConfig::default()
    }
}

fn export(cfg: &PrinterConfig, subdivide: bool) -> String {
    let mesh = coupon();
    let slice = |threads| {
        let mut settings = Settings::default();
        settings.apply_printer(cfg);
        settings.threads = threads;
        settings.keep_reference = !cfg.arc_fitting;
        let mut job = run(&mesh, 0.2, 0.2, &settings).unwrap();
        let wall = job.layers[3]
            .paths
            .iter_mut()
            .find(|p| p.kind == Kind::Side(0))
            .unwrap();
        assert!(wall.closed);
        if subdivide {
            let original = wall.clone();
            wall.pts.clear();
            wall.width.clear();
            for i in 0..original.pts.len() {
                let j = (i + 1) % original.pts.len();
                for t in [0., 0.25, 0.5, 0.75] {
                    wall.pts
                        .push(original.pts[i] * (1. - t) + original.pts[j] * t);
                    wall.width
                        .push(original.width[i] * (1. - t) + original.width[j] * t);
                }
            }
        }
        let output = generate(&job.layers, cfg, None).unwrap();
        let moves = &output.moves.moves;
        let outer = |m: &hfw_gcode::PlannedMove| {
            m.layer == 3
                && m.feature
                    .is_some_and(|feature| feature.label() == "Outer wall")
        };
        let first = moves.iter().position(outer).unwrap();
        let last = moves.iter().rposition(outer).unwrap();
        assert!(moves[first..=last].iter().all(outer), "extra wall start");
        assert_eq!(moves[first].start, moves[last].end);
        let mut preview = [(0, 0); 3];
        for m in &moves[first..=last] {
            assert_eq!(m.kind, MoveKind::Extrude);
            if m.start[1] == m.end[1] && m.end[1] < 11. {
                let (a, b) = (m.start[0], m.end[0]);
                for (i, at) in PROBES.into_iter().enumerate() {
                    if a.min(b) < at && a.max(b) >= at {
                        preview[i] = ((m.speed * 60.).round() as u32, (m.fan * 2.55).round() as u8);
                    }
                }
            }
        }
        assert_eq!(probe(&output.text, 3), preview);
        output.text
    };
    let text = slice(1);
    assert!(text == slice(4), "thread count changed the export");
    let report = verify(&text, cfg);
    assert!(report.ok(), "{:?}", report.errors);
    text
}

const PROBES: [f64; 3] = [27.8, 30.5, 32.2];

fn probe(text: &str, layer: usize) -> [(u32, u8); 3] {
    let mut values = [(0, 0); 3];
    let mut outer = false;
    let (mut x, mut y) = (0., 0.);
    let (mut feed, mut fan) = (0, 0);
    let mut target = false;
    for line in text.lines() {
        if let Some(index) = line.strip_prefix(";LAYER:") {
            if target {
                break;
            }
            target = index.parse::<usize>().unwrap() == layer;
        } else if let Some(label) = line.strip_prefix(";TYPE:") {
            outer = label == "Outer wall";
        } else if let Some(pwm) = line.strip_prefix("M106 S") {
            fan = pwm.parse().unwrap();
        } else if line == "M107" {
            fan = 0;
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
        let (from, row) = (x, y);
        x = field('X').unwrap_or(x);
        y = field('Y').unwrap_or(y);
        if let Some(f) = field('F') {
            feed = f as u32;
        }
        if target && outer && y == row && y < 11. && field('E').unwrap_or(0.) > 0. {
            for (i, at) in PROBES.into_iter().enumerate() {
                if x.min(from) < at && x.max(from) >= at {
                    values[i] = (feed, fan);
                }
            }
        }
    }
    values
}

#[test]
fn only_the_gap_changes_speed_and_fan() {
    for (subdivide, clockwise, arc_fitting) in [
        (false, false, false),
        (true, false, false),
        (true, true, true),
        (false, true, true),
    ] {
        let cfg = PrinterConfig {
            clockwise,
            arc_fitting,
            ..config()
        };
        let text = export(&cfg, subdivide);
        assert_eq!(probe(&text, 4), [(2400, 51); 3]);
        assert_eq!(probe(&text, 3), [(2400, 51), (600, 255), (2400, 51)]);
    }
}

#[test]
fn controls_are_independent_and_the_master_switch_wins() {
    for (overhangs, dynamic_overhang_speeds, dynamic_fan_speeds, gap) in [
        (true, false, true, (2400, 255)),
        (true, true, false, (600, 51)),
        (false, true, true, (2400, 51)),
    ] {
        let cfg = PrinterConfig {
            overhangs,
            dynamic_overhang_speeds,
            dynamic_fan_speeds,
            ..config()
        };
        let text = export(&cfg, false);
        assert_eq!(probe(&text, 3), [(2400, 51), gap, (2400, 51)]);
    }
}
