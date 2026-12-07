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
