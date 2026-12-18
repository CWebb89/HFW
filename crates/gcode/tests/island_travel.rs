//! Replay the file between two separated towers, including sparse layers.

use hfw_config::PrinterConfig;
use hfw_engine::{run, Mesh, MeshTransform, Settings};
use hfw_gcode::{generate, verify, Gcode, MoveKind};
use hfw_kernel::V2;
use hfw_toolpath::PlannedLayer;
use hfw_walls::{Kind, Line};

fn towers(cfg: &PrinterConfig) -> Gcode {
    let tower = |x| {
        Mesh::box_mm(14., 12., 1.2)
            .unwrap()
            .transformed(MeshTransform {
                translation_mm: [x, 10., 0.],
                ..MeshTransform::default()
            })
            .unwrap()
    };
    let mesh = Mesh::merged(&[tower(10.), tower(40.)]).unwrap();
    let slice = |threads| {
        let mut settings = Settings::default();
        settings.apply_printer(cfg);
        settings.threads = threads;
        let job = run(&mesh, 0.2, 0.2, &settings).unwrap();
        generate(&job.layers, cfg, None).unwrap()
    };
    let output = slice(1);
    assert!(output.text == slice(4).text, "thread count changed travel");
    assert!(output.text.contains(";TYPE:Sparse infill"));
    let report = verify(&output.text, cfg);
    assert!(report.ok(), "{:?}", report.errors);
    assert_eq!(output.stats.travel_crossings, report.travel_crossings);
    assert!(report.travel_crossings > 0);
    output
}

fn config() -> PrinterConfig {
    PrinterConfig {
        keep_position: true,
        skirt_loops: 0,
        brim_loops: 0,
        top_layers: 1,
        bottom_layers: 1,
        gcode_resolution: 0.001,
        travel_slope: 1.5,
        travel_speed_z: 8.,
        z_hop: 0.6,
        travel_max_lift: 0.4,
        ..PrinterConfig::default()
    }
}

fn replay(cfg: &PrinterConfig) -> usize {
    let output = towers(cfg);
    let mut preview = output
        .moves
        .moves
        .iter()
        .filter(|m| m.kind != MoveKind::Seam);
    let mut pos = [cfg.bed_x * 0.5, cfg.bed_y * 0.5, 0.];
    let mut retracted = false;
    let mut restored = None;
    let mut printed_z = None;
    let mut gaps = 0;
    let mut restarts = 0;
    let mut wipe = false;
    for line in output.text.lines().skip_while(|l| *l != ";LAYER_CHANGE") {
        if line == ";LAYER_CHANGE" {
            printed_z = None;
        }
        if line == ";WIPE" {
            wipe = true;
        }
        let mut words = line.split_whitespace();
        let command = words.next();
        if !matches!(command, Some("G0" | "G1" | "G10" | "G11")) {
            continue;
        }
        let field = |key| {
            words
                .clone()
                .find_map(|s| s.strip_prefix(key)?.parse::<f64>().ok())
        };
        let from = pos;
        for (i, key) in ['X', 'Y', 'Z'].into_iter().enumerate() {
            pos[i] = field(key).unwrap_or(pos[i]);
        }
        let e = match command {
            Some("G10") => -cfg.retract_len,
            Some("G11") => cfg.retract_len,
            _ => field('E').unwrap_or(0.),
        };
        let kind = if e < 0. {
            assert!(!retracted && from == pos && e == -cfg.retract_len);
            retracted = true;
            MoveKind::Retract
        } else if e > 0. && from == pos {
            assert!(retracted && e == cfg.retract_len);
            retracted = false;
            restored = Some(pos);
            MoveKind::Unretract
        } else if e > 0. {
            assert!(!retracted, "{line}");
            if let Some(at) = restored.take() {
                assert_eq!(at, from, "restored away from next bead: {line}");
                restarts += 1;
            }
            assert_eq!(from[0] < 32., pos[0] < 32., "extrusion across gap");
            printed_z = Some(pos[2]);
            MoveKind::Extrude
        } else if std::mem::take(&mut wipe) {
            MoveKind::Wipe
        } else {
            if let Some(z) = printed_z {
                if (from[0] < 32.) != (pos[0] < 32.) {
                    gaps += 1;
                    assert!(retracted, "unretracted crossing: {line}");
                    let lift = (cfg.z_hop.min(cfg.travel_max_lift) * 1000.).round() / 1000.;
                    assert!((from[2] - z - lift).abs() < 1e-6, "gap: {from:?} -> {line}");
                    let end_lift = if cfg.travel_ramping_lift { 0. } else { lift };
                    assert!((pos[2] - z - end_lift).abs() < 1e-6, "{line}");
                }
            }
            MoveKind::Travel
        };
        let m = preview.next().unwrap();
        if kind == MoveKind::Travel && pos[2] != from[2] {
            let dz = (pos[2] - from[2]).abs();
            let len = (pos[0] - from[0]).hypot(pos[1] - from[1]).hypot(dz);
            let speed = field('F').unwrap() / 60.;
            assert!(
                speed * dz / len <= cfg.travel_speed_z + 1e-8,
                "{from:?} -> {line}"
            );
            assert!((m.speed - speed).abs() < 1e-8);
        }
        assert_eq!(m.kind, kind, "{line}");
        for (a, b) in m
            .start
            .into_iter()
            .chain(m.end)
            .zip(from.into_iter().chain(pos))
        {
            assert!(
                (a - b).abs() < 0.00051,
                "{from:?} -> {line}, preview: {m:?}"
            );
        }
    }
    assert!(preview.next().is_none());
    assert!(gaps >= output.moves.layers.len() && restarts >= gaps);
    eprintln!(
        "avoid={} wipe={} ramp={} gaps={gaps} wall crossings={} restores={restarts}",
        cfg.avoid_crossing_perimeters,
        cfg.wipe,
        cfg.travel_ramping_lift,
        output.stats.travel_crossings
    );
    gaps
}

#[test]
fn island_order_and_restarts() {
    let mut cfg = config();
    cfg.z_hop = 0.;
    cfg.avoid_crossing_perimeters = false;
    let rank_order = replay(&cfg);
    cfg.avoid_crossing_perimeters = true;
    let island_order = replay(&cfg);
    assert!(island_order < rank_order);
    cfg.wipe = true;
    cfg.firmware_retraction = true;
    replay(&cfg);
}

fn detour(open: bool, reverse: bool) -> Gcode {
    let cfg = PrinterConfig {
        bed_x: 60.,
        bed_y: 60.,
        avoid_crossing_perimeters_max_detour: 0.,
        only_retract_when_crossing_perimeters: true,
        retract_layer_change: false,
        travel_ramping_lift: true,
        ..config()
    };
    let line = |kind, closed, pts: &[(f64, f64)]| Line {
        pts: pts.iter().map(|&(x, y)| V2::new(x, y)).collect(),
        width: vec![0.4; pts.len()],
        closed,
        kind,
        flow: 1.,
        overhang: 0.,
        object: 0,
    };
    let square = line(
        Kind::Side(0),
        true,
        &[(28., 28.), (32., 28.), (32., 32.), (28., 32.)],
    );
    let mut paths = vec![square.clone()];
    if open {
        paths.push(line(
            Kind::Side(1),
            false,
            &[(32., 28.), (34., 26.), (34., 34.)],
        ));
    }
    paths.push(line(Kind::Infill, false, &[(38., 30.), (42., 30.)]));
    paths.push(line(Kind::Infill, false, &[(22., 30.), (18., 30.)]));
    let mut layers = Vec::new();
    if reverse {
        let base = line(
            Kind::Solid,
            false,
            &[(42., 30.), (42., 34.), (30., 34.), (30., 10.)],
        );
        layers.push(PlannedLayer {
            first: true,
            print_z: 0.2,
            reference: vec![square.pts.clone()],
            paths: vec![base],
            ..PlannedLayer::default()
        });
    }
    layers.push(PlannedLayer {
        index: layers.len(),
        first: !reverse,
        bottom_z: if reverse { 0.2 } else { 0. },
        print_z: if reverse { 0.4 } else { 0.2 },
        reference: vec![square.pts],
        paths,
        ..PlannedLayer::default()
    });
    let output = generate(&layers, &cfg, None).unwrap();
    let report = verify(&output.text, &cfg);
    assert!(report.ok(), "{:?}", report.errors);
    assert_eq!(report.travel_crossings, output.stats.travel_crossings);
    assert_eq!(report.travel_crossings > 0, open);
    output
}

#[test]
fn crossing_only_retraction_checks_detour_legs() {
    for (open, reverse) in [(false, false), (true, false), (true, true)] {
        let output = detour(open, reverse);
        let moves = &output.moves.moves;
        let start = moves
            .iter()
            .position(|m| m.feature == Some(hfw_gcode::Feature::Sparse))
            .unwrap();
        let end = moves
            .iter()
            .rposition(|m| m.feature == Some(hfw_gcode::Feature::Sparse))
            .unwrap();
        let exit = if reverse { 38. } else { 42. };
        assert_eq!(moves[start].end[0], exit);
        let travel = &moves[start + 1..end];
        let text = output.text.split_once(";TYPE:Sparse infill").unwrap().1;
        let mut lines = text
            .lines()
            .skip_while(|l| !l.contains(&format!("X{exit:.3} Y30.000 E")))
            .skip(1);
        if open {
            assert_eq!(travel.first().unwrap().kind, MoveKind::Retract);
            assert!(lines.next().unwrap().starts_with("G1 E-"));
        }
        let lift = lines.next().unwrap();
        assert!(
            lift.starts_with("G1 Z") && lift.ends_with(" F480"),
            "{lift}"
        );
        assert!(lines.next().unwrap().starts_with("G0 X"));
        let landing = lines.find(|l| l.starts_with("G1 X")).unwrap();
        assert!(landing.starts_with("G1 X22.000 Y30.000 Z"), "{landing}");
        if open {
            assert_eq!(travel.last().unwrap().kind, MoveKind::Unretract);
            assert!(lines.next().unwrap().starts_with("G1 E0.80000"));
        }
        assert!(lines.next().unwrap().starts_with("G1 X18.000 Y30.000 E"));
    }
}

#[test]
fn ordinary_hop_matches_preview() {
    replay(&config());
}

#[test]
fn ramp_lifts_before_crossing() {
    let mut cfg = config();
    cfg.travel_ramping_lift = true;
    replay(&cfg);
    cfg.gcode_resolution = 0.0125;
    cfg.z_hop = 0.39951;
    replay(&cfg);
}
