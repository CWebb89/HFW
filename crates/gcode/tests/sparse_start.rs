//! Sparse direction must not feed back into ordering or bypass ordinary travel.

use hfw_config::PrinterConfig;
use hfw_gcode::{generate, Feature, Gcode, MoveKind};
use hfw_kernel::V2;
use hfw_toolpath::PlannedLayer;
use hfw_walls::{Kind, Line};

fn line(kind: Kind, pts: &[(f64, f64)]) -> Line {
    Line {
        pts: pts.iter().map(|&(x, y)| V2::new(x, y)).collect(),
        width: vec![0.4; pts.len()],
        closed: false,
        kind,
        flow: 1.0,
        overhang: 0.0,
        object: 0,
    }
}

fn job(layers: Vec<Vec<Line>>) -> Gcode {
    let cfg = PrinterConfig {
        keep_position: true,
        skirt_loops: 0,
        avoid_crossing_perimeters: false,
        retract_layer_change: false,
        only_retract_when_crossing_perimeters: false,
        retract_len: 0.5,
        retract_min_travel: 1.5,
        infill_retract_min_travel: 1.5,
        wipe: false,
        gcode_resolution: 0.001,
        ..PrinterConfig::default()
    };
    let plan: Vec<_> = layers
        .into_iter()
        .enumerate()
        .map(|(index, paths)| PlannedLayer {
            index,
            bottom_z: index as f64 * 0.2,
            print_z: (index + 1) as f64 * 0.2,
            first: index == 0,
            reference: vec![vec![V2::new(5., 5.), V2::new(25., 5.), V2::new(25., 25.)]],
            paths,
            ..PlannedLayer::default()
        })
        .collect();
    generate(&plan, &cfg, None).unwrap()
}

fn strokes(g: &Gcode, layer: u32) -> Vec<(Feature, f64, f64)> {
    g.moves
        .moves
        .iter()
        .filter(|m| m.layer == layer && m.kind == MoveKind::Extrude)
        .map(|m| (m.feature.unwrap(), m.start[0], m.end[0]))
        .collect()
}

fn base() -> Vec<Line> {
    vec![line(Kind::Solid, &[(20., 10.), (20., 9.), (10., 9.)])]
}

fn sparse() -> Line {
    line(Kind::Infill, &[(10., 10.), (20., 10.)])
}

#[test]
fn sparse_start_keeps_nearest_path_order_but_travels_from_the_real_exit() {
    let g = job(vec![
        base(),
        vec![
            sparse(),
            line(Kind::Infill, &[(10., 12.), (12., 12.)]),
            line(Kind::Infill, &[(18., 11.), (20., 11.)]),
        ],
    ]);
    assert_eq!(
        strokes(&g, 1),
        vec![
            (Feature::Sparse, 20., 10.),
            (Feature::Sparse, 20., 18.),
            (Feature::Sparse, 12., 10.),
        ]
    );
    let moves = &g.moves.moves;
    let first = moves
        .iter()
        .position(|m| m.feature == Some(Feature::Sparse))
        .unwrap();
    for i in [first, first + 4] {
        assert_eq!(moves[i - 3].kind, MoveKind::Retract);
        assert_eq!(moves[i - 2].kind, MoveKind::Travel);
        assert_eq!(moves[i - 2].start[..2], moves[i - 4].end[..2]);
        assert_eq!(moves[i - 2].end, moves[i].start);
        assert_eq!(moves[i - 1].kind, MoveKind::Unretract);
        assert_eq!(moves[i - 1].start, moves[i].start);
    }
}

#[test]
fn sparse_start_keeps_the_next_layers_order_after_a_final_reversal() {
    let g = job(vec![
        base(),
        vec![sparse()],
        vec![
            line(Kind::Solid, &[(10., 12.), (12., 12.)]),
            line(Kind::Solid, &[(18., 12.), (20., 12.)]),
        ],
    ]);
    assert_eq!(strokes(&g, 1), vec![(Feature::Sparse, 20., 10.)]);
    assert_eq!(
        strokes(&g, 2),
        vec![(Feature::Solid, 20., 18.), (Feature::Solid, 12., 10.)]
    );
}

#[test]
fn sparse_start_counts_earlier_material_not_future_bridges_or_skipped_layers() {
    let earlier = line(Kind::Solid, &[(20., 10.), (20., 9.), (10., 9.)]);
    let later = line(Kind::InternalBridge, &[(10., 10.), (11., 10.)]);
    let g = job(vec![
        vec![line(Kind::Solid, &[(21., 10.), (22., 10.)])],
        vec![later, sparse(), earlier],
    ]);
    assert_eq!(strokes(&g, 1)[2], (Feature::Sparse, 20., 10.));
    let gap = job(vec![base(), vec![], vec![sparse()]]);
    assert_eq!(strokes(&gap, 1), vec![(Feature::Sparse, 10., 20.)]);
}

#[test]
fn sparse_start_shortens_a_clear_lead_without_changing_the_stroke() {
    let lower = line(Kind::Solid, &[(19., 11.), (19., 9.), (10., 9.)]);
    let plan = vec![vec![lower], vec![sparse()]];
    let g = job(plan.clone());
    assert_eq!(strokes(&g, 1), vec![(Feature::Sparse, 20., 10.)]);
    assert_eq!(g.text, job(plan).text);
}

#[test]
fn sparse_start_leaves_joined_rows_other_features_and_bed_strokes_alone() {
    let joined = line(Kind::Infill, &[(10., 10.), (15., 11.), (20., 10.)]);
    assert_eq!(
        strokes(&job(vec![base(), vec![joined]]), 1),
        vec![(Feature::Sparse, 10., 15.), (Feature::Sparse, 15., 20.)]
    );
    let mut solid = sparse();
    solid.kind = Kind::Solid;
    assert_eq!(
        strokes(&job(vec![base(), vec![solid]]), 1),
        vec![(Feature::Solid, 10., 20.)]
    );
    let mut bed = base();
    bed.push(sparse());
    assert_eq!(strokes(&job(vec![bed]), 0)[2], (Feature::Sparse, 10., 20.));
}
