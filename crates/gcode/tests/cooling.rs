//! Replay part fan commands at each deposited stroke, independently of the move plan.

use hfw_config::PrinterConfig;
use hfw_gcode::{generate, verify, MoveKind};
use hfw_kernel::V2;
use hfw_toolpath::PlannedLayer;
use hfw_walls::{Kind, Line};

fn config() -> PrinterConfig {
    PrinterConfig {
        skirt_loops: 0,
        fan_start_layer: 0,
        fan_speed: 20.,
        fan_below_layer_time: 0.,
        bridge_fan_speed: 80.,
        overhang_fan_speeds: [40., 60., 80., 100.],
        retract_len: 0.,
        relative_e: true,
        ..PrinterConfig::default()
    }
}

fn layer(index: usize, strokes: &[(Kind, f64)]) -> PlannedLayer {
    let paths = strokes
        .iter()
        .enumerate()
        .map(|(i, &(kind, overhang))| {
            let y = i as f64 * 0.5;
            Line {
                kind,
                pts: vec![V2::new(0., y), V2::new(10., y)],
                width: vec![0.4; 2],
                closed: false,
                flow: 1.,
                overhang,
                object: 0,
            }
        })
        .collect();
    PlannedLayer {
        first: index == 0,
        bottom_z: index as f64 * 0.2,
        print_z: (index + 1) as f64 * 0.2,
        reference: vec![vec![V2::ZERO, V2::new(10., 0.), V2::new(10., 10.)]],
        paths,
        ..PlannedLayer::default()
    }
}

fn check(cfg: &PrinterConfig, layers: &[PlannedLayer], expected: &[(&str, u8)]) {
    let job = generate(layers, cfg, None).unwrap();
    let report = verify(&job.text, cfg);
    assert!(report.ok(), "{:?}", report.errors);
    if !cfg.cooling {
        assert!(!report.warnings.iter().any(|s| s.contains("no fan-on")));
    }
    let mut fan = None;
    let mut label = "";
    let mut deposits = Vec::new();
    for line in job.text.lines() {
        if let Some(kind) = line.strip_prefix(";TYPE:") {
            label = kind;
        } else if let Some(pwm) = line.strip_prefix("M106 S") {
            fan = Some(pwm.parse::<u8>().unwrap());
        } else if line == "M107" {
            fan = Some(0);
        } else if line.starts_with("G1 X") && line.contains(" E") {
            deposits.push((label, fan.expect("known part fan state")));
        }
    }
    assert_eq!(deposits, expected);
    let preview: Vec<_> = job
        .moves
        .moves
        .iter()
        .filter(|m| m.kind == MoveKind::Extrude)
        .map(|m| (m.feature.unwrap().label(), (m.fan * 2.55).round() as u8))
        .collect();
    assert_eq!(preview, deposits, "preview must match the emitted commands");
}

#[test]
fn adjacent_walls_change_duty_without_a_type_change() {
    let cfg = PrinterConfig {
        dynamic_fan_speeds: true,
        ..config()
    };
    let rows = [0., 0.25, 1., 1., 0.25, 0.].map(|share| (Kind::Side(0), share));
    check(
        &cfg,
        &[layer(0, &rows)],
        &[51, 102, 255, 255, 102, 51].map(|pwm| ("Outer wall", pwm)),
    );
}

#[test]
fn fixed_overrides_work_alone_and_restore_the_layer() {
    let cfg = PrinterConfig {
        support_interface_fan_speed: 0.,
        internal_bridge_fan_speed: 60.,
        ..config()
    };
    let layers = [
        layer(
            0,
            &[
                (Kind::SupportInterface, 0.),
                (Kind::Side(0), 0.),
                (Kind::Bridge, 0.),
                (Kind::InternalBridge, 0.),
            ],
        ),
        layer(1, &[(Kind::Side(0), 0.)]),
    ];
    check(
        &cfg,
        &layers,
        &[
            ("Support interface", 0),
            ("Outer wall", 51),
            ("Bridge", 204),
            ("Internal bridge", 153),
            ("Outer wall", 51),
        ],
    );
}

#[test]
fn bridge_after_ironing_then_interface_and_wall() {
    let cfg = PrinterConfig {
        dynamic_fan_speeds: true,
        ironing_fan_speed: 0.,
        support_interface_fan_speed: 40.,
        ..config()
    };
    let layers = [
        layer(0, &[(Kind::Ironing, 1.), (Kind::Bridge, 0.)]),
        layer(1, &[(Kind::SupportInterface, 1.), (Kind::Side(0), 0.)]),
    ];
    check(
        &cfg,
        &layers,
        &[
            ("Ironing", 0),
            ("Bridge", 204),
            ("Support interface", 102),
            ("Outer wall", 51),
        ],
    );
}

#[test]
fn bridge_ladder_is_optional_and_explicit_internal_duty_wins() {
    let layers = [layer(0, &[(Kind::Bridge, 1.), (Kind::InternalBridge, 1.)])];
    for (enabled, internal, outside, inside) in [
        (false, -1., 204, 204),
        (true, -1., 255, 255),
        (true, 0., 255, 0),
        (false, 60., 204, 153),
    ] {
        let cfg = PrinterConfig {
            dynamic_fan_speeds: true,
            enable_overhang_bridge_fan: enabled,
            internal_bridge_fan_speed: internal,
            ..config()
        };
        check(
            &cfg,
            &layers,
            &[("Bridge", outside), ("Internal bridge", inside)],
        );
    }
}

#[test]
fn cooling_off_wins_over_always_on_and_path_overrides() {
    let cfg = PrinterConfig {
        cooling: false,
        fan_always_on: true,
        dynamic_fan_speeds: true,
        internal_bridge_fan_speed: 60.,
        ..config()
    };
    let layers = [
        layer(0, &[(Kind::Side(0), 1.)]),
        layer(1, &[(Kind::Bridge, 0.), (Kind::InternalBridge, 0.)]),
    ];
    check(
        &cfg,
        &layers,
        &[("Outer wall", 0), ("Bridge", 0), ("Internal bridge", 0)],
    );
}

#[test]
fn ordinary_bridge_is_visible_in_preview() {
    check(
        &config(),
        &[layer(0, &[(Kind::Bridge, 0.)])],
        &[("Bridge", 204)],
    );
}

#[test]
fn next_layer_can_request_the_previous_override_again() {
    let cfg = PrinterConfig {
        initial_layer_fan_speed: 40.,
        ironing_fan_speed: 20.,
        ..config()
    };
    check(
        &cfg,
        &[
            layer(0, &[(Kind::Ironing, 0.)]),
            layer(1, &[(Kind::Side(0), 0.)]),
        ],
        &[("Ironing", 51), ("Outer wall", 51)],
    );
}

#[test]
fn internal_bridge_override_must_fit_the_fan_range() {
    for value in [-2., 101., f64::NAN] {
        let cfg = PrinterConfig {
            internal_bridge_fan_speed: value,
            ..config()
        };
        let error = cfg.validate().unwrap_err().to_string();
        assert!(error.contains("internal_bridge_fan_speed"), "{error}");
    }
}
