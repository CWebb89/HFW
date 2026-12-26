//! Replay bridge moves from the writer's final text, not the unrounded preview.

use hfw_config::PrinterConfig;
use hfw_gcode::{generate, verify, Gcode, GcodeError};
use hfw_kernel::V2;
use hfw_toolpath::PlannedLayer;
use hfw_walls::{Kind, Line};
use std::path::Path;

const PROFILES: [&str; 2] = ["voron_klipper.cfg", "generic_marlin.cfg"];
const BRIDGES: [(Kind, &str); 2] = [
    (Kind::Bridge, "Bridge"),
    (Kind::InternalBridge, "Internal bridge"),
];

fn profile(name: &str) -> PrinterConfig {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../profiles")
        .join(name);
    PrinterConfig {
        skirt_loops: 0,
        gcode_resolution: 0.001,
        ..PrinterConfig::load(&path).unwrap()
    }
}

/// The diagonal keeps even the longest test stroke inside the smaller bed.
fn stroke(cfg: &PrinterConfig, kind: Kind, span: f64) -> Result<Gcode, GcodeError> {
    bridge(cfg, kind, &[0., span])
}

fn bridge(cfg: &PrinterConfig, kind: Kind, positions: &[f64]) -> Result<Gcode, GcodeError> {
    let pts: Vec<_> = positions
        .iter()
        .map(|&d| V2::new(0.6 * d, 0.8 * d))
        .collect();
    let end = *pts.last().unwrap();
    let layer = PlannedLayer {
        first: true,
        print_z: 0.2,
        reference: vec![vec![V2::ZERO, V2::new(end.x, 0.), end]],
        paths: vec![Line {
            width: vec![0.4; pts.len()],
            pts,
            closed: false,
            kind,
            flow: 1.0,
            overhang: 0.0,
            object: 0,
        }],
        ..PlannedLayer::default()
    };
    generate(&[layer], cfg, None)
}

fn emitted(text: &str, label: &str, relative: bool) -> (f64, f64) {
    let mut active = false;
    let mut feed = 0.0;
    let mut previous = 0.0;
    let mut moves = Vec::new();
    for line in text.lines() {
        if let Some(feature) = line.strip_prefix(";TYPE:") {
            active = feature == label;
        }
        let mut words = line.split_whitespace();
        let Some(cmd @ ("G0" | "G1" | "G92")) = words.next() else {
            continue;
        };
        let field = |key| {
            words
                .clone()
                .find_map(|s| s.strip_prefix(key))
                .map(|v| v.parse::<f64>().unwrap())
        };
        if let Some(f) = field('F') {
            feed = f;
        }
        if let Some(e) = field('E') {
            if active && cmd == "G1" && field('X').is_some() {
                moves.push((if relative { e } else { e - previous }, feed));
            }
            previous = e;
        }
    }
    assert_eq!(moves.len(), 1, "{label}: {moves:?}");
    moves[0]
}

#[test]
fn ordinary_and_untapered_bridges_keep_their_extrusion_and_feed() {
    for (name, short, normal, long, feed) in [
        (PROFILES[0], 0.24804, 1.33940, 12.89795, 2400.0),
        (PROFILES[1], 0.15799, 0.85312, 8.21525, 1800.0),
    ] {
        for (kind, label) in BRIDGES {
            for relative in [true, false] {
                let mut cfg = profile(name);
                cfg.relative_e = relative;
                for (span, flow, speed, e, f) in [
                    (5., cfg.bridge_span_flow, cfg.bridge_span_speed, short, feed),
                    (
                        30.,
                        cfg.bridge_span_flow,
                        cfg.bridge_span_speed,
                        normal,
                        feed * 0.75,
                    ),
                    (260., 0., cfg.bridge_span_speed, long, feed * 0.4),
                    (260., 0., 0., long, feed),
                ] {
                    cfg.bridge_span_flow = flow;
                    cfg.bridge_span_speed = speed;
                    let job = stroke(&cfg, kind, span).unwrap();
                    assert_eq!(
                        emitted(&job.text, label, relative),
                        (e, f),
                        "{name} {label} {span}"
                    );
                    let report = verify(&job.text, &cfg);
                    assert!(report.ok(), "{name} {label} {span}: {:?}", report.errors);
                }
            }
        }
    }
}

#[test]
fn internal_flow_replaces_only_the_base_multiplier_before_span_compensation() {
    for name in PROFILES {
        for relative in [true, false] {
            let mut cfg = profile(name);
            cfg.relative_e = relative;
            cfg.bridge_flow = 0.9;
            cfg.internal_bridge_flow = Some(0.8);
            for (kind, label) in BRIDGES {
                let mut control = cfg.clone();
                control.internal_bridge_flow = None;
                if kind == Kind::InternalBridge {
                    control.bridge_flow = 0.8;
                }
                for span in [5., 30.] {
                    let job = stroke(&cfg, kind, span).unwrap();
                    let expected = stroke(&control, kind, span).unwrap();
                    assert_eq!(
                        emitted(&job.text, label, relative),
                        emitted(&expected.text, label, relative)
                    );
                    let report = verify(&job.text, &cfg);
                    assert!(report.ok(), "{name} {label} {span}: {:?}", report.errors);
                }
                assert!(matches!(
                    stroke(&cfg, kind, 260.),
                    Err(GcodeError::InvalidBridge { .. })
                ));
            }
        }
    }
}

#[test]
fn just_below_the_cutoff_extrusion_is_positive_but_fails_width_verification() {
    for (name, e, f) in [(PROFILES[0], 0.05040, 960.), (PROFILES[1], 0.03210, 720.)] {
        let cfg = profile(name);
        for (kind, label) in BRIDGES {
            let job = stroke(&cfg, kind, 254.).unwrap();
            assert_eq!(emitted(&job.text, label, cfg.relative_e), (e, f));
            let report = verify(&job.text, &cfg);
            assert!(
                report
                    .errors
                    .iter()
                    .any(|s| s.contains("implausible extrusion width")),
                "{:?}",
                report.errors
            );
        }
    }
}

#[test]
fn nonpositive_bridge_flow_stops_export() {
    let mut exported = Vec::new();
    for name in PROFILES {
        let cfg = profile(name);
        for (kind, label) in BRIDGES {
            for span in [255., 260.] {
                match stroke(&cfg, kind, span) {
                    Ok(job) => {
                        let (e, f) = emitted(&job.text, label, cfg.relative_e);
                        exported.push(format!("{name} {label} {span} mm: E{e:.5} F{f}"));
                    }
                    Err(err) => assert!(
                        matches!(err, GcodeError::InvalidBridge {feature, span: length, reason}
                            if feature == label && length == span && reason.contains("bridge_span_flow")),
                        "{err}"
                    ),
                }
            }
        }
    }
    assert!(
        exported.is_empty(),
        "invalid moves exported:\n{}",
        exported.join("\n")
    );
}

#[test]
fn absolute_bridge_e_must_advance_even_after_a_positive_first_move() {
    let mut cfg = profile(PROFILES[0]);
    cfg.relative_e = false;
    for (kind, _) in BRIDGES {
        let err = bridge(&cfg, kind, &[0., 127., 127.005, 254.]).unwrap_err();
        assert!(
            matches!(err, GcodeError::InvalidBridge { reason, .. }
            if reason.contains("extrusion")),
            "{err}"
        );
    }
}

#[test]
fn positive_bridge_flow_must_survive_output_rounding() {
    for (kind, label) in BRIDGES {
        for relative in [true, false] {
            let mut cfg = profile(PROFILES[0]);
            cfg.relative_e = relative;
            cfg.bridge_span_flow = -0.00399999996;
            let err = stroke(&cfg, kind, 255.).unwrap_err();
            assert!(
                matches!(err, GcodeError::InvalidBridge { feature, reason, .. }
                if feature == label && reason.contains("extrusion")),
                "{err}"
            );
            cfg.bridge_span_flow = 0.;
            cfg.max_volumetric_speed = 0.0001;
            let err = stroke(&cfg, kind, 30.).unwrap_err();
            assert!(
                matches!(err, GcodeError::InvalidBridge { feature, reason, .. }
                if feature == label && reason.contains("feed")),
                "{err}"
            );
        }
    }
}
