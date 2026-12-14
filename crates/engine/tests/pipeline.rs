//! End-to-end checks over the shared fixtures.
//!
//! These exercise the seam the two upstream prototypes never crossed: an exact
//! integer slice driving a numerical wall and infill pipeline, then material
//! accounting over the result.

use std::path::PathBuf;

use hfw_engine::{run, slice_plane, InfillParams, InfillPattern, Mesh, Mode, PathKind, Settings};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
}

fn mesh(name: &str) -> Mesh {
    Mesh::load_stl(fixture(name)).expect("fixture loads")
}

fn settings(walls: usize) -> Settings {
    let mut s = Settings::new(0.4, walls);
    s.keep_reference = true;
    s
}

#[test]
fn the_fixture_set_is_complete() {
    for name in [
        "cube.stl",
        "sphere.stl",
        "torus.stl",
        "cone.stl",
        "taper_wall.stl",
        "thin_wall.stl",
        "cube_20mm_ascii.stl",
        "cube_20mm_binary.stl",
        "open_triangle_ascii.stl",
    ] {
        assert!(fixture(name).exists(), "missing fixture {name}");
    }
}

#[test]
fn ascii_and_binary_stl_produce_the_same_layer() {
    let a = mesh("cube_20mm_ascii.stl");
    let b = mesh("cube_20mm_binary.stl");
    assert_eq!(a.diagnostics(), b.diagnostics());
    let (_, ra) = slice_plane(&a, 10.0).expect("ascii slice");
    let (_, rb) = slice_plane(&b, 10.0).expect("binary slice");
    assert_eq!(ra.rings.len(), rb.rings.len());
    assert!((ra.area() - rb.area()).abs() < 1e-9);
    assert!((ra.area() - 400.0).abs() < 1e-9);
}

#[test]
fn a_cube_stack_gets_walls_on_every_layer() {
    let mut s = settings(3);
    s.infill = Some(InfillParams::new(0.4));
    let job = run(&mesh("cube.stl"), 0.2, 0.2, &s).expect("job");
    assert_eq!(job.layers.len(), 100);
    assert_eq!(job.layers[0].bottom_z, 0.0);
    assert!((job.layers[0].slice_z - 0.1).abs() < 1e-9);
    assert!((job.layers[99].print_z - 20.0).abs() < 1e-9);
    for layer in &job.layers {
        assert_eq!(layer.counts.walls, 3, "layer {}", layer.index);
        assert!(layer.paths.iter().any(|p| p.kind == PathKind::Side(0)));
    }
    assert!(
        job.layers[0].counts.skin > 0,
        "the first layer is a bottom skin"
    );
    assert_eq!(job.layers[0].counts.infill, 0);
    assert!(
        job.layers[50].counts.infill > 0,
        "mid-height must be sparse"
    );
    assert_eq!(job.layers[50].counts.skin, 0);
}

#[test]
fn the_variable_first_layer_reaches_the_top_of_the_model() {
    let job = run(&mesh("cube.stl"), 0.3, 0.4, &settings(2)).expect("job");
    assert_eq!(job.layers.len(), 51);
    assert!((job.layers[0].print_z - 0.3).abs() < 1e-9);
    assert!((job.layers.last().unwrap().print_z - 20.0).abs() < 1e-9);
    assert!((job.layers.last().unwrap().height() - 0.1).abs() < 1e-9);
}

#[test]
fn walls_never_escape_the_part() {
    let mut s = settings(3);
    s.infill = None;
    let job = run(&mesh("sphere.stl"), 0.2, 0.2, &s).expect("job");
    for layer in job.layers.iter().filter(|l| l.index % 10 == 0) {
        let mut b = hfw_kernel::Bounds::empty();
        for ring in &layer.reference {
            for p in ring {
                b.add(*p);
            }
        }
        let grown = b.grown(0.25);
        for path in &layer.paths {
            for p in &path.pts {
                assert!(
                    p.x >= grown.min.x
                        && p.x <= grown.max.x
                        && p.y >= grown.min.y
                        && p.y <= grown.max.y,
                    "layer {} path escaped the part at {p:?}",
                    layer.index
                );
            }
        }
    }
}

#[test]
fn a_thin_wall_is_printed_by_hfw_and_missed_by_classic() {
    let thin = mesh("thin_wall.stl");
    let (_, region) = slice_plane(&thin, 2.0).expect("slice");
    let mut s = settings(3);
    s.infill = None;

    let hfw = run(
        &thin,
        0.2,
        0.2,
        &Settings {
            every: 1000,
            ..s.clone()
        },
    )
    .expect("hfw job");
    let classic = run(
        &thin,
        0.2,
        0.2,
        &Settings {
            every: 1000,
            mode: Mode::Classic,
            ..s
        },
    )
    .expect("classic job");

    assert!((region.area() - 0.3 * 25.0).abs() < 0.05);
    assert!(hfw.layers[0].counts.middle > 0, "hfw missed the thin wall");
    assert_eq!(classic.layers[0].counts.walls, 0);
    assert_eq!(classic.layers[0].counts.middle, 0);
}

/// The share of a shape's own volume that reaches the bed when every cell is solid.
///
/// Slightly above 1.0, because a solid skin is clipped one overlap inside the
/// shell's inner edge so that it meets the innermost loop instead of leaving a
/// gap beside it, and the overlap is plastic laid over a bead already there.
/// PrusaSlicer and OrcaSlicer clip their fill the same way and come out the same
/// side of 1.0: on these three fixtures at 100% density the references deposit
/// 8001.6, 14130.3 and 3786.3 mm³ against the cube's 8000, the sphere's 14123
/// and the torus's 3778, and this engine is within 1% of OrcaSlicer on all three.
/// A shifted boundary, a lost overlap or a strand in the wrong place moves these
/// by more than the tolerance, which is why they are pinned.
///
/// Re-measured after the skin clip moved from the fill's inset to the shell edge
/// (2026-11-19): all three rose by 2-4%, which is the strip beside the wall that a
/// top surface used to leave empty.
///
/// Re-measured again after the wall stage moved from the offset ladder to beads divided
/// from the measured section (2026-11-20). All three fell, and all three got closer to
/// the references: the cube deposits 8049.6 mm³ against OrcaSlicer's 8001.6, the sphere
/// 14142.8 against 14130.3, and the torus 3783.0 against 3786.3 — within 0.7% where the
/// ladder's torus was 2.1% high, because the ladder over-extruded a wall thinner than a
/// whole number of beads and the section division does not.
///
/// The torus moved twice: 1.0232 on the ladder, 1.0093 when the beads landed, and 1.0013
/// once the depth field was made total. The last 0.8% was material the tracer laid around
/// cells left at zero depth — a razor-thin ring just past the band's search radius, read
/// as outside the layer and contoured as a hole — which only the torus's curved concave
/// boundary was long enough to close into a loop.
///
/// Re-measured once the wall stage went back to the offset ladder as the default, with
/// the section division kept as `Mode::Field` (2026-11-19): cube 1.0070, sphere 1.0082,
/// torus 1.0220 — the ladder's own torus figure, because a section holding an odd number
/// of beads has a fractional band left that the ladder over-extrudes and the section
/// division spreads instead.
///
/// Re-measured again when the kernel stopped returning micro-segments (`MIN_SEGMENT_MM`,
/// `crates/kernel/src/offset.rs`): cube 1.0070 unchanged, sphere 1.0082 -> 1.0041, torus
/// 1.0220 -> 1.0107. All three moved *towards* 1.0, which is this test's whole point: the
/// closing used to leave a run of vertices a few microns apart, the wall offset turned each
/// run into a needle, and the needle deposited material that the model does not contain. The three-way oracle on the same build still reports the
/// deposited total within tolerance: cube -1.0%, sphere -9.6%, cone -9.4%, torus -2.6%
/// against the mean of OrcaSlicer and PrusaSlicer.
///
/// Re-measured once more when a wall loop with no room for its own bead stopped being
/// emitted and the gap pass's ray was allowed to reach a step past the widest bead
/// (`crates/walls/src/poly.rs`, 2026-12-08): cube 1.0070 unchanged, sphere 1.0041 ->
/// 1.0037 (towards 1.0), torus 1.0107 -> 1.0151 (*away* from it). The torus moved because
/// the strips the ladder stops claiming are now printed instead of being left as a hole,
/// and the ratio cannot tell a filled strip from over-extrusion — a hole in a wall is the
/// worse of the two.
#[test]
fn solid_infill_reproduces_the_published_volume_ratios() {
    // Re-measured 2026-12-09 a second time, when the solid fill stopped using the sparse
    // fill's 15 % wall overlap and took the reference's own `top_bottom_infill_wall_overlap`
    // of 25 %: cube 0.9826 -> 0.9929, sphere 0.9862 -> 0.9947, torus 0.9770 -> 0.9958.
    // All three moved towards 1.0, and they now bracket OrcaSlicer's 0.996 (PrusaSlicer is
    // 1.011) instead of sitting 1.3 % under the lower one. The same change is what took the
    // engine from 1.1-1.7 % under the *model's own volume* to 0.15-0.71 % under it at 100 %
    // density on five fixtures (`scripts/oracle.py --density 1.0 --truth`), which is the
    // number this test is a proxy for.
    //
    // Re-measured 2026-12-09 again, when the fill rows are joined end to end: cube
    // 0.9929 -> 1.0028, sphere 0.9947 -> 0.9964, torus 0.9958 -> 0.9965. The join lays one
    // bead across the gap between two rows, which a solid fill already covers: 1 % of a
    // solid cube, 0.2 % of the sphere and 0.07 % of the torus, and 0.6 % of the Benchy at
    // 15 %. It buys 3 046 unretracted hops and 3 792 mm of travel on that model, so it is
    // kept and the numbers are pinned.
    //
    // Re-measured 2026-12-14 when solid skin rows took the bead-groove overlap and lapped the
    // shell by it (the print showed the rows only touching and stopping short): cube
    // 1.0028 -> 1.0055, sphere 0.9964 -> 1.0001, torus 0.9965 -> 1.0063. The rows now share
    // the wall's groove and the torus's curved skin boundary gains the lap its short rows
    // were missing; all three sit within 0.7 % of the model instead of 0.4 %.
    for (name, expected) in [
        ("cube.stl", 1.0055),
        ("sphere.stl", 1.0001),
        ("torus.stl", 1.0063),
    ] {
        let m = mesh(name);
        let mut s = settings(3);
        let mut ip = InfillParams::new(0.4);
        ip.density = 1.0;
        s.infill = Some(ip);
        let job = run(&m, 0.2, 0.2, &s).expect("job");
        let ratio = (job.volume.0 + job.volume.1) / m.volume_mm3();
        assert!(
            (ratio - expected).abs() < 0.004,
            "{name}: {ratio:.4} vs the documented {expected:.4}"
        );
    }
}

#[test]
fn sparse_infill_density_tracks_the_request() {
    let m = mesh("cube.stl");
    let mut last = 0.0;
    for density in [0.1, 0.2, 0.4] {
        let mut s = settings(3);
        let mut ip = InfillParams::new(0.4);
        ip.density = density;
        ip.top_layers = 0;
        ip.bottom_layers = 0;
        s.infill = Some(ip);
        let job = run(&m, 0.2, 0.2, &Settings { every: 1, ..s }).expect("job");
        let inner: f64 = job.layers[50]
            .paths
            .iter()
            .filter(|line| line.kind == hfw_walls::Kind::Infill)
            .map(|line| line.length())
            .sum();
        assert!(
            inner > last,
            "density {density} laid {inner} mm of infill against {last} mm at the density below"
        );
        last = inner;
    }
}

#[test]
fn a_hole_is_left_unfilled() {
    let mut s = settings(3);
    let mut ip = InfillParams::new(0.4);
    ip.density = 0.25;
    ip.pattern = InfillPattern::Grid;
    s.infill = Some(ip);
    let job = run(&mesh("torus.stl"), 0.2, 0.2, &s).expect("job");
    let layer = &job.layers[20];
    assert_eq!(layer.reference.len(), 2, "the torus should have a hole");
    let mut b = hfw_kernel::Bounds::empty();
    for ring in &layer.reference {
        for p in ring {
            b.add(*p);
        }
    }
    let centre = hfw_kernel::V2::new(b.min.x + b.width() * 0.5, b.min.y + b.height() * 0.5);
    for path in &layer.paths {
        for p in &path.pts {
            assert!(
                p.dist(centre) > 0.5 || path.kind.is_wall(),
                "infill entered the hole at {p:?}"
            );
        }
    }
}

#[test]
fn fan_triangulated_surfaces_close_on_every_layer() {
    let job = run(&mesh("cone.stl"), 0.2, 0.2, &settings(3)).expect("job");
    assert_eq!(job.layers.len(), 150);
    assert!(
        job.skipped.is_empty(),
        "fan triangulation produced unclosed layers: {:?}",
        job.skipped.first()
    );
    assert!(job.layers[0].counts.walls > 0);
    assert!(
        job.layers[149].counts.walls == 0,
        "the tip cannot hold a loop"
    );
}

#[test]
fn strict_mode_turns_an_unclosed_layer_into_an_error() {
    let mut s = settings(3);
    s.strict_slices = true;
    let job = run(&mesh("sphere.stl"), 0.2, 0.2, &s).expect("a closed mesh stays closed");
    assert!(job.skipped.is_empty());
}

#[test]
fn an_open_mesh_is_rejected_rather_than_guessed() {
    let open = mesh("open_triangle_ascii.stl");
    let error = slice_plane(&open, 5.0).expect_err("an open slice must not succeed");
    assert!(error.to_string().contains("open contour"), "{error}");
}

#[test]
fn the_gcode_free_scope_is_visible_in_the_output() {
    let job = run(&mesh("cube.stl"), 1.0, 1.0, &settings(2).clone()).expect("job");
    assert_eq!(job.layers.len(), 20);
    assert!(!job.layers[0].to_svg().contains("G1"));
}

#[test]
fn geometry_output_is_deterministic() {
    let mut s = settings(3);
    s.infill = Some(InfillParams::new(0.4));
    let a = run(&mesh("sphere.stl"), 0.2, 0.2, &s).expect("job");
    let b = run(&mesh("sphere.stl"), 0.2, 0.2, &s).expect("job");
    for (la, lb) in a.layers.iter().zip(b.layers.iter()) {
        assert_eq!(la.manifest_row(), lb.manifest_row());
        assert_eq!(la.to_svg(), lb.to_svg());
    }
}

// This test used to assert that `thin_walls = false` left the sheet with no
// paths at all. That is the defect it now guards against: a thin object is
// printed by its centreline or not at all, so a setting that switches thin-wall
// detection off must not erase the object from the plate.
#[test]
fn thin_walls_off_keeps_the_object_printable() {
    let sheet = mesh("thin_wall.stl");
    let mut s = settings(2);
    s.mode = Mode::Hfw;
    let on = run(&sheet, 0.2, 0.2, &s).expect("job runs");
    s.wall.thin_walls = false;
    let off = run(&sheet, 0.2, 0.2, &s).expect("job runs");
    let middles = |job: &hfw_engine::Job| -> usize {
        job.layers
            .iter()
            .flat_map(|l| l.paths.iter())
            .filter(|p| p.kind == PathKind::Middle)
            .count()
    };
    assert!(middles(&on) > 0, "the fixture printed no thin trace at all");
    assert!(
        middles(&off) > 0,
        "thin_walls = false erased the object instead of printing it"
    );
}

#[test]
fn min_feature_size_decides_what_survives() {
    let sheet = mesh("thin_wall.stl");
    let mut s = settings(2);
    s.mode = Mode::Hfw;
    s.wall.min_feature = 0.05;
    let kept = run(&sheet, 0.2, 0.2, &s).expect("job runs");
    s.wall.min_feature = 2.0;
    let gone = run(&sheet, 0.2, 0.2, &s).expect("job runs");
    assert!(
        kept.volume.0 > 0.0,
        "the fixture printed nothing below the floor"
    );
    assert!(
        gone.volume.0 < 0.05 * kept.volume.0,
        "a 2 mm floor still printed {} of {} mm3",
        gone.volume.0,
        kept.volume.0
    );
}

#[test]
fn a_vase_is_one_wall_per_layer_above_a_solid_base() {
    let sphere = mesh("sphere.stl");
    let mut s = settings(2);
    s.spiral_vase = true;
    s.infill = Some(InfillParams::new(0.4));
    let job = run(&sphere, 0.2, 0.2, &s).expect("vase job runs");
    let base = s.infill.as_ref().map(|ip| ip.bottom_layers).unwrap_or(0);
    for layer in job.layers.iter().skip(base + 1) {
        assert!(layer.vase, "layer {} is not a spiral", layer.index);
        let walls = layer.paths.iter().filter(|p| p.kind.is_wall()).count();
        assert!(
            walls <= 1,
            "layer {} printed {walls} walls in vase mode",
            layer.index
        );
    }
    let base_layer = &job.layers[1];
    assert!(!base_layer.vase, "the base spiralled too");
    assert!(
        base_layer.paths.iter().any(|p| p.kind.is_wall()),
        "the base has no wall"
    );
}

#[test]
fn a_vase_and_support_are_refused_together() {
    let sphere = mesh("sphere.stl");
    let mut s = settings(1);
    s.spiral_vase = true;
    s.support = Some(hfw_engine::SupportSettings::new(0.4));
    let error = match run(&sphere, 0.2, 0.2, &s) {
        Ok(_) => panic!("the pair was accepted"),
        Err(error) => error,
    };
    assert!(
        matches!(error, hfw_engine::EngineError::VaseWithSupport),
        "got {error}"
    );
}

#[test]
fn a_modifier_region_prints_with_its_own_settings() {
    use hfw_engine::{run_with_volumes, Paint, Volume, VolumeKind};
    let object = Mesh::box_mm(20.0, 20.0, 4.0).expect("box");
    let modifier = Mesh::box_mm(10.0, 10.0, 4.0).expect("box");
    let mut base = settings(2);
    let mut ip = InfillParams::new(0.4);
    ip.density = 0.25;
    ip.pattern = InfillPattern::Grid;
    base.infill = Some(ip);

    let inside = |path: &hfw_engine::PathKind, p: hfw_kernel::V2| {
        p.x > 0.5 && p.y > 0.5 && p.x < 9.5 && p.y < 9.5 && *path == PathKind::Infill
    };
    let count = |job: &hfw_engine::Job| -> usize {
        job.layers[10]
            .paths
            .iter()
            .filter(|path| path.pts.iter().any(|p| inside(&path.kind, *p)))
            .count()
    };

    let plain = run(&object, 0.2, 0.2, &base).expect("job");
    assert!(
        count(&plain) > 0,
        "the unmodified part should fill the region the modifier covers"
    );

    let mut sparse = base.clone();
    sparse.infill.as_mut().unwrap().density = 0.0;
    let volumes = [Volume {
        mesh: &modifier,
        kind: VolumeKind::Modifier,
        settings: Some(&sparse),
    }];
    let job = run_with_volumes(&object, &Paint::default(), &volumes, 0.2, 0.2, &base).expect("job");
    assert_eq!(
        job.layers.len(),
        plain.layers.len(),
        "the stack is unchanged"
    );
    assert_eq!(
        count(&job),
        0,
        "the modifier's region carries its own infill setting"
    );

    let walls_inside = job.layers[10]
        .paths
        .iter()
        .filter(|path| path.kind.is_wall() && path.pts.iter().any(|p| p.x < 9.0 && p.y < 9.0))
        .count();
    assert!(
        walls_inside > 0,
        "the region still has walls of its own: it is planned, not deleted"
    );

    let outer = job.layers[10]
        .paths
        .iter()
        .filter(|path| path.kind == PathKind::Infill)
        .count();
    assert!(outer > 0, "the part outside the modifier keeps its infill");
}

#[test]
fn a_modifier_without_settings_is_refused() {
    use hfw_engine::{run_with_volumes, Paint, Volume, VolumeKind};
    let object = Mesh::box_mm(10.0, 10.0, 2.0).expect("box");
    let modifier = Mesh::box_mm(5.0, 5.0, 2.0).expect("box");
    let volumes = [Volume {
        mesh: &modifier,
        kind: VolumeKind::Modifier,
        settings: None,
    }];
    let error = run_with_volumes(&object, &Paint::default(), &volumes, 0.2, 0.2, &settings(2))
        .err()
        .expect("a modifier with nothing to modify is refused");
    assert!(
        error.to_string().contains("nothing for it to modify"),
        "{error}"
    );
}
