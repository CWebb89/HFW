//! Is there a hole in the plan where the cabin's wall meets the deck?
//!
//! Reported from the window: "the gap at the bottom of the cabin is still there", with walls hidden
//! the bed's grid showing through the part around the cabin's foot. That is a hole in the *plan* —
//! nothing was laid there — or a hole in the drawing. Only the plan can say which, so this measures
//! the plan: it plans the whole stack, then for one layer it puts every bead's band back together and
//! reports the part of the layer no bead covers, with the width and the place of each piece. A groove
//! between two beads that touch is a line; a missing band is a strip with a width.
//!
//!   HFW_CABIN_MODEL=~/downloads/3DBenchy.stl HFW_CABIN_Z=9.2 \\
//!       cargo test --release -p hfw-engine --test cabin_base -- --ignored --nocapture

use std::path::PathBuf;

use hfw_engine::{run, Mesh, Settings};
use hfw_kernel::{difference_rings, offset_rings, ring_signed_area, Join, V2};
use hfw_walls::Kind;

fn model() -> PathBuf {
    match std::env::var_os("HFW_CABIN_MODEL") {
        Some(p) => PathBuf::from(p),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/cube.stl"),
    }
}

fn z_of() -> f64 {
    std::env::var("HFW_CABIN_Z")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(9.2)
}

/// The area a set of rings stands for: outer contours add, holes subtract.
///
/// Summing absolute areas — the first thing written here — counts every hole as material, and the
/// hull's own cavity is a hole: it turned a plan with no gaps in its walls into "232 mm²
/// uncovered, 31 %" and sent me looking for a hole that was the inside of the boat.
fn area(rings: &[Vec<V2>]) -> f64 {
    rings.iter().map(|r| ring_signed_area(r)).sum::<f64>().abs()
}

fn perimeter(ring: &[V2]) -> f64 {
    let mut s = 0.0;
    for i in 1..ring.len() {
        s += ring[i - 1].dist(ring[i]);
    }
    if ring.len() > 2 {
        s += ring[ring.len() - 1].dist(ring[0]);
    }
    s
}

/// The band one path's bead covers: what it reaches grown by half its width, less what survives
/// shrinking by the same. A path's width varies, so the band uses its own mean — the plan's bead is
/// one width per path in all but a few gap strands, and those are measured where they are laid.
fn band(pts: &[V2], width: f64) -> Vec<Vec<V2>> {
    if pts.len() < 3 || !(width.is_finite() && width > 0.0) {
        return Vec::new();
    }
    let mut ring = pts.to_vec();
    if ring_signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    let grown = offset_rings(&[ring.clone()], 0.5 * width, 0.02, Join::Miter);
    let shrunk = offset_rings(&[ring], -0.5 * width, 0.02, Join::Miter);
    difference_rings(&grown, &shrunk)
}

fn kind_name(kind: Kind) -> String {
    match kind {
        Kind::Side(i) => format!("Side({i})"),
        Kind::Middle => "Middle".to_owned(),
        Kind::TopSolid => "TopSolid".to_owned(),
        Kind::Solid => "Solid".to_owned(),
        Kind::Infill => "Infill".to_owned(),
        Kind::Bridge => "Bridge".to_owned(),
        Kind::BridgeAnchor => "BridgeAnchor".to_owned(),
        other => format!("{other:?}"),
    }
}

#[test]
#[ignore = "diagnostic: the uncovered part of one layer's plan, with where it is"]
fn what_the_plan_leaves_uncovered() {
    let path = model();
    let z = z_of();
    let mesh = Mesh::load_stl(&path).expect("model loads");
    let mut s = Settings::new(0.4, 3);
    s.keep_reference = true;
    // The overhang share is only measured when something would use it; this diagnostic is that
    // something.
    s.measure_overhang = true;
    // The uncovered measure only means something where the layer is meant to be solid: at 15 %
    // density the interior is air on purpose, and every piece of it reads as a gap.
    let density = std::env::var("HFW_CABIN_DENSITY")
        .ok()
        .and_then(|v| v.parse::<f64>().ok());
    if let (Some(d), Some(ip)) = (density, s.infill.as_mut()) {
        ip.density = d;
    }
    if std::env::var_os("HFW_CABIN_RAW").is_some() {
        // The exact slice at this height and one layer below it, before any planning: a ring that
        // exists on one and not the other is the model's, and one that exists in both is a stage's.
        for probe in [z - 0.2, z - 0.1, z, z + 0.1] {
            let (_, region) = hfw_engine::slice_plane(&mesh, probe).expect("slice");
            println!(
                "raw z={probe:.2}: {} rings, {:.2} mm², areas {:?}",
                region.rings.len(),
                area(&region.rings),
                region
                    .rings
                    .iter()
                    .map(|r| (ring_signed_area(r).abs() * 100.0).round() / 100.0)
                    .collect::<Vec<_>>()
            );
        }
        return;
    }
    let job = run(&mesh, 0.2, 0.2, &s).expect("job");
    if std::env::var_os("HFW_CABIN_SCAN").is_some() {
        let lo = z;
        let hi = std::env::var("HFW_CABIN_Z2")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(lo + 4.0);
        println!(
            "\n=== scan {} from z={lo:.1} to z={hi:.1} ===",
            path.display()
        );
        println!("layer    z   rings  walls  solid  top   infill   uncovered  widest piece");
        for layer in job
            .layers
            .iter()
            .filter(|l| l.slice_z >= lo && l.slice_z <= hi)
        {
            let region = &layer.reference;
            let mut rest = region.clone();
            let mut top = 0.0;
            let mut solid = 0.0;
            let mut infill = 0.0;
            let mut walls = 0.0;
            for line in &layer.paths {
                let laid = line.length() * line.mean_width();
                match line.kind {
                    Kind::TopSolid => top += laid,
                    Kind::Solid => solid += laid,
                    Kind::Infill => infill += laid,
                    k if k.is_wall() => walls += laid,
                    _ => {}
                }
                let covered = band(&line.pts, line.mean_width());
                if !covered.is_empty() {
                    rest = difference_rings(&rest, &covered);
                }
            }
            let widest = rest
                .iter()
                .filter(|r| r.len() >= 3)
                .map(|r| {
                    let a = ring_signed_area(r).abs();
                    (2.0 * a / perimeter(r).max(1e-9), a)
                })
                .filter(|(w, a)| *w >= 0.15 && *a >= 0.05)
                .fold(
                    (0.0, 0.0),
                    |acc, (w, a)| {
                        if w > acc.0 {
                            (w, a)
                        } else {
                            acc
                        }
                    },
                );
            println!(
                "{:>5} {:6.2}   {:>2}   {:6.1} {:6.1} {:6.1} {:7.1}   {:9.2}   {:.3} mm ({:.2} mm²)",
                layer.index,
                layer.slice_z,
                region.len(),
                walls,
                solid,
                top,
                infill,
                area(&rest),
                widest.0,
                widest.1
            );
        }
        return;
    }
    let Some(layer) = job.layers.iter().find(|l| l.slice_z >= z - 1e-9) else {
        panic!("no layer at {z}");
    };
    println!(
        "\n=== {} at z={:.3} (layer {}) ===",
        path.display(),
        layer.slice_z,
        layer.index
    );
    let region: Vec<Vec<V2>> = layer.reference.clone();
    println!(
        "layer {:.2} mm² in {} rings, plan {} paths",
        area(&region),
        region.len(),
        layer.paths.len()
    );

    if std::env::var_os("HFW_CABIN_DUMP").is_some() {
        println!("region rings:");
        for (i, ring) in region.iter().enumerate() {
            let (mut lo, mut hi) = (V2::new(f64::MAX, f64::MAX), V2::new(f64::MIN, f64::MIN));
            for q in ring {
                lo = V2::new(lo.x.min(q.x), lo.y.min(q.y));
                hi = V2::new(hi.x.max(q.x), hi.y.max(q.y));
            }
            println!(
                "  {i}: {:8.2} mm², {} pts, x {:.2}..{:.2}, y {:.2}..{:.2}",
                ring_signed_area(ring).abs(),
                ring.len(),
                lo.x,
                hi.x,
                lo.y,
                hi.y
            );
        }
        println!("paths:");
        for (i, line) in layer.paths.iter().enumerate() {
            let (mut lo, mut hi) = (V2::new(f64::MAX, f64::MAX), V2::new(f64::MIN, f64::MIN));
            for q in &line.pts {
                lo = V2::new(lo.x.min(q.x), lo.y.min(q.y));
                hi = V2::new(hi.x.max(q.x), hi.y.max(q.y));
            }
            println!(
                "  {i:>2}: {:<8} len {:7.2}, w {:.3}, {} pts, closed {}, x {:.2}..{:.2}, y {:.2}..{:.2}",
                kind_name(line.kind),
                line.length(),
                line.mean_width(),
                line.pts.len(),
                line.closed,
                lo.x,
                hi.x,
                lo.y,
                hi.y
            );
        }
        return;
    }

    if let Some(path) = std::env::var_os("HFW_CABIN_SVG") {
        // Draw the plan: the layer's material in grey, every bead's band in its own colour, and the
        // part of the layer no bead covers in red. A picture of the plan answers in one look what a
        // list of pieces cannot: where the hole is and what surrounds it.
        let scale = 12.0;
        let (mut lo, mut hi) = (V2::new(f64::MAX, f64::MAX), V2::new(f64::MIN, f64::MIN));
        for ring in &region {
            for q in ring {
                lo = V2::new(lo.x.min(q.x), lo.y.min(q.y));
                hi = V2::new(hi.x.max(q.x), hi.y.max(q.y));
            }
        }
        let (w, h) = ((hi.x - lo.x) * scale + 20.0, (hi.y - lo.y) * scale + 20.0);
        let mut svg = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='{w:.0}' height='{h:.0}' viewBox='0 0 {w:.0} {h:.0}'><rect width='{w:.0}' height='{h:.0}' fill='#101014'/>"
        );
        let mut poly = |ring: &[V2], fill: &str, opacity: f64| {
            let mut d = String::new();
            for (i, q) in ring.iter().enumerate() {
                let x = 10.0 + (q.x - lo.x) * scale;
                let y = 10.0 + (hi.y - q.y) * scale;
                d.push_str(&format!("{}{x:.2},{y:.2} ", if i == 0 { "M" } else { "L" }));
            }
            d.push('Z');
            svg.push_str(&format!(
                "<path d='{d}' fill='{fill}' fill-opacity='{opacity}' stroke='none'/>"
            ));
        };
        for ring in &region {
            poly(ring, "#2a2a33", 1.0);
        }
        let mut rest = region.clone();
        for line in &layer.paths {
            let covered = band(&line.pts, line.mean_width());
            if covered.is_empty() {
                continue;
            }
            rest = difference_rings(&rest, &covered);
            let paint = match line.kind {
                Kind::Side(0) => "#e07b39",
                Kind::Side(_) => "#e8c547",
                Kind::Middle => "#ff5fb0",
                Kind::Solid | Kind::TopSolid => "#3ad1b0",
                Kind::Infill => "#7f7fff",
                _ => "#9aa0b0",
            };
            for ring in &covered {
                poly(ring, paint, 0.85);
            }
        }
        for ring in &rest {
            poly(ring, "#ff2222", 0.9);
        }
        svg.push_str("</svg>");
        std::fs::write(&path, svg).expect("write the plan");
        println!("wrote {}", path.to_string_lossy());
        return;
    }

    if std::env::var_os("HFW_CABIN_OVERHANG").is_some() {
        // A wall that says it hangs over air, against the layer below's own cross-section. The
        // engine measures overhang on a raster mask; this asks the exact region the same question,
        // so a disagreement says which of the two is wrong.
        println!(
            "\n=== overhang against the layer below, z={:.2} ===\n",
            layer.slice_z
        );
        let below = layer
            .index
            .checked_sub(1)
            .and_then(|i| job.layers.get(i))
            .map(|l| hfw_kernel::RegionIndex::new(&l.reference));
        if let (Some(below_layer), Some(index)) = (
            layer.index.checked_sub(1).and_then(|i| job.layers.get(i)),
            below.as_ref(),
        ) {
            println!(
                "  layer below: index {}, z {:.2}, {} rings, {:.2} mm²",
                below_layer.index,
                below_layer.slice_z,
                below_layer.reference.len(),
                area(&below_layer.reference)
            );
            let segs = hfw_kernel::SegIndex::new(
                below_layer
                    .reference
                    .iter()
                    .flat_map(|r| r.windows(2).map(|w| (w[0], w[1])))
                    .collect::<Vec<_>>(),
                below_layer.reference.iter().flatten().fold(
                    hfw_kernel::Bounds::empty(),
                    |mut b, q| {
                        b.add(*q);
                        b
                    },
                ),
                2.0,
            );
            for q in [V2::new(0.0, 0.0), V2::new(-10.0, 0.0), V2::new(-15.0, 5.0)] {
                let near = segs.nearest(q, 4.0).map(|hit| hit.d);
                println!(
                    "  point ({:.1},{:.1}): inside {}, nearest boundary {:?}",
                    q.x,
                    q.y,
                    index.contains(q),
                    near
                );
            }
        }
        let mut tagged = 0;
        let mut wrongly = 0;
        for line in &layer.paths {
            if line.overhang < 0.5 || !line.kind.is_wall() {
                continue;
            }
            tagged += 1;
            let inside = below.as_ref().map(|index| {
                let n = line.pts.len();
                let step = (n / 8).max(1);
                let covered = line
                    .pts
                    .iter()
                    .step_by(step)
                    .filter(|q| index.contains(**q))
                    .count();
                (covered, line.pts.iter().step_by(step).count())
            });
            let (covered, sampled) = inside.unwrap_or((0, 1));
            let x0 = line.pts.iter().map(|q| q.x).fold(f64::MAX, f64::min);
            let x1 = line.pts.iter().map(|q| q.x).fold(f64::MIN, f64::max);
            let y0 = line.pts.iter().map(|q| q.y).fold(f64::MAX, f64::min);
            let y1 = line.pts.iter().map(|q| q.y).fold(f64::MIN, f64::max);
            println!(
                "  {:<10} {:5.2} overhang, {covered}/{sampled} of its samples on material, \
                 len {:6.2}, x {x0:.2}..{x1:.2}, y {y0:.2}..{y1:.2}",
                format!("{:?}", line.kind),
                line.overhang,
                line.length()
            );
            if covered * 2 >= sampled {
                wrongly += 1;
                continue;
            }
            if false {
                println!(
                    "  {:<10} {:.2} overhang, but {} of {} sampled points are inside the layer \
                     below — x {:.2}..{:.2}",
                    format!("{:?}", line.kind),
                    line.overhang,
                    covered,
                    sampled,
                    line.pts.iter().map(|q| q.x).fold(f64::MAX, f64::min),
                    line.pts.iter().map(|q| q.x).fold(f64::MIN, f64::max)
                );
            }
        }
        println!("  {tagged} wall paths say they hang over air; {wrongly} of them sit on material");
        return;
    }
    let mut by_kind: Vec<(String, usize, f64)> = Vec::new();
    for line in &layer.paths {
        let key = kind_name(line.kind);
        let laid = line.length() * line.mean_width();
        match by_kind.iter_mut().find(|(k, _, _)| *k == key) {
            Some(entry) => {
                entry.1 += 1;
                entry.2 += laid;
            }
            None => by_kind.push((key, 1, laid)),
        }
    }
    for (kind, count, laid) in &by_kind {
        println!("  {kind:<12} {count:>3} paths, {laid:>8.2} mm² of bead");
    }

    let mut rest = region.clone();
    for line in &layer.paths {
        let covered = band(&line.pts, line.mean_width());
        if !covered.is_empty() {
            rest = difference_rings(&rest, &covered);
        }
    }
    let left = area(&rest);
    println!(
        "uncovered: {left:.3} mm² of {:.2} mm² ({:.2} %), in {} piece(s)",
        area(&region),
        100.0 * left / area(&region).max(1e-9),
        rest.len()
    );
    let mut pieces: Vec<(f64, f64, V2, V2, f64)> = rest
        .iter()
        .filter(|r| r.len() >= 3)
        .map(|r| {
            let a = ring_signed_area(r).abs();
            let (mut lo, mut hi) = (V2::new(f64::MAX, f64::MAX), V2::new(f64::MIN, f64::MIN));
            for q in r {
                lo = V2::new(lo.x.min(q.x), lo.y.min(q.y));
                hi = V2::new(hi.x.max(q.x), hi.y.max(q.y));
            }
            let perim = perimeter(r);
            (a, perim, lo, hi, 2.0 * a / perim.max(1e-9))
        })
        .collect();
    pieces.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("worst 14 pieces by area (width = 2·area/perimeter):");
    for (i, (a, perim, lo, hi, width)) in pieces.iter().take(14).enumerate() {
        println!(
            "  {i:>2}: {a:7.3} mm², {perim:7.2} mm long, {width:.3} mm wide, \
             x {:.2}..{:.2}, y {:.2}..{:.2}",
            lo.x, hi.x, lo.y, hi.y
        );
    }
}
// ---------------------------------------------------------------------------------------------
// The gate: does the plan cover the layer?
//
// The diagnostic above measures the uncovered area by rebuilding each bead's band and subtracting
// it, which is exact for one bead and degenerates on a solid layer's long zigzag: the "ring" of an
// open polyline has no area, so its band is not a bead and the subtraction reports the layer's own
// interior as uncovered (measured at density 1.0 on the island fixture: 550 mm² of 803 mm², one
// "piece" larger than the layer). The measurement below is a different one, chosen because it
// cannot fail that way: a grid over the layer, every cell within half a bead of a path marked, and
// a distance transform for the rest. What it answers is "is any point of this layer further from a
// bead than a bead and a half" — a fact about the plan, not about two polygons agreeing.
// ---------------------------------------------------------------------------------------------

/// Distance from a point to a segment.
fn segment_distance(p: V2, a: V2, b: V2) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    if len2 <= 1e-18 {
        return p.dist(a);
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0);
    p.dist(V2::new(a.x + t * dx, a.y + t * dy))
}

/// The distance in millimetres from every grid cell to the nearest cell a bead covers.
///
/// A two-pass chamfer with eight neighbours at 1 and diagonals at sqrt(2), the approximation
/// `interior_depth` already uses and enough at a threshold of one bead.
fn distance_to_a_bead(layer: &hfw_engine::PlannedSlice, res: f64) -> (Vec<f32>, usize, usize, V2) {
    let mut lo = V2::new(f64::MAX, f64::MAX);
    let mut hi = V2::new(f64::MIN, f64::MIN);
    for ring in &layer.reference {
        for q in ring {
            lo = V2::new(lo.x.min(q.x), lo.y.min(q.y));
            hi = V2::new(hi.x.max(q.x), hi.y.max(q.y));
        }
    }
    let nx = (((hi.x - lo.x) / res).ceil() as usize + 2).max(3);
    let ny = (((hi.y - lo.y) / res).ceil() as usize + 2).max(3);
    let origin = V2::new(lo.x - res, lo.y - res);
    let mut d = vec![f32::INFINITY; nx * ny];
    for line in &layer.paths {
        let half = line.mean_width().max(0.0) / 2.0;
        // A closed path's last vertex joins the first, and that segment is a bead like any other:
        // leaving it out put a 10 mm gap in the pillar's own wall and read as 0.88 mm "uncovered"
        // on a plan that covers it.
        let mut segments: Vec<(V2, V2)> = line.pts.windows(2).map(|w| (w[0], w[1])).collect();
        if line.closed && line.pts.len() > 2 {
            segments.push((line.pts[line.pts.len() - 1], line.pts[0]));
        }
        for (a, b) in segments {
            let i0 = ((((a.x.min(b.x) - half) - origin.x) / res).floor().max(0.0)) as usize;
            let i1 = ((((a.x.max(b.x) + half) - origin.x) / res).ceil() as usize).min(nx - 1);
            let j0 = ((((a.y.min(b.y) - half) - origin.y) / res).floor().max(0.0)) as usize;
            let j1 = ((((a.y.max(b.y) + half) - origin.y) / res).ceil() as usize).min(ny - 1);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let p = V2::new(
                        origin.x + (i as f64 + 0.5) * res,
                        origin.y + (j as f64 + 0.5) * res,
                    );
                    if segment_distance(p, a, b) <= half {
                        d[j * nx + i] = 0.0;
                    }
                }
            }
        }
    }
    let diag = std::f32::consts::SQRT_2;
    for j in 0..ny {
        for i in 0..nx {
            let mut best = d[j * nx + i];
            if i > 0 {
                best = best.min(d[j * nx + i - 1] + 1.0);
            }
            if j > 0 {
                best = best.min(d[(j - 1) * nx + i] + 1.0);
                if i > 0 {
                    best = best.min(d[(j - 1) * nx + i - 1] + diag);
                }
                if i + 1 < nx {
                    best = best.min(d[(j - 1) * nx + i + 1] + diag);
                }
            }
            d[j * nx + i] = best;
        }
    }
    for j in (0..ny).rev() {
        for i in (0..nx).rev() {
            let mut best = d[j * nx + i];
            if i + 1 < nx {
                best = best.min(d[j * nx + i + 1] + 1.0);
            }
            if j + 1 < ny {
                best = best.min(d[(j + 1) * nx + i] + 1.0);
                if i + 1 < nx {
                    best = best.min(d[(j + 1) * nx + i + 1] + diag);
                }
                if i > 0 {
                    best = best.min(d[(j + 1) * nx + i - 1] + diag);
                }
            }
            d[j * nx + i] = best;
        }
    }
    for cell in d.iter_mut() {
        *cell *= res as f32;
    }
    (d, nx, ny, origin)
}

/// The furthest point of a planned layer from any bead of its plan, and where that point is.
fn furthest_point_from_a_bead(layer: &hfw_engine::PlannedSlice, res: f64) -> (f64, V2) {
    let (d, nx, ny, origin) = distance_to_a_bead(layer, res);
    let inside = hfw_kernel::RegionIndex::new(&layer.reference);
    let mut worst = (0.0f64, V2::new(0.0, 0.0));
    for j in 0..ny {
        for i in 0..nx {
            let p = V2::new(
                origin.x + (i as f64 + 0.5) * res,
                origin.y + (j as f64 + 0.5) * res,
            );
            if !inside.contains(p) {
                continue;
            }
            let v = d[j * nx + i] as f64;
            if v.is_finite() && v > worst.0 {
                worst = (v, p);
            }
        }
    }
    worst
}

/// A bead and a half: two beads that touch leave a groove a fraction of a bead wide, and a feature
/// the plan forgot leaves a strip as wide as the feature. Measured — see the tests below.
const A_BEAD_AND_A_HALF: f64 = 1.5 * 0.4;

/// Settings for the coverage question: a solid layer, because at 15 % density the interior is air
/// on purpose and every cell of it is legitimately far from a bead.
fn covered_settings() -> Settings {
    let mut s = Settings::new(0.4, 3);
    s.keep_reference = true;
    if let Some(ip) = s.infill.as_mut() {
        ip.density = 1.0;
    }
    s
}

/// The model the coverage gate runs on: the owner's Benchy when the gate points it at one, and the
/// repository's own island fixture otherwise, so a clone still gates something.
fn covered_model() -> PathBuf {
    std::env::var_os("HFW_CABIN_MODEL")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/island_in_hole.stl")
        })
}

fn covered_range() -> (f64, f64) {
    let read = |name: &str, fallback: f64| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(fallback)
    };
    (read("HFW_CABIN_Z", 4.0), read("HFW_CABIN_Z2", 6.0))
}

/// No point of a planned layer may sit more than a bead and a half from the nearest bead.
///
/// This is the plan-to-picture question the window asked ("the gap at the bottom of the cabin"), as
/// a gate rather than a photograph: the cross-section is the truth, and a strip of it further than
/// one bead from every bead is a strip nothing will print. It catches a feature dropped **after** the
/// region exists — by the ladder, the gap pass, the closing, a cull — which is the class the folds
/// and the feather were in. A feature dropped **by the resolver** never reaches this test: the
/// region is what it lost, so the cross-section here is already short; that one is pinned by
/// `the_island_fixture_keeps_its_pillar` in `crates/engine/src/lib.rs`.
///
/// The default range is the island fixture's constant tube, where a healthy plan has no excuse: the
/// same three loops on every layer. The gate runs it a second time with `HFW_CABIN_MODEL` set to
/// the Benchy and `HFW_CABIN_Z`/`HFW_CABIN_Z2` to 8.6..10.6, the deck the rim stands on.
#[test]
fn the_plan_covers_the_layer_it_slices() {
    let path = covered_model();
    let (lo, hi) = covered_range();
    let mesh = Mesh::load_stl(&path).expect("model loads");
    let job = run(&mesh, 0.2, 0.2, &covered_settings()).expect("job");
    let layers: Vec<&hfw_engine::PlannedSlice> = job
        .layers
        .iter()
        .filter(|l| l.slice_z >= lo - 1e-9 && l.slice_z <= hi + 1e-9)
        .collect();
    assert!(
        !layers.is_empty(),
        "no layers between {lo} and {hi} in {}",
        path.display()
    );
    let mut worst = 0.0f64;
    let mut report = String::new();
    for layer in &layers {
        let (d, at) = furthest_point_from_a_bead(layer, 0.1);
        report.push_str(&format!(
            "  z {:5.2}: furthest point {d:.3} mm from a bead at ({:.2}, {:.2})\n",
            layer.slice_z, at.x, at.y
        ));
        worst = worst.max(d);
    }
    println!("{}: worst {worst:.3} mm\n{report}", path.display());
    assert!(
        worst <= A_BEAD_AND_A_HALF,
        "{worst:.3} mm of this layer is further than {A_BEAD_AND_A_HALF:.2} mm from every bead, \
         so the plan leaves a strip nothing prints:\n{report}"
    );
}

/// The check above is only worth gating if it is live: a plan with a feature removed must fail it.
///
/// The island fixture's pillar is a 10 x 10 island standing in the bore, centred on the origin,
/// and nothing else in the layer is inside its bounds, so deleting every path whose points are all
/// in that box is exactly
/// "the plan dropped the pillar" — the shape of the defect the owner saw, and the one a coverage
/// measure must notice.
#[test]
fn the_check_notices_a_feature_the_plan_dropped() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/island_in_hole.stl");
    let mesh = Mesh::load_stl(&path).expect("model loads");
    let job = run(&mesh, 0.2, 0.2, &covered_settings()).expect("job");
    let layer = job
        .layers
        .iter()
        .min_by(|a, b| (a.slice_z - 5.0).abs().total_cmp(&(b.slice_z - 5.0).abs()))
        .expect("a layer near 5.0");
    let intact = furthest_point_from_a_bead(layer, 0.1);
    let mut damaged = layer.clone();
    damaged.paths.retain(|line| {
        !line
            .pts
            .iter()
            .all(|q| (-5.0..=5.0).contains(&q.x) && (-5.0..=5.0).contains(&q.y))
    });
    let broken = furthest_point_from_a_bead(&damaged, 0.1);
    assert!(
        intact.0 <= A_BEAD_AND_A_HALF,
        "the intact plan must pass, got {:.3} mm",
        intact.0
    );
    assert!(
        broken.0 > A_BEAD_AND_A_HALF,
        "dropping the pillar must fail the check, got {:.3} mm at ({:.2}, {:.2})",
        broken.0,
        broken.1.x,
        broken.1.y
    );
    assert!(
        (-5.0..=5.0).contains(&broken.1.x) && (-5.0..=5.0).contains(&broken.1.y),
        "the hole must be where the pillar was, got ({:.2}, {:.2})",
        broken.1.x,
        broken.1.y
    );
}
