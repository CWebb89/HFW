//! Polygon offsets, positive outward, with the crossings they create resolved by
//! winding number.
//!
//! An offset is not an operation that can be done edge by edge and then stitched
//! back together. Moving every edge out by the same distance makes them cross
//! each other, and the result is a set again only after those crossings have been
//! resolved: on a shrinking offset the shape folds through itself, on a growing
//! one two sides meet. The displacement produces a closed path per input ring
//! that may overlap itself and its neighbours arbitrarily — a polygon soup — and
//! what is left is the part of the plane with positive winding.
//!
//! That is the whole algorithm, and it is why this module is a wrapper rather than
//! a walk along the displaced edges. Selecting the valid portions of a soup and
//! ordering them into rings is a union; doing it by following the pieces produces
//! the same answer only when the case is easy, and a real sliced layer is not.
//!
//! The union runs on an integer lattice at 1 nm, because a union over `f64` has to
//! re-insert intersection points that immediately create new near-crossings, and
//! that is what produces slivers. A closing snaps once, runs both halves on one
//! lattice, and snaps back once, so the points lost to rounding going one way are
//! not different points coming back.

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::core::single::SingleIntOverlay;
use i_overlay::i_float::int::angle::Angle;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::i_shape::int::shape::{IntContour, IntShapes};
use i_overlay::mesh::int::arc::ArcOptions;
use i_overlay::mesh::int::outline::offset::IntOutlineOffset;
use i_overlay::mesh::int::style::{IntLineJoin, IntOutlineStyle};

use std::collections::HashMap;

use crate::geom::{ring_signed_area, V2};

/// Lattice units per millimetre: one nanometre.
const UNITS_PER_MM: f64 = 1.0e6;

/// The ratio of a miter's reach to the offset at which a miter stops being worth
/// keeping.
///
/// A corner with interior angle `a` reaches `offset / sin(a / 2)`, so the ratio
/// depends on the angle alone: a limit of 3 keeps corners sharper than 38.9
/// degrees square instead of spearing them out, which is also what PrusaSlicer
/// uses, and matching it is what keeps wall placement comparable.
const MITER_LIMIT: f64 = 3.0;

/// How an offset treats a corner that turns away from the material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// Follow a circle of the offset radius: the offset of the set by a disc.
    ///
    /// This is the shape a wall loop wants, because a wall is the boundary of a
    /// disc-shaped brush swept along the outline.
    Round,
    /// Follow the two displaced edges to where they meet.
    ///
    /// A round join and a miter join differ only at corners that the offset
    /// exposes, and they are what makes closing a region round it or not:
    /// growing with a miter keeps a square corner square, so the shrink that
    /// follows gives the original corner back instead of a rounded one.
    Miter,
}

/// Offsets a region's rings by `delta` millimetres, positive outward.
///
/// Rings are expected in the region's normal form (outer counter-clockwise,
/// holes clockwise) and come back in it. `arc_tol` is the largest chord error
/// allowed at a rounded corner. A shrinking offset that removes everything
/// returns no rings: an object thinner than twice the offset is gone.
pub fn offset_rings(rings: &[Vec<V2>], delta: f64, arc_tol: f64, join: Join) -> Vec<Vec<V2>> {
    if rings.is_empty() || delta == 0.0 {
        return rings.to_vec();
    }
    lattice(rings, delta, 0.0, arc_tol, join)
}

/// A closing: grow by `radius` and shrink back, both on one lattice.
///
/// A shape with no crack in it comes back unchanged, which is what makes this the
/// operation for sealing a wall cross-section: the outward half cannot leave a
/// crack behind and the inward half restores the outline.
pub fn closing(rings: &[Vec<V2>], radius: f64, arc_tol: f64, join: Join) -> Vec<Vec<V2>> {
    if rings.is_empty() || radius <= 0.0 {
        return rings.to_vec();
    }
    if join == Join::Round {
        return lattice(rings, radius, -radius, arc_tol, join);
    }
    let contours: Vec<_> = rings.iter().map(|r| without_facet_splits(r)).collect();
    lattice(&contours, radius, -radius, arc_tol, join)
}

/// A plane crossing a triangulated flat face can put a rounded point in the
/// middle of an otherwise straight edge. A miter on that tiny turn can leave
/// a notch on the return offset. Allow one lattice rounding at each end of
/// the comparison. Never drop neighbours: each replacement chord must have
/// both of its original endpoints, even across the start of the ring.
fn without_facet_splits(ring: &[V2]) -> Vec<V2> {
    let n = ring.len();
    if n <= 3 {
        return ring.to_vec();
    }
    let mut kept = Vec::with_capacity(n);
    let mut skip_first = false;
    let mut skip_previous = false;
    for (i, &b) in ring.iter().enumerate() {
        let a = ring[(i + n - 1) % n];
        let c = ring[(i + 1) % n];
        if !skip_previous
            && !(i + 1 == n && skip_first)
            && (b - a).dot(c - b) > 0.0
            && crate::geom::seg_closest(b, a, c).0 <= 2.0 / UNITS_PER_MM
        {
            skip_first |= i == 0;
            skip_previous = true;
        } else {
            kept.push(b);
            skip_previous = false;
        }
    }
    if kept.len() < 3 {
        return ring.to_vec();
    }
    kept
}

/// Resolves a soup of rings into a region by winding number.
///
/// Every ring keeps its own winding and adds it to the plane; what is left is
/// the part of the plane with positive winding. This is the operation a sliced
/// layer needs: a solid island *inside* a hole — the Benchy's foredeck rim,
/// standing in the boat's open interior — has positive winding of its own, so it
/// survives, where union-then-subtract loses it because the union swallows it and
/// the hole then removes it.
pub fn resolve_rings(rings: &[Vec<V2>]) -> Vec<Vec<V2>> {
    if rings.is_empty() {
        return Vec::new();
    }
    let origin = centre(rings);
    let shapes = snap(rings, origin);
    if shapes.is_empty() {
        return Vec::new();
    }
    let empty: IntShapes<i32> = IntShapes::new();
    unsnap(
        shapes.overlay(&empty, OverlayRule::Subject, FillRule::Positive),
        origin,
        true,
    )
}

/// Combines two ring sets into the part of the plane where both have material.
///
/// Set operations have to run on the same lattice as the offsets, for the same
/// reason the offset does: an intersection point computed in floating point
/// creates new near-crossings the moment it is inserted, and the result turns
/// into slivers. Both sets are snapped once to a lattice addressed from their
/// common bounds, so they stay in the same frame.
pub fn union_rings(a: &[Vec<V2>], b: &[Vec<V2>]) -> Vec<Vec<V2>> {
    operated(a, b, OverlayRule::Union)
}

/// Subtracts `clip` from `subj`: a \\ b.
pub fn difference_rings(subj: &[Vec<V2>], clip: &[Vec<V2>]) -> Vec<Vec<V2>> {
    if clip.is_empty() {
        return subj.to_vec();
    }
    operated(subj, clip, OverlayRule::Difference)
}

/// The part of the plane where both sets have material.
pub fn intersect_rings(a: &[Vec<V2>], b: &[Vec<V2>]) -> Vec<Vec<V2>> {
    operated(a, b, OverlayRule::Intersect)
}

/// Runs one Boolean rule over two ring sets on a shared lattice.
fn operated(a: &[Vec<V2>], b: &[Vec<V2>], rule: OverlayRule) -> Vec<Vec<V2>> {
    if a.is_empty() || b.is_empty() {
        return match rule {
            OverlayRule::Difference | OverlayRule::Intersect => Vec::new(),
            _ => {
                if a.is_empty() {
                    b.to_vec()
                } else {
                    a.to_vec()
                }
            }
        };
    }
    let origin = origin_of(&[a, b]);
    let subj = snap_shapes(a, origin);
    let clip = snap_shapes(b, origin);
    unsnap(subj.overlay(&clip, rule, FillRule::Positive), origin, true)
}

/// Runs one or two offsets on a single lattice, snapping and unsnapping once.
fn lattice(rings: &[Vec<V2>], first: f64, second: f64, arc_tol: f64, join: Join) -> Vec<Vec<V2>> {
    let origin = centre(rings);
    let mut shapes = snap(rings, origin);
    if shapes.is_empty() {
        return Vec::new();
    }
    for delta in [first, second] {
        if delta == 0.0 {
            continue;
        }
        shapes = match shapes.outline(&style(delta, arc_tol, join)) {
            Ok(next) => next,
            Err(_) => return Vec::new(),
        };
        if shapes.is_empty() {
            return Vec::new();
        }
    }
    unsnap(shapes, origin, true)
}

/// Where a layer's coordinates are moved to before they are snapped.
///
/// The integer engine needs room for the offsets and joins, so a layer is centred
/// rather than left wherever the plate put it; at 1 nm and a 200 mm part this keeps
/// every coordinate an order of magnitude below the integer ceiling.
fn centre(rings: &[Vec<V2>]) -> V2 {
    origin_of(&[rings])
}

/// Centre of the bounds of several ring sets, which two sets must share to be
/// snapped into one frame.
fn origin_of(sets: &[&[Vec<V2>]]) -> V2 {
    let mut low = V2::new(f64::MAX, f64::MAX);
    let mut high = V2::new(f64::MIN, f64::MIN);
    for set in sets {
        for ring in *set {
            for p in ring {
                low = V2::new(low.x.min(p.x), low.y.min(p.y));
                high = V2::new(high.x.max(p.x), high.y.max(p.y));
            }
        }
    }
    if low.x > high.x {
        return V2::new(0.0, 0.0);
    }
    (low + high) * 0.5
}

/// Snaps rings onto the lattice, nesting them into shapes the integer engine
/// reads as filled sets.
///
/// Snaps rings onto the lattice, one shape per ring.
///
/// This is what the offset engine wants: it takes each shape with its own
/// winding and resolves the displacement by the winding number of the whole
/// soup, so a hole is a clockwise ring beside its outline, not a contour of it.
fn snap(rings: &[Vec<V2>], origin: V2) -> IntShapes<i32> {
    let mut shapes = IntShapes::new();
    for ring in rings {
        match snapped(ring, origin) {
            Some(contour) => shapes.push(vec![contour]),
            None => continue,
        }
    }
    shapes
}

/// One ring snapped to the lattice, or `None` when the snap left it degenerate.
fn snapped(ring: &[V2], origin: V2) -> Option<IntContour<i32>> {
    let mut contour: IntContour<i32> = IntContour::new();
    for p in ring {
        let q = IntPoint::new(
            ((p.x - origin.x) * UNITS_PER_MM).round() as i32,
            ((p.y - origin.y) * UNITS_PER_MM).round() as i32,
        );
        if contour.last() != Some(&q) {
            contour.push(q);
        }
    }
    if contour.len() > 1 && contour.first() == contour.last() {
        contour.pop();
    }
    (contour.len() >= 3).then_some(contour)
}

/// Snaps rings onto the lattice, nesting them into shapes a Boolean reads as a
/// filled set.
///
/// A ring's depth decides whether it adds material or removes it: an even depth
/// is an outline, an odd depth a hole. Orienting them that way before the
/// overlay is what makes the operations independent of which way a caller wound
/// its input, and putting each hole inside its own outline's shape is what the
/// integer fill rule requires — a lone clockwise contour is a negative area, not
/// a hole in anything.
fn snap_shapes(rings: &[Vec<V2>], origin: V2) -> IntShapes<i32> {
    let mut kept: Vec<Vec<V2>> = Vec::with_capacity(rings.len());
    let mut contours: Vec<IntContour<i32>> = Vec::with_capacity(rings.len());
    for ring in rings {
        if let Some(contour) = snapped(ring, origin) {
            kept.push(ring.clone());
            contours.push(contour);
        }
    }

    let depths: Vec<usize> = (0..kept.len())
        .map(|i| {
            (0..kept.len())
                .filter(|&j| j != i && crate::geom::ring_contains(&kept[j], kept[i][0]))
                .count()
        })
        .collect();

    let mut shapes = IntShapes::new();
    for (index, contour) in contours.iter().enumerate() {
        if depths[index] % 2 != 0 {
            continue;
        }
        let mut shape: Vec<IntContour<i32>> = vec![oriented(contour, true)];
        for (other, candidate) in contours.iter().enumerate() {
            if depths[other] == depths[index] + 1
                && crate::geom::ring_contains(&kept[index], kept[other][0])
            {
                shape.push(oriented(candidate, false));
            }
        }
        shapes.push(shape);
    }
    shapes
}

/// Returns the contour wound the way its role asks, reversing if needed.
fn oriented(contour: &IntContour<i32>, counter_clockwise: bool) -> IntContour<i32> {
    let mut area = 0_i128;
    for index in 0..contour.len() {
        let a = contour[index];
        let b = contour[(index + 1) % contour.len()];
        area += (a.x as i128) * (b.y as i128) - (b.x as i128) * (a.y as i128);
    }
    let mut out = contour.clone();
    if (area > 0) != counter_clockwise {
        out.reverse();
    }
    out
}

/// The shortest segment a ring may come back with, in millimetres.
///
/// An integer offset that goes out and back leaves a run of vertices a few lattice cells apart
/// where it should have left one: measured, closing a 256-point circle of radius 15 mm by
/// 0.049 mm returns **512 points with 256 of the segments shorter than a micron**, and the
/// shortest is a single nanometre (`closing_a_circle_prints_its_micro_edges`). Those points are
/// numerically harmless in area — the closing moves 0.000003 mm² — and ruinous downstream: a
/// segment with no direction has no normal, the wall offset that follows turns one into a needle
/// (`A -> B -> A`), and the preview draws that as a spike standing out of the wall, one per layer,
/// in the same place on every layer. A contour with a right angle at bead scale is the same defect
/// seen from further away.
///
/// Five microns, and the number is measured rather than picked. Closing a smooth ring leaves
/// vertex pairs **2.13 to 2.51 µm** apart (`closing_an_annulus_prints_its_junk` and the engine's
/// `wall_turns` diagnostic agree), while the finest genuine chord in the sections this engine
/// slices is **0.0755 mm** — thirty times coarser (`the_region_pipeline_one_operation_at_a_time` on
/// `fixtures/torus.stl` at z = 4.1, whose *sliced* shortest chord is 0.0755 mm before the closing
/// and 0.0021 mm after it). Five microns catches the litter with margin and is still two and a half
/// times finer than `gcode_resolution` (0.0125 mm), so a segment this short could never be written
/// as two distinct moves anyway.
pub const MIN_SEGMENT_MM: f64 = 0.005;

/// How much of its `distance` a run's strip must enclose to count as room.
///
/// [`without_folds_within`] calls a run a fold when the strip between its two directions is thinner
/// than this fraction of the distance. For the kernel's own call — a distance of [`MIN_SEGMENT_MM`] —
/// the fraction does not matter: a strip narrower than a few microns holds nothing.
///
/// For a wall loop, whose distance is the loop's own bead width, it is the line between *the same bead
/// laid twice* and *a bead a shade too wide for its channel*. Two beads whose centres are `s` apart
/// deposit `distance − s` of the same material. At an eighth of the distance (this number, with the
/// `20 µm` a 0.4 mm bead makes of it) a seventh of the bead overlaps its neighbour: that is a wall a
/// fraction over-full, which libslic3r also accepts when a bead is a shade wider than its channel. At
/// nothing at all it is the same bead printed twice, which is what a wall exactly as thick as its
/// loop's offset times two leaves behind.
///
/// The strip's mean width is `2 · area / length`, which a short run's end caps pull a little under the
/// arms' true separation, so the line sits well below the numbers a real loop meets: the plate's
/// 1.43 mm rim measures 0.23 against 0.05 here and keeps its second loop, and the Benchy's hull — the
/// wall this exists for — measures 0.001 and loses its third.
const FOLD_WIDTH: f64 = 0.125;

/// Area below which a ring is lattice debris rather than geometry.
///
/// One square micrometre: a ring that encloses less than that is a few lattice
/// cells across and cannot be printed or measured, and the union leaves such
/// rings behind where two boundaries meet almost tangentially. Upstream's answer
/// to the same problem is to clean the output; this drops what cleaning would.
const DEBRIS: f64 = 1.0e-6;

/// Reads the lattice back, dropping rings whose vertices all collapsed.
fn unsnap(shapes: IntShapes<i32>, origin: V2, folds: bool) -> Vec<Vec<V2>> {
    let mut rings = Vec::new();
    for shape in shapes {
        for contour in shape {
            if contour.len() < 3 {
                continue;
            }
            let ring: Vec<V2> = contour
                .iter()
                .map(|p| {
                    V2::new(
                        origin.x + p.x as f64 / UNITS_PER_MM,
                        origin.y + p.y as f64 / UNITS_PER_MM,
                    )
                })
                .collect();
            let ring = if folds {
                without_micro_edges(&without_folds(&ring))
            } else {
                without_micro_edges(&ring)
            };
            if ring.len() >= 3 && ring_signed_area(&ring).abs() >= DEBRIS {
                rings.push(ring);
            }
        }
    }
    rings
}

/// The ring with every run that leaves a point and comes back to it, with nothing between, removed.
///
/// A fold is a run `A -> ... -> B -> ... -> A` that goes out and comes back along the same line: the
/// strip between the two directions has no width, so it encloses no material, no bead can follow it,
/// and a preview draws it as a spike standing out of the wall — or, when the run is long, as a bead
/// laid where there is nothing to lay it on.
///
/// Where it comes from, measured on the Benchy at 0.2 mm (`crates/engine/tests/wall_turns.rs`,
/// `one_slot`): a tapered band eroded at exactly the width the band has when it runs out leaves the
/// two sides of the erosion on the same line, and the integer offset returns that line as a ribbon
/// **3.12 mm long whose ends are 1.1 µm apart** — two of them per layer at ±`y`, and the wall ladder
/// only produces them at all at this one loop offset (`-0.99` and `-1.01` mm are clean).
///
/// The test is a *property*, not a length. A run from `i` to `j` is a fold when its two ends land
/// within [`MIN_SEGMENT_MM`] of each other **and** the strip between them is thinner than that on
/// average, `2 · |area| / length` — the width of a strip with that area and that length. That is
/// what tells a fold from a notch: a slit of printable width encloses real area per unit length and
/// survives, whatever its length; a fold encloses none, so dropping it leaves the material the ring
/// stands for unchanged, which is why this is safe to do last rather than a smoothing pass.
///
/// It subsumes the one-vertex spike test this replaces: a spike is the run `before -> tip -> after`
/// whose ends land together with no width between them.
fn without_folds(ring: &[V2]) -> Vec<V2> {
    without_folds_within(ring, MIN_SEGMENT_MM)
}

/// The ring with every run removed that leaves a point and comes back to it with less than
/// `distance` of room between, whatever that distance is.
///
/// [`without_folds`] asks for [`MIN_SEGMENT_MM`], because a strip that narrow has no direction and no
/// normal. The wall generator asks for the loop's own bead width, because that is the distance at
/// which two beads on the path would print the same material twice: a path whose two sides are closer
/// than one bead is not a perimeter, it is a strip with no room, and what it would have covered belongs
/// to the gap pass.
pub fn without_folds_within(ring: &[V2], distance: f64) -> Vec<V2> {
    without_runs_narrower_than(ring, distance, FOLD_WIDTH * distance)
}

/// The ring with every run removed whose two sides come back within `reach` of each other and whose
/// strip is thinner on average than `strip`.
///
/// Two distances, because a wall loop needs them to differ. `reach` is how far apart a run's two ends
/// may be and still be the same run — the widest strip that can be removed — and `strip` is how much
/// material such a strip has to enclose per unit of its own length to be kept. The kernel's own call
/// makes the second a fraction of the first ([`without_folds`]: a fold encloses nothing). A wall loop
/// makes both the same: a bead laid on a path whose two sides are less than the bead's own width apart
/// is only worth dropping when the strand that replaces it fits, and that is a width, not a ratio.
pub fn without_runs_narrower_than(ring: &[V2], reach: f64, strip: f64) -> Vec<V2> {
    if !(reach.is_finite() && reach > 0.0) {
        return ring.to_vec();
    }
    let mut out = ring.to_vec();
    while out.len() >= 4 {
        // A fold is a run that leaves a point and comes back to it, so the ring that holds one either
        // turns back on itself (a fold's far end is a reversal) or carries a segment shorter than the
        // distance its ends are allowed to be apart. Both are a handful of multiplications per
        // vertex, which is what keeps the search below off rings that cannot hide a fold.
        if !may_contain_a_fold(&out, reach) {
            break;
        }
        let n = out.len();
        let Some((start, end)) = longest_fold(&out, reach, strip) else {
            break;
        };
        // Keep the fold's base point, then everything from its far end round to the point before
        // the base: the run between them is the part with no width. `without_micro_edges`, which
        // runs next, collapses the two base points into one.
        let mut next: Vec<V2> = Vec::with_capacity(n);
        next.push(out[start]);
        next.extend((end..start + n).map(|k| out[k % n]));
        out = next;
    }
    out
}

/// Whether the ring could hold a fold: a turn sharper than 150 degrees, or a segment shorter than
/// [`MIN_SEGMENT_MM`].
///
/// Necessity, not sufficiency — a fold's own test is in [`longest_fold`]. A fold's far end is a
/// reversal, so the ring turns back on itself there; and where a fold rejoins the boundary it does so
/// between two points that are closer together than the distance its ends may be apart. Failing both
/// means no pair of points can be the ends of a fold.
///
/// The comparison is squared because this runs on every ring an offset returns, and a square root
/// or an arc cosine there is most of the cost of the search it is meant to avoid.
fn may_contain_a_fold(ring: &[V2], distance: f64) -> bool {
    let n = ring.len();
    let short = distance * distance;
    for i in 0..n {
        let before = ring[(i + n - 1) % n];
        let here = ring[i];
        let after = ring[(i + 1) % n];
        let (u, v) = (here - before, after - here);
        if u.len2() <= short {
            return true;
        }
        let dot = u.dot(v);
        // A turn `t` over 150 degrees is `dot < 0` and `dot^2 > 0.75 |u|^2 |v|^2`.
        if dot < 0.0 && dot * dot > 0.75 * u.len2() * v.len2() {
            return true;
        }
    }
    false
}

/// The longest run of `ring` that comes back to where it left, as `(start, end)` with
/// `start < end < start + n`, or `None` when there is none.
///
/// Only pairs of points within [`MIN_SEGMENT_MM`] of each other can be the ends of a fold, so the
/// search is a grid of that pitch rather than every pair: a ring of a few thousand points is a few
/// thousand lookups, and the lookups only happen on rings an offset returned.
fn longest_fold(ring: &[V2], distance: f64, strip: f64) -> Option<(usize, usize)> {
    let n = ring.len();
    if n < 4 {
        return None;
    }
    let cell = distance;
    let bucket = |p: V2| ((p.x / cell).floor() as i64, (p.y / cell).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::with_capacity(n * 2);
    for (index, &point) in ring.iter().enumerate() {
        grid.entry(bucket(point)).or_default().push(index);
    }
    // Chord lengths and cross products around the ring, twice over, so the run between any two
    // indices is a subtraction rather than a walk.
    let mut chord = vec![0.0f64; 2 * n + 1];
    let mut cross = vec![0.0f64; 2 * n + 1];
    for k in 0..2 * n {
        let a = ring[k % n];
        let b = ring[(k + 1) % n];
        chord[k + 1] = chord[k] + (b - a).len();
        cross[k + 1] = cross[k] + a.cross(b);
    }
    let mut best: Option<(f64, usize, usize)> = None;
    for i in 0..n {
        let (cx, cy) = bucket(ring[i]);
        for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(candidates) = grid.get(&(cx + dx, cy + dy)) else {
                    continue;
                };
                for &j in candidates {
                    // The run has to go forward and not all the way round: `j` is the same point
                    // as `i` only when the ring visits that cell again.
                    let ahead = (j + n - i) % n;
                    // A run of two points up to the whole ring less one: a closed loop whose every
                    // point comes back on itself is a fold all the way round, and trimming it to one
                    // point is what leaves nothing for the caller to keep.
                    if ahead < 2 || ahead > n - 1 {
                        continue;
                    }
                    if (ring[j] - ring[i]).len() > distance {
                        continue;
                    }
                    // The run has to *double back*: leave along its outbound direction and come back
                    // along the opposite one. That is what tells a fold from a corner — a corner's two
                    // legs are at an angle, so the strip between them is a filled triangle and a bead
                    // goes round it, while a fold's two directions are the same line twice.
                    let (out_way, in_way) = (
                        ring[(i + 1) % n] - ring[i],
                        ring[j % n] - ring[(j + n - 1) % n],
                    );
                    if out_way.dot(in_way) > -0.5 * out_way.len() * in_way.len() {
                        continue;
                    }
                    let end = i + ahead;
                    let length = chord[end] - chord[i];
                    if length <= 2.0 * distance {
                        continue;
                    }
                    // Shoelace of the closed run `i -> .. -> j -> i`.
                    let area = 0.5 * ((cross[end] - cross[i]) + ring[j % n].cross(ring[i])).abs();
                    // The strip's mean width, `2A / L`, is a little under the arms' true separation —
                    // the run's two end caps are in the perimeter but enclose no width — so a strip
                    // exactly as wide as the line measures about 0.99 of it and is kept. The caller
                    // decides where that line is: a fold encloses nothing at all, and a wall loop is
                    // dropped only when the bead that replaces it fits in the space it leaves.
                    if 2.0 * area / length >= strip {
                        continue;
                    }
                    if best.map(|(run, _, _)| length > run).unwrap_or(true) {
                        best = Some((length, i, end));
                    }
                }
            }
        }
    }
    best.map(|(_, i, end)| (i, end))
}

/// The ring with every run of segments shorter than [`MIN_SEGMENT_MM`] collapsed to one segment.
///
/// A point is dropped only when it is already within `MIN_SEGMENT_MM` of the last point kept, so the
/// boundary moves by less than that and never the wrong way. Consecutive duplicates — which an
/// offset emits at a corner that is very nearly straight — are always dropped, however many of them
/// a corner has.
pub fn without_micro_edges(ring: &[V2]) -> Vec<V2> {
    if ring.len() < 3 {
        return ring.to_vec();
    }
    let mut out: Vec<V2> = Vec::with_capacity(ring.len());
    for &point in ring {
        match out.last() {
            Some(&last) if (point - last).len() < MIN_SEGMENT_MM => continue,
            _ => out.push(point),
        }
    }
    // The closing segment is the one from the last point back to the first, so the first point has
    // to survive the same test: a run that wraps the ring's start leaves them coincident.
    while out.len() > 1 && (out[0] - out[out.len() - 1]).len() < MIN_SEGMENT_MM {
        out.pop();
    }
    out
}

/// The integer offset style for a millimetre offset on the lattice.
fn style(delta: f64, arc_tol: f64, join: Join) -> IntOutlineStyle<i32> {
    let reach = (delta.abs() * UNITS_PER_MM).round() as i32;
    let mut style = IntOutlineStyle::<i32>::new(if delta < 0.0 { -reach } else { reach });
    style.join = match join {
        Join::Miter => {
            let angle = 2.0 * (1.0 / MITER_LIMIT).asin();
            IntLineJoin::Miter(Angle::from_radians(angle).expect("finite angle"))
        }
        Join::Round => {
            let step = if delta.abs() > arc_tol {
                2.0 * (1.0 - arc_tol / delta.abs()).acos()
            } else {
                std::f64::consts::FRAC_PI_2
            };
            IntLineJoin::Round(ArcOptions {
                max_step: Angle::from_radians(step).expect("finite angle"),
                ..ArcOptions::default()
            })
        }
    };
    style
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Bounds;

    fn round(rings: &[Vec<V2>], delta: f64, tol: f64) -> Vec<Vec<V2>> {
        offset_rings(rings, delta, tol, Join::Round)
    }

    fn square(size: f64) -> Vec<V2> {
        vec![
            V2::new(0.0, 0.0),
            V2::new(size, 0.0),
            V2::new(size, size),
            V2::new(0.0, size),
        ]
    }

    fn area(rings: &[Vec<V2>]) -> f64 {
        rings.iter().map(|r| ring_signed_area(r)).sum::<f64>().abs()
    }

    #[test]
    fn growing_a_square_adds_a_monotone_boundary() {
        let out = round(&[square(10.0)], 1.0, 0.05);
        assert_eq!(out.len(), 1);
        // A round join of radius 1 takes (4 - pi) away from the square.
        assert!((area(&out) - 143.14).abs() < 0.5, "area {}", area(&out));
        let b = out[0].iter().fold(Bounds::empty(), |mut acc, &p| {
            acc.add(p);
            acc
        });
        assert!((b.min.x + 1.0).abs() < 1e-5);
        assert!((b.max.x - 11.0).abs() < 1e-5);
    }

    #[test]
    fn shrinking_a_square_keeps_the_corners_sharp() {
        let out = round(&[square(10.0)], -1.0, 0.05);
        assert_eq!(out.len(), 1);
        assert!((area(&out) - 64.0).abs() < 0.2, "area {}", area(&out));
    }

    #[test]
    fn shrinking_past_the_middle_removes_the_square() {
        assert!(round(&[square(10.0)], -6.0, 0.05).is_empty());
    }

    #[test]
    fn facet_cleanup_keeps_the_endpoints_of_every_replaced_chord() {
        let nm = 1.0 / UNITS_PER_MM;
        let ring = vec![
            V2::new(2.0, nm),
            V2::new(3.0, 0.0),
            V2::new(3.0, 3.0),
            V2::new(1.5, 3.0 + 4.0 * nm),
            V2::new(0.0, 3.0),
            V2::new(0.0, 0.0),
            V2::new(1.0, 0.0),
        ];
        assert_eq!(without_facet_splits(&ring), ring[1..]);
        let mut spike = square(3.0);
        spike.insert(1, V2::new(3.0 + nm, 0.0));
        assert_eq!(without_facet_splits(&spike), spike);
    }

    /// A circle, `n` points, radius `r`, counter-clockwise.
    fn circle(n: usize, r: f64) -> Vec<V2> {
        (0..n)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / n as f64;
                V2::new(r * a.cos(), r * a.sin())
            })
            .collect()
    }

    /// Consecutive points closer together than `near` apart, which is a segment with no useful
    /// direction.
    fn micro_edges(rings: &[Vec<V2>], near: f64) -> (usize, f64) {
        let mut count = 0;
        let mut shortest = f64::MAX;
        for ring in rings {
            for i in 0..ring.len() {
                let d = (ring[(i + 1) % ring.len()] - ring[i]).len();
                shortest = shortest.min(d);
                if d < near {
                    count += 1;
                }
            }
        }
        (count, shortest)
    }

    /// Diagnostic: a closing must be the identity on a shape with no crack in it, to the micron.
    #[test]
    #[ignore = "diagnostic: prints what closing does to a smooth circle"]
    fn closing_a_circle_prints_its_micro_edges() {
        let radius = 0.049f64;
        for n in [64usize, 128, 256, 512] {
            {
                let raw = vec![circle(n, 15.0)];
                let out = closing(&raw, radius, 0.002, Join::Miter);
                let (count, shortest) = micro_edges(&out, 1e-3);
                println!(
                    "circle n={n} closing r={radius}: {} rings, {} points (was {}), \
                     {} micro edges, shortest {:.6} mm, area {:.6} -> {:.6}",
                    out.len(),
                    out.iter().map(Vec::len).sum::<usize>(),
                    n,
                    count,
                    shortest,
                    area(&raw),
                    area(&out)
                );
            }
        }
    }

    /// Diagnostic: the same identity property for a ring with a hole in it, which is where the
    /// closing goes wrong once the micro-edges are gone.
    #[test]
    #[ignore = "diagnostic: prints what closing does to an annulus"]
    fn closing_an_annulus_prints_its_junk() {
        let mut hole = circle(256, 8.0);
        hole.reverse();
        let raw = vec![circle(256, 16.0), hole];
        let out = closing(&raw, 0.049, 0.002, Join::Miter);
        let (micro, shortest) = micro_edges(&out, 1e-3);
        println!(
            "annulus closing: {} rings, {} points (was 512), {} micro edges, shortest {:.6}, \
             area {:.6} -> {:.6}",
            out.len(),
            out.iter().map(Vec::len).sum::<usize>(),
            micro,
            shortest,
            area(&raw),
            area(&out)
        );
        // Every turn over 60 degrees, with the points that make it.
        for ring in &out {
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
                        "  {:6.1}° ({:.4},{:.4}) -> ({:.4},{:.4}) -> ({:.4},{:.4})  chords {:.4} {:.4}",
                        turn, a.x, a.y, b.x, b.y, c.x, c.y, u.len(), v.len()
                    );
                }
            }
        }
    }

    #[test]
    fn a_run_that_comes_back_to_where_it_left_is_removed_however_long_it_is() {
        // The shape the wall ladder's own erosion produced on the Benchy at 0.2 mm: a rectangle
        // whose right edge carries a 3 mm sliver of no width, and a second sliver inside it. The
        // sliver is `A -> out -> back -> A` with the two directions 1.1 um apart, which is what an
        // erosion at exactly the half-width of a 2 mm wall returns. A bead cannot be laid on it, so
        // it is not part of the ring.
        let ring = vec![
            V2::new(0.0, 0.0),
            V2::new(10.0, 0.0),
            V2::new(10.0, 3.0),
            V2::new(13.0, 3.0),
            V2::new(10.0011, 3.0),
            V2::new(10.0, 10.0),
            V2::new(0.0, 10.0),
        ];
        let out = without_micro_edges(&without_folds(&ring));
        // The rectangle, with its right edge still split where the sliver left it: five points, and
        // nothing outside the rectangle.
        assert_eq!(out.len(), 5, "the sliver is gone: {out:?}");
        assert!(
            out.iter().all(|p| p.x <= 10.0011 + 1e-9),
            "nothing sticks out: {out:?}"
        );
        let out_area = ring_signed_area(&out).abs();
        assert!(
            (out_area - 100.0).abs() < 1e-9,
            "the rectangle is untouched: {out_area}"
        );
        // The fold rule alone leaves the two base points, a micron apart; the micro-edge pass is
        // what makes them one, and `unsnap` runs the two in that order.
        assert_eq!(without_folds(&ring).len(), 6);
    }

    #[test]
    fn a_notch_of_printable_width_survives_the_fold_rule() {
        // The same rectangle, with a 0.2 mm slot cut into it instead of a sliver. The slot is a
        // genuine feature: it encloses area per unit of its own length, so the fold rule leaves it.
        let ring = vec![
            V2::new(0.0, 0.0),
            V2::new(10.0, 0.0),
            V2::new(10.0, 3.0),
            V2::new(6.0, 3.0),
            V2::new(6.0, 7.0),
            V2::new(5.8, 7.0),
            V2::new(5.8, 3.0),
            V2::new(0.0, 3.0),
        ];
        let out = without_folds(&ring);
        assert_eq!(out.len(), ring.len(), "the slot survives: {out:?}");
    }

    #[test]
    fn a_plain_square_keeps_every_corner() {
        let ring = square(10.0);
        assert_eq!(without_folds(&ring), ring);
    }

    #[test]
    fn a_hole_shrinks_when_the_region_grows() {
        let mut hole = square(4.0);
        hole.reverse();
        for p in hole.iter_mut() {
            *p = *p + V2::new(3.0, 3.0);
        }
        let out = round(&[square(10.0), hole], 0.5, 0.05);
        assert_eq!(out.len(), 2, "outer plus shrunken hole");
        let total = area(&out);
        assert!((total - (121.0 - 9.0)).abs() < 0.5, "area {total}");
    }

    #[test]
    fn a_hole_smaller_than_the_offset_closes() {
        let mut hole = square(2.0);
        hole.reverse();
        for p in hole.iter_mut() {
            *p = *p + V2::new(4.0, 4.0);
        }
        let out = round(&[square(10.0), hole], 1.5, 0.05);
        assert_eq!(out.len(), 1, "the hole is swallowed");
        assert!((area(&out) - 167.0).abs() < 1.5, "area {}", area(&out));
    }

    #[test]
    fn a_slit_closes_when_the_region_grows() {
        // A square with a slit cut from one side almost to the opposite side.
        let ring = vec![
            V2::new(0.0, 0.0),
            V2::new(10.0, 0.0),
            V2::new(10.0, 10.0),
            V2::new(5.05, 10.0),
            V2::new(5.05, 0.2),
            V2::new(4.95, 0.2),
            V2::new(4.95, 10.0),
            V2::new(0.0, 10.0),
        ];
        let before = area(std::slice::from_ref(&ring));
        let out = round(&[ring], 0.1, 0.02);
        assert_eq!(out.len(), 1, "the slit closes into one ring");
        let after = area(&out);
        assert!(after > before + 0.5, "area {before} -> {after}");
    }

    #[test]
    fn a_dumbbell_splits_when_the_region_shrinks() {
        let ring = vec![
            V2::new(0.0, 0.0),
            V2::new(4.0, 0.0),
            V2::new(4.0, 1.75),
            V2::new(6.0, 1.75),
            V2::new(6.0, 0.0),
            V2::new(10.0, 0.0),
            V2::new(10.0, 4.0),
            V2::new(6.0, 4.0),
            V2::new(6.0, 2.25),
            V2::new(4.0, 2.25),
            V2::new(4.0, 4.0),
            V2::new(0.0, 4.0),
        ];
        let out = round(&[ring], -0.5, 0.05);
        assert_eq!(out.len(), 2, "the neck is cut through");
        let total = area(&out);
        assert!((total - 2.0 * 9.0).abs() < 1.0, "area {total}");
    }

    #[test]
    fn a_circle_offsets_by_its_radius() {
        let n = 720;
        let ring: Vec<V2> = (0..n)
            .map(|i| {
                let t = i as f64 / n as f64 * std::f64::consts::TAU;
                V2::new(20.0 * t.cos(), 20.0 * t.sin())
            })
            .collect();
        let out = round(&[ring], 2.0, 0.01);
        assert_eq!(out.len(), 1);
        for &p in &out[0] {
            assert!((p.len() - 22.0).abs() < 0.02, "radius {}", p.len());
        }
    }

    #[test]
    fn shrinking_a_circle_by_its_radius_leaves_nothing() {
        let n = 360;
        let ring: Vec<V2> = (0..n)
            .map(|i| {
                let t = i as f64 / n as f64 * std::f64::consts::TAU;
                V2::new(10.0 * t.cos(), 10.0 * t.sin())
            })
            .collect();
        let out = round(&[ring], -10.5, 0.05);
        assert!(out.is_empty(), "{} rings left", out.len());
    }

    #[test]
    fn two_outlines_merge_when_the_region_grows_over_the_gap() {
        let mut apart = square(10.0);
        for p in apart.iter_mut() {
            *p = *p + V2::new(10.05, 0.0);
        }
        let out = offset_rings(&[square(10.0), apart], 0.049, 0.002, Join::Miter);
        assert_eq!(out.len(), 1, "a 0.05 mm crack closes into one outline");
        // Two 10 mm squares, the 0.05 mm crack between them, and the 0.049 mm
        // skirt the growth adds all the way round.
        assert!((area(&out) - 203.47).abs() < 0.05, "area {}", area(&out));
        assert!(
            crate::geom::ring_contains(&out[0], V2::new(10.025, 5.0)),
            "the crack itself is material"
        );
    }

    #[test]
    fn miter_closing_gives_a_square_back() {
        let grown = offset_rings(&[square(10.0)], 1.0, 0.002, Join::Miter);
        assert_eq!(grown.len(), 1);
        assert!((area(&grown) - 144.0).abs() < 1e-6, "area {}", area(&grown));
        let back = offset_rings(&grown, -1.0, 0.002, Join::Miter);
        assert_eq!(back.len(), 1);
        assert!((area(&back) - 100.0).abs() < 1e-4, "area {}", area(&back));
        for &p in &back[0] {
            assert!(
                (p.x - 0.0).abs() < 1e-4
                    || (p.x - 10.0).abs() < 1e-4
                    || (p.y - 0.0).abs() < 1e-4
                    || (p.y - 10.0).abs() < 1e-4,
                "corner moved to {p:?}"
            );
        }
    }

    #[test]
    fn zero_offset_is_the_identity() {
        let rings = vec![square(10.0)];
        assert_eq!(round(&rings, 0.0, 0.05), rings);
    }

    fn moved(ring: &[V2], by: V2) -> Vec<V2> {
        ring.iter().map(|&p| p + by).collect()
    }

    #[test]
    fn a_difference_leaves_the_part_of_the_subject_the_clip_does_not_cover() {
        let subj = vec![square(10.0)];
        let clip = vec![moved(&square(4.0), V2::new(3.0, 3.0))];
        let out = difference_rings(&subj, &clip);
        assert_eq!(out.len(), 2, "an inner cut leaves an outer and a hole");
        assert!((area(&out) - 84.0).abs() < 1e-4, "area {}", area(&out));
    }

    #[test]
    fn a_difference_that_clears_the_subject_returns_nothing() {
        let subj = vec![square(4.0)];
        let clip = vec![moved(&square(10.0), V2::new(-3.0, -3.0))];
        assert!(difference_rings(&subj, &clip).is_empty());
    }

    #[test]
    fn a_union_of_two_squares_over_the_gap_is_one_ring() {
        let a = vec![square(10.0)];
        let b = vec![moved(&square(10.0), V2::new(9.0, 0.0))];
        let out = union_rings(&a, &b);
        assert_eq!(out.len(), 1, "an overlap merges into one outline");
        assert!((area(&out) - 190.0).abs() < 1e-4, "area {}", area(&out));
    }

    #[test]
    fn a_union_of_disjoint_squares_keeps_both() {
        let a = vec![square(10.0)];
        let b = vec![moved(&square(4.0), V2::new(20.0, 0.0))];
        let out = union_rings(&a, &b);
        assert_eq!(out.len(), 2);
        assert!((area(&out) - 116.0).abs() < 1e-4, "area {}", area(&out));
    }

    #[test]
    fn an_intersection_is_the_overlap_only() {
        let a = vec![square(10.0)];
        let b = vec![moved(&square(10.0), V2::new(8.0, 0.0))];
        let out = intersect_rings(&a, &b);
        assert_eq!(out.len(), 1);
        assert!((area(&out) - 20.0).abs() < 1e-4, "area {}", area(&out));
    }

    #[test]
    fn an_empty_operand_falls_back_to_the_other_side() {
        let a = vec![square(10.0)];
        let nothing: Vec<Vec<V2>> = Vec::new();
        assert!((area(&union_rings(&a, &nothing)) - 100.0).abs() < 1e-4);
        assert!((area(&union_rings(&nothing, &a)) - 100.0).abs() < 1e-4);
        assert!((area(&difference_rings(&a, &nothing)) - 100.0).abs() < 1e-4);
        assert!(difference_rings(&nothing, &a).is_empty());
        assert!(intersect_rings(&a, &nothing).is_empty());
    }

    #[test]
    fn a_hole_in_the_clip_does_not_cut_the_subject() {
        let subj = vec![square(10.0)];
        let mut hole = moved(&square(2.0), V2::new(4.0, 4.0));
        hole.reverse();
        let clip = vec![moved(&square(6.0), V2::new(2.0, 2.0)), hole];
        let out = difference_rings(&subj, &clip);
        let expect = 100.0 - (36.0 - 4.0);
        assert!((area(&out) - expect).abs() < 1e-4, "area {}", area(&out));
    }
}
