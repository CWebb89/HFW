//! Wall generation as polygon offsets.
//!
//! A wall is the boundary of a shape eroded by half a bead, so a layer's walls
//! are a ladder of offsets of the layer itself: loop `i` runs at
//! [`Params::loop_offset`] from the surface, and where two features are closer
//! than twice that distance the offset has already merged them, which is what a
//! printed bead does too. Nothing here samples the layer on a grid, so the cost
//! follows the boundary rather than the area, and a straight edge produces one
//! segment instead of a staircase.
//!
//! What the ladder cannot do is finish a feature whose width is not a multiple of
//! the bead: the last loop leaves a strip behind, and in a feature narrower than
//! the ladder the loops stop early. That remainder is what the gap pass prints.
//! Each loop's bead is a band of exactly its own width around its path, so the
//! bands of every loop are the part of the layer already covered; the difference
//! is the uncovered remainder. Where that remainder is narrower than a bead it is
//! a gap, and one strand at its centre, as wide as the gap is across, fills it
//! exactly — measured by shooting a ray along the inward normal from each side and
//! finding where the other side becomes the nearer one, which is the same test
//! that says where a medial axis sits.

use std::collections::HashMap;

use hfw_kernel::{
    difference_rings, offset_rings, ring_signed_area, seg_closest, Bounds, Join, Region, SegIndex,
    V2,
};

use crate::params::Params;
use crate::{simplify, Kind, Line, Output, Stats};

/// Largest chord error allowed at a rounded corner.
///
/// Wall loops ask for miter joins and have no arcs at all; this is only used by
/// the round joins of the coverage bands and by the morphological opening, where
/// a fiftieth of a millimetre is far below what a bead can express.
pub(crate) const ARC_TOL: f64 = 0.02;

/// Generates walls for one layer as a ladder of offsets.
pub(crate) fn generate(region: &Region, p: &Params) -> Output {
    let all = std::time::Instant::now();
    let (lines, _, mut stats) = ladder(region, p, false);
    stats.ms_total = all.elapsed().as_secs_f64() * 1e3;
    Output { lines, stats }
}

/// Generates the same ladder, then prints what it left uncovered.
pub(crate) fn generate_with_gaps(region: &Region, p: &Params, fill: &[Line]) -> Output {
    let all = std::time::Instant::now();
    let (mut lines, uncovered, mut stats) = ladder(region, p, true);
    if p.gap_fill || lines.is_empty() {
        let t = std::time::Instant::now();
        gap_fill(&uncovered, p, fill, &mut lines, &mut stats);
        stats.ms_gap = t.elapsed().as_secs_f64() * 1e3;
    }
    stats.ms_total = all.elapsed().as_secs_f64() * 1e3;
    Output { lines, stats }
}

/// The ladder itself: one offset ring per requested loop.
///
/// Also returns the remainder the beads leave behind, which is what the gap pass
/// prints, when the caller asked for it: tracking costs two more offsets per
/// loop, so the plain ladder does not pay for it.
fn ladder(region: &Region, p: &Params, track: bool) -> (Vec<Line>, Vec<Vec<V2>>, Stats) {
    let mut stats = Stats::default();
    let mut lines: Vec<Line> = Vec::new();
    if region.is_empty() {
        return (lines, Vec::new(), stats);
    }
    let viable = printable(region, p);
    if viable.is_empty() {
        return (lines, Vec::new(), stats);
    }
    let mut rest: Vec<Vec<V2>> = viable.rings.clone();
    for i in 0..p.walls {
        let offset = p.loop_offset(i);
        if offset <= 0.0 {
            continue;
        }
        let width = p.loop_width(i);
        let t = std::time::Instant::now();
        let path = offset_rings(&viable.rings, -offset, ARC_TOL, Join::Miter);
        stats.ms_offset += t.elapsed().as_secs_f64() * 1e3;
        // A path whose two sides are closer together than the bead that fills the space left behind
        // is not a perimeter: loops from both sides of such a strip exist, and their beads would land
        // within one bead's width of each other and print the same material twice.
        //
        // How narrow is "too narrow" is not the bead's whole width, it is the width of the strand that
        // will replace the loop: dropping a loop at distance `r` from the surface leaves a middle strip
        // `strip + width` wide (the strip the erosion left, plus the bead that was going to cover its
        // near half), and one gap strand can only cover `w_max`. So the loop is dropped where its strip
        // is under `w_max - width`, and kept — with the little overlap libslic3r also accepts — where
        // dropping it would leave a middle too wide for one strand. Material the loop does not cover is
        // not lost: it stays in `rest` and the gap pass prints it.
        //
        // Measured on bars 0.46 to 2.4 mm thick with 0.4 mm beads (`field_beads`,
        // `what_each_mode_covers_on_a_bar`).
        let room = (p.w_max - width).max(2.0 * hfw_kernel::MIN_SEGMENT_MM);
        let path: Vec<Vec<V2>> = path
            .into_iter()
            .map(|ring| hfw_kernel::without_runs_narrower_than(&ring, room, room))
            .filter(|ring| ring.len() >= 3)
            .collect();
        if path.is_empty() {
            continue;
        }
        stats.loops += 1;
        stats.rings += path.len();
        let first = lines.len();
        push_loops(
            &path,
            width,
            i,
            p,
            track && p.gap_fill,
            &mut lines,
            &mut stats,
        );
        if track {
            for line in &lines[first..] {
                rest = without_the_band(&rest, &line.pts, 0.5 * line.width[0]);
            }
        }
    }
    if track {
        (lines, rest, stats)
    } else {
        (lines, Vec::new(), stats)
    }
}

/// The part of a layer wide enough to print at all.
///
/// Opening the region — erode by half the floor and grow it back — removes every
/// feature narrower than [`Params::min_feature`] and nothing else: the erosion
/// severs a thin neck and drops a thin rib, and the growth cannot bring back what
/// is no longer there. Both halves use a miter join so that a shape wide enough to
/// survive comes back with its corners still on, not rounded off.
pub(crate) fn printable(region: &Region, p: &Params) -> Region {
    let r = 0.5 * p.min_feature;
    if !(r.is_finite() && r > 0.0) || p.min_feature <= 0.5 * p.w {
        return region.clone();
    }
    let eroded = offset_rings(&region.rings, -r, ARC_TOL, Join::Miter);
    if eroded.is_empty() {
        return Region::default();
    }
    let opened = offset_rings(&eroded, r, ARC_TOL, Join::Miter);
    Region::new(opened)
}

/// What one loop's bead leaves uncovered, given the remainder before it.
///
/// The bead of a loop is the band one width wide centred on the loop's path, and
/// the path is the *boundary* of the eroded region — not the eroded region itself.
/// The band is therefore everything within `hw` of that boundary, which the kernel
/// expresses as the difference between growing and shrinking the eroded region: a
/// point deeper inside than `hw` survives the shrink and is not covered, and a
/// point the growth cannot reach is not either. Taking the eroded area itself as
/// the covered set instead would claim the middle of a hairpin the path wraps
/// around, which is exactly the strip that has to be printed.
///
/// The outermost loop is the one case that needs no growth: its bead reaches the
/// surface, so what it leaves behind is simply the region under its inner edge.
/// Asking for that edge by growing the region would land a nanometre from the
/// surface the caller already has, and the difference between two boundaries that
/// close would come back as thousands of slivers.
/// What one emitted path's bead leaves uncovered, given the remainder before it.
///
/// The bead of a path at width `w` is the band one `w` deep centred on the path: everything within
/// `w/2` of it. Asking the kernel for that band directly — the difference between the path grown by
/// `w/2` and shrunk by `w/2` — is the same set on the outside of a shape and on the inside of a hole,
/// once the ring is wound the same way, which is what [`without_bead`]'s outermost shortcut cannot be.
/// It also keeps the bookkeeping honest when only *part* of a loop was emitted: what is not printed
/// stays in `rest`, and the gap pass sees it.
fn without_the_band(rest: &[Vec<V2>], path: &[V2], half_width: f64) -> Vec<Vec<V2>> {
    if rest.is_empty() || path.len() < 3 || !(half_width.is_finite() && half_width > 0.0) {
        return rest.to_vec();
    }
    // One winding for every ring, so "grow" always means into the material and never depends on
    // whether this ring bounds a shape or a hole.
    let mut ring = path.to_vec();
    if hfw_kernel::ring_signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    let grown = offset_rings(&[ring.clone()], half_width, ARC_TOL, Join::Miter);
    let shrunk = offset_rings(&[ring], -half_width, ARC_TOL, Join::Miter);
    let band = difference_rings(&grown, &shrunk);
    if band.is_empty() {
        return rest.to_vec();
    }
    difference_rings(rest, &band)
}

pub(crate) fn without_bead(
    rest: &[Vec<V2>],
    path: &[Vec<V2>],
    offset: f64,
    hw: f64,
) -> Vec<Vec<V2>> {
    if rest.is_empty() || !hw.is_finite() || hw <= 0.0 {
        return rest.to_vec();
    }
    let inner = offset_rings(path, -hw, ARC_TOL, Join::Miter);
    if offset <= hw + 1e-9 {
        return inner;
    }
    let outer = offset_rings(path, hw, ARC_TOL, Join::Miter);
    let band = difference_rings(&outer, &inner);
    difference_rings(rest, &band)
}

/// Shares a narrow remainder between the two sides of a straight strip.
/// The ring runs down the centres of the nominal beads. Its short span plus
/// one nominal width is the whole band available to this pair. Judge the
/// two-versus-three tie on the nominal span: each preceding loop adds an
/// overlap on each side, not extra room for a middle bead. Use the actual
/// span for widening and moving the beads so neither outside edge moves.
///
/// Measure in the frame of the longest edge. Only a positive ring filling
/// that frame has the same span throughout; holes, bends and tapers must
/// keep their local measurements instead.
fn shared_pair(
    ring: &Vec<V2>,
    width: f64,
    loop_index: usize,
    p: &Params,
) -> Option<(Vec<V2>, Vec<f64>)> {
    let axis = (0..ring.len())
        .map(|i| ring[(i + 1) % ring.len()] - ring[i])
        .max_by(|a, b| a.len2().total_cmp(&b.len2()))?
        .norm();
    let offset_tolerance_mm = 0.0001;
    let max_span = 1.5 * width + 2.0 * loop_index as f64 * p.bead_overlap();
    let mut frame = Bounds::empty();
    for &point in ring {
        let v = point - ring[0];
        frame.add(V2::new(axis.dot(v), axis.cross(v)));
        if frame.width().min(frame.height()) > max_span + offset_tolerance_mm {
            return None;
        }
    }
    let extra = frame.width().min(frame.height()) - width;
    if extra <= offset_tolerance_mm {
        return None;
    }
    let paired = width + 0.5 * (extra + p.bead_overlap());
    if paired < p.w_min || paired > p.w_max {
        return None;
    }
    let area = frame.width() * frame.height();
    let area_tolerance = offset_tolerance_mm * frame.width().max(frame.height());
    if (area - ring_signed_area(ring)).abs() > area_tolerance {
        return None;
    }
    let mut inset = offset_rings(
        std::slice::from_ref(ring),
        -0.5 * (paired - width),
        ARC_TOL,
        Join::Miter,
    );
    if inset.len() != 1 {
        return None;
    }
    let points = inset.pop()?;
    let widths = vec![paired; points.len()];
    Some((points, widths))
}

/// Turns closed offset rings into wall lines.
fn push_loops(
    rings: &[Vec<V2>],
    width: f64,
    loop_index: usize,
    p: &Params,
    share: bool,
    out: &mut Vec<Line>,
    stats: &mut Stats,
) {
    for ring in rings {
        if ring.len() < 3 {
            continue;
        }
        let pair = if share {
            shared_pair(ring, width, loop_index, p)
        } else {
            None
        };
        let (pts, w) = if let Some(pair) = pair {
            pair
        } else {
            let Some(widths) = bead_widths(ring, width, p.w_min, p.w_max) else {
                continue;
            };
            simplify(ring, &widths, p.simplify, 0.05 * p.w, true)
        };
        if pts.len() < 3 {
            continue;
        }
        stats.points += pts.len();
        out.push(Line {
            pts,
            width: w,
            closed: true,
            kind: Kind::Side(loop_index as u8),
            flow: 1.0,
            overhang: 0.0,
            object: 0,
        });
    }
}

/// The bead width at every vertex of one offset ring.
///
/// A loop's bead is one `width` centred on the eroded region's boundary, so the two loops that
/// face each other across a strip overlap by `width - h`, where `h` is that strip's own width at
/// the vertex. Giving each side `(width + h) / 2` makes the two meet exactly — no gap and no
/// material printed twice — and where `h >= width` there is nothing to share, so the bead is
/// nominal. That is the whole difference between "a wall is a ladder of constant beads" and what
/// the references do: a 1.5 mm wall is 0.4 + 0.35 + 0.35 + 0.4, not two 0.4 mm beads that overlap
/// by 0.1 mm in the middle.
///
/// `h` is measured **per vertex**. A ring's narrowest point is not its width, and shrinking a
/// whole loop because one corner of it is tight would leave the rest of it under-filled. The
/// measurement is the same one the gap pass makes: a ray along the inward normal to the point
/// where the far side of the strip becomes the nearer boundary, doubled.
///
/// `None` when the ring cannot be printed at all: every width would fall below `floor`, the
/// narrowest bead the profile extrudes.
fn bead_widths(ring: &[V2], width: f64, floor: f64, ceiling: f64) -> Option<Vec<f64>> {
    let n = ring.len();
    if n < 3 || !(width.is_finite() && width > 0.0) {
        return None;
    }
    let segs: Vec<(V2, V2)> = (0..n).map(|i| (ring[i], ring[(i + 1) % n])).collect();
    let mut bounds = Bounds::empty();
    for (a, b) in &segs {
        bounds.add(*a);
        bounds.add(*b);
    }
    if bounds.is_empty() {
        return None;
    }
    let index = SegIndex::new(segs, bounds.grown(width), 0.5 * width);
    // The eroded region is the ring's interior, whose side of the ring depends on its winding.
    let leftwards = ring_signed_area(ring) >= 0.0;
    // Measured **on the edges, not at the vertices**: an offset ring's vertices are its corners,
    // and a corner has no strip across it — the far side there is square to the near one, which is
    // the case `side_ray` refuses by design. The strip is across an edge, so each edge is measured
    // at its midpoint and both of its ends take the narrower of the edges they belong to.
    // An edge that measures nothing has no strip across it at all — it is the end of a wider run —
    // and that must not compete with the edge that did measure one: a 1.7 mm bar's second loop is
    // 0.5 mm across its length and 37 mm across its ends, and taking the smaller of those two
    // numbers made the whole loop nominal. Unmeasured stays infinite until the end.
    // The strip has to be measured out to the width at which this bead stops sharing (`share_to`
    // below), and `side_ray` only looks half of the cap it is given.
    let share_to = width + floor;
    let reach = 2.0 * share_to + 1e-9;
    let mut strip = vec![f64::INFINITY; n];
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        let edge = b - a;
        if edge.len2() < 1e-18 {
            continue;
        }
        let normal = V2::new(-edge.y, edge.x).norm();
        let inward = if leftwards { normal } else { -normal };
        // Measured one bead out; past that the answer is "no sharing needed" whatever it is.
        let Some(half) = side_ray(&index, a.lerp(b, 0.5), inward, reach, 0.25 * width) else {
            continue;
        };
        let h = 2.0 * half;
        strip[i] = strip[i].min(h);
        strip[(i + 1) % n] = strip[(i + 1) % n].min(h);
    }
    for s in strip.iter_mut() {
        if !s.is_finite() {
            *s = width;
        }
    }
    let tightest = 2.0 * floor - width;
    let any_room = strip.iter().any(|h| *h >= tightest);
    if !any_room {
        return None;
    }
    // The bead takes half the strip when two things must be true at once: the strip is what is left
    // after this loop, and the gap pass could not print it. That pass lays one strand of the
    // measured width and refuses anything under half a bead, so a strip narrower than `floor` has
    // no printer other than this bead. For a strip from `width` to `width + floor` the bead takes
    // `(width + h) / 2` and the two sides of the ring close on it exactly; past that the strip is
    // the gap pass's business and the bead stays nominal — which is what keeps a wide region's
    // walls at their profile width.
    Some(
        strip
            .into_iter()
            .map(|h| {
                if h < share_to {
                    (0.5 * (width + h)).clamp(floor, ceiling)
                } else {
                    width
                }
            })
            .collect(),
    )
}
/// One point on a gap's boundary with the strand that would fill the gap from there.
struct Sample {
    centre: V2,
    width: f64,
    primary: bool,
}

/// Where each claimed strand sits, in arc length along the walk.
///
/// A strand is claimed by cell, and a cell claimed a long way back along the
/// boundary is a different strand: the two sides of one gap are far apart in arc
/// length however close they are in space, while two samples of the same strand
/// are one step apart. Storing the arc position is what tells those apart.
type Claims = HashMap<(i64, i64), f64>;

/// Shortest strand this generator will lay, as a multiple of its own width.
///
/// A strand shorter than a few of its own widths is a dab on material the loops
/// already cover, not a wall: a soft crease or a merged fillet leaves a spot where
/// the remainder briefly deepens past a bead, and the walk closes a stub of a run
/// around it. The references drop them the same way, and the same reasoning is why
/// [`crate::beads`] has its own floor in beads.
const MIN_STRAND: f64 = 3.0;

/// Share of the narrowest bead a strand must reach to be worth laying.
///
/// The references' own rule for the same case is half the narrowest bead they will
/// extrude, and it is the weaker of the two here: [`MIN_STRAND`] is three of the
/// strand's own widths, which is 0.72 mm for a bead the floor would only ask to be
/// 0.12 mm long. It is kept as the stated floor so that a wider narrowest bead, which
/// a first layer asks for, still moves it.
const MIN_STRAND_OF_FLOOR: f64 = 0.5;

/// Fills the uncovered remainder of a layer where it is narrower than a bead.
/// A gap can be as narrow as half a bead even when the profile's minimum
/// loop width is larger. The feature floor still applies.
///
/// A straight run can simplify to just two endpoints. If corner contact
/// removes the entire run, retry its original samples after all regular
/// lanes and solid rows are known. This never displaces an accepted strand.
pub(crate) fn gap_fill(
    rest: &[Vec<V2>],
    p: &Params,
    fill: &[Line],
    out: &mut Vec<Line>,
    stats: &mut Stats,
) {
    if rest.is_empty() {
        return;
    }
    let region = Region::new(rest.to_vec());
    if region.is_empty() {
        return;
    }
    let floor = 0.5 * p.w;
    let narrowest = p.min_feature.max(floor);
    let widest = p.w_max.max(p.w);
    let bounds = region.bounds().grown(widest + p.w);
    let index = SegIndex::new(region.segments(), bounds.grown(2.0 * widest), 2.0 * widest);
    let step = (0.25 * p.w).clamp(0.02, 0.2);
    let cell = 0.5 * widest;
    let mut claims = Claims::new();
    let mut arc = 0.0;
    let smallest_area = 0.25 * p.w * p.w;
    let mut placed = Vec::new();
    let mut lost = Vec::new();
    for ring in &region.rings {
        if hfw_kernel::ring_signed_area(ring).abs() < smallest_area {
            continue;
        }
        let samples = walk(
            ring,
            &index,
            narrowest,
            widest,
            step,
            cell,
            &mut arc,
            &mut claims,
        );
        for run in runs_of(&samples) {
            if run_length(&run) < 0.5 * p.w {
                continue;
            }
            let simple = simplified_run(&run, p);
            let shortest = minimum_strand(&simple, p);
            if run_length(&simple) < shortest {
                continue;
            }
            let before = out.len();
            for piece in without_strands(&simple, &placed) {
                if run_length(piece) >= shortest {
                    emit_strand(piece, widest, &mut placed, out, stats);
                }
            }
            if out.len() == before {
                lost.push(run);
            }
        }
    }
    if !lost.is_empty() {
        include_solid_rows(fill, &mut placed);
        for run in lost {
            for piece in without_strands(&run, &placed) {
                let simple = simplified_run(piece, p);
                if run_length(&simple) >= minimum_strand(&simple, p) {
                    emit_strand(&simple, widest, &mut placed, out, stats);
                }
            }
        }
    }
}

/// Only a retry must yield to planned skin. Applying this mask to all gap
/// strands would also cut established wall lanes at every skin crossing.
fn include_solid_rows(fill: &[Line], placed: &mut Vec<(V2, V2, f64)>) {
    for line in fill {
        let n = line.pts.len();
        if !matches!(line.kind, Kind::Solid | Kind::TopSolid)
            || line.flow <= 0.0
            || line.width.len() != n
            || n < 2
        {
            continue;
        }
        for i in usize::from(!line.closed)..n {
            let j = if i == 0 { n - 1 } else { i - 1 };
            let width = line.width[i].min(line.width[j]);
            placed.push((line.pts[j], line.pts[i], width));
        }
    }
}

fn run_length(run: &[Sample]) -> f64 {
    run.windows(2).map(|s| s[0].centre.dist(s[1].centre)).sum()
}

fn minimum_strand(run: &[Sample], p: &Params) -> f64 {
    let widest = run.iter().map(|s| s.width).fold(0.0, f64::max);
    (MIN_STRAND_OF_FLOOR * p.w_min).max(MIN_STRAND * widest)
}

fn simplified_run(run: &[Sample], p: &Params) -> Vec<Sample> {
    let pts: Vec<_> = run.iter().map(|s| s.centre).collect();
    let widths: Vec<_> = run.iter().map(|s| s.width).collect();
    let (pts, widths) = simplify(&pts, &widths, p.simplify, 0.05 * p.w, false);
    pts.into_iter()
        .zip(widths)
        .map(|(centre, width)| Sample {
            centre,
            width,
            primary: true,
        })
        .collect()
}

fn emit_strand(
    piece: &[Sample],
    widest: f64,
    placed: &mut Vec<(V2, V2, f64)>,
    out: &mut Vec<Line>,
    stats: &mut Stats,
) {
    let pts: Vec<_> = piece.iter().map(|s| s.centre).collect();
    let widths: Vec<_> = piece.iter().map(|s| s.width).collect();
    let median = median_of(&widths);
    let lanes = (median / widest).ceil().max(1.0) as usize;
    let lane_width = median / lanes as f64;
    let offsets = lane_offsets(&pts, lane_width, lanes);
    let widths: Vec<f64> = widths
        .iter()
        .map(|w| (w / lanes as f64).min(widest))
        .collect();
    for pts in offsets {
        stats.gaps += 1;
        stats.points += pts.len();
        placed.extend(pts.windows(2).map(|s| (s[0], s[1], lane_width)));
        out.push(Line {
            pts,
            width: widths.clone(),
            closed: false,
            kind: Kind::Middle,
            flow: 1.0,
            overhang: 0.0,
            object: 0,
        });
    }
}

/// The same polyline moved sideways, once per lane across a gap.
///
/// A gap wider than the widest bead is filled by `lanes` strands of `lane_width` each, side by side.
/// Each lane is one offset of the whole polyline along its own normals, computed from the finished
/// piece: the count is fixed per piece, so every lane is smooth. Offsetting per boundary sample
/// instead — the first thing tried — made the strand jump lanes wherever the measured width changed,
/// and the zig-zag measured 186 % of a bar's material.
fn lane_offsets(pts: &[V2], lane_width: f64, lanes: usize) -> Vec<Vec<V2>> {
    if lanes <= 1 {
        return vec![pts.to_vec()];
    }
    let n = pts.len();
    if n < 2 {
        return vec![pts.to_vec()];
    }
    let mut normals = vec![V2::ZERO; n];
    for i in 0..n {
        let before = if i > 0 {
            (pts[i] - pts[i - 1]).norm()
        } else {
            V2::ZERO
        };
        let after = if i + 1 < n {
            (pts[i + 1] - pts[i]).norm()
        } else {
            V2::ZERO
        };
        let mut sum = V2::ZERO;
        for d in [before, after] {
            if d != V2::ZERO {
                sum = sum + V2::new(-d.y, d.x);
            }
        }
        normals[i] = if sum.len() > 1e-12 {
            sum.norm()
        } else {
            V2::ZERO
        };
    }
    let mut out = Vec::with_capacity(lanes);
    for lane in 0..lanes {
        let across = (lane as f64 - 0.5 * (lanes as f64 - 1.0)) * lane_width;
        out.push(
            pts.iter()
                .zip(&normals)
                .map(|(p, n)| *p + *n * across)
                .collect(),
        );
    }
    out
}

/// Split wherever a sample lies within half the narrower bead of a placed
/// segment. Keep the width samples with each remaining interval.
fn without_strands<'a>(run: &'a [Sample], placed: &[(V2, V2, f64)]) -> Vec<&'a [Sample]> {
    let mut bounds = Bounds::empty();
    for sample in run {
        bounds.add(sample.centre);
    }
    let nearby: Vec<_> = placed
        .iter()
        .copied()
        .filter(|&(a, b, width)| {
            let reach = bounds.grown(0.5 * width);
            a.x.min(b.x) <= reach.max.x
                && a.x.max(b.x) >= reach.min.x
                && a.y.min(b.y) <= reach.max.y
                && a.y.max(b.y) >= reach.min.y
        })
        .collect();
    run.split(|sample| {
        nearby.iter().any(|&(a, b, width)| {
            seg_closest(sample.centre, a, b).0 <= 0.5 * sample.width.min(width)
        })
    })
    .filter(|piece| piece.len() >= 2)
    .collect()
}

fn median_of(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Walks one ring at a fixed spacing, sampling the gap across it.
#[allow(clippy::too_many_arguments)]
fn walk(
    ring: &[V2],
    index: &SegIndex,
    narrowest: f64,
    widest: f64,
    step: f64,
    cell: f64,
    arc: &mut f64,
    claims: &mut Claims,
) -> Vec<Sample> {
    let n = ring.len();
    let mut out = Vec::new();
    let mut base = *arc;
    for k in 0..n {
        let a = ring[k];
        let b = ring[(k + 1) % n];
        let edge = b - a;
        let len = edge.len();
        if len < 1e-9 {
            continue;
        }
        let inward = V2::new(-edge.y, edge.x) * (1.0 / len);
        let count = (len / step).ceil().max(1.0) as usize;
        for j in 0..count {
            let t = (j as f64 + 0.5) / count as f64;
            let at = a + edge * t;
            let here = base + t * len;
            // The ray reaches **two** widest beads past the near side, not one. A gap the ladder
            // leaves behind is one it dropped a loop from, and that gap is `strip + width` — up to
            // twice the widest bead. With the ray capped at one bead the pass could only see half of
            // that range: a 0.73 mm strip measured no far side at all and was left unprinted, which
            // is a hole in a wall that no later stage fills (measured on the Benchy's cabin at
            // z = 9.2, where a 16.2 mm long, 0.73 mm wide strip of the layer stayed empty).
            let reach = 2.0 * widest + step;
            let half = side_ray(index, at, inward, reach, step);
            let width = half.map(|h| 2.0 * h).unwrap_or(0.0);
            // Kept up to two beads rather than capped at one: a strip between `w_max` and `2 w_max`
            // is filled by two lanes (below), and capping the measurement at one bead made a 0.8 mm
            // remainder read as 0.6 and lose 0.2 mm of wall.
            if width >= narrowest {
                let centre = at + inward * (0.5 * width);
                let key = cell_of(centre, cell);
                let primary = match claims.get(&key) {
                    Some(&there) => (here - there).abs() <= 1.5 * step,
                    None => true,
                };
                if primary {
                    claims.insert(key, here);
                    out.push(Sample {
                        centre,
                        width: width.min(2.0 * widest),
                        primary,
                    });
                    continue;
                }
            }
            out.push(Sample {
                centre: at,
                width: 0.0,
                primary: false,
            });
        }
        base += len;
    }
    *arc = base;
    out
}

/// Distance along `u` from a boundary point to where the far side becomes nearer.
///
/// At the start the nearest boundary point is the sample's own side; walking
/// inward, at some distance the opposite side is closer, and that crossing is half
/// the gap across, at the point nearest the middle of the gap.
///
/// A crossing alone is not a gap: at the corner of a wide region the edges either
/// side of it are within a bead of each other, and the ray finds the neighbour
/// long before it finds anything across. What tells a gap apart is the angle of
/// the wall it hit — a gap has two sides that face each other, so the far side has
/// to be roughly parallel to the near one. A corner's other edge is square to it.
fn side_ray(index: &SegIndex, from: V2, u: V2, widest: f64, h: f64) -> Option<f64> {
    let eps = 1e-9;
    let excess = |t: f64| -> f64 {
        match index.nearest(from + u * t, t + 1e-6) {
            Some(hit) => hit.d - t,
            None => -1.0,
        }
    };
    let limit = 0.5 * widest;
    let mut lo = 0.0;
    let mut step = h.min(limit);
    let hi;
    loop {
        let t = (lo + step).min(limit);
        if excess(t) >= -eps {
            if t >= limit {
                return None;
            }
            lo = t;
            step *= 2.0;
        } else {
            hi = t;
            break;
        }
    }
    let (mut a, mut b) = (lo, hi);
    for _ in 0..10 {
        let m = 0.5 * (a + b);
        if excess(m) >= -eps {
            a = m;
        } else {
            b = m;
        }
    }
    let half = 0.5 * (a + b);
    let hit = index.nearest(from + u * half, half + 1e-6)?;
    let (p, q) = index.seg(hit.seg);
    let along = (q - p).norm().dot(u).abs();
    if along <= 0.5 {
        Some(half)
    } else {
        None
    }
}

/// Splits one ring's samples into consecutive runs of primary ones.
fn runs_of(samples: &[Sample]) -> Vec<Vec<Sample>> {
    let n = samples.len();
    let mut runs = Vec::new();
    if n == 0 {
        return runs;
    }
    if samples.iter().all(|s| s.primary) {
        if n >= 2 {
            runs.push(
                samples
                    .iter()
                    .map(|s| Sample {
                        centre: s.centre,
                        width: s.width,
                        primary: true,
                    })
                    .collect(),
            );
        }
        return runs;
    }
    let start = samples.iter().position(|s| !s.primary).unwrap_or(0);
    let mut run: Vec<Sample> = Vec::new();
    for k in 0..n {
        let sample = &samples[(start + k) % n];
        if sample.primary {
            run.push(Sample {
                centre: sample.centre,
                width: sample.width,
                primary: true,
            });
        } else if !run.is_empty() {
            runs.push(std::mem::take(&mut run));
        }
    }
    if !run.is_empty() {
        runs.push(run);
    }
    runs
}

fn cell_of(p: V2, size: f64) -> (i64, i64) {
    ((p.x / size).floor() as i64, (p.y / size).floor() as i64)
}

#[cfg(test)]
mod gap_strand_tests {
    use super::*;

    fn frame_at(x: f64) -> Region {
        let frame = |d: f64| {
            vec![
                V2::new(x + d, 26.0 - d),
                V2::new(x + d, 10.0 + d),
                V2::new(x + 20.0 - d, 10.0 + d),
                V2::new(x + 20.0 - d, 26.0 - d),
            ]
        };
        let mut hole = frame(2.0);
        hole.reverse();
        Region::new(vec![frame(0.0), hole])
    }

    #[test]
    fn recovered_middle_leaves_planned_skin_alone() {
        let x = 10.018573;
        let region = frame_at(x);
        let p = Params::new(0.4, 2);
        for kind in [Kind::Solid, Kind::TopSolid, Kind::Infill] {
            let fill = Line {
                pts: vec![V2::new(x + 1.0, 11.08), V2::new(x + 19.0, 11.08)],
                width: vec![0.4; 2],
                closed: false,
                kind,
                flow: 1.0,
                overhang: 0.0,
                object: 0,
            };
            let output = crate::generate_with_fill(&region, &p, crate::WallMode::Hfw, &[fill]);
            let has_middle = |y| {
                let probe = V2::new(x + 10.0, y);
                output.lines.iter().any(|line| {
                    line.kind == Kind::Middle
                        && line
                            .pts
                            .windows(2)
                            .any(|s| seg_closest(probe, s[0], s[1]).0 < 0.1)
                })
            };
            assert_eq!(has_middle(11.0), kind == Kind::Infill);
            assert!(has_middle(25.0));
        }
    }

    #[test]
    fn corner_contact_keeps_one_middle_pass_on_each_frame_side() {
        for x in [10.018566, 10.018573] {
            let region = frame_at(x);
            let output = generate_with_gaps(&region, &Params::new(0.4, 2), &[]);
            for probe in [
                V2::new(x + 10.0, 11.0),
                V2::new(x + 10.0, 25.0),
                V2::new(x + 1.0, 18.0),
                V2::new(x + 19.0, 18.0),
            ] {
                let count = output
                    .lines
                    .iter()
                    .filter(|line| line.kind == Kind::Middle)
                    .filter(|line| {
                        line.pts
                            .windows(2)
                            .any(|s| seg_closest(probe, s[0], s[1]).0 < 0.1)
                    })
                    .count();
                assert_eq!(count, 1, "frame at X={x}, probe {probe:?}");
            }
        }
    }

    #[test]
    fn covered_ends_and_an_interior_overlap_leave_only_the_clear_intervals() {
        let at = |i: usize| V2::new(i as f64 * 0.125, 0.0);
        let run: Vec<_> = (0..=80)
            .map(|i| Sample {
                centre: at(i),
                width: 0.4,
                primary: true,
            })
            .collect();
        let placed = [
            (at(0), at(4), 0.4),
            (at(36), at(44), 0.4),
            (at(76), at(80), 0.4),
        ];
        let pieces = without_strands(&run, &placed);
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0][0].centre, at(6));
        assert_eq!(pieces[0].last().unwrap().centre, at(34));
        assert_eq!(pieces[1][0].centre, at(46));
        assert_eq!(pieces[1].last().unwrap().centre, at(74));
        assert!(without_strands(&run, &[(at(80), at(0), 0.4)]).is_empty());
    }

    /// A strand down a *tapering* gap changes width along its length.
    ///
    /// The width was one number per strand — the median of what the walk measured — so a strand
    /// running down a wedge was laid at a constant width: measured on `fixtures/taper_wall.stl` it
    /// laid 21.6, 10.0 and 10.2 mm strands at 0.28-0.33 mm where PrusaSlicer steps 0.56 -> 0.47 ->
    /// 0.38 -> 0.28 -> 0.19 down the same gap. Over-filling the narrow end and leaving the wide one
    /// short is not visible in a volume total — the fixture's total moved 0.1 mm³ either way — so it
    /// needs its own assertion.
    #[test]
    fn a_strand_down_a_tapering_gap_changes_width_along_it() {
        // A wedge 20 mm long, 2.0 mm wide at one end and 0.5 at the other: the middle gap the loops
        // leave tapers with it.
        let wedge = Region::new(vec![vec![
            V2::new(0.0, 0.0),
            V2::new(20.0, 0.0),
            V2::new(20.0, 0.25),
            V2::new(0.0, 1.0),
        ]]);
        let p = Params::new(0.4, 0);
        let out = generate_with_gaps(&wedge, &p, &[]);
        let strands: Vec<&Line> = out
            .lines
            .iter()
            .filter(|line| matches!(line.kind, Kind::Middle))
            .filter(|line| line.width.len() >= 3 && line.pts.len() >= 3)
            .collect();
        assert!(
            !strands.is_empty(),
            "a wedge that tapers from 2 mm to 0.5 mm leaves no strand to measure"
        );
        let varied = strands.iter().any(|line| {
            let max = line.width.iter().cloned().fold(0.0f64, f64::max);
            let min = line.width.iter().cloned().fold(f64::MAX, f64::min);
            min > 0.0 && max / min >= 1.3
        });
        assert!(
            varied,
            "every strand was laid at one width: {:?}",
            strands
                .iter()
                .map(|l| {
                    let max = l.width.iter().cloned().fold(0.0f64, f64::max);
                    let min = l.width.iter().cloned().fold(f64::MAX, f64::min);
                    format!("{min:.2}..{max:.2} over {} points", l.width.len())
                })
                .collect::<Vec<_>>()
        );
    }
}
