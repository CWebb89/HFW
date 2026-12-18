//! Check support in the final motion, not just the projected masks.

use hfw_config::PrinterConfig;
use hfw_engine::{run_with_volumes, Mesh, MeshTransform, Paint, Settings, Volume, VolumeKind};
use hfw_gcode::{generate, verify};
use hfw_kernel::{seg_closest, V2};
use std::collections::BTreeMap;

fn slab(x: f64, z: f64, height: f64) -> Mesh {
    Mesh::box_mm(12., 12., height)
        .unwrap()
        .transformed(MeshTransform {
            translation_mm: [x, 10., z],
            ..MeshTransform::default()
        })
        .unwrap()
}

fn config(style: &str) -> PrinterConfig {
    PrinterConfig {
        keep_position: true,
        skirt_loops: 0,
        support: true,
        support_style: style.into(),
        ..PrinterConfig::default()
    }
}

fn export(parts: &[Mesh], blocker: Option<&Mesh>, cfg: &PrinterConfig) -> Vec<i32> {
    let mesh = Mesh::merged(parts).unwrap();
    let volume = blocker.map(|mesh| Volume {
        mesh,
        kind: VolumeKind::SupportBlocker,
        settings: None,
    });
    let slice = |threads| {
        let mut settings = Settings::default();
        settings.apply_printer(cfg);
        settings.threads = threads;
        settings.min_layer_height = 0.08;
        settings.max_layer_height = 0.3;
        let job = run_with_volumes(
            &mesh,
            &Paint::default(),
            volume.as_slice(),
            0.2,
            0.2,
            &settings,
        )
        .unwrap();
        (
            generate(&job.layers, cfg, None).unwrap().text,
            job.stats.support_incomplete,
            job.stats.detached_support_paths,
        )
    };
    let result = slice(1);
    assert!(result == slice(4), "thread count changed the export");
    let (text, incomplete, dropped) = result;
    let report = verify(&text, cfg);
    assert!(report.ok(), "{:?}", report.errors);
    let heights = support_heights(&text);
    assert_eq!(
        incomplete,
        blocker.is_some() || heights.is_empty(),
        "unexpected support diagnostic"
    );
    if cfg.support_style == "normal" && !heights.is_empty() {
        assert!(dropped > 0, "missing detached stroke diagnostic");
    }
    heights
}

type Segment = (V2, V2);

fn touches((a, b): Segment, (c, d): Segment) -> bool {
    let crosses = |p: V2, q: V2, r: V2, s: V2| (q - p).cross(r - p) * (q - p).cross(s - p) < 0.;
    (crosses(a, b, c, d) && crosses(c, d, a, b))
        || [(a, c, d), (b, c, d), (c, a, b), (d, a, b)]
            .iter()
            .any(|&(p, q, r)| seg_closest(p, q, r).0 < 0.4)
}

fn check_roots(z: i32, lines: &[Segment], below: &[Segment]) {
    let (mut rooted, mut loose): (Vec<_>, Vec<_>) = lines
        .iter()
        .copied()
        .partition(|&line| below.iter().any(|&base| touches(line, base)));
    while let Some(base) = rooted.pop() {
        loose.retain(|&line| {
            if touches(line, base) {
                rooted.push(line);
                false
            } else {
                true
            }
        });
    }
    assert!(
        loose.is_empty(),
        "disconnected support at {z}: {:?}",
        loose.first()
    );
}

fn support_heights(text: &str) -> Vec<i32> {
    let mut heights: BTreeMap<i32, Vec<Segment>> = BTreeMap::new();
    let mut model: BTreeMap<i32, Vec<Segment>> = BTreeMap::new();
    let mut support = false;
    let (mut x, mut y, mut z) = (0., 0., 0.);
    for line in text.lines() {
        if let Some(label) = line.strip_prefix(";TYPE:") {
            support = matches!(label, "Support" | "Support interface");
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
        let from = (x, y);
        x = field('X').unwrap_or(x);
        y = field('Y').unwrap_or(y);
        z = field('Z').unwrap_or(z);
        if from != (x, y) && field('E').unwrap_or(0.) > 0. {
            let target = if support {
                assert!((8.0..24.0).contains(&x) && (8.0..24.0).contains(&y));
                &mut heights
            } else {
                &mut model
            };
            target
                .entry((z * 1000.).round() as i32)
                .or_default()
                .push((V2::new(from.0, from.1), V2::new(x, y)));
        }
    }
    for (&z, lines) in &heights {
        if z > 200 {
            let below = heights
                .get(&(z - 200))
                .or_else(|| model.get(&(z - 200)))
                .expect("missing base");
            check_roots(z, lines, below);
        }
    }
    heights.into_keys().collect()
}

#[test]
fn support_alone_crosses_every_empty_slice() {
    let parts = [slab(32., 0., 0.6), slab(10., 2., 0.6)];
    for style in ["normal", "tree"] {
        let mut cfg = config(style);
        cfg.support_on_build_plate_only = true;
        assert_eq!(
            export(&parts, None, &cfg),
            [200, 400, 600, 800, 1000, 1200, 1400, 1600, 1800],
            "{style}"
        );
    }
}

#[test]
fn a_shelf_can_only_stand_on_the_lower_part_when_allowed() {
    let parts = [slab(10., 0., 0.6), slab(32., 0., 2.6), slab(10., 2., 0.6)];
    for style in ["normal", "tree"] {
        let mut cfg = config(style);
        assert_eq!(
            export(&parts, None, &cfg),
            [800, 1000, 1200, 1400, 1600, 1800],
            "{style}"
        );
        cfg.support_on_build_plate_only = true;
        assert!(
            export(&parts, None, &cfg).is_empty(),
            "{style} rests on the part"
        );
    }
}

#[test]
fn blocked_supports_do_not_start_in_air() {
    let parts = [slab(32., 0., 2.6), slab(10., 2., 0.6)];
    let blocker = slab(10., 0., 0.8);
    for style in ["tree", "normal"] {
        let heights = export(&parts, Some(&blocker), &config(style));
        assert!(heights.is_empty(), "{style} above blocker: {heights:?}");
    }
}

#[test]
fn blocking_one_roof_preserves_the_other_stack() {
    let parts = [slab(54., 0., 2.6), slab(10., 2., 0.6), slab(32., 2., 0.6)];
    let blocker = slab(32., 0., 0.8);
    for style in ["tree", "normal"] {
        assert_eq!(
            export(&parts, Some(&blocker), &config(style)),
            [200, 400, 600, 800, 1000, 1200, 1400, 1600, 1800],
            "{style}"
        );
    }
}

#[test]
fn a_modifier_boundary_inside_a_solid_is_not_a_roof() {
    let mesh = slab(10., 0., 2.6);
    let cap = slab(10., 2., 0.6);
    let mut settings = Settings::default();
    settings.apply_printer(&config("normal"));
    let slice = |group: &Settings| {
        let volume = Volume {
            mesh: &cap,
            kind: VolumeKind::Modifier,
            settings: Some(group),
        };
        run_with_volumes(&mesh, &Paint::default(), &[volume], 0.2, 0.2, &settings)
    };
    let job = slice(&settings).unwrap();
    assert!(!job.stats.support_incomplete);
    assert_eq!(job.stats.detached_support_paths, 0);
    assert!(job
        .layers
        .iter()
        .all(|layer| layer.counts.support + layer.counts.support_interface == 0));
    let mut conflicting = settings.clone();
    conflicting.support = None;
    assert!(matches!(
        slice(&conflicting),
        Err(hfw_engine::EngineError::ModifierSupportConflict)
    ));
}

#[test]
fn contact_uses_the_scheduled_thicknesses_below_the_roof() {
    let parts = [slab(32., 0., 1.8), slab(10., 1.2, 0.6)];
    for style in ["normal", "tree"] {
        let mut cfg = config(style);
        cfg.layer_height_profile = vec![(1.0, 0.1)];
        assert_eq!(
            export(&parts, None, &cfg),
            [200, 400, 600, 800, 1000],
            "{style}"
        );
    }
}
