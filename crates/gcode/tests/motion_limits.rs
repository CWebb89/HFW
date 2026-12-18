//! Replay final linear deposition commands independently of the writer's move plan.

use hfw_config::PrinterConfig;
use hfw_gcode::{generate, verify};
use hfw_kernel::V2;
use hfw_toolpath::PlannedLayer;
use hfw_walls::{Kind, Line};

fn config() -> PrinterConfig {
    PrinterConfig {
        skirt_loops: 0,
        min_layer_time: 0.,
        slow_down_layer_time: 0.,
        first_layer_speed: 100.,
        infill_speed: 70.,
        bridge_speed: 40.,
        internal_bridge_speed: 24.,
        over_bridge_speed: 17.,
        solid_speed: 55.,
        top_solid_speed: 45.,
        bridge_span_speed: 0.,
        bridge_span_flow: 0.,
        flow: 1.,
        gcode_resolution: 0.001,
        ..PrinterConfig::default()
    }
}

fn stroke(kind: Kind, a: (f64, f64), b: (f64, f64)) -> Line {
    Line {
        kind,
        pts: vec![V2::new(a.0, a.1), V2::new(b.0, b.1)],
        width: vec![0.4; 2],
        closed: false,
        flow: 1.,
        overhang: 0.,
        object: 0,
    }
}

fn layer(index: usize, paths: Vec<Line>) -> PlannedLayer {
    PlannedLayer {
        first: index == 0,
        bottom_z: index as f64 * 0.2,
        print_z: (index + 1) as f64 * 0.2,
        reference: vec![vec![V2::ZERO, V2::new(30., 0.), V2::new(30., 30.)]],
        paths,
        ..PlannedLayer::default()
    }
}

#[derive(Debug)]
struct Deposit {
    label: String,
    speed: f64,
    length: f64,
    rate: f64,
}

fn replay(text: &str, cfg: &PrinterConfig) -> Vec<Deposit> {
    let mut deposits = Vec::new();
    let mut label = "";
    let (mut pos, mut feed, mut e) = (V2::ZERO, 0., 0.);
    for line in text.lines() {
        if let Some(feature) = line.strip_prefix(";TYPE:") {
            label = feature;
        }
        let mut words = line.split_whitespace();
        let Some(cmd @ ("G0" | "G1" | "G92")) = words.next() else {
            continue;
        };
        let field = |key| {
            words
                .clone()
                .find_map(|w| w.strip_prefix(key))
                .map(|s| s.parse::<f64>().unwrap())
        };
        feed = field('F').unwrap_or(feed);
        let end = V2::new(field('X').unwrap_or(pos.x), field('Y').unwrap_or(pos.y));
        let length = pos.dist(end);
        pos = end;
        if let Some(value) = field('E') {
            let delta = if cfg.relative_e { value } else { value - e };
            e = value;
            if cmd == "G1" && length > 0. && delta > 0. {
                let volume = if cfg.volumetric_e {
                    delta
                } else {
                    delta * cfg.filament_area()
                };
                let speed = feed / 60.;
                deposits.push(Deposit {
                    label: label.to_owned(),
                    speed,
                    length,
                    rate: volume * speed / length,
                });
            }
        }
    }
    deposits
}

fn export(layers: &[PlannedLayer], cfg: &PrinterConfig) -> Vec<Deposit> {
    let job = generate(layers, cfg, None).unwrap();
    let report = verify(&job.text, cfg);
    assert!(report.ok(), "{:?}", report.errors);
    replay(&job.text, cfg)
}

#[test]
fn bridge_class_precedes_span_and_machine_limits() {
    let layers = [layer(
        0,
        vec![
            stroke(Kind::Bridge, (0., 0.), (30., 0.)),
            stroke(Kind::InternalBridge, (0., 2.), (30., 2.)),
        ],
    )];
    for (internal, taper, xy, outside, inside) in [
        (24., 0., 0., 40., 24.),
        (24., 0.01, 0., 30., 18.),
        (24., 0.010001, 0., 30., 18.),
        (-1., 0.01, 0., 30., 30.),
        (24., 0.01, 20., 20., 18.),
        (3., 0., 0., 40., 3.),
    ] {
        let cfg = PrinterConfig {
            internal_bridge_speed: internal,
            bridge_span_speed: taper,
            machine_max_feedrate_x: xy,
            machine_max_feedrate_y: xy,
            ..config()
        };
        let moves = export(&layers, &cfg);
        assert_eq!(moves.len(), 2);
        for (label, speed) in [("Bridge", outside), ("Internal bridge", inside)] {
            assert_eq!(
                moves.iter().find(|m| m.label == label).unwrap().speed,
                speed,
                "{moves:?}"
            );
        }
    }
}

#[test]
fn only_solid_rows_touching_the_layer_of_bridges_below_slow_down() {
    for kind in [Kind::Bridge, Kind::InternalBridge] {
        let first = layer(0, vec![stroke(kind, (0., 10.), (20., 10.))]);
        let rows = vec![
            stroke(Kind::Solid, (3., 0.), (3., 14.)),
            stroke(Kind::TopSolid, (1., 10.35), (15., 10.35)),
            stroke(Kind::TopSolid, (1., 11.), (15., 11.)),
            stroke(Kind::Infill, (10., 0.), (10., 14.)),
        ];
        let layers = [first, layer(1, rows.clone()), layer(2, rows)];
        let moves = export(&layers, &config());
        assert_eq!(moves.len(), 9);
        let speeds = |rows: &[Deposit]| {
            let mut speeds: Vec<_> = rows.iter().map(|m| m.speed).collect();
            speeds.sort_by(f64::total_cmp);
            speeds
        };
        assert_eq!(speeds(&moves[1..5]), [17., 17., 45., 70.]);
        assert_eq!(speeds(&moves[5..]), [45., 45., 55., 70.]);
        let mut off = config();
        off.over_bridge_speed = 0.;
        assert_eq!(speeds(&export(&layers, &off)[1..5]), [45., 45., 55., 70.]);
        let gap = [layers[0].clone(), layers[2].clone()];
        assert_eq!(speeds(&export(&gap, &config())[1..]), [45., 45., 55., 70.]);
    }
}

#[test]
fn smoothing_a_width_change_cannot_override_speed_or_flow_limits() {
    let mut row = stroke(Kind::Infill, (0., 0.), (5., 0.));
    row.pts = (0..=5).map(|i| V2::new(i as f64, 0.)).collect();
    row.width = vec![0.42, 0.42, 0.22, 0.22, 0.42, 0.42];
    let layers = [
        layer(0, vec![row]),
        layer(1, vec![stroke(Kind::Bridge, (0., 0.), (1., 0.))]),
    ];
    for relative_e in [true, false] {
        for volumetric_e in [false, true] {
            let cfg = PrinterConfig {
                relative_e,
                volumetric_e,
                thick_bridges: true,
                filament_max_volumetric_speed: 2.,
                max_volumetric_rate_slope_positive: 1.,
                max_volumetric_rate_slope_negative: 1.,
                filament_infill_max_speed: 25.,
                filament_infill_max_crossing_speed: 25.,
                ..config()
            };
            let moves = export(&layers, &cfg);
            assert_eq!(moves.len(), 6);
            for m in &moves {
                assert!(
                    m.speed > 0. && m.speed <= 25. && m.rate <= 2. + 1e-9,
                    "{moves:?}"
                );
            }
            for pair in moves.windows(2) {
                let next = &pair[1];
                let slope = (next.rate - pair[0].rate).abs() * next.speed / next.length;
                assert!(slope <= 1.00001, "{slope}: {moves:?}");
            }
        }
    }
}

#[test]
fn final_limit_uses_rounded_distance_and_extrusion_even_without_smoothing() {
    let layers = [layer(0, vec![stroke(Kind::Infill, (0., 0.), (0.0104, 0.))])];
    let cfg = PrinterConfig {
        gcode_resolution: 0.,
        filament_max_volumetric_speed: 2.,
        ..config()
    };
    let moves = export(&layers, &cfg);
    assert_eq!(moves.len(), 1);
    let m = &moves[0];
    assert!((m.length - 0.010).abs() < 1e-9);
    assert!(m.speed < 25. && (1.99..=2.).contains(&m.rate), "{m:?}");
}

#[test]
fn a_fractional_print_feed_must_replace_a_rounded_travel_feed() {
    let layers = [layer(0, vec![stroke(Kind::Infill, (0., 0.), (10., 0.))])];
    let cfg = PrinterConfig {
        travel_speed: 25.125,
        infill_speed: 25.125,
        max_volumetric_rate_slope_positive: 1.,
        retract_len: 0.,
        ..config()
    };
    let moves = export(&layers, &cfg);
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].speed, 25.125);
}

#[test]
fn verifier_rejects_an_edited_feed_above_the_lower_enabled_limit() {
    let layers = [layer(0, vec![stroke(Kind::Infill, (0., 0.), (10., 0.))])];
    for (machine, filament) in [(12., 2.), (0., 2.), (2., 12.), (2., 0.)] {
        let cfg = PrinterConfig {
            max_volumetric_speed: machine,
            filament_max_volumetric_speed: filament,
            volumetric_e: true,
            ..config()
        };
        let job = generate(&layers, &cfg, None).unwrap();
        let before = export(&layers, &cfg);
        assert_eq!(before.len(), 1);
        assert!((before[0].rate - 2.).abs() < 1e-9);
        let altered = job.text.replacen(" F1500\n", " F1515\n", 1);
        let after = replay(&altered, &cfg);
        assert!((after[0].rate - 2.02).abs() < 1e-9, "{altered}");
        let report = verify(&altered, &cfg);
        assert!(
            report.errors.iter().any(|e| e.contains("volumetric flow")),
            "{machine} / {filament}: {:?}",
            report.errors
        );
        let unlimited = PrinterConfig {
            max_volumetric_speed: 0.,
            filament_max_volumetric_speed: 0.,
            ..cfg
        };
        assert!(verify(&altered, &unlimited).ok());
    }
}
