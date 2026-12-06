//! Where a wall's staircase enters.
//!
//! `docs/BUGS.md`, "Wall contours arrive staircased": a curved wall comes out of the planner as a
//! polyline with right angles at bead scale — 52 joints over 60 degrees on the Benchy's layer 100 —
//! and a preview draws that as steps, because it is steps. This measures the same statistic at each
//! stage that can put one there, so the fix goes where the defect is instead of where it shows.
//!
//! The stages, in the order a layer passes through them:
//!
//! 1. the **exact cross-section** the mesh slices to (`PlannedLayer::reference`),
//! 2. that section after the region builder has united and closed it,
//! 3. the **wall paths** the planner emits (`PlannedLayer::paths`),
//! 4. and the same paths as the G-code writer sees them, which snap to `gcode_resolution`.
//!
//! A stage that already has the staircase owns it; a stage that is smooth did not cause it. Run:
//!
//! ```fish
//! cargo test --release -p hfw-engine --test wall_turns -- --ignored --nocapture
//! ```
//!
//! `HFW_TURNS_MODEL` overrides the fixture, which is how the same table is taken on the owner's
//! Benchy without this repository depending on a file in somebody's downloads directory.

use std::path::PathBuf;

use hfw_engine::{run, slice_plane, Mesh, Settings};
use hfw_kernel::V2;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
}

/// The bands a turn histogram is counted in, in degrees.
const BANDS: [(f64, f64); 4] = [(0.0, 5.0), (5.0, 20.0), (20.0, 60.0), (60.0, 180.0)];

/// One measured joint: its turn in degrees, the three points, and the two chords either side.
type Joint = (f64, (f64, f64), (f64, f64), (f64, f64), f64, f64);

/// A turn histogram over a closed ring, plus the ring's vertex count.
#[derive(Default, Debug)]
struct Turns {
    counts: [usize; 4],
    joints: usize,
    /// Consecutive points closer together than a micron: a zero-length segment, which has no
    /// direction, so any turn measured across it is meaningless and any offset through it is
    /// undefined.
    duplicates: usize,
    /// Turns measured only between chords long enough to be drawn as a bead (0.1 mm, a quarter of
    /// a 0.4 mm bead's width — the preview skips anything shorter). This is the number that decides
    /// what a picture shows; the raw count includes turns between segments no reader ever sees.
    drawn: [usize; 4],
    /// A point the ring leaves and comes straight back to (`A -> B -> A`): a needle of no width,
    /// which is what a preview draws as a spike standing out of a wall.
    needles: usize,
    longest: f64,
    /// The shortest segment in the ring. A ring cannot be smoother than its shortest edge is long.
    shortest: f64,
    /// The sharpest turn, in degrees, and where it happened.
    sharpest: f64,
    at: (f64, f64),
}

impl Turns {
    fn over_ring(ring: &[V2]) -> Turns {
        let mut t = Turns {
            shortest: f64::MAX,
            ..Turns::default()
        };
        let n = ring.len();
        if n < 3 {
            return t;
        }
        for i in 0..n {
            let before = ring[(i + n - 1) % n];
            let here = ring[i];
            let after = ring[(i + 1) % n];
            let (dx1, dy1) = (here.x - before.x, here.y - before.y);
            let (dx2, dy2) = (after.x - here.x, after.y - here.y);
            let (l1, l2) = (dx1.hypot(dy1), dx2.hypot(dy2));
            if l1 <= 1e-6 {
                t.duplicates += 1;
                continue;
            }
            if l2 <= 1e-6 {
                continue;
            }
            let cos = ((dx1 * dx2 + dy1 * dy2) / (l1 * l2)).clamp(-1.0, 1.0);
            let turn = cos.acos().to_degrees();
            t.joints += 1;
            // Leaving and coming straight back: the second chord returns to the first chord's
            // start, so the *next* turn is 180 too and the pair is one needle.
            if turn > 170.0 && (after.x - before.x).hypot(after.y - before.y) <= 1e-6 {
                t.needles += 1;
            }
            if l1 >= 0.1 && l2 >= 0.1 {
                for (index, (low, high)) in BANDS.iter().enumerate() {
                    if turn >= *low && turn < *high {
                        t.drawn[index] += 1;
                    }
                }
            }
            for (index, (low, high)) in BANDS.iter().enumerate() {
                if turn >= *low && turn < *high {
                    t.counts[index] += 1;
                }
            }
            if turn > t.sharpest {
                t.sharpest = turn;
                t.at = (here.x, here.y);
            }
            t.longest = t.longest.max(l1);
            t.shortest = t.shortest.min(l1);
        }
        t
    }

    fn over_rings(rings: &[Vec<V2>]) -> Turns {
        let mut total = Turns {
            shortest: f64::MAX,
            ..Turns::default()
        };
        for ring in rings {
            let one = Turns::over_ring(ring);
            for (index, count) in one.counts.iter().enumerate() {
                total.counts[index] += count;
            }
            total.joints += one.joints;
            for (index, count) in one.drawn.iter().enumerate() {
                total.drawn[index] += count;
            }
            total.duplicates += one.duplicates;
            total.needles += one.needles;
            total.longest = total.longest.max(one.longest);
            total.shortest = total.shortest.min(one.shortest);
            if one.sharpest > total.sharpest {
                total.sharpest = one.sharpest;
                total.at = one.at;
            }
        }
        total
    }

    /// The sharpest few turns with the three points that make them, nearest-sharpest first.
    fn dump(&self, rings: &[Vec<V2>], how_many: usize) -> String {
        // angle, before, here, after, the two chords.
        let mut worst: Vec<Joint> = Vec::new();
        for ring in rings {
            let n = ring.len();
            for i in 0..n {
                let (before, here, after) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
                let (dx1, dy1) = (here.x - before.x, here.y - before.y);
                let (dx2, dy2) = (after.x - here.x, after.y - here.y);
                let (l1, l2) = (dx1.hypot(dy1), dx2.hypot(dy2));
                if l1 <= 1e-9 || l2 <= 1e-9 {
                    worst.push((
                        180.0,
                        (before.x, before.y),
                        (here.x, here.y),
                        (after.x, after.y),
                        l1,
                        l2,
                    ));
                    continue;
                }
                let cos = ((dx1 * dx2 + dy1 * dy2) / (l1 * l2)).clamp(-1.0, 1.0);
                worst.push((
                    cos.acos().to_degrees(),
                    (before.x, before.y),
                    (here.x, here.y),
                    (after.x, after.y),
                    l1,
                    l2,
                ));
            }
        }
        worst.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        worst
            .iter()
            .take(how_many)
            .enumerate()
            .map(|(index, w)| {
                format!(
                    "    #{} {:6.1}°  ({:.4},{:.4}) -> ({:.4},{:.4}) -> ({:.4},{:.4})  chords {:.4} {:.4}",
                    index + 1,
                    w.0,
                    w.1.0,
                    w.1.1,
                    w.2.0,
                    w.2.1,
                    w.3.0,
                    w.3.1,
                    w.4,
                    w.5
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Ring count and each ring's size, which says whether a section is an annulus, one ring, or
    /// a self-touching polygon.
    fn shape(rings: &[Vec<V2>]) -> String {
        let areas: Vec<String> = rings
            .iter()
            .map(|r| {
                let a: f64 = (0..r.len())
                    .map(|i| {
                        let p = r[i];
                        let q = r[(i + 1) % r.len()];
                        p.x * q.y - q.x * p.y
                    })
                    .sum::<f64>()
                    * 0.5;
                format!("{}pts/{:.2}mm2", r.len(), a)
            })
            .collect();
        format!("{} rings: {}", rings.len(), areas.join(" "))
    }

    /// The neighbourhood of the sharpest turn, so a defect can be looked at instead of counted.
    fn neighbourhood(&self, rings: &[Vec<V2>], before: usize, after: usize) -> String {
        let mut best = (0.0f64, 0usize, 0usize);
        for (r, ring) in rings.iter().enumerate() {
            let n = ring.len();
            for i in 0..n {
                let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
                let (u, v) = (b - a, c - b);
                if u.len() < 1e-9 || v.len() < 1e-9 {
                    continue;
                }
                let cos = (u.x * v.x + u.y * v.y) / (u.len() * v.len());
                let turn = cos.clamp(-1.0, 1.0).acos().to_degrees();
                if turn > best.0 {
                    best = (turn, r, i);
                }
            }
        }
        let (turn, r, i) = best;
        let ring = &rings[r];
        let n = ring.len();
        let mut out = format!("    sharpest {turn:.1}° on ring {r} at index {i}/{n}:\n");
        for k in 0..=(before + after) {
            let idx = (i + n + k - before) % n;
            let point = ring[idx];
            let step = (ring[(idx + 1) % n] - point).len();
            out.push_str(&format!(
                "      [{idx:>4}] ({:>10.4},{:>10.4})  next chord {step:.6} mm\n",
                point.x, point.y
            ));
        }
        out
    }

    fn line(&self, stage: &str) -> String {
        format!(
            "{stage:32} vertices {:6}  <5° {:6}  5-20° {:6}  20-60° {:6}  >60° {:6}  \
             sharpest {:5.1}° at ({:.2}, {:.2})  longest chord {:.2} mm  \
             shortest chord {:.6}  duplicates {}  needles {}\n{:32}drawable turns <5° {:6}  \
             5-20° {:6}  20-60° {:6}  >60° {:6}",
            self.joints,
            self.counts[0],
            self.counts[1],
            self.counts[2],
            self.counts[3],
            self.sharpest,
            self.at.0,
            self.at.1,
            self.longest,
            if self.shortest.is_finite() {
                self.shortest
            } else {
                0.0
            },
            self.duplicates,
            self.needles,
            "",
            self.drawn[0],
            self.drawn[1],
            self.drawn[2],
            self.drawn[3],
        )
    }
}

fn settings() -> Settings {
    let mut s = Settings::new(0.4, 3);
    s.keep_reference = true;
    s
}

/// The region pipeline one operation at a time, which is where a staircase can be *born*.
///
/// `compensate_one` runs these in this order; a defect that appears at one of them is that
/// operation's, and the table says which.
#[test]
#[ignore = "diagnostic: the region pipeline one operation at a time"]
fn the_region_pipeline_one_operation_at_a_time() {
    for (name, z) in [("torus.stl", 4.0), ("torus.stl", 4.1), ("sphere.stl", 14.9)] {
        let mesh = Mesh::load_stl(fixture(name)).expect("fixture loads");
        // `run` prepares the mesh before it slices; a repair that moves a vertex can turn a smooth
        // contour into one with a kink where two repaired edges meet.
        let (repaired, report) = mesh.repair_basic().expect("repair");
        println!("\n=== {name} at z={z}, region pipeline (repair: {report:?}) ===");
        let (_, raw) = slice_plane(&repaired, z).expect("slice");
        println!("   {}", Turns::shape(&raw.rings));
        println!("{}", Turns::over_rings(&raw.rings).line("0. sliced"));
        let closed = hfw_walls::close_gaps(&raw, 0.049);
        println!("   {}", Turns::shape(&closed.rings));
        println!(
            "{}",
            Turns::over_rings(&closed.rings).line("1. close_gaps 0.049")
        );
        if std::env::var_os("HFW_TURNS_DUMP").is_some() {
            println!(
                "{}",
                Turns::over_rings(&closed.rings).neighbourhood(&closed.rings, 5, 5)
            );
        }
        let simplified = hfw_walls::simplify_region(&closed, 0.012);
        println!(
            "{}",
            Turns::over_rings(&simplified.rings).line("2. simplify 0.012")
        );
        // The ladder's first loop: a miter offset inward by one wall width.
        let offset = hfw_kernel::offset::offset_rings(
            &simplified.rings,
            -0.4,
            0.002,
            hfw_kernel::offset::Join::Miter,
        );
        println!(
            "{}",
            Turns::over_rings(&offset).line("3. miter offset -0.4")
        );
    }
}

/// The same table for one fixture, at the layer nearest `z`.
fn measure(name: &str, z: f64, layer_height: f64) {
    let path = match std::env::var_os("HFW_TURNS_MODEL") {
        Some(custom) => PathBuf::from(custom),
        None => fixture(name),
    };
    let mesh = Mesh::load_stl(&path).expect("fixture loads");
    let (slice_layer, region) = slice_plane(&mesh, z).expect("slice");
    let d = &slice_layer.diagnostics;
    println!("\n=== {} at z={z} ===", path.display());
    println!(
        "   slice: {} contours, {} raw segments, {} dups removed, {} branch points, \
         {} gaps closed (largest {:.3} mm), {} contours dropped",
        d.contours_reconstructed,
        d.raw_segments,
        d.duplicate_segments_removed,
        d.branch_points,
        d.gaps_closed,
        d.gap_closed_nm as f64 / 1e6,
        d.contours_dropped
    );
    println!(
        "{}",
        Turns::over_rings(&region.rings).line("1. sliced section")
    );
    // The same section with its sub-5-micron segments collapsed. If the sharp turns survive they
    // are corners; if they vanish they were segments with no direction, which is a *slicer*
    // defect and not a wall one.
    let collapsed: Vec<Vec<V2>> = region
        .rings
        .iter()
        .map(|ring| hfw_kernel::without_micro_edges(ring))
        .collect();
    println!(
        "{}",
        Turns::over_rings(&collapsed).line("1b. sliced, micro-edges collapsed")
    );

    let job = run(&mesh, layer_height, layer_height, &settings()).expect("plan");
    let layer = job
        .layers
        .iter()
        .min_by(|a, b| {
            (a.slice_z - z)
                .abs()
                .partial_cmp(&(b.slice_z - z).abs())
                .unwrap()
        })
        .expect("a layer");
    println!(
        "   (the job's layer {} is at slice_z {:.4})",
        layer.index, layer.slice_z
    );
    println!(
        "{}",
        Turns::over_rings(&layer.reference).line("2. layer's reference section")
    );
    // The same operations on a fresh slice at that *exact* height: if this is clean, the junk in
    // the layer above came from somewhere else in `run` and not from the region pipeline.
    let (_, raw_here) = slice_plane(&mesh, layer.slice_z).expect("slice");
    let closed = hfw_walls::close_gaps(&raw_here, 0.049);
    println!(
        "{}",
        Turns::over_rings(&closed.rings).line("    . close_gaps alone")
    );
    let simplified = hfw_walls::simplify_region(&closed, 0.012);
    println!(
        "{}",
        Turns::over_rings(&simplified.rings).line("    . then simplify 0.012")
    );
    let walls: Vec<Vec<V2>> = layer
        .paths
        .iter()
        .filter(|p| p.kind.is_wall())
        .map(|p| p.pts.clone())
        .collect();
    println!(
        "{}",
        Turns::over_rings(&walls).line("3. wall paths, as planned")
    );
    // The ladder exactly as `crates/walls` builds it, one loop at a time: the same offsets, the same
    // arc tolerance the wall generator passes to the kernel (0.02), then the same simplify call
    // `push_loops` makes. This is the only way to say which loop a sliver is born in, because a
    // staged reproduction that uses a different offset or tolerance measures a different object —
    // the first version of this table offset by a whole `w` at a 0.002 tolerance and reported 26
    // sharp turns where the plan has 82.
    let p = hfw_walls::WallParams::new(0.4, 3);
    for i in 0..p.walls {
        let offset = p.loop_offset(i);
        let ring = hfw_kernel::offset::offset_rings(
            &layer.reference,
            -offset,
            0.02,
            hfw_kernel::offset::Join::Miter,
        );
        println!(
            "{}",
            Turns::over_rings(&ring).line(&format!(
                "3{}. offset -{offset:.2} loop {i}",
                (b'a' + i as u8) as char
            ))
        );
        let simplified: Vec<Vec<V2>> = ring
            .iter()
            .map(|ring| {
                let widths = vec![p.loop_width(i); ring.len()];
                hfw_walls::simplify(ring, &widths, p.simplify, 0.05 * p.w, true).0
            })
            .collect();
        println!(
            "{}",
            Turns::over_rings(&simplified).line(&format!("   . loop {i} after simplify"))
        );
        if std::env::var_os("HFW_TURNS_DUMP").is_some() {
            for simplify_at in [0.012, 0.05] {
                let s: Vec<Vec<V2>> = ring
                    .iter()
                    .map(|ring| {
                        let widths = vec![p.loop_width(i); ring.len()];
                        hfw_walls::simplify(ring, &widths, simplify_at, 0.05 * p.w, true).0
                    })
                    .collect();
                println!(
                    "{}",
                    Turns::over_rings(&s).line(&format!("   . loop {i} simplify {simplify_at}"))
                );
            }
        }
    }
    if std::env::var_os("HFW_TURNS_DUMP").is_some() {
        println!(
            "  sharpest joints in the region:\n{}",
            Turns::over_rings(&layer.reference).dump(&layer.reference, 8)
        );
        println!(
            "  sharpest joints in the wall paths:\n{}",
            Turns::over_rings(&walls).dump(&walls, 8)
        );
    }
    println!(
        "   ({} wall paths, {} paths in the layer)",
        walls.len(),
        layer.paths.len()
    );
}

#[test]
#[ignore = "diagnostic: prints the per-stage turn table"]
fn where_the_staircase_enters() {
    measure("sphere.stl", 15.0, 0.2);
    measure("torus.stl", 4.0, 0.2);
}

#[test]
#[ignore = "diagnostic: one model, one layer, from HFW_TURNS_MODEL/HFW_TURNS_Z"]
fn one_layer() {
    let z: f64 = std::env::var("HFW_TURNS_Z")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(10.0);
    let height: f64 = std::env::var("HFW_TURNS_HEIGHT")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(0.2);
    // The plan drawn as a picture: a staircase is obvious in an SVG and arguable in a histogram.
    let path = match std::env::var_os("HFW_TURNS_MODEL") {
        Some(custom) => PathBuf::from(custom),
        None => fixture("cube.stl"),
    };
    let mesh = Mesh::load_stl(&path).expect("fixture loads");
    let (layer, _) = slice_plane(&mesh, z).expect("slice");
    std::fs::write("/tmp/hfw-slice.svg", layer.to_svg(1.0).expect("svg")).expect("write");
    println!(
        "wrote /tmp/hfw-slice.svg ({} contours)",
        layer.contours.len()
    );
    measure("cube.stl", z, height);
}

/// The region builder must not be the thing that rounds a corner off, so this is the invariant the
/// fix has to keep: closing a section changes its vertex count by nothing on a smooth wall.
#[test]
fn the_region_of_a_sphere_is_as_smooth_as_its_slice() {
    let mesh = Mesh::load_stl(fixture("sphere.stl")).expect("fixture loads");
    let (_, region) = slice_plane(&mesh, 15.0).expect("slice");
    let turns = Turns::over_rings(&region.rings);
    assert_eq!(
        turns.joints,
        region.rings.iter().map(Vec::len).sum::<usize>()
    );
    // A sphere sliced at its equator is a chorded circle: every joint is a few degrees. Nothing in
    // the region builder may put a right angle there.
    assert_eq!(
        turns.counts[3],
        0,
        "the sliced section already has right angles: {}",
        turns.line("sliced")
    );
}

/// The section and one eroded ring drawn together, so a zero-width ribbon can be *seen*.
#[test]
#[ignore = "diagnostic: SVG of the section and one offset ring over a box"]
fn one_slot_svg() {
    let path = PathBuf::from(std::env::var("HFW_TURNS_MODEL").expect("model"));
    let z: f64 = std::env::var("HFW_TURNS_Z")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(10.9);
    let delta: f64 = std::env::var("HFW_TURNS_DELTA")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(-1.0);
    // The box, x0,y0,x1,y1.
    let raw = std::env::var("HFW_TURNS_BOX").unwrap_or("-9,-8,-2,-4".into());
    let v: Vec<f64> = raw.split(',').map(|s| s.parse().unwrap()).collect();
    let (x0, y0, x1, y1) = (v[0], v[1], v[2], v[3]);
    let scale: f64 = std::env::var("HFW_TURNS_SCALE")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(120.0);
    let (w, h) = ((x1 - x0) * scale, (y1 - y0) * scale);
    let tx = |p: V2| -> (f64, f64) { ((p.x - x0) * scale, (y1 - p.y) * scale) };
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" \
         viewBox=\"0 0 {w} {h}\"><rect width=\"{w}\" height=\"{h}\" fill=\"#101010\"/>"
    );
    let mesh = Mesh::load_stl(&path).expect("fixture loads");
    let (_, region) = slice_plane(&mesh, z).expect("slice");
    for ring in &region.rings {
        let d: Vec<String> = ring
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (a, b) = tx(*p);
                if i == 0 {
                    format!("M {a:.2} {b:.2}")
                } else {
                    format!("L {a:.2} {b:.2}")
                }
            })
            .collect();
        svg.push_str(&format!(
            "<path d=\"{}Z\" fill=\"none\" stroke=\"#4a6a8a\" stroke-width=\"0.7\"/>",
            d.join(" ")
        ));
    }
    let ring = hfw_kernel::offset::offset_rings(
        &region.rings,
        delta,
        0.02,
        hfw_kernel::offset::Join::Miter,
    );
    for (r, rr) in ring.iter().enumerate() {
        let d: Vec<String> = rr
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (a, b) = tx(*p);
                if i == 0 {
                    format!("M {a:.2} {b:.2}")
                } else {
                    format!("L {a:.2} {b:.2}")
                }
            })
            .collect();
        svg.push_str(&format!(
            "<path d=\"{}Z\" fill=\"none\" stroke=\"#{:06x}\" stroke-width=\"1.2\"/>",
            d.join(" "),
            0x404040 + 0x2f2f2f * (r as u32 % 4)
        ));
    }
    svg.push_str("</svg>");
    std::fs::write("/tmp/hfw-slot.svg", svg).expect("write");
    println!("wrote /tmp/hfw-slot.svg");
}

/// Are the plan's sharp turns the model's own corners, or new ones?
#[test]
#[ignore = "diagnostic: every drawable sharp turn, per stage, by place"]
fn where_the_corners_are() {
    let path = PathBuf::from(std::env::var("HFW_TURNS_MODEL").expect("model"));
    let z: f64 = std::env::var("HFW_TURNS_Z")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(10.9);
    let mesh = Mesh::load_stl(&path).expect("fixture loads");
    let (_, region) = slice_plane(&mesh, z).expect("slice");
    let closed = hfw_walls::close_gaps(&region, 0.049);
    let simplified = hfw_walls::simplify_region(&closed, 0.012);
    println!("\nsection, every turn over 60 degrees (drawable or not):");
    for ring in &region.rings {
        let n = ring.len();
        for i in 0..n {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let (u, v) = (b - a, c - b);
            if u.len() < 1e-9 || v.len() < 1e-9 {
                continue;
            }
            let cos = (u.x * v.x + u.y * v.y) / (u.len() * v.len());
            let turn = cos.clamp(-1.0, 1.0).acos().to_degrees();
            if turn > 60.0 {
                println!(
                    "  section {:6.1}° at ({:>9.4},{:>9.4})  chords {:.4} {:.4}",
                    turn,
                    b.x,
                    b.y,
                    u.len(),
                    v.len()
                );
            }
        }
    }
    println!(
        "section after the region builder's simplify: {} rings",
        simplified.rings.len()
    );
    let p = hfw_walls::WallParams::new(0.4, 3);
    for i in 0..p.walls {
        let offset = p.loop_offset(i);
        let ring = hfw_kernel::offset::offset_rings(
            &region.rings,
            -offset,
            0.02,
            hfw_kernel::offset::Join::Miter,
        );
        let simplified: Vec<Vec<V2>> = ring
            .iter()
            .map(|r| {
                let widths = vec![p.loop_width(i); r.len()];
                hfw_walls::simplify(r, &widths, p.simplify, 0.05 * p.w, true).0
            })
            .collect();
        for r in &simplified {
            let n = r.len();
            for k in 0..n {
                let (a, b, c) = (r[(k + n - 1) % n], r[k], r[(k + 1) % n]);
                let (u, v) = (b - a, c - b);
                if u.len() < 1e-9 || v.len() < 1e-9 {
                    continue;
                }
                let cos = (u.x * v.x + u.y * v.y) / (u.len() * v.len());
                let turn = cos.clamp(-1.0, 1.0).acos().to_degrees();
                if turn > 60.0 {
                    println!(
                        "  loop{i} {:6.1}° at ({:>9.4},{:>9.4})  chords {:.4} {:.4}",
                        turn,
                        b.x,
                        b.y,
                        u.len(),
                        v.len()
                    );
                }
            }
        }
    }
}

/// How thick the wall is, and how much room a loop has inside it.
///
/// A loop path is the boundary of the region eroded by the loop's own offset, so a wall exactly twice
/// the offset thick leaves a strip of no width: the ring that comes back is two lines a micron apart
/// with the run between them empty. This prints both numbers — the wall's own thickness, measured as
/// the distance from one contour to the other, and the mean strip each eroded ring encloses,
/// `2 · |area| / perimeter`.
#[test]
#[ignore = "diagnostic: the wall's thickness, and the strip each eroded ring encloses"]
fn a_wall_that_is_exactly_twice_the_offset_has_no_room() {
    let path = PathBuf::from(std::env::var("HFW_TURNS_MODEL").expect("model"));
    let z: f64 = std::env::var("HFW_TURNS_Z")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(10.9);
    let mesh = Mesh::load_stl(&path).expect("fixture loads");
    let (_, region) = slice_plane(&mesh, z).expect("slice");
    // The thickest pair of contours: the hull's outer surface and its inner one.
    let mut pairs: Vec<(f64, usize, usize, f64, f64)> = Vec::new();
    for a in 0..region.rings.len() {
        for b in 0..region.rings.len() {
            if a == b {
                continue;
            }
            let mut near = f64::MAX;
            let mut wide = 0.0f64;
            let mut sum = 0.0;
            let mut count = 0;
            for p in &region.rings[b] {
                let d = region.rings[a]
                    .iter()
                    .map(|q| (*q - *p).len())
                    .fold(f64::MAX, f64::min);
                near = near.min(d);
                wide = wide.max(d);
                sum += d;
                count += 1;
            }
            pairs.push((sum / count as f64, a, b, near, wide));
        }
    }
    pairs.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap());
    for (mean, a, b, near, wide) in pairs.iter().rev().take(4) {
        println!(
            "contour {a} -> contour {b}: mean {mean:.6} mm, nearest {near:.6}, farthest {wide:.6}"
        );
    }
    for delta in [-0.2, -0.6, -1.0, -1.2] {
        let rings = hfw_kernel::offset::offset_rings(
            &region.rings,
            delta,
            0.02,
            hfw_kernel::offset::Join::Miter,
        );
        println!("\noffset {delta:+.1} mm: {} rings", rings.len());
        for (r, ring) in rings.iter().enumerate() {
            let n = ring.len();
            let perimeter: f64 = (0..n).map(|i| (ring[(i + 1) % n] - ring[i]).len()).sum();
            let area = ring
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let q = ring[(i + 1) % n];
                    p.x * q.y - q.x * p.y
                })
                .sum::<f64>()
                .abs()
                * 0.5;
            println!(
                "  ring {r:>2}: {n:>5} points, perimeter {perimeter:9.3} mm, area {area:9.4} mm2, \
                 strip {:.4} mm wide",
                if perimeter > 0.0 {
                    2.0 * area / perimeter
                } else {
                    0.0
                }
            );
        }
    }
}

/// How wide the window is in which a loop's erosion collapses into a fold.
///
/// A fold is not a property of the shape in the large: it is what happens when an offset lands on the
/// shape's own scale. On the Benchy's layer 54 the third loop is clean at `-0.99` and `-1.01` mm and
/// folds at `-1.00`, which is why a fix cannot be "smooth the output" — the output is right on either
/// side of the knife.
#[test]
#[ignore = "diagnostic: the sharpest turn per offset, in steps of 0.005 mm"]
fn a_fold_is_a_coincidence_of_one_offset() {
    let path = PathBuf::from(std::env::var("HFW_TURNS_MODEL").expect("model"));
    let z: f64 = std::env::var("HFW_TURNS_Z")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(10.9);
    let mesh = Mesh::load_stl(&path).expect("fixture loads");
    let (_, region) = slice_plane(&mesh, z).expect("slice");
    for step in -4..=4 {
        let delta = -1.0 + 0.005 * step as f64;
        let ring = hfw_kernel::offset::offset_rings(
            &region.rings,
            delta,
            0.02,
            hfw_kernel::offset::Join::Miter,
        );
        let turns = Turns::over_rings(&ring);
        println!(
            "  offset {delta:+.3}: rings {:>2}, drawable >60° {:>3}, sharpest {:5.1}° at ({:.2}, {:.2})",
            ring.len(),
            turns.drawn[3],
            turns.sharpest,
            turns.at.0,
            turns.at.1
        );
    }
}
